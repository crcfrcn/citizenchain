// Moved access regression tests, mounted beside their original implementation scopes.

macro_rules! access_tests {
    (authorization_rules) => {
        // 验证国家、省、市、镇管理员的数据可见范围。 / Verify the data visible range of national, provincial, municipal and town administrators.

        use super::*;

        #[test]
        fn national_sees_every_province() {
            let s = VisibleScope::national();
            assert!(s.includes_province("安徽省"));
            assert!(s.includes_province("广东省"));
            assert!(s.includes_city("合肥市"));
            assert!(s.includes_town("任意镇"));
        }

        #[test]
        fn province_limited_to_own_province_all_cities() {
            let s = VisibleScope::province("安徽省".to_string());
            assert!(s.includes_province("安徽省"));
            assert!(!s.includes_province("广东省"));
            assert!(s.includes_city("合肥市"));
            assert!(s.includes_town("任意镇"));
            assert!(s.skip_province_list);
            assert!(!s.skip_city_list);
        }

        #[test]
        fn city_limited_to_own_city_all_towns() {
            let s = VisibleScope::city("安徽省".to_string(), "合肥市".to_string());
            assert!(s.includes_province("安徽省"));
            assert!(s.includes_city("合肥市"));
            assert!(!s.includes_city("芜湖市"));
            assert!(s.includes_town("任意镇"));
            assert!(s.skip_city_list);
            assert!(!s.skip_town_list);
        }

        #[test]
        fn town_limited_to_own_town() {
            let s = VisibleScope::town(
                "安徽省".to_string(),
                "合肥市".to_string(),
                "三十岗镇".to_string(),
            );
            assert!(s.includes_province("安徽省"));
            assert!(s.includes_city("合肥市"));
            assert!(s.includes_town("三十岗镇"));
            assert!(!s.includes_town("董铺镇"));
            // 无镇维度记录(town 空,如手动创建机构)对镇级管理员仍可见,不被误锁。 / No town dimension record (town empty, such as manually creating institutions) is still visible to the town administrator and is not locked by mistake.
            assert!(s.includes_town(""));
            assert!(s.skip_town_list);
        }

        #[test]
        fn empty_scope_matches_nothing() {
            let s = VisibleScope::empty();
            assert!(!s.includes_province("安徽省"));
            assert!(!s.can_write);
        }

    };
}
