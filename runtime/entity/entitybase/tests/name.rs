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


#[test]
fn registration_heading_can_omit_the_area_and_retains_historical_encoding() {
    use crate::institution_name::{trade_full_name_at, TradeArea, TradeName};
    use codec::Encode;
    let kind = genesis::cid::code::institution_code_from_str("SFGQ").unwrap();
    let render = |area| trade_full_name_at(b"GD001", &kind, &TradeName::unregistered(area, "途遇".as_bytes()).unwrap()).unwrap();
    assert_eq!(render(TradeArea::None), "途遇股权公司");
    assert_eq!(render(TradeArea::parse("provinceCity").unwrap()), "广东荔湾途遇股权公司");
    assert_eq!(render(TradeArea::ProvinceCity), "广东省荔湾市途遇股权公司");
    assert_eq!(TradeArea::City.encode(), vec![2]);
    assert_eq!(TradeArea::None.encode(), vec![3]);
}
