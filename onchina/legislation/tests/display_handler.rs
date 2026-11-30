//! 验证立法大屏国家、省、市范围标签的组合。 / Verify the combination of national, provincial and municipal labels on the big screen of legislation.

use super::scope_label;

#[test]
fn scope_label_joins_province_and_city() {
    assert_eq!(
        scope_label(Some("广东省"), Some("深圳市")),
        "广东省 · 深圳市"
    );
}

#[test]
fn scope_label_national_when_empty() {
    assert_eq!(scope_label(None, None), "全国");
    assert_eq!(scope_label(Some(" "), Some("")), "全国");
}

#[test]
fn scope_label_province_only() {
    assert_eq!(scope_label(Some("广东省"), None), "广东省");
}
