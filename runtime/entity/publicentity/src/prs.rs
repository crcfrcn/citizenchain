//! 总统府专属授权、对外岗位配置和首任初始化。 / Presidential Office authorization, external role configuration, and initial appointments.

use codec::Encode;
use manage::approval::approval_signers;
use voteengine::CitizenIdentityReader as _;
use entitybase::configuration::{
    ConfigurationRequest, ConfigurationSigner, ConfigurationState, RoleApproval,
};
use entitybase::institution::presidential_office_cid;
use entitybase::roles::{ROLE_CODE_LEGAL_REPRESENTATIVE, ROLE_CODE_PRESIDENT, ROLE_NAME_PRESIDENT};
use entitybase::{InstitutionRoleMutation, InstitutionRoleQuery, RegistryAuthority as _};
use frame_support::{
    ensure,
    traits::{Get, UnixTime},
};
use genesis::cid::{
    code::{
        admin_level, institution_code_from_cid_number, is_government_appointment_code, AdminLevel,
    },
    country::country_zf::FEDERAL_REGISTRY_CID,
};
use sp_runtime::{
    traits::{BlakeTwo256, Hash},
    DispatchResult,
};
use sp_std::{collections::btree_set::BTreeSet, vec::Vec};

use crate::{
    AppointmentRevision, CidNumberOf, Config, ConfigurationRevision, Error,
    InstitutionRegistrarByCid, InstitutionRoleAssignments, Institutions, Pallet, RoleAssignmentsOf,
    RoleCodeOf,
};

pub fn presidential_configuration_message<HashValue: Encode>(
    genesis: &HashValue,
    target: &[u8],
    request: &ConfigurationRequest,
    signer: &ConfigurationSigner,
) -> [u8; 32] {
    BlakeTwo256::hash_of(&(
        genesis::sign::PRESIDENTIAL_CONFIGURATION_DOMAIN,
        genesis,
        target,
        request,
        signer,
    ))
    .into()
}

impl<T: Config> Pallet<T> {
    /// 总统府用本府通用联署治理，对外双签核查联邦政府类型与真实登记归属。
    /// External approval requires a federal executive target and its recorded federal registrar.
    fn presidential_target(cid: &CidNumberOf<T>) -> Option<CidNumberOf<T>> {
        let code = Institutions::<T>::get(cid)?.institution_code;
        let parsed_code = core::str::from_utf8(cid)
            .ok()
            .and_then(institution_code_from_cid_number)?;
        if parsed_code != code || cid.as_slice() == presidential_office_cid() {
            return None;
        }
        let federal = FEDERAL_REGISTRY_CID.as_bytes();
        let registrar = InstitutionRegistrarByCid::<T>::get(cid)?;
        (registrar.as_slice() == federal
            && (cid.as_slice() == federal
                || (matches!(
                    admin_level(&code),
                    Some(AdminLevel::National | AdminLevel::Province)
                ) && is_government_appointment_code(&code))))
        .then_some(registrar)
    }

    pub(crate) fn presidential_target_signers(
        who: &T::AccountId,
        cid: &CidNumberOf<T>,
        actor: &CidNumberOf<T>,
        role: &RoleCodeOf,
    ) -> Option<Vec<ConfigurationSigner>> {
        Self::presidential_target(cid)?;
        Self::presidential_approval_roster(who, actor, role)
    }

    pub(crate) fn presidential_appointment_quorum(
        signers: &[ConfigurationSigner],
        signed: &BTreeSet<ConfigurationSigner>,
    ) -> Option<bool> {
        signers
            .iter()
            .any(|signer| signer.role == ROLE_CODE_PRESIDENT)
            .then(|| signers.len() == 2 && signed.len() == 2)
    }

    pub(crate) fn presidential_role_mutation_allowed(
        cid: &CidNumberOf<T>,
        mutation: &InstitutionRoleMutation,
    ) -> bool {
        match mutation {
            InstitutionRoleMutation::Create { role_name, .. } => {
                cid.as_slice() != presidential_office_cid()
                    || role_name.as_slice() != ROLE_NAME_PRESIDENT
            }
            InstitutionRoleMutation::Rename { role_code, .. }
            | InstitutionRoleMutation::Configure { role_code, .. }
            | InstitutionRoleMutation::Delete { role_code } => {
                role_code.as_slice() != ROLE_CODE_PRESIDENT
            }
        }
    }

    /// 签署状态绑定目标、登记局、修订号和总统府的两个有效任职。
    /// Bind the target, registrar, revisions, and both current Presidential Office assignments.
    pub fn presidential_configuration_review(
        who: &T::AccountId,
        cid: &CidNumberOf<T>,
        actor: &CidNumberOf<T>,
        role: &RoleCodeOf,
    ) -> Option<ConfigurationState> {
        let registrar = Self::presidential_target(cid)?;
        let signers = Self::presidential_approval_roster(who, actor, role)?;
        let hash = entitybase::institution_governance::registration_state_hash(
            genesis::sign::PRESIDENTIAL_CONFIGURATION_DOMAIN,
            &(
                cid,
                registrar,
                Self::registration_state_hash(cid).ok()?,
                ConfigurationRevision::<T>::get(cid),
                AppointmentRevision::<T>::get(cid),
                actor,
                &signers,
            ),
        );
        Some(ConfigurationState { hash, signers })
    }

    pub(crate) fn apply_presidential_configuration(
        who: T::AccountId,
        cid: CidNumberOf<T>,
        role: RoleCodeOf,
        request: ConfigurationRequest,
        approvals: Vec<RoleApproval<T::AccountId>>,
    ) -> DispatchResult {
        ensure!(
            request.expires_at > <T::TimeProvider as UnixTime>::now().as_secs(),
            Error::<T>::StalePolicyState
        );
        ensure!(
            request.encoded_size() <= <T as voteengine::Config>::MaxProposalDataLen::get() as usize,
            Error::<T>::TooManyGovernanceChanges
        );
        ensure!(
            request.change.assignment_changes.is_empty()
                && request
                    .change
                    .policy
                    .as_ref()
                    .is_none_or(|policy| policy.threshold.is_none())
                && request
                    .change
                    .role_mutations
                    .iter()
                    .all(|mutation| match mutation {
                        InstitutionRoleMutation::Create { assignments, .. } =>
                            assignments.is_empty(),
                        _ => true,
                    }),
            Error::<T>::InstitutionPolicyDenied
        );
        let actor = CidNumberOf::<T>::try_from(presidential_office_cid().to_vec())
            .map_err(|_| Error::<T>::InvalidCidNumber)?;
        let state = Self::presidential_configuration_review(&who, &cid, &actor, &role)
            .ok_or(Error::<T>::PermissionDenied)?;
        ensure!(state.hash == request.expected, Error::<T>::StalePolicyState);

        let genesis = frame_system::Pallet::<T>::block_hash(
            frame_system::pallet_prelude::BlockNumberFor::<T>::default(),
        );
        let signed = approval_signers(
            &state.signers,
            &approvals,
            &who,
            &role,
            |wallet| T::CitizenIdentityReader::person_cid(wallet).map(|person| person.to_vec()),
            |wallet, signer, signature| {
                T::RegistryAuthority::verify_role_signature(
                    wallet,
                    &presidential_configuration_message(&genesis, &cid, &request, signer),
                    signature,
                )
            },
        );
        ensure!(
            signed.is_some_and(|signed| {
                Self::presidential_appointment_quorum(&state.signers, &signed) == Some(true)
            }),
            Error::<T>::PermissionDenied
        );
        Self::commit_configuration(cid, request)
    }

    fn presidential_approval_roster(
        who: &T::AccountId,
        actor: &CidNumberOf<T>,
        role: &RoleCodeOf,
    ) -> Option<Vec<ConfigurationSigner>> {
        if actor.as_slice() != presidential_office_cid()
            || !matches!(
                role.as_slice(),
                ROLE_CODE_LEGAL_REPRESENTATIVE | ROLE_CODE_PRESIDENT
            )
            || !Self::is_active_assignment(actor, who, role)
        {
            return None;
        }
        [ROLE_CODE_LEGAL_REPRESENTATIVE, ROLE_CODE_PRESIDENT]
            .into_iter()
            .map(|role| {
                let people = Self::snapshot_role_persons(actor, role);
                let [person] = people.as_slice() else {
                    return None;
                };
                Some(ConfigurationSigner {
                    role: role.to_vec(),
                    person: person.clone(),
                })
            })
            .collect()
    }

    /// 只在获准的 Runtime 升级配置中初始化总统府岗位和首任法代。 / Initialize the Presidential Office roles during the authorized runtime upgrade.
    #[frame_support::transactional]
    pub fn initialize_presidential_office() -> DispatchResult {
        use genesis::genesis::{
            LEGAL_REPRESENTATIVE_CITIZEN_CID_NUMBER, LEGAL_REPRESENTATIVE_FAMILY_NAME,
            LEGAL_REPRESENTATIVE_GIVEN_NAME,
        };
        let cid = CidNumberOf::<T>::try_from(presidential_office_cid().to_vec())
            .map_err(|_| Error::<T>::InvalidCidNumber)?;
        if crate::pallet::PresidentialOfficeInitialized::<T>::get() {
            return Ok(());
        }
        Self::store_vacant_genesis_role(&cid, entitybase::roles::PRESIDENT)?;
        let lr = RoleCodeOf::truncate_from(ROLE_CODE_LEGAL_REPRESENTATIVE.to_vec());
        Self::store_role_permissions_from_fixed_directory(&cid, &lr)?;
        let person_cid = LEGAL_REPRESENTATIVE_CITIZEN_CID_NUMBER.as_bytes();
        if !Self::has_person_binding(person_cid) {
            return Ok(());
        }
        let president = RoleCodeOf::truncate_from(ROLE_CODE_PRESIDENT.to_vec());
        let reference = entitybase::institution_governance::registration_reference(
            b"prs-first-appointments",
            &(&cid, person_cid),
        );
        let info = Institutions::<T>::get(&cid).ok_or(Error::<T>::InstitutionNotFound)?;
        if info.legal_representative.is_none()
            && InstitutionRoleAssignments::<T>::get(&cid, &lr).is_empty()
        {
            Self::appoint_representative(
                &cid,
                entitybase::InstitutionLegalRepresentativeChange::Set {
                    family_name: LEGAL_REPRESENTATIVE_FAMILY_NAME.as_bytes().to_vec(),
                    given_name: LEGAL_REPRESENTATIVE_GIVEN_NAME.as_bytes().to_vec(),
                    person_cid: person_cid.to_vec(),
                },
                reference,
            )?;
        }
        if InstitutionRoleAssignments::<T>::get(&cid, &president).is_empty() {
            let role = Self::role_definition(&cid, &president)
                .ok_or(Error::<T>::AssignmentRoleNotFound)?;
            let appointment =
                Self::appointment_record(&role, person_cid.to_vec(), 0, 0, reference)?;
            let mut rows = RoleAssignmentsOf::<T>::default();
            rows.try_push(appointment)
                .map_err(|_| Error::<T>::TooManyInstitutionAssignments)?;
            InstitutionRoleAssignments::<T>::insert(&cid, &president, rows);
        }
        crate::pallet::PresidentialOfficeInitialized::<T>::put(true);
        Ok(())
    }
}
