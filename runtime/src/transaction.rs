//! 宿主端按实际 Runtime 类型构造、验签和组装链交易。 / Build and verify host transactions using the concrete Runtime types.

use codec::{Decode, Encode};
use sp_core::{sr25519, Pair, H256};
use sp_runtime::{generic::Era, traits::IdentifyAccount, AccountId32, MultiSigner};

pub use mldsa;

/// 链交易签名材料，供 QR 冷签和本机热签共用。 / Chain-transaction signing material shared by QR cold signing and local hot signing.
pub struct SigningMaterial {
    pub call: crate::RuntimeCall,
    pub tx_ext: crate::TxExtension,
    /// QR `b.d` 必须携带的完整审阅载荷。 / The complete review load that QR `b.d` must carry.
    ///
    /// 审阅使用完整调用与扩展字节；两种算法均对绑定账户的 V5 摘要签名。 / Review the complete call and extension bytes; both algorithms sign the V5 digest bound to the account.
    pub payload: Vec<u8>,
}

/// 解码 runtime call，并拒绝尾随字节。 / Decode the runtime call and reject trailing bytes.
pub fn decode_runtime_call(call_data: &[u8]) -> Result<crate::RuntimeCall, String> {
    let mut input = call_data;
    let call = crate::RuntimeCall::decode(&mut input)
        .map_err(|e| format!("call_data 不是当前 runtime 可解码调用: {e}"))?;
    if !input.is_empty() {
        return Err(format!("call_data 存在 {} 字节尾随数据", input.len()));
    }
    Ok(call)
}

/// 构建 runtime 定义的交易扩展，顺序必须与 `Runtime::TxExtension` 一致。 / To build a transaction extension defined by runtime, the order must be consistent with `Runtime::TxExtension`.
pub fn build_tx_extension(nonce: u32) -> crate::TxExtension {
    (
        frame_system::AuthorizeCall::<crate::Runtime>::new(),
        frame_system::CheckNonZeroSender::<crate::Runtime>::new(),
        crate::CheckNonStakeSender,
        frame_system::CheckSpecVersion::<crate::Runtime>::new(),
        frame_system::CheckTxVersion::<crate::Runtime>::new(),
        frame_system::CheckGenesis::<crate::Runtime>::new(),
        frame_system::CheckEra::<crate::Runtime>::from(Era::Immortal),
        frame_system::CheckNonce::<crate::Runtime>::from(nonce),
        frame_system::CheckWeight::<crate::Runtime>::new(),
        // tip 不属于 CitizenChain 五类费用，唯一协议值固定为零。 / Tip does not belong to the five types of fees of CitizenChain, and the unique agreement value is fixed at zero.
        pallet_transaction_payment::ChargeTransactionPayment::<crate::Runtime>::from(
            primitives::fee_policy::TRANSACTION_TIP,
        ),
        frame_metadata_hash_extension::CheckMetadataHash::<crate::Runtime>::new(false),
        // 末两项与Runtime嵌套组合一致；两个空编码扩展保持原生签名材料不变。 / The final two items match the Runtime's nested composition; the two extensions with empty encodings leave native signing material unchanged.
        (
            Default::default(),
            frame_system::WeightReclaim::<crate::Runtime>::new(),
        ),
    )
}

/// 从 call_data 构建完整签名材料。 / Build complete signing material from call_data.
pub fn build_signing_material(
    call_data: &[u8],
    genesis_hash: &[u8; 32],
    nonce: u32,
    spec_version: u32,
    tx_version: u32,
) -> Result<SigningMaterial, String> {
    let call = decode_runtime_call(call_data)?;
    Ok(build_signing_material_from_call(
        call,
        H256::from_slice(genesis_hash),
        nonce,
        spec_version,
        tx_version,
    ))
}

/// 从已解码 call 构建完整签名材料。 / Build complete signing material from an already decoded call.
pub fn build_signing_material_from_call(
    call: crate::RuntimeCall,
    genesis_hash: H256,
    nonce: u32,
    spec_version: u32,
    tx_version: u32,
) -> SigningMaterial {
    let tx_ext = build_tx_extension(nonce);
    let additional_signed = (
        (),
        (),
        (),
        spec_version,
        tx_version,
        genesis_hash,
        genesis_hash,
        (),
        (),
        (),
        None::<[u8; 32]>,
        ((), ()),
    );
    // 完整审阅材料保留业务字段；实际签名统一绑定账户及认证管线版本。 / Complete review material retains the business fields; actual signing always binds the account and authentication-pipeline version.
    let review_payload = (call.clone(), tx_ext.clone(), additional_signed).encode();
    SigningMaterial {
        call,
        tx_ext,
        payload: review_payload,
    }
}

impl SigningMaterial {
    pub fn signing_message(&self, account: &[u8; 32]) -> [u8; 32] {
        mldsa::review_message(account, &self.payload)
    }
}

/// 构建 QR 冷签需要的完整审阅 payload 和账户绑定的 V5 签名摘要。 / Build the complete review payload required for QR cold signing and the account-bound V5 signing digest.
pub fn build_signing_payloads(
    account: &[u8; 32],
    call_data: &[u8],
    genesis_hash: &[u8; 32],
    nonce: u32,
    spec_version: u32,
    tx_version: u32,
) -> Result<(Vec<u8>, Vec<u8>), String> {
    let material =
        build_signing_material(call_data, genesis_hash, nonce, spec_version, tx_version)?;
    let message = material.signing_message(account).to_vec();
    Ok((material.payload, message))
}

/// sha256 hex，用于会话校验和日志定位。 / Sha256 hex, used for session checksum log positioning.
pub fn sha256_hex(data: &[u8]) -> String {
    hex::encode(sp_io::hashing::sha2_256(data))
}

/// 解析跨端唯一格式的 32 字节 sr25519 公钥：小写 `0x` + 64 位十六进制。 / Parse the 32-byte sr25519 public key of cross-end unique format: lowercase `0x` + 64-bit hexadecimal.
pub fn parse_sr25519_public_key(public_key: &str) -> Result<sr25519::Public, String> {
    if public_key.len() != 66
        || !public_key.starts_with("0x")
        || !public_key[2..]
            .chars()
            .all(|ch| ch.is_ascii_digit() || ('a'..='f').contains(&ch))
    {
        return Err("公钥格式无效，应为小写 0x + 64 位十六进制".to_string());
    }
    let raw = hex::decode(&public_key[2..]).map_err(|e| format!("公钥解码失败: {e}"))?;
    let bytes = <[u8; 32]>::try_from(raw.as_slice()).map_err(|_| "公钥必须 32 字节")?;
    Ok(sr25519::Public::from_raw(bytes))
}

/// 解析 64 字节 sr25519 签名 hex。 / Parse a hex-encoded 64-byte sr25519 signature.
pub fn parse_sr25519_signature_hex(signature_hex: &str) -> Result<sr25519::Signature, String> {
    let raw = hex::decode(signature_hex.trim_start_matches("0x"))
        .map_err(|e| format!("签名解码失败: {e}"))?;
    let bytes = <[u8; 64]>::try_from(raw.as_slice()).map_err(|_| "签名必须 64 字节")?;
    Ok(sr25519::Signature::from_raw(bytes))
}

/// 使用共享签名字节本地验签。 / Use shared signature byte local signature verification.
pub fn verify_signature(
    material: &SigningMaterial,
    signature: &sr25519::Signature,
    public: &sr25519::Public,
) -> bool {
    sr25519::Pair::verify(signature, &material.signing_message(&public.0), public)
}

/// sr25519 公钥对应的 AccountId。 / AccountId corresponding to sr25519 public key.
pub fn account_id_from_public(public: sr25519::Public) -> AccountId32 {
    MultiSigner::from(public).into_account()
}

/// 用 sr25519 pair 对共享签名字节签名。 / Sign the shared signing bytes with an sr25519 pair.
pub fn sign_material_with_pair(
    material: &SigningMaterial,
    sender: &sr25519::Pair,
) -> sr25519::Signature {
    sender.sign(&material.signing_message(&sender.public().0))
}

/// 两种账户共用 V5 通用交易编码，sr 证明不包含独立外层签名。 / Both account types share V5 general-transaction encoding; an sr proof contains no separate outer signature.
pub fn assemble_signed_extrinsic(
    material: SigningMaterial,
    public: sr25519::Public,
    signature: sr25519::Signature,
) -> crate::UncheckedExtrinsic {
    let proof = mldsa::Proof::Sr25519 {
        account: public.0,
        signature: signature.0,
    };
    let bytes =
        mldsa::encode_transaction(&proof, &material.tx_ext.encode(), &material.call.encode());
    crate::UncheckedExtrinsic::decode(&mut &bytes[..]).expect("统一 V5 编码器必须产出规范交易")
}

/// signed extrinsic 的 0x-prefixed SCALE hex。 / Signed extrinsic's 0x-prefixed SCALE hex.
pub fn signed_extrinsic_hex(extrinsic: &crate::UncheckedExtrinsic) -> String {
    format!("0x{}", hex::encode(extrinsic.encode()))
}

/// 使用指定 runtime 版本构建并签名 extrinsic。 / Build and sign an extrinsic using the specified runtime version.
pub fn build_signed_extrinsic_with_pair(
    call: crate::RuntimeCall,
    genesis_hash: H256,
    nonce: u32,
    spec_version: u32,
    tx_version: u32,
    sender: &sr25519::Pair,
) -> crate::UncheckedExtrinsic {
    let material =
        build_signing_material_from_call(call, genesis_hash, nonce, spec_version, tx_version);
    let public = sender.public();
    let signature = sign_material_with_pair(&material, sender);
    assemble_signed_extrinsic(material, public, signature)
}

/// 使用本机 runtime 版本构建并签名 extrinsic，供 benchmark/本地结算沿用既有语义。 / Build and sign an extrinsic using the local runtime version, preserving the established behavior for benchmarks and local settlement.
pub fn build_signed_extrinsic_local(
    call: crate::RuntimeCall,
    genesis_hash: H256,
    nonce: u32,
    sender: &sr25519::Pair,
) -> crate::UncheckedExtrinsic {
    build_signed_extrinsic_with_pair(
        call,
        genesis_hash,
        nonce,
        crate::VERSION.spec_version,
        crate::VERSION.transaction_version,
        sender,
    )
}

/// 使用官方 V5 通用交易和版本 1 管线，复用既有审阅字节作为签名约束的规范尾部。 / Use the official V5 general transaction and version-1 pipeline, reusing the existing review bytes as the canonical suffix constrained by the signature.
pub fn build_pq_signed_extrinsic(
    call: crate::RuntimeCall,
    genesis_hash: H256,
    nonce: u32,
    spec_version: u32,
    tx_version: u32,
    child: &[u8; 32],
    first: bool,
) -> crate::UncheckedExtrinsic {
    let material =
        build_signing_material_from_call(call, genesis_hash, nonce, spec_version, tx_version);
    let bytes = mldsa::sign_transaction(
        child,
        &material.payload,
        !first,
        &material.tx_ext.encode(),
        &material.call.encode(),
    )
    .expect("固定交易材料的 PQ 签名与编码必须有效");
    crate::UncheckedExtrinsic::decode(&mut &bytes[..])
        .expect("统一模块生成的运行时交易编码必须有效")
}

/// 节点与链上中国共用交易组装入口，所选算法的密钥必须与目标 AccountId 对应。 / The node shares the transaction assembly entrance with China on the chain, and the key of the selected algorithm must correspond to the target AccountId.
pub fn assemble_account_signed_extrinsic(
    material: SigningMaterial,
    account: [u8; 32],
    wire: &[u8],
    pq_registered: bool,
) -> Result<crate::UncheckedExtrinsic, String> {
    if mldsa::signature_parts(wire)?.0.is_none() {
        let signature =
            sr25519::Signature::from_raw(wire.try_into().map_err(|_| "sr signature length")?);
        let public = sr25519::Public::from_raw(account);
        if !verify_signature(&material, &signature, &public) {
            return Err("sr25519 signature rejected".into());
        }
        return Ok(assemble_signed_extrinsic(material, public, signature));
    }
    let bytes = mldsa::verified_transaction(
        account,
        wire,
        &material.payload,
        pq_registered,
        &material.tx_ext.encode(),
        &material.call.encode(),
    )?;
    crate::UncheckedExtrinsic::decode(&mut &bytes[..]).map_err(|error| error.to_string())
}
