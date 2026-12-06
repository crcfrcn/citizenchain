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
    let mut rows = sorted_account_rows(accounts);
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

/// 共用链端类别顺序：主账户、费用账户、其它协议账户、自定义账户；不使用存储哈希遍历顺序。 / Use protocol kind order, followed by named accounts, rather than storage hash order.
fn sorted_account_rows(accounts: &[OnChainInstitutionAccount]) -> Vec<ChainAccountRow> {
    let mut ordered = accounts.iter().collect::<Vec<_>>();
    ordered.sort_by(|left, right| {
        let left_kind = account_derive::institution_protocol_kind_by_name(&left.account_name);
        let right_kind = account_derive::institution_protocol_kind_by_name(&right.account_name);
        (left_kind.is_none(), left_kind)
            .cmp(&(right_kind.is_none(), right_kind))
            .then_with(|| left.account_name.cmp(&right.account_name))
            .then_with(|| left.account_id.cmp(&right.account_id))
    });
    ordered.into_iter().map(chain_account_row).collect()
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

// 机构资金治理复用原签名会话；本地不保存余额、提案或第二套财务账。
pub(crate) const PURPOSE_FUNDS_TRANSFER: &str = "INSTITUTION_FUNDS_TRANSFER";
pub(crate) const PURPOSE_FUNDS_SWEEP: &str = "INSTITUTION_FUNDS_SWEEP";
pub(crate) const PURPOSE_FUNDS_FUND: &str = "INSTITUTION_FUNDS_FUND";
pub(crate) const PURPOSE_FUNDS_VOTE: &str = "INSTITUTION_FUNDS_VOTE";
#[derive(Debug, Clone, serde::Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct FundsInput {
    pub kind: String,
    pub source_account_id: String,
    pub beneficiary_account_id: Option<String>,
    pub amount_fen: String,
    #[serde(default)]
    pub remark: String,
}
#[derive(Debug, Clone, serde::Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct FundsVoteInput {
    pub proposal_id: String,
    pub role_code: String,
    pub approve: bool,
}
#[derive(Default, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct FundsPageQuery { pub cursor: Option<String>, pub at: Option<String> }
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct FundsState {
    cid_number: String,
    accounts: Vec<ChainAccountRow>,
    can_transfer: bool,
    can_sweep: bool,
    can_safety: bool,
    minimum_balance_fen: String,
    sweep_max_percent: Option<String>,
    block_hash: String,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct FundsQuote {
    fee_fen: String,
    source_balance_fen: String,
    fee_balance_fen: String,
    minimum_balance_fen: String,
    maximum_sweep_fen: Option<String>,
    beneficiary_account_id: String,
    block_hash: String,
}
fn funds_error(message: impl AsRef<str>) -> axum::response::Response {
    api_error(StatusCode::BAD_REQUEST, 1001, message.as_ref())
}
fn funds_read_error(message: impl AsRef<str>) -> axum::response::Response {
    tracing::warn!(error = message.as_ref(), "institution funds read failed");
    api_error(StatusCode::BAD_GATEWAY, 5002, "机构资金链状态读取失败，请重试")
}
fn funds_id(value: &str) -> Result<u128, axum::response::Response> {
    if value.is_empty() || !value.bytes().all(|byte| byte.is_ascii_digit()) || value.len() > 1 && value.starts_with('0') {
        return Err(funds_error("金额或提案编号须为规范十进制整数"));
    }
    value.parse().map_err(|_| funds_error("金额或提案编号超出范围"))
}
fn funds_account(value: &str) -> Result<[u8; 32], axum::response::Response> {
    crate::authentication::login::parse_account_id_bytes(value.trim()).ok_or_else(|| funds_error("账户地址无效"))
}
pub(crate) fn ordinary_funds_kind(kind: &str) -> bool { matches!(kind, "main" | "named") }
pub(crate) fn dedicated_fund_kind(kind: &str) -> bool { matches!(kind, "safety_fund" | "he" | "federal_citizen_security_fund") }
fn funds_action(kind: &str, account_kind: &str) -> Option<u32> {
    match kind {
        "transfer" if ordinary_funds_kind(account_kind) => Some(0),
        "fund" if dedicated_fund_kind(account_kind) => Some(if account_kind == "safety_fund" { 1 } else { 0 }),
        "sweep" if account_kind == "fee" => Some(2),
        _ => None,
    }
}
fn funds_reader(state: &AppState, headers: &HeaderMap, cid: &str) -> Result<AdminAuthContext, axum::response::Response> {
    let ctx = require_admin_any(state, headers)?;
    let inst = state.db.get_institution_with_accounts(cid).map_err(funds_read_error)?
        .ok_or_else(|| api_error(StatusCode::NOT_FOUND, 1004, "机构不存在"))?.0;
    if !can_read_accounts(&ctx, &inst) { return Err(api_error(StatusCode::FORBIDDEN, 1003, "机构不在可见范围")); }
    Ok(ctx)
}
async fn funds_permission(ctx: &AdminAuthContext, snapshot: &super::roles::RegistrationSnapshot, action_code: u32) -> Result<bool, String> {
    if ctx.institution_cid_number.as_bytes() != snapshot.cid_number { return Ok(false); }
    let identity = crate::chain_runtime::identity_from_binding_parts(&ctx.institution_code, Some(&ctx.institution_cid_number))?;
    let action = entitybase::BusinessActionId { module_tag: b"multisig".to_vec(), action_code };
    Ok(super::fetch_authorized_roles_at(&identity, &ctx.account_id, &action, snapshot.block_hash).await?
        .iter().any(|assignment| assignment.role_code == ctx.role_code && assignment.person_cid == ctx.person_cid))
}
async fn funds_accounts(view: &crate::chain_runtime::FinalizedChainView, cid: &str) -> Result<Vec<ChainAccountRow>, String> {
    let code = primitives::cid::code::institution_code_from_cid_number(cid).ok_or("机构CID无效")?;
    let accounts = crate::chain_runtime::institution_accounts_lookup_at(&code, cid, view).await?;
    let balances = crate::chain_runtime::funds_balances(view, &accounts.iter().map(|account| account.account_id).collect::<Vec<_>>()).await?;
    let mut rows = sorted_account_rows(&accounts);
    for row in &mut rows { row.balance_fen = row.account_id.as_ref().and_then(|account| balances.get(account)).map(u128::to_string); }
    Ok(rows)
}
pub(crate) async fn get_funds(State(state): State<AppState>, headers: HeaderMap, Path(cid): Path<String>) -> axum::response::Response {
    let result = async {
        let ctx = funds_reader(&state, &headers, &cid)?;
        let view = crate::chain_runtime::FinalizedChainView::connect().await.map_err(funds_read_error)?;
        let snapshot = super::roles::registration_snapshot_at(&cid, &view).await.map_err(funds_read_error)?;
        let accounts = funds_accounts(&view, &cid).await.map_err(funds_read_error)?;
        let (minimum, percent) = crate::chain_runtime::funds_limits(&view).map_err(funds_read_error)?;
        Ok::<_, axum::response::Response>(FundsState { cid_number: cid, accounts,
            can_transfer: funds_permission(&ctx, &snapshot, 0).await.map_err(funds_read_error)?,
            can_sweep: percent.is_some() && funds_permission(&ctx, &snapshot, 2).await.map_err(funds_read_error)?,
            can_safety: funds_permission(&ctx, &snapshot, 1).await.map_err(funds_read_error)?,
            minimum_balance_fen: minimum.to_string(), sweep_max_percent: percent.map(|value| value.to_string()), block_hash: format!("0x{}", hex::encode(view.block_hash.0)) })
    }.await;
    match result { Ok(data) => Json(ApiResponse { code: 0, message: "ok".into(), data }).into_response(), Err(error) => error }
}

async fn funds_call(ctx: &AdminAuthContext, cid: &str, input: &FundsInput) -> Result<(super::ChainCall, FundsQuote), axum::response::Response> {
    if ctx.institution_cid_number != cid { return Err(api_error(StatusCode::FORBIDDEN, 1003, "资金提案只能由本机构当前岗位发起")); }
    let view = crate::chain_runtime::FinalizedChainView::connect().await.map_err(funds_read_error)?;
    let snapshot = super::roles::registration_snapshot_at(cid, &view).await.map_err(funds_read_error)?;
    let accounts = funds_accounts(&view, cid).await.map_err(funds_read_error)?;
    let source = funds_account(&input.source_account_id)?;
    let source_hex = format!("0x{}", hex::encode(source));
    let row = accounts.iter().find(|account| account.account_id.as_deref() == Some(source_hex.as_str())).ok_or_else(|| funds_error("付款账户已注销或不属于本机构"))?;
    let main = accounts.iter().find(|account| account.account_kind == "main").and_then(|account| account.account_id.as_deref()).ok_or_else(|| funds_error("本机构主账户缺失"))?;
    let fee_row = accounts.iter().find(|account| account.account_kind == "fee").ok_or_else(|| funds_error("本机构费用账户缺失"))?;
    let action = funds_action(&input.kind, row.account_kind)
        .ok_or_else(|| funds_error("此账户不允许用于所选资金操作"))?;
    if !funds_permission(ctx, &snapshot, action).await.map_err(funds_read_error)? { return Err(api_error(StatusCode::FORBIDDEN, 1003, "当前岗位没有该资金业务的发起权限")); }
    let amount = funds_id(&input.amount_fen)?;
    if amount == 0 { return Err(funds_error("金额须大于零")); }
    let target = if input.kind == "sweep" {
        if !input.remark.is_empty() { return Err(funds_error("手续费划转不接受备注")); }
        let expected = funds_account(main)?;
        if input.beneficiary_account_id.as_ref().is_some_and(|value| funds_account(value).ok() != Some(expected)) { return Err(funds_error("手续费只能划转至本机构主账户")); }
        expected
    } else { funds_account(input.beneficiary_account_id.as_deref().ok_or_else(|| funds_error("请输入收款账户"))?)? };
    if source == target { return Err(funds_error("付款与收款账户不能相同")); }
    let (minimum, percent) = crate::chain_runtime::funds_limits(&view).map_err(funds_read_error)?;
    if amount < minimum && input.kind != "sweep" { return Err(funds_error("转账金额低于链上最低金额")); }
    let fee = primitives::fee_policy::calculate_onchain_fee(amount).saturating_add(if input.remark.is_empty() { 0 } else { primitives::fee_policy::FLAT_FEE });
    let source_balance = row.balance_fen.as_ref().and_then(|value| value.parse::<u128>().ok()).ok_or_else(|| funds_read_error("余额缺失"))?;
    let fee_balance = fee_row.balance_fen.as_ref().and_then(|value| value.parse::<u128>().ok()).ok_or_else(|| funds_read_error("费用余额缺失"))?;
    let maximum_sweep = if input.kind == "sweep" {
        let percent = percent.ok_or_else(|| funds_error("当前Runtime尚未支持通用手续费划转"))?;
        if percent > 100 { return Err(funds_read_error("划转比例无效")); }
        let cap = source_balance.saturating_sub(minimum).saturating_mul(percent).saturating_div(100);
        if amount > cap { return Err(funds_error("金额超过链上手续费划转上限")); }
        Some(cap.to_string())
    } else { None };
    if input.kind == "sweep" {
        let needed = amount.checked_add(fee).and_then(|value| value.checked_add(minimum)).ok_or_else(|| funds_error("金额溢出"))?;
        if source_balance < needed { return Err(funds_error("费用账户余额不足，须保留链上最低余额")); }
    } else {
        if amount.checked_add(minimum).is_none_or(|needed| source_balance < needed) { return Err(funds_error("付款账户余额不足，须保留链上最低余额")); }
        if fee.checked_add(minimum).is_none_or(|needed| fee_balance < needed) { return Err(funds_error("本机构费用账户余额不足")); }
    }
    let call = if input.kind == "sweep" { super::encode_funds_sweep(cid.as_bytes(), ctx.role_code.as_bytes(), source, amount) }
        else { super::encode_funds_transfer(cid.as_bytes(), ctx.role_code.as_bytes(), source, target, amount, input.remark.as_bytes(), action == 1) };
    use codec::DecodeAll;
    runtime::RuntimeCall::decode_all(&mut call.call_data.as_slice()).map_err(|_| funds_error("金额、备注或调用参数超过链上限制"))?;
    Ok((call, FundsQuote { fee_fen: fee.to_string(), source_balance_fen: source_balance.to_string(), fee_balance_fen: fee_balance.to_string(), minimum_balance_fen: minimum.to_string(), maximum_sweep_fen: maximum_sweep,
        beneficiary_account_id: format!("0x{}", hex::encode(target)), block_hash: format!("0x{}", hex::encode(view.block_hash.0)) }))
}
pub(crate) async fn quote_funds(State(state): State<AppState>, headers: HeaderMap, Path(cid): Path<String>, Json(input): Json<FundsInput>) -> axum::response::Response {
    let result = async { let ctx = funds_reader(&state, &headers, &cid)?; funds_call(&ctx, &cid, &input).await.map(|(_, quote)| quote) }.await;
    match result { Ok(data) => Json(ApiResponse { code: 0, message: "ok".into(), data }).into_response(), Err(error) => error }
}
pub(crate) async fn prepare_funds(State(state): State<AppState>, headers: HeaderMap, Path(cid): Path<String>, Json(input): Json<FundsInput>) -> axum::response::Response {
    let result = async {
        let ctx = funds_reader(&state, &headers, &cid)?;
        let (call, _) = funds_call(&ctx, &cid, &input).await?;
        let proof = crate::authentication::passkey::require_passkey_assertion(&state, &headers, &ctx.account_id)?;
        let purpose = match input.kind.as_str() { "sweep" => PURPOSE_FUNDS_SWEEP, "fund" => PURPOSE_FUNDS_FUND, _ => PURPOSE_FUNDS_TRANSFER };
        build_chain_sign_output(&state, InstitutionChainSignRequest { account_id: &ctx.account_id, cid_number: &cid, purpose,
            call_data: call.call_data, chain_action: call.action, context: serde_json::json!({"cid_number":cid,"actor_cid_number":ctx.institution_cid_number,"actor_role_code":ctx.role_code,"funds_request":input}) }, &proof).await
    }.await;
    match result { Ok(data) => Json(ApiResponse { code: 0, message: "ok".into(), data }).into_response(), Err(error) => error }
}
pub(crate) async fn get_funds_proposals(State(state): State<AppState>, headers: HeaderMap, Path(cid): Path<String>, axum::extract::Query(query): axum::extract::Query<FundsPageQuery>) -> axum::response::Response {
    let result = async {
        let ctx = funds_reader(&state, &headers, &cid)?;
        let at = query.at.as_ref().map(|value| crate::chain_submit::parse_hex32(value).ok_or_else(|| funds_error("最终块哈希无效"))).transpose()?;
        let view = crate::chain_runtime::FinalizedChainView::connect_at(at).await.map_err(funds_read_error)?;
        crate::chain_runtime::funds_page(&view, &cid, &ctx.person_cid, query.cursor.as_deref()).await.map_err(funds_read_error)
    }.await;
    match result { Ok(data) => Json(ApiResponse { code: 0, message: "ok".into(), data }).into_response(), Err(error) => error }
}
async fn funds_vote_call(ctx: &AdminAuthContext, cid: &str, input: &FundsVoteInput) -> Result<super::ChainCall, axum::response::Response> {
    if ctx.institution_cid_number != cid { return Err(api_error(StatusCode::FORBIDDEN, 1003, "请先选择该机构的任职岗位")); }
    let id = funds_id(&input.proposal_id)?;
    let view = crate::chain_runtime::FinalizedChainView::connect().await.map_err(funds_read_error)?;
    let proposal = crate::chain_runtime::funds_proposal(&view, cid, id, &ctx.person_cid).await.map_err(funds_read_error)?.ok_or_else(|| funds_error("资金提案不存在或已清理"))?;
    if !proposal.vote_roles.iter().any(|role| role.role_code == input.role_code && role.can_vote) { return Err(api_error(StatusCode::FORBIDDEN, 1003, "没有原提案的有效冻结票据或已投票")); }
    let identity = crate::chain_identity::read_citizen_identity_at(&ctx.person_cid, Some(view.block_hash.0)).await.map_err(funds_read_error)?;
    let signer = funds_account(&ctx.account_id)?;
    if identity.active_binding().is_none() || !(0..3).any(|slot| identity.account_at_slot(slot) == Some(signer)) { return Err(api_error(StatusCode::CONFLICT, 1005, "投票人员当前绑定已变化")); }
    Ok(super::encode_funds_vote(id, input.role_code.as_bytes(), input.approve))
}
pub(crate) async fn prepare_funds_vote(State(state): State<AppState>, headers: HeaderMap, Path(cid): Path<String>, Json(input): Json<FundsVoteInput>) -> axum::response::Response {
    let result = async {
        let ctx = funds_reader(&state, &headers, &cid)?;
        let call = funds_vote_call(&ctx, &cid, &input).await?;
        let proof = crate::authentication::passkey::require_passkey_assertion(&state, &headers, &ctx.account_id)?;
        build_chain_sign_output(&state, InstitutionChainSignRequest { account_id: &ctx.account_id, cid_number: &cid, purpose: PURPOSE_FUNDS_VOTE,
            call_data: call.call_data, chain_action: call.action, context: serde_json::json!({"cid_number":cid,"actor_cid_number":ctx.institution_cid_number,"actor_role_code":ctx.role_code,"funds_vote":input}) }, &proof).await
    }.await;
    match result { Ok(data) => Json(ApiResponse { code: 0, message: "ok".into(), data }).into_response(), Err(error) => error }
}
pub(crate) async fn recheck_funds(ctx: &AdminAuthContext, session: &crate::transactions::session::ChainSignSession) -> Result<(), axum::response::Response> {
    let cid = session.context["cid_number"].as_str().ok_or_else(|| funds_error("资金会话缺少机构CID"))?;
    let call = if session.purpose == PURPOSE_FUNDS_VOTE {
        let input: FundsVoteInput = serde_json::from_value(session.context["funds_vote"].clone()).map_err(|_| funds_error("资金投票会话损坏"))?;
        funds_vote_call(ctx, cid, &input).await?
    } else {
        let input: FundsInput = serde_json::from_value(session.context["funds_request"].clone()).map_err(|_| funds_error("资金会话损坏"))?;
        let expected = match input.kind.as_str() { "transfer" => PURPOSE_FUNDS_TRANSFER, "sweep" => PURPOSE_FUNDS_SWEEP, "fund" => PURPOSE_FUNDS_FUND, _ => return Err(funds_error("资金用途无效")) };
        if expected != session.purpose { return Err(funds_error("资金会话用途不一致")); }
        funds_call(ctx, cid, &input).await?.0
    };
    if call.call_data != session.call_data { return Err(api_error(StatusCode::CONFLICT, 1005, "原资金调用或岗位已变化，请重新核对")); }
    Ok(())
}
