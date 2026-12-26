// 立法回归测试，在原模块作用域中展开。

macro_rules! legislation_proposals_tests {
    (proposals) => {
        // 验证立法提案分类的接口文本及索引编码。 / Verify the interface text and index code of the legislative proposal classification.

        use super::*;

        #[test]
        fn proposal_category_serializes_to_snake_case() {
            // 前端 ProposalCategory 联合类型为 'law' | 'personnel' | 'budget',必须逐字一致。 / The joint type of front-end ProposalCategory is 'law' | 'personnel' | 'budget', which must be verbatim consistent.
            assert_eq!(
                serde_json::to_string(&ProposalCategory::Law).unwrap(),
                "\"law\""
            );
            assert_eq!(
                serde_json::to_string(&ProposalCategory::Personnel).unwrap(),
                "\"personnel\""
            );
            assert_eq!(
                serde_json::to_string(&ProposalCategory::Budget).unwrap(),
                "\"budget\""
            );
        }

        #[test]
        fn proposal_category_index_matches_doc() {
            assert_eq!(ProposalCategory::Law.as_u8(), 0);
            assert_eq!(ProposalCategory::Personnel.as_u8(), 1);
            assert_eq!(ProposalCategory::Budget.as_u8(), 2);
        }
    };

    (proposals_category) => {
        // 验证各立法机构可发起提案候选和教育表决限制。 / Verify that each legislative body can initiate proposal candidates and educational voting restrictions.

        use super::*;

        #[test]
        fn review_house_has_no_proposal_candidates() {
            // 参议会只表决不发起:有角色但无候选。 / The Senate only votes and does not initiate: there are roles but no candidates.
            assert_eq!(legislation_role("NSN"), Some(LegislationRole::ReviewHouse));
            assert_eq!(legislation_role("PSN"), Some(LegislationRole::ReviewHouse));
            assert!(proposable_candidates("NSN").is_empty());
            assert!(proposable_candidates("PSN").is_empty());
        }

        #[test]
        fn education_committee_proposes_only_education_vote_types() {
            let national = proposable_candidates("NED");
            assert_eq!(national.len(), 1);
            assert_eq!(national[0].category, ProposalCategory::Law);
            assert_eq!(national[0].tier, 1);
            assert_eq!(national[0].vote_types, vec![1, 3]); // 常规教育 / 重要教育 / Regular Education / Important Education
            assert_eq!(proposable_candidates("CEDU")[0].vote_types, vec![1, 3]);
        }

        #[test]
        fn houses_propose_non_education_at_their_tier() {
            assert_eq!(proposable_candidates("NRP")[0].tier, 1);
            assert_eq!(proposable_candidates("PRP")[0].tier, 2);
            for code in ["CLEG", "CSLF"] {
                let candidates = proposable_candidates(code);
                assert_eq!(candidates[0].tier, 3);
                assert_eq!(candidates[0].vote_types, vec![0, 2, 4]); // 常规 / 重要 / 特别 / Regular / Important / Special
            }
        }

        #[test]
        fn non_legislative_institution_has_no_role_or_candidates() {
            // 注册局/政府机构本轮无立法角色;政府任免/预算案候选待链端 kind 上线接入(schema 已 Phase 4 锁定)。 / There is no legislative role in this round of the registry/government agency; the government appointment and dismissal/budget candidates are waiting for the online access of the chain-end kind (schema has been pinned in Phase 4).
            assert!(legislation_role("FRG").is_none());
            assert!(legislation_role("CGOV").is_none());
            assert!(proposable_candidates("CGOV").is_empty());
        }
    };

    (proposals_chain_read_proposal) => {
        // 验证提案和分离元数据解码及链上状态投影。 / Verify the proposal and separate metadata decoding and on-chain state projection.

        use super::*;
        use codec::Encode;

        fn body(cid: &[u8]) -> RepresentativeBody {
            entitybase::RoleSubject {
                cid_number: cid.to_vec(),
                role_code: b"MEMBER".to_vec(),
            }
        }

        /// Proposal 镜像从链端字段序编码的 golden 逐字节解码一致。 / The proposal mirror image is consistent with the golden byte-by-byte decoding encoded from the chain-end field sequence.
        #[test]
        fn proposal_decodes_from_field_ordered_golden() {
            let mut golden = Vec::new();
            golden.extend(2u8.encode()); // kind = 立法 / Kind = legislation
            golden.extend(10u8.encode()); // stage = 院内 / Stage = in the courtyard
            golden.extend(0u8.encode()); // status = 投票中 / Status = voting
            golden.extend(Some(*b"NRP\0").encode()); // internal_code
            golden.extend(Some(b"LN001-NRP0G-000000001-2026".to_vec()).encode()); // actor_cid_number
            golden.extend(Option::<[u8; 32]>::None.encode()); // execution_account_id
            golden.extend(vec![b"LN001-NRP0G-000000001-2026".to_vec()].encode()); // subject_cid_numbers
            golden.extend(100u32.encode()); // 开始。 / start
            golden.extend(200u32.encode()); // 结束。 / end

            let proposal = OnChainProposal::decode(&mut &golden[..]).expect("decode Proposal");
            assert_eq!(proposal.kind, 2);
            assert_eq!(proposal.stage, 10);
            assert_eq!(proposal.internal_code, Some(*b"NRP\0"));
            assert_eq!(
                proposal.actor_cid_number.as_deref(),
                Some(b"LN001-NRP0G-000000001-2026".as_slice())
            );
            assert_eq!(proposal.subject_cid_numbers.len(), 1);
            assert_eq!(proposal.start, 100);
        }

        /// 代表元数据与法律元数据按两个独立存储布局解码。 / Representing metadata and legal metadata are decoded according to two independent storage layouts.
        #[test]
        fn split_meta_mirrors_decode_independently() {
            let bodies: Vec<RepresentativeBody> = vec![
                body(b"LN001-NRP0G-000000001-2026"),
                body(b"LN001-NSN0G-000000001-2026"),
            ];
            let mut representative_golden = Vec::new();
            representative_golden.extend(1u8.encode()); // 按顺序推进各代表机构。 / Sequential
            representative_golden.extend(bodies.encode());
            representative_golden.extend(0u32.encode()); // current_body
            representative_golden.extend(1u8.encode()); // 重要案。 / Major
            representative_golden.extend(1u8.encode()); // 立法。 / Legislation
            let representative = OnChainRepresentativeMeta::decode(&mut &representative_golden[..])
                .expect("decode RepresentativeMeta");
            assert_eq!(representative.current_body, 0);
            assert_eq!(representative.rule.index(), 1);
            assert_eq!(representative.route.bodies().len(), 2);

            let executive = body(b"LN001-PRS0G-000000001-2026");
            let guard = body(b"LN001-NJD0G-000000001-2026");
            let golden = (
                Some(executive.clone()),
                vec![body(b"LN001-NLG0G-000000001-2026")],
                true,
                Some(guard.clone()),
            )
                .encode();
            let legislation = OnChainLegislationMeta::decode_all(&mut golden.as_slice()).unwrap();
            assert_eq!(legislation.executive, Some(executive));
            assert_eq!(legislation.override_signers.len(), 1);
            assert_eq!(legislation.guard, Some(guard));
            assert!(legislation.needs_guard);
            let mut broken = golden.clone();
            broken.push(0);
            assert!(OnChainLegislationMeta::decode_all(&mut broken.as_slice()).is_err());
            assert!(OnChainLegislationMeta::decode_all(&mut &golden[..golden.len() - 1]).is_err());
        }

        #[test]
        fn announcement_visibility_keeps_civic_and_legacy_routes() {
            let mut proposal = OnChainProposal {
                kind: voteengine::PROPOSAL_KIND_LEGISLATION,
                stage: voteengine::STAGE_LEG_REPRESENTATIVE,
                status: voteengine::STATUS_REJECTED,
                internal_code: None,
                actor_cid_number: Some(b"LN001-NRP0G-000000001-2026".to_vec()),
                execution_account_id: None,
                subject_cid_numbers: Vec::new(),
                start: 100,
                end: 200,
            };
            let publication = Some(ProposalPublication::Institution {
                last_vote_end: 200,
                announcement_end: Some(300),
            });
            assert_eq!(visible_announcement_end(&proposal, 259, Some(260), publication), Ok(Some(260)));
            assert_eq!(visible_announcement_end(&proposal, 260, Some(260), publication), Err(ANNOUNCEMENT_EXPIRED.into()));
            assert_eq!(visible_announcement_end(&proposal, 260, None, None), Ok(None));
            assert_eq!(
                visible_announcement_end(&proposal, 260, Some(260), Some(ProposalPublication::CitizenReferendum)),
                Ok(None),
            );
            proposal.stage = voteengine::STAGE_LEG_CONSTITUTION_GUARD;
            assert_eq!(visible_announcement_end(&proposal, 260, Some(260), None), Ok(None));
        }

        /// VoteCount 镜像解码 + 组装 LegProposalState(计票加宽、houses→HouseRef)。 / VoteCount mirror decoding + assembly LegProposalState (vote counting broadens, houses→HouseRef).
        #[test]
        fn build_state_projects_tally_and_houses() {
            let proposal = OnChainProposal {
                kind: 2,
                stage: 10,
                status: 0,
                internal_code: None,
                actor_cid_number: None,
                execution_account_id: None,
                subject_cid_numbers: Vec::new(),
                start: 100,
                end: 200,
            };
            let representative_meta = OnChainRepresentativeMeta {
                route: OnChainRepresentativeRoute::Sequential(vec![
                    body(b"LN001-NRP0G-000000001-2026"),
                    body(b"LN001-NSN0G-000000001-2026"),
                ]),
                current_body: 1,
                rule: OnChainRepresentativeRule::Major,
                procedure: OnChainVoteProcedure::Legislation,
            };
            let legislation_meta = OnChainLegislationMeta {
                executive: Some(body(b"LN001-PRS0G-000000001-2026")),
                override_signers: vec![body(b"LN001-NLG0G-000000001-2026")],
                guard: None,
                needs_guard: false,
            };
            let representative_tally = OnChainVoteCount32 { yes: 220, no: 30 };
            let referendum_tally = OnChainVoteCount64::default();

            let state = build_leg_proposal_state(
                7,
                &proposal,
                &representative_meta,
                &legislation_meta,
                &representative_tally,
                &referendum_tally,
            );
            assert_eq!(state.proposal_id, 7);
            assert_eq!(state.announcement_end, None);
            assert_eq!(state.stage, 10);
            assert_eq!(state.current_body, 1);
            assert_eq!(state.representative_bodies.len(), 2);
            assert_eq!(
                state.representative_bodies[1].cid_number,
                "LN001-NSN0G-000000001-2026"
            );
            assert_eq!(state.representative_tally.yes, 220);
            assert_eq!(state.representative_tally.no, 30);
            assert_eq!(state.referendum_tally.yes, 0);
        }
    };

    (proposals_handler_scope_tests) => {
        // 验证立法处理入口的机构和行政范围约束。 / Verify the institutional and administrative scope constraints of the legislative handling entrance.

        use super::*;

        fn cid(institution: &str, province: &str, city: &str) -> String {
            genesis::cid::generator::generate_cid_number(
                genesis::cid::generator::GenerateCidNumberInput {
                    public_key: "0x1234",
                    p1: "0",
                    province_code: province,
                    province_name: "测试省",
                    city_code: city,
                    city_name: "测试市",
                    year: 2026,
                    institution,
                },
            )
            .unwrap()
        }

        fn context(level: &str, institution: &str, province: &str, city: &str) -> AdminAuthContext {
            AdminAuthContext {
                private_application: false,
                wallet_epoch: "1".into(),
                person_cid: nodeon::testing::person_cid(),
                roles: vec![nodeon::authentication::login::AdminRole { code: "REGISTRAR".into(), province: Some("广东省".into()), city: None, town: None }],
                account_id: format!("0x{}", "11".repeat(32)),
                institution_cid_number: cid(institution, province, city),
                institution_code: institution.into(),
                admin_level: Some(level.into()),
                family_name: String::new(),
                given_name: String::new(),
                scope_province_name: Some("广东省".into()),
                scope_city_name: None,
                scope_town_name: None,
                short_name: None,
            }
        }

        fn city_context() -> AdminAuthContext {
            let mut ctx = context("CITY", "CSLF", "GD", "001");
            ctx.scope_city_name = Some(
                nodeon::cid::china::provinces()
                    .iter()
                    .find(|province| province.province_code == "GD")
                    .unwrap()
                    .cities
                    .iter()
                    .find(|city| city.city_code == "001")
                    .unwrap()
                    .city_name
                    .to_string(),
            );
            ctx
        }

        fn input(action: LawActionInput, tier: u8) -> ProposeLawInput {
            ProposeLawInput {
                law_action: action,
                proposer_role_code: "REPRESENTATIVE".into(),
                tier,
                vote_type: 2,
                title: "法律".into(),
                title_en: None,
                chapters: Vec::new(),
                effective_at: 1000,
                law_id: Some(7),
            }
        }

        fn law(tier: u8, institution: &str, province: &str, city: &str) -> chain_read::OnChainLaw {
            chain_read::OnChainLaw {
                law_id: 7,
                tier,
                region: genesis::genesis::LawRegion::from_codes(
                    tier,
                    province.as_bytes(),
                    city.as_bytes(),
                )
                .unwrap(),
                houses: vec![cid(institution, province, city).into_bytes()],
                effective_version: Some(1),
                latest_version: 1,
                pending_version: None,
                status: 1,
            }
        }

        #[test]
        fn province_scope_keeps_verified_session_scope_and_original_code() {
            let ctx = context("PROVINCE", "PRP", "GD", "002");
            let scope = law_scope(&ctx, 2).unwrap();
            assert_eq!(scope.province_code, "GD");
            assert!(scope.city_code.is_empty());
            assert!(law_scope(&ctx, 3).is_err());
        }

        #[test]
        fn fixed_province_letters_are_preserved_without_numeric_conversion() {
            for province in genesis::cid::code::PROVINCE_CODE_INFOS {
                let code = genesis::cid::code::province_code_text(&province.province_code).unwrap();
                assert_eq!(code.len(), 2);
                assert!(code.bytes().all(|byte| byte.is_ascii_uppercase()));
                let mut ctx = context("PROVINCE", "PRP", code, "001");
                ctx.scope_province_name = Some(province.province_name.into());
                let mut request = input(LawActionInput::Enact, 2);
                request.law_id = None;
                let scope = proposal_scope(&ctx, &request, None).unwrap();
                let region =
                    genesis::genesis::LawRegion::from_cid(2, ctx.institution_cid_number.as_bytes())
                        .unwrap();
                assert_eq!(region.province_code.as_slice(), code.as_bytes());
                assert_eq!(region.city_number, 0);
                assert_eq!(scope.province_code, code);
                assert!(scope.city_code.is_empty());
            }
        }

        #[test]
        fn new_law_rejects_cid_region_different_from_session() {
            let mut ctx = context("PROVINCE", "PRP", "GZ", "001");
            let request = input(LawActionInput::Enact, 2);
            assert!(proposal_scope(&ctx, &request, None).is_err());
            ctx.institution_cid_number = "invalid-cid".into();
            assert!(proposal_scope(&ctx, &request, None).is_err());
        }

        #[test]
        fn missing_session_scope_and_wrong_tier_are_rejected() {
            let mut ctx = context("PROVINCE", "PRP", "GD", "001");
            ctx.scope_province_name = None;
            assert!(law_scope(&ctx, 2).is_err());
            ctx.scope_province_name = Some("广东省".into());
            ctx.admin_level = Some("CITY".into());
            assert!(law_scope(&ctx, 3).is_err());
            assert!(law_scope(&ctx, 2).is_err());
        }

        #[test]
        fn amend_and_repeal_validate_target_id_and_original_cid_scope() {
            let ctx = context("PROVINCE", "PRP", "GD", "001");
            let target = law(2, "PRP", "GD", "002");
            for action in [LawActionInput::Amend, LawActionInput::Repeal] {
                let request = input(action, 2);
                let scope = proposal_scope(&ctx, &request, Some(&target)).unwrap();
                assert_eq!(scope.province_code, "GD");
                assert_eq!(request.law_id, Some(7));
            }
        }

        #[test]
        fn target_law_requires_same_id_tier_province_and_city() {
            let ctx = city_context();
            for action in [LawActionInput::Amend, LawActionInput::Repeal] {
                let request = input(action, 3);
                let same_city = law(3, "CLEG", "GD", "001");
                assert!(proposal_scope(&ctx, &request, Some(&same_city)).is_ok());
                let mut target = law(3, "CLEG", "GZ", "001");
                assert!(proposal_scope(&ctx, &request, Some(&target)).is_err());
                target = law(3, "CLEG", "GD", "002");
                assert!(proposal_scope(&ctx, &request, Some(&target)).is_err());
                target = law(2, "PRP", "GD", "001");
                assert!(proposal_scope(&ctx, &request, Some(&target)).is_err());
                target = law(3, "CLEG", "GD", "001");
                target.law_id = 8;
                assert!(proposal_scope(&ctx, &request, Some(&target)).is_err());
            }
        }

        #[test]
        fn amend_and_repeal_require_existing_target_and_id() {
            let ctx = context("PROVINCE", "PRP", "GD", "001");
            for action in [LawActionInput::Amend, LawActionInput::Repeal] {
                let mut request = input(action, 2);
                assert!(proposal_scope(&ctx, &request, None).is_err());
                request.law_id = None;
                assert_eq!(
                    proposal_scope(&ctx, &request, None).unwrap_err(),
                    service::LegislationError::MissingLawId.code()
                );
            }
        }

        #[test]
        fn new_law_derives_original_cid_region_and_keeps_cn() {
            let national = context("NATIONAL", "NRP", "ZS", "001");
            let mut request = input(LawActionInput::Enact, 1);
            request.law_id = None;
            let scope = proposal_scope(&national, &request, None).unwrap();
            assert_eq!(
                genesis::genesis::LawRegion::from_cid(1, national.institution_cid_number.as_bytes())
                    .unwrap(),
                genesis::genesis::LawRegion::NATIONAL
            );
            assert!(scope.province_code.is_empty() && scope.city_code.is_empty());
            assert_eq!(genesis::cid::code::COUNTRY_CODE, *b"CN");
            assert!(law_scope(&national, 0).is_ok());
            assert!(law_scope(&national, 2).is_err());
            let city = city_context();
            let mut request = input(LawActionInput::Enact, 3);
            request.law_id = None;
            let scope = proposal_scope(&city, &request, None).unwrap();
            assert_eq!(
                genesis::genesis::LawRegion::from_cid(3, city.institution_cid_number.as_bytes())
                    .unwrap()
                    .city_number,
                1
            );
            assert_eq!(scope.province_code, "GD");
            assert_eq!(scope.city_code, "001");
        }

        #[test]
        fn representative_vote_request_preserves_u128_strings_and_rejects_invalid_ids() {
            for id in [
                0u128,
                7,
                (1u128 << 53) + 1,
                u128::from(u64::MAX) + 1,
                u128::MAX,
            ] {
                let value = serde_json::json!({"proposalId":id.to_string(),"voterRoleCode":"REPRESENTATIVE","approve":true});
                let decoded: CastRepresentativeVoteInput = serde_json::from_value(value).unwrap();
                assert_eq!(decoded.proposal_id, id);
            }
            for id in ["", "-1", "1.5", "340282366920938463463374607431768211456"] {
                let value =
                    serde_json::json!({"proposalId":id,"voterRoleCode":"REPRESENTATIVE","approve":true});
                assert!(serde_json::from_value::<CastRepresentativeVoteInput>(value).is_err());
            }
            assert!(serde_json::from_value::<CastRepresentativeVoteInput>(
                serde_json::json!({"proposalId":7,"voterRoleCode":"REPRESENTATIVE","approve":true})
            )
            .is_err());
        }
    };
}
