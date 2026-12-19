use super::*;

#[test]
fn session_must_be_bound_to_one_recipient_termination() {
    let mut session = ChainSignSession {
        request_id: "request".into(),
        purpose: TERMINATE.into(),
        account_id: "wallet".into(),
        nonce: 0,
        signing_hash: "hash".into(),
        call_data: vec![],
        context: json!({}),
        expires_at: chrono::Utc::now(),
        consumed_at: None,
    };
    let id = [4; 32];
    let make_call = |party| {
        runtime::RuntimeCall::CitizenPay(citizenpay::Call::terminate {
            agreement_id: id,
            payer_account_id: runtime::AccountId::new([1; 32]),
            recipient_account_id: runtime::AccountId::new([2; 32]),
            party,
            actor: Some(citizenpay::InstitutionActor {
                cid: Default::default(),
                role: Default::default(),
            }),
        })
        .encode()
    };
    session.context = json!({"agreement_id": chain::hex_id(&id)});
    session.call_data = make_call(citizenpay::Party::Recipient);
    assert!(validate_session(&session).is_ok());
    session.call_data = make_call(citizenpay::Party::Payer);
    assert!(validate_session(&session).is_err());
    session.call_data = make_call(citizenpay::Party::Recipient);
    session.context = json!({"agreement_id": chain::hex_id(&[5; 32])});
    assert!(validate_session(&session).is_err());
}
