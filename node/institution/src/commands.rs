//! 读取准确机构的实体岗位与任职，账户余额仍由原独立入口提供。 / Read the physical position and position of the accurate institution, and the account balance is still provided by the original independent entrance.
use crate::types::{EligibleClearingBankCandidate, InstitutionDetail, InstitutionProposalPage};
use std::collections::BTreeMap;
use tauri::AppHandle;
#[tauri::command]
pub async fn get_institution_roles(
    app: AppHandle,
    cid_number: String,
    expected_institution_code: Option<String>,
) -> Result<Option<crate::roles::InstitutionRolesState>, String> {
    if !nodecontrol::identity::current_status(&app)?.running {
        return Err("节点未运行，不能核验岗位任职".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let state = crate::storage::fetch_roles(&cid_number)?;
        if let Some(state) = &state {
            if expected_institution_code.as_deref().is_some_and(|code| {
                genesis::cid::code::institution_code_from_str(code)
                    != Some(state.institution_code)
            }) {
                return Err("请求机构码与链上实体不一致".into());
            }
        }
        Ok(state)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// 批量读取账户 finalized free 余额。 / Batch read the account finalized free balance.
///
/// 余额只做展示,余额读取必须钉 finalized 块,并且同一批账户共用 / The balance is only displayed, and the balance reading must be nailed to the finalized block and shared with the same batch of accounts.
/// 同一个 finalized hash,避免列表内不同卡片落在不同块高。 / The same finalized hash, avoid different cards in the list falling at different block heights.
#[tauri::command]
pub async fn get_account_balances(
    app: AppHandle,
    account_ids: Vec<String>,
) -> Result<BTreeMap<String, Option<String>>, String> {
    let status = nodecontrol::identity::current_status(&app)?;
    if !status.running {
        return Err("节点未运行，无法查询账户余额".to_string());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let block_hash = nodeclient::query::fetch_finalized_head()?;
        let mut balances = BTreeMap::new();
        for raw in account_ids {
            let account_id = crate::account::normalize_account_id(raw.as_str())?;
            let value =
                crate::balance::fetch_balance_at(account_id.as_str(), Some(block_hash.as_str()))?
                    .map(|fen| fen.to_string());
            balances.insert(account_id, value);
        }
        Ok(balances)
    })
    .await
    .map_err(|e| format!("account balances task failed: {e}"))?
}

/// 搜索资格白名单内的清算行候选机构(包含未激活,供"添加清算行"页选择)。 / Search for the liquidation line candidate institutions in the qualification white list (including inactive, for selection on the "Add Clearing Line" page).
#[tauri::command]
pub async fn search_eligible_clearing_banks(
    app: AppHandle,
    query: String,
    limit: Option<u32>,
) -> Result<Vec<EligibleClearingBankCandidate>, String> {
    let limit = limit.unwrap_or(20);
    tauri::async_runtime::spawn_blocking(move || {
        crate::cid::search_eligible_clearing_banks(
            &query,
            limit,
            nodedesktop::cid::deployment(&app)?,
        )
    })
    .await
    .map_err(|e| format!("search_eligible_clearing_banks task failed:{e}"))?
}

/// 链上查询某机构的多签信息。返回 `None` = 该 cid_number 链上尚未创建机构。 / Check the multi-sign information of an institution on the chain. Return `None` = No institutions have been created on the cid_number chain.
#[tauri::command]
pub async fn fetch_clearing_bank_institution_detail(
    app: AppHandle,
    cid_number: String,
) -> Result<Option<InstitutionDetail>, String> {
    let status = nodecontrol::identity::current_status(&app)?;
    if !status.running {
        return Err("节点未运行,无法查询链上数据".to_string());
    }
    tauri::async_runtime::spawn_blocking(move || {
        crate::chain::fetch_institution_detail(&cid_number)
    })
    .await
    .map_err(|e| format!("fetch_clearing_bank_institution_detail task failed:{e}"))?
}

/// 机构提案分页查询。本阶段返回空列表占位。 / Institutional proposal paging query. At this stage, the empty list is returned to occupy the place.
#[tauri::command]
pub async fn fetch_clearing_bank_institution_proposals(
    app: AppHandle,
    cid_number: String,
    start_id: String,
    page_size: u32,
) -> Result<InstitutionProposalPage, String> {
    let start_id = start_id
        .parse::<u128>()
        .map_err(|_| "提案 ID 超出 u128 范围")?;
    let status = nodecontrol::identity::current_status(&app)?;
    if !status.running {
        return Err("节点未运行,无法查询链上数据".to_string());
    }
    tauri::async_runtime::spawn_blocking(move || {
        crate::chain::fetch_institution_proposals(&cid_number, start_id, page_size)
    })
    .await
    .map_err(|e| format!("fetch_clearing_bank_institution_proposals task failed:{e}"))?
}

use codec::{DecodeAll, Encode};
use entitybase::institution_governance::{
    appointment_message, AppointmentRequest, ConfigurationSigner, ConfigurationState,
    InstitutionAppointment, RoleApproval,
};
use nodeclient::signing as signing;

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReserveAppointmentReview {
    request_hex: String,
    expires_at: u64,
    signers: Vec<ReserveAppointmentSigner>,
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct ReserveAppointmentSigner {
    role: String,
    person: String,
    account: String,
}

fn reserve_account(value: &str) -> Result<[u8; 32], String> {
    let normalized = nodedesktop::validation::normalize_public_key(value)?;
    hex::decode(normalized.trim_start_matches("0x")).map_err(|e| e.to_string())?
        .try_into().map_err(|_| "签署账户长度无效".into())
}

fn reserve_review_at(
    at: &str, cid: &str, role: &str, who: [u8; 32], change: &InstitutionAppointment,
) -> Result<ConfigurationState, String> {
    let encoded = (cid.as_bytes(), cid.as_bytes(), role.as_bytes(), who, change).encode();
    let response = signing::rpc_post("state_call", serde_json::json!([
        "InstitutionApi_appointment_review", format!("0x{}", hex::encode(encoded)), at,
    ]))?;
    let value = response.as_str().ok_or("任免审阅数据无效")?;
    let bytes = hex::decode(value.trim_start_matches("0x")).map_err(|e| e.to_string())?;
    Option::<ConfigurationState>::decode_all(&mut bytes.as_slice()).map_err(|e| e.to_string())?
        .ok_or_else(|| "当前岗位无权办理该机构的任免".into())
}

fn reserve_request(value: &str) -> Result<AppointmentRequest, String> {
    if value.len() > 2048 { return Err("任免请求过长".into()); }
    let bytes = hex::decode(value.trim_start_matches("0x")).map_err(|e| e.to_string())?;
    let request = AppointmentRequest::decode_all(&mut bytes.as_slice()).map_err(|e| e.to_string())?;
    if !matches!(request.change, InstitutionAppointment::ReserveMembers(_))
        || request.expires_at <= signing::now_secs()? {
        return Err("任免请求已过期或业务类型不符".into());
    }
    Ok(request)
}

fn reserve_signer(
    at: &str, cid: &str, role: &str, account: &[u8; 32],
) -> Result<ConfigurationSigner, String> {
    let state = crate::storage::fetch_roles_at(cid, at)?.ok_or("机构不存在")?;
    let account = format!("0x{}", hex::encode(account));
    let person = state.roles.iter().filter(|row| row.active && row.role_code == role)
        .flat_map(|row| &row.assignments)
        .find(|item| item.effective && item.account_id.as_deref() == Some(&account))
        .ok_or("当前账户没有该机构的有效任职")?;
    Ok(ConfigurationSigner { role: role.as_bytes().to_vec(), person: person.person_cid.as_bytes().to_vec() })
}

fn reserve_recheck(
    at: &str, cid: &str, role: &str, account: [u8; 32], request: &AppointmentRequest,
) -> Result<ConfigurationState, String> {
    let review = reserve_review_at(at, cid, role, account, &request.change)?;
    if review.hash != request.expected {
        return Err("链上任免状态已变化，请重新审阅".into());
    }
    Ok(review)
}

#[tauri::command]
pub async fn review_reserve_appointment(
    cid: String, role: String, account: String, people: Vec<String>,
) -> Result<ReserveAppointmentReview, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let code = genesis::cid::code::institution_code_from_cid_number(&cid).ok_or("机构 CID 无效")?;
        let spec = entitybase::roles::reserve_appointment_role(code, cid.as_bytes())
            .ok_or("机构没有该联署任免岗位")?;
        if !entitybase::roles::valid_assignment_count(spec.seats, people.len())
            || people.iter().collect::<std::collections::BTreeSet<_>>().len() != people.len()
            || people.iter().any(|pid| genesis::cid::number::parse_cid_number_parts(pid)
                .map_or(true, |parts| parts.institution != *b"CTZN")) {
            return Err("目标名单人数、人员 CID 或去重校验失败".into());
        }
        let at = nodeclient::query::fetch_finalized_head()?;
        let change = InstitutionAppointment::ReserveMembers(people.into_iter().map(String::into_bytes).collect());
        let review = reserve_review_at(&at, &cid, &role, reserve_account(&account)?, &change)?;
        let state = crate::storage::fetch_roles_at(&cid, &at)?.ok_or("机构不存在")?;
        let signers = review.signers.iter().map(|signer| {
            let role = core::str::from_utf8(&signer.role).map_err(|e| e.to_string())?;
            let person = core::str::from_utf8(&signer.person).map_err(|e| e.to_string())?;
            let assignment = state.current_assignment(person, role).ok_or("签署名册已变化")?;
            Ok(ReserveAppointmentSigner {
                role: role.into(), person: person.into(),
                account: assignment.account_id.clone().ok_or("签署人账户缺失")?,
            })
        }).collect::<Result<_, String>>()?;
        let expires_at = signing::now_secs()?.saturating_add(900);
        let request = AppointmentRequest {change, expected: review.hash, expires_at};
        Ok(ReserveAppointmentReview { request_hex: hex::encode(request.encode()), expires_at, signers })
    }).await.map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn build_reserve_appointment_approval(
    cid: String, role: String, account: String, request_hex: String,
) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let request = reserve_request(&request_hex)?;
        let at = nodeclient::query::fetch_finalized_head()?;
        let account = reserve_account(&account)?;
        let review = reserve_recheck(&at, &cid, &role, account, &request)?;
        let signer = reserve_signer(&at, &cid, &role, &account)?;
        if !review.signers.contains(&signer) { return Err("签署人不在有效联署名册".into()); }
        let genesis = signing::fetch_genesis_hash()?;
        let payload = (genesis, cid.as_bytes(), &request, &signer).encode();
        let request = signing::QrSignRequest {
            proto: signing::QR_V1.into(), kind: signing::QR_KIND_SIGN_REQUEST,
            id: signing::generate_request_id_public("reserve-appointment"),
            expires_at: request.expires_at.min(signing::now_secs()?.saturating_add(signing::DEFAULT_TTL_SECS)),
            body: signing::SignRequestBody {
                action: signing::QR_ACTION_INSTITUTION_APPOINTMENT_APPROVAL, sig_alg: 0, signer_public_key: signing::public_key_b64(&account)?,
                payload: signing::payload_b64(&payload),
            },
        };
        serde_json::to_string(&request).map_err(|e| e.to_string())
    }).await.map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn verify_reserve_appointment_approval(
    cid: String, role: String, account: String, request_hex: String,
    qr_json: String, response_json: String,
) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let request = reserve_request(&request_hex)?;
        let account = reserve_account(&account)?;
        let at = nodeclient::query::fetch_finalized_head()?;
        let review = reserve_recheck(&at, &cid, &role, account, &request)?;
        let signer = reserve_signer(&at, &cid, &role, &account)?;
        let genesis = signing::fetch_genesis_hash()?;
        let payload = (genesis, cid.as_bytes(), &request, &signer).encode();
        let qr: signing::QrSignRequest = serde_json::from_str(&qr_json).map_err(|e| e.to_string())?;
        let response: signing::QrSignResponse = serde_json::from_str(&response_json).map_err(|e| e.to_string())?;
        if qr.proto != signing::QR_V1 || qr.kind != signing::QR_KIND_SIGN_REQUEST || qr.body.action != signing::QR_ACTION_INSTITUTION_APPOINTMENT_APPROVAL
            || qr.body.payload != signing::payload_b64(&payload)
            || qr.body.signer_public_key != signing::public_key_b64(&account)?
            || response.proto != signing::QR_V1 || response.kind != signing::QR_KIND_SIGN_RESPONSE
            || response.id != qr.id || response.expires_at != qr.expires_at
            || qr.expires_at > request.expires_at || qr.expires_at <= signing::now_secs()?
            || reserve_account(&response.body.signer_public_key)? != account
            || !review.signers.contains(&signer) {
            return Err("签名响应与本次任免审阅不匹配".into());
        }
        let digest = appointment_message(&genesis, cid.as_bytes(), &request, &signer.role, &signer.person);
        if !signing::verify_message_signature(&account, &digest, &response.body)? {
            return Err("任免签名无效".into());
        }
        Ok(hex::encode(RoleApproval { role: signer.role, signer: account,
            signature: signing::message_signature_wire(&response.body)? }.encode()))
    }).await.map_err(|e| e.to_string())?
}

fn reserve_appointment_call(cid: &str, role: &str, account: [u8; 32], request_hex: &str, proofs: &[String]) -> Result<Vec<u8>, String> {
    let request = reserve_request(request_hex)?;
    let at = nodeclient::query::fetch_finalized_head()?;
    let review = reserve_recheck(&at, cid, role, account, &request)?;
    if proofs.len() > review.signers.len() { return Err("超过联署人数".into()); }
    let mut approvals = Vec::with_capacity(proofs.len());
    let mut signed = std::collections::BTreeSet::new();
    for wire in proofs {
        if wire.len() > 17000 { return Err("任免签名过长".into()); }
        let bytes = hex::decode(wire).map_err(|e| e.to_string())?;
        let proof = RoleApproval::<[u8; 32]>::decode_all(&mut bytes.as_slice()).map_err(|e| e.to_string())?;
        let proof_role = core::str::from_utf8(&proof.role).map_err(|e| e.to_string())?;
        let signer = reserve_signer(&at, cid, proof_role, &proof.signer)?;
        if !review.signers.contains(&signer) || !signed.insert(signer) {
            return Err("无权或重复的联署签名".into());
        }
        approvals.push(proof);
    }
    if !manage::approval::configuration_quorum(&review.signers, &signed)
        || !approvals.iter().any(|proof| proof.signer == account && proof.role.as_slice() == role.as_bytes()) {
        return Err("联署不足或提交人未签署".into());
    }
    let mut call = vec![30, 2];
    (cid.as_bytes(), cid.as_bytes(), role.as_bytes(), request, approvals).encode_to(&mut call);
    Ok(call)
}

#[tauri::command]
pub async fn prepare_reserve_appointment(
    cid: String, role: String, account: String, request_hex: String, proofs: Vec<String>,
) -> Result<signing::VoteSignRequestResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let raw = reserve_account(&account)?;
        let call = reserve_appointment_call(&cid, &role, raw, &request_hex, &proofs)?;
        signing::build_sign_request_from_call_data(&account, &raw, &call)
    }).await.map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn submit_reserve_appointment(
    cid: String, role: String, account: String, request_hex: String, proofs: Vec<String>,
    request_id: String, expected_payload_hash: String, sign_nonce: u32, response_json: String,
) -> Result<signing::VoteSubmitResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let raw = reserve_account(&account)?;
        let call = reserve_appointment_call(&cid, &role, raw, &request_hex, &proofs)?;
        signing::verify_and_submit(&request_id, &account, &expected_payload_hash, &call, sign_nonce, 0, &response_json)
    }).await.map_err(|e| e.to_string())?
}

// 桌面系统岗位任免复用节点的签名会话和最终块读取。 / System appointments reuse the node's signing sessions and finalized reads.
use entitybase::appointments::{system_appointment_message, SystemAppointment, SystemAppointmentRequest};
use entitybase::configuration::GovernanceMode;
use manage::approval::{configuration_threshold, governance_quorum};

#[derive(serde::Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase", deny_unknown_fields)]
pub enum DesktopSystemChange {
    Representative { person: Option<String>, family_name: String, given_name: String },
    Administrator { previous: Option<String>, person: Option<String> },
    AccountAdministrators { people: Vec<String> },
}

#[derive(serde::Deserialize)]
#[serde(tag = "phase", rename_all = "camelCase", rename_all_fields = "camelCase", deny_unknown_fields)]
pub enum DesktopSystemSigning {
    Review { change: DesktopSystemChange },
    Approval { request_hex: String },
    Verify { request_hex: String, qr_json: String, response_json: String },
    Prepare { request_hex: String, proofs: Vec<String> },
    Submit { request_hex: String, proofs: Vec<String>, request_id: String, expected_payload_hash: String, sign_nonce: u32, response_json: String },
}

fn desktop_system_state(at: &str, cid: &str, mode: GovernanceMode) -> Result<ConfigurationState, String> {
    use entitybase::roles::{ROLE_CODE_LEGAL_REPRESENTATIVE as LR, ROLE_CODE_SYSTEM_ADMINISTRATOR as ADMIN};
    let response = signing::rpc_post("state_call", serde_json::json!([
        "InstitutionApi_system_management_state", format!("0x{}", hex::encode(cid.as_bytes().encode())), at,
    ]))?;
    let raw = hex::decode(response.as_str().ok_or("系统管理审阅数据无效")?.trim_start_matches("0x"))
        .map_err(|e| e.to_string())?;
    let mut state = Option::<ConfigurationState>::decode_all(&mut raw.as_slice())
        .map_err(|e| e.to_string())?.ok_or("机构不存在")?;
    if mode == GovernanceMode::AllAdministrators { state.signers.retain(|signer| signer.role == ADMIN); }
    if configuration_threshold(&state.signers).is_none()
        || (mode == GovernanceMode::LrAdministrators && !state.signers.iter().any(|signer| signer.role == LR)) {
        return Err("本机构没有足够的有效任职人员办理该签署方式".into());
    }
    Ok(state)
}

fn desktop_system_request(value: &str, state: &ConfigurationState) -> Result<SystemAppointmentRequest, String> {
    if value.len() > 32768 { return Err("系统任职请求过长".into()); }
    let raw = hex::decode(value).map_err(|e| e.to_string())?;
    let request = SystemAppointmentRequest::decode_all(&mut raw.as_slice()).map_err(|e| e.to_string())?;
    if request.expected != state.hash || request.expires_at <= signing::now_secs()? {
        return Err("系统任职状态已变化或请求已过期，请重新审阅".into());
    }
    Ok(request)
}

fn desktop_system_call(
    at: &str, cid: &str, role: &str, account: [u8; 32], mode: GovernanceMode,
    index: u8, state: &ConfigurationState, request: SystemAppointmentRequest, proofs: Vec<String>,
) -> Result<Vec<u8>, String> {
    if proofs.len() > state.signers.len() { return Err("超过联署人数".into()); }
    let mut signed = std::collections::BTreeSet::new();
    let mut approvals = Vec::with_capacity(proofs.len());
    for wire in proofs {
        if wire.len() > 17000 { return Err("任免签名过长".into()); }
        let bytes = hex::decode(wire).map_err(|error| error.to_string())?;
        let proof = RoleApproval::<[u8; 32]>::decode_all(&mut bytes.as_slice()).map_err(|error| error.to_string())?;
        let proof_role = core::str::from_utf8(&proof.role).map_err(|error| error.to_string())?;
        let signer = reserve_signer(at, cid, proof_role, &proof.signer)?;
        if !state.signers.contains(&signer) || !signed.insert(signer) { return Err("无权或重复的联署签名".into()); }
        approvals.push(proof);
    }
    if !governance_quorum(mode, &state.signers, &signed)
        || !approvals.iter().any(|proof| proof.signer == account && proof.role == role.as_bytes()) {
        return Err("联署不足或提交人未签署".into());
    }
    let mut call = vec![15, index];
    (cid.as_bytes(), role.as_bytes(), request, approvals).encode_to(&mut call);
    Ok(call)
}

#[tauri::command]
pub async fn system_appointment(
    cid: String, role: String, account: String, mode: u8, input: DesktopSystemSigning,
) -> Result<serde_json::Value, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let index = mode;
        let mode = match index {
            0 => GovernanceMode::LrAdministrators,
            1 => GovernanceMode::AllAdministrators,
            _ => return Err("系统联署方式无效".into()),
        };
        let raw = reserve_account(&account)?;
        let at = nodeclient::query::fetch_finalized_head()?;
        let state = desktop_system_state(&at, &cid, mode)?;
        let signer = reserve_signer(&at, &cid, &role, &raw)?;
        if !state.signers.contains(&signer) { return Err("签署人不在有效联署名册".into()); }
        let result = match input {
            DesktopSystemSigning::Review { change } => {
                use entitybase::InstitutionLegalRepresentativeChange as Representative;
                let change = match change {
                    DesktopSystemChange::Representative { person, family_name, given_name } => {
                        let change = match person {
                            Some(person) if !family_name.is_empty() && !given_name.is_empty() => Representative::Set {
                                person_cid: person.into_bytes(), family_name: family_name.into_bytes(), given_name: given_name.into_bytes(),
                            },
                            None if family_name.is_empty() && given_name.is_empty() => Representative::Clear,
                            _ => return Err("须正确填写法定代表人的姓、名和 CID".into()),
                        };
                        SystemAppointment::Representative(change)
                    }
                    DesktopSystemChange::Administrator { previous, person } => SystemAppointment::Administrator {
                        previous: previous.map(String::into_bytes), person: person.map(String::into_bytes),
                    },
                    DesktopSystemChange::AccountAdministrators { people } => SystemAppointment::AccountAdministrators(
                        people.into_iter().map(String::into_bytes).collect(),
                    ),
                };
                if change.encoded_size() > 16000 { return Err("系统任职请求过长".into()); }
                let expires_at = signing::now_secs()?.saturating_add(900);
                let request = SystemAppointmentRequest { change, expected: state.hash, expires_at };
                let roles = crate::storage::fetch_roles_at(&cid, &at)?.ok_or("机构不存在")?;
                let signers = state.signers.iter().map(|signer| {
                    let role = core::str::from_utf8(&signer.role).map_err(|error| error.to_string())?;
                    let person = core::str::from_utf8(&signer.person).map_err(|error| error.to_string())?;
                    let assignment = roles.current_assignment(person, role).ok_or("签署名册已变化")?;
                    Ok(ReserveAppointmentSigner { role: role.into(), person: person.into(), account: assignment.account_id.clone().ok_or("签署人账户缺失")? })
                }).collect::<Result<_, String>>()?;
                serde_json::to_value(ReserveAppointmentReview { request_hex: hex::encode(request.encode()), expires_at, signers })
            }
            DesktopSystemSigning::Approval { request_hex } => {
                let request = desktop_system_request(&request_hex, &state)?;
                let genesis = signing::fetch_genesis_hash()?;
                let payload = (genesis, mode, cid.as_bytes(), &request, &signer).encode();
                let qr = signing::QrSignRequest {
                    proto: signing::QR_V1.into(), kind: signing::QR_KIND_SIGN_REQUEST,
                    id: signing::generate_request_id_public("system-appointment"),
                    expires_at: request.expires_at.min(signing::now_secs()?.saturating_add(signing::DEFAULT_TTL_SECS)),
                    body: signing::SignRequestBody {
                        action: genesis::sign::QR_ACTION_SYSTEM_APPOINTMENT_APPROVAL, sig_alg: 0,
                        signer_public_key: signing::public_key_b64(&raw)?, payload: signing::payload_b64(&payload),
                    },
                };
                serde_json::to_string(&qr).map(serde_json::Value::String)
            }
            DesktopSystemSigning::Verify { request_hex, qr_json, response_json } => {
                let request = desktop_system_request(&request_hex, &state)?;
                let genesis = signing::fetch_genesis_hash()?;
                let payload = (genesis, mode, cid.as_bytes(), &request, &signer).encode();
                let qr: signing::QrSignRequest = serde_json::from_str(&qr_json).map_err(|e| e.to_string())?;
                let response: signing::QrSignResponse = serde_json::from_str(&response_json).map_err(|e| e.to_string())?;
                if qr.proto != signing::QR_V1 || qr.kind != signing::QR_KIND_SIGN_REQUEST
                    || qr.body.action != genesis::sign::QR_ACTION_SYSTEM_APPOINTMENT_APPROVAL
                    || qr.body.payload != signing::payload_b64(&payload)
                    || qr.body.signer_public_key != signing::public_key_b64(&raw)?
                    || response.proto != signing::QR_V1 || response.kind != signing::QR_KIND_SIGN_RESPONSE
                    || response.id != qr.id || response.expires_at != qr.expires_at
                    || qr.expires_at > request.expires_at || qr.expires_at <= signing::now_secs()?
                    || reserve_account(&response.body.signer_public_key)? != raw {
                    return Err("签名响应与本次系统任职不匹配".into());
                }
                let digest = system_appointment_message(&genesis, mode, cid.as_bytes(), &request, &signer);
                if !signing::verify_message_signature(&raw, &digest, &response.body)? { return Err("系统任职签名无效".into()); }
                serde_json::to_value(hex::encode(RoleApproval { role: signer.role, signer: raw,
                    signature: signing::message_signature_wire(&response.body)? }.encode()))
            }
            DesktopSystemSigning::Prepare { request_hex, proofs } => {
                let request = desktop_system_request(&request_hex, &state)?;
                let call = desktop_system_call(&at, &cid, &role, raw, mode, index, &state, request, proofs)?;
                serde_json::to_value(signing::build_sign_request_from_call_data(&account, &raw, &call)?)
            }
            DesktopSystemSigning::Submit { request_hex, proofs, request_id, expected_payload_hash, sign_nonce, response_json } => {
                let request = desktop_system_request(&request_hex, &state)?;
                let call = desktop_system_call(&at, &cid, &role, raw, mode, index, &state, request, proofs)?;
                serde_json::to_value(signing::verify_and_submit(&request_id, &account, &expected_payload_hash, &call, sign_nonce, 0, &response_json)?)
            }
        };
        result.map_err(|error| error.to_string())
    }).await.map_err(|error| error.to_string())?
}
