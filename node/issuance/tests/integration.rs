//! 验证发行解码、摘要和JSON使用相同金额及原因。 / Verify that the distribution decoding, summary and JSON use the same amount and reason.

use crate::{decode::decode_resolution_issuance_action, summary::format_issuance_summary};

#[test]
fn issuance_decode_summary_and_json_keep_the_same_amount_and_reason() {
    let reason = "中".repeat(31);
    let detail = decode_resolution_issuance_action(9, &super::unit::payload(&reason, 111)).unwrap();
    assert_eq!(
        format_issuance_summary(&detail),
        format!("决议发行 1.11 元（1条分配）：{}…", "中".repeat(30))
    );
    assert_eq!(serde_json::to_value(&detail).unwrap()["reason"], reason);
    assert_eq!(detail.allocations.len(), 1);
}

#[test]
fn governance_issuance_call_requires_the_complete_recipient_set_and_exact_total() {
    use codec::DecodeAll;
    use std::collections::BTreeMap;

    let allowed = [[1; 32], [2; 32]];
    let rows = BTreeMap::from([([1; 32], 123u128), ([2; 32], 456u128)]);
    let cid = genesis::cid::country::country_cb::COUNTRY_CB[0].cid_number;
    let role = "COMMITTEE_MEMBER";
    let call = crate::proposal::build(cid, role, "发行", rows, &allowed).unwrap();
    assert_eq!(&call[..2], &[8, 0]);
    let (actor, decoded_role, reason, total, allocations): (Vec<u8>, Vec<u8>, Vec<u8>, u128, Vec<([u8;32],u128)>) =
        DecodeAll::decode_all(&mut &call[2..]).unwrap();
    assert_eq!(actor, cid.as_bytes());
    assert_eq!(decoded_role, role.as_bytes());
    assert_eq!(reason, "发行".as_bytes());
    assert_eq!(total, 579);
    assert_eq!(allocations, vec![([1;32],123), ([2;32],456)]);
    assert!(crate::proposal::build(cid, role, "发行", BTreeMap::from([([3;32],123),([2;32],456)]), &allowed).is_err());
    assert!(crate::proposal::build(cid, role, "发行", BTreeMap::from([([1;32],u128::MAX),([2;32],1)]), &allowed).is_err());
}

#[test]
fn issuance_recipient_details_follow_the_allowlist_order() {
    let entries = genesis::cid::country::country_cb::COUNTRY_CB;
    let rows = crate::proposal::describe_recipients(&[entries[2].main_account, entries[1].main_account]).unwrap();
    let json = serde_json::to_value(rows).unwrap();
    assert_eq!(json[0]["cidNumber"], entries[2].cid_number);
    assert_eq!(json[1]["shortName"], "中枢省储委会");
    assert_eq!(json[1]["cidNumber"], "ZS001-PRC0E-016974075-2026");
    assert!(crate::proposal::describe_recipients(&[entries[0].main_account]).is_err());
}
