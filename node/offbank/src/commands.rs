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

/// 仅返回非机密设置、运行状态和本机凭据是否存在，不返回凭据内容。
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
use onapp_offbank::operations::settlement::Snapshot;
fn check_exit(snapshot: &Snapshot, at: &str, cid: &str, amount: u128, reader: &LedgerReader) -> Result<(), String> {
        if snapshot.count != 0 || snapshot.liability != 0 {
            return Err("仍有开户或用户负债".into());
        }
        if snapshot.free != amount || onapp_offbank::operations::settlement::balance(rpc_post,at, &snapshot.reserve)?.data.reserved != 0 {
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
            "count":snap.count.to_string(),"source":onapp_offbank::operations::settlement::wire(snap.reserve.encode()),
            "main":onapp_offbank::operations::settlement::wire(snap.main.encode()),
            "exitFee":genesis::core_const::calculate_onchain_fee(snap.free).to_string()}))
    }).await.map_err(|_|"注销预核任务中断".to_string())?
}

type FinalEvent = frame_system::EventRecord<runtime::RuntimeEvent, sp_core::H256>;

// 失败提示和端点接管按同一原交易索引读取最终事件。
fn transaction_events(height:u64,wanted:&str)->Result<(u32,Vec<FinalEvent>),String> {
    use sp_runtime::traits::{BlakeTwo256,Hash};
    let at=receipt_rpc("chain_getBlockHash",json!([height]))?;
    let block=receipt_rpc("chain_getBlock",json!([at]))?;
    let index=block["block"]["extrinsics"].as_array().ok_or("最终块体缺失")?
        .iter().position(|entry|entry.as_str().and_then(|value|hex::decode(value.trim_start_matches("0x")).ok())
            .is_some_and(|value|format!("{:#x}",BlakeTwo256::hash(&value))==wanted))
        .ok_or("最终块缺少原交易")? as u32;
    let key=frame_support::storage::storage_prefix(b"System",b"Events");
    let raw=receipt_rpc("state_getStorage",json!([format!("0x{}",hex::encode(key)),at]))?;
    let bytes=hex::decode(raw.as_str().ok_or("最终事件缺失")?.trim_start_matches("0x"))
        .map_err(|_|"事件编码错误")?;
    let records=Vec::<FinalEvent>::decode_all(&mut bytes.as_slice()).map_err(|_|"无法解码最终事件")?;
    Ok((index,records))
}

fn offbank_dispatch_failure(height:u64,wanted:&str)->Option<String> {
    let (index,records)=transaction_events(height,wanted).ok()?;
    records.into_iter().find_map(|record| {
        if record.phase != frame_system::Phase::ApplyExtrinsic(index) { return None; }
        if let runtime::RuntimeEvent::System(frame_system::Event::ExtrinsicFailed { dispatch_error, .. }) = record.event {
            Some(offbank_dispatch_message(dispatch_error))
        } else { None }
    })
}

fn offbank_dispatch_message(error: sp_runtime::DispatchError) -> String {
    use frame_support::traits::PalletInfo;
    use sp_runtime::{DispatchError, TokenError};
    match error {
        DispatchError::Module(module) if
            <runtime::Runtime as frame_system::Config>::PalletInfo::index::<runtime::Offbank>() == Some(module.index as usize) => {
            use offbank::Error as E;
            match codec::Decode::decode(&mut module.error.as_slice()) {
                Ok(E::<runtime::Runtime>::InvalidApproval)=>"机构联署无效，请重新签署",
                Ok(E::<runtime::Runtime>::ExpiredApproval)=>"机构联署已过期",
                Ok(E::<runtime::Runtime>::OffbankAlreadyRegistered)=>"该机构已登记清算行",
                Ok(E::<runtime::Runtime>::PeerIdAlreadyRegistered)=>"本机已登记清算行",
                Ok(E::<runtime::Runtime>::CapitalTooLow)=>"注册资本不能低于 100 万元",
                Ok(E::<runtime::Runtime>::NotEligibleForOffbank)=>"机构不具备清算行登记资格",
                Ok(E::<runtime::Runtime>::InvalidRpcPort)=>"公网端口无效",
                Ok(E::<runtime::Runtime>::InvalidRpcDomainFormat)=>"公网域名无效",
                Ok(E::<runtime::Runtime>::InstitutionMismatch)=>"登记机构与付款账户不匹配",
                Ok(E::<runtime::Runtime>::OffbankReserveMissing)=>"机构缺少清算账户",
                _=>"清算行交易执行失败",
            }.into()
        }
        DispatchError::Token(TokenError::FundsUnavailable | TokenError::NotExpendable | TokenError::BelowMinimum)=>
            "发起人余额不足，无法完成注册注资并保留账户".into(),
        DispatchError::BadOrigin=>"发起人没有该登记权限".into(),
        _=>"登记交易在最终块中执行失败".into(),
    }
}

pub(crate) enum EndpointResult {
    Waiting(u32),
    Confirmed(u32),
    Failed(String),
}

fn receipt_rpc(method:&str,params:Value)->Result<Value,String> {
    nodedesktop::rpc::rpc_post(method,params,Duration::from_secs(15),
        nodedesktop::constants::RPC_RESPONSE_LIMIT_LARGE)
}

pub(crate) fn finalized_height() -> Result<u32,String>{
    let at=nodeclient::query::fetch_finalized_head()?;
    onapp_offbank::operations::settlement::block_height(receipt_rpc,&at)
}

fn matches_endpoint_event(records:&[FinalEvent],index:u32,cid:&str,domain:&str,port:u16)->bool {
    records.iter().any(|record|record.phase==frame_system::Phase::ApplyExtrinsic(index)
        && matches!(&record.event,runtime::RuntimeEvent::Offbank(offbank::Event::OffbankEndpointUpdated{
            cid_number,new_domain,new_port,..}) if cid_number.as_slice()==cid.as_bytes()
                && new_domain.as_slice()==domain.as_bytes() && *new_port==port))
}

/// 查证时只推进已完整读取的最终块。过期以已扫描的链上时间为准。
pub(crate) fn endpoint_result(hash:&str,cursor:u32,expires:u64,cid:&str,domain:&str,port:u16)
    -> Result<EndpointResult,String> {
    let receipt=onapp_offbank::operations::settlement::result(receipt_rpc,Some(hash.into()),cursor)?;
    let scanned=receipt["cursor"].as_u64().and_then(|n|u32::try_from(n).ok())
        .ok_or("缺少查单游标")?;
    match receipt["state"].as_str() {
        Some("failed") => Ok(EndpointResult::Failed(offbank_dispatch_failure(scanned.into(),hash)
            .unwrap_or_else(||"端点修改交易执行失败".into()))),
        Some("updated") => {
            let (index,records)=transaction_events(scanned.into(),hash)?;
            if matches_endpoint_event(&records,index,cid,domain,port) {
                Ok(EndpointResult::Confirmed(scanned))
            } else {
                Err("端点更新事件与原请求不符".into())
            }
        }
        Some("pending") => {
            let at=receipt_rpc("chain_getBlockHash",json!([scanned]))?;
            let key=frame_support::storage::storage_prefix(b"Timestamp",b"Now");
            let raw=receipt_rpc("state_getStorage",json!([format!("0x{}",hex::encode(key)),at]))?;
            let time=hex::decode(raw.as_str().ok_or("最终块缺少时间")?.trim_start_matches("0x"))
                .map_err(|_|"最终块时间编码错误")?;
            let millis=u64::decode_all(&mut time.as_slice()).map_err(|_|"最终块时间无效")?;
            if millis/1000>=expires {
                Ok(EndpointResult::Failed("端点修改交易已过期".into()))
            } else {
                Ok(EndpointResult::Waiting(scanned))
            }
        }
        _ => Err("最终事件与端点修改不符".into()),
    }
}

/// 桌面只追踪登记、变更和注销的最终执行结果。
#[tauri::command]
pub async fn offbank_result(tx_hash: Option<String>, cursor: u32) -> Result<Value, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let mut value=onapp_offbank::operations::settlement::result(receipt_rpc,tx_hash.clone(),cursor)?;
        if value["state"] == "failed" {
            if let Some(reason) = value["cursor"].as_u64().zip(tx_hash.as_deref())
                .and_then(|(height, hash)| offbank_dispatch_failure(height, hash)) {
                value["reason"] = json!(reason);
            }
        }
        if !matches!(value["state"].as_str(), None|Some("registered"|"updated"|"closed"|"failed"|"pending")){
            return Err("不属于登记管理交易".into());
        }
        Ok(value)
    }).await.map_err(|_|"登记查单任务中断".to_string())?
}
/// 添加、修改及注销共用联署名册和回执。最终提交重新核验所有签名。
#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Registration {
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    update: bool,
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
    #[serde(skip_serializing_if = "Option::is_none")]
    wallet: Option<String>,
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
pub async fn find_offbank_registration_candidates(wallet: String, offbank_cid: Option<String>) -> Result<Vec<Value>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let wallet = account(&wallet)?;
        let at = nodeclient::query::fetch_finalized_head()?;
        let target = offbank_cid.as_deref().map(|cid| {
            PrivateCid::try_from(cid.as_bytes().to_vec()).map_err(|_| "机构 CID 无效")
        }).transpose()?;
        registration_candidates(
            &wallet,
            target.as_ref(),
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
    target: Option<&PrivateCid>,
    read: &ReadStorage<'_>,
    page: &dyn Fn(&str, Option<&str>) -> Result<Vec<String>, String>,
    roster: &dyn Fn(&str) -> Result<Option<offbank::ConfigurationState>, String>,
) -> Result<Vec<Value>, String> {
    let Some(person) = bound_registration_person(read, wallet)? else { return Ok(Vec::new()); };
    // 修改只查询本机已登记机构，使用与添加相同的当前名册和钱包绑定。
    if let Some(cid) = target {
        return Ok(registration_candidate(read, roster, cid, wallet, &person, true)?.into_iter().collect());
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
        if let Some(candidate) = registration_candidate(read, roster, &cid, wallet, &person, false)? {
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
    cid: &PrivateCid, wallet: &AccountId32, wallet_person: &identity::CidNumberBound, update: bool,
) -> Result<Option<Value>, String> {
    let key = nodeclient::query::map_key("Offbank", "OffbankNodes", &cid.encode());
    if read(&key)?.is_some() != update { return Ok(None); }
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
        let mine = wallet_person.as_slice() == signer.person.as_slice();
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

// 与链上联署使用同一绑定规则，按同一最终块核验主、副钱包及人员状态。
fn bound_registration_person(
    read: &ReadStorage<'_>,
    wallet: &AccountId32,
) -> Result<Option<identity::CidNumberBound>, String> {
    identity::Pallet::<runtime::Runtime>::person_cid_at(wallet, |key| {
        read(&format!("0x{}", hex::encode(key)))
            .map_err(|_| sp_runtime::DispatchError::Other("无法读取钱包绑定"))?
            .map(|raw| hex::decode(raw.trim_start_matches("0x"))
                .map_err(|_| sp_runtime::DispatchError::Other("钱包绑定编码无效")))
            .transpose()
    }).map_err(|_| "无法核验钱包绑定".into())
}

fn registration_seat_wallet(
    read: &ReadStorage<'_>,
    person: &[u8],
    scanned_wallet: &str,
) -> Result<AccountId32, String> {
    let wallet = account(scanned_wallet)?;
    let owner = bound_registration_person(read, &wallet)?;
    if !owner.is_some_and(|cid| cid.as_slice() == person) {
        return Err("扫码钱包未有效绑定该人员 CID".into());
    }
    Ok(wallet)
}

fn seat(
    at: &str,
    state: &offbank::ConfigurationState,
    role: &str,
    person: &str,
    scanned_wallet: Option<&str>,
    exit: bool,
) -> Result<(offbank::ConfigurationSigner, AccountId32), String> {
    let signer = offbank::ConfigurationSigner {
        role: role.as_bytes().to_vec(),
        person: person.as_bytes().to_vec(),
    };
    if !state.signers.contains(&signer) {
        return Err("无有效任职".into());
    }
    let read = |key: &str| nodeclient::query::fetch_storage_at(key, at);
    let wallet = if exit {
        registration_wallet(&read, &signer.person)?.ok_or("缺少有效签署钱包")?
    } else {
        registration_seat_wallet(&read, &signer.person, scanned_wallet.ok_or("请先扫描钱包账户码")?)?
    };
    Ok((signer, wallet))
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
    registration_id: Option<[u8;32]>,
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
        next: Option<(&str, &str, Option<&str>)>,
        exit: Option<&LedgerReader>,
    ) -> Result<(VerifiedRegistration, Option<Value>, bool), String> {
        use offbank::batch_item::{approval_message, management_digest, registration_payload};
        let amount = self.amount.parse::<u128>().map_err(|_| "注资金额无效")?;
        if amount.to_string() != self.amount
            || (exit.is_none() && !self.update && amount < offbank::solvency::MIN_CAPITAL)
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
        if self.update && (exit.is_some() || amount != 0) {
            return Err("端点更新的联署参数无效".into());
        }
        let mut current_registration = None;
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
        } else if self.update {
            let cid = offbank::InstitutionCidNumber::try_from(cid.as_bytes().to_vec()).map_err(|_| "机构 CID 无效")?;
            let read = |key: &str| nodeclient::query::fetch_storage_at(key, &at);
            let info: offbank::OffbankNodeInfo<AccountId32, runtime::BlockNumber> = registration_storage(
                &read, offbank::OffbankNodes::<runtime::Runtime>::hashed_key_for(&cid),
            )?.ok_or("清算行未登记")?;
            let registration_id = registration_storage(
                &read, offbank::RegistrationId::<runtime::Runtime>::hashed_key_for(&cid),
            )?.ok_or("缺少当前登记标识")?;
            current_registration = Some(registration_id);
            if info.peer_id.as_slice() != peer.as_bytes() {
                return Err("本机节点与清算行登记不符".into());
            }
            offbank::batch_item::endpoint_payload(signing::fetch_genesis_hash()?, &cid, role.as_bytes(),
                &who, &info, registration_id, domain.as_bytes(), port, state.hash, self.expires_at,
                self.nonce.checked_add(1).ok_or("序号越界")?)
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
            let (signer, wallet) = seat(&at, &state, &r.role, &r.person, r.wallet.as_deref(), exit.is_some())?;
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
        let request = if let Some((r, p, scanned_wallet)) = next {
            let (signer, wallet) = seat(&at, &state, r, p, scanned_wallet, exit.is_some())?;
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
                    } else if self.update {
                        qr_protocol::sign::QR_ACTION_OFFBANK_ENDPOINT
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
                registration_id: current_registration,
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
    update: Option<bool>,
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
    wallet: Option<String>,
) -> Result<Value, String> {
    tauri::async_runtime::spawn_blocking(move || {
        if !exit && !offbank::valid_offbank_port(rpc_port) {
            return Err("rpc_port 必须是 443 或 1024–65535".to_string());
        }
        let draft=match registration {
            Some(d)=>d,
            None=>Registration{update:update.unwrap_or(false),amount,expected:hex::encode(roster(&actor_cid_number)?.1.hash),
                expires_at:signing::now_secs()?+signing::DEFAULT_TTL_SECS,
                nonce:signing::fetch_nonce(&signing::signer_account_id_from_public_key(&signer_public_key)?)?,receipts:vec![]}
        };
        if draft.update != update.unwrap_or(false) {
            return Err("联署操作已变化".into());
        }
        let (_,qr,ready)=draft.verify(&signer_public_key,&actor_cid_number,&actor_role_code,&peer_id,&rpc_domain,rpc_port,role.as_deref().zip(person.as_deref()).map(|(role, person)| (role, person, wallet.as_deref())), if exit {Some(app.state::<LedgerReader>().inner())} else {None})?;
        let fee = genesis::core_const::calculate_onchain_fee(draft.amount.parse().map_err(|_|"金额无效")?);
        Ok(json!({"draft":draft,"ready":ready,"qr":qr,"fee":fee.to_string(),"reserve":hex::encode(onapp_offbank::operations::settlement::reserve_account(actor_cid_number.as_bytes()))}))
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
            build_node_call_data(registration.update,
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
        return Err("登记已拒绝：节点未运行，无法提交交易".to_string());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let (call_data, registration_id) = (|| {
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
            let call_data = build_node_call_data(registration.update,
                &actor_cid_number,
                &actor_role_code,
                &peer_id,
                &rpc_domain,
                rpc_port,
                &verified,
            )?;
            Ok::<_, String>((call_data,verified.registration_id))
        })().map_err(|e| format!("登记已拒绝：{e}"))?;
        let broadcasting = std::cell::Cell::new(false);
        nodeclient::signing::verify_and_submit_with_handoff(
            &request_id,
            &expected_public_key,
            &expected_payload_hash,
            &call_data,
            sign_nonce,
            sign_block_number,
            &response_json,
            |extrinsic| {
                if let Some(registration_id) = registration_id {
                    use sp_runtime::traits::{BlakeTwo256,Hash};
                    let bytes=hex::decode(extrinsic.trim_start_matches("0x")).map_err(|_|"交易编码错误")?;
                    let hash=format!("{:#x}",BlakeTwo256::hash(&bytes));
                    let at=nodeclient::query::fetch_finalized_head()?;
                    let cursor=onapp_offbank::operations::settlement::block_height(receipt_rpc,&at)?;
                    let identity=crate::health::Identity::new(signing::fetch_genesis_hash()?,&actor_cid_number,&peer_id)?;
                    crate::tls::record_update(&nodedesktop::security::national_data_dir(&app)?,
                        &identity,&rpc_domain,rpc_port,registration_id,hash,cursor,registration.expires_at)?;
                }
                broadcasting.set(true);
                Ok(())
            },
        ).map_err(|e| {
            let invalid = e.strip_prefix("RPC 返回错误: ")
                .and_then(|json| serde_json::from_str::<Value>(json).ok())
                .is_some_and(|error| error["code"] == 1010);
            if !broadcasting.get() || (!registration.update && invalid) { format!("登记已拒绝：{e}") } else { e }
        })
    })
    .await
    .map_err(|e| format!("submit_register_offbank task failed:{e}"))?
}

/// 确认后的最终签名回扫先计算原交易哈希，再提交并等待最终性。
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
        let data = build_node_call_data(registration.update,&actor_cid_number,&actor_role_code,&peer_id,
            &rpc_domain,rpc_port,&verified)?;
        signing::verify_chain_response(&request_id,&expected_public_key,&expected_payload_hash,
            &data,sign_nonce,sign_block_number,&response_json)
    }).await.map_err(|_|"清算行登记验签中断")?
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
// 统一扫码流程最终签署各自的链上调用。
fn build_node_call_data(
    update: bool, cid: &str, role: &str, peer: &str, domain: &str, port: u16,
    verified: &VerifiedRegistration,
) -> Result<Vec<u8>, String> {
    if update {
        build_update_endpoint_call_data(cid, role, domain, port, verified)
    } else {
        build_register_call_data(cid, role, peer, domain, port, verified)
    }
}

fn build_update_endpoint_call_data(
    actor_cid_number: &str,
    actor_role_code: &str,
    new_domain: &str,
    new_port: u16,
    verified: &VerifiedRegistration,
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
            expected: verified.expected,
            expires_at: verified.expires_at,
            approvals: verified.approvals.clone(),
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

const SYSTEM_ADMIN: &str = "SYSTEM_ADINISTRATOR";

/// 只有本机 PeerId 对应已最终登记的清算行才可管理本地签名凭据。
struct KeyContext {
    at: String,
    cid: String,
    peer: String,
    chain: [u8;32],
    registration: [u8;32],
    base: std::path::PathBuf,
}
impl KeyContext {
    fn load(app: &AppHandle, cid:String) -> Result<Self,String> {
        let at=nodeclient::query::fetch_finalized_head()?;
        let snapshot=Snapshot::read(rpc_post,&at,&cid)?;
        let peer=std::str::from_utf8(snapshot.info.peer_id.as_slice()).map_err(|_|"登记节点无效")?.to_owned();
        if rpc_post("system_localPeerId",json!([]))?.as_str()!=Some(peer.as_str()) {
            return Err("仅本行最终登记的节点能管理清算密钥".into());
        }
        Ok(Self{at,cid,peer,chain:signing::fetch_genesis_hash()?,registration:snapshot.registration_id,
            base:nodedesktop::security::national_data_dir(app)?})
    }
    fn store(&self) -> crate::keystore::OffbankKeystore<'_> {
        crate::keystore::OffbankKeystore{base:&self.base,genesis:self.chain.into(),cid:&self.cid,
            role:SYSTEM_ADMIN,registration:self.registration}
    }
    fn current(&self) -> Result<Option<[u8;32]>,String> {
        Ok(self.store().record()?.map(|r|r.binding.signer))
    }
    fn read(&self,key:&[u8]) -> Result<Option<Vec<u8>>,sp_runtime::DispatchError> {
        nodeclient::query::fetch_storage_at(&format!("0x{}",hex::encode(key)),&self.at)
            .map_err(|_|sp_runtime::DispatchError::Other("无法读取链上钱包"))?
            .map(|raw|hex::decode(raw.trim_start_matches("0x"))
                .map_err(|_|sp_runtime::DispatchError::Other("钱包绑定编码无效"))).transpose()
    }
    fn admin_person(&self, wallet:&AccountId32) -> Result<Vec<u8>,String> {
        let person=identity::Pallet::<runtime::Runtime>::person_cid_at(wallet,|key|self.read(key))
            .map_err(|_|"无法核验钱包绑定")?.ok_or("钱包没有有效的链上人员绑定")?;
        let roster=roster_at(&self.cid,&self.at)?.ok_or("没有有效管理员名册")?;
        if !roster.signers.iter().any(|s|s.role==SYSTEM_ADMIN.as_bytes() && s.person.as_slice()==person.as_slice()) {
            return Err("钱包不属于本行现任系统管理员".into());
        }
        Ok(person.to_vec())
    }
    fn admins(&self) -> Result<Value,String> {
        let roster=roster_at(&self.cid,&self.at)?.ok_or("没有有效管理员名册")?;
        let record=self.store().record()?;
        let current=record.as_ref().map(|r|r.binding.signer);
        let now=signing::now_secs()?;
        let pending=record.as_ref().and_then(|r|r.pending(now));
        let retiring=record.as_ref().is_some_and(|r|r.retiring());
        let failure=crate::HANDOVER_FAILURE.lock().map_err(|_|"接管状态不可读")?.as_ref()
            .filter(|(cid,_)|cid==&self.cid).map(|(_,error)|error.clone())
            .or_else(|| (pending.is_none() && record.as_ref().and_then(|r|r.pending(0)).is_some())
                .then(||"更换授权已过期，原凭据仍然有效".into()));
        let mut cards=Vec::new();
        for s in roster.signers.into_iter().filter(|s|s.role==SYSTEM_ADMIN.as_bytes()) {
            let id=identity::CidNumberBound::try_from(s.person.clone()).map_err(|_|"人员 CID 无效")?;
            let read=|key:&str|nodeclient::query::fetch_storage_at(key,&self.at);
            let main:Option<AccountId32>=registration_storage(&read,identity::AccountIdByCid::<runtime::Runtime>::hashed_key_for(&id))?;
            let backups:Option<[AccountId32;2]>=registration_storage(&read,identity::BackupAccountsByCid::<runtime::Runtime>::hashed_key_for(&id))?;
            let mut wallets=Vec::new();
            for wallet in main.into_iter().chain(backups.into_iter().flatten()) {
                let person=identity::Pallet::<runtime::Runtime>::person_cid_at(&wallet,|key|self.read(key))
                    .map_err(|_|"无法核验管理员钱包")?;
                if person.as_ref()==Some(&id) {wallets.push(format!("0x{}",hex::encode(wallet.encode())));}
            }
            cards.push(json!({"person":String::from_utf8(s.person).map_err(|_|"人员 CID 无效")?,"wallets":wallets}));
        }
        Ok(json!({"cards":cards,"current":current.map(|a|format!("0x{}",hex::encode(a))),
            "pending":pending.map(|a|format!("0x{}",hex::encode(a))),"retiring":retiring,"failure":failure}))
    }
}

type NewSigner = (crate::keystore::SigningKey,u8,zeroize::Zeroizing<[u8;32]>,zeroize::Zeroizing<String>);

fn new_admin_key(context:&KeyContext,person:&str, private:zeroize::Zeroizing<String>,password:zeroize::Zeroizing<String>) -> Result<NewSigner,String> {
    use crate::keystore::SigningKey;
    use zeroize::Zeroizing;
    if password.is_empty() {return Err("请设置凭据保护口令".into());}
    let mut child=Zeroizing::new([0u8;32]);
    hex::decode_to_slice(private.trim().trim_start_matches("0x"),child.as_mut()).map_err(|_|"仅接受 32 字节钱包子账户私钥")?;
    if *child==[0;32] {return Err("钱包私钥无效".into());}
    let mut found=None;
    for algorithm in [runtime::extrinsic::MLDSA65_ALGORITHM,runtime::extrinsic::SR25519_ALGORITHM] {
        let key=SigningKey::from_child(algorithm,child.clone())?;
        let wallet=key.account();
        let bound=identity::Pallet::<runtime::Runtime>::person_cid_at(&wallet,|storage_key|context.read(storage_key))
            .map_err(|_|"无法核验新钱包归属")?;
        if bound.as_ref().is_some_and(|p|p.as_slice()==person.as_bytes()) {
            context.admin_person(&wallet)?;
            if found.is_some() {return Err("私钥对应多个钱包算法，无法确定唯一签名账户".into());}
            found=Some((key,algorithm));
        }
    }
    let (key,algorithm)=found.ok_or("私钥不属于所选系统管理员的有效钱包")?;
    if algorithm==runtime::extrinsic::SR25519_ALGORITHM {
        let read=|key:&str|nodeclient::query::fetch_storage_at(key,&context.at);
        let phase:Option<genesis::chain::ChainPhase>=registration_storage(&read,genesis::chain::Phase::<runtime::Runtime>::hashed_key())?;
        if phase==Some(genesis::chain::ChainPhase::Operation) || !runtime::extrinsic::legacy_derivation_allowed() {
            return Err("当前链阶段不允许 sr25519 清算签名".into());
        }
    }
    Ok((key,algorithm,child,password))
}

#[derive(Serialize, PartialEq, Eq)]
struct KeyChallenge {
    chain:String, cid:String, peer:String, registration:String,
    old:String, next:String, operation:&'static str, id:String, expires:u64, author:String,
}
struct KeyChange {
    challenge:KeyChallenge,
    candidate:NewSigner,
}
static KEY_CHALLENGE:std::sync::Mutex<Option<KeyChange>>=std::sync::Mutex::new(None);

fn key_challenge(context:&KeyContext,old:[u8;32],author:&AccountId32,next:AccountId32,
    id:String, expires:u64) -> Result<KeyChallenge,String> {
    if AccountId32::new(old)==*author {return Err("被更换的钱包不能授权".into());}
    if next==AccountId32::new(old) {return Err("新钱包必须不同于当前签名钱包".into());}
    Ok(KeyChallenge{chain:format!("0x{}",hex::encode(context.chain)),cid:context.cid.clone(),
        peer:context.peer.clone(),registration:format!("0x{}",hex::encode(context.registration)),
        old:format!("0x{}",hex::encode(old)),operation:"replace",
        next:format!("0x{}",hex::encode(next.encode())),id,expires,
        author:format!("0x{}",hex::encode(author.encode()))})
}

fn key_change_bytes(challenge:&KeyChallenge) -> Result<Vec<u8>,String> {
    serde_json::to_vec(challenge).map_err(|_|"密钥变更挑战编码失败".into())
}

fn save_key_change(app:&AppHandle, context:&KeyContext, expected:Option<[u8;32]>,
    candidate:NewSigner, proof:Option<(AccountId32,u64)>) -> Result<Value,String> {
    let mut active=crate::SIGNER_CHANGE.lock().map_err(|_|"签名钱包锁异常")?;
    let now=signing::now_secs()?;
    if active.as_ref().is_some_and(|p|p.expires<=now) {
        active.take();
    }
    if active.is_some(){return Err("已有钱包等待接管".into());}
    let latest=KeyContext::load(app,context.cid.clone())?;
    if latest.registration!=context.registration || latest.peer!=context.peer || latest.chain!=context.chain {
        return Err("清算行登记已变化".into());
    }
    let handover=match (expected,proof) {
        (Some(old),Some((author,expires))) if author!=AccountId32::new(old) && expires>signing::now_secs()? => {
            latest.admin_person(&author)?;
            Some((crate::Handover{old,author},expires))
        }
        (None,None)=>None,
        _=>return Err("缺少其他有效管理员钱包签署的更换授权".into()),
    };
    latest.admin_person(&candidate.0.account())?;
    let mut cards=latest.admins()?;
    let mut failure=crate::HANDOVER_FAILURE.lock().map_err(|_|"接管状态不可写")?;
    let store=latest.store();
    let (key,record)=store.candidate(candidate)?;
    let (setup,expires)=match handover {
        Some((handover,expires))=>{
            if expires<=signing::now_secs()? {return Err("更换授权已过期".into());}
            store.stage(handover.old,record,expires)?;
            (crate::Setup::Replace(handover),expires)
        }
        None=>{
            if store.record()?.is_some(){return Err("已有签名钱包，必须经过更换授权".into());}
            (crate::Setup::First(record),signing::now_secs()?+signing::DEFAULT_TTL_SECS)
        }
    };
    cards["pending"]=format!("0x{}",hex::encode(key.account().encode())).into();
    cards["failure"]=Value::Null;
    failure.take();
    *active=Some(crate::PendingSigner{cid:latest.cid,registration:latest.registration,key,setup,expires});
    Ok(cards)
}

#[tauri::command]
pub async fn offbank_key_status(app:AppHandle,cid:String)->Result<Value,String>{
    tauri::async_runtime::spawn_blocking(move||{
        let active=crate::SIGNER_CHANGE.lock().map_err(|_|"签名钱包锁异常")?;
        let context=KeyContext::load(&app,cid)?;
        let mut cards=context.admins()?;
        let now=signing::now_secs()?;
        if let Some(pending)=active.as_ref().filter(|p| p.cid==context.cid &&
            p.registration==context.registration && matches!(p.setup,crate::Setup::First(_))) {
            if pending.expires>now {
                cards["pending"]=format!("0x{}",hex::encode(pending.key.account().encode())).into();
            } else {
                cards["failure"]="首次设置请求已过期，请重新设置".into();
            }
        }
        Ok(cards)
    }).await.map_err(|_|"清算签名设置读取中断")?
}
#[tauri::command]
pub async fn activate_offbank_key(app:AppHandle,cid:String,person:String,private_key:String,password:String)->Result<Value,String>{
    let private_key=zeroize::Zeroizing::new(private_key);
    let password=zeroize::Zeroizing::new(password);
    tauri::async_runtime::spawn_blocking(move||{
        let context=KeyContext::load(&app,cid)?;
        if context.current()?.is_some(){return Err("已有签名钱包，必须完成更换授权".into());}
        let candidate=new_admin_key(&context,&person,private_key,password)?;
        save_key_change(&app,&context,None,candidate,None)
    }).await.map_err(|_|"清算签名设置中断")?
}
#[tauri::command]
pub async fn prepare_offbank_key_change(app:AppHandle,cid:String,author:String,person:String,
    private_key:String,password:String)->Result<Value,String>{
    let private_key=zeroize::Zeroizing::new(private_key);
    let password=zeroize::Zeroizing::new(password);
    tauri::async_runtime::spawn_blocking(move||{
        let context=KeyContext::load(&app,cid)?;
        let author=account(&author)?;
        context.admin_person(&author)?;
        let previous=context.current()?.ok_or("没有可变更的签名钱包")?;
        let candidate=new_admin_key(&context,&person,private_key,password)?;
        let id=signing::generate_request_id_public("offbank-key");
        let expires=signing::now_secs()?+signing::DEFAULT_TTL_SECS;
        let challenge=key_challenge(&context,previous,&author,candidate.0.account(),id.clone(),expires)?;
        let qr=signing::QrSignRequest{proto:signing::QR_V1.into(),kind:signing::QR_KIND_SIGN_REQUEST,id:id.clone(),
            expires_at:expires,body:signing::SignRequestBody{action:qr_protocol::sign::QR_ACTION_OFFBANK_KEY_CHANGE,
                sig_alg:0,signer_public_key:signing::public_key_b64(author.as_ref())?,
                payload:signing::payload_b64(&key_change_bytes(&challenge)?)}};
        *KEY_CHALLENGE.lock().map_err(|_|"密钥变更状态异常")?=Some(KeyChange{challenge,candidate});
        let cleanup=id.clone();
        std::thread::spawn(move||{
            std::thread::sleep(Duration::from_secs(signing::DEFAULT_TTL_SECS));
            if let Ok(mut slot)=KEY_CHALLENGE.lock() {
                if slot.as_ref().is_some_and(|pending|pending.challenge.id==cleanup){slot.take();}
            }
        });
        Ok(json!({"requestId":id,"requestJson":serde_json::to_string(&qr).map_err(|_|"密钥请求编码失败")?}))
    }).await.map_err(|_|"密钥变更准备中断")?
}
#[tauri::command]
pub fn cancel_offbank_key_change(request_id:String)->Result<(),String>{
    let mut slot=KEY_CHALLENGE.lock().map_err(|_|"密钥变更状态异常")?;
    if slot.as_ref().is_some_and(|pending|pending.challenge.id==request_id){slot.take();}
    Ok(())
}
fn verify_key_change_response(c:&KeyChallenge,response:&signing::QrSignResponse,now:u64) -> Result<(),String>{
    if response.id!=c.id || response.expires_at!=c.expires || c.expires<=now ||
        response.proto!=signing::QR_V1 || response.kind!=signing::QR_KIND_SIGN_RESPONSE ||
        response.body.signer_public_key!=c.author {
        return Err("密钥变更回执不匹配或已过期".into());
    }
    let author:[u8;32]=account(&c.author)?.into();
    let raw=key_change_bytes(c)?;
    let digest=sp_io::hashing::blake2_256(&[qr_protocol::sign::OFFBANK_KEY_CHANGE_DOMAIN,raw.as_slice()].concat());
    if !signing::verify_message_signature(&author,&digest,&response.body)? {
        return Err("密钥变更授权验签失败".into());
    }
    Ok(())
}

#[tauri::command]
pub async fn confirm_offbank_key_change(app:AppHandle,request_id:String,response_json:String)->Result<Value,String>{
    tauri::async_runtime::spawn_blocking(move||{
        let response:signing::QrSignResponse=serde_json::from_str(&response_json).map_err(|_|"密钥变更回执无效")?;
        let mut slot=KEY_CHALLENGE.lock().map_err(|_|"密钥变更状态异常")?;
        let pending=slot.as_ref().filter(|p|p.challenge.id==request_id).ok_or("密钥挑战无效或已使用")?;
        let c=&pending.challenge;
        verify_key_change_response(c,&response,signing::now_secs()?)?;
        let context=KeyContext::load(&app,c.cid.clone())?;
        let previous=context.current()?.ok_or("当前签名钱包不存在")?;
        let author=account(&c.author)?;
        context.admin_person(&author)?;
        context.admin_person(&pending.candidate.0.account())?;
        let current=key_challenge(&context,previous,&author,pending.candidate.0.account(),request_id,c.expires)?;
        if &current!=c {return Err("登记或签名钱包已变化".into());}
        let pending=slot.take().ok_or("密钥挑战已经使用")?;
        drop(slot);
        save_key_change(&app,&context,Some(previous),pending.candidate,Some((author,pending.challenge.expires)))
    }).await.map_err(|_|"密钥变更验签中断")?
}

/// 从本机 PeerId 的链上正反登记定位设置页面，不依赖本地收藏列表。
#[tauri::command]
pub async fn offbank_settings_cid() -> Result<Option<String>,String>{
    tauri::async_runtime::spawn_blocking(move||{
        let at=nodeclient::query::fetch_finalized_head()?;
        let value=rpc_post("system_localPeerId",json!([]))?;
        let peer=offbank::OffbankPeerId::try_from(value.as_str().ok_or("本机 PeerId 无效")?.as_bytes().to_vec())
            .map_err(|_|"本机 PeerId 无效")?;
        let read=|key:&str|nodeclient::query::fetch_storage_at(key,&at);
        let cid:Option<offbank::InstitutionCidNumber>=registration_storage(&read,
            offbank::NodePeerToInstitution::<runtime::Runtime>::hashed_key_for(&peer))?;
        let Some(cid)=cid else {return Ok(None);};
        let cid=String::from_utf8(cid.to_vec()).map_err(|_|"登记机构 CID 无效")?;
        let snap=Snapshot::read(rpc_post,&at,&cid)?;
        if snap.info.peer_id!=peer{return Err("清算行登记节点不一致".into());}
        Ok(Some(cid))
    }).await.map_err(|_|"清算行设置查询中断")?
}
