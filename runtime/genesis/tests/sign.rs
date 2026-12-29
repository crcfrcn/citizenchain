//! 签名域、签名摘要和载荷编码。 / Signing domains, digests and payloads.

use super::{hex_decode, hex_encode, load_fixture};
use codec::Encode;
use genesis::core_const::GMB;
use genesis::sign::{
    signing_message, OP_SIGN_CITIZENPAY_PAYOUT, OP_SIGN_MLS_DEVICE_BIND, SIGN_OP_TAGS,
};

const FIXTURE_PATH: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/gold/domain.json");

const UPDATE_ENV: &str = "SIGN_GOLDEN_UPDATE";

/// 已撤销域仍测试摘要，但保持退出注册表。 / Test retired digests while keeping them outside the registry.
#[test]
fn retired_domain_keeps_hash_coverage_without_registration() {
    let mut fixture = load_fixture(FIXTURE_PATH);
    let vectors = fixture["rejected_vectors"]
        .as_array_mut()
        .expect("缺少已撤销域覆盖");
    assert_eq!(vectors.iter().map(parse_op_tag).collect::<Vec<_>>(), [0x25,0x28]);
    for vector in vectors {
        let tag = parse_op_tag(vector);
        assert!(!SIGN_OP_TAGS.contains(&tag));
        let payload = hex_decode(vector["scale_payload_hex"].as_str().unwrap());
        let actual = hex_encode(&signing_message(tag, &payload));
        let mut raw = GMB.to_vec();
        raw.push(tag);
        raw.extend_from_slice(&payload);
        assert_eq!(actual, hex_encode(&sp_crypto_hashing::blake2_256(&raw)));
        if std::env::var(UPDATE_ENV).as_deref() == Ok("1") {
            vector["message_hex"] = serde_json::Value::String(actual);
        } else {
            assert_eq!(vector["message_hex"].as_str(), Some(actual.as_str()));
        }
    }
    if std::env::var(UPDATE_ENV).as_deref() == Ok("1") {
        std::fs::write(
            FIXTURE_PATH,
            serde_json::to_string_pretty(&fixture).unwrap() + "\n",
        )
        .unwrap();
    }
}

fn parse_op_tag(v: &serde_json::Value) -> u8 {
    let raw = v["op_tag"]
        .as_str()
        .expect("向量缺少 op_tag(应为 0xNN hex 串)");
    let stripped = raw.strip_prefix("0x").unwrap_or(raw);
    u8::from_str_radix(stripped, 16).unwrap_or_else(|_| panic!("非法 op_tag: {raw}"))
}

#[test]
fn sign_golden_vectors() {
    let mut fixture = load_fixture(FIXTURE_PATH);

    // 金标域前缀必须等于 GMB。 / The fixture domain must match GMB.
    assert_eq!(
        fixture["domain"].as_str(),
        Some(core::str::from_utf8(GMB).unwrap()),
        "fixture domain 与链端 GMB 不一致"
    );

    let update = std::env::var(UPDATE_ENV).map(|v| v == "1").unwrap_or(false);

    // 使用真实 CID 生成规则和 SCALE 字段类型独立复算跨端原文。
    let offbank = genesis::cid::generator::generate_cid_number(genesis::cid::generator::GenerateCidNumberInput {
        public_key:"mandate-offbank-fixture", p1:"1", province_code:"GD", province_name:"广东省",
        city_code:"001", city_name:"荔湾市",year:2026,institution:"SFGF",
    }).unwrap().into_bytes();
    let other = genesis::cid::generator::generate_cid_number(genesis::cid::generator::GenerateCidNumberInput {
        public_key:"payment-offbank-fixture", p1:"1", province_code:"GD", province_name:"广东省",
        city_code:"001", city_name:"荔湾市",year:2026,institution:"SFGF",
    }).unwrap().into_bytes();
    assert_ne!(offbank, other);
    let system = format!("offbank/0x{}/{}", "11".repeat(32), core::str::from_utf8(&offbank).unwrap());
    let id = "ab".repeat(32);
    let wallet = format!("0x{}", "a1".repeat(32));
    let message = genesis::sign::offbank_login_message(&id, &system, 1896048300000, &wallet).unwrap();
    assert_eq!(message, format!("QR_V1|2|{id}|{system}|1896048300|{}", &wallet[2..]).as_bytes());
    assert!(genesis::sign::offbank_login_message(&id, &system, 1896048300001, &wallet).is_none());
    let login = serde_json::json!({"system":system,"login_id":id,"wallet":wallet,
        "expires_at_ms":1896048300000u64,"message_hex":hex_encode(&message)});
    if update { fixture["offbank_login"] = login; } else { assert_eq!(fixture["offbank_login"], login); }
    for section in ["vectors", "mandate_vectors", "payment_vectors"] {
        for v in fixture[section].as_array_mut().unwrap() {
            let personal = section == "mandate_vectors";
            let auth = [match v["name"].as_str() {
                Some("personal_immediate") => 52u8,
                Some("personal_deferred") => 53u8,
                _ => 51u8,
            };32];
            let bytes = match parse_op_tag(v) {
                0x27 => {
                    let recipient = if personal { "CN951-CTZN1-539598435-2026" } else { "ZS001-FRG07-249474503-2026" };
                    let mut bytes = ([17u8;32],&offbank,b"CN220-CTZN2-198805200-2026".as_slice(),[161u8;32],
                        (personal as u8,recipient.as_bytes()),[178u8;32],500u128,10u128).encode();
                    bytes.extend((auth,auth[0]!=53,1896048300000u64).encode());
                    bytes.extend(([0x55u8;32], Vec::<u8>::new(), 50_000u128, 1896134700000u64).encode());
                    bytes
                }
                0x29 => {
                    let cross = section == "payment_vectors";
                    ([17u8;32],&offbank,[161u8;32],if cross { &other } else { &offbank },
                        [178u8;32],500u128,10u128,[if cross {55u8} else {54u8};32],1896048300000u64,[0x55u8;32],1896134700000u64).encode()
                }
                _ => continue,
            };
            if update { v["scale_payload_hex"] = hex_encode(&bytes).into(); }
            else { assert_eq!(v["scale_payload_hex"],hex_encode(&bytes)); }
        }
    }

    let vectors = fixture["vectors"]
        .as_array()
        .expect("vectors 必须是数组")
        .clone();
    assert!(!vectors.is_empty(), "fixture 至少需 1 条向量");

    assert_eq!(OP_SIGN_MLS_DEVICE_BIND, 0x1C);
    assert_eq!(OP_SIGN_CITIZENPAY_PAYOUT, 0x26);
    let mut registered = SIGN_OP_TAGS;
    registered.sort_unstable();
    let mut frozen: Vec<_> = vectors.iter().map(parse_op_tag).collect();
    frozen.sort_unstable();
    assert_eq!(registered.len(), 18);
    assert_eq!(frozen, registered, "签名域和冻结向量必须逐项匹配");

    let mut updated = Vec::with_capacity(vectors.len());
    for v in &vectors {
        let op_tag = parse_op_tag(v);
        let payload = hex_decode(
            v["scale_payload_hex"]
                .as_str()
                .expect("缺 scale_payload_hex"),
        );
        let computed = signing_message(op_tag, &payload);
        let computed_hex = hex_encode(&computed);

        // 与直接拼接后的哈希比较。 / Compare with the hash of directly concatenated bytes.
        let naive = {
            let mut data = Vec::new();
            data.extend_from_slice(GMB);
            data.push(op_tag);
            data.extend_from_slice(&payload);
            sp_crypto_hashing::blake2_256(&data)
        };
        assert_eq!(
            computed, naive,
            "op_tag 0x{op_tag:02x}: signing_message 与朴素拼接不一致(原语实现漂移!)"
        );

        // 检查 SCALE 元组的 GMB 与操作标签前缀。 / Check the SCALE tuple’s GMB and operation tag prefix.
        let tuple_bytes = (GMB, op_tag, payload.as_slice());
        let scale_tuple = tuple_bytes.encode();
        // 载荷带长度前缀，故只比对四字节域头。 / The payload is length-prefixed. Compare only the four-byte domain header.
        assert_eq!(
            &scale_tuple[..4],
            {
                let mut head = Vec::new();
                head.extend_from_slice(GMB);
                head.push(op_tag);
                head
            }
            .as_slice(),
            "op_tag 0x{op_tag:02x}: SCALE 元组域头 (GMB||op_tag) 字节漂移"
        );

        if update {
            let mut nv = v.clone();
            nv["message_hex"] = serde_json::Value::String(computed_hex);
            updated.push(nv);
        } else {
            let expected = v["message_hex"].as_str().unwrap_or("");
            assert!(
                !expected.is_empty(),
                "op_tag 0x{op_tag:02x}: fixture message_hex 为空,请先跑 {UPDATE_ENV}=1 回填"
            );
            assert_eq!(
                computed_hex, expected,
                "op_tag 0x{op_tag:02x}: signing_message 与金标 fixture 不一致(签名消息漂移!)"
            );
        }
    }

    for section in ["mandate_vectors", "payment_vectors"] {
    for v in fixture[section].as_array_mut().unwrap() {
        let bytes = hex_decode(v["scale_payload_hex"].as_str().unwrap());
        let digest = hex_encode(&signing_message(parse_op_tag(v), &bytes));
        if update { v["message_hex"] = digest.into(); }
        else { assert_eq!(v["message_hex"].as_str(), Some(digest.as_str())); }
    }
    }
    if update {
        fixture["vectors"] = serde_json::Value::Array(updated);
        let pretty = serde_json::to_string_pretty(&fixture).expect("序列化 fixture 失败");
        std::fs::write(FIXTURE_PATH, format!("{pretty}\n"))
            .unwrap_or_else(|e| panic!("写回金标 fixture 失败 {FIXTURE_PATH}: {e}"));
        eprintln!("[sign golden] 已用 signing_message 重算并写回 {FIXTURE_PATH}");
    }
}

mod payload {

    use genesis::sign::*;

    #[test]
    fn role_access_payload_uses_the_shared_32_byte_cid_slot() {
        let cid_number = b"LN001-NRC0G-944805165-2026";
        let institution_code = *b"NRC\0";
        let signer_public_key = [0x22; 32];
        let nonce = [0u8; 16];
        let payload = role_access_payload(
            cid_number,
            &institution_code,
            0,
            &signer_public_key,
            1_700_000_000,
            &nonce,
        )
        .expect("valid CID should build an activation payload");

        assert_eq!(payload.len(), ROLE_ACCESS_PAYLOAD_LEN);
        assert_eq!(&payload[..BINARY_PREFIX_LEN], b"GMB\x18");
        assert_eq!(
            &payload[BINARY_PREFIX_LEN..BINARY_PREFIX_LEN + cid_number.len()],
            cid_number
        );
        assert!(payload
            [BINARY_PREFIX_LEN + cid_number.len()..BINARY_PREFIX_LEN + ROLE_ACCESS_CID_LEN]
            .iter()
            .all(|byte| *byte == 0));
    }

}

#[test]
fn u32_max_year_cid_fills_existing_signing_slots_without_shifting_fields() {
    use genesis::cid::generator::{generate_cid_number, GenerateCidNumberInput};
    use genesis::sign::*;
    let cid = generate_cid_number(GenerateCidNumberInput {
        public_key: "cid-signing-boundary",
        p1: "0",
        province_code: "GD",
        province_name: "广东省",
        city_code: "001",
        city_name: "荔湾市",
        year: u32::MAX,
        institution: "CGOV",
    })
    .unwrap();
    assert_eq!(cid.len(), 32);
    let signer = [0x22; 32];
    let nonce = [0x33; 16];
    let activate = role_access_payload(cid.as_bytes(), b"CGOV", 0, &signer, 123, &nonce).unwrap();
    assert_eq!(activate.len(), 97);
    assert_eq!(&activate[4..36], cid.as_bytes());
    assert_eq!(&activate[36..40], b"CGOV");
    assert_eq!(&activate[41..73], &signer);
    assert_eq!(&activate[73..81], &123u64.to_le_bytes());
    assert_eq!(&activate[81..97], &nonce);
}
