//! 由机构系统管理联署授权的 GRANDPA 换钥。 / GRANDPA key changes authorized by institutional governance signatures.

use alloc::vec::Vec;
use codec::{Decode, DecodeAll, DecodeWithMemTracking, Encode, MaxEncodedLen};
use curve25519_dalek::edwards::CompressedEdwardsY;
use entitybase::configuration::{ConfigurationSigner, GovernanceMode, RoleApproval};
use frame_support::{
    dispatch::DispatchResult,
    ensure,
    pallet_prelude::{BoundedVec, ConstU32},
    storage::{types::StorageValue, unhashed, with_storage_layer},
    traits::{Get, PalletInfoAccess, StorageInstance},
    weights::{Weight, WeightMeter},
};
use frame_system::pallet_prelude::BlockNumberFor;
use scale_info::TypeInfo;
use sp_consensus_grandpa::AuthorityId as GrandpaAuthorityId;
use sp_core::ed25519;
use sp_runtime::DispatchError;

use crate::{
    Config, CurrentGrandpaKeys, Event, GrandpaKeyOwnerByKey, NextGrandpaKeyProofNonce, Pallet,
    PendingGrandpaKeyChange, ReservedGrandpaKeys,
};

pub type GrandpaCid = BoundedVec<u8, ConstU32<{ genesis::core_const::CID_NUMBER_MAX_BYTES }>>;
pub type GrandpaRole = BoundedVec<u8, ConstU32<{ entitybase::INSTITUTION_ROLE_CODE_MAX_BYTES }>>;

#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    Encode,
    Decode,
    DecodeWithMemTracking,
    TypeInfo,
    MaxEncodedLen,
)]
pub enum GrandpaKeyChangeKind {
    RoutineRotation,
    EmergencyRecovery,
}

#[derive(
    Clone, Debug, PartialEq, Eq, Encode, Decode, DecodeWithMemTracking, TypeInfo, MaxEncodedLen,
)]
pub struct GrandpaKeyProofPayload<AccountId, BlockNumber, Hash> {
    pub genesis_hash: Hash,
    pub actor_cid_number: GrandpaCid,
    pub actor_role_code: GrandpaRole,
    pub initiator_account_id: AccountId,
    pub old_public_key: [u8; 32],
    pub new_public_key: [u8; 32],
    pub current_set_id: u64,
    pub proof_nonce: u64,
    pub proof_expires_at: BlockNumber,
    pub change_kind: GrandpaKeyChangeKind,
}

#[derive(Clone, Debug, PartialEq, Eq, Encode, Decode, DecodeWithMemTracking, TypeInfo)]
pub struct GrandpaKeyChange<BlockNumber> {
    pub mode: GovernanceMode,
    pub expected: [u8; 32],
    pub new_public_key: [u8; 32],
    pub proof_nonce: u64,
    pub proof_expires_at: BlockNumber,
}

#[derive(
    Clone, Debug, PartialEq, Eq, Encode, Decode, DecodeWithMemTracking, TypeInfo, MaxEncodedLen,
)]
pub struct PendingGrandpaKeyChangeState<AccountId, BlockNumber> {
    pub actor_cid_number: GrandpaCid,
    pub initiator_account_id: AccountId,
    pub old_public_key: [u8; 32],
    pub new_public_key: [u8; 32],
    pub proof_nonce: u64,
    pub change_kind: GrandpaKeyChangeKind,
    pub expected_set_id: u64,
    pub scheduled_at: BlockNumber,
    pub activate_at: BlockNumber,
}

pub fn proof_signing_digest<AccountId: Encode, BlockNumber: Encode, Hash: Encode>(
    proof: &GrandpaKeyProofPayload<AccountId, BlockNumber, Hash>,
) -> [u8; 32] {
    genesis::sign::signing_message(
        genesis::sign::OP_SIGN_GRANDPA_KEY_CHANGE,
        &proof.encode(),
    )
}

/// 机构钱包签名绑定完整换钥证明、管理方式、当前配置状态和签署岗位。 / Bind wallet approval to the key proof, mode, state and signing role.
pub fn approval_signing_digest<AccountId: Encode, BlockNumber: Encode, Hash: Encode>(
    proof: &GrandpaKeyProofPayload<AccountId, BlockNumber, Hash>,
    mode: &GovernanceMode,
    expected: &[u8; 32],
    signer: &ConfigurationSigner,
) -> [u8; 32] {
    let mut preimage = genesis::sign::GRANDPA_KEY_APPROVAL_DOMAIN.to_vec();
    (proof, mode, expected, signer).encode_to(&mut preimage);
    sp_io::hashing::blake2_256(&preimage)
}

fn verify_proof<AccountId: Encode, BlockNumber: Encode, Hash: Encode>(
    key: [u8; 32],
    signature: [u8; 64],
    proof: &GrandpaKeyProofPayload<AccountId, BlockNumber, Hash>,
) -> bool {
    sp_io::crypto::ed25519_verify(
        &ed25519::Signature::from_raw(signature),
        &proof_signing_digest(proof),
        &ed25519::Public::from_raw(key),
    )
}

pub fn valid_public_key(key: [u8; 32]) -> bool {
    key != [0; 32]
        && CompressedEdwardsY(key)
            .decompress()
            .is_some_and(|point| !point.is_small_order())
}

pub trait GrandpaWeightInfo {
    fn grandpakey_change(administrators: u64, approvals: u32) -> Weight;
    fn emergency_grandpakey_change(administrators: u64, approvals: u32) -> Weight;
}

/// 隔离最终块的 Wasm 实测覆盖 4–16 名管理员，超出样本仍用原保守计费。 / Finalized-snapshot Wasm measurements cover 4–16 administrators; larger inputs retain the previous conservative charge.
pub struct SubstrateGrandpaWeight<T>(core::marker::PhantomData<T>);

impl<T: frame_system::Config> SubstrateGrandpaWeight<T> {
    fn charge(base: u64, administrators: u64, approvals: u32) -> Weight {
        let approvals = u64::from(approvals);
        let db = T::DbWeight::get();
        let measured = Weight::from_parts(base, 20 * 1024)
            .saturating_add(Weight::from_parts(100_000_000, 1_024).saturating_mul(administrators))
            .saturating_add(Weight::from_parts(235_000_000, 1_024).saturating_mul(approvals))
            .saturating_add(
                db.reads_writes(
                    24u64
                        .saturating_add(administrators.saturating_mul(6))
                        .saturating_add(approvals),
                    5,
                ),
            );
        if administrators > 16 || approvals > 17 {
            let conservative = Weight::from_parts(550_000_000, 830_000)
                .saturating_add(
                    Weight::from_parts(1_000_000_000, 100_000).saturating_mul(approvals),
                )
                .saturating_add(
                    Weight::from_parts(90_000_000, 9_000).saturating_mul(administrators),
                )
                .saturating_add(
                    db.reads_writes(60u64.saturating_add(administrators.saturating_mul(4)), 5),
                );
            measured.max(conservative)
        } else {
            measured
        }
    }
}

impl<T: frame_system::Config> GrandpaWeightInfo for SubstrateGrandpaWeight<T> {
    fn grandpakey_change(administrators: u64, approvals: u32) -> Weight {
        Self::charge(850_000_000, administrators, approvals)
    }

    fn emergency_grandpakey_change(administrators: u64, approvals: u32) -> Weight {
        Self::charge(650_000_000, administrators, approvals)
    }
}

impl GrandpaWeightInfo for () {
    fn grandpakey_change(_: u64, _: u32) -> Weight {
        Weight::zero()
    }
    fn emergency_grandpakey_change(_: u64, _: u32) -> Weight {
        Weight::zero()
    }
}

impl<T: Config> Pallet<T> {
    #[allow(clippy::too_many_arguments)]
    #[frame_support::transactional]
    pub(crate) fn do_grandpakey_change(
        who: T::AccountId,
        cid: GrandpaCid,
        role: GrandpaRole,
        change: GrandpaKeyChange<BlockNumberFor<T>>,
        old_signature: Option<[u8; 64]>,
        new_signature: [u8; 64],
        approvals: Vec<RoleApproval<T::AccountId>>,
    ) -> DispatchResult {
        use genesis::cid::{
            code::{NRC, PRC},
            number::parse_cid_number_parts_bytes,
        };
        use sp_runtime::traits::Saturating;

        let institution = parse_cid_number_parts_bytes(&cid).map_err(DispatchError::Other)?;
        ensure!(
            matches!(institution.institution, NRC | PRC),
            "仅国家储委会和省储委会可以更换 GRANDPA 密钥"
        );
        let state =
            Self::governance_state(&cid).ok_or(DispatchError::Other("缺少系统管理签署名册"))?;
        ensure!(state.hash == change.expected, "系统管理状态已经变化");
        ensure!(
            PendingGrandpaKeyChange::<T>::get().is_none()
                && pallet_grandpa::Pallet::<T>::pending_change().is_none(),
            "已有 GRANDPA 权威集变更待生效"
        );
        let now = frame_system::Pallet::<T>::block_number();
        ensure!(now <= change.proof_expires_at, "GRANDPA 持钥证明已过期");
        ensure!(
            NextGrandpaKeyProofNonce::<T>::get(&cid) == change.proof_nonce,
            "GRANDPA 持钥证明编号失效"
        );
        let next_nonce = change
            .proof_nonce
            .checked_add(1)
            .ok_or(DispatchError::Other("GRANDPA 持钥证明编号溢出"))?;
        let old_key = CurrentGrandpaKeys::<T>::get(&cid)
            .ok_or(DispatchError::Other("机构未登记 GRANDPA 公钥"))?;
        let new_key = change.new_public_key;
        ensure!(
            old_key != new_key && valid_public_key(new_key),
            "GRANDPA 新公钥无效"
        );
        ensure!(
            GrandpaKeyOwnerByKey::<T>::get(new_key).is_none()
                && ReservedGrandpaKeys::<T>::get(new_key).is_none(),
            "GRANDPA 新公钥已被占用"
        );

        let kind = if old_signature.is_some() {
            GrandpaKeyChangeKind::RoutineRotation
        } else {
            GrandpaKeyChangeKind::EmergencyRecovery
        };
        let current_set_id = pallet_grandpa::Pallet::<T>::current_set_id();
        let expected_set_id = current_set_id
            .checked_add(1)
            .ok_or(DispatchError::Other("GRANDPA 集合编号溢出"))?;
        let proof = GrandpaKeyProofPayload {
            genesis_hash: frame_system::Pallet::<T>::block_hash(BlockNumberFor::<T>::default()),
            actor_cid_number: cid.clone(),
            actor_role_code: role.clone(),
            initiator_account_id: who.clone(),
            old_public_key: old_key,
            new_public_key: new_key,
            current_set_id,
            proof_nonce: change.proof_nonce,
            proof_expires_at: change.proof_expires_at,
            change_kind: kind,
        };
        ensure!(
            verify_proof(new_key, new_signature, &proof),
            "GRANDPA 新钥证明无效"
        );
        if let Some(signature) = old_signature {
            ensure!(
                verify_proof(old_key, signature, &proof),
                "GRANDPA 旧钥证明无效"
            );
        }
        Self::verify_approvals(
            &state.signers,
            change.mode.clone(),
            &who,
            &role,
            &approvals,
            |signer| approval_signing_digest(&proof, &change.mode, &change.expected, signer),
        )?;

        let old_authority = GrandpaAuthorityId::from(ed25519::Public::from_raw(old_key));
        let new_authority = GrandpaAuthorityId::from(ed25519::Public::from_raw(new_key));
        let mut next = pallet_grandpa::Pallet::<T>::grandpa_authorities();
        ensure!(
            !next.iter().any(|(key, _)| key == &new_authority),
            "GRANDPA 新公钥已经生效"
        );
        let old = next
            .iter_mut()
            .find(|(key, _)| key == &old_authority)
            .ok_or(DispatchError::Other("机构原 GRANDPA 公钥不在权威集中"))?;
        old.0 = new_authority;

        let delay = T::GrandpaChangeDelay::get();
        let activate_at = now.saturating_add(delay);
        pallet_grandpa::Pallet::<T>::schedule_change(next, delay, None)?;
        PendingGrandpaKeyChange::<T>::put(PendingGrandpaKeyChangeState {
            actor_cid_number: cid.clone(),
            initiator_account_id: who.clone(),
            old_public_key: old_key,
            new_public_key: new_key,
            proof_nonce: change.proof_nonce,
            change_kind: kind,
            expected_set_id,
            scheduled_at: now,
            activate_at,
        });
        ReservedGrandpaKeys::<T>::insert(new_key, &cid);
        NextGrandpaKeyProofNonce::<T>::insert(&cid, next_nonce);
        Self::deposit_event(Event::<T>::GrandpaKeyChangeScheduled {
            actor_cid_number: cid,
            initiator_account_id: who,
            old_public_key: old_key,
            new_public_key: new_key,
            proof_nonce: change.proof_nonce,
            change_kind: kind,
            expected_set_id,
            activate_at,
        });
        Ok(())
    }

    pub(crate) fn reconcile_pending_change() -> Weight {
        let db = T::DbWeight::get();
        let Some(pending) = PendingGrandpaKeyChange::<T>::get() else {
            return db.reads(1);
        };
        // 该块的 GRANDPA 最终性仍由旧集合确认，块后状态公布后继集合编号。 / The old set finalizes this block and its post-state announces the successor set ID.
        let mut weight = db.reads(2);
        if frame_system::Pallet::<T>::block_number() == pending.activate_at {
            if let Some(change) = pallet_grandpa::Pallet::<T>::pending_change() {
                if change.scheduled_at == pending.scheduled_at
                    && pallet_grandpa::Pallet::<T>::current_set_id().checked_add(1) == Some(pending.expected_set_id)
                {
                    pallet_grandpa::CurrentSetId::<T>::put(pending.expected_set_id);
                }
            }
            weight = weight.saturating_add(db.reads_writes(2, 1));
        }
        let old = GrandpaAuthorityId::from(ed25519::Public::from_raw(pending.old_public_key));
        let new = GrandpaAuthorityId::from(ed25519::Public::from_raw(pending.new_public_key));
        let authorities = pallet_grandpa::Pallet::<T>::grandpa_authorities();
        // 直接调度时，框架在 on_finalize 切换权威名单，运行时的 session 集合编号可能不变。
        // Direct scheduling changes authorities in on_finalize, together with the set ID staged for this block.
        if !authorities.iter().any(|(key, _)| key == &new)
            || authorities.iter().any(|(key, _)| key == &old)
        {
            return weight;
        }
        CurrentGrandpaKeys::<T>::insert(&pending.actor_cid_number, pending.new_public_key);
        GrandpaKeyOwnerByKey::<T>::remove(pending.old_public_key);
        GrandpaKeyOwnerByKey::<T>::insert(pending.new_public_key, &pending.actor_cid_number);
        ReservedGrandpaKeys::<T>::remove(pending.new_public_key);
        PendingGrandpaKeyChange::<T>::kill();
        Self::deposit_event(Event::<T>::GrandpaKeyActivated {
            actor_cid_number: pending.actor_cid_number,
            old_public_key: pending.old_public_key,
            new_public_key: pending.new_public_key,
            change_kind: pending.change_kind,
            expected_set_id: pending.expected_set_id,
        });
        weight.saturating_add(db.reads_writes(3, 7))
    }
}

#[derive(Decode)]
#[cfg_attr(test, derive(Encode))]
struct LegacyPending<AccountId, BlockNumber> {
    actor_cid_number: GrandpaCid,
    initiator_account_id: AccountId,
    old_public_key: [u8; 32],
    new_public_key: [u8; 32],
    proof_nonce: u64,
    change_kind: GrandpaKeyChangeKind,
    _proposal_id: Option<u128>,
    expected_set_id: u64,
    scheduled_at: BlockNumber,
    activate_at: BlockNumber,
}

struct Migration;
impl StorageInstance for Migration {
    fn pallet_prefix() -> &'static str {
        "RuntimeMigrations"
    }
    const STORAGE_PREFIX: &'static str = "GrandpaKeyToManage";
}
type Migrated = StorageValue<Migration, bool>;

pub fn grandpa_keys_migrated() -> bool {
    Migrated::get() == Some(true)
}

/// 同一升级块搬迁换钥状态。旧恢复票案须先结清，已调度变更按原区块继续生效。 / Move key state in one upgrade block after legacy recovery voting has concluded.
pub fn migrate_grandpa_keys<T: Config>(budget: Weight) -> Result<Weight, DispatchError> {
    let db = T::DbWeight::get();
    let mut meter = WeightMeter::with_limit(budget);
    let mut charge = |weight| {
        meter
            .try_consume(weight)
            .map_err(|_| DispatchError::Other("GRANDPA 换钥迁移超过升级权重预算"))
    };
    let read = db.reads(1).saturating_add(Weight::from_parts(0, 512));
    charge(read)?;
    if Migrated::get() == Some(true) {
        return Ok(meter.consumed());
    }

    with_storage_layer(|| {
        let destination =
            sp_io::hashing::twox_128(<Pallet<T> as PalletInfoAccess>::name().as_bytes());
        let ordinary = [
            b"CurrentGrandpaKeys".as_slice(),
            b"GrandpaKeyOwnerByKey",
            b"ReservedGrandpaKeys",
            b"NextGrandpaKeyProofNonce",
        ]
        .map(sp_io::hashing::twox_128);
        let pending = sp_io::hashing::twox_128(b"PendingGrandpaKeyChange");
        let version = sp_io::hashing::twox_128(b":__STORAGE_VERSION__:");
        for source in [b"GrandpaKey".as_slice(), b"GrandpaKeyChange".as_slice()] {
            let active = frame_support::storage::storage_prefix(
                source,
                b"ActiveEmergencyRecoveryByInstitution",
            );
            charge(read)?;
            ensure!(
                !sp_io::storage::next_key(&active).is_some_and(|key| key.starts_with(&active)),
                "旧 GRANDPA 紧急恢复票案须先结清"
            );
            let prefix = sp_io::hashing::twox_128(source);
            let mut cursor = prefix.to_vec();
            loop {
                charge(read)?;
                let Some(key) =
                    sp_io::storage::next_key(&cursor).filter(|key| key.starts_with(&prefix))
                else {
                    break;
                };
                let table = key
                    .get(16..32)
                    .ok_or(DispatchError::Other("旧 GRANDPA 存储键不完整"))?;
                if table != version {
                    charge(read.saturating_mul(2))?;
                    let raw = unhashed::get_raw(&key)
                        .ok_or(DispatchError::Other("旧 GRANDPA 存储值缺失"))?;
                    let value = if table == pending {
                        let old = LegacyPending::<T::AccountId, BlockNumberFor<T>>::decode_all(
                            &mut raw.as_slice(),
                        )
                        .map_err(|_| DispatchError::Other("旧 GRANDPA 待生效变更无法解码"))?;
                        PendingGrandpaKeyChangeState {
                            actor_cid_number: old.actor_cid_number,
                            initiator_account_id: old.initiator_account_id,
                            old_public_key: old.old_public_key,
                            new_public_key: old.new_public_key,
                            proof_nonce: old.proof_nonce,
                            change_kind: old.change_kind,
                            expected_set_id: old.expected_set_id,
                            scheduled_at: old.scheduled_at,
                            activate_at: old.activate_at,
                        }
                        .encode()
                    } else {
                        ensure!(
                            ordinary.iter().any(|known| table == known),
                            "未知旧 GRANDPA 存储表"
                        );
                        raw
                    };
                    let target = [destination.as_slice(), &key[16..]].concat();
                    if let Some(existing) = unhashed::get_raw(&target) {
                        ensure!(existing == value, "GRANDPA 换钥迁移目标冲突");
                    } else {
                        charge(db.writes(1))?;
                        unhashed::put_raw(&target, &value);
                    }
                }
                charge(db.writes(1))?;
                sp_io::storage::clear(&key);
                cursor = key;
            }
        }
        charge(db.writes(1))?;
        Migrated::put(true);
        Ok::<(), DispatchError>(())
    })?;
    Ok(meter.consumed())
}

#[cfg(test)]
mod tests {
    use super::*;
    use entitybase::configuration::ConfigurationState;
    use entitybase::roles::{ROLE_CODE_LEGAL_REPRESENTATIVE, ROLE_CODE_SYSTEM_ADMINISTRATOR};
    use frame_support::{
        assert_ok, derive_impl,
        traits::{ConstU64, Hooks},
    };
    use sp_core::{Pair, Void};
    use sp_runtime::BuildStorage;

    type Block = frame_system::mocking::MockBlock<Test>;
    frame_support::construct_runtime!(
        pub enum Test {
            System: frame_system,
            Grandpa: pallet_grandpa,
            Manage: crate,
        }
    );

    #[derive_impl(frame_system::config_preludes::TestDefaultConfig)]
    impl frame_system::Config for Test {
        type Block = Block;
    }

    impl pallet_grandpa::Config for Test {
        type RuntimeEvent = RuntimeEvent;
        type WeightInfo = ();
        type MaxAuthorities = ConstU32<64>;
        type MaxNominators = ConstU32<0>;
        type MaxSetIdSessionEntries = ConstU64<16>;
        type KeyOwnerProof = Void;
        type EquivocationReportSystem = ();
    }

    pub struct Institutions;
    impl crate::Institutions<u64> for Institutions {
        fn state(_: &[u8]) -> Option<ConfigurationState> {
            Some(ConfigurationState {
                hash: [7; 32],
                signers: (1u64..=5)
                    .map(|account| ConfigurationSigner {
                        role: fixture_role(account).to_vec(),
                        person: account.encode(),
                    })
                    .collect(),
            })
        }
        fn administrator_count(_: &[u8]) -> u64 {
            4
        }
        fn person(account: &u64) -> Option<Vec<u8>> {
            Some(account.encode())
        }
        fn verify(_: &u64, digest: &[u8; 32], supplied: &[u8]) -> bool {
            digest == supplied
        }
        fn appoint(
            _: u64,
            _: &[u8],
            _: entitybase::appointments::SystemAppointment,
        ) -> DispatchResult {
            Err(DispatchError::Other("fixture"))
        }
    }

    fn fixture_role(account: u64) -> &'static [u8] {
        if account == 1 {
            ROLE_CODE_LEGAL_REPRESENTATIVE
        } else {
            ROLE_CODE_SYSTEM_ADMINISTRATOR
        }
    }

    #[test]
    fn both_approval_modes_wait_for_the_authority_list_to_change() {
        for (mode, approved, kind) in [
            (
                GovernanceMode::LrAdministrators,
                &[1u64, 2, 3][..],
                GrandpaKeyChangeKind::RoutineRotation,
            ),
            (
                GovernanceMode::AllAdministrators,
                &[2u64, 3, 4, 5][..],
                GrandpaKeyChangeKind::EmergencyRecovery,
            ),
        ] {
            let (old, _) = ed25519::Pair::generate();
            let (new, _) = ed25519::Pair::generate();
            let old_key = old.public().0;
            let new_key = new.public().0;
            let mut genesis = frame_system::GenesisConfig::<Test>::default()
                .build_storage()
                .unwrap();
            pallet_grandpa::GenesisConfig::<Test> {
                authorities: vec![(GrandpaAuthorityId::from(old.public()), 1)],
                ..Default::default()
            }
            .assimilate_storage(&mut genesis)
            .unwrap();
            sp_io::TestExternalities::new(genesis).execute_with(|| {
                let cid: GrandpaCid = b"LN001-NRC0G-944805165-2026".to_vec().try_into().unwrap();
                let who = approved[0];
                let role: GrandpaRole = fixture_role(who).to_vec().try_into().unwrap();
                CurrentGrandpaKeys::<Test>::insert(&cid, old_key);
                GrandpaKeyOwnerByKey::<Test>::insert(old_key, &cid);
                System::set_block_number(1);
                let proof = GrandpaKeyProofPayload {
                    genesis_hash: System::block_hash(0u64),
                    actor_cid_number: cid.clone(),
                    actor_role_code: role.clone(),
                    initiator_account_id: who,
                    old_public_key: old_key,
                    new_public_key: new_key,
                    current_set_id: 0,
                    proof_nonce: 0,
                    proof_expires_at: 30u64,
                    change_kind: kind,
                };
                let digest = proof_signing_digest(&proof);
                let old_proof =
                    (kind == GrandpaKeyChangeKind::RoutineRotation).then(|| old.sign(&digest).0);
                let new_proof = new.sign(&digest).0;
                let change = GrandpaKeyChange {
                    mode,
                    expected: [7; 32],
                    new_public_key: new_key,
                    proof_nonce: 0,
                    proof_expires_at: 30u64,
                };
                let approvals: Vec<_> = approved
                    .iter()
                    .map(|&account| {
                        let signer = ConfigurationSigner {
                            role: fixture_role(account).to_vec(),
                            person: account.encode(),
                        };
                        RoleApproval {
                            role: signer.role.clone(),
                            signer: account,
                            signature: approval_signing_digest(
                                &proof,
                                &mode,
                                &change.expected,
                                &signer,
                            )
                            .to_vec(),
                        }
                    })
                    .collect();
                let schedule = |approvals| {
                    Pallet::<Test>::do_grandpakey_change(
                        who,
                        cid.clone(),
                        role.clone(),
                        change.clone(),
                        old_proof,
                        new_proof,
                        approvals,
                    )
                };
                assert!(schedule(approvals[..approvals.len() - 1].to_vec()).is_err());
                assert!(!PendingGrandpaKeyChange::<Test>::exists());
                assert_eq!(NextGrandpaKeyProofNonce::<Test>::get(&cid), 0);
                assert_ok!(schedule(approvals));
                assert_eq!(NextGrandpaKeyProofNonce::<Test>::get(&cid), 1);
                Pallet::<Test>::reconcile_pending_change();
                assert_eq!(CurrentGrandpaKeys::<Test>::get(&cid), Some(old_key));
                System::set_block_number(31);
                Pallet::<Test>::reconcile_pending_change();
                assert_eq!(CurrentGrandpaKeys::<Test>::get(&cid), Some(old_key));
                Grandpa::on_finalize(31);
                assert_eq!(Grandpa::current_set_id(), 1);
                System::set_block_number(32);
                Pallet::<Test>::reconcile_pending_change();
                assert_eq!(CurrentGrandpaKeys::<Test>::get(&cid), Some(new_key));
                assert_eq!(
                    GrandpaKeyOwnerByKey::<Test>::get(new_key),
                    Some(cid.clone())
                );
                assert!(!GrandpaKeyOwnerByKey::<Test>::contains_key(old_key));
                assert!(!ReservedGrandpaKeys::<Test>::contains_key(new_key));
                assert!(!PendingGrandpaKeyChange::<Test>::exists());
            });
        }
    }

    pub struct Clock;
    impl frame_support::traits::UnixTime for Clock {
        fn now() -> core::time::Duration {
            core::time::Duration::ZERO
        }
    }

    impl Config for Test {
        type RuntimeEvent = RuntimeEvent;
        type Institutions = Institutions;
        type TimeProvider = Clock;
        type GrandpaChangeDelay = ConstU64<30>;
        type GrandpaWeightInfo = ();
    }

    fn legacy_map(pallet: &[u8], table: &[u8], key: impl Encode) -> Vec<u8> {
        let mut out = frame_support::storage::storage_prefix(pallet, table).to_vec();
        let encoded = key.encode();
        out.extend_from_slice(&sp_io::hashing::blake2_128(&encoded));
        out.extend_from_slice(&encoded);
        out
    }

    #[test]
    fn migrates_both_prefixes_and_keeps_an_already_scheduled_change() {
        let state = frame_system::GenesisConfig::<Test>::default()
            .build_storage()
            .unwrap();
        sp_io::TestExternalities::new(state).execute_with(|| {
            let cid: GrandpaCid = b"LN001-NRC0G-944805165-2026".to_vec().try_into().unwrap();
            let current = legacy_map(b"GrandpaKey", b"CurrentGrandpaKeys", &cid);
            let owner = legacy_map(b"GrandpaKeyChange", b"GrandpaKeyOwnerByKey", [7u8; 32]);
            let reserve = legacy_map(b"GrandpaKey", b"ReservedGrandpaKeys", [8u8; 32]);
            let nonce = legacy_map(b"GrandpaKeyChange", b"NextGrandpaKeyProofNonce", &cid);
            let scheduled =
                frame_support::storage::storage_prefix(b"GrandpaKey", b"PendingGrandpaKeyChange");
            unhashed::put(&current, &[7u8; 32]);
            unhashed::put(&owner, &cid);
            unhashed::put(&reserve, &cid);
            unhashed::put(&nonce, &10u64);
            unhashed::put(
                &scheduled,
                &LegacyPending {
                    actor_cid_number: cid.clone(),
                    initiator_account_id: 1u64,
                    old_public_key: [7; 32],
                    new_public_key: [8; 32],
                    proof_nonce: 9,
                    change_kind: GrandpaKeyChangeKind::EmergencyRecovery,
                    _proposal_id: Some(400),
                    expected_set_id: 4,
                    scheduled_at: 16u64,
                    activate_at: 46u64,
                },
            );
            let ballot = legacy_map(b"GrandpaKey", b"ActiveEmergencyRecoveryByInstitution", &cid);
            unhashed::put(&ballot, &401u128);
            let limit = Weight::from_parts(1_000_000_000, 10_000_000);
            assert!(migrate_grandpa_keys::<Test>(limit).is_err());
            assert!(unhashed::exists(&current));
            assert!(CurrentGrandpaKeys::<Test>::get(&cid).is_none());
            sp_io::storage::clear(&ballot);

            assert_ok!(migrate_grandpa_keys::<Test>(limit));
            assert_eq!(CurrentGrandpaKeys::<Test>::get(&cid), Some([7; 32]));
            assert_eq!(
                GrandpaKeyOwnerByKey::<Test>::get([7; 32]),
                Some(cid.clone())
            );
            assert_eq!(ReservedGrandpaKeys::<Test>::get([8; 32]), Some(cid.clone()));
            assert_eq!(NextGrandpaKeyProofNonce::<Test>::get(&cid), 10);
            let pending = PendingGrandpaKeyChange::<Test>::get().unwrap();
            assert_eq!(
                (
                    pending.proof_nonce,
                    pending.expected_set_id,
                    pending.activate_at
                ),
                (9, 4, 46)
            );
            assert_eq!(pending.new_public_key, [8; 32]);
            for legacy in [current.as_slice(), &owner, &reserve, &nonce, &scheduled] {
                assert!(!unhashed::exists(legacy));
            }
            assert_ok!(migrate_grandpa_keys::<Test>(limit));
            assert_eq!(PendingGrandpaKeyChange::<Test>::get(), Some(pending));
        });
    }

    #[test]
    fn approval_digest_changes_with_the_key_mode_state_and_signer() {
        let mut proof = GrandpaKeyProofPayload {
            genesis_hash: [1u8; 32],
            actor_cid_number: b"LN001-NRC0G-944805165-2026".to_vec().try_into().unwrap(),
            actor_role_code: b"LR".to_vec().try_into().unwrap(),
            initiator_account_id: [1u8; 32],
            old_public_key: [2; 32],
            new_public_key: [3; 32],
            current_set_id: 4,
            proof_nonce: 5,
            proof_expires_at: 6u32,
            change_kind: GrandpaKeyChangeKind::RoutineRotation,
        };
        let mode = GovernanceMode::LrAdministrators;
        let state = [7; 32];
        let mut signer = ConfigurationSigner {
            role: b"LR".to_vec(),
            person: b"CN220-CTZN2-198805200-2026".to_vec(),
        };
        let original = approval_signing_digest(&proof, &mode, &state, &signer);
        assert_eq!(
            original,
            [
                0x07, 0x8a, 0x9c, 0x6a, 0x45, 0xe0, 0x18, 0x53, 0x1d, 0x8a, 0xf8, 0x6e, 0x68, 0xb0,
                0xfd, 0x1e, 0xe8, 0x3e, 0xf3, 0xeb, 0x14, 0xb8, 0x38, 0xa2, 0x88, 0x42, 0xb2, 0xc3,
                0x81, 0x57, 0xb6, 0x2f,
            ]
        );
        assert_ne!(original, proof_signing_digest(&proof));
        assert_ne!(
            original,
            approval_signing_digest(&proof, &GovernanceMode::AllAdministrators, &state, &signer)
        );
        assert_ne!(
            original,
            approval_signing_digest(&proof, &mode, &[8; 32], &signer)
        );
        signer.person = b"person-two".to_vec();
        assert_ne!(
            original,
            approval_signing_digest(&proof, &mode, &state, &signer)
        );
        signer.person = b"CN220-CTZN2-198805200-2026".to_vec();
        proof.new_public_key = [9; 32];
        assert_ne!(
            original,
            approval_signing_digest(&proof, &mode, &state, &signer)
        );
    }
}

#[cfg(feature = "runtime-benchmarks")]
pub struct BenchmarkChange<T: Config> {
    pub who: T::AccountId,
    pub cid: GrandpaCid,
    pub role: GrandpaRole,
    pub change: GrandpaKeyChange<BlockNumberFor<T>>,
    pub old_signature: [u8; 64],
    pub new_signature: [u8; 64],
    pub approvals: Vec<RoleApproval<T::AccountId>>,
}

#[cfg(feature = "runtime-benchmarks")]
pub trait BenchmarkInput: Config + Sized {
    fn change(
        kind: GrandpaKeyChangeKind,
        mode: GovernanceMode,
        administrators: u32,
        full_quorum: bool,
    ) -> BenchmarkChange<Self>;
}

#[cfg(feature = "runtime-benchmarks")]
mod benchmarking {
    use super::*;
    use crate::Call;
    use frame_benchmarking::v2::*;
    use frame_system::RawOrigin;

    #[benchmarks(where T: BenchmarkInput)]
    mod benchmarks {
        use super::*;

        #[benchmark]
        fn grandpakey_change(n: Linear<4, 16>, m: Linear<0, 1>, a: Linear<0, 1>) {
            let mode = if m == 0 {
                GovernanceMode::LrAdministrators
            } else {
                GovernanceMode::AllAdministrators
            };
            let input = T::change(GrandpaKeyChangeKind::RoutineRotation, mode, n, a == 1);
            #[extrinsic_call]
            _(
                RawOrigin::Signed(input.who),
                input.cid,
                input.role,
                input.change,
                input.old_signature,
                input.new_signature,
                input.approvals,
            );
            assert!(PendingGrandpaKeyChange::<T>::exists());
        }

        #[benchmark]
        fn emergency_grandpakey_change(n: Linear<4, 16>, m: Linear<0, 1>, a: Linear<0, 1>) {
            let mode = if m == 0 {
                GovernanceMode::LrAdministrators
            } else {
                GovernanceMode::AllAdministrators
            };
            let input = T::change(GrandpaKeyChangeKind::EmergencyRecovery, mode, n, a == 1);
            #[extrinsic_call]
            _(
                RawOrigin::Signed(input.who),
                input.cid,
                input.role,
                input.change,
                input.new_signature,
                input.approvals,
            );
            assert!(PendingGrandpaKeyChange::<T>::exists());
        }

        #[benchmark]
        fn grandpakey_change_invalid_last(n: Linear<4, 16>, m: Linear<0, 1>) {
            let mode = if m == 0 {
                GovernanceMode::LrAdministrators
            } else {
                GovernanceMode::AllAdministrators
            };
            let mut input = T::change(GrandpaKeyChangeKind::RoutineRotation, mode, n, true);
            *input
                .approvals
                .last_mut()
                .unwrap()
                .signature
                .last_mut()
                .unwrap() ^= 1;
            #[block]
            {
                assert!(Pallet::<T>::grandpakey_change(
                    RawOrigin::Signed(input.who).into(),
                    input.cid,
                    input.role,
                    input.change,
                    input.old_signature,
                    input.new_signature,
                    input.approvals,
                )
                .is_err());
            }
            assert!(!PendingGrandpaKeyChange::<T>::exists());
        }

        #[benchmark]
        fn emergency_grandpakey_change_invalid_last(n: Linear<4, 16>, m: Linear<0, 1>) {
            let mode = if m == 0 {
                GovernanceMode::LrAdministrators
            } else {
                GovernanceMode::AllAdministrators
            };
            let mut input = T::change(GrandpaKeyChangeKind::EmergencyRecovery, mode, n, true);
            *input
                .approvals
                .last_mut()
                .unwrap()
                .signature
                .last_mut()
                .unwrap() ^= 1;
            #[block]
            {
                assert!(Pallet::<T>::emergency_grandpakey_change(
                    RawOrigin::Signed(input.who).into(),
                    input.cid,
                    input.role,
                    input.change,
                    input.new_signature,
                    input.approvals,
                )
                .is_err());
            }
            assert!(!PendingGrandpaKeyChange::<T>::exists());
        }
    }
}
