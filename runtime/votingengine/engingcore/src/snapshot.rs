//! 冻结机构岗位投票人快照，提供资格和票据查询。 / Freeze institutional role voters and expose their eligibility and tickets.

use frame_support::{
    pallet_prelude::{BoundedVec, DispatchResult},
    traits::Get,
    weights::Weight,
};

use crate::pallet::{
    self, Error, InstitutionTicketCountSnapshot, ProposalVotePlans, RoleVoters,
};
use crate::types::{AuthorizationSubject, CidNumber};
use crate::CitizenIdentityReader;

impl<T: pallet::Config> pallet::Pallet<T> {
    /// 冻结资格及当前人员绑定查询的保守附加预算，非新实测基准；个人票不使用。 / The conservative additional budget for frozen qualifications and current personnel binding inquiries is not the new actual measurement benchmark; personal tickets are not used.
    pub fn frozen_vote_weight() -> Weight {
        Weight::from_parts(
            1_000_000_000,
            u64::from(T::MaxSnapshotVoters::get())
                .saturating_mul(40)
                .saturating_add(8192),
        )
        .saturating_add(T::DbWeight::get().reads(4))
    }
    /// 机构建案的人员绑定与岗位快照预算。 / Personnel binding and post snapshot budget of the institution's case.
    pub fn frozen_snapshot_weight(persons: u32, subjects: u32) -> Weight {
        if subjects == 0 {
            return Weight::zero();
        }
        Weight::from_parts(1_000_000_000, 4000)
            .saturating_mul(subjects.into())
            .saturating_add(
                Weight::from_parts(10_000_000, 40)
                    .saturating_mul(u64::from(persons).saturating_mul(subjects.into())),
            )
            .saturating_add(Weight::from_parts(0, 6000).saturating_mul(persons.into()))
            .saturating_add(
                T::DbWeight::get().reads_writes(
                    (u64::from(persons).saturating_mul(3).saturating_add(3))
                        .saturating_mul(subjects.into()),
                    subjects.into(),
                ),
            )
    }

    /// 解析签名钱包的当前人员 CID，并验证该人员属于指定提案和机构岗位。 / Analyze the current person CID of the signature wallet, and verify that the person belongs to the designated proposal and institutional position.
    pub fn resolve_snapshot_voter(
        proposal_id: u128,
        subject: &AuthorizationSubject<CidNumber, crate::types::RoleCode, T::AccountId>,
        who: &T::AccountId,
    ) -> Option<CidNumber> {
        let AuthorizationSubject::Institution(role) = subject else {
            return None;
        };
        let person_cid = T::CitizenIdentityReader::person_cid(who)?;
        let persons = RoleVoters::<T>::get(proposal_id, role)?;
        persons.binary_search(&person_cid).is_ok().then_some(person_cid)
    }

    pub fn is_subject_voter_in_snapshot(
        proposal_id: u128,
        subject: AuthorizationSubject<CidNumber, crate::types::RoleCode, T::AccountId>,
        who: &T::AccountId,
    ) -> bool {
        Self::resolve_snapshot_voter(proposal_id, &subject, who).is_some()
    }

    /// 查询指定岗位的冻结人员数量。 / Check the number of frozen personnel in the designated position.
    pub fn subject_voters_len(
        proposal_id: u128,
        subject: AuthorizationSubject<CidNumber, crate::types::RoleCode, T::AccountId>,
    ) -> Option<u32> {
        let AuthorizationSubject::Institution(role) = subject else {
            return None;
        };
        RoleVoters::<T>::decode_len(proposal_id, role).map(|len| len as u32)
    }

    /// 查询某机构冻结的岗位票据总数。 / Check the total number of post bills frozen by an institution.
    pub fn institution_ticket_count(proposal_id: u128, cid_number: CidNumber) -> Option<u32> {
        InstitutionTicketCountSnapshot::<T>::get(proposal_id, cid_number)
    }

    /// 判断账户是否持有提案任一冻结机构岗位，仅用于重试、取消等非记票权限。 / Judge whether the account holds any frozen institutional position of the proposal, which is only used for non-ticketing permissions such as retry and cancellation.
    pub fn is_any_institution_voter_in_snapshot(proposal_id: u128, who: &T::AccountId) -> bool {
        ProposalVotePlans::<T>::get(proposal_id)
            .map(|plan| {
                plan.voter_subjects.iter().any(|subject| {
                    matches!(subject, AuthorizationSubject::Institution(_))
                        && Self::is_subject_voter_in_snapshot(proposal_id, subject.clone(), who)
                })
            })
            .unwrap_or(false)
    }

    /// 按机构和岗位冻结人员名单，整案拒绝缺绑定、重复或超限的人员。 / The list of personnel is frozen according to the institution and position, and the whole case rejects the shortage of binding, duplicate or exceeding the limit of personnel.
    pub fn snapshot_role_voters(
        proposal_id: u128,
        subject: AuthorizationSubject<CidNumber, crate::types::RoleCode, T::AccountId>,
        voters: sp_std::vec::Vec<sp_std::vec::Vec<u8>>,
    ) -> DispatchResult {
        let AuthorizationSubject::Institution(role) = subject else {
            return Err(Error::<T>::InvalidVotePlan.into());
        };
        frame_support::ensure!(!RoleVoters::<T>::contains_key(proposal_id, &role), Error::<T>::VotePlanAlreadyBound);
        frame_support::ensure!(!voters.is_empty(), Error::<T>::MissingVoterSnapshot);
        frame_support::ensure!(voters.len() <= T::MaxSnapshotVoters::get() as usize, Error::<T>::InvalidInstitution);
        let mut persons = voters.into_iter().map(|raw| {
            let cid = CidNumber::try_from(raw).map_err(|_| Error::<T>::InvalidInstitution)?;
            T::CitizenIdentityReader::person_account(&cid).ok_or(Error::<T>::MissingVoterSnapshot)?;
            Ok::<_, Error<T>>(cid)
        }).collect::<Result<sp_std::vec::Vec<_>, _>>()?;
        persons.sort_unstable();
        frame_support::ensure!(persons.windows(2).all(|pair| pair[0] != pair[1]), Error::<T>::InvalidInstitution);
        let persons = BoundedVec::<CidNumber, T::MaxSnapshotVoters>::try_from(persons)
            .map_err(|_| Error::<T>::InvalidInstitution)?;
        let current = InstitutionTicketCountSnapshot::<T>::get(proposal_id, &role.cid_number).unwrap_or_default();
        let updated = current.checked_add(persons.len() as u32).ok_or(Error::<T>::InvalidInstitution)?;
        InstitutionTicketCountSnapshot::<T>::insert(proposal_id, &role.cid_number, updated);
        RoleVoters::<T>::insert(proposal_id, role, persons);
        Ok(())
    }
}
