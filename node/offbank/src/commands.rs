//! 提供清算行节点登记状态、PeerID及端点连通性测试命令。

use crate::health::OffbankNodeOnChainInfo;
use crate::health::ConnectivityTestReport;
use codec::{DecodeAll, Encode};
use nodeclient::signing;
use nodeclient::signing::VoteSignRequestResult;
use nodeclient::signing::build_sign_request_from_call_data;
use nodedesktop::constants::RPC_RESPONSE_LIMIT_SMALL;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use serde_json::json;
use sp_runtime::AccountId32;
use std::time::Duration;
use tauri::AppHandle;

const RPC_REQUEST_TIMEOUT: Duration = Duration::from_secs(3);

fn rpc_post(method: &str, params: Value) -> Result<Value, String> {
    nodedesktop::rpc::rpc_post(
        method,
        params,
        RPC_REQUEST_TIMEOUT,
        RPC_RESPONSE_LIMIT_SMALL,
    )
}

/// 仅返回非机密设置和实际运行状态。密钥选择与导入全部在原生端完成。
#[tauri::command]
pub async fn offbank_https_status(app: AppHandle, cid: String) -> Result<crate::tls::Status, String> {
    tauri::async_runtime::spawn_blocking(move || {
        crate::tls::status(&nodedesktop::security::national_data_dir(&app)?, &cid)
    }).await.map_err(|_| "读取 HTTPS 状态中断".to_string())?
}

#[tauri::command]
pub async fn configure_offbank_https(app: AppHandle, settings: crate::tls::Settings)
    -> Result<crate::tls::Status, String>
{
    tauri::async_runtime::spawn_blocking(move || {
        crate::tls::configure(&app, &nodedesktop::security::national_data_dir(&app)?, settings)
    }).await.map_err(|_| "更新 HTTPS 配置中断".to_string())?
}

/// 链上查询某机构的清算行节点声明信息。返回 None = 该机构未声明节点。
#[tauri::command]
pub async fn query_offbank_node_info(
    app: AppHandle,
    cid_number: String,
) -> Result<Option<OffbankNodeOnChainInfo>, String> {
    let status = nodecontrol::identity::current_status(&app)?;
    if !status.running {
        return Err("节点未运行,无法查询链上数据".to_string());
    }
    tauri::async_runtime::spawn_blocking(move || {
        crate::health::fetch_offbank_node(&cid_number)
    })
    .await
    .map_err(|e| format!("query_offbank_node_info task failed:{e}"))?
}

/// 通过 RPC `system_localPeerId` 拿本机 libp2p PeerId。 / Get the native libp2p PeerId through RPC `system_localPeerId`.
#[tauri::command]
pub async fn query_local_peer_id(app: AppHandle) -> Result<String, String> {
    let status = nodecontrol::identity::current_status(&app)?;
    if !status.running {
        return Err("节点未运行,无法查询 PeerId".to_string());
    }
    tauri::async_runtime::spawn_blocking(|| {
        let v = rpc_post("system_localPeerId", Value::Array(vec![]))?;
        v.as_str()
            .map(str::to_string)
            .ok_or_else(|| "system_localPeerId 返回格式无效".to_string())
    })
    .await
    .map_err(|e| format!("query_local_peer_id task failed:{e}"))?
}

/// 期望的链身份来自本机创世块，不接受远端自报的链前缀。
fn probe(domain:&str, port:u16, cid:&str, peer:&str) -> Result<ConnectivityTestReport,String> {
    let identity=crate::health::Identity::new(signing::fetch_genesis_hash()?,cid,peer)?;
    Ok(crate::health::run_endpoint_connectivity_test(domain,port,&identity))
}

#[tauri::command]
pub async fn test_offbank_endpoint_connectivity(
    domain: String,
    port: u16,
    expected_peer_id: String,
    offbank_cid: String,
) -> Result<ConnectivityTestReport, String> {
    tauri::async_runtime::spawn_blocking(move ||probe(&domain,port,&offbank_cid,&expected_peer_id))
        .await.map_err(|_| "清算行自测线程中断".to_string())?
}

/// 桌面宿主仅交付本机既有库读取入口，不经前端传数据库地址。
pub struct LedgerReader(pub fn(&str) -> Result<onpsql::Pool, String>);

use tauri::Manager;
use nodeon::offbank::Snapshot;
fn check_exit(snapshot: &Snapshot, at: &str, cid: &str, amount: u128, reader: &LedgerReader) -> Result<(), String> {
        if snapshot.count != 0 || snapshot.liability != 0 {
            return Err("仍有开户或用户负债".into());
        }
        if snapshot.free != amount || nodeon::offbank::balance(rpc_post,at, &snapshot.reserve)?.data.reserved != 0 {
            return Err("余额已变更或仍有保留资金".into());
        }
        if rpc_post("system_localPeerId", json!([]))?
            .as_str()
            .map(str::as_bytes)
            != Some(snapshot.info.peer_id.as_slice())
        {
            return Err("请在本行登记节点核对本地账本".into());
        }
        let pool = (reader.0)(cid)?;
        crate::ledger::OffbankLedger::check_exit(
            &pool,
            &snapshot.offbank,
            signing::fetch_genesis_hash()?.into(),
            at.parse().map_err(|_| "最终块无效")?,
            snapshot.seq,
        )
    }

/// 注销联署所需的最低限度信息，最终提交前重新校验链和本机账本。
#[tauri::command]
pub async fn offbank_exit_snapshot(cid: String) -> Result<Value, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let at = nodeclient::query::fetch_finalized_head()?;
        let snap = Snapshot::read(rpc_post, &at, &cid)?;
        Ok(json!({"balance":snap.free.to_string(),"liability":snap.liability.to_string(),
            "count":snap.count.to_string(),"source":nodeon::offbank::wire(snap.reserve.encode()),
            "main":nodeon::offbank::wire(snap.main.encode()),
            "exitFee":genesis::core_const::calculate_onchain_fee(snap.free).to_string()}))
    }).await.map_err(|_|"注销预核任务中断".to_string())?
}

/// 桌面只追踪登记、变更和注销的最终执行结果。
#[tauri::command]
pub async fn offbank_result(tx_hash: Option<String>, cursor: u32) -> Result<Value, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let value=nodeon::offbank::result(|method, params| nodedesktop::rpc::rpc_post(
            method,params,Duration::from_secs(15),nodedesktop::constants::RPC_RESPONSE_LIMIT_LARGE),tx_hash,cursor)?;
        if !matches!(value["state"].as_str(), None|Some("registered"|"updated"|"closed"|"failed"|"pending")){
            return Err("不属于登记管理交易".into());
        }
        Ok(value)
    }).await.map_err(|_|"登记查单任务中断".to_string())?
}
/// 只在登记窗口中传递联署原文和回执。最终提交重新核实名册、钱包和全部签名。
#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Registration {
    amount: String,
    expected: String,
    expires_at: u64,
    nonce: u32,
    receipts: Vec<Receipt>,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Receipt {
    role: String,
    person: String,
    request_id: String,
    response: String,
}

fn account(key: &str) -> Result<AccountId32, String> {
    Ok(AccountId32::new(
        parse_signer_public_key(key)?
            .1
            .try_into()
            .map_err(|_| "签署账户无效")?,
    ))
}

fn roster(cid: &str) -> Result<(String, offbank::ConfigurationState), String> {
    let block = signing::rpc_post("chain_getFinalizedHead", json!([]))?;
    let at = block.as_str().ok_or("缺少最终块")?;
    Ok((at.into(), roster_at(cid, at)?.ok_or("机构未登记")?))
}

fn roster_at(cid: &str, at: &str) -> Result<Option<offbank::ConfigurationState>, String> {
    let raw = signing::rpc_post(
        "state_call",
        json!([
            "InstitutionApi_system_management_state",
            format!("0x{}", hex::encode(cid.as_bytes().encode())),
            at
        ]),
    )?;
    let bytes = hex::decode(raw.as_str().ok_or("名册无效")?.trim_start_matches("0x"))
        .map_err(|_| "名册无效")?;
    Option::<offbank::ConfigurationState>::decode_all(&mut bytes.as_slice())
        .map_err(|_| "名册损坏".into())
}

type PrivateCid = privateentity::CidNumberOf<runtime::Runtime>;
type AccountName = privateentity::AccountNameOf<runtime::Runtime>;

/// 节点登记从一个最终块读取链上资料。任职索引仅用于定位机构，席位由链上现任名册复核。
#[tauri::command]
pub async fn find_offbank_registration_candidates(wallet: String) -> Result<Vec<Value>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let wallet = account(&wallet)?;
        let at = nodeclient::query::fetch_finalized_head()?;
        registration_candidates(
            &wallet,
            &|key| nodeclient::query::fetch_storage_at(key, &at),
            &|prefix, cursor| nodeclient::query::fetch_keys_paged_at(prefix, 128, cursor, &at),
            &|cid| roster_at(cid, &at),
        )
    }).await.map_err(|_| "清算行机构查询中断")?
}

type ReadStorage<'a> = dyn Fn(&str) -> Result<Option<String>, String> + 'a;

fn registration_storage<T: DecodeAll>(read: &ReadStorage<'_>, key: impl AsRef<[u8]>) -> Result<Option<T>, String> {
    decode_registration_storage(read, &format!("0x{}", hex::encode(key)))
}

fn decode_registration_storage<T: DecodeAll>(read: &ReadStorage<'_>, key: &str) -> Result<Option<T>, String> {
    read(key)?.map(|raw| {
        let bytes = hex::decode(raw.strip_prefix("0x").ok_or("链上记录缺少十六进制前缀")?)
            .map_err(|_| "链上记录编码无效")?;
        T::decode_all(&mut bytes.as_slice()).map_err(|_| "链上记录无法解码".into())
    }).transpose()
}

fn registration_candidates(
    wallet: &AccountId32,
    read: &ReadStorage<'_>,
    page: &dyn Fn(&str, Option<&str>) -> Result<Vec<String>, String>,
    roster: &dyn Fn(&str) -> Result<Option<offbank::ConfigurationState>, String>,
) -> Result<Vec<Value>, String> {
    let Some(person): Option<identity::CidNumberBound> =
        registration_storage(read, identity::CidByAccountId::<runtime::Runtime>::hashed_key_for(wallet))?
    else { return Ok(Vec::new()); };
    if !genesis::cid::number::parse_cid_number_parts_bytes(&person)
        .is_ok_and(|parts| matches!(&parts.institution, b"CTZN" | b"NATP"))
        || registration_wallet(read, &person)?.as_ref() != Some(wallet)
    { return Ok(Vec::new()); }
    let record: Option<identity::CidRecord<runtime::BlockNumber>> =
        registration_storage(read, identity::CidRegistry::<runtime::Runtime>::hashed_key_for(&person))?;
    if !record.is_some_and(|r| r.status == identity::CidRecordStatus::Active && r.revoked_at.is_none()) {
        return Ok(Vec::new());
    }

    if !registration_storage::<bool>(read, privateentity::AssignmentIndexReady::<runtime::Runtime>::hashed_key())?
        .unwrap_or(false)
    {
        return Err("链上人员任职索引尚未就绪".into());
    }

    let prefix = nodeclient::query::map_key("PrivateEntity", "PersonAssignments", &person.encode());
    let mut cursor: Option<String> = None;
    let mut institutions = std::collections::BTreeSet::new();
    loop {
        let keys = page(&prefix, cursor.as_deref())?;
        if keys.is_empty() { break; }
        if keys.len() > 128 { return Err("机构任职索引分页无效".into()); }
        for key in keys {
            if cursor.as_ref().is_some_and(|prev| prev >= &key) {
                return Err("机构任职索引未向前分页".into());
            }
            let (cid, role) = registration_assignment(&key, &prefix, &person)?;
            if [entitybase::roles::ROLE_CODE_LEGAL_REPRESENTATIVE, entitybase::roles::ROLE_CODE_SYSTEM_ADMINISTRATOR]
                .contains(&role.as_slice())
            {
                institutions.insert(cid);
            }
            cursor = Some(key);
        }
    }
    let mut candidates = Vec::new();
    for cid in institutions {
        if let Some(candidate) = registration_candidate(read, roster, &cid, wallet)? {
            candidates.push(candidate);
        }
    }
    Ok(candidates)
}

/// 只接受本人的规范索引键，拒绝越界、错误哈希及尾部数据。
fn registration_assignment(
    key: &str, prefix: &str, person: &identity::CidNumberBound,
) -> Result<(PrivateCid, privateentity::roles::RoleCodeOf), String> {
    let suffix = key.strip_prefix(prefix).and_then(|s| s.get(32..)).ok_or("机构任职索引无效")?;
    let tail = hex::decode(suffix).map_err(|_| "机构任职索引无效")?;
    let reference = <(PrivateCid, privateentity::roles::RoleCodeOf)>::decode_all(&mut tail.as_slice())
        .map_err(|_| "机构任职索引无法解码")?;
    let expected = privateentity::PersonAssignments::<runtime::Runtime>::hashed_key_for(person, &reference);
    if key != format!("0x{}", hex::encode(expected)) {
        return Err("机构任职索引键不匹配".into());
    }
    Ok(reference)
}

fn registered_institution(
    read: &ReadStorage<'_>, cid: &PrivateCid,
) -> Result<Option<privateentity::InstitutionInfoOf<runtime::Runtime>>, String> {
    use genesis::cid::{code, number};
    let self_key = privateentity::SelfRegistrations::<runtime::Runtime>::hashed_key_for(cid);
    if read(&format!("0x{}", hex::encode(self_key)))?.is_some() {
        return Ok(None);
    }
    let Some(registrar): Option<PrivateCid> = registration_storage(
        read, privateentity::InstitutionRegistrarByCid::<runtime::Runtime>::hashed_key_for(cid),
    )? else { return Ok(None); };
    if !number::parse_cid_number_parts_bytes(&registrar)
        .is_ok_and(|p| p.institution == code::FRG || p.institution == *b"CREG")
    { return Ok(None); }
    let info: Option<privateentity::InstitutionInfoOf<runtime::Runtime>> = registration_storage(
        read, privateentity::Institutions::<runtime::Runtime>::hashed_key_for(cid),
    )?;
    Ok(info.filter(|i| number::parse_cid_number_parts_bytes(cid)
        .is_ok_and(|p| p.institution == i.institution_code)))
}

/// 节点仅筛选登记候选，正式注册仍由现行 Runtime 校验资格和账户。
fn registration_institution(
    read: &ReadStorage<'_>, cid: &PrivateCid,
) -> Result<Option<(String, AccountId32, AccountId32)>, String> {
    use genesis::cid::code;
    let Some(info) = registered_institution(read, cid)? else { return Ok(None); };
    match info.institution_code {
        code::SFGF => {},
        code::UNIN => {
            let Some(parent): Option<PrivateCid> = registration_storage(
                read, privateentity::RegisteredParent::<runtime::Runtime>::hashed_key_for(cid),
            )? else { return Ok(None); };
            if !entitybase::institution::institution_parent_covers(&parent, cid)
                || !registered_institution(read, &parent)?.is_some_and(|p| p.institution_code == code::SFGF)
            { return Ok(None); }
        }
        _ => return Ok(None),
    }
    let Some(main) = registration_account(read, cid, offbank::offbank_check::ACCOUNT_NAME_MAIN)? else { return Ok(None); };
    let Some(reserve) = registration_account(read, cid, offbank::offbank_check::ACCOUNT_NAME_CLEARING)? else { return Ok(None); };
    let name = if info.full_name_zh.is_empty() { info.full_name } else { info.full_name_zh };
    Ok(Some((String::from_utf8(name.to_vec()).map_err(|_| "机构名称编码无效")?, main, reserve)))
}

fn registration_account(
    read: &ReadStorage<'_>, cid: &PrivateCid, name: &[u8],
) -> Result<Option<AccountId32>, String> {
    let name = AccountName::try_from(name.to_vec()).map_err(|_| "机构账户名越界")?;
    // 排除公权分区同名或同地址记录，消费链上实际账户正反向索引。
    if read(&nodeclient::query::double_map_key("PublicEntity", "InstitutionAccounts", &cid.encode(), &name.encode()))?.is_some() {
        return Ok(None);
    }
    let Some(info): Option<privateentity::InstitutionAccountInfoOf<runtime::Runtime>> = registration_storage(
        read, privateentity::InstitutionAccounts::<runtime::Runtime>::hashed_key_for(cid, &name),
    )? else { return Ok(None); };
    if read(&nodeclient::query::map_key("PublicEntity", "AccountRegisteredCid", &info.account_id.encode()))?.is_some() {
        return Ok(None);
    }
    let owner: Option<entitybase::accounts::RegisteredInstitution<PrivateCid, AccountName>> =
        registration_storage(read, privateentity::AccountRegisteredCid::<runtime::Runtime>::hashed_key_for(&info.account_id))?;
    Ok(owner.filter(|r| &r.cid_number == cid && r.account_name == name).map(|_| info.account_id))
}

fn registration_candidate(
    read: &ReadStorage<'_>, roster: &dyn Fn(&str) -> Result<Option<offbank::ConfigurationState>, String>,
    cid: &PrivateCid, wallet: &AccountId32,
) -> Result<Option<Value>, String> {
    let key = nodeclient::query::map_key("Offbank", "OffbankNodes", &cid.encode());
    if read(&key)?.is_some() { return Ok(None); }
    let Some((full_name, main, reserve)) = registration_institution(read, cid)? else { return Ok(None); };
    if reserve == main || &reserve == wallet { return Ok(None); }
    let cid = std::str::from_utf8(cid.as_slice()).map_err(|_| "机构 CID 无效")?;
    let Some(state) = roster(cid)? else { return Ok(None); };
    let mut seats = Vec::new();
    let mut can_start = false;
    for signer in &state.signers {
        let role = std::str::from_utf8(&signer.role).map_err(|_| "岗位无效")?;
        let person = std::str::from_utf8(&signer.person).map_err(|_| "人员 CID 无效")?;
        let account = registration_wallet(read, &signer.person)?;
        let mine = account.as_ref() == Some(wallet);
        can_start |= mine;
        seats.push(json!({"role":role,"person":person,"mine":mine,"bound":account.is_some(),
            "representative":signer.role==entitybase::roles::ROLE_CODE_LEGAL_REPRESENTATIVE}));
    }
    Ok(can_start.then(||json!({"cidNumber":cid,"fullName":full_name,
        "walletKey":format!("0x{}",hex::encode(wallet.encode())),"seats":seats})))
}

#[tauri::command]
pub fn quote_offbank_registration(amount: String) -> Result<String,String> {
    let fen = amount.parse::<u128>().map_err(|_|"注册资本金额无效")?;
    Ok(genesis::core_const::calculate_onchain_fee(fen).to_string())
}

fn seat(
    at: &str,
    state: &offbank::ConfigurationState,
    role: &str,
    person: &str,
) -> Result<(offbank::ConfigurationSigner, AccountId32), String> {
    let signer = offbank::ConfigurationSigner {
        role: role.as_bytes().to_vec(),
        person: person.as_bytes().to_vec(),
    };
    if !state.signers.contains(&signer) {
        return Err("无有效任职".into());
    }
    let wallet = seat_wallet(at, &signer.person)?.ok_or("缺少有效签署钱包")?;
    Ok((signer, wallet))
}

/// 区分链上未绑定与读取失败，候选界面不得把查询失败显示成无结果。
fn seat_wallet(at: &str, person: &[u8]) -> Result<Option<AccountId32>, String> {
    registration_wallet(&|key|nodeclient::query::fetch_storage_at(key, at), person)
}

fn registration_wallet(read: &ReadStorage<'_>, person: &[u8]) -> Result<Option<AccountId32>, String> {
    let person = identity::CidNumberBound::try_from(person.to_vec()).map_err(|_| "人员 CID 无效")?;
    let Some(wallet): Option<AccountId32> = registration_storage(
        read, identity::AccountIdByCid::<runtime::Runtime>::hashed_key_for(&person),
    )? else { return Ok(None); };
    let reverse: Option<identity::CidNumberBound> = registration_storage(
        read, identity::CidByAccountId::<runtime::Runtime>::hashed_key_for(&wallet),
    )?;
    Ok((reverse.as_ref() == Some(&person)).then_some(wallet))
}

struct VerifiedRegistration {
    amount: u128,
    expected: [u8; 32],
    expires_at: u64,
    approvals: Vec<offbank::RoleApproval<AccountId32>>,
}

impl Registration {
    fn verify(
        &self,
        key: &str,
        cid: &str,
        role: &str,
        peer: &str,
        domain: &str,
        port: u16,
        next: Option<(&str, &str)>,
        exit: Option<&LedgerReader>,
    ) -> Result<(VerifiedRegistration, Option<Value>, bool), String> {
        use offbank::batch_item::{approval_message, management_digest, registration_payload};
        let amount = self.amount.parse::<u128>().map_err(|_| "注资金额无效")?;
        if amount.to_string() != self.amount
            || (exit.is_none() && amount < offbank::solvency::MIN_CAPITAL)
        {
            return Err("最低注资一百万元".into());
        }
        let now = signing::now_secs()?;
        let (at, state) = roster(cid)?;
        let who = account(key)?;
        if self.expected != hex::encode(state.hash)
            || self.expires_at <= now
            || self.expires_at > now + signing::DEFAULT_TTL_SECS
            || self.nonce
                != signing::fetch_nonce(&signing::signer_account_id_from_public_key(key)?)?
            || self.receipts.len() > state.signers.len()
        {
            return Err("登记状态已变化，请重新联署".into());
        }
        let payload = if let Some(reader) = exit {
            let snapshot = Snapshot::read(rpc_post, &at, cid)?;
            check_exit(&snapshot, &at, cid, amount, reader)?;
            offbank::batch_item::exit_payload(
                signing::fetch_genesis_hash()?,
                cid.as_bytes(),
                role.as_bytes(),
                &who,
                &snapshot.info,
                snapshot.registration_id,
                &snapshot.reserve,
                &snapshot.main,
                amount,
                state.hash,
                self.expires_at,
                self.nonce.checked_add(1).ok_or("序号越界")?,
            )
        } else {
            registration_payload(
                signing::fetch_genesis_hash()?,
                cid.as_bytes(),
                role.as_bytes(),
                &who,
                peer.as_bytes(),
                domain.as_bytes(),
                port,
                amount,
                state.hash,
                self.expires_at,
                self.nonce.checked_add(1).ok_or("序号越界")?,
            )
        };
        let mut signed = std::collections::BTreeSet::new();
        let mut approvals = Vec::new();
        for r in &self.receipts {
            let (signer, wallet) = seat(&at, &state, &r.role, &r.person)?;
            let response: signing::QrSignResponse =
                serde_json::from_str(&r.response).map_err(|_| "联署回执无效")?;
            let hash = management_digest(&approval_message(&payload, &signer));
            if response.proto != signing::QR_V1
                || response.kind != signing::QR_KIND_SIGN_RESPONSE
                || response.id != r.request_id
                || response.expires_at != self.expires_at
                || account(&response.body.signer_public_key)? != wallet
                || !signing::verify_message_signature(wallet.as_ref(), &hash, &response.body)?
                || !signed.insert(signer)
            {
                return Err("联署不匹配或重复".into());
            }
            approvals.push(offbank::RoleApproval {
                role: r.role.as_bytes().to_vec(),
                signer: wallet,
                signature: signing::message_signature_wire(&response.body)?,
            });
        }
        let ready = approvals
            .iter()
            .any(|a| a.signer == who && a.role == role.as_bytes())
            && runtime::configs::offbank_quorum(&state.signers, &signed);
        let request = if let Some((r, p)) = next {
            let (signer, wallet) = seat(&at, &state, r, p)?;
            if signed.contains(&signer) {
                return Err("已联署".into());
            }
            if signed.is_empty() && (who != wallet || r != role) {
                return Err("请发起人先联署".into());
            }
            let id = signing::generate_request_id_public("offbank");
            let qr = signing::QrSignRequest {
                proto: signing::QR_V1.into(),
                kind: signing::QR_KIND_SIGN_REQUEST,
                id: id.clone(),
                expires_at: self.expires_at,
                body: signing::SignRequestBody {
                    action: if exit.is_some() {
                        qr_protocol::sign::QR_ACTION_OFFBANK_EXIT
                    } else {
                        qr_protocol::sign::QR_ACTION_OFFBANK_APPROVAL
                    },
                    sig_alg: 0,
                    signer_public_key: signing::public_key_b64(wallet.as_ref())?,
                    payload: signing::payload_b64(&approval_message(&payload, &signer)),
                },
            };
            Some(
                json!({"requestId":id,"requestJson":serde_json::to_string(&qr).map_err(|_|"联署编码失败")?}),
            )
        } else {
            None
        };
        Ok((
            VerifiedRegistration {
                amount,
                expected: state.hash,
                expires_at: self.expires_at,
                approvals,
            },
            request,
            ready,
        ))
    }
}

#[tauri::command]
pub async fn offbank_approval(
    app: AppHandle,
    exit: bool,
    signer_public_key: String,
    actor_cid_number: String,
    actor_role_code: String,
    peer_id: String,
    rpc_domain: String,
    rpc_port: u16,
    amount: String,
    registration: Option<Registration>,
    role: Option<String>,
    person: Option<String>,
) -> Result<Value, String> {
    tauri::async_runtime::spawn_blocking(move || {
        if !exit && !offbank::valid_offbank_port(rpc_port) {
            return Err("rpc_port 必须是 443 或 1024–65535".to_string());
        }
        let draft=match registration {
            Some(d)=>d,
            None=>Registration{amount,expected:hex::encode(roster(&actor_cid_number)?.1.hash),
                expires_at:signing::now_secs()?+signing::DEFAULT_TTL_SECS,
                nonce:signing::fetch_nonce(&signing::signer_account_id_from_public_key(&signer_public_key)?)?,receipts:vec![]}
        };
        let (_,qr,ready)=draft.verify(&signer_public_key,&actor_cid_number,&actor_role_code,&peer_id,&rpc_domain,rpc_port,role.as_deref().zip(person.as_deref()), if exit {Some(app.state::<LedgerReader>().inner())} else {None})?;
        let fee = genesis::core_const::calculate_onchain_fee(draft.amount.parse().map_err(|_|"金额无效")?);
        Ok(json!({"draft":draft,"ready":ready,"qr":qr,"fee":fee.to_string(),"reserve":hex::encode(crate::ledger::reserve_account(actor_cid_number.as_bytes()))}))
    }).await.map_err(|e|e.to_string())?
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn build_register_offbank_request(
    app: AppHandle,
    signer_public_key: String,
    actor_cid_number: String,
    actor_role_code: String,
    peer_id: String,
    rpc_domain: String,
    rpc_port: u16,
    registration: Registration,
) -> Result<nodeclient::signing::VoteSignRequestResult, String> {
    let status = nodecontrol::identity::current_status(&app)?;
    if !status.running {
        return Err("节点未运行,无法构建签名请求".to_string());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let (verified, _, ready) = registration.verify(
            &signer_public_key,
            &actor_cid_number,
            &actor_role_code,
            &peer_id,
            &rpc_domain,
            rpc_port,
            None,
            None,
        )?;
        if !ready {
            return Err("机构联署尚未完成".into());
        }
        let request = sign_request(
            &signer_public_key,
            build_register_call_data(
                &actor_cid_number,
                &actor_role_code,
                &peer_id,
                &rpc_domain,
                rpc_port,
                &verified,
            )?,
        )?;
        if request.sign_nonce != registration.nonce {
            return Err("交易序号已变化".into());
        }
        Ok(request)
    })
    .await
    .map_err(|e| format!("build_register_offbank task failed:{e}"))?
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn submit_register_offbank(
    app: AppHandle,
    request_id: String,
    expected_public_key: String,
    expected_payload_hash: String,
    actor_cid_number: String,
    actor_role_code: String,
    peer_id: String,
    rpc_domain: String,
    rpc_port: u16,
    registration: Registration,
    sign_nonce: u32,
    sign_block_number: u64,
    response_json: String,
) -> Result<nodeclient::signing::VoteSubmitResult, String> {
    let status = nodecontrol::identity::current_status(&app)?;
    if !status.running {
        return Err("节点未运行,无法提交交易".to_string());
    }
    tauri::async_runtime::spawn_blocking(move || {
        if sign_nonce != registration.nonce {
            return Err("登记序号已变化".into());
        }
        let (verified, _, ready) = registration.verify(
            &expected_public_key,
            &actor_cid_number,
            &actor_role_code,
            &peer_id,
            &rpc_domain,
            rpc_port,
            None,
            None,
        )?;
        if !ready {
            return Err("机构联署尚未完成".into());
        }
        // 提交前重新验证签署目标，不能以过期的前端成功状态代替本机核验。
        if !probe(&rpc_domain,rpc_port,&actor_cid_number,&peer_id)?.all_ok {
            return Err("清算行身份或连通性核验失败".into());
        }
        let call_data = build_register_call_data(
            &actor_cid_number,
            &actor_role_code,
            &peer_id,
            &rpc_domain,
            rpc_port,
            &verified,
        )?;
        nodeclient::signing::verify_and_submit(
            &request_id,
            &expected_public_key,
            &expected_payload_hash,
            &call_data,
            sign_nonce,
            sign_block_number,
            &response_json,
        )
    })
    .await
    .map_err(|e| format!("submit_register_offbank task failed:{e}"))?
}

/// 扫回最终交易签名后先验签，只有点击确认才广播。
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn verify_offbank_registration_signature(
    request_id:String, expected_public_key:String, expected_payload_hash:String,
    actor_cid_number:String, actor_role_code:String, peer_id:String, rpc_domain:String,
    rpc_port:u16, registration:Registration, sign_nonce:u32, sign_block_number:u64, response_json:String,
) -> Result<String,String> {
    tauri::async_runtime::spawn_blocking(move || {
        if sign_nonce != registration.nonce { return Err("登记序号已变化".into()); }
        let (verified,_,ready) = registration.verify(&expected_public_key,&actor_cid_number,
            &actor_role_code,&peer_id,&rpc_domain,rpc_port,None,None)?;
        if !ready { return Err("机构联署尚未完成".into()); }
        let data = build_register_call_data(&actor_cid_number,&actor_role_code,&peer_id,
            &rpc_domain,rpc_port,&verified)?;
        signing::verify_chain_response(&request_id,&expected_public_key,&expected_payload_hash,
            &data,sign_nonce,sign_block_number,&response_json)
    }).await.map_err(|_|"清算行登记验签中断")?
}

#[tauri::command]
pub async fn build_update_offbank_endpoint_request(
    app: AppHandle,
    signer_public_key: String,
    actor_cid_number: String,
    actor_role_code: String,
    new_domain: String,
    new_port: u16,
) -> Result<nodeclient::signing::VoteSignRequestResult, String> {
    let status = nodecontrol::identity::current_status(&app)?;
    if !status.running {
        return Err("节点未运行".to_string());
    }
    tauri::async_runtime::spawn_blocking(move || {
        sign_request(
            &signer_public_key,
            build_update_endpoint_call_data(
                &actor_cid_number,
                &actor_role_code,
                &new_domain,
                new_port,
            )?,
        )
    })
    .await
    .map_err(|e| format!("build_update_offbank_endpoint task failed:{e}"))?
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn submit_update_offbank_endpoint(
    app: AppHandle,
    request_id: String,
    expected_public_key: String,
    expected_payload_hash: String,
    actor_cid_number: String,
    actor_role_code: String,
    new_domain: String,
    new_port: u16,
    sign_nonce: u32,
    sign_block_number: u64,
    response_json: String,
) -> Result<nodeclient::signing::VoteSubmitResult, String> {
    let status = nodecontrol::identity::current_status(&app)?;
    if !status.running {
        return Err("节点未运行".to_string());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let call_data = build_update_endpoint_call_data(
            &actor_cid_number,
            &actor_role_code,
            &new_domain,
            new_port,
        )?;
        nodeclient::signing::verify_and_submit(
            &request_id,
            &expected_public_key,
            &expected_payload_hash,
            &call_data,
            sign_nonce,
            sign_block_number,
            &response_json,
        )
    })
    .await
    .map_err(|e| format!("submit_update_offbank_endpoint task failed:{e}"))?
}

#[tauri::command]
pub async fn build_unregister_offbank_request(
    app: AppHandle,
    signer_public_key: String,
    actor_cid_number: String,
    actor_role_code: String,
    registration: Registration,
) -> Result<nodeclient::signing::VoteSignRequestResult, String> {
    let status = nodecontrol::identity::current_status(&app)?;
    if !status.running {
        return Err("节点未运行".to_string());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let (verified, _, ready) = registration.verify(
            &signer_public_key,
            &actor_cid_number,
            &actor_role_code,
            "",
            "",
            0,
            None,
            Some(app.state::<LedgerReader>().inner()),
        )?;
        if !ready {
            return Err("注销联署尚未完成".into());
        }
        let result = sign_request(
            &signer_public_key,
            build_unregister_call_data(&actor_cid_number, &actor_role_code, &verified)?,
        )?;
        if result.sign_nonce != registration.nonce {
            return Err("注销序号已变化".into());
        }
        Ok(result)
    })
    .await
    .map_err(|e| format!("build_unregister_offbank task failed:{e}"))?
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn submit_unregister_offbank(
    app: AppHandle,
    request_id: String,
    expected_public_key: String,
    expected_payload_hash: String,
    actor_cid_number: String,
    actor_role_code: String,
    registration: Registration,
    sign_nonce: u32,
    sign_block_number: u64,
    response_json: String,
) -> Result<nodeclient::signing::VoteSubmitResult, String> {
    let status = nodecontrol::identity::current_status(&app)?;
    if !status.running {
        return Err("节点未运行".to_string());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let (verified, _, ready) = registration.verify(
            &expected_public_key,
            &actor_cid_number,
            &actor_role_code,
            "",
            "",
            0,
            None,
            Some(app.state::<LedgerReader>().inner()),
        )?;
        if !ready || sign_nonce != registration.nonce {
            return Err("注销联署或序号无效".into());
        }
        let call_data = build_unregister_call_data(&actor_cid_number, &actor_role_code, &verified)?;
        nodeclient::signing::verify_and_submit(
            &request_id,
            &expected_public_key,
            &expected_payload_hash,
            &call_data,
            sign_nonce,
            sign_block_number,
            &response_json,
        )
    })
    .await
    .map_err(|e| format!("submit_unregister_offbank task failed:{e}"))?
}

/// 校验 0x 前缀小写 hex 公钥(64 hex 字符)。返回 (clean_hex, raw_bytes)。 / Check 0x prefix lowercase hex public key (64 hex characters). Return (clean_hex, raw_bytes).
fn parse_signer_public_key(signer_public_key: &str) -> Result<(String, Vec<u8>), String> {
    let signer_public_key = nodedesktop::validation::normalize_public_key(signer_public_key)?;
    let bytes = hex::decode(signer_public_key.trim_start_matches("0x"))
        .map_err(|e| format!("公钥解码失败:{e}"))?;
    Ok((signer_public_key, bytes))
}

/// 岗位由调用者明确选择，禁止以空值或固定岗位替代。 / The position is clearly selected by the caller, and it is forbidden to replace it with an empty value or a fixed position.
fn actor_role(role: &str) -> Result<offbank::ActorRoleCode, String> {
    if role.is_empty() || role.trim() != role {
        return Err("actor_role_code 必须为非空规范岗位码".into());
    }
    role.as_bytes()
        .to_vec()
        .try_into()
        .map_err(|_| "actor_role_code 超出链上岗位码长度".into())
}

/// 构造 register_offbank 的 call_data。 / Construct the call_data of register_offbank.
fn build_register_call_data(
    actor_cid_number: &str,
    actor_role_code: &str,
    peer_id: &str,
    rpc_domain: &str,
    rpc_port: u16,
    verified: &VerifiedRegistration,
) -> Result<Vec<u8>, String> {
    if actor_cid_number.is_empty()
        || actor_cid_number.len() > genesis::core_const::CID_NUMBER_MAX_BYTES as usize
    {
        return Err("actor_cid_number 长度必须在链上 CID_NUMBER_MAX_BYTES 范围内".to_string());
    }
    if peer_id.is_empty() || peer_id.len() > 64 {
        return Err("peer_id 长度需在 1..=64".to_string());
    }
    if rpc_domain.is_empty() || rpc_domain.len() > 128 {
        return Err("rpc_domain 长度需在 1..=128".to_string());
    }
    if !offbank::valid_offbank_port(rpc_port) {
        return Err("rpc_port 必须是 443 或 1024–65535".to_string());
    }

    Ok(
        runtime::RuntimeCall::Offbank(offbank::pallet::Call::register_offbank {
            actor_cid_number: actor_cid_number
                .as_bytes()
                .to_vec()
                .try_into()
                .map_err(|_| "机构CID超长")?,
            actor_role_code: actor_role(actor_role_code)?,
            peer_id: peer_id
                .as_bytes()
                .to_vec()
                .try_into()
                .map_err(|_| "PeerId超长")?,
            rpc_domain: rpc_domain
                .as_bytes()
                .to_vec()
                .try_into()
                .map_err(|_| "RPC域名超长")?,
            rpc_port,
            amount: verified.amount,
            expected: verified.expected,
            expires_at: verified.expires_at,
            approvals: verified.approvals.clone(),
        })
        .encode(),
    )
}

/// 构造 update_offbank 的 call_data。 / Construct the call_data of update_offbank.
pub(crate) fn build_update_endpoint_call_data(
    actor_cid_number: &str,
    actor_role_code: &str,
    new_domain: &str,
    new_port: u16,
) -> Result<Vec<u8>, String> {
    if actor_cid_number.is_empty()
        || actor_cid_number.len() > genesis::core_const::CID_NUMBER_MAX_BYTES as usize
    {
        return Err("actor_cid_number 长度必须在链上 CID_NUMBER_MAX_BYTES 范围内".to_string());
    }
    if new_domain.is_empty() || new_domain.len() > 128 {
        return Err("rpc_domain 长度需在 1..=128".to_string());
    }
    if !offbank::valid_offbank_port(new_port) {
        return Err("rpc_port 必须是 443 或 1024–65535".to_string());
    }
    Ok(
        runtime::RuntimeCall::Offbank(offbank::pallet::Call::update_offbank {
            actor_cid_number: actor_cid_number
                .as_bytes()
                .to_vec()
                .try_into()
                .map_err(|_| "机构CID超长")?,
            actor_role_code: actor_role(actor_role_code)?,
            new_domain: new_domain
                .as_bytes()
                .to_vec()
                .try_into()
                .map_err(|_| "RPC域名超长")?,
            new_port,
        })
        .encode(),
    )
}

/// 构造 unregister_offbank 的 call_data。 / Construct the call_data of unregister_offbank.
fn build_unregister_call_data(
    actor_cid_number: &str,
    actor_role_code: &str,
    verified: &VerifiedRegistration,
) -> Result<Vec<u8>, String> {
    if actor_cid_number.is_empty()
        || actor_cid_number.len() > genesis::core_const::CID_NUMBER_MAX_BYTES as usize
    {
        return Err("actor_cid_number 长度必须在链上 CID_NUMBER_MAX_BYTES 范围内".to_string());
    }
    Ok(
        runtime::RuntimeCall::Offbank(offbank::pallet::Call::unregister_offbank {
            actor_cid_number: actor_cid_number
                .as_bytes()
                .to_vec()
                .try_into()
                .map_err(|_| "机构CID超长")?,
            actor_role_code: actor_role(actor_role_code)?,
            amount: verified.amount,
            expected: verified.expected,
            expires_at: verified.expires_at,
            approvals: verified.approvals.clone(),
        })
        .encode(),
    )
}

fn sign_request(signer: &str, call_data: Vec<u8>) -> Result<VoteSignRequestResult, String> {
    let (clean, bytes) = parse_signer_public_key(signer)?;
    build_sign_request_from_call_data(&clean, &bytes, &call_data)
}

#[cfg(test)]
#[path = "../tests/signing.rs"]
mod signing_tests;
