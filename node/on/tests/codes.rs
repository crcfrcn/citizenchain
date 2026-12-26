// Moved codes regression tests, mounted beside their original implementation scopes.

macro_rules! codes_tests {
    (codes_china_store) => {
        // 验证真实行政区划库的省市镇存在性和无效范围拒绝。 / Verify the existence and invalidity of the provinces and towns of the real administrative division library and the scope of rejection.

        use super::*;

        fn first_town_triple() -> (&'static str, &'static str, &'static str) {
            for p in provinces() {
                for c in p.cities {
                    if let Some(t) = c.towns.first() {
                        return (p.province_code, c.city_code, t.town_code);
                    }
                }
            }
            panic!("china.sqlite 至少应有一个镇供测试");
        }

        #[test]
        fn town_exists_true_for_real_triple() {
            let (pc, cc, tc) = first_town_triple();
            assert!(town_exists(pc, cc, tc));
        }

        #[test]
        fn town_exists_false_for_retired_town_code() {
            let (pc, cc, _tc) = first_town_triple();
            // 同省同市但镇 code 不存在(模拟退役/被删镇),应判孤儿。 / If there is no town code in the same province and city (simulated retirement/deleted town), orphans should be sentenced.
            assert!(!town_exists(pc, cc, "ZZZ_NOT_A_TOWN"));
        }

        #[test]
        fn town_exists_false_for_unknown_province() {
            assert!(!town_exists("__NOPE__", "001", "001"));
        }

        #[test]
        fn town_exists_true_for_empty_town_code() {
            // 空镇 code = 市级机构/储委会/部委合法态,永远不是孤儿。 / Empty town code = municipal institutions/reservation committees/ministrial commissions are legal and will never be orphans.
            assert!(town_exists("ZS", "001", ""));
            assert!(town_exists("ZS", "", ""));
            assert!(town_exists("anything", "anything", "   "));
        }
    };

    (codes_generator) => {
        // 验证各类CID生成布局、国家前缀及真实行政区编码。 / Verify the layout, national prefix and real administrative region code of various CID generations.

        use super::*;

        const ACCOUNT_ID_1: &str = "0x1111111111111111111111111111111111111111111111111111111111111111";
        const ACCOUNT_ID_2: &str = "0x2222222222222222222222222222222222222222222222222222222222222222";

        #[test]
        fn citizen_cid_is_country_prefixed() {
            // 公民(CTZN)去地域化:R5 = CN 国家码 + 号码高 3 位,不再是省码。 / Citizen (CTZN) de-regionalization: R5 = CN country code + number 3 digits higher, no longer provincial code.
            let code = generate_cid_number(GenerateCidInput {
                seed: ACCOUNT_ID_1,
                p1: "1",
                province_name: "广东省",
                city_name: "荔湾市",
                institution: "CTZN",
            })
            .expect("citizen cid should generate");
            let r5 = code.split('-').next().expect("r5 segment");
            assert_eq!(&r5[0..2], "CN");
            assert!(r5[2..5].chars().all(|c| c.is_ascii_digit()));
        }

        #[test]
        fn public_legal_keeps_real_city_code() {
            let code = generate_cid_number(GenerateCidInput {
                seed: ACCOUNT_ID_2,
                p1: "0",
                province_name: "广东省",
                city_name: "荔湾市",
                institution: "CGOV",
            })
            .expect("public legal cid should generate");
            assert_eq!(code.split('-').next(), Some("GD001"));
        }

        #[test]
        fn three_char_national_layout_shape() {
            let code = generate_cid_number(GenerateCidInput {
                seed: ACCOUNT_ID_1,
                p1: "0",
                province_name: "广东省",
                city_name: "荔湾市",
                institution: "NRC",
            })
            .expect("nrc cid should generate");
            let seg2 = code.split('-').nth(1).unwrap();
            assert_eq!(seg2.len(), 5);
            assert_eq!(&seg2[0..3], "NRC");
            assert_eq!(&seg2[3..4], "0");
        }

        #[test]
        fn pmul_has_no_number() {
            let r = generate_cid_number(GenerateCidInput {
                seed: ACCOUNT_ID_1,
                p1: "0",
                province_name: "广东省",
                city_name: "荔湾市",
                institution: "PMUL",
            });
            assert!(r.is_err());
        }

        #[test]
        fn cid_generator_uses_a_checked_utc_u32_year() {
            let before = u32::try_from(Utc::now().year()).unwrap();
            let cid = generate_cid_number(GenerateCidInput {
                seed: ACCOUNT_ID_1, p1: "1", province_name: "广东省",
                city_name: "荔湾市", institution: "CTZN",
            }).unwrap();
            let after = u32::try_from(Utc::now().year()).unwrap();
            let parts = genesis::cid::number::parse_cid_number_parts(&cid).unwrap();
            assert!((before..=after).contains(&parts.year));
            assert_eq!(cid.rsplit('-').next().unwrap(), format!("{:04}", parts.year));
            assert!(cid.len() <= 32);
        }

        #[test]
        fn cid_adapter_accepts_opaque_archive_seeds_and_preserves_canonical_account_seeds() {
            for seed in [ACCOUNT_ID_1, "citizen-local-0x0123456789abcdef", "citizen-local-0x0123456789abcdef|n1"] {
                let cid = generate_cid_number(GenerateCidInput {
                    seed, p1: "1", province_name: "广东省", city_name: "荔湾市", institution: "CTZN",
                }).unwrap();
                let year = genesis::cid::number::parse_cid_number_parts(&cid).unwrap().year;
                let expected = genesis::cid::generator::generate_cid_number(
                    genesis::cid::generator::GenerateCidNumberInput {
                        public_key: seed, p1: "1", province_code: "GD", province_name: "广东省",
                        city_code: "000", city_name: "荔湾市", year, institution: "CTZN",
                    },
                ).unwrap();
                assert_eq!(cid, expected);
            }
            for seed in ["", "  "] {
                assert!(generate_cid_number(GenerateCidInput {
                    seed, p1: "1", province_name: "广东省", city_name: "荔湾市", institution: "CTZN",
                }).is_err());
            }
            assert!(crate::crypto::pubkey::normalize_account_id("citizen-local-0x0123456789abcdef").is_none());
        }
    };

    (person_cid) => {
        #[test]
        fn person_cid_search_accepts_case_and_compact_forms() {
            use genesis::cid::number::checksum_char_m1;

            for kind in ["CTZN", "NATP"] {
                let check = checksum_char_m1(&format!("CN220{kind}1000000012026"), true);
                let cid = format!("CN220-{kind}{check}-100000001-2026");
                let compact = cid.replace('-', "");
                for variant in [
                    cid.clone(),
                    cid.to_ascii_lowercase(),
                    compact.clone(),
                    compact.to_ascii_lowercase(),
                ] {
                    assert_eq!(canonical_person_search_cid(&variant).as_deref(), Some(cid.as_str()));
                }
                assert!(canonical_person_search_cid(&compact[..19]).is_none());
                let wrong_check = if check == '0' { '1' } else { '0' };
                assert!(canonical_person_search_cid(
                    &format!("CN220-{kind}{wrong_check}-100000001-2026")
                ).is_none());
            }
            assert!(canonical_person_search_cid("ZS001-FRG07-249474503-2026").is_none());
        }

        #[tokio::test]
        #[ignore = "需要本机节点和真实人员 CID 测试输入"]
        async fn person_cid_search_reads_local_finalized_state() {
            let url = crate::chain_url::chain_ws_url().unwrap();
            assert_eq!(reqwest::Url::parse(&url).unwrap().host_str(), Some("127.0.0.1"));
            let fixture = std::env::var("ONSTATE_LOCAL_PERSON_CID_FIXTURES").unwrap();
            let mut anchor = None;
            let verify_real_name = std::env::var_os("ONSTATE_TEST_EXPECT_REAL_NAME").is_some();
            for (sample, kind) in fixture.split(',').zip(["CTZN", "NATP"]) {
                let compact = sample.replace('-', "");
                let canonical = canonical_person_search_cid(&compact.to_ascii_lowercase()).unwrap();
                assert_eq!(canonical, sample);
                assert_eq!(&canonical[6..10], kind);
                let snapshot = crate::chain_identity::read_citizen_identity_at(&canonical, anchor)
                    .await
                    .unwrap();
                assert_eq!(snapshot.cid_status, crate::chain_identity::FinalizedCidStatus::Active);
                assert!(snapshot.active_binding().is_some());
                if verify_real_name {
                    assert!(snapshot.supports_real_name);
                    assert_eq!(snapshot.identity_level(),
                        if kind == "CTZN" { Some("ANONYMOUS") } else { Some("REAL_NAME") });
                }
                anchor = Some(snapshot.finalized_block_hash);
            }
            assert_eq!(fixture.split(',').count(), 2);
        }
    };
}
