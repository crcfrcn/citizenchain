//! 为法律提案和代表表决构造统一冷签会话并复核提交权限。 / Construct a unified cold signature session and review the submission authority for legal proposals and representative voting.

use super::model::ProposeLawInput;
use super::service::{build_propose_law_call, build_representative_vote_call};
use crate::{api_error, AppState};
use axum::http::StatusCode;
use axum::response::Response;
use chrono::{Duration, Utc};
use onchina::authentication::passkey::PasskeyProof;
use onchina::institutions::ChainCall;
use onchina::transactions::session::{ChainSignSession, SESSION_TTL_SECS};
use serde::Serialize;
use serde_json::{json, Value};
use uuid::Uuid;

pub(crate) const PURPOSE_LEGISLATION_PROPOSE: &str = "LEGISLATION_PROPOSE";
pub(crate) const PURPOSE_LEGISLATION_REPRESENTATIVE_VOTE: &str = "LEGISLATION_REPRESENTATIVE_VOTE";

/// 一次立法链签名会话的完整描述。 / A complete description of a legislative chain signature session.
///
/// 把「请求前缀 / 用途 / 发起管理员 / 归属机构 / 待签链调用 / 操作上下文」收成一体, / Combine the "request prefix / purpose / initiating administrator / affiliation agency / pending chain call / operation context" into one,
/// 避免 `prepare_legislation_sign` 变成长参数列表——那样既容易在调用点串位, / Avoid `prepare_legislation_sign` becoming a long parameter list - so that it is easy to string at the call point,
/// 也会触发 `clippy::too_many_arguments`(手写函数不走 FRAME ABI 豁免)。 / It will also trigger `clippy::too_many_arguments` (handwritten functions do not follow FRAME ABI exemption).
struct LegislationSignRequest<'a> {
    /// request_id 前缀,区分提案与表决两类会话。 / The prefix request_id distinguishes between proposals and voting sessions.
    request_prefix: &'a str,
    /// 会话用途常量,落库后决定 submit 阶段的投影分支。 / The projection branch of the submit stage is decided after the session use constant.
    purpose: &'a str,
    /// 发起管理员的钱包账户 account_id。 / Initiate the administrator's wallet account account_id.
    account_id: &'a str,
    /// 发起机构 CID。 / The initiator CID.
    institution_cid_number: &'a str,
    /// 待冷签的链调用(call_data + 动作码)。 / Chain call to be cold signed (call_data + action code).
    chain: ChainCall,
    /// 落库的业务上下文,供 submit 阶段还原操作语义。 / The business context of the library is for the submission stage to restore the operation semantics.
    operation_context: Value,
}

/// 所有立法链交易 prepare 接口统一返回请求编号和请求二维码载荷。 / All legislative chain transaction prepare interfaces uniformly return the request number and request QR code load.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct LegislationSignOutput {
    request_id: String,
    sign_request: String,
}

/// 登录绑定 CID 同时用于链调用发起机构和签名会话归属；其他路由机构沿用唯一查询。 / The login-bound CID identifies both the institution initiating a chain call and the owner of its signing session; other routed institutions use the single authoritative query.
pub(crate) async fn prepare_propose_law_sign(
    state: &AppState,
    input: &ProposeLawInput,
    proposer_code: [u8; 4],
    account_id: &str,
    institution_cid_number: &str,
    resolve_cid_number: impl Fn(&[u8; 4]) -> Option<String>,
    passkey: &PasskeyProof,
) -> Result<LegislationSignOutput, Response> {
    let chain = build_propose_law_call(
        input,
        proposer_code,
        institution_cid_number,
        resolve_cid_number,
    )
    .map_err(|error| api_error(StatusCode::UNPROCESSABLE_ENTITY, 2001, error.code()))?;
    prepare_legislation_sign(
        state,
        LegislationSignRequest {
            request_prefix: "leg-propose",
            purpose: PURPOSE_LEGISLATION_PROPOSE,
            account_id,
            institution_cid_number,
            chain,
            operation_context: json!({
                "tier": input.tier,
                "vote_type": input.vote_type,
            }),
        },
        passkey,
    )
    .await
}

/// 准备代表机构表决签名会话。 / Prepare the signature session for the vote of the representative institution.
pub(crate) async fn prepare_representative_vote_sign(
    state: &AppState,
    proposal_id: u128,
    voter_role_code: &str,
    approve: bool,
    account_id: &str,
    institution_cid_number: &str,
    passkey: &PasskeyProof,
) -> Result<LegislationSignOutput, Response> {
    prepare_legislation_sign(
        state,
        LegislationSignRequest {
            request_prefix: "leg-representative-vote",
            purpose: PURPOSE_LEGISLATION_REPRESENTATIVE_VOTE,
            account_id,
            institution_cid_number,
            chain: build_representative_vote_call(proposal_id, voter_role_code, approve),
            operation_context: json!({
                "proposal_id": proposal_id.to_string(),
                "voter_role_code": voter_role_code,
                "approve": approve,
            }),
        },
        passkey,
    )
    .await
}

/// 统一读取实时 nonce/runtime/创世哈希，保存短期会话并生成完整审阅载荷。 / Read the real-time nonce/runtime/Genesis hash uniformly, save the short-term session and generate a complete review load.
async fn prepare_legislation_sign(
    state: &AppState,
    request: LegislationSignRequest<'_>,
    passkey: &PasskeyProof,
) -> Result<LegislationSignOutput, Response> {
    let LegislationSignRequest {
        request_prefix,
        purpose,
        account_id,
        institution_cid_number,
        chain,
        operation_context,
    } = request;
    let prepared = onchina::chain_submit::prepare_signing(&chain.call_data, account_id)
        .await
        .map_err(|error| {
            tracing::error!(error = %error, purpose, "prepare legislation signing failed");
            api_error(
                StatusCode::BAD_GATEWAY,
                5002,
                "链签名载荷准备失败(链不可用)",
            )
        })?;
    let issued_at = Utc::now();
    let expires_at = issued_at + Duration::seconds(SESSION_TTL_SECS);
    let request_id = format!("{request_prefix}-{}", Uuid::new_v4());
    let sign_request = onchina::qr::build_sign_request_bytes(
        request_id.as_str(),
        issued_at.timestamp(),
        expires_at.timestamp(),
        account_id,
        &prepared.payload,
        chain.action,
    )?;
    let session = ChainSignSession {
        request_id: request_id.clone(),
        purpose: purpose.to_string(),
        account_id: account_id.to_string(),
        call_data: chain.call_data,
        nonce: prepared.nonce,
        signing_hash: prepared.signing_hash_hex,
        context: json!({
            "cid_number": institution_cid_number,
            "operation": operation_context,
        }),
        expires_at,
        consumed_at: None,
    };
    state
        .db
        .insert_chain_sign_session(&session, passkey, institution_cid_number)
        .map_err(|error| {
            tracing::error!(error = %error, purpose, "insert legislation chain sign session failed");
            api_error(
                StatusCode::INTERNAL_SERVER_ERROR,
                5001,
                "立法链签名会话保存失败",
            )
        })?;
    Ok(LegislationSignOutput {
        request_id,
        sign_request,
    })
}

/// 共用提交管道调用原立法授权复核，未改变发起或代表机构表决规则。 / The shared submission pipeline calls the original legislative authorization review, and does not change the voting rules of the initiator or representative body.
pub(crate) async fn recheck_module_submit(
    _state: &AppState,
    ctx: &onchina::authentication::login::AdminAuthContext,
    session: &onchina::transactions::session::ChainSignSession,
) -> Result<(), Response> {
    let session_cid_number = session
        .context
        .get("cid_number")
        .and_then(|value| value.as_str())
        .unwrap_or_default();
    let authorized = session_cid_number == ctx.institution_cid_number
        && match session.purpose.as_str() {
            crate::law::action::PURPOSE_LEGISLATION_PROPOSE => {
                let vote_type = session
                    .context
                    .get("operation")
                    .and_then(|value| value.get("voteType"))
                    .and_then(|value| value.as_u64())
                    .and_then(|value| u8::try_from(value).ok());
                vote_type.is_some_and(|vote_type| {
                    crate::category::proposable_candidates(&ctx.institution_code)
                        .iter()
                        .any(|candidate| candidate.vote_types.contains(&vote_type))
                })
            }
            crate::law::action::PURPOSE_LEGISLATION_REPRESENTATIVE_VOTE => {
                matches!(
                    crate::category::legislation_role(&ctx.institution_code),
                    Some(
                        crate::category::LegislationRole::ProposerHouse
                            | crate::category::LegislationRole::ReviewHouse
                    )
                )
            }
            _ => false,
        };
    if !authorized {
        return Err(api_error(
            StatusCode::FORBIDDEN,
            1003,
            "当前机构无权提交该立法链交易",
        ));
    }
    Ok(())
}
