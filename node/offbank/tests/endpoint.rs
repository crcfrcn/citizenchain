//! 验证清算端点CID键编码、长度及存储前缀。

use crate::health::{offbank_cid, offbank_nodes_key};
use codec::Encode;

#[test]
fn encode_cid_key_data_round_trip() {
    let raw = "LN001-NRC0G-944805165-2026";
    let encoded = offbank_cid(raw).unwrap().encode();
    // Compact<u32> 长度前缀(单字节模式 raw.len() < 64)+ raw 字节 / Compact<u32> Length prefix (single-byte pattern raw.len() < 64) + raw byte
    assert_eq!(encoded[0], (raw.len() as u8) << 2);
    assert_eq!(&encoded[1..], raw.as_bytes());
}

#[test]
fn empty_cid_rejected() {
    let err = offbank_cid("").unwrap_err();
    assert!(err.contains("长度"));
}

#[test]
fn over_long_cid_rejected() {
    let s = "A".repeat(33);
    let err = offbank_cid(&s).unwrap_err();
    assert!(err.contains("长度"));
}

#[test]
fn offbank_nodes_key_starts_with_pallet_prefix() {
    let key = offbank_nodes_key("AH001-SCB0V-123456789-2026").unwrap();
    let pallet_hex = hex::encode(sp_crypto_hashing::twox_128(b"Offbank"));
    let storage_hex = hex::encode(sp_crypto_hashing::twox_128(b"OffbankNodes"));
    let prefix = format!("0x{pallet_hex}{storage_hex}");
    assert!(key.starts_with(&prefix), "实际 key:{key}");
}
