//! 构造并验证GRANDPA轮换与恢复持钥证明，绑定机构、岗位和挑战。 / Construct and verify the proof of GRANDPA rotation and recovery of key holding, binding institutions, positions and challenges.

use codec::{Decode, DecodeWithMemTracking, Encode, MaxEncodedLen};
use frame_system::pallet_prelude::BlockNumberFor;
use scale_info::TypeInfo;
use sp_core::ed25519;

use crate::{pallet, CidNumber, RoleCode};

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
/// GRANDPA 验证密钥变更路径。 / GRANDPA VERIFICATION KEY CHANGE PATH.
pub enum GrandpaKeyChangeKind {
    /// 旧私钥仍可签名，由单个委员直接正常更换。 / The old private key can still be signed and replaced by a single member directly.
    RoutineRotation,
    /// 旧私钥不可用，由目标机构委员内部投票恢复。 / The old private key is not available and will be restored by the internal vote of the members of the target institution.
    EmergencyRecovery,
}

#[derive(
    Clone, Debug, PartialEq, Eq, Encode, Decode, DecodeWithMemTracking, TypeInfo, MaxEncodedLen,
)]
/// 旧、新 GRANDPA 私钥共同解释的唯一签名载荷。 / The unique signature load explained by the old and new GRANDPA private keys.
pub struct GrandpaKeyProofPayload<AccountId, BlockNumber, Hash> {
    pub genesis_hash: Hash,
    pub actor_cid_number: CidNumber,
    pub actor_role_code: RoleCode,
    pub initiator_account_id: AccountId,
    pub old_public_key: [u8; 32],
    pub new_public_key: [u8; 32],
    pub current_set_id: u64,
    pub proof_nonce: u64,
    pub proof_expires_at: BlockNumber,
    pub change_kind: GrandpaKeyChangeKind,
}

/// 字段数量与链上持钥证明协议完全一致，不能为了缩短参数表隐藏或漏绑签名字段。 / The number of fields is exactly the same as the key holding protocol on the chain, and the signature fields cannot be hidden or omitted in order to shorten the parameter table.
#[allow(clippy::too_many_arguments)]
pub(crate) fn payload<T: pallet::Config>(
    actor_cid_number: CidNumber,
    actor_role_code: RoleCode,
    initiator_account_id: T::AccountId,
    old_public_key: [u8; 32],
    new_public_key: [u8; 32],
    proof_nonce: u64,
    proof_expires_at: BlockNumberFor<T>,
    change_kind: GrandpaKeyChangeKind,
) -> GrandpaKeyProofPayload<T::AccountId, BlockNumberFor<T>, T::Hash> {
    GrandpaKeyProofPayload {
        genesis_hash: frame_system::Pallet::<T>::block_hash(BlockNumberFor::<T>::default()),
        actor_cid_number,
        actor_role_code,
        initiator_account_id,
        old_public_key,
        new_public_key,
        current_set_id: pallet_grandpa::Pallet::<T>::current_set_id(),
        proof_nonce,
        proof_expires_at,
        change_kind,
    }
}

/// 生成 GRANDPA 更换证明摘要；客户端必须使用同一 SCALE 载荷与统一签名域。 / Generate a summary of the GRANDPA replacement certificate; the client must use the same SCALE load and unified signature domain.
pub fn signing_digest<AccountId: Encode, BlockNumber: Encode, Hash: Encode>(
    payload: &GrandpaKeyProofPayload<AccountId, BlockNumber, Hash>,
) -> [u8; 32] {
    primitives::sign::signing_message(
        primitives::sign::OP_SIGN_GRANDPA_KEY_CHANGE,
        &payload.encode(),
    )
}

pub(crate) fn verify_signature<AccountId: Encode, BlockNumber: Encode, Hash: Encode>(
    public_key: [u8; 32],
    signature: [u8; 64],
    payload: &GrandpaKeyProofPayload<AccountId, BlockNumber, Hash>,
) -> bool {
    sp_io::crypto::ed25519_verify(
        &ed25519::Signature::from_raw(signature),
        &signing_digest(payload),
        &ed25519::Public::from_raw(public_key),
    )
}
