//! 宿主端共用的链交易审阅、签名和组装。 / Shared host-side transaction review, signing and assembly.

use core::marker::PhantomData;
use parity_scale_codec::{Decode, Encode};

/// 由链提供具体交易类型、扩展和 V5 认证编码。 / The chain provides its transaction types, extensions and V5 authentication codec.
pub trait TransactionFormat {
    type Hash: From<[u8; 32]>;
    type AccountId: From<[u8; 32]>;
    type SrPublic: From<[u8; 32]> + AsRef<[u8; 32]>;
    type SrSignature: From<[u8; 64]>;
    type SrPair;
    type Call: Decode + Encode;
    type Extension: Encode;
    type Implicit: Encode;
    type Extrinsic: Decode + Encode;
    const SPEC_VERSION: u32;
    const TRANSACTION_VERSION: u32;

    fn build_tx_extension(nonce: u32) -> Self::Extension;
    fn implicit(genesis: Self::Hash, spec_version: u32, tx_version: u32) -> Self::Implicit;
    fn review_message(account: &[u8; 32], review: &[u8]) -> [u8; 32];
    fn sr_public(pair: &Self::SrPair) -> Self::SrPublic;
    fn sr_sign(pair: &Self::SrPair, message: &[u8; 32]) -> Self::SrSignature;
    fn sr_verify(
        signature: &Self::SrSignature,
        message: &[u8; 32],
        public: &Self::SrPublic,
    ) -> bool;
    fn encode_sr25519(
        public: Self::SrPublic,
        signature: Self::SrSignature,
        extensions: &[u8],
        call: &[u8],
    ) -> Vec<u8>;
    fn is_pq(wire: &[u8]) -> Result<bool, &'static str>;
    fn sign_pq(
        child: &[u8; 32],
        review: &[u8],
        registered: bool,
        extensions: &[u8],
        call: &[u8],
    ) -> Result<Vec<u8>, &'static str>;
    fn verify_pq(
        account: [u8; 32],
        wire: &[u8],
        review: &[u8],
        registered: bool,
        extensions: &[u8],
        call: &[u8],
    ) -> Result<Vec<u8>, &'static str>;
}

pub struct SigningMaterial<R: TransactionFormat> {
    pub call: R::Call,
    pub tx_ext: R::Extension,
    /// 钱包审阅的完整调用和扩展编码。 / Complete call and extension bytes reviewed by the wallet.
    pub payload: Vec<u8>,
}

impl<R: TransactionFormat> SigningMaterial<R> {
    pub fn signing_message(&self, account: &[u8; 32]) -> [u8; 32] {
        R::review_message(account, &self.payload)
    }
}

pub struct Signing<R>(PhantomData<R>);

impl<R: TransactionFormat> Signing<R> {
    pub fn build_tx_extension(nonce: u32) -> R::Extension {
        R::build_tx_extension(nonce)
    }

    /// 解码 runtime call，并拒绝尾随字节。 / Decode the runtime call and reject trailing bytes.
    pub fn decode_runtime_call(call_data: &[u8]) -> Result<R::Call, String> {
        let mut input = call_data;
        let call = R::Call::decode(&mut input)
            .map_err(|e| format!("call_data 不是当前 runtime 可解码调用: {e}"))?;
        if !input.is_empty() {
            return Err(format!("call_data 存在 {} 字节尾随数据", input.len()));
        }
        Ok(call)
    }

    /// 从 call_data 构建完整签名材料。 / Build complete signing material from call_data.
    pub fn build_signing_material(
        call_data: &[u8],
        genesis_hash: &[u8; 32],
        nonce: u32,
        spec_version: u32,
        tx_version: u32,
    ) -> Result<SigningMaterial<R>, String> {
        let call = Self::decode_runtime_call(call_data)?;
        Ok(Self::build_signing_material_from_call(
            call,
            R::Hash::from(*genesis_hash),
            nonce,
            spec_version,
            tx_version,
        ))
    }

    /// 从已解码 call 构建完整签名材料。 / Build complete signing material from an already decoded call.
    pub fn build_signing_material_from_call(
        call: R::Call,
        genesis_hash: R::Hash,
        nonce: u32,
        spec_version: u32,
        tx_version: u32,
    ) -> SigningMaterial<R> {
        let tx_ext = Self::build_tx_extension(nonce);
        let additional_signed = R::implicit(genesis_hash, spec_version, tx_version);
        // 完整审阅材料保留业务字段；实际签名统一绑定账户及认证管线版本。 / Complete review material retains the business fields; actual signing always binds the account and authentication-pipeline version.
        let review_payload = (&call, &tx_ext, additional_signed).encode();
        SigningMaterial {
            call,
            tx_ext,
            payload: review_payload,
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
            Self::build_signing_material(call_data, genesis_hash, nonce, spec_version, tx_version)?;
        let message = material.signing_message(account).to_vec();
        Ok((material.payload, message))
    }

    /// sha256 hex，用于会话校验和日志定位。 / Sha256 hex, used for session checksum log positioning.
    pub fn sha256_hex(data: &[u8]) -> String {
        hex::encode(sp_crypto_hashing::sha2_256(data))
    }

    /// 解析跨端唯一格式的 32 字节 sr25519 公钥：小写 `0x` + 64 位十六进制。 / Parse the 32-byte sr25519 public key of cross-end unique format: lowercase `0x` + 64-bit hexadecimal.
    pub fn parse_sr25519_public_key(public_key: &str) -> Result<R::SrPublic, String> {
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
        Ok(R::SrPublic::from(bytes))
    }

    /// 解析 64 字节 sr25519 签名 hex。 / Parse a hex-encoded 64-byte sr25519 signature.
    pub fn parse_sr25519_signature_hex(signature_hex: &str) -> Result<R::SrSignature, String> {
        let raw = hex::decode(signature_hex.trim_start_matches("0x"))
            .map_err(|e| format!("签名解码失败: {e}"))?;
        let bytes = <[u8; 64]>::try_from(raw.as_slice()).map_err(|_| "签名必须 64 字节")?;
        Ok(R::SrSignature::from(bytes))
    }

    /// 使用共享签名字节本地验签。 / Use shared signature byte local signature verification.
    pub fn verify_signature(
        material: &SigningMaterial<R>,
        signature: &R::SrSignature,
        public: &R::SrPublic,
    ) -> bool {
        R::sr_verify(
            signature,
            &material.signing_message(public.as_ref()),
            public,
        )
    }

    /// sr25519 公钥对应的 AccountId。 / AccountId corresponding to sr25519 public key.
    pub fn account_id_from_public(public: R::SrPublic) -> R::AccountId {
        R::AccountId::from(*public.as_ref())
    }

    /// 用 sr25519 pair 对共享签名字节签名。 / Sign the shared signing bytes with an sr25519 pair.
    pub fn sign_material_with_pair(
        material: &SigningMaterial<R>,
        sender: &R::SrPair,
    ) -> R::SrSignature {
        R::sr_sign(
            sender,
            &material.signing_message(R::sr_public(sender).as_ref()),
        )
    }

    /// 两种账户共用 V5 通用交易编码，sr 证明不包含独立外层签名。 / Both account types share V5 general-transaction encoding; an sr proof contains no separate outer signature.
    pub fn assemble_signed_extrinsic(
        material: SigningMaterial<R>,
        public: R::SrPublic,
        signature: R::SrSignature,
    ) -> R::Extrinsic {
        let bytes = R::encode_sr25519(
            public,
            signature,
            &material.tx_ext.encode(),
            &material.call.encode(),
        );
        R::Extrinsic::decode(&mut &bytes[..]).expect("统一 V5 编码器必须产出规范交易")
    }

    /// signed extrinsic 的 0x-prefixed SCALE hex。 / Signed extrinsic's 0x-prefixed SCALE hex.
    pub fn signed_extrinsic_hex(extrinsic: &R::Extrinsic) -> String {
        format!("0x{}", hex::encode(extrinsic.encode()))
    }

    /// 使用指定 runtime 版本构建并签名 extrinsic。 / Build and sign an extrinsic using the specified runtime version.
    pub fn build_signed_extrinsic_with_pair(
        call: R::Call,
        genesis_hash: R::Hash,
        nonce: u32,
        spec_version: u32,
        tx_version: u32,
        sender: &R::SrPair,
    ) -> R::Extrinsic {
        let material = Self::build_signing_material_from_call(
            call,
            genesis_hash,
            nonce,
            spec_version,
            tx_version,
        );
        let public = R::sr_public(sender);
        let signature = Self::sign_material_with_pair(&material, sender);
        Self::assemble_signed_extrinsic(material, public, signature)
    }

    /// 使用本机 runtime 版本构建并签名 extrinsic，供 benchmark/本地结算沿用既有语义。 / Build and sign an extrinsic using the local runtime version, preserving the established behavior for benchmarks and local settlement.
    pub fn build_signed_extrinsic_local(
        call: R::Call,
        genesis_hash: R::Hash,
        nonce: u32,
        sender: &R::SrPair,
    ) -> R::Extrinsic {
        Self::build_signed_extrinsic_with_pair(
            call,
            genesis_hash,
            nonce,
            R::SPEC_VERSION,
            R::TRANSACTION_VERSION,
            sender,
        )
    }

    /// 使用官方 V5 通用交易和版本 1 管线，复用既有审阅字节作为签名约束的规范尾部。 / Use the official V5 general transaction and version-1 pipeline, reusing the existing review bytes as the canonical suffix constrained by the signature.
    pub fn build_pq_signed_extrinsic(
        call: R::Call,
        genesis_hash: R::Hash,
        nonce: u32,
        spec_version: u32,
        tx_version: u32,
        child: &[u8; 32],
        first: bool,
    ) -> R::Extrinsic {
        let material = Self::build_signing_material_from_call(
            call,
            genesis_hash,
            nonce,
            spec_version,
            tx_version,
        );
        let bytes = R::sign_pq(
            child,
            &material.payload,
            !first,
            &material.tx_ext.encode(),
            &material.call.encode(),
        )
        .expect("固定交易材料的 PQ 签名与编码必须有效");
        R::Extrinsic::decode(&mut &bytes[..]).expect("统一模块生成的运行时交易编码必须有效")
    }

    /// 节点与链上中国共用交易组装入口，所选算法的密钥必须与目标 AccountId 对应。 / The node shares the transaction assembly entrance with China on the chain, and the key of the selected algorithm must correspond to the target AccountId.
    pub fn assemble_account_signed_extrinsic(
        material: SigningMaterial<R>,
        account: [u8; 32],
        wire: &[u8],
        pq_registered: bool,
    ) -> Result<R::Extrinsic, String> {
        if !R::is_pq(wire)? {
            let bytes: [u8; 64] = wire.try_into().map_err(|_| "sr signature length")?;
            let signature = R::SrSignature::from(bytes);
            let public = R::SrPublic::from(account);
            if !Self::verify_signature(&material, &signature, &public) {
                return Err("sr25519 signature rejected".into());
            }
            return Ok(Self::assemble_signed_extrinsic(material, public, signature));
        }
        let bytes = R::verify_pq(
            account,
            wire,
            &material.payload,
            pq_registered,
            &material.tx_ext.encode(),
            &material.call.encode(),
        )?;
        R::Extrinsic::decode(&mut &bytes[..]).map_err(|error| error.to_string())
    }
}
