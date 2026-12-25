//! Node-local roles are scoped to the active node binding and institution CID.

use axum::{
    extract::State,
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use chrono::Utc;
use codec::Encode;
use entitybase::institution_governance::{
    ConfigurationSigner,
    RoleApproval,
};
use serde::{Deserialize, Serialize};
use manage::approval::{approval_signers, configuration_quorum, configuration_threshold};
use uuid::Uuid;

use crate::{
    api_error,
    authentication::{
        login::{require_admin_any, AdminAuthContext, AdminRole},
        repo,
    },
    chain_runtime::FinalizedChainView,
    ApiResponse, AppState, Db,
};

const DOMAIN: &[u8] = b"onstate-local-role";
use qr_protocol::sign::QR_ACTION_LOCAL_ROLE_APPROVAL;
const VIEW_ROLES: &str = "VIEW_LOCAL_ROLES";
const VIEW_PROFILE: &str = "VIEW_INSTITUTION_PROFILE";

use onpsql::institution::roles::{self as storage, LocalRole, LocalRoleChange};

#[derive(Clone, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub(crate) enum Change {
    Save { role: LocalRole, create: bool },
    Delete { code: String },
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Draft {
    change: Change,
    binding_id: String,
    revision: i64,
    roster_hash: String,
    expires_at: u64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct SignInput {
    draft: Draft,
    role_code: String,
    person_cid: String,
    account_id: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Proof {
    role_code: String,
    account_id: String,
    signature: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct ApplyInput {
    draft: Draft,
    role_code: String,
    approvals: Vec<Proof>,
}

fn response(data: serde_json::Value) -> Response {
    Json(ApiResponse {
        code: 0,
        message: "ok".into(),
        data,
    })
    .into_response()
}

fn denied() -> Response {
    api_error(StatusCode::FORBIDDEN, 1003, "本节点岗位权限不足")
}

fn conflict() -> Response {
    api_error(
        StatusCode::CONFLICT,
        1007,
        "本节点绑定、联署名册或岗位版本已变化",
    )
}

fn invalid() -> Response {
    api_error(StatusCode::BAD_REQUEST, 1001, "本节点岗位变更内容无效")
}

fn unavailable(error: String) -> Response {
    tracing::warn!(%error, "local role operation failed");
    api_error(StatusCode::SERVICE_UNAVAILABLE, 1503, "本节点岗位暂不可用")
}

pub(crate) fn is_local(code: &str) -> bool {
    code.starts_with("LOCAL_")
}

fn valid_code(code: &str) -> bool {
    code.strip_prefix("LOCAL_").is_some_and(|id| {
        id.len() == 32
            && id
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    })
}

fn validate_change(change: &Change, cid: &str) -> bool {
    match change {
        Change::Delete { code } => valid_code(code),
        Change::Save { role, .. } => {
            valid_code(&role.code)
                && !role.name.is_empty()
                && role.name.len() <= 128
                && role.name.trim() == role.name
                && !entitybase::roles::for_institution(cid.as_bytes()).any(|spec| {
                    [
                        spec.role_name,
                        spec.role_name_zh,
                        spec.role_name_en,
                        spec.role_code,
                    ]
                    .contains(&role.name.as_str())
                })
                && !role.permissions.is_empty()
                && role
                    .permissions
                    .iter()
                    .all(|p| matches!(p.as_str(), VIEW_ROLES | VIEW_PROFILE))
                && role
                    .permissions
                    .iter()
                    .collect::<std::collections::BTreeSet<_>>()
                    .len()
                    == role.permissions.len()
                && role.people.len() <= 1989
                && role
                    .people
                    .iter()
                    .collect::<std::collections::BTreeSet<_>>()
                    .len()
                    == role.people.len()
                && role.people.iter().all(|person| {
                    genesis::cid::number::parse_cid_number_parts(person)
                        .is_ok_and(|parts| matches!(&parts.institution, b"CTZN" | b"NATP"))
                        && person.trim() == person
                })
        }
    }
}

pub(crate) fn memberships(
    db: &Db,
    institution: &str,
    person: &str,
) -> Result<Vec<AdminRole>, String> {
    db.with_client(|conn| {
        let Some(binding) = repo::get_active_node_binding_conn(conn)? else { return Ok(vec![]) };
        if binding.institution_cid_number != institution { return Ok(vec![]) }
        Ok(storage::member_roles(conn, &binding.binding_id, institution, person)?
            .into_iter().map(|code| AdminRole { code, province: None, city: None, town: None }).collect())
    })
}

pub(crate) async fn login_memberships(
    db: &Db, person: &str, view: &crate::chain_runtime::FinalizedChainView,
    module: Option<&str>,
) -> Result<Vec<crate::chain_runtime::ActiveMembership>, String> {
    if !db.store.is_routed() { return bound_memberships(db, person, view).await; }
    use onpsql::institution::Application;
    let applications = match module {
        Some(id) => vec![Application::from_module(id)?],
        None => vec![Application::Registry, Application::Public, Application::Private,
                     Application::Legislation, Application::Judicial, Application::Courtyard],
    };
    let mut result = Vec::new();
    for module in applications {
        for cid in db.store.subjects(module)? {
            let worker = db.worker_database(&cid, module)?;
            result.extend(bound_memberships(&worker, person, view).await?);
        }
    }
    Ok(result)
}

async fn bound_memberships(
    db: &Db, person: &str, view: &crate::chain_runtime::FinalizedChainView,
) -> Result<Vec<crate::chain_runtime::ActiveMembership>, String> {
    let Some(binding) = repo::active_node_binding(db)? else {
        return Ok(vec![]);
    };
    let Some(institution_code) =
        genesis::cid::code::institution_code_from_str(&binding.institution_code)
    else {
        return Err("invalid bound institution code".into());
    };
    let roles = memberships(db, &binding.institution_cid_number, person)?;
    if roles.is_empty() {
        return Ok(Vec::new());
    }
    let (owner, institution) = crate::institutions::login_institution_at(&binding.institution_cid_number, view).await?;
    Ok(roles.into_iter()
        .map(|role| crate::chain_runtime::ActiveMembership {
            short_name: crate::institutions::institution_login_name(&institution),
            owner,
            institution_code,
            cid_number: binding.institution_cid_number.clone(),
            person_cid: person.to_owned(),
            role_name: role.code.clone(),
            role_code: role.code,
            town_code: institution.town_code.clone(),
        })
        .collect())
}

pub(crate) fn permissions(db: &Db, ctx: &AdminAuthContext) -> Result<Vec<String>, String> {
    db.with_client(|conn| {
        let Some(binding) = repo::get_active_node_binding_conn(conn)? else { return Ok(vec![]) };
        if binding.institution_cid_number != ctx.institution_cid_number { return Ok(vec![]) }
        let roles: Vec<_> = ctx.roles.iter().filter(|r| is_local(&r.code)).map(|r| r.code.as_str()).collect();
        storage::permissions(conn, &binding.binding_id, &ctx.institution_cid_number, &roles, &ctx.person_cid)
    })
}

pub(crate) async fn list(State(state): State<AppState>, headers: HeaderMap) -> Response {
    let result = (|| {
        let ctx = require_admin_any(&state, &headers)?;
        use entitybase::roles::{ROLE_CODE_LEGAL_REPRESENTATIVE, ROLE_CODE_SYSTEM_ADMINISTRATOR};
        if !ctx.roles.iter().any(|r| matches!(r.code.as_bytes(),
            ROLE_CODE_LEGAL_REPRESENTATIVE | ROLE_CODE_SYSTEM_ADMINISTRATOR))
            && !permissions(&state.db, &ctx)
                .map_err(unavailable)?
                .iter()
                .any(|p| p == VIEW_ROLES)
        {
            return Err(denied());
        }
        let binding = bound(&state.db, &ctx)?;
        let roles = state
            .db
            .with_client(|conn| storage::list(conn, &binding, &ctx.institution_cid_number))
            .map_err(unavailable)?;
        Ok(response(serde_json::json!(roles)))
    })();
    result.unwrap_or_else(|error| error)
}

fn bound(db: &Db, ctx: &AdminAuthContext) -> Result<String, Response> {
    repo::active_node_binding(db)
        .map_err(unavailable)?
        .filter(|binding| binding.institution_cid_number == ctx.institution_cid_number)
        .map(|binding| binding.binding_id)
        .ok_or_else(denied)
}

use onpsql::institution::roles::revision;

async fn governance(
    ctx: &AdminAuthContext,
    view: &FinalizedChainView,
) -> Result<entitybase::institution_governance::ConfigurationState, Response> {
    let roster = crate::institutions::configuration_state_at(&ctx.institution_cid_number, view)
        .await
        .map_err(unavailable)?
        .ok_or_else(denied)?;
    if configuration_threshold(&roster.signers).is_none()
        || !roster.signers.iter().any(|signer| {
            signer.person == ctx.person_cid.as_bytes()
                && ctx
                    .roles
                    .iter()
                    .any(|role| role.code.as_bytes() == signer.role)
        })
    {
        return Err(denied());
    }
    Ok(roster)
}

fn verify_draft(
    db: &Db,
    ctx: &AdminAuthContext,
    draft: &Draft,
    roster: &[u8; 32],
) -> Result<(), Response> {
    let now = Utc::now().timestamp() as u64;
    if draft.expires_at <= now
        || draft.expires_at > now + 600
        || !validate_change(&draft.change, &ctx.institution_cid_number)
    {
        return Err(invalid());
    }
    if bound(db, ctx)? != draft.binding_id
        || hex::encode(roster) != draft.roster_hash
        || db
            .with_client(|conn| revision(conn, &draft.binding_id, &ctx.institution_cid_number))
            .map_err(unavailable)?
            != draft.revision
    {
        return Err(conflict());
    }
    Ok(())
}

fn signing_payload(
    genesis: &[u8; 32],
    cid: &str,
    draft: &Draft,
    signer: &ConfigurationSigner,
) -> Result<Vec<u8>, Response> {
    let detail = serde_json::to_string(&serde_json::json!({
        "节点绑定": draft.binding_id, "本地岗位版本": draft.revision, "机构签署状态": draft.roster_hash, "变更": draft.change,
    })).map_err(|_| invalid())?;
    if detail.len() > 16_384 {
        return Err(invalid());
    }
    Ok((
        genesis,
        cid.as_bytes(),
        detail.as_bytes(),
        draft.expires_at,
        signer,
    )
        .encode())
}

pub(crate) async fn review(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(change): Json<Change>,
) -> Response {
    let result = async {
        let ctx = require_admin_any(&state, &headers)?;
        let binding_id = bound(&state.db, &ctx)?;
        if !validate_change(&change, &ctx.institution_cid_number) { return Err(invalid()) }
        let view = FinalizedChainView::connect().await.map_err(unavailable)?;
        let roster = governance(&ctx, &view).await?;
        let revision = state.db.with_client(|conn| revision(conn, &binding_id, &ctx.institution_cid_number))
            .map_err(unavailable)?;
        let draft = Draft { binding_id, revision, roster_hash: hex::encode(roster.hash), change,
            expires_at: Utc::now().timestamp() as u64 + 600 };
        signing_payload(&view.client.genesis_hash().0, &ctx.institution_cid_number, &draft, &roster.signers[0])?;
        let signers = roster.signers.iter().map(|s| serde_json::json!({
            "personCid": String::from_utf8_lossy(&s.person), "roleCode": String::from_utf8_lossy(&s.role)
        })).collect::<Vec<_>>();
        Ok(response(serde_json::json!({ "draft": draft, "signers": signers, "minimumAdministrators": entitybase::roles::MIN_CONFIGURATION_ADMINISTRATORS })))
    }.await;
    result.unwrap_or_else(|error| error)
}

pub(crate) async fn sign(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(input): Json<SignInput>,
) -> Response {
    let result = async {
        use crate::{authentication::login::parse_account_id_bytes, chain_identity};
        let ctx = require_admin_any(&state, &headers)?;
        let view = FinalizedChainView::connect().await.map_err(unavailable)?;
        let roster = governance(&ctx, &view).await?;
        verify_draft(&state.db, &ctx, &input.draft, &roster.hash)?;
        let signer = ConfigurationSigner {
            role: input.role_code.into_bytes(),
            person: input.person_cid.as_bytes().to_vec(),
        };
        if !roster.signers.contains(&signer) {
            return Err(denied());
        }
        let wallet = match input.account_id {
            Some(account) => parse_account_id_bytes(&account).ok_or_else(invalid)?,
            None => {
                chain_identity::read_active_cid_account_id_at(&view.storage(), &input.person_cid)
                    .await
                    .map_err(unavailable)?
                    .ok_or_else(denied)?
            }
        };
        if chain_identity::read_active_cid_number_by_account_id_at(&view.storage(), wallet)
            .await
            .map_err(unavailable)?
            != Some(signer.person.clone())
        {
            return Err(denied());
        }
        let payload = signing_payload(
            &view.client.genesis_hash().0,
            &ctx.institution_cid_number,
            &input.draft,
            &signer,
        )?;
        let request_id = Uuid::new_v4().to_string();
        let sign_request = crate::qr::build_sign_request_bytes(
            &request_id,
            Utc::now().timestamp(),
            input.draft.expires_at as i64,
            &format!("0x{}", hex::encode(wallet)),
            &payload,
            QR_ACTION_LOCAL_ROLE_APPROVAL,
        )?;
        Ok(response(
            serde_json::json!({"requestId":request_id,"signRequest":sign_request}),
        ))
    }
    .await;
    result.unwrap_or_else(|error| error)
}

pub(crate) async fn apply(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(input): Json<ApplyInput>,
) -> Response {
    let result = async {
        use crate::{
            authentication::login::{parse_account_id_bytes, verify_admin_signature_bytes},
            chain_identity,
        };
        let ctx = require_admin_any(&state, &headers)?;
        let view = FinalizedChainView::connect().await.map_err(unavailable)?;
        let roster = governance(&ctx, &view).await?;
        verify_draft(&state.db, &ctx, &input.draft, &roster.hash)?;
        if input.approvals.len() > roster.signers.len() {
            return Err(invalid());
        }
        let mut approvals = Vec::new();
        let mut wallets = std::collections::BTreeMap::new();
        for approval in input.approvals {
            if approval.signature.len() > 16_386 {
                return Err(invalid());
            }
            let signer = parse_account_id_bytes(&approval.account_id).ok_or_else(invalid)?;
            let person =
                chain_identity::read_active_cid_number_by_account_id_at(&view.storage(), signer)
                    .await
                    .map_err(unavailable)?
                    .ok_or_else(denied)?;
            wallets.insert(signer, person);
            approvals.push(RoleApproval {
                role: approval.role_code.into_bytes(),
                signer,
                signature: hex::decode(approval.signature.strip_prefix("0x").ok_or_else(invalid)?)
                    .map_err(|_| invalid())?,
            });
        }
        let cid = &ctx.institution_cid_number;
        let genesis = view.client.genesis_hash().0;
        let sender = parse_account_id_bytes(&ctx.account_id).ok_or_else(denied)?;
        let signed = approval_signers(
            &roster.signers,
            &approvals,
            &sender,
            input.role_code.as_bytes(),
            |wallet| wallets.get(wallet).cloned(),
            |wallet, signer, signature| {
                signing_payload(&genesis, cid, &input.draft, signer).is_ok_and(|payload| {
                    let digest =
                        sp_crypto_hashing::blake2_256(&[DOMAIN, payload.as_slice()].concat());
                    verify_admin_signature_bytes(
                        &format!("0x{}", hex::encode(wallet)),
                        &digest,
                        &hex::encode(signature),
                    )
                })
            },
        )
        .filter(|signed| configuration_quorum(&roster.signers, signed));
        if signed.is_none() {
            return Err(denied());
        }
        if let Change::Save { role, .. } = &input.draft.change {
            for person in &role.people {
                if chain_identity::read_active_cid_account_id_at(&view.storage(), person)
                    .await
                    .map_err(unavailable)?
                    .is_none()
                {
                    return Err(invalid());
                }
            }
        }
        if input.draft.expires_at <= Utc::now().timestamp() as u64 {
            return Err(conflict());
        }
        let _proof = crate::authentication::passkey::require_passkey_assertion(
            &state,
            &headers,
            &ctx.account_id,
        )?;
        let changed = write_change(&state.db, cid, input.draft).map_err(unavailable)?;
        if !changed {
            return Err(conflict());
        }
        Ok(response(serde_json::json!({"saved":true})))
    }
    .await;
    result.unwrap_or_else(|error| error)
}

pub(crate) fn profile_allowed(permissions: &[String]) -> bool {
    permissions.iter().any(|p| p == VIEW_PROFILE)
}

fn write_change(db: &Db, cid: &str, draft: Draft) -> Result<bool, String> {
    let change = match draft.change {
        Change::Save { role, create: true } => LocalRoleChange::Create(role),
        Change::Save { role, create: false } => LocalRoleChange::Update(role),
        Change::Delete { code } => LocalRoleChange::Delete(code),
    };
    db.with_client(|conn| storage::write_change(conn, cid, &draft.binding_id, draft.revision, change))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_codes_and_permissions_cannot_represent_chain_authority() {
        let cid = genesis::cid::country::country_zf::FEDERAL_REGISTRY_CID;
        let role = LocalRole {
            code: format!("LOCAL_{}", "0".repeat(32)),
            name: "本地资料查看".into(),
            permissions: vec![VIEW_PROFILE.into()],
            people: vec![crate::testing::person_cid()],
        };
        assert!(validate_change(
            &Change::Save {
                role: role.clone(),
                create: true
            },
            cid
        ));
        for (code, name, permission) in [
            ("LR", role.name.as_str(), VIEW_ROLES),
            (&role.code, "系统管理员", VIEW_ROLES),
            (&role.code, &role.name, "RegisterInstitution"),
        ] {
            assert!(!validate_change(
                &Change::Save {
                    role: LocalRole {
                        code: code.into(),
                        name: name.into(),
                        permissions: vec![permission.into()],
                        people: role.people.clone(),
                    },
                    create: true
                },
                cid
            ));
        }
    }

    #[test]
    #[ignore = "使用独立 onpsql_test PostgreSQL"]
    fn local_roles_require_current_node_binding_and_cannot_replay_a_saved_revision() {
        let sandbox = crate::institutions::IsolatedTestDb::new();
        let cid = genesis::cid::country::country_zf::FEDERAL_REGISTRY_CID;
        let person = crate::testing::person_cid();
        let role = LocalRole {
            code: format!("LOCAL_{}", "0".repeat(32)),
            name: "本节点读档".into(),
            permissions: vec![VIEW_ROLES.into()],
            people: vec![person.clone()],
        };
        let mut binding = crate::authentication::login::NodeInstitutionBinding {
            binding_id: "old-binding".into(),
            candidate_id: cid.into(),
            institution_code: "FRG".into(),
            institution_cid_number: cid.into(),
            bound_account_id: format!("0x{}", "11".repeat(32)),
            bound_at: Utc::now(),
            status: "ACTIVE".into(),
        };
        sandbox
            .db
            .with_client(|conn| repo::upsert_active_node_binding_conn(conn, &binding))
            .unwrap();
        let draft = Draft {
            change: Change::Save {
                role: role.clone(),
                create: true,
            },
            binding_id: binding.binding_id.clone(),
            revision: 0,
            roster_hash: "fixture".into(),
            expires_at: 0,
        };
        assert!(write_change(&sandbox.db, cid, draft.clone()).unwrap());
        assert!(!write_change(&sandbox.db, cid, draft.clone()).unwrap());
        assert_eq!(
            memberships(&sandbox.db, cid, &person).unwrap()[0].code,
            role.code
        );
        assert!(memberships(&sandbox.db, "other", &person)
            .unwrap()
            .is_empty());
        assert!(write_change(
            &sandbox.db,
            cid,
            Draft {
                change: Change::Delete { code: role.code },
                revision: 1,
                ..draft.clone()
            }
        )
        .unwrap());
        assert!(memberships(&sandbox.db, cid, &person).unwrap().is_empty());
        binding.binding_id = "replacement".into();
        sandbox
            .db
            .with_client(|conn| repo::upsert_active_node_binding_conn(conn, &binding))
            .unwrap();
        assert!(!write_change(
            &sandbox.db,
            cid,
            Draft {
                revision: 2,
                ..draft
            }
        )
        .unwrap());
    }
}
