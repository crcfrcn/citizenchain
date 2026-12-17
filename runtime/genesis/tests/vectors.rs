//! 跨端测试向量入口及共用读写辅助。 / Shared vector tests and fixture helpers.

mod accounts;
mod scale;
mod sign;

fn hex_encode(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        s.push_str(&format!("{:02x}", b));
    }
    s
}

fn hex_decode(s: &str) -> Vec<u8> {
    assert!(s.len().is_multiple_of(2), "hex 串长度必须为偶数: {s}");
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).expect("非法 hex 字符"))
        .collect()
}

fn load_fixture(path: &str) -> serde_json::Value {
    let raw = std::fs::read_to_string(path)
        .unwrap_or_else(|e| panic!("读取金标 fixture 失败 {path}: {e}"));
    serde_json::from_str(&raw).expect("金标 fixture 不是合法 JSON")
}
