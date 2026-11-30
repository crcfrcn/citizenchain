//! 验证缺失或未知PeerID不被误识别为机构节点。 / Verify that the missing or unknown PeerID is not mistakenly identified as an institution node.

use super::*;

#[test]
fn absent_and_unrecognized_peer_never_claim_an_institution_role() {
    assert_eq!(role_from_peer_id(None), "全节点");
    assert_eq!(role_from_peer_id(Some("unrecognized-test-peer")), "全节点");
}

#[test]
fn country_capsule_uses_actual_properties_without_a_china_fallback() {
    for code in ["CN", "US", "FR"] {
        assert_eq!(
            country_code_from_properties(&serde_json::json!({"countryCode":code})),
            Some(code.to_owned())
        );
    }
    for value in [
        serde_json::json!({}),
        serde_json::json!({"countryCode":"cn"}),
        serde_json::json!({"countryCode":"USA"}),
    ] {
        assert!(country_code_from_properties(&value).is_none());
    }
}
