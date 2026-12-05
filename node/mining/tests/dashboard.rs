//! 验证挖矿头部读取与缓存格式。 / Verify mining header reads and cache format.

use crate::dashboard::MiningComputationCache;

#[test]
fn mining_cache_rejects_unknown_field() {
    let current =
        serde_json::to_value(crate::dashboard::MiningComputationCache::default()).unwrap();

    let mut stale = current;
    stale["unexpected_field"] = serde_json::json!(true);
    assert!(serde_json::from_value::<MiningComputationCache>(stale).is_err());
}

#[test]
fn author_reads_header_without_downloading_upgrade_body() {
    let hash = format!("0x{}", "12".repeat(32));
    let author = [7u8; 32];
    let mut digest = vec![6, b'p', b'o', b'w', b'_', 32 << 2];
    digest.extend_from_slice(&author);
    let header = serde_json::json!({"number":"0x4ce","digest":{"logs":[format!("0x{}", hex::encode(digest))]}});
    let large_block = serde_json::json!({"block":{"header":header.clone(),"extrinsics":[format!("0x{}", "00".repeat(3_768_000))]}});
    assert!(serde_json::to_vec(&large_block).unwrap().len() as u64 > nodedesktop::constants::RPC_RESPONSE_LIMIT_LARGE);
    let actual = crate::dashboard::block_author(&hash, |method, params| {
        assert_eq!(method, "chain_getHeader");
        assert_eq!(params, serde_json::json!([hash]));
        Ok(header)
    }).unwrap();
    assert_eq!(actual, format!("0x{}", hex::encode(author)));
}

#[test]
fn header_read_errors_and_missing_author_keep_existing_behavior() {
    let hash = format!("0x{}", "12".repeat(32));
    assert_eq!(crate::dashboard::block_author(&hash, |_, _| Err("fixture RPC failure".into())).unwrap_err(), "fixture RPC failure");
    for header in [serde_json::Value::Null, serde_json::json!({"digest":{"logs":[]}}), serde_json::json!({"digest":{"logs":["0x00"]}})] {
        assert_eq!(crate::dashboard::block_author(&hash, |_, _| Ok(header)).unwrap(), "未知");
    }
}
