//! 已签名交易组装，复用所属签名材料。 / Assemble signed transactions using the signing material owned by this component.
use crate::{
    build_signing_material_from_call, sign_material_with_pair,
    SigningMaterial,
};
use codec::Encode;
use sp_core::{sr25519, Pair, H256};

/// 两种账户共用 V5 通用交易编码，sr 证明不包含独立外层签名。 / Both account types share V5 general-transaction encoding; an sr proof contains no separate outer signature.
pub fn assemble_signed_extrinsic(
    material: SigningMaterial,
    public: sr25519::Public,
    signature: sr25519::Signature,
) -> runtime::UncheckedExtrinsic {
    use codec::Decode;
    let proof = mldsa::Proof::Sr25519 {
        account: public.0,
        signature: signature.0,
    };
    let bytes =
        mldsa::encode_transaction(&proof, &material.tx_ext.encode(), &material.call.encode());
    runtime::UncheckedExtrinsic::decode(&mut &bytes[..]).expect("统一 V5 编码器必须产出规范交易")
}

/// signed extrinsic 的 0x-prefixed SCALE hex。 / Signed extrinsic's 0x-prefixed SCALE hex.
pub fn signed_extrinsic_hex(extrinsic: &runtime::UncheckedExtrinsic) -> String {
    format!("0x{}", hex::encode(extrinsic.encode()))
}

/// 使用指定 runtime 版本构建并签名 extrinsic。 / Build and sign an extrinsic using the specified runtime version.
pub fn build_signed_extrinsic_with_pair(
    call: runtime::RuntimeCall,
    genesis_hash: H256,
    nonce: u32,
    spec_version: u32,
    tx_version: u32,
    sender: &sr25519::Pair,
) -> runtime::UncheckedExtrinsic {
    let material =
        build_signing_material_from_call(call, genesis_hash, nonce, spec_version, tx_version);
    let public = sender.public();
    let signature = sign_material_with_pair(&material, sender);
    assemble_signed_extrinsic(material, public, signature)
}

/// 使用本机 runtime 版本构建并签名 extrinsic，供 benchmark/本地结算沿用既有语义。 / Build and sign an extrinsic using the local runtime version, preserving the established behavior for benchmarks and local settlement.
pub fn build_signed_extrinsic_local(
    call: runtime::RuntimeCall,
    genesis_hash: H256,
    nonce: u32,
    sender: &sr25519::Pair,
) -> runtime::UncheckedExtrinsic {
    build_signed_extrinsic_with_pair(
        call,
        genesis_hash,
        nonce,
        runtime::VERSION.spec_version,
        runtime::VERSION.transaction_version,
        sender,
    )
}

/// 使用官方 V5 通用交易和版本 1 管线，复用既有审阅字节作为签名约束的规范尾部。 / Use the official V5 general transaction and version-1 pipeline, reusing the existing review bytes as the canonical suffix constrained by the signature.
pub fn build_pq_signed_extrinsic(
    call: runtime::RuntimeCall,
    genesis_hash: H256,
    nonce: u32,
    spec_version: u32,
    tx_version: u32,
    child: &[u8; 32],
    first: bool,
) -> runtime::UncheckedExtrinsic {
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
    use codec::Decode;
    runtime::UncheckedExtrinsic::decode(&mut &bytes[..])
        .expect("统一模块生成的运行时交易编码必须有效")
}

/// 节点与链上中国共用交易组装入口，所选算法的密钥必须与目标 AccountId 对应。 / The node shares the transaction assembly entrance with China on the chain, and the key of the selected algorithm must correspond to the target AccountId.
pub fn assemble_account_signed_extrinsic(
    material: SigningMaterial,
    account: [u8; 32],
    wire: &[u8],
    pq_registered: bool,
) -> Result<runtime::UncheckedExtrinsic, String> {
    if mldsa::signature_parts(wire)?.0.is_none() {
        let signature =
            sr25519::Signature::from_raw(wire.try_into().map_err(|_| "sr signature length")?);
        let public = sr25519::Public::from_raw(account);
        if !crate::verify_signature(&material, &signature, &public) {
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
    use codec::Decode;
    runtime::UncheckedExtrinsic::decode(&mut &bytes[..]).map_err(|error| error.to_string())
}
