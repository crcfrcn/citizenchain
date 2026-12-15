//! 装配创世pallet测试Runtime、空播种器和外部执行环境。 / Assemble the Genesis pallet to test Runtime, empty seeder and external execution environment.

#![cfg(test)]

use super::*;
use frame_support::derive_impl;
use frame_system as system;
use sp_runtime::{traits::IdentityLookup, BuildStorage};

type Block = frame_system::mocking::MockBlock<Test>;

#[frame_support::runtime]
mod runtime {
    #[runtime::runtime]
    #[runtime::derive(
        RuntimeCall,
        RuntimeEvent,
        RuntimeError,
        RuntimeOrigin,
        RuntimeTask,
        RuntimeViewFunction
    )]
    pub struct Test;

    #[runtime::pallet_index(0)]
    pub type System = frame_system;

    #[runtime::pallet_index(1)]
    pub type Genesis = super;
}

#[derive_impl(frame_system::config_preludes::TestDefaultConfig)]
impl system::Config for Test {
    type Block = Block;
    type AccountId = u64;
    type Lookup = IdentityLookup<Self::AccountId>;
}

frame_support::parameter_types! {
    pub const MaxDeclarationLen: u32 = 2048;
}

/// 测试用空 seeder:genesis 单测只碰非治理 storage(Phase/declarations), / Test empty seeder: genesis single test only touches non-governance storage(Phase/declarations),
/// 不触发机构 seeding,故给空实现即可,无需 mock 整套治理栈。 / It does not trigger the institutional seeding, so it can be implemented empty, and there is no need to mock the whole set of governance stacks.
pub struct NoopSeeder;
impl GenesisInstitutionSeeder for NoopSeeder {
    fn seed() {}
}

impl pallet::Config for Test {
    type WeightInfo = ();
    type MaxDeclarationLen = MaxDeclarationLen;
    type InstitutionSeeder = NoopSeeder;
}

fn new_test_ext() -> sp_io::TestExternalities {
    let storage = frame_system::GenesisConfig::<Test>::default()
        .build_storage()
        .expect("frame system genesis storage should build");
    sp_io::TestExternalities::new(storage)
}

mod phase;

mod fixed_roles {
    use alloc::{vec, vec::Vec};
    use primitives::{
        cid::code::{FRG, NJD, NRC, PRB, PRC},
        count_const::{
            NJD_JUDICIAL_SEATS, NRC_COMMITTEE_SEATS, PRB_DIRECTOR_SEATS,
            PRC_COMMITTEE_SEATS,
        },
        governance_skeleton::{
            fixed_institutions,
            ROLE_CODE_COMMITTEE_MEMBER,
        },
        roles::{self, SeatRange, ROLE_CODE_DIRECTOR, ROLE_CODE_LEGAL_REPRESENTATIVE},
    };

    #[test]
    fn fixed_positions_match_explicit_seat_counts() {
        let institutions = fixed_institutions();
        let roles_for = |code| {
            let cid = institutions
                .iter()
                .find(|item| item.code == code)
                .unwrap()
                .cid_number;
            roles::institution_roles(code, cid.as_bytes())
                .filter(|row| roles::is_genesis_governance_role(code, row.role_code.as_bytes()))
                .collect::<Vec<_>>()
        };
        for (institution, role, minimum, seats) in [
            (NRC, ROLE_CODE_COMMITTEE_MEMBER, 15, NRC_COMMITTEE_SEATS),
            (PRC, ROLE_CODE_COMMITTEE_MEMBER, 5, PRC_COMMITTEE_SEATS),
            (PRB, ROLE_CODE_DIRECTOR, 9, PRB_DIRECTOR_SEATS),
        ] {
            let rows = roles_for(institution);
            assert_eq!(rows.len(), 1);
            assert_eq!(rows[0].role_code.as_bytes(), role);
            assert_eq!(
                rows[0].seats,
                SeatRange {
                    min: minimum,
                    max: Some(seats),
                    allow_vacancy: false,
                }
            );
        }
        let mut judicial = roles_for(NJD);
        judicial.sort_by_key(|row| row.seats.max);
        assert_eq!(
            judicial
                .iter()
                .map(|row| row.seats.max.unwrap())
                .collect::<Vec<_>>(),
            vec![1, 2, 5, 7]
        );
        assert_eq!(
            judicial
                .iter()
                .map(|row| row.seats.max.unwrap())
                .sum::<u32>(),
            NJD_JUDICIAL_SEATS
        );
        assert!(judicial
            .iter()
            .all(|row| row.role_code.as_bytes() != ROLE_CODE_LEGAL_REPRESENTATIVE));
    }

    #[test]
    fn federal_registry_defines_one_vacant_commissioner_role() {
        let cid = primitives::cid::country::country_zf::FEDERAL_REGISTRY_CID;
        let rows: Vec<_> = roles::institution_roles(FRG, cid.as_bytes())
            .filter(|row| roles::is_genesis_governance_role(FRG, row.role_code.as_bytes()))
            .collect();
        assert_eq!(rows, vec![&roles::FEDERAL_REGISTRY_COMMISSIONER]);
        assert!(rows[0].seats.contains(0));
        assert!(rows[0].seats.max.is_none());
    }
}
