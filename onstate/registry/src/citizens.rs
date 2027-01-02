//! 注册局公民业务。维护公民档案、护照、链上身份和办理授权。

#[cfg(test)]
#[macro_use]
#[path = "../tests/citizens.rs"]
mod test_sources;

pub(crate) mod admin_entry {
    //! 录入公民档案，生成CID、护照号及有效期并持久化。 / Enter the citizen file, generate CID, passport number and validity period and make it permanent.

    #![allow(clippy::result_large_err, clippy::expect_used)]

    use onpsql::db::SqlConnection;
    use crate::citizens::chain_identity::IdentityOperations;
    use crate::citizens::occupy::BindingProjection;

    use crate::citizens::model::{citizen_row_from_record, citizen_status_text};
    use axum::http::{HeaderMap, StatusCode};
    use chrono::{NaiveDate, Utc};
    use serde::{Deserialize, Serialize};
    use sha2::{Digest, Sha256};

    use crate::citizens::passport_no::{
        generate_passport_no_with_retry, is_voting_age_at, passport_valid_from, passport_valid_until,
        passport_validity_years,
    };
    use crate::*;
    use nodeon::chain_identity::FinalizedCitizenIdentity;
    use nodeon::cid::{generate_cid_number, GenerateCidInput};
    use nodeon::crypto::pubkey::normalize_account_id;

    /// 直接录入公民请求 DTO。 / Directly enter the citizen request DTO.
    ///
    /// 居住省市由当前注册局办理上下文校验,前端只负责回传当前选择。 / The province and city where you live are verified by the current registration bureau, and the front-end is only responsible for returning the current selection.
    /// 本地建档不得要求链账户；儿童或暂未开户公民同样能先发放电子护照。 / Local files are not required to have a chain account; children or citizens who have not opened an account can also be issued an electronic passport first.
    /// 匿名占号请求(第一段):只需人主体类型；办理权限由后端按当前会话自动判断。姓名/出生/居住/性别等档案全部 / Anonymous account request (the first paragraph): only the main type of person is needed; the processing authority is automatically judged by the back-end according to the current session. All files such as name/birth/residence/gender
    /// 后期在详情页编辑完善(现有严格逻辑),占号阶段不收。用户钱包账户与签名在第二段 / In the later stage, the editing is perfect on the details page (the existing strict logic), and the numbering stage will not be accepted. The user's wallet account and signature are in the second paragraph.
    /// `submit_citizen_occupy` 收集。 / `submit_citizen_occupy` collection.
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    #[serde(rename_all = "camelCase")]
    pub(crate) struct AdminCreateCitizenInput {
        /// 人主体类型:CTZN(公民)/ NATP(居民)。必填,决定发号机构码,区分公民与居民。 / Human subject type: CTZN (citizen)/ NATP (resident). Required, decide the issuing agency code, distinguish between citizens and residents.
        pub(crate) province_name: Option<String>,
        pub(crate) cid_type: String,
        #[serde(default)]
        pub(crate) account_ids: Option<[String; 3]>,
        pub(crate) actor_role_code: Option<String>,
    }

    /// 直接录入公民返回 DTO。 / Directly enter the citizen to return to DTO.
    #[derive(Serialize)]
    #[serde(rename_all = "camelCase")]
    pub(crate) struct AdminCreateCitizenOutput {
        pub(crate) id: u64,
        pub(crate) cid_number: String,
        pub(crate) passport_no: String,
        pub(crate) family_name: String,
        pub(crate) given_name: String,
        pub(crate) citizen_sex: String,
        pub(crate) citizen_birth_date: String,
        pub(crate) citizen_status: CitizenStatus,
        pub(crate) voting_eligible: bool,
        pub(crate) account_id: Option<String>,
        pub(crate) passport_valid_from: String,
        pub(crate) passport_valid_until: String,
        pub(crate) province_code: String,
        pub(crate) city_code: String,
        pub(crate) town_code: String,
        pub(crate) birth_province_code: String,
        pub(crate) birth_city_code: String,
        pub(crate) birth_town_code: String,
        pub(crate) archive_hash: Option<String>,
    }

    /// 建档输入校验产物:两阶段占号流程经会话 JSON 往返(注册与创世目录)。 / File-building input check artifacts: The two-stage numbering process goes back and forth through the session JSON (registration and creation catalog).
    #[derive(Clone, Serialize, Deserialize)]
    #[serde(deny_unknown_fields)]
    #[serde(rename_all = "camelCase")]
    pub(crate) struct ValidatedCitizenInput {
        /// 人主体类型:CTZN / NATP(已校验)。发号机构码单源。 / Human subject type: CTZN / NATP (checked). The source of the numbering institution code list.
        pub(crate) cid_type: String,
        pub(crate) family_name: String,
        pub(crate) given_name: String,
        pub(crate) citizen_sex: String,
        /// YYYY-MM-DD(已校验)。 / YYYY-MM-DD (checked).
        pub(crate) citizen_birth_date: String,
        pub(crate) province_name: String,
        pub(crate) city_name: String,
        pub(crate) province_code: String,
        pub(crate) city_code: String,
        pub(crate) town_code: String,
        pub(crate) birth_province_code: String,
        pub(crate) birth_city_code: String,
        pub(crate) birth_town_code: String,
        pub(crate) voting_eligible: bool,
    }

    /// 校验建档输入(占号 prepare 阶段调用;不生成号、不落库,注册与创世目录 占号先行)。 / Check the file input (occupy number prepare stage call; do not generate number, do not drop in the library, registration and creation catalog occupy the number first).
    pub(crate) fn validate_citizen_input(
        ctx: &nodeon::authentication::login::AdminAuthContext,
        input: &AdminCreateCitizenInput,
    ) -> Result<ValidatedCitizenInput, axum::response::Response> {
        let cid_type = match input.cid_type.trim() {
            "CTZN" => "CTZN".to_string(),
            "NATP" => "NATP".to_string(),
            _ => {
                return Err(api_error(
                    StatusCode::BAD_REQUEST,
                    1001,
                    "人主体类型必须是 CTZN(公民) 或 NATP(居民)",
                ))
            }
        };
        // 匿名占号:居住省/市取办理注册局作用域(给本地记录一个省分区键);其余档案(姓名/出生/ / Anonymous account: the province/city of residence takes the scope of the registration bureau (a provincial subdivision key for the local record); the remaining files (name/birth/
        // 性别/出生地/居住镇)后期在详情页编辑完善(现有严格逻辑),占号阶段一律留空。 / Gender/place of birth/town of residence) Edit and improve on the details page in the later stage (current strict logic), and leave all the number-occupying stage blank.
        let scope = onstate::access::registry_business_scope(ctx);
        if !scope.can_write {
            return Err(api_error(StatusCode::FORBIDDEN, 1003, "当前登录无办理权限"));
        }
        let province_name = if scope.nationwide {
            input.province_name.as_deref().map(str::trim).filter(|name| !name.is_empty()).map(str::to_owned)
        } else {
            scope.locked_province_name.clone()
        };
        let Some(province_name) = province_name else {
            return Err(api_error(
                StatusCode::BAD_REQUEST,
                1001,
                "请选择居住省",
            ));
        };
        let Some(province_code) = nodeon::cid::china::province_code_by_name(province_name.as_str())
        else {
            return Err(api_error(StatusCode::BAD_REQUEST, 1001, "未知的办理省份"));
        };
        let province_code = province_code.to_string();
        let (city_name, city_code) = match scope.locked_city_name.clone() {
            Some(city_name) => {
                let Some(city_code) = nodeon::cid::china::city_code_by_name(
                    province_name.as_str(),
                    city_name.as_str(),
                ) else {
                    return Err(api_error(StatusCode::BAD_REQUEST, 1001, "未知的办理城市"));
                };
                (city_name, city_code.to_string())
            }
            None => (String::new(), String::new()),
        };

        Ok(ValidatedCitizenInput {
            cid_type,
            family_name: String::new(),
            given_name: String::new(),
            citizen_sex: String::new(),
            citizen_birth_date: String::new(),
            province_name,
            city_name,
            province_code,
            city_code,
            town_code: String::new(),
            birth_province_code: String::new(),
            birth_city_code: String::new(),
            birth_town_code: String::new(),
            voting_eligible: false,
        })
    }

    /// 发号种子:链上中国注册局所有人主体登记(匿名/投票/竞选)统一走本种子, / Issue seed: The main registration of the owner of the China Registry on the chain (anonymous/voting/election) is unified to follow this seed,
    /// 由档案稳定字段确定性派生(落库失败恢复时同种子续用同号)。 / Derived from the determinism of the file stable field (the same number is used for the continuation of the seed when the storage fails to be restored).
    pub(crate) fn cid_seed(v: &ValidatedCitizenInput) -> String {
        // 出生日期可空(匿名占号档案选填),种子按字符串原样哈希,不解析成 NaiveDate。 / The date of birth can be empty (anonymous account file is optional), and the seed is hashed according to the string as it is, not parsed into NaiveDate.
        local_citizen_cid_seed(
            &v.family_name,
            &v.given_name,
            &v.citizen_sex,
            &v.citizen_birth_date,
            &v.province_code,
            &v.city_code,
            &v.town_code,
            &v.birth_province_code,
            &v.birth_city_code,
            &v.birth_town_code,
        )
    }

    /// 按种子 + nonce 后缀生成候选号(碰撞重试用;nonce=0 与历史种子字节一致)。 / Generate candidate numbers by seed + nonce suffix (collision retry; nonce=0 is consistent with historical seed bytes).
    pub(crate) fn generate_citizen_cid_candidate(
        v: &ValidatedCitizenInput,
        seed: &str,
        nonce: u32,
    ) -> Result<String, axum::response::Response> {
        let seeded = if nonce == 0 {
            seed.to_string()
        } else {
            format!("{seed}|n{nonce}")
        };
        let cid_number = generate_cid_number(GenerateCidInput {
            seed: seeded.as_str(),
            p1: "1",
            province_name: v.province_name.as_str(),
            city_name: v.city_name.as_str(),
            institution: v.cid_type.as_str(),
        })
        .map_err(|err| {
            let detail = format!("公民身份CID生成失败: {err}");
            api_error(StatusCode::INTERNAL_SERVER_ERROR, 1004, detail.as_str())
        })?;
        if nodeon::cid::validate_cid_number_format(cid_number.as_str()).is_err() {
            return Err(api_error(
                StatusCode::INTERNAL_SERVER_ERROR,
                1004,
                "公民身份CID格式生成失败",
            ));
        }
        Ok(cid_number)
    }

    /// 占号进块后落库(submit 阶段调用):护照签发 + 档案入库 + 审计。 / Occupying the number into the block and then dropping into the library (submit stage call): passport issuance + file storage + audit.
    pub(crate) fn persist_citizen_record(
        conn: &mut impl postgres::GenericClient,
        account_id: &str,
        v: &ValidatedCitizenInput,
        cid_number: &str,
        onchain_tx_hash: &str,
        finalized: &FinalizedCitizenIdentity,
    ) -> Result<CitizenRecord, String> {
        // 本地档案的账户和区块锚点均来自同一最终块。
        // 本地档案是链上绑定的投影,来源必须唯一。绑定无效(号未占/已吊销/无当前账户)时 / The local file is a projection bound on the chain, and the source must be unique. When the binding is invalid (the number is not occupied/revoked/no current account)
        // fail-closed 直接拒,绝不落一条 account_id 为空或指向旧账户的档案。 / Fail-closed directly reject, and never leave a file with account_id empty or pointing to the old account.
        let Some(citizen_account_id) = finalized.active_binding() else {
            return Err("finalized CID 绑定无效".into());
        };
        // 账户与块哈希统一按规范账户文本落库:小写 0x + 十六进制。 / Account and block hash are unified according to the standard account text library: lowercase 0x + hexadecimal.
        let citizen_account_id = format!("0x{}", hex::encode(citizen_account_id));
        let binding_block_hash = format!("0x{}", hex::encode(finalized.finalized_block_hash));
        // 匿名占号:档案选填,出生日期可空,不解析成 NaiveDate(空串会 panic),按字符串原样落库。 / Anonymous account: the file is optional, the date of birth can be empty, not parsed into NaiveDate (empty string will panic), and it will be archived as the string is.
        let citizen_birth_date = v.citizen_birth_date.clone();
        let family_name = v.family_name.clone();
        let given_name = v.given_name.clone();
        let citizen_sex = v.citizen_sex.clone();
        let province_code = v.province_code.clone();
        let city_code = v.city_code.clone();
        let town_code = v.town_code.clone();
        let birth_province_code = v.birth_province_code.clone();
        let birth_city_code = v.birth_city_code.clone();
        let birth_town_code = v.birth_town_code.clone();
        let cid_number = cid_number.to_string();

        let now = Utc::now();
        // 匿名占号不发护照:护照号 + 有效期留空;护照随详情页完善(填入出生日期)时由 / No passport is issued anonymously: passport number + validity period is left blank; when the passport is completed with the details page (fill in the date of birth)
        // admin_update_citizen 一次性签发(护照有效期属投票 CID 档,非匿名档)。 / admin_update_citizen one-time issuance (the validity period of the passport is a voting CID file, non-anonymous file).
        let passport_no = String::new();
        let valid_from = String::new();
        let valid_until = String::new();
        // ID 在正式写入事务中按 CID 统一分配。 / ID is assigned according to CID in the formal write transaction.
        let id = 0;

        let mut record = CitizenRecord {
            id,
            cid_number: cid_number.clone(),
            passport_no: passport_no.clone(),
            family_name: family_name.clone(),
            given_name: given_name.clone(),
            citizen_sex: citizen_sex.clone(),
            citizen_birth_date: citizen_birth_date.clone(),
            // 占即绑:占号阶段就绑定用户钱包账户(链上 occupy_cid 已绑)。 / Occupy and bind: bind the user's wallet account in the account stage (occupy_cid on the chain has been bound).
            account_id: Some(citizen_account_id),
            binding_block_number: Some(i64::from(finalized.finalized_block_number)),
            binding_block_hash: Some(binding_block_hash),
            citizen_status: CitizenStatus::Normal,
            voting_eligible: v.voting_eligible,
            passport_valid_from: valid_from.clone(),
            passport_valid_until: valid_until.clone(),
            status_updated_at: Some(now.timestamp()),
            province_code: province_code.clone(),
            city_code: city_code.clone(),
            town_code: town_code.clone(),
            birth_province_code: birth_province_code.clone(),
            birth_city_code: birth_city_code.clone(),
            birth_town_code: birth_town_code.clone(),
            archive_hash: None,
            onchain_tx_hash: (!onchain_tx_hash.is_empty()).then(|| onchain_tx_hash.to_string()),
            onchain_block_number: (!onchain_tx_hash.is_empty())
                .then_some(i64::from(finalized.finalized_block_number)),
            onchain_at: (!onchain_tx_hash.is_empty()).then_some(now),
            creator_account_id: account_id.to_string(),
            created_at: now,
            updater_account_id: None,
            updated_at: now,
        };
        record.archive_hash = Some(citizen_archive_hash(&record));

        Db::lock_citizen_conn(conn, &cid_number)?;
        if let Some(existing) = Db::find_citizen_by_cid_conn(conn, &cid_number)? {
            // 重复恢复不能把后来补齐的姓名、护照、附件关联或较新链版本重置成匿名初始值。 / Repeated recovery cannot reset the later completed name, passport, attachment association or newer chain version to anonymous initial value.
            return Ok(existing);
        }
        record.id = Db::upsert_target_citizen_rows(conn, &record)?;
        Ok(record)
    }

    /// 建档返回 DTO(submit 阶段复用)。 / Build a file and return to DTO (submit stage reuse).
    pub(crate) fn create_output_from_record(record: CitizenRecord) -> AdminCreateCitizenOutput {
        AdminCreateCitizenOutput {
            id: record.id,
            cid_number: record.cid_number,
            passport_no: record.passport_no,
            family_name: record.family_name,
            given_name: record.given_name,
            citizen_sex: record.citizen_sex,
            citizen_birth_date: record.citizen_birth_date,
            citizen_status: record.citizen_status,
            voting_eligible: record.voting_eligible,
            account_id: record.account_id,
            passport_valid_from: record.passport_valid_from,
            passport_valid_until: record.passport_valid_until,
            province_code: record.province_code,
            city_code: record.city_code,
            town_code: record.town_code,
            birth_province_code: record.birth_province_code,
            birth_city_code: record.birth_city_code,
            birth_town_code: record.birth_town_code,
            archive_hash: record.archive_hash,
        }
    }

    pub(crate) struct ResolvedCitizenAccount {
        pub(crate) account_id: String,
    }

    #[allow(clippy::too_many_arguments)]
    fn local_citizen_cid_seed(
        family_name: &str,
        given_name: &str,
        citizen_sex: &str,
        citizen_birth_date: &str,
        province_code: &str,
        city_code: &str,
        town_code: &str,
        birth_province_code: &str,
        birth_city_code: &str,
        birth_town_code: &str,
    ) -> String {
        // 发号种子来自可得档案字段(匿名占号时多为空,靠 nonce 碰撞重试保唯一); / The numbered seed comes from the available file field (when the anonymous number is occupied, it is mostly empty, and it is unique by nonce collision retry);
        // 钱包账户属占即绑,不进种子(避免回头改变本地身份号)。 / The wallet account is tied immediately, and does not enter the seed (to avoid changing the local identity number later).
        let mut hasher = Sha256::new();
        for part in [
            family_name,
            given_name,
            citizen_sex,
            citizen_birth_date,
            province_code,
            city_code,
            town_code,
            birth_province_code,
            birth_city_code,
            birth_town_code,
        ] {
            hasher.update(part.as_bytes());
            hasher.update([0]);
        }
        format!("citizen-local-0x{}", hex::encode(hasher.finalize()))
    }

    pub(crate) fn resolve_citizen_account(
        account_id: &str,
    ) -> Result<ResolvedCitizenAccount, axum::response::Response> {
        let account_id = account_id.trim();
        if account_id.is_empty() {
            return Err(api_error(
                StatusCode::BAD_REQUEST,
                1001,
                "account_id 不能为空",
            ));
        }
        let Some(account_id) = normalize_account_id(account_id) else {
            return Err(api_error(
                StatusCode::BAD_REQUEST,
                1001,
                "account_id 必须是小写 0x 加 64 位十六进制",
            ));
        };
        Ok(ResolvedCitizenAccount { account_id })
    }

    fn citizen_archive_hash(record: &CitizenRecord) -> String {
        let value = serde_json::json!({
            "cidNumber": record.cid_number,
            "passportNo": record.passport_no,
            "familyName": record.family_name,
            "givenName": record.given_name,
            "citizenSex": record.citizen_sex,
            "citizenBirthDate": record.citizen_birth_date,
            "provinceCode": record.province_code,
            "cityCode": record.city_code,
            "townCode": record.town_code,
            "birthProvinceCode": record.birth_province_code,
            "birthCityCode": record.birth_city_code,
            "birthTownCode": record.birth_town_code,
            "passportValidFrom": record.passport_valid_from,
            "passportValidUntil": record.passport_valid_until,
            "votingEligible": record.voting_eligible,
        });
        let mut hasher = Sha256::new();
        hasher.update(value.to_string().as_bytes());
        format!("0x{}", hex::encode(hasher.finalize()))
    }

    /// 注册局本地数据库扩展；复用平台连接，原SQL与事务顺序保持。 / The local database of the registry is expanded; the platform connection is reused, and the original SQL and transaction order are maintained.
    pub(crate) trait CitizenQueries {
        fn find_citizen_by_account_id(&self, account_id: &str)
            -> Result<Option<CitizenRecord>, String>;
    }

    impl CitizenQueries for Db {
        /// 按账户 ID 查公民档案。仅已完成账户绑定的公民会命中本查询。 / Check the citizen file by account ID. Only citizens who have completed account binding will hit this inquiry.
        fn find_citizen_by_account_id(
            &self,
            account_id: &str,
        ) -> Result<Option<CitizenRecord>, String> {
            let account_id = account_id.trim().to_string();
            if account_id.is_empty() {
                return Ok(None);
            }
            self.with_client(move |conn| {
                let row = conn
                    .read_optional(
                        nodeon::sql::citizens::FIND_CITIZEN_BY_ACCOUNT_ID_SELECT,
                        &[&account_id],
                    )
                    .map_err(|e| format!("query citizen failed: {e}"))?;
                Ok(row.as_ref().map(citizen_record_from_row))
            })
        }
    }

    fn citizen_status_from_db(status: &str) -> CitizenStatus {
        match status {
            "NORMAL" => CitizenStatus::Normal,
            _ => CitizenStatus::Revoked,
        }
    }

    pub(crate) fn check_binding_observation(
        current: &CitizenRecord,
        height: Option<i64>,
        hash: Option<&str>,
        account: Option<&str>,
    ) -> Result<(), String> {
        if current.binding_block_number > height
            || (current.binding_block_number.is_some() && current.binding_block_number == height
                && (current.binding_block_hash.as_deref() != hash || current.account_id.as_deref() != account))
        {
            return Err(format!("CID {} finalized binding checkpoint conflict", current.cid_number));
        }
        Ok(())
    }

    pub(crate) fn citizen_record_from_row(row: &postgres::Row) -> CitizenRecord {
        let id: i64 = row.get(0);
        CitizenRecord {
            id: u64::try_from(id).unwrap_or(0),
            cid_number: row.get(1),
            passport_no: row.get(2),
            family_name: row.get(3),
            given_name: row.get(4),
            citizen_sex: row.get(5),
            citizen_birth_date: row.get(6),
            account_id: row.get(7),
            binding_block_number: row.get(8),
            binding_block_hash: row.get(9),
            citizen_status: citizen_status_from_db(row.get::<_, String>(10).as_str()),
            voting_eligible: row.get(11),
            passport_valid_from: row.get(12),
            passport_valid_until: row.get(13),
            status_updated_at: row.get(14),
            province_code: row.get(15),
            city_code: row.get(16),
            town_code: row.get(17),
            birth_province_code: row.get(18),
            birth_city_code: row.get(19),
            birth_town_code: row.get(20),
            archive_hash: row.get(21),
            onchain_tx_hash: row.get(22),
            onchain_block_number: row.get(23),
            onchain_at: row.get(24),
            creator_account_id: row.get(25),
            created_at: row.get(26),
            updater_account_id: row.get(27),
            updated_at: row.get(28),
        }
    }

    // ───────────────── 公民资料编辑 ───────────────── / ─────────────── Civil Information Editing ─────────────
    //
    // 字段可变性按"现实是否可变"定死: / Field variability is determined by "whether reality is variable":
    //   可变:姓、名、居住市、居住镇(人会改名、会搬家)、选举资格。 / Variable: surname, first name, city of residence, town of residence (people will change names and move), election qualifications.
    //   不可变:性别、出生日期、出生省/市/镇、护照号——出生时空/身份唯一号现实不可变; / Immutable: gender, date of birth, province/city/town of birth, passport number - birth time and space/identity unique number reality is immutable;
    //           一经初始化保存即永久锁定(创世/待补公民现存为空时才允许初始化)。 / Once it is initialized and saved, it will be permanently pinned (it is only allowed to be initialized when the existing citizen of Genesis/to be replenished is empty).
    //   固定不动:居住省(= CID 省 = 分区键)、公民 CID(主键)。跨省居住迁移属"跨地区", / Fixed: residential province (= CID province = partition key), citizen CID (main key). Cross-provincial residential migration belongs to "cross-regional",
    //           涉及分区迁移与注册局交接,本入口暂不做,后续单独处理。 / It involves the transfer of subdivisions and the handover of the registry. This entrance will not be done for the time being, and it will be handled separately in the future.

    /// 编辑公民资料输入。 / Edit the input of citizen information.
    ///
    /// 服务端在资料事务内签发护照号码并计算有效期。 / The server assigns passport numbers and validity within the profile transaction.
    /// 居住省与身份 CID 不在本入口变更。 / The province of residence and identity CID will not be changed at this entrance.
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    #[serde(rename_all = "camelCase")]
    pub(crate) struct AdminEditCitizenInput {
        pub(crate) actor_role_code: Option<String>,
        pub(crate) province_name: Option<String>,
        // ── 可变:姓名与居住市镇 ── / ── Variable: name and town of residence ──
        #[serde(default)]
        pub(crate) family_name: String,
        #[serde(default)]
        pub(crate) given_name: String,
        /// 居住市(限本省内改;跨省不在本入口)。 / The city of residence (limited to the change within the province; cross-provincial is not at this entrance).
        #[serde(default)]
        pub(crate) city_code: String,
        /// 居住镇。 / Live in the town.
        #[serde(default)]
        pub(crate) town_code: String,
        #[serde(default)]
        pub(crate) voting_eligible: bool,
        // ── 不可变:现存为空可初始化,一经保存即锁定 ── / ── Immmatable: Existing is empty and can be initialized, and once saved, it will be pinned ──
        #[serde(default)]
        pub(crate) citizen_sex: String,
        #[serde(default)]
        pub(crate) citizen_birth_date: String,
        #[serde(default)]
        pub(crate) birth_province_code: String,
        #[serde(default)]
        pub(crate) birth_city_code: String,
        #[serde(default)]
        pub(crate) birth_town_code: String,
    }

    /// 不可变字段规则:现存非空即锁定——入参为空或与现存一致则保持,试图改成不同值则 Err。 / Immatable field rules: if the existing one is not empty, that is, pinned - if the input parameter is empty or consistent with the existing one, it is maintained, and if it tries to change to a different value, it is Err.
    /// 现存为空则用入参初始化(初始化保存成功后即受锁定)。 / If the existing one is empty, it will be initialized with the input parameter (it will be pinned after the initialization is saved successfully).
    fn lock_immutable(field: &str, existing: &str, incoming: &str) -> Result<String, String> {
        let existing = existing.trim();
        let incoming = incoming.trim();
        if existing.is_empty() {
            Ok(incoming.to_string())
        } else if incoming.is_empty() || incoming == existing {
            Ok(existing.to_string())
        } else {
            Err(format!("{field}一经确认不可修改"))
        }
    }

    /// 锁定后的不可变身份字段(现存优先,空则用入参初始化)。姓名不在此列(可变)。 / The immutable identity field after pinned (existing priority, empty is initialized with input parameters). The name is not in this column (variable).
    #[derive(Debug)]
    pub(crate) struct LockedIdentity {
        pub(crate) citizen_sex: String,
        pub(crate) citizen_birth_date: String,
        pub(crate) birth_province_code: String,
        pub(crate) birth_city_code: String,
        pub(crate) birth_town_code: String,
    }

    /// 逐字段套用不可变锁,产出最终不可变身份字段;任一字段试图改动已确认值即整体拒绝。 / Apply the immutable lock field by field, and output the final immutable identity field; if any field tries to change the confirmed value, it is rejected as a whole.
    pub(crate) fn resolve_locked_identity(
        existing: &CitizenRecord,
        input: &AdminEditCitizenInput,
    ) -> Result<LockedIdentity, String> {
        Ok(LockedIdentity {
            citizen_sex: lock_immutable("性别", &existing.citizen_sex, &input.citizen_sex)?,
            citizen_birth_date: lock_immutable(
                "出生日期",
                &existing.citizen_birth_date,
                &input.citizen_birth_date,
            )?,
            birth_province_code: lock_immutable(
                "出生省",
                &existing.birth_province_code,
                &input.birth_province_code,
            )?,
            birth_city_code: lock_immutable(
                "出生市",
                &existing.birth_city_code,
                &input.birth_city_code,
            )?,
            birth_town_code: lock_immutable(
                "出生镇",
                &existing.birth_town_code,
                &input.birth_town_code,
            )?,
        })
    }

    /// 校验最终字段:不可变字段只校验已填部分的格式(允许分批补全);居住市镇按固定 / Check the final field: the immutable field only checks the format of the filled part (allows to be completed in batches); the municipality of residence is fixed
    /// 居住省(existing.province_code)校验行政区归属;选举资格开启必须年满投票年龄。 / The province of residence (existing.province_code) checks the attribution of the administrative region; the election qualification must be the voting age.
    fn validate_locked_identity(
        existing: &CitizenRecord,
        locked: &LockedIdentity,
        voting_eligible: bool,
        residence_city_code: &str,
        residence_town_code: &str,
    ) -> Result<(), String> {
        if !locked.citizen_sex.is_empty()
            && locked.citizen_sex != "MALE"
            && locked.citizen_sex != "FEMALE"
        {
            return Err("性别取值非法".to_string());
        }
        let today = Utc::now().date_naive();
        let birth_date = if locked.citizen_birth_date.is_empty() {
            None
        } else {
            let parsed = NaiveDate::parse_from_str(locked.citizen_birth_date.as_str(), "%Y-%m-%d")
                .map_err(|_| "出生日期格式非法".to_string())?;
            if parsed > today {
                return Err("出生日期不能晚于今天".to_string());
            }
            Some(parsed)
        };
        // 出生地三段:要么全空,要么三段齐全且是合法行政区三元组。 / Three sections of the place of birth: either fully empty, or the three sections are complete and legal administrative divisions.
        let birth_filled = [
            &locked.birth_province_code,
            &locked.birth_city_code,
            &locked.birth_town_code,
        ]
        .iter()
        .filter(|v| !v.is_empty())
        .count();
        if birth_filled != 0 {
            if birth_filled != 3 {
                return Err("出生地必须省市镇一并填写".to_string());
            }
            let ok = nodeon::cid::china::area_name_by_codes(
                locked.birth_province_code.as_str(),
                Some(locked.birth_city_code.as_str()),
                Some(locked.birth_town_code.as_str()),
            )
            .map(|(p, c, t)| !p.is_empty() && c.is_some() && t.is_some())
            .unwrap_or(false);
            if !ok {
                return Err("未知的出生省市镇代码".to_string());
            }
        }
        // 居住地:省固定(existing.province_code),市/镇可变但须归属该省。填了镇必先有市。 / Place of residence: fixed province (existing.province_code), the city/town can be changed but must belong to the province. If you fill in the town, there must be a city first.
        let residence_city = residence_city_code.trim();
        let residence_town = residence_town_code.trim();
        if !residence_town.is_empty() && residence_city.is_empty() {
            return Err("填写居住镇前必须先选居住市".to_string());
        }
        if !residence_city.is_empty() {
            let town_arg = (!residence_town.is_empty()).then_some(residence_town);
            let (city_ok, town_ok) = nodeon::cid::china::area_name_by_codes(
                existing.province_code.as_str(),
                Some(residence_city),
                town_arg,
            )
            .map(|(_, c, t)| (c.is_some(), t.is_some()))
            .unwrap_or((false, false));
            if !city_ok {
                return Err("未知的居住市代码".to_string());
            }
            if town_arg.is_some() && !town_ok {
                return Err("未知的居住镇代码".to_string());
            }
        }
        if voting_eligible {
            match birth_date {
                Some(birth) if is_voting_age_at(today, birth) => {}
                Some(_) => return Err("未满16周岁不能设置选举资格".to_string()),
                None => return Err("设置选举资格前必须先填写出生日期".to_string()),
            }
        }
        Ok(())
    }

    struct ValidatedCitizenEdit {
        family_name: String,
        given_name: String,
        city: String,
        town: String,
        locked: LockedIdentity,
    }

    fn validate_citizen_edit(existing: &CitizenRecord, input: &AdminEditCitizenInput) -> Result<ValidatedCitizenEdit, String> {
        let family_name = input.family_name.trim().to_string();
        let given_name = input.given_name.trim().to_string();
        if family_name.is_empty() || given_name.is_empty() {
            return Err("姓名不能为空".into());
        }
        let provided_or_existing = |provided: &str, existing: &str| {
            if provided.trim().is_empty() { existing.to_string() } else { provided.trim().to_string() }
        };
        let city = provided_or_existing(&input.city_code, &existing.city_code);
        let town = provided_or_existing(&input.town_code, &existing.town_code);
        let locked = resolve_locked_identity(existing, input)?;
        validate_locked_identity(existing, &locked, input.voting_eligible, &city, &town)?;
        Ok(ValidatedCitizenEdit { family_name, given_name, city, town, locked })
    }

    async fn prepare_first_archive(
        state: &nodeon::AppState,
        ctx: &nodeon::authentication::login::AdminAuthContext,
        cid: &str,
        actor_role_code: Option<&str>,
        province_name: Option<&str>,
    ) -> Result<(nodeon::authentication::login::AdminAuthContext, ValidatedCitizenInput, FinalizedCitizenIdentity), axum::response::Response> {
        let ctx = super::authorization::select_citizen_occupy_role(
            state, ctx, actor_role_code,
        ).await?;
        let Some(canonical) = nodeon::cid::canonical_person_search_cid(cid) else {
            return Err(api_error(StatusCode::BAD_REQUEST, 1001, "请输入完整的身份CID号"));
        };
        if cid != canonical {
            return Err(api_error(StatusCode::BAD_REQUEST, 1001, "身份CID号格式有误"));
        }
        let snapshot = nodeon::chain_identity::read_finalized_citizen_identity(cid).await.map_err(|error| {
            tracing::warn!(%error, "read finalized CID for first archive failed");
            api_error(StatusCode::BAD_GATEWAY, 2004, "链上CID读取失败")
        })?;
        if snapshot.active_binding().is_none()
            || !snapshot.registrar_cid_number.as_deref().is_some_and(|registry|
                entitybase::roles::registry_can_handle_person(ctx.institution_cid_number.as_bytes(), registry, crate::citizens::chain_identity::is_first_identity(&snapshot)))
        {
            return Err(api_error(StatusCode::FORBIDDEN, 1003, "该 CID 无法由本局建档"));
        }
        let profile = super::chain_identity::ChainCitizenProfile::from_snapshot(&snapshot);
        let known_province = profile.province_code.as_deref().and_then(|code|
            nodeon::cid::china::area_name_by_codes(code, None, None).map(|(name, _, _)| name));
        let mut validated = validate_citizen_input(&ctx, &AdminCreateCitizenInput {
            province_name: known_province.map(str::to_owned).or_else(|| province_name.map(str::to_owned)),
            cid_type: cid[6..10].to_string(),
            account_ids: None,
            actor_role_code: None,
        })?;
        if profile.province_code.as_ref().is_some_and(|province| *province != validated.province_code) {
            return Err(api_error(StatusCode::FORBIDDEN, 1003, "链上居住省不在本次办理岗位范围内"));
        }
        if let Some(city) = profile.city_code {
            if !validated.city_code.is_empty() && city != validated.city_code {
                return Err(api_error(StatusCode::FORBIDDEN, 1003, "链上居住市不在本次办理岗位范围内"));
            }
            validated.city_code = city;
        }
        validated.town_code = profile.town_code.unwrap_or_default();
        validated.citizen_birth_date = profile.citizen_birth_date.unwrap_or_default();
        validated.citizen_sex = profile.citizen_sex.unwrap_or_default();
        validated.birth_province_code = profile.birth_province_code.unwrap_or_default();
        validated.birth_city_code = profile.birth_city_code.unwrap_or_default();
        validated.birth_town_code = profile.birth_town_code.unwrap_or_default();
        Ok((ctx, validated, snapshot))
    }

    /// 编辑公民资料端点:注册局补齐/更新本地公民档案。 / Edit the end point of citizen information: the registry completes/updates the local citizen files.
    ///
    /// 可变:姓、名、居住市、居住镇、选举资格。不可变(初始化后锁定):性别、出生日期、 / Variable: surname, first name, city of residence, town of residence, election qualification. Immutable (pinned after initialization): gender, date of birth,
    /// 出生地;护照号与有效期由服务端在出生日期就绪时确定性签发一次。居住省(CID 省/分区键) / Place of birth; the passport number and validity period shall be issued by the server once when the date of birth is ready. Province of residence (CID province/partition key)
    /// 与 CID 不变;链下正本(创建人、created_at)、链上承诺(onchain_*)、账户与状态一律保留。 / Remain unchanged with CID; the original under the chain (creator, created_at), on-chain commitment (onchain_*), account and status are all retained.
    pub(crate) async fn admin_update_citizen(
        axum::extract::State(state): axum::extract::State<nodeon::AppState>,
        headers: HeaderMap,
        axum::extract::Path(cid_number): axum::extract::Path<String>,
        axum::Json(input): axum::Json<AdminEditCitizenInput>,
    ) -> axum::response::Response {
        use axum::response::IntoResponse;
        let ctx = match require_admin_any(&state, &headers) {
            Ok(v) => v,
            Err(resp) => return resp,
        };
        let first_archive = match state.db.find_citizen_by_cid(cid_number.as_str()) {
            Ok(Some(record)) => {
                if let Err(response) = crate::citizens::chain_identity::require_citizen_registrar(&ctx, &cid_number, true).await {
                    return response;
                }
                if let Err(response) = crate::citizens::chain_identity::ensure_record_in_admin_scope(&ctx, &record) {
                    return response;
                }
                if let Err(message) = validate_citizen_edit(&record, &input) {
                    return api_error(StatusCode::BAD_REQUEST, 1001, &message);
                }
                None
            }
            Ok(None) => match prepare_first_archive(&state, &ctx, &cid_number, input.actor_role_code.as_deref(), input.province_name.as_deref()).await {
                Ok(archive) => Some(archive),
                Err(response) => return response,
            },
            Err(err) => {
                tracing::error!(error = %err, "query citizen for edit failed");
                return nodeon::api_error(StatusCode::INTERNAL_SERVER_ERROR, 1004, "公民档案查询失败");
            }
        };
        let (ctx, initial) = match first_archive {
            Some((actor, fields, snapshot)) => (actor, Some((fields, snapshot))),
            None => (ctx, None),
        };

        // 本地档案编辑只消费一次 Passkey，早于护照分配和任何业务写入。 / Local file editing only consumes Passkey once, which is earlier than passport assignment and any business writing.
        let passkey = match nodeon::authentication::passkey::require_passkey_assertion(
            &state,
            &headers,
            &ctx.account_id,
        ) {
            Ok(proof) => proof,
            Err(response) => return response,
        };
        // 网络鉴权已经结束；在同一事务内重新读取档案、校验锁定字段并签发护照。 / Network authentication has been completed; re-read the file, check the pinned field and issue the passport in the same transaction.
        let updated = match state.db.with_client(|conn| {
            apply_citizen_edit_conn(conn, &ctx, passkey.binding_id(), &cid_number, &input, initial.as_ref())
        }) {
            Ok(Ok(record)) => record,
            Ok(Err(response)) => return response,
            Err(err) => {
                tracing::error!(error = %err, "citizen edit transaction failed");
                return nodeon::api_error(StatusCode::INTERNAL_SERVER_ERROR, 1004, "公民档案更新失败");
            }
        };
        axum::Json(ApiResponse {
            code: 0,
            message: "ok".to_string(),
            data: crate::citizens::model::citizen_row_from_record(&updated),
        })
        .into_response()
    }

    /// 绑定 -> CID -> 计数器的固定锁顺序；锁后再次校验，避免并发初始化覆盖不可变字段。 / Binding -> CID -> The fixed lock order of the counter; check again after locking to avoid concurrent initialization overwriting the immutable field.
    fn apply_citizen_edit_conn(
        conn: &mut postgres::Client,
        ctx: &nodeon::authentication::login::AdminAuthContext,
        expected_binding_id: &str,
        cid: &str,
        input: &AdminEditCitizenInput,
        initial: Option<&(ValidatedCitizenInput, FinalizedCitizenIdentity)>,
    ) -> Result<Result<CitizenRecord, axum::response::Response>, String> {
        let mut tx = conn
            .begin()
            .map_err(|e| format!("begin citizen edit failed: {e}"))?;
        nodeon::authentication::repo::lock_node_binding_conn(&mut tx)?;
        let binding = nodeon::authentication::repo::get_active_node_binding_conn(&mut tx)?;
        if !binding.is_some_and(|binding| {
            binding.binding_id == expected_binding_id
                && binding.institution_cid_number == ctx.institution_cid_number
                && binding.institution_code == ctx.institution_code
        }) {
            return Ok(Err(nodeon::api_error(
                StatusCode::CONFLICT,
                1005,
                "节点绑定已改变，请重新登录",
            )));
        }
        Db::lock_citizen_conn(&mut tx, cid)?;
        let existing = match Db::find_citizen_by_cid_conn(&mut tx, cid)? {
            Some(record) => record,
            None => match initial {
                Some((fields, snapshot)) => persist_citizen_record(&mut tx, &ctx.account_id, fields, cid, "", snapshot)?,
                None => return Ok(Err(api_error(StatusCode::NOT_FOUND, 1004, "公民档案不存在"))),
            },
        };
        if let Err(response) =
            crate::citizens::chain_identity::ensure_record_in_admin_scope(ctx, &existing)
        {
            return Ok(Err(response));
        }
        let ValidatedCitizenEdit { family_name, given_name, city, town, locked } =
            match validate_citizen_edit(&existing, input) {
                Ok(validated) => validated,
                Err(message) => return Ok(Err(api_error(StatusCode::BAD_REQUEST, 1001, &message))),
            };
        let now = Utc::now();
        let mut updated = existing;
        updated.family_name = family_name;
        updated.given_name = given_name;
        updated.city_code = city;
        updated.town_code = town;
        updated.voting_eligible = input.voting_eligible;
        updated.citizen_sex = locked.citizen_sex;
        updated.citizen_birth_date = locked.citizen_birth_date;
        updated.birth_province_code = locked.birth_province_code;
        updated.birth_city_code = locked.birth_city_code;
        updated.birth_town_code = locked.birth_town_code;
        let resident = updated.cid_number.split('-').nth(1)
            .is_some_and(|segment| segment.starts_with("NATP"));
        if resident {
            updated.voting_eligible = false;
        }
        if !resident && updated.passport_no.trim().is_empty() && !updated.citizen_birth_date.is_empty() {
            let birth = NaiveDate::parse_from_str(&updated.citizen_birth_date, "%Y-%m-%d")
                .map_err(|_| "validated birth date became invalid")?;
            updated.passport_no = generate_passport_no_with_retry(
                &mut tx,
                &updated.province_code,
                &updated.city_code,
                &updated.cid_number,
            )?;
            updated.passport_valid_from = passport_valid_from(now);
            updated.passport_valid_until =
                passport_valid_until(now, passport_validity_years(now, birth));
        }
        updated.status_updated_at = Some(now.timestamp());
        updated.updated_at = now;
        updated.archive_hash = Some(citizen_archive_hash(&updated));
        Db::upsert_target_citizen_rows(&mut tx, &updated)?;
        let saved = Db::find_citizen_by_cid_conn(&mut tx, cid)?.ok_or("saved citizen row missing")?;
        tx.commit()
            .map_err(|e| format!("commit citizen edit failed: {e}"))?;
        Ok(Ok(saved))
    }

    #[cfg(test)]
    #[allow(clippy::expect_used, clippy::unwrap_used)]
    mod edit_tests {
        registry_citizens_tests!(citizens_admin_entry_edit_tests);
    }

    // 公民专属数据库操作，原SQL与锁顺序保持。 / Citizens' exclusive database operation, the original SQL and lock order are maintained.
    /// 注册局本地数据库扩展；复用平台连接，原SQL与事务顺序保持。 / The local database of the registry is expanded; the platform connection is reused, and the original SQL and transaction order are maintained.
    pub(crate) trait CitizenWrites {
        fn upsert_citizen_row(&self, record: &CitizenRecord) -> Result<u64, String>;
        fn upsert_target_citizen_rows(
            conn: &mut impl postgres::GenericClient,
            record: &CitizenRecord,
        ) -> Result<u64, String>;
        fn lock_citizen_conn(conn: &mut impl postgres::GenericClient, cid: &str) -> Result<(), String>;
        fn allocate_citizen_id_conn(conn: &mut impl postgres::GenericClient) -> Result<i64, String>;
        fn list_citizens_page(
            &self,
            cid_number: &str,
            province_codes: Option<Vec<&'static str>>,
            city_code: Option<&str>,
            town_code: Option<&str>,
            cursor: Option<&str>,
            page_size: usize,
            owned: Option<Vec<String>>,
        ) -> Result<PageResult<CitizenRow>, String>;
    }

    impl CitizenWrites for Db {
        fn upsert_citizen_row(&self, record: &CitizenRecord) -> Result<u64, String> {
            let record = record.clone();
            self.with_client(move |conn| {
                let mut tx = conn
                    .begin()
                    .map_err(|e| format!("begin citizen write failed: {e}"))?;
                // 固定锁顺序：绑定 -> CID -> ID 计数器，与批量实体投影一致。 / Fixed lock order: binding -> CID -> ID counter, consistent with batch entity projection.
                nodeon::authentication::repo::lock_node_binding_conn(&mut tx)?;
                let id = Self::upsert_target_citizen_rows(&mut tx, &record)?;
                tx.commit()
                    .map_err(|e| format!("commit citizen write failed: {e}"))?;
                Ok(id)
            })
        }
        fn upsert_target_citizen_rows(
            conn: &mut impl postgres::GenericClient,
            record: &CitizenRecord,
        ) -> Result<u64, String> {
            let cid_number = record.cid_number.trim().to_string();
            if cid_number.is_empty() {
                return Err("citizen cid_number is required".to_string());
            }
            let province_code = record.province_code.trim().to_string();
            let city_code = record.city_code.trim().to_string();
            // 省码是分区键必填;市码可空(省级 FRG 注册局无市;匿名占号归办理注册局省分区)。 / The provincial code is required for the subdivision key; the city code can be empty (the provincial FRG registration bureau has no city; the anonymous account belongs to the provincial subdivision of the registration bureau).
            if province_code.is_empty() {
                return Err("citizen province_code is required".to_string());
            }
            let status = if matches!(record.computed_identity_status(), CitizenStatus::Normal) {
                "ACTIVE"
            } else {
                "REVOKED"
            };
            let citizen_status = citizen_status_text(&record.citizen_status);
            // 所有新增入口共用原子计数器；同一 CID 在同一事务中串行，既有 ID 永不改写。 / All new entrances share an atomic counter; the same CID is serialised in the same transaction, and the existing ID is never rewritten.
            Self::lock_citizen_conn(conn, &cid_number)?;
            // 更新其他表之前先拒绝旧块和同高度冲突，确保事务无副作用。
            if let Some(current) = Self::find_citizen_by_cid_conn(conn, &cid_number)? {
                check_binding_observation(
                    &current, record.binding_block_number, record.binding_block_hash.as_deref(),
                    record.account_id.as_deref(),
                )?;
            }
            let existing_id = conn
                .read_optional(
                    nodeon::sql::citizens::UPSERT_TARGET_CITIZEN_ROWS_SELECT,
                    &[&cid_number],
                )
                .map_err(|e| format!("read citizen id failed: {e}"))?
                .and_then(|row| row.get::<_, Option<i64>>(0))
                .filter(|id| *id > 0);
            let id = match existing_id {
                Some(id) => id,
                None => Self::allocate_citizen_id_conn(conn)?,
            };
            Self::upsert_target_id_row(
                conn,
                cid_number.as_str(),
                "CITIZEN",
                province_code.as_str(),
                Some(city_code.as_str()),
            )?;
            Self::delete_target_rows_outside_scope(
                conn,
                "subject",
                cid_number.as_str(),
                province_code.as_str(),
            )?;
            Self::delete_target_rows_outside_scope(
                conn,
                "citizen",
                cid_number.as_str(),
                province_code.as_str(),
            )?;
            conn.write_rows(
                nodeon::sql::citizens::UPSERT_TARGET_CITIZEN_ROWS_INSERT,
                &[
                    &cid_number,
                    &province_code,
                    &city_code,
                    &status,
                    &record.created_at,
                ],
            )
            .map_err(|e| format!("upsert citizen subject failed: {e}"))?;
            let written = conn
                .write_rows(
                    nodeon::sql::citizens::UPSERT_TARGET_CITIZEN_ROWS_INSERT_2,
                    &[
                        &cid_number,
                        &record.passport_no,
                        &record.family_name,
                        &record.given_name,
                        &record.citizen_sex,
                        &record.citizen_birth_date,
                        &province_code,
                        &city_code,
                        &id,
                        &record.account_id,
                        &record.binding_block_number,
                        &record.binding_block_hash,
                        &citizen_status,
                        &record.voting_eligible,
                        &record.passport_valid_from,
                        &record.passport_valid_until,
                        &record.status_updated_at,
                        &record.town_code,
                        &record.birth_province_code,
                        &record.birth_city_code,
                        &record.birth_town_code,
                        &record.archive_hash,
                        &record.onchain_tx_hash,
                        &record.onchain_block_number,
                        &record.onchain_at,
                        &record.creator_account_id,
                        &record.created_at,
                        &record.updater_account_id,
                        &record.updated_at,
                    ],
                )
                .map_err(|e| format!("upsert citizens failed: {e}"))?;
            if written != 1 {
                return Err("citizen write did not update exactly one row".to_string());
            }
            // 匿名占号无护照(护照随详情页完善出生日期时一次性签发)→ 空护照号不登记 passport_numbers, / Anonymous account without passport (passport is issued at one time when the date of birth is completed on the details page) → Empty passport number is not registered passport_numbers,
            // 否则多条匿名记录会在 passport_no='' 主键冲突。 / Otherwise, multiple anonymous records will conflict with the primary key in passport_no=''.
            if !record.passport_no.trim().is_empty() {
                conn.write_rows(
                    nodeon::sql::citizens::UPSERT_TARGET_CITIZEN_ROWS_INSERT_3,
                    &[
                        &record.passport_no,
                        &cid_number,
                        &province_code,
                        &city_code,
                        &record.created_at,
                    ],
                )
                .map_err(|e| format!("upsert passport number failed: {e}"))?;
            }
            Ok(id as u64)
        }
        fn lock_citizen_conn(conn: &mut impl postgres::GenericClient, cid: &str) -> Result<(), String> {
            let key = format!("onstate-citizen:{cid}");
            conn.read_one(
                nodeon::sql::citizens::LOCK_CITIZEN_CONN_SELECT,
                &[&key],
            )
            .map_err(|e| format!("lock citizen failed: {e}"))?;
            Ok(())
        }
        fn allocate_citizen_id_conn(conn: &mut impl postgres::GenericClient) -> Result<i64, String> {
            if conn
                .read_optional(
                    nodeon::sql::citizens::ALLOCATE_CITIZEN_ID_CONN_SELECT,
                    &[],
                )
                .map_err(|e| format!("read citizen id counter failed: {e}"))?
                .is_none()
            {
                conn.write_rows(nodeon::sql::citizens::ALLOCATE_CITIZEN_ID_CONN_INSERT, &[])
                    .map_err(|e| format!("initialize citizen id counter failed: {e}"))?;
            }
            let row = conn.read_optional(nodeon::sql::citizens::ALLOCATE_CITIZEN_ID_CONN_UPDATE, &[])
                .map_err(|e| format!("allocate citizen id failed: {e}"))?
                .ok_or_else(|| "citizen id capacity exhausted or counter invalid".to_string())?;
            Ok(row.get(0))
        }

        fn list_citizens_page(
            &self,
            cid_number: &str,
            province_codes: Option<Vec<&'static str>>,
            city_code: Option<&str>,
            town_code: Option<&str>,
            cursor: Option<&str>,
            page_size: usize,
            owned: Option<Vec<String>>,
        ) -> Result<PageResult<CitizenRow>, String> {
            let cursor = decode_db_page_cursor(cursor)?;
            let cid_number = cid_number.to_owned();
            let city_code = city_code.map(str::to_string);
            let town_code = town_code.map(str::to_string);
            self.with_client(move |conn| {
                let cursor_created_at = cursor.map(|c| c.created_at);
                let cursor_id = cursor.map(|c| c.id).unwrap_or(i64::MAX);
                let fetch_limit = i64::try_from(page_size.saturating_add(1))
                    .map_err(|_| "page_size too large".to_string())?;
                let rows = conn
                    .read_rows(
                        nodeon::sql::citizens::LIST_CITIZENS_PAGE_SELECT,
                        &[
                            &province_codes,
                            &city_code,
                            &cid_number,
                            &cursor_created_at,
                            &cursor_id,
                            &fetch_limit,
                            &town_code,
                            &owned,
                        ],
                    )
                    .map_err(|e| format!("query citizens failed: {e}"))?;
                let mut output = Vec::with_capacity(rows.len());
                for row in rows {
                    let id_i64: i64 = row.get(0);
                    let record = citizen_record_from_row(&row);
                    output.push((citizen_row_from_record(&record), record.created_at, id_i64));
                }
                Ok(page_from_rows(output, page_size))
            })
        }
    }

    #[cfg(test)]
    #[allow(clippy::expect_used, clippy::unwrap_used)]
    mod citizen_id_tests {
        registry_citizens_tests!(citizens_admin_entry_citizen_id_tests);
    }

    /// 原公民投影只在所属模块执行；回写仍与会话租约及完成标记同一事务。 / The original citizen projection is only executed in the module to which it belongs; the rewriting is still the same transaction as the session lease and completion marking.
    pub(crate) async fn commit_module_projection(
        db: &Db,
        session: &nodeon::transactions::session::ChainSignSession,
        lease: &nodeon::transactions::session::SessionLease,
        finalized: &nodeon::chain_submit::FinalizedChainSubmit,
        verified_snapshot: Option<&nodeon::chain_identity::FinalizedCitizenIdentity>,
    ) -> Result<Option<serde_json::Value>, axum::response::Response> {
        use crate::citizens::occupy::{
            PURPOSE_CITIZEN_ADMIN_REBIND, PURPOSE_CITIZEN_IDENTITY_PUSH, PURPOSE_CITIZEN_OCCUPY,
            PURPOSE_CITIZEN_REVOKE,
        };
        let cid_number = session
            .context
            .get("cid_number")
            .and_then(|v| v.as_str())
            .unwrap_or_default()
            .to_string();
        let tx_hash = finalized.tx_hash.clone();
        let extra_snapshot;
        let finalized_cid_snapshot = if verified_snapshot.is_none()
            && matches!(
                session.purpose.as_str(),
                PURPOSE_CITIZEN_REVOKE | PURPOSE_CITIZEN_IDENTITY_PUSH
            ) {
            extra_snapshot = match nodeon::chain_identity::read_citizen_identity_at(
                &cid_number,
                Some(finalized.block_hash),
            )
            .await
            {
                Ok(snapshot) => snapshot,
                Err(err) => {
                    tracing::error!(error = %err, tx_hash = %tx_hash, "read finalized citizen snapshot failed");
                    return Err(api_error(
                        StatusCode::BAD_GATEWAY,
                        2004,
                        "交易已 finalized，但公民绑定快照读取失败",
                    ));
                }
            };
            Some(&extra_snapshot)
        } else {
            verified_snapshot
        };
        nodeon::transactions::handler::commit_projection(db, session, lease, &tx_hash, |tx| {
            let mut citizen_output = None;
            match session.purpose.as_str() {
                PURPOSE_CITIZEN_OCCUPY => {
                    let snapshot = finalized_cid_snapshot.ok_or("missing finalized CID snapshot")?;
                    let validated: ValidatedCitizenInput = serde_json::from_value(
                        session
                            .context
                            .get("validated")
                            .cloned()
                            .ok_or("validated citizen context missing")?,
                    )
                    .map_err(|e| e.to_string())?;
                    let record = persist_citizen_record(
                        tx,
                        &session.account_id,
                        &validated,
                        &cid_number,
                        &tx_hash,
                        snapshot,
                    )?;
                    citizen_output = Some(
                        serde_json::to_value(create_output_from_record(record))
                            .map_err(|e| e.to_string())?,
                    );
                }
                PURPOSE_CITIZEN_REVOKE => {
                    let snapshot = finalized_cid_snapshot.ok_or("missing finalized CID snapshot")?;
                    Db::mark_citizen_revoked_conn(
                        tx,
                        &cid_number,
                        &session.account_id,
                        &tx_hash,
                        snapshot.finalized_block_number,
                        &format!("0x{}", hex::encode(snapshot.finalized_block_hash)),
                    )?;
                }
                PURPOSE_CITIZEN_IDENTITY_PUSH | PURPOSE_CITIZEN_ADMIN_REBIND => {
                    let snapshot = finalized_cid_snapshot.ok_or("missing finalized CID snapshot")?;
                    if let Some(commitment) = session.context.get("real_name_archive").and_then(|v| v.as_str()) {
                        if snapshot.real_name.map(hex::encode).as_deref() != Some(commitment)
                            || snapshot.cid_status != nodeon::chain_identity::FinalizedCidStatus::Active
                            || snapshot.registrar_cid_number.as_deref()
                                != session.context.get("origin_institution_cid").and_then(|v| v.as_str()).map(str::as_bytes)
                        {
                            return Err("finalized real name result does not match the signed archive".into());
                        }
                    }
                    Db::confirm_citizen_identity_onchain_conn(
                        tx,
                        &cid_number,
                        &session.account_id,
                        &tx_hash,
                        snapshot,
                    )?;
                    if session.context.get("real_name_archive").and_then(|value| value.as_str()).is_some() {
                        crate::projection::queue_real_name(tx, &cid_number, snapshot)?;
                    }
                }
                _ => return Err("unknown chain sign purpose".into()),
            }
            Ok(citizen_output)
        })
        .map_err(|error| {
            tracing::error!(error = %error, "finalized business projection retained for recovery");
            api_error(
                StatusCode::INTERNAL_SERVER_ERROR,
                1004,
                "链上交易已完成，本地投影尚未完成，会话已保留",
            )
        })
    }

    #[cfg(test)]
    #[allow(clippy::expect_used, clippy::unwrap_used)]
    mod chain_projection_tests {
        registry_citizens_tests!(citizens_admin_entry_chain_projection_tests);
    }
}
/// 公民钱包签名与 identity 上链二维码准备入口。 / CitizenWallet signature and identity on-chain QR code preparation entrance.
pub(crate) mod chain_identity {
    //! 核对既有公民账户绑定，准备并确认身份上链所需签名。 / Check the binding of existing citizen accounts, and prepare and confirm the signatures required for identity on the chain.

    #![allow(clippy::result_large_err)]

    use onpsql::db::SqlConnection;
    use super::authorization::{resolve_operation_role, CitizenOperation};

    use axum::{
        extract::{Path, State},
        http::{HeaderMap, StatusCode},
        response::IntoResponse,
        Json,
    };
    use chrono::{Datelike, Duration, NaiveDate, Utc};
    use codec::{Compact, Encode};
    use nodeon::authentication::login::verify_admin_signature_bytes;
    use onstate::access::ensure_registry_business;
    use nodeon::chain_identity::FinalizedCitizenIdentity;
    use serde::{Deserialize, Serialize};
    use uuid::Uuid;

    use crate::citizens::admin_entry::{
        citizen_record_from_row, resolve_citizen_account, ResolvedCitizenAccount,
    };
    use crate::*;
    use nodeon::crypto::pubkey::same_account_id;

    /// 身份授权从首次签发起使用统一扫码期限。 / Identity authorization uses the shared QR window from first issuance.
    const CITIZEN_IDENTITY_AUTHORIZATION_LIFETIME_SECS: u64 =
        genesis::sign::QR_SIGN_REQUEST_LIFETIME_SECS;

    const CITIZEN_IDENTITY_PALLET_INDEX: u8 = 10;
    const REGISTER_VOTING_IDENTITY_CALL_INDEX: u8 = 0;
    const UPGRADE_TO_CANDIDATE_IDENTITY_CALL_INDEX: u8 = 1;
    const MIN_ONCHAIN_CITIZEN_AGE_YEARS: u8 = 16;

    #[derive(Clone, Copy, Deserialize, Serialize, Eq, PartialEq)]
    #[serde(rename_all = "snake_case")]
    pub(crate) enum CitizenOnchainIdentityLevel {
        Voting,
        Candidate,
        RealName,
    }

    impl CitizenOnchainIdentityLevel {
        fn as_str(self) -> &'static str {
            match self {
                CitizenOnchainIdentityLevel::Voting => "voting",
                CitizenOnchainIdentityLevel::Candidate => "candidate",
                CitizenOnchainIdentityLevel::RealName => "real_name",
            }
        }

        pub(super) fn call_index(self) -> u8 {
            match self {
                CitizenOnchainIdentityLevel::Voting => REGISTER_VOTING_IDENTITY_CALL_INDEX,
                CitizenOnchainIdentityLevel::Candidate => UPGRADE_TO_CANDIDATE_IDENTITY_CALL_INDEX,
                CitizenOnchainIdentityLevel::RealName => 12,
            }
        }
    }

    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    #[serde(rename_all = "camelCase")]
    pub(crate) struct PrepareCitizenOnchainInput {
        pub(crate) account_id: String,
        pub(crate) identity_level: CitizenOnchainIdentityLevel,
    }

    #[derive(Serialize)]
    #[serde(rename_all = "camelCase")]
    pub(crate) struct PrepareCitizenOnchainOutput {
        pub(crate) cid_number: String,
        pub(crate) identity_level: CitizenOnchainIdentityLevel,
        pub(crate) account_id: String,
        pub(crate) payload_hex: String,
        pub(crate) sign_request: String,
        pub(crate) action_label_zh: String,
        pub(crate) expires_at: i64,
    }

    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    #[serde(rename_all = "camelCase")]
    pub(crate) struct CompleteCitizenOnchainInput {
        pub(crate) account_id: String,
        pub(crate) identity_level: CitizenOnchainIdentityLevel,
        pub(crate) sign_response: String,
    }

    use crate::institutions::registration::information;

    #[derive(Deserialize)]
    #[serde(untagged)]
    pub(crate) enum PreparePersonSave {
        Details(information::DetailsDraft),
        Identity(PrepareCitizenOnchainInput),
    }

    #[derive(Deserialize)]
    #[serde(untagged)]
    pub(crate) enum CompletePersonSave {
        Details(information::DetailsReply),
        Identity(CompleteCitizenOnchainInput),
    }

    #[derive(Serialize)]
    #[serde(rename_all = "camelCase")]
    pub(crate) struct CompleteCitizenOnchainOutput {
        pub(crate) request_id: String,
        pub(crate) cid_number: String,
        pub(crate) identity_level: CitizenOnchainIdentityLevel,
        pub(crate) account_id: String,
        pub(crate) chain_action: u16,
        pub(crate) call_data_hex: String,
        pub(crate) citizen_signature: String,
        pub(crate) identity_sign_request: String,
        pub(crate) expires_at: i64,
    }

    /// 所有注册局都可查询的链上公开 CID 绑定，不包含任何链下公民档案。 / All registries can query the on-chain public CID binding, which does not contain any off-chain citizen files.
    #[derive(Default, Serialize)]
    #[serde(rename_all = "camelCase")]
    pub(super) struct ChainCitizenProfile {
        pub(super) family_name: Option<String>,
        pub(super) given_name: Option<String>,
        pub(super) citizen_sex: Option<String>,
        pub(super) citizen_birth_date: Option<String>,
        pub(super) province_code: Option<String>,
        pub(super) city_code: Option<String>,
        pub(super) town_code: Option<String>,
        pub(super) province_name: Option<String>,
        pub(super) city_name: Option<String>,
        pub(super) town_name: Option<String>,
        pub(super) birth_province_code: Option<String>,
        pub(super) birth_city_code: Option<String>,
        pub(super) birth_town_code: Option<String>,
        pub(super) birth_province_name: Option<String>,
        pub(super) birth_city_name: Option<String>,
        pub(super) birth_town_name: Option<String>,
        pub(super) passport_valid_from: Option<String>,
        pub(super) passport_valid_until: Option<String>,
    }

    impl ChainCitizenProfile {
        pub(super) fn from_snapshot(snapshot: &FinalizedCitizenIdentity) -> Self {
            fn text(bytes: &[u8]) -> Option<String> {
                core::str::from_utf8(bytes).ok().filter(|value| !value.is_empty()).map(str::to_owned)
            }
            fn date(value: u32) -> Option<String> {
                NaiveDate::from_ymd_opt((value / 10_000) as i32, value / 100 % 100, value % 100)
                    .map(|value| value.format("%Y-%m-%d").to_string())
            }
            let mut profile = Self::default();
            if let Some(voting) = &snapshot.voting {
                profile.province_code = text(&voting.residence_province_code);
                profile.city_code = text(&voting.residence_city_code);
                profile.town_code = text(&voting.residence_town_code);
                profile.passport_valid_from = date(voting.passport_valid_from);
                profile.passport_valid_until = date(voting.passport_valid_until);
            } else {
                profile.province_code = text(&snapshot.residence_province_code);
                profile.city_code = text(&snapshot.residence_city_code);
            }
            if let Some(candidate) = &snapshot.candidate {
                profile.family_name = text(&candidate.family_name);
                profile.given_name = text(&candidate.given_name);
                profile.citizen_sex = match candidate.citizen_sex {
                    0 => Some("MALE".to_string()),
                    1 => Some("FEMALE".to_string()),
                    _ => None,
                };
                profile.citizen_birth_date = date(candidate.birth_date);
                profile.birth_province_code = text(&candidate.birth_province_code);
                profile.birth_city_code = text(&candidate.birth_city_code);
                profile.birth_town_code = text(&candidate.birth_town_code);
            }
            (profile.province_name, profile.city_name, profile.town_name) =
                nodeon::citizen_region_names(profile.province_code.as_deref(), profile.city_code.as_deref(), profile.town_code.as_deref());
            (profile.birth_province_name, profile.birth_city_name, profile.birth_town_name) =
                nodeon::citizen_region_names(profile.birth_province_code.as_deref(), profile.birth_city_code.as_deref(), profile.birth_town_code.as_deref());
            profile
        }
    }

    #[derive(Serialize)]
    #[serde(rename_all = "camelCase")]
    pub(crate) struct FinalizedCitizenBindingOutput {
        pub(crate) cid_number: String,
        pub(crate) cid_status: String,
        pub(crate) binding_active: bool,
        pub(crate) account_id: Option<String>,
        pub(crate) backups: Option<[String; 2]>,

        pub(crate) supports_real_name: bool,
        pub(crate) chain_now_seconds: u64,
        pub(crate) real_name_identity: bool,
        pub(crate) voting_identity: bool,
        pub(crate) candidate_identity: bool,
        pub(crate) registrar_cid_number: Option<String>,
        pub(crate) finalized_block_number: u32,
        pub(crate) finalized_block_hash: String,
        pub(crate) genesis_hash: String,
        profile: ChainCitizenProfile,
    }

    pub(crate) async fn finalized_citizen_binding(
        State(state): State<AppState>,
        headers: HeaderMap,
        Path(cid_number): Path<String>,
    ) -> impl IntoResponse {
        let ctx = match require_admin_any(&state, &headers) {
            Ok(value) => value,
            Err(response) => return response,
        };
        if let Err(response) = ensure_registry_business(&ctx) {
            return response;
        }
        let cid_number = cid_number.trim().to_string();
        if nodeon::cid::validate_cid_number_format(cid_number.as_str()).is_err() {
            return api_error(StatusCode::BAD_REQUEST, 1001, "CID 格式错误");
        }
        let Some(view) = nodeon::authentication::login::verified_finalized_view(&headers) else {
            return api_error(StatusCode::SERVICE_UNAVAILABLE, 1503, "本次链上任职核验不可用");
        };
        let snapshot = match nodeon::chain_identity::read_citizen_identity_in_view(cid_number.as_str(), &view).await {
            Ok(value) => value,
            Err(err) => {
                tracing::error!(cid_number = %cid_number, error = %err, "read finalized citizen binding failed");
                return api_error(StatusCode::BAD_GATEWAY, 2004, "finalized 公民绑定读取失败");
            }
        };
        if snapshot.is_unoccupied() {
            return api_error(StatusCode::NOT_FOUND, 1004, "链上 CID 不存在");
        }
        // Revoked 记录可在链上保留最后账户映射供审计，但接口中的 account_id/backups 只表达 / Revoked records may retain account mappings for audit; account_id/backups only represent
        // 当前有效控制钱包；吊销后必须为空，禁止把旧账户继续展示成当前授权。 / The current effective control of the wallet; it must be empty after revocation, and it is forbidden to continue to display the old account as the current authorization.
        let active_binding = snapshot.active_binding();
        let binding_active = active_binding.is_some();
        let account_id = active_binding.map(|account_id| format!("0x{}", hex::encode(account_id)));
        let backups = if binding_active {
            snapshot.backups.map(|accounts| accounts.map(|account| format!("0x{}", hex::encode(account))))
        } else {
            None
        };
        Json(ApiResponse {
            code: 0,
            message: "ok".to_string(),
            data: FinalizedCitizenBindingOutput {
                profile: ChainCitizenProfile::from_snapshot(&snapshot),
                cid_number,
                cid_status: snapshot.cid_status.as_str().to_string(),
                binding_active,
                account_id,
                backups,

                supports_real_name: snapshot.supports_real_name,
                chain_now_seconds: snapshot.chain_now_seconds,
                real_name_identity: snapshot.real_name.is_some(),
                voting_identity: snapshot.voting.is_some(),
                candidate_identity: snapshot.candidate.is_some(),
                registrar_cid_number: snapshot
                    .registrar_cid_number
                    .map(|value| String::from_utf8_lossy(&value).into_owned()),
                finalized_block_number: snapshot.finalized_block_number,
                finalized_block_hash: format!("0x{}", hex::encode(snapshot.finalized_block_hash)),
                genesis_hash: format!("0x{}", hex::encode(snapshot.genesis_hash)),
            },
        })
        .into_response()
    }

    pub(crate) async fn prepare_citizen_onchain_signature(
        State(state): State<AppState>,
        headers: HeaderMap,
        Path(cid_number): Path<String>,
        Json(input): Json<PreparePersonSave>,
    ) -> impl IntoResponse {
        let input = match input {
            PreparePersonSave::Details(draft) => return information::prepare_details(state, headers, cid_number, false, draft).await.into_response(),
            PreparePersonSave::Identity(input) => input,
        };
        let ctx = match require_admin_any(&state, &headers) {
            Ok(v) => v,
            Err(resp) => return resp,
        };
        if let Err(resp) = ensure_registry_business(&ctx) {
            return resp;
        }
        // 本步只构造待公民签名的载荷，不产生 extrinsic、不建冷签会话，属 Session 档。 / This step only constructs the load to be signed by citizens. It does not generate extrinsic and does not build cold signature sessions. It belongs to the Session file.
        // 整个业务操作的那一次 Passkey 消费在 `complete_citizen_onchain_signature` / The Passkey consumption of the whole business operation is in `complete_citizen_onchain_signature`
        // ——即真正创建冷签会话、授权链上写的那一步，保持「一次操作一次 passkey」。 / ——That is, the step of really creating a cold-signing session and writing on the authorization chain, maintaining "one operation and one passkey".
        let citizen_account = match resolve_citizen_account(input.account_id.as_str()) {
            Ok(v) => v,
            Err(resp) => return resp,
        };
        let (actor_role_code, snapshot) = match resolve_operation_role(
            &state,
            &ctx,
            &cid_number,
            CitizenOperation::for_level(input.identity_level),
            None,
        )
        .await
        {
            Ok(value) => value,
            Err(resp) => return resp,
        };
        let record = match state.db.find_citizen_by_cid(cid_number.as_str()) {
            Ok(Some(v)) => v,
            Ok(None) => return api_error(StatusCode::NOT_FOUND, 1004, "公民档案不存在"),
            Err(err) => {
                tracing::error!(error = %err, "query citizen by cid failed");
                return api_error(StatusCode::INTERNAL_SERVER_ERROR, 1004, "公民档案查询失败");
            }
        };
        if let Err(resp) = ensure_record_in_admin_scope(&ctx, &record) {
            return resp;
        }
        let payload = match build_selected_identity_payload(
            &state, &ctx, &record, &snapshot, &citizen_account, input.identity_level,
        ) {
            Ok(payload) => payload,
            Err(response) => return response,
        };
        // 身份状态来自最终块，签发时间使用服务端时钟，空闲链也能开启签名。 / Identity state comes from the finalized block; the server clock allows signing while the chain is idle.
        let issued_at = Utc::now();
        let Some(expires_at) = chrono::DateTime::from_timestamp(
            issued_at.timestamp().saturating_add(CITIZEN_IDENTITY_AUTHORIZATION_LIFETIME_SECS as i64), 0,
        ) else {
            return api_error(StatusCode::SERVICE_UNAVAILABLE, 1005, "签名服务时钟不可用");
        };
        let authorization_expires_at = expires_at.timestamp() as u64;
        let authorization_bytes = identity_authorization_bytes(
            &snapshot.genesis_hash,
            &payload,
            snapshot.identity_version,
            authorization_expires_at,
        );
        let request_id = format!("citizen-identity-{}", Uuid::new_v4());
        let sign_request = match nodeon::qr::build_sign_request_bytes(
            request_id.as_str(),
            issued_at.timestamp(),
            expires_at.timestamp(),
            citizen_account.account_id.as_str(),
            &authorization_bytes,
            if payload.identity_level == CitizenOnchainIdentityLevel::RealName {
                nodeon::qr::action_citizen_real_name()
            } else {
                nodeon::qr::action_citizen_identity()
            },
        ) {
            Ok(v) => v,
            Err(resp) => return resp,
        };
        let operation = CitizenOnchainOperation {
            operation_id: request_id,
            registrar_account_id: ctx.account_id,
            institution_code: ctx.institution_code,
            actor_role_code: actor_role_code.clone(),
            cid_number: record.cid_number.clone(),
            citizen_account_id: citizen_account.account_id.clone(),
            identity_level: payload.identity_level.as_str().to_string(),
            payload_hex: hex::encode(&payload.payload_bytes),
            expected_identity_version: snapshot.identity_version,
            expires_at,
        };
        if let Err(err) = state.db.insert_citizen_onchain_operation(&operation) {
            tracing::error!(error = %err, "insert citizen onchain operation failed");
            return api_error(
                StatusCode::INTERNAL_SERVER_ERROR,
                1004,
                "公民签名操作落库失败",
            );
        }

        Json(ApiResponse {
            code: 0,
            message: "ok".to_string(),
            data: PrepareCitizenOnchainOutput {
                cid_number: record.cid_number,
                identity_level: payload.identity_level,
                account_id: citizen_account.account_id,
                payload_hex: format!("0x{}", hex::encode(authorization_bytes)),
                sign_request,
                action_label_zh: nodeon::qr::action_label_zh(
                    if payload.identity_level == CitizenOnchainIdentityLevel::RealName {
                        "citizen_real_name"
                    } else {
                        "citizen_identity"
                    },
                ),
                expires_at: expires_at.timestamp(),
            },
        })
        .into_response()
    }

    pub(crate) async fn complete_citizen_onchain_signature(
        State(state): State<AppState>,
        headers: HeaderMap,
        Path(cid_number): Path<String>,
        Json(input): Json<CompletePersonSave>,
    ) -> impl IntoResponse {
        let input = match input {
            CompletePersonSave::Details(reply) => return information::complete_details(state, headers, cid_number, false, reply).await.into_response(),
            CompletePersonSave::Identity(input) => input,
        };
        let ctx = match require_admin_any(&state, &headers) {
            Ok(v) => v,
            Err(resp) => return resp,
        };
        if let Err(resp) = ensure_registry_business(&ctx) {
            return resp;
        }
        // 链上写(PasskeyColdSign 档):本步凭公民回签创建管理员冷签会话，是整个 / Write on the chain (PasskeyColdSign file): This step is to create an administrator cold signature session with citizen return, which is the whole
        // 公民上链操作真正被授权的那一刻，故这里消费本次操作唯一的一次 Passkey。 / The moment the citizen's on-chain operation is really authorized, so here is the only Passkey spent on this operation.
        let passkey = match nodeon::authentication::passkey::require_passkey_assertion(
            &state,
            &headers,
            ctx.account_id.as_str(),
        ) {
            Ok(proof) => proof,
            Err(resp) => return resp,
        };
        let citizen_account = match resolve_citizen_account(input.account_id.as_str()) {
            Ok(v) => v,
            Err(resp) => return resp,
        };
        let record = match state.db.find_citizen_by_cid(cid_number.as_str()) {
            Ok(Some(v)) => v,
            Ok(None) => return api_error(StatusCode::NOT_FOUND, 1004, "公民档案不存在"),
            Err(err) => {
                tracing::error!(error = %err, "query citizen by cid failed");
                return api_error(StatusCode::INTERNAL_SERVER_ERROR, 1004, "公民档案查询失败");
            }
        };
        if let Err(resp) = ensure_record_in_admin_scope(&ctx, &record) {
            return resp;
        }
        let sign_response = match nodeon::qr::parse_sign_response(input.sign_response.as_str()) {
            Ok(v) => v,
            Err(err) => {
                let detail = format!("公民钱包签名响应无效: {err}");
                return api_error(StatusCode::BAD_REQUEST, 1001, detail.as_str());
            }
        };
        let operation_id = match sign_response
            .id
            .as_deref()
            .map(str::trim)
            .filter(|id| !id.is_empty())
        {
            Some(value) => value,
            None => return api_error(StatusCode::BAD_REQUEST, 1001, "公民签名响应缺少操作编号"),
        };
        let operation = match state.db.find_citizen_onchain_operation(operation_id) {
            Ok(Some(value)) => value,
            Ok(None) => return api_error(StatusCode::GONE, 2003, "公民签名操作不存在或已失效"),
            Err(err) => {
                tracing::error!(error = %err, "query citizen onchain operation failed");
                return api_error(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    1004,
                    "公民签名操作查询失败",
                );
            }
        };
        if operation.registrar_account_id != ctx.account_id
            || operation.institution_code != ctx.institution_code
            || operation.cid_number != cid_number
            || operation.citizen_account_id != citizen_account.account_id
            || operation.identity_level != input.identity_level.as_str()
        {
            return api_error(
                StatusCode::FORBIDDEN,
                1003,
                "公民签名响应与当前业务操作不一致",
            );
        }
        let authorization_expires_at = operation.expires_at.timestamp() as u64;
        if sign_response.expires_at != Some(operation.expires_at.timestamp()) {
            return api_error(StatusCode::GONE, 1005, "公民签名响应期限已失效，请重新发起");
        }
        // 只使用准备阶段保存在后端的岗位，不从公民回签请求取办理身份。 / Only use the posts saved in the back-end in the preparation stage, and do not take the identity from the citizen's return signature request.
        let actor_role_code = operation.actor_role_code.clone();
        let account_id = sign_response.body.account_id;
        if !same_account_id(account_id.as_str(), citizen_account.account_id.as_str()) {
            return api_error(StatusCode::FORBIDDEN, 1003, "签名钱包与录入钱包不一致");
        }
        let citizen_signature = sign_response.body.signature;
        // 身份版本与有效期取 prepare 阶段落库的值，不在此重新推算。 / The identity version and the validity period are taken from the value of the prepare stage, which is not recalculated here.
        let (_, snapshot) = match resolve_operation_role(
            &state,
            &ctx,
            &cid_number,
            CitizenOperation::for_level(input.identity_level),
            Some(&operation.actor_role_code),
        )
        .await
        {
            Ok(value) => value,
            Err(resp) => return resp,
        };
        let payload = match build_selected_identity_payload(
            &state, &ctx, &record, &snapshot, &citizen_account, input.identity_level,
        ) {
            Ok(payload) => payload,
            Err(response) => return response,
        };
        if operation.payload_hex != hex::encode(&payload.payload_bytes)
            || operation.expected_identity_version != snapshot.identity_version
        {
            return api_error(
                StatusCode::CONFLICT,
                1005,
                "公民绑定或身份资料已变化，请重新生成签名二维码",
            );
        }
        let authorization_bytes = identity_authorization_bytes(
            &snapshot.genesis_hash,
            &payload,
            operation.expected_identity_version,
            authorization_expires_at,
        );
        if !verify_citizen_identity_signature(
            citizen_account.account_id.as_str(),
            &authorization_bytes,
            citizen_signature.as_str(),
        ) {
            return api_error(
                StatusCode::UNPROCESSABLE_ENTITY,
                2004,
                "公民钱包签名校验失败",
            );
        }
        // QR_V1 的响应解析已限定 sr25519 或 ML-DSA 公钥信封格式。
        let signature_bytes = match hex::decode(citizen_signature.trim_start_matches("0x")) {
            Ok(bytes) => bytes,
            Err(_) => return api_error(StatusCode::BAD_REQUEST, 1001, "公民签名格式错误"),
        };
        let actor_cid_number = ctx.institution_cid_number.clone();
        let call = encode_citizen_identity_call(
            payload.identity_level,
            &actor_cid_number,
            actor_role_code.as_str(),
            &payload.payload_bytes,
            operation.expected_identity_version,
            authorization_expires_at,
            &signature_bytes,
        );
        let action = nodeon::institutions::chain_action_code(
            CITIZEN_IDENTITY_PALLET_INDEX,
            payload.identity_level.call_index(),
        );
        // QR 载荷 = 完整 runtime 签名载荷(与钱包解码器扩展尾规则对齐), / QR load = complete runtime signature load (aligned with the wallet decoder extension tail rule),
        // CitizenWallet 只签名一次并显示响应二维码；OnState 回扫后经 / CitizenWallet only signs once and displays the response QR code; OnState scans back through
        // /api/node/chain/submit 统一组装和提交。 / /Api/admin/chain/submit unified assembly and submission.
        let prepared =
            match nodeon::chain_submit::prepare_signing(&call, ctx.account_id.as_str()).await {
                Ok(v) => v,
                Err(err) => {
                    tracing::error!(error = %err, "prepare identity push signing failed");
                    return api_error(
                        StatusCode::BAD_GATEWAY,
                        1004,
                        "链签名载荷准备失败(链不可用)",
                    );
                }
            };
        let issued_at = Utc::now();
        let Some(expires_at) = identity_signing_deadline(issued_at, authorization_expires_at) else {
            return api_error(StatusCode::GONE, 1005, "公民签名授权已过期，请重新发起");
        };
        let request_id = format!("citizen-chain-{}", Uuid::new_v4());
        let chain_sign_request = match nodeon::qr::build_sign_request_bytes(
            request_id.as_str(),
            issued_at.timestamp(),
            expires_at.timestamp(),
            ctx.account_id.as_str(),
            &prepared.payload,
            action,
        ) {
            Ok(v) => v,
            Err(resp) => return resp,
        };
        match state.db.consume_citizen_onchain_operation(operation_id) {
            Ok(true) => {}
            Ok(false) => return api_error(StatusCode::CONFLICT, 2003, "公民签名操作已消费或已过期"),
            Err(err) => {
                tracing::error!(error = %err, "consume citizen onchain operation failed");
                return api_error(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    1004,
                    "公民签名操作消费失败",
                );
            }
        }

        let real_name_archive = payload.archive_commitment.map(hex::encode);
        let session = nodeon::transactions::session::ChainSignSession {
            request_id: request_id.clone(),
            purpose: crate::citizens::occupy::PURPOSE_CITIZEN_IDENTITY_PUSH.to_string(),
            account_id: ctx.account_id.clone(),
            call_data: call.clone(),
            nonce: prepared.nonce,
            signing_hash: prepared.signing_hash_hex.clone(),
            context: serde_json::json!({
                "cid_number": record.cid_number,
                "identity_level": payload.identity_level.as_str(),
                "real_name_archive": real_name_archive,
                "actor_role_code": actor_role_code.clone(),
                "citizen_account_id": citizen_account.account_id,
            }),
            expires_at,
            consumed_at: None,
        };
        if let Err(err) =
            state
                .db
                .insert_chain_sign_session(&session, &passkey, &ctx.institution_cid_number)
        {
            tracing::error!(error = %err, "insert identity push session failed");
            return api_error(StatusCode::INTERNAL_SERVER_ERROR, 1004, "冷签会话落库失败");
        }

        Json(ApiResponse {
            code: 0,
            message: "ok".to_string(),
            data: CompleteCitizenOnchainOutput {
                request_id,
                cid_number: record.cid_number,
                identity_level: payload.identity_level,
                account_id: citizen_account.account_id,
                chain_action: action,
                call_data_hex: format!("0x{}", hex::encode(call)),
                citizen_signature,
                identity_sign_request: chain_sign_request,
                expires_at: expires_at.timestamp(),
            },
        })
        .into_response()
    }

    fn identity_signing_deadline(
        issued_at: chrono::DateTime<Utc>,
        authorization_expires_at: u64,
    ) -> Option<chrono::DateTime<Utc>> {
        let expires = chrono::DateTime::from_timestamp(i64::try_from(authorization_expires_at).ok()?, 0)?;
        (expires > issued_at
            && expires <= issued_at + Duration::seconds(CITIZEN_IDENTITY_AUTHORIZATION_LIFETIME_SECS as i64))
            .then_some(expires)
    }

    #[cfg(test)]
    registry_citizens_tests!(citizens_signing_deadline);

    #[derive(Clone)]
    pub(crate) struct CitizenOnchainOperation {
        operation_id: String,
        registrar_account_id: String,
        institution_code: String,
        actor_role_code: String,
        cid_number: String,
        citizen_account_id: String,
        identity_level: String,
        payload_hex: String,
        /// 公民签名时链上该 CID 的身份版本。 / The identity version of the CID on the chain when the citizen signs.
        expected_identity_version: u64,
        /// 统一的二维码、数据库和链上授权截止时间。 / The deadline shared by the QR, database and on-chain authorization.
        expires_at: chrono::DateTime<Utc>,
    }

    /// 注册局本地数据库扩展；复用平台连接，原SQL与事务顺序保持。 / The local database of the registry is expanded; the platform connection is reused, and the original SQL and transaction order are maintained.
    pub(crate) trait IdentityOperations {
        fn insert_citizen_onchain_operation(
            &self,
            operation: &CitizenOnchainOperation,
        ) -> Result<(), String>;
        fn find_citizen_onchain_operation(
            &self,
            operation_id: &str,
        ) -> Result<Option<CitizenOnchainOperation>, String>;
        fn consume_citizen_onchain_operation(&self, operation_id: &str) -> Result<bool, String>;
        fn find_citizen_by_cid(&self, cid_number: &str) -> Result<Option<CitizenRecord>, String>;
        fn find_citizen_by_cid_conn(
            conn: &mut impl postgres::GenericClient,
            cid_number: &str,
        ) -> Result<Option<CitizenRecord>, String>;
    }

    impl IdentityOperations for Db {
        fn insert_citizen_onchain_operation(
            &self,
            operation: &CitizenOnchainOperation,
        ) -> Result<(), String> {
            let operation = operation.clone();
            self.with_client(move |conn| {
                conn.write_rows(nodeon::sql::citizens::INSERT_CITIZEN_ONCHAIN_OPERATION_DELETE, &[])
                    .map_err(|e| format!("delete expired citizen onchain operations failed: {e}"))?;
                conn.write_rows(
                    nodeon::sql::citizens::INSERT_CITIZEN_ONCHAIN_OPERATION_INSERT,
                    &[
                        &operation.operation_id,
                        &operation.registrar_account_id,
                        &operation.institution_code,
                        &operation.actor_role_code,
                        &operation.cid_number,
                        &operation.citizen_account_id,
                        &operation.identity_level,
                        &operation.payload_hex,
                        &(operation.expected_identity_version as i64),
                        &operation.expires_at,
                    ],
                )
                .map_err(|e| format!("insert citizen onchain operation failed: {e}"))?;
                Ok(())
            })
        }

        fn find_citizen_onchain_operation(
            &self,
            operation_id: &str,
        ) -> Result<Option<CitizenOnchainOperation>, String> {
            let operation_id = operation_id.to_string();
            self.with_client(move |conn| {
                let row = conn
                    .read_optional(
                        nodeon::sql::citizens::FIND_CITIZEN_ONCHAIN_OPERATION_SELECT,
                        &[&operation_id],
                    )
                    .map_err(|e| format!("query citizen onchain operation failed: {e}"))?;
                Ok(row.map(|row| CitizenOnchainOperation {
                    operation_id: row.get(0),
                    registrar_account_id: row.get(1),
                    institution_code: row.get(2),
                    actor_role_code: row.get(3),
                    cid_number: row.get(4),
                    citizen_account_id: row.get(5),
                    identity_level: row.get(6),
                    payload_hex: row.get(7),
                    expected_identity_version: row.get::<_, i64>(8) as u64,
                    expires_at: row.get(9),
                }))
            })
        }

        fn consume_citizen_onchain_operation(&self, operation_id: &str) -> Result<bool, String> {
            let operation_id = operation_id.to_string();
            self.with_client(move |conn| {
                conn.write_rows(
                    nodeon::sql::citizens::CONSUME_CITIZEN_ONCHAIN_OPERATION_UPDATE,
                    &[&operation_id],
                )
                .map(|count| count == 1)
                .map_err(|e| format!("consume citizen onchain operation failed: {e}"))
            })
        }

        fn find_citizen_by_cid(&self, cid_number: &str) -> Result<Option<CitizenRecord>, String> {
            let cid_number = cid_number.trim().to_string();
            if cid_number.is_empty() {
                return Ok(None);
            }
            self.with_client(move |conn| Self::find_citizen_by_cid_conn(conn, &cid_number))
        }

        fn find_citizen_by_cid_conn(
            conn: &mut impl postgres::GenericClient,
            cid_number: &str,
        ) -> Result<Option<CitizenRecord>, String> {
            if cid_number.trim().is_empty() {
                return Ok(None);
            }
            let row = conn
                .read_optional(
                    nodeon::sql::citizens::FIND_CITIZEN_BY_CID_CONN_SELECT,
                    &[&cid_number],
                )
                .map_err(|e| format!("query citizen by cid failed: {e}"))?;
            Ok(row.as_ref().map(citizen_record_from_row))
        }
    }

    struct CitizenIdentityPayloadBytes {
        /// extrinsic 的 payload 参数本体（不含防重放包装）。 / The payload parameter body of extrinsic (excluding anti-replay packaging).
        payload_bytes: Vec<u8>,
        identity_level: CitizenOnchainIdentityLevel,
        archive_commitment: Option<[u8; 32]>,
    }

    fn identity_authorization_bytes(
        genesis_hash: &[u8; 32],
        payload: &CitizenIdentityPayloadBytes,
        expected_identity_version: u64,
        expires_at: u64,
    ) -> Vec<u8> {
        let encoded = build_citizen_identity_authorization_bytes(
            genesis_hash, &payload.payload_bytes, expected_identity_version, expires_at,
        );
        if payload.identity_level == CitizenOnchainIdentityLevel::RealName {
            let mut bytes = b"CID_REAL_NAME_V1".to_vec();
            bytes.extend(encoded);
            bytes
        } else {
            encoded
        }
    }

    /// 公民签名覆盖的完整字节：`genesis_hash ++ payload ++ version ++ expires_at`； / The full byte covered by the citizen's signature: `genesis_hash ++ payload ++ version ++ expires_at`;
    /// 字段序与链端 `CitizenIdentityAuthorization` 严格一致。 / The field order is strictly consistent with the chain end `CitizenIdentityAuthorization`.
    fn build_citizen_identity_authorization_bytes(
        genesis_hash: &[u8; 32],
        payload_bytes: &[u8],
        expected_identity_version: u64,
        authorization_expires_at: u64,
    ) -> Vec<u8> {
        let mut out = Vec::with_capacity(32 + payload_bytes.len() + 16);
        out.extend_from_slice(genesis_hash);
        out.extend_from_slice(payload_bytes);
        out.extend(expected_identity_version.to_le_bytes());
        out.extend(authorization_expires_at.to_le_bytes());
        out
    }

    pub(crate) fn is_first_identity(snapshot: &nodeon::chain_identity::FinalizedCitizenIdentity) -> bool {
        snapshot.real_name.is_none() && snapshot.voting.is_none() && snapshot.candidate.is_none()
    }

    #[cfg(test)]
    tokio::task_local! {
        pub(crate) static TEST_CITIZEN_REGISTRAR: (String, FinalizedCitizenIdentity);
    }

    pub(crate) async fn require_citizen_registrar(
        ctx: &nodeon::authentication::login::AdminAuthContext,
        cid: &str,
        first_registration: bool,
    ) -> Result<(), axum::response::Response> {
        onstate::access::ensure_registry_business(ctx)?;
        let mock_snapshot: Option<FinalizedCitizenIdentity> = {
            #[cfg(test)]
            {
                TEST_CITIZEN_REGISTRAR.try_with(|(number, snapshot)| {
                    (number == cid).then(|| snapshot.clone())
                }).ok().flatten()
            }
            #[cfg(not(test))]
            {
                None
            }
        };
        let snapshot = match mock_snapshot {
            Some(snapshot) => snapshot,
            None => nodeon::chain_identity::read_finalized_citizen_identity(cid)
                .await
                .map_err(|error| {
                    tracing::warn!(%error, "read citizen registrar failed");
                    api_error(StatusCode::BAD_GATEWAY, 2004, "链上公民归属读取失败")
                })?,
        };
        if snapshot.cid_status == nodeon::chain_identity::FinalizedCidStatus::Active
            && snapshot.registrar_cid_number.as_deref().is_some_and(|registrar|
                entitybase::roles::registry_can_handle_person(
                    ctx.institution_cid_number.as_bytes(), registrar, first_registration && is_first_identity(&snapshot),
                ))
        {
            Ok(())
        } else {
            Err(api_error(StatusCode::FORBIDDEN, 1003, "该 CID 不属于本注册局办理范围"))
        }
    }

    pub(crate) fn ensure_record_in_admin_scope(
        ctx: &nodeon::authentication::login::AdminAuthContext,
        record: &CitizenRecord,
    ) -> Result<(), axum::response::Response> {
        onstate::access::ensure_registry_business(ctx)?;
        let scope = onstate::access::registry_business_scope(ctx);
        let province_name =
            nodeon::cid::china::area_name_by_codes(record.province_code.as_str(), None, None)
                .map(|(province, _, _)| province.to_string())
                .unwrap_or_default();
        let city_name = nodeon::cid::china::area_name_by_codes(
            record.province_code.as_str(),
            Some(record.city_code.as_str()),
            None,
        )
        .and_then(|(_, city, _)| city.map(str::to_string))
        .unwrap_or_default();
        if !scope.includes_province(province_name.as_str()) || !scope.includes_city(city_name.as_str())
        {
            return Err(api_error(
                StatusCode::FORBIDDEN,
                1003,
                "公民档案不在当前注册局办理范围内",
            ));
        }
        Ok(())
    }

    fn identity_payload_account(
        snapshot: &FinalizedCitizenIdentity,
        signer: &ResolvedCitizenAccount,
    ) -> Result<ResolvedCitizenAccount, axum::response::Response> {
        let conflict = || {
            api_error(
                StatusCode::CONFLICT,
                1005,
                "签名钱包已不在该公民当前绑定中，请重新选择钱包",
            )
        };
        let main = snapshot.active_binding().ok_or_else(conflict)?;
        let signer_account = parse_account_id_bytes(&signer.account_id).ok_or_else(conflict)?;
        if !(0..3).any(|slot| snapshot.account_at_slot(slot) == Some(signer_account)) {
            return Err(conflict());
        }
        // 业务载荷与首次发行仍使用主账户，二维码指向实际签名账户。
        Ok(ResolvedCitizenAccount {
            account_id: format!("0x{}", hex::encode(main)),
        })
    }

    pub(super) fn real_name_archive_commitment(
        db: &Db,
        record: &CitizenRecord,
        chain_now_seconds: u64,
    ) -> Result<[u8; 32], axum::response::Response> {
        use crate::documents::handler::CitizenDocuments;
        use crate::documents::model::required_real_name_documents;
        use sha2::{Digest, Sha256};

        let invalid = |message| api_error(StatusCode::BAD_REQUEST, 1001, message);
        let resident = record.cid_number.split('-').nth(1)
            .is_some_and(|segment| segment.starts_with("NATP"));
        if record.citizen_status != CitizenStatus::Normal
            || [
                &record.family_name, &record.given_name, &record.citizen_sex,
                &record.province_code, &record.city_code, &record.town_code,
                &record.birth_province_code, &record.birth_city_code, &record.birth_town_code,
            ].iter().any(|value| value.trim().is_empty())
        {
            return Err(invalid("请先保存完整、有效的身份档案"));
        }
        let birth = NaiveDate::parse_from_str(&record.citizen_birth_date, "%Y-%m-%d")
            .map_err(|_| invalid("请填写有效的出生日期"))?;
        let today = i64::try_from(chain_now_seconds).ok()
            .and_then(|seconds| chrono::DateTime::from_timestamp(seconds + 8 * 3600, 0))
            .ok_or_else(|| invalid("链上日期无效"))?.date_naive();
        let age = today.years_since(birth).ok_or_else(|| invalid("出生日期晚于链上日期"))?;
        let docs = db.list_citizen_documents(&record.province_code, &record.cid_number)
            .map_err(|error| {
                tracing::warn!(%error, "read real name documents failed");
                api_error(StatusCode::INTERNAL_SERVER_ERROR, 1004, "实名材料读取失败")
            })?;
        for required in required_real_name_documents(resident, age < 18) {
            if !docs.iter().any(|doc| doc.document_type == *required) {
                return Err(api_error(StatusCode::BAD_REQUEST, 1001, &format!("请上传{required}")));
            }
        }
        if !resident && record.passport_no.trim().is_empty() {
            return Err(invalid("请先保存由本局签发的护照资料"));
        }
        let archive_hash = record.archive_hash.as_deref()
            .filter(|hash| !hash.is_empty()).ok_or_else(|| invalid("请先保存身份档案"))?;
        let mut files = docs.iter().map(|doc| (&doc.document_type, &doc.file_hash)).collect::<Vec<_>>();
        files.sort_unstable();
        let canonical = serde_json::to_vec(&(archive_hash, files))
            .map_err(|_| api_error(StatusCode::INTERNAL_SERVER_ERROR, 1004, "档案承诺生成失败"))?;
        Ok(Sha256::digest(canonical).into())
    }

    fn build_selected_identity_payload(
        state: &AppState,
        ctx: &nodeon::authentication::login::AdminAuthContext,
        record: &CitizenRecord,
        snapshot: &FinalizedCitizenIdentity,
        signer: &ResolvedCitizenAccount,
        level: CitizenOnchainIdentityLevel,
    ) -> Result<CitizenIdentityPayloadBytes, axum::response::Response> {
        let main_account = identity_payload_account(snapshot, signer)?;
        if level != CitizenOnchainIdentityLevel::RealName {
            return build_citizen_identity_payload(record, &main_account, level);
        }
        let mut bytes = Vec::new();
        append_bounded_bytes(&mut bytes, record.cid_number.as_bytes(), 32, "CID")?;
        let account = parse_account_id_bytes(&signer.account_id)
            .ok_or_else(|| api_error(StatusCode::BAD_REQUEST, 1001, "签名钱包格式无效"))?;
        bytes.extend(account);
        append_bounded_bytes(&mut bytes, ctx.institution_cid_number.as_bytes(), 32, "注册局 CID")?;
        let archive_commitment = real_name_archive_commitment(&state.db, record, snapshot.chain_now_seconds)?;
        bytes.extend(archive_commitment);
        append_bounded_bytes(&mut bytes, record.province_code.as_bytes(), 16, "居住省")?;
        append_bounded_bytes(&mut bytes, record.city_code.as_bytes(), 16, "居住市")?;
        Ok(CitizenIdentityPayloadBytes {
            payload_bytes: bytes,
            identity_level: level,
            archive_commitment: Some(archive_commitment),
        })
    }

    fn build_voting_identity_payload(
        record: &CitizenRecord,
        citizen_account: &ResolvedCitizenAccount,
    ) -> Result<CitizenIdentityPayloadBytes, axum::response::Response> {
        if record.citizen_status != CitizenStatus::Normal
            || record.computed_identity_status() != CitizenStatus::Normal
        {
            return Err(api_error(
                StatusCode::BAD_REQUEST,
                1001,
                "只有有效公民档案可以推送上链",
            ));
        }
        if !record.voting_eligible {
            return Err(api_error(
                StatusCode::BAD_REQUEST,
                1001,
                "无选举资格的公民不能推送链上投票身份",
            ));
        }
        let birth_date = NaiveDate::parse_from_str(record.citizen_birth_date.as_str(), "%Y-%m-%d")
            .map_err(|_| api_error(StatusCode::BAD_REQUEST, 1001, "公民出生日期格式错误"))?;
        // BFF 侧防误推门:未满 16 周岁不推送链上身份。年龄不入链载荷,链上不存/不算年龄; / BFF side anti-mistake push door: under the age of 16 will not push the identity on the chain. Age does not enter the chain load, and does not store/count age on the chain;
        // 竞选身份的最小年龄由链端按 birth_date 复核,投票身份靠状态+护照有效期窗口判定能否投票。 / The minimum age of the campaign status is reviewed by the chain end according to birth_date, and the voting status is determined by the status + the passport validity window.
        let age = citizen_age_years(Utc::now().date_naive(), birth_date);
        if age < MIN_ONCHAIN_CITIZEN_AGE_YEARS {
            return Err(api_error(
                StatusCode::BAD_REQUEST,
                1001,
                "未满16周岁不能推送链上身份",
            ));
        }
        let account_id = parse_account_id_bytes(citizen_account.account_id.as_str())
            .ok_or_else(|| api_error(StatusCode::BAD_REQUEST, 1001, "account_id 格式错误"))?;
        let valid_from = passport_date_u32(record.passport_valid_from.as_str(), "passport_valid_from")?;
        let valid_until =
            passport_date_u32(record.passport_valid_until.as_str(), "passport_valid_until")?;

        let mut out = Vec::new();
        append_bounded_bytes(&mut out, record.cid_number.as_bytes(), 32, "cid_number")?;
        out.extend_from_slice(&account_id);
        out.extend(valid_from.to_le_bytes());
        out.extend(valid_until.to_le_bytes());
        out.push(0); // CitizenStatus::Normal
        append_bounded_bytes(
            &mut out,
            record.province_code.as_bytes(),
            16,
            "province_code",
        )?;
        append_bounded_bytes(&mut out, record.city_code.as_bytes(), 16, "city_code")?;
        append_bounded_bytes(&mut out, record.town_code.as_bytes(), 16, "town_code")?;
        Ok(CitizenIdentityPayloadBytes {
            payload_bytes: out,
            identity_level: CitizenOnchainIdentityLevel::Voting,
            archive_commitment: None,
        })
    }

    fn build_citizen_identity_payload(
        record: &CitizenRecord,
        citizen_account: &ResolvedCitizenAccount,
        identity_level: CitizenOnchainIdentityLevel,
    ) -> Result<CitizenIdentityPayloadBytes, axum::response::Response> {
        let mut payload = build_voting_identity_payload(record, citizen_account)?;
        if identity_level == CitizenOnchainIdentityLevel::Voting {
            return Ok(payload);
        }

        append_bounded_bytes(
            &mut payload.payload_bytes,
            record.birth_province_code.as_bytes(),
            16,
            "birth_province_code",
        )?;
        append_bounded_bytes(
            &mut payload.payload_bytes,
            record.birth_city_code.as_bytes(),
            16,
            "birth_city_code",
        )?;
        append_bounded_bytes(
            &mut payload.payload_bytes,
            record.birth_town_code.as_bytes(),
            16,
            "birth_town_code",
        )?;
        append_bounded_bytes(
            &mut payload.payload_bytes,
            record.family_name.trim().as_bytes(),
            128,
            "family_name",
        )?;
        append_bounded_bytes(
            &mut payload.payload_bytes,
            record.given_name.trim().as_bytes(),
            128,
            "given_name",
        )?;
        let sex = match record.citizen_sex.trim().to_ascii_uppercase().as_str() {
            "MALE" => 0,
            "FEMALE" => 1,
            _ => {
                return Err(api_error(
                    StatusCode::BAD_REQUEST,
                    1001,
                    "公民性别不能编码为参选身份",
                ));
            }
        };
        payload.payload_bytes.push(sex);
        // birth_date: u32 YYYYMMDD(LE),CandidateIdentityPayload 末字段。 / birth_date: u32 YYYYMMDD(LE), CandidateIdentityPayload last field.
        // 出生日期是注册局新增公民时必填、写入后不可修改的档案字段(citizen_birth_date), / The date of birth is a file field (citizen_birth_date) that is required and cannot be modified after writing when a new citizen in the registry.
        // 链端凭此实时计算竞选公民年龄。SCALE 布局须与链端结构体逐字节一致。 / The chain end uses this to calculate the age of campaign citizens in real time. The SCALE layout must be consistent with the chain-end structure by byte.
        let birth_date = NaiveDate::parse_from_str(record.citizen_birth_date.as_str(), "%Y-%m-%d")
            .map_err(|_| api_error(StatusCode::BAD_REQUEST, 1001, "公民出生日期格式错误"))?;
        let birth_date_u32 =
            birth_date.year() as u32 * 10_000 + birth_date.month() * 100 + birth_date.day();
        payload.payload_bytes.extend(birth_date_u32.to_le_bytes());
        payload.identity_level = CitizenOnchainIdentityLevel::Candidate;
        Ok(payload)
    }

    fn append_bounded_bytes(
        out: &mut Vec<u8>,
        bytes: &[u8],
        max_len: usize,
        field: &str,
    ) -> Result<(), axum::response::Response> {
        if bytes.is_empty() || bytes.len() > max_len {
            let detail = format!("{field} 长度不合法");
            return Err(api_error(StatusCode::BAD_REQUEST, 1001, detail.as_str()));
        }
        out.extend(Compact(bytes.len() as u32).encode());
        out.extend_from_slice(bytes);
        Ok(())
    }

    fn passport_date_u32(value: &str, field: &str) -> Result<u32, axum::response::Response> {
        let date = NaiveDate::parse_from_str(value, "%Y-%m-%d").map_err(|_| {
            let detail = format!("{field} 必须是 YYYY-MM-DD");
            api_error(StatusCode::BAD_REQUEST, 1001, detail.as_str())
        })?;
        Ok((date.year() as u32) * 10_000 + date.month() * 100 + date.day())
    }

    fn citizen_age_years(today: NaiveDate, birth_date: NaiveDate) -> u8 {
        let mut age = today.year() - birth_date.year();
        if (today.month(), today.day()) < (birth_date.month(), birth_date.day()) {
            age -= 1;
        }
        u8::try_from(age.max(0)).unwrap_or(u8::MAX)
    }

    fn verify_citizen_identity_signature(
        citizen_account_id: &str,
        payload: &[u8],
        signature_hex: &str,
    ) -> bool {
        let message =
            genesis::sign::signing_message(genesis::sign::OP_SIGN_CITIZEN_IDENTITY, payload);
        verify_admin_signature_bytes(citizen_account_id, &message, signature_hex)
    }

    pub(crate) fn active_registry_cid_number(
        state: &AppState,
    ) -> Result<String, axum::response::Response> {
        let binding = nodeon::authentication::repo::active_node_binding(&state.db).map_err(|err| {
            tracing::error!(error = %err, "query active registry binding failed");
            api_error(
                StatusCode::INTERNAL_SERVER_ERROR,
                1004,
                "注册局绑定查询失败",
            )
        })?;
        let cid_number = binding
            .map(|binding| binding.institution_cid_number)
            .ok_or_else(|| api_error(StatusCode::BAD_REQUEST, 1001, "当前注册局缺少机构 CID 绑定"))?;
        if cid_number.is_empty()
            || cid_number.len() > genesis::core_const::CID_NUMBER_MAX_BYTES as usize
        {
            return Err(api_error(
                StatusCode::BAD_REQUEST,
                1001,
                "注册局机构 CID 格式错误",
            ));
        }
        Ok(cid_number)
    }

    fn encode_citizen_identity_call(
        identity_level: CitizenOnchainIdentityLevel,
        actor_cid_number: &str,
        actor_role_code: &str,
        payload_bytes: &[u8],
        expected_identity_version: u64,
        authorization_expires_at: u64,
        citizen_signature: &[u8],
    ) -> Vec<u8> {
        let mut out = Vec::new();
        out.push(CITIZEN_IDENTITY_PALLET_INDEX);
        out.push(identity_level.call_index());
        out.extend(Compact(actor_cid_number.len() as u32).encode());
        out.extend_from_slice(actor_cid_number.as_bytes());
        out.extend(Compact(actor_role_code.len() as u32).encode());
        out.extend_from_slice(actor_role_code.as_bytes());
        out.extend_from_slice(payload_bytes);
        // 防重放两标量紧跟 payload，与链端 extrinsic 参数序一致。 / The two scalars to prevent replay closely follow the payload, which is consistent with the extrinsic parameter order of the chain end.
        out.extend(expected_identity_version.to_le_bytes());
        out.extend(authorization_expires_at.to_le_bytes());
        out.extend(Compact(citizen_signature.len() as u32).encode());
        out.extend_from_slice(citizen_signature);
        out
    }
}
/// 公民模块联合投票本地人数查询接口。 / Citizen module joint voting local number query interface.
pub(crate) mod chain_joint_vote {
    //! 查询本地公民档案人数，返回公民端展示用统计。 / Check the number of local citizen files and return to the citizen side to display the statistics.

    use onpsql::db::SqlConnection;
    use axum::{
        extract::{Query, State},
        http::{HeaderMap, StatusCode},
        response::IntoResponse,
        Json,
    };
    use serde::{Deserialize, Serialize};

    use crate::*;
    use nodeon::chain_runtime::normalize_account_id;

    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    #[serde(rename_all = "camelCase")]
    pub(crate) struct AppVotersCountQuery {
        pub(crate) account_id: String,
    }

    #[derive(Serialize)]
    #[serde(rename_all = "camelCase")]
    struct AppVotersCountOutput {
        eligible_total: u64,
        account_id: String,
    }

    /// `GET /api/onstate/registry/voters/count?account_id=0x...`
    pub(crate) async fn app_voters_count(
        State(state): State<AppState>,
        headers: HeaderMap,
        Query(query): Query<AppVotersCountQuery>,
    ) -> impl IntoResponse {
        let Some(account_id) = normalize_account_id(query.account_id.as_str()) else {
            return api_error(
                StatusCode::BAD_REQUEST,
                1001,
                "account_id must be lowercase 0x plus 64 hexadecimal characters",
            );
        };

        // 根据最终块核验的登记关系选库，不从公开交易索引读取市级人员档案。
        let mut state = state;
        state.db = match state.db.citizen_registry("", &account_id).await {
            Ok(db) => db,
            Err(_) => return api_error(StatusCode::SERVICE_UNAVAILABLE, 5001, "登记注册局暂不可用"),
        };
        let eligible_total = match state.db.with_client(|conn| {
            let row = conn
                .read_one(
                    nodeon::sql::citizens::APP_VOTERS_COUNT_SELECT,
                    &[],
                )
                .map_err(|e| format!("query eligible voters failed: {e}"))?;
            let total: i64 = row.get(0);
            Ok(u64::try_from(total).unwrap_or(0))
        }) {
            Ok(v) => v,
            Err(err) => {
                tracing::error!(error = %err, "query voters count failed");
                return api_error(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    1004,
                    "voters query failed",
                );
            }
        };

        nodeon::audit_runtime::append_audit_log(
            &state,
            "APP_VOTERS_COUNT",
            "app",
            Some(account_id.clone()),
            serde_json::json!({
                "eligibleTotal": eligible_total,
                "actorIp": actor_ip_from_headers(&headers),
            }),
        );

        Json(ApiResponse {
            code: 0,
            message: "ok".to_string(),
            data: AppVotersCountOutput {
                eligible_total,
                account_id,
            },
        })
        .into_response()
    }
}
/// 投票资格提示查询接口。 / Voting qualification prompt query interface.
pub(crate) mod chain_vote {
    //! 查询本地档案的投票资格提示状态。 / Check the voting qualification prompt status of the local file.

    use crate::citizens::admin_entry::CitizenQueries;
    use axum::{
        extract::State,
        http::{HeaderMap, StatusCode},
        response::IntoResponse,
        Json,
    };
    use serde::{Deserialize, Serialize};

    use crate::*;
    use nodeon::chain_runtime::normalize_account_id;

    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    #[serde(rename_all = "camelCase")]
    pub(crate) struct AppVoteEligibilityInput {
        pub(crate) account_id: String,
        #[serde(serialize_with = "nodeon::response::serialize_decimal", deserialize_with = "nodeon::response::deserialize_decimal")]
        pub(crate) proposal_id: u128,
    }

    #[derive(Serialize)]
    #[serde(rename_all = "camelCase")]
    struct AppVoteEligibilityOutput {
        account_id: String,
        #[serde(serialize_with = "nodeon::response::serialize_decimal")]
        proposal_id: u128,
        cid_number: String,
        citizen_status: CitizenStatus,
        identity_status: CitizenStatus,
        vote_status: CitizenStatus,
        eligible: bool,
        province_code: String,
        city_code: String,
        town_code: String,
    }

    #[cfg(test)]
    mod tests {
        registry_vote_tests!(vote);
    }

    /// `POST /api/onstate/registry/vote/eligibility`
    pub(crate) async fn app_vote_eligibility(
        State(state): State<AppState>,
        headers: HeaderMap,
        Json(input): Json<AppVoteEligibilityInput>,
    ) -> impl IntoResponse {
        let Some(account_id) = normalize_account_id(input.account_id.as_str()) else {
            return api_error(
                StatusCode::BAD_REQUEST,
                1001,
                "account_id must be lowercase 0x plus 64 hexadecimal characters",
            );
        };
        // 根据最终块核验的登记关系选库，不从公开交易索引读取市级人员档案。
        let mut state = state;
        state.db = match state.db.citizen_registry("", &account_id).await {
            Ok(db) => db,
            Err(_) => return api_error(StatusCode::SERVICE_UNAVAILABLE, 5001, "登记注册局暂不可用"),
        };
        let proposal_id = input.proposal_id;

        let record = match state.db.find_citizen_by_account_id(&account_id) {
            Ok(Some(record)) => record,
            Ok(None) => return api_error(StatusCode::NOT_FOUND, 1004, "citizen archive not found"),
            Err(err) => {
                tracing::error!(error = %err, "query vote eligibility failed");
                return api_error(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    1004,
                    "vote eligibility query failed",
                );
            }
        };
        let identity_status = record.computed_identity_status();
        let vote_status = record.computed_vote_status();
        let eligible = vote_status == CitizenStatus::Normal;
        if !eligible {
            return api_error(StatusCode::FORBIDDEN, 1003, "citizen not vote eligible");
        }

        nodeon::audit_runtime::append_audit_log(
            &state,
            "APP_VOTE_ELIGIBILITY",
            "app",
            Some(account_id.clone()),
            serde_json::json!({
                "proposalId": proposal_id.to_string(),
                "cidNumber": record.cid_number,
                "eligible": eligible,
                "actorIp": actor_ip_from_headers(&headers),
            }),
        );

        Json(ApiResponse {
            code: 0,
            message: "ok".to_string(),
            data: AppVoteEligibilityOutput {
                account_id,
                proposal_id,
                cid_number: record.cid_number,
                citizen_status: record.citizen_status,
                identity_status,
                vote_status,
                eligible,
                province_code: record.province_code,
                city_code: record.city_code,
                town_code: record.town_code,
            },
        })
        .into_response()
    }
}
pub(crate) mod handler {
    //! 提供公民列表、公开身份及法定代表人查询并核对范围。 / Provide the list of citizens, public identity and legal representatives to inquire and check the scope.

    #![allow(clippy::result_large_err)]

    use onpsql::db::SqlConnection;
    use crate::citizens::admin_entry::CitizenWrites;


    use axum::{
        extract::{Query, State},
        http::{HeaderMap, StatusCode},
        response::IntoResponse,
    };

    use crate::*;

    mod finalized_directory {
        //! 读取公民身份等级和登记机构名称，供公民目录显示。

        use crate::projection::{DirectoryHead, directory_changes};
        use codec::DecodeAll;
        use nodeon::{chain_identity::read_citizen_identity_in_view, chain_runtime::FinalizedChainView};
        use std::{collections::BTreeMap, sync::Arc};
        use subxt::dynamic;

        #[derive(Clone)]
        pub(super) struct Person {
            pub registrar: Vec<u8>,
            pub area: [Vec<u8>; 3],
            pub registered_at: u32,
        }

        impl From<identity::CidRecord<u32>> for Person {
            fn from(record: identity::CidRecord<u32>) -> Self {
                Self {
                    registrar: record.registrar_cid_number.into_inner(),
                    area: [record.residence_province_code.into_inner(), record.residence_city_code.into_inner(), Vec::new()],
                    registered_at: record.registered_at,
                }
            }
        }

        impl Person {
            pub(super) fn set_residence(&mut self, vote: identity::VotingIdentity<u32>) {
                // 投票及竞选身份迁居写 VotingIdentity，实名身份才写 CID 记录的省市字段。
                self.area = [vote.residence_province_code.into_inner(), vote.residence_city_code.into_inner(),
                    vote.residence_town_code.into_inner()];
            }
        }

        type Records = BTreeMap<String, Person>;

        fn person_key(bytes: &[u8]) -> Result<String, String> {
            let mut key = bytes.get(48..).ok_or("人员登记键无效")?;
            String::from_utf8(Vec::<u8>::decode_all(&mut key).map_err(|error| error.to_string())?)
                .map_err(|error| error.to_string())
        }
        static DIRECTORY: tokio::sync::Mutex<Option<(DirectoryHead, Arc<Records>)>> =
            tokio::sync::Mutex::const_new(None);

        pub(super) async fn records(view: &FinalizedChainView) -> Result<Arc<Records>, String> {
            let target = DirectoryHead::at(view);
            let mut cache = DIRECTORY.lock().await;
            let changes = if let Some((head, entries)) = cache.as_ref() {
                target.check_after(*head)?;
                if *head == target {
                    return Ok(entries.clone());
                }
                directory_changes(*head, target).await?
            } else {
                None
            };

            let storage = view.storage();
            let pallet = storage.pallet_name(10)?;
            let entries = if let (Some((_, previous)), Some((changed, _))) = (cache.as_ref(), changes) {
                if changed.is_empty() {
                    previous.clone()
                } else {
                    let mut entries = previous.as_ref().clone();
                    for cid in changed {
                        let address = dynamic::storage(&pallet, "CidRegistry", vec![dynamic::Value::from_bytes(cid.as_bytes())]);
                        if let Some(value) = storage.fetch(&address).await.map_err(|error| error.to_string())? {
                            let record = identity::CidRecord::<u32>::decode_all(&mut value.encoded())
                                .map_err(|error| error.to_string())?;
                            let mut person = Person::from(record);
                            let vote = dynamic::storage(&pallet, "VotingIdentityByCid", vec![dynamic::Value::from_bytes(cid.as_bytes())]);
                            if let Some(value) = storage.fetch(&vote).await.map_err(|error| error.to_string())? {
                                person.set_residence(identity::VotingIdentity::<u32>::decode_all(&mut value.encoded())
                                    .map_err(|error| error.to_string())?);
                            }
                            entries.insert(cid, person);
                        } else {
                            entries.remove(&cid);
                        }
                    }
                    Arc::new(entries)
                }
            } else {
                let mut entries = BTreeMap::new();
                let address = dynamic::storage(&pallet, "CidRegistry", Vec::<dynamic::Value>::new());
                let mut rows = storage.iter(address).await.map_err(|error| error.to_string())?;
                while let Some(row) = rows.next().await {
                    let row = row.map_err(|error| error.to_string())?;
                    let cid = person_key(&row.key_bytes)?;
                    let record = identity::CidRecord::<u32>::decode_all(&mut row.value.encoded())
                        .map_err(|error| error.to_string())?;
                    entries.insert(cid, Person::from(record));
                }
                let address = dynamic::storage(&pallet, "VotingIdentityByCid", Vec::<dynamic::Value>::new());
                let mut votes = storage.iter(address).await.map_err(|error| error.to_string())?;
                while let Some(row) = votes.next().await {
                    let row = row.map_err(|error| error.to_string())?;
                    if let Some(person) = entries.get_mut(&person_key(&row.key_bytes)?) {
                        person.set_residence(identity::VotingIdentity::<u32>::decode_all(&mut row.value.encoded())
                            .map_err(|error| error.to_string())?);
                    }
                }
                Arc::new(entries)
            };
            *cache = Some((target, entries.clone()));
            Ok(entries)
        }

        pub(super) struct FinalizedCitizenDirectory {
            pub registrars: std::collections::HashMap<String, Option<String>>,
            pub identity_levels: std::collections::HashMap<String, &'static str>,
        }

        pub(super) async fn read_finalized_citizen_directory(
            items: &mut [serde_json::Value],
            view: &FinalizedChainView,
        ) -> Result<FinalizedCitizenDirectory, String> {
            let mut names = std::collections::HashMap::new();
            let mut directory = FinalizedCitizenDirectory {
                registrars: std::collections::HashMap::new(),
                identity_levels: std::collections::HashMap::new(),
            };
            for item in items {
                let cid = item["cidNumber"].as_str().ok_or("目录行缺少身份 CID")?.to_owned();
                let identity = read_citizen_identity_in_view(&cid, view).await?;
                let registrar = match identity.registrar_cid_number.as_deref() {
                    Some(value) if !value.is_empty() && value != b"SELF" => {
                        let code = std::str::from_utf8(value).map_err(|error| error.to_string())?;
                        let name = if let Some(name) = names.get(code) {
                            String::clone(name)
                        } else {
                            let name = finalized_registrar_name(code, view.hash()).await.unwrap_or_else(|_| code.to_owned());
                            names.insert(code.to_owned(), name.clone());
                            name
                        };
                        Some(name)
                    }
                    _ => None,
                };
                let (province, city, town) = match &identity.voting {
                    Some(vote) => (vote.residence_province_code.as_slice(), vote.residence_city_code.as_slice(), vote.residence_town_code.as_slice()),
                    None => (identity.residence_province_code.as_slice(), identity.residence_city_code.as_slice(), &[][..]),
                };
                // 仅覆盖响应中的链上居住字段，本地档案和附件从未写入。
                let codes = [province, city, town].map(|code| std::str::from_utf8(code).ok().filter(|code| !code.is_empty()));
                let (province_name, city_name, town_name) = nodeon::citizen_region_names(codes[0], codes[1], codes[2]);
                for (field, value) in [
                    ("provinceCode", codes[0]), ("cityCode", codes[1]), ("townCode", codes[2]),
                    ("provinceName", province_name.as_deref()), ("cityName", city_name.as_deref()), ("townName", town_name.as_deref()),
                ] {
                    item[field] = serde_json::json!(value);
                }
                directory.registrars.insert(cid.clone(), registrar);
                if identity.cid_status == nodeon::chain_identity::FinalizedCidStatus::Revoked {
                    directory.identity_levels.insert(cid, "REVOKED");
                } else if let Some(level) = identity.identity_level() {
                    directory.identity_levels.insert(cid, level);
                }
            }
            Ok(directory)
        }

        pub(super) async fn finalized_registrar_name(cid: &str, block_hash: [u8; 32]) -> Result<String, String> {
            let Some(inst) = nodeon::chain_runtime::institution_lookup_at(cid, Some(block_hash)).await? else {
                return Ok(cid.to_owned());
            };
            if nodeon::chain_runtime::is_tier1_registry(
                std::str::from_utf8(&inst.institution_code).unwrap_or_default(),
            ) {
                return Ok("联邦注册局".to_owned());
            }
            for name in [inst.full_name_zh, inst.full_name] {
                if let Ok(name) = String::from_utf8(name) {
                    if !name.is_empty() {
                        return Ok(name);
                    }
                }
            }
            Ok(cid.to_owned())
        }
    }

    fn search_legal_representative_citizens_in_scope(
        db: &nodeon::Db,
        q: &str,
        page_size: usize,
        scope: &nodeon::institutions::LegalRepresentativeCitizenScope,
    ) -> Result<Vec<String>, String> {
        let q = q.trim().to_string();
        let province_code = scope.province_code().map(str::to_string);
        let city_code = scope.city_code().map(str::to_string);
        db.with_client(move |conn| {
            let limit = i64::try_from(page_size).map_err(|_| "page_size too large".to_string())?;
            let rows = conn
                .read_rows(
                    onpsql::db::sql::institutions::SEARCH_LEGAL_REPRESENTATIVE_CITIZENS_IN_SCOPE_SELECT,
                    &[&province_code, &city_code, &q, &limit],
                )
                .map_err(|e| format!("query legal representative citizens failed: {e}"))?;
            Ok(rows
                .iter()
                .map(|row| row.get::<_, String>(0))
                .collect::<Vec<_>>())
        })
    }

    pub(crate) async fn admin_list_citizens(
        State(state): State<AppState>,
        headers: HeaderMap,
        Query(query): Query<CitizensQuery>,
    ) -> impl IntoResponse {
        let auth_ctx = match require_admin_any(&state, &headers) {
            Ok(v) => v,
            Err(resp) => return resp,
        };
        let (province, city, town) = match citizen_query_scope(&auth_ctx) {
            Ok(scope) => scope,
            Err(response) => return response,
        };
        let raw_cid = query.cid_number.as_deref().unwrap_or_default().trim();
        let canonical_cid = if raw_cid.is_empty() {
            String::new()
        } else {
            let Some(cid) = nodeon::cid::canonical_person_search_cid(raw_cid) else {
                return api_error(StatusCode::BAD_REQUEST, 1001, "请输入完整的身份CID号");
            };
            cid
        };
        let cid = canonical_cid.as_str();
        let size = query.page_size.or(query.limit).unwrap_or(50).clamp(1, 100);
        if query.offset.unwrap_or(0) > 0 || (!cid.is_empty() && query.cursor.is_some()) {
            return api_error(StatusCode::BAD_REQUEST, 1001, "invalid pagination");
        }

        let unavailable = |error: String| {
            tracing::warn!(%error, "read finalized citizen directory failed");
            api_error(StatusCode::SERVICE_UNAVAILABLE, 5002, "链上人员目录暂不可读取")
        };
        let view = match nodeon::chain_runtime::FinalizedChainView::connect().await {
            Ok(view) => view,
            Err(error) => return unavailable(error),
        };
        if query.min_finalized_block.is_some_and(|block| view.block_height() < block) {
            return unavailable("最终块尚未达到迁出交易确认高度".into());
        }
        let registry = auth_ctx.institution_cid_number.as_bytes();
        let federal = auth_ctx.institution_code == "FRG";
        // 精确查询同样按当前归属筛选，外局 CID 不能通过查询结果重新插入列表。
        if !cid.is_empty() {
            let identity = match nodeon::chain_identity::read_citizen_identity_in_view(cid, &view).await {
                Ok(value) => value,
                Err(error) => return unavailable(error),
            };
            let mut items = Vec::new();
            let mut lookup = None;
            let (person_province, person_city, person_town) = match &identity.voting {
                Some(vote) => (vote.residence_province_code.as_slice(), vote.residence_city_code.as_slice(), vote.residence_town_code.as_slice()),
                None => (identity.residence_province_code.as_slice(), identity.residence_city_code.as_slice(), &[][..]),
            };
            let first_identity = crate::citizens::chain_identity::is_first_identity(&identity);
            if !identity.is_unoccupied() && (identity.registrar_cid_number.as_deref() == Some(registry)
                && residence_in_scope(person_province, person_city, &province, city)
                && town.is_none_or(|town| town.as_bytes() == person_town)
                || federal && identity.registrar_cid_number.as_deref() == Some(b"SELF") && first_identity)
            {
                let result = state.db.worker_database(&auth_ctx.institution_cid_number, onpsql::institution::Application::Registry)
                    .and_then(|db| db.list_citizens_page(cid, None, None, None, None, 1, None));
                let page = match result {
                    Ok(page) => page,
                    Err(error) => return unavailable(error),
                };
                match page.items.into_iter().map(serde_json::to_value).collect::<Result<Vec<_>, _>>() {
                    Ok(rows) => items = rows,
                    Err(error) => return unavailable(error.to_string()),
                }
                if items.is_empty() {
                    items.push(serde_json::json!({"id":null,"cidNumber":cid}));
                }
                lookup = Some(serde_json::json!({
                    "cidNumber": cid, "status": identity.cid_status.as_str(),
                    "identityLevel": identity.identity_level(),
                    "availableForRealName": identity.active_binding().is_some() && first_identity,
                }));
            }
            let directory = match finalized_directory::read_finalized_citizen_directory(&mut items, &view).await {
                Ok(directory) => directory,
                Err(error) => return unavailable(error),
            };
            return Json(ApiResponse { code: 0, message: "ok".into(), data: serde_json::json!({
                "items": items, "pageSize": size, "nextCursor": null, "hasMore": false,
                "registrars": directory.registrars, "identityLevels": directory.identity_levels,
                "chainLookup": lookup, "chainUnavailable": false,
            }) }).into_response();
        }

        let records = match finalized_directory::records(&view).await {
            Ok(records) => records,
            Err(error) => return unavailable(error),
        };
        let mut owned = Vec::new();
        let mut self_registered = Vec::new();
        for (cid, record) in records.iter() {
            if belongs_to_registry(record, registry, &province, city, town) {
                owned.push((record.registered_at, cid.clone()));
            } else if federal && record.registrar.as_slice() == b"SELF" {
                // 自助首登沿用既有档案入口，不把全国未登记的自主占号加入列表。
                self_registered.push((record.registered_at, cid.clone()));
            }
        }

        let registrar = auth_ctx.institution_cid_number.clone();
        let db = state.db.clone();
        let result = tokio::task::spawn_blocking(move || {
            let db = db.worker_database(&registrar, onpsql::institution::Application::Registry)?;
            directory_page(&db, owned, &self_registered, query.cursor.as_deref(), size)
        }).await.map_err(|error| error.to_string()).and_then(|page| page);
        let (mut items, next_cursor) = match result {
            Ok(page) => page,
            Err(error) if error == "invalid page cursor" => return api_error(StatusCode::BAD_REQUEST, 1001, "invalid page cursor"),
            Err(error) => return unavailable(error),
        };
        let directory = match finalized_directory::read_finalized_citizen_directory(&mut items, &view).await {
            Ok(directory) => directory,
            Err(error) => return unavailable(error),
        };
        Json(ApiResponse { code: 0, message: "ok".into(), data: serde_json::json!({
            "items": items, "pageSize": size, "nextCursor": next_cursor, "hasMore": next_cursor.is_some(),
            "registrars": directory.registrars, "identityLevels": directory.identity_levels,
            "chainLookup": null, "chainUnavailable": false,
        }) }).into_response()
    }

    fn belongs_to_registry(
        record: &finalized_directory::Person, registry: &[u8],
        provinces: &Option<Vec<&str>>, city: Option<&str>, town: Option<&str>,
    ) -> bool {
        record.registrar.as_slice() == registry
            && residence_in_scope(&record.area[0], &record.area[1], provinces, city)
            && town.is_none_or(|code| record.area[2] == code.as_bytes())
    }

    #[cfg(test)]
    registry_citizens_tests!(citizens_directory);

    fn residence_in_scope(
        province: &[u8], city: &[u8], provinces: &Option<Vec<&str>>, expected_city: Option<&str>,
    ) -> bool {
        provinces.as_ref().is_none_or(|allowed| allowed.iter().any(|code| code.as_bytes() == province))
            && expected_city.is_none_or(|code| code.as_bytes() == city)
    }

    /// 先确定本页链上 CID，再补读档案。异步建档只改变行的内容。
    pub(super) fn directory_page(
        db: &Db, mut owned: Vec<(u32, String)>, self_registered: &[(u32, String)],
        cursor: Option<&str>, size: usize,
    ) -> Result<(Vec<serde_json::Value>, Option<String>), String> {
        if !self_registered.is_empty() {
            let cids: Vec<_> = self_registered.iter().map(|(_, cid)| cid.as_str()).collect();
            let archived: std::collections::HashSet<String> = db.with_client(|conn| {
                let rows = conn.read_rows(nodeon::sql::citizens::LIST_ARCHIVED_CITIZEN_CIDS_SELECT, &[&cids])
                    .map_err(|error| error.to_string())?;
                Ok(rows.into_iter().map(|row| row.get(0)).collect())
            })?;
            owned.extend(self_registered.iter().filter(|(_, cid)| archived.contains(cid)).cloned());
        }

        let (page, next) = directory_window(&mut owned, cursor, size)?;
        if page.is_empty() {
            return Ok((Vec::new(), next));
        }
        let cids = page.iter().map(|(_, cid)| cid.clone()).collect();
        let archives = db.list_citizens_page("", None, None, None, None, page.len(), Some(cids))?;
        let mut archived: std::collections::HashMap<_, _> =
            archives.items.into_iter().map(|row| (row.cid_number.clone(), row)).collect();
        let items = page.iter().map(|(_, cid)| match archived.remove(cid) {
            Some(row) => serde_json::to_value(row).map_err(|error| error.to_string()),
            None => Ok(serde_json::json!({ "id": null, "cidNumber": cid })),
        }).collect::<Result<Vec<_>, _>>()?;
        Ok((items, next))
    }

    /// 游标只绑定链上排序键，游标对应的人迁出后仍能确定下一页边界。
    fn directory_window<'a>(
        owned: &'a mut [(u32, String)], cursor: Option<&str>, size: usize,
    ) -> Result<(&'a [(u32, String)], Option<String>), String> {
        owned.sort_unstable_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
        let start = if let Some(cursor) = cursor {
            let (height_text, cid) = cursor.split_once(':').ok_or("invalid page cursor")?;
            let height: u32 = height_text.parse().map_err(|_| "invalid page cursor")?;
            if height.to_string() != height_text || nodeon::cid::canonical_person_search_cid(cid).as_deref() != Some(cid) {
                return Err("invalid page cursor".into());
            }
            owned.partition_point(|(block, key)| *block > height || (*block == height && key.as_str() <= cid))
        } else {
            0
        };
        let end = start.saturating_add(size).min(owned.len());
        let page = &owned[start..end];
        let next = page.last().filter(|_| end < owned.len()).map(|(height, cid)| format!("{height}:{cid}"));
        Ok((page, next))
    }

    type CitizenQueryScope = (Option<Vec<&'static str>>, Option<&'static str>, Option<&'static str>);

    fn citizen_query_scope(
        ctx: &nodeon::authentication::login::AdminAuthContext,
    ) -> Result<CitizenQueryScope, axum::response::Response> {
        onstate::access::ensure_registry_business(ctx)?;
        let scope = onstate::access::registry_business_scope(ctx);
        if !scope.can_write {
            return Err(api_error(StatusCode::FORBIDDEN, 1003, "当前登录无公民办理权限"));
        }
        if scope.nationwide {
            return Ok((None, None, None));
        }
        let invalid_scope = || api_error(StatusCode::FORBIDDEN, 1003, "当前岗位辖区无效");
        let provinces = scope.provinces.iter().map(|name| nodeon::cid::china::province_code_by_name(name))
            .collect::<Option<Vec<_>>>().filter(|codes| !codes.is_empty()).ok_or_else(invalid_scope)?;
        let Some(city) = scope.locked_city_name.as_deref() else {
            return Ok((Some(provinces), None, None));
        };
        let province = scope.locked_province_name.as_deref().ok_or_else(invalid_scope)?;
        let city_code = nodeon::cid::china::city_code_by_name(province, city)
            .ok_or_else(invalid_scope)?;
        let town_code = scope.locked_town_name.as_deref()
            .map(|town| nodeon::cid::china::town_code_by_name(province, city, town)
                .ok_or_else(invalid_scope))
            .transpose()?;
        Ok((Some(provinces), Some(city_code), town_code))
    }

    #[derive(Debug, serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    #[serde(rename_all = "camelCase")]
    pub(crate) struct LegalRepresentativeCitizenQuery {
        pub q: Option<String>,
        pub page_size: Option<usize>,
        pub target_cid_number: Option<String>,
        pub province_name: Option<String>,
        pub city_name: Option<String>,
        pub institution: Option<String>,
        pub education_type: Option<String>,
        pub parent_cid_number: Option<String>,
    }

    fn legal_representative_scope_from_existing_target(
        state: &AppState,
        auth_ctx: &nodeon::authentication::login::AdminAuthContext,
        target_cid_number: &str,
    ) -> Result<nodeon::institutions::LegalRepresentativeCitizenScope, axum::response::Response> {
        let Some((target, _)) = (match state.db.get_institution_with_accounts(target_cid_number) {
            Ok(v) => v,
            Err(err) => {
                let message = format!("query institution failed: {err}");
                return Err(api_error(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    5001,
                    message.as_str(),
                ));
            }
        }) else {
            return Err(api_error(
                StatusCode::NOT_FOUND,
                1004,
                "institution not found",
            ));
        };
        nodeon::institutions::ensure_institution_visible_to_admin(&target, &onstate::access::registry_business_scope(auth_ctx))?;

        let parent = match target.parent_cid_number.as_deref() {
            Some(parent_cid) if !parent_cid.trim().is_empty() => {
                match state.db.get_institution_with_accounts(parent_cid) {
                    Ok(v) => v.map(|(parent, _)| parent),
                    Err(err) => {
                        let message = format!("query parent institution failed: {err}");
                        return Err(api_error(
                            StatusCode::INTERNAL_SERVER_ERROR,
                            5001,
                            message.as_str(),
                        ));
                    }
                }
            }
            _ => None,
        };
        Ok(
            nodeon::institutions::resolve_legal_representative_scope_for_institution(
                &target,
                parent.as_ref(),
            ),
        )
    }

    fn legal_representative_scope_from_create_context(
        state: &AppState,
        auth_ctx: &nodeon::authentication::login::AdminAuthContext,
        query: &LegalRepresentativeCitizenQuery,
    ) -> Result<nodeon::institutions::LegalRepresentativeCitizenScope, axum::response::Response> {
        let province_name = query
            .province_name
            .as_deref()
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .ok_or_else(|| api_error(StatusCode::BAD_REQUEST, 1001, "province_name is required"))?;
        let city_name = query
            .city_name
            .as_deref()
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .ok_or_else(|| api_error(StatusCode::BAD_REQUEST, 1001, "city_name is required"))?;
        let scope = onstate::access::registry_business_scope(auth_ctx);
        if !scope.includes_province(province_name) {
            return Err(api_error(
                StatusCode::FORBIDDEN,
                1003,
                "province_name out of current admin scope",
            ));
        }
        if !scope.includes_city(city_name) {
            return Err(api_error(
                StatusCode::FORBIDDEN,
                1003,
                "city_name out of current admin scope",
            ));
        }
        let institution = query
            .institution
            .as_deref()
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .ok_or_else(|| api_error(StatusCode::BAD_REQUEST, 1001, "institution is required"))?;
        let Some(province_code) = nodeon::cid::china::province_code_by_name(province_name) else {
            return Err(api_error(
                StatusCode::BAD_REQUEST,
                1001,
                "unknown province_name",
            ));
        };
        let Some(city_code) = nodeon::cid::china::city_code_by_name(province_name, city_name) else {
            return Err(api_error(
                StatusCode::BAD_REQUEST,
                1001,
                "unknown city_name",
            ));
        };

        let parent = match query.parent_cid_number.as_deref().map(str::trim) {
            Some(parent_cid) if !parent_cid.is_empty() => {
                let Some((parent, _)) = (match state.db.get_institution_with_accounts(parent_cid) {
                    Ok(v) => v,
                    Err(err) => {
                        let message = format!("query parent institution failed: {err}");
                        return Err(api_error(
                            StatusCode::INTERNAL_SERVER_ERROR,
                            5001,
                            message.as_str(),
                        ));
                    }
                }) else {
                    return Err(api_error(StatusCode::NOT_FOUND, 1004, "所属法人机构不存在"));
                };
                if !crate::institutions::parentage::can_attach_to_parent(parent.institution_code.as_str()) {
                    return Err(api_error(
                        StatusCode::BAD_REQUEST,
                        1001,
                        crate::institutions::parentage::parent_subject_requirement_message(),
                    ));
                }
                Some(parent)
            }
            _ if crate::institutions::parentage::requires_parent(institution) => {
                return Err(api_error(StatusCode::BAD_REQUEST, 1001, "请先选择所属法人"));
            }
            _ => None,
        };

        Ok(
            nodeon::institutions::resolve_legal_representative_scope_for_codes(
                institution,
                query.education_type.as_deref().map(str::trim),
                province_code,
                city_code,
                parent.as_ref(),
            ),
        )
    }

    pub(crate) async fn admin_search_legal_representative_citizens(
        State(state): State<AppState>,
        headers: HeaderMap,
        Query(query): Query<LegalRepresentativeCitizenQuery>,
    ) -> impl IntoResponse {
        let auth_ctx = match require_admin_any(&state, &headers) {
            Ok(v) => v,
            Err(resp) => return resp,
        };
        if let Err(resp) = onstate::access::ensure_registry_business(&auth_ctx) {
            return resp;
        }
        let q = query.q.as_deref().map(str::trim).unwrap_or("").to_string();
        if q.is_empty() {
            return Json(ApiResponse {
                code: 0,
                message: "ok".to_string(),
                data: Vec::<String>::new(),
            })
            .into_response();
        }
        let legal_representative_scope = match query
            .target_cid_number
            .as_deref()
            .map(str::trim)
            .filter(|v| !v.is_empty())
        {
            Some(target_cid_number) => {
                match legal_representative_scope_from_existing_target(
                    &state,
                    &auth_ctx,
                    target_cid_number,
                ) {
                    Ok(v) => v,
                    Err(resp) => return resp,
                }
            }
            None => match legal_representative_scope_from_create_context(&state, &auth_ctx, &query) {
                Ok(v) => v,
                Err(resp) => return resp,
            },
        };
        let page_size = query.page_size.unwrap_or(20).clamp(1, 50);
        let rows = match search_legal_representative_citizens_in_scope(
            &state.db,
            &q,
            page_size,
            &legal_representative_scope,
        ) {
            Ok(v) => v,
            Err(e) => {
                tracing::warn!(error = %e, "legal representative citizen search failed");
                return api_error(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    1004,
                    "citizen query failed",
                );
            }
        };
        Json(ApiResponse {
            code: 0,
            message: "ok".to_string(),
            data: rows,
        })
        .into_response()
    }

    pub(crate) async fn public_identity_search(
        State(state): State<AppState>,
        headers: HeaderMap,
        Query(query): Query<PublicIdentitySearchQuery>,
    ) -> impl IntoResponse {
        // 查询结果仅含公开信息（CID 码等），无需 token 认证。 / The query results only contain public information (CID code, etc.) and do not require token authentication.
        // 全局 rate limiter 已防滥用。 / Global rate limiter has prevented abuse.
        // 公开查询只返回公民档案已登记后的公开字段。 / Public query only returns the public field after the citizen file has been registered.
        let identity_code = query.identity_code.as_deref().map(str::trim).unwrap_or("");
        let account_id = query.account_id.as_deref().map(str::trim).unwrap_or("");
        if identity_code.is_empty() && account_id.is_empty() {
            return api_error(
                StatusCode::BAD_REQUEST,
                1001,
                "identity_code or account_id is required",
            );
        }
        if !account_id.is_empty() && nodeon::crypto::pubkey::normalize_account_id(account_id).is_none()
        {
            return api_error(
                StatusCode::BAD_REQUEST,
                1001,
                "account_id must be lowercase 0x plus 64 hexadecimal characters",
            );
        }

        // 根据最终块核验的登记关系选库，不从公开交易索引读取市级人员档案。
        let mut state = state;
        state.db = match state.db.citizen_registry(identity_code, account_id).await {
            Ok(db) => db,
            Err(_) => return api_error(StatusCode::SERVICE_UNAVAILABLE, 5001, "登记注册局暂不可用"),
        };
        let actor_ip = actor_ip_from_headers(&headers);
        let request_id = request_id_from_headers(&headers);
        let found = match state.db.with_client({
            let identity_code = identity_code.to_string();
            let account_id = account_id.to_string();
            move |conn| {
                let row = conn
                    .read_optional(
                        nodeon::sql::citizens::PUBLIC_IDENTITY_SEARCH_SELECT,
                        &[&identity_code, &account_id],
                    )
                    .map_err(|e| format!("public citizen lookup failed: {e}"))?;
                Ok(row.map(|row| (row.get::<_, String>(0), row.get::<_, Option<String>>(1))))
            }
        }) {
            Ok(v) => v,
            Err(err) => {
                tracing::warn!(error = %err, "public_identity_search failed");
                return api_error(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    1004,
                    "identity query failed",
                );
            }
        };
        let output = PublicIdentitySearchOutput {
            found: found.is_some(),
            identity_code: found.as_ref().map(|r| r.0.clone()),
            account_id: found.as_ref().and_then(|r| r.1.clone()),
        };
        nodeon::audit_runtime::append_audit_log(
            &state,
            "PUBLIC_IDENTITY_SEARCH",
            "public",
            output.account_id.clone(),
            serde_json::json!({
                "found": output.found,
                "requestId": request_id.clone(),
                "actorIp": actor_ip.clone(),
            }),
        );
        Json(ApiResponse {
            code: 0,
            message: "ok".to_string(),
            data: output,
        })
        .into_response()
    }
}
pub(crate) mod model {
    //! 定义公民电子护照档案、状态和查询响应，并映射数据库行。 / Define the citizen's electronic passport file, status and query response, and map the database row.

    use chrono::{DateTime, NaiveDate, Utc};
    use serde::{Deserialize, Serialize};

    #[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
    #[serde(rename_all = "SCREAMING_SNAKE_CASE")]
    pub(crate) enum CitizenStatus {
        Normal,
        Revoked,
    }

    /// 公民电子护照记录。 / Citizen's electronic passport record.
    ///
    /// `account_id` 是链上推送阶段的可选绑定信息；本地新增儿童或未绑定链账户的公民 / `account_id` is the optional binding information in the on-chain push stage; local new children or citizens who have not bound chain accounts
    /// 保持为空。数据库只保存规范化账户 ID，CC58 地址仅在返回展示数据时派生。 / Keep it empty. The database only saves the standardized account ID, and the CC58 address is only derived when returning the display data.
    #[derive(Debug, Clone, Serialize, Deserialize)]
    #[serde(deny_unknown_fields)]
    #[serde(rename_all = "camelCase")]
    pub(crate) struct CitizenRecord {
        pub(crate) id: u64,
        pub(crate) cid_number: String,
        pub(crate) passport_no: String,
        pub(crate) family_name: String,
        pub(crate) given_name: String,
        pub(crate) citizen_sex: String,
        pub(crate) citizen_birth_date: String,
        #[serde(default)]
        pub(crate) account_id: Option<String>,
        /// 当前钱包绑定已核验的最终块。
        #[serde(default)]
        pub(crate) binding_block_number: Option<i64>,
        #[serde(default)]
        pub(crate) binding_block_hash: Option<String>,
        pub(crate) citizen_status: CitizenStatus,
        #[serde(default)]
        pub(crate) voting_eligible: bool,
        pub(crate) passport_valid_from: String,
        pub(crate) passport_valid_until: String,
        #[serde(default)]
        pub(crate) status_updated_at: Option<i64>,
        pub(crate) province_code: String,
        pub(crate) city_code: String,
        pub(crate) town_code: String,
        pub(crate) birth_province_code: String,
        pub(crate) birth_city_code: String,
        pub(crate) birth_town_code: String,
        #[serde(default)]
        pub(crate) archive_hash: Option<String>,
        #[serde(default)]
        pub(crate) onchain_tx_hash: Option<String>,
        #[serde(default)]
        pub(crate) onchain_block_number: Option<i64>,
        #[serde(default)]
        pub(crate) onchain_at: Option<DateTime<Utc>>,
        pub(crate) creator_account_id: String,
        pub(crate) created_at: DateTime<Utc>,
        #[serde(default)]
        pub(crate) updater_account_id: Option<String>,
        pub(crate) updated_at: DateTime<Utc>,
    }

    impl CitizenRecord {
        pub(crate) fn computed_identity_status(&self) -> CitizenStatus {
            self.computed_identity_status_on_date(Utc::now().date_naive())
        }

        pub(crate) fn computed_identity_status_on_date(&self, today: NaiveDate) -> CitizenStatus {
            if self.citizen_status != CitizenStatus::Normal {
                return CitizenStatus::Revoked;
            }
            let Some(valid_from) = parse_passport_date(self.passport_valid_from.as_str()) else {
                return CitizenStatus::Revoked;
            };
            let Some(valid_until) = parse_passport_date(self.passport_valid_until.as_str()) else {
                return CitizenStatus::Revoked;
            };
            if valid_from <= today && today <= valid_until {
                CitizenStatus::Normal
            } else {
                CitizenStatus::Revoked
            }
        }

        pub(crate) fn computed_vote_status(&self) -> CitizenStatus {
            if self.voting_eligible && self.computed_identity_status() == CitizenStatus::Normal {
                CitizenStatus::Normal
            } else {
                CitizenStatus::Revoked
            }
        }
    }

    fn parse_passport_date(value: &str) -> Option<NaiveDate> {
        NaiveDate::parse_from_str(value.trim(), "%Y-%m-%d").ok()
    }

    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    #[serde(rename_all = "camelCase")]
    pub(crate) struct CitizensQuery {
        pub(crate) cid_number: Option<String>,
        pub(crate) cursor: Option<String>,
        pub(crate) page_size: Option<usize>,
        pub(crate) limit: Option<usize>,
        pub(crate) offset: Option<usize>,
        pub(crate) min_finalized_block: Option<u32>,
    }

    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    #[serde(rename_all = "camelCase")]
    pub(crate) struct PublicIdentitySearchQuery {
        pub(crate) identity_code: Option<String>,
        pub(crate) account_id: Option<String>,
    }

    #[derive(Serialize)]
    #[serde(rename_all = "camelCase")]
    pub(crate) struct PublicIdentitySearchOutput {
        pub(crate) found: bool,
        pub(crate) identity_code: Option<String>,
        pub(crate) account_id: Option<String>,
    }

    #[derive(Serialize)]
    #[serde(rename_all = "camelCase")]
    pub(crate) struct CitizenRow {
        pub(crate) id: u64,
        pub(crate) cid_number: String,
        pub(crate) passport_no: String,
        pub(crate) family_name: String,
        pub(crate) given_name: String,
        pub(crate) citizen_sex: String,
        pub(crate) citizen_birth_date: String,
        pub(crate) account_id: Option<String>,

        pub(crate) binding_block_number: Option<i64>,
        pub(crate) binding_block_hash: Option<String>,
        pub(crate) citizen_status: CitizenStatus,
        pub(crate) voting_eligible: bool,
        pub(crate) vote_status: CitizenStatus,
        pub(crate) identity_status: CitizenStatus,
        pub(crate) passport_valid_from: String,
        pub(crate) passport_valid_until: String,
        pub(crate) status_updated_at: Option<i64>,
        pub(crate) province_code: String,
        pub(crate) city_code: String,
        pub(crate) town_code: String,
        pub(crate) province_name: Option<String>,
        pub(crate) city_name: Option<String>,
        pub(crate) town_name: Option<String>,
        pub(crate) birth_province_code: String,
        pub(crate) birth_city_code: String,
        pub(crate) birth_town_code: String,
        pub(crate) birth_province_name: Option<String>,
        pub(crate) birth_city_name: Option<String>,
        pub(crate) birth_town_name: Option<String>,
        pub(crate) archive_hash: Option<String>,
        pub(crate) onchain_tx_hash: Option<String>,
        pub(crate) onchain_block_number: Option<i64>,
        pub(crate) onchain_at: Option<DateTime<Utc>>,
    }

    #[cfg(test)]
    #[allow(clippy::expect_used, clippy::unwrap_used)]
    mod tests {
        registry_citizens_tests!(citizens_model);
    }

    // 公民行展示转换归属注册局；字段和省市名称读取保持。 / The display and conversion of the citizen bank belongs to the registration bureau; the field and the name of the province and city are read and maintained.
    use nodeon::citizen_region_names;
    pub(crate) fn citizen_status_text(status: &CitizenStatus) -> &'static str {
        match status {
            CitizenStatus::Normal => "NORMAL",
            CitizenStatus::Revoked => "REVOKED",
        }
    }
    pub(crate) fn citizen_row_from_record(record: &CitizenRecord) -> CitizenRow {
        let (province_name, city_name, town_name) = citizen_region_names(
            Some(record.province_code.as_str()),
            Some(record.city_code.as_str()),
            Some(record.town_code.as_str()),
        );
        let (birth_province_name, birth_city_name, birth_town_name) = citizen_region_names(
            Some(record.birth_province_code.as_str()),
            Some(record.birth_city_code.as_str()),
            Some(record.birth_town_code.as_str()),
        );
        CitizenRow {
            id: record.id,
            cid_number: record.cid_number.clone(),
            passport_no: record.passport_no.clone(),
            family_name: record.family_name.clone(),
            given_name: record.given_name.clone(),
            citizen_sex: record.citizen_sex.clone(),
            citizen_birth_date: record.citizen_birth_date.clone(),
            account_id: record.account_id.clone(),

            binding_block_number: record.binding_block_number,
            binding_block_hash: record.binding_block_hash.clone(),
            citizen_status: record.citizen_status.clone(),
            voting_eligible: record.voting_eligible,
            vote_status: record.computed_vote_status(),
            identity_status: record.computed_identity_status(),
            passport_valid_from: record.passport_valid_from.clone(),
            passport_valid_until: record.passport_valid_until.clone(),
            status_updated_at: record.status_updated_at,
            province_code: record.province_code.clone(),
            city_code: record.city_code.clone(),
            town_code: record.town_code.clone(),
            province_name,
            city_name,
            town_name,
            birth_province_code: record.birth_province_code.clone(),
            birth_city_code: record.birth_city_code.clone(),
            birth_town_code: record.birth_town_code.clone(),
            birth_province_name,
            birth_city_name,
            birth_town_name,
            archive_hash: record.archive_hash.clone(),
            onchain_tx_hash: record.onchain_tx_hash.clone(),
            onchain_block_number: record.onchain_block_number,
            onchain_at: record.onchain_at,
        }
    }
}
pub(crate) mod occupy {
    //! 办理CID占号、换绑和吊销，核验公民回签并准备管理员冷签。 / Handle CID account number, change of binding and revocation, verify the citizen's return signature and prepare the administrator's cold signature.

    use onpsql::db::SqlConnection;
    use super::authorization::{resolve_operation_role, resolve_operation_role_at, CitizenOperation};
    use crate::citizens::admin_entry::CitizenWrites;
    use crate::citizens::chain_identity::IdentityOperations;
    use axum::{
        extract::{Path, State},
        http::{HeaderMap, StatusCode},
        response::IntoResponse,
        Json,
    };
    use chrono::{Duration, Utc};
    use codec::{Compact, Encode};
    use onstate::access::ensure_registry_business;
    use nodeon::chain_submit::parse_hex32;
    use serde::{Deserialize, Serialize};
    use uuid::Uuid;

    use crate::citizens::admin_entry::{
        cid_seed, generate_citizen_cid_candidate, validate_citizen_input, AdminCreateCitizenInput, ValidatedCitizenInput,
    };
    use crate::citizens::chain_identity::active_registry_cid_number;
    use crate::*;
    use nodeon::authentication::actions::require_admin_security_grant;
    use nodeon::authentication::login::parse_account_id_bytes;
    use nodeon::authentication::operation_auth::AdminActionType;
    use nodeon::chain_identity::{
        read_citizen_identity_at, read_finalized_citizen_identity as read_finalized_cid_binding,
        FinalizedCidStatus, FinalizedCitizenIdentity as FinalizedCidBinding,
    };
    use nodeon::chain_submit;
    use nodeon::crypto::pubkey::{normalize_account_id, same_account_id};
    use nodeon::transactions::handler::delete_session_best_effort;
    use nodeon::transactions::session::{ChainSignSession, SESSION_TTL_SECS};
    use sp_core::{sr25519, Pair};
    use sp_crypto_hashing::blake2_256;

    pub(crate) const CITIZEN_IDENTITY_PALLET_INDEX: u8 = 10;
    pub(crate) const OCCUPY_CID_CALL_INDEX: u8 = 6;
    pub(super) const REGISTRAR_REBIND_CID_CALL_INDEX: u8 = 7;
    pub(super) const REVOKE_CID_CALL_INDEX: u8 = 8;
    /// 发号碰撞重试上限(对齐 n9 桶 1000 次重试死规则)。 / The upper limit of the collision retry (align the n9 barrel 1000 times retry rule).
    const CID_GENERATE_MAX_RETRY: u32 = 1000;
    /// 占号与换绑授权的统一扫码期限。 / Shared QR window for occupancy and rebinding authorization.
    const AUTHORIZATION_TTL_SECS: u64 = genesis::sign::QR_SIGN_REQUEST_LIFETIME_SECS;

    pub(crate) const PURPOSE_CITIZEN_OCCUPY: &str = "CITIZEN_OCCUPY";
    /// 占号 pending:发号后、用户占号签名收集前的占位会话(call_data 尚未构建)。 / Pending: The placeholding session after the number is issued and before the user's signature is collected (call_data has not been built yet).
    pub(crate) const PURPOSE_CITIZEN_OCCUPY_PENDING: &str = "CITIZEN_OCCUPY_PENDING";
    /// 注册局按匿名/实名辖区规则代 CID 换绑钱包账户。 / The registry will change the wallet account on behalf of CID according to the rules of anonymous/real-name jurisdiction.
    pub(crate) const PURPOSE_CITIZEN_ADMIN_REBIND: &str = "CITIZEN_ADMIN_REBIND";
    /// 换绑 pending:发号无关(号已有),新账户签名收集前的占位会话。 / Change the binding pending: the number is irrelevant (the number is already available), the placeholding session before the new account signature is collected.
    pub(crate) const PURPOSE_CITIZEN_ADMIN_REBIND_PENDING: &str = "CITIZEN_ADMIN_REBIND_PENDING";
    pub(crate) const PURPOSE_CITIZEN_REVOKE: &str = "CITIZEN_REVOKE";
    pub(crate) const PURPOSE_CITIZEN_IDENTITY_PUSH: &str = "CITIZEN_IDENTITY_PUSH";

    /// 注册局本地数据库扩展；复用平台连接，原SQL与事务顺序保持。 / The local database of the registry is expanded; the platform connection is reused, and the original SQL and transaction order are maintained.
    pub(crate) trait BindingProjection {
        fn mark_citizen_revoked_conn(
            conn: &mut impl postgres::GenericClient,
            cid_number: &str,
            account_id: &str,
            onchain_tx_hash: &str,

            binding_block_number: u32,
            binding_block_hash: &str,
        ) -> Result<u64, String>;
        fn confirm_citizen_identity_onchain_conn(
            conn: &mut impl postgres::GenericClient,
            cid_number: &str,
            registrar_account_id: &str,
            onchain_tx_hash: &str,
            finalized: &FinalizedCidBinding,
        ) -> Result<u64, String>;
    }

    impl BindingProjection for Db {
        /// 吊销落库:本地档案状态置 REVOKED(墓碑语义,档案保留)。 / Revocation: The local file status is REVOKED (tombstone semantics, archive retention).
        fn mark_citizen_revoked_conn(
            conn: &mut impl postgres::GenericClient,
            cid_number: &str,
            account_id: &str,
            onchain_tx_hash: &str,

            binding_block_number: u32,
            binding_block_hash: &str,
        ) -> Result<u64, String> {
            let cid_number = cid_number.to_string();
            let account_id = account_id.to_string();
            let onchain_tx_hash = onchain_tx_hash.to_string();
            let block = i64::from(binding_block_number);
            Db::lock_citizen_conn(conn, &cid_number)?;
            conn.write_rows(
                nodeon::sql::citizens::MARK_CITIZEN_REVOKED_CONN_UPDATE,
                &[&cid_number,&block,&binding_block_hash,&onchain_tx_hash,&account_id],
            )
            .map_err(|e| format!("mark citizen revoked failed: {e}"))
        }

        /// 链上身份推送成功回写(提交路径同步回写,精确到交易哈希与块高)。 / On-chain identity push successfully writes back (the submission path is synchronously written back, accurate to the transaction hash and block height).
        ///
        /// 出生日期 `citizen_birth_date` 是新增公民时必填、写入后不可修改的字段, / The date of birth `citizen_birth_date` is a field that must be filled in when adding citizens and cannot be modified after writing.
        /// 任何编辑/回写路径都不得进入其 SET 子句(与链端 `BirthDateImmutable` 对齐)。 / Any editing/writing path must not enter its SET clause (aligned with the chain `BirthDateImmutable`).
        fn confirm_citizen_identity_onchain_conn(
            conn: &mut impl postgres::GenericClient,
            cid_number: &str,
            registrar_account_id: &str,
            onchain_tx_hash: &str,
            finalized: &FinalizedCidBinding,
        ) -> Result<u64, String> {
            let citizen_account_id = finalized
                .active_binding()
                .ok_or_else(|| "finalized CID binding is not active".to_string())?;
            let cid_number = cid_number.to_string();
            let citizen_account_id = format!("0x{}", hex::encode(citizen_account_id));
            let registrar_account_id = registrar_account_id.to_string();
            let onchain_tx_hash = onchain_tx_hash.to_string();
            let block = i64::from(finalized.finalized_block_number);
            let hash = format!("0x{}", hex::encode(finalized.finalized_block_hash));
            Db::lock_citizen_conn(conn, &cid_number)?;
            conn.write_rows(
                nodeon::sql::citizens::CONFIRM_CITIZEN_IDENTITY_ONCHAIN_CONN_UPDATE,
                &[&cid_number,&citizen_account_id,&block,&hash,&onchain_tx_hash,&registrar_account_id],
            )
            .map_err(|e| format!("confirm citizen identity onchain failed: {e}"))
        }
    }

    // ──── SCALE 调用编码(identity pallet)──── / ──── SCALE call code (identity pallet)────

    fn append_bounded(out: &mut Vec<u8>, bytes: &[u8]) {
        out.extend(Compact(bytes.len() as u32).encode());
        out.extend_from_slice(bytes);
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub(crate) struct FinalizedBindingExpectation {
        genesis_hash: [u8; 32],
        slot: u8,
        expected_backups: Option<[[u8; 32]; 2]>,
        /// 换绑授权时核验过的主钱包和两个副钱包。
        current_binding: Option<[Option<[u8; 32]>; 3]>,
        target_account_id: [u8; 32],
        /// 首次占号必须精确归因到本次注册局和账户承诺；换绑不改 CidRecord，故为 None。 / The first account must be accurately attributed to the registry and account commitment; the binding does not change CidRecord, so it is None.
        occupy_record: Option<(Vec<u8>, [u8; 32])>,
        authorization_expires_at: u64,
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub(crate) enum FinalizedTargetState {
        Pending,
        Confirmed,
        Conflict,
    }

    fn authorization_expires_at(issued_at_seconds: u64) -> Option<u64> {
        issued_at_seconds.checked_add(AUTHORIZATION_TTL_SECS)
    }

    fn authorization_is_live(now_seconds: u64, expires_at: u64) -> bool {
        expires_at > now_seconds
            && authorization_expires_at(now_seconds).is_some_and(|limit| expires_at <= limit)
    }

    pub(crate) fn finalized_target_state(
        snapshot: &FinalizedCidBinding,
        expectation: &FinalizedBindingExpectation,
    ) -> FinalizedTargetState {
        if snapshot.genesis_hash != expectation.genesis_hash {
            return FinalizedTargetState::Conflict;
        }
        let occupy_record_matches = match expectation.occupy_record.as_ref() {
            None => true,
            Some((registrar_cid_number, commitment)) => {
                snapshot.registrar_cid_number.as_ref() == Some(registrar_cid_number)
                    && snapshot.commitment == Some(*commitment)
            }
        };
        let accounts = snapshot.wallet_accounts();
        let target_matches = match expectation.current_binding {
            Some(mut expected) => {
                expected[usize::from(expectation.slot)] = Some(expectation.target_account_id);
                accounts == expected
            }
            None => snapshot.account_at_slot(0) == Some(expectation.target_account_id)
                && snapshot.backups == expectation.expected_backups,
        };
        if snapshot.cid_status == FinalizedCidStatus::Active
            && target_matches
            && occupy_record_matches
        {
            return FinalizedTargetState::Confirmed;
        }
        let still_current = match expectation.current_binding {
            None => snapshot.is_unoccupied(),
            Some(current) => snapshot.cid_status == FinalizedCidStatus::Active && accounts == current,
        };
        if still_current && snapshot.chain_now_seconds < expectation.authorization_expires_at
        {
            FinalizedTargetState::Pending
        } else {
            FinalizedTargetState::Conflict
        }
    }

    pub(crate) async fn verify_finalized_binding_at(
        cid_number: &str,
        expectation: &FinalizedBindingExpectation,
        block_hash: [u8; 32],
    ) -> Result<FinalizedCidBinding, String> {
        let snapshot = read_citizen_identity_at(cid_number, Some(block_hash)).await?;
        if finalized_target_state(&snapshot, expectation) == FinalizedTargetState::Confirmed {
            Ok(snapshot)
        } else {
            Err(format!(
                "CID {cid_number} 在本次 extrinsic 的 finalized block 未达到精确目标状态"
            ))
        }
    }

    fn encode_cid_occupy_authorization(
        genesis_hash: &[u8; 32],
        cid_number: &str,
        accounts: &[[u8; 32]; 3],
        expires_at: u64,
    ) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(genesis_hash);
        append_bounded(&mut out, cid_number.as_bytes());
        for account in accounts {
            out.extend_from_slice(account);
        }
        out.push(0); // CidOccupyAuthorization.add_backups = false.
        out.extend_from_slice(&expires_at.to_le_bytes());
        out
    }

    fn encode_cid_rebind_authorization(
        genesis_hash: &[u8; 32],
        cid_number: &str,
        slot: u8,
        current_account_id: &[u8; 32],
        new_account_id: &[u8; 32],
        accounts: &[Option<[u8; 32]>; 3],
        expires_at: u64,
    ) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(genesis_hash);
        append_bounded(&mut out, cid_number.as_bytes());
        out.push(slot);
        out.extend_from_slice(current_account_id);
        out.extend_from_slice(new_account_id);
        out.extend_from_slice(&accounts.encode());
        out.extend_from_slice(&expires_at.to_le_bytes());
        out
    }

    /// 占号调用编码三个固定顺序的账户和对应钱包对同一授权的签名。 / Encode the three ordered accounts and their signatures over the same occupancy authorization.
    fn encode_occupy_cid_call(
        actor_cid_number: &str,
        actor_role_code: &str,
        cid_number: &str,
        accounts: &[[u8; 32]; 3],
        expires_at: u64,
        signatures: &[Vec<u8>],
    ) -> Vec<u8> {
        let mut out = Vec::new();
        out.push(CITIZEN_IDENTITY_PALLET_INDEX);
        out.push(OCCUPY_CID_CALL_INDEX);
        append_bounded(&mut out, actor_cid_number.as_bytes());
        append_bounded(&mut out, actor_role_code.as_bytes());
        append_bounded(&mut out, cid_number.as_bytes());
        for account in accounts {
            out.extend_from_slice(account);
        }
        out.extend_from_slice(&expires_at.to_le_bytes());
        for proof in signatures {
            append_bounded(&mut out, proof);
        }
        out
    }

    /// 验证首次绑定签名，授权绑定创世哈希、三钱包和截止时间。
    fn verify_occupy_signature(account_id: &str, authorization: &[u8], signature_hex: &str) -> bool {
        let message =
            genesis::sign::signing_message(genesis::sign::OP_SIGN_CID_OCCUPY, authorization);
        nodeon::authentication::login::verify_admin_signature_bytes(account_id, &message, signature_hex)
    }

    fn read_wallet_account(account: &str) -> Option<[u8; 32]> {
        use sp_core::crypto::{AccountId32, Cc58Codec};
        if let Some(normalized) = normalize_account_id(account) {
            return parse_account_id_bytes(&normalized);
        }
        let (account, format) = AccountId32::from_cc58check_with_version(account.trim()).ok()?;
        (format.prefix() == genesis::core_const::CC58_FORMAT)
            .then(|| *<AccountId32 as AsRef<[u8; 32]>>::as_ref(&account))
    }

    /// registrar_rebind_cid(actor_cid_number, actor_role_code, cid_number, new_account_id,
    /// slot, expires_at, new_account_signature)
    ///
    /// `new_account_signature` = 新账户对 `CidRebindAuthorization` 的签名,BoundedVec。 / `new_account_signature` = New account's signature of `CidRebindAuthorization`,BoundedVec.
    fn encode_registrar_rebind_cid_call(
        actor_cid_number: &str,
        actor_role_code: &str,
        cid_number: &str,
        slot: u8,
        new_account_id: &[u8; 32],
        expires_at: u64,
        new_account_signature: &[u8],
    ) -> Vec<u8> {
        let mut out = Vec::new();
        out.push(CITIZEN_IDENTITY_PALLET_INDEX);
        out.push(REGISTRAR_REBIND_CID_CALL_INDEX);
        append_bounded(&mut out, actor_cid_number.as_bytes());
        append_bounded(&mut out, actor_role_code.as_bytes());
        append_bounded(&mut out, cid_number.as_bytes());
        out.push(slot);
        out.extend_from_slice(new_account_id);
        out.extend_from_slice(&expires_at.to_le_bytes());
        append_bounded(&mut out, new_account_signature);
        out
    }

    /// 验证新账户对链、CID、位置、新旧账户、当前钱包列表及期限的授权。 / Verify the new account signature over the chain, CID, slot, old and new accounts, current wallet list, and expiry.
    fn verify_registrar_rebind_signature(
        account_id: &str,
        authorization: &[u8],
        signature_hex: &str,
    ) -> bool {
        let message = genesis::sign::signing_message(
            genesis::sign::OP_SIGN_CID_REGISTRAR_REBIND,
            authorization,
        );
        nodeon::authentication::login::verify_admin_signature_bytes(account_id, &message, signature_hex)
    }

    /// 验当前账户对同一换绑授权载荷的签名；仅证明客户端可继承此前私有密文，不是注册局 / Check the signature of the current account to the same binding authorization load; only prove that the client can inherit the previous private ciphertext, not the registry.
    /// admin_rebind 的授权前提。当前账户不可用时注册局权限链仍可独立完成控制权换绑。 / The authorization premise of admin_rebind. When the current account is not available, the registry authority chain can still complete the control change independently.
    fn verify_current_account_signature(
        account_id: &str,
        authorization: &[u8],
        signature_hex: &str,
    ) -> bool {
        let Some(account_id_bytes) = parse_account_id_bytes(account_id) else {
            return false;
        };
        let Some(signature) = parse_signature_bytes(signature_hex) else {
            return false;
        };
        let message =
            genesis::sign::signing_message(genesis::sign::OP_SIGN_CID_REBIND, authorization);
        let public = sr25519::Public::from_raw(account_id_bytes);
        let signature = sr25519::Signature::from_raw(signature);
        sr25519::Pair::verify(&signature, message, &public)
    }

    fn parse_signature_bytes(signature_hex: &str) -> Option<[u8; 64]> {
        let raw = hex::decode(signature_hex.trim_start_matches("0x")).ok()?;
        raw.try_into().ok()
    }

    fn rebind_accounts(context: &serde_json::Value) -> Option<[Option<[u8; 32]>; 3]> {
        let [main, first, second] = serde_json::from_value::<[Option<String>; 3]>(
            context.get("wallet_accounts")?.clone(),
        ).ok()?;
        match (main.as_deref(), first.as_deref(), second.as_deref()) {
            (Some(main), None, None) => Some([Some(parse_hex32(main)?), None, None]),
            (Some(main), Some(first), Some(second)) => Some([
                Some(parse_hex32(main)?), Some(parse_hex32(first)?), Some(parse_hex32(second)?),
            ]),
            _ => None,
        }
    }

    fn rebind_slot(context: &serde_json::Value) -> Option<u8> {
        context.get("slot")?.as_u64().filter(|slot| *slot <= 2).map(|slot| slot as u8)
    }

    pub(crate) fn finalized_binding_expectation(
        session: &ChainSignSession,
    ) -> Result<Option<(String, FinalizedBindingExpectation)>, String> {
        if !matches!(
            session.purpose.as_str(),
            PURPOSE_CITIZEN_OCCUPY | PURPOSE_CITIZEN_ADMIN_REBIND
        ) {
            return Ok(None);
        }
        let cid_number = session
            .context
            .get("cid_number")
            .and_then(|value| value.as_str())
            .filter(|value| !value.is_empty())
            .ok_or_else(|| "finalized binding context missing cid_number".to_string())?
            .to_string();
        let genesis_hash = session
            .context
            .get("genesis_hash")
            .and_then(|value| value.as_str())
            .and_then(parse_hex32)
            .ok_or_else(|| "finalized binding context missing genesis_hash".to_string())?;
        let authorization_expires_at = session
            .context
            .get("authorization_expires_at")
            .and_then(|value| value.as_u64())
            .ok_or_else(|| "finalized binding context missing authorization_expires_at".to_string())?;

        let expectation = if session.purpose == PURPOSE_CITIZEN_OCCUPY {
            let target_account_id = session
                .context
                .get("citizen_account_id")
                .and_then(|value| value.as_str())
                .and_then(parse_hex32)
                .ok_or_else(|| "finalized occupy context missing citizen_account_id".to_string())?;
            let actor_cid_number = session
                .context
                .get("actor_cid_number")
                .and_then(|value| value.as_str())
                .filter(|value| !value.is_empty())
                .ok_or_else(|| "finalized occupy context missing actor_cid_number".to_string())?;
            let expected_backups = session.context.get("account_ids").cloned()
                    .and_then(|value| serde_json::from_value::<[String; 3]>(value).ok())
                    .and_then(|[main, first, second]| {
                        (parse_hex32(&main)? == target_account_id)
                            .then_some([parse_hex32(&first)?, parse_hex32(&second)?])
                    })
                    .ok_or_else(|| "finalized occupy context missing account_ids".to_string())?;
            FinalizedBindingExpectation {
                genesis_hash,
                slot: 0,
                expected_backups: Some(expected_backups),
                current_binding: None,
                target_account_id,
                occupy_record: Some((
                    actor_cid_number.as_bytes().to_vec(),
                    blake2_256(&target_account_id),
                )),
                authorization_expires_at,
            }
        } else {
            let current_binding = rebind_accounts(&session.context)
                .ok_or("finalized rebind context missing wallet accounts")?;
            let target_account_id = session
                .context
                .get("new_account_id")
                .and_then(|value| value.as_str())
                .and_then(parse_hex32)
                .ok_or_else(|| "finalized rebind context missing new_account_id".to_string())?;
            FinalizedBindingExpectation {
                genesis_hash,
                slot: rebind_slot(&session.context).ok_or("finalized rebind slot missing")?,
                expected_backups: None,
                current_binding: Some(current_binding),
                target_account_id,
                occupy_record: None,
                authorization_expires_at,
            }
        };
        Ok(Some((cid_number, expectation)))
    }

    /// revoke_cid(actor_cid_number, actor_role_code, cid_number)
    fn encode_revoke_cid_call(
        actor_cid_number: &str,
        actor_role_code: &str,
        cid_number: &str,
    ) -> Vec<u8> {
        let mut out = Vec::new();
        out.push(CITIZEN_IDENTITY_PALLET_INDEX);
        out.push(REVOKE_CID_CALL_INDEX);
        append_bounded(&mut out, actor_cid_number.as_bytes());
        append_bounded(&mut out, actor_role_code.as_bytes());
        append_bounded(&mut out, cid_number.as_bytes());
        out
    }

    // 数据传输对象。 / ──── DTO ────

    #[derive(Serialize)]
    #[serde(rename_all = "camelCase")]
    pub(crate) struct PrepareCitizenOccupyOutput {
        pub(crate) request_id: String,
        pub(crate) cid_number: String,
        pub(crate) citizen_sign_requests: Vec<String>,
        pub(crate) expires_at: i64,
    }

    /// 提交用户占号签名(第二段):管理员回扫用户已签名的响应二维码后回传。 / Submit the user's signature (second paragraph): The administrator scans the user's signed response QR code and sends it back.
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    #[serde(rename_all = "camelCase")]
    pub(crate) struct SubmitCitizenOccupyInput {
        pub(crate) request_id: String,
        pub(crate) signatures: [String; 3],
    }

    /// 提交用户占号签名返回:管理员冷签请求二维码(第三段冷签用)。 / Submit the user's account signature back: the administrator's cold signature request QR code (the third paragraph of the cold signature).
    #[derive(Serialize)]
    #[serde(rename_all = "camelCase")]
    pub(crate) struct SubmitCitizenOccupyOutput {
        pub(crate) request_id: String,
        pub(crate) cid_number: String,
        pub(crate) sign_request: String,
        pub(crate) expires_at: i64,
    }

    /// 换绑第一段:注册局按链上身份类型和辖区规则为 CID 发起换绑钱包账户。 / The first paragraph of binding: The registry initiates binding wallet accounts for CID according to the on-chain identity type and jurisdiction rules.
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    #[serde(rename_all = "camelCase")]
    pub(crate) struct PrepareCitizenRebindInput {
        pub(crate) cid_number: String,
        pub(crate) slot: u8,
        pub(crate) new_account_id: String,
    }

    #[derive(Serialize)]
    #[serde(rename_all = "camelCase")]
    pub(crate) struct PrepareCitizenRebindOutput {
        pub(crate) request_id: String,
        pub(crate) cid_number: String,
        /// 向指定的新钱包发送完整换绑授权二维码，载荷已包含目标账户。 / Send the complete rebinding request to the designated new wallet with the target account already in the payload.
        pub(crate) wallet_sign_request: String,
        pub(crate) expires_at: i64,
    }

    /// 换绑第二段:管理员回扫新钱包已签名的响应二维码后回传。 / Change the second paragraph: The administrator scans the signed response QR code of the new wallet and sends it back.
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    #[serde(deny_unknown_fields)]
    pub(crate) struct SubmitCitizenRebindInput {
        pub(crate) request_id: String,
        /// 新钱包账户(0x 小写 hex),换绑后 CID 绑定的新 account_id。 / New wallet account (0x small hex), the new account_id bound by CID after changing the binding.
        pub(crate) new_account_id: String,
        /// 新账户对 CidRebindAuthorization 的换绑授权签名(域 OP_SIGN_CID_REGISTRAR_REBIND)。 / The new account's binding authorization signature for CidRebindAuthorization (domain OP_SIGN_CID_REGISTRAR_REBIND).
        pub(crate) new_account_signature: String,
        /// 可选当前账户签名对；同时提供才表示客户端已完成此前私有数据交接预演。 / The current account signature pair can be selected; at the same time, it means that the client has completed the previous private data handover preview.
        pub(crate) current_account_id: Option<String>,
        pub(crate) current_account_signature: Option<String>,
    }

    #[derive(Serialize)]
    #[serde(rename_all = "camelCase")]
    pub(crate) struct SubmitCitizenRebindOutput {
        pub(crate) request_id: String,
        pub(crate) cid_number: String,
        pub(crate) sign_request: String,
        pub(crate) expires_at: i64,
    }

    #[derive(Serialize)]
    #[serde(rename_all = "camelCase")]
    pub(crate) struct PrepareCitizenRevokeOutput {
        pub(crate) request_id: String,
        pub(crate) cid_number: String,
        pub(crate) sign_request: String,
        pub(crate) expires_at: i64,
    }

    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    #[serde(rename_all = "camelCase")]
    pub(crate) struct PrepareCitizenRevokeInput {}

    // 请求处理函数。 / ──── handlers ────

    /// 建档占号 prepare(第一段):校验 + onstate 服务端 `cid_seed` 发号;不建 call、不落档案。 / Build a file to occupy the number prepare (the first paragraph): check + onstate server `cid_seed` issue the number; do not build a call, do not drop the file.
    /// 返回 CID 和三个钱包对同一首次绑定授权的签名请求。 / Return the CID and three requests to sign the same initial binding authorization.
    pub(crate) async fn prepare_citizen_occupy(
        State(state): State<AppState>,
        headers: HeaderMap,
        Json(input): Json<AdminCreateCitizenInput>,
    ) -> impl IntoResponse {
        let ctx = match require_admin_any(&state, &headers) {
            Ok(v) => v,
            Err(resp) => return resp,
        };
        if let Err(resp) = ensure_registry_business(&ctx) {
            return resp;
        }
        let ctx = match super::authorization::select_citizen_occupy_role(
            &state, &ctx, input.actor_role_code.as_deref(),
        ).await {
            Ok(ctx) => ctx,
            Err(response) => return response,
        };
        let validated = match validate_citizen_input(&ctx, &input) {
            Ok(v) => v,
            Err(resp) => return resp,
        };
        let Some([Some(main), Some(first), Some(second)]) =
            input.account_ids.as_ref().map(|accounts| accounts.each_ref().map(|value| read_wallet_account(value)))
        else {
            return api_error(StatusCode::BAD_REQUEST, 1001, "必须提供三个有效钱包账户");
        };
        if main == first || main == second || first == second {
            return api_error(StatusCode::BAD_REQUEST, 1001, "三个钱包账户必须不同");
        }
        let accounts = [main, first, second];
        let account_ids = accounts.map(|account| format!("0x{}", hex::encode(account)));
        let seed = cid_seed(&validated);

        // 本地查重后，在最终区块确认候选 CID 尚未登记。 / After the local duplicate check, confirm that the candidate CID is absent at a finalized block.
        // 链上首次绑定不提供旧证明兼容或同账户续用；任何已登记状态都必须换候选号。 / The first binding on the chain does not provide the old certificate of compatibility or renewal with the account; any registered status must be changed to the candidate number.
        let mut chosen: Option<(String, FinalizedCidBinding)> = None;
        for nonce in 0..CID_GENERATE_MAX_RETRY {
            let candidate = match generate_citizen_cid_candidate(&validated, &seed, nonce) {
                Ok(v) => v,
                Err(resp) => return resp,
            };
            match state.db.find_citizen_by_cid(candidate.as_str()) {
                Ok(Some(_)) => continue,
                Ok(None) => {}
                Err(err) => {
                    tracing::error!(error = %err, "cid local pre-check failed");
                    return api_error(StatusCode::INTERNAL_SERVER_ERROR, 1004, "发号本地查重失败");
                }
            }
            match read_finalized_cid_binding(candidate.as_str()).await {
                Ok(snapshot) if snapshot.is_unoccupied() => {
                    chosen = Some((candidate, snapshot));
                    break;
                }
                Ok(_) => continue,
                Err(err) => {
                    tracing::error!(error = %err, "cid finalized binding pre-check failed");
                    return api_error(
                        StatusCode::BAD_GATEWAY,
                        1004,
                        "发号链上绑定状态查重失败(链不可用)",
                    );
                }
            }
        }
        let Some((cid_number, finalized)) = chosen else {
            return api_error(StatusCode::INTERNAL_SERVER_ERROR, 1004, "发号重试耗尽");
        };

        // 候选号生成和查重均未写库；先在同一快照核验占号权限，再消费本次唯一Passkey。 / Candidate number generation and weighting are not written to the library; first check the account authority in the same snapshot, and then consume the unique Passkey this time.
        let actor_role_code = match resolve_operation_role_at(
            &ctx,
            finalized.finalized_block_hash,
            Some(super::authorization::occupy_scope(&validated)),
            ctx.role().map(|role| role.code.as_str()),
        )
        .await
        {
            Ok(role) => role,
            Err(response) => return response,
        };
        let genesis_hash = finalized.genesis_hash;
        // 链上写(occupy_cid extrinsic)硬规则 = passkey + 冷签:此处强制 passkey 断言(冷签在段3)。 / On-chain writing (occupy_cid extrinsic) hard rule = passkey + cold sign: force passkey assertions here (cold sign in paragraph 3).
        let occupy_grant_payload = serde_json::json!({
            "cidType": validated.cid_type,
            "actorRoleCode": actor_role_code,
            "op": "occupy",
        });
        let passkey = match require_admin_security_grant(
            &state,
            &headers,
            &ctx,
            AdminActionType::CitizenOnchainPush,
            validated.cid_type.as_str(),
            Some(&occupy_grant_payload),
        ) {
            Ok(proof) => proof,
            Err(resp) => return resp,
        };

        let issued_at = Utc::now();
        let expires_at = issued_at + Duration::seconds(SESSION_TTL_SECS);
        let authorization_expires_at = expires_at.timestamp() as u64;
        let request_id = format!("citizen-occupy-{}", Uuid::new_v4());
        // pending 会话:call_data/nonce/signing_hash 占位,待用户签名回来后 promote 回填。 / Pending session: call_data/nonce/signing_hash occupies the place, wait for the user's signature to come back and fill in the promote.
        let session = ChainSignSession {
            request_id: request_id.clone(),
            purpose: PURPOSE_CITIZEN_OCCUPY_PENDING.to_string(),
            account_id: ctx.account_id.clone(),
            call_data: Vec::new(),
            nonce: 0,
            signing_hash: String::new(),
            context: serde_json::json!({
                "validated": validated,
                "cid_number": cid_number,
                "actor_role_code": actor_role_code,
                "genesis_hash": format!("0x{}", hex::encode(genesis_hash)),
                "authorization_expires_at": authorization_expires_at,
                "account_ids": account_ids,
            }),
            expires_at,
            consumed_at: None,
        };
        if let Err(err) =
            state
                .db
                .insert_chain_sign_session(&session, &passkey, &ctx.institution_cid_number)
        {
            tracing::error!(error = %err, "insert occupy pending session failed");
            return api_error(StatusCode::INTERNAL_SERVER_ERROR, 1004, "占号会话落库失败");
        }

        // 三个定向请求共享包含完整有序钱包名单的占号授权。 / The three directed requests share one authorization with the complete ordered wallet list.
        let authorization = encode_cid_occupy_authorization(
            &genesis_hash,
            cid_number.as_str(),
            &accounts,
            authorization_expires_at,
        );
        let mut citizen_sign_requests = Vec::with_capacity(3);
        for (slot, account_id) in account_ids.iter().enumerate() {
            let request = nodeon::qr::build_sign_request_bytes(
                &format!("{request_id}-{slot}"), issued_at.timestamp(), authorization_expires_at as i64,
                account_id, &authorization, nodeon::qr::action_occupy(),
            );
            match request {
                Ok(value) => citizen_sign_requests.push(value),
                Err(response) => return response,
            }
        }

        nodeon::audit_runtime::append_audit_log(
            &state,
            "CITIZEN_OCCUPY_PREPARE",
            &ctx.account_id,
            Some(cid_number.clone()),
            serde_json::json!({
                "cidNumber": cid_number,
                "requestId": request_id,
                "genesisHash": format!("0x{}", hex::encode(genesis_hash)),
                "authorizationExpiresAt": authorization_expires_at,
                "actorIp": actor_ip_from_headers(&headers),
            }),
        );

        Json(ApiResponse {
            code: 0,
            message: "ok".to_string(),
            data: PrepareCitizenOccupyOutput {
                request_id,
                cid_number,
                citizen_sign_requests,
                expires_at: authorization_expires_at as i64,
            },
        })
        .into_response()
    }

    /// 提交用户占号签名(第二段):复核 finalized 未登记状态 → 验用户签名 → / Submit the user's signature (second paragraph): review finalized unregistered status → check user signature →
    /// 构造 occupy_cid call(占即绑 account_id)→ / Construct occupy_cid call (occupy and bind account_id)→
    /// prepare_signing → 会话转正 → 返回管理员冷签请求二维码。 / prepare_signing → Session to regular → Return to the administrator's cold signature request QR code.
    pub(crate) async fn submit_citizen_occupy(
        State(state): State<AppState>,
        headers: HeaderMap,
        Json(input): Json<SubmitCitizenOccupyInput>,
    ) -> impl IntoResponse {
        let ctx = match require_admin_any(&state, &headers) {
            Ok(v) => v,
            Err(resp) => return resp,
        };
        if let Err(resp) = ensure_registry_business(&ctx) {
            return resp;
        }
        let session = match state.db.find_chain_sign_session(input.request_id.as_str()) {
            Ok(Some(v)) => v,
            Ok(None) => return api_error(StatusCode::NOT_FOUND, 1004, "占号会话不存在"),
            Err(err) => {
                tracing::error!(error = %err, "query occupy pending session failed");
                return api_error(StatusCode::INTERNAL_SERVER_ERROR, 1004, "占号会话查询失败");
            }
        };
        if session.purpose != PURPOSE_CITIZEN_OCCUPY_PENDING {
            return api_error(StatusCode::CONFLICT, 1005, "占号会话状态不正确");
        }
        if session.consumed_at.is_some() {
            delete_session_best_effort(&state, session.request_id.as_str(), "consumed pending");
            return api_error(StatusCode::CONFLICT, 1005, "占号会话已被消费");
        }
        if session.expires_at < Utc::now() {
            delete_session_best_effort(&state, session.request_id.as_str(), "pending expired");
            return api_error(StatusCode::GONE, 1005, "占号会话已过期,请重新发起");
        }
        if !same_account_id(session.account_id.as_str(), ctx.account_id.as_str()) {
            return api_error(StatusCode::FORBIDDEN, 1003, "只有发起管理员可以提交本会话");
        }

        let cid_number = session
            .context
            .get("cid_number")
            .and_then(|v| v.as_str())
            .unwrap_or_default()
            .to_string();
        let actor_role_code = session
            .context
            .get("actor_role_code")
            .and_then(|v| v.as_str())
            .unwrap_or_default()
            .to_string();
        let expected_genesis_hash = session
            .context
            .get("genesis_hash")
            .and_then(|v| v.as_str())
            .and_then(parse_hex32);
        let authorization_expires_at = session
            .context
            .get("authorization_expires_at")
            .and_then(|v| v.as_u64());
        let (Some(expected_genesis_hash), Some(authorization_expires_at)) =
            (expected_genesis_hash, authorization_expires_at)
        else {
            delete_session_best_effort(
                &state,
                session.request_id.as_str(),
                "pending context invalid",
            );
            return api_error(StatusCode::INTERNAL_SERVER_ERROR, 1004, "占号会话数据损坏");
        };
        if cid_number.is_empty()
            || actor_role_code.is_empty()
        {
            delete_session_best_effort(
                &state,
                session.request_id.as_str(),
                "pending context invalid",
            );
            return api_error(StatusCode::INTERNAL_SERVER_ERROR, 1004, "占号会话数据损坏");
        }

        // 用户钱包账户(0x 小写 hex,占即绑主键)。 / User wallet account (0x small hex, occupy the main key).
        let Some(account_ids) = session.context.get("account_ids").cloned()
            .and_then(|value| serde_json::from_value::<[String; 3]>(value).ok())
        else {
            return api_error(StatusCode::CONFLICT, 1005, "占号会话缺少三账户名单");
        };
        let account_id_hex = account_ids[0].clone();
        let finalized = match read_finalized_cid_binding(cid_number.as_str()).await {
            Ok(snapshot) => snapshot,
            Err(err) => {
                tracing::error!(error = %err, "recheck finalized occupy binding failed");
                return api_error(
                    StatusCode::BAD_GATEWAY,
                    1004,
                    "占号链上绑定状态复核失败(链不可用)",
                );
            }
        };
        if finalized.genesis_hash != expected_genesis_hash || !finalized.is_unoccupied() {
            delete_session_best_effort(&state, session.request_id.as_str(), "occupy state changed");
            return api_error(
                StatusCode::CONFLICT,
                1005,
                "CID 链上状态已变化,请重新发起占号",
            );
        }
        if session
            .context
            .get("origin_institution_cid")
            .and_then(|value| value.as_str())
            != Some(ctx.institution_cid_number.as_str())
        {
            return api_error(StatusCode::FORBIDDEN, 1003, "签名会话不属于当前机构");
        }
        let Some(validated) = session.context.get("validated").cloned()
            .and_then(|value| serde_json::from_value::<ValidatedCitizenInput>(value).ok())
        else {
            return api_error(StatusCode::CONFLICT, 1005, "占号会话缺少办理辖区");
        };
        if let Err(response) = resolve_operation_role_at(
            &ctx,
            finalized.finalized_block_hash,
            Some(super::authorization::occupy_scope(&validated)),
            Some(&actor_role_code),
        )
        .await
        {
            return response;
        }
        if !authorization_is_live(Utc::now().timestamp() as u64, authorization_expires_at) {
            delete_session_best_effort(
                &state,
                session.request_id.as_str(),
                "occupy authorization expired",
            );
            return api_error(StatusCode::GONE, 1005, "占号授权已过期,请重新发起");
        }
        let [Some(main), Some(first), Some(second)] =
            account_ids.each_ref().map(|account| parse_account_id_bytes(account))
        else {
            return api_error(StatusCode::BAD_REQUEST, 1001, "用户钱包账户格式错误");
        };
        let accounts = [main, first, second];
        let authorization = encode_cid_occupy_authorization(
            &expected_genesis_hash,
            cid_number.as_str(),
            &accounts,
            authorization_expires_at,
        );
        // 三个签名都必须覆盖同一个首次绑定授权。 / All three signatures must cover the same initial binding authorization.
        let mut signatures = Vec::with_capacity(3);
        for (account, signature) in account_ids.iter().zip(&input.signatures) {
            if !verify_occupy_signature(account, &authorization, signature) {
                return api_error(StatusCode::BAD_REQUEST, 1003, "钱包占号签名验证失败");
            }
            let Ok(bytes) = hex::decode(signature.trim_start_matches("0x")) else {
                return api_error(StatusCode::BAD_REQUEST, 1001, "钱包占号签名格式错误");
            };
            signatures.push(bytes);
        }

        let actor_cid_number = match active_registry_cid_number(&state) {
            Ok(v) => v,
            Err(resp) => return resp,
        };
        let call = encode_occupy_cid_call(
            &actor_cid_number,
            actor_role_code.as_str(),
            cid_number.as_str(),
            &accounts,
            authorization_expires_at,
            &signatures,
        );
        let prepared = match chain_submit::prepare_signing(&call, ctx.account_id.as_str()).await {
            Ok(v) => v,
            Err(err) => {
                tracing::error!(error = %err, "prepare occupy signing failed");
                return api_error(
                    StatusCode::BAD_GATEWAY,
                    1004,
                    "链签名载荷准备失败(链不可用)",
                );
            }
        };

        let issued_at = Utc::now();
        let action = nodeon::institutions::chain_action_code(
            CITIZEN_IDENTITY_PALLET_INDEX,
            OCCUPY_CID_CALL_INDEX,
        );
        let sign_request = match nodeon::qr::build_sign_request_bytes(
            session.request_id.as_str(),
            issued_at.timestamp(),
            authorization_expires_at as i64,
            ctx.account_id.as_str(),
            &prepared.payload,
            action,
        ) {
            Ok(v) => v,
            Err(resp) => return resp,
        };

        let mut context = session.context.clone();
        if let Some(map) = context.as_object_mut() {
            map.insert(
                "citizen_account_id".to_string(),
                serde_json::Value::String(account_id_hex.clone()),
            );
            map.insert(
                "actor_cid_number".to_string(),
                serde_json::Value::String(actor_cid_number),
            );
        }
        if let Err(err) = state.db.promote_chain_sign_session(
            session.request_id.as_str(),
            PURPOSE_CITIZEN_OCCUPY,
            &call,
            prepared.nonce,
            prepared.signing_hash_hex.as_str(),
            &context,
        ) {
            tracing::error!(error = %err, "promote occupy session failed");
            return api_error(StatusCode::INTERNAL_SERVER_ERROR, 1004, "占号会话转正失败");
        }

        Json(ApiResponse {
            code: 0,
            message: "ok".to_string(),
            data: SubmitCitizenOccupyOutput {
                request_id: session.request_id,
                cid_number,
                sign_request,
                expires_at: authorization_expires_at as i64,
            },
        })
        .into_response()
    }

    /// 换绑 prepare(第一段):直接读取链上 finalized 绑定真源，不以本局投影限制办理入口。 / Change the binding prepare (the first paragraph): directly read the finalized binding real source on the chain, and do not restrict the entrance by the bureau's projection.
    ///
    /// 匿名 CID 可由任一在册 CREG/FRG 办理；civic CID 的本市 CREG/对应省 FRG 边界由 / Anonymous CID can be handled by any registered CREG/FRG; the CREG of the city of civic CID/the FRG boundary of the corresponding province is
    /// Runtime 统一鉴权。返回同一份完整授权模板：新钱包必须签名；当前钱包签名可选， / Runtime unified authentication. Return the same complete authorization template: the new wallet must be signed; the current wallet signature is optional,
    /// 仅用于证明客户端可以在换绑生效时完成历史私有密文交接，不改变注册局强制换绑权限。 / It is only used to prove that the client can complete the handover of historical private secret text when the binding change takes effect, without changing the mandatory binding authority of the registry.
    pub(crate) async fn prepare_citizen_rebind(
        State(state): State<AppState>,
        headers: HeaderMap,
        Json(input): Json<PrepareCitizenRebindInput>,
    ) -> impl IntoResponse {
        let ctx = match require_admin_any(&state, &headers) {
            Ok(v) => v,
            Err(resp) => return resp,
        };
        if let Err(resp) = ensure_registry_business(&ctx) {
            return resp;
        }
        let cid_number = input.cid_number.trim().to_string();
        if cid_number.is_empty() {
            return api_error(StatusCode::BAD_REQUEST, 1001, "cid_number 不能为空");
        }
        let slot = input.slot;
        let Some(target) = read_wallet_account(&input.new_account_id) else {
            return api_error(StatusCode::BAD_REQUEST, 1001, "新钱包地址无效");
        };
        let target_hex = format!("0x{}", hex::encode(target));
        let (actor_role_code, finalized) = match resolve_operation_role(
            &state,
            &ctx,
            &cid_number,
            CitizenOperation::RebindWallet,
            None,
        )
        .await
        {
            Ok(value) => value,
            Err(resp) => return resp,
        };
        // 链上写(registrar_rebind_cid extrinsic)硬规则 = passkey + 冷签:强制 passkey 断言(冷签在段3)。 / On-chain writing (registrar_rebind_cid extrinsic) hard rule = passkey + cold sign: forced passkey assertions (cold sign in paragraph 3).
        // 注册局强制换绑不以当前账户签名为权限前提；passkey 是注册局侧操作者身份加固，不可省。 / The compulsory binding of the registry does not take the current account signature as the premise of the authority; the passkey is the identity reinforcement of the operator on the side of the registry, which cannot be saved.
        let rebind_grant_payload = serde_json::json!({
            "cidNumber": cid_number,
            "actorRoleCode": actor_role_code,
            "op": "admin_rebind",
        });
        let passkey = match require_admin_security_grant(
            &state,
            &headers,
            &ctx,
            AdminActionType::CitizenOnchainPush,
            cid_number.as_str(),
            Some(&rebind_grant_payload),
        ) {
            Ok(proof) => proof,
            Err(resp) => return resp,
        };

        let issued_at = Utc::now();
        let expires_at = issued_at + Duration::seconds(SESSION_TTL_SECS);
        let current_account_id = match finalized.cid_status {
            FinalizedCidStatus::Missing => {
                return api_error(
                    StatusCode::NOT_FOUND,
                    1004,
                    "链上 CID 不存在或未绑定钱包账户",
                );
            }
            FinalizedCidStatus::Revoked => {
                return api_error(StatusCode::CONFLICT, 1005, "链上 CID 已吊销,禁止换绑");
            }
            FinalizedCidStatus::Active => match finalized.account_at_slot(slot) {
                Some(binding) => binding,
                None => {
                    tracing::error!(
                        cid_number = %cid_number,
                        has_account_id = finalized.account_id.is_some(),
                        "inconsistent active finalized CID binding state"
                    );
                    return api_error(
                        StatusCode::BAD_GATEWAY,
                        1004,
                        "链上 CID 绑定状态不一致,已拒绝换绑",
                    );
                }
            },
        };
        if (0..3).any(|position| finalized.account_at_slot(position) == Some(target)) {
            return api_error(StatusCode::BAD_REQUEST, 1001, "新钱包不能与已绑定账户重复");
        }
        let authorization_expires_at = expires_at.timestamp() as u64;
        let accounts = finalized.wallet_accounts();
        let request_id = format!("citizen-rebind-{}", Uuid::new_v4());
        let session = ChainSignSession {
            request_id: request_id.clone(),
            purpose: PURPOSE_CITIZEN_ADMIN_REBIND_PENDING.to_string(),
            account_id: ctx.account_id.clone(),
            call_data: Vec::new(),
            nonce: 0,
            signing_hash: String::new(),
            context: serde_json::json!({
                "cid_number": cid_number,
                "actor_role_code": actor_role_code,
                "genesis_hash": format!("0x{}", hex::encode(finalized.genesis_hash)),
                "current_account_id": format!("0x{}", hex::encode(current_account_id)),
                "new_account_id": target_hex,
                "slot": slot,
                "wallet_accounts": accounts.map(|value| value.map(|account| format!("0x{}", hex::encode(account)))),
                "authorization_expires_at": authorization_expires_at,
            }),
            expires_at,
            consumed_at: None,
        };
        if let Err(err) =
            state
                .db
                .insert_chain_sign_session(&session, &passkey, &ctx.institution_cid_number)
        {
            tracing::error!(error = %err, "insert rebind pending session failed");
            return api_error(StatusCode::INTERNAL_SERVER_ERROR, 1004, "换绑会话落库失败");
        }
        // 将真实目标账户和位置纳入签名材料。 / Include the selected target account and slot in the signed authorization.
        let authorization = encode_cid_rebind_authorization(
            &finalized.genesis_hash,
            cid_number.as_str(),
            slot,
            &current_account_id,
            &target,
            &accounts,
            authorization_expires_at,
        );
        let wallet_sign_request = match nodeon::qr::build_sign_request_bytes(
            request_id.as_str(),
            issued_at.timestamp(),
            authorization_expires_at as i64,
            &target_hex,
            &authorization,
            nodeon::qr::action_rebind(),
        ) {
            Ok(v) => v,
            Err(resp) => return resp,
        };
        nodeon::audit_runtime::append_audit_log(
            &state,
            "CITIZEN_ADMIN_REBIND_PREPARE",
            &ctx.account_id,
            Some(cid_number.clone()),
            serde_json::json!({
                "cidNumber": cid_number,
                "requestId": request_id,
                "genesisHash": format!("0x{}", hex::encode(finalized.genesis_hash)),
                "currentAccountId": format!("0x{}", hex::encode(current_account_id)),
                "authorizationExpiresAt": authorization_expires_at,
                "actorIp": actor_ip_from_headers(&headers),
            }),
        );
        Json(ApiResponse {
            code: 0,
            message: "ok".to_string(),
            data: PrepareCitizenRebindOutput {
                request_id,
                cid_number,
                wallet_sign_request,
                expires_at: authorization_expires_at as i64,
            },
        })
        .into_response()
    }

    /// 复核最终块钱包列表并验证新账户签名后，为注册局准备换绑交易。 / Recheck the finalized wallet list and the new wallet signature before preparing the registrar transaction.
    pub(crate) async fn submit_citizen_rebind(
        State(state): State<AppState>,
        headers: HeaderMap,
        Json(input): Json<SubmitCitizenRebindInput>,
    ) -> impl IntoResponse {
        let ctx = match require_admin_any(&state, &headers) {
            Ok(v) => v,
            Err(resp) => return resp,
        };
        if let Err(resp) = ensure_registry_business(&ctx) {
            return resp;
        }
        let session = match state.db.find_chain_sign_session(input.request_id.as_str()) {
            Ok(Some(v)) => v,
            Ok(None) => return api_error(StatusCode::NOT_FOUND, 1004, "换绑会话不存在"),
            Err(err) => {
                tracing::error!(error = %err, "query rebind pending session failed");
                return api_error(StatusCode::INTERNAL_SERVER_ERROR, 1004, "换绑会话查询失败");
            }
        };
        if session.purpose != PURPOSE_CITIZEN_ADMIN_REBIND_PENDING {
            return api_error(StatusCode::CONFLICT, 1005, "换绑会话状态不正确");
        }
        if session.consumed_at.is_some() {
            delete_session_best_effort(&state, session.request_id.as_str(), "consumed pending");
            return api_error(StatusCode::CONFLICT, 1005, "换绑会话已被消费");
        }
        if session.expires_at < Utc::now() {
            delete_session_best_effort(&state, session.request_id.as_str(), "pending expired");
            return api_error(StatusCode::GONE, 1005, "换绑会话已过期,请重新发起");
        }
        if !same_account_id(session.account_id.as_str(), ctx.account_id.as_str()) {
            return api_error(StatusCode::FORBIDDEN, 1003, "只有发起管理员可以提交本会话");
        }

        let cid_number = session
            .context
            .get("cid_number")
            .and_then(|v| v.as_str())
            .unwrap_or_default()
            .to_string();
        let actor_role_code = session
            .context
            .get("actor_role_code")
            .and_then(|v| v.as_str())
            .unwrap_or_default()
            .to_string();
        let expected_genesis_hash = session
            .context
            .get("genesis_hash")
            .and_then(|v| v.as_str())
            .and_then(parse_hex32);
        let current_account_id = session
            .context
            .get("current_account_id")
            .and_then(|v| v.as_str())
            .and_then(parse_hex32);
        let accounts = rebind_accounts(&session.context);
        let authorization_expires_at = session
            .context
            .get("authorization_expires_at")
            .and_then(|v| v.as_u64());
        let (
            Some(expected_genesis_hash),
            Some(current_account_id),
            Some(accounts),
            Some(authorization_expires_at),
        ) = (
            expected_genesis_hash,
            current_account_id,
            accounts,
            authorization_expires_at,
        )
        else {
            delete_session_best_effort(
                &state,
                session.request_id.as_str(),
                "pending context invalid",
            );
            return api_error(StatusCode::INTERNAL_SERVER_ERROR, 1004, "换绑会话数据损坏");
        };
        if cid_number.is_empty() || actor_role_code.is_empty() {
            delete_session_best_effort(
                &state,
                session.request_id.as_str(),
                "pending context invalid",
            );
            return api_error(StatusCode::INTERNAL_SERVER_ERROR, 1004, "换绑会话数据损坏");
        }

        // 新钱包账户(0x 小写 hex,换绑后 CID 绑定的新 account_id)。 / New wallet account (0x small hex, new account_id bound by CID after changing the binding).
        let Some(account_id_hex) = normalize_account_id(input.new_account_id.as_str()) else {
            return api_error(StatusCode::BAD_REQUEST, 1001, "新钱包账户格式错误");
        };
        let Some(account_id_bytes) = parse_account_id_bytes(account_id_hex.as_str()) else {
            return api_error(StatusCode::BAD_REQUEST, 1001, "新钱包账户格式错误");
        };
        let Some(slot) = rebind_slot(&session.context) else {
            return api_error(StatusCode::CONFLICT, 1005, "换绑会话缺少有效位置");
        };
        let intended_target = session.context.get("new_account_id")
            .and_then(|value| value.as_str()).and_then(parse_hex32);
        if intended_target != Some(account_id_bytes) {
            return api_error(StatusCode::BAD_REQUEST, 1001, "签名钱包与换绑目标不一致");
        }
        if account_id_bytes == current_account_id {
            return api_error(
                StatusCode::BAD_REQUEST,
                1001,
                "新钱包账户不能与当前绑定账户相同",
            );
        }
        // 提交前核对当前三个位置与签发授权时一致。
        if session
            .context
            .get("origin_institution_cid")
            .and_then(|value| value.as_str())
            != Some(ctx.institution_cid_number.as_str())
        {
            return api_error(StatusCode::FORBIDDEN, 1003, "换绑会话不属于当前机构");
        }
        let (_, finalized) = match resolve_operation_role(
            &state,
            &ctx,
            &cid_number,
            CitizenOperation::RebindWallet,
            Some(&actor_role_code),
        )
        .await
        {
            Ok(value) => value,
            Err(resp) => return resp,
        };
        if finalized.genesis_hash != expected_genesis_hash
            || finalized.cid_status != FinalizedCidStatus::Active
            || finalized.account_at_slot(slot) != Some(current_account_id)
            || finalized.wallet_accounts() != accounts
            || (0..3).any(|position| finalized.account_at_slot(position) == Some(account_id_bytes))
        {
            delete_session_best_effort(&state, session.request_id.as_str(), "rebind state changed");
            return api_error(
                StatusCode::CONFLICT,
                1005,
                "CID 当前钱包名单已变化，请重新发起换绑",
            );
        }
        if !authorization_is_live(Utc::now().timestamp() as u64, authorization_expires_at) {
            delete_session_best_effort(
                &state,
                session.request_id.as_str(),
                "rebind authorization expired",
            );
            return api_error(StatusCode::GONE, 1005, "换绑授权已过期,请重新发起");
        }
        let authorization = encode_cid_rebind_authorization(
            &expected_genesis_hash,
            cid_number.as_str(),
            slot,
            &current_account_id,
            &account_id_bytes,
            &accounts,
            authorization_expires_at,
        );
        let data_handover_authorized = match (
            input.current_account_id.as_deref(),
            input.current_account_signature.as_deref(),
        ) {
            (None, None) => false,
            (Some(submitted_current_account_id), Some(current_account_signature)) => {
                let current_account_id_hex = format!("0x{}", hex::encode(current_account_id));
                let Some(normalized_current_account_id) =
                    normalize_account_id(submitted_current_account_id)
                else {
                    return api_error(StatusCode::BAD_REQUEST, 1001, "当前钱包账户格式错误");
                };
                if normalized_current_account_id != current_account_id_hex {
                    return api_error(
                        StatusCode::BAD_REQUEST,
                        1003,
                        "当前钱包签名账户不是 CID 当前绑定账户",
                    );
                }
                if !verify_current_account_signature(
                    normalized_current_account_id.as_str(),
                    &authorization,
                    current_account_signature,
                ) {
                    return api_error(StatusCode::BAD_REQUEST, 1003, "当前账户换绑签名验证失败");
                }
                true
            }
            _ => {
                return api_error(
                    StatusCode::BAD_REQUEST,
                    1001,
                    "current_account_id 与 current_account_signature 必须同时提供或同时省略",
                );
            }
        };
        // 新钱包授权绑定完整钱包名单。当前钱包的附加签名决定资料能否交接。
        if !verify_registrar_rebind_signature(
            account_id_hex.as_str(),
            &authorization,
            input.new_account_signature.as_str(),
        ) {
            return api_error(StatusCode::BAD_REQUEST, 1003, "新账户换绑签名验证失败");
        }
        let Ok(new_account_signature_bytes) =
            hex::decode(input.new_account_signature.trim_start_matches("0x"))
        else {
            return api_error(StatusCode::BAD_REQUEST, 1001, "换绑签名格式错误");
        };
        tracing::info!(
            cid_number = %cid_number,
            data_handover_authorized,
            "citizen rebind signatures verified"
        );

        let actor_cid_number = ctx.institution_cid_number.clone();
        let call = encode_registrar_rebind_cid_call(
            &actor_cid_number,
            actor_role_code.as_str(),
            cid_number.as_str(),
            slot,
            &account_id_bytes,
            authorization_expires_at,
            &new_account_signature_bytes,
        );
        let prepared = match chain_submit::prepare_signing(&call, ctx.account_id.as_str()).await {
            Ok(v) => v,
            Err(err) => {
                tracing::error!(error = %err, "prepare rebind signing failed");
                return api_error(
                    StatusCode::BAD_GATEWAY,
                    1004,
                    "链签名载荷准备失败(链不可用)",
                );
            }
        };

        let issued_at = Utc::now();
        let action = nodeon::institutions::chain_action_code(
            CITIZEN_IDENTITY_PALLET_INDEX,
            REGISTRAR_REBIND_CID_CALL_INDEX,
        );
        let sign_request = match nodeon::qr::build_sign_request_bytes(
            session.request_id.as_str(),
            issued_at.timestamp(),
            authorization_expires_at as i64,
            ctx.account_id.as_str(),
            &prepared.payload,
            action,
        ) {
            Ok(v) => v,
            Err(resp) => return resp,
        };

        let mut context = session.context.clone();
        if let Some(map) = context.as_object_mut() {
            map.insert(
                "new_account_id".to_string(),
                serde_json::Value::String(account_id_hex.clone()),
            );
        }
        if let Err(err) = state.db.promote_chain_sign_session(
            session.request_id.as_str(),
            PURPOSE_CITIZEN_ADMIN_REBIND,
            &call,
            prepared.nonce,
            prepared.signing_hash_hex.as_str(),
            &context,
        ) {
            tracing::error!(error = %err, "promote rebind session failed");
            return api_error(StatusCode::INTERNAL_SERVER_ERROR, 1004, "换绑会话转正失败");
        }

        Json(ApiResponse {
            code: 0,
            message: "ok".to_string(),
            data: SubmitCitizenRebindOutput {
                request_id: session.request_id,
                cid_number,
                sign_request,
                expires_at: authorization_expires_at as i64,
            },
        })
        .into_response()
    }

    /// 吊销 prepare:登记表墓碑(最严档 PasskeyColdSign grant,与身份上链同档)。 / Revocation prepare: registration form tombstone (the strictest file PasskeyColdSign grant, the same file as the identity chain).
    pub(crate) async fn prepare_citizen_revoke(
        State(state): State<AppState>,
        headers: HeaderMap,
        Path(cid_number): Path<String>,
        Json(_input): Json<PrepareCitizenRevokeInput>,
    ) -> impl IntoResponse {
        let ctx = match require_admin_any(&state, &headers) {
            Ok(v) => v,
            Err(resp) => return resp,
        };
        if let Err(resp) = ensure_registry_business(&ctx) {
            return resp;
        }
        let (actor_role_code, _) = match resolve_operation_role(
            &state,
            &ctx,
            &cid_number,
            CitizenOperation::RevokeIdentity,
            None,
        )
        .await
        {
            Ok(value) => value,
            Err(resp) => return resp,
        };
        let grant_payload = serde_json::json!({
            "cidNumber": cid_number,
            "actorRoleCode": actor_role_code,
            "op": "revoke",
        });
        let passkey = match require_admin_security_grant(
            &state,
            &headers,
            &ctx,
            AdminActionType::CitizenOnchainPush,
            cid_number.as_str(),
            Some(&grant_payload),
        ) {
            Ok(proof) => proof,
            Err(resp) => return resp,
        };
        match state.db.find_citizen_by_cid(cid_number.as_str()) {
            Ok(Some(_)) => {}
            Ok(None) => return api_error(StatusCode::NOT_FOUND, 1004, "公民档案不存在"),
            Err(err) => {
                tracing::error!(error = %err, "query citizen by cid failed");
                return api_error(StatusCode::INTERNAL_SERVER_ERROR, 1004, "公民档案查询失败");
            }
        }
        let actor_cid_number = ctx.institution_cid_number.clone();
        let call = encode_revoke_cid_call(
            &actor_cid_number,
            actor_role_code.as_str(),
            cid_number.as_str(),
        );
        let prepared = match chain_submit::prepare_signing(&call, ctx.account_id.as_str()).await {
            Ok(v) => v,
            Err(err) => {
                tracing::error!(error = %err, "prepare revoke signing failed");
                return api_error(
                    StatusCode::BAD_GATEWAY,
                    1004,
                    "链签名载荷准备失败(链不可用)",
                );
            }
        };
        let issued_at = Utc::now();
        let expires_at = issued_at + Duration::seconds(SESSION_TTL_SECS);
        let request_id = format!("citizen-revoke-{}", Uuid::new_v4());
        let action = nodeon::institutions::chain_action_code(
            CITIZEN_IDENTITY_PALLET_INDEX,
            REVOKE_CID_CALL_INDEX,
        );
        let sign_request = match nodeon::qr::build_sign_request_bytes(
            request_id.as_str(),
            issued_at.timestamp(),
            expires_at.timestamp(),
            ctx.account_id.as_str(),
            &prepared.payload,
            action,
        ) {
            Ok(v) => v,
            Err(resp) => return resp,
        };
        let session = ChainSignSession {
            request_id: request_id.clone(),
            purpose: PURPOSE_CITIZEN_REVOKE.to_string(),
            account_id: ctx.account_id.clone(),
            call_data: call,
            nonce: prepared.nonce,
            signing_hash: prepared.signing_hash_hex.clone(),
            context: serde_json::json!({
                "cid_number": cid_number,
                "actor_role_code": actor_role_code,
            }),
            expires_at,
            consumed_at: None,
        };
        if let Err(err) =
            state
                .db
                .insert_chain_sign_session(&session, &passkey, &ctx.institution_cid_number)
        {
            tracing::error!(error = %err, "insert revoke session failed");
            return api_error(StatusCode::INTERNAL_SERVER_ERROR, 1004, "吊销会话落库失败");
        }
        nodeon::audit_runtime::append_audit_log(
            &state,
            "CITIZEN_REVOKE_PREPARE",
            &ctx.account_id,
            Some(cid_number.clone()),
            serde_json::json!({
                "cidNumber": cid_number,
                "requestId": request_id,
                "actorIp": actor_ip_from_headers(&headers),
            }),
        );
        Json(ApiResponse {
            code: 0,
            message: "ok".to_string(),
            data: PrepareCitizenRevokeOutput {
                request_id,
                cid_number,
                sign_request,
                expires_at: expires_at.timestamp(),
            },
        })
        .into_response()
    }

    #[cfg(test)]
    #[allow(clippy::expect_used, clippy::unwrap_used)]
    mod tests {
        registry_citizens_tests!(citizens_occupy);
    }

    /// 安全重提继续用原CID绑定期望核对；只有原目标仍待办理才允许重提。 / The security re-refer will continue to be checked with the original CID binding expectation; only the original target is still pending to be re-reletioned.
    pub(crate) async fn safe_module_resubmit(session: &ChainSignSession) -> bool {
        match finalized_binding_expectation(session) {
            Ok(Some((cid, expectation))) => {
                match nodeon::chain_identity::read_finalized_citizen_identity(&cid).await {
                    Ok(snapshot) => {
                        finalized_target_state(&snapshot, &expectation) == FinalizedTargetState::Pending
                    }
                    Err(error) => {
                        tracing::error!(error = %error, "read CID state for resubmit failed");
                        false
                    }
                }
            }
            Ok(None) => true,
            Err(_) => false,
        }
    }
    /// 使用原绑定核验函数，错误响应及链上确认条件保持。 / Using the original binding verification function, the error response and on-chain confirmation conditions are maintained.
    pub(crate) async fn verify_module_finalized_binding(
        session: &ChainSignSession,
        finalized: &nodeon::chain_submit::FinalizedChainSubmit,
    ) -> Result<Option<nodeon::chain_identity::FinalizedCitizenIdentity>, axum::response::Response> {
        let expectation = finalized_binding_expectation(session).map_err(|_| {
            api_error(
                StatusCode::INTERNAL_SERVER_ERROR,
                1004,
                "CID 绑定会话数据损坏",
            )
        })?;
        let Some((cid, expectation)) = expectation else {
            return Ok(None);
        };
        verify_finalized_binding_at(&cid, &expectation, finalized.block_hash).await.map(Some).map_err(|error| {
            tracing::error!(error = %error, tx_hash = %finalized.tx_hash, "wait finalized CID binding failed");
            api_error(StatusCode::BAD_GATEWAY, 2004, &format!("交易已提交({})但 CID 绑定未 finalized: {error}", finalized.tx_hash))
        })
    }
}
/// OnState 自持的护照号与护照有效期生成逻辑。 / OnState's self-held passport number and passport validity period generation logic.
pub(crate) mod passport_no {
    //! 生成唯一护照号，计算生效日期和按年龄确定的有效期。 / Generate a unique passport number to calculate the effective date and the validity period determined by age.

    use onpsql::db::SqlConnection;
    use blake2::digest::consts::U32;
    use blake2::{Blake2b, Digest};
    use chrono::{DateTime, Datelike, Duration, NaiveDate, Utc};

    type Blake2b256 = Blake2b<U32>;

    const MODULE_TAG: &[u8] = b"cid-cpms";
    const PASSPORT_NO_MAX_RETRY: u32 = 1000;
    const PASSPORT_BODY_SYMBOLS: usize = 8;
    const PASSPORT_CITY_NAMESPACE_COUNT: u64 = 512;
    const PASSPORT_BODY_SPACE: u64 = 1u64 << (PASSPORT_BODY_SYMBOLS * 5);
    const PASSPORT_LOCAL_CAPACITY: u64 = PASSPORT_BODY_SPACE / PASSPORT_CITY_NAMESPACE_COUNT;
    const PASSPORT_CITY_NAMESPACE_MULTIPLIER: u64 = 137;
    const PASSPORT_SEQ_MULTIPLIER: u64 = 1_103_515_245;
    const CROCKFORD_ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

    pub(crate) fn generate_passport_no_with_retry<C: postgres::GenericClient>(
        conn: &mut C,
        province_code: &str,
        city_code: &str,
        cid_number: &str,
    ) -> Result<String, String> {
        validate_passport_area_codes(province_code, city_code)?;
        if let Some(passport_no) = claim_recycled_passport_no(conn, cid_number)? {
            return Ok(passport_no);
        }

        let seq_key = format!(
            "passport_no:{}{}",
            province_code.trim().to_ascii_uppercase(),
            city_code.trim()
        );

        for _ in 0..PASSPORT_NO_MAX_RETRY {
            let seq = allocate_sequence(conn, &seq_key)?;
            let passport_no = build_passport_no(province_code, city_code, seq)?;
            if !passport_no_exists(conn, passport_no.as_str())? {
                return Ok(passport_no);
            }
        }

        Err("passport_no conflict, retry exhausted".to_string())
    }

    pub(crate) fn passport_validity_years(created_at: DateTime<Utc>, birth_date: NaiveDate) -> i32 {
        if age_at(created_at.date_naive(), birth_date) >= 16 {
            10
        } else {
            5
        }
    }

    pub(crate) fn passport_valid_from(created_at: DateTime<Utc>) -> String {
        created_at.format("%Y-%m-%d").to_string()
    }

    pub(crate) fn passport_valid_until(created_at: DateTime<Utc>, years: i32) -> String {
        let date = created_at.date_naive();
        let target_year = date.year() + years;
        let anniversary = NaiveDate::from_ymd_opt(target_year, date.month(), date.day())
            .or_else(|| NaiveDate::from_ymd_opt(target_year, 2, 28))
            .unwrap_or(date);
        (anniversary - Duration::days(1))
            .format("%Y-%m-%d")
            .to_string()
    }

    pub(crate) fn is_voting_age_at(today: NaiveDate, birth_date: NaiveDate) -> bool {
        age_at(today, birth_date) >= 16
    }

    fn age_at(today: NaiveDate, birth_date: NaiveDate) -> i32 {
        let mut age = today.year() - birth_date.year();
        if (today.month(), today.day()) < (birth_date.month(), birth_date.day()) {
            age -= 1;
        }
        age
    }

    fn validate_passport_area_codes(province_code: &str, city_code: &str) -> Result<(), String> {
        let province = province_code.trim();
        if province.len() != 2 || !province.chars().all(|c| c.is_ascii_alphabetic()) {
            return Err("invalid passport province_code".to_string());
        }
        passport_city_value(city_code).map(|_| ())
    }

    fn passport_city_namespace(province_code: &str, city_code: &str) -> Result<u64, String> {
        let city_value = passport_city_value(city_code)?;
        let offset = province_namespace_offset(province_code);
        // 用 0..511 置换把省内唯一 city_code 映射成城市隔离编号, / Use 0..511 to map the unique city_code in the province to the city quarantine number,
        // 护照号明文不直接暴露原始市代码。 / The passport number does not directly reveal the original city code.
        Ok((city_value * PASSPORT_CITY_NAMESPACE_MULTIPLIER + offset) % PASSPORT_CITY_NAMESPACE_COUNT)
    }

    fn passport_city_value(city_code: &str) -> Result<u64, String> {
        let city = city_code.trim();
        if city.len() != 3 || !city.chars().all(|c| c.is_ascii_digit()) {
            return Err("invalid passport city_code".to_string());
        }
        let city_value = city
            .parse::<u64>()
            .map_err(|_| "invalid passport city_code".to_string())?;
        if city_value == 0 || city_value >= PASSPORT_CITY_NAMESPACE_COUNT {
            return Err("invalid passport city_code".to_string());
        }
        Ok(city_value)
    }

    fn province_namespace_offset(province_code: &str) -> u64 {
        let mut hasher = Blake2b256::new();
        hasher.update(MODULE_TAG);
        hasher.update(b"|passport-city-offset|");
        hasher.update(province_code.trim().to_ascii_uppercase().as_bytes());
        let digest = hasher.finalize();
        u16::from_le_bytes([digest[0], digest[1]]) as u64 % PASSPORT_CITY_NAMESPACE_COUNT
    }

    fn scramble_passport_sequence(province_code: &str, city_code: &str, seq0: u64) -> u64 {
        let mut hasher = Blake2b256::new();
        hasher.update(MODULE_TAG);
        hasher.update(b"|passport-sequence-salt|");
        hasher.update(province_code.trim().to_ascii_uppercase().as_bytes());
        hasher.update(b"|");
        hasher.update(city_code.trim().as_bytes());
        let digest = hasher.finalize();
        let salt = u64::from_le_bytes([
            digest[0], digest[1], digest[2], digest[3], digest[4], digest[5], digest[6], digest[7],
        ]) & (PASSPORT_LOCAL_CAPACITY - 1);
        seq0.wrapping_mul(PASSPORT_SEQ_MULTIPLIER)
            .wrapping_add(salt)
            & (PASSPORT_LOCAL_CAPACITY - 1)
    }

    fn passport_check_char(source: &str) -> char {
        let mut hasher = Blake2b256::new();
        hasher.update(MODULE_TAG);
        hasher.update(b"|passport-no-check|");
        hasher.update(source.as_bytes());
        let digest = hasher.finalize();
        CROCKFORD_ALPHABET[(digest[0] & 0x1f) as usize] as char
    }

    fn crockford_fixed(value: u64, width: usize) -> String {
        let mut out = String::with_capacity(width);
        for pos in (0..width).rev() {
            let idx = ((value >> (pos * 5)) & 0x1f) as usize;
            out.push(CROCKFORD_ALPHABET[idx] as char);
        }
        out
    }

    fn build_passport_no(
        province_code: &str,
        city_code: &str,
        sequence: i64,
    ) -> Result<String, String> {
        let province = province_code.trim().to_ascii_uppercase();
        let seq0 = u64::try_from(sequence.saturating_sub(1))
            .map_err(|_| "passport_no capacity exhausted".to_string())?;
        if seq0 >= PASSPORT_LOCAL_CAPACITY {
            return Err("passport_no capacity exhausted".to_string());
        }

        let namespace = passport_city_namespace(&province, city_code)?;
        let scrambled_seq = scramble_passport_sequence(&province, city_code, seq0);
        let body_number = scrambled_seq * PASSPORT_CITY_NAMESPACE_COUNT + namespace;
        let body = crockford_fixed(body_number, PASSPORT_BODY_SYMBOLS);
        let source = format!("{province}{body}");
        let check = passport_check_char(&source);
        Ok(format!("{source}{check}"))
    }

    fn passport_no_exists<C: postgres::GenericClient>(
        conn: &mut C,
        passport_no: &str,
    ) -> Result<bool, String> {
        let row = conn
            .read_one(
                nodeon::sql::citizens::PASSPORT_NO_EXISTS_SELECT,
                &[&passport_no],
            )
            .map_err(|e| format!("passport lookup failed: {e}"))?;
        Ok(row.get(0))
    }

    /// 保存并返回最后已分配序号；首次为1，与公民和管理员计数含义一致。 / Save and return the last assigned serial number; the first time is 1, which is consistent with the meaning of citizens and administrators counting.
    fn allocate_sequence<C: postgres::GenericClient>(
        conn: &mut C,
        seq_key: &str,
    ) -> Result<i64, String> {
        let row = conn
            .read_one(
                nodeon::sql::citizens::ALLOCATE_SEQUENCE_INSERT,
                &[&seq_key],
            )
            .map_err(|e| format!("sequence alloc failed: {e}"))?;
        Ok(row.get(0))
    }

    fn claim_recycled_passport_no<C: postgres::GenericClient>(
        conn: &mut C,
        cid_number: &str,
    ) -> Result<Option<String>, String> {
        let row = conn
            .read_optional(
                nodeon::sql::citizens::CLAIM_RECYCLED_PASSPORT_NO_SELECT,
                &[],
            )
            .map_err(|e| format!("passport number recycle lookup failed: {e}"))?;

        let Some(row) = row else {
            return Ok(None);
        };
        let pool_id: String = row.get(0);
        let passport_no: String = row.get(1);
        let affected = conn
            .write_rows(
                nodeon::sql::citizens::CLAIM_RECYCLED_PASSPORT_NO_UPDATE,
                &[&cid_number, &pool_id],
            )
            .map_err(|e| format!("passport number recycle claim failed: {e}"))?;
        if affected != 1 {
            return Err("passport number recycle claim failed".to_string());
        }
        Ok(Some(passport_no))
    }

    #[cfg(test)]
    // 护照号测试依赖固定合法夹具，断言式解包仅用于测试失败定位。 / The passport number test relies on fixed legal fixtures, and assertions unpacking is only used for test failure positioning.
    #[allow(clippy::expect_used, clippy::unwrap_used)]
    mod tests {
        registry_citizens_tests!(passport);
    }
}

/// 公民业务的自动授权、内部岗位确定与签名前复查。 / Automatic authorization of citizen business, internal job determination and pre-signature review.
pub(crate) mod authorization {
    //! 公民业务自动授权：按当前机构、管理员、有效任职、业务权限和辖区判断。 / Automatic authorization of citizen business: judged according to the current institution, administrator, effective position, business authority and jurisdiction.
    //! 岗位只在后端确定并固定；公民回签和冷签提交只能复核原岗位，不能自动换岗。 / Positions are only determined and fixed at the back end; citizens' return visa and cold visa submission can only review the original position, and cannot be automatically changed.
    #![allow(clippy::result_large_err)]

    use super::{
        chain_identity::CitizenOnchainIdentityLevel,
        chain_identity::{ensure_record_in_admin_scope, IdentityOperations},
    };
    use axum::{http::StatusCode, response::Response};
    use nodeon::{
        api_error,
        authentication::login::AdminAuthContext,
        chain_identity::{
            read_finalized_citizen_identity, FinalizedCidStatus, FinalizedCitizenIdentity,
        },
        chain_runtime::identity_from_binding_parts,
        AppState,
    };

    async fn citizen_occupy_context(
        state: &AppState,
        ctx: &AdminAuthContext,
        requested: Option<&str>,
    ) -> Result<AdminAuthContext, axum::response::Response> {
        let current = onstate::access::registry_business_context(state, ctx, requested).await?;
        if !onstate::access::registry_business_scope(&current).can_write {
            return Err(api_error(
                StatusCode::FORBIDDEN,
                1003,
                "当前注册局缺少有效办理辖区",
            ));
        }
        Ok(current)
    }

    pub(super) async fn select_citizen_occupy_role(
        state: &AppState,
        ctx: &AdminAuthContext,
        requested: Option<&str>,
    ) -> Result<AdminAuthContext, axum::response::Response> {
        let current = citizen_occupy_context(state, ctx, requested).await?;
        match current.roles.as_slice() {
            [] => Err(api_error(StatusCode::FORBIDDEN, 1003, "当前登录无办理权限")),
            [_] => Ok(current),
            _ => Err(api_error(
                StatusCode::BAD_REQUEST,
                1001,
                "请选择本次办理岗位",
            )),
        }
    }

    async fn fetch_registry_business_assignments_at(
        identity: &nodeon::chain_runtime::NodeInstitutionIdentity,
        signer: &str,
        block: [u8; 32],
    ) -> Result<Vec<nodeon::institutions::InstitutionAssignmentView>, String> {
        use nodeon::institutions::fetch_active_assignments_at;

        let view = nodeon::chain_runtime::FinalizedChainView::connect_at(Some(block)).await?;
        let assignments = fetch_active_assignments_at(identity, &view, Some(signer)).await?;
        Ok(assignments.into_iter().filter(|assignment|
            entitybase::roles::is_registry_business_role(
                identity.cid_number.as_bytes(), assignment.role_code.as_bytes(),
            )
        ).collect())
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub(crate) enum CitizenOperation {
        OccupyCid,
        RegisterVotingIdentity,
        UpgradeCandidateIdentity,
        RegisterRealNameIdentity,
        RebindWallet,
        RevokeIdentity,
    }

    impl CitizenOperation {
        pub(crate) fn for_level(level: CitizenOnchainIdentityLevel) -> Self {
            match level {
                CitizenOnchainIdentityLevel::Voting => Self::RegisterVotingIdentity,
                CitizenOnchainIdentityLevel::Candidate => Self::UpgradeCandidateIdentity,
                CitizenOnchainIdentityLevel::RealName => Self::RegisterRealNameIdentity,
            }
        }

        fn call_index(self) -> u8 {
            use super::occupy::{OCCUPY_CID_CALL_INDEX, REGISTRAR_REBIND_CID_CALL_INDEX, REVOKE_CID_CALL_INDEX};
            match self {
                Self::OccupyCid => OCCUPY_CID_CALL_INDEX,
                Self::RegisterVotingIdentity => CitizenOnchainIdentityLevel::Voting.call_index(),
                Self::UpgradeCandidateIdentity => CitizenOnchainIdentityLevel::Candidate.call_index(),
                Self::RegisterRealNameIdentity => CitizenOnchainIdentityLevel::RealName.call_index(),
                Self::RebindWallet => REGISTRAR_REBIND_CID_CALL_INDEX,
                Self::RevokeIdentity => REVOKE_CID_CALL_INDEX,
            }
        }

    }

    pub(crate) fn occupy_scope(validated: &super::admin_entry::ValidatedCitizenInput) -> (&[u8], &[u8]) {
        let city = if validated.city_code.is_empty() { b"000".as_slice() } else { validated.city_code.as_bytes() };
        (validated.province_code.as_bytes(), city)
    }

    fn role_in_scope(actor_cid: &[u8], role_code: &[u8], scope: Option<(&[u8], &[u8])>) -> bool {
        if !entitybase::roles::is_registry_business_role(actor_cid, role_code) {
            return false;
        }
        let Some((province, city)) = scope else {
            return true;
        };
        if province.is_empty() || city.is_empty() {
            return false;
        }
        let Ok(parts) = genesis::cid::number::parse_cid_number_parts_bytes(actor_cid) else {
            return false;
        };
        if parts.institution == genesis::cid::code::FRG {
            return true;
        }
        if parts.institution != *b"CREG" {
            return false;
        }
        genesis::cid::number::cid_scope_codes(actor_cid).is_ok_and(|(actor_province, actor_city)| {
            actor_province.as_ref() == province && actor_city.as_ref() == city
        })
    }

    /// 所有候选均先通过同一机构、名册、有效任职、业务权限与辖区筛选。 / All candidates are first screened by the same institution, roster, valid position, business authority and jurisdiction.
    /// 此处的frozen只允许来自后端操作记录或冷签会话，不接受客户端指定。 / Frozen here only allows back-end operation records or cold signing sessions, and does not accept client designation.
    pub(crate) async fn resolve_operation_role_at(
        ctx: &AdminAuthContext,
        block_hash: [u8; 32],
        scope: Option<(&[u8], &[u8])>,
        frozen: Option<&str>,
    ) -> Result<String, Response> {
        onstate::access::ensure_registry_business(ctx)?;
        let identity =
            identity_from_binding_parts(&ctx.institution_code, Some(&ctx.institution_cid_number))
                .map_err(chain_read_error)?;
        let roles =
            fetch_registry_business_assignments_at(&identity, &ctx.account_id, block_hash)
                .await
                .map_err(chain_read_error)?
                .into_iter()
                .filter(|assignment| {
                    assignment.person_cid == ctx.person_cid
                        && ctx.roles.iter().any(|role| role.code == assignment.role_code)
                        && role_in_scope(
                            identity.cid_number.as_bytes(),
                            assignment.role_code.as_bytes(),
                            scope,
                        )
                })
                .map(|assignment| assignment.role_code)
                .collect::<Vec<_>>();
        choose_role(&roles, frozen)
    }

    fn chain_read_error(error: String) -> Response {
        tracing::error!(%error, "check citizen business authorization failed");
        api_error(StatusCode::BAD_GATEWAY, 2004, "业务权限核验失败，请重试")
    }

    fn choose_role(roles: &[String], frozen: Option<&str>) -> Result<String, Response> {
        if let Some(role) = frozen {
            return roles
                .iter()
                .find(|candidate| !candidate.is_empty() && candidate.as_str() == role)
                .cloned()
                .ok_or_else(|| {
                    api_error(
                        StatusCode::FORBIDDEN,
                        1003,
                        "本次业务授权已失效，请重新发起",
                    )
                });
        }
        // 多个岗位均满足完整授权时按稳定岗位码自动确定，不能依赖链读取返回顺序。 / When multiple positions meet the full authorization, they will be automatically determined according to the stable post code, and cannot rely on the chain to read the return order.
        roles
            .iter()
            .filter(|role| !role.is_empty())
            .min()
            .cloned()
            .ok_or_else(|| api_error(StatusCode::FORBIDDEN, 1003, "当前管理员无此业务办理权限"))
    }

    use identity::IdentityStage;

    fn ensure_identity_transition(
        operation: CitizenOperation,
        stage: IdentityStage,
    ) -> Result<(), Response> {
        let (target, error) = match operation {
            CitizenOperation::RegisterRealNameIdentity => (
                IdentityStage::RealName, "当前身份已实名，不能重复登记实名认证",
            ),
            CitizenOperation::RegisterVotingIdentity => (
                IdentityStage::Voting, "链上身份已存在，不能重复登记投票身份",
            ),
            CitizenOperation::UpgradeCandidateIdentity => (
                IdentityStage::Candidate, "已是竞选身份，不能再次更换或签名",
            ),
            _ => return Ok(()),
        };
        if stage.can_upgrade_to(target) {
            Ok(())
        } else {
            Err(api_error(StatusCode::CONFLICT, 1005, error))
        }
    }

    pub(crate) async fn resolve_operation_role(
        state: &AppState,
        ctx: &AdminAuthContext,
        cid: &str,
        operation: CitizenOperation,
        frozen: Option<&str>,
    ) -> Result<(String, FinalizedCitizenIdentity), Response> {
        onstate::access::ensure_registry_business(ctx)?;
        nodeon::cid::validate_cid_number_format(cid)
            .map_err(|_| api_error(StatusCode::BAD_REQUEST, 1001, "公民CID号格式错误"))?;
        let snapshot = read_finalized_citizen_identity(cid)
            .await
            .map_err(chain_read_error)?;
        if operation == CitizenOperation::OccupyCid {
            if !snapshot.is_unoccupied() {
                return Err(api_error(
                    StatusCode::CONFLICT,
                    1005,
                    "CID链上状态已变化，请重新发起占号",
                ));
            }
        } else if snapshot.cid_status != FinalizedCidStatus::Active
            || snapshot.active_binding().is_none()
        {
            return Err(api_error(
                StatusCode::CONFLICT,
                1005,
                "公民CID号未有效绑定或已吊销，不能办理",
            ));
        }
        let registered_by = snapshot.registrar_cid_number.as_deref();
        let own_registry = Some(ctx.institution_cid_number.as_bytes());
        let can_register = registered_by.is_some_and(|registrar| entitybase::roles::registry_can_handle_person(
            ctx.institution_cid_number.as_bytes(), registrar, super::chain_identity::is_first_identity(&snapshot),
        ));
        match operation {
            CitizenOperation::RegisterRealNameIdentity
                if !snapshot.supports_real_name =>
            {
                return Err(api_error(StatusCode::CONFLICT, 1005, "当前链不支持首次实名"));
            }
            CitizenOperation::RegisterVotingIdentity | CitizenOperation::UpgradeCandidateIdentity
            | CitizenOperation::RegisterRealNameIdentity
                if !can_register =>
            {
                return Err(api_error(StatusCode::FORBIDDEN, 1003, "该 CID 已归属其他注册局"));
            }
            CitizenOperation::RebindWallet if snapshot.backups.is_none() => {
                return Err(api_error(StatusCode::CONFLICT, 1005, "主账户和两个副账户须全部绑定后才能更换"));
            }
            CitizenOperation::RevokeIdentity if registered_by != own_registry => {
                return Err(api_error(StatusCode::FORBIDDEN, 1003, "只有归属注册局可以吊销该 CID"));
            }
            _ => {}
        }
        // prepare、complete和首次实际提交均复用该快照，不增加额外RPC；finalized恢复沿用原路径。 / Prepare, complete and the first actual submission reuse the snapshot without adding additional RPC; finalized recovery follows the original path.
        ensure_identity_transition(operation, snapshot.identity_stage())?;
        let scope = match operation {
            CitizenOperation::RegisterVotingIdentity | CitizenOperation::UpgradeCandidateIdentity
            | CitizenOperation::RegisterRealNameIdentity => {
                let record = state
                    .db
                    .find_citizen_by_cid(cid)
                    .map_err(|error| {
                        tracing::error!(%error, "read citizen authorization scope failed");
                        api_error(StatusCode::INTERNAL_SERVER_ERROR, 1004, "公民档案读取失败")
                    })?
                    .ok_or_else(|| api_error(StatusCode::NOT_FOUND, 1004, "公民档案不存在"))?;
                ensure_record_in_admin_scope(ctx, &record)?;
                Some((
                    record.province_code.into_bytes(),
                    record.city_code.into_bytes(),
                ))
            }
            CitizenOperation::RebindWallet | CitizenOperation::RevokeIdentity => snapshot
                .voting.as_ref().map(|identity| (
                    identity.residence_province_code.clone(),
                    identity.residence_city_code.clone(),
                ))
                .or_else(|| snapshot.real_name.and_then(|_| {
                    (!snapshot.residence_province_code.is_empty() && !snapshot.residence_city_code.is_empty())
                        .then(|| (snapshot.residence_province_code.clone(), snapshot.residence_city_code.clone()))
                })),
            CitizenOperation::OccupyCid => None,
        };
        let role = resolve_operation_role_at(
            ctx,
            snapshot.finalized_block_hash,
            scope
                .as_ref()
                .map(|(province, city)| (province.as_slice(), city.as_slice())),
            frozen,
        )
        .await?;
        Ok((role, snapshot))
    }

    fn check_identity_revision(
        operation: CitizenOperation,
        mut payload: &[u8],
        current_version: u64,
    ) -> Result<(), Response> {
        use codec::Decode;
        match operation {
            CitizenOperation::RegisterVotingIdentity =>
                identity::VotingIdentityPayload::<[u8; 32]>::decode(&mut payload).map(|_| ()),
            CitizenOperation::UpgradeCandidateIdentity =>
                identity::CandidateIdentityPayload::<[u8; 32]>::decode(&mut payload).map(|_| ()),
            CitizenOperation::RegisterRealNameIdentity =>
                identity::RealNameIdentityPayload::<[u8; 32]>::decode(&mut payload).map(|_| ()),
            _ => return Ok(()),
        }
        .and_then(|()| u64::decode(&mut payload))
        .map_err(|_| api_error(StatusCode::CONFLICT, 1005, "原交易身份版本无法读取"))
        .and_then(|expected| {
            if expected == current_version {
                Ok(())
            } else {
                Err(api_error(StatusCode::CONFLICT, 1005, "身份版本已变化，请重新签名"))
            }
        })
    }

    /// 只复查尚未提交的业务，已 finalized 的投影恢复不依赖当前岗位权限。 / Only review the business that has not been submitted, and the projection recovery that has been finalized does not depend on the current position authority.
    pub(crate) async fn recheck_submit(
        state: &AppState,
        ctx: &AdminAuthContext,
        session: &nodeon::transactions::session::ChainSignSession,
    ) -> Result<(), Response> {
        use super::occupy::{
            PURPOSE_CITIZEN_ADMIN_REBIND, PURPOSE_CITIZEN_IDENTITY_PUSH, PURPOSE_CITIZEN_OCCUPY,
            PURPOSE_CITIZEN_REVOKE,
        };
        let operation = match session.purpose.as_str() {
            PURPOSE_CITIZEN_OCCUPY => CitizenOperation::OccupyCid,
            PURPOSE_CITIZEN_ADMIN_REBIND => CitizenOperation::RebindWallet,
            PURPOSE_CITIZEN_REVOKE => CitizenOperation::RevokeIdentity,
            PURPOSE_CITIZEN_IDENTITY_PUSH => match session
                .context
                .get("identity_level")
                .and_then(|v| v.as_str())
            {
                Some("voting") => CitizenOperation::RegisterVotingIdentity,
                Some("candidate") => CitizenOperation::UpgradeCandidateIdentity,
                Some("real_name") => CitizenOperation::RegisterRealNameIdentity,
                _ => {
                    return Err(api_error(
                        StatusCode::CONFLICT,
                        1005,
                        "签名会话身份类型缺失",
                    ))
                }
            },
            _ => return onstate::access::ensure_registry_business(ctx),
        };
        let cid = session.context.get("cid_number").and_then(|v| v.as_str());
        let role = session
            .context
            .get("actor_role_code")
            .and_then(|v| v.as_str());
        if session
            .context
            .get("origin_institution_cid")
            .and_then(|v| v.as_str())
            != Some(ctx.institution_cid_number.as_str())
        {
            return Err(api_error(
                StatusCode::FORBIDDEN,
                1003,
                "签名会话不属于当前机构",
            ));
        }
        let (Some(cid), Some(role)) = (cid, role) else {
            return Err(api_error(
                StatusCode::CONFLICT,
                1005,
                "签名会话授权信息缺失",
            ));
        };
        use codec::Encode;
        let mut call_prefix = vec![super::occupy::CITIZEN_IDENTITY_PALLET_INDEX, operation.call_index()];
        (ctx.institution_cid_number.as_bytes(), role.as_bytes()).encode_to(&mut call_prefix);
        let payload_start = call_prefix.len();
        cid.as_bytes().encode_to(&mut call_prefix);
        if session.context["origin_role_code"].as_str() != Some(role)
            || !session.call_data.starts_with(&call_prefix)
        {
            return Err(api_error(StatusCode::FORBIDDEN, 1003, "原交易与办理机构、岗位或目标不一致"));
        }
        let (current_role, snapshot) = resolve_operation_role(state, ctx, cid, operation, Some(role)).await?;
        check_identity_revision(operation, &session.call_data[payload_start..], snapshot.identity_version)?;
        if operation == CitizenOperation::RebindWallet {
            use super::occupy::{FinalizedTargetState, finalized_binding_expectation, finalized_target_state};
            let (_, expectation) = finalized_binding_expectation(session)
                .map_err(|_| api_error(StatusCode::CONFLICT, 1005, "换绑会话缺少原钱包状态"))?
                .ok_or_else(|| api_error(StatusCode::CONFLICT, 1005, "换绑会话缺少原钱包状态"))?;
            if finalized_target_state(&snapshot, &expectation) != FinalizedTargetState::Pending {
                return Err(api_error(StatusCode::CONFLICT, 1005, "原钱包状态或换绑授权已变化，请重新签名"));
            }
        }
        if operation == CitizenOperation::RegisterRealNameIdentity {
            let record = state.db.find_citizen_by_cid(cid).map_err(chain_read_error)?
                .ok_or_else(|| api_error(StatusCode::NOT_FOUND, 1004, "实名档案不存在"))?;
            let commitment = crate::citizens::chain_identity::real_name_archive_commitment(
                &state.db, &record, snapshot.chain_now_seconds,
            )?;
            if session.context.get("real_name_archive").and_then(|value| value.as_str())
                != Some(hex::encode(commitment).as_str())
            {
                return Err(api_error(StatusCode::CONFLICT, 1005, "实名档案或资料已变化，请重新签名"));
            }
        }
        if operation == CitizenOperation::OccupyCid {
            let validated = session.context.get("validated").cloned()
                .and_then(|value| serde_json::from_value::<super::admin_entry::ValidatedCitizenInput>(value).ok())
                .ok_or_else(|| api_error(StatusCode::CONFLICT, 1005, "占号会话缺少办理辖区"))?;
            if !role_in_scope(ctx.institution_cid_number.as_bytes(), current_role.as_bytes(), Some(occupy_scope(&validated))) {
                return Err(api_error(StatusCode::FORBIDDEN, 1003, "当前岗位无权办理该辖区的占号"));
            }
        }
        Ok(())
    }

    #[cfg(test)]
    #[allow(clippy::expect_used, clippy::unwrap_used)]
    mod tests {
        registry_citizens_tests!(citizens_authorization);
    }
}
