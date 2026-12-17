//! 公用签名信封与链上交易认证。 / Shared signature envelopes and on-chain transaction authentication.

use blake2::{digest::consts::U32, Blake2b, Digest};
use codec::{Decode, DecodeWithMemTracking, Encode};
use scale_info::TypeInfo;
use crate::mldsa::{account_id, decode_pq_signature, verify_account_signature, PublicKey, Signature, PUBLIC_KEY_BYTES, SIGNATURE_BYTES, SIGNATURE_ENVELOPE_BYTES};

pub const ACCOUNT_AUTH_PREFIX: &str = "AccountAuth";
pub const PUBLIC_KEY_ITEM: &str = "PqPublicKey";

/// 计算供节点和客户端验证状态的主存储键。 / Build the storage key used by nodes and clients for state proofs.
pub fn pq_public_key_storage_key(account: &[u8; 32]) -> [u8; 64] {
    use core::hash::Hasher;
    let mut key = [0; 64];
    for (index, name) in [ACCOUNT_AUTH_PREFIX, PUBLIC_KEY_ITEM].iter().enumerate() {
        for seed in 0..2 {
            let mut hasher = twox_hash::XxHash64::with_seed(seed);
            hasher.write(name.as_bytes());
            let offset = index * 16 + seed as usize * 8;
            key[offset..offset + 8].copy_from_slice(&hasher.finish().to_le_bytes());
        }
    }
    key[32..].copy_from_slice(account);
    key
}

pub const SR25519_SIGNATURE_BYTES: usize = 64;
pub const SR25519_ALGORITHM: u8 = 1;
pub const MLDSA65_ALGORITHM: u8 = 2;
pub const TRANSACTION_DOMAIN: &[u8] = b"GMB/transaction/ml-dsa-65/v1";
pub const EXTENSION_VERSION: u8 = 1;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u8)]
pub enum AccountAlgorithm {
    Sr25519 = 1,
    Mldsa65 = 2,
}
impl Default for AccountAlgorithm {
    fn default() -> Self {
        if legacy_derivation_allowed() {
            Self::Sr25519
        } else {
            Self::Mldsa65
        }
    }
}
pub const fn legacy_derivation_allowed() -> bool {
    !cfg!(any(feature = "operation", feature = "pq-only"))
}
impl AccountAlgorithm {
    /// 零表示使用本次构建的默认算法，不代表第三种签名算法。 / Zero means that the default algorithm built this time is used, which does not represent the third signature algorithm.
    pub fn from_option(value: u32) -> Result<Self, &'static str> {
        let algorithm = match value {
            0 => Self::default(),
            1 => Self::Sr25519,
            2 => Self::Mldsa65,
            _ => return Err("unknown account algorithm"),
        };
        if algorithm == Self::Sr25519 && !legacy_derivation_allowed() {
            return Err("sr25519 derivation is disabled in operation");
        }
        Ok(algorithm)
    }
}

/// 按 SCALE 规范编码 `ImplicationParts { base: (version, call), explicit, implicit }`。 / Encode `ImplicationParts { base: (version, call), explicit, implicit }` according to the SCALE specification.
/// 输入均为已编码的字段字节，不附加 SCALE 向量长度；两种交易构建入口共用此实现。 / The input is all encoded field bytes, and the SCALE vector length is not attached; the two transaction construction entrances share this implementation.
pub fn transaction_implication(
    call: &[u8],
    explicit: &[u8],
    implicit: &[u8],
) -> alloc::vec::Vec<u8> {
    let mut bytes =
        alloc::vec::Vec::with_capacity(1 + call.len() + explicit.len() + implicit.len());
    bytes.push(EXTENSION_VERSION);
    bytes.extend_from_slice(call);
    bytes.extend_from_slice(explicit);
    bytes.extend_from_slice(implicit);
    bytes
}

pub fn review_message(account: &[u8; 32], review: &[u8]) -> [u8; 32] {
    let mut implication = alloc::vec::Vec::with_capacity(review.len() + 1);
    implication.push(EXTENSION_VERSION);
    implication.extend_from_slice(review);
    transaction_message(account, &implication)
}

/// 使用官方通用交易外层编码，签名与证明的 SCALE 定义集中在本模块。 / USING THE OFFICIAL GENERAL TRANSACTION OUTER CODING, THE SCALE DEFINITION OF SIGNATURE AND CERTIFICATE IS CONCENTRATED IN THIS MODULE.
pub fn encode_transaction(proof: &Proof, extensions: &[u8], call: &[u8]) -> alloc::vec::Vec<u8> {
    let mut body = alloc::vec![0x45, EXTENSION_VERSION];
    body.extend(proof.encode());
    body.extend_from_slice(extensions);
    body.extend_from_slice(call);
    let mut encoded = codec::Compact(body.len() as u32).encode();
    encoded.extend(body);
    encoded
}

/// 客户端使用的真实签名公钥；PQ 公钥以共享引用保存，克隆轨迹不复制完整字节。 / The real signature public key used by the client; PQ public key is saved by shared reference, and the clone track does not copy the complete byte.
#[cfg(any(feature = "std", feature = "host"))]
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum AccountPublicKey {
    Sr25519([u8; 32]),
    Mldsa65(alloc::sync::Arc<PublicKey>),
}

#[cfg(any(feature = "std", feature = "host"))]
impl From<PublicKey> for AccountPublicKey {
    fn from(public: PublicKey) -> Self {
        Self::Mldsa65(alloc::sync::Arc::new(public))
    }
}

#[cfg(any(feature = "std", feature = "host"))]
impl AccountPublicKey {
    pub fn as_bytes(&self) -> &[u8] {
        match self {
            Self::Sr25519(public) => public,
            Self::Mldsa65(public) => &public.as_ref().0,
        }
    }

    /// 账户派生关系只在本模块定义，账户标识与公钥字节分别保留。 / The account derivative relationship is only defined in this module, and the account identification and public key byte are kept separately.
    pub fn account_id(&self) -> [u8; 32] {
        match self {
            Self::Sr25519(public) => *public,
            Self::Mldsa65(public) => account_id(public.as_ref()),
        }
    }
}

/// 签署 SDK 的完整签名约束，覆盖扩展版本、调用和隐式字段。 / Sign the complete signature constraint of the SDK, covering the extended version, call and implicit fields.
/// 签名明确覆盖账户标识，避免调用方意外复用密钥时混淆账户。 / The signature clearly covers the account identification to avoid confusing the account when the caller accidentally reuses the key.
pub fn transaction_message(account: &[u8; 32], implication: &[u8]) -> [u8; 32] {
    let mut digest = Blake2b::<U32>::new();
    digest.update(TRANSACTION_DOMAIN);
    digest.update(account);
    digest.update(implication);
    digest.finalize().into()
}

/// 统一签名证明结构，供 SDK 交易编码与钱包审阅解码共用。 / Unified signature proof structure for SDK transaction coding and wallet review and decoding.
#[derive(Clone, Debug, Eq, PartialEq, Encode, Decode, DecodeWithMemTracking, TypeInfo)]
pub enum Proof {
    #[codec(index = 0)]
    Sr25519 {
        account: [u8; 32],
        signature: [u8; SR25519_SIGNATURE_BYTES],
    },
    #[codec(index = 1)]
    First {
        account: [u8; 32],
        public: PublicKey,
        signature: Signature,
    },
    #[codec(index = 2)]
    Stored {
        account: [u8; 32],
        signature: Signature,
    },
}

/// 统一签名信封边界，返回公钥与签名字节的借用切片。 / Unify the signature envelope boundary and return the borrowed slice of the public key and signature byte.
pub fn signature_parts(wire: &[u8]) -> Result<(Option<&[u8]>, &[u8]), &'static str> {
    match wire.len() {
        SR25519_SIGNATURE_BYTES => Ok((None, wire)),
        SIGNATURE_ENVELOPE_BYTES => {
            let (public, signature) = wire.split_at(PUBLIC_KEY_BYTES);
            Ok((Some(public), signature))
        }
        _ => Err("签名信封长度无效"),
    }
}

/// 二维码等传输层只提供字段，长度约束与信封组装统一由本模块执行。 / The transmission layer such as QR code only provides fields, and the length constraint and envelope assembly are executed by this module.
pub fn join_signature_parts(
    public: Option<&[u8]>,
    signature: &[u8],
) -> Result<alloc::vec::Vec<u8>, &'static str> {
    match public {
        None if signature.len() == SR25519_SIGNATURE_BYTES => Ok(signature.to_vec()),
        Some(public) if public.len() == PUBLIC_KEY_BYTES && signature.len() == SIGNATURE_BYTES => {
            let mut wire = alloc::vec::Vec::with_capacity(SIGNATURE_ENVELOPE_BYTES);
            wire.extend_from_slice(public);
            wire.extend_from_slice(signature);
            Ok(wire)
        }
        _ => Err("公钥与签名字段长度不匹配"),
    }
}

/// 首次与后续交易的证明选择集中在此，后续交易不复制公钥。 / The proof selection of the first and subsequent transactions is concentrated here, and the subsequent transactions do not copy the public key.
pub fn transaction_proof(
    account: [u8; 32],
    public: &PublicKey,
    signature: &Signature,
    registered: bool,
) -> Proof {
    if registered {
        Proof::Stored {
            account,
            signature: signature.clone(),
        }
    } else {
        Proof::First {
            account,
            public: public.clone(),
            signature: signature.clone(),
        }
    }
}

/// 验证联网端收到的完整信封，再使用统一证明规则组装交易。 / Verify the complete envelope received by the network terminal, and then use the unified certification rules to assemble the transaction.
pub fn verified_transaction(
    account: [u8; 32],
    wire: &[u8],
    review: &[u8],
    registered: bool,
    extensions: &[u8],
    call: &[u8],
) -> Result<alloc::vec::Vec<u8>, &'static str> {
    let (public, signature) = decode_pq_signature(wire)?;
    if !verify_account_signature(
        &account,
        &public,
        &review_message(&account, review),
        &signature,
    ) {
        return Err("PQ 签名与账户或交易不匹配");
    }
    Ok(encode_transaction(
        &transaction_proof(account, &public, &signature, registered),
        extensions,
        call,
    ))
}

/// 本地签名仅派生一次密钥；签名约束、证明选择与交易编码均由本模块处理。 / The local signature only derives the key once; signature constraints, proof selection and transaction coding are all handled by this module.
#[cfg(feature = "signing")]
pub fn sign_transaction(
    child: &[u8; 32],
    review: &[u8],
    registered: bool,
    extensions: &[u8],
    call: &[u8],
) -> Result<alloc::vec::Vec<u8>, &'static str> {
    let public = crate::mldsa::public_key(child);
    let account = account_id(&public);
    let message = review_message(&account, review);
    let (public, signature) = crate::mldsa::sign_with_public(child, &message)?;
    Ok(encode_transaction(
        &transaction_proof(account, &public, &signature, registered),
        extensions,
        call,
    ))
}

/// SDK 与钱包共用原生接口，不依赖 FRAME，不创建句柄或由原生端持有的缓冲区。 / SDK shares a native interface with the wallet, does not rely on FRAME, does not create handles or buffers held by the native end.
#[cfg(all(feature = "ffi", not(target_os = "none")))]
pub mod ffi {
    use super::*;
    use crate::mldsa::{encode_pq_signature, public_key, sign_with_public, verify};
    use core::{ptr, slice};
    #[no_mangle]
    pub extern "C" fn gmb_mldsa_default_algorithm() -> u8 {
        AccountAlgorithm::default() as u8
    }
    fn guarded(body: impl FnOnce() -> Result<(), &'static str>) -> i32 {
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(body)).map_or(-1, |result| {
            if result.is_ok() {
                0
            } else {
                -1
            }
        })
    }
    unsafe fn input<'a>(
        bytes: *const u8,
        length: usize,
        bound: usize,
    ) -> Result<&'a [u8], &'static str> {
        if length > bound || (length > 0 && bytes.is_null()) {
            return Err("invalid input");
        }
        Ok(if length == 0 {
            &[]
        } else {
            unsafe { slice::from_raw_parts(bytes, length) }
        })
    }
    /// 调用方须提供可读的 32 字节种子及可写的 1952 字节输出缓冲区。 / The caller must provide a readable 32-byte seed and a writable 1952-byte output buffer.
    #[no_mangle]
    pub unsafe extern "C" fn gmb_mldsa_public_key(child: *const u8, out: *mut u8) -> i32 {
        guarded(|| {
            if out.is_null() {
                return Err("missing output");
            }
            let child: &[u8; 32] = unsafe { input(child, 32, 32)? }
                .try_into()
                .map_err(|_| "seed length")?;
            let public = public_key(child);
            unsafe { ptr::copy_nonoverlapping(public.0.as_ptr(), out, PUBLIC_KEY_BYTES) };
            Ok(())
        })
    }
    /// 调用方须提供容纳 1952 字节公钥与 3309 字节签名的输出缓冲区。 / The caller must provide an output buffer containing 1952 bytes of public key and 3309 bytes of signatures.
    #[no_mangle]
    pub unsafe extern "C" fn gmb_mldsa_sign(
        child: *const u8,
        message: *const u8,
        length: usize,
        public_out: *mut u8,
        signature_out: *mut u8,
    ) -> i32 {
        guarded(|| {
            if public_out.is_null() || signature_out.is_null() {
                return Err("missing output");
            }
            let child: &[u8; 32] = unsafe { input(child, 32, 32)? }
                .try_into()
                .map_err(|_| "seed length")?;
            let message = unsafe { input(message, length, 16 * 1024 * 1024)? };
            let (public, signature) = sign_with_public(child, message)?;
            unsafe {
                ptr::copy_nonoverlapping(public.0.as_ptr(), public_out, PUBLIC_KEY_BYTES);
                ptr::copy_nonoverlapping(signature.0.as_ptr(), signature_out, SIGNATURE_BYTES);
            }
            Ok(())
        })
    }
    /// 调用方提供固定长度公钥、签名及可写的完整信封缓冲区。 / The caller provides a fixed-length public key, signature and a writeable full envelope buffer.
    #[no_mangle]
    pub unsafe extern "C" fn gmb_mldsa_signature_encode(
        public: *const u8,
        signature: *const u8,
        out: *mut u8,
    ) -> i32 {
        guarded(|| {
            if out.is_null() {
                return Err("缺少签名信封输出");
            }
            let public = PublicKey(
                unsafe { input(public, PUBLIC_KEY_BYTES, PUBLIC_KEY_BYTES)? }
                    .try_into()
                    .map_err(|_| "公钥长度无效")?,
            );
            let signature = Signature(
                unsafe { input(signature, SIGNATURE_BYTES, SIGNATURE_BYTES)? }
                    .try_into()
                    .map_err(|_| "签名长度无效")?,
            );
            let wire = encode_pq_signature(&public, &signature);
            unsafe { ptr::copy_nonoverlapping(wire.as_ptr(), out, wire.len()) };
            Ok(())
        })
    }

    /// 输出缓冲区分别容纳最大公钥和签名，算法编号决定各输出的有效长度。 / The output buffer accommodates the maximum public key and signature respectively, and the algorithm number determines the effective length of each output.
    #[no_mangle]
    pub unsafe extern "C" fn gmb_mldsa_signature_decode(
        wire: *const u8,
        length: usize,
        public_out: *mut u8,
        signature_out: *mut u8,
        algorithm_out: *mut u8,
    ) -> i32 {
        guarded(|| {
            if public_out.is_null() || signature_out.is_null() || algorithm_out.is_null() {
                return Err("缺少签名解码输出");
            }
            let (public, signature) =
                signature_parts(unsafe { input(wire, length, SIGNATURE_ENVELOPE_BYTES)? })?;
            if let Some(public) = public {
                unsafe { ptr::copy_nonoverlapping(public.as_ptr(), public_out, public.len()) };
            }
            unsafe {
                ptr::copy_nonoverlapping(signature.as_ptr(), signature_out, signature.len());
                ptr::write(
                    algorithm_out,
                    if public.is_some() {
                        MLDSA65_ALGORITHM
                    } else {
                        SR25519_ALGORITHM
                    },
                );
            }
            Ok(())
        })
    }

    #[no_mangle]
    pub unsafe extern "C" fn gmb_mldsa_account_id(public: *const u8, out: *mut u8) -> i32 {
        guarded(|| {
            if out.is_null() {
                return Err("missing output");
            }
            let public = PublicKey(
                unsafe { input(public, PUBLIC_KEY_BYTES, PUBLIC_KEY_BYTES)? }
                    .try_into()
                    .map_err(|_| "public length")?,
            );
            unsafe { ptr::copy_nonoverlapping(account_id(&public).as_ptr(), out, 32) };
            Ok(())
        })
    }
    #[no_mangle]
    pub unsafe extern "C" fn gmb_mldsa_verify(
        public: *const u8,
        signature: *const u8,
        message: *const u8,
        length: usize,
    ) -> i32 {
        guarded(|| {
            let public = PublicKey(
                unsafe { input(public, PUBLIC_KEY_BYTES, PUBLIC_KEY_BYTES)? }
                    .try_into()
                    .map_err(|_| "public length")?,
            );
            let signature = Signature(
                unsafe { input(signature, SIGNATURE_BYTES, SIGNATURE_BYTES)? }
                    .try_into()
                    .map_err(|_| "signature length")?,
            );
            if !verify(
                &public,
                unsafe { input(message, length, 16 * 1024 * 1024)? },
                &signature,
            ) {
                return Err("bad signature");
            }
            Ok(())
        })
    }
    #[no_mangle]
    pub unsafe extern "C" fn gmb_mldsa_review_message(
        account: *const u8,
        review: *const u8,
        length: usize,
        out: *mut u8,
    ) -> i32 {
        guarded(|| {
            if out.is_null() {
                return Err("missing output");
            }
            let account = unsafe { input(account, 32, 32)? }
                .try_into()
                .map_err(|_| "account length")?;
            let message =
                review_message(account, unsafe { input(review, length, 16 * 1024 * 1024)? });
            unsafe { ptr::copy_nonoverlapping(message.as_ptr(), out, 32) };
            Ok(())
        })
    }

}


#[cfg(feature = "chain-runtime")]
mod chain {
    use super::{Proof,PublicKey,transaction_message};
    use crate::configs::{exchange_call_assets_allowed, transfer_batch};
    #[cfg(feature = "std")]
    use crate::VERSION;
    use crate::{
        configs, AccountId, Balances, EthExtraImpl, Runtime, RuntimeCall, RuntimeOrigin, Signature,
        TransactionAddress,
    };
    use frame_support::traits::Contains;

    #[cfg(feature = "std")]
    use alloc::vec::Vec;
    use codec::{Decode, DecodeWithMemTracking, Encode};
    use frame_support::weights::Weight;
    use frame_support::{dispatch::DispatchInfo, pallet_prelude::TransactionSource};
    use scale_info::TypeInfo;
    use sp_runtime::{
        generic,
        traits::{
            AsSystemOriginSigner, DispatchInfoOf, Dispatchable, PostDispatchInfoOf,
            TransactionExtension, ValidateResult,
        },
        transaction_validity::{InvalidTransaction, TransactionValidityError},
        DispatchResult,
    };

    /// 基础交易逻辑所使用的 TransactionExtension。 / The `TransactionExtension` to the basic transaction logic.
    pub type TxExtension = (
        frame_system::AuthorizeCall<Runtime>,
        frame_system::CheckNonZeroSender<Runtime>,
        CheckNonStakeSender,
        frame_system::CheckSpecVersion<Runtime>,
        frame_system::CheckTxVersion<Runtime>,
        frame_system::CheckGenesis<Runtime>,
        frame_system::CheckEra<Runtime>,
        frame_system::CheckNonce<Runtime>,
        frame_system::CheckWeight<Runtime>,
        pallet_transaction_payment::ChargeTransactionPayment<Runtime>,
        frame_metadata_hash_extension::CheckMetadataHash<Runtime>,
        // 默认来源标记不增加原生编码字节；嵌套末两项避免超过Rust元组标准trait的12项上限。 / The default source tag does not add native encoding bytes; the last two nested items avoid exceeding the upper limit of 12 items of the Rust tuple standard trait.
        // 执行顺序仍为CheckMetadataHash、SetOrigin、WeightReclaim。 / The execution order is still CheckMetadataHash, SetOrigin, WeightReclaim.
        (
            pallet_revive::evm::tx_extension::SetOrigin<Runtime>,
            frame_system::WeightReclaim<Runtime>,
        ),
    );

    /// 宿主工具使用协议库和本链的实际交易格式。 / Host tools bind the protocol library to this chain's transaction format.
    #[cfg(feature = "std")]
    pub type Transaction = qr_protocol::transaction::Signing<Runtime>;
    #[cfg(feature = "std")]
    pub type SigningMaterial = qr_protocol::transaction::SigningMaterial<Runtime>;

    #[cfg(feature = "std")]
    impl qr_protocol::transaction::TransactionFormat for Runtime {
        type Hash = sp_core::H256;
        type AccountId = AccountId;
        type SrPublic = sp_core::sr25519::Public;
        type SrSignature = sp_core::sr25519::Signature;
        type SrPair = sp_core::sr25519::Pair;
        type Call = RuntimeCall;
        type Extension = TxExtension;
        type Implicit = (
            (),
            (),
            (),
            u32,
            u32,
            sp_core::H256,
            sp_core::H256,
            (),
            (),
            (),
            Option<[u8; 32]>,
            ((), ()),
        );
        type Extrinsic = UncheckedExtrinsic;
        const SPEC_VERSION: u32 = VERSION.spec_version;
        const TRANSACTION_VERSION: u32 = VERSION.transaction_version;

        fn build_tx_extension(nonce: u32) -> Self::Extension {
            (
                frame_system::AuthorizeCall::<crate::Runtime>::new(),
                frame_system::CheckNonZeroSender::<crate::Runtime>::new(),
                crate::CheckNonStakeSender,
                frame_system::CheckSpecVersion::<crate::Runtime>::new(),
                frame_system::CheckTxVersion::<crate::Runtime>::new(),
                frame_system::CheckGenesis::<crate::Runtime>::new(),
                frame_system::CheckEra::<crate::Runtime>::from(generic::Era::Immortal),
                frame_system::CheckNonce::<crate::Runtime>::from(nonce),
                frame_system::CheckWeight::<crate::Runtime>::new(),
                // tip 不属于 CitizenChain 五类费用，唯一协议值固定为零。 / Tip does not belong to the five types of fees of CitizenChain, and the unique agreement value is fixed at zero.
                pallet_transaction_payment::ChargeTransactionPayment::<crate::Runtime>::from(
                    genesis::core_const::TRANSACTION_TIP,
                ),
                frame_metadata_hash_extension::CheckMetadataHash::<crate::Runtime>::new(false),
                // 末两项与Runtime嵌套组合一致；两个空编码扩展保持原生签名材料不变。 / The final two items match the Runtime's nested composition; the two extensions with empty encodings leave native signing material unchanged.
                (
                    Default::default(),
                    frame_system::WeightReclaim::<crate::Runtime>::new(),
                ),
            )
        }

        fn implicit(genesis: sp_core::H256, spec_version: u32, tx_version: u32) -> Self::Implicit {
            (
                (),
                (),
                (),
                spec_version,
                tx_version,
                genesis,
                genesis,
                (),
                (),
                (),
                None,
                ((), ()),
            )
        }

        fn review_message(account: &[u8; 32], review: &[u8]) -> [u8; 32] {
            super::review_message(account, review)
        }

        fn sr_public(pair: &Self::SrPair) -> Self::SrPublic {
            sp_core::Pair::public(pair)
        }

        fn sr_sign(pair: &Self::SrPair, message: &[u8; 32]) -> Self::SrSignature {
            sp_core::Pair::sign(pair, message)
        }

        fn sr_verify(
            signature: &Self::SrSignature,
            message: &[u8; 32],
            public: &Self::SrPublic,
        ) -> bool {
            <Self::SrPair as sp_core::Pair>::verify(signature, message, public)
        }

        fn encode_sr25519(
            public: sp_core::sr25519::Public,
            signature: sp_core::sr25519::Signature,
            extensions: &[u8],
            call: &[u8],
        ) -> Vec<u8> {
            super::encode_transaction(
                &Proof::Sr25519 {
                    account: public.0,
                    signature: signature.0,
                },
                extensions,
                call,
            )
        }

        fn is_pq(wire: &[u8]) -> Result<bool, &'static str> {
            super::signature_parts(wire).map(|(public, _)| public.is_some())
        }

        fn sign_pq(
            child: &[u8; 32],
            review: &[u8],
            registered: bool,
            extensions: &[u8],
            call: &[u8],
        ) -> Result<Vec<u8>, &'static str> {
            super::sign_transaction(child, review, registered, extensions, call)
        }

        fn verify_pq(
            account: [u8; 32],
            wire: &[u8],
            review: &[u8],
            registered: bool,
            extensions: &[u8],
            call: &[u8],
        ) -> Result<Vec<u8>, &'static str> {
            super::verified_transaction(account, wire, review, registered, extensions, call)
        }
    }

    /// 签名账户必须有原生币余额，质押账户继续禁止直接签名。沿用现有扩展编码。 / The signature account must have a native currency balance, and the pledge account continues to prohibit direct signature. Follow the existing extended code.
    #[derive(Encode, Decode, DecodeWithMemTracking, Clone, Eq, PartialEq, TypeInfo, Debug)]
    pub struct CheckNonStakeSender;

    impl TransactionExtension<RuntimeCall> for CheckNonStakeSender
    where
        RuntimeCall: Dispatchable<Info = DispatchInfo>,
        <RuntimeCall as Dispatchable>::RuntimeOrigin: AsSystemOriginSigner<AccountId> + Clone,
    {
        const IDENTIFIER: &'static str = "CheckNonStakeSender";
        type Implicit = ();
        type Val = ();
        type Pre = ();

        fn weight(&self, _call: &RuntimeCall) -> Weight {
            <Runtime as frame_system::Config>::DbWeight::get()
                .reads(1)
                .saturating_add(Weight::from_parts(2_000_000, 3_593))
        }

        fn validate(
            &self,
            origin: RuntimeOrigin,
            _call: &RuntimeCall,
            _info: &DispatchInfoOf<RuntimeCall>,
            _len: usize,
            _self_implicit: Self::Implicit,
            _inherited_implication: &impl Encode,
            _source: TransactionSource,
        ) -> ValidateResult<Self::Val, RuntimeCall> {
            if let Some(who) = origin.as_system_origin_signer() {
                if !configs::exchange_same_account(who, _call) {
                    return Err(InvalidTransaction::Call.into());
                }
                if configs::is_stake_account(who) {
                    return Err(InvalidTransaction::Call.into());
                }
                if Balances::free_balance(who) == 0 {
                    return Err(InvalidTransaction::Payment.into());
                }
            }
            Ok((Default::default(), (), origin))
        }

        fn prepare(
            self,
            _val: Self::Val,
            _origin: &RuntimeOrigin,
            _call: &RuntimeCall,
            _info: &DispatchInfoOf<RuntimeCall>,
            _len: usize,
        ) -> Result<Self::Pre, TransactionValidityError> {
            Ok(())
        }

        fn post_dispatch_details(
            _pre: Self::Pre,
            _info: &DispatchInfo,
            _post_info: &PostDispatchInfoOf<RuntimeCall>,
            _len: usize,
            _result: &DispatchResult,
        ) -> Result<Weight, TransactionValidityError> {
            Ok(Weight::zero())
        }
    }

    /// 原生交易统一采用 V5；SDK 的 Ethereum 检查与固有交易保持原执行路径。 / Native transactions adopt V5 uniformly; SDK's Ethereum check and inherent transactions maintain the original execution path.
    #[derive(
        codec::Encode,
        codec::Decode,
        codec::DecodeWithMemTracking,
        Clone,
        PartialEq,
        Eq,
        Debug,
        sp_runtime::serde::Serialize,
        sp_runtime::serde::Deserialize,
    )]
    #[serde(crate = "sp_runtime::serde", transparent)]
    pub struct UncheckedExtrinsic(
        pub  generic::UncheckedExtrinsic<
            TransactionAddress,
            RuntimeCall,
            Signature,
            TxExtension,
            sp_runtime::traits::PipelineAtVers<1, NativeTxExtension>,
        >,
    );

    type SdkExtrinsic =
        pallet_revive::evm::runtime::UncheckedExtrinsic<TransactionAddress, Signature, EthExtraImpl>;

    impl
        From<
            generic::UncheckedExtrinsic<
                TransactionAddress,
                RuntimeCall,
                Signature,
                TxExtension,
                sp_runtime::traits::PipelineAtVers<1, NativeTxExtension>,
            >,
        > for UncheckedExtrinsic
    {
        fn from(
            value: generic::UncheckedExtrinsic<
                TransactionAddress,
                RuntimeCall,
                Signature,
                TxExtension,
                sp_runtime::traits::PipelineAtVers<1, NativeTxExtension>,
            >,
        ) -> Self {
            Self(value)
        }
    }
    impl From<UncheckedExtrinsic> for sp_runtime::OpaqueExtrinsic {
        fn from(value: UncheckedExtrinsic) -> Self {
            value.0.into()
        }
    }
    impl TypeInfo for UncheckedExtrinsic {
        type Identity = <SdkExtrinsic as TypeInfo>::Identity;
        fn type_info() -> scale_info::Type {
            SdkExtrinsic::type_info()
        }
    }
    impl sp_runtime::traits::ExtrinsicMetadata for UncheckedExtrinsic {
        const VERSIONS: &'static [u8] = &[5];
        type TransactionExtensionPipelines =
            <SdkExtrinsic as sp_runtime::traits::ExtrinsicMetadata>::TransactionExtensionPipelines;
    }
    impl sp_runtime::traits::ExtrinsicLike for UncheckedExtrinsic {
        fn is_bare(&self) -> bool {
            sp_runtime::traits::ExtrinsicLike::is_bare(&self.0)
        }
    }
    impl sp_runtime::traits::ExtrinsicCall for UncheckedExtrinsic {
        type Call = RuntimeCall;
        fn call(&self) -> &RuntimeCall {
            &self.0.function
        }
        fn into_call(self) -> RuntimeCall {
            self.0.function
        }
    }
    impl sp_runtime::traits::LazyExtrinsic for UncheckedExtrinsic {
        fn decode_unprefixed(data: &[u8]) -> Result<Self, codec::Error> {
            sp_runtime::traits::LazyExtrinsic::decode_unprefixed(data).map(Self)
        }
    }
    impl frame_support::dispatch::GetDispatchInfo for UncheckedExtrinsic {
        fn get_dispatch_info(&self) -> frame_support::dispatch::DispatchInfo {
            frame_support::dispatch::GetDispatchInfo::get_dispatch_info(&SdkExtrinsic::from(
                self.0.clone(),
            ))
        }
    }
    impl frame_support::traits::InherentBuilder for UncheckedExtrinsic {
        fn new_inherent(call: RuntimeCall) -> Self {
            generic::UncheckedExtrinsic::new_bare(call).into()
        }
    }
    /// FRAME 的交易构造合同同样只生成 V5，认证账户包含在唯一证明中。 / FRAME's transaction structure contract also only generates V5, and the authentication account is included in the unique certificate.
    impl frame_support::traits::SignedTransactionBuilder for UncheckedExtrinsic {
        type Address = ();
        type Signature = Proof;
        type Extension = TxExtension;
        fn new_signed_transaction(
            call: RuntimeCall,
            _: (),
            proof: Proof,
            checks: TxExtension,
        ) -> Self {
            generic::UncheckedExtrinsic::from_parts(
                call,
                generic::Preamble::General(sp_runtime::traits::ExtensionVariant::Other(
                    sp_runtime::traits::PipelineAtVers::<1, _>::new((
                        Authenticate::from(proof),
                        checks,
                    )),
                )),
            )
            .into()
        }
    }
    impl<Lookup> sp_runtime::traits::Checkable<Lookup> for UncheckedExtrinsic
    where
        SdkExtrinsic: sp_runtime::traits::Checkable<Lookup>,
    {
        type Checked = <SdkExtrinsic as sp_runtime::traits::Checkable<Lookup>>::Checked;
        fn check(self, lookup: &Lookup) -> Result<Self::Checked, TransactionValidityError> {
            use sp_runtime::generic::Preamble;
            use sp_runtime::traits::ExtensionVariant;
            match &self.0.preamble {
                Preamble::Bare(5) | Preamble::General(ExtensionVariant::Other(_)) => {}
                Preamble::General(ExtensionVariant::V0(_))
                    if matches!(
                        &self.0.function,
                        RuntimeCall::Revive(pallet_revive::Call::eth_transact { .. })
                            | RuntimeCall::CrossChain(
                                crosschain::Call::register_chain { .. }
                                    | crosschain::Call::submit_headers { .. }
                                    | crosschain::Call::receive { .. }
                                    | crosschain::Call::acknowledge { .. }
                                    | crosschain::Call::refund { .. }
                            )
                    ) => {}
                _ => return Err(InvalidTransaction::BadSigner.into()),
            }
            SdkExtrinsic::from(self.0).check(lookup)
        }
        #[cfg(feature = "try-runtime")]
        fn unchecked_into_checked_i_know_what_i_am_doing(
            self,
            lookup: &Lookup,
        ) -> Result<Self::Checked, TransactionValidityError> {
            self.check(lookup)
        }
    }

    /// 两种账户共用同一认证管线，业务检查的顺序与参数保持。 / The two accounts share the same authentication pipeline, and the order and parameters of business inspection are maintained.
    pub type NativeTxExtension = (Authenticate, TxExtension);

    pub struct RuntimeCallFilter;

    impl Contains<RuntimeCall> for RuntimeCallFilter {
        fn contains(call: &RuntimeCall) -> bool {
            match call {
                // 只开放 Ethereum 外层及验签转换后的执行入口；来源由 SetOrigin 校验。 / Only the execution entrance after the Ethereum outer layer and signature verification conversion is open; the source is verified by SetOrigin.
                // 普通合约不能借原生 dispatch 入口访问业务 pallet。 / Ordinary contracts cannot access the business pallet through the native dispatch entrance.
                RuntimeCall::Revive(call) => matches!(
                    call,
                    pallet_revive::Call::eth_transact { .. }
                        | pallet_revive::Call::eth_call { .. }
                        | pallet_revive::Call::eth_instantiate_with_code { .. }
                ),
                RuntimeCall::AssetConversion(call) => exchange_call_assets_allowed(call),
                RuntimeCall::PoolAssets(_) => false,
                RuntimeCall::CrossChain(_) => true,
                RuntimeCall::Utility(_) => transfer_batch(call).is_some(),
                // Balances 只作为底层余额账本和内部 Currency 能力保留。 / Balances is only reserved as the underlying balance ledger and internal Currency capacity.
                // 外部单账户链上转账唯一入口是 Onchain::transfer_with_remark。 / The only entrance for external single account on-chain transfer is Onchain::transfer_with_remark.
                RuntimeCall::Balances(_) => false,
                // 外部资产管理调用保持关闭；国家货币映射仅由跨链协议操作。 / External asset management remains closed; only the cross-chain protocol manages currency representations.
                RuntimeCall::Assets(_) => false,
                RuntimeCall::Offchain(_) => false,

                // ── 放行:逐 pallet 显式列出,不设 `_` 通配分支 ── / ── Release: explicitly listed by pallet, without `_` universal branch ──
                // 与`fee_route` 保持同一策略:新增 pallet 会触发编译期 / Maintain the same policy as `fee_route`: adding pallet will trigger the compilation period
                // non-exhaustive 错误,强制作者显式决定放行还是拒绝, / Non-exhaustive error, forcing the author to explicitly decide whether to release or reject,
                // 不会因为默认放行而悄悄把未审查的 extrinsic 暴露给外部。 / The uncensored extrinsic will not be quietly exposed to the outside because of the default release.
                // 系统与共识基础。 / System and consensus basis.
                RuntimeCall::System(_) | RuntimeCall::Timestamp(_) | RuntimeCall::Grandpa(_) => true,
                // 交易与发行。 / Transaction and issuance.
                RuntimeCall::Onchain(_)
                | RuntimeCall::Multisig(_)
                | RuntimeCall::CitizenPay(_)
                | RuntimeCall::FullnodeIssue(_)
                | RuntimeCall::ResolutionIssue(_)
                | RuntimeCall::CitizenIssue(_) => true,
                // 投票引擎核心与四个 sub-pallet。 / The voting engine core and four sub-pallets.
                RuntimeCall::VotingEngine(_)
                | RuntimeCall::InternalVote(_)
                | RuntimeCall::JointVote(_)
                | RuntimeCall::CitizenVote(_)
                | RuntimeCall::LegislateVote(_) => true,
                // 治理与协议升级。 / Governance and protocol upgrade.
                RuntimeCall::Upgrade(_)
                | RuntimeCall::Destroy(_)
                | RuntimeCall::manage(_)
                | RuntimeCall::Legislation(_) => true,
                // 机构实体生命周期和独立个人多签。 / Institutional entity lifecycle and independent individual multi-sign.
                RuntimeCall::PublicEntity(_)
                | RuntimeCall::PrivateEntity(_)
                | RuntimeCall::Personal(_) => true,
                // 身份与业务索引。 / Identity and business index.
                RuntimeCall::Identity(_) => true,
            }
        }
    }

    use frame_support::{storage::types::StorageMap, traits::{Get, OriginTrait, StorageInstance}, Identity};
    use sp_runtime::{AccountId32, traits::AsTransactionAuthorizedOrigin};

    pub struct AccountKeyStorage;
    impl StorageInstance for AccountKeyStorage {
        fn pallet_prefix() -> &'static str { super::ACCOUNT_AUTH_PREFIX }
        const STORAGE_PREFIX: &'static str = super::PUBLIC_KEY_ITEM;
    }
    /// 身份验证使用按账户标识登记的 ML-DSA 公钥。 / Authentication uses ML-DSA keys registered by account ID.
    pub type PqPublicKey = StorageMap<AccountKeyStorage, Identity, AccountId, PublicKey>;

    pub fn verify_account(
        account: &AccountId32,
        message: &[u8],
        signature: &[u8],
    ) -> bool {
        if let Some(public) = PqPublicKey::get(account) {
            let Ok(raw) = <[u8; crate::mldsa::SIGNATURE_BYTES]>::try_from(signature) else {
                return false;
            };
            return crate::mldsa::verify(&public, message, &crate::mldsa::Signature(raw));
        }
        if genesis::chain::Phase::<Runtime>::get() == genesis::chain::ChainPhase::Operation {
            return false;
        }
        let Ok(raw) = <[u8; 64]>::try_from(signature) else {
            return false;
        };
        let raw_account: [u8; 32] = *account.as_ref();
        sp_io::crypto::sr25519_verify(&raw.into(), message, &raw_account.into())
    }

    #[derive(
        Encode, Decode, DecodeWithMemTracking, Clone, Eq, PartialEq, TypeInfo,
    )]
    pub struct Authenticate(pub Proof);
    impl core::fmt::Debug for Authenticate {
        fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
            self.0.fmt(f)
        }
    }
    impl From<Proof> for Authenticate {
        fn from(proof: Proof) -> Self {
            Self(proof)
        }
    }

    impl TransactionExtension<RuntimeCall> for Authenticate {
        const IDENTIFIER: &'static str = "AccountAuth";
        type Implicit = ();
        type Val = Option<(AccountId32, PublicKey)>;
        type Pre = ();
        fn weight(&self, _: &RuntimeCall) -> Weight {
            let db = <Runtime as frame_system::Config>::DbWeight::get();
            match &self.0 {
                Proof::Sr25519 { .. } => frame_support::weights::constants::ExtrinsicBaseWeight::get()
                        .saturating_add(db.reads(2)).saturating_add(Weight::from_parts(0, 8_000)),
                Proof::First { .. } => Weight::from_parts(10_000_000_000, 8_000).saturating_add(db.reads_writes(2, 1)),
                Proof::Stored { .. } => Weight::from_parts(10_000_000_000, 8_000).saturating_add(db.reads(1)),
            }
        }
        fn validate(
            &self,
            mut origin: RuntimeOrigin,
            _: &RuntimeCall,
            _: &DispatchInfoOf<RuntimeCall>,
            _: usize,
            _: (),
            implication: &impl Encode,
            _: TransactionSource,
        ) -> ValidateResult<Self::Val, RuntimeCall> {
            if origin.is_transaction_authorized() {
                return Err(InvalidTransaction::BadSigner.into());
            }
            let (account, signature, public, pending) = match &self.0 {
                Proof::Sr25519 { account, signature } => {
                    let id = AccountId32::new(*account);
                    if genesis::chain::Phase::<Runtime>::get() == genesis::chain::ChainPhase::Operation || PqPublicKey::contains_key(&id) {
                        return Err(InvalidTransaction::BadSigner.into());
                    }
                    let message = transaction_message(account, &implication.encode());
                    if !sp_io::crypto::sr25519_verify(
                        &sp_core::sr25519::Signature::from_raw(*signature),
                        &message,
                        &sp_core::sr25519::Public::from_raw(*account),
                    ) {
                        return Err(InvalidTransaction::BadProof.into());
                    }
                    origin.set_caller_from_signed(id);
                    return Ok((Default::default(), None, origin));
                }
                Proof::First {
                    account,
                    public,
                    signature,
                } => {
                    if crate::mldsa::account_id(public) != *account {
                        return Err(InvalidTransaction::BadSigner.into());
                    }
                    let id = AccountId32::new(*account);
                    let existing = PqPublicKey::get(&id);
                    if existing.as_ref().is_some_and(|key| key != public) {
                        return Err(InvalidTransaction::BadSigner.into());
                    }
                    (
                        *account,
                        signature,
                        public.clone(),
                        if existing.is_none() {
                            Some((id, public.clone()))
                        } else {
                            None
                        },
                    )
                }
                Proof::Stored { account, signature } => {
                    let public = PqPublicKey::get(AccountId32::new(*account))
                        .ok_or(InvalidTransaction::BadSigner)?;
                    (*account, signature, public, None)
                }
            };
            let message = transaction_message(&account, &implication.encode());
            if !crate::mldsa::verify(&public, &message, signature) {
                return Err(InvalidTransaction::BadProof.into());
            }
            origin.set_caller_from_signed(AccountId32::new(account));
            Ok((Default::default(), pending, origin))
        }
        fn prepare(
            self,
            pending: Self::Val,
            _: &RuntimeOrigin,
            _: &RuntimeCall,
            _: &DispatchInfoOf<RuntimeCall>,
            _: usize,
        ) -> Result<(), TransactionValidityError> {
            if let Some((account, public)) = pending {
                match PqPublicKey::get(&account) {
                    Some(existing) if existing != public => {
                        return Err(InvalidTransaction::BadSigner.into())
                    }
                    Some(_) => {}
                    None => PqPublicKey::insert(account, public),
                }
            }
            Ok(())
        }
        fn post_dispatch_details(
            _: (),
            _: &DispatchInfoOf<RuntimeCall>,
            _: &PostDispatchInfoOf<RuntimeCall>,
            _: usize,
            _: &DispatchResult,
        ) -> Result<Weight, TransactionValidityError> {
            Ok(Weight::zero())
        }
    }
}

#[cfg(feature = "chain-runtime")]
pub use chain::*;
