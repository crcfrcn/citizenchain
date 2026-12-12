#[test]
fn rejects_truncated_account_and_agreement_ids() {
    assert!(super::parse_id("0x01").is_err());
    assert!(super::parse_id(&"01".repeat(32)).is_err());
    let account = [9; 32];
    assert_eq!(super::parse_id(&super::hex_id(&account)).unwrap(), account);
}
