//! 固定模块权限矩阵和本机治理连接的回归。

use super::*;

#[test]
fn historical_ballot_only_authorizes_its_vote_and_scoped_routes() {
    use axum::http::Method;
    use crate::modules::test_support::{reserve_signing_description, signing_catalog};
    let legacy = reserve_signing_description("nrc", "NRC");
    let modules = signing_catalog(legacy.clone());
    let detached = ModuleCatalog::new(None);
    let ballot = HistoricalBallot {
        module: "nrc".into(), proposal_id: "7".into(),
        institution_cid: genesis::cid::country::country_cb::COUNTRY_CB[0].cid_number.into(),
        role: "COMMITTEE_MEMBER".into(), approve: Some(true), genesis_hash: format!("0x{}", "11".repeat(32)),
    };
    assert_eq!(ballot.institution_code(), Some("NRC"));
    assert!(ballot.owns_purpose(&modules, purpose("nrc")));
    assert!(!ballot.owns_purpose(&modules, purpose("prc")));
    assert!(ballot.allows_vote(Kind::Vote, "COMMITTEE_MEMBER", Some("7"), Some(true)));
    assert!(!ballot.allows_vote(Kind::Vote, "COMMITTEE_MEMBER", Some("8"), Some(true)));
    assert!(!ballot.allows_vote(Kind::Vote, "DIRECTOR", Some("7"), Some(true)));
    assert!(!ballot.allows_vote(Kind::Transfer, "COMMITTEE_MEMBER", Some("7"), Some(true)));
    assert!(!ballot.allows_vote(Kind::Vote, "COMMITTEE_MEMBER", Some("7"), Some(false)));
    assert!(!ballot.allows_vote(Kind::Vote, "COMMITTEE_MEMBER", Some("7"), None));
    for path in ["/api/onstate/nrc/governance/prepare", "/api/onstate/nrc/governance/recover",
        "/api/node/auth/passkey/assert/begin", "/api/node/auth/passkey/assert/finish", "/api/node/chain/submit"] {
        assert!(ballot.allows_route(&modules, &Method::POST, path), "{path}");
    }
    for path in ["/api/onstate/prc/governance/prepare", "/api/onstate/nrc/governance/grandpa",
        "/api/node/auth/passkey/register/begin", "/api/node/auth/passkey/status",
        "/api/node/institutions/own", "/api/node/auth/check"] {
        assert!(!ballot.allows_route(&modules, &Method::POST, path), "{path}");
        assert!(!ballot.allows_route(&modules, &Method::GET, path), "{path}");
    }
    assert!(ballot.allows_route(&modules, &Method::GET, "/api/onstate/nrc/governance/receipt"));
    assert!(!ballot.allows_route(&modules, &Method::POST, "/api/onstate/nrc/governance/receipt"));

    assert!(ballot.allows_route(&detached, &Method::POST, "/api/node/auth/passkey/assert/begin"));
    assert!(!ballot.allows_route(&detached, &Method::POST, "/api/node/chain/submit"));
    assert!(!ballot.allows_route(&detached, &Method::GET, "/api/onstate/nrc/governance/receipt"));

    let mut narrowed = legacy;
    let mut signing = legacy_signing_declaration(&narrowed).unwrap();
    signing.historical_ballot.as_mut().unwrap().routes.retain(|route| route.method == "GET");
    narrowed.signing = Some(signing);
    let narrowed = signing_catalog(narrowed);
    assert!(ballot.allows_route(&narrowed, &Method::GET, "/api/onstate/nrc/governance/receipt"));
    assert!(!ballot.allows_route(&narrowed, &Method::POST, "/api/onstate/nrc/governance/prepare"));
}

#[test]
fn receipt_requires_original_request_scope_and_wallet() {
    use crate::transactions::handler::test_support::chain_session_with_context;
    let ctx = crate::testing::governance_receipt_actor();
    let mut session = chain_session_with_context(json!({
        "origin_person_cid": ctx.person_cid,
        "origin_institution_cid": ctx.institution_cid_number,
    }));
    session.purpose = purpose("nrc").into();
    session.account_id = ctx.account_id.clone();
    let original_chain = json!(format!("0x{}", "11".repeat(32)));
    assert!(receipt_chain_matches(&original_chain, &[0x11; 32]));
    assert!(!receipt_chain_matches(&original_chain, &[0x22; 32]));
    assert!(!receipt_chain_matches(&Value::Null, &[0x11; 32]));
    assert!(owns_receipt(&session, purpose("nrc"), &ctx, &ctx.account_id));
    assert!(!owns_receipt(&session, purpose("prc"), &ctx, &ctx.account_id));
    assert!(!owns_receipt(&session, purpose("nrc"), &ctx, &format!("0x{}", "22".repeat(32))));
    let mut stranger = ctx.clone();
    stranger.person_cid.push('X');
    assert!(!owns_receipt(&session, purpose("nrc"), &stranger, &ctx.account_id));
    stranger.person_cid = ctx.person_cid.clone();
    stranger.institution_cid_number.push('X');
    assert!(!owns_receipt(&session, purpose("nrc"), &stranger, &ctx.account_id));
}

#[cfg(feature = "desktop-host")]
#[test]
fn bridge_requires_the_exact_per_process_credential() {
    assert!(desktop::credential_matches(
        b"isolated-node",
        b"isolated-node"
    ));
    assert!(!desktop::credential_matches(
        b"isolated-node",
        b"neighbor-node"
    ));
    assert!(!desktop::credential_matches(b"isolated", b"isolated-node"));
    assert!(!desktop::credential_matches(b"", b"isolated-node"));
}

#[cfg(feature = "desktop-host")]
#[test]
fn destroy_and_transfer_calls_match_the_runtime_abi() {
    use codec::DecodeAll;
    use genesis::cid::country::country_cb::{COUNTRY_CB, SAFETY_FUND_ACCOUNT};
    let cid = COUNTRY_CB[0].cid_number;
    let destroy = nodedestroy::proposal::prepare(cid, "COMMITTEE_MEMBER", 111).unwrap();
    assert!(matches!(
        runtime::RuntimeCall::decode_all(&mut destroy.as_slice()).unwrap(),
        runtime::RuntimeCall::Destroy(_)
    ));
    let fund = nodemultisig::signing::governance_transfer(
        cid,
        ACCOUNT_ADMIN,
        "safety_fund",
        &format!("0x{}", hex::encode([9u8; 32])),
        111,
        "fixture",
    )
    .unwrap();
    match runtime::RuntimeCall::decode_all(&mut fund.as_slice()).unwrap() {
        runtime::RuntimeCall::Multisig(call) => {
            let raw = codec::Encode::encode(&call);
            let payment =
                entitybase::payment::InstitutionPayment::<[u8; 32]>::decode_all(&mut &raw[1..])
                    .unwrap();
            assert_eq!(payment.source, SAFETY_FUND_ACCOUNT);
            assert_eq!(payment.amount, 111);
            assert_eq!(payment.institution.as_slice(), cid.as_bytes());
        }
        _ => panic!("安全基金必须使用机构多签"),
    }
    assert!(nodemultisig::signing::governance_transfer(
        COUNTRY_CB[1].cid_number,
        ACCOUNT_ADMIN,
        "safety_fund",
        &format!("0x{}", hex::encode([9u8; 32])),
        111,
        ""
    )
    .is_err());
    assert!(nodedestroy::proposal::prepare(cid, ACCOUNT_ADMIN, 111).is_err());
}

#[test]
fn wallet_upgrade_digest_uses_the_existing_hash_only_protocol() {
    let account = format!("0x{}", "11".repeat(32));
    let qr =
        crate::qr::build_sign_request_bytes("fixture", 1, 2, &account, &[7; 32], 0x0c00).unwrap();
    let value: Value = serde_json::from_str(&qr).unwrap();
    assert_eq!(value["b"]["g"], 1);
    let ordinary =
        crate::qr::build_sign_request_bytes("ordinary", 1, 2, &account, &[7; 42], 0x1100).unwrap();
    let ordinary: Value = serde_json::from_str(&ordinary).unwrap();
    assert_eq!(ordinary["b"]["g"], 0);
}

#[tokio::test]
async fn public_governance_directory_and_cid_stay_with_the_requested_module() {
    let nrc = read_public("nrc", PublicQuery::Institutions).await.unwrap();
    let nrc = nrc.as_array().unwrap();
    assert_eq!(nrc.len(), 1);
    let cid = nrc[0]["cid"].as_str().unwrap().to_owned();
    for module in ["prc", "prb"] {
        let items = read_public(module, PublicQuery::Institutions).await.unwrap();
        assert!(items.as_array().unwrap().iter().all(|item| item["cid"] != cid));
        let response = read_public(module, PublicQuery::Proposal { cid: cid.clone(), id: "7".into() }).await.unwrap_err();
        assert_eq!(response.status(), StatusCode::FORBIDDEN);
    }
}

#[tokio::test]
async fn public_options_cannot_read_key_status_or_provincial_bank_options() {
    for module in ["nrc", "prb"] {
        let directory = read_public(module, PublicQuery::Institutions).await.unwrap();
        let cid = directory[0]["cid"].as_str().unwrap().to_owned();
        let kind = if module == "nrc" { Kind::Grandpa } else { Kind::Issuance };
        let response = read_public(module, PublicQuery::Options { cid, kind }).await.unwrap_err();
        assert_eq!(response.status(), StatusCode::FORBIDDEN);
    }
}

#[tokio::test]
async fn public_roster_rejects_cross_module_and_unknown_cids_before_forwarding() {
    let directory = read_public("nrc", PublicQuery::Institutions).await.unwrap();
    let cid = directory[0]["cid"].as_str().unwrap().to_owned();
    for (module, requested_cid) in [("prc", cid.as_str()), ("prb", cid.as_str()), ("nrc", "invalid")] {
        let response = read_public(module, PublicQuery::Roster { cid: requested_cid.into() })
            .await.unwrap_err();
        assert_eq!(response.status(), StatusCode::FORBIDDEN);
    }
}

#[test]
fn institution_proposal_list_rejects_removed_detail_query() {
    assert!(serde_json::from_value::<super::ListQuery>(serde_json::json!({"id":"7"})).is_err());
    assert!(serde_json::from_value::<super::ListQuery>(serde_json::json!({"start":"7"})).is_ok());
}
