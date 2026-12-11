//! 核对内置机构各类保留账户与统一派生原语的逐字节一致性。 / Check the byte-by-byte consistency of various reserved accounts of the built-in institution and the unified derived original language.

mod derive {

    use crate::account_derive::AccountKind;
    use crate::core_const::CC58_FORMAT;

    #[test]
    fn country_ch_main_pay_accounts_match_derive_primitive() {
        for n in crate::cid::country::country_ch::COUNTRY_CH {
            let cid = n.cid_number.as_bytes();
            assert_eq!(
                n.main_account,
                AccountKind::InstitutionMain { cid_number: cid }.derive(CC58_FORMAT),
                "省储行 {} 主账户派生漂移",
                n.full_name
            );
            assert_eq!(
                n.pay_account,
                AccountKind::InstitutionPay { cid_number: cid }.derive(CC58_FORMAT),
                "省储行 {} 公民付账户派生漂移",
                n.full_name
            );
        }
    }

    #[test]
    fn country_cb_main_pay_accounts_match_derive_primitive() {
        for n in crate::cid::country::country_cb::COUNTRY_CB {
            let cid = n.cid_number.as_bytes();
            assert_eq!(
                n.main_account,
                AccountKind::InstitutionMain { cid_number: cid }.derive(CC58_FORMAT),
                "储委会 {} 主账户派生漂移",
                n.full_name
            );
            assert_eq!(
                n.pay_account,
                AccountKind::InstitutionPay { cid_number: cid }.derive(CC58_FORMAT),
                "储委会 {} 公民付账户派生漂移",
                n.full_name
            );
        }
    }

    #[test]
    fn country_other_institutions_main_fee_match_derive_primitive() {
        macro_rules! check_arr {
            ($arr:expr, $label:expr) => {
                for n in $arr {
                    let cid = n.cid_number.as_bytes();
                    assert_eq!(
                        n.main_account,
                        AccountKind::InstitutionMain { cid_number: cid }.derive(CC58_FORMAT),
                        "{} {} 主账户派生漂移",
                        $label,
                        n.full_name
                    );
                    assert_eq!(
                        n.pay_account,
                        AccountKind::InstitutionPay { cid_number: cid }.derive(CC58_FORMAT),
                        "{} {} 公民付账户派生漂移",
                        $label,
                        n.full_name
                    );
                }
            };
        }
        check_arr!(crate::cid::country::country_zf::COUNTRY_ZF, "政府");
        check_arr!(crate::cid::country::country_lf::COUNTRY_LF, "立法");
        check_arr!(crate::cid::country::country_sf::COUNTRY_SF, "司法");
        check_arr!(crate::cid::country::country_jc::COUNTRY_JC, "监察");
        check_arr!(crate::cid::country::country_jy::COUNTRY_JY, "教育");
        check_arr!(
            core::slice::from_ref(&crate::cid::country::citizenchain::CITIZENCHAIN_FOUNDATION),
            "公民链技术"
        );
    }

    #[test]
    fn reserved_account_list_matches_builtin_institution_accounts() {
        let mut accounts: Vec<[u8; 32]> = Vec::new();
        macro_rules! push_main_fee {
            ($arr:expr) => {
                for node in $arr {
                    accounts.push(node.main_account);
                    accounts.push(node.pay_account);
                }
            };
        }

        push_main_fee!(crate::cid::country::country_cb::COUNTRY_CB);
        push_main_fee!(crate::cid::country::country_ch::COUNTRY_CH);
        push_main_fee!(crate::cid::country::country_zf::COUNTRY_ZF);
        push_main_fee!(crate::cid::country::country_jc::COUNTRY_JC);
        push_main_fee!(crate::cid::country::country_lf::COUNTRY_LF);
        push_main_fee!(crate::cid::country::country_sf::COUNTRY_SF);
        push_main_fee!(crate::cid::country::country_jy::COUNTRY_JY);
        push_main_fee!(core::slice::from_ref(
            &crate::cid::country::citizenchain::CITIZENCHAIN_FOUNDATION,
        ));
        accounts.extend(
            crate::cid::country::country_ch::COUNTRY_CH
                .iter()
                .map(|node| node.stake_account),
        );
        accounts.push(crate::cid::country::country_cb::SAFETY_FUND_ACCOUNT);
        accounts.push(crate::cid::country::country_cb::NRC_HE_ACCOUNT);
        accounts.sort();
        accounts.dedup();

        assert_eq!(
            accounts.len(),
            crate::cid::country::country_zb::COUNTRY_RESERVED_MAIN_ACCOUNTS.len(),
            "制度保留地址数量必须覆盖全部内置机构主/公民付账户、省储行质押账户和国家储委会基金账户"
        );
        assert_eq!(
            accounts.as_slice(),
            crate::cid::country::country_zb::COUNTRY_RESERVED_MAIN_ACCOUNTS.as_slice(),
            "country_zb.rs 必须与内置制度账户排序去重后一致"
        );
    }

    #[test]
    fn builtin_institution_name_have_runtime_digest() {
        let digest = crate::cid::country::builtin_institution_name_digest();
        assert_ne!(digest, [0u8; 32], "内置机构名称六字段 runtime 指纹不可为空");
        // 名称常量与原件核对后，通过所属公开实现取得的独立测试金标。 / After checking the name constant with the original, the independent test golden fixtures obtained through the public realization of the affiliation.
        assert_eq!(
            digest,
            hex_literal::hex!("acfffaa508910808b57cbbd85533057d1d344953080f526211b11c6707b1f52d"),
            "内置机构名称内容、顺序或指纹算法发生漂移"
        );
    }

    #[test]
    fn builtin_institution_name_values_are_present() {
        macro_rules! check_arr {
            ($arr:expr, $label:expr) => {
                for n in $arr {
                    assert!(!n.full_name.trim().is_empty(), "{} 缺少 full_name", $label);
                    assert!(
                        !n.short_name.trim().is_empty(),
                        "{} {} 缺少 short_name",
                        $label,
                        n.full_name
                    );
                    assert_eq!(
                        n.full_name_zh, n.full_name,
                        "{} 本国语言与中文全称不一致",
                        $label
                    );
                    assert_eq!(
                        n.short_name_zh, n.short_name,
                        "{} 本国语言与中文简称不一致",
                        $label
                    );
                    assert!(
                        !n.full_name_en.trim().is_empty(),
                        "{} {} 缺少 full_name_en",
                        $label,
                        n.full_name
                    );
                    assert!(
                        !n.short_name_en.trim().is_empty(),
                        "{} {} 缺少 short_name_en",
                        $label,
                        n.full_name
                    );
                }
            };
        }
        check_arr!(crate::cid::country::country_zf::COUNTRY_ZF, "政府");
        check_arr!(crate::cid::country::country_lf::COUNTRY_LF, "立法");
        check_arr!(crate::cid::country::country_sf::COUNTRY_SF, "司法");
        check_arr!(crate::cid::country::country_jc::COUNTRY_JC, "监察");
        check_arr!(crate::cid::country::country_jy::COUNTRY_JY, "教育");
        check_arr!(crate::cid::country::country_cb::COUNTRY_CB, "储委会");
        check_arr!(crate::cid::country::country_ch::COUNTRY_CH, "储行");
        check_arr!(
            core::slice::from_ref(&crate::cid::country::citizenchain::CITIZENCHAIN_FOUNDATION),
            "公民链技术"
        );
    }
}
mod country_ch {

    use crate::cid::country::country_ch::COUNTRY_CH;
    use crate::genesis::GENESIS_CITIZEN_MAX;

    #[test]
    fn citizens_sum_matches_genesis_total() {
        // 省储行人口总和必须等于创世人口。 / Provincial Reserve Bank The sum of the population must be equal to the creation population.
        let citizens_sum: u64 = COUNTRY_CH.iter().map(|n| n.citizens_number).sum();
        assert_eq!(citizens_sum, GENESIS_CITIZEN_MAX);
    }

    #[test]
    fn stake_sum_matches_population_basis() {
        // 创立发行按每人 10_000 分汇总。 / The establishment and distribution are summarized at 10_000 points per person.
        let citizens_sum: u128 = COUNTRY_CH.iter().map(|n| n.citizens_number as u128).sum();
        let stake_sum: u128 = COUNTRY_CH.iter().map(|n| n.stake_amount).sum();
        assert_eq!(stake_sum, citizens_sum * 10_000u128);
        assert!(
            COUNTRY_CH.iter().all(|n| n.stake_amount % 10_000 == 0),
            "每家省储行创立质押本金必须按整人口基数计算，保证逐年 BP 利息可精确复算"
        );
    }

    #[test]
    fn all_china_ch_main_accounts_are_unique() {
        // 省储行主账户必须唯一。 / Provincial Reserve Bank main account must be unique.
        let mut addrs: Vec<[u8; 32]> = COUNTRY_CH.iter().map(|n| n.main_account).collect();
        let total = addrs.len();
        addrs.sort();
        addrs.dedup();
        assert_eq!(addrs.len(), total, "main_account duplicate found");
    }

    #[test]
    fn all_stake_accounts_are_unique_and_separate_from_main_accounts() {
        let mut stake_accounts: Vec<[u8; 32]> =
            COUNTRY_CH.iter().map(|n| n.stake_account).collect();
        let total = stake_accounts.len();
        stake_accounts.sort();
        stake_accounts.dedup();
        assert_eq!(stake_accounts.len(), total, "stake_account duplicate found");
        assert!(COUNTRY_CH.iter().all(|bank| !COUNTRY_CH
            .iter()
            .any(|entry| entry.main_account == bank.stake_account)));
    }
}
mod area {

    use crate::cid::country::area::*;

    #[test]
    fn area_counts_match_china_sqlite_snapshot() {
        let (p, c, t) = area_counts();
        assert_eq!(p, 43, "省数");
        assert_eq!(c, 2872, "市数");
        assert_eq!(t, 39087, "镇数");
    }

    #[test]
    fn first_city_parses() {
        let mut first_city: Option<(alloc::string::String, alloc::string::String)> = None;
        for_each_area(|item| {
            if let AreaItem::City(city) = item {
                if first_city.is_none() {
                    first_city = Some((
                        alloc::string::ToString::to_string(city.province_code),
                        alloc::string::ToString::to_string(city.city_name),
                    ));
                }
            }
        });
        let (pc, name) = first_city.expect("has city");
        assert_eq!(pc.len(), 2);
        assert!(!name.is_empty());
    }
}

/// 通过所属公开枚举导出完整名称，只写调用方明确交付的本轮输出。 / Export six-field names through the owner iterator to an explicit task output.
#[test]
fn export_institution_names() {
    let Some(path) = std::env::var_os("CITIZEN_NAMES_OUTPUT") else {
        return;
    };
    let mut names = std::collections::BTreeMap::new();
    macro_rules! add {
        ($items:expr) => { for item in $items {
            names.insert(item.cid_number.to_string(), serde_json::json!({
                "full_name":item.full_name,"short_name":item.short_name,
                "full_name_zh":item.full_name_zh,"short_name_zh":item.short_name_zh,
                "full_name_en":item.full_name_en,"short_name_en":item.short_name_en}));
        }};
    }
    use crate::cid::country::*;
    add!(country_zf::COUNTRY_ZF);
    add!(country_lf::COUNTRY_LF);
    add!(country_sf::COUNTRY_SF);
    add!(country_jc::COUNTRY_JC);
    add!(country_jy::COUNTRY_JY);
    add!(country_cb::COUNTRY_CB);
    add!(country_ch::COUNTRY_CH);
    add!(core::slice::from_ref(
        &citizenchain::CITIZENCHAIN_FOUNDATION
    ));
    crate::cid::official_derive::for_each_public_institution(|item| {
        names.insert(
            item.cid_number.to_string(),
            serde_json::json!({
            "full_name":item.full_name,"short_name":item.short_name,
            "full_name_zh":item.full_name_zh,"short_name_zh":item.short_name_zh,
            "full_name_en":item.full_name_en,"short_name_en":item.short_name_en}),
        );
    });
    assert_eq!(names.len(), 49_594);
    std::fs::write(path, serde_json::to_vec(&names).unwrap()).unwrap();
}

#[test]
fn country_definition_matches_owned_chain_spec_name_bytes() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join(format!("../../chains/{}.json", crate::core_const::CHAIN_ID));
    let spec: serde_json::Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    let names = spec["properties"]["countryName"].as_object().unwrap();
    let country = crate::cid::code::COUNTRY_INFO;
    assert_eq!(names.len(), 6);
    for (field, value) in [
        ("full_name", country.full_name),
        ("short_name", country.short_name),
        ("full_name_zh", country.full_name_zh),
        ("short_name_zh", country.short_name_zh),
        ("full_name_en", country.full_name_en),
        ("short_name_en", country.short_name_en),
    ] {
        assert_eq!(
            names[field].as_str().unwrap().as_bytes(),
            value.as_bytes(),
            "{field}"
        );
    }
}
