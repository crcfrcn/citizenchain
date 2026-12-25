use onpsql::db::SqlConnection;
// Institution records, accounts, permissions and governance.

#[cfg(test)]
include!("../tests/orgs.rs");

// 统一公开机构接口，查询本机构资料，并维护机构投影。 / Unify and disclose the institutional interface, query the institutional information, and maintain the institutional projection.

mod accounts {
    //! 查询和派生机构账户，并构造账户新增、关闭的治理提案。 / Query and derive institutional accounts, and construct governance proposals for new and closed accounts.

    use axum::{
        extract::{Path, State},
        http::{HeaderMap, StatusCode},
        response::IntoResponse,
        Json,
    };
    use serde::Serialize;

    use crate::authentication::login::{require_admin_any, AdminAuthContext};
    use crate::authorization::get_visible_scope;
    use crate::chain_runtime::{institution_accounts_lookup, OnChainInstitutionAccount};
    use crate::institutions::{build_chain_sign_output, code_bytes, InstitutionChainSignRequest};
    use crate::institutions::{
        encode_propose_add_institution_account, encode_propose_close_institution,
        ProposeAddInstitutionAccountArgs, ProposeCloseInstitutionArgs,
    };
    use crate::institutions::{
        institution_account_kind_label, is_protocol_account_name, validate_account_name,
    };
    use crate::institutions::{CreateAccountInput, DeleteAccountInput};
    use crate::*;

    /// 新增机构自定义账户提案用途。提交成功后读侧从链读,不落本地副本。 / New institutional custom account proposal purpose. After successful submission, the reading side reads from the chain and does not drop the local copy.
    pub(crate) const PURPOSE_INSTITUTION_ADD_ACCOUNT: &str = "INSTITUTION_ADD_ACCOUNT";
    /// 关闭机构自定义账户提案用途。提交成功后读侧从链读,不落本地副本。 / Close the purpose of the institution's custom account proposal. After successful submission, the reading side reads from the chain and does not drop the local copy.
    pub(crate) const PURPOSE_INSTITUTION_CLOSE_ACCOUNT: &str = "INSTITUTION_CLOSE_ACCOUNT";

    async fn authorize_account_operation(
        ctx: &AdminAuthContext,
        cid: &str,
    ) -> Result<bool, axum::response::Response> {
        let view = crate::chain_runtime::FinalizedChainView::connect().await.map_err(funds_read_error)?;
        let snapshot = super::roles::registration_snapshot_at(cid, &view).await.map_err(funds_read_error)?;
        funds_role(ctx, &snapshot).ok_or_else(|| api_error(StatusCode::FORBIDDEN, 1003,
            "须由本机构至少三名有效账户管理员办理"))?;
        Ok(snapshot.owner == crate::chain_runtime::EntityPallet::Private)
    }

    pub(crate) async fn recheck_account_operation(
        ctx: &AdminAuthContext, call_data: &[u8], expected_index: u8,
    ) -> Result<(), axum::response::Response> {
        use codec::Decode;
        let [pallet @ (30 | 31), index, payload @ ..] = call_data else {
            return Err(funds_error("机构账户调用无效"));
        };
        if *index != expected_index { return Err(funds_error("账户操作与签名用途不一致")); }
        let cid = Vec::<u8>::decode(&mut &payload[..]).map_err(|_| funds_error("机构 CID 无效"))?;
        let cid = std::str::from_utf8(&cid).map_err(|_| funds_error("机构 CID 无效"))?;
        let is_private = authorize_account_operation(ctx, cid).await?;
        if is_private != (*pallet == 31) { return Err(funds_error("机构登记分区已变化")); }
        Ok(())
    }

    fn parse_account_request_id(value: Option<&str>) -> Result<Option<u128>, axum::response::Response> {
        value.map(funds_id).transpose()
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
        // 协议账户(主/费用/两和基金/安全基金/永久质押/清算)永不可由管理员新增。
        if is_protocol_account_name(&account_name) {
            return api_error(StatusCode::CONFLICT, 1007, "协议账户不可新增");
        }
        let cid_number = cid_number.trim().to_string();
        let is_private = match authorize_account_operation(&ctx, &cid_number).await {
            Ok(value) => value,
            Err(response) => return response,
        };
        let request_id = match parse_account_request_id(input.request_id.as_deref()) {
            Ok(value) => value,
            Err(response) => return response,
        };
        let chain = encode_propose_add_institution_account(&ProposeAddInstitutionAccountArgs {
            cid_number: cid_number.clone().into_bytes(),
            request_id,
            account_names: vec![account_name.clone().into_bytes()],
            is_private,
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
        // 协议账户(主/费用/两和基金/安全基金/永久质押/清算)永不可关闭。
        if is_protocol_account_name(&account_name) {
            return api_error(StatusCode::CONFLICT, 1007, "协议账户不可删除");
        }
        let cid_number = cid_number.trim().to_string();
        let is_private = match authorize_account_operation(&ctx, &cid_number).await {
            Ok(value) => value,
            Err(response) => return response,
        };
        let request_id = match parse_account_request_id(input.request_id.as_deref()) {
            Ok(value) => value,
            Err(response) => return response,
        };
        let Some(institution_account_id) = derive_account_bytes(&cid_number, &account_name) else {
            return api_error(StatusCode::BAD_REQUEST, 1001, "自定义账户地址无效");
        };
        let balance = async {
            let view = crate::chain_runtime::FinalizedChainView::connect().await?;
            crate::chain_runtime::account_free_balance_at(&view, &institution_account_id).await
        }.await;
        match balance {
            Ok(0) => (),
            Ok(_) => return api_error(StatusCode::CONFLICT, 1007, "账户有余额，请先在机构资金转出余额"),
            Err(_) => return api_error(StatusCode::BAD_GATEWAY, 5002, "无法读取账户余额"),
        }
        let chain = encode_propose_close_institution(&ProposeCloseInstitutionArgs {
            actor_cid_number: cid_number.clone().into_bytes(),
            request_id,
            institution_account_id,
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
            genesis::cid::code::institution_code_from_str(code).ok_or("invalid institution code")?;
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

    /// 共用链端类别顺序：主账户、公民付账户、其它协议账户、自定义账户；不使用存储哈希遍历顺序。 / Use protocol kind order, followed by named accounts, rather than storage hash order.
    fn sorted_account_rows(accounts: &[OnChainInstitutionAccount]) -> Vec<ChainAccountRow> {
        let mut ordered = accounts.iter().collect::<Vec<_>>();
        ordered.sort_by(|left, right| {
            let left_kind = accounts::institution_protocol_kind_by_name(&left.account_name);
            let right_kind = accounts::institution_protocol_kind_by_name(&right.account_name);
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
            institution_account_kind_label(&cid_number, &account_name, &account_id.account_id).expect("validated chain account kind");
        let account_name = if account_kind == "pay" { genesis::accounts::RESERVED_NAME_PAY_STR.to_owned() } else { account_name };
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
    mod detail_tests {
        orgs_tests!(institutions_accounts_handler_detail_tests);
    }

    use genesis::accounts;
    use genesis::core_const::CC58_FORMAT;

    /// 按 `account_name` 路由并派生机构账户地址的 32 字节 `AccountId`(唯一真源同上)。 / Route by `account_name` and derive the 32-byte `AccountId` of the institutional account address (the only true source is the same as above).
    ///
    /// 返回 `None` 当 `account_name` 为空串(与链端 `EmptyAccountName` 对齐)。 / Return `None` when `account_name` is an empty string (aligned with `EmptyAccountName` at the chain end).
    /// 关闭账户提案需要账户与主账户的裸 32 字节 AccountId(SCALE 无长度前缀),用本函数取。 / Closing the account proposal requires the bare 32-byte AccountId (SCALE without length prefix) of the account and the main account, which is taken with this function.
    pub(crate) fn derive_account_bytes(cid_number: &str, account_name: &str) -> Option<[u8; 32]> {
        accounts::institution_kind_by_name(cid_number.as_bytes(), account_name.as_bytes())
            .map(|kind| kind.derive(CC58_FORMAT))
    }

    // 机构资金治理复用原签名会话；本地不保存余额、提案或第二套财务账。
    pub(crate) const PURPOSE_FUNDS_TRANSFER: &str = "INSTITUTION_FUNDS_TRANSFER";
    pub(crate) const PURPOSE_FUNDS_FUND: &str = "INSTITUTION_FUNDS_FUND";
    pub(crate) const PURPOSE_FUNDS_SIGN: &str = "INSTITUTION_FUNDS_SIGN";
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
    pub(crate) struct FundsSignInput {
        pub proposal_id: String,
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
        can_safety: bool,
        minimum_balance_fen: String,
        block_hash: String,
    }
    #[derive(Serialize)]
    #[serde(rename_all = "camelCase")]
    struct FundsQuote {
        execution_fee_fen: String,
        operation_fee_fen: String,
        source_balance_fen: String,
        minimum_balance_fen: String,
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
            "withdrawal" if account_kind == "clearing" => Some(3),
            "fund" if dedicated_fund_kind(account_kind) => Some(if account_kind == "safety_fund" { 1 } else { 0 }),
            "close" if account_kind == "named" => Some(2),
            _ => None,
        }
    }
    pub(crate) async fn list_account_operations(
        State(state): State<AppState>, headers: HeaderMap, Path(cid): Path<String>,
        axum::extract::Query(query): axum::extract::Query<FundsPageQuery>,
    ) -> axum::response::Response {
        let result = async {
            let ctx = funds_reader(&state, &headers, &cid)?;
            let view = crate::chain_runtime::FinalizedChainView::connect().await.map_err(funds_read_error)?;
            let snapshot = super::roles::registration_snapshot_at(&cid, &view).await.map_err(funds_read_error)?;
            let can_manage = funds_role(&ctx, &snapshot).is_some();
            let cursor = parse_account_request_id(query.cursor.as_deref())?;
            let (operations, next) = crate::chain_runtime::account_operations(&view, &cid, snapshot.owner, cursor)
                .await.map_err(funds_read_error)?;
            let accounts = funds_accounts(&view, &cid).await.map_err(funds_read_error)?;
            let items = operations.into_iter().map(|(id, row)| {
                use entitybase::accounts::AccountOperation;
                let (kind, names) = match row.operation {
                    AccountOperation::Open(names) => ("open", names.into_iter().map(|name| String::from_utf8_lossy(&name).into_owned()).collect::<Vec<_>>()),
                    AccountOperation::Close(address) => {
                        let address = format!("0x{}", hex::encode(<runtime::AccountId as AsRef<[u8]>>::as_ref(&address)));
                        ("close", accounts.iter().find(|account| account.account_id.as_deref() == Some(&address))
                            .map(|account| vec![account.account_name.clone()]).unwrap_or_else(|| vec![address]))
                    }
                };
                let current = row.executed_at.is_none() && row.expires_at > view.block_height();
                serde_json::json!({ "id": id.to_string(), "kind": kind, "names": names,
                    "signed": row.signers.len(), "required": row.required, "executed": row.executed_at.is_some(),
                    "canSign": current && can_manage && names.len() == 1
                        && !row.signers.iter().any(|person| person.as_slice() == ctx.person_cid.as_bytes()) })
            }).collect::<Vec<_>>();
            Ok::<_, axum::response::Response>(serde_json::json!({"items": items, "nextCursor": next.map(|id| id.to_string())}))
        }.await;
        match result {
            Ok(data) => Json(ApiResponse {code: 0, message: "ok".into(), data}).into_response(),
            Err(error) => error,
        }
    }

    fn funds_reader(state: &AppState, headers: &HeaderMap, cid: &str) -> Result<AdminAuthContext, axum::response::Response> {
        let ctx = require_admin_any(state, headers)?;
        let inst = state.db.get_institution_with_accounts(cid).map_err(funds_read_error)?
            .ok_or_else(|| api_error(StatusCode::NOT_FOUND, 1004, "机构不存在"))?.0;
        if !can_read_accounts(&ctx, &inst) { return Err(api_error(StatusCode::FORBIDDEN, 1003, "机构不在可见范围")); }
        Ok(ctx)
    }
    fn funds_role(ctx: &AdminAuthContext, snapshot: &super::roles::RegistrationSnapshot) -> Option<String> {
        let role = entitybase::roles::ROLE_CODE_ACCOUNT_ADMINISTRATOR;
        if ctx.institution_cid_number.as_bytes() != snapshot.cid_number
            || !ctx.roles.iter().any(|assignment| assignment.code.as_bytes() == role)
        {
            return None;
        }
        let rows = snapshot.assignments.iter().find(|(key, _)| key.as_slice() == role)?.1.as_slice();
        (rows.iter().filter(|row| row.assignment_status == entitybase::InstitutionAssignmentStatus::Active).count() >= 3
            && rows.iter().any(|row| row.person_cid.as_slice() == ctx.person_cid.as_bytes()
                && row.assignment_status == entitybase::InstitutionAssignmentStatus::Active))
            .then(|| entitybase::roles::ACCOUNT_ADMINISTRATOR.role_code.to_owned())
    }
    async fn funds_accounts(view: &crate::chain_runtime::FinalizedChainView, cid: &str) -> Result<Vec<ChainAccountRow>, String> {
        let code = genesis::cid::code::institution_code_from_cid_number(cid).ok_or("机构CID无效")?;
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
            let minimum = crate::chain_runtime::funds_minimum_balance(&view).map_err(funds_read_error)?;
            Ok::<_, axum::response::Response>(FundsState { cid_number: cid, accounts,
                can_transfer: funds_role(&ctx, &snapshot).is_some(),
                can_safety: funds_role(&ctx, &snapshot).is_some(),
                minimum_balance_fen: minimum.to_string(), block_hash: format!("0x{}", hex::encode(view.block_hash.0)) })
        }.await;
        match result { Ok(data) => Json(ApiResponse { code: 0, message: "ok".into(), data }).into_response(), Err(error) => error }
    }

    fn funds_fees(
        amount: u128,
        has_remark: bool,
        minimum: u128,
        source_balance: u128,
        signer_balance: u128,
    ) -> Result<(u128, u128), &'static str> {
        use genesis::core_const::{calculate_transfer_fee, ONCHAIN_MIN_FEE};

        let execution_fee = calculate_transfer_fee(amount, has_remark);
        let source_required = amount.checked_add(execution_fee).and_then(|total| total.checked_add(minimum));
        if source_required.is_none_or(|needed| source_balance < needed) {
            return Err("转出账户余额不足以支付本金和执行手续费，须保留链上最低余额");
        }
        if ONCHAIN_MIN_FEE.checked_add(minimum).is_none_or(|needed| signer_balance < needed) {
            return Err("签署钱包余额不足以支付操作费");
        }
        Ok((execution_fee, ONCHAIN_MIN_FEE))
    }

    async fn funds_call(ctx: &AdminAuthContext, cid: &str, input: &FundsInput) -> Result<(super::ChainCall, FundsQuote, String), axum::response::Response> {
        if ctx.institution_cid_number != cid { return Err(api_error(StatusCode::FORBIDDEN, 1003, "资金提案只能由本机构当前岗位发起")); }
        let view = crate::chain_runtime::FinalizedChainView::connect().await.map_err(funds_read_error)?;
        let snapshot = super::roles::registration_snapshot_at(cid, &view).await.map_err(funds_read_error)?;
        let accounts = funds_accounts(&view, cid).await.map_err(funds_read_error)?;
        let source = funds_account(&input.source_account_id)?;
        let source_hex = format!("0x{}", hex::encode(source));
        let row = accounts.iter().find(|account| account.account_id.as_deref() == Some(source_hex.as_str())).ok_or_else(|| funds_error("付款账户已注销或不属于本机构"))?;
        let action = funds_action(&input.kind, row.account_kind)
            .ok_or_else(|| funds_error("此账户不允许用于所选资金操作"))?;
        let role = funds_role(ctx, &snapshot)
            .ok_or_else(|| api_error(StatusCode::FORBIDDEN, 1003, "须由本机构至少三名在任账户管理员共同办理"))?;
        let input_amount = funds_id(&input.amount_fen)?;
        let amount = input_amount;
        if amount == 0 { return Err(funds_error("金额须大于零")); }
        let target = funds_account(input.beneficiary_account_id.as_deref().ok_or_else(|| funds_error("请输入收款账户"))?)?;
        if source == target { return Err(funds_error("付款与收款账户不能相同")); }
        let minimum = crate::chain_runtime::funds_minimum_balance(&view).map_err(funds_read_error)?;
        let source_balance = row.balance_fen.as_ref().and_then(|value| value.parse::<u128>().ok())
            .ok_or_else(|| funds_read_error("转出账户余额缺失"))?;
        let signer_balance = crate::chain_runtime::account_free_balance_at(&view, &funds_account(&ctx.account_id)?)
            .await.map_err(funds_read_error)?;
        let mut retained=minimum;
        let (kind, amount, execution_fee, operation_fee) = if action == 2 {
            let execution_fee = genesis::core_const::calculate_transfer_fee(source_balance, false);
            let net = source_balance.checked_sub(execution_fee).filter(|net| *net >= minimum)
                .ok_or_else(|| funds_error("账户余额不足以支付手续费和转账最低金额"))?;
            if input_amount != source_balance || !input.remark.is_empty() {
                return Err(funds_error("转出前余额已变化，整笔余额转出不可带备注"));
            }
            let operation_fee = genesis::core_const::ONCHAIN_MIN_FEE;
            if signer_balance < operation_fee.saturating_add(minimum) {
                return Err(funds_error("签署钱包不足以支付操作费"));
            }
            (entitybase::payment::InstitutionPaymentKind::SweepNamedAccount { gross: source_balance }, net, execution_fee, operation_fee)
        } else {
            if amount < minimum { return Err(funds_error("转账金额低于链上最低金额")); }
            let (execution_fee, operation_fee) = funds_fees(amount, !input.remark.is_empty(), minimum, source_balance, signer_balance)
                .map_err(funds_error)?;
            let kind = if action == 3 {
                let debit=amount.checked_add(execution_fee).ok_or_else(||funds_error("金额溢出"))?;
                let (registration_id,required)=crate::chain_runtime::clearing_quote(&view,cid,&source,source_balance,debit)
                    .await.map_err(funds_error)?;
                retained=required;
                entitybase::payment::InstitutionPaymentKind::OffbankWithdrawal {registration_id}
            } else if action == 1 { entitybase::payment::InstitutionPaymentKind::SafetyFund }
                else { entitybase::payment::InstitutionPaymentKind::Native };
            (kind, amount, execution_fee, operation_fee)
        };
        let payment = entitybase::payment::InstitutionPayment {
            kind,
            institution: cid.as_bytes().to_vec().try_into().map_err(|_| funds_error("机构CID过长"))?,
            source: runtime::AccountId::new(source),
            recipient: runtime::AccountId::new(target),
            amount,
            remark: input.remark.as_bytes().to_vec().try_into().map_err(|_| funds_error("备注超过链上长度"))?,
        };
        let (action, call_data) = crate::chain_runtime::institution_payment_call(&payment, None);
        let call = super::ChainCall { action, call_data };
        let quote = FundsQuote {
            execution_fee_fen: execution_fee.to_string(),
            operation_fee_fen: operation_fee.to_string(),
            source_balance_fen: source_balance.to_string(),
            minimum_balance_fen: retained.to_string(),
            beneficiary_account_id: format!("0x{}", hex::encode(target)),
            block_hash: format!("0x{}", hex::encode(view.block_hash.0)),
        };
        Ok((call, quote, role))
    }
    pub(crate) async fn quote_funds(State(state): State<AppState>, headers: HeaderMap, Path(cid): Path<String>, Json(input): Json<FundsInput>) -> axum::response::Response {
        let result = async { let ctx = funds_reader(&state, &headers, &cid)?; funds_call(&ctx, &cid, &input).await.map(|(_, quote, _)| quote) }.await;
        match result { Ok(data) => Json(ApiResponse { code: 0, message: "ok".into(), data }).into_response(), Err(error) => error }
    }
    pub(crate) async fn prepare_funds(State(state): State<AppState>, headers: HeaderMap, Path(cid): Path<String>, Json(input): Json<FundsInput>) -> axum::response::Response {
        let result = async {
            let ctx = funds_reader(&state, &headers, &cid)?;
            let (call, _, role) = funds_call(&ctx, &cid, &input).await?;
            let proof = crate::authentication::passkey::require_passkey_assertion(&state, &headers, &ctx.account_id)?;
            let purpose = match input.kind.as_str() { "fund" => PURPOSE_FUNDS_FUND, _ => PURPOSE_FUNDS_TRANSFER };
            build_chain_sign_output(&state, InstitutionChainSignRequest { account_id: &ctx.account_id, cid_number: &cid, purpose,
                call_data: call.call_data, chain_action: call.action, context: serde_json::json!({"cid_number":cid,"actor_cid_number":ctx.institution_cid_number,"actor_role_code":role,"funds_request":input}) }, &proof).await
        }.await;
        match result { Ok(data) => Json(ApiResponse { code: 0, message: "ok".into(), data }).into_response(), Err(error) => error }
    }
    pub(crate) async fn get_funds_proposals(State(state): State<AppState>, headers: HeaderMap, Path(cid): Path<String>, axum::extract::Query(query): axum::extract::Query<FundsPageQuery>) -> axum::response::Response {
        let result = async {
            let ctx = funds_reader(&state, &headers, &cid)?;
            let at = query.at.as_ref().map(|value| crate::chain_submit::parse_hex32(value).ok_or_else(|| funds_error("最终块哈希无效"))).transpose()?;
            let view = crate::chain_runtime::FinalizedChainView::connect_at(at).await.map_err(funds_read_error)?;
            let signer = (ctx.institution_cid_number == cid)
                .then(|| funds_account(&ctx.account_id).map(|wallet| (wallet, ctx.person_cid.as_str()))).transpose()?;
            crate::chain_runtime::funds_page(&view, &cid, signer, query.cursor.as_deref()).await.map_err(funds_read_error)
        }.await;
        match result { Ok(data) => Json(ApiResponse { code: 0, message: "ok".into(), data }).into_response(), Err(error) => error }
    }
    async fn funds_sign_call(ctx: &AdminAuthContext, cid: &str, input: &FundsSignInput) -> Result<super::ChainCall, axum::response::Response> {
        if ctx.institution_cid_number != cid { return Err(api_error(StatusCode::FORBIDDEN, 1003, "当前机构岗位已失效")); }
        let id = funds_id(&input.proposal_id)?;
        let view = crate::chain_runtime::FinalizedChainView::connect().await.map_err(funds_read_error)?;
        let account = funds_account(&ctx.account_id)?;
        let request = crate::chain_runtime::institution_payment(&view, cid, id).await.map_err(funds_read_error)?
            .ok_or_else(|| funds_error("付款请求不存在"))?;
        if !crate::chain_runtime::can_sign_institution_payment(&view, cid, id, account).await.map_err(funds_read_error)? {
            return Err(api_error(StatusCode::FORBIDDEN, 1003, "当前账户管理员无法签署这笔付款"));
        }
        let (action, call_data) = crate::chain_runtime::institution_payment_call(&request.payment, Some(id));
        Ok(super::ChainCall { action, call_data })
    }
    pub(crate) async fn prepare_funds_sign(State(state): State<AppState>, headers: HeaderMap, Path(cid): Path<String>, Json(input): Json<FundsSignInput>) -> axum::response::Response {
        let result = async {
            let ctx = funds_reader(&state, &headers, &cid)?;
            let call = funds_sign_call(&ctx, &cid, &input).await?;
            let proof = crate::authentication::passkey::require_passkey_assertion(&state, &headers, &ctx.account_id)?;
            build_chain_sign_output(&state, InstitutionChainSignRequest { account_id: &ctx.account_id, cid_number: &cid, purpose: PURPOSE_FUNDS_SIGN,
                call_data: call.call_data, chain_action: call.action, context: serde_json::json!({"cid_number":cid,"actor_cid_number":ctx.institution_cid_number,"funds_sign":input}) }, &proof).await
        }.await;
        match result { Ok(data) => Json(ApiResponse { code: 0, message: "ok".into(), data }).into_response(), Err(error) => error }
    }
    pub(crate) async fn recheck_funds(ctx: &AdminAuthContext, session: &crate::transactions::session::ChainSignSession) -> Result<(), axum::response::Response> {
        let cid = session.context["cid_number"].as_str().ok_or_else(|| funds_error("资金会话缺少机构CID"))?;
        let call = if session.purpose == PURPOSE_FUNDS_SIGN {
            let input: FundsSignInput = serde_json::from_value(session.context["funds_sign"].clone()).map_err(|_| funds_error("资金签名会话损坏"))?;
            funds_sign_call(ctx, cid, &input).await?
        } else {
            let input: FundsInput = serde_json::from_value(session.context["funds_request"].clone()).map_err(|_| funds_error("资金会话损坏"))?;
            let expected = match input.kind.as_str() { "transfer" | "close" | "withdrawal" => PURPOSE_FUNDS_TRANSFER, "fund" => PURPOSE_FUNDS_FUND, _ => return Err(funds_error("资金用途无效")) };
            if expected != session.purpose { return Err(funds_error("资金会话用途不一致")); }
            funds_call(ctx, cid, &input).await?.0
        };
        if call.call_data != session.call_data { return Err(api_error(StatusCode::CONFLICT, 1005, "原资金调用或岗位已变化，请重新核对")); }
        Ok(())
    }
}
mod chain_call {
    //! 编码机构治理和账户操作。 / Encode governance and account operations.

    use codec::{Compact, Encode};

    /// PublicEntity pallet 索引。 / PublicEntity pallet index.
    pub const PUBLIC_MANAGE_PALLET_INDEX: u8 = 30;
    /// PrivateEntity pallet 索引。 / PrivateEntity pallet index.
    pub const PRIVATE_MANAGE_PALLET_INDEX: u8 = 31;
    /// 机构内部治理提案 call index。 / Call index of institutional internal governance proposal.
    pub const PROPOSE_INSTITUTION_GOVERNANCE_CALL_INDEX: u8 = 4;
    /// 机构自定义账户开户联署调用。
    pub const PROPOSE_ADD_INSTITUTION_ACCOUNT_CALL_INDEX: u8 = 5;
    /// 机构自定义账户注销联署调用。
    pub const PROPOSE_CLOSE_INSTITUTION_CALL_INDEX: u8 = 6;

    /// `institution_governance` 完整参数。 / `institution_governance` complete parameter.
    ///
    /// 机构操作 = 发起管理员使用签名钱包直接冷签一笔普通 extrinsic;call 不嵌独立凭证 / Institutional operation = initiate the administrator to use the signature wallet to directly sign an ordinary extrinsic; call without embedding independent credentials
    /// 签名/公钥/nonce/作用域,授权由 runtime 在 origin 处以 人员CID有效任职 + 岗位码校验。 / Signature/public key/nonce/scope, authorized by runtime at origin with personnel CID effective service + job code verification.
    #[derive(Debug, Clone)]
    pub struct ProposeInstitutionGovernanceArgs {
        pub is_private: bool,
        pub cid_number: Vec<u8>,
        /// `entitybase::InstitutionGovernanceAction` 的 SCALE 字节。 / SCALE byte of `entitybase::InstitutionGovernanceAction`.
        pub governance_action: Vec<u8>,
        pub institution_code: [u8; 4],
        pub actor_cid_number: Vec<u8>,
        /// 发起人当前任职的机构岗位码；runtime 据此校验业务提案权限。 / The position code of the promoter's current institution; runtime checks the business proposal authority accordingly.
        pub proposer_role_code: Vec<u8>,
    }

    #[derive(Debug, Clone)]
    pub struct ProposeAddInstitutionAccountArgs {
        pub is_private: bool,
        pub cid_number: Vec<u8>,
        pub request_id: Option<u128>,
        pub account_names: Vec<Vec<u8>>,
    }

    #[derive(Debug, Clone)]
    pub struct ProposeCloseInstitutionArgs {
        pub is_private: bool,
        pub actor_cid_number: Vec<u8>,
        pub request_id: Option<u128>,
        pub institution_account_id: [u8; 32],
    }

    fn encode_bytes(out: &mut Vec<u8>, value: &[u8]) {
        out.extend(Compact(value.len() as u32).encode());
        out.extend_from_slice(value);
    }

    /// QR 链动作码：`(pallet_index << 8) | call_index`。 / QR chain action code: `(pallet_index << 8) | call_index`.
    pub const fn chain_action_code(pallet_index: u8, call_index: u8) -> u16 {
        ((pallet_index as u16) << 8) | call_index as u16
    }

    /// 一条待冷签链调用。 / A pending cold signature chain call.
    pub struct ChainCall {
        pub action: u16,
        pub call_data: Vec<u8>,
    }

    /// 原资金发起 ABI 的历史编码。




    /// 编码机构内部治理提案调用。字段顺序与 runtime call index 8 完全一致。 / Call for the internal governance proposal of the coding agency. The order of fields is exactly the same as that of runtime call index 8.
    pub fn encode_propose_institution_governance(args: &ProposeInstitutionGovernanceArgs) -> ChainCall {
        let pallet_index = if args.is_private {
            PRIVATE_MANAGE_PALLET_INDEX
        } else {
            PUBLIC_MANAGE_PALLET_INDEX
        };
        let mut out = vec![pallet_index, PROPOSE_INSTITUTION_GOVERNANCE_CALL_INDEX];

        encode_bytes(&mut out, &args.cid_number);
        out.extend_from_slice(&args.governance_action);
        encode_bytes(&mut out, &args.actor_cid_number);
        encode_bytes(&mut out, &args.proposer_role_code);

        ChainCall {
            action: chain_action_code(pallet_index, PROPOSE_INSTITUTION_GOVERNANCE_CALL_INDEX),
            call_data: out,
        }
    }

    /// 编码「新增机构自定义账户」提案调用。字段顺序与 runtime call index 7 完全一致: / Coding "New Institution Custom Account" proposal call. The field order is exactly the same as runtime call index 7:
    /// `cid_number` → `account_names: Vec<Vec<u8>>` → `proposer_role_code`。
    pub fn encode_propose_add_institution_account(
        args: &ProposeAddInstitutionAccountArgs,
    ) -> ChainCall {
        let pallet_index = if args.is_private {
            PRIVATE_MANAGE_PALLET_INDEX
        } else {
            PUBLIC_MANAGE_PALLET_INDEX
        };
        let mut out = vec![pallet_index, PROPOSE_ADD_INSTITUTION_ACCOUNT_CALL_INDEX];

        encode_bytes(&mut out, &args.cid_number);
        args.request_id.encode_to(&mut out);
        // BoundedVec<AccountNameOf, _> 与 Vec<Vec<u8>> 的 SCALE 一致:Compact(个数) ++ 逐个 (Compact(长度) ++ 字节)。 / BoundedVec<AccountNameOf, _> is consistent with the SCALE of Vec<Vec<u8>>: Compact (number) ++ one by one (Compact (length) ++ bytes).
        out.extend(Compact(args.account_names.len() as u32).encode());
        for name in &args.account_names {
            encode_bytes(&mut out, name);
        }

        ChainCall {
            action: chain_action_code(pallet_index, PROPOSE_ADD_INSTITUTION_ACCOUNT_CALL_INDEX),
            call_data: out,
        }
    }

    /// 编码「关闭机构自定义账户」提案调用。字段顺序与 runtime call index 1 完全一致: / Code "Close the institutional custom account" proposal call. The order of fields is exactly the same as runtime call index 1:
    /// `actor_cid_number` → `proposer_role_code` → `institution_account_id` → `beneficiary_account_id`。
    /// 两个 AccountId 均为 32 字节定长数组(SCALE 无长度前缀)。 / Both AccountIds are 32-byte fixed-length arrays (SCALE without length prefix).
    pub fn encode_propose_close_institution(args: &ProposeCloseInstitutionArgs) -> ChainCall {
        let pallet_index = if args.is_private {
            PRIVATE_MANAGE_PALLET_INDEX
        } else {
            PUBLIC_MANAGE_PALLET_INDEX
        };
        let mut out = vec![pallet_index, PROPOSE_CLOSE_INSTITUTION_CALL_INDEX];

        encode_bytes(&mut out, &args.actor_cid_number);
        args.request_id.encode_to(&mut out);
        out.extend_from_slice(&args.institution_account_id);

        ChainCall {
            action: chain_action_code(pallet_index, PROPOSE_CLOSE_INSTITUTION_CALL_INDEX),
            call_data: out,
        }
    }

    #[cfg(test)]
    #[allow(clippy::expect_used, clippy::unwrap_used)]
    mod tests {
        orgs_tests!(institutions_chain_call);
    }
}

mod governance {
    //! 机构岗位、人员任职和法代治理；签名由人员CID当前绑定钱包完成。 / Institutional positions, personnel positions and legal governance; the signature is completed by the current binding wallet of the personnel CID.
    use super::{encode_propose_institution_governance, roles, ProposeInstitutionGovernanceArgs};
    use crate::{
        api_error, chain_submit, require_admin_any,
        authentication::login::AdminAuthContext,
        transactions::session::{ChainSignSession, SESSION_TTL_SECS},
        ApiResponse, AppState,
    };
    use axum::{
        extract::{Path, State},
        http::{HeaderMap, StatusCode},
        response::IntoResponse,
        Json,
    };
    use chrono::{Duration, Utc};
    use codec::Encode;
    use serde::{Deserialize, Serialize};
    use uuid::Uuid;
    pub(crate) const PURPOSE_INSTITUTION_GOVERNANCE: &str = "INSTITUTION_GOVERNANCE";
    #[derive(Debug, Clone, Deserialize, Serialize)]
    #[serde(rename_all = "camelCase", deny_unknown_fields)]
    pub struct InstitutionRolePermissionInput {
        pub module_tag: String,
        pub action_code: u32,
        pub operation: String,
    }
    #[derive(Debug, Clone, Deserialize, Serialize)]
    #[serde(rename_all = "camelCase", deny_unknown_fields)]
    pub struct InstitutionAssignmentTargetInput {
        pub person_cid: String,
        #[serde(default)]
        pub term_start: u32,
        #[serde(default)]
        pub term_end: u32,
    }
    #[derive(Debug, Clone, Deserialize, Serialize)]
    #[serde(rename_all = "camelCase", deny_unknown_fields)]
    pub struct InstitutionAssignmentChangeInput {
        pub role_code: String,
        pub assignments: Vec<InstitutionAssignmentTargetInput>,
    }
    #[derive(Debug, Clone, Deserialize, Serialize)]
    #[serde(rename_all = "camelCase", deny_unknown_fields)]
    pub struct InstitutionRoleMutationInput {
        pub mutation: String,
        pub role_code: Option<String>,
        pub role_name: Option<String>,
        #[serde(default)]
        pub term_required: bool,
        pub seats: Option<u32>,
        /// Configure必须明确目标状态；其他动作不能夹带此字段。 / Configure must specify the target state; other actions cannot hold this field.
        pub active: Option<bool>,
        #[serde(default)]
        pub permissions: Vec<InstitutionRolePermissionInput>,
        #[serde(default)]
        pub assignments: Vec<InstitutionAssignmentTargetInput>,
    }
    #[derive(Debug, Clone, Deserialize, Serialize)]
    #[serde(rename_all = "camelCase", deny_unknown_fields)]
    pub(crate) struct PrepareInstitutionGovernanceInput {
        pub cid_number: String,
        #[serde(default)]
        pub proposer_role_code: String,
        pub assignment_changes: Vec<InstitutionAssignmentChangeInput>,
    }

    #[derive(Serialize)]
    #[serde(rename_all = "camelCase")]
    pub struct PrepareInstitutionChainOutput {
        pub request_id: String,
        pub cid_number: String,
        pub chain_action: u16,
        pub call_data_hex: String,
        pub sign_request: String,
        pub expires_at: i64,
    }
    pub fn code_bytes(code: &str) -> Result<[u8; 4], axum::response::Response> {
        genesis::cid::code::institution_code_from_str(code)
            .ok_or_else(|| api_error(StatusCode::BAD_REQUEST, 1001, "机构码无效"))
    }

    fn permission(
        p: &InstitutionRolePermissionInput,
    ) -> Result<entitybase::RolePermissionSpec, String> {
        if p.module_tag.is_empty() || p.module_tag.len() > 32 {
            return Err("业务模块标签无效".into());
        }
        let operation = match p.operation.as_str() {
            "PROPOSE" => entitybase::RolePermissionOperation::Propose,
            "VOTE" => entitybase::RolePermissionOperation::Vote,
            _ => return Err("业务操作无效".into()),
        };
        Ok(entitybase::RolePermissionSpec {
            business_action_id: entitybase::BusinessActionId {
                module_tag: p.module_tag.as_bytes().to_vec(),
                action_code: p.action_code,
            },
            operation,
        })
    }
    fn targets(
        snapshot: &roles::RegistrationSnapshot,
        role: &[u8],
        values: &[InstitutionAssignmentTargetInput],
    ) -> Result<Vec<entitybase::InstitutionAssignmentTarget>, String> {
        let mut seen = std::collections::BTreeSet::new();
        let mut result = Vec::new();
        for v in values {
            if !roles::person_allowed(v.person_cid.as_bytes(), snapshot.owner)
                || !seen.insert(v.person_cid.clone())
            {
                return Err("人员CID类别无效或同岗位人员重复".into());
            }
            if let Some(a) =
                snapshot.retained_assignment(role, v.person_cid.as_bytes(), v.term_start, v.term_end)
            {
                result.push(a);
                continue;
            }
            result.push(entitybase::InstitutionAssignmentTarget {
                person_cid: v.person_cid.as_bytes().to_vec(),
                term_start: v.term_start,
                term_end: v.term_end,
                assignment_source: entitybase::InstitutionAssignmentSource::InstitutionGovernance,
                assignment_source_ref: Vec::new(),
                assignment_status: entitybase::InstitutionAssignmentStatus::Active,
            });
        }
        Ok(result)
    }
    /// 任职载荷只接受人员CID；原任职的任期和来源在未变化时原样保留。 / The service payload only accepts personnel CID; the term of office and source of the original service shall be retained as it is without change.
    pub fn parse_role_action(
        snapshot: &roles::RegistrationSnapshot,
        mutations: &[InstitutionRoleMutationInput],
        changes: &[InstitutionAssignmentChangeInput],
    ) -> Result<
        (
            Vec<entitybase::InstitutionRoleMutation>,
            Vec<entitybase::InstitutionRoleAssignmentChange>,
        ),
        String,
    > {
        parse_governance_changes(snapshot, mutations, changes, false)
    }

    fn parse_governance_changes(
        snapshot: &roles::RegistrationSnapshot,
        mutations: &[InstitutionRoleMutationInput],
        changes: &[InstitutionAssignmentChangeInput],
        configuration: bool,
    ) -> Result<
        (
            Vec<entitybase::InstitutionRoleMutation>,
            Vec<entitybase::InstitutionRoleAssignmentChange>,
        ),
        String,
    > {
        let mut output = Vec::new();
        let mut used = std::collections::BTreeSet::new();
        for m in mutations {
            let code = m.role_code.as_deref().unwrap_or_default().as_bytes();
            match m.mutation.as_str() {
                onpsql::db::sql::institutions::PARSE_GOVERNANCE_CHANGES_CREATE => {
                    if m.active.is_some()
                        || !code.is_empty()
                        || m.role_name
                            .as_deref()
                            .is_none_or(|n| n.trim().is_empty() || n.len() > 128)
                        || m.permissions.is_empty()
                        || !matches!(m.seats,Some(n) if n>0 && n<=snapshot.max_seats)
                    {
                        return Err("新岗位须填写名称、正整数席位和权限，岗位码由链生成".into());
                    }
                    if m.assignments.len() > m.seats.unwrap_or(0) as usize {
                        return Err("任职人数超过岗位席位".into());
                    }
                    let mut keys = std::collections::BTreeSet::new();
                    let mut perms = Vec::new();
                    for p in &m.permissions {
                        let p = permission(p)?;
                        if !keys.insert(p.encode()) {
                            return Err("权限重复".into());
                        }
                        perms.push(p);
                    }
                    let rows = targets(snapshot, &[], &m.assignments)?;
                    validate_terms(m.term_required, &rows)?;
                    output.push(entitybase::InstitutionRoleMutation::Create {
                        role_name: m.role_name.as_ref().unwrap().trim().as_bytes().to_vec(),
                        term_required: m.term_required,
                        seats: m.seats.unwrap(),
                        permissions: perms,
                        assignments: rows,
                    });
                }
                "RENAME" | "DELETE" => {
                    if !used.insert(code.to_vec())
                        || m.active.is_some()
                        || !m.permissions.is_empty()
                        || !m.assignments.is_empty()
                        || m.seats.is_some()
                        || m.term_required
                    {
                        return Err("既有岗位操作夹带了其它变更".into());
                    }
                    let role = snapshot.roles.get(code).ok_or("岗位不存在")?;
                    if (role.role_status != entitybase::InstitutionRoleStatus::Active && !configuration)
                        || (configuration && !code.starts_with(b"R_"))
                        || entitybase::roles::is_legal_representative_role(code)
                        || entitybase::roles::fixed_role_range_by_identity(
                            snapshot.institution.institution_code,
                            &snapshot.cid_number,
                            code,
                        )
                        .is_some()
                    {
                        return Err("固定或无效岗位不能改写".into());
                    }
                    if m.mutation == "DELETE" {
                        if m.role_name.is_some() {
                            return Err("删除不能夹带名称".into());
                        }
                        output.push(entitybase::InstitutionRoleMutation::Delete {
                            role_code: code.to_vec(),
                        });
                    } else {
                        let name = m
                            .role_name
                            .as_deref()
                            .filter(|n| !n.trim().is_empty() && n.len() <= 128)
                            .ok_or("岗位名称无效")?;
                        output.push(entitybase::InstitutionRoleMutation::Rename {
                            role_code: code.to_vec(),
                            role_name: name.trim().as_bytes().to_vec(),
                        });
                    }
                }
                "CONFIGURE" => {
                    if (!configuration && !entitybase::business_action::is_ordinary_institution(
                            snapshot.institution.institution_code,
                            &snapshot.cid_number,
                        ))
                        || !code.starts_with(b"R_")
                        || !used.insert(code.to_vec())
                        || m.role_name.is_some()
                        || !m.permissions.is_empty()
                        || !m.assignments.is_empty()
                        || m.active.is_none()
                        || !matches!(m.seats, Some(n) if n > 0 && n <= snapshot.max_seats)
                    {
                        return Err("只能配置本机构动态岗位的席位、任期和状态".into());
                    }
                    snapshot.roles.get(code).ok_or("岗位不存在")?;
                    output.push(entitybase::InstitutionRoleMutation::Configure {
                        role_code: code.to_vec(),
                        term_required: m.term_required,
                        seats: m.seats.unwrap(),
                        role_status: if m.active == Some(true) {
                            entitybase::InstitutionRoleStatus::Active
                        } else {
                            entitybase::InstitutionRoleStatus::Inactive
                        },
                    });
                }
                _ => return Err("岗位操作无效".into()),
            }
        }
        let mut assignments = Vec::new();
        let mut keys = std::collections::BTreeSet::new();
        for c in changes {
            use entitybase::roles::{ROLE_CODE_CITY_REGISTRY_COMMISSIONER, ROLE_NAME_CITY_REGISTRY_COMMISSIONER};
            let payment_admin = c.role_code.as_bytes() == entitybase::roles::ROLE_CODE_ACCOUNT_ADMINISTRATOR;
            if payment_admin && (!configuration || !entitybase::roles::valid_assignment_count(entitybase::roles::ACCOUNT_ADMINISTRATOR.seats, c.assignments.len())) {
                return Err("账户管理员须由本机构共签任免，在任名单至少三人".into());
            }
            let commissioner = c.role_code.as_bytes() == ROLE_CODE_CITY_REGISTRY_COMMISSIONER;
            if commissioner && (!configuration || snapshot.institution.institution_code != *b"CREG") {
                return Err("市注册局专员任职须由本机构共签办理".into());
            }
            let mut role = match snapshot.roles.get(c.role_code.as_bytes()) {
                Some(role) => role.clone(),
                None if payment_admin => entitybase::InstitutionRole {
                    cid_number: snapshot.cid_number.clone(),
                    role_code: entitybase::roles::ROLE_CODE_ACCOUNT_ADMINISTRATOR.to_vec(),
                    role_name: entitybase::roles::ACCOUNT_ADMINISTRATOR.role_name.as_bytes().to_vec(),
                    term_required: false, role_status: entitybase::InstitutionRoleStatus::Active,
                    seats: snapshot.max_seats,
                },
                None if commissioner => entitybase::InstitutionRole {
                    cid_number: snapshot.cid_number.clone(),
                    role_code: ROLE_CODE_CITY_REGISTRY_COMMISSIONER.to_vec(),
                    role_name: ROLE_NAME_CITY_REGISTRY_COMMISSIONER.to_vec(),
                    term_required: true,
                    role_status: entitybase::InstitutionRoleStatus::Active,
                    seats: snapshot.max_seats,
                },
                None => return Err("任职岗位不存在".into()),
            };
            for mutation in &output {
                if let entitybase::InstitutionRoleMutation::Configure {
                    role_code,
                    term_required,
                    seats,
                    role_status,
                } = mutation
                {
                    if role_code == c.role_code.as_bytes() {
                        role.term_required = *term_required;
                        role.seats = *seats;
                        role.role_status = *role_status;
                    }
                }
            }
            if !keys.insert(c.role_code.clone()) || c.assignments.len() > role.seats as usize {
                return Err("任职岗位重复或超过席位".into());
            }
            let configuring = output.iter().any(|mutation| matches!(mutation, entitybase::InstitutionRoleMutation::Configure { role_code, .. } if role_code == c.role_code.as_bytes()));
            if (role.role_status != entitybase::InstitutionRoleStatus::Active
                && (!configuring || !c.assignments.is_empty()))
                || used.contains(c.role_code.as_bytes())
                    && mutations
                        .iter()
                        .any(|m| m.mutation == "DELETE" && m.role_code.as_deref() == Some(&c.role_code))
            {
                return Err("任职岗位无效或已删除".into());
            }
            if c.role_code.as_bytes() == entitybase::roles::ROLE_CODE_SYSTEM_ADMINISTRATOR {
                return Err("系统管理员任职需要专用入口".into());
            }
            let code = c.role_code.as_bytes();
            if code == entitybase::roles::ROLE_CODE_FEDERAL_REGISTRY_COMMISSIONER
                && snapshot.cid_number == genesis::cid::country::country_zf::FEDERAL_REGISTRY_CID.as_bytes()
            {
                return Err("联邦注册局专员任职方式尚未确定".into());
            }
            let fixed = entitybase::roles::fixed_role_assignment_bounds_by_identity(
                snapshot.institution.institution_code,
                &snapshot.cid_number,
                code,
            );
            let bounds = entitybase::roles::member_composition_by_identity(
                snapshot.institution.institution_code,
                &snapshot.cid_number,
            )
            .filter(|spec| spec.role_code == code)
            .map(|spec| (spec.min_members, spec.max_members))
            .or(fixed);
            if bounds.is_some_and(|(min, max)| {
                c.assignments.len() < min as usize || c.assignments.len() > max as usize
            }) {
                return Err("任职人数不符合规则固定岗位席位".into());
            }
            let rows = targets(snapshot, code, &c.assignments)?;
            validate_terms(role.term_required, &rows)?;
            assignments.push(entitybase::InstitutionRoleAssignmentChange {
                role_code: c.role_code.as_bytes().to_vec(),
                assignments: rows,
            });
        }
        // 未显式更换的任职也须满足目标属性；不能靠缩席或停用隐式丢弃人员。 / Positions that have not been explicitly replaced must also meet the target attributes; implicitly discarded personnel cannot be reduced or disabled.
        for mutation in &output {
            if let entitybase::InstitutionRoleMutation::Configure {
                role_code,
                term_required,
                seats,
                role_status,
            } = mutation
            {
                if assignments
                    .iter()
                    .any(|change| &change.role_code == role_code)
                {
                    continue;
                }
                let existing = snapshot
                    .assignments
                    .iter()
                    .find(|(code, _)| code == role_code)
                    .map(|(_, rows)| rows.as_slice())
                    .unwrap_or_default();
                if existing.len() > *seats as usize
                    || (*role_status == entitybase::InstitutionRoleStatus::Inactive
                        && !existing.is_empty())
                {
                    return Err("目标岗位属性要求同案调整任职".into());
                }
                let targets = existing
                    .iter()
                    .map(|a| entitybase::InstitutionAssignmentTarget {
                        person_cid: a.person_cid.clone(),
                        term_start: a.term_start,
                        term_end: a.term_end,
                        assignment_source: a.assignment_source,
                        assignment_source_ref: a.assignment_source_ref.clone(),
                        assignment_status: a.assignment_status,
                    })
                    .collect::<Vec<_>>();
                validate_terms(*term_required, &targets)?;
            }
        }
        Ok((output, assignments))
    }
    fn validate_terms(
        required: bool,
        rows: &[entitybase::InstitutionAssignmentTarget],
    ) -> Result<(), String> {
        if rows.iter().any(|a| {
            if required {
                a.term_start == 0 || a.term_end < a.term_start
            } else {
                a.term_start != 0 || a.term_end != 0
            }
        }) {
            return Err("任期与岗位规则不一致".into());
        }
        Ok(())
    }
    pub async fn validate_action_people(
        snapshot: &roles::RegistrationSnapshot,
        mutations: &[entitybase::InstitutionRoleMutation],
        changes: &[entitybase::InstitutionRoleAssignmentChange],
    ) -> Result<(), String> {
        let view =
            crate::chain_runtime::FinalizedChainView::connect_at(Some(snapshot.block_hash)).await?;
        let mut persons = std::collections::BTreeSet::new();
        for m in mutations {
            if let entitybase::InstitutionRoleMutation::Create { assignments, .. } = m {
                for a in assignments {
                    persons.insert(a.person_cid.clone());
                }
            }
        }
        for c in changes {
            for a in &c.assignments {
                persons.insert(a.person_cid.clone());
            }
        }
        for p in persons {
            let p = std::str::from_utf8(&p).map_err(|_| "人员CID无效")?;
            if crate::chain_identity::read_active_cid_account_id_at(&view.storage(), p)
                .await?
                .is_none()
            {
                return Err("任职人员没有有效当前绑定".into());
            }
        }
        Ok(())
    }
    pub struct InstitutionChainSignRequest<'a> {
        /// 发起管理员的钱包账户 account_id。 / Initiate the administrator's wallet account account_id.
        pub account_id: &'a str,
        /// 目标机构 CID。 / Target institution CID.
        pub cid_number: &'a str,
        /// 会话用途常量,落库后决定 submit 阶段的投影分支。 / The projection branch of the submit stage is decided after the session use constant.
        pub purpose: &'static str,
        /// 待冷签的 extrinsic call_data。 / Extrinsic call_data to be cold-signed.
        pub call_data: Vec<u8>,
        /// QR 链交易动作码 `(pallet_index << 8) | call_index`。 / QR chain transaction action code `(pallet_index << 8) | call_index`.
        pub chain_action: u16,
        /// 落库的业务上下文,供 submit 阶段还原操作语义。 / The business context of the library is for the submission stage to restore the operation semantics.
        pub context: serde_json::Value,
    }

    pub async fn build_chain_sign_output(
        state: &AppState,
        request: InstitutionChainSignRequest<'_>,
        passkey: &crate::authentication::passkey::PasskeyProof,
    ) -> Result<PrepareInstitutionChainOutput, axum::response::Response> {
        let InstitutionChainSignRequest {
            account_id,
            cid_number,
            purpose,
            call_data,
            chain_action,
            context,
        } = request;
        let prepared = chain_submit::prepare_signing(&call_data, account_id)
            .await
            .map_err(|err| {
                tracing::error!(error = %err, "prepare institution governance signing failed");
                api_error(
                    StatusCode::BAD_GATEWAY,
                    1004,
                    "链签名载荷准备失败(链不可用)",
                )
            })?;
        let issued_at = Utc::now();
        let expires_at = issued_at + Duration::seconds(SESSION_TTL_SECS);
        let request_id = format!("institution-governance-{}", Uuid::new_v4());
        let sign_request = crate::qr::build_sign_request_bytes(
            request_id.as_str(),
            issued_at.timestamp(),
            expires_at.timestamp(),
            account_id,
            &prepared.payload,
            chain_action,
        )?;
        let actor_cid_number = context
            .get("actor_cid_number")
            .and_then(|value| value.as_str())
            .unwrap_or(cid_number)
            .to_string();
        let session = ChainSignSession {
            request_id: request_id.clone(),
            purpose: purpose.to_string(),
            account_id: account_id.to_string(),
            call_data: call_data.clone(),
            nonce: prepared.nonce,
            signing_hash: prepared.signing_hash_hex,
            context,
            expires_at,
            consumed_at: None,
        };
        state
            .db
            .insert_chain_sign_session(&session, passkey, &actor_cid_number)
            .map_err(|err| {
                tracing::error!(error = %err, "insert institution governance session failed");
                api_error(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    1004,
                    "机构治理冷签会话落库失败",
                )
            })?;
        Ok(PrepareInstitutionChainOutput {
            request_id,
            cid_number: cid_number.to_string(),
            chain_action,
            call_data_hex: format!("0x{}", hex::encode(call_data)),
            sign_request,
            expires_at: expires_at.timestamp(),
        })
    }

    fn governance_role<'a>(
        ctx: &crate::authentication::login::AdminAuthContext,
        choices: &'a [super::roles::GovernanceRoleChoice],
        requested: &str,
    ) -> Result<&'a str, axum::response::Response> {
        let requested = requested.trim();
        choices.iter().filter(|choice| {
            (requested.is_empty() || requested == choice.role_code)
                && ctx.roles.iter().any(|role| role.code == choice.role_code)
        }).map(|choice| choice.role_code.as_str()).min()
            .ok_or_else(|| api_error(StatusCode::FORBIDDEN, 1003, "岗位没有治理发起权限"))
    }

    pub(crate) async fn prepare_institution_governance(
        State(state): State<AppState>,
        headers: HeaderMap,
        Json(input): Json<PrepareInstitutionGovernanceInput>,
    ) -> axum::response::Response {
        let result=async {
            let ctx=require_admin_any(&state,&headers)?;
            if input.cid_number!=ctx.institution_cid_number {return Err(api_error(StatusCode::FORBIDDEN,1003,"只能使用当前所选机构和岗位"));}
            let snapshot=roles::fetch_registration_snapshot(&input.cid_number).await.map_err(read_error)?;
            let identity=crate::chain_runtime::identity_from_binding_parts(&ctx.institution_code,Some(&ctx.institution_cid_number)).map_err(read_error)?;
            let view=crate::chain_runtime::FinalizedChainView::connect_at(Some(snapshot.block_hash)).await.map_err(read_error)?;
            let active=roles::fetch_active_assignments_at(&identity,&view,Some(&ctx.account_id)).await.map_err(read_error)?;
            let state_view=snapshot.governance_state(&active).map_err(read_error)?;
            let role = governance_role(&ctx, &state_view.proposer_roles, &input.proposer_role_code)?;
            let (role_mutations, assignment_changes) =
                parse_role_action(&snapshot, &[], &input.assignment_changes).map_err(input_error)?;
            let action = entitybase::InstitutionGovernanceAction {
                role_mutations,
                assignment_changes,
                legal_representative_change: None,
            };
            if !action.is_independent_appointment(
                snapshot.institution.institution_code,
                &snapshot.cid_number,
                snapshot.owner == crate::chain_runtime::EntityPallet::Private,
            ) {
                return Err(input_error("该入口只办理有独立制度的岗位任职".into()));
            }
            validate_action_people(&snapshot, &[], &action.assignment_changes).await.map_err(input_error)?;
            let chain=encode_propose_institution_governance(&ProposeInstitutionGovernanceArgs{is_private:snapshot.owner==crate::chain_runtime::EntityPallet::Private,cid_number:input.cid_number.as_bytes().to_vec(),governance_action:action.encode(),institution_code:snapshot.institution.institution_code,actor_cid_number:ctx.institution_cid_number.as_bytes().to_vec(),proposer_role_code:role.as_bytes().to_vec()});
            let passkey=crate::authentication::passkey::require_passkey_assertion(&state,&headers,&ctx.account_id)?;
            build_chain_sign_output(&state,InstitutionChainSignRequest{account_id:&ctx.account_id,cid_number:&input.cid_number,purpose:PURPOSE_INSTITUTION_GOVERNANCE,call_data:chain.call_data,chain_action:chain.action,context:serde_json::json!({"cid_number":input.cid_number,"actor_cid_number":ctx.institution_cid_number,"actor_role_code":role,"op":"governance"})},&passkey).await
        }.await;
        match result {
            Ok(data) => Json(ApiResponse {
                code: 0,
                message: "ok".into(),
                data,
            })
            .into_response(),
            Err(error) => error,
        }
    }

    pub(crate) const PURPOSE_INSTITUTION_CONFIGURATION: &str = "institution_configuration";
    pub(crate) const PURPOSE_PRESIDENTIAL_CONFIGURATION: &str = "presidential_configuration";

    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase", deny_unknown_fields)]
    pub(crate) struct ConfigurationInput {
        cid_number: String,
        expected_state_hash: String,
        expires_at: u64,
        #[serde(default)]
        role_mutations: Vec<InstitutionRoleMutationInput>,
        #[serde(default)]
        assignment_changes: Vec<InstitutionAssignmentChangeInput>,
        policy: Option<ConfigurationPolicy>,
        signing: ConfigurationSigning,
    }

    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase", deny_unknown_fields)]
    struct ConfigurationPolicy {
        #[serde(default)]
        permission_changes: Vec<ConfigurationPermissions>,
        threshold: Option<u32>,
    }

    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase", deny_unknown_fields)]
    struct ConfigurationPermissions {
        role_code: String,
        permissions: Vec<InstitutionRolePermissionInput>,
    }

    #[derive(Deserialize)]
    #[serde(tag = "phase", rename_all = "camelCase", rename_all_fields = "camelCase", deny_unknown_fields)]
    pub enum ConfigurationSigning {
        Approval { role_code: String, person_cid: String, account_id: Option<String> },
        Verify { role_code: String, person_cid: String, account_id: String, signature: String },
        Transaction { role_code: String, approvals: Vec<ConfigurationProof> },
    }

    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase", deny_unknown_fields)]
    pub struct ConfigurationProof {
        pub role_code: String,
        pub account_id: String,
        pub signature: String,
    }

    use entitybase::institution_governance::{
        ConfigurationRequest, ConfigurationSigner, ConfigurationState, InstitutionConfiguration,
        RoleApproval, configuration_message,
        appointment_message, AppointmentRequest, CommissionerAppointment, GovernmentOfficeAction, GovernmentOfficeChange, InstitutionAppointment, RegistryAppointmentAuthority,
    };

    use manage::approval::{appointment_quorum, configuration_approved, configuration_threshold, governance_quorum};

    pub fn initial_institution_roles(
        system: Vec<String>,
        accounts: Vec<String>,
        roles: Vec<InstitutionRoleMutationInput>,
    ) -> Result<entitybase::registration::InitialInstitutionRoles, String> {
        use entitybase::{InstitutionAssignmentSource, InstitutionAssignmentStatus, InstitutionRoleMutation};
        let system = system.iter()
            .map(|cid| crate::cid::canonical_person_search_cid(cid).ok_or("首任系统管理员人员 CID 无效"))
            .collect::<Result<Vec<_>, _>>()?;
        if system.len() < entitybase::roles::MIN_CONFIGURATION_ADMINISTRATORS
            || system.iter().collect::<std::collections::BTreeSet<_>>().len() != system.len()
        {
            return Err("首任系统管理员须至少两名不同人员".into());
        }
        if accounts.len() < entitybase::roles::ACCOUNT_ADMINISTRATOR.seats.min as usize
            || accounts.iter().collect::<std::collections::BTreeSet<_>>().len() != accounts.len() {
            return Err("首任账户管理员须至少三名不同人员".into());
        }
        let roles = roles.into_iter().map(|role| {
            if role.mutation != onpsql::db::sql::institutions::PARSE_GOVERNANCE_CHANGES_CREATE || role.role_code.is_some() || role.active.is_some() {
                return Err("首次登记仅接受新建自定义岗位".into());
            }
            let role_name = role.role_name.filter(|name| !name.trim().is_empty()).ok_or("岗位名称无效")?;
            let seats = role.seats.filter(|seats| *seats > 0).ok_or("岗位席位无效")?;
            let permissions = role.permissions.iter().map(permission).collect::<Result<Vec<_>, _>>()?;
            let assignments = role.assignments.into_iter().map(|entry| entitybase::InstitutionAssignmentTarget {
                person_cid: entry.person_cid.into_bytes(), term_start: entry.term_start, term_end: entry.term_end,
                assignment_source: InstitutionAssignmentSource::Registry, assignment_source_ref: Vec::new(),
                assignment_status: InstitutionAssignmentStatus::Active,
            }).collect();
            Ok(InstitutionRoleMutation::Create {
                role_name: role_name.trim().as_bytes().to_vec(), term_required: role.term_required, seats, permissions, assignments,
            })
        }).collect::<Result<_, String>>()?;
        Ok(entitybase::registration::InitialInstitutionRoles {
            system_administrators: system.into_iter().map(String::into_bytes).collect(),
            account_administrators: accounts.into_iter().map(String::into_bytes).collect(),
            roles,
        })
    }

    fn configuration_request(
        snapshot: &roles::RegistrationSnapshot,
        input: &ConfigurationInput,
        expected: [u8; 32],
    ) -> Result<ConfigurationRequest, String> {
        let (role_mutations, assignment_changes) =
            parse_governance_changes(snapshot, &input.role_mutations, &input.assignment_changes, true)?;
        let policy = input.policy.as_ref().map(|policy| {
            let permission_changes = policy.permission_changes.iter().map(|change| {
                Ok(entitybase::RolePermissionChange {
                    role_code: change.role_code.as_bytes().to_vec(),
                    permissions: change.permissions.iter().map(permission).collect::<Result<Vec<_>, String>>()?,
                })
            }).collect::<Result<Vec<_>, String>>()?;
            Ok::<_, String>(entitybase::InstitutionPolicyAction { permission_changes, threshold: policy.threshold })
        }).transpose()?;
        if role_mutations.is_empty() && assignment_changes.is_empty() && policy.is_none() {
            return Err("配置内容不能为空".into());
        }
        let request = ConfigurationRequest {
            change: InstitutionConfiguration { role_mutations, assignment_changes, policy },
            expected,
            expires_at: input.expires_at,
        };
        Ok(request)
    }

    fn decode_configuration_hash(hash: &str) -> Result<[u8; 32], String> {
        hex::decode(hash.strip_prefix("0x").ok_or("配置摘要无效")?)
            .map_err(|_| "配置摘要无效")?.try_into().map_err(|_| "配置摘要无效".into())
    }

    fn check_configuration_request(
        state: &ConfigurationState,
        request: &ConfigurationRequest,
        now: u64,
        presidential: bool,
    ) -> Result<(), axum::response::Response> {
        if state.hash != request.expected || request.expires_at <= now {
            return Err(api_error(StatusCode::CONFLICT, 1001, "配置或任职已变化，或签署已过期，请重新审阅"));
        }
        if presidential {
            use entitybase::InstitutionRoleMutation;
            let change = &request.change;
            if !change.assignment_changes.is_empty()
                || change.policy.as_ref().is_some_and(|policy| policy.threshold.is_some())
                || change.role_mutations.iter().any(|mutation|
                    matches!(mutation, InstitutionRoleMutation::Create { assignments, .. } if !assignments.is_empty()))
            {
                return Err(input_error("总统府对外配置仅办理自建岗位及其权限".into()));
            }
        } else if configuration_threshold(&state.signers).is_none() {
            return Err(api_error(StatusCode::CONFLICT, 1001, &format!("机构配置须有至少{}名在任系统管理员", entitybase::roles::MIN_CONFIGURATION_ADMINISTRATORS)));
        }
        Ok(())
    }

    async fn presidential_configuration_review_at(
        view: &crate::chain_runtime::FinalizedChainView,
        ctx: &AdminAuthContext,
        cid: &[u8],
        role: &[u8],
    ) -> Result<Option<ConfigurationState>, axum::response::Response> {
        use codec::DecodeAll;
        if cid == ctx.institution_cid_number.as_bytes()
            || ctx.institution_cid_number.as_bytes() != entitybase::institution::presidential_office_cid()
            || !ctx.roles.iter().any(|known| known.code.as_bytes() == role)
            || view.client.metadata().runtime_api_trait_by_name("InstitutionApi")
                .and_then(|api| api.method_by_name("presidential_configuration_review")).is_none()
        {
            return Ok(None);
        }
        let who = crate::authentication::login::parse_account_id_bytes(&ctx.account_id)
            .ok_or_else(|| input_error("提交账户无效".into()))?;
        let payload = (cid, ctx.institution_cid_number.as_bytes(), role, who).encode();
        let raw = view.rpc.state_call(
            "InstitutionApi_presidential_configuration_review", Some(&payload), Some(view.block_hash),
        ).await.map_err(|error| read_error(error.to_string()))?;
        Option::<ConfigurationState>::decode_all(&mut raw.as_slice())
            .map_err(|_| input_error("总统府配置审阅结果无效".into()))
    }

    fn configuration_digest(
        presidential: bool,
        genesis: &[u8; 32],
        cid: &[u8],
        request: &ConfigurationRequest,
        signer: &ConfigurationSigner,
    ) -> [u8; 32] {
        if presidential {
            let payload = (genesis, cid, request, signer).encode();
            sp_crypto_hashing::blake2_256(&[genesis::sign::PRESIDENTIAL_CONFIGURATION_DOMAIN.as_slice(), &payload].concat())
        } else {
            configuration_message(genesis, cid, request, signer)
        }
    }

    async fn check_configuration_approvals(
        view: &crate::chain_runtime::FinalizedChainView,
        cid: &[u8],
        request: &ConfigurationRequest,
        submitter: &[u8; 32],
        role: &[u8],
        approvals: &[RoleApproval<[u8; 32]>],
        ctx: &AdminAuthContext,
        presidential: bool,
    ) -> Result<(), axum::response::Response> {
        let state = if presidential {
            presidential_configuration_review_at(view, ctx, cid, role).await?
                .ok_or_else(|| api_error(StatusCode::FORBIDDEN, 1003, "当前岗位无权配置该机构"))?
        } else {
            if cid != ctx.institution_cid_number.as_bytes() {
                return Err(api_error(StatusCode::FORBIDDEN, 1003, "只能配置当前机构"));
            }
            let text = std::str::from_utf8(cid).map_err(|_| input_error("机构 CID 无效".into()))?;
            roles::configuration_state_at(text, view).await.map_err(read_error)?
                .ok_or_else(|| input_error("当前 Runtime 尚未提供配置审批".into()))?
        };
        check_configuration_request(&state, request, Utc::now().timestamp() as u64, presidential)?;
        if approvals.len() > state.signers.len() {
            return Err(input_error("签署人数超出有效任职".into()));
        }
        let mut bindings = std::collections::BTreeMap::new();
        for approval in approvals {
            if !bindings.contains_key(&approval.signer) {
                if let Some(cid) = crate::chain_identity::read_active_cid_number_by_account_id_at(
                    &view.storage(), approval.signer,
                ).await.map_err(read_error)? {
                    bindings.insert(approval.signer, cid);
                }
            }
        }
        let verify = |wallet: &[u8; 32], message: &[u8; 32], signature: &[u8]| {
            crate::authentication::login::verify_admin_signature_bytes(
                &format!("0x{}", hex::encode(wallet)), message, &hex::encode(signature),
            )
        };
        let genesis = view.client.genesis_hash().0;
        let approved = if presidential {
            manage::approval::approval_signers(
                &state.signers, approvals, submitter, role, |wallet| bindings.get(wallet).cloned(),
                |wallet, signer, signature| verify(wallet, &configuration_digest(true, &genesis, cid, request, signer), signature),
            ).is_some_and(|signed| state.signers.len() == 2 && signed.len() == 2)
        } else {
            configuration_approved(
                &genesis, cid, request, &state.signers, approvals, submitter, role,
                |wallet| bindings.get(wallet).cloned(), verify,
            )
        };
        if !approved {
            return Err(api_error(StatusCode::FORBIDDEN, 1003, "签署失效、重复或未达到联署条件"));
        }
        Ok(())
    }

    pub(crate) async fn recheck_configuration(
        ctx: &crate::authentication::login::AdminAuthContext,
        call: &[u8],
    ) -> Result<(), axum::response::Response> {
        recheck_configuration_kind(ctx, call, false).await
    }

    pub(crate) async fn recheck_presidential_configuration(
        ctx: &AdminAuthContext,
        call: &[u8],
    ) -> Result<(), axum::response::Response> {
        recheck_configuration_kind(ctx, call, true).await
    }

    async fn recheck_configuration_kind(
        ctx: &AdminAuthContext,
        call: &[u8],
        presidential: bool,
    ) -> Result<(), axum::response::Response> {
        let (cid, role, request, approvals) = if presidential {
            decode_presidential_configuration_call(call)
        } else {
            decode_configuration_call(call)
        }.map_err(|e| input_error(e.into()))?;
        let account = crate::authentication::login::parse_account_id_bytes(&ctx.account_id)
            .ok_or_else(|| input_error("提交账户无效".into()))?;
        let view = crate::chain_runtime::FinalizedChainView::connect().await.map_err(read_error)?;
        check_configuration_approvals(&view, &cid, &request, &account, &role, &approvals, ctx, presidential).await
    }

    type ConfigurationCall = (Vec<u8>, Vec<u8>, ConfigurationRequest, Vec<RoleApproval<[u8; 32]>>);

    pub(crate) fn decode_configuration_call(call: &[u8]) -> Result<ConfigurationCall, &'static str> {
        use codec::DecodeAll;
        if !matches!(call.get(..2), Some([30 | 31, 3])) {
            return Err("机构配置调用无效");
        }
        ConfigurationCall::decode_all(&mut &call[2..]).map_err(|_| "机构配置调用损坏")
    }

    pub(crate) fn decode_presidential_configuration_call(call: &[u8]) -> Result<ConfigurationCall, &'static str> {
        use codec::DecodeAll;
        if !call.starts_with(&[30, 7]) {
            return Err("总统府配置调用无效");
        }
        ConfigurationCall::decode_all(&mut &call[2..]).map_err(|_| "总统府配置调用损坏")
    }

    pub(crate) async fn prepare_institution_configuration(
        State(state): State<AppState>,
        headers: HeaderMap,
        Json(input): Json<ConfigurationInput>,
    ) -> axum::response::Response {
        prepare_configuration(state, headers, input, false).await
    }

    pub(crate) async fn prepare_presidential_configuration(
        State(state): State<AppState>,
        headers: HeaderMap,
        Json(input): Json<ConfigurationInput>,
    ) -> axum::response::Response {
        prepare_configuration(state, headers, input, true).await
    }

    async fn prepare_configuration(
        state: AppState, headers: HeaderMap, input: ConfigurationInput, presidential: bool,
    ) -> axum::response::Response {
        let result = async {
            let ctx = require_admin_any(&state, &headers)?;
            if !presidential && input.cid_number != ctx.institution_cid_number {
                return Err(api_error(StatusCode::FORBIDDEN, 1003, "只能配置当前机构"));
            }
            let view = crate::chain_runtime::FinalizedChainView::connect().await.map_err(read_error)?;
            let state_at = if presidential {
                let role = ctx.roles.iter().find(|role| matches!(role.code.as_str(), "LR" | "PRESIDENT"))
                    .ok_or_else(|| api_error(StatusCode::FORBIDDEN, 1003, "当前会话没有总统府双签岗位"))?;
                presidential_configuration_review_at(&view, &ctx, input.cid_number.as_bytes(), role.code.as_bytes()).await?
                    .ok_or_else(|| api_error(StatusCode::FORBIDDEN, 1003, "当前岗位无权配置该机构"))?
            } else {
                roles::configuration_state_at(&input.cid_number, &view).await.map_err(read_error)?
                    .ok_or_else(|| input_error("当前 Runtime 尚未提供配置审批".into()))?
            };
            let snapshot = roles::registration_snapshot_at(&input.cid_number, &view).await.map_err(read_error)?;
            if !state_at.signers.iter().any(|signer| signer.person == ctx.person_cid.as_bytes()) {
                return Err(api_error(StatusCode::FORBIDDEN, 1003, "当前人员没有本机构配置签署岗位"));
            }
            let expected = decode_configuration_hash(&input.expected_state_hash).map_err(input_error)?;
            let request = configuration_request(&snapshot, &input, expected).map_err(input_error)?;
            let now = Utc::now().timestamp() as u64;
            check_configuration_request(&state_at, &request, now, presidential)?;
            if request.expires_at > now + 15 * 60 {
                return Err(input_error("配置签署期限不能超过 15 分钟".into()));
            }
            if let ConfigurationSigning::Verify { role_code, person_cid, account_id, signature } = &input.signing {
                let signer = ConfigurationSigner { role: role_code.as_bytes().to_vec(), person: person_cid.as_bytes().to_vec() };
                let wallet = crate::authentication::login::parse_account_id_bytes(account_id)
                    .ok_or_else(|| input_error("签署钱包无效".into()))?;
                let verified_person = crate::chain_identity::read_active_cid_number_by_account_id_at(
                    &view.storage(), wallet,
                ).await.map_err(read_error)?;
                let message = configuration_digest(presidential, &view.client.genesis_hash().0, input.cid_number.as_bytes(), &request, &signer);
                if !state_at.signers.contains(&signer) || verified_person.as_deref() != Some(person_cid.as_bytes())
                    || signature.len() > 2 + 8192 * 2
                    || !crate::authentication::login::verify_admin_signature_bytes(account_id, &message, signature) {
                    return Err(api_error(StatusCode::FORBIDDEN, 1003, "签名、任职或钱包绑定无效"));
                }
                return Ok(serde_json::json!({ "verified": true }));
            }
            if let ConfigurationSigning::Approval { role_code, person_cid, account_id } = &input.signing {
                let signer = ConfigurationSigner { role: role_code.as_bytes().to_vec(), person: person_cid.as_bytes().to_vec() };
                if !state_at.signers.contains(&signer) {
                    return Err(api_error(StatusCode::FORBIDDEN, 1003, "签署岗位已失效"));
                }
                let storage = view.storage();
                let account_id = match account_id {
                    Some(account) => {
                        let wallet = crate::authentication::login::parse_account_id_bytes(account)
                            .ok_or_else(|| input_error("签署钱包无效".into()))?;
                        if crate::chain_identity::read_active_cid_number_by_account_id_at(&storage, wallet)
                            .await.map_err(read_error)?.as_deref() != Some(person_cid.as_bytes()) {
                            return Err(api_error(StatusCode::FORBIDDEN, 1003, "钱包已不属于该人员"));
                        }
                        format!("0x{}", hex::encode(wallet))
                    }
                    None => {
                        let wallet = crate::chain_identity::read_active_cid_account_id_at(&storage, person_cid)
                            .await.map_err(read_error)?.ok_or_else(|| input_error("该人员没有当前签署钱包".into()))?;
                        format!("0x{}", hex::encode(wallet))
                    }

                };
                let genesis = view.client.genesis_hash().0;
                let payload = (&genesis, input.cid_number.as_bytes(), &request, &signer).encode();
                let request_id = format!("institution-approval-{}", Uuid::new_v4());
                let expires_at = request.expires_at.min(now + SESSION_TTL_SECS as u64) as i64;
                let action = if presidential {
                    genesis::sign::QR_ACTION_PRESIDENTIAL_CONFIGURATION_APPROVAL
                } else {
                    genesis::sign::QR_ACTION_INSTITUTION_CONFIGURATION_APPROVAL
                };
                let sign_request = crate::qr::build_sign_request_bytes(
                    &request_id, now as i64, expires_at, &account_id, &payload, action,
                )?;
                return Ok(serde_json::json!({
                    "requestId": request_id, "cidNumber": input.cid_number,
                    "chainAction": action, "signRequest": sign_request, "expiresAt": expires_at,
                }));
            }
            let ConfigurationSigning::Transaction { role_code, approvals } = input.signing else { unreachable!() };
            let sender = crate::authentication::login::parse_account_id_bytes(&ctx.account_id)
                .ok_or_else(|| input_error("提交账户无效".into()))?;
            if approvals.len() > state_at.signers.len() {
                return Err(input_error("批准数量超出当前有效任职".into()));
            }
            let approvals = approvals.into_iter().map(|proof| {
                let account = crate::authentication::login::parse_account_id_bytes(&proof.account_id)
                    .ok_or("签署账户无效")?;
                let signature = hex::decode(proof.signature.strip_prefix("0x").ok_or("签名格式无效")?)
                    .map_err(|_| "签名格式无效")?;
                Ok::<_, &str>(RoleApproval { role: proof.role_code.into_bytes(), signer: account, signature })
            }).collect::<Result<Vec<_>, _>>().map_err(|e| input_error(e.into()))?;
            check_configuration_approvals(&view, input.cid_number.as_bytes(), &request, &sender, role_code.as_bytes(), &approvals, &ctx, presidential).await?;
            let (pallet, call_index, purpose) = if presidential {
                (30, 7, PURPOSE_PRESIDENTIAL_CONFIGURATION)
            } else {
                let pallet = if snapshot.owner == crate::chain_runtime::EntityPallet::Private { 31 } else { 30 };
                (pallet, 3, PURPOSE_INSTITUTION_CONFIGURATION)
            };
            let mut call_data = vec![pallet, call_index];
            call_data.extend((input.cid_number.as_bytes(), role_code.as_bytes(), request, approvals).encode());
            let passkey = crate::authentication::passkey::require_passkey_assertion(&state, &headers, &ctx.account_id)?;
            let output = build_chain_sign_output(&state, InstitutionChainSignRequest {
                account_id: &ctx.account_id, cid_number: &input.cid_number,
                purpose, call_data,
                chain_action: super::chain_action_code(pallet, call_index),
                context: serde_json::json!({"cid_number": input.cid_number, "actor_cid_number": ctx.institution_cid_number, "actor_role_code": role_code}),
            }, &passkey).await?;
            serde_json::to_value(output).map_err(|error| read_error(error.to_string()))
        }.await;
        match result {
            Ok(data) => Json(ApiResponse { code: 0, message: "ok".into(), data }).into_response(),
            Err(error) => error,
        }
    }

    use entitybase::appointments::{system_appointment_message, SystemAppointment, SystemAppointmentRequest};
    use entitybase::configuration::GovernanceMode;

    pub(crate) const PURPOSE_INSTITUTION_APPOINTMENT: &str = "institution_appointment";

    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase", deny_unknown_fields)]
    pub struct AppointmentInput {
        pub cid_number: String,
        pub actor_role_code: String,
        pub change: AppointmentChange,
        pub mode: Option<u8>,
        pub expected_state_hash: Option<String>,
        pub expires_at: Option<u64>,
        pub signing: Option<ConfigurationSigning>,
    }

    #[derive(Deserialize)]
    #[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase", deny_unknown_fields)]
    pub enum AppointmentChange {
        Representative { person_cid: Option<String>, family_name: Option<String>, given_name: Option<String> },
        Administrator { previous: Option<String>, person: Option<String> },
        AccountAdministrators { people: Vec<String> },
        RegistryCommissioners { members: Vec<AppointmentMember> },
        GovernmentOffice { role_code: String, previous: Option<String>, member: Option<AppointmentMember>, action: GovernmentAction },
        GovernmentResidence { person: String, province: Option<String>, completed_years: u8 },
    }

    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    pub enum GovernmentAction { Nominate, Apply }

    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase", deny_unknown_fields)]
    pub struct AppointmentMember { person_cid: String, term_start: u32, term_end: u32 }

    impl AppointmentChange {
        fn into_chain(self) -> Result<InstitutionAppointment, axum::response::Response> {
            use entitybase::InstitutionLegalRepresentativeChange;
            Ok(match self {
                Self::Representative { person_cid, family_name, given_name } => InstitutionAppointment::Representative(
                    match person_cid {
                        Some(person_cid) => InstitutionLegalRepresentativeChange::Set {
                            person_cid: person_cid.into_bytes(),
                            family_name: family_name.ok_or_else(|| input_error("须提供法定代表人的姓".into()))?.into_bytes(),
                            given_name: given_name.ok_or_else(|| input_error("须提供法定代表人的名".into()))?.into_bytes(),
                        },
                        None if family_name.is_none() && given_name.is_none() => InstitutionLegalRepresentativeChange::Clear,
                        None => return Err(input_error("解除任职不能携带姓名".into())),
                    }
                ),
                Self::Administrator { previous, person } => InstitutionAppointment::Administrator {
                    previous: previous.map(String::into_bytes), person: person.map(String::into_bytes),
                },
                Self::AccountAdministrators { people } => InstitutionAppointment::AccountAdministrators(
                    people.into_iter().map(|person| entitybase::InstitutionAssignmentTarget {
                        person_cid: person.into_bytes(), term_start: 0, term_end: 0,
                        assignment_source: entitybase::InstitutionAssignmentSource::Registry,
                        assignment_source_ref: Vec::new(),
                        assignment_status: entitybase::InstitutionAssignmentStatus::Active,
                    }).collect()
                ),
                Self::RegistryCommissioners { .. } => return Err(input_error("专员须经本局系统管理任免".into())),
                Self::GovernmentOffice { role_code, previous, member, action } => InstitutionAppointment::GovernmentOffice {
                    change: GovernmentOfficeChange {
                        role: role_code.into_bytes(),
                        previous: previous.map(String::into_bytes),
                        member: member.map(|row| CommissionerAppointment {
                            person: row.person_cid.into_bytes(), term_start: row.term_start, term_end: row.term_end,
                        }),
                    },
                    action: match action {
                        GovernmentAction::Nominate => GovernmentOfficeAction::Nominate,
                        GovernmentAction::Apply => GovernmentOfficeAction::Apply,
                    },
                },
                Self::GovernmentResidence { person, province, completed_years } => InstitutionAppointment::GovernmentResidence {
                    person: person.into_bytes(),
                    province: province.map(|code| code.as_bytes().try_into()
                        .map_err(|_| input_error("居住省份代码无效".into()))).transpose()?,
                    completed_years,
                },
            })
        }
    }

    fn system_mode(index: u8) -> Result<GovernanceMode, axum::response::Response> {
        match index {
            0 => Ok(GovernanceMode::LrAdministrators),
            1 => Ok(GovernanceMode::AllAdministrators),
            _ => Err(input_error("系统管理签署方式无效".into())),
        }
    }

    async fn system_review(
        view: &crate::chain_runtime::FinalizedChainView, ctx: &crate::authentication::login::AdminAuthContext,
        cid: &[u8], role: &[u8], mode: GovernanceMode,
    ) -> Result<ConfigurationState, axum::response::Response> {
        use codec::DecodeAll;
        use entitybase::roles::{ROLE_CODE_LEGAL_REPRESENTATIVE as LR, ROLE_CODE_SYSTEM_ADMINISTRATOR as ADMIN};
        let denied = || api_error(StatusCode::FORBIDDEN, 1003, "当前岗位无权办理本机构系统任职");
        if ctx.institution_cid_number.as_bytes() != cid || !ctx.roles.iter().any(|known| known.code.as_bytes() == role)
            || (mode == GovernanceMode::AllAdministrators && role != ADMIN) {
            return Err(denied());
        }
        let raw = view.rpc.state_call("InstitutionApi_system_management_state", Some(&cid.encode()), Some(view.block_hash))
            .await.map_err(|error| read_error(error.to_string()))?;
        let mut roster = Option::<ConfigurationState>::decode_all(&mut raw.as_slice())
            .map_err(|_| input_error("系统管理审阅结果无效".into()))?.ok_or_else(denied)?;
        if mode == GovernanceMode::AllAdministrators { roster.signers.retain(|signer| signer.role == ADMIN); }
        if configuration_threshold(&roster.signers).is_none()
            || (mode == GovernanceMode::LrAdministrators && !roster.signers.iter().any(|signer| signer.role == LR))
            || !roster.signers.iter().any(|signer| signer.role == role && signer.person == ctx.person_cid.as_bytes()) {
            return Err(denied());
        }
        Ok(roster)
    }

    async fn verify_system_proof(
        view: &crate::chain_runtime::FinalizedChainView, cid: &[u8], mode: GovernanceMode,
        request: &SystemAppointmentRequest, roster: &[ConfigurationSigner], proof: &RoleApproval<[u8; 32]>,
    ) -> Result<ConfigurationSigner, axum::response::Response> {
        let denied = || api_error(StatusCode::FORBIDDEN, 1003, "系统管理签名、岗位或钱包绑定无效");
        let person = crate::chain_identity::read_active_cid_number_by_account_id_at(&view.storage(), proof.signer)
            .await.map_err(read_error)?.ok_or_else(denied)?;
        let signer = ConfigurationSigner { role: proof.role.clone(), person };
        let digest = system_appointment_message(&view.client.genesis_hash().0, mode, cid, request, &signer);
        if !roster.contains(&signer) || proof.signature.len() > 8192
            || !crate::authentication::login::verify_admin_signature_bytes(
                &format!("0x{}", hex::encode(proof.signer)), &digest, &hex::encode(&proof.signature),
            ) {
            return Err(denied());
        }
        Ok(signer)
    }

    async fn check_system_approvals(
        view: &crate::chain_runtime::FinalizedChainView, ctx: &crate::authentication::login::AdminAuthContext,
        cid: &[u8], role: &[u8], mode: GovernanceMode, request: &SystemAppointmentRequest,
        roster: &ConfigurationState, approvals: &[RoleApproval<[u8; 32]>],
    ) -> Result<(), axum::response::Response> {
        if roster.hash != request.expected || request.expires_at <= Utc::now().timestamp() as u64 {
            return Err(api_error(StatusCode::CONFLICT, 1001, "系统管理状态已变化或签署已过期"));
        }
        if approvals.len() > roster.signers.len() { return Err(input_error("系统管理签名数量无效".into())); }
        let mut signed = std::collections::BTreeSet::new();
        for proof in approvals {
            if !signed.insert(verify_system_proof(view, cid, mode, request, &roster.signers, proof).await?) {
                return Err(input_error("同一任职人员重复签署".into()));
            }
        }
        let account = crate::authentication::login::parse_account_id_bytes(&ctx.account_id);
        if !governance_quorum(mode, &roster.signers, &signed)
            || !approvals.iter().any(|approval| Some(approval.signer) == account && approval.role == role) {
            return Err(input_error("系统管理联署不足或提交人未签署".into()));
        }
        Ok(())
    }

    async fn prepare_system_appointment(
        state: &AppState, headers: &HeaderMap, ctx: &crate::authentication::login::AdminAuthContext,
        view: &crate::chain_runtime::FinalizedChainView, input: AppointmentInput, index: u8, module: Option<(&'static str, &serde_json::Value)>,
    ) -> Result<serde_json::Value, axum::response::Response> {
        let mode = system_mode(index)?;
        let cid = input.cid_number.as_bytes();
        let role = input.actor_role_code.as_bytes();
        let change = match input.change {
            AppointmentChange::RegistryCommissioners { members } => {
                use entitybase::roles::{is_registry_commissioner_role, ROLE_CODE_CITY_REGISTRY_COMMISSIONER, ROLE_CODE_FEDERAL_REGISTRY_COMMISSIONER};
                if ![ROLE_CODE_CITY_REGISTRY_COMMISSIONER, ROLE_CODE_FEDERAL_REGISTRY_COMMISSIONER]
                    .into_iter().any(|role| is_registry_commissioner_role(cid, role)) {
                    return Err(input_error("目标机构没有注册局专员岗位".into()));
                }
                SystemAppointment::RegistryCommissioners(members.into_iter().map(|row| CommissionerAppointment {
                    person: row.person_cid.into_bytes(), term_start: row.term_start, term_end: row.term_end,
                }).collect())
            }
            other => match other.into_chain()? {
                InstitutionAppointment::Representative(change) => SystemAppointment::Representative(change),
                InstitutionAppointment::Administrator { previous, person } => SystemAppointment::Administrator { previous, person },
                InstitutionAppointment::AccountAdministrators(rows) => SystemAppointment::AccountAdministrators(rows.into_iter().map(|row| row.person_cid).collect()),
                _ => return Err(input_error("系统管理仅办理系统岗位任职".into())),
            },
        };
        if change.encoded_size() > 16_384 { return Err(input_error("系统任职变更过大".into())); }
        let roster = system_review(view, ctx, cid, role, mode).await?;
        let now = Utc::now().timestamp() as u64;
        let Some(signing) = input.signing else {
            return Ok(serde_json::json!({"expectedStateHash":format!("0x{}",hex::encode(roster.hash)),
                "signers":roster.signers.iter().map(|s| serde_json::json!({
                    "roleCode": String::from_utf8_lossy(&s.role), "personCid": String::from_utf8_lossy(&s.person)
                })).collect::<Vec<_>>(), "blockNumber":view.block_number}));
        };
        let expected = input.expected_state_hash.as_deref().ok_or_else(|| input_error("缺少系统任职状态摘要".into()))
            .and_then(|hash| decode_configuration_hash(hash).map_err(input_error))?;
        let expires_at = input.expires_at.filter(|t| *t > now && *t <= now + SESSION_TTL_SECS as u64)
            .ok_or_else(|| input_error("系统任职签署期限无效".into()))?;
        if expected != roster.hash { return Err(api_error(StatusCode::CONFLICT,1001,"系统管理状态已变化")); }
        let request = SystemAppointmentRequest { change, expected, expires_at };
        match signing {
            ConfigurationSigning::Approval { role_code, person_cid, account_id } => {
                let signer = ConfigurationSigner { role: role_code.into_bytes(), person: person_cid.as_bytes().to_vec() };
                if !roster.signers.contains(&signer) { return Err(api_error(StatusCode::FORBIDDEN,1003,"系统管理岗位已失效")); }
                let wallet = match account_id {
                    Some(id) => crate::authentication::login::parse_account_id_bytes(&id)
                        .ok_or_else(|| input_error("签署钱包无效".into()))?,
                    None => crate::chain_identity::read_active_cid_account_id_at(&view.storage(), &person_cid)
                        .await.map_err(read_error)?.ok_or_else(|| input_error("签署人没有绑定钱包".into()))?,
                };
                if crate::chain_identity::read_active_cid_number_by_account_id_at(&view.storage(), wallet).await.map_err(read_error)?
                    != Some(signer.person.clone()) { return Err(api_error(StatusCode::FORBIDDEN,1003,"签署钱包已失效")); }
                let payload = (view.client.genesis_hash().0, mode, cid, &request, &signer).encode();
                let id = format!("manage-{}",Uuid::new_v4());
                let sign_request = crate::qr::build_sign_request_bytes(&id, now as i64, expires_at as i64,
                    &format!("0x{}",hex::encode(wallet)), &payload, genesis::sign::QR_ACTION_SYSTEM_APPOINTMENT_APPROVAL)?;
                Ok(serde_json::json!({"requestId":id,"signRequest":sign_request,"expiresAt":expires_at}))
            }
            ConfigurationSigning::Verify { role_code, person_cid, account_id, signature } => {
                let proof = appointment_proof(role_code, account_id, signature)?;
                let signer = verify_system_proof(view, cid, mode, &request, &roster.signers, &proof).await?;
                if signer.person != person_cid.as_bytes() { return Err(input_error("签署人员不匹配".into())); }
                Ok(serde_json::json!({"verified":true}))
            }
            ConfigurationSigning::Transaction { role_code, approvals } => {
                if role_code != input.actor_role_code || approvals.len() > roster.signers.len() {
                    return Err(input_error("系统任职岗位或批准数量无效".into()));
                }
                let proofs = approvals.into_iter().map(|proof| appointment_proof(proof.role_code,proof.account_id,proof.signature)).collect::<Result<Vec<_>,_>>()?;
                check_system_approvals(view, ctx, cid, role, mode, &request, &roster, &proofs).await?;
                let mut call_data = vec![15, index];
                call_data.extend((cid, role, request, proofs).encode());
                let passkey = crate::authentication::passkey::require_passkey_assertion(state,headers,&ctx.account_id)?;
                let output = build_chain_sign_output(state,InstitutionChainSignRequest {
                    account_id:&ctx.account_id,cid_number:&input.cid_number,purpose:module.map_or(PURPOSE_INSTITUTION_APPOINTMENT, |(purpose, _)| purpose),
                    call_data,chain_action:super::chain_action_code(15,index),
                    context:serde_json::json!({"cid_number":input.cid_number,"actor_cid_number":ctx.institution_cid_number,"actor_role_code":input.actor_role_code,"module":module.map(|(_, data)|data)}),
                },&passkey).await?;
                serde_json::to_value(output).map_err(|error| read_error(error.to_string()))
            }
        }
    }

    async fn appointment_review(
        view: &crate::chain_runtime::FinalizedChainView, ctx: &crate::authentication::login::AdminAuthContext,
        cid: &[u8], role: &[u8], change: &InstitutionAppointment,
    ) -> Result<ConfigurationState, axum::response::Response> {
        appointment_review_at(view, ctx, cid, role, change).await?
            .ok_or_else(|| api_error(StatusCode::FORBIDDEN, 1003, "当前岗位无权办理该机构任免"))
    }

    pub async fn appointment_review_at(
        view: &crate::chain_runtime::FinalizedChainView, ctx: &crate::authentication::login::AdminAuthContext,
        cid: &[u8], role: &[u8], change: &InstitutionAppointment,
    ) -> Result<Option<ConfigurationState>, axum::response::Response> {
        use codec::DecodeAll;
        if !ctx.roles.iter().any(|known| known.code.as_bytes() == role) {
            return Err(api_error(StatusCode::FORBIDDEN, 1003, "当前会话没有该任免岗位"));
        }
        let who = crate::authentication::login::parse_account_id_bytes(&ctx.account_id)
            .ok_or_else(|| input_error("提交账户无效".into()))?;
        let payload = (cid, ctx.institution_cid_number.as_bytes(), role, who, change).encode();
        let raw = view.rpc.state_call("InstitutionApi_appointment_review", Some(&payload), Some(view.block_hash))
            .await.map_err(|error| read_error(error.to_string()))?;
        Option::<ConfigurationState>::decode_all(&mut raw.as_slice())
            .map_err(|_| input_error("任免审阅结果无效".into()))
    }

    async fn verify_appointment_proof(
        view: &crate::chain_runtime::FinalizedChainView, cid: &[u8], request: &AppointmentRequest,
        roster: &[ConfigurationSigner], proof: &RoleApproval<[u8; 32]>,
        registry: Option<(RegistryAppointmentAuthority, &[u8])>,
    ) -> Result<ConfigurationSigner, axum::response::Response> {
        let denied = || api_error(StatusCode::FORBIDDEN, 1003, "任免签名、岗位或钱包绑定无效");
        let person = crate::chain_identity::read_active_cid_number_by_account_id_at(&view.storage(), proof.signer)
            .await.map_err(read_error)?.ok_or_else(denied)?;
        let signer = ConfigurationSigner { role: proof.role.clone(), person };
        let genesis = view.client.genesis_hash().0;
        let message = if let Some((authority, actor)) = registry {
            authority.message(&genesis, actor, cid, request, &signer.role, &signer.person)
        } else {
            appointment_message(&genesis, cid, request, &signer.role, &signer.person)
        };
        if !roster.contains(&signer) || proof.signature.len() > 8192 ||
            !crate::authentication::login::verify_admin_signature_bytes(
                &format!("0x{}", hex::encode(proof.signer)), &message, &hex::encode(&proof.signature),
            ) {
            return Err(denied());
        }
        Ok(signer)
    }

    fn appointment_proof(role_code: String, account_id: String, signature: String)
        -> Result<RoleApproval<[u8; 32]>, axum::response::Response>
    {
        let signer = crate::authentication::login::parse_account_id_bytes(&account_id)
            .ok_or_else(|| input_error("签署账户无效".into()))?;
        let signature = signature.strip_prefix("0x").ok_or_else(|| input_error("签名无效".into()))?;
        if signature.len() > 16384 { return Err(input_error("签名长度无效".into())); }
        Ok(RoleApproval { role: role_code.into_bytes(), signer,
            signature: hex::decode(signature).map_err(|_| input_error("签名无效".into()))? })
    }

    async fn check_appointment(
        view: &crate::chain_runtime::FinalizedChainView, ctx: &crate::authentication::login::AdminAuthContext,
        cid: &[u8], role: &[u8], request: &AppointmentRequest, approvals: &[RoleApproval<[u8; 32]>],
    ) -> Result<(), axum::response::Response> {
        let review = appointment_review(view, ctx, cid, role, &request.change).await?;
        if review.hash != request.expected || request.expires_at <= Utc::now().timestamp() as u64 {
            return Err(api_error(StatusCode::CONFLICT, 1001, "任免状态已变化或签署已过期"));
        }
        let actor = ctx.institution_cid_number.as_bytes();
        let registry = RegistryAppointmentAuthority::for_actor(actor, cid);
        if review.signers.is_empty() {
            return if registry.is_none() && approvals.is_empty() {
                Ok(())
            } else {
                Err(input_error("任免批准名单无效".into()))
            };
        }
        if approvals.len() > review.signers.len() {
            return Err(input_error("批准数量超出当前有效任职".into()));
        }
        let mut signed = std::collections::BTreeSet::new();
        for proof in approvals {
            let signer = verify_appointment_proof(view, cid, request, &review.signers, proof, registry.map(|authority| (authority, actor))).await?;
            if !signed.insert(signer) { return Err(input_error("任职人员重复签署".into())); }
        }
        let account = crate::authentication::login::parse_account_id_bytes(&ctx.account_id);
        let enough = registry.map_or_else(
            || appointment_quorum(&review.signers, &signed),
            |authority| authority.quorum(&signed),
        );
        if !enough
            || !approvals.iter().any(|approval| Some(approval.signer) == account && approval.role == role)
        {
            return Err(input_error("任免联署不足或提交人未签署".into()));
        }
        Ok(())
    }

    pub async fn recheck_appointment(
        ctx: &crate::authentication::login::AdminAuthContext, call: &[u8],
    ) -> Result<(), axum::response::Response> {
        use codec::DecodeAll;
        if let Some([15, index @ (0 | 1)]) = call.get(..2) {
            let mode = system_mode(*index)?;
            let (cid, role, request, approvals) =
                <(Vec<u8>, Vec<u8>, SystemAppointmentRequest, Vec<RoleApproval<[u8; 32]>>)>::decode_all(&mut &call[2..])
                .map_err(|_| input_error("系统任职交易无效".into()))?;
            let view = crate::chain_runtime::FinalizedChainView::connect().await.map_err(read_error)?;
            let roster = system_review(&view, ctx, &cid, &role, mode).await?;
            return check_system_approvals(&view, ctx, &cid, &role, mode, &request, &roster, &approvals).await;
        }
        if !matches!(call.get(..2), Some([30 | 31, 2])) {
            return Err(input_error("任免调用编号无效".into()));
        }
        let (cid, actor, role, request, approvals) =
            <(Vec<u8>, Vec<u8>, Vec<u8>, AppointmentRequest, Vec<RoleApproval<[u8; 32]>>)>::decode_all(&mut &call[2..])
                .map_err(|_| input_error("机构任免交易无效".into()))?;
        if actor != ctx.institution_cid_number.as_bytes() {
            return Err(api_error(StatusCode::FORBIDDEN, 1003, "任免发起机构已变化"));
        }
        let view = crate::chain_runtime::FinalizedChainView::connect().await.map_err(read_error)?;
        check_appointment(&view, ctx, &cid, &role, &request, &approvals).await
    }

    pub(crate) async fn prepare_institution_appointment(
        State(state): State<AppState>, headers: HeaderMap, Json(input): Json<AppointmentInput>,
    ) -> axum::response::Response {
        prepare_appointment(state, headers, input, None).await
    }

    /// 模块只能为自己声明的用途创建冷签会话，业务上下文不覆盖公共会话字段。
    pub async fn prepare_module_appointment(
        state: AppState, headers: HeaderMap, input: AppointmentInput,
        purpose: &'static str, context: Option<&serde_json::Value>,
    ) -> axum::response::Response {
        if !state.modules.owner_of_purpose(purpose).is_some_and(|owner| state.modules.local_owns(&owner)) {
            return api_error(StatusCode::FORBIDDEN, 1003, "任免签名用途不属于当前模块");
        }
        if matches!(&input.signing, Some(ConfigurationSigning::Transaction { .. }))
            && !context.is_some_and(serde_json::Value::is_object)
        {
            return input_error("模块交易缺少业务上下文".into());
        }
        prepare_appointment(state, headers, input, context.map(|data| (purpose, data))).await
    }

    async fn prepare_appointment(
        state: AppState, headers: HeaderMap, input: AppointmentInput, module: Option<(&'static str, &serde_json::Value)>,
    ) -> axum::response::Response {
        let result = async {
            let ctx = require_admin_any(&state, &headers)?;
            let view = crate::chain_runtime::FinalizedChainView::connect().await.map_err(read_error)?;
            if let Some(index) = input.mode {
                return prepare_system_appointment(&state, &headers, &ctx, &view, input, index, module).await;
            }
            let cid = input.cid_number.as_bytes();
            let role = input.actor_role_code.as_bytes();
            let change = input.change.into_chain()?;
            if change.encoded_size() > 16_384 { return Err(input_error("任免变更过大".into())); }
            let review = appointment_review(&view, &ctx, cid, role, &change).await?;
            let now = Utc::now().timestamp() as u64;
            let Some(signing) = input.signing else {
                return Ok(serde_json::json!({"expectedStateHash":format!("0x{}",hex::encode(review.hash)),
                    "signers":review.signers.iter().map(|s| serde_json::json!({
                        "roleCode": String::from_utf8_lossy(&s.role), "personCid": String::from_utf8_lossy(&s.person)
                    })).collect::<Vec<_>>(), "blockNumber":view.block_number}));
            };
            let expected = input.expected_state_hash.as_deref().ok_or_else(|| input_error("缺少任免状态摘要".into())).and_then(|hash| decode_configuration_hash(hash).map_err(input_error))?;
            let expires_at = input.expires_at.filter(|t| *t > now && *t <= now + SESSION_TTL_SECS as u64)
                .ok_or_else(|| input_error("任免签署期限无效".into()))?;
            if expected != review.hash { return Err(api_error(StatusCode::CONFLICT,1001,"任免状态已变化")); }
            let request = AppointmentRequest { change, expected, expires_at };
            let actor = ctx.institution_cid_number.as_bytes();
            let registry = RegistryAppointmentAuthority::for_actor(actor, cid);
            match signing {
                ConfigurationSigning::Approval { role_code, person_cid, account_id } => {
                    let signer = ConfigurationSigner { role: role_code.into_bytes(), person: person_cid.as_bytes().to_vec() };
                    if !review.signers.contains(&signer) { return Err(api_error(StatusCode::FORBIDDEN,1003,"任免岗位已失效")); }
                    let wallet = match account_id {
                        Some(id) => crate::authentication::login::parse_account_id_bytes(&id)
                            .ok_or_else(|| input_error("签署钱包无效".into()))?,
                        None => crate::chain_identity::read_active_cid_account_id_at(&view.storage(), &person_cid)
                            .await.map_err(read_error)?.ok_or_else(|| input_error("签署人没有绑定钱包".into()))?,
                    };
                    if crate::chain_identity::read_active_cid_number_by_account_id_at(&view.storage(), wallet).await.map_err(read_error)?
                        != Some(signer.person.clone()) { return Err(api_error(StatusCode::FORBIDDEN,1003,"签署钱包已失效")); }
                    let genesis = view.client.genesis_hash().0;
                    let payload = match registry {
                        Some(RegistryAppointmentAuthority::City) => (&genesis, actor, cid, &request, &signer).encode(),
                        _ => (&genesis, cid, &request, &signer).encode(),
                    };
                    let id = format!("institution-appointment-{}",Uuid::new_v4());
                    let action = registry.map_or(
                        genesis::sign::QR_ACTION_INSTITUTION_APPOINTMENT_APPROVAL,
                        RegistryAppointmentAuthority::approval_action,
                    );
                    let sign_request = crate::qr::build_sign_request_bytes(&id, now as i64, expires_at as i64,
                        &format!("0x{}",hex::encode(wallet)), &payload, action)?;
                    Ok(serde_json::json!({"requestId":id,"signRequest":sign_request,"expiresAt":expires_at}))
                }
                ConfigurationSigning::Verify { role_code, person_cid, account_id, signature } => {
                    let proof = appointment_proof(role_code, account_id, signature)?;
                    let signer = verify_appointment_proof(&view, cid, &request, &review.signers, &proof, registry.map(|authority| (authority, actor))).await?;
                    if signer.person != person_cid.as_bytes() { return Err(input_error("签署人员不匹配".into())); }
                    Ok(serde_json::json!({"verified":true}))
                }
                ConfigurationSigning::Transaction { role_code, approvals } => {
                    if role_code != input.actor_role_code || approvals.len() > review.signers.len() {
                        return Err(input_error("任免岗位或批准数量无效".into()));
                    }
                    let proofs = approvals.into_iter().map(|p| appointment_proof(p.role_code,p.account_id,p.signature)).collect::<Result<Vec<_>,_>>()?;
                    check_appointment(&view,&ctx,cid,role,&request,&proofs).await?;
                    let snapshot = roles::registration_snapshot_at(&input.cid_number,&view).await.map_err(read_error)?;
                    let pallet = if snapshot.owner == crate::chain_runtime::EntityPallet::Private {31} else {30};
                    let call_index = 2;
                    let mut call_data = vec![pallet, call_index];
                    call_data.extend((cid,ctx.institution_cid_number.as_bytes(),role,request,proofs).encode());
                    let passkey = crate::authentication::passkey::require_passkey_assertion(&state,&headers,&ctx.account_id)?;
                    let output = build_chain_sign_output(&state,InstitutionChainSignRequest {
                        account_id:&ctx.account_id,cid_number:&input.cid_number,purpose:module.map_or(PURPOSE_INSTITUTION_APPOINTMENT, |(purpose, _)| purpose),
                        call_data,chain_action:super::chain_action_code(pallet,call_index),
                        context:serde_json::json!({"cid_number":input.cid_number,"actor_cid_number":ctx.institution_cid_number,"actor_role_code":input.actor_role_code,"module":module.map(|(_, data)|data)}),
                    },&passkey).await?;
                    serde_json::to_value(output).map_err(|error| read_error(error.to_string()))
                }
            }
        }.await;
        match result {
            Ok(data) => Json(ApiResponse {code:0,message:"ok".into(),data}).into_response(),
            Err(error) => error,
        }
    }


    fn input_error(error: String) -> axum::response::Response {
        api_error(StatusCode::BAD_REQUEST, 1001, &error)
    }
    fn read_error(error: String) -> axum::response::Response {
        tracing::warn!(%error,"read finalized institution roles failed");
        api_error(StatusCode::BAD_GATEWAY, 5002, "机构链状态读取失败")
    }
    pub(super) fn can_read_institution_governance(
        ctx: &crate::authentication::login::AdminAuthContext,
        code: &str,
        cid: &str,
        province: &str,
        city: &str,
        town: &str,
    ) -> bool {
        use entitybase::institution::{is_federal_government_institution, presidential_office_cid};
        use entitybase::roles::{ROLE_CODE_LEGAL_REPRESENTATIVE, ROLE_CODE_PRESIDENT};
        let government = code != "CREG" && (is_federal_government_institution(cid.as_bytes())
            || genesis::cid::code::institution_code_from_str(code)
                .is_some_and(|code| genesis::cid::code::is_government_appointment_code(&code)));
        let presidential = government && ctx.institution_cid_number.as_bytes() == presidential_office_cid()
            && ctx.roles.iter().any(|role| matches!(role.code.as_bytes(), ROLE_CODE_LEGAL_REPRESENTATIVE | ROLE_CODE_PRESIDENT));
        let has_role = |expected: &str| ctx.roles.iter().any(|role| role.code == expected);
        let provincial_scope = genesis::cid::number::cid_scope_codes(ctx.institution_cid_number.as_bytes())
            .ok().zip(genesis::cid::number::cid_scope_codes(cid.as_bytes()).ok())
            .is_some_and(|(actor, target)| actor.0 == target.0);
        let government_personnel = government && match ctx.institution_code.as_str() {
            "NRP" => has_role("REPRESENTATIVE"),
            "NSN" => has_role("SENATOR"),
            "JOS" => has_role("CHIEF_OF_GENERAL_STAFF"),
            "PRP" => provincial_scope && has_role("REPRESENTATIVE"),
            "PSN" => provincial_scope && has_role("SENATOR"),
            "PGV" => provincial_scope && has_role("GOVERNOR"),
            _ => false,
        };
        let federal_appoints_city = code == "CREG"
            && ctx.institution_cid_number == genesis::cid::country::country_zf::FEDERAL_REGISTRY_CID
            && ctx.roles.iter().any(|role| matches!(role.code.as_bytes(),
                ROLE_CODE_LEGAL_REPRESENTATIVE | entitybase::roles::ROLE_CODE_SYSTEM_ADMINISTRATOR));
        let federal_appoints_presidential_office = cid.as_bytes() == presidential_office_cid()
            && ctx.roles.iter().any(|role| role.code.as_bytes() == entitybase::roles::ROLE_CODE_FEDERAL_REGISTRY_COMMISSIONER);
        presidential || government_personnel || federal_appoints_city || federal_appoints_presidential_office || (ctx.institution_code == code && ctx.institution_cid_number == cid)
            || crate::authorization::rules::get_visible_scope(ctx)
                .includes_institution(cid, province, city, town)
    }
    pub(crate) async fn get_governance_state(
        State(state): State<AppState>,
        headers: HeaderMap,
        Path(cid): Path<String>,
    ) -> axum::response::Response {
        let result = async {
            let ctx = require_admin_any(&state, &headers)?;
            let inst = state
                .db
                .get_institution_with_accounts(&cid)
                .map_err(|_| api_error(StatusCode::INTERNAL_SERVER_ERROR, 5001, "机构查询失败"))?
                .ok_or_else(|| api_error(StatusCode::NOT_FOUND, 1004, "机构不存在"))?
                .0;
            if !can_read_institution_governance(
                &ctx,
                &inst.institution_code,
                &cid,
                &inst.province_name,
                &inst.city_name,
                &inst.town_name,
            ) {
                return Err(api_error(StatusCode::FORBIDDEN, 1003, "机构不在可见范围"));
            }
            let view = crate::chain_runtime::FinalizedChainView::connect()
                .await
                .map_err(read_error)?;
            let snapshot = roles::registration_snapshot_at(&cid, &view)
                .await
                .map_err(read_error)?;
            let identity =
                crate::chain_runtime::identity_from_binding_parts(&inst.institution_code, Some(&cid))
                    .map_err(read_error)?;
            let active = if cid == ctx.institution_cid_number {
                roles::fetch_active_assignments_at(&identity, &view, Some(&ctx.account_id))
                    .await
                    .map_err(read_error)?
                    .into_iter()
                    .filter(|a| a.person_cid == ctx.person_cid)
                    .collect()
            } else {
                Vec::new()
            };
            let mut data = snapshot.governance_state(&active).map_err(read_error)?;
            roles::append_fixed_role_catalog(&cid, &view, &mut data).await.map_err(read_error)?;
            data.government_offices = roles::government_office_status(&cid, &view).await.map_err(read_error)?;
            let actor = ctx.institution_cid_number.as_bytes();
            if let Some(registry) = RegistryAppointmentAuthority::for_actor(actor, cid.as_bytes()) {
                if ctx.roles.iter().any(|role| role.code.as_bytes() == registry.commissioner_role()) {
                    let change = InstitutionAppointment::Representative(entitybase::InstitutionLegalRepresentativeChange::Clear);
                    data.registry_appointment = appointment_review_at(
                        &view, &ctx, cid.as_bytes(), registry.commissioner_role(), &change,
                    ).await?.is_some_and(|review| !review.signers.is_empty());
                }
            }
            data.configuration_review = roles::configuration_review_at(&cid, &view)
                .await
                .map_err(read_error)?;
            if let Some(role) = ctx.roles.iter().find(|role| matches!(role.code.as_str(), "LR" | "PRESIDENT")) {
                data.presidential_review = presidential_configuration_review_at(&view, &ctx, cid.as_bytes(), role.code.as_bytes())
                    .await?.map(roles::configuration_review).transpose().map_err(read_error)?;
            }
            Ok(data)
        }
        .await;
        match result {
            Ok(data) => Json(ApiResponse {
                code: 0,
                message: "ok".into(),
                data,
            })
            .into_response(),
            Err(error) => error,
        }
    }
}
mod model {
    //! 定义机构主体、法定代表人及机构账户的数据模型。 / Define the data model of the main body, legal representative and institutional account.

    use chrono::{DateTime, Utc};
    use serde::{Deserialize, Serialize};

    use crate::cid::InstitutionCategory;

    pub const EDUCATION_TYPE_NATIONAL_CITIZEN_EDU_COMMITTEE: &str = "NATIONAL_CITIZEN_EDU_COMMITTEE";
    pub const EDUCATION_TYPE_CITY_CITIZEN_EDU_COMMITTEE: &str = "CITY_CITIZEN_EDU_COMMITTEE";

    // ── 账户链上状态 ─────────────────────────────────────── / ── Status on the account chain ──────────────────────────────────

    /// 机构账户链上状态。 / The status of the institutional account chain.
    ///
    /// 账户是否激活只以链上事实为准。CID 创建账户时只是登记 / Whether the account is activated or not is subject to the facts on the chain. CID only registers when creating an account.
    /// `(cid_number, account_name)`,默认 `NotOnChain`;链上机构注册或新增账户成功后, / `(cid_number, account_name)`, default `NotOnChain`; after the successful registration of the on-chain institution or the addition of the account,
    /// 由同步接口写成 `ActiveOnChain`;链上注销后写成 `RevokedOnChain`。 / It is written as `ActiveOnChain` by the synchronization interface; it is written as `RevokedOnChain` after logging out on the chain.
    /// 机构(每个 cid_number 唯一)。 / Agency (each cid_number is unique).
    #[derive(Debug, Clone, Serialize, Deserialize)]
    #[serde(deny_unknown_fields)]
    #[serde(rename_all = "camelCase")]
    pub struct Institution {
        /// 业务状态与链投影状态分别来自 subjects 实际字段，不由账户非空推断。 / The business status and the chain projection status come from the actual field of subjects respectively, and are not inferred from the non-empty of the account.
        pub status: String,
        pub subject_property: String,
        pub chain_status: Option<String>,
        /// CID 号,参与链上派生。 / CID number, participate in the derivation on the chain.
        pub cid_number: String,
        /// 机构全称。列表可用简称优先展示,详情页同时展示全称和简称。 / The full name of the institution. The list can be displayed first with abbreviations, and the full name and abbreviations are displayed on the details page at the same time.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub full_name: Option<String>,
        /// 机构简称。确定性公权机构必须写入规范简称,不得重复写全称。 / Abbreviation of the institution. Determinitive public authority institutions must be written in the standard abbreviation, and the full name must not be repeated.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub short_name: Option<String>,
        pub full_name_zh: Option<String>,
        pub short_name_zh: Option<String>,
        pub full_name_en: Option<String>,
        pub short_name_en: Option<String>,
        /// 机构展示分类(公权机构/私权机构)。法律主体类型由机构码和父级属性单独判定。 / Classification of institutional display (public authority institutions/private authority institutions). The type of legal subject is determined separately by the institutional code and parent attributes.
        pub category: InstitutionCategory,
        /// 盈利属性("0"/"1")。 / Profit attribute ("0"/"1").
        pub p1: String,
        /// 所属省名称(如"安徽省")。 / The name of the province to which it belongs (such as "Anhui Province").
        pub province_name: String,
        /// 所属市名称(如"合肥市")。 / The name of the city (such as "Hefei City").
        pub city_name: String,
        /// 所属镇名称。非镇目录机构为空。 / The name of the town. Non-town directory institutions are empty.
        #[serde(default)]
        pub town_name: String,
        /// 所属省代码(r5 前 2 字符)。 / Belonging province code (the first 2 characters of r5).
        pub province_code: String,
        /// 所属市代码(r5 后 3 字符)。链投影公权机构的稳定地域键,市名改动时保持不变。 / City code (the last 3 characters of r5). The stable geographical key of the chain projection public authority remains unchanged when the city name is changed.
        #[serde(default)]
        pub city_code: String,
        /// 所属镇代码。只有镇目录机构填写。 / The town code. Only the town directory agency can fill in.
        #[serde(default)]
        pub town_code: String,
        /// 机构类型代码(ZF/LF/SF/...)。 / Institution type code (ZF/LF/SF/...).
        pub institution_code: String,
        /// 教育机构业务分类。只用于教育 tab 分类,不参与 CID 号生成。 / Business classification of educational institutions. It is only used for educational tab classification and does not participate in CID number generation.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub education_type: Option<String>,
        /// 私权机构类型。仅私权机构有值,取值见 `registry::institutions::private::common::PrivateType`。 / Types of private rights institutions. Only private rights institutions have value. See `registry::institutions::private::common::PrivateType` for value.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub private_type: Option<String>,
        /// 合伙企业形态。仅 private_type=PARTNERSHIP 时有值:GENERAL / LIMITED。 / The form of partnership. Only when private_type=PARTNERSHIP has the value: GENERAL / LIMITED.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub partnership_kind: Option<String>,
        /// 是否具有法人资格。仅私权机构有值;公权机构由主体属性 G 表达法人资格。 / Whether you have legal personality. Only private rights institutions have value; public rights institutions express their legal personality by the main attribute G.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub has_legal_personality: Option<bool>,
        /// 从属关系引用。字段值始终是另一个机构已有的 `cid_number`,不是第二套身份 ID。 / Subordinate reference. The field value is always the `cid_number` already in another institution, not the second set of identity IDs.
        /// - 需要挂靠的非法人组织(UNIN):指向所属法人。 / - Unincorporated organization (UNIN) that needs to be relied on: refers to the legal person to which it belongs.
        ///   个体经营(SFGT)和无限合伙(SFGP)是独立非法人,不填写本字段。 / Self-employment (SFGT) and unlimited partnership (SFGP) are independent unincorporated persons and do not fill in this field.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub parent_cid_number: Option<String>,
        /// 法定代表人公开身份；初始化目录机构没有真实任免资料时允许为空。 / The legal representative discloses his identity; it is allowed to be empty when the initialization directory does not have real appointment and dismissal information.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub legal_representative: Option<LegalRepresentative>,
        /// 法定代表人证件照数据库记录的鉴权读取地址。 / The authentication reading address of the ID photo database record of the legal representative.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub photo_path: Option<String>,
        /// 法定代表人证件照原始文件名。 / The name of the original document of the ID photo of the legal representative.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub photo_name: Option<String>,
        /// 法定代表人证件照 MIME 类型。 / ID photo of the legal representative MIME type.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub photo_mime: Option<String>,
        /// 法定代表人证件照大小(字节)。 / The size of the ID photo of the legal representative (bytes).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub photo_size: Option<u64>,
        /// 创建人账户 ID；链上创世投影没有独立创建人时为空。 / Creator account ID; the creation projection on the chain is empty when there is no independent creator.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub creator_account_id: Option<String>,
        pub created_at: DateTime<Utc>,
    }

    impl Institution {
        /// 仅从既有机构码分类派生 G/S/F，不新增主体或行政区编码。 / Only derived from the existing institutional code classification G/S/F, no new subject or administrative code is added.
        pub fn subject_property_for_code(code: &str) -> Result<String, String> {
            let code = genesis::cid::code::institution_code_from_str(code)
                .ok_or("invalid institution code")?;
            let property = if genesis::cid::code::is_public_legal_code(&code) {
                "G"
            } else if genesis::cid::code::is_private_legal_code(&code) {
                "S"
            } else if genesis::cid::code::is_unincorporated_code(&code) {
                "F"
            } else {
                return Err("institution code has no institution subject property".into());
            };
            Ok(property.to_string())
        }
    }

    /// 法定代表人公开身份。人的姓名只保存分离的姓、名，不保存拼接姓名。 / The legal representative discloses his identity. People's names only save separate surnames and first names, and do not save spliced names.
    #[derive(Debug, Clone, Serialize, Deserialize)]
    #[serde(deny_unknown_fields)]
    // CitizenApp 公开目录复用此唯一身份声明，保持已发布字段格式。 / CitizenApp public directory reuses this unique identity statement to maintain the published field format.
    pub struct LegalRepresentative {
        pub family_name: String,
        pub given_name: String,
        /// 人员CID；公权只CTZN，私权允许CTZN或NATP。 / Personnel CID; public power only CTZN, private power allows CTZN or NATP.
        pub cid_number: String,
        /// 从identity当前绑定派生；不存在有效绑定时为None。 / Derived from the current binding of identity; None when there is no valid binding.
        pub account_id: Option<String>,
    }

    /// 内部 SQL 账户投影，保留完整 SELECT 列布局；HTTP 只使用真实链账户 DTO。 / Internal SQL account projection, retain the complete SELECT column layout; HTTP only uses the real chain account DTO.
    #[derive(Debug, Clone, Deserialize)]
    #[serde(deny_unknown_fields)]
    #[serde(rename_all = "camelCase")]
    #[allow(dead_code)] // SQL 查询契约列，不能把未消费的缓存元数据伪造为链上状态。 / SQL query contract column cannot forge unconsumed cache metadata into an on-chain state.
    pub struct InstitutionAccount {
        /// 所属机构的 cid_number。 / The cid_number of the affiliated institution.
        pub cid_number: String,
        /// 账户名称,**进链的 name 字段**。同 cid_number 下必须唯一。 / Account name, **name field in the chain**. It must be unique under the same cid_number.
        pub account_name: String,
        /// 链上派生的规范账户 ID。上链成功后填入。 / The standardized account ID derived on the chain. Fill in after the chaining is successful.
        pub account_id: Option<String>,
        pub creator_account_id: Option<String>,
        pub created_at: DateTime<Utc>,
    }

    /// 机构资料库文档(注册文件/许可证/章程等)。 / Institutional database documents (registration documents/licenses/articles of association, etc.).
    #[derive(Debug, Clone, Serialize, Deserialize)]
    #[serde(deny_unknown_fields)]
    #[serde(rename_all = "camelCase")]
    pub struct InstitutionDocument {
        /// 自增文档 ID。 / Self-increment document ID.
        pub id: u64,
        /// 所属机构 cid_number。 / Affiliated institution cid_number.
        pub cid_number: String,
        /// 原始文件名。 / The name of the original file.
        pub file_name: String,
        /// 文档类型(公司章程/营业许可证/股东会决议/法人授权书/其他)。 / Document type (articles of association/business license/shareholders' meeting resolution/legal person power of attorney/others).
        pub doc_type: String,
        /// 文件大小(字节)。 / File size (bytes).
        pub file_size: u64,
        /// 服务端存储路径(相对于 data/documents/)。 / Server-side storage path (relational to data/documents/).
        pub file_path: String,
        /// 上传人账户 ID。 / Uploader account ID.
        pub uploader_account_id: String,
        pub uploaded_at: DateTime<Utc>,
    }

    /// 文档类型枚举值。 / Document type enumeration value.
    pub const VALID_DOC_TYPES: &[&str] =
        &["公司章程", "营业许可证", "股东会决议", "法人授权书", "其他"];

    // ─── 请求/响应 DTO ────────────────────────────────────────────── / ─── Request/Response DTO ──────────────────────────────────────────

    #[derive(Debug, Deserialize)]
    #[serde(deny_unknown_fields)]
    #[serde(rename_all = "camelCase")]
    pub struct CreateInstitutionInput {
        /// 机构主体属性，按登记类型及所属法人核验。 / Institution subject property, validated against the kind and parent.
        pub subject_property: String,
        pub p1: Option<String>,
        pub province_name: Option<String>,
        pub city_name: String,
        /// 镇级公权机构运行期注册时必填;非镇级机构必须为空。 / It is required to fill in the registration of the operation period of the township-level public authority; non-township-level institutions must be blank.
        #[serde(default)]
        pub town_name: Option<String>,
        pub institution: String,
        /// 教育机构业务分类。仅 `institution=JY` 的教育入口使用,不参与 CID 号生成。 / Business classification of educational institutions. Only the educational entrance of `institution=JY` is used, and does not participate in the generation of CID number.
        #[serde(default)]
        pub education_type: Option<String>,
        /// 机构全称。私权、公权和教育新增都应在创建阶段写入 full_name。 / The full name of the institution. Private rights, public rights and education additions should be written into full_name at the creation stage.
        pub full_name: Option<String>,
        /// 所属法人身份ID。仅需要挂靠的非法人(F)使用;个体经营和无限合伙是独立非法人, / The identity ID of the legal person to which it belongs. Only non-incorporated persons (F) need to be used; self-employment and unlimited partnerships are independent and illegal persons.
        /// 不接受所属法人。 / The affiliated legal person is not accepted.
        #[serde(default)]
        pub parent_cid_number: Option<String>,
        pub short_name: Option<String>,
        pub full_name_zh: Option<String>,
        pub short_name_zh: Option<String>,
        pub full_name_en: Option<String>,
        pub short_name_en: Option<String>,
        /// 私权机构类型。私权入口创建时必传,由后端锁定主体属性和机构码。 / Types of private rights institutions. When the private right entrance is created, it must be passed on, and the main attribute and institutional code are pinned by the back-end.
        #[serde(default)]
        pub private_type: Option<String>,
        /// 合伙类型。private_type=PARTNERSHIP 时必传,其它类型不接收。 / Partnership type. private_type=PARTNERSHIP must be transmitted, and other types will not be accepted.
        #[serde(default)]
        pub partnership_kind: Option<String>,
        #[serde(default)]
        pub representative_family_name: String,
        #[serde(default)]
        pub representative_given_name: String,
        #[serde(default)]
        pub representative_person_cid: String,
        #[serde(default)]
        pub initial_system_administrators: Vec<String>,
        #[serde(default)]
        pub initial_account_administrators: Vec<String>,
        #[serde(default)]
        pub initial_roles: Vec<super::InstitutionRoleMutationInput>,
    }

    /// 机构档案所属法人修改。 / Registrar-owned parent information.
    #[derive(Debug, Deserialize)]
    #[serde(deny_unknown_fields, rename_all = "camelCase")]
    pub struct UpdateInstitutionInput {
        pub parent_cid_number: Option<String>,
        #[serde(default)]
        pub clear_parent: bool,
    }

    #[derive(Debug, Deserialize)]
    #[serde(deny_unknown_fields)]
    pub struct InstitutionNamesInput {
        pub names: [String; 6],
    }

    #[derive(Debug, Clone, Serialize, Deserialize)]
    #[serde(deny_unknown_fields)]
    // CitizenApp 公开目录复用此唯一身份声明，保持已发布字段格式。 / CitizenApp public directory reuses this unique identity statement to maintain the published field format.
    pub struct LegalRepresentativePhoto {
        pub file_path: String,
        pub file_name: String,
        pub mime_type: String,
        pub file_size: u64,
    }

    #[derive(Debug, Deserialize)]
    #[serde(deny_unknown_fields)]
    #[serde(rename_all = "camelCase")]
    pub struct CreateAccountInput {
        pub account_name: String,
        pub request_id: Option<String>,
    }

    /// 关闭机构自定义账户提案的请求体。DELETE 也带 Json body 传岗位码, / Close the request body of the institution's custom account proposal. DELETE also has Json body post code,
    /// 与新增账户一致由 runtime 在 origin 处以 `is_institution_admin` + 岗位码校验。 / Consistent with the new account, runtime checks with `is_institution_admin` + post code at origin.
    #[derive(Debug, Deserialize)]
    #[serde(deny_unknown_fields)]
    #[serde(rename_all = "camelCase")]
    pub struct DeleteAccountInput {
        pub request_id: Option<String>,
    }

    /// /api/institutions/list 的列表过滤维度(查询参数,不是存储 category)。 / The list filter dimension of /api/institutions/list (query parameters, not store category).
    ///
    /// JY 教育机构统一归教育 tab,私权目标类型归 private tab,公权目录仍承接公权本体 / JY educational institutions are unified in the education tab, the target type of private rights belongs to private tab, and the public power catalog still undertakes the ontology of public rights.
    /// 和公权下属非法人: / And unincorporated persons under public power:
    /// - `Private`:私权 tab = 目标私权类型,可用 private_type 继续过滤; / - `Private`: Privacy tab = target privacy type, which can be used to continue filtering with private_type;
    /// - `Gov`:公权 tab = 非 JY 公权机构 + 父级为公法人的非 JY 非法人; / - `Gov`: Public authority tab = non-JY public authority agency + non-JY non-JY legal person who is a public legal person at the parent level;
    /// - `Education`:教育 tab = 确定性国家/市公民教育委员会 + 法人学校 + F+JY 分支机构。 / - `Education`: Education tab = Determine National/City Civic Education Committee + Legal School + F+JY Branch.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum InstitutionListFilter {
        Private,
        Gov,
        Education,
    }

    impl InstitutionListFilter {
        /// 拼进列表 SQL 的静态过滤子句(三分支均为静态字面量,无注入面)。 / Static filter clauses of the stitching list SQL (all three branches are static literal quantities, no injection surface).
        pub fn sql_clause(&self) -> &'static str {
            match self {
                Self::Private => {
                    "AND s.subject_kind = 'PRIVATE_INSTITUTION' AND s.private_type IS NOT NULL"
                }
                Self::Gov => {
                    "AND ((s.subject_kind = 'GOV_INSTITUTION'
                       AND s.institution_code <> 'CREG'
                       AND s.education_type IS NULL
                       AND s.institution_code NOT IN ('NED', 'CEDU', 'GUN', 'SUN', 'JUN', 'GSCH', 'SFSC', 'JSCH'))
                      OR (s.institution_code IN ('SFGT', 'SFGP', 'UNIN')
                          AND s.institution_code NOT IN ('NED', 'CEDU', 'GUN', 'SUN', 'JUN', 'GSCH', 'SFSC', 'JSCH')
                          AND par.subject_kind = 'GOV_INSTITUTION'))"
                }
                Self::Education => {
                    "AND (s.institution_code IN ('NED', 'CEDU', 'GUN', 'SUN', 'JUN', 'GSCH', 'SFSC', 'JSCH')
                       OR s.education_type IS NOT NULL)"
                }
            }
        }
    }

    #[derive(Debug, Serialize)]
    #[serde(rename_all = "camelCase")]
    pub struct InstitutionListRow {
        pub status: String,
        pub subject_property: String,
        pub cid_number: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        pub full_name: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        pub short_name: Option<String>,
        pub full_name_zh: Option<String>,
        pub short_name_zh: Option<String>,
        pub full_name_en: Option<String>,
        pub short_name_en: Option<String>,
        pub category: InstitutionCategory,
        pub p1: String,
        pub province_name: String,
        pub city_name: String,
        #[serde(default)]
        pub town_name: String,
        pub institution_code: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        pub education_type: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        pub private_type: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        pub partnership_kind: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        pub has_legal_personality: Option<bool>,
        #[serde(skip_serializing_if = "Option::is_none")]
        pub parent_cid_number: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        pub registrar_cid_number: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        pub can_manage_registration: Option<bool>,
        pub account_count: usize,
        pub created_at: DateTime<Utc>,
        /// 创建该机构的登录管理员姓；与管理员记录字段同名，不保存合并姓名。 / Create the login administrator surname of the institution; the same name as the administrator record field, and the merged name is not saved.
        #[serde(skip_serializing_if = "Option::is_none")]
        pub creator_family_name: Option<String>,
        /// 创建该机构的登录管理员名；页面展示时再与姓合并。 / Create the login administrator name of the institution; merge it with the surname when the page is displayed.
        #[serde(skip_serializing_if = "Option::is_none")]
        pub creator_given_name: Option<String>,
        /// 创建者角色:"FEDERAL_REGISTRY" / "CITY_REGISTRY" / None / Creator role: "FEDERAL_REGISTRY" / "CITY_REGISTRY" / None
        #[serde(skip_serializing_if = "Option::is_none")]
        pub creator_institution_code: Option<String>,
    }

    /// 法人机构搜索结果项(用于 F 详情页"所属法人"选择器) / Search results for legal entities (used for the "affiliated legal person" selector on the F detail page)
    #[derive(Debug, Serialize)]
    #[serde(rename_all = "camelCase")]
    pub struct ParentInstitutionRow {
        pub cid_number: String,
        pub full_name: String,
        /// 私权机构类型。前端只用于展示父级机构事实,不派生链上业务角色。 / Types of private rights institutions. The front-end is only used to show the facts of the parent institution, and does not derive the business role on the chain.
        #[serde(skip_serializing_if = "Option::is_none")]
        pub private_type: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        pub partnership_kind: Option<String>,
        pub category: InstitutionCategory,
        /// 盈利属性。非法人创建时前端按"盈利属性附属于所属法人"用它推导 F 的 p1 / Profitable attributes. When an unincorporated person is created, the front-end uses it to derive F's p1 according to "profit attribute attached to the legal person"
        /// (公法人父级恒 0;私法人父级继承该值),后端 `unincorporated_org::inherited_p1` 复核。 / (Public legal person parent level constant 0; private legal person parent level inherits the value), back-end `unincorporated_org::inherited_p1` review.
        pub p1: String,
        pub province_name: String,
        pub city_name: String,
        #[serde(default)]
        pub town_name: String,
    }

    #[derive(Debug, Serialize)]
    #[serde(rename_all = "camelCase")]
    pub struct InstitutionDetailOutput {
        pub institution: Institution,
        pub can_update_names: bool,
        pub accounts: Vec<crate::institutions::ChainAccountRow>,
        /// 创建该机构的登录管理员姓(仅显示业务记录中实际保存的历史资料) / Create the surname of the login administrator of the institution (only show the historical data actually saved in the business record)
        #[serde(skip_serializing_if = "Option::is_none")]
        pub creator_family_name: Option<String>,
        /// 创建该机构的登录管理员名(仅显示业务记录中实际保存的历史资料) / Create the login administrator name of the institution (only display the historical data actually saved in the business record)
        #[serde(skip_serializing_if = "Option::is_none")]
        pub creator_given_name: Option<String>,
        /// 创建者角色:"FEDERAL_REGISTRY" / "CITY_REGISTRY" / Creator role: "FEDERAL_REGISTRY" / "CITY_REGISTRY"
        #[serde(skip_serializing_if = "Option::is_none")]
        pub creator_institution_code: Option<String>,
    }
}
mod photos {
    //! 法定代表人照片的 PostgreSQL 正本；不使用文件系统保存上传内容。 / The original PostgreSQL of the photo of the legal representative; do not use the file system to save the uploaded content.
    use onpsql::db::SqlConnection;
    use super::model::LegalRepresentativePhoto;
    #[cfg(test)]
    use super::model::Institution;
    use crate::Db;

    pub(crate) const PHOTO_URL_PREFIX: &str = "/api/institutions/legal-representative/photo/";

    pub(crate) fn valid_photo_path(path: &str) -> bool {
        path.strip_prefix(PHOTO_URL_PREFIX)
            .and_then(|id| {
                uuid::Uuid::parse_str(id)
                    .ok()
                    .map(|parsed| parsed.to_string() == id)
            })
            .unwrap_or(false)
    }

    pub(crate) struct StoredPhoto {
        pub mime_type: String,
        pub content: Vec<u8>,
        pub uploader_account_id: String,
        pub institution_cid_number: Option<String>,
    }

    impl Db {
        pub(crate) fn insert_legal_representative_photo(
            &self,
            file_name: String,
            mime_type: String,
            content: Vec<u8>,
            uploader_account_id: String,
        ) -> Result<LegalRepresentativePhoto, String> {
            let file_path = format!("{PHOTO_URL_PREFIX}{}", uuid::Uuid::new_v4());
            self.with_client(move |conn| {
                let mut tx = conn.begin().map_err(|e| e.to_string())?;
                tx.write_rows(
                    onpsql::db::sql::institutions::INSERT_LEGAL_REPRESENTATIVE_PHOTO_DELETE,
                    &[],
                ).map_err(|e| format!("clean expired photos failed: {e}"))?;
                tx.write_rows(
                    onpsql::db::sql::institutions::INSERT_LEGAL_REPRESENTATIVE_PHOTO_INSERT,
                    &[&file_path, &file_name, &mime_type, &content, &uploader_account_id],
                ).map_err(|e| format!("store legal representative photo failed: {e}"))?;
                tx.commit().map_err(|e| format!("commit photo upload failed: {e}"))?;
                Ok(LegalRepresentativePhoto {
                    file_path,
                    file_name,
                    mime_type,
                    file_size: content.len() as u64,
                })
            })
        }

        pub(crate) fn read_legal_representative_photo(
            &self,
            path: String,
        ) -> Result<Option<StoredPhoto>, String> {
            self.with_client(move |conn| {
                conn.read_optional(
                    onpsql::db::sql::institutions::READ_LEGAL_REPRESENTATIVE_PHOTO_SELECT,
                    &[&path],
                )
                .map(|row| {
                    row.map(|r| StoredPhoto {
                        mime_type: r.get(0),
                        content: r.get(1),
                        uploader_account_id: r.get(2),
                        institution_cid_number: r.get(3),
                    })
                })
                .map_err(|e| format!("read legal representative photo failed: {e}"))
            })
        }

        /// 锁定机构和照片，核验归属；照片只保存在本表，机构查询通过唯一CID关联读取。 / Pinned institutions and photos to verify the ownership; photos are only saved in this table, and the institution query is read through the unique CID association.
        #[cfg(test)]
        pub(crate) fn save_institution_with_photo(
            &self,
            inst: Institution,
            actor: String,
        ) -> Result<Option<Institution>, String> {
            self.with_client(move |conn| {
                let mut tx = conn.begin().map_err(|e| e.to_string())?;
                let subject = tx.read_optional(
                    onpsql::db::sql::institutions::SAVE_INSTITUTION_WITH_PHOTO_SELECT,
                    &[&inst.province_code, &inst.cid_number],
                ).map_err(|e| e.to_string())?;
                if subject.is_none() { return Ok(None); }
                let path = inst.photo_path.as_deref().unwrap_or("");
                if !valid_photo_path(path) { return Ok(None); }
                let photo = tx.read_optional(
                    onpsql::db::sql::institutions::SAVE_INSTITUTION_WITH_PHOTO_SELECT_2,
                    &[&path],
                ).map_err(|e| e.to_string())?;
                let Some(photo) = photo else { return Ok(None); };
                let bound: Option<String> = photo.get(1);
                let owner: String = photo.get(0);
                if match bound.as_deref() {
                    Some(cid) => cid != inst.cid_number,
                    None => owner != actor,
                } { return Ok(None); }
                Self::upsert_target_subject_rows(&mut tx, &inst)?;
                tx.write_rows(
                    onpsql::db::sql::institutions::SAVE_INSTITUTION_WITH_PHOTO_DELETE,
                    &[&inst.cid_number, &path],
                ).map_err(|e| e.to_string())?;
                tx.write_rows(
                    onpsql::db::sql::institutions::SAVE_INSTITUTION_WITH_PHOTO_UPDATE,
                    &[&inst.cid_number, &path],
                ).map_err(|e| e.to_string())?;
                let stored=Self::get_institution_with_accounts_conn(&mut tx,&inst.cid_number)?.ok_or("institution disappeared during photo update")?.0;
                tx.commit().map_err(|e| format!("commit institution photo failed: {e}"))?;
                Ok(Some(stored))
            })
        }
    }

    #[cfg(test)]
    mod tests {
        orgs_tests!(institutions_subjects_photos);
    }
}
mod roles {
    //! 同一最终块内读取机构岗位、人员任职和权限；不维护机构人员名单。 / Read the position, position and authority of the institution in the same final block; do not maintain the list of personnel of the institution.
    use crate::chain_runtime::{EntityPallet, FinalizedChainView, NodeInstitutionIdentity};
    use codec::{DecodeAll, Encode};
    use serde::Serialize;
    use std::collections::{BTreeMap, BTreeSet};
    use subxt::dynamic;

    type Role = entitybase::InstitutionRole<Vec<u8>, Vec<u8>, Vec<u8>>;
    type Assignment = entitybase::InstitutionAssignment<Vec<u8>, Vec<u8>, Vec<u8>>;
    type Permission = entitybase::RoleBusinessPermission<Vec<u8>, Vec<u8>, Vec<u8>>;
    type Institution = entitybase::InstitutionInfo<u32, Vec<u8>, Vec<u8>>;

    pub(crate) fn person_allowed(person: &[u8], owner: EntityPallet) -> bool {
        let Ok(text) = std::str::from_utf8(person) else {
            return false;
        };
        if text.trim() != text {
            return false;
        }
        let Ok(parts) = genesis::cid::number::parse_cid_number_parts_bytes(person) else {
            return false;
        };
        parts.institution == *b"CTZN" || owner == EntityPallet::Private && parts.institution == *b"NATP"
    }
    pub(crate) fn effective(role: &Role, assignment: &Assignment, day: u32) -> bool {
        role.role_status == entitybase::InstitutionRoleStatus::Active
            && assignment.assignment_status == entitybase::InstitutionAssignmentStatus::Active
            && if role.term_required {
                assignment.term_start > 0 && assignment.term_start <= day && day <= assignment.term_end
            } else {
                assignment.term_start == 0 && assignment.term_end == 0
            }
    }

    fn effective_for_person(role: &Role, assignment: &Assignment, day: u32, person: Option<&[u8]>) -> bool {
        person.is_none_or(|cid| cid == assignment.person_cid.as_slice())
            && effective(role, assignment, day)
    }
    fn source_label(source: entitybase::InstitutionAssignmentSource) -> &'static str {
        match source {
            entitybase::InstitutionAssignmentSource::Genesis => "创世",
            entitybase::InstitutionAssignmentSource::Registry => "注册局",
            _ => "链上任职结果",
        }
    }
    pub(crate) async fn value<T: DecodeAll>(
        view: &FinalizedChainView,
        pallet: &str,
        item: &str,
        keys: &[&[u8]],
    ) -> Result<Option<T>, String> {
        view.storage()
            .fetch(&dynamic::storage(
                pallet,
                item,
                keys.iter()
                    .map(|key| dynamic::Value::from_bytes(*key))
                    .collect::<Vec<_>>(),
            ))
            .await
            .map_err(|e| e.to_string())?
            .map(|v| {
                T::decode_all(&mut v.encoded()).map_err(|e| format!("decode {pallet}.{item}: {e}"))
            })
            .transpose()
    }

    #[derive(Debug)]
    pub struct RegistrationSnapshot {
        pub owner: EntityPallet,
        pub block_hash: [u8; 32],
        pub block_number: u32,
        pub current_day: u32,
        pub cid_number: Vec<u8>,
        pub institution: Institution,
        pub(crate) roles: BTreeMap<Vec<u8>, Role>,
        pub(crate) permissions: Vec<(Vec<u8>, Vec<Permission>)>,
        pub(crate) assignments: Vec<(Vec<u8>, Vec<Assignment>)>,
        nonce: u64,
        pub threshold: Option<u32>,
        pub max_seats: u32,
    }

    impl RegistrationSnapshot {
        pub fn module_tag(&self) -> &'static [u8] {
            self.owner.module_tag()
        }
        /// 字段顺序和排序直接对应所属entity的registration_state_hash；不含钱包或世代。 / The field order and sorting directly correspond to the registration_state_hash of the entity to which it belongs; it does not include the wallet or generation.
        pub fn state_hash(&self) -> [u8; 32] {
            // 配置审阅的指纹仅覆盖存储的岗位。 / Configuration review hashes only stored roles.
            let code = entitybase::roles::ROLE_CODE_SYSTEM_ADMINISTRATOR;
            let roles = self.roles.iter().filter(|(key, _)| key.as_slice() != code).collect::<BTreeMap<_, _>>();
            let permissions = self.permissions.iter().filter(|(key, _)| key.as_slice() != code).collect::<Vec<_>>();
            let assignments = self.assignments.iter().filter(|(key, _)| key.as_slice() != code).collect::<Vec<_>>();
            entitybase::institution_governance::registration_state_hash(
                self.module_tag(),
                &(
                    &self.cid_number,
                    &self.institution,
                    &roles,
                    &permissions,
                    &assignments,
                    self.nonce,
                    self.threshold,
                ),
            )
        }
        pub fn retained_assignment(
            &self,
            role: &[u8],
            person: &[u8],
            start: u32,
            end: u32,
        ) -> Option<entitybase::InstitutionAssignmentTarget> {
            let a = self
                .assignments
                .iter()
                .find(|(r, _)| r == role)?
                .1
                .iter()
                .find(|a| {
                    a.person_cid == person
                        && a.term_start == start
                        && a.term_end == end
                        && a.assignment_status == entitybase::InstitutionAssignmentStatus::Active
                })?;
            Some(entitybase::InstitutionAssignmentTarget {
                person_cid: a.person_cid.clone(),
                term_start: start,
                term_end: end,
                assignment_source: a.assignment_source,
                assignment_source_ref: a.assignment_source_ref.clone(),
                assignment_status: a.assignment_status,
            })
        }
    }
    pub async fn fetch_registration_snapshot(cid: &str) -> Result<RegistrationSnapshot, String> {
        registration_snapshot_at(cid, &FinalizedChainView::connect().await?).await
    }
    /// 登录只读取命中机构资料，不装载该机构全部岗位、权限和任职。
    pub(crate) async fn login_institution_at(cid: &str, view: &FinalizedChainView) -> Result<(EntityPallet, Institution), String> {
        let parts = genesis::cid::number::parse_cid_number_parts_bytes(cid.as_bytes())
            .map_err(|_| "invalid institution CID")?;
        let mut found = None;
        for owner in [EntityPallet::Public, EntityPallet::Private] {
            if let Some(info) =
                value::<Institution>(view, &owner.pallet_name(&view.client.metadata())?, "Institutions", &[cid.as_bytes()])
                    .await?
            {
                if found.is_some() || info.institution_code != parts.institution {
                    return Err("institution identity is not unique".into());
                }
                found = Some((owner, info));
            }
        }
        let (owner, institution) = found.ok_or("institution missing")?;
        if !genesis::cid::code::is_unincorporated_code(&parts.institution)
            && (owner == EntityPallet::Private)
                != genesis::cid::code::is_private_legal_code(&parts.institution)
        {
            return Err("institution namespace mismatch".into());
        }
        Ok((owner, institution))
    }

    pub(crate) fn institution_login_name(info: &Institution) -> String {
        [&info.short_name, &info.short_name_zh, &info.short_name_en].into_iter()
            .filter_map(|raw| std::str::from_utf8(raw).ok()).map(str::trim)
            .find(|text| !text.is_empty()).unwrap_or("机构简称缺失").to_owned()
    }

    /// 派生系统管理员岗位仍使用所属Runtime的公开接口。
    pub(crate) async fn login_role_at(cid: &str, code: &[u8], owner: EntityPallet, view: &FinalizedChainView) -> Result<Role, String> {
        let role = if code == entitybase::roles::ROLE_CODE_SYSTEM_ADMINISTRATOR {
            let raw = view.rpc.state_call(entitybase::roles::SYSTEM_ADMINISTRATOR_API,
                Some(&cid.as_bytes().encode()), Some(view.block_hash)).await.map_err(|e| e.to_string())?;
            Option::<Role>::decode_all(&mut raw.as_slice()).map_err(|e| e.to_string())?
        } else {
            value::<Role>(view, &owner.pallet_name(&view.client.metadata())?, "InstitutionRoles", &[cid.as_bytes(), code]).await?
        }.ok_or("person assignment references a missing role")?;
        if role.cid_number != cid.as_bytes() || role.role_code != code || role.seats == 0 {
            return Err("person assignment role subject mismatch".into());
        }
        Ok(role)
    }

    pub async fn registration_snapshot_at(
        cid: &str,
        view: &FinalizedChainView,
    ) -> Result<RegistrationSnapshot, String> {
        let (owner, institution) = login_institution_at(cid, view).await?;
        let pallet = owner.pallet_name(&view.client.metadata())?;
        let mut roles = BTreeMap::new();
        let mut iter = view
            .storage()
            .iter(dynamic::storage(
                pallet.as_str(),
                "InstitutionRoles",
                vec![dynamic::Value::from_bytes(cid.as_bytes())],
            ))
            .await
            .map_err(|e| e.to_string())?;
        while let Some(row) = iter.next().await {
            let row = row.map_err(|e| e.to_string())?;
            let role = Role::decode_all(&mut row.value.encoded()).map_err(|e| e.to_string())?;
            if role.cid_number != cid.as_bytes()
                || role.seats == 0
                || roles.insert(role.role_code.clone(), role).is_some()
            {
                return Err("invalid institution role".into());
            }
        }
        // 该岗位随拥有此接口的 Runtime 生效。 / The role becomes active with the Runtime that defines this API.
        if view.client.metadata().runtime_api_trait_by_name("InstitutionApi").is_some() {
            let raw = view.rpc.state_call(
                entitybase::roles::SYSTEM_ADMINISTRATOR_API,
                Some(&cid.as_bytes().encode()),
                Some(view.block_hash),
            ).await.map_err(|e| e.to_string())?;
            let role = Option::<Role>::decode_all(&mut raw.as_slice()).map_err(|e| e.to_string())?
                .ok_or("missing system administrator role")?;
            if role.cid_number != cid.as_bytes()
                || role.role_code != entitybase::roles::ROLE_CODE_SYSTEM_ADMINISTRATOR
                || role.seats == 0
                || roles.insert(role.role_code.clone(), role).is_some()
            {
                return Err("invalid system administrator role".into());
            }
        }
        let mut permissions = Vec::new();
        let mut assignments = Vec::new();
        for role in roles.keys() {
            let perms = value::<Vec<Permission>>(
                view,
                pallet.as_str(),
                "InstitutionRolePermissions",
                &[cid.as_bytes(), role],
            )
            .await?
            .unwrap_or_default();
            if perms.iter().any(|p| {
                p.role_subject.cid_number != cid.as_bytes() || p.role_subject.role_code != *role
            }) {
                return Err("role permission subject mismatch".into());
            }
            let rows = value::<Vec<Assignment>>(
                view,
                pallet.as_str(),
                "InstitutionRoleAssignments",
                &[cid.as_bytes(), role],
            )
            .await?
            .unwrap_or_default();
            let mut seen = BTreeSet::new();
            if rows.iter().any(|a| {
                a.cid_number != cid.as_bytes()
                    || a.role_code != *role
                    || !person_allowed(&a.person_cid, owner)
                    || !seen.insert(a.person_cid.clone())
            }) {
                return Err("invalid or duplicate person assignment".into());
            }
            permissions.push((role.clone(), perms));
            assignments.push((role.clone(), rows));
        }
        let constant = view
            .client
            .constants()
            .at(&dynamic::constant(pallet.as_str(), "MaxRoleEntries"))
            .map_err(|e| e.to_string())?;
        let max_seats = u32::decode_all(&mut constant.encoded()).map_err(|e| e.to_string())?;
        Ok(RegistrationSnapshot {
            owner,
            block_hash: view.block_hash.0,
            block_number: view.block_number,
            current_day: view.current_day().await?,
            cid_number: cid.as_bytes().to_vec(),
            institution,
            roles,
            permissions,
            assignments,
            nonce: value(view, pallet.as_str(), "InstitutionRoleNonce", &[cid.as_bytes()])
                .await?
                .unwrap_or(0),
            threshold: value(
                view,
                pallet.as_str(),
                "InstitutionGovernanceThresholds",
                &[cid.as_bytes()],
            )
            .await?,
            max_seats,
        })
    }

    #[derive(Debug, Clone, Serialize)]
    #[serde(rename_all = "camelCase")]
    pub struct InstitutionAssignmentView {
        pub person_cid: String,
        pub account_id: String,
        pub family_name: String,
        pub given_name: String,
        pub role_code: String,
        pub role_name: String,
        pub term_required: bool,
        pub term_start: u32,
        pub term_end: u32,
        pub assignment_source: u8,
        pub assignment_source_label: String,
        pub assignment_source_ref: String,
    }
    pub(crate) async fn fetch_active_assignments_at(
        identity: &NodeInstitutionIdentity,
        view: &FinalizedChainView,
        signer: Option<&str>,
    ) -> Result<Vec<InstitutionAssignmentView>, String> {
        let snapshot = registration_snapshot_at(&identity.cid_number, view).await?;
        active_assignments_from_snapshot(identity, &snapshot, view, signer).await
    }

    pub(crate) async fn active_assignments_from_snapshot(
        identity: &NodeInstitutionIdentity,
        snapshot: &RegistrationSnapshot,
        view: &FinalizedChainView,
        signer: Option<&str>,
    ) -> Result<Vec<InstitutionAssignmentView>, String> {
        if !identity.entity_pallets.contains(&snapshot.owner) {
            return Err("assignment namespace mismatch".into());
        }
        let mut result = Vec::new();
        // 主、副钱包均用当前绑定解析为人员 CID；任职列表仍展示主账户。 / Resolve current main and backup wallets to the person CID; assignment rows still display the main account.
        let selected_person = if let Some(signer) = signer {
            let account =
                crate::authentication::login::parse_account_id_bytes(signer).ok_or("invalid signer")?;
            crate::chain_identity::read_active_cid_number_by_account_id_at(&view.storage(), account)
                .await?
        } else {
            None
        };
        if signer.is_some() && selected_person.is_none() {
            return Ok(result);
        }

        for (code, rows) in &snapshot.assignments {
            let role = &snapshot.roles[code];
            for a in rows
                .iter()
                .filter(|a| effective_for_person(role, a, snapshot.current_day, selected_person.as_deref()))
            {
                let person =
                    String::from_utf8(a.person_cid.clone()).map_err(|_| "person CID is not UTF-8")?;
                let Some(account) =
                    crate::chain_identity::read_active_cid_account_id_at(&view.storage(), &person)
                        .await?
                else {
                    continue;
                };
                let account_id = format!("0x{}", hex::encode(account));
                let (family_name, given_name) =
                    crate::chain_identity::read_candidate_name_at(&view.storage(), &person).await?;
                result.push(InstitutionAssignmentView {
                    person_cid: person,
                    account_id,
                    family_name,
                    given_name,
                    role_code: String::from_utf8(code.clone()).map_err(|_| "role code is not UTF-8")?,
                    role_name: String::from_utf8(role.role_name.clone())
                        .map_err(|_| "role name is not UTF-8")?,
                    term_required: role.term_required,
                    term_start: a.term_start,
                    term_end: a.term_end,
                    assignment_source: a.assignment_source.encode()[0],
                    assignment_source_label: source_label(a.assignment_source).into(),
                    assignment_source_ref: format!("0x{}", hex::encode(&a.assignment_source_ref)),
                });
            }
        }
        result.sort_by(|a, b| {
            a.role_code
                .cmp(&b.role_code)
                .then(a.person_cid.cmp(&b.person_cid))
        });
        Ok(result)
    }
    pub async fn fetch_active_assignments_onchain(
        identity: &NodeInstitutionIdentity,
    ) -> Result<Option<Vec<InstitutionAssignmentView>>, String> {
        Ok(Some(
            fetch_active_assignments_at(identity, &FinalizedChainView::connect().await?, None).await?,
        ))
    }
    pub async fn fetch_authorized_roles_at(
        identity: &NodeInstitutionIdentity,
        signer: &str,
        action: &entitybase::BusinessActionId<Vec<u8>>,
        block: [u8; 32],
    ) -> Result<Vec<InstitutionAssignmentView>, String> {
        let view = FinalizedChainView::connect_at(Some(block)).await?;
        let snapshot = registration_snapshot_at(&identity.cid_number, &view).await?;
        let assignments = fetch_active_assignments_at(identity, &view, Some(signer)).await?;
        Ok(assignments
            .into_iter()
            .filter(|a| {
                snapshot.permissions.iter().any(|(code, perms)| {
                    code == a.role_code.as_bytes()
                        && perms.iter().any(|p| {
                            p.business_action_id == *action
                                && p.operation == entitybase::RolePermissionOperation::Propose
                        })
                })
            })
            .collect())
    }
    pub async fn fetch_registry_commissioners_at(
        identity: &NodeInstitutionIdentity,
        signer: &str,
        block: [u8; 32],
    ) -> Result<Vec<InstitutionAssignmentView>, String> {
        let view = FinalizedChainView::connect_at(Some(block)).await?;
        let assignments = fetch_active_assignments_at(identity, &view, Some(signer)).await?;
        Ok(assignments.into_iter().filter(|assignment|
            entitybase::roles::is_registry_commissioner_role(
                identity.cid_number.as_bytes(), assignment.role_code.as_bytes(),
            )
        ).collect())
    }

    #[derive(Debug, Clone, Serialize)]
    #[serde(rename_all = "camelCase")]
    pub struct GovernanceRoleChoice {
        pub role_code: String,
        pub role_name: String,
    }

    #[derive(Debug, Clone, Serialize)]
    #[serde(rename_all = "camelCase")]
    pub struct GovernancePermission {
        pub module_tag: String,
        pub action_code: u32,
        pub operation: &'static str,
    }
    #[derive(Debug, Clone, Serialize)]
    #[serde(rename_all = "camelCase")]
    pub struct GovernanceAssignment {
        pub person_cid: String,
        pub term_start: u32,
        pub term_end: u32,
        pub active: bool,
        pub effective: bool,
        pub source_label: String,
        pub source_ref: String,
    }
    #[derive(Debug, Clone, Serialize)]
    #[serde(rename_all = "camelCase")]
    pub struct GovernanceRole {
        pub role_code: String,
        pub role_name: String,
        pub term_required: bool,
        pub seats: u32,
        pub active: bool,
        pub fixed: bool,
        pub assignment_locked: bool,
        pub catalog_only: bool,
        pub min_assignments: u32,
        pub max_assignments: u32,
        pub permissions: Vec<GovernancePermission>,
        pub assignments: Vec<GovernanceAssignment>,
    }
    #[derive(Debug, Clone, Serialize)]
    #[serde(rename_all = "camelCase")]
    pub struct GovernanceRepresentative {
        pub family_name: String,
        pub given_name: String,
        pub person_cid: String,
    }
    #[derive(Debug, Clone, Serialize)]
    #[serde(rename_all = "camelCase")]
    pub struct GovernanceState {
        pub cid_number: String,
        pub block_hash: String,
        pub block_number: u32,
        pub current_day: u32,
        pub module_tag: String,
        pub legal_role_code: String,
        pub max_seats: u32,
        pub minimum_administrators: usize,
        pub roles: Vec<GovernanceRole>,
        pub representative: Option<GovernanceRepresentative>,
        pub registration_state_hash: String,
        pub configuration_review: Option<ConfigurationReview>,
        pub presidential_review: Option<ConfigurationReview>,
        pub registry_appointment: bool,
        pub government_offices: Vec<serde_json::Value>,
        pub governance_threshold: Option<u32>,
        pub proposer_roles: Vec<GovernanceRoleChoice>,
    }
    #[derive(Debug, Clone, Serialize)]
    #[serde(rename_all = "camelCase")]
    pub struct ConfigurationReview {
        pub state_hash: String,
        pub signers: Vec<ConfigurationReviewer>,
    }

    #[derive(Debug, Clone, Serialize)]
    #[serde(rename_all = "camelCase")]
    pub struct ConfigurationReviewer {
        pub role_code: String,
        pub person_cid: String,
    }

    impl RegistrationSnapshot {
        pub fn governance_state(
            &self,
            assignments: &[InstitutionAssignmentView],
        ) -> Result<GovernanceState, String> {
            let mut roles = Vec::new();
            let code = self.institution.institution_code;
            for (key, role) in &self.roles {
                let bounds = entitybase::roles::member_composition_by_identity(
                    code,
                    &self.cid_number,
                )
                .filter(|spec| spec.role_code == key.as_slice())
                .map(|spec| (spec.min_members, spec.max_members))
                .or_else(|| {
                    entitybase::roles::fixed_role_assignment_bounds_by_identity(
                        code,
                        &self.cid_number,
                        key,
                    )
                });
                let legal = entitybase::roles::is_legal_representative_role(key);
                let commissioner = code == *b"CREG"
                    && key.as_slice() == entitybase::roles::ROLE_CODE_CITY_REGISTRY_COMMISSIONER;
                let federal_commissioner = self.cid_number == genesis::cid::country::country_zf::FEDERAL_REGISTRY_CID.as_bytes()
                    && key.as_slice() == entitybase::roles::ROLE_CODE_FEDERAL_REGISTRY_COMMISSIONER;
                let system_administrator = key.as_slice()
                    == entitybase::roles::ROLE_CODE_SYSTEM_ADMINISTRATOR;
                let perms = self
                    .permissions
                    .iter()
                    .find(|(r, _)| r == key)
                    .map(|(_, p)| p.as_slice())
                    .unwrap_or_default();
                roles.push(GovernanceRole {
                    role_code: String::from_utf8_lossy(key).into_owned(),
                    role_name: String::from_utf8_lossy(&role.role_name).into_owned(),
                    term_required: role.term_required,
                    seats: role.seats,
                    active: role.role_status == entitybase::InstitutionRoleStatus::Active,
                    fixed: entitybase::roles::is_fixed_role(&self.cid_number, key),
                    assignment_locked: legal || commissioner || federal_commissioner || system_administrator,
                    catalog_only: false,
                    min_assignments: bounds.map(|b| b.0).unwrap_or(0),
                    max_assignments: role.seats,
                    permissions: perms
                        .iter()
                        .map(|p| GovernancePermission {
                            module_tag: String::from_utf8_lossy(&p.business_action_id.module_tag)
                                .into_owned(),
                            action_code: p.business_action_id.action_code,
                            operation: match p.operation {
                                entitybase::RolePermissionOperation::Propose => "PROPOSE",
                                entitybase::RolePermissionOperation::Vote => "VOTE",
                            },
                        })
                        .collect(),
                    assignments: self
                        .assignments
                        .iter()
                        .find(|(r, _)| r == key)
                        .map(|(_, a)| {
                            a.iter()
                                .map(|a| GovernanceAssignment {
                                    person_cid: String::from_utf8_lossy(&a.person_cid).into_owned(),
                                    term_start: a.term_start,
                                    term_end: a.term_end,
                                    active: a.assignment_status
                                        == entitybase::InstitutionAssignmentStatus::Active,
                                    effective: effective(role, a, self.current_day),
                                    source_label: source_label(a.assignment_source).into(),
                                    source_ref: format!("0x{}", hex::encode(&a.assignment_source_ref)),
                                })
                                .collect()
                        })
                        .unwrap_or_default(),
                });
            }
            use entitybase::roles::{ROLE_CODE_CITY_REGISTRY_COMMISSIONER, ROLE_NAME_CITY_REGISTRY_COMMISSIONER};
            if code == *b"CREG" && !roles.iter().any(|role| role.role_code.as_bytes() == ROLE_CODE_CITY_REGISTRY_COMMISSIONER) {
                roles.push(GovernanceRole {
                    role_code: String::from_utf8_lossy(ROLE_CODE_CITY_REGISTRY_COMMISSIONER).into_owned(),
                    role_name: String::from_utf8_lossy(ROLE_NAME_CITY_REGISTRY_COMMISSIONER).into_owned(),
                    term_required: true, seats: self.max_seats, active: true, fixed: true, assignment_locked: true,
                    catalog_only: false,
                    min_assignments: 0, max_assignments: self.max_seats, permissions: vec![], assignments: vec![],
                });
            }
            let proposer_roles = assignments
                .iter()
                .filter(|a| {
                    roles.iter().any(|r| {
                        r.role_code == a.role_code
                            && r.permissions.iter().any(|p| {
                                p.module_tag.as_bytes() == self.module_tag()
                                    && p.action_code == 3
                                    && p.operation == "PROPOSE"
                            })
                    })
                })
                .map(|a| GovernanceRoleChoice {
                    role_code: a.role_code.clone(),
                    role_name: a.role_name.clone(),
                })
                .collect();
            Ok(GovernanceState {
                cid_number: String::from_utf8_lossy(&self.cid_number).into_owned(),
                block_hash: format!("0x{}", hex::encode(self.block_hash)),
                block_number: self.block_number,
                current_day: self.current_day,
                module_tag: String::from_utf8_lossy(self.module_tag()).into_owned(),
                legal_role_code: "LR".into(),
                max_seats: self.max_seats,
                minimum_administrators: entitybase::roles::MIN_CONFIGURATION_ADMINISTRATORS,
                roles,
                representative: self.institution.legal_representative.as_ref().map(|r| {
                    GovernanceRepresentative {
                        family_name: String::from_utf8_lossy(&r.family_name).into_owned(),
                        given_name: String::from_utf8_lossy(&r.given_name).into_owned(),
                        person_cid: String::from_utf8_lossy(&r.person_cid).into_owned(),
                    }
                }),
                registration_state_hash: format!("0x{}", hex::encode(self.state_hash())),
                configuration_review: None,
                presidential_review: None,
                registry_appointment: false,
                government_offices: Vec::new(),
                governance_threshold: self.threshold,
                proposer_roles,
            })
        }
    }
    pub async fn fetch_governance_state(
        identity: &NodeInstitutionIdentity,
    ) -> Result<GovernanceState, String> {
        let view = FinalizedChainView::connect().await?;
        let snapshot = registration_snapshot_at(&identity.cid_number, &view).await?;
        let mut state = snapshot.governance_state(&[])?;
        append_fixed_role_catalog(&identity.cid_number, &view, &mut state).await?;
        state.configuration_review = configuration_review_at(&identity.cid_number, &view).await?;
        Ok(state)
    }

    pub(super) async fn append_fixed_role_catalog(
        cid: &str,
        view: &FinalizedChainView,
        state: &mut GovernanceState,
    ) -> Result<(), String> {
        let metadata = view.client.metadata();
        if metadata.runtime_api_trait_by_name("InstitutionApi")
            .and_then(|api| api.method_by_name("fixed_role_catalog")).is_none() {
            return Ok(());
        }
        let raw = view.rpc.state_call(
            "InstitutionApi_fixed_role_catalog",
            Some(&cid.as_bytes().encode()),
            Some(view.block_hash),
        ).await.map_err(|error| error.to_string())?;
        let catalog = Option::<Vec<(Vec<u8>, Vec<u8>, u32, u32)>>::decode_all(&mut raw.as_slice())
            .map_err(|error| error.to_string())?.ok_or("missing institution fixed role catalog")?;
        for (role_code, role_name, min_assignments, max_assignments) in catalog {
            let role_code = String::from_utf8(role_code).map_err(|error| error.to_string())?;
            let role_name = String::from_utf8(role_name).map_err(|error| error.to_string())?;
            if let Some(role) = state.roles.iter_mut().find(|role| role.role_code == role_code) {
                role.role_name = role_name;
                role.fixed = true;
                role.min_assignments = min_assignments;
                role.max_assignments = max_assignments;
                continue;
            }
            // 目录中的空岗不加入已写入链上的治理状态摘要。 / Vacant catalog roles do not alter the stored governance state hash.
            let account_administrator = role_code == "ACCOUNT_ADMINISTRATOR";
            state.roles.push(GovernanceRole {
                role_code, role_name, term_required: false, seats: max_assignments, active: true,
                fixed: true, assignment_locked: !account_administrator, catalog_only: !account_administrator, min_assignments, max_assignments,
                permissions: Vec::new(), assignments: Vec::new(),
            });
        }
        Ok(())
    }

    pub(super) async fn government_office_status(
        cid: &str, view: &FinalizedChainView,
    ) -> Result<Vec<serde_json::Value>, String> {
        use entitybase::institution_governance::{GovernmentOfficeProcedure, GovernmentOfficeStatus};
        let metadata = view.client.metadata();
        if metadata.runtime_api_trait_by_name("InstitutionApi")
            .and_then(|api| api.method_by_name("government_office_status")).is_none() {
            return Ok(Vec::new());
        }
        let raw = view.rpc.state_call(
            "InstitutionApi_government_office_status", Some(&cid.as_bytes().encode()), Some(view.block_hash),
        ).await.map_err(|error| error.to_string())?;
        let offices = Vec::<GovernmentOfficeStatus>::decode_all(&mut raw.as_slice())
            .map_err(|error| error.to_string())?;
        Ok(offices.into_iter().map(|office| {
            let pending = office.pending.map(|change| serde_json::json!({
                "previous": change.previous.map(|cid| String::from_utf8_lossy(&cid).into_owned()),
                "member": change.member.map(|member| serde_json::json!({
                    "personCid": String::from_utf8_lossy(&member.person),
                    "termStart": member.term_start,
                    "termEnd": member.term_end,
                })),
            }));
            serde_json::json!({
                "roleCode": String::from_utf8_lossy(&office.role),
                "procedure": match office.procedure {
                    GovernmentOfficeProcedure::Direct => "direct",
                    GovernmentOfficeProcedure::Nomination => "nomination",
                    GovernmentOfficeProcedure::Legislature => "legislature",
                },
                "regularRejections": office.regular_rejections,
                "majorRejections": office.major_rejections,
                "voteId": office.vote.map(|id| id.to_string()),
                "pending": pending,
                "approved": office.approved,
            })
        }).collect())
    }

    pub async fn configuration_review_at(
        cid: &str,
        view: &FinalizedChainView,
    ) -> Result<Option<ConfigurationReview>, String> {
        let Some(state) = configuration_state_at(cid, view).await? else { return Ok(None) };
        configuration_review(state).map(Some)
    }

    pub(crate) async fn configuration_state_at(
        cid: &str, view: &FinalizedChainView,
    ) -> Result<Option<entitybase::institution_governance::ConfigurationState>, String> {
        let metadata = view.client.metadata();
        let supported = metadata.runtime_api_trait_by_name("InstitutionApi")
            .and_then(|api| api.method_by_name("configuration_state"))
            .is_some();
        if !supported {
            return Ok(None);
        }
        let raw = view.rpc.state_call(
            "InstitutionApi_configuration_state",
            Some(&cid.as_bytes().encode()),
            Some(view.block_hash),
        ).await.map_err(|error| error.to_string())?;
        decode_configuration_state(&raw).map(Some)
    }

    fn decode_configuration_state(mut raw: &[u8]) -> Result<entitybase::institution_governance::ConfigurationState, String> {
        Option::<entitybase::institution_governance::ConfigurationState>::decode_all(&mut raw)
            .map_err(|error| error.to_string())?.ok_or("missing institution configuration state".into())
    }

    #[cfg(test)]
    fn decode_configuration_review(raw: &[u8]) -> Result<ConfigurationReview, String> {
        configuration_review(decode_configuration_state(raw)?)
    }

    pub(super) fn configuration_review(state: entitybase::institution_governance::ConfigurationState) -> Result<ConfigurationReview, String> {
        let signers = state.signers.into_iter().map(|signer| {
            Ok(ConfigurationReviewer {
                role_code: String::from_utf8(signer.role).map_err(|error| error.to_string())?,
                person_cid: String::from_utf8(signer.person).map_err(|error| error.to_string())?,
            })
        }).collect::<Result<Vec<_>, String>>()?;
        Ok(ConfigurationReview { state_hash: format!("0x{}", hex::encode(state.hash)), signers })
    }
    #[cfg(test)]
    mod scale_contract_tests {
        orgs_tests!(institutions_roles_scale_contract_tests);
    }
}
mod service {
    //! 校验机构账户名称、主体唯一性及法定代表人的行政范围。 / Verify the account name of the institution, the uniqueness of the subject and the administrative scope of the legal representative.

    use crate::cid::code;
    use crate::cid::{validate_cid_number_format, AdminLevel};
    use crate::institutions::Institution;
    use genesis::accounts::is_forbidden_account_name;

    // 保留名字面单源 = genesis::accounts::RESERVED_NAME_*_STR。 / Reserve the name surface single source = genesis::accounts::RESERVED_NAME_*_STR.
    pub const ACCOUNT_NAME_MAIN: &str = genesis::accounts::RESERVED_NAME_MAIN_STR;

    pub const MAX_ACCOUNT_NAME_CHARS: usize = 30;
    pub const MAX_ACCOUNT_NAME_BYTES: usize = 128;
    pub const MAX_INSTITUTION_NAME_BYTES: usize = 128;
    pub const MAX_PERSON_NAME_CHARS: usize = 30;
    pub const MAX_PERSON_NAME_BYTES: usize = 128;
    pub const MAX_LEGAL_REP_PHOTO_BYTES: u64 = 5 * 1024 * 1024;

    pub struct LegalRepresentativeFields {
        pub family_name: String,
        pub given_name: String,
        pub cid_number: String,
        pub photo_path: String,
        pub photo_name: String,
        pub photo_mime: String,
        pub photo_size: u64,
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub enum LegalRepresentativeCitizenScope {
        Nationwide,
        Province {
            province_code: String,
        },
        City {
            province_code: String,
            city_code: String,
        },
    }

    impl LegalRepresentativeCitizenScope {
        pub fn province_code(&self) -> Option<&str> {
            match self {
                Self::Nationwide => None,
                Self::Province { province_code } | Self::City { province_code, .. } => {
                    Some(province_code.as_str())
                }
            }
        }

        pub fn city_code(&self) -> Option<&str> {
            match self {
                Self::City { city_code, .. } => Some(city_code.as_str()),
                Self::Nationwide | Self::Province { .. } => None,
            }
        }

        pub fn legal_representative_error_message(&self) -> &'static str {
            match self {
                Self::Nationwide => "法定代表人身份ID必须选择正常状态公民",
                Self::Province { .. } => "该机构法定代表人必须是本省正常状态公民",
                Self::City { .. } => "该机构法定代表人必须是本市正常状态公民",
            }
        }
    }

    fn local_public_scope(province_code: &str, city_code: &str) -> LegalRepresentativeCitizenScope {
        let province_code = province_code.trim().to_string();
        let city_code = city_code.trim().to_string();
        if city_code.is_empty() || city_code == "000" {
            LegalRepresentativeCitizenScope::Province { province_code }
        } else {
            LegalRepresentativeCitizenScope::City {
                province_code,
                city_code,
            }
        }
    }

    fn public_org_scope(
        institution_code: &str,
        province_code: &str,
        city_code: &str,
    ) -> LegalRepresentativeCitizenScope {
        match code::institution_code_from_str(institution_code).and_then(|c| code::admin_level(&c)) {
            Some(AdminLevel::National) => LegalRepresentativeCitizenScope::Nationwide,
            Some(AdminLevel::Province) => LegalRepresentativeCitizenScope::Province {
                province_code: province_code.trim().to_string(),
            },
            // 市级、镇级、无层级公权机构都按落位省市收口;若没有市码则按省级处理。 / Municipal, township and non-level public authorities are closed according to the province and city; if there is no city code, it will be handled according to the provincial level.
            Some(AdminLevel::City) | Some(AdminLevel::Town) | None => {
                local_public_scope(province_code, city_code)
            }
        }
    }

    pub fn resolve_legal_representative_scope_for_codes(
        institution_code: &str,
        _education_type: Option<&str>,
        province_code: &str,
        city_code: &str,
        parent: Option<&Institution>,
    ) -> LegalRepresentativeCitizenScope {
        let parsed_institution_code = code::institution_code_from_str(institution_code);
        let is_public_legal = parsed_institution_code.is_some_and(|c| code::is_public_legal_code(&c));
        let is_unincorporated =
            parsed_institution_code.is_some_and(|c| code::is_unincorporated_code(&c));
        if is_public_legal {
            return public_org_scope(institution_code, province_code, city_code);
        }

        let parent_is_public_legal_person = parent
            .map(|parent| {
                code::institution_code_from_str(parent.institution_code.as_str())
                    .is_some_and(|c| code::is_public_legal_code(&c))
            })
            .unwrap_or(false);
        if is_unincorporated && parent_is_public_legal_person {
            return local_public_scope(province_code, city_code);
        }

        // 私法人、私法人学校、挂靠私法人的非法人学校/机构都允许全国正常公民担任法定代表人。 / Private legal persons, private legal schools, and non-incorporated schools/institutions dependent on private legal persons all allow normal citizens across the country to serve as legal representatives.
        LegalRepresentativeCitizenScope::Nationwide
    }

    pub fn resolve_legal_representative_scope_for_institution(
        inst: &Institution,
        parent: Option<&Institution>,
    ) -> LegalRepresentativeCitizenScope {
        resolve_legal_representative_scope_for_codes(
            inst.institution_code.as_str(),
            inst.education_type.as_deref(),
            inst.province_code.as_str(),
            inst.city_code.as_str(),
            parent,
        )
    }

    pub fn is_protocol_account_name(account_name: &str) -> bool {
        genesis::accounts::institution_protocol_kind_by_name(account_name.as_bytes()).is_some()
    }

    /// 机构账户分类标签，与 Node/CitizenApp/CitizenWallet 的展示协议一致。 / The institutional account classification label is consistent with the display agreement of Node/CitizenApp/CitizenWallet.
    pub fn institution_account_kind_label(
        cid_number: &str,
        account_name: &str,
        account_id: &[u8; 32],
    ) -> Option<&'static str> {
        if genesis::accounts::is_institution_pay_account(
            cid_number.as_bytes(), account_id, genesis::core_const::CC58_FORMAT,
        ) {
            return Some("pay");
        }
        let kind = genesis::accounts::institution_kind_by_name(
            cid_number.as_bytes(),
            account_name.as_bytes(),
        )?;
        Some(match kind.institution_protocol_kind() {
            Some(genesis::accounts::InstitutionProtocolAccountKind::Main) => "main",
            Some(genesis::accounts::InstitutionProtocolAccountKind::Pay) => "pay",
            Some(genesis::accounts::InstitutionProtocolAccountKind::Stake) => "stake",
            Some(genesis::accounts::InstitutionProtocolAccountKind::SafetyFund) => {
                "safety_fund"
            }
            Some(genesis::accounts::InstitutionProtocolAccountKind::He) => "he",
            Some(genesis::accounts::InstitutionProtocolAccountKind::Clearing) => "clearing",
            Some(
                genesis::accounts::InstitutionProtocolAccountKind::FederalCitizenSecurityFund,
            ) => "federal_citizen_security_fund",
            None => "named",
        })
    }

    /// 机构 / 账户 service 层错误。 / Institution / account service layer error.
    #[derive(Debug, Clone)]
    pub enum ServiceError {
        BadInput(&'static str),
        // NotFound/Conflict 是 service_error_to_response 的 HTTP 映射完备性槽位(404/409); / NotFound/Conflict is the HTTP mapping complete slot of service_error_to_response (404/409);
        // 当前 service 函数只产 BadInput,但映射函数按语义列举全部变体,删变体会破坏映射。 / At present, the service function only produces BadInput, but the mapping function lists all the variants by semantics, and deleting the variant will destroy the mapping.
        #[allow(dead_code)]
        NotFound(&'static str),
        #[allow(dead_code)]
        Conflict(&'static str),
    }

    impl ServiceError {
        pub fn message(&self) -> &'static str {
            match self {
                Self::BadInput(m) | Self::NotFound(m) | Self::Conflict(m) => m,
            }
        }
    }

    /// 校验机构全称格式。 / The full name format of the verification institution.
    pub fn validate_full_name(full_name: &str) -> Result<String, ServiceError> {
        let trimmed = full_name.trim();
        if trimmed.is_empty() {
            return Err(ServiceError::BadInput("full_name is required"));
        }
        if trimmed.len() > MAX_INSTITUTION_NAME_BYTES {
            return Err(ServiceError::BadInput(
                "full_name too long (max 128 bytes)",
            ));
        }
        if trimmed.chars().any(char::is_control) {
            return Err(ServiceError::BadInput("institution name contains control characters"));
        }
        Ok(trimmed.to_string())
    }

    pub fn validate_legal_representative_required(
        family_name: Option<&str>,
        given_name: Option<&str>,
        cid_number: Option<&str>,
        photo_path: Option<&str>,
        photo_name: Option<&str>,
        photo_mime: Option<&str>,
        photo_size: Option<u64>,
    ) -> Result<LegalRepresentativeFields, ServiceError> {
        let family_name = family_name
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .ok_or(ServiceError::BadInput("法定代表人姓不能为空"))?;
        if family_name.chars().count() > MAX_PERSON_NAME_CHARS
            || family_name.len() > MAX_PERSON_NAME_BYTES
        {
            return Err(ServiceError::BadInput("法定代表人姓过长"));
        }
        let given_name = given_name
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .ok_or(ServiceError::BadInput("法定代表人名不能为空"))?;
        if given_name.chars().count() > MAX_PERSON_NAME_CHARS
            || given_name.len() > MAX_PERSON_NAME_BYTES
        {
            return Err(ServiceError::BadInput("法定代表人名过长"));
        }
        let cid_number = cid_number
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .ok_or(ServiceError::BadInput("法定代表人身份ID不能为空"))?;
        let cid_number = validate_cid_number_format(cid_number)
            .map_err(|_| ServiceError::BadInput("法定代表人身份ID格式错误"))?;
        let photo_path = photo_path
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .ok_or(ServiceError::BadInput("法定代表人证件照不能为空"))?;
        if !super::photos::valid_photo_path(photo_path) {
            return Err(ServiceError::BadInput("请重新上传法定代表人证件照"));
        }
        let photo_name = photo_name
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .ok_or(ServiceError::BadInput("法定代表人证件照文件名不能为空"))?;
        let photo_mime = photo_mime
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .ok_or(ServiceError::BadInput("法定代表人证件照类型不能为空"))?;
        if !matches!(photo_mime, "image/jpeg" | "image/png" | "image/webp") {
            return Err(ServiceError::BadInput(
                "法定代表人证件照只支持 JPEG/PNG/WebP",
            ));
        }
        let photo_size = photo_size
            .filter(|v| *v > 0 && *v <= MAX_LEGAL_REP_PHOTO_BYTES)
            .ok_or(ServiceError::BadInput("法定代表人证件照大小非法"))?;
        Ok(LegalRepresentativeFields {
            family_name: family_name.to_string(),
            given_name: given_name.to_string(),
            cid_number,
            photo_path: photo_path.to_string(),
            photo_name: photo_name.to_string(),
            photo_mime: photo_mime.to_string(),
            photo_size,
        })
    }

    /// 校验账户名称格式。 / Check the account name format.
    pub fn validate_account_name(name: &str) -> Result<String, ServiceError> {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return Err(ServiceError::BadInput("account_name is required"));
        }
        if trimmed.chars().count() > MAX_ACCOUNT_NAME_CHARS {
            return Err(ServiceError::BadInput(
                "account_name too long (max 30 chars)",
            ));
        }
        if trimmed.len() > MAX_ACCOUNT_NAME_BYTES {
            return Err(ServiceError::BadInput(
                "account_name too long (max 128 bytes)",
            ));
        }
        // 制度专属保留名(永久质押/安全基金/两和基金)禁止注册为自定义账户名, / Protocol-reserved names for permanent staking, the safety fund, and the Reconciliation Fund cannot be registered as custom account names,
        // 与链端 genesis::accounts::is_forbidden_account_name 单一权威源一致。 / Consistent with the chain-end genesis::accounts::is_forbidden_account_name single authority source.
        if is_forbidden_account_name(trimmed.as_bytes()) {
            return Err(ServiceError::BadInput(
                "account_name 命中制度专属保留名(永久质押/安全基金/两和基金)",
            ));
        }
        Ok(trimmed.to_string())
    }

    #[cfg(test)]
    mod tests {
        orgs_tests!(institutions_subjects_service);
    }
}
mod subjects {
    //! 处理主体查询、资料与照片更新，并统一可见性校验和错误响应。 / Handle the main query, data and photo updates, and unify the visibility checksum error response.

    use onpsql::db::SqlConnection;
    use axum::{
        extract::{Multipart, Path, State},
        http::{HeaderMap, StatusCode},
        response::IntoResponse,
        Json,
    };
    use serde::Serialize;

    use super::model::InstitutionNamesInput;
    use super::{build_chain_sign_output, InstitutionChainSignRequest, PrepareInstitutionChainOutput};
    use super::unincorporated_org;
    use crate::authentication::actions::require_admin_security_grant;
    use crate::authentication::login::require_admin_any;
    use crate::authentication::operation_auth::AdminActionType;
    use crate::authorization::get_visible_scope;
    use crate::institutions::{
        InstitutionDetailOutput, ParentInstitutionRow, UpdateInstitutionInput,
    };
    use crate::*;

    pub async fn check_full_name(
        State(state): State<AppState>,
        headers: HeaderMap,
        axum::extract::Query(params): axum::extract::Query<CheckNameQuery>,
    ) -> impl IntoResponse {
        let ctx = match require_admin_any(&state, &headers) {
            Ok(v) => v,
            Err(resp) => return resp,
        };
        if let Err(resp) = crate::authorization::rules::ensure_registry_admin(&ctx) {
            return resp;
        }
        let full_name = params.full_name.trim().to_string();
        if full_name.is_empty() {
            return api_error(StatusCode::BAD_REQUEST, 1001, "full_name is required");
        }
        // 公法人/公权机构走"同市同全称"查重;私权机构仍全国查重。 / Public legal persons/public authorities go to the "same city and the same full name" to check the weight; private rights institutions are still checked nationwide.
        let is_public_legal = params.subject_property.as_deref().map(str::trim) == Some("G");
        let city = params.city_name.as_deref().unwrap_or("").trim().to_string();
        let exists = if is_public_legal {
            if city.is_empty() {
                return api_error(StatusCode::BAD_REQUEST, 1001, "公权机构查重需要 city 参数");
            }
            // 公权机构"同市同全称"查重:行政区单源 china.sqlite,按 province_code + city_code 比对 / Public authority institutions "the same city and the same full name" weight check: administrative district single source china.sqlite, compare by province_code + city_code
            // (subjects 不再存地名,名称仅在展示层派生)。省级作用域取自当前管理员会话。 / (Subjects no longer store place names, and names are only derived from the display layer). The provincial scope is taken from the current administrator session.
            let province_name = match ctx.scope_province_name.as_deref().map(str::trim) {
                Some(p) if !p.is_empty() => p.to_string(),
                _ => return api_error(StatusCode::BAD_REQUEST, 1001, "公权机构查重需要省级作用域"),
            };
            let province_code = match crate::cid::china::province_code_by_name(&province_name) {
                Some(code) => code.to_string(),
                None => {
                    return api_error(
                        StatusCode::BAD_REQUEST,
                        1001,
                        "省级作用域无法解析为行政区编码",
                    );
                }
            };
            let city_code = match crate::cid::china::city_code_by_name(&province_name, &city) {
                Some(code) => code.to_string(),
                None => {
                    return api_error(
                        StatusCode::BAD_REQUEST,
                        1001,
                        "city 参数无法解析为行政区编码",
                    );
                }
            };
            let full_name = full_name.clone();
            match state.db.with_client(move |conn| {
                let row = conn
                    .read_one(
                        onpsql::db::sql::institutions::CHECK_FULL_NAME_SELECT,
                        &[&full_name, &province_code, &city_code],
                    )
                    .map_err(|e| format!("query city name conflict failed: {e}"))?;
                Ok(row.get(0))
            }) {
                Ok(v) => v,
                Err(err) => {
                    let message = format!("query institution name failed: {err}");
                    return api_error(StatusCode::INTERNAL_SERVER_ERROR, 5001, message.as_str());
                }
            }
        } else {
            match state
                .db
                .full_name_exists(&full_name, None, None, None)
            {
                Ok(v) => v,
                Err(err) => {
                    let message = format!("query institution name failed: {err}");
                    return api_error(StatusCode::INTERNAL_SERVER_ERROR, 5001, message.as_str());
                }
            }
        };
        Json(ApiResponse {
            code: 0,
            message: "ok".to_string(),
            data: CheckNameResult { exists },
        })
        .into_response()
    }

    #[derive(Debug, serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    #[serde(rename_all = "camelCase")]
    pub struct CheckNameQuery {
        pub full_name: String,
        /// 主体属性:G 公法人机构走"同市同全称"查重。 / Main attribute: G public and legal persons go to "the same city and the same full name" to check the weight.
        pub subject_property: Option<String>,
        pub city_name: Option<String>,
    }

    #[derive(Debug, Serialize)]
    #[serde(rename_all = "camelCase")]
    struct CheckNameResult {
        exists: bool,
    }

    pub async fn upload_legal_representative_photo(
        State(state): State<AppState>,
        headers: HeaderMap,
        mut multipart: Multipart,
    ) -> impl IntoResponse {
        let ctx = match require_admin_any(&state, &headers) {
            Ok(ctx) => ctx,
            Err(resp) => return resp,
        };
        let mut upload = None;
        loop {
            let field = match multipart.next_field().await {
                Ok(Some(field)) => field,
                Ok(None) => break,
                Err(err) => return api_error(err.status(), 1001, "读取证件照失败"),
            };
            if field.name().unwrap_or("") != "file" {
                continue;
            }
            if upload.is_some() {
                return api_error(StatusCode::BAD_REQUEST, 1001, "一次只能上传一张证件照");
            }
            let name = field.file_name().unwrap_or("").trim().to_string();
            let mime = field.content_type().unwrap_or("").to_string();
            if name.is_empty() {
                return api_error(StatusCode::BAD_REQUEST, 1001, "file name is required");
            }
            if !matches!(mime.as_str(), "image/jpeg" | "image/png" | "image/webp") {
                return api_error(StatusCode::BAD_REQUEST, 1001, "证件照只支持 JPEG/PNG/WebP");
            }
            let bytes = match field.bytes().await {
                Ok(bytes) => bytes,
                Err(err) => return api_error(err.status(), 1001, "读取证件照失败"),
            };
            if bytes.is_empty() {
                return api_error(StatusCode::BAD_REQUEST, 1001, "file is empty");
            }
            if bytes.len() > super::service::MAX_LEGAL_REP_PHOTO_BYTES as usize {
                return api_error(StatusCode::PAYLOAD_TOO_LARGE, 1001, "证件照不能超过 5MB");
            }
            upload = Some((name, mime, bytes.to_vec()));
        }
        let Some((name, mime, bytes)) = upload else {
            return api_error(StatusCode::BAD_REQUEST, 1001, "file is required");
        };
        if let Err(resp) = crate::authorization::rules::ensure_registry_admin(&ctx) {
            return resp;
        }
        if let Err(resp) =
            crate::authentication::passkey::require_passkey_assertion(&state, &headers, &ctx.account_id)
        {
            return resp;
        }
        match state
            .db
            .insert_legal_representative_photo(name, mime, bytes, ctx.account_id.clone())
        {
            Ok(photo) => Json(ApiResponse {
                code: 0,
                message: "ok".into(),
                data: photo,
            })
            .into_response(),
            Err(err) => {
                tracing::error!(error = %err, "save legal representative photo failed");
                api_error(StatusCode::INTERNAL_SERVER_ERROR, 1004, "证件照保存失败")
            }
        }
    }

    pub(crate) async fn read_legal_representative_photo(
        State(state): State<AppState>,
        headers: HeaderMap,
        Path(photo_id): Path<String>,
    ) -> impl IntoResponse {
        let ctx = match require_admin_any(&state, &headers) {
            Ok(ctx) => ctx,
            Err(resp) => return resp,
        };
        let path = format!("{}{photo_id}", super::photos::PHOTO_URL_PREFIX);
        if !super::photos::valid_photo_path(&path) {
            return api_error(StatusCode::NOT_FOUND, 1004, "photo not found");
        }
        let photo = match state.db.read_legal_representative_photo(path.clone()) {
            Ok(Some(photo)) => photo,
            Ok(None) => return api_error(StatusCode::NOT_FOUND, 1004, "photo not found"),
            Err(err) => {
                tracing::error!(error = %err, "read legal representative photo failed");
                return api_error(StatusCode::INTERNAL_SERVER_ERROR, 1004, "证件照读取失败");
            }
        };
        if ctx.private_application
            && photo.institution_cid_number.as_deref() != Some(ctx.institution_cid_number.as_str())
        {
            return api_error(StatusCode::FORBIDDEN, 1003, "工作台仅可读取本机构证件照");
        }
        if let Some(cid) = &photo.institution_cid_number {
            let inst = match state.db.get_institution_with_accounts(cid) {
                Ok(Some((inst, _))) => inst,
                Ok(None) => return api_error(StatusCode::NOT_FOUND, 1004, "institution not found"),
                Err(_) => return api_error(StatusCode::INTERNAL_SERVER_ERROR, 1004, "机构读取失败"),
            };
            let scope = get_visible_scope(&ctx);
            if inst.photo_path.as_deref() != Some(path.as_str())
                || !scope.includes_institution(
                    &inst.cid_number,
                    &inst.province_name,
                    &inst.city_name,
                    &inst.town_name,
                )
            {
                return api_error(StatusCode::FORBIDDEN, 1003, "out of admin scope");
            }
        } else if photo.uploader_account_id != ctx.account_id {
            return api_error(
                StatusCode::FORBIDDEN,
                1003,
                "photo belongs to another uploader",
            );
        }
        (
            [
                (axum::http::header::CONTENT_TYPE, photo.mime_type.as_str()),
                (axum::http::header::CACHE_CONTROL, "private, no-store"),
                (axum::http::header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
            ],
            photo.content,
        )
            .into_response()
    }

    pub(crate) const PURPOSE_INSTITUTION_NAMES: &str = "institution_names";

    fn valid_institution_names(names: &[Vec<u8>; 6]) -> bool {
        use entitybase::registration::{valid_names, INSTITUTION_NAME_MAX_BYTES};
        names.iter().all(|name| name.len() <= INSTITUTION_NAME_MAX_BYTES as usize)
            && valid_names(names.each_ref().map(Vec::as_slice))
    }

    #[cfg(test)]
    #[test]
    fn all_six_chain_names_must_fit_the_runtime_bound() {
        let mut names = [b"Fixture".to_vec(), b"Short".to_vec(), "机构全称".as_bytes().to_vec(),
            "简称".as_bytes().to_vec(), b"Fixture English".to_vec(), b"FE".to_vec()];
        assert!(valid_institution_names(&names));
        names[5] = vec![b'a'; entitybase::registration::INSTITUTION_NAME_MAX_BYTES as usize + 1];
        assert!(!valid_institution_names(&names));
        names[5].clear();
        assert!(!valid_institution_names(&names));
    }

    fn names_actor(ctx: &crate::authentication::login::AdminAuthContext) -> Result<&str, axum::response::Response> {
        ctx.roles.iter().find(|role| entitybase::roles::is_registry_commissioner_role(
            ctx.institution_cid_number.as_bytes(), role.code.as_bytes(),
        )).map(|role| role.code.as_str()).ok_or_else(|| api_error(StatusCode::FORBIDDEN, 1003, "机构名称由登记局在任专员维护"))
    }

    pub(crate) async fn recheck_names_update(
        ctx: &crate::authentication::login::AdminAuthContext, call: &[u8],
    ) -> Result<(), axum::response::Response> {
        use codec::DecodeAll;
        if !matches!(call.get(..2), Some([30 | 31, 1])) {
            return Err(api_error(StatusCode::BAD_REQUEST, 1001, "机构名称调用无效"));
        }
        let (cid, names, actor, role) = <(Vec<u8>, [Vec<u8>; 6], Vec<u8>, Vec<u8>)>::decode_all(&mut &call[2..])
            .map_err(|_| api_error(StatusCode::BAD_REQUEST, 1001, "机构名称交易无效"))?;
        if actor != ctx.institution_cid_number.as_bytes() || role != names_actor(ctx)?.as_bytes()
            || !valid_institution_names(&names) {
            return Err(api_error(StatusCode::FORBIDDEN, 1003, "机构名称或办理岗位无效"));
        }
        let cid = core::str::from_utf8(&cid).map_err(|_| api_error(StatusCode::BAD_REQUEST, 1001, "机构 CID 无效"))?;
        crate::chain_runtime::require_institution_registrar(ctx, cid, None).await
    }

    pub(crate) async fn prepare_institution_names(
        State(state): State<AppState>, headers: HeaderMap, Path(cid): Path<String>,
        Json(input): Json<InstitutionNamesInput>,
    ) -> Result<Json<ApiResponse<PrepareInstitutionChainOutput>>, axum::response::Response> {
        use codec::Encode;
        let ctx = require_admin_any(&state, &headers)?;
        let role = names_actor(&ctx)?;
        crate::chain_runtime::require_institution_registrar(&ctx, &cid, None).await?;
        let target = crate::chain_runtime::read_institution_directory_entry(&cid).await
            .map_err(|_| api_error(StatusCode::BAD_GATEWAY, 5002, "链上机构资料查询失败"))?
            .ok_or_else(|| api_error(StatusCode::NOT_FOUND, 1004, "机构不存在"))?;
        let names = input.names.map(|name| name.trim().as_bytes().to_vec());
        let pallet = if target.is_private { 31 } else { 30 };
        if !valid_institution_names(&names) {
            return Err(api_error(StatusCode::BAD_REQUEST, 1001, "机构名称六项均须填写有效值"));
        }
        let mut call_data = vec![pallet, 1];
        call_data.extend((cid.as_bytes(), names, ctx.institution_cid_number.as_bytes(), role.as_bytes()).encode());
        let passkey = crate::authentication::passkey::require_passkey_assertion(&state, &headers, &ctx.account_id)?;
        let output = build_chain_sign_output(&state, InstitutionChainSignRequest {
            account_id: &ctx.account_id, cid_number: &cid, purpose: PURPOSE_INSTITUTION_NAMES,
            call_data, chain_action: super::chain_action_code(pallet, 1),
            context: serde_json::json!({"cid_number": cid, "actor_cid_number": ctx.institution_cid_number, "actor_role_code": role}),
        }, &passkey).await?;
        Ok(Json(ApiResponse { code: 0, message: "ok".into(), data: output }))
    }

    pub(crate) async fn update_institution(
        State(state): State<AppState>,
        headers: HeaderMap,
        Path(cid_number): Path<String>,
        Json(input): Json<UpdateInstitutionInput>,
    ) -> impl IntoResponse {
        let ctx = match require_admin_any(&state, &headers) {
            Ok(v) => v,
            Err(resp) => return resp,
        };
        if let Err(resp) = crate::chain_runtime::require_institution_registrar(&ctx, &cid_number, None).await {
            return resp;
        }
        if let Err(resp) = require_admin_security_grant(
            &state,
            &headers,
            &ctx,
            AdminActionType::InstitutionUpdate,
            cid_number.as_str(),
            None,
        ) {
            return resp;
        }
        let Some((existing, _accounts)) = (match state.db.get_institution_with_accounts(&cid_number)
        {
            Ok(v) => v,
            Err(err) => {
                let message = format!("query institution failed: {err}");
                return api_error(StatusCode::INTERNAL_SERVER_ERROR, 5001, message.as_str());
            }
        }) else {
            return api_error(StatusCode::NOT_FOUND, 1004, "institution not found");
        };
        let old_full_name = existing.full_name.clone().unwrap_or_default();
        let old_parent_cid_number = existing.parent_cid_number.clone().unwrap_or_default();
        let scope = get_visible_scope(&ctx);
        if !scope.includes_institution(
            &existing.cid_number,
            &existing.province_name,
            &existing.city_name,
            &existing.town_name,
        ) {
            return api_error(StatusCode::FORBIDDEN, 1003, "out of admin scope");
        }

        if input.clear_parent && (input.parent_cid_number.is_some()
            || unincorporated_org::requires_parent(existing.institution_code.as_str())) {
            return api_error(StatusCode::BAD_REQUEST, 1001, "必填所属法人不能清除，修改与清除不能同时提交");
        }
        let mut parent_cid_number = None;
        if input.parent_cid_number.is_some() {
            let raw = input
                .parent_cid_number
                .as_deref()
                .unwrap_or("")
                .trim()
                .to_string();
            if !unincorporated_org::requires_parent(existing.institution_code.as_str()) {
                return api_error(StatusCode::BAD_REQUEST, 1001, "该主体类型不接受所属法人");
            }
            if raw.is_empty() {
                return api_error(StatusCode::BAD_REQUEST, 1001, "所属法人不能为空");
            }
            let Some((target, _)) = (match state.db.get_institution_with_accounts(&raw) {
                Ok(v) => v,
                Err(err) => {
                    let message = format!("query parent institution failed: {err}");
                    return api_error(StatusCode::INTERNAL_SERVER_ERROR, 5001, message.as_str());
                }
            }) else {
                return api_error(StatusCode::NOT_FOUND, 1004, "所属法人机构不存在");
            };
            if !unincorporated_org::can_attach_to_parent(target.institution_code.as_str()) {
                return api_error(
                    StatusCode::BAD_REQUEST,
                    1001,
                    unincorporated_org::parent_subject_requirement_message(),
                );
            }
            // 改挂与创建同源校验(node/on/src/orgs.rs 单一权威源): / Change and create same-source verification (node/on/src/orgs.rs single authoritative source):
            // 代码一致性(分校⇔学校本部) + 地域规则 + 盈利属性继承,缺一处就有绕过口。 / Code consistency (branch school ⇔ school headquarters) + geographical rules + profit attribute inheritance, there is a bypass without one place.
            if let Some(msg) = unincorporated_org::code_consistency_violation(
                existing.institution_code.as_str(),
                target.institution_code.as_str(),
            ) {
                return api_error(StatusCode::BAD_REQUEST, 1001, msg);
            }
            let rule = unincorporated_org::parent_locality_rule(target.institution_code.as_str());
            if let Some(msg) = unincorporated_org::locality_violation(
                rule,
                &target.province_name,
                &target.city_name,
                &existing.province_name,
                &existing.city_name,
            ) {
                return api_error(StatusCode::BAD_REQUEST, 1001, msg);
            }
            let expected_p1 =
                unincorporated_org::inherited_p1(target.institution_code.as_str(), &target.p1);
            if existing.p1 != expected_p1 {
                return api_error(
                    StatusCode::BAD_REQUEST,
                    1001,
                    "非法人盈利属性必须继承所属法人,该机构盈利属性与新所属法人不一致",
                );
            }
            parent_cid_number = Some(raw);
        }
        let existing = match state.db.update_institution_parent(&existing, if input.clear_parent { Some(None) } else { parent_cid_number.as_deref().map(Some) }) {
            Ok(Some(inst)) => inst,
            Ok(None) => return api_error(StatusCode::CONFLICT, 1005, "机构资料已变化，请重新读取后再保存"),
            Err(err) => {
                tracing::error!(error = %err, "save institution information failed");
                return api_error(StatusCode::INTERNAL_SERVER_ERROR, 5001, "机构资料保存失败");
            }
        };
        crate::audit_runtime::append_audit_log(
            &state,
            "INSTITUTION_UPDATE",
            &ctx.account_id,
            Some(cid_number.clone()),
            serde_json::json!({
                "cidNumber": cid_number.clone(),
                "oldFullName": old_full_name,
                "newFullName": existing.full_name.clone().unwrap_or_default(),
                "oldParentCidNumber": old_parent_cid_number,
                "parentCidNumber": existing.parent_cid_number.clone().unwrap_or_default(),
            }),
        );
        Json(ApiResponse {
            code: 0,
            message: "ok".to_string(),
            data: existing,
        })
        .into_response()
    }

    #[derive(Debug, serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    #[serde(rename_all = "camelCase")]
    pub struct SearchParentsQuery {
        pub q: Option<String>,
        /// 非法人的落位省/市,用于地域预过滤(规则同 node/on/src/orgs.rs::parent_locality_rule)。 / The location of the unincorporated province/city is used for geographical pre-filtration (the rules are the same as node/on/src/orgs.rs::parent_locality_rule).
        pub province_name: Option<String>,
        pub city_name: Option<String>,
        /// 限定父级属性:S=仅私法人(私权入口) / G=仅公法人(公权入口);不传=两者(详情页改挂)。 / Limited parent attributes: S = private legal person only (private rights entrance) / G = public legal person only (public rights entrance); no transmission = both (details page change).
        pub parent_property: Option<String>,
    }

    /// 所属法人搜索。SQL 预过滤与 `node/on/src/orgs.rs` 规则同源(注释互引): / Search for affiliated legal persons. SQL pre-filter is the same source as the `node/on/src/orgs.rs` rule (comment reciprocal):
    /// - f_institution=JY → 仅本市法人教育机构(手动 JY 行,G/S); / - f_institution=JY → Only legal educational institutions in the city (manual JY line, G/S);
    /// - 其它 → 私法人 S(非学校,全国) ∪ 公法人 G(非学校;手动行/市镇级同市、省级同省、国家级不限); / - Other → Private legal person S (non-school, national) ∪ Public legal person G (non-school; manual line/municipal level and city, provincial level and province, national level unlimited);
    /// - parent_property 进一步收窄到单边。 / - parent_property further narrows to one side.
    pub async fn search_parent_institutions(
        State(state): State<AppState>,
        headers: HeaderMap,
        axum::extract::Query(query): axum::extract::Query<SearchParentsQuery>,
    ) -> impl IntoResponse {
        let ctx = match require_admin_any(&state, &headers) {
            Ok(v) => v,
            Err(resp) => return resp,
        };
        let q = query.q.as_deref().unwrap_or("").trim().to_lowercase();
        if q.is_empty() {
            return Json(ApiResponse {
                code: 0,
                message: "ok".to_string(),
                data: Vec::<ParentInstitutionRow>::new(),
            })
            .into_response();
        }
        let province = query
            .province_name
            .as_deref()
            .map(str::trim)
            .unwrap_or("")
            .to_string();
        let city = query
            .city_name
            .as_deref()
            .map(str::trim)
            .unwrap_or("")
            .to_string();
        if province.is_empty() || city.is_empty() {
            // 地域预过滤依赖非法人落位省市;缺参直接拒绝,不退化成全国搜索 / Geographical pre-filtering relies on unincorporated people to place provinces and cities; lack of reference is directly rejected, and does not degrade into a national search.
            return api_error(
                StatusCode::BAD_REQUEST,
                1001,
                "province_name/city_name are required",
            );
        }
        // 管辖校验:父机构候选搜索必须落在当前管理员可见域内,绝不允许跨省/市探查他辖区机构。 / Jurisdiction verification: The candidate search of the parent institution must be within the visible domain of the current administrator, and it is never allowed to explore institutions under other jurisdictions across provinces/cities.
        // 不校验镇:SearchParentsQuery 无镇维度,父机构粒度到市;镇级管理员已被 includes_city 限定本市。 / Do not check the town: SearchParentsQuery has no town dimension, and the parent institution is granular to the city; the town-level administrator has been limited to the city by includes_city.
        let scope = get_visible_scope(&ctx);
        if !scope.includes_province(&province) || !scope.includes_city(&city) {
            return api_error(StatusCode::FORBIDDEN, 1003, "out of admin scope");
        }
        // subjects 已不存行政区名字,地域预过滤改按 china.sqlite 派生的 code 走单源。 / Subjects no longer have the name of the administrative district, and the geographical pre-filtering is changed to the code derived from china.sqlite to the single source.
        let Some(province_code) = crate::cid::china::province_code_by_name(&province) else {
            return api_error(StatusCode::BAD_REQUEST, 1001, "unknown province");
        };
        let Some(city_code) = crate::cid::china::city_code_by_name(&province, &city) else {
            return api_error(StatusCode::BAD_REQUEST, 1001, "unknown city");
        };
        let province_code = province_code.to_string();
        let city_code = city_code.to_string();
        let parent_property = match query.parent_property.as_deref().map(str::trim) {
            None | Some("") => None,
            Some("S") => Some("S".to_string()),
            Some("G") => Some("G".to_string()),
            Some(_) => return api_error(StatusCode::BAD_REQUEST, 1001, "parent_property 仅 S/G"),
        };
        let result = state.db.with_client(move |conn| {
            // 候选父级按非法人规则预过滤(与 unincorporated_org::parent_locality_rule 同源)。 / The candidate parent is pre-filtered according to the unincorporated rule (same source as unincorporated_org::parent_locality_rule).
            // UNIN 是通用从属,可挂任意法人父级(私法人 S / 公法人 G)。地域规则:学校/大学父级 → 同市, / UNIN is a general subordinate, which can be hung at the parent level of any legal person (private legal person S / public legal person G). Geographical rules: school/university parent level → the same city,
            // 非学校私法人 → 全国,非学校公法人 → 按机构码行政层级。$4 = parent_property 过滤(S/G)。 / Non-school private legal person → national, non-school public legal person → administrative hierarchy according to the institution code. $4 = parent_property filter (S/G).
            // 私法人由机构码集合判定,公法人由 category 判定,层级由 institution_code 集合判定。 / Private legal persons are determined by the institution code collection, public legal persons are determined by category, and the hierarchy is determined by institution_code collection.

            let sql = onpsql::db::sql::institutions::parent_candidates();
            let rows = conn
                .read_rows(
                    sql.as_str(),
                    &[&q, &province_code, &city_code, &parent_property],
                )
                .map_err(|e| format!("query parent institutions failed: {e}"))?;
            let mut output = Vec::with_capacity(rows.len());
            for row in rows {
                let category_text: String = row.get(4);
                let Some(category) = crate::institution_category_from_text(category_text.as_str())
                else {
                    continue;
                };
                // 省/市/镇名字按 code 现场从 china.sqlite 派生,DTO 仍带名字。 / The name of the province/city/town is derived from china.sqlite according to the code workspace, and DTO still has the name.
                let row_province_code: String = row.get(6);
                let row_city_code: Option<String> = row.get(7);
                let row_town_code: String = row.get(8);
                let (province_name, city_name, town_name) = crate::cid::china::area_display_names(
                    row_province_code.as_str(),
                    row_city_code.as_deref(),
                    Some(row_town_code.as_str()),
                );
                output.push(ParentInstitutionRow {
                    cid_number: row.get(0),
                    full_name: row.get(1),
                    private_type: row.get(2),
                    partnership_kind: row.get(3),
                    category,
                    p1: row.get(5),
                    province_name,
                    city_name,
                    town_name,
                });
            }
            Ok(output)
        });
        let hits = match result {
            Ok(v) => v,
            Err(err) => {
                let message = format!("query parent institutions failed: {err}");
                return api_error(StatusCode::INTERNAL_SERVER_ERROR, 5001, message.as_str());
            }
        };
        Json(ApiResponse {
            code: 0,
            message: "ok".to_string(),
            data: hits,
        })
        .into_response()
    }

    async fn refresh_institution_names(
        ctx: &AdminAuthContext,
        institution: &mut Institution,
    ) -> Result<bool, axum::response::Response> {
        if institution.chain_status.as_deref() != Some("ACTIVE_ON_CHAIN") {
            return Ok(false);
        }
        let Some(entry) = crate::chain_runtime::read_institution_directory_entry(&institution.cid_number)
            .await
            .map_err(|error| {
                tracing::warn!(%error, "institution detail names unavailable");
                api_error(StatusCode::BAD_GATEWAY, 5002, "链上机构资料查询失败")
            })?
        else {
            return Ok(false);
        };
        let [full_name, short_name, full_name_zh, short_name_zh, full_name_en, short_name_en] = entry.names;
        institution.full_name = Some(full_name);
        institution.short_name = Some(short_name);
        institution.full_name_zh = Some(full_name_zh);
        institution.short_name_zh = Some(short_name_zh);
        institution.full_name_en = Some(full_name_en);
        institution.short_name_en = Some(short_name_en);
        Ok(entry.registrar.as_deref() == Some(&ctx.institution_cid_number) && names_actor(ctx).is_ok())
    }

    pub(crate) async fn get_institution(
        State(state): State<AppState>,
        headers: HeaderMap,
        Path(cid_number): Path<String>,
    ) -> impl IntoResponse {
        let ctx = match require_admin_any(&state, &headers) {
            Ok(v) => v,
            Err(resp) => return resp,
        };
        let Some((mut inst, _accounts)) = (match state.db.get_institution_with_accounts(&cid_number) {
            Ok(v) => v,
            Err(err) => {
                let message = format!("query institution failed: {err}");
                return api_error(StatusCode::INTERNAL_SERVER_ERROR, 5001, message.as_str());
            }
        }) else {
            return api_error(StatusCode::NOT_FOUND, 1004, "institution not found");
        };
        let scope = get_visible_scope(&ctx);
        if !scope.includes_institution(
            &inst.cid_number,
            &inst.province_name,
            &inst.city_name,
            &inst.town_name,
        ) {
            return api_error(StatusCode::FORBIDDEN, 1003, "out of admin scope");
        }
        let can_update_names = match refresh_institution_names(&ctx, &mut inst).await {
            Ok(allowed) => allowed,
            Err(response) => return response,
        };
        let accounts = match crate::institutions::detail_accounts(
            &inst.institution_code,
            &inst.cid_number,
        )
        .await
        {
            Ok(accounts) => accounts,
            Err(error) => {
                tracing::warn!(error = %error, "institution detail chain accounts unavailable");
                return api_error(StatusCode::BAD_GATEWAY, 5002, "chain unreachable");
            }
        };
        let (creator_family_name, creator_given_name, creator_institution_code) = (None, None, None);
        Json(ApiResponse {
            code: 0,
            message: "ok".to_string(),
            data: InstitutionDetailOutput {
                institution: inst,
                can_update_names,
                accounts,
                creator_family_name,
                creator_given_name,
                creator_institution_code,
            },
        })
        .into_response()
    }

    /// 联邦注册局仅公开其本局详情给本局人员和有效注册局专员。
    pub async fn get_federal_registry(
        State(state): State<AppState>,
        headers: HeaderMap,
    ) -> impl IntoResponse {
        let ctx = match require_admin_any(&state, &headers) {
            Ok(ctx) => ctx,
            Err(resp) => return resp,
        };
        if ctx.institution_cid_number != genesis::cid::country::country_zf::FEDERAL_REGISTRY_CID {
            if let Err(resp) = crate::authorization::rules::ensure_registry_admin(&ctx) {
                return resp;
            }
        }
        // 联邦注册局 CID 也来自链上公权机构投影,按机构码查唯一 CID 后绕过 scope 展示。 / The Federal Registry CID also comes from the projection of the public authority on the chain. After checking the unique CID by the institution code, it bypasses the scope display.
        let cid_number = match state.db.chain_public_institution_cid_by_code("FRG") {
            Ok(Some(cid_number)) => cid_number,
            Ok(None) => {
                return api_error(
                    StatusCode::NOT_FOUND,
                    1004,
                    "federal registry not configured",
                );
            }
            Err(err) => {
                let message = format!("query federal registry code failed: {err}");
                return api_error(StatusCode::INTERNAL_SERVER_ERROR, 5001, message.as_str());
            }
        };
        let Some((mut inst, _accounts)) = (match state.db.get_institution_with_accounts(&cid_number) {
            Ok(v) => v,
            Err(err) => {
                let message = format!("query federal registry failed: {err}");
                return api_error(StatusCode::INTERNAL_SERVER_ERROR, 5001, message.as_str());
            }
        }) else {
            return api_error(StatusCode::NOT_FOUND, 1004, "federal registry not found");
        };
        let can_update_names = match refresh_institution_names(&ctx, &mut inst).await {
            Ok(allowed) => allowed,
            Err(response) => return response,
        };
        let accounts = match crate::institutions::detail_accounts(
            &inst.institution_code,
            &inst.cid_number,
        )
        .await
        {
            Ok(accounts) => accounts,
            Err(error) => {
                tracing::warn!(error = %error, "institution detail chain accounts unavailable");
                return api_error(StatusCode::BAD_GATEWAY, 5002, "chain unreachable");
            }
        };
        let (creator_family_name, creator_given_name, creator_institution_code) = (None, None, None);
        Json(ApiResponse {
            code: 0,
            message: "ok".to_string(),
            data: InstitutionDetailOutput {
                institution: inst,
                can_update_names,
                accounts,
                creator_family_name,
                creator_given_name,
                creator_institution_code,
            },
        })
        .into_response()
    }

    use crate::authentication::login::AdminAuthContext;
    use crate::institutions::{Institution, ServiceError};

    pub(crate) fn service_error_to_response(e: ServiceError) -> axum::response::Response {
        let status = match e {
            ServiceError::BadInput(_) => StatusCode::BAD_REQUEST,
            ServiceError::NotFound(_) => StatusCode::NOT_FOUND,
            ServiceError::Conflict(_) => StatusCode::CONFLICT,
        };
        let code = match e {
            ServiceError::BadInput(_) => 1001,
            ServiceError::NotFound(_) => 1004,
            ServiceError::Conflict(_) => 1007,
        };
        api_error(status, code, e.message())
    }

    /// 机构可见性闸,与全仓 get_visible_scope/includes_* 同一 fail-closed 语义—— / Mechanism visibility gate, the same fail-closed semantics as the whole warehouse get_visible_scope/includes_*
    /// scope 省/市缺省即空可见域,拒绝任何机构。登录守卫已先拒空 scope 会话,此处为纵深一致性, / Scope province/city default is empty visible domain, reject any institution. The login guard has first rejected the scope session, which is the in-depth consistency,
    /// 不再因 scope 字段为 None 而 fail-open 放行。 / No more fail-open release because the scope field is None.
    pub fn ensure_institution_visible_to_admin(
        inst: &Institution,
        ctx: &AdminAuthContext,
    ) -> Result<(), axum::response::Response> {
        let scope = crate::authorization::get_visible_scope(ctx);
        if !scope.includes_institution(
            &inst.cid_number,
            &inst.province_name,
            &inst.city_name,
            &inst.town_name,
        ) {
            return Err(api_error(
                StatusCode::FORBIDDEN,
                1003,
                "institution out of current admin scope",
            ));
        }
        Ok(())
    }
}
mod unincorporated_org {
    //! 判定非法人组织的挂靠要求、父主体资格及行政范围。 / Determine the dependent requirements, parent-subject qualifications and administrative scope of unincorporated organizations.

    use crate::cid::{code, AdminLevel};

    pub fn requires_parent(institution_code: &str) -> bool {
        // 个体经营(SFGT)/无限合伙(SFGP)是独立非法人;只有非法人组织(UNIN)必须挂靠法人父级。 / Self-employment (SFGT)/Infinite Partnership (SFGP) is an independent unincorporated person; only an unincorporated organization (UNIN) must rely on the legal person's parent level.
        institution_code == "UNIN"
    }

    pub fn can_attach_to_parent(parent_institution_code: &str) -> bool {
        // 父级是公法人或私法人才可作所属法人。 / Only a public legal person or a private legal person can be a legal person.
        code::institution_code_from_str(parent_institution_code)
            .is_some_and(|c| code::is_public_legal_code(&c) || code::is_private_legal_code(&c))
    }

    pub fn parent_subject_requirement_message() -> &'static str {
        "所属法人必须是私法人(S)或公法人(G)"
    }

    /// 非法人落位地域规则(由所属法人的行政层级决定)。 / Geographical rules for the location of illegal persons (determined by the administrative level of the legal person to which they belong).
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub(crate) enum ParentLocalityRule {
        /// 全国不限(私法人父级、国家级公权机构父级) / Nationwide is not limited (parent level of private legal persons, parent level of national public authority institutions)
        Nationwide,
        /// 同省(省级公权机构父级) / The same province (provincial public authority parent level)
        SameProvince,
        /// 同市(市/镇级公权机构、手动公权机构、法人教育机构父级) / The same city (municipal/town-level public authority institutions, manual public authority institutions, parent-level legal person educational institutions)
        SameCity,
    }

    /// 判定父级是否学校/大学(公立 GUN/私立 SUN/教会 JUN 大学 + 公立 GSCH/私立 SFSC/教会 JSCH 学校)。 / Determine whether the parent level is a school/university (public GUN/private SUN/church JUN University + public GSCH/private SFSC/church JSCH school).
    /// 教育委员会(NED/CEDU)是公权委员会,不是学校,不算分校所属法人。 / The Education Board (NED/CEDU) is a public authority committee, not a school, and it is not a legal person belonging to a branch.
    pub(crate) fn parent_is_education_school(parent_institution_code: &str) -> bool {
        matches!(
            parent_institution_code,
            "GUN" | "SUN" | "JUN" | "GSCH" | "SFSC" | "JSCH"
        )
    }

    /// 所属法人的地域规则: / The geographical rules of the legal person to which it belongs:
    /// - 私法人(S)父级 → 全国不限(唯一允许跨省市;S+JY 学校例外,分校与本部同市); / - Private legal person (S) parent level → unlimited nationwide (the only one allowed to cross-provincial and city; S+JY school except, the branch school is in the same city as the department);
    /// - 法人教育机构父级 → 同市; / - The parent level of the legal person education institution → the same city;
    /// - 公法人(G)父级按机构码行政层级:市级/镇级/无层级(含手动公权机构)→ 同市, / - The parent level of the public legal person (G) according to the institutional code administrative level: municipal level/town level/no level (including manual public authority institutions) → the same city,
    ///   省级 → 同省,国家级 → 全国。 / Provincial → the same province, national → national.
    pub(crate) fn parent_locality_rule(parent_institution_code: &str) -> ParentLocalityRule {
        if parent_is_education_school(parent_institution_code) {
            return ParentLocalityRule::SameCity;
        }
        if code::institution_code_from_str(parent_institution_code)
            .is_some_and(|c| code::is_private_legal_code(&c))
        {
            return ParentLocalityRule::Nationwide;
        }
        // 公法人(G)按机构码行政层级判级 / Public and legal persons (G) are graded according to the administrative hierarchy of the institution code
        match code::institution_code_from_str(parent_institution_code)
            .and_then(|c| code::admin_level(&c))
        {
            Some(AdminLevel::National) => ParentLocalityRule::Nationwide,
            Some(AdminLevel::Province) => ParentLocalityRule::SameProvince,
            // 市级、镇级及一切无层级公权机构 → 同市 / Municipal, town and all non-level public authority institutions → the same city
            Some(AdminLevel::City) | Some(AdminLevel::Town) | None => ParentLocalityRule::SameCity,
        }
    }

    /// 校验非法人落位省市是否符合所属法人的地域规则,违规时返回提示文案。 / Check whether the province and city where the unincorporated person is located meet the geographical rules of the legal person to which it belongs, and return the prompt copy in case of violation.
    pub(crate) fn locality_violation(
        rule: ParentLocalityRule,
        parent_province: &str,
        parent_city: &str,
        f_province: &str,
        f_city: &str,
    ) -> Option<&'static str> {
        match rule {
            ParentLocalityRule::Nationwide => None,
            ParentLocalityRule::SameProvince => {
                if parent_province == f_province {
                    None
                } else {
                    Some("省级公权机构所属的非法人只能落位本省")
                }
            }
            ParentLocalityRule::SameCity => {
                if parent_province == f_province && parent_city == f_city {
                    None
                } else {
                    Some("该所属法人的非法人只能落位同一市")
                }
            }
        }
    }

    /// 非法人(UNIN)是通用从属机构,可挂任意法人父级(S/G):挂学校即分校、挂政府即下属、 / Unincorporated persons (UNIN) are general subordinate institutions, which can hang any legal person at the parent level (S/G): hanging school is a branch school, hanging government is subordinates,
    /// 挂公司即分支。父级合法性由 [`can_attach_to_parent`] 校验,机构码不做交叉约束。 / Hanging the company is a branch. The legality of the parent level is verified by [`can_attach_to_parent`], and the institutional code is not cross-constrained.
    pub(crate) fn code_consistency_violation(
        _f_institution_code: &str,
        _parent_institution_code: &str,
    ) -> Option<&'static str> {
        None
    }

    /// 非法人盈利属性附属于所属法人:公法人父级恒非盈利(0),私法人父级继承其 p1。 / The profit attribute of the incorporated person is attached to the affiliated legal person: the parent level of the public legal person is always non-profit (0), and the parent level of the private legal person inherits its p1.
    pub(crate) fn inherited_p1(parent_institution_code: &str, parent_p1: &str) -> String {
        if code::institution_code_from_str(parent_institution_code)
            .is_some_and(|c| code::is_public_legal_code(&c))
        {
            "0".to_string()
        } else {
            parent_p1.to_string()
        }
    }

    #[cfg(test)]
    mod tests {
        orgs_tests!(institutions_subjects_unincorporated_org);
    }
}

pub use accounts::ChainAccountRow;
pub(crate) use accounts::{
    get_funds, quote_funds, prepare_funds, get_funds_proposals, prepare_funds_sign, recheck_funds,
    PURPOSE_FUNDS_TRANSFER, PURPOSE_FUNDS_FUND, PURPOSE_FUNDS_SIGN,
    create_account, delete_account, detail_accounts, list_account_operations, list_accounts, recheck_account_operation,
    PURPOSE_INSTITUTION_ADD_ACCOUNT, PURPOSE_INSTITUTION_CLOSE_ACCOUNT,
};
pub use chain_call::{
    chain_action_code, encode_propose_add_institution_account, encode_propose_close_institution,
    encode_propose_institution_governance,
    ChainCall, ProposeAddInstitutionAccountArgs,
    ProposeCloseInstitutionArgs, ProposeInstitutionGovernanceArgs,
    PRIVATE_MANAGE_PALLET_INDEX,
    PROPOSE_ADD_INSTITUTION_ACCOUNT_CALL_INDEX, PROPOSE_CLOSE_INSTITUTION_CALL_INDEX,
    PROPOSE_INSTITUTION_GOVERNANCE_CALL_INDEX,
    PUBLIC_MANAGE_PALLET_INDEX,
};
pub use entitybase::{business_action, BusinessActionId};
pub use governance::{
    build_chain_sign_output, prepare_module_appointment, recheck_appointment, appointment_review_at,
    AppointmentInput, AppointmentChange, AppointmentMember, GovernmentAction, ConfigurationSigning, ConfigurationProof,
    code_bytes, parse_role_action, validate_action_people, initial_institution_roles,
    InstitutionAssignmentChangeInput, InstitutionAssignmentTargetInput,
    InstitutionChainSignRequest, InstitutionRoleMutationInput, InstitutionRolePermissionInput,
    PrepareInstitutionChainOutput,
};
pub(crate) use governance::{
    decode_configuration_call, get_governance_state, prepare_institution_configuration, prepare_institution_governance,
    recheck_configuration, prepare_institution_appointment, PURPOSE_INSTITUTION_APPOINTMENT, PURPOSE_INSTITUTION_CONFIGURATION, PURPOSE_INSTITUTION_GOVERNANCE,
    decode_presidential_configuration_call, prepare_presidential_configuration, recheck_presidential_configuration, PURPOSE_PRESIDENTIAL_CONFIGURATION,
};
pub use model::{
    CreateAccountInput, CreateInstitutionInput, DeleteAccountInput, Institution,
    InstitutionAccount, InstitutionDetailOutput, InstitutionDocument, InstitutionListFilter,
    InstitutionListRow, LegalRepresentative, LegalRepresentativePhoto, ParentInstitutionRow,
    UpdateInstitutionInput, EDUCATION_TYPE_CITY_CITIZEN_EDU_COMMITTEE,
    EDUCATION_TYPE_NATIONAL_CITIZEN_EDU_COMMITTEE, VALID_DOC_TYPES,
};
pub(crate) use projection::refresh_bound_institution;
pub use projection::{
    apply_institution_projection_conn, chain_institution_from_lookup, chain_or_local_str,
    merge_institution_record, r5_province_city, resolve_node_scope, ChainInstitution, NodeScope,
};
pub(crate) use roles::{
    login_institution_at, institution_login_name, login_role_at, effective,active_assignments_from_snapshot, fetch_active_assignments_at, person_allowed};
pub use roles::{
    fetch_active_assignments_onchain, fetch_authorized_roles_at, fetch_registry_commissioners_at, fetch_governance_state,
    fetch_registration_snapshot, registration_snapshot_at, configuration_review_at,
    GovernanceAssignment, GovernancePermission, GovernanceRepresentative, GovernanceRole,
    GovernanceState, InstitutionAssignmentView, GovernanceRoleChoice, RegistrationSnapshot,
};
pub use service::{
    institution_account_kind_label, is_protocol_account_name,
    resolve_legal_representative_scope_for_codes,
    resolve_legal_representative_scope_for_institution, validate_account_name,
    validate_full_name, validate_legal_representative_required,
    LegalRepresentativeCitizenScope, LegalRepresentativeFields, ServiceError, ACCOUNT_NAME_MAIN,
    MAX_ACCOUNT_NAME_BYTES, MAX_ACCOUNT_NAME_CHARS, MAX_INSTITUTION_NAME_BYTES,
    MAX_LEGAL_REP_PHOTO_BYTES, MAX_PERSON_NAME_BYTES,
    MAX_PERSON_NAME_CHARS,
};
pub use subjects::{
    check_full_name, ensure_institution_visible_to_admin, get_federal_registry,
    search_parent_institutions, upload_legal_representative_photo, CheckNameQuery,
    SearchParentsQuery,
};
pub(crate) use subjects::{
    get_institution, prepare_institution_names, read_legal_representative_photo, recheck_names_update,
    service_error_to_response, update_institution, PURPOSE_INSTITUTION_NAMES,
};
pub use unincorporated_org::{
    can_attach_to_parent, parent_subject_requirement_message, requires_parent,
};

use axum::{extract::State, http::HeaderMap, http::StatusCode, response::IntoResponse, Json};
use std::collections::BTreeMap;

use crate::*;

fn balance_lookup_key(account_id: &str) -> String {
    crate::crypto::pubkey::normalize_account_id(account_id).unwrap_or_default()
}

pub fn balance_fen(
    balances: &BTreeMap<String, Option<String>>,
    account_id: &str,
) -> Option<String> {
    balances
        .get(balance_lookup_key(account_id).as_str())
        .cloned()
        .flatten()
}

/// 当前登录机构详情。 / Current login institution details.
///
/// 只读取本次有效任职选择的机构CID；不接受客户端另传机构，不改宿主绑定。 / Read only the institution CID selected through the current active appointment; accept no separate institution supplied by the client and do not change the host binding.
pub(crate) async fn get_own_institution(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let ctx = match require_admin_any(&state, &headers) {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    // 本机构来自本次已验证的任职选择，宿主绑定只管理本机生命周期。 / This institution comes from the verified job selection, and the host binding only manages the local lifecycle.
    let cid_number = ctx.institution_cid_number.clone();
    let local = match state.db.get_institution_with_accounts(&cid_number) {
        Ok(row) => row.map(|(inst, _)| inst),
        Err(err) => return api_error(StatusCode::INTERNAL_SERVER_ERROR, 5001, &err),
    };
    let lookup = match crate::chain_runtime::institution_lookup(&cid_number).await {
        Ok(Some(info)) => info,
        Ok(None) => return api_error(StatusCode::NOT_FOUND, 1004, "institution not found"),
        Err(error) => {
            tracing::warn!(%error,"selected institution unavailable");
            return api_error(StatusCode::BAD_GATEWAY, 5002, "chain unreachable");
        }
    };
    let chain = match chain_institution_from_lookup(&cid_number, lookup) {
        Ok(chain) => chain,
        Err(error) => return api_error(StatusCode::BAD_GATEWAY, 5002, &error),
    };
    let scope = NodeScope {
        province_code: chain.province_code.clone(),
        city_code: chain.city_code.clone(),
    };
    let Some(mut inst) =
        merge_institution_record(&chain, local.as_ref(), &scope, chrono::Utc::now())
    else {
        return api_error(
            StatusCode::BAD_GATEWAY,
            5002,
            "institution projection invalid",
        );
    };
    let (province, city, town) = crate::cid::china::area_display_names(
        &inst.province_code,
        Some(&inst.city_code),
        Some(&inst.town_code),
    );
    inst.province_name = province;
    inst.city_name = city;
    inst.town_name = town;
    let accounts = match crate::institutions::detail_accounts(
        &inst.institution_code,
        &inst.cid_number,
    )
    .await
    {
        Ok(accounts) => accounts,
        Err(error) => {
            tracing::warn!(error = %error, "institution detail chain accounts unavailable");
            return api_error(StatusCode::BAD_GATEWAY, 5002, "chain unreachable");
        }
    };
    let (creator_family_name, creator_given_name, creator_institution_code) = (None, None, None);
    Json(ApiResponse {
        code: 0,
        message: "ok".to_string(),
        data: InstitutionDetailOutput {
            institution: inst,
            can_update_names: false,
            accounts,
            creator_family_name,
            creator_given_name,
            creator_institution_code,
        },
    })
    .into_response()
}

/// 绑定机构及公共机构字段的原投影实现；仅调整归属，不改CID地域规则。 / The original projection of the fields of binding institutions and public institutions is realized; only the affiliation is adjusted, and the CID geographical rules are not changed.
mod projection {
    use onpsql::db::SqlConnection;
    use crate::chain_runtime::{institution_lookup_at, is_tier1_registry, OnChainInstitution};
    use crate::cid::InstitutionCategory;
    use crate::institutions::Institution;
    use crate::institutions::LegalRepresentative;
    use crate::Db;
    use chrono::{DateTime, Utc};
    use genesis::cid::code::is_private_legal_code;
    use genesis::cid::number::{cid_scope_codes, parse_cid_number_parts};
    /// 链上机构数据(公权/私权;由 chain_read 层从 Institutions 读出)。 / On-chain institutional data (public/private rights; read from Institutions by the chain_read layer).
    #[derive(Debug, Clone)]
    pub struct ChainInstitution {
        pub cid_number: String,
        /// CID 省码(= 归属省)。 / CID province code (= belongs to the province).
        pub province_code: String,
        /// CID 市码(= 归属市)。机构按 CID 市码归属,不依赖 residence。 / CID city code (= belonging city). The institution belongs according to the CID city code and does not rely on residence.
        pub city_code: String,
        pub town_code: String,
        pub full_name: String,
        pub short_name: String,
        pub full_name_zh: String,
        pub short_name_zh: String,
        pub full_name_en: String,
        pub short_name_en: String,

        pub institution_code: String,
        pub profit: bool,
        pub is_private: bool,
        pub legal_representative: Option<LegalRepresentative>,
    }
    #[derive(Debug, Clone, PartialEq, Eq)]
    /// 本节点作用域，沿用原省代码及省内市编号。 / The scope of this node uses the original provincial code and the provincial city number.
    pub struct NodeScope {
        pub province_code: String,
        pub city_code: String,
    }
    /// 链上字段优先；缺失时保留本地正本，其后才为空串。 / On-chain fields take precedence; keep the local original when missing, and then empty strings.
    pub fn chain_or_local_str(chain: &Option<String>, local: Option<&str>) -> String {
        chain
            .clone()
            .or_else(|| local.map(str::to_string))
            .unwrap_or_default()
    }
    /// 从机构 CID 唯一解析 (province_code, city_code)。复用 genesis 的 CID 规则 / Unique analysis from the agency CID (province_code, city_code). Reuse genesis CID single source
    /// `cid_scope_codes`;人主体 CID(去地域化、R5 不载省市)传入即 fail-closed 返回 Err。 / `cid_scope_codes`; human subject CID (de-regionalization, R5 does not contain provinces and cities) is fail-closed and returns to Err.
    /// 本函数仅应收机构 CID(节点自身机构 / 公私权机构投影)。 / This function is only the receivable agency CID (node's own institution/public and private rights institution projection).
    pub fn r5_province_city(cid_number: &str) -> Result<(String, String), String> {
        let (province, city) = cid_scope_codes(cid_number.as_bytes())
            .map_err(|e| format!("cid {cid_number} scope invalid: {e}"))?;
        Ok((
            String::from_utf8_lossy(&province).into_owned(),
            String::from_utf8_lossy(&city).into_owned(),
        ))
    }
    /// 解析本节点作用域:`Ok(None)` = 未绑定机构;`Ok(Some((is_federal, scope)))`。 / Parse the scope of this node: `Ok(None)` = unbound institution; `Ok(Some((is_federal, scope)))`.
    /// 城市/省注册局 scope = 其自身机构 CID 的 (省,市);联邦(Tier1)只用 is_federal 标记。 / City/provincial registry scope = its own institution CID's (provincial, city); the federal (Tier1) only uses the is_federal mark.
    pub fn resolve_node_scope(db: &Db) -> Result<Option<(bool, NodeScope)>, String> {
        let Some(binding) = crate::authentication::repo::active_node_binding(db)? else {
            return Ok(None);
        };
        let is_federal = is_tier1_registry(binding.institution_code.as_str());
        let (province_code, city_code) = r5_province_city(binding.institution_cid_number.as_str())?;
        Ok(Some((
            is_federal,
            NodeScope {
                province_code,
                city_code,
            },
        )))
    }
    pub fn chain_institution_from_lookup(
        cid_number: &str,
        oci: OnChainInstitution,
    ) -> Result<ChainInstitution, String> {
        let parts = parse_cid_number_parts(cid_number)
            .map_err(|e| format!("institution cid {cid_number} invalid: {e}"))?;
        if oci.institution_code != parts.institution {
            return Err("institution storage code does not match CID".into());
        }
        let (province_code, city_code) = r5_province_city(cid_number)?;
        let is_private = is_private_legal_code(&parts.institution);
        let legal_representative = oci
            .legal_representative
            .map(|lr| -> Result<LegalRepresentative, String> {
                Ok(LegalRepresentative {
                    family_name: String::from_utf8(lr.family_name)
                        .map_err(|_| "institution representative family name is not UTF-8")?,
                    given_name: String::from_utf8(lr.given_name)
                        .map_err(|_| "institution representative given name is not UTF-8")?,
                    cid_number: String::from_utf8(lr.cid_number)
                        .map_err(|_| "institution representative CID is not UTF-8")?,
                    account_id: lr
                        .account_id
                        .map(|account| format!("0x{}", hex::encode(account))),
                })
            })
            .transpose()?;
        Ok(ChainInstitution {
            cid_number: cid_number.to_string(),
            province_code,
            city_code,
            town_code: String::from_utf8(oci.town_code)
                .map_err(|_| "institution town code is not UTF-8")?,
            full_name: String::from_utf8(oci.full_name)
                .map_err(|_| "institution full name is not UTF-8")?,
            short_name: String::from_utf8(oci.short_name)
                .map_err(|_| "institution short name is not UTF-8")?,
            full_name_zh: String::from_utf8(oci.full_name_zh).map_err(|_| "institution name is not UTF-8")?,
            short_name_zh: String::from_utf8(oci.short_name_zh).map_err(|_| "institution name is not UTF-8")?,
            full_name_en: String::from_utf8(oci.full_name_en).map_err(|_| "institution name is not UTF-8")?,
            short_name_en: String::from_utf8(oci.short_name_en).map_err(|_| "institution name is not UTF-8")?,
            institution_code: parts.institution_code_text,
            profit: parts.profit,
            is_private,
            legal_representative,
        })
    }
    /// 计算机构投影要写回的最终行;`None` = 不在本作用域,跳过。 / The final line to be written back by the calculation mechanism projection; `None` = not in this scope, skip.
    ///
    /// - **作用域**:机构按 CID 的 (省,市) 归属;不匹配本节点则跳过。 / - **Scope**: The institution belongs according to the (provincial, city) of CID; if it does not match this node, it will be skipped.
    /// - **链上来源列**(投影权威):全称/简称、省/市/镇码、机构码、盈利位、法人标记、法定代表人。 / - **Source column on the chain** (projection authority): full name/abbreviation, province/city/town code, institution code, profit bit, legal person mark, legal representative.
    /// - **链下正本列**(绝不覆盖,从 existing 保留):法定代表人证件照、机构业务分类(private_type/ / - **The original column under the chain** (never covered, reserved from existing): legal representative's ID photo, institutional business classification (private_type/
    ///   partnership_kind/education_type,由市补录)、创建人、创建时间。 / partnership_kind/education_type, supplemented by the city), creator, creation time.
    pub fn merge_institution_record(
        chain: &ChainInstitution,
        existing: Option<&Institution>,
        scope: &NodeScope,
        now: DateTime<Utc>,
    ) -> Option<Institution> {
        if chain.province_code != scope.province_code || chain.city_code != scope.city_code {
            return None;
        }
        Some(Institution {
            status: "ACTIVE".to_string(),
            chain_status: Some("ACTIVE_ON_CHAIN".to_string()),
            subject_property: Institution::subject_property_for_code(&chain.institution_code)
                .ok()?,
            cid_number: chain.cid_number.clone(),
            full_name: Some(chain.full_name.clone()),
            short_name: Some(chain.short_name.clone()),
            full_name_zh: Some(chain.full_name_zh.clone()),
            short_name_zh: Some(chain.short_name_zh.clone()),
            full_name_en: Some(chain.full_name_en.clone()),
            short_name_en: Some(chain.short_name_en.clone()),
            category: if chain.is_private {
                InstitutionCategory::PrivateInstitution
            } else {
                InstitutionCategory::GovInstitution
            },
            p1: if chain.profit { "1" } else { "0" }.to_string(),
            // 行政区名字不入库(china.sqlite 单源,读时派生),只存代码。 / The name of the administrative district is not included in the library (china.sqlite single source, derived when reading), only the code is stored.
            province_name: String::new(),
            city_name: String::new(),
            town_name: String::new(),
            province_code: chain.province_code.clone(),
            city_code: chain.city_code.clone(),
            town_code: chain.town_code.clone(),
            institution_code: chain.institution_code.clone(),
            // ── 链下正本 / 市补录业务分类:保留 existing ── / ── Under-chain original / Municipal supplementary business classification: keep existing ──
            education_type: existing.and_then(|e| e.education_type.clone()),
            // private_type 优先保留本地既有(市补录可能更细),纯链上投影(existing=None)按机构码 / private_type gives priority to retaining the local existing (the city's supplementary recording may be finer), and the pure on-chain projection (existing=None) according to the institutional code
            // 确定性派生,否则私权列表 SQL 的 `private_type IS NOT NULL` 会漏掉纯投影的私权机构。 / Deterministic derivation, otherwise the `private_type IS NOT NULL` of the private rights list SQL will miss the private rights mechanism of pure projection.
            private_type: existing.and_then(|e| e.private_type.clone()).or_else(|| {
                crate::institutions::private_type_code_from_institution_code(
                    &chain.institution_code,
                )
                .map(str::to_string)
            }),
            partnership_kind: existing.and_then(|e| e.partnership_kind.clone()),
            has_legal_personality: if chain.is_private {
                Some(true) // 私权法人 / Private legal person
            } else {
                existing.and_then(|e| e.has_legal_personality)
            },
            parent_cid_number: existing.and_then(|e| e.parent_cid_number.clone()),
            // ── 链上来源:法定代表人(姓名/CID/账户)投影权威 ── / ── On-chain source: legal representative (name/CID/account) projection authority ──
            legal_representative: chain.legal_representative.clone(),
            // ── 链下正本:证件照保留 existing ── / ── Under-chain original: ID photo retention existing ──
            photo_path: existing.and_then(|e| e.photo_path.clone()),
            photo_name: existing.and_then(|e| e.photo_name.clone()),
            photo_mime: existing.and_then(|e| e.photo_mime.clone()),
            photo_size: existing.and_then(|e| e.photo_size),
            creator_account_id: existing.and_then(|e| e.creator_account_id.clone()),
            created_at: existing.map(|e| e.created_at).unwrap_or(now),
        })
    }
    pub fn apply_institution_projection_conn(
        conn: &mut impl postgres::GenericClient,
        chain: &ChainInstitution,
        scope: &NodeScope,
    ) -> Result<bool, String> {
        // 照片更新也锁定 subjects 行；锁后再读取并保留链下字段。 / The photo update also pinned subjects line; read and keep the under-chain field after locking.
        conn.read_optional(
            onpsql::db::sql::institutions::APPLY_INSTITUTION_PROJECTION_CONN_SELECT,
            &[&chain.cid_number],
        )
        .map_err(|e| format!("lock institution projection failed: {e}"))?;
        let existing =
            Db::get_institution_with_accounts_conn(conn, &chain.cid_number)?.map(|(inst, _)| inst);
        let Some(row) = merge_institution_record(chain, existing.as_ref(), scope, Utc::now())
        else {
            return Ok(false);
        };
        Db::upsert_target_subject_rows(conn, &row)?;
        Ok(true)
    }
    /// 绑定机构不局限于创世基金会或 CREG：准确 CID 的机构及账户在固定 finalized 区块投影。 / Binding institutions are not limited to Genesis Foundation or CREG: the institutions and accounts of accurate CID are projected in the fixed finalized block.
    /// 网络读在事务外；落库时复核原绑定并保留照片、创建人等链下正本。 / The network reads outside the transaction; when it is stored, review the original binding and keep the original under the chain such as photos and creators.
    pub(crate) async fn refresh_bound_institution(db: &Db) -> Result<bool, String> {
        let Some(binding) = crate::authentication::repo::active_node_binding(db)? else {
            return Ok(false);
        };
        let finalized = crate::chain_runtime::FinalizedChainView::connect().await?;
        let hash = format!("{:#x}", finalized.block_hash);
        let genesis = format!("{:#x}", finalized.client.genesis_hash());
        let detail = institution_lookup_at(
            &binding.institution_cid_number,
            Some(finalized.block_hash.0),
        )
        .await?;
        let accounts = if detail.is_some() {
            let code = genesis::cid::code::institution_code_from_str(&binding.institution_code)
                .ok_or("invalid bound institution code")?;
            crate::chain_runtime::institution_accounts_lookup_at(
                &code,
                &binding.institution_cid_number,
                &finalized,
            )
            .await?
        } else {
            Vec::new()
        };
        let chain = detail
            .map(|detail| chain_institution_from_lookup(&binding.institution_cid_number, detail))
            .transpose()?;
        db.with_client(|conn| {
        let mut tx = conn.begin().map_err(|e| format!("begin bound institution projection failed: {e}"))?;
        crate::authentication::repo::lock_node_binding_conn(&mut tx)?;
        let active = crate::authentication::repo::get_active_node_binding_conn(&mut tx)?;
        if !active.is_some_and(|active| active.binding_id == binding.binding_id && active.institution_cid_number == binding.institution_cid_number) { return Ok(false); }
        let key = format!("bound-institution:{}", binding.institution_cid_number);
        if let Some(row) = tx.read_optional(onpsql::db::sql::institutions::REFRESH_BOUND_INSTITUTION_SELECT, &[&key]).map_err(|e| e.to_string())? {
            if row.get::<_, String>(0) != genesis { return Err("bound institution projection genesis mismatch".into()); }
            if row.get::<_, Option<i64>>(1).is_some_and(|number| number > i64::from(finalized.block_number)) { return Ok(false); }
        }
        if let Some(chain) = &chain {
            let scope = NodeScope { province_code: chain.province_code.clone(), city_code: chain.city_code.clone() };
            apply_institution_projection_conn(&mut tx, chain, &scope)?;
            tx.write_rows(onpsql::db::sql::institutions::REFRESH_BOUND_INSTITUTION_UPDATE, &[&binding.institution_cid_number]).map_err(|e| e.to_string())?;
        } else {
            tx.write_rows(onpsql::db::sql::institutions::REFRESH_BOUND_INSTITUTION_UPDATE_2, &[&binding.institution_cid_number]).map_err(|e| e.to_string())?;
        }
        let mut names = Vec::with_capacity(accounts.len());
        for account in &accounts {
            if account.cid_number.as_slice() != binding.institution_cid_number.as_bytes() { return Err("bound institution account CID mismatch".into()); }
            let name = String::from_utf8(account.account_name.clone()).map_err(|_| "institution account name is not UTF-8")?;
            let (province, city) = r5_province_city(&binding.institution_cid_number)?;
            let account_id = format!("0x{}", hex::encode(account.account_id));
            tx.write_rows(onpsql::db::sql::institutions::REFRESH_BOUND_INSTITUTION_INSERT,
                &[&binding.institution_cid_number,&province,&city,&name,&account_id]).map_err(|e| e.to_string())?;
            names.push(name);
        }
        // 仅清理由链同步拥有的账户查询行；机构档案与附件均保留。 / Only clear the account inquiry line owned synchronously by the reason chain; institutional files and attachments are retained.
        tx.write_rows(onpsql::db::sql::institutions::REFRESH_BOUND_INSTITUTION_DELETE, &[&binding.institution_cid_number,&names]).map_err(|e| e.to_string())?;
        tx.write_rows(onpsql::db::sql::institutions::REFRESH_BOUND_INSTITUTION_INSERT_2,
            &[&key,&genesis,&hash,&i64::from(finalized.block_number),&(if chain.is_some() { 1i64 } else { 0i64 }),&i64::try_from(accounts.len()).map_err(|_| "account count exceeds i64")?]).map_err(|e| e.to_string())?;
        tx.commit().map_err(|e| format!("commit bound institution projection failed: {e}"))?;
        Ok(true)
    })
    }
}

/// 公共机构治理只读的身份字段；完整公民档案与投影仍由注册局维护。 / Public institutions manage read-only identity fields; complete citizen files and projections are still maintained by the registry.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct GovernanceCitizen {
    pub(crate) cid_number: String,
    pub(crate) family_name: String,
    pub(crate) given_name: String,
    pub(crate) account_id: Option<String>,
}
// 私权机构类别字符串真源，既有值不变；此处不解析CID或地区。 / The original source of the private rights institution category string, the existing value remains unchanged; CID or region is not parsed here.
pub const PRIVATE_TYPE_SOLE: &str = "SOLE";
pub const PRIVATE_TYPE_PARTNERSHIP: &str = "PARTNERSHIP";
pub const PRIVATE_TYPE_COMPANY: &str = "COMPANY";
pub const PRIVATE_TYPE_CORPORATION: &str = "CORPORATION";
pub const PRIVATE_TYPE_WELFARE: &str = "WELFARE";
pub const PRIVATE_TYPE_ASSOCIATION: &str = "ASSOCIATION";

/// 由私权机构码反推 private_type 展示码(如 `SFGY` → `WELFARE`)。 / Push back the private_type display code (such as `SFGY` → `WELFARE`) by the private rights institution code.
///
/// 链上 Institutions 只存机构码,不存 private_type —— 后者是按机构码确定性派生的业务分类。 / On the chain, Institutions only store the institution code, not private_type - the latter is a business classification derived from the certainty of the institution code.
/// 联邦 drill-in 把纯链上私权机构投影进本地库时,本地无既有行可继承 private_type,必须据机构码 / Federal drill-in When the private authority on the pure chain is projected into the local library, there is no local existing line to inherit private_type, which must be based on the institution code.
/// 回填,否则私权列表 SQL 的 `private_type IS NOT NULL` 会把纯投影的私权机构(如创世公民链 / Fill back, otherwise the `private_type IS NOT NULL` of the private rights list SQL will put the purely projected private rights institutions (such as Genesis CitizenChain)
/// 技术发展基金会 SFGY)挡在列表外。非私权机构码返回 `None`(不写 private_type)。 / Technology Development Foundation SFGY) is out of the list. The non-private institution code returns `None` (not write private_type).
pub fn private_type_code_from_institution_code(institution_code: &str) -> Option<&'static str> {
    match institution_code {
        "SFGT" => Some(PRIVATE_TYPE_SOLE),
        "SFGP" | "SFLP" => Some(PRIVATE_TYPE_PARTNERSHIP),
        "SFGQ" => Some(PRIVATE_TYPE_COMPANY),
        "SFGF" => Some(PRIVATE_TYPE_CORPORATION),
        "SFGY" => Some(PRIVATE_TYPE_WELFARE),
        "SFAS" => Some(PRIVATE_TYPE_ASSOCIATION),
        _ => None,
    }
}
#[cfg(test)]
mod private_type_tests {
    orgs_tests!(institutions_model_private_type_tests);
}

pub(crate) fn institution_category_text(category: crate::cid::InstitutionCategory) -> &'static str {
    match category {
        crate::cid::InstitutionCategory::GovInstitution => "GOV_INSTITUTION",
        crate::cid::InstitutionCategory::PrivateInstitution => "PRIVATE_INSTITUTION",
    }
}

pub(crate) fn institution_category_from_text(category: &str) -> Option<crate::cid::InstitutionCategory> {
    match category {
        "GOV_INSTITUTION" => Some(crate::cid::InstitutionCategory::GovInstitution),
        "PRIVATE_INSTITUTION" => Some(crate::cid::InstitutionCategory::PrivateInstitution),
        _ => None,
    }
}

pub(crate) fn institution_row_from_record(
    inst: &crate::institutions::Institution,
    account_count: usize,
    creator_family_name: Option<String>,
    creator_given_name: Option<String>,
    creator_institution_code: Option<String>,
) -> crate::institutions::InstitutionListRow {
    crate::institutions::InstitutionListRow {
        status: inst.status.clone(),
        subject_property: inst.subject_property.clone(),
        cid_number: inst.cid_number.clone(),
        full_name: inst.full_name.clone(),
        short_name: inst.short_name.clone(),
        full_name_zh: inst.full_name_zh.clone(),
        short_name_zh: inst.short_name_zh.clone(),
        full_name_en: inst.full_name_en.clone(),
        short_name_en: inst.short_name_en.clone(),
        category: inst.category,
        p1: inst.p1.clone(),
        province_name: inst.province_name.clone(),
        city_name: inst.city_name.clone(),
        town_name: inst.town_name.clone(),
        institution_code: inst.institution_code.clone(),
        education_type: inst.education_type.clone(),
        private_type: inst.private_type.clone(),
        partnership_kind: inst.partnership_kind.clone(),
        has_legal_personality: inst.has_legal_personality,
        parent_cid_number: inst.parent_cid_number.clone(),
        registrar_cid_number: None,
        can_manage_registration: None,
        account_count,
        created_at: inst.created_at,
        creator_family_name,
        creator_given_name,
        creator_institution_code,
    }
}

/// 按所选列名返回解码错误，供共用连接池继续处理后续查询。 / Return decoding errors by selected column so the shared pool can continue serving queries.
pub(crate) fn institution_column<'a, T: postgres::types::FromSql<'a>>(
    row: &'a postgres::Row,
    column: &str,
) -> Result<T, String> {
    row.try_get(column)
        .map_err(|error| format!("institution column {column}: {error}"))
}

pub(crate) fn institution_row_from_pg_row(
    row: &postgres::Row,
) -> Result<crate::institutions::InstitutionListRow, String> {
    let category_text: String = institution_column(row, "subject_kind")?;
    let category = institution_category_from_text(category_text.as_str())
        .ok_or_else(|| format!("invalid institution category: {category_text}"))?;
    let account_count: i64 = institution_column(row, "account_count")?;
    // 省/市/镇名字按 code 现场从 china.sqlite 派生,库里不存名字副本(行政区目录)。 / The name of the province/city/town is derived from china.sqlite according to the code workspace, and there is no copy of the name in the library (administrative administrative directory).
    let province_code: String = institution_column(row, "province_code")?;
    let city_code: Option<String> = institution_column(row, "city_code")?;
    let town_code: Option<String> = institution_column(row, "town_code")?;
    let (province_name, city_name, town_name) = crate::cid::china::area_display_names(
        province_code.as_str(),
        city_code.as_deref(),
        town_code.as_deref(),
    );
    let institution_code: String = institution_column(row, "institution_code")?;
    let inst = crate::institutions::Institution {
        status: institution_column(row, "state_code")?,
        chain_status: institution_column(row, "chain_status")?,
        subject_property: crate::institutions::Institution::subject_property_for_code(
            &institution_code,
        )?,
        cid_number: institution_column(row, "cid_number")?,
        full_name: institution_column(row, "full_name")?,
        short_name: institution_column(row, "short_name")?,
        full_name_zh: institution_column(row, "full_name_zh")?,
        short_name_zh: institution_column(row, "short_name_zh")?,
        full_name_en: institution_column(row, "full_name_en")?,
        short_name_en: institution_column(row, "short_name_en")?,
        category,
        p1: institution_column(row, "profit_kind")?,
        province_name,
        city_name,
        town_name,
        province_code,
        city_code: city_code.unwrap_or_default(),
        town_code: town_code.unwrap_or_default(),
        institution_code,
        education_type: institution_column(row, "education_type")?,
        private_type: institution_column(row, "private_type")?,
        partnership_kind: institution_column(row, "partnership_kind")?,
        has_legal_personality: institution_column(row, "legal_personality")?,
        parent_cid_number: institution_column(row, "parent_cid")?,
        legal_representative: None,
        photo_path: None,
        photo_name: None,
        photo_mime: None,
        photo_size: None,
        creator_account_id: institution_column(row, "creator_account")?,
        created_at: institution_column(row, "created_at")?,
    };
    let mut item = institution_row_from_record(
        &inst,
        usize::try_from(account_count).unwrap_or(0),
        None,
        None,
        None,
    );
    item.registrar_cid_number = institution_column(row, "registrar_cid")?;
    Ok(item)
}

pub(crate) fn institution_from_subject_row(
    row: &postgres::Row,
) -> Result<crate::institutions::Institution, String> {
    let category_text: String = institution_column(row, "subject_kind")?;
    let category = institution_category_from_text(category_text.as_str())
        .ok_or_else(|| format!("invalid institution category: {category_text}"))?;
    let photo_size: Option<i64> = institution_column(row, "photo_size")?;
    // 省/市/镇名字按 code 现场从 china.sqlite 派生,DTO 仍带名字,库里不存名字副本(行政区目录)。 / The name of the province/city/town is derived from china.sqlite according to the code workspace. DTO still has the name, and there is no copy of the name in the library (administrict directory).
    let province_code: String = institution_column(row, "province_code")?;
    let city_code: Option<String> = institution_column(row, "city_code")?;
    let town_code: Option<String> = institution_column(row, "town_code")?;
    let (province_name, city_name, town_name) = crate::cid::china::area_display_names(
        province_code.as_str(),
        city_code.as_deref(),
        town_code.as_deref(),
    );
    let institution_code: String = institution_column(row, "institution_code")?;
    Ok(crate::institutions::Institution {
        status: institution_column(row, "state_code")?,
        chain_status: institution_column(row, "chain_status")?,
        subject_property: crate::institutions::Institution::subject_property_for_code(
            &institution_code,
        )?,
        cid_number: institution_column(row, "cid_number")?,
        full_name: institution_column(row, "full_name")?,
        short_name: institution_column(row, "short_name")?,
        full_name_zh: institution_column(row, "full_name_zh")?,
        short_name_zh: institution_column(row, "short_name_zh")?,
        full_name_en: institution_column(row, "full_name_en")?,
        short_name_en: institution_column(row, "short_name_en")?,
        category,
        p1: institution_column(row, "profit_kind")?,
        province_name,
        city_name,
        town_name,
        province_code,
        city_code: city_code.unwrap_or_default(),
        town_code: town_code.unwrap_or_default(),
        institution_code,
        education_type: institution_column(row, "education_type")?,
        private_type: institution_column(row, "private_type")?,
        partnership_kind: institution_column(row, "partnership_kind")?,
        has_legal_personality: institution_column(row, "legal_personality")?,
        parent_cid_number: institution_column(row, "parent_cid")?,
        legal_representative: match (
            institution_column::<Option<String>>(row, "family_name")?,
            institution_column::<Option<String>>(row, "given_name")?,
            institution_column::<Option<String>>(row, "representative_cid")?,
            institution_column::<Option<String>>(row, "representative_account")?,
        ) {
            (Some(family_name), Some(given_name), Some(cid_number), account_id) => {
                Some(crate::institutions::LegalRepresentative {
                    family_name,
                    given_name,
                    cid_number,
                    account_id,
                })
            }
            (None, None, None, None) => None,
            _ => return Err("incomplete legal representative projection".to_string()),
        },
        photo_path: institution_column(row, "file_path")?,
        photo_name: institution_column(row, "file_name")?,
        photo_mime: institution_column(row, "mime_type")?,
        photo_size: photo_size.and_then(|value| u64::try_from(value).ok()),
        creator_account_id: institution_column(row, "creator_account")?,
        created_at: institution_column(row, "created_at")?,
    })
}

pub(crate) use roles::configuration_state_at;

use crate::cid::canonical_search_cid;
use crate::{offset_page_from_window, PageResult};
use chrono::{DateTime, Utc};

/// 工作台的数据访问上下文，库路由和连接池由 onpsql 管理。
#[derive(Clone)]
pub struct Db {
    pub(crate) store: onpsql::Store,
    workers: onpsql::Pool,
    worker_subject: Option<String>,
    #[cfg(test)]
    pub(crate) role_snapshot: std::sync::Arc<std::sync::Mutex<Option<crate::authentication::login::AdminAuthContext>>>,
    #[cfg(test)]
    pub(crate) role_permissions: std::sync::Arc<std::sync::Mutex<Vec<entitybase::RoleBusinessPermission<Vec<u8>, Vec<u8>, Vec<u8>>>>>,
}

impl Db {
    pub(crate) fn open(url: &str) -> Result<Self, String> {
        Self::from_pool(onpsql::Store::open(url)?)
    }

    pub(crate) fn from_pool(store: onpsql::Store) -> Result<Self, String> {
        Ok(Self {
            worker_subject: None,
            workers: store.isolated_pool().unwrap_or_else(onpsql::Pool::empty),
            store,
            #[cfg(test)]
            role_snapshot: std::sync::Arc::new(std::sync::Mutex::new(None)),
            #[cfg(test)]
            role_permissions: std::sync::Arc::new(std::sync::Mutex::new(Vec::new())),
        })
    }

    #[track_caller]
    pub fn with_client<R: Send>(
        &self, op: impl FnOnce(&mut postgres::Client) -> Result<R, String> + Send,
    ) -> Result<R, String> {
        // 固定主体的索引连接不得被外层管理员请求的任务局部连接覆盖。
        if self.worker_subject.is_some() { return self.workers.with_client(op); }
        self.store.with_scoped_client(&self.workers, op)
    }

    /// 只有绑定固定主体的后台任务可使用此值，浏览器不能指定索引归属。
    pub fn worker_subject(&self) -> Option<&str> {
        self.worker_subject.as_deref()
    }

    /// 公开目录和全链流水固定归属创世声明的联邦注册局，与登录主体无关。
    pub fn public_index(&self) -> Result<Self, String> {
        let cid = genesis::cid::country::country_zf::FEDERAL_REGISTRY_CID;
        let mut db = self.clone();
        db.workers = self.store.subject(cid, onpsql::institution::Application::Registry)?;
        db.worker_subject = Some(cid.to_owned());
        Ok(db)
    }

    /// 只打开最终块登记关系指向的既有注册局库，不为外部查询创建任意主体库。
    pub async fn citizen_registry(&self, identity: &str, account: &str) -> Result<Self, String> {
        if !self.store.is_routed() { return Ok(self.clone()); }
        let view = crate::chain_runtime::FinalizedChainView::connect().await?;
        let person = if account.is_empty() {
            crate::cid::canonical_person_search_cid(identity).ok_or("无效人员 CID")?
        } else {
            let wallet = crate::parse_account_id_bytes(account).ok_or("账户格式无效")?;
            let (cid, _) = crate::chain_identity::read_personal_wallet_at(&view.storage(), wallet)
                .await?.ok_or("当前账户无绑定人员")?;
            if !identity.is_empty() && identity != cid { return Err("查询主体不匹配".into()); }
            cid
        };
        let snapshot = crate::chain_identity::read_citizen_identity_at(&person, Some(view.hash())).await?;
        if snapshot.genesis_hash != view.genesis() { return Err("链身份已改变".into()); }
        let registrar = snapshot.registrar_cid_number.ok_or("无登记注册局")?;
        let cid = std::str::from_utf8(&registrar).map_err(|_| "登记注册局无效")?;
        if !matches!(crate::onauth::subject_module(cid)?, onpsql::institution::Application::Registry) {
            return Err("登记机构不是注册局".into());
        }
        self.worker_database(cid, onpsql::institution::Application::Registry)
    }

    pub(crate) fn worker_database(&self, cid: &str, module: onpsql::institution::Application) -> Result<Self, String> {
        let mut db = self.clone();
        db.workers = self.store.existing(cid, module)?;
        db.worker_subject = Some(cid.to_owned());
        Ok(db)
    }

    pub(crate) async fn institution<T>(
        &self, cid: &str, call: impl std::future::Future<Output = T>,
    ) -> Result<T, String> {
        self.store.scope(cid, crate::onauth::subject_module(cid)?, call).await
    }
}

#[cfg(any(test, feature = "test-support"))]
database_fixtures!(isolated);

// 读取治理公民资料并映射结构化数据库记录。 / Read governance citizen data and map structured database records.

impl Db {
    /// 机构治理按账户读取最小身份投影，沿用原查询的空值、修剪和最新记录语义。 / Institutional governance reads the minimum identity projection by account, and follows the empty value, trimming and latest record semantics of the original query.

    /// 法定代表人治理按CID读取同一最小身份投影，不依赖注册局二进制。 / The legal representative governance reads the same minimum identity projection according to CID and does not rely on the registry binary.
    pub(crate) fn find_governance_citizen_by_cid(
        &self,
        cid_number: &str,
    ) -> Result<Option<crate::institutions::GovernanceCitizen>, String> {
        let cid_number = cid_number.trim().to_string();
        if cid_number.is_empty() {
            return Ok(None);
        }
        self.with_client(move |conn| {
            let row = conn
                .read_optional(
                    onpsql::db::sql::institutions::FIND_GOVERNANCE_CITIZEN_BY_CID_SELECT,
                    &[&cid_number],
                )
                .map_err(|e| format!("query governance citizen by cid failed: {e}"))?;
            Ok(row.as_ref().map(governance_citizen_from_row))
        })
    }

    pub(crate) fn full_name_exists(
        &self,
        full_name: &str,
        province_code: Option<&str>,
        city_code: Option<&str>,
        exclude_cid_number: Option<&str>,
    ) -> Result<bool, String> {
        let full_name = full_name.trim().to_string();
        let province_code = province_code.map(str::to_string);
        let city_code = city_code.map(str::to_string);
        let exclude_cid_number = exclude_cid_number.map(str::to_string);
        self.with_client(move |conn| {
            let row = conn
                .read_one(
                    onpsql::db::sql::institutions::FULL_NAME_EXISTS_SELECT,
                    &[
                        &full_name,
                        &province_code,
                        &city_code,
                        &exclude_cid_number,
                    ],
                )
                .map_err(|e| format!("query full_name conflict failed: {e}"))?;
            Ok(row.get(0))
        })
    }

    pub fn get_institution_with_accounts(
        &self,
        cid_number: &str,
    ) -> Result<
        Option<(
            crate::institutions::Institution,
            Vec<crate::institutions::InstitutionAccount>,
        )>,
        String,
    > {
        let cid_number = cid_number.trim().to_string();
        self.with_client(move |conn| Self::get_institution_with_accounts_conn(conn, &cid_number))
    }

    /// 机构信息只更新所属法人；不回写旧快照中的名称、法代或照片。 / Update only the parent without writing back names, representatives or photos from a stale snapshot.
    pub(crate) fn update_institution_parent(
        &self,
        expected: &crate::institutions::Institution,
        parent_cid_number: Option<Option<&str>>,
    ) -> Result<Option<crate::institutions::Institution>, String> {
        let expected = expected.clone();
        let parent = parent_cid_number.map(|parent| parent.map(str::to_string));
        self.with_client(move |conn| {
            let mut tx = conn.begin().map_err(|e| e.to_string())?;
            crate::authentication::repo::lock_node_binding_conn(&mut tx)?;
            // 保存期间锁定目标，只比较所属法人校验依赖的身份、地域、属性和原父级。 / Lock the target and retain the identity, locality, profit and parent used by validation.
            let row = tx.read_optional(
                onpsql::db::sql::institutions::UPDATE_INSTITUTION_PARENT_SELECT,
                &[&expected.province_code, &expected.cid_number, &expected.institution_code,
                  &expected.p1, &expected.city_code, &expected.town_code,
                  &expected.parent_cid_number, &expected.status],
            ).map_err(|e| format!("lock institution information failed: {e}"))?;
            if row.is_none() { return Ok(None); }
            if let Some(parent) = parent {
                tx.write_rows(
                    onpsql::db::sql::institutions::UPDATE_INSTITUTION_PARENT_UPDATE,
                    &[&parent, &expected.province_code, &expected.cid_number],
                ).map_err(|e| format!("update institution parent failed: {e}"))?;
            }
            let stored = Self::get_institution_with_accounts_conn(&mut tx, &expected.cid_number)?
                .map(|(institution, _)| institution);
            tx.commit().map_err(|e| format!("commit institution information failed: {e}"))?;
            Ok(stored)
        })
    }

    pub(crate) fn chain_public_institution_cid_by_code(
        &self,
        institution_code: &str,
    ) -> Result<Option<String>, String> {
        let institution_code = institution_code.trim().to_string();
        self.with_client(move |conn| {
            let rows = conn
                .read_rows(
                    onpsql::db::sql::institutions::CHAIN_PUBLIC_INSTITUTION_CID_BY_CODE_SELECT,
                    &[&institution_code],
                )
                .map_err(|e| {
                    format!(
                        "query chain public institution by code failed: {}",
                        onpsql::postgres_error_text(&e)
                    )
                })?;
            if rows.len() > 1 {
                return Err(format!(
                    "chain public institution code {institution_code} is not unique in local projection"
                ));
            }
            rows.first()
                .map(|row| crate::institutions::institution_column(row, "cid_number"))
                .transpose()
                .map_err(|error| format!("decode federal registry code failed: {error}"))
        })
    }

    /// `get_institution_with_accounts` 的 conn 级版本,供已持有连接的 / The conn-level version of `get_institution_with_accounts`, for those who have been connected
    /// 注册局动作派发(workspace/actions.rs 注销校验）直接复用,避免嵌套 with_client。 / The workspace/actions.rs logout verification is directly reused to avoid nesting with_client.
    pub(crate) fn get_institution_with_accounts_conn(
        conn: &mut impl postgres::GenericClient,
        cid_number: &str,
    ) -> Result<
        Option<(
            crate::institutions::Institution,
            Vec<crate::institutions::InstitutionAccount>,
        )>,
        String,
    > {
        use crate::institutions::institution_column;
        let cid_number = cid_number.trim().to_string();
        {
            let row = conn
                .read_optional(
                    onpsql::db::sql::institutions::GET_INSTITUTION_WITH_ACCOUNTS_CONN_SELECT,
                    &[&cid_number],
                )
                .map_err(|e| format!("query institution failed: {e}"))?;
            let Some(row) = row else {
                return Ok(None);
            };
            let inst = institution_from_subject_row(&row)
                .map_err(|error| format!("decode institution detail failed: {error}"))?;
            let account_rows = conn
                .read_rows(
                    onpsql::db::sql::institutions::GET_INSTITUTION_WITH_ACCOUNTS_CONN_SELECT_2,
                    &[&cid_number],
                )
                .map_err(|e| format!("query institution accounts failed: {e}"))?;
            let mut accounts = Vec::with_capacity(account_rows.len());
            for row in account_rows {
                accounts.push(crate::institutions::InstitutionAccount {
                    cid_number: institution_column(&row, "cid_number")?,
                    account_name: institution_column(&row, "account_name")?,
                    account_id: institution_column(&row, "account_id")?,
                    creator_account_id: None,
                    created_at: institution_column(&row, "created_at")?,
                });
            }
            Ok(Some((inst, accounts)))
        }
    }

    /// 与读合并投影共用 CID 事务锁，避免同 CID 并发创建或链下正本被旧快照覆盖。 / Share the CID transaction lock with the read merger projection to avoid simultaneous creation with CID or the under-chain original being overwritten by the old snapshot.

    /// last_value 保存最后已分配值；首次启用只在原子插入时接续既有最大 ID。 / last_value saves the last allocated value; enable the existing maximum ID only when the atom is inserted for the first time.

    pub fn upsert_institution_row(
        &self,
        inst: &crate::institutions::Institution,
    ) -> Result<(), String> {
        let inst = inst.clone();
        self.with_client(move |conn| {
            let mut tx = conn
                .begin()
                .map_err(|e| format!("begin institution write failed: {e}"))?;
            crate::authentication::repo::lock_node_binding_conn(&mut tx)?;
            Self::upsert_target_subject_rows(&mut tx, &inst)?;
            tx.commit()
                .map_err(|e| format!("commit institution write failed: {e}"))
        })
    }

    pub fn search_legal_representative_citizens_in_scope(
        &self,
        q: &str,
        page_size: usize,
        scope: &crate::institutions::LegalRepresentativeCitizenScope,
    ) -> Result<Vec<String>, String> {
        let q = q.trim().to_string();
        let province_code = scope.province_code().map(str::to_string);
        let city_code = scope.city_code().map(str::to_string);
        self.with_client(move |conn| {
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

    pub fn persist_registered_institution(
        tx: &mut postgres::Transaction<'_>,
        inst: &crate::institutions::Institution,
        registrar: &str,
        accounts: &[crate::chain_runtime::OnChainInstitutionAccount],
    ) -> Result<(), String> {
        Self::upsert_target_subject_rows(tx, inst)?;
        tx.write_rows(
            onpsql::db::sql::institutions::PERSIST_REGISTERED_INSTITUTION_UPDATE,
            &[&inst.province_code, &inst.cid_number, &registrar],
        ).map_err(|error| error.to_string())?;
        for account in accounts {
            if account.cid_number != inst.cid_number.as_bytes() {
                return Err("confirmed institution account CID mismatch".into());
            }
            let account_name = std::str::from_utf8(&account.account_name).map_err(|error| error.to_string())?;
            let account_id = format!("0x{}", hex::encode(account.account_id));
            tx.write_rows(
                onpsql::db::sql::institutions::PERSIST_REGISTERED_INSTITUTION_INSERT,
                &[&inst.cid_number, &inst.province_code, &inst.city_code, &account_name, &account_id, &inst.created_at],
            ).map_err(|error| error.to_string())?;
        }
        Ok(())
    }

    pub(crate) fn upsert_target_subject_rows<C: postgres::GenericClient>(
        conn: &mut C,
        inst: &crate::institutions::Institution,
    ) -> Result<(), String> {
        let kind = match inst.category {
            crate::cid::InstitutionCategory::PrivateInstitution => "PRIVATE",
            crate::cid::InstitutionCategory::GovInstitution => "PUBLIC",
        };
        let province_code = inst.province_code.clone();
        let city_code = if inst.city_code == "000" || inst.city_code.is_empty() {
            None
        } else {
            Some(inst.city_code.clone())
        };
        let town_code = if inst.town_code.trim().is_empty() {
            None
        } else {
            Some(inst.town_code.clone())
        };
        Self::upsert_target_id_row(
            conn,
            inst.cid_number.as_str(),
            kind,
            province_code.as_str(),
            city_code.as_deref(),
        )?;
        Self::delete_target_rows_outside_scope(
            conn,
            "subject",
            inst.cid_number.as_str(),
            province_code.as_str(),
        )?;
        let category = institution_category_text(inst.category);
        // 行政区名字不入库(china.sqlite 单源),只写 province_code/city_code/town_code。 / The name of the administrative district is not included in the library (china.sqlite single source), only write province_code/city_code/town_code.
        conn.write_rows(
            onpsql::db::sql::institutions::UPSERT_TARGET_SUBJECT_ROWS_INSERT,
            &[
                &inst.cid_number,
                &kind,
                &inst.full_name,
                &inst.short_name,
                &category,
                &inst.p1,
                &inst.province_code,
                &inst.city_code,
                &inst.town_code,
                &inst.institution_code,
                &inst.education_type,
                &inst.private_type,
                &inst.partnership_kind,
                &inst.has_legal_personality,
                &inst.parent_cid_number,
                &inst.legal_representative.as_ref().map(|value| value.family_name.as_str()),
                &inst.legal_representative.as_ref().map(|value| value.given_name.as_str()),
                &inst.legal_representative.as_ref().map(|value| value.cid_number.as_str()),
                &inst.legal_representative.as_ref().and_then(|value| value.account_id.as_deref()),
                &inst.creator_account_id,
                &inst.created_at,
                &inst.status,
                &inst.chain_status,
                &inst.full_name_zh,
                &inst.short_name_zh,
                &inst.full_name_en,
                &inst.short_name_en,
            ],
        )
        .map_err(|e| format!("upsert subjects failed: {e}"))?;

        if inst.category == crate::cid::InstitutionCategory::PrivateInstitution {
            // 私权事实唯一保存于subject；类别切换仍清理公权扩展。 / The fact of private rights is only stored in the subject; category switching still cleans up the expansion of public rights.
            conn.write_rows(
                onpsql::db::sql::institutions::UPSERT_TARGET_SUBJECT_ROWS_DELETE,
                &[&inst.cid_number],
            )
            .map_err(|e| format!("delete gov row for private subject failed: {e}"))?;
        } else {
            Self::delete_target_rows_outside_scope(
                conn,
                "government",
                inst.cid_number.as_str(),
                province_code.as_str(),
            )?;
            conn.write_rows(
                onpsql::db::sql::institutions::UPSERT_TARGET_SUBJECT_ROWS_INSERT_2,
                &[
                    &inst.cid_number,
                    &province_code,
                    &city_code,
                    &town_code,
                    &inst.institution_code,
                ],
            )
            .map_err(|e| format!("upsert gov failed: {e}"))?;
        }
        Ok(())
    }

    /// 机构文档(InstitutionDocument)按其机构 CID 的省/市分区。复用 genesis 的 CID 规则 / Institution Document (InstitutionDocument) according to the provincial/municial subdivision of its institution CID. Reuse genesis CID single source
    /// `cid_scope_codes`(机构 CID R5 = 省2 + 市3;人主体 CID 去地域化 → Err)。 / `cid_scope_codes` (institution CID R5 = province 2 + city 3; human body CID de-regionalization → Err).
    /// 仅收机构 CID;人主体 CID 或畸形号落兜底 "ZS"/None,不把号段误读成区划码。 / Accept only institution CIDs; personal-subject CIDs or malformed numbers fall back to ZS/None instead of misreading number segments as administrative codes.
    pub fn scope_codes_from_cid(cid_number: &str) -> (String, Option<String>) {
        let Ok((province, city)) = genesis::cid::number::cid_scope_codes(cid_number.as_bytes())
        else {
            return ("ZS".to_string(), None);
        };
        let province_code = String::from_utf8_lossy(&province).into_owned();
        let city_code = if &city == b"000" {
            None
        } else {
            Some(String::from_utf8_lossy(&city).into_owned())
        };
        (province_code, city_code)
    }

    // 删除所有不合规 CID 号在各号承载表里的行。判定唯一标准 = / Delete all rows of non-compliant CID numbers in the carrier table of each number. The only criterion for judging =
    // 过不了 `crate::cid::validate_cid_number_format`。 / Can't pass `crate::cid::validate_cid_number_format`.
    // dry_run 时在事务内删完即回滚,只回报计数,不改库。 / For dry_run, perform the deletions inside a transaction and then roll it back; report only the count and leave the database unchanged.
    pub(crate) fn purge_legacy_cid_rows(&self, dry_run: bool) -> Result<PurgeReport, String> {
        // 号承载表清单,无外键约束,删除顺序无关;主登记表 ids 放最后。 / The number carries the list of tables, no foreign key constraints, and the deletion order is irrelevant; the main registration form ids is placed at the end.
        const CID_TABLES: [&str; 7] = [
            "subject",
            "citizen",
            "document",
            "government",
            "account",
            "attachment",
            "identity",
        ];
        self.with_client(move |conn| {
            // 1. 收集号全集与 kind(ids 为准,subjects 补孤儿)。 / 1. Collection number complete collection and kind (ids shall prevail, subjects supplement orphans).
            let mut kind_by_cid: std::collections::HashMap<String, String> =
                std::collections::HashMap::new();
            for row in conn
                .read_rows(onpsql::db::sql::institutions::PURGE_LEGACY_CID_ROWS_SELECT, &[])
                .map_err(|e| format!("scan ids failed: {e}"))?
            {
                kind_by_cid.entry(row.get(0)).or_insert_with(|| row.get(1));
            }
            for row in conn
                .read_rows(onpsql::db::sql::institutions::PURGE_LEGACY_CID_ROWS_SELECT_2, &[])
                .map_err(|e| format!("scan subjects failed: {e}"))?
            {
                kind_by_cid.entry(row.get(0)).or_insert_with(|| row.get(1));
            }

            // 2. 筛旧号:过不了新格式校验的即旧号。 / 2. Screening the old number: If it cannot pass the new format verification, it is the old account.
            let legacy: Vec<String> = kind_by_cid
                .keys()
                .filter(|cid| crate::cid::validate_cid_number_format(cid).is_err())
                .cloned()
                .collect();
            let private_count = legacy
                .iter()
                .filter(|cid| kind_by_cid.get(*cid).map(String::as_str) == Some("PRIVATE"))
                .count();
            let citizen_count = legacy
                .iter()
                .filter(|cid| kind_by_cid.get(*cid).map(String::as_str) == Some("CITIZEN"))
                .count();

            if legacy.is_empty() {
                return Ok(PurgeReport {
                    legacy_count: 0,
                    private_count: 0,
                    citizen_count: 0,
                    per_table_deleted: CID_TABLES.iter().map(|table| (*table, 0)).collect(),
                    dry_run,
                });
            }

            // 3. 一事务内逐表删除,记录各表行数。 / 3. Delete table by table in a transaction and record the number of rows in each table.
            let mut tx = conn
                .begin()
                .map_err(|e| format!("begin purge legacy cid tx failed: {e}"))?;
            let mut per_table_deleted = Vec::with_capacity(CID_TABLES.len());
            for table in CID_TABLES {
                let sql = onpsql::db::sql::institutions::delete_legacy_rows(table)?;
                let deleted = tx
                    .write_rows(sql.as_str(), &[&legacy])
                    .map_err(|e| format!("delete legacy cid from {table} failed: {e}"))?;
                per_table_deleted.push((table, deleted));
            }
            if dry_run {
                tx.rollback()
                    .map_err(|e| format!("rollback purge legacy cid dry-run failed: {e}"))?;
            } else {
                tx.commit()
                    .map_err(|e| format!("commit purge legacy cid failed: {e}"))?;
            }

            Ok(PurgeReport {
                legacy_count: legacy.len(),
                private_count,
                citizen_count,
                per_table_deleted,
                dry_run,
            })
        })
    }

    // 扫出"孤儿机构"——subjects 中 town_code 非空、但该 / Scan out the "orphan institution" - the town_code in the subjects is not empty, but should
    // (province_code,city_code,town_code) 三元组在行政区划真源 china.sqlite 里不存在 / (province_code,city_code,town_code) The triplet does not exist in the administrative division true source china.sqlite
    // (town_code 指向已退役的镇)。判定只走 / (town_code points to the retired town). Judged to just go
    // 进程内内存树(crate::cid::china::town_exists),不在 PG 里 join china 数据(PG 无 towns 表)。 / The in-process memory tree (crate::cid::china::town_exists) does not join china data in PG (PG does not have towns table).
    // 白名单:town_code 为空/NULL 的行(市级机构/储委会/部委合法态)永远不是孤儿,直接跳过。 / Whitelist: town_code is empty/NULL line (municipal institutions/preservative committee/ministrial legal state) is never an orphan, skip it directly.
    // 只读扫描,不改库;删除由调用方拿到 cid 列表后逐省级联删。 / Read-only scan, do not change the library; deletion is deleted by provincial level after the caller gets the cid list.
    pub(crate) fn scan_orphan_institutions(&self) -> Result<Vec<OrphanInstitution>, String> {
        self.with_client(move |conn| {
            let rows = conn
                .read_rows(
                    onpsql::db::sql::institutions::SCAN_ORPHAN_INSTITUTIONS_SELECT,
                    &[],
                )
                .map_err(|e| {
                    format!(
                        "scan subjects for orphan institutions failed: {}",
                        onpsql::postgres_error_text(&e)
                    )
                })?;
            let mut orphans = Vec::new();
            for row in rows {
                let province_code: String = row.get(0);
                let cid_number: String = row.get(1);
                let kind: String = row.get(2);
                let city_code: String = row.get(3);
                let town_code: String = row.get(4);
                let town_name: String = row.get(5);
                let category: String = row.get(6);
                let institution_code: String = row.get(7);
                // 白名单:空 town_code 已在 SQL 过滤;此处再调 town_exists 内存树判定。 / Whitelist: empty town_code has been filtered in SQL; then adjust the town_exists memory tree judgment here.
                if crate::cid::china::town_exists(&province_code, &city_code, &town_code) {
                    continue;
                }
                orphans.push(OrphanInstitution {
                    province_code,
                    cid_number,
                    kind,
                    city_code,
                    town_code,
                    town_name,
                    category,
                    institution_code,
                });
            }
            Ok(orphans)
        })
    }

    // 把待删孤儿行(subject/government/account)文本导出到备份文件,删除唯一回滚保证。 / Export the text of the orphan line to be deleted (subject/government/account) to the backup file and delete the unique rollback guarantee.
    // 用 COPY ... TO STDOUT 抓 TSV(不依赖 pg_dump 外部进程),每张表一段,带表名分隔头。 / Use COPY... TO STDOUT grabs TSV (not dependent on pg_dump external process), each table segment, with table name separator.
    // 仅命中传入 cid 集合内的行(逐省 province_code + cid ANY 过滤),不会导出无关数据。 / Only hit the lines in the incoming cid set (provincial province_code + cid ANY filtering), and irrelevant data will not be exported.
    pub(crate) fn export_orphan_backup(
        &self,
        by_province: &std::collections::BTreeMap<String, Vec<String>>,
        backup_path: &str,
    ) -> Result<(), String> {
        use std::io::Write;
        let by_province = by_province.clone();
        let backup_path = backup_path.to_string();
        self.with_client(move |conn| {
            let mut file = std::fs::File::create(&backup_path)
                .map_err(|e| format!("create orphan backup file {backup_path} failed: {e}"))?;
            writeln!(
                file,
                "-- cid purge-orphan-institutions backup\n-- 删除前导出的待删孤儿行(TSV/COPY 格式),删除唯一回滚保证。"
            )
            .map_err(|e| format!("write orphan backup header failed: {e}"))?;
            // 按 (表, 主键关联列) 分别导出;subject/government/account 用 cid_number, / Press (table, primary key association column) to export separately; subject/government/account use cid_number,
            // docs 用 cid_number,audit 用 target_cid。 / Docs use cid_number, audit use target_cid.
            const EXPORTS: [(&str, &str); 5] = [
                ("subject", "cid_number"),
                ("government", "cid_number"),
                ("account", "cid_number"),
                ("attachment", "cid_number"),
                ("audit", "target_cid"),
            ];
            for (province, cids) in &by_province {
                for (table, key_col) in EXPORTS {
                    writeln!(file, "-- TABLE={table} P_CODE={province}")
                        .map_err(|e| format!("write orphan backup table header failed: {e}"))?;
                    let copy_sql = format!(
                        "COPY (SELECT * FROM {table} WHERE province_code = '{province}' AND {key_col} = ANY(ARRAY[{}])) TO STDOUT",
                        cids
                            .iter()
                            .map(|s| format!("'{}'", s.replace('\'', "''")))
                            .collect::<Vec<_>>()
                            .join(", ")
                    );
                    let mut reader = conn
                        .copy_out(copy_sql.as_str())
                        .map_err(|e| format!("copy out {table} for orphan backup failed: {e}"))?;
                    std::io::copy(&mut reader, &mut file)
                        .map_err(|e| format!("stream {table} copy to orphan backup failed: {e}"))?;
                }
            }
            file.flush()
                .map_err(|e| format!("flush orphan backup file failed: {e}"))?;
            Ok(())
        })
    }

    // 逐省单事务级联删孤儿机构。每省一条事务,WHERE province_code=$1 命中子分区, / Delete orphan institutions in a province-by-provincial single affairs. Each province has a transaction, WHERE province_code=$1 hit the sub-division,
    // cid_number = ANY($2) 限定本省孤儿集合;禁止跨省一条 SQL。级联删顺序遵守关联依赖: / cid_number = ANY($2) Limit the collection of orphans in the province; prohibit a cross-provincial SQL. The order of dassing deletion complies with the associated dependencies:
    // account → attachment → audit → government → identity → subject(子承载表先删,主登记表 ids / Account → attachment → audit → government → identity → subject (the sub-carrying table is deleted first, the main registration form ids
    // 与父表subject最后)。两类CID仍共同用于清理主体及关联记录。 / And the parent table subject at the end). The two types of CID are still commonly used to clean up the subject and associated records.
    // audit 关联列为 target_cid。ids 表不分区,仅按 cid_number 删。 / The audit association column is target_cid. The ids table is not partitioned, and only click cid_number to delete it.
    pub(crate) fn delete_orphan_institutions_by_province(
        &self,
        province: &str,
        gov_cids: &[String],
        private_cids: &[String],
    ) -> Result<u64, String> {
        let province = province.to_string();
        let gov_cids = gov_cids.to_vec();
        let private_cids = private_cids.to_vec();
        self.with_client(move |conn| {
            // 本省全部孤儿 cid(gov + private 合集),用于按 province_code 分区命中的表。 / All orphans in the province cid (gov + private collection), used for the table hit by province_code partition.
            let all_cids: Vec<String> = gov_cids
                .iter()
                .chain(private_cids.iter())
                .cloned()
                .collect();
            if all_cids.is_empty() {
                return Ok(0);
            }
            let mut tx = conn
                .begin()
                .map_err(|e| format!("begin orphan purge tx for {province} failed: {e}"))?;

            // 1. accounts(province_code 分区,按 cid_number)。 / 1. accounts (province_code partition, according to cid_number).
            tx.write_rows(
                onpsql::db::sql::institutions::DELETE_ORPHAN_INSTITUTIONS_BY_PROVINCE_DELETE,
                &[&province, &all_cids],
            )
            .map_err(|e| format!("delete accounts for {province} failed: {e}"))?;

            // 2. docs(province_code 分区,按 cid_number)。 / 2. docs (province_code partition, press cid_number).
            tx.write_rows(
                onpsql::db::sql::institutions::DELETE_ORPHAN_INSTITUTIONS_BY_PROVINCE_DELETE_2,
                &[&province, &all_cids],
            )
            .map_err(|e| format!("delete docs for {province} failed: {e}"))?;

            // 3. audit(province_code 分区,关联列 target_cid)。 / 3. audit (province_code partition, associated column target_cid).
            tx.write_rows(
                onpsql::db::sql::institutions::DELETE_ORPHAN_INSTITUTIONS_BY_PROVINCE_DELETE_3,
                &[&province, &all_cids],
            )
            .map_err(|e| format!("delete audit for {province} failed: {e}"))?;

            // 4. 公权扩展；私权字段已随subject统一保存。 / 4. Public rights are extended; private rights fields have been preserved with the subject.
            if !gov_cids.is_empty() {
                tx.write_rows(
                    onpsql::db::sql::institutions::DELETE_ORPHAN_INSTITUTIONS_BY_PROVINCE_DELETE_4,
                    &[&province, &gov_cids],
                )
                .map_err(|e| format!("delete gov for {province} failed: {e}"))?;
            }

            // 5. ids(不分区,主登记表,仅按 cid_number)。 / 5. ids (not partitioned, main registration form, only by cid_number).
            tx.write_rows(
                onpsql::db::sql::institutions::DELETE_ORPHAN_INSTITUTIONS_BY_PROVINCE_DELETE_5,
                &[&all_cids],
            )
            .map_err(|e| format!("delete ids for {province} failed: {e}"))?;

            // 6. subjects(province_code 分区,父表最后删)。 / 6. subjects (province_code partition, the parent table is finally deleted).
            let deleted = tx
                .write_rows(
                    onpsql::db::sql::institutions::DELETE_ORPHAN_INSTITUTIONS_BY_PROVINCE_DELETE_6,
                    &[&province, &all_cids],
                )
                .map_err(|e| format!("delete subjects for {province} failed: {e}"))?;

            tx.commit()
                .map_err(|e| format!("commit orphan purge tx for {province} failed: {e}"))?;
            Ok(deleted)
        })
    }

    // 参数逐项对应稳定 SQL 过滤维度，封装结构会掩盖调用点的查询范围，故保持显式参数。 / The parameters correspond to the stable SQL filtering dimension one by one, and the encapsulation structure will cover the query range of the call point, so the explicit parameters are maintained.
    #[allow(clippy::too_many_arguments)]
    pub fn list_institutions_exact(
        &self,
        filter: crate::institutions::InstitutionListFilter,
        private_type: Option<&str>,
        province_codes: &[&str],
        city_code: Option<&str>,
        keyword: &str,
        cursor: Option<&str>,
        page_size: usize,
    ) -> Result<PageResult<crate::institutions::InstitutionListRow>, String> {
        let keyword = keyword.trim();
        let cursor = cursor.map(|cursor| {
            let (time, cid) = if keyword.is_empty() {
                let (time, cid) = cursor.split_once('|').ok_or("invalid page cursor")?;
                (Some(time.parse::<DateTime<Utc>>().map_err(|_| "invalid page cursor")?), cid)
            } else {
                (None, cursor)
            };
            crate::cid::validate_cid_number_format(cid).map_err(|_| "invalid page cursor")?;
            Ok::<_, &str>((time, cid.to_owned()))
        }).transpose()?;
        let private_type = private_type
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .map(str::to_string);
        let province_codes: Vec<_> = province_codes.iter().map(|code| (*code).to_owned()).collect();
        let city_code = city_code.map(str::to_string);
        let cid = canonical_search_cid(keyword);
        let keyword = keyword.to_owned();
        self.with_client(move |conn| {
            let cursor_created_at = cursor.as_ref().and_then(|c| c.0);
            let cursor_row_id = cursor.as_ref().map(|c| c.1.as_str());
            let fetch_limit = i64::try_from(page_size.saturating_add(1))
                .map_err(|_| "page_size too large".to_string())?;
            // 过滤子句来自 InstitutionListFilter 的静态字面量(教育=手动 JY 行, / The filter clause comes from the static literal of InstitutionListFilter (education = manual JY line,
            // 非法人按父级属性分流到公权/私权),无注入面;par 是子句依赖的父级别名, / Incorporated persons are diverted to public/private rights according to parent-level attributes), no injection surface; par is the parent-level name dependent on the clause,
            // 父级允许跨省(私法人全国),故只按 cid_number 关联不限定 province_code。 / The parent level allows cross-provincial (private legal person nationwide), so it is only linked by cid_number and does not limit province_code.
            let sql = onpsql::db::sql::institutions::list(filter.sql_clause());
            let rows = conn
                .read_rows(
                    sql.as_str(),
                    &[
                        &province_codes,
                        &city_code,
                        &keyword,
                        &cursor_created_at,
                        &fetch_limit,
                        &private_type,
                        &cursor_row_id,
                        &cid,
                    ],
                )
                .map_err(|e| format!("query subjects failed: {e}"))?;
            let has_more = rows.len() > page_size;
            let items = rows.iter().take(page_size)
                .map(institution_row_from_pg_row)
                .collect::<Result<Vec<_>, _>>()
                .map_err(|error| format!("decode institution list failed: {error}"))?;
            let next_cursor = has_more.then(|| items.last()).flatten()
                .map(|item| if keyword.is_empty() { format!("{}|{}", item.created_at.to_rfc3339(), item.cid_number) } else { item.cid_number.clone() });
            Ok(PageResult {
                items, page_size, next_cursor, has_more,
                manifest_version: None, catalog_status: None,
            })
        })
    }

    pub fn list_official_institutions_scope(
        &self,
        province_codes: &[&str],
        city_code: Option<&str>,
        town_code: Option<&str>,
        keyword: &str,
        institution_code_filter: Option<&str>,
        offset: usize,
        page_size: usize,
    ) -> Result<PageResult<crate::institutions::InstitutionListRow>, String> {
        let cid = canonical_search_cid(keyword);
        let keyword = keyword.trim().to_ascii_lowercase();
        let province_codes: Vec<_> = province_codes.iter().map(|code| (*code).to_owned()).collect();
        let city_code = city_code.map(str::to_string);
        let town_code = town_code.map(str::to_string);
        let institution_code_filter = institution_code_filter.map(str::to_string);
        self.with_client(move |conn| {
            let limit = i64::try_from(page_size.saturating_add(1))
                .map_err(|_| "page_size too large".to_string())?;
            let offset_i64 =
                i64::try_from(offset).map_err(|_| "page offset too large".to_string())?;
	            // 公权目录 = 链上 PublicEntity 投影(gov.source=CHAIN) / Public Authority Catalog = PublicEntity Projection on the Chain (gov.source=CHAIN)
	            // + 公权下属非法人(F,父级为公法人)。本地 pending/手工行不能作为公权机构真源。 / + Unincorporated person under public authority (F, the parent level is a public legal person). Local pending/manual line cannot be used as the true source of public power institutions.
            // 父级只按 cid_number 关联(cid 全局唯一,父级不限定本省分区)。 / The parent is only associated by cid_number (cid is unique in the global, and the parent is not limited to the provincial subdivision).
            let rows = conn
                .read_rows(
                    onpsql::db::sql::institutions::LIST_OFFICIAL_INSTITUTIONS_SCOPE_SELECT,
                    &[&province_codes, &city_code, &keyword, &limit, &offset_i64, &institution_code_filter, &town_code, &cid],
                )
                .map_err(|e| format!("query official institutions failed: {e}"))?;
            let items = rows.iter()
                .map(institution_row_from_pg_row)
                .collect::<Result<Vec<_>, _>>()
                .map_err(|error| format!("decode official institution list failed: {error}"))?;
            Ok(offset_page_from_window(items, offset, page_size))
        })
    }
}

// 机构与公民共用的查询索引写入，保持唯一实现。 / The query index writing shared by institutions and citizens remains unique.
impl Db {
    pub fn upsert_target_id_row<C: postgres::GenericClient>(
        conn: &mut C,
        cid_number: &str,
        kind: &str,
        province_code: &str,
        city_code: Option<&str>,
    ) -> Result<(), String> {
        // ids 是 cid_number 全局唯一索引,同号不能在身份大类之间静默改义。 / Ids is the global unique index of cid_number, and the same number cannot be silently modified between identity categories.
        let existing = conn
            .read_optional(
                onpsql::db::sql::institutions::UPSERT_TARGET_ID_ROW_SELECT,
                &[&cid_number],
            )
            .map_err(|e| format!("query target id failed: {e}"))?;
        if let Some(row) = existing {
            let existing_kind: String = row.get(0);
            if existing_kind != kind {
                return Err(format!(
                    "cid_number {cid_number} already belongs to {existing_kind}, cannot write {kind}"
                ));
            }
            conn.write_rows(
                onpsql::db::sql::institutions::UPSERT_TARGET_ID_ROW_UPDATE,
                &[&cid_number, &province_code, &city_code],
            )
            .map_err(|e| format!("update target id failed: {e}"))?;
        } else {
            conn.write_rows(
                onpsql::db::sql::institutions::UPSERT_TARGET_ID_ROW_INSERT,
                &[&cid_number, &kind, &province_code, &city_code],
            )
            .map_err(|e| format!("insert target id failed: {e}"))?;
        }
        Ok(())
    }
    pub fn delete_target_rows_outside_scope<C: postgres::GenericClient>(
        conn: &mut C,
        table: &str,
        cid_number: &str,
        province_code: &str,
    ) -> Result<(), String> {
        // 分区键按行政区划真源修正时,清掉同一 cid 留在原分区的查询行。 / When the partition key is modified according to the real source of the administrative division, the same cid is cleared of the query line left in the original subdivision.
        let sql = onpsql::db::sql::institutions::delete_outside_province(table)?;
        conn.write_rows(sql.as_str(), &[&cid_number, &province_code])
            .map_err(|e| format!("delete {table} rows outside scope failed: {e}"))?;
        Ok(())
    }
}

/// 公共身份查询只映射治理需要的四个字段，不构造注册局完整档案。 / Public identity query only maps the four fields required for governance, and does not construct the complete file of the registry.
fn governance_citizen_from_row(row: &postgres::Row) -> crate::institutions::GovernanceCitizen {
    crate::institutions::GovernanceCitizen {
        cid_number: row.get(0),
        family_name: row.get(1),
        given_name: row.get(2),
        account_id: row.get(3),
    }
}

#[derive(Debug)]
pub(crate) struct PurgeReport {
    pub(crate) legacy_count: usize,
    pub(crate) private_count: usize,
    pub(crate) citizen_count: usize,
    pub(crate) per_table_deleted: Vec<(&'static str, u64)>,
    pub(crate) dry_run: bool,
}

#[derive(Debug)]
pub(crate) struct OrphanInstitution {
    pub(crate) province_code: String,
    pub(crate) cid_number: String,
    pub(crate) kind: String,
    pub(crate) city_code: String,
    pub(crate) town_code: String,
    pub(crate) town_name: String,
    pub(crate) category: String,
    pub(crate) institution_code: String,
}


pub(crate) fn is_application_manager_role(code: &str) -> bool {
    matches!(code.as_bytes(),
        entitybase::roles::ROLE_CODE_SYSTEM_ADMINISTRATOR | entitybase::roles::ROLE_CODE_LEGAL_REPRESENTATIVE
    )
}

/// 链上应用主机按同一最终块核验选择机构及其主机管理员。
pub async fn application_manager(
    cid: &str,
    wallet: &str,
    view: &crate::chain_runtime::FinalizedChainView,
) -> Result<bool, String> {
    let parts = crate::cid::parse_cid_number_parts(cid).map_err(str::to_owned)?;
    let identity = crate::chain_runtime::identity_from_binding_parts(&parts.institution_code_text, Some(cid))?;
    let roles = fetch_active_assignments_at(&identity, view, Some(wallet)).await?;
    Ok(roles.iter().any(|role| is_application_manager_role(&role.role_code)))
}
