// Regression tests, expanded in their original module scopes.

macro_rules! registry_orgs_tests {
    (institutions_private_common) => {
        // 验证注册协会实例营利属性及其他机构固定属性。 / Verify the profit-tor-profit attributes of the registered association instance and the fixed attributes of other institutions.

        use super::*;

        #[test]
        fn association_keeps_instance_p1_while_fixed_types_define_p1() {
            let association = resolve_private_type_rule("ASSOCIATION", None).expect("association");
            assert_eq!(association.institution_code, "SFAS");
            assert_eq!(association.p1, None);

            let company = resolve_private_type_rule("COMPANY", None).expect("company");
            assert_eq!(company.p1, Some("1"));
            let welfare = resolve_private_type_rule("WELFARE", None).expect("welfare");
            assert_eq!(welfare.p1, Some("0"));
        }
    };

    (institutions_registration_naming_tests) => {
        // 验证机构登记范围预检使用机构辖区且拒绝退役名单字段。 / Verify the registration scope of the institution, pre-check the jurisdiction of the institution and refuse to retire the list field.

        use super::*;

        #[test]
        fn scope_precheck_keeps_location_and_rejects_retired_admin_fields() {
            let ctx = AdminAuthContext {
                private_application: false,
                wallet_epoch: "1".into(),
                person_cid: onstate::testing::person_cid(),
                roles: vec![onstate::authentication::login::AdminRole { code: "CITY_REGISTRY_COMMISSIONER".into(), province: Some("贵州省".into()), city: Some("绥阳市".into()), town: None }],
                account_id: format!("0x{}", "11".repeat(32)),
                institution_cid_number: format!(
                    "GZ018-CREG{}-000000001-2026",
                    genesis::cid::number::checksum_char_m1("GZ018CREG0000000012026", false)
                ),
                institution_code: "CREG".into(),
                admin_level: None,
                family_name: "测".into(),
                given_name: "试".into(),
                scope_province_name: Some("贵州省".into()),
                scope_city_name: Some("绥阳市".into()),
                scope_town_name: None,
                short_name: None,
            };
            let a = format!("0x{}", "22".repeat(32));
            let b = format!("0x{}", "33".repeat(32));
            let input = serde_json::json!({"provinceName":"贵州省","cityName":"绥阳市"});
            assert!(precheck_institution_create_scope(&ctx, &input).is_ok());
            let outside = serde_json::json!({"provinceName":"广东省","cityName":"绥阳市"});
            assert!(precheck_institution_create_scope(&ctx, &outside).is_err());
            let retired = serde_json::json!({"provinceName":"贵州省","cityName":"绥阳市","admins":[{"accountId":a},{"accountId":b}]});
            assert!(precheck_institution_create_scope(&ctx, &retired).is_err());
            let legacy = serde_json::json!({"provinceName":"贵州省", "cityName":"绥阳市",
                    "admins":[{"account_id":a},{"account_id":b}]});
            assert!(precheck_institution_create_scope(&ctx, &legacy).is_err());
            let duplicate = serde_json::json!({"provinceName":"贵州省", "cityName":"绥阳市",
                    "admins":[{"accountId":a},{"accountId":a}]});
            assert!(precheck_institution_create_scope(&ctx, &duplicate).is_err());
        }
    };
}
