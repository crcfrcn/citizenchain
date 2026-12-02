//! 验证CID号码、年份边界和账户派生的协议一致性。 / Verify the consistency of the CID number, year boundary and the agreement derived from the account.

mod code {

    use crate::cid::code::*;

    #[test]
    fn country_code_uses_constitution_name() {
        let registered = country_entry(COUNTRY_CODE).unwrap();
        assert_eq!(
            country_code_text(&COUNTRY_CODE),
            Some(registered.properties.country_code)
        );
        let names = registered.properties.country_name;
        assert_eq!(COUNTRY_INFO.full_name, names.full_name);
        assert_eq!(COUNTRY_INFO.short_name, names.short_name);
        assert_eq!(COUNTRY_INFO.full_name_zh, names.full_name_zh);
        assert_eq!(COUNTRY_INFO.short_name_zh, names.short_name_zh);
        assert_eq!(COUNTRY_INFO.full_name_en, names.full_name_en);
        assert_eq!(COUNTRY_INFO.short_name_en, names.short_name_en);
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(format!("../../chains/{}.json", crate::core_const::CHAIN_ID));
        let spec: serde_json::Value =
            serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        assert_eq!(
            spec["properties"]["countryName"],
            serde_json::json!({
                "full_name": COUNTRY_INFO.full_name,
                "short_name": COUNTRY_INFO.short_name,
                "full_name_zh": COUNTRY_INFO.full_name_zh,
                "short_name_zh": COUNTRY_INFO.short_name_zh,
                "full_name_en": COUNTRY_INFO.full_name_en,
                "short_name_en": COUNTRY_INFO.short_name_en,
            })
        );
    }

    #[test]
    fn national_identity_is_selected_from_the_existing_cc58_registry() {
        use crate::core_const::{CC58_FORMAT, CHAIN_ID, CHAIN_NAME};
        let selected = country_entry(COUNTRY_CODE).unwrap();
        assert_eq!(
            (CHAIN_NAME, CHAIN_ID, CC58_FORMAT),
            (selected.name, selected.id, selected.properties.cc58_format)
        );
        assert_eq!(selected.protocol_id, CHAIN_ID);
        const US: &cc58::RegistryEntry = match country_entry(*b"US") {
            Some(entry) => entry,
            None => panic!("US registration required"),
        };
        let us = US;
        assert_eq!(us.name, "CitizenChainUS");
        assert_eq!(us.id, "citizenchain-us");
        assert_eq!(us.protocol_id, us.id);
        assert!(country_entry(*b"ZZ").is_none());
        assert!(country_entry(*b"us").is_none());
    }

    #[test]
    fn province_codes_are_two_uppercase_and_unique() {
        assert_eq!(PROVINCE_CODE_INFOS.len(), 43);
        for info in PROVINCE_CODE_INFOS {
            let text = province_code_text(&info.province_code).expect("province code ascii");
            assert_eq!(text.len(), 2);
            assert!(text.chars().all(|ch| ch.is_ascii_uppercase()));
        }
        for (i, province_code) in PROVINCE_CODES.iter().enumerate() {
            for other_province_code in PROVINCE_CODES.iter().skip(i + 1) {
                assert_ne!(province_code, other_province_code, "province duplicate");
            }
        }
        assert_eq!(province_code_by_name("广东省"), Some(*b"GD"));
        assert_eq!(province_name_by_code(b"HJ"), Some("合江省"));
    }

    #[test]
    fn institution_codes_are_three_or_four_uppercase_and_unique() {
        assert_eq!(INSTITUTION_CODE_INFOS.len(), 104);
        for info in INSTITUTION_CODE_INFOS {
            let text = info.institution_code_text;
            assert!(text.len() == 3 || text.len() == 4);
            assert!(text.chars().all(|ch| ch.is_ascii_uppercase()));
            assert_eq!(institution_code_from_str(text), Some(info.institution_code));
            assert_eq!(
                institution_code_from_str(info.institution_code_label),
                Some(info.institution_code)
            );
        }
        for (i, institution_code) in ALL_CODES.iter().enumerate() {
            for other_institution_code in ALL_CODES.iter().skip(i + 1) {
                assert_ne!(
                    institution_code, other_institution_code,
                    "institution duplicate"
                );
            }
        }
    }

    #[test]
    fn classification_spot_check() {
        assert_eq!(institution_code_text(&NRC), Some("NRC"));
        assert_eq!(institution_code_label(&NRC), Some("国家储委会"));
        assert!(is_fixed_governance_code(&NRC));
        assert!(!is_registered_multisig_code(&NRC));
        assert!(is_public_legal_code(&NRC));
        assert!(is_fixed_governance_code(&FRG));
        assert!(!is_registered_multisig_code(&FRG));
        assert!(!is_institution_code(&FRG));
        assert!(is_fixed_governance_code(&NJD));
        assert!(!is_registered_multisig_code(&NJD));
        assert!(is_public_legal_code(&NJD));
        assert_eq!(
            institution_code_label(&code_bytes("FDA")),
            Some("食品药品监管局")
        );
        assert_eq!(
            institution_code_label(&code_bytes("NGB")),
            Some("国民警卫局")
        );
        assert_eq!(admin_level(&code_bytes("ARM")), Some(AdminLevel::National));
        assert_eq!(admin_level(&code_bytes("NGC")), Some(AdminLevel::National));

        assert!(is_personal_code(&PMUL));
        assert!(is_registered_multisig_code(&PMUL));
        assert!(!is_institution_code(&PMUL));

        assert!(is_institution_code(b"CGOV"));
        assert!(is_institution_code(b"SFLP"));
        assert!(is_unincorporated_code(b"UNIN"));
        assert!(is_person_code(b"CTZN"));
        assert!(!is_registered_multisig_code(b"CTZN"));
    }

    #[test]
    fn profit_policy_spot_check() {
        assert_eq!(profit_policy(b"SFGQ"), Some(ProfitPolicy::Profit));
        assert_eq!(profit_policy(b"SFGY"), Some(ProfitPolicy::NonProfit));
        assert_eq!(profit_policy(b"SFAS"), Some(ProfitPolicy::Variable));
        assert_eq!(profit_policy(b"SMTP"), Some(ProfitPolicy::Variable));
        assert_eq!(profit_policy(b"UNIN"), Some(ProfitPolicy::InheritParent));
    }

    #[test]
    fn fixed_governance_thresholds_match_constants() {
        assert_eq!(fixed_governance_pass_threshold(&NRC), Some(13));
        assert_eq!(fixed_governance_pass_threshold(&PRC), Some(6));
        assert_eq!(fixed_governance_pass_threshold(&PRB), Some(6));
        assert_eq!(fixed_governance_pass_threshold(&FRG), Some(3));
        assert_eq!(fixed_governance_pass_threshold(&NJD), Some(8));
        assert_eq!(fixed_governance_pass_threshold(&PMUL), None);
        assert_eq!(fixed_governance_pass_threshold(b"CGOV"), None);
    }

    #[test]
    fn code_bytes_pads_three_char() {
        assert_eq!(code_bytes("NRC"), *b"NRC\0");
        assert_eq!(code_bytes("CGOV"), *b"CGOV");
    }
}
mod number {
    use crate::cid::code;

    use crate::cid::generator::{generate_cid_number, GenerateCidNumberInput};
    use crate::cid::number::*;

    fn gen(institution: &str, p1: &str, province: &str, city: &str) -> String {
        let province_code = code::province_code_by_name(province)
            .and_then(|code| code::province_code_text(&code))
            .expect("test province code");
        let city_code = match city {
            "荔湾市" => "001",
            _ => "001",
        };
        generate_cid_number(GenerateCidNumberInput {
            public_key: "0xabcd",
            p1,
            province_code,
            province_name: province,
            city_code,
            city_name: city,
            year: 2026,
            institution,
        })
        .expect("cid should generate")
    }

    #[test]
    fn roundtrip_three_char_layout() {
        // 3 字符码 roundtrip。 / 3 character code roundtrip.
        let code = gen("NRC", "0", "广东省", "荔湾市");
        let parts = parse_cid_number_parts(&code).expect("must parse");
        assert_eq!(parts.institution, code::NRC);
        assert_eq!(parts.institution_code_text, "NRC");
        assert!(!parts.profit);
        assert!(validate_cid_number_format(&code).is_ok());
    }

    #[test]
    fn scope_codes_are_derived_from_validated_r5() {
        let number = gen("CGOV", "0", "广东省", "荔湾市");
        assert_eq!(
            cid_scope_codes(number.as_bytes()).expect("valid cid has scope"),
            (*b"GD", *b"001")
        );
        assert!(cid_scope_codes(b"GD001-CGOVX-944805165").is_err());
    }

    #[test]
    fn person_cid_parses_but_has_no_scope() {
        // 人主体 CID(公民/居民/智能人):CN 前缀号段能生成+解析,但不产出省/市作用域(fail-closed)。 / Human subject CID (citizen/resident/intelligent person): CN prefix segment can generate + analyze, but does not produce provincial/municipal scope (fail-closed).
        for institution in ["CTZN", "NATP", "SMTP"] {
            let code = generate_cid_number(GenerateCidNumberInput {
                public_key: "0xabcd",
                p1: "1",
                province_code: "",
                province_name: "",
                city_code: "",
                city_name: "",
                year: 2026,
                institution,
            })
            .unwrap_or_else(|e| panic!("{institution} cid should generate: {e}"));
            assert_eq!(&code[0..2], "CN");
            let parts = parse_cid_number_parts(&code).expect("person cid must parse");
            assert!(
                cid_scope_codes(code.as_bytes()).is_err(),
                "{institution} must have no scope"
            );
            let _ = parts;
        }
    }

    #[test]
    fn roundtrip_four_char_profit() {
        // 4 字符盈利码 roundtrip。 / 4-character profit code roundtrip.
        let code = gen("SFGQ", "1", "广东省", "荔湾市");
        let parts = parse_cid_number_parts(&code).expect("must parse");
        assert_eq!(parts.institution, *b"SFGQ");
        assert!(parts.profit);
        assert!(parts.checksum.is_ascii_digit());
    }

    #[test]
    fn roundtrip_four_char_nonprofit() {
        // 4 字符非盈利码 roundtrip。 / 4 characters non-profit code roundtrip.
        let code = gen("CGOV", "0", "广东省", "荔湾市");
        let parts = parse_cid_number_parts(&code).expect("must parse");
        assert_eq!(parts.institution, *b"CGOV");
        assert!(!parts.profit);
        assert!(parts.checksum.is_ascii_uppercase());
    }

    #[test]
    fn all_codes_roundtrip_generate_parse() {
        // 全部发号码都必须生成、解析一致。 / All sending numbers must be generated and parsed consistently.
        for institution_code in code::ALL_CODES {
            if institution_code == code::PMUL {
                continue;
            }
            let number = generate_cid_number(GenerateCidNumberInput {
                public_key: "0xfeed",
                // 固定策略会忽略 p1。 / The fixed policy will ignore p1.
                p1: "1",
                province_code: "GD",
                province_name: "广东省",
                city_code: "001",
                city_name: "荔湾市",
                year: 2026,
                institution: code::institution_code_text(&institution_code)
                    .expect("institution code text"),
            })
            .unwrap_or_else(|e| {
                panic!(
                    "{} should generate: {e}",
                    code::institution_code_text(&institution_code).expect("institution code text")
                )
            });
            let parts = parse_cid_number_parts(&number).unwrap_or_else(|e| {
                panic!(
                    "{} should parse: {e}",
                    code::institution_code_text(&institution_code).expect("institution code text")
                )
            });
            assert_eq!(
                parts.institution,
                institution_code,
                "roundtrip code mismatch for {}",
                code::institution_code_text(&institution_code).expect("institution code text")
            );
            assert!(validate_cid_number_format(&number).is_ok());
        }
    }

    #[test]
    fn rejects_bad_segment_count() {
        assert!(validate_cid_number_format("GD001-CGOVX-944805165").is_err());
    }

    #[test]
    fn rejects_empty() {
        assert!(validate_cid_number_format("").is_err());
        assert!(validate_cid_number_format("   ").is_err());
    }

    #[test]
    fn rejects_lowercase() {
        let code = gen("CGOV", "0", "广东省", "荔湾市");
        let lowered = code.to_lowercase();
        assert!(validate_cid_number_format(&lowered).is_err());
    }

    #[test]
    fn rejects_legacy_format() {
        // 旧版号必须校验失败。 / The old version must fail to verify.
        assert!(validate_cid_number_format("LN001-NRC05-944805165-2026").is_err());
        assert!(validate_cid_number_format("GFR-AH001-ZF0X-898100720-2026").is_err());
    }

    #[test]
    fn rejects_tampered_checksum() {
        let code = gen("NRC", "0", "广东省", "荔湾市");
        // 篡改校验位。 / Tamper with the check bit.
        let chars: Vec<char> = code.chars().collect();
        // 第二段最后一位是校验位。 / The last one in the second paragraph is the verification bit.
        let parts: Vec<&str> = code.split('-').collect();
        let seg2 = parts[1];
        let bad_checksum = if seg2.ends_with('0') { '1' } else { '0' };
        let tampered = format!(
            "{}-{}{}-{}-{}",
            parts[0],
            &seg2[..4],
            bad_checksum,
            parts[2],
            parts[3]
        );
        let _ = chars; // 抑制未使用变量告警。 / silence
        assert!(validate_cid_number_format(&tampered).is_err());
    }
}
mod official_template {

    use crate::cid::official_template::*;

    #[test]
    fn template_family_counts() {
        assert_eq!(PROVINCE_DEPARTMENT_TEMPLATES.len(), 11);
        assert_eq!(CITY_TEMPLATES.len(), 17);
        assert_eq!(TOWN_TEMPLATES.len(), 14);
    }

    #[test]
    fn name_composition_matches_reverse_verified_examples() {
        let gov = &CITY_TEMPLATES[0];
        assert_eq!(gov.short_name("荔湾市"), "荔湾市政府");
        assert_eq!(gov.full_name("荔湾市"), "荔湾市自治政府");
        let dept = &PROVINCE_DEPARTMENT_TEMPLATES[0];
        assert_eq!(dept.short_name("广东省"), "广东省国防厅");
        let town = &TOWN_TEMPLATES[0];
        assert_eq!(town.short_name("锦程镇"), "锦程镇政府");
    }
}
mod official_derive {
    #[test]
    fn every_derived_institution_exposes_six_complete_names() {
        crate::cid::official_derive::for_each_public_institution(|item| {
            let lookup =
                crate::cid::official_derive::builtin_institution_name(item.cid_number.as_bytes())
                    .expect("derived lookup");
            for (expected, found) in [
                item.full_name,
                item.short_name,
                item.full_name_zh,
                item.short_name_zh,
                item.full_name_en,
                item.short_name_en,
            ]
            .into_iter()
            .zip([
                lookup.full_name.as_str(),
                lookup.short_name.as_str(),
                lookup.full_name_zh.as_str(),
                lookup.short_name_zh.as_str(),
                lookup.full_name_en.as_str(),
                lookup.short_name_en.as_str(),
            ]) {
                assert_eq!(expected.as_bytes(), found.as_bytes(), "{}", item.cid_number);
            }
            assert_eq!(item.full_name, item.full_name_zh);
            assert_eq!(item.short_name, item.short_name_zh);
            for name in [
                item.full_name,
                item.short_name,
                item.full_name_zh,
                item.short_name_zh,
                item.full_name_en,
                item.short_name_en,
            ] {
                assert!(!name.trim().is_empty(), "{} 缺少完整名称", item.cid_number);
            }
            assert!(item.full_name_en.is_ascii());
            assert!(item.short_name_en.is_ascii());
        });
        for template in crate::cid::official_template::TOWN_TEMPLATES {
            let names = template.names("锦程镇", "Jincheng Town");
            assert_eq!(names.full_name, names.full_name_zh);
            assert_eq!(names.short_name, names.short_name_zh);
            assert!(names.full_name_en.starts_with("Jincheng Town "));
            assert!(names.short_name_en.starts_with("Jincheng Town "));
        }
    }

    use crate::cid::official_derive::*;
    use alloc::collections::BTreeSet;
    use alloc::string::ToString;

    #[test]
    fn derived_count_matches_area_and_templates() {
        assert_eq!(
            public_institution_derived_count(),
            49_297,
            "派生机构总数 = 11×43 + 17×2872"
        );
    }

    #[test]
    fn every_derived_number_is_valid_public_and_unique() {
        let expected = public_institution_derived_count();
        let mut count = 0usize;
        let mut seen = BTreeSet::<String>::new();
        for_each_public_institution(|item| {
            let (cid, full, short) = (item.cid_number, item.full_name, item.short_name);
            count += 1;
            let parts = crate::cid::number::parse_cid_number_parts(cid)
                .unwrap_or_else(|e| panic!("派生号 {cid} 非法: {e}"));
            assert!(
                crate::cid::code::is_public_legal_code(&parts.institution),
                "派生号 {cid} 非公权家族"
            );
            assert!(!full.is_empty() && !short.is_empty(), "派生名不能为空");
            assert!(seen.insert(cid.to_string()), "派生号 {cid} 重复");
        });
        assert_eq!(count, expected, "枚举数量与推导一致");
    }

    #[test]
    fn genesis_institution_numbers_are_globally_unique() {
        // 全量创世机构号必须全局唯一:常量直铸(296 公权)+ 私权基金会 + 模板派生(49,297) / The full number of Genesis institutions must be unique in the whole situation: constant direct casting (296 public rights) + private rights foundation + template derivative (49,297)
        // 三者跨集合、集合内都不得重号。派生号一旦与某常量机构撞号,会在 publicentity / The three should not be doubled across the collection and in the collection. Once the derivative number collides with a constant institution, it will be in publicentity.
        // 存储里静默覆盖;故在此显式断言,不依赖「机构码族不相交」的隐式推理。 / Silent overlay in storage; therefore, explicit assertions here do not rely on the implicit reasoning of "institutional code families do not intersect".
        use crate::cid::country::citizenchain::CITIZENCHAIN_FOUNDATION;
        use crate::cid::country::country_cb::COUNTRY_CB;
        use crate::cid::country::country_ch::COUNTRY_CH;
        use crate::cid::country::country_jc::COUNTRY_JC;
        use crate::cid::country::country_jy::COUNTRY_JY;
        use crate::cid::country::country_lf::COUNTRY_LF;
        use crate::cid::country::country_sf::COUNTRY_SF;
        use crate::cid::country::country_zf::COUNTRY_ZF;

        let mut seen = BTreeSet::<String>::new();

        // 先放入常量机构号(7 张公权表 + 私权基金会),逐条断言常量之间不重复。 / First, put in the constant institution number (7 public power sheets + private rights foundation), and do not duplicate each assertions constant.
        for cid in COUNTRY_CB
            .iter()
            .map(|n| n.cid_number)
            .chain(COUNTRY_CH.iter().map(|n| n.cid_number))
            .chain(COUNTRY_ZF.iter().map(|n| n.cid_number))
            .chain(COUNTRY_JC.iter().map(|n| n.cid_number))
            .chain(COUNTRY_SF.iter().map(|n| n.cid_number))
            .chain(COUNTRY_LF.iter().map(|n| n.cid_number))
            .chain(COUNTRY_JY.iter().map(|n| n.cid_number))
            .chain(core::iter::once(CITIZENCHAIN_FOUNDATION.cid_number))
        {
            assert!(seen.insert(cid.to_string()), "常量创世机构号 {cid} 重复");
        }

        // 再枚举全部派生机构号,断言与常量及彼此都不重号。 / Then enumerate all the derived institution numbers, assertions and constants and each other are not repeated.
        for_each_public_institution(|item| {
            let cid = item.cid_number;
            assert!(
                seen.insert(cid.to_string()),
                "派生创世机构号 {cid} 与常量或其它派生机构重号"
            );
        });
    }
}
mod generator {

    use crate::cid::generator::*;

    fn gen(institution: &str, p1: &str) -> String {
        generate_cid_number(GenerateCidNumberInput {
            public_key: "0xabcd",
            p1,
            province_code: "GD",
            province_name: "广东省",
            city_code: "001",
            city_name: "荔湾市",
            year: 2026,
            institution,
        })
        .expect("cid should generate")
    }

    #[test]
    fn all_person_codes_are_country_prefixed_not_province() {
        // 人主体(公民 CTZN / 居民 NATP / 智能人 SMTP)统一去地域化:R5 = 本国码 + 号码高 3 位。 / Human subjects use the selected country code plus three high number digits.
        for institution in ["CTZN", "NATP", "SMTP"] {
            let code = gen(institution, "1");
            let r5 = code.split('-').next().expect("r5 segment");
            assert_eq!(
                &r5[0..2],
                crate::cid::code::country_code_text(&crate::cid::code::COUNTRY_CODE).unwrap(),
                "{institution} uses the selected country"
            );
            assert!(r5[2..5].chars().all(|c| c.is_ascii_digit()));
            let other = generate_cid_number(GenerateCidNumberInput {
                public_key: "0xabcd",
                p1: "1",
                province_code: "XX",
                province_name: "unused",
                city_code: "999",
                city_name: "unused",
                year: 2026,
                institution,
            })
            .unwrap();
            assert_eq!(code, other, "人主体CID不应依赖省市输入");
        }
    }

    #[test]
    fn person_cid_needs_no_province() {
        // 自助占号无居住地:人主体号段只吃公钥/码/年,省市留空也能生成(区别于机构码)。 / Self-service account without residence: the main number segment only eats public key/code/year, and the province and city can also be generated if it is left blank (different from the institutional code).
        for institution in ["CTZN", "NATP", "SMTP"] {
            let code = generate_cid_number(GenerateCidNumberInput {
                public_key: "0xabcd",
                p1: "1",
                province_code: "",
                province_name: "",
                city_code: "",
                city_name: "",
                year: 2026,
                institution,
            })
            .unwrap_or_else(|e| panic!("{institution} cid should generate without province: {e}"));
            assert_eq!(&code[0..2], "CN");
        }
    }

    #[test]
    fn citizen_cid_number_golden() {
        // 人主体 CID 号段金标(model B dev //0 公钥,CTZN,2026 年)。CN 前缀 + 12 位号段: / Main body CID segment golden fixtures (model B dev //0 public key, CTZN, 2026). CN prefix + 12-digit segment:
        // R5[2:5] 高 3 位 + N9 低 9 位共同构成 1e12/年容量。逐字节钉死,防生成规则漂移。 / R5[2:5] high 3 bits + N9 low 9 bits together constitute 1e12/year capacity. Nailed by byte, anti-generation rule drift.
        let code = generate_cid_number(GenerateCidNumberInput {
            public_key: "0x2afba9278e30ccf6a6ceb3a8b6e336b70068f045c666f2e7f4f9cc5f47db8972",
            p1: "1",
            province_code: "",
            province_name: "",
            city_code: "",
            city_name: "",
            year: 2026,
            institution: "CTZN",
        })
        .expect("citizen golden cid should generate");
        assert_eq!(code, "CN951-CTZN1-539598435-2026");
    }

    #[test]
    fn public_legal_keeps_real_city_code() {
        let code = gen("CGOV", "0");
        assert_eq!(code.split('-').next(), Some("GD001"));
    }

    #[test]
    fn three_char_national_layout_shape() {
        let code = gen("NRC", "0");
        let seg2 = code.split('-').nth(1).unwrap();
        assert_eq!(seg2.len(), 5);
        assert_eq!(&seg2[0..3], "NRC");
        assert_eq!(&seg2[3..4], "0");
    }

    #[test]
    fn pmul_has_no_number() {
        let r = generate_cid_number(GenerateCidNumberInput {
            public_key: "0x1",
            p1: "0",
            province_code: "GD",
            province_name: "广东省",
            city_code: "001",
            city_name: "荔湾市",
            year: 2026,
            institution: "PMUL",
        });
        assert!(r.is_err());
    }
}

#[test]
fn cid_u32_year_preserves_legacy_numbers_and_derived_accounts() {
    use crate::account_derive::AccountKind;
    use crate::cid::generator::{generate_cid_number, GenerateCidNumberInput};
    // 独立按修改前协议固定的旧号金标，覆盖四位补零、三字符码及四字符码。 / Independently according to the old number golden fixtures fixed in the protocol before modification, it covers four-digit zero, three-character code and four-character code.
    let legacy = [
        ("CTZN", 0u32, "CN601-CTZN9-143904391-0000"),
        ("CTZN", 1u32, "CN506-CTZN5-734108721-0001"),
        ("CTZN", 999u32, "CN905-CTZN0-799519147-0999"),
        ("CTZN", 2026u32, "CN951-CTZN1-539598435-2026"),
        ("CTZN", 9999u32, "CN639-CTZN1-067641634-9999"),
        ("CGOV", 0u32, "GD001-CGOVS-737162325-0000"),
        ("CGOV", 1u32, "GD001-CGOVF-272999728-0001"),
        ("CGOV", 999u32, "GD001-CGOVL-832336522-0999"),
        ("CGOV", 2026u32, "GD001-CGOVU-314370345-2026"),
        ("CGOV", 9999u32, "GD001-CGOVR-919419292-9999"),
        ("NRC", 0u32, "GD001-NRC0A-491666816-0000"),
        ("NRC", 1u32, "GD001-NRC0B-335194354-0001"),
        ("NRC", 999u32, "GD001-NRC0L-694131393-0999"),
        ("NRC", 2026u32, "GD001-NRC01-509638490-2026"),
        ("NRC", 9999u32, "GD001-NRC04-205167422-9999"),
    ];
    for (institution, year, expected) in legacy {
        let cid = generate_cid_number(GenerateCidNumberInput {
            public_key: "0x2afba9278e30ccf6a6ceb3a8b6e336b70068f045c666f2e7f4f9cc5f47db8972",
            p1: "1",
            province_code: "GD",
            province_name: "广东省",
            city_code: "001",
            city_name: "荔湾市",
            year,
            institution,
        })
        .unwrap();
        assert_eq!(cid, expected);
        assert_eq!(
            crate::cid::number::parse_cid_number_parts(expected)
                .unwrap()
                .year,
            year
        );
        assert_eq!(
            AccountKind::InstitutionMain {
                cid_number: cid.as_bytes()
            }
            .derive(crate::core_const::CC58_FORMAT),
            AccountKind::InstitutionMain {
                cid_number: expected.as_bytes()
            }
            .derive(crate::core_const::CC58_FORMAT),
        );
    }
}

#[test]
fn cid_u32_year_boundaries_roundtrip_without_expanding_storage() {
    use crate::cid::{
        generator::{generate_cid_number, GenerateCidNumberInput},
        number::parse_cid_number_parts,
    };
    for institution in ["CTZN", "NATP", "SMTP", "CGOV", "NRC"] {
        for year in [0u32, 1, 9999, 10000, 100000, u32::MAX] {
            let cid = generate_cid_number(GenerateCidNumberInput {
                public_key: "cid-year-boundary",
                p1: "1",
                province_code: "GD",
                province_name: "广东省",
                city_code: "001",
                city_name: "荔湾市",
                year,
                institution,
            })
            .unwrap();
            assert_eq!(parse_cid_number_parts(&cid).unwrap().year, year);
            assert_eq!(cid.rsplit('-').next().unwrap(), format!("{year:04}"));
            assert_eq!(cid.len(), 22 + format!("{year:04}").len());
            assert!(cid.len() <= crate::core_const::CID_NUMBER_MAX_BYTES as usize);
            if year == u32::MAX {
                assert_eq!(cid.len(), 32);
            }
        }
    }
}

#[test]
fn cid_year_rejects_overflow_noncanonical_and_nondigit_text_with_valid_checksums() {
    use crate::cid::number::{
        checksum_char_m1, parse_cid_number_parts, validate_cid_number_format,
    };
    let make = |year: &str| {
        let payload = format!("GD001CGOV000000001{year}");
        let check = checksum_char_m1(&payload, false);
        format!("GD001-CGOV{check}-000000001-{year}")
    };
    for year in [
        "0",
        "1",
        "999",
        "02026",
        "00002026",
        "010000",
        "4294967296",
        "9999999999",
        "10000000000",
        "-1",
        "+2026",
        "20A6",
        "２０２６",
    ] {
        assert!(parse_cid_number_parts(&make(year)).is_err(), "{year}");
    }
    for year in ["0000", "0001", "2026", "9999", "10000", "4294967295"] {
        let cid = make(year);
        assert_eq!(validate_cid_number_format(&cid).unwrap(), cid);
    }
}
