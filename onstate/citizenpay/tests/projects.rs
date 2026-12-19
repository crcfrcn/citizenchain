#[test]
fn accepts_only_positive_integer_amounts_and_supported_modes() {
    assert!(super::valid_project("社区服务", "1200", "monthly"));
    assert!(!super::valid_project(" ", "12.00", "once"));
    assert!(!super::valid_project("服务", "0", "yearly"));
    assert!(!super::valid_project("服务", "100", "daily"));
    assert!(!super::valid_project("服务\n", "100", "once"));
}
