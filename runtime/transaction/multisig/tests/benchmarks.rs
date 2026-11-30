//! 基准测量治理机构多签转账及所属费用和执行路径。 / The benchmark measurement of the governance institution's multi-sign transfer and affiliated fees and execution path.

#![cfg(feature = "runtime-benchmarks")]

use codec::Decode;
use frame_benchmarking::v2::*;
use frame_support::traits::Currency;
use frame_support::BoundedVec;
use frame_system::RawOrigin;
use sp_runtime::traits::SaturatedConversion;

use crate::{BalanceOf, Call, Config, Pallet, COUNTRY_CB};

#[cfg(test)]
#[test]
fn ordinary_snapshot_native_measurement_preserves_declared_bound() {
    let (nanos, declared) = crate::tests::measure_ordinary_snapshot(64);
    println!("multisig_native operation=creation people=64 ns={nanos} declared={declared:?}");
}

fn decode_account<T: Config>(raw: [u8; 32]) -> T::AccountId {
    T::AccountId::decode(&mut &raw[..]).expect("benchmark account must decode")
}

fn prc_main_account<T: Config>() -> T::AccountId {
    decode_account::<T>(COUNTRY_CB[1].main_account)
}

fn prc_fee_account<T: Config>() -> T::AccountId {
    decode_account::<T>(COUNTRY_CB[1].fee_account)
}

fn prc_actor_cid() -> engingcore::types::CidNumber {
    COUNTRY_CB[1]
        .cid_number
        .as_bytes()
        .to_vec()
        .try_into()
        .expect("PRC CID should fit")
}

fn prc_admin<T: Config>(index: usize) -> T::AccountId {
    frame_benchmarking::account(COUNTRY_CB[1].cid_number, index as u32, 0)
}

fn beneficiary_account_id<T: Config>() -> T::AccountId {
    decode_account::<T>([99u8; 32])
}

fn last_proposal_id<T: Config>() -> u128 {
    engingcore::Pallet::<T>::next_proposal_id().saturating_sub(1)
}

#[benchmarks]
mod benchmarks {
    use super::*;

    #[benchmark]
    fn propose_transfer() {
        let funding_account_id = prc_main_account::<T>();
        let fee_account = prc_fee_account::<T>();
        let actor_cid_number = prc_actor_cid();
        let proposer_account_id = prc_admin::<T>(0);
        let beneficiary_account_id = beneficiary_account_id::<T>();
        let amount: BalanceOf<T> = 111u128.saturated_into();
        let top_up: BalanceOf<T> = 1_000_000u128.saturated_into();

        let _ = T::Currency::deposit_creating(&funding_account_id, top_up);
        // 机构本金账户只承担本金，链上手续费必须由同 CID 的费用账户承担。 / The principal account of the institution only bears the principal, and the on-chain handling fee must be borne by the fee account of the same CID.
        let _ = T::Currency::deposit_creating(&fee_account, top_up);

        #[extrinsic_call]
        propose_transfer(
            RawOrigin::Signed(proposer_account_id.clone()),
            Some(actor_cid_number),
            Some(
                primitives::governance_skeleton::ROLE_CODE_COMMITTEE_MEMBER
                    .to_vec()
                    .try_into()
                    .expect("benchmark role fits"),
            ),
            funding_account_id,
            beneficiary_account_id,
            amount,
            BoundedVec::default(),
        );

        let pid = last_proposal_id::<T>();
        assert!(engingcore::Pallet::<T>::get_proposal_data(pid).is_some());
    }

    // execute_transfer / execute_safety_fund_transfer / execute_sweep_to_main
    // benchmark 已废弃: 三个 wrapper extrinsic 已统一到 / Benchmark has been abandoned: three wrapper extrinsic have been unified to
    // VotingEngine::retry_passed_proposal,benchmark 由 engingcore 自身覆盖。 / VotingEngine::retry_passed_proposal, benchmark is covered by engingcore itself.
    #[benchmark]
    fn propose_safety_fund_transfer() {
        use frame_support::traits::Get;
        let nrc = &primitives::cid::country::country_cb::COUNTRY_CB[0];
        let caller = frame_benchmarking::account(nrc.cid_number, 0, 0);
        let cid: engingcore::CidNumber = nrc.cid_number.as_bytes().to_vec().try_into().unwrap();
        let role: engingcore::RoleCode = primitives::governance_skeleton::ROLE_CODE_COMMITTEE_MEMBER
            .to_vec()
            .try_into()
            .unwrap();
        let fund = decode_account::<T>(primitives::cid::country::country_cb::SAFETY_FUND_ACCOUNT);
        let fee = decode_account::<T>(nrc.fee_account);
        let beneficiary = beneficiary_account_id::<T>();
        drop(T::Currency::make_free_balance_be(
            &fund,
            1_000_000_000u128.saturated_into(),
        ));
        drop(T::Currency::make_free_balance_be(
            &fee,
            1_000_000_000u128.saturated_into(),
        ));
        let remark = sp_runtime::Vec::from_iter((0..T::MaxRemarkLen::get()).map(|_| b'r'))
            .try_into()
            .unwrap();
        #[extrinsic_call]
        _(
            RawOrigin::Signed(caller),
            cid,
            role,
            fund,
            beneficiary,
            111u128.saturated_into(),
            remark,
        );
        assert!(crate::SafetyFundProposalActions::<T>::contains_key(
            last_proposal_id::<T>()
        ));
    }

    #[benchmark]
    fn propose_sweep_to_main() {
        // 费用归集协议只允许NRC/PRB；PRC不能作为归集发起机构。 / The cost collection agreement only allows NRC/PRB; PRC cannot be used as the initiator of collection.
        let entry = &COUNTRY_CB[0];
        let caller = frame_benchmarking::account(entry.cid_number, 0, 0);
        let cid = entry.cid_number.as_bytes().to_vec().try_into().unwrap();
        let fee = decode_account::<T>(entry.fee_account);
        let role: engingcore::RoleCode = primitives::governance_skeleton::ROLE_CODE_COMMITTEE_MEMBER
            .to_vec()
            .try_into()
            .unwrap();
        drop(T::Currency::make_free_balance_be(
            &fee,
            1_000_000_000u128.saturated_into(),
        ));
        #[extrinsic_call]
        _(
            RawOrigin::Signed(caller),
            cid,
            role,
            fee,
            111u128.saturated_into(),
        );
        assert!(crate::SweepProposalActions::<T>::contains_key(
            last_proposal_id::<T>()
        ));
    }
    #[benchmark]
    fn terminal_callback() {
        use frame_support::traits::Get;
        let nrc = &primitives::cid::country::country_cb::COUNTRY_CB[0];
        let caller = frame_benchmarking::account(nrc.cid_number, 0, 0);
        let cid: engingcore::CidNumber = nrc.cid_number.as_bytes().to_vec().try_into().unwrap();
        let role: engingcore::RoleCode = primitives::governance_skeleton::ROLE_CODE_COMMITTEE_MEMBER
            .to_vec()
            .try_into()
            .unwrap();
        let fund = decode_account::<T>(primitives::cid::country::country_cb::SAFETY_FUND_ACCOUNT);
        let fee = decode_account::<T>(nrc.fee_account);
        drop(T::Currency::make_free_balance_be(
            &fund,
            1000000000u128.saturated_into(),
        ));
        drop(T::Currency::make_free_balance_be(
            &fee,
            1000000000u128.saturated_into(),
        ));
        let remark = sp_runtime::sp_std::vec![b'r';T::MaxRemarkLen::get() as usize]
            .try_into()
            .unwrap();
        let id = engingcore::Pallet::<T>::next_proposal_id();
        Pallet::<T>::propose_safety_fund_transfer(
            RawOrigin::Signed(caller).into(),
            cid,
            role,
            fund,
            beneficiary_account_id::<T>(),
            111u128.saturated_into(),
            remark,
        )
        .unwrap();
        #[block]
        {
            <crate::InternalVoteExecutor<T> as engingcore::InternalVoteResultCallback>::on_execution_failed_terminal(id).unwrap();
        }
        assert!(!crate::SafetyFundProposalActions::<T>::contains_key(id));
        assert!(!crate::SweepProposalActions::<T>::contains_key(id));
    }
}
