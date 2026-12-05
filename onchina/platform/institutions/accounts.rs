//! 查询和派生机构账户，并构造账户新增、关闭的治理提案。 / Query and derive institutional accounts, and construct governance proposals for new and closed accounts.

use axum::{
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    response::IntoResponse,
    Json,
};
use serde::Serialize;

use crate::authentication::login::{require_admin_any, AdminAuthContext};
use crate::authentication::repo as auth_repo;
use crate::authorization::get_visible_scope;
use crate::chain_runtime::{institution_accounts_lookup, OnChainInstitutionAccount};
use crate::institutions::{build_chain_sign_output, code_bytes, InstitutionChainSignRequest};
use crate::institutions::{
    encode_propose_add_institution_account, encode_propose_close_institution,
    ProposeAddInstitutionAccountArgs, ProposeCloseInstitutionArgs,
};
use crate::institutions::{
    institution_account_kind_label, is_protocol_account_name, validate_account_name,
    ACCOUNT_NAME_MAIN,
};
use crate::institutions::{CreateAccountInput, DeleteAccountInput};
use crate::*;

/// 新增机构自定义账户提案用途。提交成功后读侧从链读,不落本地副本。 / New institutional custom account proposal purpose. After successful submission, the reading side reads from the chain and does not drop the local copy.
pub(crate) const PURPOSE_INSTITUTION_ADD_ACCOUNT: &str = "INSTITUTION_ADD_ACCOUNT";
/// 关闭机构自定义账户提案用途。提交成功后读侧从链读,不落本地副本。 / Close the purpose of the institution's custom account proposal. After successful submission, the reading side reads from the chain and does not drop the local copy.
pub(crate) const PURPOSE_INSTITUTION_CLOSE_ACCOUNT: &str = "INSTITUTION_CLOSE_ACCOUNT";

/// 新增/关闭账户提案共用的鉴权前置:节点绑定 + 只能操作本机构 + 岗位码合法 + 作用域校验。 / Add/close the authentication prefix shared by the account proposal: node binding + can only operate this organization + job code legality + scope verification.
///
/// 授权终局在 runtime当前人员绑定及有效岗位任职;本端只保证登录会话有效、 / Authorize the end to work in the current personnel binding and valid position in runtime; this terminal only guarantees the validity of the login session,
/// 存在链上机构绑定、目标机构就是本机构、岗位码非空且不超长、机构落在当前岗位作用域内。 / There is an on-chain institution binding, the target institution is the institution, the job code is not empty and not too long, and the institution falls within the scope of the current position.
/// 返回是否为私权实体，编码器据此选择公权30或私权31。 / Return whether it is a private right entity, and the encoder chooses public right 30 or private right 31 accordingly.
async fn authorize_own_institution_proposal(
    state: &AppState,
    ctx: &AdminAuthContext,
    cid_number: &str,
    proposer_role_code: &str,
) -> Result<bool, axum::response::Response> {
    let _binding = match auth_repo::active_node_binding(&state.db) {
        Ok(Some(binding)) => binding,
        Ok(None) => {
            return Err(api_error(
                StatusCode::FORBIDDEN,
                2002,
                "node binding required",
            ))
        }
        Err(err) => {
            tracing::error!(error = %err, "query node binding failed");
            return Err(api_error(
                StatusCode::INTERNAL_SERVER_ERROR,
                5001,
                "node binding query failed",
            ));
        }
    };
    if proposer_role_code.is_empty() || proposer_role_code.len() > 64 {
        return Err(api_error(
            StatusCode::BAD_REQUEST,
            1001,
            "proposer_role_code 长度必须为 1 到 64 字节",
        ));
    }
    if cid_number != ctx.institution_cid_number || proposer_role_code != ctx.role_code {
        return Err(api_error(
            StatusCode::FORBIDDEN,
            1003,
            "必须使用当前所选机构和岗位",
        ));
    }
    let Some((inst, _)) = (match state.db.get_institution_with_accounts(cid_number) {
        Ok(value) => value,
        Err(err) => {
            tracing::error!(error = %err, "query institution failed");
            return Err(api_error(
                StatusCode::INTERNAL_SERVER_ERROR,
                5001,
                "机构查询失败",
            ));
        }
    }) else {
        return Err(api_error(StatusCode::NOT_FOUND, 1004, "机构不存在"));
    };
    let scope = get_visible_scope(ctx);
    if !scope.includes_institution(
        &inst.cid_number,
        &inst.province_name,
        &inst.city_name,
        &inst.town_name,
    ) {
        return Err(api_error(
            StatusCode::FORBIDDEN,
            1003,
            "机构超出当前岗位作用域",
        ));
    }
    crate::authentication::login::validate_selected_permission(
        state,
        ctx,
        None,
        Some(entitybase::business_action::ACTION_INSTITUTION_CLOSE),
    )
    .await?;
    let snapshot = super::roles::fetch_registration_snapshot(cid_number)
        .await
        .map_err(|e| api_error(StatusCode::BAD_GATEWAY, 5002, &e))?;
    Ok(snapshot.owner == crate::chain_runtime::EntityPallet::Private)
}

pub(crate) async fn create_account(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(cid_number): Path<String>,
    Json(input): Json<CreateAccountInput>,
) -> impl IntoResponse {
    let ctx = match require_admin_any(&state, &headers) {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    // 链上写(PasskeyColdSign 档):会话 + passkey + 钱包冷签,三者缺一不可。 / On-chain writing (PasskeyColdSign file): session + passkey + wallet cold signature, one of the three is indispensable.
    // 凭证向下传给冷签会话创建入口,由类型保证这一步不会被跳过。 / The certificate is passed down to the cold signature session creation entrance, and the type ensures that this step will not be skipped.
    let passkey = match crate::authentication::passkey::require_passkey_assertion(
        &state,
        &headers,
        ctx.account_id.as_str(),
    ) {
        Ok(proof) => proof,
        Err(resp) => return resp,
    };
    // 账户名格式校验 + 制度专属保留名拒绝(永久质押/安全基金/两和基金)。 / Validate the account-name format and reject protocol-reserved names for permanent staking, the safety fund, and the Reconciliation Fund.
    let account_name = match validate_account_name(&input.account_name) {
        Ok(v) => v,
        Err(e) => return crate::institutions::service_error_to_response(e),
    };
    // 协议账户(主/费用/两和基金/安全基金/永久质押/清算)永不可由管理员新增。 / Administrators must never create protocol accounts for main, fee, Reconciliation Fund, safety fund, permanent staking, or clearing.
    if is_protocol_account_name(&account_name) {
        return api_error(StatusCode::CONFLICT, 1007, "协议账户不可新增");
    }
    let cid_number = cid_number.trim().to_string();
    let proposer_role_code = input.proposer_role_code.trim().to_string();
    let is_private =
        match authorize_own_institution_proposal(&state, &ctx, &cid_number, &proposer_role_code)
            .await
        {
            Ok(v) => v,
            Err(resp) => return resp,
        };
    // 新增机构自定义账户 = 发起本机构内部投票提案(runtime call 7);由发起管理员使用签名钱包冷签, / New institution custom account = initiate the internal voting proposal of the institution (runtime call 7); the initiating administrator uses the signature wallet to cold sign,
    // OnChina 不再签发独立凭证,授权由 runtime 在 origin 处以当前人员有效任职及岗位权限校验。 / OnChina will no longer issue independent certificates and authorize runtime to verify the valid tenure and position authority of the current personnel at the origin office.
    let chain = encode_propose_add_institution_account(&ProposeAddInstitutionAccountArgs {
        cid_number: cid_number.clone().into_bytes(),
        account_names: vec![account_name.clone().into_bytes()],
        is_private,
        proposer_role_code: proposer_role_code.into_bytes(),
    });
    let output = match build_chain_sign_output(
        &state,
        InstitutionChainSignRequest {
            account_id: ctx.account_id.as_str(),
            cid_number: &cid_number,
            purpose: PURPOSE_INSTITUTION_ADD_ACCOUNT,
            call_data: chain.call_data,
            chain_action: chain.action,
            context: serde_json::json!({
                "cid_number": cid_number.clone(),
                "op": "add_account",
                "account_name": account_name.clone(),
            }),
        },
        &passkey,
    )
    .await
    {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    crate::audit_runtime::append_audit_log(
        &state,
        "INSTITUTION_ACCOUNT_ADD_PREPARE",
        &ctx.account_id,
        Some(cid_number.clone()),
        serde_json::json!({
            "cidNumber": cid_number,
            "accountName": account_name,
        }),
    );
    Json(ApiResponse {
        code: 0,
        message: "ok".to_string(),
        data: output,
    })
    .into_response()
}

/// 仅供有效会话读取账户列表：本次所选准确机构按归属放行，其它机构仍按岗位辖区。 / Account-list reads may access the session's exact institution; other institutions retain the selected role's jurisdiction checks.
fn can_read_accounts(ctx: &AdminAuthContext, institution: &super::Institution) -> bool {
    if !ctx.institution_cid_number.is_empty()
        && ctx.institution_cid_number == institution.cid_number
    {
        return true;
    }
    get_visible_scope(ctx).includes_institution(
        &institution.cid_number,
        &institution.province_name,
        &institution.city_name,
        &institution.town_name,
    )
}

pub(crate) async fn list_accounts(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(cid_number): Path<String>,
) -> impl IntoResponse {
    let ctx = match require_admin_any(&state, &headers) {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    // 只读查询(Session 档):三档铁律规定读操作只要有效会话,不得要求 passkey。 / Read-only query (Session file): The three-speed iron rule stipulates that as long as the reading operation has a valid session, passkey shall not be required.
    let cid_number = cid_number.trim().to_string();
    // 本机构按当前会话所选CID确认归属，其它机构保留岗位辖区判断；账户明细仍从链上读取。 / Match the selected institution CID for own-account reads, retain jurisdiction for other institutions, and read accounts from the chain.
    let Some((inst, _)) = (match state.db.get_institution_with_accounts(&cid_number) {
        Ok(v) => v,
        Err(err) => {
            let message = format!("query institution failed: {err}");
            return api_error(StatusCode::INTERNAL_SERVER_ERROR, 5001, message.as_str());
        }
    }) else {
        return api_error(StatusCode::NOT_FOUND, 1004, "institution not found");
    };
    if !can_read_accounts(&ctx, &inst) {
        return api_error(StatusCode::FORBIDDEN, 1003, "out of admin scope");
    }
    let code = match code_bytes(&inst.institution_code) {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    let accounts = match institution_accounts_lookup(&code, &cid_number).await {
        Ok(v) => v,
        Err(err) => {
            tracing::error!(error = %err, "read chain institution accounts failed");
            return api_error(StatusCode::BAD_GATEWAY, 1004, "链上账户读取失败");
        }
    };
    let rows = chain_account_rows(&accounts).await;
    Json(ApiResponse {
        code: 0,
        message: "ok".to_string(),
        data: rows,
    })
    .into_response()
}

pub(crate) async fn delete_account(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path((cid_number, account_name)): Path<(String, String)>,
    Json(input): Json<DeleteAccountInput>,
) -> impl IntoResponse {
    let ctx = match require_admin_any(&state, &headers) {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    // 链上写(PasskeyColdSign 档):会话 + passkey + 钱包冷签,三者缺一不可。 / On-chain writing (PasskeyColdSign file): session + passkey + wallet cold signature, one of the three is indispensable.
    // 凭证向下传给冷签会话创建入口,由类型保证这一步不会被跳过。 / The certificate is passed down to the cold signature session creation entrance, and the type ensures that this step will not be skipped.
    let passkey = match crate::authentication::passkey::require_passkey_assertion(
        &state,
        &headers,
        ctx.account_id.as_str(),
    ) {
        Ok(proof) => proof,
        Err(resp) => return resp,
    };
    // 协议账户(主/费用/两和基金/安全基金/永久质押/清算)永不可关闭。 / Protocol accounts for main, fee, Reconciliation Fund, safety fund, permanent staking, and clearing must never be closed.
    if is_protocol_account_name(&account_name) {
        return api_error(StatusCode::CONFLICT, 1007, "协议账户不可删除");
    }
    let cid_number = cid_number.trim().to_string();
    let proposer_role_code = input.proposer_role_code.trim().to_string();
    let is_private =
        match authorize_own_institution_proposal(&state, &ctx, &cid_number, &proposer_role_code)
            .await
        {
            Ok(v) => v,
            Err(resp) => return resp,
        };
    // 关闭账户提案需要待关闭账户与受益账户(本机构主账户)的裸 32 字节 AccountId。 / The closing account proposal requires the bare 32-byte AccountId of the closed account and the beneficiary account (the main account of the institution).
    let Some(institution_account_id) = derive_account_bytes(&cid_number, &account_name) else {
        return api_error(StatusCode::INTERNAL_SERVER_ERROR, 5001, "账户地址派生失败");
    };
    let Some(beneficiary_account_id) = derive_account_bytes(&cid_number, ACCOUNT_NAME_MAIN) else {
        return api_error(
            StatusCode::INTERNAL_SERVER_ERROR,
            5001,
            "主账户地址派生失败",
        );
    };
    // 关闭机构自定义账户 = 发起本机构内部投票提案(runtime call 1);关闭执行时余额扫入本机构主账户, / Close the institution's custom account = initiate the institution's internal voting proposal (runtime call 1); close the execution time balance is swept into the institution's main account,
    // 授权由 runtime 在 origin 处以当前人员有效任职及岗位权限校验。 / Authorization is verified by runtime at origin with the valid position and post authority of the current personnel.
    let chain = encode_propose_close_institution(&ProposeCloseInstitutionArgs {
        actor_cid_number: cid_number.clone().into_bytes(),
        proposer_role_code: proposer_role_code.into_bytes(),
        institution_account_id,
        beneficiary_account_id,
        is_private,
    });
    let output = match build_chain_sign_output(
        &state,
        InstitutionChainSignRequest {
            account_id: ctx.account_id.as_str(),
            cid_number: &cid_number,
            purpose: PURPOSE_INSTITUTION_CLOSE_ACCOUNT,
            call_data: chain.call_data,
            chain_action: chain.action,
            context: serde_json::json!({
                "cid_number": cid_number.clone(),
                "op": "close_account",
                "account_name": account_name.clone(),
            }),
        },
        &passkey,
    )
    .await
    {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    crate::audit_runtime::append_audit_log(
        &state,
        "INSTITUTION_ACCOUNT_CLOSE_PREPARE",
        &ctx.account_id,
        Some(cid_number.clone()),
        serde_json::json!({
            "cidNumber": cid_number,
            "accountName": account_name,
        }),
    );
    Json(ApiResponse {
        code: 0,
        message: "ok".to_string(),
        data: output,
    })
    .into_response()
}

/// 链读账户列表行。链上存在即视为 `ACTIVE_ON_CHAIN`; / Chain reading account list line. If it exists on the chain, it is regarded as `ACTIVE_ON_CHAIN`;
/// `creator_account_id/created_at/tx_hash/block_number` 链上无对应字段,一律置空。 / `creator_account_id/created_at/tx_hash/block_number` There are no corresponding fields on the chain, and all of them are empty.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChainAccountRow {
    cid_number: String,
    account_name: String,
    account_id: Option<String>,
    /// finalized System.Account.data.free，单位为分；不可用时保持 None。 / Finalized System.Account.data.free, the unit is points; keep None when unavailable.
    balance_fen: Option<String>,
    account_kind: &'static str,
    can_close: bool,
    can_delete: bool,
    chain_status: &'static str,
    chain_tx_hash: Option<String>,
    chain_block_number: Option<u32>,
    creator_account_id: Option<String>,
    created_at: Option<String>,
}

/// 详情接口与账户列表使用同一 DTO 和真实链读，链上缺少的账户不伪造激活状态。 / The detail interface and the account list use the same DTO and real chain reading, and the missing accounts on the chain do not forge the activation status.
pub(crate) async fn detail_accounts(code: &str, cid: &str) -> Result<Vec<ChainAccountRow>, String> {
    let code =
        primitives::cid::code::institution_code_from_str(code).ok_or("invalid institution code")?;
    let accounts = institution_accounts_lookup(&code, cid).await?;
    Ok(chain_account_rows(&accounts).await)
}

/// 列表和所有机构详情共用一次批量余额查询；不把 RPC 失败伪装成零余额。 / The list and all institutional details share a batch balance query; do not disguise RPC failure as zero balance.
async fn chain_account_rows(accounts: &[OnChainInstitutionAccount]) -> Vec<ChainAccountRow> {
    let mut rows = accounts.iter().map(chain_account_row).collect::<Vec<_>>();
    let account_ids = rows
        .iter()
        .filter_map(|row| row.account_id.clone())
        .collect::<Vec<_>>();
    match crate::chain_runtime::fetch_account_balances_onchain(&account_ids).await {
        Ok(balances) => attach_account_balances(&mut rows, &balances),
        Err(error) => {
            tracing::warn!(%error, "institution account display balances unavailable");
        }
    }
    rows
}

fn attach_account_balances(
    rows: &mut [ChainAccountRow],
    balances: &std::collections::BTreeMap<String, Option<String>>,
) {
    for row in rows {
        row.balance_fen = row
            .account_id
            .as_ref()
            .and_then(|account| balances.get(account))
            .cloned()
            .flatten();
    }
}

/// 把链上账户投影成规范 `account_id`。 / Project the on-chain account into the standard `account_id`.
pub(crate) fn chain_account_row(account_id: &OnChainInstitutionAccount) -> ChainAccountRow {
    let cid_number = String::from_utf8_lossy(&account_id.cid_number).into_owned();
    let account_name = String::from_utf8_lossy(&account_id.account_name).into_owned();
    // 只有自定义命名账户可关闭;协议账户 can_close/can_delete 恒为 false。 / Only custom-named accounts can be closed; protocol accounts can_close/can_delete are always false.
    let account_kind =
        institution_account_kind_label(&cid_number, &account_name).unwrap_or("named");
    let closable = account_kind == "named";
    ChainAccountRow {
        account_id: Some(format!("0x{}", hex::encode(account_id.account_id))),
        balance_fen: None,
        account_kind,
        can_close: closable,
        can_delete: closable,
        chain_status: "ACTIVE_ON_CHAIN",
        chain_tx_hash: None,
        chain_block_number: None,
        creator_account_id: None,
        created_at: None,
        cid_number,
        account_name,
    }
}

#[cfg(test)]
#[allow(clippy::expect_used)]
#[path = "../tests/institutions_accounts_handler_detail_tests.rs"]
mod detail_tests;

use primitives::account_derive::{self, RESERVED_ACCOUNT_NAMES as RESERVED_ACCOUNT_NAME_BYTES};
use primitives::core_const::CC58_FORMAT;

/// 全部 6 个受限保留账户名(单一源 = 链端 `account_derive`,UTF-8 字符串视图)。 / All 6 restricted reserved account names (single source = chain end `account_derive`, UTF-8 string view).
///
/// 自定义账户判定:account_name 命中其一即非自定义(走各自 op_tag),否则为 / Custom account judgment: account_name hit one of them is not custom (follow their respective op_tag), otherwise it is
/// `OP_NAME` 自定义命名账户。CitizenApp BFF 据此过滤 custom_account_names。 / `OP_NAME` custom name the account. CitizenApp BFF filters custom_account_names accordingly.
pub(crate) fn reserved_account_names() -> [String; 6] {
    [
        String::from_utf8_lossy(RESERVED_ACCOUNT_NAME_BYTES[0]).into_owned(),
        String::from_utf8_lossy(RESERVED_ACCOUNT_NAME_BYTES[1]).into_owned(),
        String::from_utf8_lossy(RESERVED_ACCOUNT_NAME_BYTES[2]).into_owned(),
        String::from_utf8_lossy(RESERVED_ACCOUNT_NAME_BYTES[3]).into_owned(),
        String::from_utf8_lossy(RESERVED_ACCOUNT_NAME_BYTES[4]).into_owned(),
        String::from_utf8_lossy(RESERVED_ACCOUNT_NAME_BYTES[5]).into_owned(),
    ]
}

/// 按 `account_name` 路由并派生机构账户地址的 32 字节 `AccountId`(唯一真源同上)。 / Route by `account_name` and derive the 32-byte `AccountId` of the institutional account address (the only true source is the same as above).
///
/// 返回 `None` 当 `account_name` 为空串(与链端 `EmptyAccountName` 对齐)。 / Return `None` when `account_name` is an empty string (aligned with `EmptyAccountName` at the chain end).
/// 关闭账户提案需要账户与主账户的裸 32 字节 AccountId(SCALE 无长度前缀),用本函数取。 / Closing the account proposal requires the bare 32-byte AccountId (SCALE without length prefix) of the account and the main account, which is taken with this function.
pub(crate) fn derive_account_bytes(cid_number: &str, account_name: &str) -> Option<[u8; 32]> {
    account_derive::institution_kind_by_name(cid_number.as_bytes(), account_name.as_bytes())
        .map(|kind| kind.derive(CC58_FORMAT))
}
