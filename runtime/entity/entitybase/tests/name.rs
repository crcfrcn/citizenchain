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
