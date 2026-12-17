//! 机构公民付出款的发起、签署和结算。

use frame_support::{
    BoundedVec, ensure,
    traits::{Get, Time},
    weights::Weight,
};
use sp_runtime::{
    DispatchError, DispatchResult,
    traits::{BlakeTwo256, Hash},
};

use crate::{
    AccountPolicy, Config, Error, Event, MAX_ORG_PAYOUT_SIGNERS, NextOrgPayoutId, OrgPayoutActor,
    OrgPayoutByNumber, OrgPayoutCount, OrgPayoutOf, OrgPayoutReceipt, OrgPayoutReceipts,
    OrgPayoutRequest, OrgPayoutRequests, Pallet, RecipientCid, RecipientSubject,
};

fn validate<T: Config>(cid: crate::RecipientCid, payout: &OrgPayoutOf<T>) -> DispatchResult {
    ensure!(T::AccountPolicy::ready(), Error::<T>::Unavailable);
    ensure!(payout.amount > 0, Error::<T>::ZeroAmount);
    ensure!(
        payout.source_account_id != payout.recipient_account_id,
        Error::<T>::SelfPayment
    );
    ensure!(
        T::Clock::now() < payout.valid_until_ms,
        Error::<T>::AuthorizationExpired
    );
    ensure!(
        T::AccountPolicy::eligible_recipient(
            &RecipientSubject::Institution(cid),
            &payout.source_account_id
        ),
        Error::<T>::AccountMismatch
    );
    ensure!(
        genesis::core_const::calculate_onchain_fee(payout.amount) <= payout.max_fee,
        Error::<T>::PayoutFeeLimit
    );
    Ok(())
}

impl<T: Config> Pallet<T> {
    pub(crate) fn org_payout_weight() -> Weight {
        T::DbWeight::get()
            .reads_writes(70, 36)
            .saturating_add(Weight::from_parts(1_200_000_000, 850_000))
    }

    fn administrator(
        who: &T::AccountId,
        institution: &RecipientCid,
    ) -> Result<(RecipientCid, [u8; 32], u32), DispatchError> {
        let person = T::AccountPolicy::person_cid(who).ok_or(Error::<T>::Unauthorized)?;
        let mut roster = T::AccountPolicy::account_administrator_roster(institution);
        let minimum = entitybase::roles::ACCOUNT_ADMINISTRATOR.seats.min as usize;
        ensure!(
            (minimum..=MAX_ORG_PAYOUT_SIGNERS as usize).contains(&roster.len()),
            Error::<T>::InvalidAdministratorRoster
        );
        roster.sort_unstable_by(|a, b| a.0.cmp(&b.0));
        ensure!(
            roster.windows(2).all(|pair| pair[0].0 != pair[1].0),
            Error::<T>::InvalidAdministratorRoster
        );
        ensure!(
            roster
                .binary_search_by(|entry| entry.0.cmp(&person))
                .is_ok(),
            Error::<T>::Unauthorized
        );
        Ok((
            person,
            BlakeTwo256::hash_of(&roster).into(),
            roster.len() as u32 / 2 + 1,
        ))
    }

    pub(crate) fn start_org_payout(
        who: T::AccountId,
        actor: OrgPayoutActor,
        payout: OrgPayoutOf<T>,
    ) -> DispatchResult {
        ensure!(
            actor.role.as_slice() == entitybase::roles::ROLE_CODE_ACCOUNT_ADMINISTRATOR,
            Error::<T>::Unauthorized
        );
        let institution = actor.cid;
        let (person, roster_hash, required) = Self::administrator(&who, &institution)?;
        validate::<T>(institution.clone(), &payout)?;
        let payout_id = NextOrgPayoutId::<T>::get();
        let next = payout_id
            .checked_add(1)
            .ok_or(Error::<T>::OrgPayoutIdExhausted)?;
        let number = OrgPayoutCount::<T>::get(&institution)
            .checked_add(1)
            .ok_or(Error::<T>::OrgPayoutIdExhausted)?;
        let mut signers = BoundedVec::default();
        signers
            .try_push(person.clone())
            .map_err(|_| Error::<T>::InvalidAdministratorRoster)?;
        OrgPayoutRequests::<T>::insert(
            &institution,
            payout_id,
            OrgPayoutRequest {
                payout,
                roster_hash,
                required,
                signers,
                executed_at: None,
            },
        );
        OrgPayoutCount::<T>::insert(&institution, number);
        OrgPayoutByNumber::<T>::insert(&institution, number, payout_id);
        NextOrgPayoutId::<T>::put(next);
        Self::deposit_event(Event::OrgPayoutRequested {
            institution,
            payout_id,
            person,
            required,
        });
        Ok(())
    }

    pub(crate) fn approve_org_payout(
        who: T::AccountId,
        institution: RecipientCid,
        payout_id: u128,
        payout: OrgPayoutOf<T>,
    ) -> DispatchResult {
        OrgPayoutRequests::<T>::try_mutate(&institution, payout_id, |entry| {
            let request = entry.as_mut().ok_or(Error::<T>::OrgPayoutMissing)?;
            ensure!(request.payout == payout, Error::<T>::OrgPayoutMismatch);
            ensure!(
                request.executed_at.is_none(),
                Error::<T>::OrgPayoutAlreadyExecuted
            );
            let (person, roster_hash, required) = Self::administrator(&who, &institution)?;
            ensure!(
                request.roster_hash == roster_hash && request.required == required,
                Error::<T>::AdministratorRosterChanged
            );
            ensure!(
                !request.signers.contains(&person),
                Error::<T>::DuplicateApproval
            );
            validate::<T>(institution.clone(), &payout)?;
            request
                .signers
                .try_push(person.clone())
                .map_err(|_| Error::<T>::InvalidAdministratorRoster)?;
            let signed = request.signers.len() as u32;
            Self::deposit_event(Event::OrgPayoutSigned {
                institution: institution.clone(),
                payout_id,
                person,
                signed,
            });
            if signed == required {
                let paid = Self::settle_payout(
                    &payout.source_account_id,
                    payout.recipient_account_id,
                    payout.amount,
                    payout.max_fee,
                )?;
                let receipt = OrgPayoutReceipt {
                    source_account_id: payout.source_account_id,
                    payout: paid,
                };
                request.executed_at = Some(frame_system::Pallet::<T>::block_number());
                OrgPayoutReceipts::<T>::insert(&institution, payout_id, &receipt);
                Self::deposit_event(Event::OrgPayoutExecuted {
                    institution: institution.clone(),
                    payout_id,
                    receipt,
                });
            }
            Ok(())
        })
    }

    pub fn can_sign_org_payout(
        who: &T::AccountId,
        institution: &RecipientCid,
        payout_id: u128,
    ) -> bool {
        let Some(request) = OrgPayoutRequests::<T>::get(institution, payout_id) else {
            return false;
        };
        request.executed_at.is_none()
            && Self::administrator(who, institution).is_ok_and(|(person, hash, required)| {
                hash == request.roster_hash
                    && required == request.required
                    && !request.signers.contains(&person)
            })
            && validate::<T>(institution.clone(), &request.payout).is_ok()
    }
}
