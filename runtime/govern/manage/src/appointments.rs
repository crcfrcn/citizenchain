//! 系统岗位任职审批。 / System-role appointment approvals.

use alloc::vec::Vec;
use entitybase::{
    appointments::{SystemAppointment, SystemAppointmentRequest},
    configuration::{
        ConfigurationSigner, ConfigurationState,
        GovernanceMode, RoleApproval,
    },
};
use frame_support::{
    ensure,
    traits::{Get, UnixTime},
    weights::Weight,
};
use frame_system::pallet_prelude::BlockNumberFor;
use sp_runtime::DispatchResult;

use crate::approval::{approval_signers, governance_quorum};
use crate::{Config, Error, Pallet};

/// Runtime 按唯一机构记录选择业务存储。 / The Runtime routes to the institution's owning storage.
pub trait Institutions<AccountId> {
    fn state(cid: &[u8]) -> Option<ConfigurationState>;
    fn administrator_count(cid: &[u8]) -> u64;
    fn person(who: &AccountId) -> Option<Vec<u8>>;
    fn verify(who: &AccountId, hash: &[u8; 32], signature: &[u8]) -> bool;
    fn appoint(who: AccountId, cid: &[u8], change: SystemAppointment) -> DispatchResult;
}

impl<T: Config> Pallet<T> {
    pub fn governance_state(cid: &[u8]) -> Option<ConfigurationState> {
        T::Institutions::state(cid)
    }

    pub(crate) fn roster_weight(cid: &[u8]) -> Weight {
        let count = T::Institutions::administrator_count(cid);
        T::DbWeight::get()
            .reads(15 + count.saturating_mul(4))
            .saturating_add(Weight::from_parts(90_000_000, 9_000).saturating_mul(count))
    }

    pub(crate) fn appointment_weight(
        cid: &[u8],
        request: &SystemAppointmentRequest,
        approvals: usize,
    ) -> Weight {
        let people = match &request.change {
            SystemAppointment::AccountAdministrators(people) => people.len(),
            SystemAppointment::RegistryCommissioners(people) => people.len(),
            _ => 1,
        } as u64;
        Self::roster_weight(cid)
            .saturating_add(Weight::from_parts(400_000_000, 180_000))
            .saturating_add(
                Weight::from_parts(1_000_000_000, 100_000).saturating_mul(approvals as u64),
            )
            .saturating_add(Weight::from_parts(90_000_000, 9_000).saturating_mul(people))
            .saturating_add(T::DbWeight::get().reads_writes(8 + people.saturating_mul(4), 6))
    }

    pub(crate) fn verify_approvals(
        roster: &[ConfigurationSigner],
        mode: GovernanceMode,
        who: &T::AccountId,
        role: &[u8],
        approvals: &[RoleApproval<T::AccountId>],
        digest: impl Fn(&ConfigurationSigner) -> [u8; 32],
    ) -> DispatchResult {
        let signed = approval_signers(
            roster,
            approvals,
            who,
            role,
            T::Institutions::person,
            |wallet, signer, proof| T::Institutions::verify(wallet, &digest(signer), proof),
        )
        .ok_or(Error::<T>::InvalidApprovals)?;
        ensure!(
            governance_quorum(mode, roster, &signed),
            Error::<T>::InvalidApprovals
        );
        Ok(())
    }

    #[frame_support::transactional]
    pub(crate) fn appoint(
        who: T::AccountId,
        cid: &[u8],
        role: &[u8],
        mode: GovernanceMode,
        request: SystemAppointmentRequest,
        approvals: &[RoleApproval<T::AccountId>],
    ) -> DispatchResult {
        ensure!(
            request.change.is_system_role(),
            Error::<T>::InvalidApprovals
        );
        let state = Self::governance_state(cid).ok_or(Error::<T>::UnknownInstitution)?;
        ensure!(
            state.hash == request.expected && request.expires_at > T::TimeProvider::now().as_secs(),
            Error::<T>::StaleAppointment
        );
        let genesis = frame_system::Pallet::<T>::block_hash(BlockNumberFor::<T>::default());
        Self::verify_approvals(&state.signers, mode, &who, role, approvals, |signer| {
            entitybase::appointments::system_appointment_message(
                &genesis, mode, cid, &request, signer,
            )
        })?;
        T::Institutions::appoint(who, cid, request.change)
    }
}
