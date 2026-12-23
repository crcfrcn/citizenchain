// Moved orgs regression tests, mounted beside their original implementation scopes.

macro_rules! orgs_tests {
    (institutions_accounts_handler_detail_tests) => {
        // 验证账户读取归属、岗位辖区、账户状态、真实余额及缺失展示数据。 / Verify account-read ownership, role jurisdiction, account status, real balances and missing display data.

        #[test]
        fn registration_requires_distinct_system_administrators() {
            let person = |number: u32| {
                let code = genesis::cid::number::checksum_char_m1(&format!("CN220CTZN{number}2026"), true);
                format!("CN220-CTZN{code}-{number}-2026")
            };
            let a = person(100000001);
            let b = person(100000002);
            let build = |system| crate::institutions::initial_institution_roles(
                system, vec![a.clone(), b.clone(), person(100000003)], vec![]);
            assert!(build(vec![]).is_err());
            assert!(build(vec![a.clone()]).is_err());
            assert!(build(vec![a.clone(), a.to_lowercase().replace('-', "")]).is_err());
            assert!(build(vec![a.clone(), String::new()]).is_err());
            assert!(build(vec![a.clone(), b.clone()]).is_ok());
        }

        fn account_reader() -> super::AdminAuthContext {
            super::AdminAuthContext {
                private_application: false,
                wallet_epoch: "1".into(),
                person_cid: crate::testing::person_cid(),
                roles: vec![crate::authentication::login::AdminRole { code: "FEDERAL_REGISTRY_COMMISSIONER".into(), province: None, city: None, town: None }],
                account_id: format!("0x{}", "11".repeat(32)),
                institution_cid_number: genesis::cid::country::country_zf::FEDERAL_REGISTRY_CID.into(),
                institution_code: "FRG".into(),
                admin_level: Some("NATIONAL".into()),
                family_name: "测试".into(),
                given_name: "人员".into(),
                scope_province_name: Some("贵州省".into()),
                scope_city_name: None,
                scope_town_name: None,
                short_name: None,
            }
        }

        fn account_institution(cid: &str, province: &str, city: &str) -> crate::institutions::Institution {
            serde_json::from_value(serde_json::json!({
                "status":"ACTIVE", "subjectProperty":"G", "cidNumber":cid,
                "category":"GOV_INSTITUTION", "p1":"0",
                "provinceName":province, "cityName":city, "provinceCode":"ZS",
                "cityCode":"001", "institutionCode":"FRG", "createdAt":"2026-01-01T00:00:00Z"
            })).expect("synthetic institution must decode")
        }

        #[test]
        fn federal_commissioners_can_read_public_accounts_across_provinces() {
            let ctx = account_reader();
            let own = account_institution(&ctx.institution_cid_number, "中枢特区", "中枢市");
            let outside = account_institution("fixture-outside", "安徽省", "合肥市");
            assert!(super::can_read_accounts(&ctx, &own));
            assert!(super::can_read_accounts(&ctx, &outside));
            assert!(super::get_visible_scope(&ctx).nationwide);
        }

        #[test]
        fn municipal_commissioners_keep_geographic_limits_for_account_reads() {
            let mut ctx = account_reader();
            ctx.institution_cid_number = "NX013-CREGN-937676656-2026".into();
            ctx.institution_code = "CREG".into();
            ctx.roles[0].code = "CITY_REGISTRY_COMMISSIONER".into();
            ctx.scope_province_name = Some("宁夏回族自治区".into());
            ctx.scope_city_name = Some("本市".into());
            let local = account_institution("fixture-local-institution", "宁夏回族自治区", "本市");
            let outside = account_institution("fixture-outside", "安徽省", "合肥市");
            assert!(super::can_read_accounts(&ctx, &local));
            assert!(!super::can_read_accounts(&ctx, &outside));
        }

        #[test]
        fn changing_selected_institution_does_not_merge_the_same_persons_appointments() {
            let previous = account_reader();
            let old_institution = account_institution(&previous.institution_cid_number, "中枢特区", "中枢市");
            let mut current = previous.clone();
            current.institution_cid_number = "NX013-CREGN-937676656-2026".into();
            current.institution_code = "CREG".into();
            current.roles[0].code = "CITY_REGISTRY_COMMISSIONER".into();
            current.admin_level = Some("CITY".into());
            current.scope_province_name = Some("安徽省".into());
            current.scope_city_name = Some("合肥市".into());
            let mut own = account_institution(&current.institution_cid_number, "安徽省", "合肥市");
            own.institution_code = "CREG".into();
            let mut other_city = account_institution("fixture-other-city-registry", "安徽省", "芜湖市");
            other_city.institution_code = "CREG".into();
            assert_eq!(previous.person_cid, current.person_cid);
            assert!(super::can_read_accounts(&previous, &old_institution));
            assert!(super::can_read_accounts(&current, &own));
            assert!(!super::can_read_accounts(&current, &old_institution));
            assert!(!super::can_read_accounts(&current, &other_city));
        }

        #[test]
        fn empty_or_partial_institution_cids_do_not_grant_own_account_reads() {
            let mut ctx = account_reader();
            let own = account_institution(&ctx.institution_cid_number, "中枢特区", "中枢市");
            ctx.institution_cid_number = "fixture-federal".into();
            assert!(!super::can_read_accounts(&ctx, &own));
            ctx.institution_cid_number.clear();
            assert!(!super::can_read_accounts(&ctx, &own));
            assert!(!super::can_read_accounts(&ctx, &account_institution("", "中枢特区", "中枢市")));
        }

        #[test]
        fn actual_chain_account_dto_exposes_status_without_changing_account_name() {
            let account = crate::chain_runtime::OnChainInstitutionAccount {
                cid_number: b"GZ018-SFGYR-201206100-2026".to_vec(),
                account_name: "业务专户A".as_bytes().to_vec(),
                account_id: [0x11; 32],
            };
            let value = serde_json::to_value(super::chain_account_row(&account))
                .expect("account DTO must serialize");
            assert_eq!(value["chainStatus"], "ACTIVE_ON_CHAIN");
            assert_eq!(value["accountName"], "业务专户A");
            assert_eq!(value["accountId"], format!("0x{}", "11".repeat(32)));
            assert_eq!(value["canClose"], true);
            assert!(value["createdAt"].is_null());
            // 对照前端 DTO 的全部真实协议账户分类，独立基金账户不得被漏成普通账户。 / Compared with the classification of all real agreement accounts of the front-end DTO, independent fund accounts shall not be leaked into ordinary accounts.
            let source = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../frontend/on/orgs.tsx"));
            assert!(source.contains("'federal_citizen_security_fund'"));
        }


        #[test]
        fn account_balances_match_real_addresses_preserve_zero_and_large_values() {
            use std::collections::BTreeMap;
            let accounts = [0x11, 0x22, 0x33].map(|byte| {
                super::chain_account_row(&crate::chain_runtime::OnChainInstitutionAccount {
                    cid_number: b"GZ018-SFGYR-201206100-2026".to_vec(),
                    account_name: format!("账户{byte}").into_bytes(),
                    account_id: [byte; 32],
                })
            });
            let mut rows = accounts;
            let huge = u128::MAX.to_string();
            let balances = BTreeMap::from([
                (format!("0x{}", "22".repeat(32)), Some(huge.clone())),
                (format!("0x{}", "11".repeat(32)), Some("0".to_string())),
                (format!("0x{}", "44".repeat(32)), Some("12345".to_string())),
            ]);
            super::attach_account_balances(&mut rows, &balances);
            assert_eq!(rows[0].balance_fen.as_deref(), Some("0"));
            assert_eq!(rows[1].balance_fen.as_deref(), Some(huge.as_str()));
            assert_eq!(rows[2].balance_fen, None);
            let value = serde_json::to_value(&rows).unwrap();
            assert_eq!(value[0]["balanceFen"], "0");
            assert_eq!(value[1]["balanceFen"], huge);
            assert!(value[2]["balanceFen"].is_null());
            assert_eq!(value[0]["chainStatus"], "ACTIVE_ON_CHAIN");
            assert_eq!(value[0]["accountId"], format!("0x{}", "11".repeat(32)));
        }

        #[test]
        fn missing_display_balances_do_not_fabricate_zero_or_change_account_status() {
            let mut rows = vec![super::chain_account_row(
                &crate::chain_runtime::OnChainInstitutionAccount {
                    cid_number: b"GZ018-SFGYR-201206100-2026".to_vec(),
                    account_name: b"main".to_vec(),
                    account_id: [0x11; 32],
                },
            )];
            super::attach_account_balances(&mut rows, &std::collections::BTreeMap::new());
            assert!(rows[0].balance_fen.is_none());
            assert_eq!(rows[0].chain_status, "ACTIVE_ON_CHAIN");
        }

        #[test]
        fn account_lists_put_main_and_pay_first_independent_of_storage_order() {
            let mut accounts = ["业务B", "公民付账户", "业务A", "主账户"]
                .into_iter()
                .enumerate()
                .map(|(index, name)| crate::chain_runtime::OnChainInstitutionAccount {
                    cid_number: b"GZ018-SFGYR-201206100-2026".to_vec(),
                    account_name: name.as_bytes().to_vec(),
                    account_id: [index as u8; 32],
                })
                .collect::<Vec<_>>();
            let expected = ["主账户", "公民付账户", "业务A", "业务B"];
            let mut rows = super::sorted_account_rows(&accounts);
            assert_eq!(
                rows.iter().map(|row| row.account_name.as_str()).collect::<Vec<_>>(),
                expected,
            );
            // 排序只改变展示，账户地址、余额、关闭权限及原链读集合保持关联。 / Sorting preserves each account's address, balance and permissions without changing chain input.
            let balances = accounts.iter().enumerate().map(|(index, account)| {
                (format!("0x{}", hex::encode(account.account_id)), Some(index.to_string()))
            }).collect();
            super::attach_account_balances(&mut rows, &balances);
            for row in &rows {
                let index = accounts.iter()
                    .position(|account| account.account_name == row.account_name.as_bytes())
                    .expect("sorted row must retain its original account");
                let address = format!("0x{}", hex::encode(accounts[index].account_id));
                let balance = index.to_string();
                assert_eq!(row.account_id.as_deref(), Some(address.as_str()));
                assert_eq!(row.balance_fen.as_deref(), Some(balance.as_str()));
                assert_eq!(row.can_close, row.account_name.starts_with("业务"));
                assert_eq!(row.chain_status, "ACTIVE_ON_CHAIN");
            }
            assert_eq!(accounts[0].account_name, "业务B".as_bytes());
            accounts.reverse();
            assert_eq!(
                super::sorted_account_rows(&accounts).iter()
                    .map(|row| row.account_name.as_str()).collect::<Vec<_>>(),
                expected,
            );
        }

        #[test]
        fn account_order_keeps_protocol_accounts_before_named_and_does_not_invent_missing_accounts() {
            let accounts = ["业务B", "清算账户", "公民付账户", "业务A"].map(|name| {
                crate::chain_runtime::OnChainInstitutionAccount {
                    cid_number: b"GZ018-SFGF-201206100-2026".to_vec(),
                    account_name: name.as_bytes().to_vec(),
                    account_id: [0x11; 32],
                }
            });
            let rows = super::sorted_account_rows(&accounts);
            assert_eq!(
                rows.iter().map(|row| row.account_name.as_str()).collect::<Vec<_>>(),
                ["公民付账户", "清算账户", "业务A", "业务B"],
            );
            assert!(rows.iter().all(|row| row.balance_fen.is_none()));
            assert!(super::sorted_account_rows(&[]).is_empty());
        }

        #[test]
        fn funds_operations_never_treat_pay_fund_stake_or_clearing_as_ordinary_sources() {
            assert_eq!(super::funds_action("withdrawal","clearing"),Some(3));
            for kind in ["main","pay","stake","named"] {assert_eq!(super::funds_action("withdrawal",kind),None);}
            for kind in ["main","named"] {assert_eq!(super::funds_action("transfer",kind),Some(0));}
            for kind in ["pay","stake","clearing","safety_fund","he","federal_citizen_security_fund","unknown"] {assert_eq!(super::funds_action("transfer",kind),None, "{kind}");}
            assert_eq!(super::funds_action("fund","safety_fund"),Some(1));
            assert_eq!(super::funds_action("fund","he"),Some(0));
            assert_eq!(super::funds_action("fund","federal_citizen_security_fund"),Some(0));
            for kind in ["main","named","stake","clearing"] {assert_eq!(super::funds_action("fund",kind),None);}
        }
        #[test]
        fn funds_quote_checks_execution_and_operation_against_their_own_balances() {
            let insufficient_source = "转出账户余额不足以支付本金和执行手续费，须保留链上最低余额";
            let insufficient_pay = "签署钱包余额不足以支付操作费";
            assert_eq!(super::funds_fees(1_000, true, 111, 1_221, 121), Ok((110, 10)));
            assert_eq!(super::funds_fees(1_000, false, 111, 1_121, 121), Ok((10, 10)));
            assert_eq!(super::funds_fees(1_000, true, 111, 1_220, 1_000), Err(insufficient_source));
            assert_eq!(super::funds_fees(1_000, true, 111, 1_221, 120), Err(insufficient_pay));
            assert_eq!(super::funds_fees(u128::MAX, false, 111, u128::MAX, 121), Err(insufficient_source));
        }

        #[test]
        fn funds_decimal_identifiers_preserve_u128_and_reject_noncanonical_values() {
            assert_eq!(super::funds_id(&u128::MAX.to_string()).unwrap(),u128::MAX);
            for invalid in ["","01","+1","-1"," 1","1.0","340282366920938463463374607431768211456"] {assert!(super::funds_id(invalid).is_err(),"{invalid}");}
            assert_eq!(super::funds_account(&format!("0x{}","ab".repeat(32))).unwrap(),[0xab;32]);
            assert!(super::funds_account("bad-address").is_err());
        }
    };

    (institutions_chain_call) => {
        // 冷签生产端编码须能由实际Runtime完整解码，禁止残留管理员钱包调用。 / The cold signature production code must be completely decoded by the actual Runtime, and the residual administrator wallet call is prohibited.
        use super::*;
        use codec::{DecodeAll, Encode};
        fn action() -> entitybase::InstitutionGovernanceAction {
            entitybase::InstitutionGovernanceAction {
                role_mutations: vec![],
                assignment_changes: vec![entitybase::InstitutionRoleAssignmentChange {
                    role_code: b"R1".to_vec(),
                    assignments: vec![entitybase::InstitutionAssignmentTarget {
                        person_cid: crate::testing::person_cid().into_bytes(),
                        term_start: 0,
                        term_end: 0,
                        assignment_source: entitybase::InstitutionAssignmentSource::InstitutionGovernance,
                        assignment_source_ref: vec![],
                        assignment_status: entitybase::InstitutionAssignmentStatus::Active,
                    }],
                }],
                legal_representative_change: None,
            }
        }
        #[test]
        fn both_entity_governance_calls_decode_in_actual_runtime_without_an_admin_variant() {
            for is_private in [false, true] {
                let args = ProposeInstitutionGovernanceArgs {
                    is_private,
                    cid_number: b"fixture".to_vec(),
                    governance_action: action().encode(),
                    institution_code: *b"CREG",
                    actor_cid_number: b"fixture".to_vec(),
                    proposer_role_code: b"R1".to_vec(),
                };
                let call = encode_propose_institution_governance(&args);
                assert_eq!(call.call_data[..2], [if is_private { 31 } else { 30 }, 4]);
                let decoded = runtime::RuntimeCall::decode_all(&mut call.call_data.as_slice()).unwrap();
                assert_eq!(decoded.encode(), call.call_data);
            }
        }
        #[test]
        fn create_role_carries_capacity_before_permission_and_person_vectors() {
            let mutation = entitybase::InstitutionRoleMutation::Create {
                role_name: "岗位".as_bytes().to_vec(),
                term_required: false,
                seats: 19,
                permissions: vec![],
                assignments: vec![],
            };
            let bytes = mutation.encode();
            let decoded = entitybase::InstitutionRoleMutation::decode_all(&mut bytes.as_slice()).unwrap();
            assert_eq!(decoded, mutation);
        }
        #[test]
        fn account_lifecycle_calls_use_current_indices_and_values() {
            let add = encode_propose_add_institution_account(&ProposeAddInstitutionAccountArgs {
                is_private: false,
                cid_number: b"fixture".to_vec(),
                account_names: vec!["账户".as_bytes().to_vec()],
                request_id: Some(7),
            });
            assert_eq!(add.call_data[..2], [30, 5]);
            let decoded = runtime::RuntimeCall::decode_all(&mut add.call_data.as_slice()).unwrap();
            assert_eq!(decoded.encode(), add.call_data);
            let close = encode_propose_close_institution(&ProposeCloseInstitutionArgs {
                is_private: true,
                actor_cid_number: b"fixture".to_vec(),
                request_id: Some(7),
                institution_account_id: [1; 32],
            });
            assert_eq!(close.call_data[..2], [31, 6]);
            assert!(runtime::RuntimeCall::decode_all(&mut close.call_data.as_slice()).is_ok());
        }

        #[test]
        fn funds_calls_decode_with_exact_existing_runtime_arguments_and_no_tail() {
            let source=[41;32]; let target=[42;32];
            {
                let payment = entitybase::payment::InstitutionPayment {
                    kind: entitybase::payment::InstitutionPaymentKind::Native,
                    institution: b"institution".to_vec().try_into().unwrap(),
                    source: runtime::AccountId::new(source), recipient: runtime::AccountId::new(target),
                    amount: u128::MAX, remark: b"memo".to_vec().try_into().unwrap(),
                };
                let (action, call_data) = crate::chain_runtime::institution_payment_call(&payment, Some(u128::MAX));
                assert_eq!(action, 0x1101);
                let call = ChainCall { action, call_data };
                let decoded=runtime::RuntimeCall::decode_all(&mut call.call_data.as_slice()).unwrap();
                assert_eq!(decoded.encode(),call.call_data);
                let mut tail=call.call_data;tail.push(0);assert!(runtime::RuntimeCall::decode_all(&mut tail.as_slice()).is_err());
            }
        }
    };

    (institutions_model_private_type_tests) => {
        // 验证既有私权机构分类保持准确编码。 / Verify that the classification of existing private institutions maintains accurate coding.

        use super::*;
        #[test]
        fn existing_private_classes_keep_their_original_codes() {
            for (institution, expected) in [
                ("SFGT", "SOLE"),
                ("SFGP", "PARTNERSHIP"),
                ("SFLP", "PARTNERSHIP"),
                ("SFGQ", "COMPANY"),
                ("SFGF", "CORPORATION"),
                ("SFGY", "WELFARE"),
                ("SFAS", "ASSOCIATION"),
            ] {
                assert_eq!(
                    private_type_code_from_institution_code(institution),
                    Some(expected)
                );
            }
            assert_eq!(private_type_code_from_institution_code("NLG"), None);
        }
    };

    (institutions_roles_scale_contract_tests) => {
        // 与Runtime共享类型核对岗位、人员任职、状态哈希及纯岗位治理边界。 / Share the type with Runtime to check the position, personnel position, status hash and pure job governance boundaries.
        use super::*;
        use codec::{DecodeAll, Encode};
        fn fixture() -> RegistrationSnapshot {
            let cid = genesis::cid::generator::generate_cid_number(
                genesis::cid::generator::GenerateCidNumberInput {
                    public_key: "role-fixture",
                    p1: "1",
                    province_code: "GD",
                    province_name: "广东省",
                    city_code: "001",
                    city_name: "荔湾市",
                    year: 2026,
                    institution: "CREG",
                },
            )
            .unwrap()
            .into_bytes();
            let person = crate::testing::person_cid().into_bytes();
            let role = Role {
                cid_number: cid.clone(),
                role_code: b"R_EDIT".to_vec(),
                role_name: "编辑岗位".as_bytes().to_vec(),
                term_required: false,
                role_status: entitybase::InstitutionRoleStatus::Active,
                seats: 2,
            };
            let a = Assignment {
                cid_number: cid.clone(),
                person_cid: person,
                role_code: role.role_code.clone(),
                term_start: 0,
                term_end: 0,
                assignment_source: entitybase::InstitutionAssignmentSource::Registry,
                assignment_source_ref: vec![0xff, 0x00],
                assignment_status: entitybase::InstitutionAssignmentStatus::Active,
            };
            let key = role.role_code.clone();
            let mut roles = BTreeMap::from([(key.clone(), role)]);
            roles.insert(
                b"LR".to_vec(),
                Role {
                    cid_number: cid.clone(),
                    role_code: b"LR".to_vec(),
                    role_name: "法定代表人".as_bytes().to_vec(),
                    term_required: false,
                    role_status: entitybase::InstitutionRoleStatus::Active,
                    seats: 1,
                },
            );
            RegistrationSnapshot {
                owner: crate::chain_runtime::EntityPallet::Public,
                block_hash: [1; 32],
                block_number: 12,
                current_day: 20000,
                cid_number: cid,
                institution: Institution {
                    full_name: "机构".as_bytes().to_vec(),
                    short_name: "机构".as_bytes().to_vec(),
                    full_name_zh: "机构".as_bytes().to_vec(),
                    short_name_zh: "机构".as_bytes().to_vec(),
                    full_name_en: "Test Institution".as_bytes().to_vec(),
                    short_name_en: "Test Institution".as_bytes().to_vec(),
                    town_code: Vec::new(),
                    legal_representative: None,
                    institution_code: *b"CREG",
                    created_at: 0,
                },
                roles,
                permissions: vec![(b"LR".to_vec(), vec![]), (key.clone(), vec![])],
                assignments: vec![(b"LR".to_vec(), vec![]), (key, vec![a])],
                nonce: 17,
                threshold: Some(2),
                max_seats: 3,
            }
        }
        #[test]
        fn person_types_use_complete_canonical_cid_and_entity_kind() {
            let citizen = crate::testing::person_cid();
            let resident = crate::testing::person_for("NATP", "resident");
            assert!(person_allowed(citizen.as_bytes(), EntityPallet::Public));
            assert!(person_allowed(resident.as_bytes(), EntityPallet::Private));
            assert!(!person_allowed(resident.as_bytes(), EntityPallet::Public));
            for bad in [
                "CTZN",
                "invalid",
                "",
                " SMTP",
                citizen.trim_end_matches('6'),
            ] {
                assert!(!person_allowed(bad.as_bytes(), EntityPallet::Public));
            }
            assert!(!person_allowed(
                format!(" {citizen}").as_bytes(),
                EntityPallet::Public
            ));
            assert!(!person_allowed(&fixture().cid_number, EntityPallet::Public));
        }
        #[test]
        fn role_and_assignment_scale_are_exactly_shared_runtime_types() {
            let s = fixture();
            let role = s.roles.get(b"R_EDIT".as_slice()).unwrap();
            let a = &s.assignments[1].1[0];
            let decoded = Role::decode_all(&mut role.encode().as_slice()).unwrap();
            assert_eq!(decoded.seats, 2);
            let decoded = Assignment::decode_all(&mut a.encode().as_slice()).unwrap();
            assert_eq!(decoded.person_cid, a.person_cid);
            let mut broken = a.encode();
            broken.push(0);
            assert!(Assignment::decode_all(&mut broken.as_slice()).is_err());
        }
        #[test]
        fn effective_terms_status_and_role_state_are_all_required() {
            let s = fixture();
            let mut role = s.roles[b"R_EDIT".as_slice()].clone();
            let mut a = s.assignments[1].1[0].clone();
            assert!(effective(&role, &a, 20000));
            a.term_start = 1;
            assert!(!effective(&role, &a, 20000));
            role.term_required = true;
            a.term_start = 100;
            a.term_end = 200;
            assert!(effective(&role, &a, 100));
            assert!(effective(&role, &a, 200));
            assert!(!effective(&role, &a, 99));
            assert!(!effective(&role, &a, 201));
            a.assignment_status = entitybase::InstitutionAssignmentStatus::Ended;
            assert!(!effective(&role, &a, 150));
            a.assignment_status = entitybase::InstitutionAssignmentStatus::Active;
            role.role_status = entitybase::InstitutionRoleStatus::Inactive;
            assert!(!effective(&role, &a, 150));
        }
        #[test]
        fn three_bound_wallets_resolve_same_effective_roles_by_cid() {
            let [main, first, second, replacement] = [1, 2, 3, 4].map(|byte| [byte; 32]);
            let snapshot = fixture();
            let role = &snapshot.roles[b"R_EDIT".as_slice()];
            let assignment = &snapshot.assignments[1].1[0];
            let active_roles = |wallet| {
                let cid = crate::chain_identity::is_current_cid_wallet(wallet, main, Some([first, second]))
                    .then_some(assignment.person_cid.as_slice());
                // 无有效绑定提前返回，与真实链任职查询的行为一致。
                let Some(cid) = cid else { return Vec::new() };
                let mut another_role = assignment.clone();
                another_role.role_code = b"R_OTHER".to_vec();
                let mut ended = assignment.clone();
                ended.assignment_status = entitybase::InstitutionAssignmentStatus::Ended;
                let mut other_person = assignment.clone();
                other_person.person_cid = b"OTHER".to_vec();
                [assignment.clone(), another_role, ended, other_person]
                    .into_iter()
                    .filter(|row| effective_for_person(role, row, 20000, Some(cid)))
                    .map(|row| row.role_code)
                    .collect::<Vec<_>>()
            };
            for wallet in [main, first, second] {
                assert_eq!(active_roles(wallet), vec![assignment.role_code.clone(), b"R_OTHER".to_vec()]);
            }
            assert!(active_roles(replacement).is_empty());
            assert!(!crate::chain_identity::is_current_cid_wallet(first, main, Some([replacement, second])));
        }
        #[test]
        fn state_hash_matches_role_registration_contract_and_has_no_wallet_dimension() {
            let mut s = fixture();
            let expected = entitybase::institution_governance::registration_state_hash(
                s.module_tag(),
                &(
                    &s.cid_number,
                    &s.institution,
                    &s.roles,
                    &s.permissions,
                    &s.assignments,
                    s.nonce,
                    s.threshold,
                ),
            );
            assert_eq!(s.state_hash(), expected);
            let first = s.state_hash();
            s.roles.get_mut(b"R_EDIT".as_slice()).unwrap().seats = 3;
            assert_ne!(s.state_hash(), first);
            let second = s.state_hash();
            s.assignments[1].1[0].person_cid = crate::testing::person_for("CTZN", "other").into_bytes();
            assert_ne!(s.state_hash(), second);
        }
        #[test]
        fn unassigned_roles_and_unique_legal_seat_are_visible_without_member_list() {
            use entitybase::roles::ROLE_CODE_CITY_REGISTRY_COMMISSIONER;

            let s = fixture();
            let state = s.governance_state(&[]).unwrap();
            let role_codes: Vec<_> = state.roles.iter().map(|role| role.role_code.as_bytes()).collect();
            assert_eq!(role_codes, [b"LR".as_slice(), b"R_EDIT".as_slice(), ROLE_CODE_CITY_REGISTRY_COMMISSIONER]);
            let representative = &state.roles[0];
            assert_eq!(representative.seats, 1);
            assert!(representative.fixed && representative.assignment_locked);
            assert!(representative.assignments.is_empty());
            let commissioner = &state.roles[2];
            assert_eq!(commissioner.seats, s.max_seats);
            assert!(commissioner.fixed && commissioner.assignment_locked);
            assert!(commissioner.assignments.is_empty());
            let json = serde_json::to_value(state).unwrap();
            assert!(json.get("members").is_none());
            assert!(json.get("walletRevision").is_none());
            assert!(json.get("registrationStateHash").is_some());
            assert!(json.get("registrationRoles").is_none());
        }
        #[test]
        fn retained_assignments_preserve_real_provenance_and_do_not_infer_a_wallet() {
            let s = fixture();
            let a = &s.assignments[1].1[0];
            let retained = s
                .retained_assignment(b"R_EDIT", &a.person_cid, 0, 0)
                .unwrap();
            assert_eq!(retained.assignment_source_ref, vec![0xff, 0x00]);
            assert_eq!(
                retained.assignment_source,
                entitybase::InstitutionAssignmentSource::Registry
            );
            assert!(s
                .retained_assignment(b"R_EDIT", &a.person_cid, 1, 2)
                .is_none());
        }
        fn target(person: String) -> crate::institutions::InstitutionAssignmentTargetInput {
            crate::institutions::InstitutionAssignmentTargetInput {
                person_cid: person,
                term_start: 0,
                term_end: 0,
            }
        }
        #[test]
        fn duplicate_people_cannot_occupy_two_seats_in_one_role() {
            let s = fixture();
            let person = crate::testing::person_cid();
            let c = crate::institutions::InstitutionAssignmentChangeInput {
                role_code: "R_EDIT".into(),
                assignments: vec![target(person.clone()), target(person)],
            };
            assert!(crate::institutions::parse_role_action(&s, &[], &[c]).is_err());
        }
        #[test]
        fn same_person_may_hold_different_roles_while_legal_seat_cannot_overfill() {
            let s = fixture();
            let person = crate::testing::person_cid();
            let changes = vec![
                crate::institutions::InstitutionAssignmentChangeInput {
                    role_code: "R_EDIT".into(),
                    assignments: vec![target(person.clone())],
                },
                crate::institutions::InstitutionAssignmentChangeInput {
                    role_code: "LR".into(),
                    assignments: vec![target(person.clone())],
                },
            ];
            assert!(crate::institutions::parse_role_action(&s, &[], &changes).is_ok());
            let mut changes = changes;
            changes[1]
                .assignments
                .push(target(crate::testing::person_for("CTZN", "second")));
            assert!(crate::institutions::parse_role_action(&s, &[], &changes).is_err());
        }
        #[test]
        fn public_rejects_residents_private_accepts_them_without_preregistering_members() {
            let mut s = fixture();
            let change = crate::institutions::InstitutionAssignmentChangeInput {
                role_code: "R_EDIT".into(),
                assignments: vec![target(crate::testing::person_for("NATP", "resident"))],
            };
            assert!(crate::institutions::parse_role_action(&s, &[], &[change.clone()]).is_err());
            s.owner = EntityPallet::Private;
            assert!(crate::institutions::parse_role_action(&s, &[], &[change]).is_ok());
        }
        #[test]
        fn new_roles_require_positive_bounded_seats_and_exact_permission_operations() {
            let s = fixture();
            let mut create = crate::institutions::InstitutionRoleMutationInput {
                mutation: "CREATE".into(),
                active: None,
                role_code: None,
                role_name: Some("新岗位".into()),
                term_required: false,
                seats: Some(2),
                permissions: vec![crate::institutions::InstitutionRolePermissionInput {
                    module_tag: "pub-mgmt".into(),
                    action_code: 3,
                    operation: "PROPOSE".into(),
                }],
                assignments: vec![target(crate::testing::person_cid())],
            };
            assert!(crate::institutions::parse_role_action(&s, &[create.clone()], &[]).is_ok());
            for seats in [None, Some(0), Some(4)] {
                create.seats = seats;
                assert!(crate::institutions::parse_role_action(&s, &[create.clone()], &[]).is_err());
            }
            create.seats = Some(1);
            create.role_code = Some("CLIENT_CODE".into());
            assert!(crate::institutions::parse_role_action(&s, &[create], &[]).is_err());
        }
        #[test]
        fn rename_cannot_change_capacity_permissions_or_fixed_legal_role() {
            let s = fixture();
            let mut mutation = crate::institutions::InstitutionRoleMutationInput {
                mutation: "RENAME".into(),
                active: None,
                role_code: Some("R_EDIT".into()),
                role_name: Some("新名称".into()),
                term_required: false,
                seats: None,
                permissions: vec![],
                assignments: vec![],
            };
            assert!(crate::institutions::parse_role_action(&s, &[mutation.clone()], &[]).is_ok());
            mutation.seats = Some(3);
            assert!(crate::institutions::parse_role_action(&s, &[mutation.clone()], &[]).is_err());
            mutation.seats = None;
            mutation.role_code = Some("LR".into());
            assert!(crate::institutions::parse_role_action(&s, &[mutation], &[]).is_err());
        }
        #[test]
        fn configuration_qr_round_trips_runtime_payload_and_verifies_wallet_signature() {
            use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
            use entitybase::institution_governance::{
                configuration_message, ConfigurationRequest, ConfigurationSigner,
            };
            use sp_core::{sr25519, Pair as _};
            let fixture: serde_json::Value = serde_json::from_str(include_str!(concat!(
                env!("CARGO_MANIFEST_DIR"), "/../../runtime/genesis/gold/call.json"
            ))).unwrap();
            let vector = &fixture["institution_configuration_approval"];
            let bytes = |key: &str| hex::decode(vector[key].as_str().unwrap().trim_start_matches("0x")).unwrap();
            let raw = bytes("expected_payload_hex");
            let pair = sr25519::Pair::from_seed(&[7; 32]);
            let account = format!("0x{}", hex::encode(pair.public().0));
            let qr = crate::qr::build_sign_request_bytes(
                "institution-approval-fixture", 1_900_000_000, 1_900_000_300, &account, &raw,
                genesis::sign::QR_ACTION_INSTITUTION_CONFIGURATION_APPROVAL,
            ).unwrap();
            let qr: serde_json::Value = serde_json::from_str(&qr).unwrap();
            let raw = URL_SAFE_NO_PAD.decode(qr["b"]["d"].as_str().unwrap()).unwrap();
            let (genesis, cid, request, signer) =
                <([u8; 32], Vec<u8>, ConfigurationRequest, ConfigurationSigner)>::decode_all(
                    &mut raw.as_slice(),
                ).unwrap();
            let message = configuration_message(&genesis, &cid, &request, &signer);
            assert_eq!(message.as_slice(), bytes("expected_digest_hex"));
            let proof = format!("0x{}", hex::encode(pair.sign(&message).0));
            let verify = crate::authentication::login::verify_admin_signature_bytes;
            assert!(verify(&account, &message, &proof));
            let mut other = signer;
            other.role = b"SYSTEM_ADINISTRATOR".to_vec();
            assert!(!verify(&account, &configuration_message(&genesis, &cid, &request, &other), &proof));
        }

        #[test]
        fn configuration_review_preserves_both_roles_for_one_person() {
            use entitybase::institution_governance::{ConfigurationSigner, ConfigurationState};
            use entitybase::roles::ROLE_CODE_SYSTEM_ADMINISTRATOR;
            let person = crate::testing::person_cid();
            let mut encoded = Some(ConfigurationState {
                hash: [7; 32],
                signers: [b"LR".as_slice(), ROLE_CODE_SYSTEM_ADMINISTRATOR].into_iter().map(|role| {
                    ConfigurationSigner { role: role.to_vec(), person: person.as_bytes().to_vec() }
                }).collect(),
            }).encode();
            let review = decode_configuration_review(&encoded).unwrap();
            let json = serde_json::to_value(review).unwrap();
            assert_eq!(json["stateHash"], format!("0x{}", "07".repeat(32)));
            assert_eq!(json["signers"][0]["roleCode"], "LR");
            assert_eq!(json["signers"][1]["roleCode"], "SYSTEM_ADINISTRATOR");
            assert_eq!(json["signers"][0]["personCid"], person);
            assert_eq!(json["signers"][1]["personCid"], person);
            encoded.push(0);
            assert!(decode_configuration_review(&encoded).is_err());
        }

        #[test]
        fn ordinary_configure_preserves_or_explicitly_replaces_assignments() {
            let s = fixture();
            let mut configure = crate::institutions::InstitutionRoleMutationInput {
                mutation: "CONFIGURE".into(),
                role_code: Some("R_EDIT".into()),
                role_name: None,
                active: Some(false),
                term_required: false,
                seats: Some(2),
                permissions: vec![],
                assignments: vec![],
            };
            assert!(crate::institutions::parse_role_action(&s, &[configure.clone()], &[]).is_err());
            let clear = crate::institutions::InstitutionAssignmentChangeInput {
                role_code: "R_EDIT".into(),
                assignments: vec![],
            };
            assert!(
                crate::institutions::parse_role_action(&s, &[configure.clone()], &[clear]).is_ok()
            );
            configure.active = Some(true);
            configure.role_code = Some("LR".into());
            assert!(crate::institutions::parse_role_action(&s, &[configure], &[]).is_err());
        }
    };

    (institutions_subjects_photos) => {
        // 验证照片单记录、属主检查及数据库引用地址。 / Verify the photo list record, the master check and the database reference address.

        use super::*;

        #[test]
        #[ignore = "由控制台交付本机 onpsql_test 隔离数据库后执行"]
        fn institution_photo_uses_one_record_and_checks_ownership() {
            let sandbox = crate::institutions::IsolatedTestDb::new();
            let db = &sandbox.db;
            let actor = format!("0x{}", "11".repeat(32));
            let cid = format!(
                "GZ018-CREG{}-000000001-2026",
                genesis::cid::number::checksum_char_m1("GZ018CREG0000000012026", false)
            );
            let mut inst: Institution = serde_json::from_value(serde_json::json!({
                "status":"ACTIVE", "subjectProperty":"G", "chainStatus":"ACTIVE_ON_CHAIN",
                "cidNumber":cid, "fullName":"测试机构", "shortName":"测试",
                "category":"GOV_INSTITUTION", "p1":"0", "provinceName":"贵州省",
                "cityName":"绥阳市", "provinceCode":"GZ", "cityCode":"018",
                "institutionCode":"CREG", "createdAt":chrono::Utc::now()
            }))
            .unwrap();
            db.upsert_institution_row(&inst).unwrap();
            let photo = db
                .insert_legal_representative_photo(
                    "test.png".into(),
                    "image/png".into(),
                    b"synthetic-image".to_vec(),
                    actor.clone(),
                )
                .unwrap();
            inst.photo_path = Some(photo.file_path.clone());
            inst.photo_name = Some("forged-name".into());
            inst.photo_mime = Some("image/jpeg".into());
            inst.photo_size = Some(999);
            assert!(db
                .save_institution_with_photo(inst.clone(), "other-owner".into())
                .unwrap()
                .is_none());
            let saved = db
                .save_institution_with_photo(inst, actor.clone())
                .unwrap()
                .unwrap();
            assert_eq!(saved.photo_name.as_deref(), Some("test.png"));
            assert_eq!(saved.photo_mime.as_deref(), Some("image/png"));
            assert_eq!(saved.photo_size, Some(15));
            let actual = db.get_institution_with_accounts(&cid).unwrap().unwrap().0;
            assert_eq!(actual.photo_path, saved.photo_path);
            assert_eq!(actual.photo_size, saved.photo_size);
            let replacement = db
                .insert_legal_representative_photo(
                    "next.webp".into(),
                    "image/webp".into(),
                    vec![1, 2],
                    actor.clone(),
                )
                .unwrap();
            let mut next = actual;
            next.photo_path = Some(replacement.file_path.clone());
            let saved = db
                .save_institution_with_photo(next, actor)
                .unwrap()
                .unwrap();
            assert_eq!(saved.photo_size, Some(2));
            assert!(db
                .read_legal_representative_photo(photo.file_path)
                .unwrap()
                .is_none());
            let stored = db
                .read_legal_representative_photo(replacement.file_path)
                .unwrap()
                .unwrap();
            assert_eq!(stored.institution_cid_number.as_deref(), Some(cid.as_str()));
            assert_eq!(stored.content, vec![1, 2]);
        }

        #[test]
        fn photo_reference_must_be_a_database_record_url() {
            let id = "e46f0324-1275-42b4-916a-78824e66d320";
            assert!(valid_photo_path(&format!("{PHOTO_URL_PREFIX}{id}")));
            for path in [
                "data/legal-rep-photos/202607/photo.jpg",
                "/etc/passwd",
                "",
                PHOTO_URL_PREFIX,
            ] {
                assert!(!valid_photo_path(path));
            }
            assert!(!valid_photo_path(&format!(
                "{PHOTO_URL_PREFIX}{id}/../photo"
            )));
        }
    };

    (institutions_subjects_service) => {
        // 验证机构账户名及机构信息更新的字段边界和原数据保留。 / Verify account names and institution information update boundaries and preservation.

        use super::*;

        #[test]
        fn validate_account_name_basic() {
            assert!(validate_account_name("").is_err());
            assert!(validate_account_name("   ").is_err());
            assert!(validate_account_name("办案账户").is_ok());
            let too_long = "x".repeat(31);
            assert!(validate_account_name(&too_long).is_err());
        }

        #[test]
        fn institution_information_input_excludes_representative_and_photo_writes() {
            let input: crate::institutions::UpdateInstitutionInput =
                serde_json::from_value(serde_json::json!({ "parentCidNumber": "fixture-parent" })).unwrap();
            assert_eq!(input.parent_cid_number.as_deref(), Some("fixture-parent"));
            let clear: crate::institutions::UpdateInstitutionInput =
                serde_json::from_value(serde_json::json!({ "clearParent": true })).unwrap();
            assert!(clear.clear_parent);
            assert!(clear.parent_cid_number.is_none());
            assert!(serde_json::from_value::<crate::institutions::UpdateInstitutionInput>(serde_json::json!({})).is_ok());
            for field in ["fullName", "familyName", "givenName", "representativeCid", "photoPath", "photoName", "photoMime", "photoSize"] {
                let value = serde_json::json!({field: "forbidden"});
                assert!(serde_json::from_value::<crate::institutions::UpdateInstitutionInput>(value).is_err(), "{field}");
            }
        }

        fn information_fixture(number: u32) -> Institution {
            let digits = format!("{number:09}");
            let check = genesis::cid::number::checksum_char_m1(&format!("GZ018UNIN{digits}2026"), false);
            serde_json::from_value(serde_json::json!({
                "status":"ACTIVE", "subjectProperty":"F", "chainStatus":"ACTIVE_ON_CHAIN",
                "cidNumber":format!("GZ018-UNIN{check}-{digits}-2026"),
                "fullName":"合成机构", "shortName":"合成", "fullNameZh":"合成中文全称",
                "shortNameZh":"合成中文简称", "fullNameEn":"Synthetic Full", "shortNameEn":"Synthetic",
                "category":"PRIVATE_INSTITUTION", "p1":"0", "provinceName":"贵州省",
                "cityName":"绥阳市", "provinceCode":"GZ", "cityCode":"018",
                "institutionCode":"UNIN", "createdAt":"2026-01-01T00:00:00Z"
            })).unwrap()
        }

        #[test]
        #[ignore = "由控制台交付本轮独占临时PostgreSQL后执行"]
        fn institution_information_parent_update_preserves_all_other_data() {
            let sandbox = crate::institutions::IsolatedTestDb::new();
            let db = &sandbox.db;
            let mut inst = information_fixture(1);
            inst.parent_cid_number = Some("fixture-old-parent".into());
            db.upsert_institution_row(&inst).unwrap();
            let cid = inst.cid_number.clone();
            db.with_client(move |conn| {
                conn.execute(
                    "INSERT INTO account (cid_number, province_code, city_code, account_name, account_id, created_at)
             VALUES ($1, 'GZ', '018', '主账户', $2, '2026-01-01T00:00:00Z')",
                    &[&cid, &format!("0x{}", "33".repeat(32))],
                ).map(|_| ()).map_err(|error| error.to_string())
            }).unwrap();
            let actor = format!("0x{}", "11".repeat(32));
            let photo = db.insert_legal_representative_photo(
                "fixture.png".into(), "image/png".into(), b"synthetic-photo".to_vec(), actor.clone(),
            ).unwrap();
            inst.photo_path = Some(photo.file_path.clone());
            let original = db.save_institution_with_photo(inst, actor).unwrap().unwrap();
            // 读取之后的法代及名称更新不能被机构信息旧快照覆盖。
            let mut latest = original.clone();
            latest.full_name_en = Some("New Synthetic Name".into());
            latest.legal_representative = Some(crate::institutions::LegalRepresentative {
                family_name: "合成".into(), given_name: "人员".into(), cid_number: "fixture-person".into(),
                account_id: Some(format!("0x{}", "22".repeat(32))),
            });
            db.upsert_institution_row(&latest).unwrap();
            let before = db.get_institution_with_accounts(&original.cid_number).unwrap().unwrap();
            let saved = db.update_institution_parent(&original, Some(Some("fixture-new-parent"))).unwrap().unwrap();
            let mut expected = serde_json::to_value(&before.0).unwrap();
            expected["parentCidNumber"] = serde_json::json!("fixture-new-parent");
            assert_eq!(serde_json::to_value(&saved).unwrap(), expected);
            let after = db.get_institution_with_accounts(&original.cid_number).unwrap().unwrap();
            let accounts = |rows: Vec<crate::institutions::InstitutionAccount>| rows.into_iter()
                .map(|row| (row.cid_number, row.account_name, row.account_id, row.creator_account_id, row.created_at))
                .collect::<Vec<_>>();
            assert_eq!(accounts(before.1), accounts(after.1));
            assert_eq!(db.read_legal_representative_photo(photo.file_path).unwrap().unwrap().content, b"synthetic-photo");
            assert!(db.update_institution_parent(&original, Some(Some("fixture-stale-parent"))).unwrap().is_none());
            assert_eq!(db.get_institution_with_accounts(&original.cid_number).unwrap().unwrap().0.parent_cid_number.as_deref(), Some("fixture-new-parent"));
        }

        #[test]
        #[ignore = "由控制台交付本轮独占临时PostgreSQL后执行"]
        fn institution_information_without_representative_or_photo_is_updatable() {
            let sandbox = crate::institutions::IsolatedTestDb::new();
            let db = &sandbox.db;
            let inst = information_fixture(2);
            db.upsert_institution_row(&inst).unwrap();
            let current = db.get_institution_with_accounts(&inst.cid_number).unwrap().unwrap().0;
            let unchanged = db.update_institution_parent(&current, None).unwrap().unwrap();
            assert_eq!(serde_json::to_value(&unchanged).unwrap(), serde_json::to_value(&current).unwrap());
            let saved = db.update_institution_parent(&current, Some(Some("fixture-parent"))).unwrap().unwrap();
            assert!(saved.legal_representative.is_none());
            assert!(saved.photo_path.is_none());
            assert_eq!(saved.parent_cid_number.as_deref(), Some("fixture-parent"));
            let mut moved = saved.clone();
            moved.city_code = "019".into();
            assert!(db.update_institution_parent(&moved, Some(Some("fixture-denied"))).unwrap().is_none());
        }
    };

    (institutions_subjects_unincorporated_org) => {
        // 验证非法人组织的父主体资格与省市范围约束。 / Verify the parent qualification of the unincorporated organization and the constraints of provinces and cities.

        use super::*;

        #[test]
        fn education_school_parent_requires_same_city() {
            // 公立学校(GSCH)和私立学校(SFSC)父级都锁同市(分校与本部同市) / Public schools (GSCH) and private schools (SFSC) are both locked in the same city (the branch school and the headquarters are in the same city)
            assert_eq!(parent_locality_rule("GSCH"), ParentLocalityRule::SameCity);
            assert_eq!(parent_locality_rule("SFSC"), ParentLocalityRule::SameCity);
        }

        #[test]
        fn private_parent_is_nationwide() {
            assert_eq!(parent_locality_rule("SFGQ"), ParentLocalityRule::Nationwide);
        }

        #[test]
        fn gov_parent_locality_follows_institution_code_level() {
            // 市级机构码 → 同市 / Municipal institution code → the same city
            assert_eq!(parent_locality_rule("CGOV"), ParentLocalityRule::SameCity);
            // 镇级机构码 → 同市 / Town-level institution code → the same city
            assert_eq!(parent_locality_rule("TGOV"), ParentLocalityRule::SameCity);
            // 监管本体(公民教育委员会 CEDU)是市级公权机构,不是学校 / Supervision Ontology (Citizen Education Commission CEDU) is a municipal public authority, not a school.
            assert_eq!(parent_locality_rule("CEDU"), ParentLocalityRule::SameCity);
            // 省级机构码 → 同省 / Provincial institution code → same province
            assert_eq!(
                parent_locality_rule("PGV"),
                ParentLocalityRule::SameProvince
            );
            // 国家级机构码 → 全国 / National Institution Code → Nationwide
            for code in ["NLG", "MFA", "FRG"] {
                assert_eq!(parent_locality_rule(code), ParentLocalityRule::Nationwide);
            }
        }

        #[test]
        fn locality_violation_checks_province_and_city() {
            assert!(locality_violation(
                ParentLocalityRule::Nationwide,
                "广东",
                "广州",
                "安徽",
                "合肥"
            )
            .is_none());
            assert!(locality_violation(
                ParentLocalityRule::SameProvince,
                "广东",
                "广州",
                "广东",
                "深圳"
            )
            .is_none());
            assert!(locality_violation(
                ParentLocalityRule::SameProvince,
                "广东",
                "广州",
                "安徽",
                "合肥"
            )
            .is_some());
            assert!(
                locality_violation(ParentLocalityRule::SameCity, "广东", "广州", "广东", "广州").is_none()
            );
            assert!(
                locality_violation(ParentLocalityRule::SameCity, "广东", "广州", "广东", "深圳").is_some()
            );
        }

        #[test]
        fn unincorporated_org_attaches_to_any_legal_parent() {
            // UNIN 通用从属:挂学校/政府/公司都不报机构码错(父级合法性另由 can_attach_to_parent 校验) / UNIN general subordinate: hang school/government/company do not report the error of the institution code (parent legality is verified by can_attach_to_parent)
            assert!(code_consistency_violation("UNIN", "GSCH").is_none());
            assert!(code_consistency_violation("UNIN", "CGOV").is_none());
            assert!(code_consistency_violation("UNIN", "SFGQ").is_none());
        }

        #[test]
        fn schools_recognized_committees_are_not() {
            // 学校/大学码 → 学校;教育委员会(CEDU)不是学校 / School/University Code → School; Board of Education (CEDU) is not a school
            assert!(parent_is_education_school("GSCH"));
            assert!(parent_is_education_school("SFSC"));
            assert!(parent_is_education_school("GUN"));
            assert!(!parent_is_education_school("CEDU"));
        }

        #[test]
        fn p1_inherits_from_parent() {
            // 公法人父级(PGV)恒非盈利;私法人父级(SFGQ)继承其 p1。 / The public legal person (PGV) is always non-profitable; the private legal person (SFGQ) inherits its p1.
            assert_eq!(inherited_p1("PGV", "0"), "0");
            assert_eq!(inherited_p1("PGV", "1"), "0"); // 公法人恒非盈利,容错 / Public and legal persons are always non-profitable, tolerate mistakes
            assert_eq!(inherited_p1("SFGQ", "1"), "1");
            assert_eq!(inherited_p1("SFGQ", "0"), "0");
        }
    };
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
mod database_records {
    use super::*;
    use crate::Db;
    use crate::institutions::IsolatedTestDb;
    use onpsql::postgres_error_text;

        #[test]
        #[ignore = "由控制台交付本机 onpsql_test 数据库后执行隔离 PostgreSQL 集成回归"]
        fn registry_db_decodes_lists_and_details_by_column_name() {
            use crate::institutions::InstitutionListFilter;

            let sandbox = IsolatedTestDb::new();
            let db = &sandbox.db;
            db.with_client(|conn| {
                conn.batch_execute("
                    INSERT INTO subject (cid_number,record_kind,subject_kind,profit_kind,
                        province_code,city_code,institution_code,private_type,full_name,
                        registrar_cid,state_code,created_at,updated_at)
                    SELECT cid,kind,category,profit,province,'018',code,private_type,
                        cid,'city-one','ACTIVE',now(),now()
                    FROM (VALUES
                        ('city-one','PUBLIC','GOV_INSTITUTION','0','GZ','CREG',NULL),
                        ('city-two','PUBLIC','GOV_INSTITUTION','0','GZ','CREG',NULL),
                        ('federal','PUBLIC','GOV_INSTITUTION','0','ZS','FRG',NULL),
                        ('public','PUBLIC','GOV_INSTITUTION','0','GZ','PJD',NULL),
                        ('school','PUBLIC','GOV_INSTITUTION','0','GZ','CEDU',NULL),
                        ('sole','PRIVATE','PRIVATE_INSTITUTION','0','GZ','SFGT','SOLE'),
                        ('partnership','PRIVATE','PRIVATE_INSTITUTION','1','GZ','SFGP','PARTNERSHIP'),
                        ('company','PRIVATE','PRIVATE_INSTITUTION','1','GZ','SFGQ','COMPANY'),
                        ('corporation','PRIVATE','PRIVATE_INSTITUTION','1','GZ','SFGF','CORPORATION'),
                        ('welfare','PRIVATE','PRIVATE_INSTITUTION','0','GZ','SFGY','WELFARE'),
                        ('association','PRIVATE','PRIVATE_INSTITUTION','0','GZ','SFAS','ASSOCIATION')
                    ) AS fixture(cid,kind,category,profit,province,code,private_type);
                    INSERT INTO government (cid_number,province_code,city_code,institution_code)
                    VALUES ('city-one','GZ','018','CREG'),('city-two','GZ','018','CREG'),
                           ('federal','ZS','018','FRG'),('public','GZ','018','PJD');
                    INSERT INTO account (cid_number,province_code,city_code,account_name,created_at)
                    VALUES ('federal','ZS','018','fixture',now());
                ").map_err(|error| postgres_error_text(&error))
            }).unwrap();

            let city = |offset| {
                db.list_official_institutions_scope(&["GZ"], Some("018"), None, "", Some("CREG"), offset, 1)
            };
            let first = city(0).unwrap();
            let next = first.next_cursor.as_deref().unwrap().parse().unwrap();
            assert_eq!(first.items[0].cid_number, "city-one");
            assert_eq!(first.items[0].registrar_cid_number.as_deref(), Some("city-one"));
            assert_eq!(city(next).unwrap().items[0].cid_number, "city-two");
            assert_eq!(db.chain_public_institution_cid_by_code("FRG").unwrap().as_deref(), Some("federal"));
            let (federal, accounts) = db.get_institution_with_accounts("federal").unwrap().unwrap();
            assert_eq!(federal.status, "ACTIVE");
            assert_eq!(federal.photo_size, None);
            assert_eq!(accounts.len(), 1);
            assert_eq!(accounts[0].account_name, "fixture");

            for (filter, kind, cid) in [
                (InstitutionListFilter::Gov, None, "public"),
                (InstitutionListFilter::Education, None, "school"),
                (InstitutionListFilter::Private, Some("SOLE"), "sole"),
                (InstitutionListFilter::Private, Some("PARTNERSHIP"), "partnership"),
                (InstitutionListFilter::Private, Some("COMPANY"), "company"),
                (InstitutionListFilter::Private, Some("CORPORATION"), "corporation"),
                (InstitutionListFilter::Private, Some("WELFARE"), "welfare"),
                (InstitutionListFilter::Private, Some("ASSOCIATION"), "association"),
            ] {
                let page = db.list_institutions_exact(filter, kind, &["GZ"], Some("018"), "", None, 20).unwrap();
                assert_eq!(page.items.len(), 1, "{filter:?} {kind:?}");
                assert_eq!(page.items[0].cid_number, cid);
                assert_eq!(page.items[0].registrar_cid_number.as_deref(), Some("city-one"));
                assert!(db.list_institutions_exact(filter, kind, &["GZ"], Some("001"), "", None, 20)
                    .unwrap().items.is_empty());
            }

            let union = db.list_institutions_exact(
                InstitutionListFilter::Gov, None, &["GZ", "ZS"], None, "", None, 20,
            ).unwrap();
            let mut institutions: Vec<_> = union.items.iter().map(|row| row.cid_number.as_str()).collect();
            institutions.sort_unstable();
            assert_eq!(institutions, ["federal", "public"]);

            db.with_client(|conn| {
                conn.batch_execute("UPDATE subject SET state_code=NULL WHERE cid_number='city-one'")
                    .map_err(|error| postgres_error_text(&error))
            }).unwrap();
            assert!(city(0).err().unwrap().contains("institution column state_code"));
            assert_eq!(city(1).unwrap().items[0].cid_number, "city-two");
            assert!(db.get_institution_with_accounts("city-one").unwrap_err()
                .contains("institution column state_code"));
            assert!(db.with_client(|conn| conn.simple_query("SELECT 1").map(|_| ()).map_err(|e| e.to_string())).is_ok());
        }

        #[test]
        #[ignore = "由控制台交付本机 onpsql_test 数据库后执行隔离 PostgreSQL 集成回归"]
        fn institution_search_normalizes_full_cids_and_preserves_name_queries() {
            use crate::institutions::InstitutionListFilter;
            use genesis::cid::number::checksum_char_m1;

            let company = format!("GZ018-SFGQ{}-000000001-2026",
                checksum_char_m1("GZ018SFGQ0000000012026", true));
            let registrar = format!("GZ018-CREG{}-000000002-2026",
                checksum_char_m1("GZ018CREG0000000022026", false));
            assert_eq!(canonical_search_cid(&company).as_deref(), Some(company.as_str()));
            assert_eq!(canonical_search_cid(&registrar).as_deref(), Some(registrar.as_str()));
            let sandbox = IsolatedTestDb::new();
            let db = &sandbox.db;
            db.with_client(|conn| {
                conn.execute(
                    "INSERT INTO subject (cid_number,record_kind,subject_kind,profit_kind,
                        province_code,city_code,institution_code,private_type,full_name,full_name_en,
                        state_code,created_at,updated_at)
                     VALUES ($1,'PRIVATE','PRIVATE_INSTITUTION','1','GZ','018','SFGQ','COMPANY',
                             '示例股权公司','Ex-Ample Holdings','ACTIVE',now(),now()),
                            ($2,'PUBLIC','GOV_INSTITUTION','0','GZ','018','CREG',NULL,
                             '贵阳登记窗口',NULL,'ACTIVE',now(),now())",
                    &[&company, &registrar],
                ).map_err(|error| postgres_error_text(&error))?;
                conn.execute(
                    "INSERT INTO government (cid_number,province_code,city_code,institution_code)
                     VALUES ($1,'GZ','018','CREG')", &[&registrar],
                ).map_err(|error| postgres_error_text(&error))?;
                Ok(())
            }).unwrap();

            let exact = |word: &str, city: &str| db.list_institutions_exact(
                InstitutionListFilter::Private, Some("COMPANY"), &["GZ"], Some(city), word, None, 10,
            ).unwrap();
            let official = |word: &str, city: &str| db.list_official_institutions_scope(
                &["GZ"], Some(city), None, word, Some("CREG"), 0, 10,
            ).unwrap();
            let forms = |cid: &str| [
                cid.to_owned(),
                format!("{}{}", &cid[..5], cid[5..].to_ascii_lowercase()),
                format!(" {} ", cid.replace('-', "").to_ascii_lowercase()),
            ];
            for word in forms(&company) {
                let page = exact(&word, "018");
                assert_eq!(page.items.len(), 1);
                assert_eq!(page.items[0].cid_number, company);
                assert!(exact(&word, "001").items.is_empty());
            }
            for word in forms(&registrar) {
                let page = official(&word, "018");
                assert_eq!(page.items.len(), 1);
                assert_eq!(page.items[0].cid_number, registrar);
                assert!(official(&word, "001").items.is_empty());
            }
            let mut invalid = company.clone();
            invalid.replace_range(10..11, if &company[10..11] == "0" { "1" } else { "0" });
            assert!(exact(&invalid, "018").items.is_empty());
            assert!(canonical_search_cid(&invalid.replace('-', "")).is_none());
            assert!(canonical_search_cid(company.rsplit_once('-').unwrap().0).is_none());
            assert!(canonical_search_cid("贵阳市").is_none());
            assert_eq!(exact("ex-ample holdings", "018").items[0].cid_number, company);
            assert!(exact("Ex-Ample", "018").items.is_empty());
            assert_eq!(official("登记窗口", "018").items[0].cid_number, registrar);
            assert_eq!(official("GZ018-CREG", "018").items[0].cid_number, registrar);
        }

        #[test]
        #[ignore = "由控制台交付本机onpsql_test隔离数据库后执行"]
        fn private_subject_is_one_record_with_nullable_personality_and_atomic_constraints() {
            use crate::institutions::Institution;
            let sandbox = IsolatedTestDb::new();
            let db = &sandbox.db;
            let cid = format!(
                "GZ018-SFGQ{}-000000001-2026",
                genesis::cid::number::checksum_char_m1("GZ018SFGQ0000000012026", false)
            );
            let mut inst: Institution = serde_json::from_value(serde_json::json!({
                "status":"ACTIVE","subjectProperty":"S","chainStatus":"ACTIVE_ON_CHAIN",
                "cidNumber":cid,"fullName":"测试公司","shortName":"测试",
                "category":"PRIVATE_INSTITUTION","p1":"1","provinceName":"贵州省",
                "cityName":"绥阳市","provinceCode":"GZ","cityCode":"018",
                "institutionCode":"SFGQ","privateType":"COMPANY","createdAt":chrono::Utc::now()
            }))
            .unwrap();
            // NULL、false、true均保持主体正本的实际读取语义。 / NULL, false and true all maintain the actual reading semantics of the original of the subject.
            for personality in [None, Some(false), Some(true)] {
                inst.has_legal_personality = personality;
                db.upsert_institution_row(&inst).unwrap();
                let actual = db.get_institution_with_accounts(&cid).unwrap().unwrap().0;
                assert_eq!(actual.private_type.as_deref(), Some("COMPANY"));
                assert_eq!(actual.has_legal_personality, personality);
            }
            // 每个失败都经过真实事务，身份索引和旧省主体不得被部分更新。 / Each failure goes through real affairs, and the identity index and the old provincial body shall not be partially updated.
            for case in 0..5 {
                let mut invalid = inst.clone();
                match case {
                    0 => invalid.private_type = Some("UNKNOWN".into()),
                    1 => invalid.partnership_kind = Some("UNKNOWN".into()),
                    2 => invalid.p1 = "2".into(),
                    3 => invalid.city_code = "000".into(),
                    _ => {
                        invalid.province_code = "GD".into();
                        invalid.city_code = String::new();
                    }
                }
                assert!(db.upsert_institution_row(&invalid).is_err(), "case={case}");
                let actual = db.get_institution_with_accounts(&cid).unwrap().unwrap().0;
                assert_eq!(actual.province_code, "GZ");
                assert_eq!(actual.city_code, "018");
                assert_eq!(actual.private_type.as_deref(), Some("COMPANY"));
                db.with_client(|conn| {
                    let province: String = conn
                        .query_one(
                            "SELECT province_code FROM identity WHERE cid_number=$1",
                            &[&cid],
                        )
                        .map_err(|e| e.to_string())?
                        .get(0);
                    assert_eq!(province, "GZ");
                    Ok(())
                })
                .unwrap();
            }
            // 未分类记录原本不写私权副表，不新增全部私权都必须分类的规则。 / Unclassified records did not originally write a private rights sub-list, and did not add the rule that all private rights must be classified.
            inst.private_type = None;
            inst.city_code = "000".into();
            db.upsert_institution_row(&inst).unwrap();
            assert!(db
                .get_institution_with_accounts(&cid)
                .unwrap()
                .unwrap()
                .0
                .private_type
                .is_none());
        }

        #[test]
        #[ignore = "由控制台交付本机onpsql_test隔离数据库后执行"]
        fn private_maintenance_uses_subject_for_backup_and_cleanup() {
            let sandbox = IsolatedTestDb::new();
            let db = &sandbox.db;
            let inst: crate::institutions::Institution = serde_json::from_value(serde_json::json!({
                "status":"ACTIVE","subjectProperty":"S","cidNumber":"synthetic-invalid-cid",
                "fullName":"维护测试","category":"PRIVATE_INSTITUTION","p1":"1",
                "provinceName":"贵州省","cityName":"绥阳市","provinceCode":"GZ",
                "cityCode":"018","institutionCode":"SFGQ","privateType":"COMPANY",
                "createdAt":chrono::Utc::now()
            }))
            .unwrap();
            db.upsert_institution_row(&inst).unwrap();
            // dry_run真实遍历动态清理清单并回滚，不能引用已退役副表。 / dry_run traverses the actual dynamic cleanup list and rolls back; it must not reference retired auxiliary tables.
            db.purge_legacy_cid_rows(true).unwrap();
            assert!(db
                .get_institution_with_accounts(&inst.cid_number)
                .unwrap()
                .is_some());
            let work = std::env::var("CITIZENCHAIN_WORK_DIR").expect("控制台必须提供本轮独立现场");
            let backup = std::path::Path::new(&work).join(format!("orphan-{}.sql", uuid::Uuid::new_v4()));
            let scope =
                std::collections::BTreeMap::from([("GZ".to_string(), vec![inst.cid_number.clone()])]);
            db.export_orphan_backup(&scope, backup.to_str().unwrap())
                .unwrap();
            let exported = std::fs::read_to_string(&backup).unwrap();
            std::fs::remove_file(backup).unwrap();
            assert!(exported.contains("TABLE=subject"));
            assert!(exported.contains(&inst.cid_number));
            assert!(!exported.contains("TABLE=private"));
            assert_eq!(
                db.delete_orphan_institutions_by_province("GZ", &[], &[inst.cid_number.clone()])
                    .unwrap(),
                1
            );
            assert!(db
                .get_institution_with_accounts(&inst.cid_number)
                .unwrap()
                .is_none());
        }

        #[test]
        fn empty_identity_is_absent_and_database_failure_is_preserved() {
            let db = Db::empty_for_route_test();
            assert!(db.find_governance_citizen_by_cid("  ").unwrap().is_none());
            assert!(db.find_governance_citizen_by_cid("\t").unwrap().is_none());
            assert_eq!(
                db.find_governance_citizen_by_cid("account").unwrap_err(),
                "postgres client pool is empty"
            );
            assert_eq!(
                db.find_governance_citizen_by_cid("cid").unwrap_err(),
                "postgres client pool is empty"
            );
        }

        #[test]
        #[ignore = "由控制台交付本机 onpsql_test 数据库后执行隔离 PostgreSQL 集成回归"]
        fn governance_identity_keeps_fields_latest_order_and_missing_values() {
            let sandbox = crate::institutions::IsolatedTestDb::new();
            let actor = format!("0x{}", "11".repeat(32));
            // 只写本测试独占schema，原分区、字段约束和实际查询均参与回归。 / Only write this test to monopolize the schema, and the original partition, field constraints and actual queries all participate in regression testing.
            sandbox.db.with_client(|conn| {
                    conn.execute(
                        "INSERT INTO citizen(cid_number, family_name, given_name, account_id,
                 province_code, city_code, citizen_status, voting_eligible, creator_account, created_at)
                 VALUES ('old', '旧姓', '旧名', $1, 'GZ', '001', 'NORMAL', true, $1, now() - interval '1 second'),
                        ('latest', '新姓', '新名', $1, 'GZ', '001', 'NORMAL', true, $1, now()),
                        ('unbound', '未绑定', '公民', NULL, 'GZ', '001', 'NORMAL', false, $1, now())",
                        &[&actor],
                    ).map_err(|e| e.to_string())?;
                    Ok(())
                }).unwrap();
            let expected = crate::institutions::GovernanceCitizen {
                cid_number: "latest".into(),
                family_name: "新姓".into(),
                given_name: "新名".into(),
                account_id: Some(actor.clone()),
            };
            assert_eq!(
                sandbox
                    .db
                    .find_governance_citizen_by_cid(" latest ")
                    .unwrap(),
                Some(expected)
            );
            let old = sandbox
                .db
                .find_governance_citizen_by_cid(" old ")
                .unwrap()
                .unwrap();
            assert_eq!(
                (
                    old.cid_number.as_str(),
                    old.family_name.as_str(),
                    old.given_name.as_str(),
                    old.account_id.as_deref()
                ),
                ("old", "旧姓", "旧名", Some(actor.as_str()))
            );
            assert!(sandbox
                .db
                .find_governance_citizen_by_cid("unbound")
                .unwrap()
                .unwrap()
                .account_id
                .is_none());
            assert!(sandbox
                .db
                .find_governance_citizen_by_cid("missing")
                .unwrap()
                .is_none());
            assert!(sandbox
                .db
                .find_governance_citizen_by_cid(&format!("0x{}", "22".repeat(32)))
                .unwrap()
                .is_none());
            // schema内临时隐藏源表，确保真实SQL失败不会伪装为未找到。 / Temporarily hide the source table in the schema to ensure that the real SQL failure will not be disguised as unfound.
            sandbox
                .db
                .with_client(|conn| {
                    conn.batch_execute("ALTER TABLE citizen RENAME TO citizens_unavailable")
                        .map_err(|e| e.to_string())
                })
                .unwrap();
            assert!(sandbox
                .db
                .find_governance_citizen_by_cid("latest")
                .unwrap_err()
                .contains("query governance citizen by cid failed"));
            assert!(sandbox
                .db
                .find_governance_citizen_by_cid(&actor)
                .unwrap_err()
                .contains("query governance citizen by cid failed"));
        }
}
