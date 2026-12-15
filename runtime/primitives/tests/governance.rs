//! 验证固定岗位、法定成员和协议账户规则。 / Verify fixed roles, statutory membership, and protocol accounts.

mod governance_skeleton {
    #![allow(clippy::expect_used)]
    use crate::cid::code::*;
    use crate::count_const::*;
    use crate::institution_constraints::ROLE_CODE_LEGAL_REPRESENTATIVE;


    use crate::governance_skeleton::*;

    #[test]
    fn fixed_role_catalog_matches_existing_special_and_common_roles() {
        use crate::cid::country::{citizenchain::CITIZENCHAIN_FOUNDATION, country_zf::FEDERAL_REGISTRY_CID};
        use crate::roles::{self, SeatRange};

        let federal = roles::by_institution_cid(FEDERAL_REGISTRY_CID.as_bytes());
        assert_eq!(federal, &[roles::FEDERAL_REGISTRY_COMMISSIONER]);
        assert_eq!(federal[0].seats, SeatRange { min: 0, max: None, allow_vacancy: true });
        assert_eq!(federal[0].selection_method, Some(roles::SelectionMethod::NominationAppointment));
        let foundation: Vec<_> = roles::for_institution(CITIZENCHAIN_FOUNDATION.cid_number.as_bytes())
            .map(|role| role.role_code).collect();
        assert_eq!(foundation, ["LR", "SYSTEM_ADINISTRATOR", "ACCOUNT_ADMINISTRATOR", "GENESIS_PRODUCT_MANAGER", "GENESIS_PROGRAMMER"]);
        assert_eq!(roles::ACCOUNT_ADMINISTRATOR.seats, SeatRange { min: 3, max: None, allow_vacancy: true });
        assert_eq!(roles::CITY_REGISTRY_COMMISSIONER.seats, SeatRange { min: 0, max: None, allow_vacancy: false });
        assert_eq!(roles::SYSTEM_ADMINISTRATOR.capacity(1989), 1989);
        assert_eq!(roles::PRESIDENT.seats, SeatRange { min: 1, max: Some(1), allow_vacancy: true });
        assert_eq!(roles::PRESIDENT.selection_method, Some(roles::SelectionMethod::PopularElection));
        assert_eq!(roles::FSC_DIRECTOR.role_name_zh, "局长");
    }

    #[test]
    fn constitutional_catalog_uses_distinct_titles_and_statutory_allocations() {
        use crate::roles::{self, SeatAllocation};

        assert_ne!(roles::FSC_DIRECTOR.role_code.as_bytes(), ROLE_CODE_DIRECTOR);
        assert_eq!(roles::by_institution_code(PRB).iter().find(|role| role.role_code == "DIRECTOR").unwrap().role_name_zh, "董事");
        for code in [*b"CSLF", *b"TSLF", *b"CEDU", NED, PRC] {
            let roles = roles::by_institution_code(code);
            assert!(roles.iter().any(|role| role.role_code == "CHAIR" && role.role_name_zh == "主席"));
            assert!(roles.iter().any(|role| role.role_code == "VICE_CHAIR" && role.role_name_zh == "副主席"));
        }
        for (code, min, max) in [(NRC, 15, 19), (PRC, 5, 9), (NED, 105, 155), (*b"TSLF", 11, 11)] {
            let seats = roles::by_institution_code(code).iter()
                .find(|role| role.role_code == "COMMITTEE_MEMBER").unwrap().seats;
            assert!(!seats.contains(min - 1));
            assert!(seats.contains(min) && seats.contains(max));
            assert!(!seats.contains(max + 1));
        }
        for (code, member, allocation) in [
            (*b"CSLF", "COMMITTEE_MEMBER", SeatAllocation::OnePerTown),
            (*b"PSN\0", "SENATOR", SeatAllocation::OnePerCity),
            (*b"PRP\0", "REPRESENTATIVE", SeatAllocation::PopulationPerCity),
            (*b"CLEG", "COMMITTEE_MEMBER", SeatAllocation::PopulationPerTown),
            (*b"GUN\0", "COMMITTEE_MEMBER", SeatAllocation::UniversityConstituencies),
            (*b"GSCH", "COMMITTEE_MEMBER", SeatAllocation::SchoolConstituencies),
        ] {
            assert_eq!(roles::by_institution_code(code).iter().find(|role| role.role_code == member)
                .unwrap().seat_allocation, Some(allocation));
        }
        assert_eq!(roles::RESERVE_JOINT_MEETING.len(), 2);
    }

    #[test]
    fn assignment_terms_use_inclusive_days_and_allow_permanent_active_appointments() {
        use crate::roles::{is_effective_assignment, valid_assignment_term};

        assert!(valid_assignment_term(false, 0, 0));
        assert!(!valid_assignment_term(false, 1, 1));
        assert!(!valid_assignment_term(true, 0, 1));
        assert!(!valid_assignment_term(true, 2, 1));
        assert!(is_effective_assignment(true, false, 0, 0, || panic!("permanent role reads no time")));
        assert!(!is_effective_assignment(false, true, 3, 5, || panic!("ended assignment reads no time")));
        for (day, effective) in [(2, false), (3, true), (5, true), (6, false)] {
            assert_eq!(is_effective_assignment(true, true, 3, 5, || day * 86_400), effective);
        }
        assert!(!is_effective_assignment(true, true, 3, u32::MAX, || u64::MAX));
    }

    #[test]
    fn fixed_institutions_cover_fixed_codes_with_expected_counts() {
        let list = fixed_institutions();

        assert_eq!(list.len(), 89, "受保护创世治理机构必须精确为 89 个");
        assert_eq!(list.iter().filter(|item| item.code == NRC).count(), 1);
        assert_eq!(list.iter().filter(|item| item.code == PRC).count(), 43);
        assert_eq!(list.iter().filter(|item| item.code == PRB).count(), 43);
        assert_eq!(list.iter().filter(|item| item.code == NJD).count(), 1);
        assert_eq!(list.iter().filter(|item| item.code == FRG).count(), 1);

        let mut cids = list.iter().map(|item| item.cid_number).collect::<Vec<_>>();
        cids.sort_unstable();
        cids.dedup();
        assert_eq!(cids.len(), list.len(), "保护清单 CID 不得重复");
        let mut accounts = list
            .iter()
            .map(|item| item.main_account)
            .collect::<Vec<_>>();
        accounts.sort_unstable();
        accounts.dedup();
        assert_eq!(accounts.len(), list.len(), "保护清单主账户不得重复");

        let nrc = list.iter().find(|f| f.code == NRC).expect("NRC 必须在册");
        assert_eq!(nrc.expected_len, NRC_COMMITTEE_SEATS);

        let njd = list.iter().find(|f| f.code == NJD).expect("NJD 必须在册");
        assert_eq!(njd.expected_len, NJD_JUDICIAL_SEATS);
        let court = fixed_role_specs(NJD)
            .into_iter()
            .find(|role| role.role_code == ROLE_CODE_CONSTITUTION_GUARD)
            .expect("NJD 必须有护宪岗位");
        assert_eq!(court.role_name, ROLE_CONSTITUTION_GUARD);
        assert_eq!(court.seats, NJD_CONSTITUTION_GUARD_SEATS);

        assert!(list
            .iter()
            .any(|f| f.code == PRC && f.expected_len == PRC_COMMITTEE_SEATS));
        assert!(list
            .iter()
            .any(|f| f.code == PRB && f.expected_len == PRB_DIRECTOR_SEATS));
        let frg = list
            .iter()
            .find(|f| f.code == FRG)
            .expect("FRG 必须作为受保护创世机构在册");
        assert_eq!(frg.expected_len, 0);
    }

    #[test]
    fn fixed_identity_requires_code_and_cid_to_match() {
        let institution = fixed_institutions()[0];
        assert!(
            fixed_institution_by_identity(institution.code, institution.cid_number.as_bytes(),)
                .is_some()
        );
        assert!(fixed_institution_by_identity(institution.code, b"not-genesis-cid",).is_none());
        assert!(
            fixed_institution_by_identity(*b"CGOV", institution.cid_number.as_bytes(),).is_none()
        );
    }

    #[test]
    fn legal_representative_has_one_role_and_zero_or_one_assignment() {
        use crate::roles::{self, SeatRange};

        let seats = roles::LEGAL_REPRESENTATIVE.seats;
        assert_eq!(seats, SeatRange { min: 1, max: Some(1), allow_vacancy: true });
        assert_eq!(seats.capacity(1989), 1);
        assert!(seats.contains(0));
        assert!(seats.contains(1));
        assert!(!seats.contains(2));

        for institution in fixed_institutions() {
            assert_eq!(
                fixed_role_assignment_bounds_by_identity(
                    institution.code,
                    institution.cid_number.as_bytes(),
                    ROLE_CODE_LEGAL_REPRESENTATIVE,
                ),
                Some((0, 1)),
                "{} 的法定代表人岗位只允许空缺或一人任职",
                institution.cid_number
            );
        }
    }

    #[test]
    fn nrc_committee_has_nineteen_seats_and_at_least_fifteen_serving_members() {
        let institution = fixed_institutions()
            .into_iter()
            .find(|institution| institution.code == NRC)
            .expect("国家储委会必须在受保护机构清单内");
        assert_eq!(
            fixed_role_assignment_bounds_by_identity(
                NRC,
                institution.cid_number.as_bytes(),
                ROLE_CODE_COMMITTEE_MEMBER,
            ),
            Some((15, 19))
        );
    }

    #[test]
    fn njd_guard_seats_is_seven() {
        // 核对护宪终审的七个席位。 / Verify the seven constitutional review seats.
        assert_eq!(NJD_CONSTITUTION_GUARD_SEATS, 7);
    }

    #[test]
    fn registry_first_registration_and_ownership_are_independent_of_province() {
        let frg = federal_registry_institution().cid_number.as_bytes();
        let city = b"NX013-CREGN-937676656-2026";
        assert!(crate::roles::registry_can_handle_person(frg, b"SELF", true));
        assert!(!crate::roles::registry_can_handle_person(frg, b"SELF", false));
        assert!(!crate::roles::registry_can_handle_person(city, b"SELF", true));
        assert!(!crate::roles::registry_can_handle_person(frg, city, true));
        assert!(!crate::roles::registry_can_handle_person(city, frg, true));
        assert!(crate::roles::registry_can_handle_person(city, city, false));
        assert!(crate::roles::registry_can_handle_person(frg, frg, false));
    }

    #[test]
    fn role_literal_is_stable() {
        assert_eq!(ROLE_CONSTITUTION_GUARD, "护宪大法官".as_bytes());
    }

    #[test]
    fn fixed_role_seat_lookup_covers_judicial_and_federal_registry_roles() {
        assert_eq!(fixed_role_seats(NJD, ROLE_CODE_CONSTITUTION_GUARD), Some(7));
        assert_eq!(fixed_role_seats(FRG, crate::roles::ROLE_CODE_FEDERAL_REGISTRY_COMMISSIONER), None);
        assert_eq!(fixed_role_seats(NJD, b"UNKNOWN"), None);
    }
}
mod institution_constraints {
    use crate::account_derive::InstitutionProtocolAccountKind;
    use crate::cid::code::*;

    use crate::institution_constraints::*;

    fn assert_main_and_fee_first(kinds: &[InstitutionProtocolAccountKind]) {
        assert!(
            kinds.starts_with(&[
                InstitutionProtocolAccountKind::Main,
                InstitutionProtocolAccountKind::Pay,
            ]),
            "机构协议账户必须以主账户、公民付账户开头"
        );
    }

    #[test]
    fn singleton_identities_and_codes_are_unique() {
        let list = singleton_institutions();
        assert_eq!(list.len(), 6);
        for (index, item) in list.iter().enumerate() {
            assert!(is_permanent_singleton_code(&item.code));
            assert!(!list[..index].iter().any(|other| other.code == item.code
                || other.cid_number == item.cid_number
                || other.main_account == item.main_account));
        }
    }

    #[test]
    fn member_composition_ranges_match_institutional_design() {
        let specs = member_composition_specs();
        assert_eq!(specs.len(), 3);
        assert_eq!((specs[0].min_members, specs[0].max_members), (105, 155));
        for (count, allowed) in [(104, false), (105, true), (155, true), (156, false)] {
            assert_eq!(specs[0].contains_count(count), allowed);
        }
        assert_eq!((specs[1].min_members, specs[1].max_members), (305, 355));
        for (count, allowed) in [(304, false), (305, true), (330, true), (355, true), (356, false)] {
            assert_eq!(specs[1].contains_count(count), allowed);
        }
        assert_eq!((specs[2].min_members, specs[2].max_members), (105, 155));
        assert_eq!(national_legislature_components()[0].code, NSN);
        assert_eq!(national_legislature_components()[1].code, NRP);
    }

    #[test]
    fn required_protocol_accounts_follow_institution_design() {
        let nrc = crate::cid::country::country_cb::COUNTRY_CB
            .iter()
            .find(|item| institution_code_from_cid_number(item.cid_number) == Some(NRC))
            .expect("NRC genesis institution");
        assert_eq!(
            required_protocol_account_kinds(NRC, nrc.cid_number.as_bytes(), None),
            Some(NRC_PROTOCOL_ACCOUNT_KINDS)
        );

        let prb = crate::cid::country::country_ch::COUNTRY_CH
            .iter()
            .find(|item| institution_code_from_cid_number(item.cid_number) == Some(PRB))
            .expect("PRB genesis institution");
        assert_eq!(
            required_protocol_account_kinds(PRB, prb.cid_number.as_bytes(), None),
            Some(PRB_PROTOCOL_ACCOUNT_KINDS)
        );

        let fsc = crate::cid::country::country_zf::COUNTRY_ZF
            .iter()
            .find(|item| institution_code_from_cid_number(item.cid_number) == Some(FSC))
            .expect("联邦安全局必须在创世机构清单内");
        for (code, cid_number) in [
            (NRC, nrc.cid_number),
            (PRB, prb.cid_number),
            (FSC, fsc.cid_number),
        ] {
            let kinds = required_protocol_account_kinds(code, cid_number.as_bytes(), None)
                .expect("机构码与创世 CID 必须一致");
            assert_main_and_fee_first(kinds);
        }

        assert_eq!(
            required_protocol_account_kinds(NRC, prb.cid_number.as_bytes(), None),
            None
        );
    }

    /// 仅股份公司及其非法人分支有清算账户。 / Only joint-stock companies and their unincorporated branches have clearing accounts.
    #[test]
    fn clearing_account_only_for_joint_stock_and_its_unincorporated_branch() {
        const SFGF_CID: &[u8] = b"GD001-SFGF0-123456789-2026";
        const UNIN_CID: &[u8] = b"GD001-UNIN0-123456789-2026";
        const SFLP_CID: &[u8] = b"GD001-SFLP0-123456789-2026";
        const SFGT_CID: &[u8] = b"GD001-SFGT0-123456789-2026";
        const SFGP_CID: &[u8] = b"GD001-SFGP0-123456789-2026";

        let has_clearing = |kinds: Option<&'static [InstitutionProtocolAccountKind]>| {
            let kinds = kinds.expect("CID 与机构码一致");
            assert_main_and_fee_first(kinds);
            kinds.contains(&InstitutionProtocolAccountKind::Clearing)
        };

        // 股份公司。 / Joint-stock company.
        assert!(has_clearing(required_protocol_account_kinds(
            SFGF, SFGF_CID, None
        )));
        // 股份公司的非法人分支。 / Unincorporated branch of a joint-stock company.
        assert!(has_clearing(required_protocol_account_kinds(
            UNIN,
            UNIN_CID,
            Some(SFGF_CID)
        )));

        // 非股份公司的分支无清算账户。 / Other branches have no clearing account.
        assert!(!has_clearing(required_protocol_account_kinds(
            UNIN,
            UNIN_CID,
            Some(SFLP_CID)
        )));
        // 无父级的非法人组织无清算账户。 / An unincorporated entity without a parent has no clearing account.
        assert!(!has_clearing(required_protocol_account_kinds(
            UNIN, UNIN_CID, None
        )));
        // 个体和合伙独立经营，无清算账户。 / Sole proprietors and partnerships have no clearing account.
        assert!(!has_clearing(required_protocol_account_kinds(
            *b"SFGT", SFGT_CID, None
        )));
        assert!(!has_clearing(required_protocol_account_kinds(
            *b"SFGP", SFGP_CID, None
        )));
        // 其他私法人无清算账户。 / Other private legal entities have no clearing account.
        assert!(!has_clearing(required_protocol_account_kinds(
            *b"SFLP", SFLP_CID, None
        )));
    }
}
mod institution_asset {

    use crate::institution_asset::*;

    #[test]
    fn default_asset_allows_all_actions() {
        let account = [7u8; 32];
        for action in [
            InstitutionAssetAction::InstitutionCreateFunding,
            InstitutionAssetAction::MultisigTransferExecute,
            InstitutionAssetAction::MultisigCloseExecute,
            InstitutionAssetAction::NrcSafetyFundTransfer,
            InstitutionAssetAction::L3DepositIn,
            InstitutionAssetAction::L3WithdrawOut,
            InstitutionAssetAction::L2ClearingDebit,
        ] {
            assert!(<() as InstitutionAsset<[u8; 32]>>::can_spend(
                &account, action
            ));
        }
    }
}
