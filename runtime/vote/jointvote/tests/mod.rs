//! 装配联合投票测试Runtime、时间及公民人口快照。 / Assemble joint voting test Runtime, time and citizen population snapshots.

use super::*;
use voteengine::PopulationScope;

use voteengine::{
    traits::{
        CitizenIdentityReader, InternalVoteProvider, JointVoteEngine, JointVoteResultCallback,
    },
    ProposalExecutionOutcome, STAGE_REFERENDUM, STATUS_EXECUTED, STATUS_PASSED, STATUS_VOTING,
};

use frame_support::{assert_noop, assert_ok, derive_impl, traits::ConstU32, traits::Hooks};
use frame_system as system;
use genesis::cid::country::{country_cb::COUNTRY_CB, country_ch::COUNTRY_CH};
use sp_runtime::{traits::IdentityLookup, AccountId32, BuildStorage};

type Block = frame_system::mocking::MockBlock<Test>;

#[frame_support::runtime]
mod runtime {
    #[runtime::runtime]
    #[runtime::derive(
        RuntimeCall,
        RuntimeEvent,
        RuntimeError,
        RuntimeOrigin,
        RuntimeFreezeReason,
        RuntimeHoldReason,
        RuntimeSlashReason,
        RuntimeLockId,
        RuntimeTask,
        RuntimeViewFunction
    )]
    pub struct Test;

    #[runtime::pallet_index(0)]
    pub type System = frame_system;
    #[runtime::pallet_index(1)]
    pub type VoteEngine = voteengine;
    #[runtime::pallet_index(2)]
    pub type JointVote = super;
    #[runtime::pallet_index(3)]
    pub type CitizenVote = citizenvote;
}

#[derive_impl(frame_system::config_preludes::TestDefaultConfig)]
impl system::Config for Test {
    type Block = Block;
    type AccountId = AccountId32;
    type Lookup = IdentityLookup<Self::AccountId>;
}

pub struct TestTimeProvider;
impl frame_support::traits::UnixTime for TestTimeProvider {
    fn now() -> core::time::Duration {
        core::time::Duration::from_secs(1_783_987_200)
    }
}

pub struct TestCitizenIdentityReader;
impl CitizenIdentityReader<AccountId32> for TestCitizenIdentityReader {
    fn person_cid(who: &AccountId32) -> Option<voteengine::CidNumber> {
        codec::Encode::encode(who).try_into().ok()
    }

    fn person_account(cid: &voteengine::CidNumber) -> Option<AccountId32> {
        let bytes: [u8; 32] = cid.as_slice().try_into().ok()?;
        Some(AccountId32::new(bytes))
    }

    fn voting_subject(
        who: &AccountId32,
        _scope: &PopulationScope,
    ) -> Option<voteengine::CitizenSubject<AccountId32>> {
        referendum_subject(who)
    }

    fn candidate_subject(
        who: &AccountId32,
        _scope: &PopulationScope,
    ) -> Option<voteengine::CitizenSubject<AccountId32>> {
        referendum_subject(who)
    }


    fn voting_subject_at(
        who: &AccountId32,
        population_data: &voteengine::PopulationData,
    ) -> Option<voteengine::CitizenSubject<AccountId32>> {
        (population_data.eligibility_revision == 7)
            .then(|| referendum_subject(who))
            .flatten()
    }
}

pub struct TestAdminProvider;
impl TestAdminProvider {
    fn institution_admins(
        institution_code: voteengine::InstitutionCode,
        cid_number: &[u8],
    ) -> Option<Vec<AccountId32>> {
        match institution_code {
            voteengine::NRC | voteengine::PRC => COUNTRY_CB
                .iter()
                .find(|entry| entry.cid_number.as_bytes() == cid_number)
                .map(|entry| seat_wallets(entry.cid_number)),
            voteengine::PRB => COUNTRY_CH
                .iter()
                .find(|entry| entry.cid_number.as_bytes() == cid_number)
                .map(|entry| seat_wallets(entry.cid_number)),
            _ => None,
        }
    }
}

impl InternalVoteProvider<AccountId32> for TestAdminProvider {



}

impl voteengine::InstitutionRoleProvider<AccountId32> for TestAdminProvider {
    fn is_active_assignment(cid_number: &[u8], who: &AccountId32, role_code: &[u8]) -> bool {
        Self::fixture_wallets_for_role(cid_number, role_code).contains(who)
    }

    fn active_persons_for_role(cid: &[u8], role: &[u8]) -> Vec<Vec<u8>> {
        Self::fixture_wallets_for_role(cid, role).iter().map(codec::Encode::encode).collect()
    }

}
impl TestAdminProvider {
    fn fixture_wallets_for_role(cid_number: &[u8], role_code: &[u8]) -> Vec<AccountId32> {
        let Ok(cid_text) = core::str::from_utf8(cid_number) else {
            return Vec::new();
        };
        let Some(code) = voteengine::types::institution_code_from_cid_number(cid_text) else {
            return Vec::new();
        };
        let expected_role = if matches!(code, voteengine::NRC | voteengine::PRC) {
            entitybase::roles::ROLE_CODE_COMMITTEE_MEMBER
        } else if code == voteengine::PRB {
            entitybase::roles::ROLE_CODE_DIRECTOR
        } else {
            return Vec::new();
        };
        if role_code != expected_role {
            return Vec::new();
        }
        Self::institution_admins(code, cid_number).unwrap_or_default()
    }
}


pub struct TestJointCallback;
impl JointVoteResultCallback for TestJointCallback {
    fn on_joint_vote_finalized(
        _vote_proposal_id: u128,
        _approved: bool,
    ) -> Result<ProposalExecutionOutcome, DispatchError> {
        Ok(ProposalExecutionOutcome::Executed)
    }
}

// 本模块验证业务状态转换；有界预算由voteengine专用测试与Runtime预算测试覆盖。 / This module validates business-state transitions; dedicated voteengine tests and Runtime budget tests cover the bounded budget.
frame_support::parameter_types! { pub const LogicBudget: frame_support::weights::Weight = frame_support::weights::Weight::MAX; }

impl voteengine::Config for Test {
    type RuntimeEvent = RuntimeEvent;
    type MaxVoteNonceLength = ConstU32<64>;
    type MaxVoteSignatureLength = ConstU32<64>;
    type MaxAutoFinalizePerBlock = ConstU32<128>;
    type MaxAutoFinalizeWeightPerBlock = LogicBudget;
    type MaxExecutionWeightPerBlock = LogicBudget;
    type MaxCleanupWeightPerBlock = LogicBudget;
    type MaxProposalsPerExpiry = ConstU32<128>;
    type MaxInternalProposalMutexBindings = ConstU32<256>;
    type MaxActiveProposals = ConstU32<10>;
    type MaxCleanupStepsPerBlock = ConstU32<4>;
    type MaxCleanupActivationsPerBlock = ConstU32<64>;
    type CleanupKeysPerStep = ConstU32<8>;
    type MaxProposalDataLen = ConstU32<4096>;
    type MaxProposalObjectLen = ConstU32<10_240>;
    type MaxModuleTagLen = ConstU32<32>;
    type MaxManualExecutionAttempts = ConstU32<3>;
    type ExecutionRetryGraceBlocks = frame_support::traits::ConstU64<216>;
    type MaxExecutionRetryDeadlinesPerBlock = ConstU32<128>;
    type MaxPendingRetryExpirationsPerBlock = ConstU32<16>;
    type CitizenIdentityReader = TestCitizenIdentityReader;
    type PopulationProvider = TestCitizenIdentityReader;
    type JointVoteResultCallback = TestJointCallback;
    type InternalVoteResultCallback = ();
    type InternalVoteProvider = TestAdminProvider;
    type MaxSnapshotVoters = ConstU32<32>;
    type TimeProvider = TestTimeProvider;
    type WeightInfo = ();
    type TrackHandlers = (JointVote, (CitizenVote, ()));
    type LegislateVoteResultCallback = ();
    type CitizenVoteResultCallback = ();
}

impl Config for Test {
    type RuntimeEvent = RuntimeEvent;
    type InstitutionRoleProvider = TestAdminProvider;
    type WeightInfo = ();
}

impl citizenvote::Config for Test {
    type RuntimeEvent = RuntimeEvent;
    type MaxElectionCandidates = ConstU32<8>;
    type PopulationIdentity = ();
    type InstitutionRoleProvider = TestAdminProvider;
    type WeightInfo = ();
}

fn new_test_ext() -> sp_io::TestExternalities {
    let storage = frame_system::GenesisConfig::<Test>::default()
        .build_storage()
        .expect("frame system genesis storage should build");
    let mut ext = sp_io::TestExternalities::new(storage);
    ext.execute_with(|| System::set_block_number(1));
    ext
}

fn referendum_voters() -> [AccountId32; 3] {
    [
        AccountId32::new([201; 32]),
        AccountId32::new([202; 32]),
        AccountId32::new([203; 32]),
    ]
}

fn replacement_account_id() -> AccountId32 {
    AccountId32::new([205; 32])
}

/// 更换绑定账户只更改签名账户；永久公民 CID 不变。 / Changing the binding account only changes the signature account; the permanent citizen CID remains unchanged.
fn referendum_subject(who: &AccountId32) -> Option<voteengine::CitizenSubject<AccountId32>> {
    let voters = referendum_voters();
    let cid_source = if who == &replacement_account_id() {
        &voters[0]
    } else {
        voters.iter().find(|voter| *voter == who)?
    };
    Some(voteengine::CitizenSubject {
        cid_number: <AccountId32 as AsRef<[u8]>>::as_ref(cid_source)
            .to_vec()
            .try_into()
            .expect("account fits CID"),
        account_id: who.clone(),
    })
}

fn nrc_admin() -> AccountId32 {
    seat_wallet(COUNTRY_CB[0].cid_number, 0)
}

fn nrc_cid_number() -> Vec<u8> {
    COUNTRY_CB[0].cid_number.as_bytes().to_vec()
}

fn all_joint_institutions() -> Vec<(voteengine::InstitutionCode, Vec<u8>)> {
    COUNTRY_CB
        .iter()
        .enumerate()
        .map(|(index, entry)| {
            let code = if index == 0 {
                voteengine::NRC
            } else {
                voteengine::PRC
            };
            (code, entry.cid_number.as_bytes().to_vec())
        })
        .chain(
            COUNTRY_CH
                .iter()
                .map(|entry| (voteengine::PRB, entry.cid_number.as_bytes().to_vec())),
        )
        .collect()
}

fn admins_for(institution_code: voteengine::InstitutionCode, cid_number: &[u8],
) -> Vec<AccountId32> {
    TestAdminProvider::institution_admins(institution_code, cid_number)
        .expect("joint institution should have admins")
}

fn create_joint_proposal() -> u128 {
    let data = b"joint-test".to_vec();
    let hash = <Test as frame_system::Config>::Hashing::hash(data.as_slice());
    let mut business_object_hash = [0u8; 32];
    business_object_hash.copy_from_slice(hash.as_ref());
    let proposer_subject =
        voteengine::types::AuthorizationSubject::Institution(voteengine::types::RoleSubject {
            cid_number: nrc_cid_number().try_into().expect("bounded NRC CID"),
            role_code: entitybase::roles::ROLE_CODE_COMMITTEE_MEMBER
                .to_vec()
                .try_into()
                .expect("bounded committee role"),
        });
    let voter_subjects = all_joint_institutions()
        .into_iter()
        .map(|(code, cid)| {
            let role_code = if matches!(code, voteengine::NRC | voteengine::PRC) {
                entitybase::roles::ROLE_CODE_COMMITTEE_MEMBER
            } else {
                entitybase::roles::ROLE_CODE_DIRECTOR
            };
            voteengine::types::AuthorizationSubject::Institution(voteengine::types::RoleSubject {
                cid_number: cid.try_into().expect("bounded joint CID"),
                role_code: role_code.to_vec().try_into().expect("bounded role code"),
            })
        })
        .collect();
    let module_tag: frame_support::BoundedVec<u8, ConstU32<32>> = b"joint-test"
        .to_vec()
        .try_into()
        .expect("bounded module tag");
    let vote_plan = voteengine::types::VotePlanOf::try_new(
        voteengine::types::BusinessActionId {
            module_tag: module_tag.clone(),
            action_code: 0,
        },
        module_tag,
        proposer_subject,
        voter_subjects,
        voteengine::types::VotingEngineKind::Joint,
        business_object_hash,
    )
    .expect("valid joint vote plan");
    <JointVote as JointVoteEngine<AccountId32>>::create_joint_proposal_with_data(
        nrc_admin(),
        nrc_cid_number(),
        vote_plan,
        data,
    )
    .expect("joint proposal should be created")
}

fn finalize_institution(
    proposal_id: u128,
    institution_code: voteengine::InstitutionCode,
    cid_number: Vec<u8>,
    approve: bool,
) {
    let admins = admins_for(institution_code, &cid_number);
    let threshold = voteengine::types::fixed_governance_pass_threshold(&institution_code)
        .expect("fixed institution threshold") as usize;
    let required = if approve {
        threshold
    } else {
        admins.len().saturating_sub(threshold).saturating_add(1)
    };
    let voter_role_code: voteengine::RoleCode = if institution_code == voteengine::PRB {
        entitybase::roles::ROLE_CODE_DIRECTOR
    } else {
        entitybase::roles::ROLE_CODE_COMMITTEE_MEMBER
    }
    .to_vec()
    .try_into()
    .expect("institution role code should fit");
    for admin in admins.into_iter().take(required) {
        assert_ok!(JointVote::cast_role_vote(
            RuntimeOrigin::signed(admin),
            proposal_id,
            cid_number
                .clone()
                .try_into()
                .expect("institution CID should fit"),
            voter_role_code.clone(),
            approve,
        ));
    }
}

mod unit;

// 合成账户由机构与席位得出，普通测试和可选的 FRAME 基准用同一输入。 / The composite account is derived by the institution and the seat, and the general test and the optional FRAME benchmark use the same input.
fn seat_wallet(cid: &'static str, index: usize) -> AccountId32 {
    AccountId32::new(sp_io::hashing::blake2_256(&codec::Encode::encode(&(cid, index as u32, 0u32))))
}

fn seat_wallets(cid: &'static str) -> Vec<AccountId32> {
    let seats = entitybase::institution::fixed_institution_by_cid(cid.as_bytes())
        .expect("测试机构存在固定席位").expected_len;
    (0..seats as usize).map(|index| seat_wallet(cid, index)).collect()
}

impl voteengine::PopulationProvider for TestCitizenIdentityReader {
    fn population_data(scope: &PopulationScope) -> Option<voteengine::PopulationData> {
        Some(voteengine::PopulationData {
            scope: scope.clone(),
            eligible_total: referendum_voters().len() as u64,
            eligibility_revision: 7,
            eligibility_date: 20_000,
        })
    }
}
