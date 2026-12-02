//! 将链上创世公民及机构资料投影到所属注册局本地库。 / Project the information of Genesis citizens and institutions on the chain to the local library of the registry.

use crate::citizens::admin_entry::CitizenWrites;
use chrono::Utc;

use crate::citizens::model::{CitizenRecord, CitizenStatus};
use onchina::authentication::repo::active_node_binding;
use onchina::chain_identity::{read_finalized_citizen_identity, FinalizedCidStatus};
use onchina::chain_runtime::{institution_lookup, is_tier1_registry};
use onchina::codes::InstitutionCategory;
use onchina::database::Db;
use onchina::institutions::Institution;
use onchina::institutions::LegalRepresentative;

use primitives::cid::country::citizenchain::{
    CITIZENCHAIN_FOUNDATION, LEGAL_REPRESENTATIVE_CITIZEN_CID_NUMBER,
    LEGAL_REPRESENTATIVE_FAMILY_NAME, LEGAL_REPRESENTATIVE_GIVEN_NAME,
};
use primitives::cid::number::{cid_scope_codes, parse_cid_number_parts};

/// 从机构 CID 唯一解析 (province_code, city_code)。复用 primitives 权威单源 / Unique analysis from the agency CID (province_code, city_code). Reuse primitives authoritative single source
/// `cid_scope_codes`:机构 CID 的 R5 = 省2 + 市3;人主体 CID 去地域化、R5 不载省市, / `cid_scope_codes`: R5 of institutional CID = province 2 + city 3; human body CID de-regionalization, R5 does not contain provinces and cities,
/// 传入即 fail-closed 返回 Err(杜绝把号段误读成区划码,不自建第二真源)。 / Incoming is fail-closed to return Err (end to misread the number segment as a zoning code, and do not build the second real source by yourself).
fn split_province_city(cid_number: &str) -> Result<(String, String), String> {
    let (province, city) = cid_scope_codes(cid_number.as_bytes())
        .map_err(|e| format!("genesis cid {cid_number} scope invalid: {e}"))?;
    Ok((
        String::from_utf8_lossy(&province).into_owned(),
        String::from_utf8_lossy(&city).into_owned(),
    ))
}

fn citizen_exists(db: &Db, province_code: &str, cid_number: &str) -> Result<bool, String> {
    let province_code = province_code.to_string();
    let cid_number = cid_number.to_string();
    db.with_client(move |conn| {
        let row = conn
            .query_opt(
                "SELECT 1 FROM citizen WHERE province_code = $1 AND cid_number = $2",
                &[&province_code, &cid_number],
            )
            .map_err(|e| format!("query genesis citizen existence failed: {e}"))?;
        Ok(row.is_some())
    })
}

/// 联邦注册局启动时播种创世公民程伟;非联邦节点或已存在则跳过(幂等)。 / Seed the genesis citizen Cheng Wei when the Federal Registry starts; skip nonfederal nodes or an existing record idempotently.
///
/// 返回 `true` 表示本次真正写入了一条;`false` 表示按规则跳过。 / Returning `true` means that one is really written this time; `false` means skipping according to the rules.
pub(crate) fn seed_genesis_citizen_blocking(db: &Db) -> Result<bool, String> {
    let Some(binding) = active_node_binding(db)? else {
        return Ok(false); // 节点未绑定机构,不播种 / The node is not bound to the institution and does not sow seeds.
    };
    if !is_tier1_registry(binding.institution_code.as_str()) {
        return Ok(false); // 仅联邦注册局(Tier1)持有创世公民 / Only the Federal Registry (Tier1) holds Genesis citizens
    }

    let cid_number = LEGAL_REPRESENTATIVE_CITIZEN_CID_NUMBER.to_string();
    // 程伟为人主体 CN 号,去地域化、R5 不载省市;其居住地按创世设定 = 基金会同省市 / Cheng Wei is the main body CN number, de-regionalization, R5 does not contain provinces and cities; his residence is set according to the creation of the world = the foundation and the province and city
    // (贵州 GZ / 绥阳 018),故省市均取自基金会机构 CID,让程伟落在联邦库的"贵州/绥阳市"下。 / (Guizhou GZ / Suiyang 018), the provinces and cities are taken from the foundation institution CID, so that Cheng Wei falls under the "Guizhou/Suiyang City" of the federal treasury.
    let (province_code, city_code) = split_province_city(CITIZENCHAIN_FOUNDATION.cid_number)?;

    if citizen_exists(db, province_code.as_str(), cid_number.as_str())? {
        return Ok(false);
    }

    let rt = tokio::runtime::Runtime::new()
        .map_err(|e| format!("create genesis citizen chain runtime failed: {e}"))?;
    let snapshot = rt.block_on(read_finalized_citizen_identity(cid_number.as_str()))?;
    if snapshot.cid_status == FinalizedCidStatus::Missing {
        return Err("genesis citizen CID is missing from finalized chain".to_string());
    }
    let binding_revision = snapshot
        .binding_revision
        .ok_or_else(|| "genesis citizen binding revision missing".to_string())?;
    let audit_account_id = snapshot
        .account_id
        .ok_or_else(|| "genesis citizen account binding missing".to_string())?;
    let current_account_id = (snapshot.cid_status == FinalizedCidStatus::Active)
        .then(|| format!("0x{}", hex::encode(audit_account_id)));
    let creator_account_id = format!("0x{}", hex::encode(audit_account_id));
    let finalized_block_hash = format!("0x{}", hex::encode(snapshot.finalized_block_hash));
    let voting_eligible =
        snapshot.cid_status == FinalizedCidStatus::Active && snapshot.voting.is_some();
    let passport_valid_from = snapshot
        .voting
        .as_ref()
        .map(|identity| identity.passport_valid_from);
    let passport_valid_from = super::chain_date(passport_valid_from)?.unwrap_or_default();
    let passport_valid_until = snapshot
        .voting
        .as_ref()
        .map(|identity| identity.passport_valid_until);
    let passport_valid_until = super::chain_date(passport_valid_until)?.unwrap_or_default();
    let now = Utc::now();
    let record = CitizenRecord {
        id: 0, // 与普通投影共用数据库原子 ID 分配。 / Shared database atomic ID allocation with ordinary projection.
        cid_number: cid_number.clone(),
        // 链下正本(护照号/证件/居住地/护照有效期)留空,注册局后续补充,投影/播种不伪造。 / The original under the chain (passport number/certificate/place of residence/passport validity period) should be left blank, and the registry will supplement it later. The projection/sowing will not be forged.
        passport_no: String::new(),
        family_name: LEGAL_REPRESENTATIVE_FAMILY_NAME.to_string(),
        given_name: LEGAL_REPRESENTATIVE_GIVEN_NAME.to_string(),
        citizen_sex: String::new(),
        citizen_birth_date: String::new(),
        account_id: current_account_id,
        binding_revision,
        binding_block_number: Some(i64::from(snapshot.finalized_block_number)),
        binding_block_hash: Some(finalized_block_hash),
        citizen_status: if snapshot.cid_status == FinalizedCidStatus::Active {
            CitizenStatus::Normal
        } else {
            CitizenStatus::Revoked
        },
        voting_eligible,
        passport_valid_from,
        passport_valid_until,
        status_updated_at: Some(now.timestamp()),
        province_code,
        city_code,
        town_code: String::new(),
        birth_province_code: String::new(),
        birth_city_code: String::new(),
        birth_town_code: String::new(),
        archive_hash: None,
        onchain_tx_hash: None,
        onchain_block_number: None,
        onchain_at: None,
        // 创建来源只是链下审计字段；即使 CID 后续换绑，也不把它解释为当前控制账户。 / The creation source is only an off-chain audit field; even if the CID is subsequently changed, it is not interpreted as the current control account.
        creator_account_id,
        created_at: now,
        updater_account_id: None,
        updated_at: now,
    };
    db.upsert_citizen_row(&record)?;
    Ok(true)
}

fn institution_exists(db: &Db, cid_number: &str) -> Result<bool, String> {
    let cid_number = cid_number.to_string();
    db.with_client(move |conn| {
        let row = conn
            .query_opt(
                "SELECT 1 FROM identity WHERE cid_number = $1",
                &[&cid_number],
            )
            .map_err(|e| format!("query genesis institution existence failed: {e}"))?;
        Ok(row.is_some())
    })
}

/// 市/省注册局启动时回填其作用域内的创世私权机构(基金会)。 / When the municipal/provincial registration bureau is launched, it is re-filled in the private rights institution (foundation) in its scope.
///
/// 仅当本节点作用域(其自身机构 CID 的省市)== 基金会所在省市(绥阳)时回填;联邦节点不做 / Only when the scope of this node (the province and city of its own institution CID) == the province and city where the foundation is located (Suiyang) is filled in; the federal node does not do
/// (它按 M3 drill-in 投影);本地已存在则跳过(幂等)。需读链(`institution_lookup` 已查 / (it uses the M3 drill-in projection); skip existing local records idempotently. A chain read is required; institution_lookup has already queried
/// PrivateEntity);链不可达则返回 Err,由调用方告警跳过,不阻断启动。 / PrivateEntity); If the chain cannot be reached, it will return Err, which will be skipped by the caller's alarm and will not block the start.
///
/// 返回 `true` 表示本次真正写入;`false` 表示按规则跳过。 / Returning `true` means that this is really written; `false` means skipping according to the rule.
pub(crate) fn backfill_genesis_private_blocking(db: &Db) -> Result<bool, String> {
    let Some(binding) = active_node_binding(db)? else {
        return Ok(false);
    };
    if is_tier1_registry(binding.institution_code.as_str()) {
        return Ok(false); // 联邦节点走 M3,不做市级私权回填 / Federal node goes M3, do not fill in municipal private rights
    }
    let foundation_cid = CITIZENCHAIN_FOUNDATION.cid_number.to_string();
    let (found_province, found_city) = split_province_city(foundation_cid.as_str())?;
    let (node_province, node_city) = split_province_city(binding.institution_cid_number.as_str())?;
    if node_province != found_province || node_city != found_city {
        return Ok(false); // 基金会不在本注册局作用域 / The foundation is not in the scope of this registry.
    }
    if institution_exists(db, foundation_cid.as_str())? {
        return Ok(false);
    }

    // 读链权威:基金会私权机构信息(institution_lookup 依次查公权/私权,私权命中)。 / Read chain authority: information of the foundation's private rights institutions (institution_lookup check public rights/private rights in turn, private rights hit).
    let rt = tokio::runtime::Runtime::new()
        .map_err(|e| format!("build genesis private backfill runtime failed: {e}"))?;
    let chain_inst = rt
        .block_on(institution_lookup(foundation_cid.as_str()))?
        .ok_or_else(|| format!("genesis foundation {foundation_cid} not found on chain"))?;

    let parts = parse_cid_number_parts(foundation_cid.as_str())
        .map_err(|e| format!("genesis foundation cid invalid: {e}"))?;
    // 中文注释：法定代表人姓名与账户均以链上创世记录为权威，不从本地补造或覆盖。 / Chinese annotation: The name and account of the legal representative are based on the creation record on the chain, and are not made up or covered locally.
    let legal_representative = chain_inst
        .legal_representative
        .map(|lr| LegalRepresentative {
            family_name: String::from_utf8_lossy(&lr.family_name).into_owned(),
            given_name: String::from_utf8_lossy(&lr.given_name).into_owned(),
            cid_number: String::from_utf8_lossy(&lr.cid_number).into_owned(),
            account_id: lr
                .account_id
                .map(|account| format!("0x{}", hex::encode(account))),
        });
    let now = Utc::now();
    // 私权列表 SQL 要求 private_type 非空;链上无此字段,按机构码确定性派生(基金会 SFGY → WELFARE)。 / Private rights list SQL requires private_type to be non-empty; there is no such field on the chain, derived according to institutional code certainty (foundation SFGY → WELFARE).
    let derived_private_type = onchina::institutions::private_type_code_from_institution_code(
        &parts.institution_code_text,
    )
    .map(str::to_string);
    let inst = Institution {
        status: "ACTIVE".to_string(),
        chain_status: Some("ACTIVE_ON_CHAIN".to_string()),
        subject_property: Institution::subject_property_for_code(&parts.institution_code_text)?,
        cid_number: foundation_cid.clone(),
        full_name: Some(String::from_utf8_lossy(&chain_inst.full_name).into_owned()),
        short_name: Some(String::from_utf8_lossy(&chain_inst.short_name).into_owned()),
        full_name_zh: Some(String::from_utf8_lossy(&chain_inst.full_name_zh).into_owned()),
        short_name_zh: Some(String::from_utf8_lossy(&chain_inst.short_name_zh).into_owned()),
        full_name_en: Some(String::from_utf8_lossy(&chain_inst.full_name_en).into_owned()),
        short_name_en: Some(String::from_utf8_lossy(&chain_inst.short_name_en).into_owned()),
        category: InstitutionCategory::PrivateInstitution,
        p1: if parts.profit { "1" } else { "0" }.to_string(),
        // 行政区名字不入库(china.sqlite 单源,读时派生),只存代码。 / The name of the administrative district is not included in the library (china.sqlite single source, derived when reading), only the code is stored.
        province_name: String::new(),
        city_name: String::new(),
        town_name: String::new(),
        province_code: found_province,
        city_code: found_city,
        town_code: String::from_utf8_lossy(&chain_inst.town_code).into_owned(),
        institution_code: parts.institution_code_text,
        education_type: None,
        private_type: derived_private_type,
        partnership_kind: None,
        has_legal_personality: Some(true), // 私权法人 / Private legal person
        parent_cid_number: None,
        legal_representative,
        photo_path: None,
        photo_name: None,
        photo_mime: None,
        photo_size: None,
        creator_account_id: None, // 链上创世投影无独立创建人 / There is no independent creator in the chain creation projection.
        created_at: now,
    };
    db.upsert_institution_row(&inst)?;
    Ok(true)
}

#[cfg(test)]
#[path = "../tests/projection_genesis.rs"]
mod tests;
