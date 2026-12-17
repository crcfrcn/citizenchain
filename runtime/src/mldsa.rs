//! 实现 ML-DSA-65 密钥派生、签名、验签及专用签名信封。 / ML-DSA-65 key derivation, signing, verification and signature encoding.

use blake2::{digest::consts::U32, Blake2b, Digest};
use codec::{Decode, DecodeWithMemTracking, Encode, MaxEncodedLen};
use fips204::{ml_dsa_65, traits::{SerDes, Verifier}};
use scale_info::TypeInfo;

pub const PUBLIC_KEY_BYTES: usize = 1952;
pub const SIGNATURE_BYTES: usize = 3309;
pub const SIGNATURE_ENVELOPE_BYTES: usize = PUBLIC_KEY_BYTES + SIGNATURE_BYTES;
pub const SIGNING_CONTEXT: &[u8] = b"GMB/ml-dsa-65/v1";
pub const ACCOUNT_DOMAIN: &[u8] = b"GMB/account/ml-dsa-65/v1";

#[derive(Clone, Eq, PartialEq, Encode, Decode, DecodeWithMemTracking, MaxEncodedLen, TypeInfo)]
pub struct PublicKey(pub [u8; PUBLIC_KEY_BYTES]);

#[derive(Clone, Eq, PartialEq, Encode, Decode, DecodeWithMemTracking, MaxEncodedLen, TypeInfo)]
pub struct Signature(pub [u8; SIGNATURE_BYTES]);

impl core::fmt::Debug for PublicKey {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_tuple("Mldsa65PublicKey")
            .field(&account_id(self))
            .finish()
    }
}
impl core::fmt::Debug for Signature {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("Mldsa65Signature")
    }
}

/// 派生固定账户标识，不把 sr25519 账户重新解释为 PQ 账户。 / Derive the fixed account identification, and do not reinterpret the sr25519 account as a PQ account.
pub fn account_id(public: &PublicKey) -> [u8; 32] {
    let mut digest = Blake2b::<U32>::new();
    digest.update(ACCOUNT_DOMAIN);
    digest.update(public.0);
    digest.finalize().into()
}

pub fn verify(public: &PublicKey, message: &[u8], signature: &Signature) -> bool {
    ml_dsa_65::PublicKey::try_from_bytes(public.0)
        .map(|public| public.verify(message, &signature.0, SIGNING_CONTEXT))
        .unwrap_or(false)
}

/// 使用完整 PQ 公钥验签，并核对该公钥派生的账户标识。 / Use the complete PQ public key signature verification and check the account identification derived from the public key.
pub fn verify_account_signature(
    account: &[u8; 32],
    public: &PublicKey,
    message: &[u8],
    signature: &Signature,
) -> bool {
    account_id(public) == *account && verify(public, message, signature)
}

/// 两个原生消费者使用同一子账户种子和域分隔规则，私密材料不写入链上。 / Two native consumers use the same sub-account seed and domain separation rules, and private materials are not written on the chain.
#[cfg(feature = "signing")]
pub fn seed_from_account(child: &[u8; 32]) -> zeroize::Zeroizing<[u8; 32]> {
    let mut seed = zeroize::Zeroizing::new([0u8; 32]);
    hkdf::Hkdf::<sha2::Sha512>::new(Some(b"GMB/account/v1"), child)
        .expand(b"GMB/account/ml-dsa-65", seed.as_mut())
        .expect("32 bytes is within the HKDF-SHA512 output bound");
    seed
}

#[cfg(feature = "signing")]
pub fn public_key(child: &[u8; 32]) -> PublicKey {
    use fips204::traits::KeyGen;
    let seed = seed_from_account(child);
    let (public, _secret) = ml_dsa_65::KG::keygen_from_seed(&seed);
    PublicKey(public.into_bytes())
}

/// 按 FIPS 204 执行确定性签名（rnd=0），无需运行时随机数或导出私钥。 / Perform determinitive signature (rnd=0) according to FIPS 204, no runtime random number or export private key.
#[cfg(feature = "signing")]
pub fn sign(child: &[u8; 32], message: &[u8]) -> Result<Signature, &'static str> {
    sign_with_public(child, message).map(|(_, signature)| signature)
}

#[cfg(feature = "signing")]
pub fn sign_with_public(
    child: &[u8; 32],
    message: &[u8],
) -> Result<(PublicKey, Signature), &'static str> {
    use fips204::traits::{KeyGen, Signer};
    let seed = seed_from_account(child);
    let (public, secret) = ml_dsa_65::KG::keygen_from_seed(&seed);
    let signature = secret.try_sign_with_seed(&[0; 32], message, SIGNING_CONTEXT)?;
    Ok((PublicKey(public.into_bytes()), Signature(signature)))
}


/// 编码完整的 ML-DSA 公钥及签名。 / Encode the complete ML-DSA public key and signature.
pub fn encode_pq_signature(public: &PublicKey, signature: &Signature) -> alloc::vec::Vec<u8> {
    let mut wire = alloc::vec::Vec::with_capacity(SIGNATURE_ENVELOPE_BYTES);
    wire.extend_from_slice(&public.0);
    wire.extend_from_slice(&signature.0);
    wire
}

pub fn decode_pq_signature(wire: &[u8]) -> Result<(PublicKey, Signature), &'static str> {
    if wire.len() != SIGNATURE_ENVELOPE_BYTES {
        return Err("需要 PQ 签名信封");
    }
    let (public, signature) = wire.split_at(PUBLIC_KEY_BYTES);
    Ok((
        PublicKey(public.try_into().map_err(|_| "PQ 公钥长度无效")?),
        Signature(signature.try_into().map_err(|_| "PQ 签名长度无效")?),
    ))
}
