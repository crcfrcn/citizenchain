//! 机构岗位、席位与任免回归。 / Institution roles, seats, and appointments.

use super::*;

#[test]
fn framework_preserves_existing_seven_assignments_for_the_same_citizen() {
    let person = test_cid_number(
        genesis::genesis::LEGAL_REPRESENTATIVE_CITIZEN_CID_NUMBER.as_bytes(),
    );
    let wallet = AccountId::new(foundation_fixture_wallet());
    let registrar = test_cid_number(
        entitybase::institution::federal_registry_institution()
            .cid_number
            .as_bytes(),
    );
    let mut config = RuntimeGenesisConfig::default();
    config.identity.initial_cid_bindings = vec![(person.clone(), wallet.clone(), registrar)];
    sp_io::TestExternalities::new(config.build_storage().unwrap()).execute_with(|| {
        // 创世正本保留五条；另外两条只在测试中构造已有运行态，不改生产来源实现。 / The original of Genesis retains five articles; the other two are only constructed in the existing running state in the test, and the production source is not changed.
        let nrc = test_cid_number(COUNTRY_CB[0].cid_number.as_bytes());
        let frg = test_cid_number(
            entitybase::institution::federal_registry_institution()
                .cid_number
                .as_bytes(),
        );
        let commissioner = entitybase::roles::ROLE_CODE_FEDERAL_REGISTRY_COMMISSIONER;
        fixture_public_role_people(
            &nrc,
            entitybase::roles::ROLE_CODE_COMMITTEE_MEMBER,
            &[wallet.clone()],
        );
        fixture_public_role_people(&frg, commissioner, &[wallet.clone()]);
        let snapshot = codec::Encode::encode(&(
            publicentity::InstitutionRoleAssignments::<Runtime>::iter().collect::<Vec<_>>(),
            privateentity::InstitutionRoleAssignments::<Runtime>::iter().collect::<Vec<_>>(),
        ));
        let public = publicentity::InstitutionRoleAssignments::<Runtime>::iter()
            .flat_map(|(cid, role, rows)| {
                rows.into_iter()
                    .filter(|row| row.person_cid == person)
                    .map(move |_| (cid.clone(), role.clone()))
            })
            .collect::<Vec<_>>();
        let private = privateentity::InstitutionRoleAssignments::<Runtime>::iter()
            .flat_map(|(cid, role, rows)| {
                rows.into_iter()
                    .filter(|row| row.person_cid == person)
                    .map(move |_| (cid.clone(), role.clone()))
            })
            .collect::<Vec<_>>();
        assert_eq!((public.len(), private.len()), (4, 3));
        let actual = public
            .into_iter()
            .chain(private)
            .collect::<std::collections::BTreeSet<_>>();
        assert_eq!(actual.len(), 7);
        assert_eq!(
            codec::Encode::encode(&(
                publicentity::InstitutionRoleAssignments::<Runtime>::iter().collect::<Vec<_>>(),
                privateentity::InstitutionRoleAssignments::<Runtime>::iter().collect::<Vec<_>>()
            )),
            snapshot
        );
        assert_eq!(
            identity::AccountIdByCid::<Runtime>::get(&person),
            Some(wallet)
        );
    });
}

#[test]
fn protected_genesis_institution_can_add_dynamic_role_without_mutating_fixed_roles() {
    use entitybase::{InstitutionRoleMutation, RolePermissionOperation};
    use frame_support::assert_ok;

    new_test_ext().execute_with(|| {
        let nrc = &genesis::cid::country::country_cb::COUNTRY_CB[0];
        let cid_number: publicentity::pallet::CidNumberOf<Runtime> = nrc
            .cid_number
            .as_bytes()
            .to_vec()
            .try_into()
            .expect("NRC CID fits");
        fixture_public_role_people(
            &cid_number,
            entitybase::roles::ROLE_CODE_COMMITTEE_MEMBER,
            &fixture_seat_wallets(nrc.cid_number)
                .iter()
                .copied()
                .map(AccountId::new)
                .collect::<Vec<_>>(),
        );
        let proposal_id = 9001;
        let dynamic_code = entitybase::generate_dynamic_role_code(
            publicentity::MODULE_TAG,
            cid_number.as_slice(),
            0,
            proposal_id,
        );
        assert_ok!(PublicEntity::apply_institution_governance_result(
            entitybase::InstitutionGovernanceResult {
                institution_code: genesis::cid::code::NRC,
                cid_number: cid_number.to_vec(),
                proposal_id,
                role_mutations: vec![InstitutionRoleMutation::Create {
                    role_name: "审计工作人员".as_bytes().to_vec(),
                    term_required: false,
                    seats: 1989,
                    permissions: vec![entitybase::RolePermissionSpec {
                        business_action_id: entitybase::BusinessActionId {
                            module_tag: publicentity::MODULE_TAG.to_vec(),
                            action_code: u32::from(publicentity::pallet::ACTION_GOVERNANCE),
                        },
                        operation: RolePermissionOperation::Propose,
                    }],
                    assignments: vec![entitybase::InstitutionAssignmentTarget {
                        person_cid: fixture_person(
                            &AccountId::new(fixture_seat_wallets(nrc.cid_number)[0]),
                            "CTZN"
                        )
                        .to_vec(),
                        term_start: 0,
                        term_end: 0,
                        assignment_source:
                            entitybase::InstitutionAssignmentSource::InstitutionGovernance,
                        assignment_source_ref: b"proposal-9001".to_vec(),
                        assignment_status: entitybase::InstitutionAssignmentStatus::Active,
                    }],
                }],
                assignment_changes: vec![],
                legal_representative_change: None,
                result_source_ref: b"proposal-9001".to_vec(),
            }
        ));

        let dynamic_code: publicentity::RoleCodeOf =
            dynamic_code.try_into().expect("dynamic role code fits");
        assert!(publicentity::InstitutionRoles::<Runtime>::contains_key(
            &cid_number,
            &dynamic_code
        ));
        let fixed_code: publicentity::RoleCodeOf = entitybase::roles::ROLE_CODE_COMMITTEE_MEMBER
            .to_vec()
            .try_into()
            .expect("fixed role code fits");
        assert!(publicentity::InstitutionRoles::<Runtime>::contains_key(
            &cid_number,
            fixed_code
        ));

        let foundation = genesis::genesis::CITIZENCHAIN_FOUNDATION;
        let foundation_cid: privateentity::pallet::CidNumberOf<Runtime> = foundation
            .cid_number
            .as_bytes()
            .to_vec()
            .try_into()
            .expect("foundation CID fits");
        let foundation_wallet = AccountId::new(foundation_fixture_wallet());
        let foundation_person = fixture_person(&foundation_wallet, "CTZN");
        for role in entitybase::roles::CITIZENCHAIN_FIXED_ROLES {
            if entitybase::roles::is_legal_representative_role(role.role_code) {
                continue;
            }
            let role_code = privateentity::RoleCodeOf::try_from(role.role_code.to_vec()).unwrap();
            let assignments: privateentity::roles::RoleAssignmentsOf<Runtime> =
                vec![entitybase::InstitutionAssignment {
                    cid_number: foundation_cid.clone(),
                    person_cid: foundation_person.clone(),
                    role_code: role_code.clone(),
                    term_start: 0,
                    term_end: 0,
                    assignment_source: entitybase::InstitutionAssignmentSource::Genesis,
                    assignment_source_ref: Default::default(),
                    assignment_status: entitybase::InstitutionAssignmentStatus::Active,
                }]
                .try_into()
                .unwrap();
            privateentity::InstitutionRoleAssignments::<Runtime>::insert(
                &foundation_cid,
                &role_code,
                assignments,
            );
        }
        let foundation_proposal_id = 9002;
        let foundation_dynamic_code = entitybase::generate_dynamic_role_code(
            privateentity::MODULE_TAG,
            foundation_cid.as_slice(),
            0,
            foundation_proposal_id,
        );
        assert_ok!(PrivateEntity::apply_institution_governance_result(
            entitybase::InstitutionGovernanceResult {
                institution_code: *b"SFGY",
                cid_number: foundation_cid.to_vec(),
                proposal_id: foundation_proposal_id,
                role_mutations: vec![InstitutionRoleMutation::Create {
                    role_name: "安全工作人员".as_bytes().to_vec(),
                    term_required: false,
                    seats: 1989,
                    permissions: vec![entitybase::RolePermissionSpec {
                        business_action_id: entitybase::BusinessActionId {
                            module_tag: privateentity::MODULE_TAG.to_vec(),
                            action_code: u32::from(privateentity::pallet::ACTION_GOVERNANCE),
                        },
                        operation: RolePermissionOperation::Vote,
                    }],
                    assignments: vec![entitybase::InstitutionAssignmentTarget {
                        person_cid: foundation_person.to_vec(),
                        term_start: 0,
                        term_end: 0,
                        assignment_source:
                            entitybase::InstitutionAssignmentSource::InstitutionGovernance,
                        assignment_source_ref: b"proposal-9002".to_vec(),
                        assignment_status: entitybase::InstitutionAssignmentStatus::Active,
                    }],
                }],
                assignment_changes: vec![],
                legal_representative_change: None,
                result_source_ref: b"proposal-9002".to_vec(),
            }
        ));
        let foundation_dynamic_code: privateentity::RoleCodeOf = foundation_dynamic_code
            .try_into()
            .expect("foundation dynamic role code fits");
        assert!(privateentity::InstitutionRoles::<Runtime>::contains_key(
            &foundation_cid,
            foundation_dynamic_code
        ));
    });
}

/// 参众两院按实际任职名单人数校验法定区间。
#[test]
fn national_member_body_first_composition_and_permanent_range_are_enforced() {
    check_legislative_assignment_range(*b"NSN\0", 105, 120, 155);
    check_legislative_assignment_range(*b"NRP\0", 305, 330, 355);
}

fn check_legislative_assignment_range(code: [u8; 4], min: u32, interior: u32, max: u32) {
    new_test_ext().execute_with(|| {
        let spec = entitybase::roles::member_composition_specs()
            .into_iter()
            .find(|spec| spec.institution.code == code)
            .expect("legislative body must be in the shared catalogue");
        assert_eq!((spec.min_members, spec.max_members), (min, max));
        let cid_number: publicentity::pallet::CidNumberOf<Runtime> = spec
            .institution
            .cid_number
            .as_bytes()
            .to_vec()
            .try_into()
            .expect("member body CID fits");
        let members = |count: u32| {
            (0..count)
                .map(|index| {
                    let mut raw = [0u8; 32];
                    raw[..4].copy_from_slice(&index.to_le_bytes());
                    AccountId::new(raw)
                })
                .collect::<Vec<_>>()
        };
        let result = |accounts: Vec<AccountId>| entitybase::InstitutionGovernanceResult {
            institution_code: spec.institution.code,
            cid_number: spec.institution.cid_number.as_bytes().to_vec(),
            proposal_id: 1,
            role_mutations: vec![],
            assignment_changes: vec![entitybase::InstitutionRoleAssignmentChange {
                role_code: spec.role_code.to_vec(),
                assignments: accounts
                    .into_iter()
                    .map(|account_id| entitybase::InstitutionAssignmentTarget {
                        person_cid: fixture_candidate(&account_id).to_vec(),
                        term_start: 0,
                        term_end: 0,
                        assignment_source: entitybase::InstitutionAssignmentSource::PopularElection,
                        assignment_source_ref: b"national-election".to_vec(),
                        assignment_status: entitybase::InstitutionAssignmentStatus::Active,
                    })
                    .collect(),
            }],
            legal_representative_change: None,
            result_source_ref: b"national-election".to_vec(),
        };

        let established_admins = members(spec.min_members);
        let member_role_code: publicentity::RoleCodeOf = spec
            .role_code
            .to_vec()
            .try_into()
            .expect("member role code fits");
        publicentity::InstitutionRoles::<Runtime>::insert(
            &cid_number,
            &member_role_code,
            entitybase::InstitutionRole {
                cid_number: cid_number.clone(),
                role_code: member_role_code.clone(),
                role_name: spec
                    .role_name
                    .to_vec()
                    .try_into()
                    .expect("member role name fits"),
                term_required: false,
                seats: spec.max_members,
                role_status: entitybase::InstitutionRoleStatus::Active,
            },
        );

        let incomplete = result(members(spec.min_members - 1));
        assert_noop!(
            publicentity::Pallet::<Runtime>::apply_institution_governance_result(incomplete),
            publicentity::Error::<Runtime>::RequiredMemberCountOutOfRange
        );
        assert_ok!(
            publicentity::Pallet::<Runtime>::apply_institution_governance_result(result(
                established_admins.clone(),
            ))
        );
        publicentity::InstitutionGovernanceThresholds::<Runtime>::insert(
            &cid_number,
            spec.min_members / 2 + 1,
        );
        let vote_plan = voteengine::VotePlanOf::<AccountId>::try_new(
            voteengine::BusinessActionId {
                module_tag: b"test".to_vec().try_into().expect("owner fits"),
                action_code: 0,
            },
            b"test".to_vec().try_into().expect("owner fits"),
            voteengine::AuthorizationSubject::Institution(voteengine::RoleSubject {
                cid_number: cid_number.clone(),
                role_code: member_role_code.clone(),
            }),
            vec![voteengine::AuthorizationSubject::Institution(
                voteengine::RoleSubject {
                    cid_number: cid_number.clone(),
                    role_code: member_role_code.clone(),
                },
            )],
            voteengine::VotingEngineKind::Internal,
            [0u8; 32],
        )
        .expect("valid singleton vote plan");
        let proposal_id = internalvote::Pallet::<Runtime>::do_create_institution_proposal(
            members(1)[0].clone(),
            spec.institution.code,
            spec.institution.cid_number.as_bytes().to_vec(),
            None,
            vec![spec.institution.cid_number.as_bytes().to_vec()],
            &vote_plan,
        )
        .expect("composed singleton can create internal proposal");
        assert_eq!(
            internalvote::InternalThresholdSnapshot::<Runtime>::get(proposal_id),
            Some(spec.min_members / 2 + 1)
        );

        let incomplete = result(members(spec.min_members - 1));
        assert_noop!(
            publicentity::Pallet::<Runtime>::apply_institution_governance_result(incomplete),
            publicentity::Error::<Runtime>::RequiredMemberCountOutOfRange
        );
        assert_eq!(
            publicentity::InstitutionRoleAssignments::<Runtime>::get(&cid_number, &member_role_code)
                .len() as u32,
            spec.min_members
        );
        for count in [interior, max] {
            assert_ok!(
                publicentity::Pallet::<Runtime>::apply_institution_governance_result(result(
                    members(count),
                ))
            );
            assert_eq!(
                publicentity::InstitutionRoleAssignments::<Runtime>::get(
                    &cid_number,
                    &member_role_code
                )
                .len() as u32,
                count
            );
        }
        let over_capacity = result(members(spec.max_members + 1));
        assert_noop!(
            publicentity::Pallet::<Runtime>::apply_institution_governance_result(over_capacity),
            publicentity::Error::<Runtime>::RequiredMemberCountOutOfRange
        );
        assert_eq!(
            publicentity::InstitutionRoleAssignments::<Runtime>::get(&cid_number, &member_role_code)
                .len() as u32,
            spec.max_members
        );
    });
}

/// 立法院、监察院及总统府可按既有治理规则完成首次岗位配置。 / The Legislative Yuan, the Supervisory Court and the Presidential Office can complete the first job allocation according to the existing governance rules.
#[test]
fn national_singletons_without_member_ranges_can_be_composed_once() {
    new_test_ext().execute_with(|| {
        for singleton in entitybase::institution::singleton_institutions()
            .into_iter()
            .filter(|item| {
                matches!(
                    item.code,
                    genesis::cid::code::NLG
                        | genesis::cid::code::NSP
                        | genesis::cid::code::PRS
                )
            })
        {
            let cid_number: publicentity::pallet::CidNumberOf<Runtime> = singleton
                .cid_number
                .as_bytes()
                .to_vec()
                .try_into()
                .expect("singleton CID fits");
            let admins = vec![AccountId::new([91u8; 32]), AccountId::new([92u8; 32])];
            let result = entitybase::InstitutionGovernanceResult {
                institution_code: singleton.code,
                cid_number: singleton.cid_number.as_bytes().to_vec(),
                proposal_id: 100,
                role_mutations: vec![entitybase::InstitutionRoleMutation::Create {
                    role_name: "运行期成员".as_bytes().to_vec(),
                    term_required: false,
                    seats: 1989,
                    permissions: vec![entitybase::RolePermissionSpec {
                        business_action_id: entitybase::BusinessActionId {
                            module_tag: publicentity::MODULE_TAG.to_vec(),
                            action_code: u32::from(publicentity::pallet::ACTION_GOVERNANCE),
                        },
                        operation: entitybase::RolePermissionOperation::Propose,
                    }],
                    assignments: admins
                        .iter()
                        .cloned()
                        .map(|account_id| entitybase::InstitutionAssignmentTarget {
                            person_cid: fixture_candidate(&account_id).to_vec(),
                            term_start: 0,
                            term_end: 0,
                            assignment_source:
                                entitybase::InstitutionAssignmentSource::NominationAppointment,
                            assignment_source_ref: b"first-composition".to_vec(),
                            assignment_status: entitybase::InstitutionAssignmentStatus::Active,
                        })
                        .collect(),
                }],
                assignment_changes: vec![],
                legal_representative_change: None,
                result_source_ref: b"first-composition".to_vec(),
            };

            assert_ok!(
                publicentity::Pallet::<Runtime>::apply_institution_governance_result(result)
            );
            assert_eq!(
                publicentity::InstitutionRoleAssignments::<Runtime>::iter_prefix(&cid_number)
                    .map(|(_, rows)| rows.len())
                    .sum::<usize>(),
                admins.len()
            );
            publicentity::InstitutionGovernanceThresholds::<Runtime>::insert(&cid_number, 2);
        }
    });
}

/// runtime 必须把选举结果路由到 publicentity，并在写入前拒绝固定岗位席位漂移。 / Runtime must route the election results to publicity and refuse to drift fixed positions before writing.
#[test]
fn runtime_governance_result_router_enforces_fixed_role_seats() {
    new_test_ext().execute_with(|| {
        let njd = genesis::cid::country::country_sf::COUNTRY_SF
            .iter()
            .find(|node| {
                genesis::cid::code::institution_code_from_cid_number(node.cid_number)
                    == Some(genesis::cid::code::NJD)
            })
            .expect("NJD genesis node exists");
        let result_source_ref = 700u64.encode();
        let njd_cid_number: publicentity::pallet::CidNumberOf<Runtime> = njd
            .cid_number
            .as_bytes()
            .to_vec()
            .try_into()
            .expect("NJD cid fits");
        let njd_admins = fixture_seat_wallets(njd.cid_number).into_iter().map(AccountId::new).collect::<Vec<_>>();
        let mut offset = 0;
        for role in entitybase::roles::fixed_role_specs(genesis::cid::code::NJD) {
            if role.role_code == b"LR" { continue; }
            let end = offset + role.seats as usize;
            fixture_public_role_people(&njd_cid_number, role.role_code, &njd_admins[offset..end]);
            offset = end;
        }
        let result = |accounts: Vec<AccountId>| {
            let assignments = accounts
                .into_iter()
                .map(|account_id| entitybase::InstitutionAssignmentTarget {
                    person_cid: fixture_candidate(&account_id).to_vec(),
                    term_start: 0,
                    term_end: 0,
                    assignment_source:
                        entitybase::InstitutionAssignmentSource::MutualElection,
                    assignment_source_ref: result_source_ref.clone(),
                    assignment_status: entitybase::InstitutionAssignmentStatus::Active,
                })
                .collect();
            entitybase::InstitutionGovernanceResult {
                institution_code: genesis::cid::code::NJD,
                cid_number: njd.cid_number.as_bytes().to_vec(),
                proposal_id: 700,
                role_mutations: vec![],
                assignment_changes: vec![
                    entitybase::InstitutionRoleAssignmentChange {
                        role_code:
                            entitybase::roles::ROLE_CODE_CONSTITUTION_GUARD
                                .to_vec(),
                        assignments,
                    },
                ],
                legal_representative_change: None,
                result_source_ref: result_source_ref.clone(),
            }
        };

        let mut role_change = result(vec![]);
        role_change.role_mutations = vec![entitybase::InstitutionRoleMutation::Rename {
            role_code: entitybase::roles::ROLE_CODE_CONSTITUTION_GUARD.to_vec(),
            role_name: "修改固定岗位".as_bytes().to_vec(),
        }];
        assert_noop!(
            <RuntimeInstitutionGovernanceResultHandler as entitybase::InstitutionGovernanceResultHandler>::apply_institution_governance_result(
                role_change
            ),
            publicentity::Error::<Runtime>::FixedRoleDefinitionImmutable
        );

        assert_noop!(
            <RuntimeInstitutionGovernanceResultHandler as entitybase::InstitutionGovernanceResultHandler>::apply_institution_governance_result(
                result(vec![njd_admins[0].clone()])
            ),
            publicentity::Error::<Runtime>::FixedRoleSeatsMismatch
        );

        let mut replacement = njd_admins
            .iter()
            .take(entitybase::roles::NJD_CONSTITUTION_GUARD_SEATS as usize)
            .cloned()
            .collect::<Vec<_>>();
        replacement.rotate_left(1);
        assert_ok!(
            <RuntimeInstitutionGovernanceResultHandler as entitybase::InstitutionGovernanceResultHandler>::apply_institution_governance_result(
                result(replacement.clone())
            )
        );

        let role_code: publicentity::RoleCodeOf = entitybase::roles::ROLE_CODE_CONSTITUTION_GUARD
            .to_vec()
            .try_into()
            .expect("NJD role code fits");
        let stored = publicentity::InstitutionRoleAssignments::<Runtime>::get(
            njd_cid_number.clone(),
            role_code,
        );
        assert_eq!(
            stored
                .into_iter()
                .map(|assignment| identity::Pallet::<Runtime>::person_account(&assignment.person_cid).unwrap())
                .collect::<Vec<_>>(),
            replacement
        );
        assert_eq!(
            publicentity::InstitutionGovernanceThresholds::<Runtime>::get(njd_cid_number),
            Some(genesis::core_const::NJD_INTERNAL_THRESHOLD)
        );
    });
}

#[test]
fn runtime_fixed_system_administrator_is_read_only_for_existing_registries() {
    new_test_ext().execute_with(|| {
        use crate::apis::runtime_decl_for_institution_api::InstitutionApi;
        let city = test_cid_number(b"NX013-CREGN-937676656-2026");
        let (_, _, federal, _) = setup_frg_citizen_identity_admin();
        for cid in [city.to_vec(), federal.to_vec()] {
            let role =
                <Runtime as InstitutionApi<Block>>::system_administrator(cid.clone()).unwrap();
            assert_eq!(role.cid_number, cid);
            assert_eq!(role.role_code, b"SYSTEM_ADINISTRATOR");
            assert_eq!(role.seats, crate::configs::MaxSnapshotVoters::get());
        }
        assert!(
            <Runtime as InstitutionApi<Block>>::system_administrator(b"unknown".to_vec()).is_none()
        );
    });
}

mod appointments {
    // 任免与授权范围 / Appointments and jurisdiction

    use super::*;

    /// 拒绝单独解除现任法定代表人，保留三项公开资料及对应任职。 / Reject clearing an incumbent representative and preserve all public identity fields and the appointment.
    #[test]
    fn institution_governance_rejects_clearing_legal_representative_atomically() {
        new_test_ext().execute_with(|| {
            let cid_number = COUNTRY_CB[0].cid_number.as_bytes().to_vec();
            let institution_code =
                genesis::cid::code::institution_code_from_cid_number(COUNTRY_CB[0].cid_number)
                    .expect("COUNTRY_CB CID must contain institution code");
            let cid: publicentity::CidNumberOf<Runtime> =
                cid_number.clone().try_into().expect("CID fits");
            let representative_account_id =
                AccountId::new(fixture_seat_wallets(COUNTRY_CB[0].cid_number)[0]);
            let person_cid = fixture_candidate(&representative_account_id);
            fixture_public_role_people(
                &cid,
                entitybase::roles::ROLE_CODE_COMMITTEE_MEMBER,
                &fixture_seat_wallets(COUNTRY_CB[0].cid_number)
                    .iter()
                    .copied()
                    .map(AccountId::new)
                    .collect::<Vec<_>>(),
            );
            let result =
                |legal_representative_change, assignments| entitybase::InstitutionGovernanceResult {
                    institution_code,
                    cid_number: cid_number.clone(),
                    proposal_id: 2,
                    role_mutations: vec![],
                    assignment_changes: vec![entitybase::InstitutionRoleAssignmentChange {
                        role_code: entitybase::roles::ROLE_CODE_LEGAL_REPRESENTATIVE.to_vec(),
                        assignments,
                    }],
                    legal_representative_change,
                    result_source_ref: b"legal-representative-governance".to_vec(),
                };
            fixture_public_role_people(
                &cid,
                entitybase::roles::ROLE_CODE_LEGAL_REPRESENTATIVE,
                &[representative_account_id],
            );
            publicentity::Institutions::<Runtime>::mutate(&cid, |info| {
                info.as_mut().unwrap().legal_representative = Some(entitybase::LegalRepresentative {
                    family_name: "法定".as_bytes().to_vec().try_into().unwrap(),
                    given_name: "代表人".as_bytes().to_vec().try_into().unwrap(),
                    person_cid: person_cid.clone(),
                });
            });
            let stored =
                publicentity::Institutions::<Runtime>::get(&cid).expect("genesis institution exists");
            let stored_representative = stored
                .legal_representative
                .expect("legal representative should be stored");
            assert_eq!(stored_representative.person_cid, person_cid);

            let legal_role: publicentity::RoleCodeOf =
                entitybase::roles::ROLE_CODE_LEGAL_REPRESENTATIVE
                    .to_vec()
                    .try_into()
                    .unwrap();
            let original_assignments =
                publicentity::InstitutionRoleAssignments::<Runtime>::get(&cid, &legal_role);
            assert_eq!(original_assignments.len(), 1);
            assert_eq!(original_assignments[0].person_cid, person_cid);
            assert_noop!(
                publicentity::Pallet::<Runtime>::apply_institution_governance_result(result(
                    Some(entitybase::InstitutionLegalRepresentativeChange::Clear),
                    vec![],
                )),
                publicentity::Error::<Runtime>::RegistrationRoleChangeDenied
            );
            assert_eq!(
                publicentity::Institutions::<Runtime>::get(&cid)
                    .expect("genesis institution still exists")
                    .legal_representative,
                Some(stored_representative)
            );
            assert_eq!(
                publicentity::InstitutionRoleAssignments::<Runtime>::get(&cid, &legal_role),
                original_assignments
            );

            let second_account = AccountId::new(fixture_seat_wallets(COUNTRY_CB[0].cid_number)[1]);
            let second_assignment = entitybase::InstitutionAssignmentTarget {
                person_cid: fixture_candidate(&second_account).to_vec(),
                term_start: 0,
                term_end: 0,
                assignment_source: entitybase::InstitutionAssignmentSource::InstitutionGovernance,
                assignment_source_ref: b"legal-representative-governance".to_vec(),
                assignment_status: entitybase::InstitutionAssignmentStatus::Active,
            };
            assert_noop!(
                publicentity::Pallet::<Runtime>::apply_institution_governance_result(result(
                    Some(entitybase::InstitutionLegalRepresentativeChange::Set {
                        family_name: "重复法定".as_bytes().to_vec(),
                        given_name: "代表人".as_bytes().to_vec(),
                        person_cid: person_cid.to_vec(),
                    },),
                    vec![
                        entitybase::InstitutionAssignmentTarget {
                            person_cid: person_cid.to_vec(),
                            term_start: 0,
                            term_end: 0,
                            assignment_source:
                                entitybase::InstitutionAssignmentSource::InstitutionGovernance,
                            assignment_source_ref: b"legal-representative-governance".to_vec(),
                            assignment_status: entitybase::InstitutionAssignmentStatus::Active,
                        },
                        second_assignment,
                    ],
                )),
                publicentity::Error::<Runtime>::RegistrationRoleChangeDenied
            );
        });
    }

    #[test]
    fn presidential_office_initializes_both_roles_and_requires_distinct_role_approvals() {
        use entitybase::institution::presidential_office_cid;
        use entitybase::institution_governance::{
            appointment_message, appointment_review_hash, AppointmentRequest, InstitutionAppointment,
            RoleApproval,
        };
        use entitybase::roles::{ROLE_CODE_LEGAL_REPRESENTATIVE, ROLE_CODE_PRESIDENT};
        use entitybase::InstitutionRoleQuery;
        use sp_core::Pair as _;
        new_test_ext().execute_with(|| {
            let prs = test_cid_number(presidential_office_cid());
            let frg = test_cid_number(entitybase::institution::federal_registry_institution().cid_number.as_bytes());
            let cheng = test_cid_number(genesis::genesis::LEGAL_REPRESENTATIVE_CITIZEN_CID_NUMBER.as_bytes());
            // Establish the known permanent CID in this isolated fixture before adding qualifications.
            let pair = sp_core::sr25519::Pair::from_seed(&[96; 32]);
            let wallet = AccountId::new(pair.public().0);
            if let Some(previous) = identity::AccountIdByCid::<Runtime>::get(&cheng) {
                identity::CidByAccountId::<Runtime>::remove(previous);
            }
            identity::AccountIdByCid::<Runtime>::insert(&cheng, &wallet);
            identity::CidByAccountId::<Runtime>::insert(&wallet, &cheng);
            identity::CidRegistry::<Runtime>::insert(&cheng, identity::CidRecord {
                registrar_cid_number: Default::default(), commitment: [0; 32],
                residence_province_code: Default::default(), residence_city_code: Default::default(),
                status: identity::CidRecordStatus::Active, registered_at: 1, revoked_at: None,
            });
            assert_eq!(Identity::person_account(&cheng), Some(wallet.clone()));
            assert_ok!(PublicEntity::initialize_presidential_office());
            assert!(PublicEntity::institution_of(&prs).unwrap().legal_representative.is_none());

            assert_eq!(fixture_candidate(&wallet), cheng);
            assert_ok!(PublicEntity::initialize_presidential_office());
            assert_ok!(PublicEntity::initialize_presidential_office());
            assert!(PublicEntity::is_active_assignment(&prs, &wallet, ROLE_CODE_LEGAL_REPRESENTATIVE));
            assert!(PublicEntity::is_active_assignment(&prs, &wallet, ROLE_CODE_PRESIDENT));

            let change = InstitutionAppointment::Representative(entitybase::InstitutionLegalRepresentativeChange::Set {
                family_name:b"Cheng".to_vec(), given_name:b"Wei".to_vec(), person_cid:cheng.to_vec(),
            });
            let lr = publicentity::RoleCodeOf::try_from(ROLE_CODE_LEGAL_REPRESENTATIVE.to_vec()).unwrap();
            let reviewed = |change: &InstitutionAppointment| {
                let signers = PublicEntity::appointment_signers(&wallet, &frg, &prs, &lr, change).unwrap();
                appointment_review_hash(PublicEntity::appointment_state_hash(&frg, change).unwrap(), &prs, &signers)
            };
            publicentity::InstitutionRegistrarByCid::<Runtime>::remove(&frg);
            assert!(PublicEntity::appointment_signers(&wallet, &frg, &prs, &lr, &change).is_none());
            publicentity::InstitutionRegistrarByCid::<Runtime>::insert(&frg, &frg);
            let expected = reviewed(&change);
            let request = AppointmentRequest { change, expected, expires_at: u64::MAX };
            let proof = |role: &[u8]| RoleApproval {
                role: role.to_vec(), signer: wallet.clone(),
                signature: pair.sign(&appointment_message(&System::block_hash(0), &frg, &request, role, &cheng)).0.to_vec(),
            };
            let representative = proof(ROLE_CODE_LEGAL_REPRESENTATIVE);
            let president = proof(ROLE_CODE_PRESIDENT);
            let submit = |approvals| PublicEntity::appoint_institution(
                RuntimeOrigin::signed(wallet.clone()), frg.clone(), prs.clone(), lr.clone(), request.clone(), approvals,
            );
            assert_noop!(submit(vec![representative.clone()]), publicentity::Error::<Runtime>::PermissionDenied);
            assert_noop!(submit(vec![representative.clone(), representative.clone()]), publicentity::Error::<Runtime>::PermissionDenied);
            assert_ok!(submit(vec![representative.clone(), president.clone()]));
            assert!(PublicEntity::is_active_assignment(&frg, &wallet, ROLE_CODE_LEGAL_REPRESENTATIVE));
            assert_noop!(submit(vec![representative, president]), publicentity::Error::<Runtime>::StaleRegistrationState);
            // 从联邦局无法达到联署门槛的状态验证既有总统府任免的启动链。
            use entitybase::appointments::{system_appointment_message, CommissionerAppointment, SystemAppointment, SystemAppointmentRequest};
            use entitybase::configuration::GovernanceMode;
            use entitybase::roles::{ROLE_CODE_FEDERAL_REGISTRY_COMMISSIONER, ROLE_CODE_SYSTEM_ADMINISTRATOR};
            let administrators: Vec<_> = (60..64).map(|index| sp_core::sr25519::Pair::from_seed(&[index; 32])).collect();
            let admin_wallets: Vec<_> = administrators.iter().map(|key| AccountId::new(key.public().0)).collect();
            let admin_people: Vec<_> = admin_wallets.iter().map(fixture_candidate).collect();
            let mode = GovernanceMode::AllAdministrators;
            let admin_role = publicentity::RoleCodeOf::truncate_from(ROLE_CODE_SYSTEM_ADMINISTRATOR.to_vec());
            let commissioner = SystemAppointment::RegistryCommissioners(vec![CommissionerAppointment {
                person: admin_people[0].to_vec(), term_start: 0, term_end: 0,
            }]);
            let before = SystemAppointmentRequest { change: commissioner.clone(),
                expected: crate::Manage::governance_state(&frg).unwrap().hash, expires_at: u64::MAX };
            assert_noop!(crate::Manage::all_administrators(RuntimeOrigin::signed(admin_wallets[0].clone()),
                frg.clone(), admin_role.clone(), before, vec![]), ::manage::Error::<Runtime>::InvalidApprovals);
            for person in &admin_people {
                let change = InstitutionAppointment::Administrator { previous: None, person: Some(person.to_vec()) };
                let expected = reviewed(&change);
                let request = AppointmentRequest { change, expected, expires_at: u64::MAX };
                let approvals = [ROLE_CODE_LEGAL_REPRESENTATIVE, ROLE_CODE_PRESIDENT].into_iter().map(|role| RoleApproval {
                    role: role.to_vec(), signer: wallet.clone(),
                    signature: pair.sign(&appointment_message(&System::block_hash(0), &frg, &request, role, &cheng)).0.to_vec(),
                }).collect();
                assert_ok!(PublicEntity::appoint_institution(RuntimeOrigin::signed(wallet.clone()),
                    frg.clone(), prs.clone(), lr.clone(), request, approvals));
            }
            let state = crate::Manage::governance_state(&frg).unwrap();
            let request = SystemAppointmentRequest { change: commissioner, expected: state.hash, expires_at: u64::MAX };
            let approvals = (0..4).map(|index| {
                let signer = state.signers.iter().find(|signer|
                    signer.role == ROLE_CODE_SYSTEM_ADMINISTRATOR && signer.person == admin_people[index].as_slice()).unwrap();
                RoleApproval { role: signer.role.clone(), signer: admin_wallets[index].clone(),
                    signature: administrators[index].sign(&system_appointment_message(&System::block_hash(0), mode, &frg, &request, signer)).0.to_vec() }
            }).collect();
            assert_ok!(crate::Manage::all_administrators(RuntimeOrigin::signed(admin_wallets[0].clone()),
                frg.clone(), admin_role, request, approvals));
            assert!(PublicEntity::is_active_assignment(&frg, &admin_wallets[0], ROLE_CODE_FEDERAL_REGISTRY_COMMISSIONER));

            let municipality = test_cid_number(b"NX013-CREGN-937676656-2026");
            publicentity::InstitutionRegistrarByCid::<Runtime>::insert(&municipality, &frg);
            let administrator_change = InstitutionAppointment::Administrator { previous: None, person: Some(cheng.to_vec()) };
            assert!(PublicEntity::appointment_signers(&wallet, &municipality, &prs, &lr, &administrator_change).is_none());
            let city_code = "NX013CGOV0000000012026";
            let checksum = genesis::cid::number::checksum_char_m1(city_code, false);
            let government = test_cid_number(format!("NX013-CGOV{checksum}-000000001-2026").as_bytes());
            let mut record = publicentity::Institutions::<Runtime>::get(&municipality).unwrap();
            record.institution_code = *b"CGOV";
            publicentity::Institutions::<Runtime>::insert(&government, record);
            assert!(PublicEntity::appointment_signers(&wallet, &government, &prs, &lr, &administrator_change).is_none());
            publicentity::InstitutionRegistrarByCid::<Runtime>::insert(&government, &municipality);
            assert!(PublicEntity::appointment_signers(&wallet, &government, &prs, &lr, &administrator_change).is_none());
            publicentity::InstitutionRegistrarByCid::<Runtime>::insert(&government, &frg);
            assert!(PublicEntity::appointment_signers(&wallet, &government, &prs, &lr, &administrator_change).is_none());
            let town_code = "NX013TGOV0000000012026";
            let checksum = genesis::cid::number::checksum_char_m1(town_code, false);
            let town = test_cid_number(format!("NX013-TGOV{checksum}-000000001-2026").as_bytes());
            let mut town_record = publicentity::Institutions::<Runtime>::get(&government).unwrap();
            town_record.institution_code = *b"TGOV";
            publicentity::Institutions::<Runtime>::insert(&town, town_record);
            publicentity::InstitutionRegistrarByCid::<Runtime>::insert(&town, &frg);
            assert!(PublicEntity::appointment_signers(&wallet, &town, &prs, &lr, &administrator_change).is_none());
            for target in [&municipality, &government, &town, &prs] {
                assert!(PublicEntity::presidential_configuration_review(&wallet, target, &prs, &lr).is_none());
            }

            use entitybase::institution_governance::{GovernmentOfficeAction, GovernmentOfficeChange};
            let office = |role: &[u8]| InstitutionAppointment::GovernmentOffice {
                change: GovernmentOfficeChange {
                    role: role.to_vec(), previous: None,
                    member: Some(CommissionerAppointment { person: cheng.to_vec(), term_start: 0, term_end: 0 }),
                },
                action: GovernmentOfficeAction::Apply,
            };
            let federal_institution = |code| {
                let entry = genesis::cid::country::country_zf::COUNTRY_ZF.iter().find(|entry| {
                    genesis::cid::code::institution_code_from_cid_number(entry.cid_number) == Some(code)
                }).unwrap();
                test_cid_number(entry.cid_number.as_bytes())
            };
            let bureau = federal_institution(*b"FIB\0");
            let minister = federal_institution(*b"MFA\0");
            publicentity::InstitutionRegistrarByCid::<Runtime>::remove(&bureau);
            assert!(PublicEntity::presidential_configuration_review(&wallet, &bureau, &prs, &lr).is_none());
            publicentity::InstitutionRegistrarByCid::<Runtime>::insert(&bureau, &municipality);
            assert!(PublicEntity::presidential_configuration_review(&wallet, &bureau, &prs, &lr).is_none());
            publicentity::InstitutionRegistrarByCid::<Runtime>::insert(&bureau, &frg);
            publicentity::InstitutionRegistrarByCid::<Runtime>::insert(&minister, &frg);
            assert!(PublicEntity::presidential_configuration_review(&wallet, &bureau, &prs, &lr).is_some());
            assert!(PublicEntity::appointment_signers(&wallet, &minister, &prs, &lr, &office(b"SECRETARY")).is_none());
            assert!(PublicEntity::appointment_signers(&wallet, &bureau, &prs, &lr, &office(b"ACCOUNT_ADMINISTRATOR")).is_none());
            let director = publicentity::RoleCodeOf::try_from(entitybase::roles::ROLE_CODE_BUREAU_DIRECTOR.to_vec()).unwrap();
            let secretary = publicentity::RoleCodeOf::try_from(b"SECRETARY".to_vec()).unwrap();
            assert!(PublicEntity::government_office_can_lookup(&wallet, &bureau, &prs, &lr, &director, GovernmentOfficeAction::Apply));
            assert!(!PublicEntity::government_office_can_lookup(&wallet, &bureau, &frg, &lr, &director, GovernmentOfficeAction::Apply));
            assert!(!PublicEntity::government_office_can_lookup(&wallet, &bureau, &prs, &secretary, &director, GovernmentOfficeAction::Apply));
            assert!(!PublicEntity::government_office_can_lookup(&wallet, &bureau, &prs, &lr, &director, GovernmentOfficeAction::Nominate));
            assert!(!PublicEntity::government_office_can_lookup(&wallet, &minister, &prs, &lr, &secretary, GovernmentOfficeAction::Apply));
            let office_change = office(entitybase::roles::ROLE_CODE_BUREAU_DIRECTOR);
            let signers = PublicEntity::appointment_signers(&wallet, &bureau, &prs, &lr, &office_change).unwrap();
            let expected = appointment_review_hash(
                PublicEntity::appointment_state_hash(&bureau, &office_change).unwrap(), &prs, &signers,
            );
            let appointment = AppointmentRequest { change: office_change, expected, expires_at: u64::MAX };
            let approvals = [ROLE_CODE_LEGAL_REPRESENTATIVE, ROLE_CODE_PRESIDENT].map(|role| RoleApproval {
                role: role.to_vec(), signer: wallet.clone(),
                signature: pair.sign(&appointment_message(&System::block_hash(0), &bureau, &appointment, role, &cheng)).0.to_vec(),
            });
            let submit = |approvals| PublicEntity::appoint_institution(
                RuntimeOrigin::signed(wallet.clone()), bureau.clone(), prs.clone(), lr.clone(), appointment.clone(), approvals,
            );
            assert_noop!(submit(approvals[..1].to_vec()), publicentity::Error::<Runtime>::PermissionDenied);
            assert_ok!(submit(approvals.to_vec()));
            assert!(PublicEntity::is_active_assignment(&bureau, &wallet, entitybase::roles::ROLE_CODE_BUREAU_DIRECTOR));

            use entitybase::configuration::{ConfigurationRequest, InstitutionConfiguration};
            use entitybase::institution_governance::RolePermissionSpec;
            use entitybase::{InstitutionRoleMutation, RolePermissionOperation};
            let review = PublicEntity::presidential_configuration_review(&wallet, &frg, &prs, &lr).unwrap();
            let create = ConfigurationRequest {
                expected: review.hash,
                expires_at: u64::MAX,
                change: InstitutionConfiguration {
                    role_mutations: vec![InstitutionRoleMutation::Create {
                        role_name: b"Payment operator".to_vec(),
                        term_required: false,
                        seats: 2,
                        permissions: vec![RolePermissionSpec {
                            business_action_id: entitybase::BusinessActionId {
                                module_tag: entitybase::business_action::MODULE_CITIZENPAY.to_vec(),
                                action_code: entitybase::business_action::ACTION_CITIZENPAY_OPERATE,
                            },
                            operation: RolePermissionOperation::Propose,
                        }],
                        assignments: vec![],
                    }],
                    assignment_changes: vec![],
                    policy: None,
                },
            };
            let sign_configuration = |request: &ConfigurationRequest| {
                review.signers.iter().map(|signer| RoleApproval {
                    role: signer.role.clone(),
                    signer: wallet.clone(),
                    signature: pair.sign(&publicentity::prs::presidential_configuration_message(
                        &System::block_hash(0), &frg, request, signer,
                    )).0.to_vec(),
                }).collect::<Vec<_>>()
            };
            let configure = |request, approvals| PublicEntity::presidential_institution(
                RuntimeOrigin::signed(wallet.clone()), frg.clone(), lr.clone(), request, approvals,
            );
            let approvals = sign_configuration(&create);
            assert_noop!(
                configure(create.clone(), approvals[..1].to_vec()),
                publicentity::Error::<Runtime>::PermissionDenied
            );
            assert_noop!(
                configure(create.clone(), vec![approvals[0].clone(); 2]),
                publicentity::Error::<Runtime>::PermissionDenied
            );
            let mut forbidden = create.clone();
            forbidden.change.policy = Some(entitybase::InstitutionPolicyAction {
                permission_changes: vec![], threshold: Some(2),
            });
            assert_noop!(
                configure(forbidden.clone(), sign_configuration(&forbidden)),
                publicentity::Error::<Runtime>::InstitutionPolicyDenied
            );
            let mut fixed = create.clone();
            fixed.change.role_mutations = vec![InstitutionRoleMutation::Delete {
                role_code: ROLE_CODE_LEGAL_REPRESENTATIVE.to_vec(),
            }];
            assert_noop!(
                configure(fixed.clone(), sign_configuration(&fixed)),
                publicentity::Error::<Runtime>::InstitutionPolicyDenied
            );
            assert_ok!(configure(create.clone(), approvals.clone()));
            assert!(publicentity::InstitutionRoles::<Runtime>::iter_prefix(&frg)
                .any(|(_, role)| role.role_name.as_slice() == b"Payment operator"));
            assert_noop!(
                configure(create, approvals),
                publicentity::Error::<Runtime>::StalePolicyState
            );


            let permission = entitybase::BusinessActionId {
                module_tag: entitybase::business_action::MODULE_CITIZENPAY.to_vec(),
                action_code: entitybase::business_action::ACTION_CITIZENPAY_ORGOUT,
            };
            use codec::Decode;
            for ordinal in [2, 3, 4] {
                assert!(InstitutionAppointment::decode(&mut [ordinal].as_slice()).is_err());
            }
            let role = entitybase::RoleSubject { cid_number: frg.to_vec(), role_code: ROLE_CODE_LEGAL_REPRESENTATIVE.to_vec() };
            assert!(!<PublicEntity as entitybase::InstitutionRoleAuthorizationQuery<AccountId>>::is_authorized(
                &wallet, &role, &permission, entitybase::RolePermissionOperation::Propose,
            ));

        });
    }

    #[test]
    fn presidential_office_uses_common_configuration_and_appointment_quorums() {
        use entitybase::configuration::{configuration_message, ConfigurationRequest, InstitutionConfiguration, RoleApproval};
        use entitybase::institution::presidential_office_cid;
        use entitybase::appointments::{system_appointment_message, SystemAppointment, SystemAppointmentRequest};
        use entitybase::configuration::GovernanceMode;
        use entitybase::roles::{ROLE_CODE_LEGAL_REPRESENTATIVE, ROLE_CODE_SYSTEM_ADMINISTRATOR};
        use entitybase::{InstitutionLegalRepresentativeChange, InstitutionRoleMutation, RolePermissionOperation, RolePermissionSpec};
        use sp_core::Pair as _;

        new_test_ext().execute_with(|| {
            let office = test_cid_number(presidential_office_cid());
            let pairs = (101..=105).map(|seed| sp_core::sr25519::Pair::from_seed(&[seed; 32])).collect::<Vec<_>>();
            let wallets = pairs.iter().map(|pair| AccountId::new(pair.public().0)).collect::<Vec<_>>();
            let people = wallets.iter().map(fixture_candidate).collect::<Vec<_>>();
            fixture_public_role_people(&office, ROLE_CODE_LEGAL_REPRESENTATIVE, &wallets[..1]);
            fixture_public_role_people(&office, ROLE_CODE_SYSTEM_ADMINISTRATOR, &wallets[1..]);
            publicentity::Institutions::<Runtime>::mutate(&office, |record| {
                record.as_mut().unwrap().legal_representative = Some(entitybase::LegalRepresentative {
                    family_name: b"Fixture".to_vec().try_into().unwrap(),
                    given_name: b"Candidate".to_vec().try_into().unwrap(),
                    person_cid: people[0].clone(),
                });
            });
            let lr = publicentity::RoleCodeOf::try_from(ROLE_CODE_LEGAL_REPRESENTATIVE.to_vec()).unwrap();
            let admin = publicentity::RoleCodeOf::try_from(ROLE_CODE_SYSTEM_ADMINISTRATOR.to_vec()).unwrap();
            let state = PublicEntity::configuration_state(&office).unwrap();
            assert_eq!(state.signers.len(), 5);
            let change = InstitutionConfiguration {
                role_mutations: vec![InstitutionRoleMutation::Create {
                    role_name: b"Office operations".to_vec(),
                    term_required: false,
                    seats: 3,
                    permissions: vec![RolePermissionSpec {
                        business_action_id: entitybase::BusinessActionId {
                            module_tag: entitybase::business_action::MODULE_CITIZENPAY.to_vec(),
                            action_code: entitybase::business_action::ACTION_CITIZENPAY_OPERATE,
                        },
                        operation: RolePermissionOperation::Propose,
                    }],
                    assignments: vec![],
                }],
                assignment_changes: vec![],
                policy: None,
            };
            let request = ConfigurationRequest { change, expected: state.hash, expires_at: u64::MAX };
            let approve = |index: usize| {
                let signer = state.signers.iter().find(|signer| signer.person == people[index].as_slice()).unwrap();
                RoleApproval {
                    role: signer.role.clone(),
                    signer: wallets[index].clone(),
                    signature: pairs[index].sign(&configuration_message(&System::block_hash(0), &office, &request, signer)).0.to_vec(),
                }
            };
            let apply = |proofs| PublicEntity::configure_institution(
                RuntimeOrigin::signed(wallets[0].clone()), office.clone(), lr.clone(), request.clone(), proofs,
            );
            assert_noop!(apply(vec![approve(0), approve(1)]), publicentity::Error::<Runtime>::PermissionDenied);
            assert_ok!(apply(vec![approve(0), approve(1), approve(2)]));
            let request = |change| SystemAppointmentRequest {
                change,
                expected: crate::Manage::governance_state(&office).unwrap().hash,
                expires_at: u64::MAX,
            };
            let signed = |request: &SystemAppointmentRequest, mode, indices: &[usize]| -> Vec<_> {
                indices.iter().map(|&index| {
                    let signer = state.signers.iter().find(|entry| entry.person == people[index].as_slice()).unwrap();
                    RoleApproval { role: signer.role.clone(), signer: wallets[index].clone(),
                        signature: pairs[index].sign(&system_appointment_message(&System::block_hash(0), mode, &office, request, signer)).0.to_vec() }
                }).collect()
            };
            let accounts = request(SystemAppointment::AccountAdministrators(people[1..4].iter().map(|p| p.to_vec()).collect()));
            let majority = GovernanceMode::LrAdministrators;
            let assign = |proofs| crate::Manage::lr_administrators(RuntimeOrigin::signed(wallets[0].clone()), office.clone(), lr.clone(), accounts.clone(), proofs);
            assert_noop!(assign(signed(&accounts, majority, &[0, 1])), ::manage::Error::<Runtime>::InvalidApprovals);
            assert_noop!(assign(signed(&accounts, GovernanceMode::AllAdministrators, &[0, 1, 2])), ::manage::Error::<Runtime>::InvalidApprovals);
            assert_ok!(assign(signed(&accounts, majority, &[0, 1, 2])));
            assert_eq!(PublicEntity::account_administrator_roster(&office).len(), 3);
            assert_noop!(assign(signed(&accounts, majority, &[0, 1, 2])), ::manage::Error::<Runtime>::StaleAppointment);
            let clear = request(SystemAppointment::Representative(InstitutionLegalRepresentativeChange::Clear));
            let mode = GovernanceMode::AllAdministrators;
            let appoint = |proofs| crate::Manage::all_administrators(RuntimeOrigin::signed(wallets[1].clone()), office.clone(), admin.clone(), clear.clone(), proofs);
            assert_noop!(appoint(signed(&clear, mode, &[1, 2, 3])), ::manage::Error::<Runtime>::InvalidApprovals);
            assert_ok!(appoint(signed(&clear, mode, &[1, 2, 3, 4])));
            assert!(PublicEntity::institution_of(&office).unwrap().legal_representative.is_none());
        });
    }

    #[test]
    fn presidential_configuration_scale_and_digest_match_shared_gold() {
        use codec::{DecodeAll, Encode};
        use entitybase::configuration::{ConfigurationRequest, ConfigurationSigner, RoleApproval};
        let fixture: serde_json::Value = serde_json::from_str(include_str!("../../genesis/gold/call.json")).unwrap();
        let vector = &fixture["presidential_configuration_approval"];
        let bytes = |key: &str| hex::decode(vector[key].as_str().unwrap().trim_start_matches("0x")).unwrap();
        let (genesis, target, request, proof_signer) =
            <([u8; 32], Vec<u8>, ConfigurationRequest, ConfigurationSigner)>::decode_all(&mut bytes("expected_payload_hex").as_slice()).unwrap();
        assert_eq!(
            publicentity::prs::presidential_configuration_message(&genesis, &target, &request, &proof_signer).to_vec(),
            bytes("expected_digest_hex"),
        );
        let approvals = [b"LR".as_slice(), b"PRESIDENT".as_slice()].map(|role| RoleApproval {
            role: role.to_vec(), signer: AccountId::new([4; 32]), signature: vec![7; 64],
        });
        let call = RuntimeCall::PublicEntity(publicentity::Call::presidential_institution {
            cid_number: target.try_into().unwrap(),
            role_code: b"LR".to_vec().try_into().unwrap(),
            request,
            approvals: approvals.to_vec(),
        });
        assert_eq!(call.encode(), bytes("expected_call_data_hex"));
        let payer = AccountId::new([4; 32]);
        let fee = <RuntimeFeeRouter as onchain::CallFeeRoute<AccountId, RuntimeCall, Balance>>::fee_route(&payer, &call);
        assert_eq!(fee, genesis::core_const::FeeRoute::Onchain {
            fee_amount: genesis::core_const::calculate_onchain_fee(0),
            payer_account_id: payer,
            timing: genesis::core_const::FeeTiming::Outer,
        });
    }

    fn authorize_registration_payment(
        registration: &mut entitybase::registration::NewInstitutionRegistration, key: &sp_core::sr25519::Pair,
        registrar_wallet: &AccountId, cid: &[u8], registrar: &[u8], role: &[u8], private: bool,
    ) {
        use entitybase::{InstitutionMultisigQuery, registration::{RegistrationPayment, RegistrationPaymentIntent}};
        use sp_core::Pair as _;
        let wallet = key.public().0;
        let recipient = crate::configs::RuntimeInstitutionQuery::lookup_institution_account(
            registrar, genesis::accounts::RESERVED_NAME_PAY,
        ).unwrap();
        let recipient = *recipient.as_ref();
        let expires_at = Timestamp::get() / 1000 + 60;
        let (_, payload) = RegistrationPaymentIntent {
            genesis: System::block_hash(0).as_ref(), registrar_wallet: registrar_wallet.as_ref(),
            cid: core::str::from_utf8(cid).unwrap(), registrar: core::str::from_utf8(registrar).unwrap(),
            role, registration, wallet: &wallet, recipient: &recipient, private, expires_at,
        }.payload().unwrap();
        let digest = genesis::sign::signing_message(genesis::sign::OP_SIGN_ONSTATE_CONFIRM, &payload);
        registration.payment = Some(RegistrationPayment {
            wallet, recipient, expires_at, signature: key.sign(&digest).0.to_vec().try_into().unwrap(),
        });
    }

    #[test]
    fn federal_registration_and_protected_appointments_apply_their_own_signature_rules() {
        use entitybase::institution_governance::{
            appointment_review_hash, federal_registry_appointment_message, AppointmentRequest, InstitutionAppointment,
            NewInstitutionRegistration, RoleApproval,
        };
        use entitybase::roles::{ROLE_CODE_FEDERAL_REGISTRY_COMMISSIONER as OFFICER, ROLE_CODE_SYSTEM_ADMINISTRATOR as ADMIN};
        use entitybase::{InstitutionAssignmentSource, InstitutionAssignmentStatus, InstitutionAssignmentTarget, InstitutionRoleMutation};
        use sp_core::Pair as _;

        new_test_ext().execute_with(|| {
            publicentity::PublicRegistrationIndex::<Runtime>::mutate(|progress| progress.ready = true);
            publicentity::InstitutionNameIndex::<Runtime>::mutate(|progress| progress.ready = true);
            privateentity::InstitutionNameIndex::<Runtime>::mutate(|progress| progress.ready = true);
            let (officer, wallet, federal, officer_role) = setup_frg_citizen_identity_admin();
            publicentity::InstitutionGovernanceThresholds::<Runtime>::insert(&federal, 3);
            <crate::migrations::RemoveFederalRegistryGovernanceThreshold as frame_support::traits::OnRuntimeUpgrade>::on_runtime_upgrade();
            assert_eq!(publicentity::InstitutionGovernanceThresholds::<Runtime>::get(&federal), None);
            let pairs: Vec<_> = (100..105).map(|seed| sp_core::sr25519::Pair::from_seed(&[seed; 32])).collect();
            let wallets: Vec<_> = pairs.iter().map(|pair| AccountId::new(pair.public().0)).collect();
            let people: Vec<_> = wallets.iter().map(fixture_candidate).collect();
            fixture_public_role_people(&federal, OFFICER, &[wallet.clone(), wallets[1].clone(), wallets[2].clone()]);
            fixture_public_role_people(&federal, ADMIN, &[wallet.clone(), wallets[0].clone()]);

            let checksum = genesis::cid::number::checksum_char_m1("NX013CGOV0000000012026", false);
            let municipal = test_cid_number(format!("NX013-CGOV{checksum}-000000001-2026").as_bytes());
            let cid = test_cid_number(&real_cid_number("federal-school-registration", "GUN", "0"));
            let mut registration = NewInstitutionRegistration {
                trade_name: None,
                payment: None,
                names: core::array::from_fn(|_| b"Federal registration fixture".to_vec()),
                town_code: vec![],
                parent_cid: None,
                representative: entitybase::LegalRepresentative {
                    family_name: b"Li".to_vec(), given_name: b"Ming".to_vec(), person_cid: people[0].to_vec(),
                },
                initial: entitybase::registration::InitialInstitutionRoles {
                    system_administrators: vec![people[1].to_vec(), people[2].to_vec()],
                    account_administrators: people[..3].iter().map(|person| person.to_vec()).collect(),
                    roles: vec![InstitutionRoleMutation::Create {
                        role_name: b"Payment operator".to_vec(),
                        term_required: false,
                        seats: 2,
                        permissions: vec![entitybase::RolePermissionSpec {
                            business_action_id: entitybase::BusinessActionId {
                                module_tag: entitybase::business_action::MODULE_CITIZENPAY.to_vec(),
                                action_code: entitybase::business_action::ACTION_CITIZENPAY_OPERATE,
                            },
                            operation: entitybase::RolePermissionOperation::Propose,
                        }],
                        assignments: vec![],
                    }],
                },
            };
            let register = |payload| PublicEntity::register_institution(
                RuntimeOrigin::signed(wallet.clone()), cid.clone(), payload, federal.clone(), officer_role.clone(),
            );
            assert_noop!(PublicEntity::register_institution(RuntimeOrigin::signed(wallet.clone()),
                municipal, registration.clone(), federal.clone(), officer_role.clone()),
                publicentity::Error::<Runtime>::RegistryAuthorityDenied);
            for count in 0..2 {
                let mut invalid = registration.clone();
                invalid.initial.system_administrators.truncate(count);
                assert_noop!(register(invalid), publicentity::Error::<Runtime>::FixedRoleSeatsMismatch);
            }
            let mut duplicate = registration.clone();
            duplicate.initial.system_administrators = vec![people[1].to_vec(); 2];
            assert_noop!(register(duplicate), publicentity::Error::<Runtime>::DuplicateAssignment);
            let mut invalid = registration.clone();
            invalid.initial.account_administrators.truncate(2);
            assert_noop!(register(invalid), publicentity::Error::<Runtime>::FixedRoleSeatsMismatch);
            assert!(!publicentity::Institutions::<Runtime>::contains_key(&cid));
            assert!(!publicentity::InstitutionRegistrarByCid::<Runtime>::contains_key(&cid));
            let _ = Balances::deposit_creating(&wallets[0], 2_000_000 + EXISTENTIAL_DEPOSIT);
            authorize_registration_payment(&mut registration, &pairs[0], &wallet, &cid, &federal, &officer_role, false);
            let recipient = AccountId::new(registration.payment.as_ref().unwrap().recipient);
            let payer_before = Balances::free_balance(&wallets[0]);
            let recipient_before = Balances::free_balance(&recipient);
            let mut forged = registration.clone();
            forged.payment.as_mut().unwrap().signature[0] ^= 1;
            assert!(register(forged).is_err());
            assert_eq!(Balances::free_balance(&wallets[0]), payer_before);
            assert_eq!(Balances::free_balance(&recipient), recipient_before);
            assert_ok!(register(registration.clone()));
            assert_eq!(Balances::free_balance(&wallets[0]), payer_before - 1_001_000);
            assert_eq!(Balances::free_balance(&recipient), recipient_before + 1_000_000);
            registration.initial.system_administrators.clear();
            assert!(register(registration).is_err());
            assert_eq!(publicentity::InstitutionRegistrarByCid::<Runtime>::get(&cid), Some(federal.clone()));
            assert_eq!(PublicEntity::account_administrator_roster(&cid).len(), 3);
            assert!(publicentity::InstitutionRoles::<Runtime>::iter_prefix(&cid)
                .any(|(_, role)| role.role_name.as_slice() == b"Payment operator"));

            let changes = InstitutionAppointment::AccountAdministrators(
                people[2..5].iter().map(|person| InstitutionAssignmentTarget {
                    person_cid: person.to_vec(), term_start: 0, term_end: 0,
                    assignment_source: InstitutionAssignmentSource::Registry, assignment_source_ref: vec![],
                    assignment_status: InstitutionAssignmentStatus::Active,
                }).collect()
            );
            let signers = PublicEntity::appointment_signers(&wallet, &cid, &federal, &officer_role, &changes).unwrap();
            let expected = appointment_review_hash(
                PublicEntity::appointment_state_hash(&cid, &changes).unwrap(), &federal, &signers,
            );
            let request = AppointmentRequest { change: changes, expected, expires_at: u64::MAX };
            let sign = |who: &AccountId, role: &[u8], pair: &sp_core::sr25519::Pair| {
                let person = Identity::person_cid(who).unwrap();
                let digest = federal_registry_appointment_message(&System::block_hash(0), &cid, &request, role, &person);
                RoleApproval { role: role.to_vec(), signer: who.clone(), signature: pair.sign(&digest).0.to_vec() }
            };
            let first = sign(&wallet, OFFICER, &officer);
            let other = sign(&wallets[1], OFFICER, &pairs[1]);
            let third = sign(&wallets[2], OFFICER, &pairs[2]);
            let apply = |proofs| PublicEntity::appoint_institution(
                RuntimeOrigin::signed(wallet.clone()), cid.clone(), federal.clone(), officer_role.clone(), request.clone(), proofs,
            );
            assert_noop!(apply(vec![first.clone()]), publicentity::Error::<Runtime>::PermissionDenied);
            assert_noop!(apply(vec![first.clone(), other.clone()]), publicentity::Error::<Runtime>::PermissionDenied);
            assert_noop!(apply(vec![first.clone(), sign(&wallet, ADMIN, &officer)]), publicentity::Error::<Runtime>::PermissionDenied);
            assert_ok!(apply(vec![first, other, third]));
            assert_eq!(PublicEntity::account_administrator_roster(&cid).len(), 3);

            let other_registry = test_cid_number(b"NX013-CREGN-937676656-2026");
            publicentity::InstitutionRegistrarByCid::<Runtime>::insert(&cid, &other_registry);
            assert!(PublicEntity::appointment_signers(&wallet, &cid, &federal, &officer_role, &request.change).is_none());
        });
    }

    #[test]
    fn city_registry_approval_scale_and_digest_match_shared_gold() {
        use codec::DecodeAll;
        use entitybase::institution_governance::{AppointmentRequest, ConfigurationSigner, RegistryAppointmentAuthority};

        let fixture: serde_json::Value = serde_json::from_str(include_str!("../../genesis/gold/call.json")).unwrap();
        let vector = &fixture["city_registry_appointment_approval"];
        let bytes = |key: &str| hex::decode(vector[key].as_str().unwrap().trim_start_matches("0x")).unwrap();
        let (genesis, actor, target, request, signer) =
            <([u8; 32], Vec<u8>, Vec<u8>, AppointmentRequest, ConfigurationSigner)>::decode_all(
                &mut bytes("expected_payload_hex").as_slice(),
            ).unwrap();
        assert_eq!(
            RegistryAppointmentAuthority::City.message(&genesis, &actor, &target, &request, &signer.role, &signer.person).to_vec(),
            bytes("expected_digest_hex"),
        );
        let call = bytes("expected_call_data_hex");
        let decoded = RuntimeCall::decode_all(&mut call.as_slice()).unwrap();
        assert_eq!(decoded.encode(), call);
    }

    #[test]
    fn city_registry_registers_and_jointly_appoints_only_for_local_institutions() {
        use entitybase::institution_governance::{
            appointment_message, appointment_review_hash, AppointmentRequest, InstitutionAppointment,
            NewInstitutionRegistration, RegistryAppointmentAuthority, RoleApproval,
        };
        use entitybase::roles::{
            ROLE_CODE_CITY_REGISTRY_COMMISSIONER as OFFICER, ROLE_CODE_LEGAL_REPRESENTATIVE as LR,
            ROLE_CODE_SYSTEM_ADMINISTRATOR as ADMIN,
        };
        use entitybase::{InstitutionAssignmentSource, InstitutionAssignmentStatus, InstitutionAssignmentTarget};
        use sp_core::Pair as _;

        new_test_ext().execute_with(|| {
            publicentity::InstitutionNameIndex::<Runtime>::mutate(|index| index.ready = true);
            privateentity::InstitutionNameIndex::<Runtime>::mutate(|index| index.ready = true);
            let city = test_cid_number(b"NX013-CREGN-937676656-2026");
            let federal = test_cid_number(genesis::cid::country::country_zf::FEDERAL_REGISTRY_CID.as_bytes());
            publicentity::InstitutionRegistrarByCid::<Runtime>::insert(&city, &federal);
            let keys: Vec<_> = (131..136).map(|seed| sp_core::sr25519::Pair::from_seed(&[seed; 32])).collect();
            let wallets: Vec<_> = keys.iter().map(|key| AccountId::new(key.public().0)).collect();
            let people: Vec<_> = wallets.iter().map(fixture_candidate).collect();
            let officer_role = publicentity::RoleCodeOf::try_from(OFFICER.to_vec()).unwrap();
            publicentity::InstitutionRoles::<Runtime>::insert(&city, &officer_role, entitybase::InstitutionRole {
                cid_number: city.clone(), role_code: officer_role.clone(),
                role_name: entitybase::roles::CITY_REGISTRY_COMMISSIONER.role_name.as_bytes().to_vec().try_into().unwrap(),
                term_required: true, role_status: entitybase::InstitutionRoleStatus::Active, seats: 8,
            });
            fixture_public_role_people(&city, OFFICER, &wallets[..3]);
            publicentity::InstitutionRoleAssignments::<Runtime>::mutate(&city, &officer_role, |rows| {
                for row in rows.iter_mut() {
                    row.term_start = 1;
                    row.term_end = u32::MAX;
                }
            });
            fixture_public_role_people(&city, ADMIN, &[wallets[0].clone(), wallets[3].clone()]);

            fixture_public_role_people(&city, LR, &wallets[4..]);

            let make_cid = |scope: &str, kind: &str| {
                let check = genesis::cid::number::checksum_char_m1(&format!("{scope}{kind}0000000012026"), kind == "SFLP");
                test_cid_number(format!("{scope}-{kind}{check}-000000001-2026").as_bytes())
            };
            let public = make_cid("NX013", "CGOV");
            let private = make_cid("NX013", "SFLP");
            let outside = make_cid("NX014", "CGOV");
            let registration = |name: &[u8]| NewInstitutionRegistration {
                trade_name: None,
                payment: None,
                names: core::array::from_fn(|_| name.to_vec()), town_code: vec![], parent_cid: None,
                representative: entitybase::LegalRepresentative {
                    family_name: b"Li".to_vec(), given_name: b"Ming".to_vec(), person_cid: people[0].to_vec(),
                },
                initial: entitybase::registration::InitialInstitutionRoles {
                    system_administrators: vec![people[1].to_vec(), people[2].to_vec()],
                    account_administrators: people[..3].iter().map(|person| person.to_vec()).collect(),
                    roles: vec![],
                },
            };
            let register_public = |target, name: &[u8]| PublicEntity::register_institution(
                RuntimeOrigin::signed(wallets[0].clone()), target, registration(name), city.clone(), officer_role.clone(),
            );
            publicentity::InstitutionRegistrarByCid::<Runtime>::remove(&city);
            assert_noop!(register_public(public.clone(), b"Unowned registry"), publicentity::Error::<Runtime>::RegistryAuthorityDenied);
            publicentity::InstitutionRegistrarByCid::<Runtime>::insert(&city, &federal);
            assert!(register_public(outside.clone(), b"Outside city").is_err());
            assert!(!publicentity::Institutions::<Runtime>::contains_key(&outside));
            for admins in [vec![], vec![people[1].to_vec()], vec![people[1].to_vec(); 2]] {
                let mut invalid = registration(b"Invalid roster");
                invalid.initial.system_administrators = admins;
                assert!(PublicEntity::register_institution(RuntimeOrigin::signed(wallets[0].clone()),
                    public.clone(), invalid.clone(), city.clone(), officer_role.clone()).is_err());
                assert!(PrivateEntity::register_institution(RuntimeOrigin::signed(wallets[0].clone()),
                    private.clone(), invalid, city.clone(), officer_role.clone()).is_err());
                assert!(!publicentity::Institutions::<Runtime>::contains_key(&public));
                assert!(!privateentity::Institutions::<Runtime>::contains_key(&private));
            }
            assert_noop!(PublicEntity::register_institution(
                RuntimeOrigin::signed(wallets[3].clone()), outside.clone(), registration(b"Outside city"),
                city.clone(), publicentity::RoleCodeOf::truncate_from(ADMIN.to_vec()),
            ), publicentity::Error::<Runtime>::RegistryAuthorityDenied);
            publicentity::PublicRegistrationIndex::<Runtime>::mutate(|progress| progress.ready = true);
            let _ = Balances::deposit_creating(&wallets[0], 2_000_000 + EXISTENTIAL_DEPOSIT);
            let mut public_draft = registration(b"Municipal public institution");
            authorize_registration_payment(&mut public_draft, &keys[0], &wallets[4], &public, &city, LR, false);
            assert_ok!(PublicEntity::register_institution(
                RuntimeOrigin::signed(wallets[4].clone()), public.clone(), public_draft,
                city.clone(), publicentity::RoleCodeOf::truncate_from(LR.to_vec()),
            ));
            let checksum = genesis::cid::number::checksum_char_m1("NX013CGOV0000000022026", false);
            let occupied = test_cid_number(format!("NX013-CGOV{checksum}-000000002-2026").as_bytes());
            let mut duplicate = registration(b"Another independent name");
            authorize_registration_payment(&mut duplicate, &keys[0], &wallets[4], &occupied, &city, LR, false);
            let recipient = AccountId::new(duplicate.payment.as_ref().unwrap().recipient);
            let payer_before = Balances::free_balance(&wallets[0]);
            let recipient_before = Balances::free_balance(&recipient);
            let _ = Balances::deposit_creating(&wallets[0], 1_001_000);
            assert_noop!(PublicEntity::register_institution(
                RuntimeOrigin::signed(wallets[4].clone()), occupied.clone(), duplicate,
                city.clone(), publicentity::RoleCodeOf::truncate_from(LR.to_vec()),
            ), publicentity::Error::<Runtime>::PublicRegistrationAlreadyExists);
            assert_eq!(Balances::free_balance(&wallets[0]), payer_before + 1_001_000);
            assert_eq!(Balances::free_balance(&recipient), recipient_before);
            assert!(!publicentity::Institutions::<Runtime>::contains_key(&occupied));
            let private_keys: [_; 6] = core::array::from_fn(|index| sp_core::sr25519::Pair::from_seed(&[136 + index as u8; 32]));
            let private_wallets = private_keys.each_ref().map(|key| AccountId::new(key.public().0));
            let private_people = fixture_private_registration_people(&private_wallets);
            let admin_role = publicentity::RoleCodeOf::truncate_from(ADMIN.to_vec());
            for (index, (key, wallet)) in private_keys.iter().zip(&private_wallets).enumerate() {
                let serial = alloc::format!("{:09}", index + 1);
                let checksum = genesis::cid::number::checksum_char_m1(&alloc::format!("NX013SFLP{serial}2026"), true);
                let cid = test_cid_number(alloc::format!("NX013-SFLP{checksum}-{serial}-2026").as_bytes());
                let seats = |offset: usize, count: usize| (offset..offset + count)
                    .map(|seat| private_people[(index + seat) % private_people.len()].clone())
                    .collect::<Vec<_>>();
                let system = seats(1, 2);
                let accounts = seats(3, 3);
                let person = &private_people[index];
                let chain_name = identity::CandidateIdentityByCid::<Runtime>::get(person);
                let family = chain_name.as_ref().map_or(&[][..], |name| name.family_name.as_slice());
                let given = chain_name.as_ref().map_or(&[][..], |name| name.given_name.as_slice());
                let trade_name = alloc::format!("MunicipalFixture{index}");
                let trade = entitybase::institution_name::TradeName::unregistered(
                    entitybase::institution_name::TradeArea::City, trade_name.as_bytes(),
                ).unwrap();
                let mut private_draft = registration(trade_name.as_bytes());
                private_draft.names = trade.full_names(&cid).unwrap();
                private_draft.trade_name = Some(trade);
                private_draft.representative = entitybase::LegalRepresentative {
                    family_name: family.to_vec(), given_name: given.to_vec(), person_cid: person.to_vec(),
                };
                private_draft.initial.system_administrators = system.iter().map(|cid| cid.to_vec()).collect();
                private_draft.initial.account_administrators = accounts.iter().map(|cid| cid.to_vec()).collect();
                let _ = Balances::deposit_creating(wallet, 20_000 + EXISTENTIAL_DEPOSIT);
                authorize_registration_payment(&mut private_draft, key, &wallets[3], &cid, &city, ADMIN, true);
                let recipient = AccountId::new(private_draft.payment.as_ref().unwrap().recipient);
                let payer_before = Balances::free_balance(wallet);
                let recipient_before = Balances::free_balance(&recipient);
                assert_ok!(PrivateEntity::register_institution(
                    RuntimeOrigin::signed(wallets[3].clone()), cid.clone(), private_draft, city.clone(), admin_role.clone(),
                ));
                assert_eq!(Balances::free_balance(wallet), payer_before - 10_010);
                assert_eq!(Balances::free_balance(&recipient), recipient_before + 10_000);
                let representative = PrivateEntity::institution_of(&cid).unwrap().legal_representative.unwrap();
                assert_eq!(&representative.person_cid, person);
                assert_eq!(representative.family_name.as_slice(), family);
                assert_eq!(representative.given_name.as_slice(), given);
                let assignments = PrivateEntity::institution_role_assignments(&cid, &admin_role);
                assert_eq!(assignments.iter().map(|row| row.person_cid.clone()).collect::<Vec<_>>(), system);
                assert_eq!(PrivateEntity::account_administrator_roster(&cid).into_iter().map(|(cid, _)| cid).collect::<Vec<_>>(), accounts);
            }
            assert_eq!(PublicEntity::account_administrator_roster(&public).len(), 3);
            assert_eq!(PrivateEntity::account_administrator_roster(&private).len(), 3);
            assert_eq!(privateentity::InstitutionRegistrarByCid::<Runtime>::get(&private), Some(city.clone()));

            let proof = |target: &[u8], request: &AppointmentRequest, index: usize, role: &[u8]| RoleApproval {
                role: role.to_vec(), signer: wallets[index].clone(),
                signature: keys[index].sign(&RegistryAppointmentAuthority::City.message(
                    &System::block_hash(0), &city, target, request, role, &people[index],
                )).0.to_vec(),
            };
            let change = InstitutionAppointment::Administrator { previous: None, person: Some(people[4].to_vec()) };
            for (wallet, role) in [(3, ADMIN), (4, LR)] {
                let role = publicentity::RoleCodeOf::truncate_from(role.to_vec());
                assert!(PublicEntity::appointment_signers(&wallets[wallet], &public, &city, &role, &change).is_none());
            }
            let roster = PublicEntity::appointment_signers(&wallets[0], &public, &city, &officer_role, &change).unwrap();
            let expected = appointment_review_hash(
                PublicEntity::appointment_state_hash(&public, &change).unwrap(), &city, &roster,
            );
            let request = AppointmentRequest { change, expected, expires_at: u64::MAX };
            let submit = |approvals| PublicEntity::appoint_institution(
                RuntimeOrigin::signed(wallets[0].clone()), public.clone(), city.clone(), officer_role.clone(), request.clone(), approvals,
            );
            let officer = proof(&public, &request, 0, OFFICER);
            let admin = proof(&public, &request, 3, ADMIN);
            assert_noop!(submit(vec![]), publicentity::Error::<Runtime>::PermissionDenied);
            assert_noop!(submit(vec![officer.clone()]), publicentity::Error::<Runtime>::PermissionDenied);
            assert_noop!(submit(vec![officer.clone(), proof(&public, &request, 0, ADMIN)]),
                publicentity::Error::<Runtime>::PermissionDenied);
            let backup_key = sp_core::sr25519::Pair::from_seed(&[147; 32]);
            let backup = AccountId::new(backup_key.public().0);
            let other_backup = AccountId::new([148; 32]);
            identity::BackupAccountsByCid::<Runtime>::insert(&people[0], [backup.clone(), other_backup.clone()]);
            identity::CidByAccountId::<Runtime>::insert(&backup, &people[0]);
            identity::CidByAccountId::<Runtime>::insert(other_backup, &people[0]);
            assert_eq!(Identity::person_cid(&backup), Some(people[0].clone()));
            let backup_admin = RoleApproval {
                role: ADMIN.to_vec(),
                signer: backup,
                signature: backup_key.sign(&RegistryAppointmentAuthority::City.message(
                    &System::block_hash(0), &city, &public, &request, ADMIN, &people[0],
                )).0.to_vec(),
            };
            assert_noop!(submit(vec![officer.clone(), backup_admin]),
                publicentity::Error::<Runtime>::PermissionDenied);
            let mut wrong_domain = officer.clone();
            wrong_domain.signature = keys[0].sign(&appointment_message(
                &System::block_hash(0), &public, &request, OFFICER, &people[0],
            )).0.to_vec();
            assert_noop!(submit(vec![wrong_domain, admin.clone()]), publicentity::Error::<Runtime>::PermissionDenied);

            let old_rows = publicentity::InstitutionRoleAssignments::<Runtime>::get(&city, &officer_role);
            publicentity::InstitutionRoleAssignments::<Runtime>::mutate(&city, &officer_role, |rows| { rows.pop(); });
            assert_noop!(submit(vec![officer.clone(), admin.clone()]), publicentity::Error::<Runtime>::StaleRegistrationState);
            publicentity::InstitutionRoleAssignments::<Runtime>::insert(&city, &officer_role, old_rows);
            publicentity::InstitutionRegistrarByCid::<Runtime>::insert(&public, &federal);
            assert_noop!(submit(vec![officer.clone(), admin.clone()]), publicentity::Error::<Runtime>::RegistryAuthorityDenied);
            publicentity::InstitutionRegistrarByCid::<Runtime>::insert(&public, &city);
            assert_ok!(submit(vec![officer, admin]));

            publicentity::Institutions::<Runtime>::insert(&outside, PublicEntity::institution_of(&public).unwrap());
            publicentity::InstitutionRegistrarByCid::<Runtime>::insert(&outside, &city);
            assert!(PublicEntity::appointment_signers(&wallets[0], &outside, &city, &officer_role, &request.change).is_none());

            let change = InstitutionAppointment::AccountAdministrators(people[2..].iter().map(|person| InstitutionAssignmentTarget {
                person_cid: person.to_vec(), term_start: 0, term_end: 0,
                assignment_source: InstitutionAssignmentSource::Registry, assignment_source_ref: vec![],
                assignment_status: InstitutionAssignmentStatus::Active,
            }).collect());
            let roster = PrivateEntity::appointment_signers(&wallets[0], &private, &city, &officer_role, &change).unwrap();
            let expected = appointment_review_hash(
                PrivateEntity::appointment_state_hash(&private, &change).unwrap(), &city, &roster,
            );
            let request = AppointmentRequest { change, expected, expires_at: u64::MAX };
            let approvals = (0..3).map(|i| proof(&private, &request, i, OFFICER)).collect::<Vec<_>>();
            privateentity::ConfigurationRevision::<Runtime>::insert(&private, 1);
            assert_noop!(
                PrivateEntity::appoint_institution(
                    RuntimeOrigin::signed(wallets[0].clone()), private.clone(), city.clone(), officer_role.clone(), request.clone(), approvals.clone(),
                ), privateentity::Error::<Runtime>::StaleRegistrationState
            );
            privateentity::ConfigurationRevision::<Runtime>::remove(&private);
            assert_ok!(PrivateEntity::appoint_institution(
                RuntimeOrigin::signed(wallets[0].clone()), private.clone(), city.clone(), officer_role.clone(), request, approvals,
            ));
            let account_roster = PrivateEntity::account_administrator_roster(&private);
            assert_eq!(account_roster.len(), 3);
            assert!(account_roster.iter().any(|(person, _)| person == &people[4]));
            assert!(!account_roster.iter().any(|(person, _)| person == &people[0]));
        });
    }

    #[test]
    fn protected_appointments_use_commissioner_jurisdiction() {
        use entitybase::institution::federal_registry_institution;
        use entitybase::roles::{
            appointment_in_scope, ROLE_CODE_CITY_REGISTRY_COMMISSIONER, ROLE_CODE_SYSTEM_ADMINISTRATOR,
        };
        use entitybase::roles::{registry_role_in_scope, ROLE_CODE_FEDERAL_REGISTRY_COMMISSIONER};
        let frg = federal_registry_institution().cid_number.as_bytes();
        let city = b"NX013-CREGN-937676656-2026";
        assert!(registry_role_in_scope(
            frg,
            ROLE_CODE_FEDERAL_REGISTRY_COMMISSIONER,
            city,
            *b"CREG"
        ));
        assert!(!appointment_in_scope(
            frg,
            ROLE_CODE_FEDERAL_REGISTRY_COMMISSIONER,
            city,
            *b"CREG"
        ));
        assert!(!appointment_in_scope(
            frg,
            ROLE_CODE_SYSTEM_ADMINISTRATOR,
            city,
            *b"CREG"
        ));
        assert!(!appointment_in_scope(
            city,
            ROLE_CODE_CITY_REGISTRY_COMMISSIONER,
            city,
            *b"CREG"
        ));
        assert!(!appointment_in_scope(
            city,
            ROLE_CODE_CITY_REGISTRY_COMMISSIONER,
            frg,
            genesis::cid::code::FRG
        ));
    }

    #[test]
    fn reserve_rosters_require_their_own_governance_quorum_and_new_seat_ranges() {
        use entitybase::institution_governance::{
            appointment_message, appointment_review_hash, AppointmentRequest, InstitutionAppointment,
            RoleApproval,
        };
        use entitybase::roles::{
            ROLE_CODE_COMMITTEE_MEMBER, ROLE_CODE_DIRECTOR, ROLE_CODE_LEGAL_REPRESENTATIVE as LR,
            ROLE_CODE_SYSTEM_ADMINISTRATOR as ADMIN,
        };
        use entitybase::{InstitutionAssignmentSource, InstitutionAssignmentStatus, InstitutionAssignmentTarget};
        use sp_core::Pair as _;

        new_test_ext().execute_with(|| {
            let pairs: Vec<_> = (130..135).map(|seed| sp_core::sr25519::Pair::from_seed(&[seed; 32])).collect();
            let wallets: Vec<_> = pairs.iter().map(|pair| AccountId::new(pair.public().0)).collect();
            let representative = fixture_candidate(&wallets[0]);
            let people: Vec<_> = (150..170).map(|seed| fixture_candidate(&AccountId::new([seed; 32])).to_vec()).collect();
            let prb = &genesis::cid::country::country_ch::COUNTRY_CH[0];
            for (raw, target, minimum, maximum) in [
                (COUNTRY_CB[0].cid_number, ROLE_CODE_COMMITTEE_MEMBER, 15, 19),
                (COUNTRY_CB[1].cid_number, ROLE_CODE_COMMITTEE_MEMBER, 7, 9),
                (prb.cid_number, ROLE_CODE_DIRECTOR, 7, 9),
            ] {
                let cid = test_cid_number(raw.as_bytes());
                let target_role = publicentity::RoleCodeOf::truncate_from(target.to_vec());
                let lr = publicentity::RoleCodeOf::truncate_from(LR.to_vec());
                let admin = publicentity::RoleCodeOf::truncate_from(ADMIN.to_vec());
                fixture_public_role_people(&cid, LR, &wallets[..1]);
                fixture_public_role_people(&cid, ADMIN, &wallets[1..]);
                publicentity::Institutions::<Runtime>::mutate(&cid, |entry| {
                    entry.as_mut().unwrap().legal_representative = Some(entitybase::LegalRepresentative {
                        family_name: b"Li".to_vec().try_into().unwrap(),
                        given_name: b"Ming".to_vec().try_into().unwrap(),
                        person_cid: representative.clone(),
                    });
                });

                let request = |people, submitter: usize, role: &publicentity::RoleCodeOf| {
                    let change = InstitutionAppointment::ReserveMembers(people);
                    let signers = PublicEntity::appointment_signers(&wallets[submitter], &cid, &cid, role, &change).unwrap();
                    let expected = appointment_review_hash(
                        PublicEntity::appointment_state_hash(&cid, &change).unwrap(), &cid, &signers);
                    AppointmentRequest {change, expected, expires_at: u64::MAX}
                };
                let approvals = |request: &AppointmentRequest, indices: &[usize]| {
                    indices.iter().map(|&index| {
                        let role = if index == 0 { LR } else { ADMIN };
                        let person = Identity::person_cid(&wallets[index]).unwrap();
                        let digest = appointment_message(&System::block_hash(0), &cid, request, role, &person);
                        RoleApproval {role: role.to_vec(), signer: wallets[index].clone(),
                            signature: pairs[index].sign(&digest).0.to_vec()}
                    }).collect::<Vec<_>>()
                };
                let apply = |request: &AppointmentRequest, signers: &[usize]| {
                    let index = signers[0];
                    PublicEntity::appoint_institution(
                        RuntimeOrigin::signed(wallets[index].clone()), cid.clone(), cid.clone(),
                        if index == 0 {lr.clone()} else {admin.clone()},
                        request.clone(), approvals(request, signers))
                };

                let accepted = request(people[..minimum].to_vec(), 0, &lr);
                assert_noop!(apply(&accepted, &[0, 1]), publicentity::Error::<Runtime>::PermissionDenied);
                assert_noop!(apply(&request(people[..minimum - 1].to_vec(), 0, &lr), &[0, 1, 2]),
                    publicentity::Error::<Runtime>::FixedRoleSeatsMismatch);
                assert_noop!(apply(&request(people[..maximum + 1].to_vec(), 0, &lr), &[0, 1, 2]),
                    publicentity::Error::<Runtime>::FixedRoleSeatsMismatch);
                let mut duplicate = people[..minimum].to_vec();
                duplicate[1] = duplicate[0].clone();
                assert_noop!(apply(&request(duplicate, 0, &lr), &[0, 1, 2]),
                    publicentity::Error::<Runtime>::DuplicateAssignment);

                let other = test_cid_number(COUNTRY_CB[2].cid_number.as_bytes());
                assert_noop!(PublicEntity::appoint_institution(
                    RuntimeOrigin::signed(wallets[0].clone()), cid.clone(), other, lr.clone(),
                    accepted.clone(), approvals(&accepted, &[0, 1, 2]),
                ), publicentity::Error::<Runtime>::RegistryAuthorityDenied);
                assert_ok!(apply(&accepted, &[0, 1, 2]));
                assert_eq!(publicentity::InstitutionRoleAssignments::<Runtime>::get(&cid, &target_role).len(), minimum);
                assert_noop!(apply(&accepted, &[0, 1, 2]), publicentity::Error::<Runtime>::StaleRegistrationState);

                let governance = entitybase::InstitutionGovernanceAction {
                    role_mutations: vec![],
                    assignment_changes: vec![entitybase::InstitutionRoleAssignmentChange {
                        role_code: target.to_vec(),
                        assignments: people[..minimum].iter().map(|person| InstitutionAssignmentTarget {
                            person_cid: person.clone(), term_start: 0, term_end: 0,
                            assignment_source: InstitutionAssignmentSource::InstitutionGovernance,
                            assignment_source_ref: vec![], assignment_status: InstitutionAssignmentStatus::Active,
                        }).collect(),
                    }],
                    legal_representative_change: None,
                };
                assert_noop!(PublicEntity::institution_governance(
                    RuntimeOrigin::signed(wallets[0].clone()), cid.clone(), governance.clone(),
                    cid.to_vec(), target_role.clone(),
                ), publicentity::Error::<Runtime>::InstitutionPolicyDenied);
                {
                    use codec::Encode;
                    use voteengine::{InternalVoteResultCallback, ProposalExecutionOutcome};
                    let id = 7;
                    let proposal = entitybase::InstitutionGovernanceProposal {
                        institution_code: publicentity::Institutions::<Runtime>::get(&cid).unwrap().institution_code,
                        cid_number: cid.to_vec(),
                        action: governance,
                    };
                    let mut data = publicentity::MODULE_TAG.to_vec();
                    data.push(publicentity::ACTION_GOVERNANCE);
                    proposal.encode_to(&mut data);
                    let data: frame_support::BoundedVec<_, <Runtime as voteengine::Config>::MaxProposalDataLen> = data.try_into().unwrap();
                    voteengine::ProposalData::<Runtime>::insert(id, data);
                    voteengine::CallbackExecutionScopes::<Runtime>::insert(id, ());
                    let root = sp_io::storage::root(sp_runtime::StateVersion::V1);
                    assert_eq!(publicentity::InternalVoteExecutor::<Runtime>::on_internal_vote_finalized(id, true),
                        Ok(ProposalExecutionOutcome::FatalFailed));
                    assert_eq!(sp_io::storage::root(sp_runtime::StateVersion::V1), root);
                    voteengine::CallbackExecutionScopes::<Runtime>::remove(id);
                    voteengine::ProposalData::<Runtime>::remove(id);
                }
                assert!(PublicEntity::appointment_signers(&wallets[0], &cid, &cid, &target_role, &accepted.change).is_none());

                publicentity::Institutions::<Runtime>::mutate(&cid, |entry| entry.as_mut().unwrap().legal_representative = None);
                let full = request(people[..maximum].to_vec(), 1, &admin);
                assert_noop!(apply(&full, &[1, 2, 3]), publicentity::Error::<Runtime>::PermissionDenied);
                assert_ok!(apply(&full, &[1, 2, 3, 4]));
                assert_eq!(publicentity::InstitutionRoleAssignments::<Runtime>::get(&cid, target_role).len(), maximum);
            }
        });
    }

    #[test]
    fn manage_appoints_both_registries_and_routes_private_roles() {
        use entitybase::appointments::{system_appointment_message, CommissionerAppointment, SystemAppointment, SystemAppointmentRequest};
        use entitybase::configuration::{GovernanceMode, RoleApproval};
        use entitybase::roles::{ROLE_CODE_CITY_REGISTRY_COMMISSIONER as CITY, ROLE_CODE_FEDERAL_REGISTRY_COMMISSIONER as FEDERAL, ROLE_CODE_LEGAL_REPRESENTATIVE as LR, ROLE_CODE_SYSTEM_ADMINISTRATOR as ADMIN};
        use sp_core::Pair as _;

        new_test_ext().execute_with(|| {
            let pairs: Vec<_> = (180..186).map(|seed| sp_core::sr25519::Pair::from_seed(&[seed; 32])).collect();
            let mut wallets: Vec<_> = pairs.iter().map(|pair| AccountId::new(pair.public().0)).collect();
            let pq_seed = [0xaf; 32];
            wallets[0] = AccountId::new(crate::mldsa::account_id(&crate::mldsa::public_key(&pq_seed)));
            let people: Vec<_> = wallets.iter().map(fixture_candidate).collect();
            let role = publicentity::RoleCodeOf::truncate_from(ADMIN.to_vec());
            let lr_role = publicentity::RoleCodeOf::truncate_from(LR.to_vec());
            let allocate = |cid: &publicentity::CidNumberOf<Runtime>, change, mode| {
                let state = crate::Manage::governance_state(cid).unwrap();
                let request = SystemAppointmentRequest { change, expected: state.hash, expires_at: u64::MAX };
                let indices: &[usize] = match mode {
                    GovernanceMode::LrAdministrators => &[5, 0, 1],
                    GovernanceMode::AllAdministrators => &[0, 1, 2, 3],
                };
                let proofs = indices.iter().map(|&i| {
                    let role = if i == 5 { LR } else { ADMIN };
                    let signer = state.signers.iter().find(|signer| signer.role == role && signer.person == people[i].as_slice()).unwrap();
                    let digest = system_appointment_message(&System::block_hash(0), mode, cid, &request, signer);
                    let signature = if i == 0 {
                        let (public, signature) = crate::mldsa::sign_with_public(&pq_seed, &digest).unwrap();
                        crate::mldsa::encode_pq_signature(&public, &signature)
                    } else {
                        pairs[i].sign(&digest).0.to_vec()
                    };
                    RoleApproval { role: role.to_vec(), signer: wallets[i].clone(), signature }
                }).collect();
                match mode {
                    GovernanceMode::LrAdministrators => crate::Manage::lr_administrators(
                        RuntimeOrigin::signed(wallets[5].clone()), cid.clone(), lr_role.clone(), request, proofs,
                    ),
                    GovernanceMode::AllAdministrators => crate::Manage::all_administrators(
                        RuntimeOrigin::signed(wallets[0].clone()), cid.clone(), role.clone(), request, proofs,
                    ),
                }
            };
            for (text, commissioner, term_start, term_end, mode) in [
                (genesis::cid::country::country_zf::FEDERAL_REGISTRY_CID, FEDERAL, 0, 0, GovernanceMode::LrAdministrators),
                ("NX013-CREGN-937676656-2026", CITY, 1, u32::MAX, GovernanceMode::AllAdministrators),
            ] {
                let cid = test_cid_number(text.as_bytes());
                fixture_public_role_people(&cid, ADMIN, &wallets[..4]);
                if mode == GovernanceMode::LrAdministrators {
                    fixture_public_role_people(&cid, LR, &wallets[5..]);
                    publicentity::Institutions::<Runtime>::mutate(&cid, |entry| {
                        entry.as_mut().unwrap().legal_representative = Some(entitybase::LegalRepresentative {
                            family_name: b"Li".to_vec().try_into().unwrap(),
                            given_name: b"Ming".to_vec().try_into().unwrap(),
                            person_cid: people[5].clone(),
                        });
                    });
                }
                let role_code = publicentity::RoleCodeOf::truncate_from(commissioner.to_vec());
                assert_ok!(allocate(&cid, SystemAppointment::RegistryCommissioners(vec![CommissionerAppointment {
                    person: people[4].to_vec(), term_start, term_end,
                }]), mode));
                assert_eq!(publicentity::InstitutionRoleAssignments::<Runtime>::get(&cid, &role_code)[0].person_cid, people[4]);
            }
            let candidate = test_cid_number(COUNTRY_CB[0].cid_number.as_bytes());
            fixture_public_role_people(&candidate, ADMIN, &wallets[..4]);
            assert_noop!(allocate(&candidate, SystemAppointment::RegistryCommissioners(vec![]), GovernanceMode::AllAdministrators), publicentity::Error::<Runtime>::RegistryAuthorityDenied);

            let cid = test_cid_number(genesis::genesis::CITIZENCHAIN_FOUNDATION.cid_number.as_bytes());
            let source = publicentity::InstitutionRoleAssignments::<Runtime>::get(&candidate, &role);
            let private: privateentity::RoleAssignmentsOf<Runtime> = source.into_iter().map(|row| entitybase::InstitutionAssignment {
                cid_number: cid.clone(), role_code: role.clone(), person_cid: row.person_cid,
                term_start: row.term_start, term_end: row.term_end, assignment_source: row.assignment_source,
                assignment_source_ref: row.assignment_source_ref, assignment_status: row.assignment_status,
            }).collect::<Vec<_>>().try_into().unwrap();
            privateentity::InstitutionRoleAssignments::<Runtime>::insert(&cid, &role, private);
            assert_ok!(allocate(&cid, SystemAppointment::Administrator { previous: Some(people[3].to_vec()), person: Some(people[4].to_vec()) }, GovernanceMode::AllAdministrators));
            assert!(privateentity::InstitutionRoleAssignments::<Runtime>::get(&cid, role).iter().any(|row| row.person_cid == people[4]));
        });
    }
}
