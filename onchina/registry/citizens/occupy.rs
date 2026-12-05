//! 办理CID占号、换绑和吊销，核验公民回签并准备管理员冷签。 / Handle CID account number, change of binding and revocation, verify the citizen's return signature and prepare the administrator's cold signature.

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
use onchina::authorization::rules::ensure_registry_admin;
use onchina::chain_submit::parse_hex32;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::citizens::admin_entry::{
    cid_seed, generate_citizen_cid_candidate, validate_citizen_input, AdminCreateCitizenInput,
};
use crate::citizens::chain_identity::active_registry_cid_number;
use crate::*;
use onchina::authentication::actions::require_admin_security_grant;
use onchina::authentication::login::parse_account_id_bytes;
use onchina::authentication::operation_auth::AdminActionType;
use onchina::chain_identity::{
    read_citizen_identity_at, read_finalized_citizen_identity as read_finalized_cid_binding,
    FinalizedCidStatus, FinalizedCitizenIdentity as FinalizedCidBinding,
};
use onchina::chain_submit;
use onchina::crypto::pubkey::{normalize_account_id, same_account_id};
use onchina::transactions::handler::delete_session_best_effort;
use onchina::transactions::session::{ChainSignSession, SESSION_TTL_SECS};
use sp_core::{sr25519, Pair};
use sp_crypto_hashing::blake2_256;

pub(crate) const CITIZEN_IDENTITY_PALLET_INDEX: u8 = 10;
pub(crate) const OCCUPY_CID_CALL_INDEX: u8 = 6;
const REGISTRAR_REBIND_CID_CALL_INDEX: u8 = 7;
const REVOKE_CID_CALL_INDEX: u8 = 8;
/// 发号碰撞重试上限(对齐 n9 桶 1000 次重试死规则)。 / The upper limit of the collision retry (align the n9 barrel 1000 times retry rule).
const CID_GENERATE_MAX_RETRY: u32 = 1000;
/// 用户账户授权按链上 Timestamp.Now 签发 300 秒，给服务端/链出块时钟偏差留余量。 / The user account is authorized to issue 300 seconds according to Timestamp.Now on the chain, leaving a margin for the server/chain block clock deviation.
const AUTHORIZATION_TTL_SECS: u64 = 300;
/// 首次绑定授权只接受 revision=0；成功占号后链上写入 revision=1。 / The first binding authorization only accepts revision=0; after successfully occupying the number, write revision=1 on the chain.
const OCCUPY_EXPECTED_BINDING_REVISION: u64 = 0;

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
        binding_revision: u64,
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
        binding_revision: u64,
        binding_block_number: u32,
        binding_block_hash: &str,
    ) -> Result<u64, String> {
        let cid_number = cid_number.to_string();
        let account_id = account_id.to_string();
        let onchain_tx_hash = onchain_tx_hash.to_string();
        let binding_revision = i64::try_from(binding_revision)
            .map_err(|_| "citizen binding revision exceeds i64".to_string())?;
        let binding_block_number = i64::from(binding_block_number);
        let binding_block_hash = binding_block_hash.to_string();
        Db::lock_citizen_conn(conn, &cid_number)?;
        conn.execute(
            "UPDATE citizen
                 SET account_id = NULL, citizen_status = 'REVOKED',
                     binding_revision = $2, binding_block = $3,
                     binding_hash = $4,
                     status_at = extract(epoch from now())::bigint,
                     tx_hash = $5, onchain_at = now(), updater_account = $6, updated_at = now()
                 WHERE cid_number = $1
                   AND (
                       binding_revision < $2
                       OR (binding_revision = $2 AND citizen_status = 'REVOKED')
                   )",
            &[
                &cid_number,
                &binding_revision,
                &binding_block_number,
                &binding_block_hash,
                &onchain_tx_hash,
                &account_id,
            ],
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
        let (citizen_account_id, binding_revision) = finalized
            .active_binding()
            .ok_or_else(|| "finalized CID binding is not active".to_string())?;
        let cid_number = cid_number.to_string();
        let citizen_account_id = format!("0x{}", hex::encode(citizen_account_id));
        let registrar_account_id = registrar_account_id.to_string();
        let onchain_tx_hash = onchain_tx_hash.to_string();
        let block = Some(i64::from(finalized.finalized_block_number));
        let binding_revision = i64::try_from(binding_revision)
            .map_err(|_| "citizen binding revision exceeds i64".to_string())?;
        let binding_block_hash = format!("0x{}", hex::encode(finalized.finalized_block_hash));
        Db::lock_citizen_conn(conn, &cid_number)?;
        conn.execute(
            "UPDATE citizen
                 SET account_id = $2, binding_revision = $3,
                     binding_block = $4,
                     binding_hash = $5, tx_hash = $6,
                     block_number = $4, onchain_at = now(),
                     updater_account = $7, updated_at = now()
                 WHERE cid_number = $1
                   AND (
                       binding_revision < $3
                       OR (
                           binding_revision = $3
                           AND (account_id IS NULL OR account_id = $2)
                       )
                   )",
            &[
                &cid_number,
                &citizen_account_id,
                &binding_revision,
                &block,
                &binding_block_hash,
                &onchain_tx_hash,
                &registrar_account_id,
            ],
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
    /// 首次绑定为 None；换绑为交易提交前的绑定账户/revision。 / The first binding is None; the binding is the binding account/revision before the transaction is submitted.
    current_binding: Option<([u8; 32], u64)>,
    target_account_id: [u8; 32],
    target_binding_revision: u64,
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

fn authorization_expires_at(chain_now_seconds: u64) -> Option<u64> {
    chain_now_seconds.checked_add(AUTHORIZATION_TTL_SECS)
}

fn authorization_is_live(chain_now_seconds: u64, expires_at: u64) -> bool {
    expires_at > chain_now_seconds
        && expires_at <= chain_now_seconds.saturating_add(SESSION_TTL_SECS as u64)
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
    let binding = snapshot.account_at_slot(expectation.slot).zip(snapshot.binding_revision);
    if snapshot.cid_status == FinalizedCidStatus::Active
        && binding
            == Some((
                expectation.target_account_id,
                expectation.target_binding_revision,
            ))
        && occupy_record_matches
        && expectation.expected_backups.is_none_or(|accounts| snapshot.backups == Some(accounts))
    {
        return FinalizedTargetState::Confirmed;
    }
    let still_current = match expectation.current_binding {
        None => snapshot.is_unoccupied(),
        Some(current) => {
            snapshot.cid_status == FinalizedCidStatus::Active
                && binding == Some(current)
        }
    };
    if still_current
        && authorization_is_live(
            snapshot.chain_now_seconds,
            expectation.authorization_expires_at,
        )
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
    out.extend_from_slice(&OCCUPY_EXPECTED_BINDING_REVISION.to_le_bytes());
    out.extend_from_slice(&expires_at.to_le_bytes());
    out
}

fn encode_cid_rebind_authorization(
    genesis_hash: &[u8; 32],
    cid_number: &str,
    slot: u8,
    current_account_id: &[u8; 32],
    new_account_id: &[u8; 32],
    expected_binding_revision: u64,
    expires_at: u64,
) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(genesis_hash);
    append_bounded(&mut out, cid_number.as_bytes());
    out.push(slot);
    out.extend_from_slice(current_account_id);
    out.extend_from_slice(new_account_id);
    out.extend_from_slice(&expected_binding_revision.to_le_bytes());
    out.extend_from_slice(&expires_at.to_le_bytes());
    out
}

/// occupy_cid(actor_cid_number, actor_role_code, cid_number, account_id, expires_at, citizen_signature)
///
/// 占即绑:居住地/承诺哈希不再是 call 参数(commitment 链上算 blake2_256(account_id), / Occupy and bind: Place of residence/commitment hash is no longer a call parameter (commitment chain calculates blake2_256(account_id),
/// 居住地去地域)。`account_id` = AccountId32,32 裸字节(无长度前缀); / Go to the area of residence). `account_id` = AccountId32,32 naked bytes (no length prefix);
/// `occupy_signature` = 用户对 `CidOccupyAuthorization` 的签名,BoundedVec。 / `occupy_signature` = the user's signature of `CidOccupyAuthorization`,BoundedVec.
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

/// 验用户首次绑定签名；authorization 必须由当前链创世哈希、revision=0 和过期时间构造。 / Verify the user's first binding signature; authorization must be constructed by the current chain creation hash, revision=0 and expiration time.
fn verify_occupy_signature(account_id: &str, authorization: &[u8], signature_hex: &str) -> bool {
    let message =
        primitives::sign::signing_message(primitives::sign::OP_SIGN_CID_OCCUPY, authorization);
    onchina::authentication::login::verify_admin_signature_bytes(account_id, &message, signature_hex)
}

fn read_wallet_account(account: &str) -> Option<[u8; 32]> {
    use sp_core::crypto::{AccountId32, Cc58Codec};
    if let Some(normalized) = normalize_account_id(account) {
        return parse_account_id_bytes(&normalized);
    }
    let (account, format) = AccountId32::from_cc58check_with_version(account.trim()).ok()?;
    (format.prefix() == primitives::core_const::CC58_FORMAT)
        .then(|| *<AccountId32 as AsRef<[u8; 32]>>::as_ref(&account))
}

/// registrar_rebind_cid(actor_cid_number, actor_role_code, cid_number, new_account_id,
/// expected_binding_revision, expires_at, new_account_signature)
///
/// `new_account_signature` = 新账户对 `CidRebindAuthorization` 的签名,BoundedVec。 / `new_account_signature` = New account's signature of `CidRebindAuthorization`,BoundedVec.
fn encode_registrar_rebind_cid_call(
    actor_cid_number: &str,
    actor_role_code: &str,
    cid_number: &str,
    slot: u8,
    new_account_id: &[u8; 32],
    expected_binding_revision: u64,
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
    out.extend_from_slice(&expected_binding_revision.to_le_bytes());
    out.extend_from_slice(&expires_at.to_le_bytes());
    append_bounded(&mut out, new_account_signature);
    out
}

/// 验新账户换绑签名；authorization 锁定链、旧/新账户、revision 与过期时间。 / Check the new account to change the binding signature; authorization pinned chain, old/new account, revision and expiration time.
fn verify_registrar_rebind_signature(
    account_id: &str,
    authorization: &[u8],
    signature_hex: &str,
) -> bool {
    let message = primitives::sign::signing_message(
        primitives::sign::OP_SIGN_CID_REGISTRAR_REBIND,
        authorization,
    );
    onchina::authentication::login::verify_admin_signature_bytes(account_id, &message, signature_hex)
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
        primitives::sign::signing_message(primitives::sign::OP_SIGN_CID_REBIND, authorization);
    let public = sr25519::Public::from_raw(account_id_bytes);
    let signature = sr25519::Signature::from_raw(signature);
    sr25519::Pair::verify(&signature, message, &public)
}

fn parse_signature_bytes(signature_hex: &str) -> Option<[u8; 64]> {
    let raw = hex::decode(signature_hex.trim_start_matches("0x")).ok()?;
    raw.try_into().ok()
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
            target_binding_revision: 1,
            occupy_record: Some((
                actor_cid_number.as_bytes().to_vec(),
                blake2_256(&target_account_id),
            )),
            authorization_expires_at,
        }
    } else {
        let current_account_id = session
            .context
            .get("current_account_id")
            .and_then(|value| value.as_str())
            .and_then(parse_hex32)
            .ok_or_else(|| "finalized rebind context missing current_account_id".to_string())?;
        let current_binding_revision = session
            .context
            .get("expected_binding_revision")
            .and_then(|value| value.as_u64())
            .filter(|value| *value > 0)
            .ok_or_else(|| {
                "finalized rebind context missing expected_binding_revision".to_string()
            })?;
        let target_account_id = session
            .context
            .get("new_account_id")
            .and_then(|value| value.as_str())
            .and_then(parse_hex32)
            .ok_or_else(|| "finalized rebind context missing new_account_id".to_string())?;
        let target_binding_revision = current_binding_revision
            .checked_add(1)
            .ok_or_else(|| "finalized rebind revision overflow".to_string())?;
        FinalizedBindingExpectation {
            genesis_hash,
            slot: rebind_slot(&session.context).ok_or_else(|| "finalized rebind slot missing".to_string())?,
            expected_backups: None,
            current_binding: Some((current_account_id, current_binding_revision)),
            target_account_id,
            target_binding_revision,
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
    /// 新钱包域签名请求二维码；b.d 锁定链、CID、当前账户、revision 和过期时间， / New wallet domain signature request QR code; b.d pinned chain, CID, current account, revision and expiration time,
    /// new_account_id 槽留零，钱包选定本账户后填入并签名。 / Keep the coin in the new_account_id slot, and fill in and sign after selecting this account in the wallet.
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

/// 建档占号 prepare(第一段):校验 + onchina 服务端 `cid_seed` 发号;不建 call、不落档案。 / Build a file to occupy the number prepare (the first paragraph): check + onchina server `cid_seed` issue the number; do not build a call, do not drop the file.
/// 返回 cid_number,供前端向用户展示带链、revision=0 和过期时间约束的占号授权二维码。 / Return cid_number for the front-end to show the user the number authorization QR code with chain, revision=0 and expiration time constraints.
pub(crate) async fn prepare_citizen_occupy(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(input): Json<AdminCreateCitizenInput>,
) -> impl IntoResponse {
    let ctx = match require_admin_any(&state, &headers) {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    if let Err(resp) = ensure_registry_admin(&ctx) {
        return resp;
    }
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

    // 发号:本地投影查重后，从同一 finalized 快照确认登记、绑定和 revision 都不存在。 / Issue number: After the local projection is checked, it is confirmed that registration, binding and revision do not exist from the same finalized snapshot.
    // 链上首次绑定不提供旧证明兼容或同账户续用；任何已登记状态都必须换候选号。 / The first binding on the chain does not provide the old certificate of compatibility or renewal with the account; any registered status must be changed to the candidate number.
    let mut chosen: Option<(String, FinalizedCidBinding, u64)> = None;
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
                let Some(expires_at) = authorization_expires_at(snapshot.chain_now_seconds) else {
                    return api_error(
                        StatusCode::BAD_GATEWAY,
                        1004,
                        "链上时间异常,无法签发占号授权",
                    );
                };
                chosen = Some((candidate, snapshot, expires_at));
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
    let Some((cid_number, finalized, authorization_expires_at)) = chosen else {
        return api_error(StatusCode::INTERNAL_SERVER_ERROR, 1004, "发号重试耗尽");
    };

    // 候选号生成和查重均未写库；先在同一快照核验占号权限，再消费本次唯一Passkey。 / Candidate number generation and weighting are not written to the library; first check the account authority in the same snapshot, and then consume the unique Passkey this time.
    let actor_role_code = match resolve_operation_role_at(
        &ctx,
        CitizenOperation::OccupyCid,
        finalized.finalized_block_hash,
        None,
        None,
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
            "expected_binding_revision": OCCUPY_EXPECTED_BINDING_REVISION,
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

    // account_id 槽以 32 字节零占位；钱包必须解析完整模板并在原槽位填入所选账户。 / The account_id slot occupies the place with 32 bytes; the wallet must parse the complete template and fill in the selected account in the original slot.
    let authorization = encode_cid_occupy_authorization(
        &genesis_hash,
        cid_number.as_str(),
        &accounts,
        authorization_expires_at,
    );
    let mut citizen_sign_requests = Vec::with_capacity(3);
    for (slot, account_id) in account_ids.iter().enumerate() {
        let request = onchina::qr::build_sign_request_bytes(
            &format!("{request_id}-{slot}"), issued_at.timestamp(), authorization_expires_at as i64,
            account_id, &authorization, onchina::qr::action_occupy(),
        );
        match request {
            Ok(value) => citizen_sign_requests.push(value),
            Err(response) => return response,
        }
    }

    onchina::audit_runtime::append_audit_log(
        &state,
        "CITIZEN_OCCUPY_PREPARE",
        &ctx.account_id,
        Some(cid_number.clone()),
        serde_json::json!({
            "cidNumber": cid_number,
            "requestId": request_id,
            "genesisHash": format!("0x{}", hex::encode(genesis_hash)),
            "expectedBindingRevision": OCCUPY_EXPECTED_BINDING_REVISION,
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
    if let Err(resp) = ensure_registry_admin(&ctx) {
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
    let expected_binding_revision = session
        .context
        .get("expected_binding_revision")
        .and_then(|v| v.as_u64());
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
        || expected_binding_revision != Some(OCCUPY_EXPECTED_BINDING_REVISION)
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
    if let Err(response) = resolve_operation_role_at(
        &ctx,
        CitizenOperation::OccupyCid,
        finalized.finalized_block_hash,
        None,
        Some(&actor_role_code),
    )
    .await
    {
        return response;
    }
    if !authorization_is_live(finalized.chain_now_seconds, authorization_expires_at) {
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
    // 链、CID、账户、revision=0、过期时间任一变化都会导致验签失败。 / Any change in chain, CID, account, revision=0, and expiration time will lead to signature verification failure.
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
    let action = onchina::institutions::chain_action_code(
        CITIZEN_IDENTITY_PALLET_INDEX,
        OCCUPY_CID_CALL_INDEX,
    );
    let sign_request = match onchina::qr::build_sign_request_bytes(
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
    if let Err(resp) = ensure_registry_admin(&ctx) {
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
    let (current_account_id, expected_binding_revision) = match finalized.cid_status {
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
        FinalizedCidStatus::Active => match finalized.account_at_slot(slot).zip(finalized.binding_revision) {
            Some(binding) => binding,
            None => {
                tracing::error!(
                    cid_number = %cid_number,
                    has_account_id = finalized.account_id.is_some(),
                    binding_revision = ?finalized.binding_revision,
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
    let Some(authorization_expires_at) = authorization_expires_at(finalized.chain_now_seconds)
    else {
        return api_error(
            StatusCode::BAD_GATEWAY,
            1004,
            "链上时间异常,无法签发换绑授权",
        );
    };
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
            "expected_binding_revision": expected_binding_revision,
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
        expected_binding_revision,
        authorization_expires_at,
    );
    let wallet_sign_request = match onchina::qr::build_sign_request_bytes(
        request_id.as_str(),
        issued_at.timestamp(),
        authorization_expires_at as i64,
        &target_hex,
        &authorization,
        onchina::qr::action_rebind(),
    ) {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    onchina::audit_runtime::append_audit_log(
        &state,
        "CITIZEN_ADMIN_REBIND_PREPARE",
        &ctx.account_id,
        Some(cid_number.clone()),
        serde_json::json!({
            "cidNumber": cid_number,
            "requestId": request_id,
            "genesisHash": format!("0x{}", hex::encode(finalized.genesis_hash)),
            "currentAccountId": format!("0x{}", hex::encode(current_account_id)),
            "expectedBindingRevision": expected_binding_revision,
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

/// 换绑第二段:复核 finalized 当前账户/revision 未变化 → 验新账户换绑签名 → / The second paragraph of binding: review finalized current account/revision has not changed → check the new account binding signature →
/// 构造 registrar_rebind_cid call → prepare_signing → 会话转正。 / Construct registrar_rebind_cid call → prepare_signing → session to regular.
pub(crate) async fn submit_citizen_rebind(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(input): Json<SubmitCitizenRebindInput>,
) -> impl IntoResponse {
    let ctx = match require_admin_any(&state, &headers) {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    if let Err(resp) = ensure_registry_admin(&ctx) {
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
    let expected_binding_revision = session
        .context
        .get("expected_binding_revision")
        .and_then(|v| v.as_u64());
    let authorization_expires_at = session
        .context
        .get("authorization_expires_at")
        .and_then(|v| v.as_u64());
    let (
        Some(expected_genesis_hash),
        Some(current_account_id),
        Some(expected_binding_revision),
        Some(authorization_expires_at),
    ) = (
        expected_genesis_hash,
        current_account_id,
        expected_binding_revision,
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
    if cid_number.is_empty() || actor_role_code.is_empty() || expected_binding_revision == 0 {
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
    // submit 前再次读取同一 finalized 快照；当前账户/revision 任一变化都使挑战失效。 / Read the same finalized snapshot again before submit; any change in the current account/revision invalidates the challenge.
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
        || finalized.binding_revision != Some(expected_binding_revision)
        || (0..3).any(|position| finalized.account_at_slot(position) == Some(account_id_bytes))
    {
        delete_session_best_effort(&state, session.request_id.as_str(), "rebind state changed");
        return api_error(
            StatusCode::CONFLICT,
            1005,
            "CID 当前账户或绑定 revision 已变化,请重新发起换绑",
        );
    }
    if !authorization_is_live(finalized.chain_now_seconds, authorization_expires_at) {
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
        expected_binding_revision,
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
    // 新钱包签名锁定链、当前/新账户、revision 与过期时间；当前账户签名只决定数据是否可交接。 / The new wallet signature pinned chain, current/new account, revision and expiration time; the current account signature only determines whether the data can be handed over.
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
        expected_binding_revision,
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
    let action = onchina::institutions::chain_action_code(
        CITIZEN_IDENTITY_PALLET_INDEX,
        REGISTRAR_REBIND_CID_CALL_INDEX,
    );
    let sign_request = match onchina::qr::build_sign_request_bytes(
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
    if let Err(resp) = ensure_registry_admin(&ctx) {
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
    let action = onchina::institutions::chain_action_code(
        CITIZEN_IDENTITY_PALLET_INDEX,
        REVOKE_CID_CALL_INDEX,
    );
    let sign_request = match onchina::qr::build_sign_request_bytes(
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
    onchina::audit_runtime::append_audit_log(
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
#[path = "../tests/citizens_occupy.rs"]
mod tests;

/// 安全重提继续用原CID绑定期望核对；只有原目标仍待办理才允许重提。 / The security re-refer will continue to be checked with the original CID binding expectation; only the original target is still pending to be re-reletioned.
pub(crate) async fn safe_module_resubmit(session: &ChainSignSession) -> bool {
    match finalized_binding_expectation(session) {
        Ok(Some((cid, expectation))) => {
            match onchina::chain_identity::read_finalized_citizen_identity(&cid).await {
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
    finalized: &onchina::chain_submit::FinalizedChainSubmit,
) -> Result<Option<onchina::chain_identity::FinalizedCitizenIdentity>, axum::response::Response> {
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
