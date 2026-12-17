//! 治理授权、投票提供者和结果分派。 / Governance authorization, voter providers and result routing.

use super::*;
#[cfg(feature = "runtime-benchmarks")]
use crate::benchmarks::{seed_benchmark_identities, seed_benchmark_joint_members_origin};

#[cfg(not(feature = "runtime-benchmarks"))]
use frame_support::traits::UnfilteredDispatchable;
pub struct EnsureNrcMember;

impl EnsureOrigin<RuntimeOrigin> for EnsureNrcMember {
    type Success = AccountId;

    fn try_origin(o: RuntimeOrigin) -> Result<Self::Success, RuntimeOrigin> {
        let who = frame_system::EnsureSigned::<AccountId>::try_origin(o)?;
        if is_nrc_member(&who) {
            Ok(who)
        } else {
            Err(RuntimeOrigin::from(frame_system::RawOrigin::Signed(who)))
        }
    }

    #[cfg(feature = "runtime-benchmarks")]
    fn try_successful_origin() -> Result<RuntimeOrigin, ()> {
        seed_benchmark_joint_members_origin()
    }
}

pub(crate) fn is_nrc_member(who: &AccountId) -> bool {
    // NRC 是固定创世机构，清单缺失属于不可恢复的 runtime 配置错误。 / NRC is a fixed creation organization, and the missing list is an irrecoverable runtime configuration error.
    let nrc_cid_number = genesis::cid::country::country_cb::COUNTRY_CB
        .first()
        .map(|n| n.cid_number.as_bytes())
        .unwrap_or_else(|| panic!("NRC CID must exist"));

    PublicEntity::is_active_assignment(
        nrc_cid_number,
        who,
        entitybase::roles::ROLE_CODE_COMMITTEE_MEMBER,
    )
}

/// 联合提案发起权限：国家储委会（COUNTRY_CB[0]）+ 43个省储委会（COUNTRY_CB[1..44]）。 / Joint proposals may be initiated by the National Reserve Committee (COUNTRY_CB[0]) and the 43 Provincial Reserve Committees (COUNTRY_CB[1..44]).
pub struct EnsureJointProposer;

impl EnsureOrigin<RuntimeOrigin> for EnsureJointProposer {
    type Success = AccountId;

    fn try_origin(o: RuntimeOrigin) -> Result<Self::Success, RuntimeOrigin> {
        frame_system::EnsureSigned::<AccountId>::try_origin(o)
    }

    #[cfg(feature = "runtime-benchmarks")]
    fn try_successful_origin() -> Result<RuntimeOrigin, ()> {
        seed_benchmark_joint_members_origin()
    }
}

pub struct RuntimeSetCodeExecutor;

impl upgrade::RuntimeCodeExecutor for RuntimeSetCodeExecutor {
    fn execute_runtime_code(
        code: &[u8],
        pow_params: difficulty::PowDifficultyParams,
        activate_at: u32,
    ) -> DispatchResult {
        #[cfg(feature = "runtime-benchmarks")]
        {
            // benchmark 需要衡量治理编排本身的真实路径， / Benchmark needs to measure the real path of governance arrangement itself,
            // PoW暂存执行真实实现；系统set_code另按SystemWeightInfo计费，此处不重复写:code。 / PoW temporary storage execution real implementation; system set_code is billed separately according to SystemWeightInfo, and do not write:code here.
            if code.is_empty() || pow_params.validate().is_err() || activate_at == 0 {
                Err(sp_runtime::DispatchError::Other("empty runtime code"))
            } else {
                crate::Difficulty::stage_params(pow_params, activate_at)
            }
        }

        #[cfg(not(feature = "runtime-benchmarks"))]
        {
            crate::Difficulty::stage_params(pow_params, activate_at)?;
            let set_code_call = frame_system::Call::<Runtime>::set_code {
                code: code.to_vec(),
            };
            set_code_call
                .dispatch_bypass_filter(frame_system::RawOrigin::Root.into())
                .map(|_| ())
                .map_err(|e| e.error)
        }
    }
}

pub struct RuntimeJointVoteResultCallback;

impl engingcore::JointVoteResultCallback for RuntimeJointVoteResultCallback {
    fn execution_weight() -> Weight {
        use resolutionissue::weights::WeightInfo as _;
        use upgrade::weights::WeightInfo as _;
        let value = upgrade::weights::SubstrateWeight::<Runtime>::propose_runtime_upgrade()
            .max(resolutionissue::weights::SubstrateWeight::<Runtime>::propose_issuance());
        // 保留既有回调基线；在其证明大小重置之后再叠加新的映射证明预算，防止新增开销被丢弃。
        // Preserve the existing callback baseline; append the new mapping proof
        // budget after its proof-size reset so the extra cost is not discarded.
        Weight::from_parts(value.ref_time(), 0).saturating_add(
            <crate::ethereum::EvmAccountMapping as frame_support::traits::Get<Weight>>::get()
                .saturating_mul(ResolutionIssuanceMaxAllocations::get() as u64),
        )
    }
    fn on_joint_vote_finalized(
        vote_proposal_id: u128,
        approved: bool,
    ) -> Result<engingcore::ProposalExecutionOutcome, sp_runtime::DispatchError> {
        #[cfg(feature = "runtime-benchmarks")]
        {
            let _ = (vote_proposal_id, approved);
            Ok(engingcore::ProposalExecutionOutcome::Ignored)
        }

        #[cfg(not(feature = "runtime-benchmarks"))]
        {
            if resolutionissue::Pallet::<Runtime>::owns_proposal(vote_proposal_id) {
                return <ResolutionIssue as engingcore::JointVoteResultCallback>::on_joint_vote_finalized(
                vote_proposal_id,
                approved,
            );
            }

            if upgrade::Pallet::<Runtime>::owns_proposal(vote_proposal_id) {
                return <Upgrade as engingcore::JointVoteResultCallback>::on_joint_vote_finalized(
                    vote_proposal_id,
                    approved,
                );
            }

            Err(sp_runtime::DispatchError::Other(
                "joint vote proposal not found in any module",
            ))
        }
    }
}

pub struct RuntimeInternalVoteProvider;

impl engingcore::InternalVoteProvider<AccountId> for RuntimeInternalVoteProvider {
    #[cfg(feature = "runtime-benchmarks")]
    fn benchmark_seed_institution_voter(cid_number: &[u8], voter: &AccountId) {
        <RuntimeCitizenIdentityReader as engingcore::CitizenIdentityReader<AccountId>>::benchmark_seed_identity(voter, &engingcore::PopulationScope::Country);
        let cid = engingcore::CidNumber::try_from(cid_number.to_vec()).expect("基准机构 CID");
        let info = publicentity::Institutions::<Runtime>::get(&cid).expect("基准机构必须已登记");
        let spec = entitybase::roles::member_composition_by_identity(info.institution_code, &cid);
        if let Some(spec) = spec {
            let mut wallets = (0..spec.max_members.saturating_sub(1))
                .map(|i| frame_benchmarking::account::<AccountId>("role-voter", i, 0))
                .collect::<Vec<_>>();
            wallets.push(voter.clone());
            seed_benchmark_identities(&wallets);
            PublicEntity::benchmark_seed_role(
                &cid,
                spec.role_code,
                entitybase::business_action::ACTION_ENACT_LAW,
                wallets,
            )
            .expect("基准必须配置合法岗位任职");
        } else {
            let role = entitybase::roles::fixed_role_specs(info.institution_code)
                .into_iter()
                .find(|role| role.role_code != entitybase::roles::ROLE_CODE_LEGAL_REPRESENTATIVE)
                .expect("基准机构必须定义固定岗位");
            let mut wallets = (0..role.seats.saturating_sub(1))
                .map(|i| frame_benchmarking::account::<AccountId>("role-voter", i, 0))
                .collect::<Vec<_>>();
            wallets.push(voter.clone());
            seed_benchmark_identities(&wallets);
            PublicEntity::benchmark_seed_role_assignments(&cid, role.role_code, wallets)
                .expect("基准必须配置合法岗位任职");
        }
    }

    fn institution_threshold(
        institution_code: engingcore::types::InstitutionCode,
        cid_number: &[u8],
    ) -> Option<u32> {
        let cid = engingcore::types::CidNumber::try_from(cid_number.to_vec()).ok()?;
        if cid_institution_code(&cid)? != institution_code {
            return None;
        }
        match institution_role_directory(&cid) {
            Some(true) => publicentity::InstitutionGovernanceThresholds::<Runtime>::get(cid),
            Some(false) => privateentity::InstitutionGovernanceThresholds::<Runtime>::get(cid),
            None => None,
        }
    }

    fn legal_representative(cid_number: &[u8]) -> Option<AccountId> {
        <RuntimeInstitutionLegalRepresentativeQuery as entitybase::InstitutionLegalRepresentativeQuery<AccountId>>::legal_representative(
            cid_number,
        )
    }
}

/// 按当前区块提交创世权威启用或运行期切换。 / Enact the genesis voter set or operation transition in the current block.
pub struct FinalityTransition;

impl frame_support::traits::PostInherents for FinalityTransition {
    fn post_inherents() { apply_finality_transition(cfg!(feature = "operation")); }
}

pub(crate) fn apply_finality_transition(operation: bool) {
        use codec::{DecodeAll, Encode};
        use frame_support::{traits::Get, dispatch::DispatchClass};
        use genesis::core_const::{FinalityRule, FINALITY_RULE_ENGINE, FINALITY_RULE_STORAGE};
        use sp_consensus_grandpa::AuthorityId;
        use sp_core::ed25519;
        use sp_runtime::DigestItem;

        let db = <Runtime as frame_system::Config>::DbWeight::get();
        frame_system::Pallet::<Runtime>::register_extra_weight_unchecked(db.reads(2), DispatchClass::Mandatory);
        if genesis::chain::Phase::<Runtime>::get() == genesis::chain::ChainPhase::Operation {
            return;
        }
        let current = sp_io::storage::get(FINALITY_RULE_STORAGE)
            .map(|raw| FinalityRule::decode_all(&mut raw.as_ref()).expect("finality rule"));
        let next = match (current, operation) {
            (None, false) => FinalityRule::Single,
            (Some(FinalityRule::Single), true) => FinalityRule::Operation,
            _ => return,
        };

        // 普通创世测试夹具与注册尚未完成的链没有完整名册。 / Incomplete genesis fixtures do not have a voter catalog.
        if crate::Grandpa::pending_change().is_some() {
            return;
        }
        let catalog = genesis::cid::country::country_cb::COUNTRY_CB;
        frame_system::Pallet::<Runtime>::register_extra_weight_unchecked(
            db.reads_writes(4 + 2 * catalog.len() as u64, 5)
                .saturating_add(frame_support::weights::Weight::from_parts(120_000_000, 64_000)),
            DispatchClass::Mandatory,
        );

        let mut authorities = alloc::vec::Vec::with_capacity(catalog.len());
        let mut seen = alloc::collections::BTreeSet::new();
        for entry in catalog {
            let cid = ::manage::GrandpaCid::truncate_from(entry.cid_number.as_bytes().to_vec());
            let Some(key) = ::manage::CurrentGrandpaKeys::<Runtime>::get(&cid) else { return; };
            if !::manage::grandpakey::valid_public_key(key)
                || ::manage::GrandpaKeyOwnerByKey::<Runtime>::get(key) != Some(cid)
                || !seen.insert(key)
            {
                return;
            }
            authorities.push((AuthorityId::from(ed25519::Public::from_raw(key)), 1));
        }
        if authorities.len() != 44 { return; }
        let Some(set_id) = crate::Grandpa::current_set_id().checked_add(1) else { return; };

        if crate::Grandpa::schedule_change(authorities, 0, None).is_err() {
            return;
        }
        pallet_grandpa::CurrentSetId::<Runtime>::put(set_id);
        frame_system::Pallet::<Runtime>::deposit_log(DigestItem::Consensus(FINALITY_RULE_ENGINE, next.encode()));
        sp_io::storage::set(FINALITY_RULE_STORAGE, &next.encode());
        if operation {
            genesis::chain::Phase::<Runtime>::put(genesis::chain::ChainPhase::Operation);
            genesis::chain::DeveloperUpgradeEnabled::<Runtime>::put(false);
        }
    }
