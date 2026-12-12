use onchina::authentication::{login::AdminAuthContext, personal::PersonalIdentity};

use super::*;

#[tokio::test]
async fn shows_the_cid_and_main_wallet_from_the_verified_personal_session() {
    let identity = PersonalIdentity {
        cid: "registered-person".into(),
        wallet: "backup-wallet".into(),
        main_wallet: "main-wallet".into(),
        genesis_hash: "registered-chain".into(),
    };
    let response = get(Extension(RecipientSession::Personal(identity))).await;
    assert_eq!(response.status(), StatusCode::OK);
    let body = axum::body::to_bytes(response.into_body(), 10_000)
        .await
        .unwrap();
    let data: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(data["data"]["cid"], "registered-person");
    assert_eq!(data["data"]["wallet"], "backup-wallet");
    assert_eq!(data["data"]["mainWallet"], "main-wallet");
}

#[tokio::test]
async fn an_institution_session_cannot_read_the_personal_profile_route() {
    let context = AdminAuthContext {
        wallet_epoch: "4".into(),
        person_cid: "person".into(),
        roles: vec![onchina::authentication::login::AdminRole { code: "role".into(), province: None, city: None, town: None }],
        account_id: "wallet".into(),
        institution_cid_number: "institution".into(),
        institution_code: "FRG".into(),
        admin_level: None,
        family_name: String::new(),
        given_name: String::new(),
        scope_province_name: None,
        scope_city_name: None,
        scope_town_name: None,
        short_name: None,
    };
    assert_eq!(
        get(Extension(RecipientSession::Institution(context)))
            .await
            .status(),
        StatusCode::FORBIDDEN
    );
}
