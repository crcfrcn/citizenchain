//! 准备换钥持钥证明、收集系统管理联署并构造最终交易。 / Prepare key proofs, collect governance approvals and build the final transaction.

use crate::key::{
    proof::{
        build_runtime_call, fetch_current_public_key, fetch_current_set_id, fetch_proof_nonce,
        finalized_context, governance_state, signer_account_id,
    },
    storage::{clear_pending, load_pending, save_pending},
    types::{
        GrandpaApprovalRequest, GrandpaApprovalSigner, GrandpaKeyChangeRequest, LocalChangeKind,
        PendingKeyChange,
    },
};
use codec::{DecodeAll, Encode};
use ed25519_dalek::Signer;
use entitybase::{
    configuration::{
        ConfigurationSigner, GovernanceMode,
        RoleApproval,
    },
    roles::{ROLE_CODE_LEGAL_REPRESENTATIVE, ROLE_CODE_SYSTEM_ADMINISTRATOR},
};
use nodeclient::signing;
use sp_core::H256;
use sp_runtime::AccountId32;
use std::{
    collections::{BTreeMap, HashMap},
    sync::{Mutex, OnceLock},
};
use manage::approval::{configuration_threshold, governance_quorum};
use manage::grandpakey::{
    approval_signing_digest, proof_signing_digest, GrandpaKeyChange, GrandpaKeyProofPayload,
};
use tauri::AppHandle;

const PROOF_LIFETIME_BLOCKS: u64 = 60;

#[derive(Debug, Clone)]
pub(crate) struct BuildSession {
    pub(crate) draft_id: String,
    pub(crate) call_data: Vec<u8>,
}

#[derive(Clone)]
struct Draft {
    proof: GrandpaKeyProofPayload<AccountId32, u32, H256>,
    change: GrandpaKeyChange<u32>,
    old_signature: Option<[u8; 64]>,
    new_signature: [u8; 64],
    approvals: BTreeMap<ConfigurationSigner, RoleApproval<AccountId32>>,
    challenges: HashMap<String, (ConfigurationSigner, AccountId32, u64)>,
}

static BUILD_SESSIONS: OnceLock<Mutex<HashMap<String, BuildSession>>> = OnceLock::new();
static DRAFTS: OnceLock<Mutex<HashMap<String, Draft>>> = OnceLock::new();
static PREPARE: Mutex<()> = Mutex::new(());

pub(crate) fn build_sessions() -> &'static Mutex<HashMap<String, BuildSession>> {
    BUILD_SESSIONS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn drafts() -> std::sync::MutexGuard<'static, HashMap<String, Draft>> {
    DRAFTS
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

pub(crate) fn clear_draft(id: &str) {
    drafts().remove(id);
}

fn account_hex(account: &AccountId32) -> String {
    let raw: &[u8] = account.as_ref();
    format!("0x{}", hex::encode(raw))
}

fn signer_binding(signer: &ConfigurationSigner, at: &str) -> Result<String, String> {
    let lookup = |item, encoded: Vec<u8>| -> Result<Vec<u8>, String> {
        let key = nodeclient::query::map_key("Identity", item, &encoded);
        let raw = nodeclient::query::fetch_storage_at(&key, at)?.ok_or("签署人当前钱包绑定缺失")?;
        hex::decode(raw.trim_start_matches("0x")).map_err(|e| e.to_string())
    };
    let raw = lookup("AccountIdByCid", signer.person.encode())?;
    let wallet = AccountId32::decode_all(&mut raw.as_slice()).map_err(|e| e.to_string())?;
    let reverse = lookup("CidByAccountId", wallet.encode())?;
    if Vec::<u8>::decode_all(&mut reverse.as_slice()).map_err(|e| e.to_string())? != signer.person {
        return Err("签署人钱包的双向绑定不一致".into());
    }
    Ok(account_hex(&wallet))
}

fn permits(mode: GovernanceMode, role: &[u8]) -> bool {
    role == ROLE_CODE_SYSTEM_ADMINISTRATOR
        || (mode == GovernanceMode::LrAdministrators && role == ROLE_CODE_LEGAL_REPRESENTATIVE)
}

impl Draft {
    fn verify_current(&self, at: &str, height: u64) -> Result<Vec<ConfigurationSigner>, String> {
        let cid = core::str::from_utf8(&self.proof.actor_cid_number).map_err(|e| e.to_string())?;
        if height > u64::from(self.change.proof_expires_at)
            || fetch_proof_nonce(cid, at)? != self.change.proof_nonce
            || fetch_current_public_key(cid, at)? != self.proof.old_public_key
            || fetch_current_set_id(at)? != self.proof.current_set_id
        {
            return Err("GRANDPA 换钥证明已过期或权威集已变化".into());
        }
        let state = governance_state(cid, at)?;
        if state.hash != self.change.expected {
            return Err("系统管理签署名册已变化，请重新准备换钥".into());
        }
        Ok(state.signers)
    }
}

pub(crate) fn build_request_sync(
    app: &AppHandle,
    actor_cid_number: &str,
    signer_public_key: &str,
    submitter_role: &str,
    emergency_recovery: bool,
    all_administrators: bool,
) -> Result<GrandpaKeyChangeRequest, String> {
    let _lock = PREPARE.lock().map_err(|_| "换钥准备锁异常")?;
    if load_pending(app)?.is_some() {
        return Err("本机已有尚未完成的 GRANDPA 换钥流程".into());
    }
    let mode = if all_administrators {
        GovernanceMode::AllAdministrators
    } else {
        GovernanceMode::LrAdministrators
    };
    let short_name = crate::key::local::short_name_for_cid(actor_cid_number)?;
    let (at, number) = finalized_context()?;
    let state = governance_state(actor_cid_number, &at)?;
    if configuration_threshold(&state.signers).is_none() {
        return Err("机构缺少有效的系统管理签署名册".into());
    }
    let signers = state
        .signers
        .iter()
        .filter(|signer| permits(mode, &signer.role))
        .map(|signer| {
            Ok(GrandpaApprovalSigner {
                role: core::str::from_utf8(&signer.role)
                    .map_err(|e| e.to_string())?
                    .into(),
                person: core::str::from_utf8(&signer.person)
                    .map_err(|e| e.to_string())?
                    .into(),
                account: signer_binding(signer, &at)?,
            })
        })
        .collect::<Result<Vec<_>, String>>()?;
    let who = signer_account_id(signer_public_key)?;
    if !signers
        .iter()
        .any(|entry| entry.role == submitter_role && entry.account == account_hex(&who))
        || (mode == GovernanceMode::LrAdministrators
            && !signers
                .iter()
                .any(|entry| entry.role.as_bytes() == ROLE_CODE_LEGAL_REPRESENTATIVE))
    {
        return Err("提交人或联署名册不符合所选方式".into());
    }

    let old_public_key = fetch_current_public_key(actor_cid_number, &at)?;
    let new_private_key = zeroize::Zeroizing::new(rand::random::<[u8; 32]>());
    let new_signing_key = ed25519_dalek::SigningKey::from_bytes(&new_private_key);
    let new_public_key = new_signing_key.verifying_key().to_bytes();
    let proof_nonce = fetch_proof_nonce(actor_cid_number, &at)?;
    let proof_expires_at = u32::try_from(number)
        .ok()
        .and_then(|n| n.checked_add(PROOF_LIFETIME_BLOCKS as u32))
        .ok_or("GRANDPA 持钥证明截止高度无效")?;
    let local_kind = if emergency_recovery {
        LocalChangeKind::EmergencyRecovery
    } else {
        LocalChangeKind::RoutineRotation
    };
    let proof = GrandpaKeyProofPayload {
        genesis_hash: H256::from(signing::fetch_genesis_hash()?),
        actor_cid_number: actor_cid_number
            .as_bytes()
            .to_vec()
            .try_into()
            .map_err(|_| "机构 CID 过长")?,
        actor_role_code: submitter_role
            .as_bytes()
            .to_vec()
            .try_into()
            .map_err(|_| "岗位码过长")?,
        initiator_account_id: who,
        old_public_key,
        new_public_key,
        current_set_id: fetch_current_set_id(&at)?,
        proof_nonce,
        proof_expires_at,
        change_kind: local_kind.into(),
    };
    let digest = proof_signing_digest(&proof);
    let new_signature = new_signing_key.sign(&digest).to_bytes();
    let old_signature = if emergency_recovery {
        None
    } else {
        Some(crate::key::local::sign_rotation_proof(
            app,
            &old_public_key,
            &digest,
        )?)
    };
    let pending = PendingKeyChange {
        actor_cid_number: actor_cid_number.into(),
        short_name,
        old_public_key: format!("0x{}", hex::encode(old_public_key)),
        new_public_key: format!("0x{}", hex::encode(new_public_key)),
        change_kind: local_kind,
        proof_nonce,
        proof_expires_at,
        tx_hash: None,
    };
    save_pending(app, &pending)?;
    if let Err(error) =
        crate::key::local::import_rotation_candidate(app, &new_private_key, &new_public_key)
    {
        let _ = clear_pending(app);
        return Err(error);
    }
    let draft_id = signing::generate_request_id_public("grandpa-change");
    let mut sessions = drafts();
    sessions.clear();
    sessions.insert(
        draft_id.clone(),
        Draft {
            proof,
            change: GrandpaKeyChange {
                mode,
                expected: state.hash,
                new_public_key,
                proof_nonce,
                proof_expires_at,
            },
            old_signature,
            new_signature,
            approvals: BTreeMap::new(),
            challenges: HashMap::new(),
        },
    );
    Ok(GrandpaKeyChangeRequest {
        draft_id,
        old_public_key: pending.old_public_key,
        new_public_key: pending.new_public_key,
        proof_nonce,
        proof_expires_at,
        change_kind: if emergency_recovery {
            "emergency_recovery"
        } else {
            "routine_rotation"
        }
        .into(),
        signers,
    })
}

pub(crate) fn approval_request(
    draft_id: &str,
    role: String,
    person: String,
) -> Result<GrandpaApprovalRequest, String> {
    let mut sessions = drafts();
    let draft = sessions.get_mut(draft_id).ok_or("找不到换钥联署会话")?;
    let (at, height) = finalized_context()?;
    let roster = draft.verify_current(&at, height)?;
    let signer = ConfigurationSigner {
        role: role.into_bytes(),
        person: person.into_bytes(),
    };
    if !permits(draft.change.mode, &signer.role)
        || !roster.contains(&signer)
        || draft.approvals.contains_key(&signer)
    {
        return Err("岗位无权签署或已经签署".into());
    }
    let wallet = signer_account_id(&signer_binding(&signer, &at)?)?;
    let payload = (
        &draft.proof,
        draft.change.mode,
        draft.change.expected,
        &signer,
    )
        .encode();
    let id = signing::generate_request_id_public("grandpa-approval");
    let expires_at = signing::now_secs()?.saturating_add(signing::DEFAULT_TTL_SECS);
    let request = signing::QrSignRequest {
        proto: signing::QR_V1.into(),
        kind: signing::QR_KIND_SIGN_REQUEST,
        id: id.clone(),
        expires_at,
        body: signing::SignRequestBody {
            action: genesis::sign::QR_ACTION_GRANDPA_KEY_APPROVAL,
            sig_alg: 0,
            signer_public_key: signing::public_key_b64(wallet.as_ref())?,
            payload: signing::payload_b64(&payload),
        },
    };
    draft
        .challenges
        .retain(|_, (existing, _, _)| existing != &signer);
    draft
        .challenges
        .insert(id.clone(), (signer, wallet, expires_at));
    Ok(GrandpaApprovalRequest {
        request_id: id,
        request_json: serde_json::to_string(&request).map_err(|e| e.to_string())?,
    })
}

pub(crate) fn accept_approval(
    draft_id: &str,
    request_id: &str,
    response: &str,
) -> Result<bool, String> {
    let response: signing::QrSignResponse =
        serde_json::from_str(response).map_err(|e| e.to_string())?;
    let mut sessions = drafts();
    let draft = sessions.get_mut(draft_id).ok_or("找不到换钥联署会话")?;
    let (signer, wallet, expires_at) = draft
        .challenges
        .get(request_id)
        .cloned()
        .ok_or("换钥联署二维码不存在")?;
    let (at, height) = finalized_context()?;
    let roster = draft.verify_current(&at, height)?;
    if response.proto != signing::QR_V1
        || response.kind != signing::QR_KIND_SIGN_RESPONSE
        || response.id != request_id
        || response.expires_at != expires_at
        || signing::now_secs()? >= expires_at
        || signer_account_id(&response.body.signer_public_key)? != wallet
        || signer_binding(&signer, &at)? != account_hex(&wallet)
        || !roster.contains(&signer)
    {
        return Err("签名响应与换钥联署请求不匹配".into());
    }
    let digest = approval_signing_digest(
        &draft.proof,
        &draft.change.mode,
        &draft.change.expected,
        &signer,
    );
    let raw: &[u8; 32] = wallet.as_ref();
    if !signing::verify_message_signature(raw, &digest, &response.body)? {
        return Err("换钥联署签名无效".into());
    }
    let approval = RoleApproval {
        role: signer.role.clone(),
        signer: wallet,
        signature: signing::message_signature_wire(&response.body)?,
    };
    draft.approvals.insert(signer, approval);
    draft.challenges.remove(request_id);
    Ok(draft.ready(&roster))
}

impl Draft {
    fn ready(&self, roster: &[ConfigurationSigner]) -> bool {
        governance_quorum(
            self.change.mode,
            roster,
            &self.approvals.keys().cloned().collect(),
        ) && self.approvals.values().any(|approval| {
            approval.signer == self.proof.initiator_account_id
                && approval.role.as_slice() == self.proof.actor_role_code.as_slice()
        })
    }
}

pub(crate) fn prepare_submission(draft_id: &str) -> Result<signing::VoteSignRequestResult, String> {
    let sessions = drafts();
    let draft = sessions.get(draft_id).ok_or("找不到换钥联署会话")?;
    let (at, height) = finalized_context()?;
    let roster = draft.verify_current(&at, height)?;
    if !draft.ready(&roster) {
        return Err("换钥联署未达要求或提交人未签署".into());
    }
    for (signer, approval) in &draft.approvals {
        if signer_binding(signer, &at)? != account_hex(&approval.signer) {
            return Err("签署人钱包已变更，请重新收签".into());
        }
    }
    let approvals = draft.approvals.values().cloned().collect::<Vec<_>>();
    let call_data = build_runtime_call(
        &draft.proof,
        &draft.change,
        draft.old_signature,
        draft.new_signature,
        &approvals,
    );
    let who = &draft.proof.initiator_account_id;
    let request =
        signing::build_sign_request_from_call_data(&account_hex(who), who.as_ref(), &call_data)?;
    let mut sessions = build_sessions().lock().map_err(|_| "换钥签名会话锁异常")?;
    sessions.retain(|_, item| item.draft_id != draft_id);
    sessions.insert(
        request.request_id.clone(),
        BuildSession {
            draft_id: draft_id.into(),
            call_data,
        },
    );
    Ok(request)
}

#[cfg(test)]
mod tests { test_key_request!(); }
