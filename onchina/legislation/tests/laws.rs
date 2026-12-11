// 立法回归测试，在原模块作用域中展开。

macro_rules! legislation_laws_tests {
    (laws_model) => {
        // 验证法律请求字段、地区编码及章节内容转换。 / Verify the legal request field, regional code and chapter content conversion.

        use super::*;

        #[test]
        fn proposal_request_deserializes_camel_case() {
            let json = r#"{
            "lawAction":"enact","tier":1,"voteType":2,
            "proposerRoleCode":"REPRESENTATIVE",
            "title":"道路交通安全法","titleEn":"Road Traffic Safety Law",
            "chapters":[{"number":1,"title":"总则","sections":[]}],
            "effectiveAt":1000,"lawId":null
        }"#;
            let input: ProposeLawInput = serde_json::from_str(json).expect("parse");
            assert_eq!(input.law_action, LawActionInput::Enact);
            assert_eq!(input.tier, 1);
            assert_eq!(input.chapters.len(), 1);
            assert_eq!(input.chapters[0].title, "总则");
        }

        #[test]
        fn region_view_serializes_original_letters_without_numeric_province() {
            let region = primitives::genesis::LawRegion::from_codes(3, b"GD", b"001").expect("city region");
            assert_eq!(
                serde_json::to_value(LawRegionView::from(region)).expect("serialize"),
                serde_json::json!({"provinceCode":"GD", "cityNumber":1})
            );
            assert_eq!(
                serde_json::to_value(LawRegionView::from(
                    primitives::genesis::LawRegion::NATIONAL
                ))
                .expect("serialize"),
                serde_json::json!({"provinceCode":"", "cityNumber":0})
            );
        }

        #[test]
        fn chapters_convert_to_encoder_args_preserving_text() {
            let chapters = vec![LawChapter {
                number: 1,
                title: "总则".to_string(),
                title_en: Some("General".to_string()),
                sections: vec![LawSection {
                    number: 1,
                    title: "定义".to_string(),
                    title_en: None,
                    articles: vec![LawArticle {
                        number: 1,
                        title: "第一条".to_string(),
                        title_en: None,
                        body: "正文".to_string(),
                        body_en: None,
                        clauses: vec![LawClause {
                            number: 1,
                            text: "第一款".to_string(),
                            text_en: None,
                        }],
                    }],
                }],
            }];
            let args = to_chapter_args(&chapters);
            assert_eq!(args.len(), 1);
            assert_eq!(args[0].title, "总则".as_bytes());
            assert_eq!(args[0].title_en.as_deref(), Some("General".as_bytes()));
            assert_eq!(
                args[0].sections[0].articles[0].clauses[0].text,
                "第一款".as_bytes()
            );
            assert!(args[0].sections[0].title_en.is_none());
        }

        #[test]
        fn chapter_args_round_trip_back_to_display_chapters() {
            // to_chapter_args → to_law_chapters 往返:展示文本与层级结构无损还原。 / to_chapter_args → to_law_chapters round trip: display text and hierarchical structure lossless restoration.
            let original = vec![LawChapter {
                number: 1,
                title: "总则".to_string(),
                title_en: Some("General".to_string()),
                sections: vec![LawSection {
                    number: 1,
                    title: "定义".to_string(),
                    title_en: None,
                    articles: vec![LawArticle {
                        number: 1,
                        title: "第一条".to_string(),
                        title_en: None,
                        body: "正文".to_string(),
                        body_en: None,
                        clauses: vec![LawClause {
                            number: 1,
                            text: "第一款".to_string(),
                            text_en: None,
                        }],
                    }],
                }],
            }];
            let restored = to_law_chapters(&to_chapter_args(&original));
            assert_eq!(restored[0].title, "总则");
            assert_eq!(restored[0].title_en.as_deref(), Some("General"));
            assert_eq!(restored[0].sections[0].articles[0].body, "正文");
            assert_eq!(
                restored[0].sections[0].articles[0].clauses[0].text,
                "第一款"
            );
        }

        #[test]
        fn institution_code_text_trims_trailing_nul() {
            assert_eq!(institution_code_text(b"NRP\0"), "NRP");
            assert_eq!(institution_code_text(b"CLEG"), "CLEG");
            let house = house_ref(b"LN001-NSN0G-000000001-2026");
            assert_eq!(house.cid_number, "LN001-NSN0G-000000001-2026");
        }
    };

    (laws_propose) => {
        // 验证法律提案调用索引、枚举和地区字段编码。 / Verify the legal proposal call index, enumeration and regional field coding.

        use super::*;
        use legislation::{Tier, VoteType};

        /// 本编码器的 `tier`/`vote_type` 单字节序号必须与链端真实枚举 `.encode()` 逐字节一致。 / The `tier`/`vote_type` single-byte serial number of this encoder must be consistent with the real enumeration `.encode()` byte by byte in the chain.
        #[test]
        fn tier_and_vote_type_bytes_match_runtime_enums() {
            for (byte, real) in [
                (0u8, Tier::Constitution),
                (1, Tier::National),
                (2, Tier::Provincial),
                (3, Tier::Municipal),
            ] {
                assert_eq!(vec![byte], real.encode(), "Tier 序号漂移");
            }
            for (byte, real) in [
                (0u8, VoteType::Regular),
                (1, VoteType::RegularEducation),
                (2, VoteType::Major),
                (3, VoteType::MajorEducation),
                (4, VoteType::Special),
            ] {
                assert_eq!(vec![byte], real.encode(), "VoteType 序号漂移");
            }
        }

        fn cid(suffix: &str) -> Vec<u8> {
            format!("LN001-{suffix}0G-000000001-2026").into_bytes()
        }

        fn sample_chapters() -> Vec<ChapterArg> {
            vec![ChapterArg {
                number: 1,
                title: "总则".as_bytes().to_vec(),
                title_en: Some("General".as_bytes().to_vec()),
                sections: vec![SectionArg {
                    number: 1,
                    title: "定义".as_bytes().to_vec(),
                    title_en: None,
                    articles: vec![ArticleArg {
                        number: 1,
                        title: "第一条".as_bytes().to_vec(),
                        title_en: None,
                        body: "正文".as_bytes().to_vec(),
                        body_en: None,
                        clauses: vec![ClauseArg {
                            number: 1,
                            text: "第一款".as_bytes().to_vec(),
                            text_en: None,
                        }],
                    }],
                }],
            }]
        }

        #[test]
        fn regional_call_keeps_literal_province_and_existing_house_offset() {
            let houses = vec![cid("NRP")];
            for (tier, region, raw) in [
                (
                    2,
                    LawRegion::from_codes(2, b"GD", b"001").unwrap(),
                    [b'G', b'D', 0, 0],
                ),
                (
                    3,
                    LawRegion::from_codes(3, b"GD", b"001").unwrap(),
                    [b'G', b'D', 1, 0],
                ),
                (
                    3,
                    LawRegion::from_codes(3, b"GZ", b"001").unwrap(),
                    [b'G', b'Z', 1, 0],
                ),
            ] {
                let call = encode_propose_enact_law(
                    tier,
                    region,
                    &houses,
                    &cid("NRP"),
                    b"REPRESENTATIVE",
                    &cid("PRS"),
                    None,
                    2,
                    b"law",
                    None,
                    &[],
                    0,
                );
                assert_eq!(&call.call_data[3..7], &raw);
                assert_eq!(
                    Vec::<Vec<u8>>::decode(&mut &call.call_data[7..]).unwrap(),
                    houses
                );
            }
        }

        /// 完整 `propose_enact_law` 编码:用链端真实 `Tier`/`VoteType` + codec 逐参数拼 golden,逐字节比对。 / Complete `propose_enact_law` coding: use the real `Tier`/`VoteType` + codec to spell golden by parameter, and compare by byte.
        #[test]
        fn enact_law_call_matches_codec_golden_and_prefix() {
            let houses = vec![cid("NRP"), cid("NSN")];
            let actor_cid_number = cid("NRP");
            let proposer_role_code = b"REPRESENTATIVE";
            let executive_cid_number = cid("PRS");
            let legislature_cid_number = cid("NLG");
            let chapters = sample_chapters();
            let title = "道路交通安全法".as_bytes();
            let title_en = "Road Traffic Safety Law".as_bytes();

            let chain = encode_propose_enact_law(
                1,                   // tier=National
                LawRegion::NATIONAL, // 全国仍为四零字节 / The national region remains four zero bytes.
                &houses,
                &actor_cid_number,
                proposer_role_code,
                &executive_cid_number,
                Some(&legislature_cid_number),
                2, // vote_type=Major
                title,
                Some(title_en),
                &chapters,
                1000,
            );

            // 前缀 [25,0] + QR 动作码 0x1900 = (25<<8)|0。 / Prefix [25,0] + QR action code 0x1900 = (25<<8)|0.
            assert_eq!(&chain.call_data[..2], &[25, 0]);
            assert_eq!(chain.action, 0x1900);

            let mut golden = Vec::new();
            golden.extend(Tier::National.encode());
            golden.extend(0u32.encode());
            golden.extend(houses.encode());
            golden.extend(actor_cid_number.encode());
            golden.extend(proposer_role_code.to_vec().encode());
            golden.extend(executive_cid_number.encode());
            golden.extend(Some(legislature_cid_number).encode());
            golden.extend(VoteType::Major.encode());
            golden.extend(title.to_vec().encode());
            golden.extend(Some(title_en.to_vec()).encode());
            golden.extend(chapters.encode());
            golden.extend(1000u64.encode());

            assert_eq!(
                &chain.call_data[2..],
                &golden[..],
                "enact call SCALE 与链端类型漂移"
            );
        }

        /// 修法/废法前缀、`law_id`(u64 小端)与废法尾部(无 chapters,末字节=vote_type)。 / Law revision/law abolition prefix, `law_id` (u64 small end) and the end of the law abolition (no chapters, the last byte = vote_type).
        #[test]
        fn amend_and_repeal_prefix_law_id_and_repeal_tail() {
            let actor_cid_number = cid("PRP");
            let proposer_role_code = b"REPRESENTATIVE";
            let executive_cid_number = cid("PGV");
            let legislature_cid_number = cid("PLG");

            let amend = encode_propose_amend_law(
                7,
                &actor_cid_number,
                proposer_role_code,
                &executive_cid_number,
                Some(&legislature_cid_number),
                0,
                b"x",
                None,
                &sample_chapters(),
                50,
            );
            assert_eq!(&amend.call_data[..2], &[25, 1]);
            assert_eq!(amend.action, 0x1901);
            assert_eq!(&amend.call_data[2..10], &7u64.to_le_bytes());

            let repeal = encode_propose_repeal_law(
                7,
                &actor_cid_number,
                proposer_role_code,
                &executive_cid_number,
                None,
                4,
            );
            assert_eq!(&repeal.call_data[..2], &[25, 2]);
            assert_eq!(&repeal.call_data[2..10], &7u64.to_le_bytes());
            // 废法尾 = actor CID + 发起岗位码 + executive CID + legislature(None) + vote_type。 / The end of the abolition = actor CID + initiating position code + executive CID + legislature(None) + vote_type.
            let mut golden_tail = Vec::new();
            golden_tail.extend(actor_cid_number.encode());
            golden_tail.extend(proposer_role_code.to_vec().encode());
            golden_tail.extend(executive_cid_number.encode());
            golden_tail.extend(Option::<Vec<u8>>::None.encode());
            golden_tail.push(4u8);
            assert_eq!(&repeal.call_data[10..], &golden_tail[..]);
        }
    };

    (laws_read) => {
        // 验证法律及版本读取保持省市范围和准确院CID。 / Verify the law and version reading to maintain the scope of provinces and cities and the accurate CID of the court.

        use super::super::chain_propose::{ArticleArg, ClauseArg, SectionArg};
        use super::*;
        use codec::Encode;
        use legislation::{LawStatus, Tier, VoteType};

        fn sample_chapters() -> Vec<ChapterArg> {
            vec![ChapterArg {
                number: 1,
                title: "总则".as_bytes().to_vec(),
                title_en: Some("General".as_bytes().to_vec()),
                sections: vec![SectionArg {
                    number: 1,
                    title: "定义".as_bytes().to_vec(),
                    title_en: None,
                    articles: vec![ArticleArg {
                        number: 1,
                        title: "第一条".as_bytes().to_vec(),
                        title_en: None,
                        body: "正文".as_bytes().to_vec(),
                        body_en: None,
                        clauses: vec![ClauseArg {
                            number: 1,
                            text: "第一款".as_bytes().to_vec(),
                            text_en: None,
                        }],
                    }],
                }],
            }]
        }

        /// 范围夹具复用既有 CID 生成规则，只用于法律地域读取回归。 / Scope fixtures reuses existing CID generation rules and is only used for legal geographical reading regression testing.
        fn scoped_law(tier: u8, province: &str, city: &str) -> OnChainLaw {
            let cid = primitives::cid::generator::generate_cid_number(
                primitives::cid::generator::GenerateCidNumberInput {
                    public_key: "0x1234",
                    p1: "0",
                    province_code: province,
                    province_name: "测试省",
                    city_code: city,
                    city_name: "测试市",
                    year: 2026,
                    institution: if tier == 2 { "PRP" } else { "CLEG" },
                },
            )
            .unwrap();
            OnChainLaw {
                law_id: 1,
                tier,
                region: LawRegion::from_codes(tier, province.as_bytes(), city.as_bytes()).unwrap(),
                houses: vec![cid.into_bytes()],
                effective_version: Some(1),
                latest_version: 1,
                pending_version: None,
                status: 1,
            }
        }

        #[test]
        fn province_and_local_city_numbers_remain_distinct_and_unmodified() {
            let scope = LawScope {
                tier: 3,
                province_code: "GD".into(),
                city_code: "001".into(),
            };
            assert!(law_matches_scope(&scoped_law(3, "GD", "001"), &scope));
            assert!(!law_matches_scope(&scoped_law(3, "GZ", "001"), &scope));
            assert!(!law_matches_scope(&scoped_law(3, "GD", "002"), &scope));
            assert_eq!(scope.province_code, "GD");
            assert_eq!(scope.city_code, "001");
            let mut malformed = scoped_law(3, "GD", "001");
            malformed.houses = vec![b"invalid-cid".to_vec()];
            assert!(!law_matches_scope(&malformed, &scope));
            let province = LawScope {
                tier: 2,
                province_code: "GD".into(),
                city_code: String::new(),
            };
            let mut law = scoped_law(2, "GD", "002");
            assert!(law_matches_scope(&law, &province));
            law.houses.clear();
            assert!(!law_matches_scope(&law, &province));
        }

        #[test]
        fn all_saved_house_cids_must_match_the_requested_region() {
            let scope = LawScope {
                tier: 3,
                province_code: "GD".into(),
                city_code: "001".into(),
            };
            let mut law = scoped_law(3, "GD", "001");
            law.houses.extend(scoped_law(3, "GZ", "001").houses);
            assert!(!law_matches_scope(&law, &scope));
        }

        #[test]
        fn constitution_scope_keeps_national_legislature_ownership() {
            let nlg = primitives::cid::country::country_lf::COUNTRY_LF[0]
                .cid_number
                .as_bytes()
                .to_vec();
            let law = OnChainLaw {
                law_id: 0,
                tier: 0,
                region: LawRegion::NATIONAL,
                houses: vec![nlg.clone()],
                effective_version: Some(1),
                latest_version: 1,
                pending_version: None,
                status: 1,
            };
            let scope = LawScope {
                tier: 0,
                province_code: String::new(),
                city_code: String::new(),
            };
            assert!(law_matches_scope(&law, &scope));
            assert_eq!(law.houses, vec![nlg]);
            assert_eq!(primitives::cid::code::COUNTRY_CODE, *b"CN");
        }

        #[test]
        fn stored_region_must_agree_with_original_house_cids() {
            let scope = LawScope {
                tier: 3,
                province_code: "GD".into(),
                city_code: "001".into(),
            };
            let mut law = scoped_law(3, "GD", "001");
            law.region = LawRegion::from_codes(3, b"GZ", b"001").unwrap();
            assert!(!law_matches_scope(&law, &scope));
        }

        /// 用链端现有 `Tier`/`LawStatus` 编码 golden，镜像解码字段保持一致。 / Encode golden with the existing `Tier`/`LawStatus` at the chain end, and keep the mirror decoding field consistent.
        #[test]
        fn law_decodes_from_runtime_encoded_bytes() {
            let houses = vec![
                b"LN001-NRP0G-000000001-2026".to_vec(),
                b"LN001-NSN0G-000000001-2026".to_vec(),
            ];
            let mut golden = Vec::new();
            golden.extend(7u64.encode());
            golden.extend(Tier::National.encode());
            golden.extend(0u32.encode()); // 合法全国地域固定四零字节 / A valid national region is encoded as four zero bytes.
            golden.extend(houses.encode());
            golden.extend(Some(3u32).encode());
            golden.extend(3u32.encode());
            golden.extend(Option::<u32>::None.encode());
            golden.extend(LawStatus::Effective.encode());

            let law = decode_law(&golden).expect("decode Law");
            assert_eq!(law.law_id, 7);
            assert_eq!(law.tier, 1); // 国家级。 / National
            assert_eq!(law.region, LawRegion::NATIONAL);
            assert_eq!(law.houses.len(), 2);
            assert_eq!(law.houses[0], b"LN001-NRP0G-000000001-2026");
            assert_eq!(law.effective_version, Some(3));
            assert_eq!(law.latest_version, 3);
            assert_eq!(law.pending_version, None);
            assert_eq!(law.status, 1); // 已生效。 / Effective
            let mut trailing = golden.clone();
            trailing.push(0);
            assert!(decode_law(&trailing).is_err());
            let mut invalid = golden.clone();
            invalid[8] = 2; // 省级不能使用全国零地域。 / The provincial level cannot use the national zero area.
            assert!(decode_law(&invalid).is_err());
            for (province, city) in [(b"GD", b"001"), (b"GZ", b"001")] {
                let region = LawRegion::from_codes(3, province, city).unwrap();
                let mut regional = golden.clone();
                regional[8] = 3;
                regional[9..13].copy_from_slice(&region.encode());
                let law = decode_law(&regional).expect("regional law");
                assert_eq!(law.region, region);
                assert_eq!(law.latest_version, 3);
            }
        }

        /// LawVersion 镜像解码 + 组装 LawView(章节字节→String、houses→CID、hash→0x hex)。 / LawVersion mirror decoding + assembly LawView (chapter byte→String, houses→CID, hash→0x hex).
        #[test]
        fn law_version_decodes_and_builds_view() {
            let chapters = sample_chapters();
            let mut golden = Vec::new();
            golden.extend(7u64.encode());
            golden.extend(2u32.encode());
            golden.extend("道路交通安全法".as_bytes().to_vec().encode());
            golden.extend(Some("Road".as_bytes().to_vec()).encode());
            golden.extend(chapters.encode());
            golden.extend([9u8; 32].encode());
            golden.extend(VoteType::Major.encode());
            golden.extend(11u128.encode());
            golden.extend(500u64.encode());
            golden.extend(1000u64.encode());

            let version = decode_law_version(&golden).expect("decode LawVersion");
            assert_eq!(version.version, 2);
            assert_eq!(version.vote_type, 2); // 重要案。 / Major
            assert_eq!(version.chapters.len(), 1);
            assert_eq!(version.title, "道路交通安全法".as_bytes());

            let label = decode_law_version_label(&{
                let mut bytes = Vec::new();
                "创世版".as_bytes().to_vec().encode_to(&mut bytes);
                Some("Genesis Edition".as_bytes().to_vec()).encode_to(&mut bytes);
                bytes
            })
            .expect("decode LawVersionLabel");
            assert_eq!(label.title, "创世版".as_bytes());

            let law = OnChainLaw {
                law_id: 7,
                tier: 1,
                region: LawRegion::NATIONAL,
                houses: vec![
                    b"LN001-NRP0G-000000001-2026".to_vec(),
                    b"LN001-NSN0G-000000001-2026".to_vec(),
                ],
                effective_version: Some(2),
                latest_version: 2,
                pending_version: None,
                status: 1,
            };
            let view = build_law_view(&law, &version, Some(&label), &[1]);
            assert_eq!(view.effective_version, Some(2));
            assert_eq!(view.latest_version, 2);
            assert_eq!(view.pending_version, None);
            assert_eq!(view.version_title.as_deref(), Some("创世版"));
            assert_eq!(view.version_title_en.as_deref(), Some("Genesis Edition"));
            assert_eq!(view.title, "道路交通安全法");
            assert_eq!(view.houses.len(), 2);
            assert_eq!(view.houses[0].cid_number, "LN001-NRP0G-000000001-2026");
            assert!(view.immutable_article_numbers.is_empty());
            assert!(view.content_hash.starts_with("0x"));
            assert_eq!(view.chapters[0].title, "总则");
            assert_eq!(
                view.chapters[0].sections[0].articles[0].clauses[0].text,
                "第一款"
            );

            let constitution_law = OnChainLaw { tier: 0, ..law };
            let constitution_view = build_law_view(&constitution_law, &version, None, &[1, 2]);
            assert_eq!(constitution_view.immutable_article_numbers, vec![1, 2]);
            assert!(constitution_view.version_title.is_none());
        }
    };

    (laws_routing) => {
        // 验证国家、省、市及教育法律案的机构路由。 / Verify the institutional routing of national, provincial, municipal and educational laws.

        use super::*;

        #[test]
        fn national_routing_two_houses_with_legislature() {
            let non_edu = routing_for(1, false).expect("national non-edu");
            assert_eq!(non_edu.houses, vec![*b"NRP\0", *b"NSN\0"]);
            assert_eq!(non_edu.executive, *b"PRS\0");
            assert_eq!(non_edu.legislature, Some(*b"NLG\0"));

            // 国家教育案:发起院换教委会,终审仍参议会。 / National education case: the initiator changed the school to the education committee, and the final trial was still to the council.
            let edu = routing_for(1, true).expect("national edu");
            assert_eq!(edu.houses, vec![*b"NED\0", *b"NSN\0"]);
        }

        #[test]
        fn constitution_routes_like_national_non_education() {
            let constitution = routing_for(0, false).expect("constitution amend");
            assert_eq!(constitution.houses, vec![*b"NRP\0", *b"NSN\0"]);
            assert_eq!(constitution.legislature, Some(*b"NLG\0"));
        }

        #[test]
        fn provincial_two_houses_municipal_single_house() {
            let province = routing_for(2, false).expect("provincial");
            assert_eq!(province.houses, vec![*b"PRP\0", *b"PSN\0"]);
            assert_eq!(province.executive, *b"PGV\0");

            // 市级单院,无会签。 / Municipal single court, no signature.
            for is_edu in [false, true] {
                let city = routing_for(3, is_edu).expect("municipal");
                assert_eq!(city.houses, vec![*b"CLEG"]);
                assert_eq!(city.executive, *b"CGOV");
                assert_eq!(city.legislature, None);
            }
        }

        #[test]
        fn provincial_education_and_illegal_combos_have_no_routing() {
            // 省无教委会 → 省教育案不存在。 / There is no provincial education committee → The provincial education plan does not exist.
            assert!(routing_for(2, true).is_none());
            // 宪法教育案非法。 / The constitutional education case is illegal.
            assert!(routing_for(0, true).is_none());
            // 未知层级。 / Unknown level.
            assert!(routing_for(9, false).is_none());
        }

        #[test]
        fn vote_type_education_flags_match_chain() {
            assert!(!vote_type_is_education(0)); // 常规 / Common practice
            assert!(vote_type_is_education(1)); // 常规教育 / Regular education
            assert!(!vote_type_is_education(2)); // 重要 / Important
            assert!(vote_type_is_education(3)); // 重要教育 / Important education
            assert!(!vote_type_is_education(4)); // 特别 / Special
        }
    };

    (laws_service) => {
        // 验证法律提案组织保留原执行机构及两院信息。 / Verify that the legal proposal organization retains the information of the original executive body and the two houses.

        use super::*;
        use crate::law::model::{LawChapter, LawSection};
        use codec::Decode;

        fn fixture_cid(code: &[u8; 4]) -> String {
            primitives::cid::generator::generate_cid_number(
                primitives::cid::generator::GenerateCidNumberInput {
                    public_key: "0x1234",
                    p1: "0",
                    province_code: "GD",
                    province_name: "广东省",
                    city_code: "001",
                    city_name: "测试市",
                    year: 2026,
                    institution: super::super::model::institution_code_text(code).as_str(),
                },
            )
            .expect("valid fixture CID")
        }

        fn fixture_resolver(code: &[u8; 4]) -> Option<String> {
            Some(fixture_cid(code))
        }

        fn enact_input(tier: u8, vote_type: u8) -> ProposeLawInput {
            ProposeLawInput {
                law_action: LawActionInput::Enact,
                proposer_role_code: "REPRESENTATIVE".to_string(),
                tier,
                vote_type,
                title: "道路交通安全法".to_string(),
                title_en: Some("Road Traffic Safety Law".to_string()),
                chapters: vec![LawChapter {
                    number: 1,
                    title: "总则".to_string(),
                    title_en: None,
                    sections: vec![LawSection {
                        number: 1,
                        title: "定义".to_string(),
                        title_en: None,
                        articles: vec![],
                    }],
                }],
                effective_at: 1000,
                law_id: None,
            }
        }

        #[test]
        fn enact_national_builds_call_with_original_actor_and_houses() {
            let input = enact_input(1, 2);
            let actor = fixture_cid(b"NRP\0");
            let call = build_propose_law_call(&input, *b"NRP\0", &actor, fixture_resolver).unwrap();
            assert_eq!(&call.call_data[..2], &[25, 0]);
            assert_eq!(call.action, 0x1900);
            let mut bytes = &call.call_data[2..];
            assert_eq!(u8::decode(&mut bytes).unwrap(), 1);
            assert_eq!(
                primitives::genesis::LawRegion::decode(&mut bytes).unwrap(),
                primitives::genesis::LawRegion::NATIONAL
            );
            let houses = Vec::<Vec<u8>>::decode(&mut bytes).unwrap();
            assert_eq!(
                houses,
                vec![
                    actor.as_bytes().to_vec(),
                    fixture_cid(b"NSN\0").into_bytes()
                ]
            );
            assert_eq!(Vec::<u8>::decode(&mut bytes).unwrap(), actor.as_bytes());
        }

        #[test]
        fn bound_actor_is_reused_without_institution_code_lookup() {
            let input = enact_input(1, 2);
            let actor = fixture_cid(b"NRP\0");
            let resolver = |code: &[u8; 4]| {
                assert_ne!(code, b"NRP\0", "发起机构不得按机构码重新查询");
                fixture_resolver(code)
            };
            assert!(build_propose_law_call(&input, *b"NRP\0", &actor, resolver).is_ok());
        }

        #[test]
        fn municipal_education_keeps_actor_separate_from_voting_house() {
            let input = enact_input(3, 1);
            let actor = fixture_cid(b"CEDU");
            let call = build_propose_law_call(&input, *b"CEDU", &actor, fixture_resolver).unwrap();
            let mut bytes = &call.call_data[2..];
            let _ = u8::decode(&mut bytes).unwrap();
            assert_eq!(
                primitives::genesis::LawRegion::decode(&mut bytes).unwrap(),
                primitives::genesis::LawRegion::from_codes(3, b"GD", b"001").unwrap()
            );
            assert_eq!(
                Vec::<Vec<u8>>::decode(&mut bytes).unwrap(),
                vec![fixture_cid(b"CLEG").into_bytes()]
            );
            assert_eq!(Vec::<u8>::decode(&mut bytes).unwrap(), actor.as_bytes());
        }

        #[test]
        fn malformed_or_wrong_actor_institution_is_rejected() {
            let input = enact_input(1, 2);
            for actor in ["invalid-cid".to_string(), fixture_cid(b"NSN\0")] {
                assert!(matches!(
                    build_propose_law_call(&input, *b"NRP\0", &actor, fixture_resolver),
                    Err(LegislationError::InstitutionCidUnresolved)
                ));
            }
        }

        #[test]
        fn wrong_resolved_route_institution_is_rejected() {
            let input = enact_input(1, 2);
            let actor = fixture_cid(b"NRP\0");
            assert!(matches!(
                build_propose_law_call(&input, *b"NRP\0", &actor, |_| Some(actor.clone())),
                Err(LegislationError::InstitutionCidUnresolved)
            ));
        }

        #[test]
        fn amend_and_repeal_keep_law_id_and_actor_encoding() {
            let actor = fixture_cid(b"NRP\0");
            for (action, call_index) in [(LawActionInput::Amend, 1), (LawActionInput::Repeal, 2)] {
                let mut input = enact_input(1, 2);
                input.law_action = action;
                input.law_id = Some(42);
                let call = build_propose_law_call(&input, *b"NRP\0", &actor, fixture_resolver).unwrap();
                assert_eq!(&call.call_data[..2], &[25, call_index]);
                let mut bytes = &call.call_data[2..];
                assert_eq!(u64::decode(&mut bytes).unwrap(), 42);
                assert_eq!(Vec::<u8>::decode(&mut bytes).unwrap(), actor.as_bytes());
            }
        }

        #[test]
        fn amend_without_law_id_is_rejected() {
            let mut input = enact_input(1, 2);
            input.law_action = LawActionInput::Amend;
            assert!(matches!(
                build_propose_law_call(&input, *b"NRP\0", &fixture_cid(b"NRP\0"), fixture_resolver),
                Err(LegislationError::MissingLawId)
            ));
        }

        #[test]
        fn unresolved_institution_cid_fails_closed() {
            let input = enact_input(1, 2);
            assert!(matches!(
                build_propose_law_call(&input, *b"NRP\0", &fixture_cid(b"NRP\0"), |_| None),
                Err(LegislationError::InstitutionCidUnresolved)
            ));
        }

        #[test]
        fn provincial_education_has_no_routing() {
            let input = enact_input(2, 1);
            assert!(matches!(
                build_propose_law_call(&input, *b"PRP\0", &fixture_cid(b"PRP\0"), fixture_resolver),
                Err(LegislationError::UnknownRouting)
            ));
        }

        #[test]
        fn enact_province_keeps_letters_in_four_byte_slot() {
            let input = enact_input(2, 2);
            let actor = fixture_cid(b"PRP\0");
            let call = build_propose_law_call(&input, *b"PRP\0", &actor, fixture_resolver).unwrap();
            assert_eq!(&call.call_data[3..7], &[b'G', b'D', 0, 0]);
        }

        #[test]
        fn representative_vote_call_targets_legislation_vote_pallet() {
            let call = build_representative_vote_call(42, "REPRESENTATIVE", true);
            assert_eq!(&call.call_data[..2], &[26, 1]);
        }
    };

    (voting) => {
        // 以黄金向量验证代表表决及其他投票调用布局。 / Use the golden vector to verify the voting and other voting call layout.

        use super::*;
        use codec::Encode;

        /// 代表机构表决编码 = `[26,1]` + `(u128 小端, bool)`；动作码 0x1A01。 / Representative voting code = `[26,1]` + `(u128 small end, bool)`; action code 0x1A01.
        #[test]
        fn cast_representative_vote_matches_codec_golden() {
            let chain = encode_cast_representative_vote(42, "REPRESENTATIVE", true);
            assert_eq!(&chain.call_data[..2], &[26, 1]);
            assert_eq!(chain.action, 0x1A01);

            let mut golden = Vec::new();
            golden.extend(42u128.encode());
            golden.extend(b"REPRESENTATIVE".to_vec().encode());
            golden.extend(true.encode());
            assert_eq!(
                &chain.call_data[2..],
                &golden[..],
                "cast_representative_vote SCALE 漂移"
            );
        }

        /// 五个表决/签署 call 共用 `(u128, bool)` 形态;approve=false → 末字节 0x00,前缀按各自 call index。 / Five voting/signing call share the form `(u128, bool)`; approve=false → last byte 0x00, prefix according to their respective call index.
        #[test]
        fn all_vote_calls_share_shape_and_call_index() {
            let cases = [
                (
                    encode_cast_referendum_vote(2, false),
                    CAST_REFERENDUM_VOTE_CALL_INDEX,
                ),
                (encode_executive_sign(3, false), EXECUTIVE_SIGN_CALL_INDEX),
                (encode_override_sign(4, false), OVERRIDE_SIGN_CALL_INDEX),
                (encode_guard_vote(5, false), GUARD_VOTE_CALL_INDEX),
            ];
            for (chain, call_index) in cases {
                assert_eq!(chain.call_data[0], LEGISLATION_VOTE_PALLET_INDEX);
                assert_eq!(chain.call_data[1], call_index);
                assert_eq!(chain.call_data.len(), 2 + 16 + 1); // 前缀 + u128 + bool / Prefix + u128 + bool
                assert_eq!(*chain.call_data.last().unwrap(), 0x00); // approve=false
            }
            let representative = encode_cast_representative_vote(1, "REPRESENTATIVE", false);
            assert_eq!(representative.call_data[0], LEGISLATION_VOTE_PALLET_INDEX);
            assert_eq!(
                representative.call_data[1],
                CAST_REPRESENTATIVE_VOTE_CALL_INDEX
            );
            assert_eq!(*representative.call_data.last().unwrap(), 0x00);
        }
    };
}
