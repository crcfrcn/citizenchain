//! 机构系统岗位联署和 GRANDPA 密钥管理。 / Institutional system-role approvals and GRANDPA key management.
#![cfg_attr(not(feature = "std"), no_std)]

extern crate alloc;

mod appointments;
pub mod approval;
pub mod grandpakey;
pub use appointments::Institutions;
pub use grandpakey::{
    GrandpaCid, GrandpaKeyChange, GrandpaKeyChangeKind, GrandpaKeyProofPayload, GrandpaRole,
    PendingGrandpaKeyChangeState,
};
pub use pallet::*;

#[frame_support::pallet]
pub mod pallet {
    use crate::{
        grandpakey::GrandpaWeightInfo, GrandpaCid, GrandpaKeyChange, GrandpaKeyChangeKind,
        GrandpaRole, Institutions, PendingGrandpaKeyChangeState,
    };
    use alloc::vec::Vec;
    use entitybase::{
        appointments::SystemAppointmentRequest,
        configuration::{GovernanceMode, RoleApproval},
    };
    use frame_support::{pallet_prelude::*, traits::UnixTime};
    use frame_system::pallet_prelude::*;

    #[pallet::config]
    pub trait Config: frame_system::Config + pallet_grandpa::Config {
        type RuntimeEvent: From<Event<Self>> + IsType<<Self as frame_system::Config>::RuntimeEvent>;
        type Institutions: crate::Institutions<Self::AccountId>;
        type TimeProvider: UnixTime;
        type GrandpaChangeDelay: Get<BlockNumberFor<Self>>;
        type GrandpaWeightInfo: GrandpaWeightInfo;
    }

    #[pallet::pallet]
    pub struct Pallet<T>(_);

    #[pallet::storage]
    pub type CurrentGrandpaKeys<T> =
        StorageMap<_, Blake2_128Concat, GrandpaCid, [u8; 32], OptionQuery>;
    #[pallet::storage]
    pub type GrandpaKeyOwnerByKey<T> =
        StorageMap<_, Blake2_128Concat, [u8; 32], GrandpaCid, OptionQuery>;
    #[pallet::storage]
    pub type ReservedGrandpaKeys<T> =
        StorageMap<_, Blake2_128Concat, [u8; 32], GrandpaCid, OptionQuery>;
    #[pallet::storage]
    pub type NextGrandpaKeyProofNonce<T> =
        StorageMap<_, Blake2_128Concat, GrandpaCid, u64, ValueQuery>;
    #[pallet::storage]
    pub type PendingGrandpaKeyChange<T: Config> =
        StorageValue<_, PendingGrandpaKeyChangeState<T::AccountId, BlockNumberFor<T>>, OptionQuery>;

    #[pallet::genesis_config]
    #[derive(frame_support::DefaultNoBound)]
    pub struct GenesisConfig<T: Config> {
        pub registered_keys: Vec<(GrandpaCid, [u8; 32])>,
        pub _phantom: core::marker::PhantomData<T>,
    }

    #[pallet::genesis_build]
    impl<T: Config> BuildGenesisConfig for GenesisConfig<T> {
        fn build(&self) {
            for (cid, key) in &self.registered_keys {
                assert!(
                    !CurrentGrandpaKeys::<T>::contains_key(cid)
                        && !GrandpaKeyOwnerByKey::<T>::contains_key(key),
                    "GRANDPA 初始登记重复"
                );
                assert!(
                    crate::grandpakey::valid_public_key(*key),
                    "GRANDPA 初始登记公钥无效"
                );
                CurrentGrandpaKeys::<T>::insert(cid, key);
                GrandpaKeyOwnerByKey::<T>::insert(key, cid);
            }
        }
    }

    #[pallet::hooks]
    impl<T: Config> Hooks<BlockNumberFor<T>> for Pallet<T> {
        fn on_initialize(_: BlockNumberFor<T>) -> Weight {
            Self::reconcile_pending_change()
        }
    }

    #[pallet::event]
    #[pallet::generate_deposit(pub(super) fn deposit_event)]
    pub enum Event<T: Config> {
        GrandpaKeyChangeScheduled {
            actor_cid_number: GrandpaCid,
            initiator_account_id: T::AccountId,
            old_public_key: [u8; 32],
            new_public_key: [u8; 32],
            proof_nonce: u64,
            change_kind: GrandpaKeyChangeKind,
            expected_set_id: u64,
            activate_at: BlockNumberFor<T>,
        },
        GrandpaKeyActivated {
            actor_cid_number: GrandpaCid,
            old_public_key: [u8; 32],
            new_public_key: [u8; 32],
            change_kind: GrandpaKeyChangeKind,
            expected_set_id: u64,
        },
    }

    #[pallet::error]
    pub enum Error<T> {
        UnknownInstitution,
        StaleAppointment,
        InvalidApprovals,
    }

    #[pallet::call]
    impl<T: Config> Pallet<T> {
        /// 法代参与、有效名册严格过半。 / The legal representative and a strict majority approve.
        #[pallet::call_index(0)]
        #[pallet::weight(Pallet::<T>::appointment_weight(&cid, request, approvals.len()))]
        pub fn lr_administrators(
            origin: OriginFor<T>,
            cid: GrandpaCid,
            role: GrandpaRole,
            request: SystemAppointmentRequest,
            approvals: Vec<RoleApproval<T::AccountId>>,
        ) -> DispatchResult {
            Self::appoint(
                ensure_signed(origin)?,
                &cid,
                &role,
                GovernanceMode::LrAdministrators,
                request,
                &approvals,
            )
        }

        /// 全体有效系统管理员签署。 / All effective system administrators approve.
        #[pallet::call_index(1)]
        #[pallet::weight(Pallet::<T>::appointment_weight(&cid, request, approvals.len()))]
        pub fn all_administrators(
            origin: OriginFor<T>,
            cid: GrandpaCid,
            role: GrandpaRole,
            request: SystemAppointmentRequest,
            approvals: Vec<RoleApproval<T::AccountId>>,
        ) -> DispatchResult {
            Self::appoint(
                ensure_signed(origin)?,
                &cid,
                &role,
                GovernanceMode::AllAdministrators,
                request,
                &approvals,
            )
        }

        #[pallet::call_index(2)]
        #[pallet::weight(T::GrandpaWeightInfo::grandpakey_change(T::Institutions::administrator_count(&cid), approvals.len() as u32))]
        pub fn grandpakey_change(
            origin: OriginFor<T>,
            cid: GrandpaCid,
            role: GrandpaRole,
            change: GrandpaKeyChange<BlockNumberFor<T>>,
            old_signature: [u8; 64],
            new_signature: [u8; 64],
            approvals: Vec<RoleApproval<T::AccountId>>,
        ) -> DispatchResult {
            Self::do_grandpakey_change(
                ensure_signed(origin)?,
                cid,
                role,
                change,
                Some(old_signature),
                new_signature,
                approvals,
            )
        }

        #[pallet::call_index(3)]
        #[pallet::weight(T::GrandpaWeightInfo::emergency_grandpakey_change(T::Institutions::administrator_count(&cid), approvals.len() as u32))]
        pub fn emergency_grandpakey_change(
            origin: OriginFor<T>,
            cid: GrandpaCid,
            role: GrandpaRole,
            change: GrandpaKeyChange<BlockNumberFor<T>>,
            new_signature: [u8; 64],
            approvals: Vec<RoleApproval<T::AccountId>>,
        ) -> DispatchResult {
            Self::do_grandpakey_change(
                ensure_signed(origin)?,
                cid,
                role,
                change,
                None,
                new_signature,
                approvals,
            )
        }
    }
}
