//! 验证创世声明、地区和固定数据编码。 / Verify genesis declarations, regions, and fixed data encoding.

mod genesis {

    use crate::genesis::*;

    #[test]
    fn law_region_keeps_letters_city_numbers_and_frozen_national_bytes() {
        use codec::{Decode, Encode};
        assert_eq!(LawRegion::NATIONAL.encode(), 0u32.encode());
        assert_eq!(
            LawRegion::from_codes(2, b"GD", b"001").unwrap().encode(),
            [b'G', b'D', 0, 0]
        );
        let city = LawRegion::from_codes(3, b"GD", b"001").unwrap();
        assert_eq!(city.encode(), [b'G', b'D', 1, 0]);
        assert_ne!(city, LawRegion::from_codes(3, b"GZ", b"001").unwrap());
        assert_eq!(LawRegion::decode(&mut &city.encode()[..]).unwrap(), city);
        assert_eq!(
            LawRegion::from_codes(3, b"GD", b"999").unwrap().city_number,
            999
        );
        // 市号零值按现有 CID 边界处理。 / City number zero follows existing CID validation.
        assert_eq!(
            LawRegion::from_codes(3, b"GD", b"000").unwrap().city_number,
            0
        );
        for (tier, province, city) in [
            (4, &b"GD"[..], &b"001"[..]),
            (2, b"gd", b""),
            (2, b"G", b""),
            (3, b"GD", b"1"),
            (3, b"GD", b"0a1"),
        ] {
            assert!(LawRegion::from_codes(tier, province, city).is_err());
        }
        assert!(!LawRegion::NATIONAL.matches_tier(2));
        assert!(!(LawRegion {
            province_code: *b"GD",
            city_number: 1000
        })
        .matches_tier(3));
        assert!(LawRegion::from_cid(2, b"invalid").is_err());
        assert_eq!(
            crate::cid::code::COUNTRY_INFO.country_code,
            crate::cid::code::COUNTRY_CODE
        );
    }

    #[test]
    fn genesis_issuance_matches_population() {
        // 按每人 10,000 分核对创世发行。 / Verify genesis issuance at 10,000 fen per person.
        assert_eq!(GENESIS_ISSUANCE, GENESIS_CITIZEN_MAX as u128 * 10_000u128);
    }

    #[test]
    fn he_fund_issuance_matches_whitepaper() {
        // 核对两和基金金额转为分。 / Verify conversion of Reconciliation Fund issuance to fen.
        assert_eq!(HE_FUND_ISSUANCE, 195_818_501_966u128 * 100);
    }

    #[test]
    fn genesis_law_version_label_is_constitution_genesis() {
        let label = &GENESIS_LAW_VERSION_LABELS[0];
        assert_eq!(label.law_id, 0);
        assert_eq!(label.version, 1);
        assert_eq!(label.title, "创世版");
        assert_eq!(label.title_en, "Genesis Edition");
    }
}

use crate::genesis::LawRegion;
use codec::{DecodeAll, Encode};
use proptest::prelude::*;

proptest! {
    #![proptest_config(ProptestConfig {cases: 256, failure_persistence: None, rng_seed: proptest::test_runner::RngSeed::Fixed(20261029), ..ProptestConfig::default()})]
    #[test]
    fn law_region_is_four_bytes_roundtrips_and_rejects_tail(province in any::<[u8;2]>(), city in any::<u16>()) {
        let region=LawRegion {province_code:province,city_number:city};
        let encoded=region.encode();
        prop_assert_eq!(&encoded[..2], &province);
        prop_assert_eq!(&encoded[2..], &city.to_le_bytes());
        prop_assert_eq!(LawRegion::decode_all(&mut &encoded[..]).unwrap(),region);
        let mut damaged=encoded;damaged.push(0);
        prop_assert!(LawRegion::decode_all(&mut &damaged[..]).is_err());
    }
}
