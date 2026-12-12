//! 用跨端金标验证 SCALE 编码。 / Verify SCALE with cross-client golden vectors.

use codec::{Compact, Encode};

const FIXTURE_PATH: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/fixtures/scale.json"
);

const UPDATE_ENV: &str = "SCALE_GOLDEN_UPDATE";

/// u64 金标上限取 JavaScript 安全整数 2^53−1。 / The u64 vectors stop at JavaScript’s safe integer limit of 2^53−1.
const U64_SAFE_MAX: u64 = (1u64 << 53) - 1;

fn hex_encode(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        s.push_str(&format!("{:02x}", b));
    }
    s
}

fn load_fixture() -> serde_json::Value {
    let raw = std::fs::read_to_string(FIXTURE_PATH)
        .unwrap_or_else(|e| panic!("读取金标 fixture 失败 {FIXTURE_PATH}: {e}"));
    serde_json::from_str(&raw).expect("金标 fixture 不是合法 JSON")
}

/// 覆盖 2^6 和 2^14 两侧及 2^30 上限。 / Cover both sides of 2^6 and 2^14 and the upper limit at 2^30.
fn compact_values() -> Vec<u32> {
    vec![
        0,
        1,
        63, // 单字节上限 / One-byte maximum
        64, // 双字节下限 / Two-byte minimum
        255,
        16_383, // 双字节上限 / Two-byte maximum
        16_384, // 四字节下限 / Four-byte minimum
        65_535,
        (1u32 << 30) - 1, // 四字节上限 / Four-byte maximum
    ]
}

/// 覆盖长度边界和多字节 UTF-8。 / Cover length boundaries and multibyte UTF-8.
fn string_values() -> Vec<String> {
    vec![
        String::new(),
        "a".to_string(),
        "x".repeat(63), // 单字节长度前缀上限 / One-byte length prefix maximum
        "x".repeat(64), // 双字节长度前缀下限 / Two-byte length prefix minimum
        "中华民族联邦共和国".to_string(), // 字符各占三字节 / Three bytes per character
        "公民🧪链".to_string(), // 含四字节字符 / Includes a four-byte character
        "CN220-CTZN2-198805200-2026".to_string(), // CID 样例 / CID example
    ]
}

/// 覆盖小端字节序和 JS 安全整数上限。 / Cover little-endian order and JavaScript’s safe integer limit.
fn u64_values() -> Vec<u64> {
    vec![
        0,
        1,
        255,
        256,
        u64::from(u32::MAX),
        1u64 << 32,
        U64_SAFE_MAX,
    ]
}

/// 生成紧凑整数、字符串和 u64 三组金标。 / Generate compact integer, string, and u64 vectors.
fn compute_vectors() -> (
    Vec<serde_json::Value>,
    Vec<serde_json::Value>,
    Vec<serde_json::Value>,
) {
    let compact = compact_values()
        .into_iter()
        .map(|value| {
            serde_json::json!({
                "value": value,
                "hex": hex_encode(&Compact(value).encode()),
            })
        })
        .collect();

    let strings = string_values()
        .into_iter()
        .map(|value| {
            // 字符串编码为紧凑字节长度加 UTF-8。 / Strings encode as a compact byte length followed by UTF-8.
            let encoded = value.encode();
            serde_json::json!({
                "value": value,
                "utf8_len": value.len(),
                "hex": hex_encode(&encoded),
            })
        })
        .collect();

    let u64s = u64_values()
        .into_iter()
        .map(|value| {
            // SCALE u64 为八字节小端。 / SCALE u64 uses eight little-endian bytes.
            let encoded = value.encode();
            assert_eq!(
                encoded,
                value.to_le_bytes(),
                "u64 SCALE 编码应为小端 8 字节"
            );
            serde_json::json!({
                "value": value,
                "hex": hex_encode(&encoded),
            })
        })
        .collect();

    (compact, strings, u64s)
}

fn assert_group_matches(name: &str, computed: &[serde_json::Value], fixture: &serde_json::Value) {
    let recorded = fixture[name]
        .as_array()
        .unwrap_or_else(|| panic!("fixture 缺少数组 {name},请先跑 {UPDATE_ENV}=1 回填"));
    assert_eq!(
        recorded.len(),
        computed.len(),
        "{name}: fixture 向量条数与生成器不符,增删取值后须跑 {UPDATE_ENV}=1 回填"
    );
    for (index, expected) in computed.iter().enumerate() {
        assert_eq!(
            &recorded[index], expected,
            "{name}[{index}]: SCALE 编码与金标不一致(编码漂移!)"
        );
    }
}

#[test]
fn scale_codec_golden_vectors() {
    let (compact, strings, u64s) = compute_vectors();
    let update = std::env::var(UPDATE_ENV).map(|v| v == "1").unwrap_or(false);

    if update {
        let fixture = serde_json::json!({
            "_comment": "SCALE 编码原语金标向量 (canonical, Rust parity-scale-codec 权威源). \
                         各端手写 SCALE 实现(Worker scaleCompact/scaleString/u64Le、\
                         citizenapp signing.dart、citizenwallet payload_decoder 解码方向)\
                         必须与本文件逐字节一致。\
                         【真源】改动取值集合后必须跑 SCALE_GOLDEN_UPDATE=1 重新生成。\
                         u64 上界钉在 2^53-1:TS 侧 Number.isSafeInteger 守卫不接受更大值。",
            "compact_u32": compact,
            "scale_string": strings,
            "u64_le": u64s,
        });
        let pretty = serde_json::to_string_pretty(&fixture).expect("序列化 fixture 失败");
        std::fs::write(FIXTURE_PATH, format!("{pretty}\n"))
            .unwrap_or_else(|e| panic!("写回金标 fixture 失败 {FIXTURE_PATH}: {e}"));
        eprintln!("[scale golden] 已用 parity-scale-codec 重算并写回 {FIXTURE_PATH}");
        return;
    }

    let fixture = load_fixture();
    assert_group_matches("compact_u32", &compact, &fixture);
    assert_group_matches("scale_string", &strings, &fixture);
    assert_group_matches("u64_le", &u64s, &fixture);
}

#[test]
fn compact_encoding_flags_match_the_two_bit_mode() {
    // 按规范独立检查低两位的编码模式。 / Independently verify the mode in the low two bits.
    for value in compact_values() {
        let encoded = Compact(value).encode();
        let mode = encoded[0] & 0b11;
        let expected_len = match value {
            v if v < 1 << 6 => 1,
            v if v < 1 << 14 => 2,
            _ => 4,
        };
        let expected_mode = match expected_len {
            1 => 0b00,
            2 => 0b01,
            _ => 0b10,
        };
        assert_eq!(
            encoded.len(),
            expected_len,
            "compact({value}) 字节数应为 {expected_len}"
        );
        assert_eq!(
            mode, expected_mode,
            "compact({value}) 低 2 位模式标记应为 {expected_mode:#04b}"
        );
    }
}

#[test]
fn scale_string_is_compact_len_then_utf8() {
    // 中英文及多字节用例按 UTF-8 字节数编码长度。 / Encode lengths as UTF-8 byte counts for all string samples.
    for value in string_values() {
        let encoded = value.encode();
        let prefix = Compact(value.len() as u32).encode();
        assert!(
            encoded.starts_with(&prefix),
            "{value:?} 的编码未以 compact(utf8 字节长度) 开头"
        );
        assert_eq!(
            &encoded[prefix.len()..],
            value.as_bytes(),
            "{value:?} 的编码尾部不是原始 utf8 字节"
        );
    }
}
