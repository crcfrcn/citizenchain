use onchina::authentication::personal::PersonalIdentity;

#[test]
fn personal_receives_to_the_verified_main_and_rejects_stale_binding() {
    let person = PersonalIdentity {
        cid: "registered-person".into(),
        wallet: crate::chain::hex_id(&[2; 32]),
        main_wallet: crate::chain::hex_id(&[1; 32]),
        genesis_hash: crate::chain::hex_id(&[3; 32]),
    };
    assert_eq!(
        super::verified_personal_main(&person, Some((person.cid.clone(), [1; 32]))),
        Some([1; 32])
    );
    assert_eq!(
        super::verified_personal_main(&person, Some((person.cid.clone(), [2; 32]))),
        None
    );
    assert_eq!(
        super::verified_personal_main(&person, Some(("another-person".into(), [1; 32]))),
        None
    );
    assert_eq!(super::verified_personal_main(&person, None), None);
}
