//! 定义代币名称、符号和描述使用的链上禁词及默认词表。 / Define the token name, symbol and description of the on-chain forbidden words and default word list used.

use sp_std::vec;
use sp_std::vec::Vec;

/// GenesisConfig 注入的默认黑名单词表。 / The default blacklist injected by GenesisConfig.
///
/// 四类违禁词(法币 / 锚定 / 权威 / 数字货币),小写规范化, / Four types of prohibited words (fiat currency / anchoring / authority / digital currency), lowercase normalization,
/// `validation::contains_blacklisted_word` 在比较前同步小写化字段值。 / `validation::contains_blacklisted_word` synchronizes the lowercase field value before comparison.
/// 中英文混合,英文一律小写;中文不分大小写直接命中。 / Chinese and English are mixed, and English is all lowercase; Chinese is directly hit regardless of case.
pub fn default_blacklist_words() -> Vec<Vec<u8>> {
    vec![
        // 法币词 / Legal currency words
        b"\xe5\x85\x83".to_vec(), // 元 / Yuan
        b"rmb".to_vec(),
        b"cny".to_vec(),
        b"\xc2\xa5".to_vec(),                             // ¥
        b"\xe4\xba\xba\xe6\xb0\x91\xe5\xb8\x81".to_vec(), // 人民币 / Renminbi
        b"$".to_vec(),
        b"usd".to_vec(),
        b"\xe7\xbe\x8e\xe5\x85\x83".to_vec(), // 美元 / US dollar
        b"\xe6\xac\xa7\xe5\x85\x83".to_vec(), // 欧元 / Euro
        b"\xe6\x97\xa5\xe5\x85\x83".to_vec(), // 日元 / Japanese yen
        b"\xe6\xb8\xaf\xe5\xb8\x81".to_vec(), // 港币 / Hong Kong dollar
        b"hkd".to_vec(),
        // 锚定词 / Anchor words
        b"\xe9\x94\x9a\xe5\xae\x9a".to_vec(), // 锚定 / Anchor
        b"\xe7\xa8\xb3\xe5\xae\x9a".to_vec(), // 稳定 / Stable
        b"stable".to_vec(),
        b"peg".to_vec(),
        b"\xe5\xaf\xb9\xe6\xa0\x87".to_vec(), // 对标 / Benchmark
        b"\xe7\xad\x89\xe5\x80\xbc".to_vec(), // 等值 / Equivale
        b"1:1".to_vec(),
        // 权威词 / Authoritative words
        b"\xe5\xa4\xae\xe8\xa1\x8c".to_vec(), // 央行 / Central Bank
        b"\xe5\x9b\xbd\xe5\xae\xb6".to_vec(), // 国家 / Country
        b"\xe5\xae\x98\xe6\x96\xb9".to_vec(), // 官方 / Government
        b"official".to_vec(),
        b"authorized".to_vec(),
        b"\xe7\x9b\x91\xe7\xae\xa1".to_vec(), // 监管 / Keep watch on
        // 数字货币词 / Digital currency words
        b"\xe6\x95\xb0\xe5\xad\x97\xe4\xba\xba\xe6\xb0\x91\xe5\xb8\x81".to_vec(), // 数字人民币 / Digital RMB
        b"dcep".to_vec(),
        b"e-cny".to_vec(),
        b"cbdc".to_vec(),
    ]
}
