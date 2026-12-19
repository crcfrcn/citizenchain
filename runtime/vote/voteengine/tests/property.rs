//! 随机账户、动作与对象哈希不得绕开个人多签投票计划的主体约束。 / Random accounts, actions and object hashes must not circumvent the main constraints of the individual's multi-sign voting plan.
use crate::types::*;
use frame_support::{traits::ConstU32, BoundedVec};
use proptest::prelude::*;

type Plan = VotePlan<[u8; 32], ConstU32<32>>;
fn tag() -> BoundedVec<u8, ConstU32<32>> {
    b"multisig".to_vec().try_into().unwrap()
}
proptest! {
    #![proptest_config(ProptestConfig {cases: 128, failure_persistence: None, rng_seed: proptest::test_runner::RngSeed::Fixed(20261029), ..ProptestConfig::default()})]
    #[test]
    fn voting_engine_rejects_every_personal_vote_plan(account in any::<[u8;32]>(), other in any::<[u8;32]>(), action in any::<u32>(), hash in any::<[u8;32]>()) {
        prop_assume!(account!=other);
        let business=BusinessActionId {module_tag:tag(),action_code:action};
        let subject=AuthorizationSubject::PersonalMultisig(account);
        let same_account=Plan::try_new(business.clone(),tag(),subject.clone(),vec![subject.clone()],VotingEngineKind::Internal,hash);
        prop_assert!(matches!(same_account,Err(VotePlanValidationError::AuthorizationSubjectMismatch)));
        let bad=Plan::try_new(business,tag(),subject,vec![AuthorizationSubject::PersonalMultisig(other)],VotingEngineKind::Internal,hash);
        prop_assert!(matches!(bad,Err(VotePlanValidationError::AuthorizationSubjectMismatch)));
    }
}
