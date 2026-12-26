//! 重名冲突范围与名称计数。 / Name collision scopes and counts.

use crate::institution_name::{update_names, Scope};

#[test]
fn normalized_english_name_does_not_release_a_reserved_name() {
    let previous = [b"first".as_slice(), b"second", b"Third"];
    let current = [b"first".as_slice(), b"second", b"THIRD"];
    assert!(update_names(
        previous,
        current,
        Scope::Nationwide,
        |_| true,
        |_, _| panic!("unexpected index change")
    )
    .is_ok());
}


#[test]
fn protected_trade_name_candidates_are_exact_or_industry_suffixes() {
    use crate::institution_name::{normalize_trade_name, trade_name_candidates};
    let normalized = normalize_trade_name(" 途遇旅行科技 ".as_bytes()).unwrap();
    assert_eq!(trade_name_candidates(&normalized), ["途遇旅行科技", "途遇旅行", "途遇"]);
    let first = normalize_trade_name("ＴＵＹＵ科技".as_bytes()).unwrap();
    assert_eq!(trade_name_candidates(&first), ["tuyu科技", "tuyu"]);
    assert_eq!(trade_name_candidates("新途遇"), ["新途遇"]);
    assert!(normalize_trade_name("途 遇科技".as_bytes()).is_err());
}
