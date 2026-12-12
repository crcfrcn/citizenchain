use onchina::{authentication::personal::PersonalIdentity, chain_identity::PersonalWallets};
use super::{personal_pay_account, verified_personal_recipient};

#[test]
fn personal_receives_to_cid_and_rejects_stale_wallet_binding() {
    let mut person = PersonalIdentity {
        cid: "CN220-CTZN2-198805200-2026".into(),
        wallet: crate::chain::hex_id(&[2; 32]),
        main_wallet: crate::chain::hex_id(&[1; 32]),
        genesis_hash: crate::chain::hex_id(&[3; 32]),
    };
    let old = PersonalWallets { main: [1; 32], backups: Some([[2; 32], [3; 32]]) };
    let (account, wallets) = verified_personal_recipient(&person, Some((person.cid.clone(), old))).unwrap();
    assert_ne!(account, wallets.main);
    assert!(!wallets.backups.unwrap().contains(&account));

    let current = || PersonalWallets { main: [4; 32], backups: Some([[2; 32], [5; 32]]) };
    assert_eq!(verified_personal_recipient(&person, Some((person.cid.clone(), current()))), None);
    assert_eq!(verified_personal_recipient(&person, None), None);
    person.main_wallet = crate::chain::hex_id(&[4; 32]);
    assert_eq!(verified_personal_recipient(&person, Some((person.cid.clone(), current()))), Some((account, current())));
    assert_eq!(verified_personal_recipient(&person, Some(("another-person".into(), current()))), None);
}

#[test]
fn personal_pay_matches_citizen_and_resident_protocol_vectors() {
    let vectors: serde_json::Value = serde_json::from_str(include_str!(
        "../../../runtime/primitives/tests/fixtures/account.json"
    )).unwrap();
    let cases = vectors["vectors"].as_array().unwrap().iter().filter(|row| row["kind"] == "PersonalPay");
    let mut count = 0;
    for case in cases {
        let cid = case["cid_number"].as_str().unwrap();
        let expected = crate::chain::parse_id(case["account_id"].as_str().unwrap()).unwrap();
        assert_eq!(personal_pay_account(cid.as_bytes()), Some(expected));
        count += 1;
    }
    assert_eq!(count, 2);
    assert_eq!(personal_pay_account(b"LN001-NRC0G-944805165-2026"), None);
}
