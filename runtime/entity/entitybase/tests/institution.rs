//! 唯一机构与成员范围。 / Singleton identities and member ranges.

use crate::{institution::*, roles::*};
use genesis::cid::code::*;

#[test]
fn singleton_identities_and_codes_are_unique() {
    let list = singleton_institutions();
    assert_eq!(list.len(), 6);
    for (index, item) in list.iter().enumerate() {
        assert!(is_permanent_singleton_code(&item.code));
        assert!(!list[..index].iter().any(|other| other.code == item.code
            || other.cid_number == item.cid_number
            || other.main_account == item.main_account));
    }
}

#[test]
fn member_composition_ranges_match_institutional_design() {
    let specs = member_composition_specs();
    assert_eq!(specs.len(), 3);
    assert_eq!((specs[0].min_members, specs[0].max_members), (105, 155));
    for (count, allowed) in [(104, false), (105, true), (155, true), (156, false)] {
        assert_eq!(specs[0].contains_count(count), allowed);
    }
    assert_eq!((specs[1].min_members, specs[1].max_members), (305, 355));
    for (count, allowed) in [
        (304, false),
        (305, true),
        (330, true),
        (355, true),
        (356, false),
    ] {
        assert_eq!(specs[1].contains_count(count), allowed);
    }
    assert_eq!((specs[2].min_members, specs[2].max_members), (105, 155));
    assert_eq!(national_legislature_components()[0].code, NSN);
    assert_eq!(national_legislature_components()[1].code, NRP);
}
