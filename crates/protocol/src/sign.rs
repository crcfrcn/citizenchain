//! 构造带操作标签的签名原文和摘要。 / Construct tagged signing preimages and digests.

#[cfg(feature = "signing")]
use alloc::vec::Vec;
#[cfg(feature = "signing")]
use sp_crypto_hashing::blake2_256;

/// 地址与签名共用域前缀。 / Domain prefix shared by addresses and signatures.
pub const GMB: &[u8; 3] = b"GMB";

/// CID 最大字节数。 / Maximum CID length in bytes.
pub const CID_NUMBER_MAX_BYTES: u32 = 32;

// QR_V1 码型和动作编号。 / QR_V1 message and action codes.

/// 临时扫码签名请求的统一签发窗口（秒）。 / Default issuance window and upper bound for temporary QR signing requests, in seconds.
pub const QR_SIGN_REQUEST_LIFETIME_SECS: u64 = 600;

/// 签名请求。 / Signing request.
pub const QR_KIND_SIGN_REQUEST: u8 = 1;
/// 签名响应。 / Signing response.
pub const QR_KIND_SIGN_RESPONSE: u8 = 2;
/// 联系人码。 / Contact code.
pub const QR_KIND_USER_CONTACT: u8 = 3;
/// 转账码。 / Transfer code.
pub const QR_KIND_USER_TRANSFER: u8 = 4;

/// 登录动作。 / Login action.
pub const QR_ACTION_LOGIN: u16 = 1;
/// 公民档案确认动作。 / Citizen record confirmation.
pub const QR_ACTION_CITIZEN_IDENTITY: u16 = 2;
/// 链上中国操作确认。 / OnChina operation confirmation.
pub const QR_ACTION_ONCHINA_CONFIRM: u16 = 3;
/// 本机岗位授权。 / Local role authorization.
pub const QR_ACTION_ROLE_ACCESS: u16 = 5;
/// 清算行解密授权。 / Clearing bank decryption authorization.
pub const QR_ACTION_CLEARING_DECRYPT: u16 = 6;
/// Runtime 升级哈希直签。 / Direct Runtime upgrade hash signing.
pub const QR_ACTION_RUNTIME_UPGRADE_HASH: u16 = 7;
/// 广场账户动作使用 0x1D 域。 / Square account actions use domain 0x1D.
pub const QR_ACTION_SQUARE_ACCOUNT: u16 = 9;
/// 公民付资金批准签署完整出款载荷。 / Citizen Pay approval signs the complete payout.
pub const QR_ACTION_CITIZENPAY_PAYOUT_APPROVAL: u16 = 22;

/// 机构配置逐岗审批，签署完整的 SCALE 配置请求。 / Approve an institution configuration in a specific role.
pub const QR_ACTION_INSTITUTION_CONFIGURATION_APPROVAL: u16 = 23;
pub const QR_ACTION_INSTITUTION_APPOINTMENT_APPROVAL: u16 = 24;
pub const INSTITUTION_APPOINTMENT_DOMAIN: &[u8; 23] = b"institution-appointment";
/// 已由机构 Runtime 配置签名合同固定的原文前缀。 / Preimage prefix fixed by the institution Runtime.
pub const INSTITUTION_CONFIGURATION_DOMAIN: &[u8; 25] = b"institution-configuration";

/// 动作码高字节是 pallet，低字节是 call。 / The high byte is the pallet index and the low byte is the call index.
pub const fn qr_chain_action(pallet_index: u8, call_index: u8) -> u16 {
    ((pallet_index as u16) << 8) | call_index as u16
}

// 0x18 和 0x19 签原始载荷，其余现行哈希域见 SIGN_OP_TAGS。 / Tags 0x18 and 0x19 sign raw payloads. SIGN_OP_TAGS lists active hash domains.
// 新增标签向上分配，保留 0x00–0x0F 和已撤销值。 / Allocate higher tags while reserving 0x00–0x0F and retired values.

/// 公民档案上链确认。 / Confirm a citizen record on-chain.
pub const OP_SIGN_CITIZEN_IDENTITY: u8 = 0x10;
/// 旧账户签署匿名 CID 换绑授权。 / The old account signs anonymous CID rebinding.
pub const OP_SIGN_CID_REBIND: u8 = 0x11;
/// 注册局首次占号由新账户签署，revision 为零。 / The new account signs registrar reservation with revision zero.
pub const OP_SIGN_CID_OCCUPY: u8 = 0x12;
/// 保留历史机构登记域。 / Retain the historical institution registration domain.
pub const OP_SIGN_INST: u8 = 0x13;
/// 保留历史注销证明域。 / Retain the historical deregistration domain.
pub const OP_SIGN_DEREGISTER: u8 = 0x14;

/// L3 支付。 / L3 payment.
pub const OP_SIGN_L3_PAY: u8 = 0x15;
/// 链下批次结算。 / Off-chain batch settlement.
pub const OP_SIGN_OFFCHAIN_BATCH: u8 = 0x16;
/// L2 确认。 / L2 acknowledgement.
pub const OP_SIGN_L2_ACK: u8 = 0x17;

/// 岗位授权签原始二进制载荷。 / Role authorization signs the raw binary payload.
pub const OP_SIGN_ROLE_ACCESS: u8 = 0x18;
/// 解密授权签原始二进制载荷。 / Decryption authorization signs the raw binary payload.
pub const OP_SIGN_CLEARING_DECRYPT: u8 = 0x19;

/// 当前 CID 绑定账户授权 MLS 公钥登记。 / The CID-bound account authorizes MLS key registration.
pub const OP_SIGN_MLS_DEVICE_BIND: u8 = 0x1C;
/// 广场账户敏感操作的主钥授权。 / Primary-key authorization for sensitive Square actions.
pub const OP_SIGN_SQUARE_ACTION: u8 = 0x1D;
/// GRANDPA 换钥和恢复的持钥证明。 / Key possession proof for GRANDPA rotation and recovery.
pub const OP_SIGN_GRANDPA_KEY_CHANGE: u8 = 0x1E;
/// 注册局代换绑时由新账户签署版本化授权。 / The new account signs versioned authorization for registrar rebinding.
pub const OP_SIGN_CID_REGISTRAR_REBIND: u8 = 0x1F;
/// 链上中国操作确认签名域。 / OnChina operation confirmation domain.
pub const OP_SIGN_ONCHINA_CONFIRM: u8 = 0x20;
/// 旧默认账户签署本机新的账户顺序。 / The old default account signs the new local account order.
pub const OP_SIGN_SWITCH_DEFAULT_ACCOUNT: u8 = 0x21;
/// 热钥用目标账户和挑战证明本机控制。 / The hot key proves local control of the target account using a challenge.
pub const OP_SIGN_WALLET_MODE: u8 = 0x23;
/// 本机发布授权须同时通过 Touch ID。 / Local release authorization also requires Touch ID.
pub const OP_SIGN_PUBLISH: u8 = 0x24;
/// 公民付余额出款授权。 / Citizen Pay balance payout authorization.
pub const OP_SIGN_CITIZENPAY_PAYOUT: u8 = 0x26;

/// GMB 和操作标签合计四字节。 / GMB and the operation tag total four bytes.
pub const BINARY_PREFIX_LEN: usize = 4;
/// 岗位授权的固定 CID 槽长。 / Fixed CID slot for role authorization.
pub const ROLE_ACCESS_CID_LEN: usize = CID_NUMBER_MAX_BYTES as usize;
/// 岗位授权原文的总长度。 / Total length of the role signing preimage.
pub const ROLE_ACCESS_PAYLOAD_LEN: usize =
    BINARY_PREFIX_LEN + ROLE_ACCESS_CID_LEN + 4 + 1 + 32 + 8 + 16;
/// 解密授权的固定 CID 槽长。 / Fixed CID slot for decryption authorization.
pub const CLEARING_DECRYPT_CID_LEN: usize = CID_NUMBER_MAX_BYTES as usize;
/// 解密授权原文的总长度。 / Total length of the decryption signing preimage.
pub const CLEARING_DECRYPT_PAYLOAD_LEN: usize =
    BINARY_PREFIX_LEN + CLEARING_DECRYPT_CID_LEN + 32 + 8 + 16;

/// 构造 GMB 加标签的四字节域头。 / Build the four-byte GMB and tag prefix.
pub fn binary_domain_prefix(op_tag: u8) -> [u8; BINARY_PREFIX_LEN] {
    let mut prefix = [0u8; BINARY_PREFIX_LEN];
    prefix[..GMB.len()].copy_from_slice(GMB);
    prefix[GMB.len()] = op_tag;
    prefix
}

/// 构造岗位授权原文。CID 右补零，时间戳用小端。 / Build the role preimage with a zero-padded CID and little-endian timestamp.
#[cfg(feature = "signing")]
pub fn role_access_payload(
    cid_number: &[u8],
    institution_code: &[u8; 4],
    kind: u8,
    signer_public_key: &[u8; 32],
    timestamp: u64,
    nonce: &[u8; 16],
) -> Option<Vec<u8>> {
    if cid_number.is_empty() || cid_number.len() > ROLE_ACCESS_CID_LEN {
        return None;
    }
    let mut payload = Vec::with_capacity(ROLE_ACCESS_PAYLOAD_LEN);
    payload.extend_from_slice(&binary_domain_prefix(OP_SIGN_ROLE_ACCESS));
    payload.extend_from_slice(cid_number);
    payload.resize(BINARY_PREFIX_LEN + ROLE_ACCESS_CID_LEN, 0);
    payload.extend_from_slice(institution_code);
    payload.push(kind);
    payload.extend_from_slice(signer_public_key);
    payload.extend_from_slice(&timestamp.to_le_bytes());
    payload.extend_from_slice(nonce);
    Some(payload)
}

/// 构造清算解密原文。CID 槽固定 32 字节，时间戳用小端。 / Build the clearing preimage with a 32-byte CID slot and little-endian timestamp.
#[cfg(feature = "signing")]
pub fn clearing_decrypt_payload(
    cid_number: &[u8],
    signer_public_key: &[u8; 32],
    timestamp: u64,
    nonce: &[u8; 16],
) -> Option<Vec<u8>> {
    if cid_number.is_empty() || cid_number.len() > CLEARING_DECRYPT_CID_LEN {
        return None;
    }
    let mut payload = Vec::with_capacity(CLEARING_DECRYPT_PAYLOAD_LEN);
    payload.extend_from_slice(&binary_domain_prefix(OP_SIGN_CLEARING_DECRYPT));
    payload.extend_from_slice(cid_number);
    payload.resize(BINARY_PREFIX_LEN + CLEARING_DECRYPT_CID_LEN, 0);
    payload.extend_from_slice(signer_public_key);
    payload.extend_from_slice(&timestamp.to_le_bytes());
    payload.extend_from_slice(nonce);
    Some(payload)
}

/// 现行哈希域标签及其金标范围。 / Active hash tags covered by golden vectors.
pub const SIGN_OP_TAGS: [u8; 17] = [
    OP_SIGN_CITIZEN_IDENTITY,
    OP_SIGN_CID_REBIND,
    OP_SIGN_CID_OCCUPY,
    OP_SIGN_INST,
    OP_SIGN_DEREGISTER,
    OP_SIGN_L3_PAY,
    OP_SIGN_OFFCHAIN_BATCH,
    OP_SIGN_L2_ACK,
    OP_SIGN_MLS_DEVICE_BIND,
    OP_SIGN_SQUARE_ACTION,
    OP_SIGN_GRANDPA_KEY_CHANGE,
    OP_SIGN_CID_REGISTRAR_REBIND,
    OP_SIGN_ONCHINA_CONFIRM,
    OP_SIGN_SWITCH_DEFAULT_ACCOUNT,
    OP_SIGN_WALLET_MODE,
    OP_SIGN_PUBLISH,
    OP_SIGN_CITIZENPAY_PAYOUT,
];

/// 依次哈希 GMB、标签和 SCALE 载荷。 / Hash GMB, the tag, and SCALE payload in order.
#[cfg(feature = "signing")]
pub fn signing_message(op_tag: u8, scale_payload: &[u8]) -> [u8; 32] {
    let mut data = Vec::with_capacity(GMB.len() + 1 + scale_payload.len());
    data.extend_from_slice(GMB);
    data.push(op_tag);
    data.extend_from_slice(scale_payload);
    blake2_256(&data)
}

#[cfg(feature = "registry")]
pub use deploy::{
    decode_node_deploy_intent, encode_node_deploy_intent, node_deploy_signing_preimage,
    NodeDeployIntent, NodeDeployKind, NODE_DEPLOY_SIGNING_DOMAIN,
};

#[cfg(feature = "registry")]
mod deploy {
    use std::net::IpAddr;

    use crate::qr::CodecError;

    /// 节点部署使用独立的链下签名域。 / Node deployment uses a separate off-chain domain.
    pub const NODE_DEPLOY_SIGNING_DOMAIN: &[u8] = b"GMB\0TATA_NODE_DEPLOY_V1\0";
    const NODE_DEPLOY_PRODUCT: &[u8] = b"citizenchain";

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum NodeDeployKind {
        Authority,
        Stake,
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct NodeDeployIntent {
        pub kind: NodeDeployKind,
        pub node_id: String,
        pub server_ip: String,
        pub platform: String,
        pub version: String,
        pub artifact_sha256: [u8; 32],
        pub task_id: String,
        pub expires_at: u64,
        pub nonce: [u8; 32],
    }

    fn node_deploy_error() -> CodecError {
        CodecError::Schema("节点部署批准载荷无效".to_string())
    }

    fn node_deploy_text(value: &str, limit: usize, first_alnum: bool) -> Result<(), CodecError> {
        let bytes = value.as_bytes();
        if bytes.is_empty()
            || bytes.len() > limit
            || (first_alnum && !bytes[0].is_ascii_alphanumeric())
            || !bytes
                .iter()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
        {
            return Err(node_deploy_error());
        }
        Ok(())
    }

    fn push_node_deploy_text(out: &mut Vec<u8>, value: &str, limit: usize) -> Result<(), CodecError> {
        node_deploy_text(value, limit, true)?;
        out.push(u8::try_from(value.len()).map_err(|_| node_deploy_error())?);
        out.extend_from_slice(value.as_bytes());
        Ok(())
    }

    /// 按固定版本编码部署身份、目标、产物和挑战。 / Encode deployment identity, target, artifact, and challenge in the fixed format.
    pub fn encode_node_deploy_intent(intent: &NodeDeployIntent) -> Result<Vec<u8>, CodecError> {
        node_deploy_text(&intent.node_id, 64, true)?;
        node_deploy_text(&intent.platform, 32, true)?;
        if intent.version.is_empty()
            || intent.version.len() > 255
            || intent.version.chars().any(char::is_control)
        {
            return Err(node_deploy_error());
        }
        let ip: IpAddr = intent.server_ip.parse().map_err(|_| node_deploy_error())?;
        if ip.to_string() != intent.server_ip
            || intent.task_id.len() != 9
            || intent.task_id.as_bytes()[0] == b'0'
            || !intent.task_id.bytes().all(|b| b.is_ascii_digit())
            || intent.expires_at == 0
            || intent.nonce.iter().all(|b| *b == 0)
        {
            return Err(node_deploy_error());
        }
        let mut out = Vec::with_capacity(256);
        out.push(2);
        out.extend_from_slice(NODE_DEPLOY_PRODUCT);
        out.push(match intent.kind {
            NodeDeployKind::Authority => 1,
            NodeDeployKind::Stake => 2,
        });
        push_node_deploy_text(&mut out, &intent.node_id, 64)?;
        out.push(u8::try_from(intent.server_ip.len()).map_err(|_| node_deploy_error())?);
        out.extend_from_slice(intent.server_ip.as_bytes());
        push_node_deploy_text(&mut out, &intent.platform, 32)?;
        out.push(u8::try_from(intent.version.len()).map_err(|_| node_deploy_error())?);
        out.extend_from_slice(intent.version.as_bytes());
        out.extend_from_slice(&intent.artifact_sha256);
        out.extend_from_slice(intent.task_id.as_bytes());
        out.extend_from_slice(&intent.expires_at.to_le_bytes());
        out.extend_from_slice(&intent.nonce);
        Ok(out)
    }

    fn take_node_deploy<'a>(
        bytes: &'a [u8],
        pos: &mut usize,
        len: usize,
    ) -> Result<&'a [u8], CodecError> {
        let end = pos.checked_add(len).ok_or_else(node_deploy_error)?;
        let part = bytes.get(*pos..end).ok_or_else(node_deploy_error)?;
        *pos = end;
        Ok(part)
    }

    fn read_node_deploy_text(
        bytes: &[u8],
        pos: &mut usize,
        limit: usize,
    ) -> Result<String, CodecError> {
        let len = usize::from(take_node_deploy(bytes, pos, 1)?[0]);
        if len == 0 || len > limit {
            return Err(node_deploy_error());
        }
        let text =
            std::str::from_utf8(take_node_deploy(bytes, pos, len)?).map_err(|_| node_deploy_error())?;
        Ok(text.to_string())
    }

    /// 拒绝尾随数据和非规范 IP。 / Reject trailing bytes and noncanonical IPs.
    pub fn decode_node_deploy_intent(bytes: &[u8]) -> Result<NodeDeployIntent, CodecError> {
        let mut pos = 0;
        if take_node_deploy(bytes, &mut pos, 1)? != [2]
            || take_node_deploy(bytes, &mut pos, NODE_DEPLOY_PRODUCT.len())? != NODE_DEPLOY_PRODUCT
        {
            return Err(node_deploy_error());
        }
        let kind = match take_node_deploy(bytes, &mut pos, 1)?[0] {
            1 => NodeDeployKind::Authority,
            2 => NodeDeployKind::Stake,
            _ => return Err(node_deploy_error()),
        };
        let node_id = read_node_deploy_text(bytes, &mut pos, 64)?;
        let server_ip = read_node_deploy_text(bytes, &mut pos, 45)?;
        let platform = read_node_deploy_text(bytes, &mut pos, 32)?;
        let version = read_node_deploy_text(bytes, &mut pos, 255)?;
        let artifact_sha256: [u8; 32] = take_node_deploy(bytes, &mut pos, 32)?
            .try_into()
            .map_err(|_| node_deploy_error())?;
        let task_id = std::str::from_utf8(take_node_deploy(bytes, &mut pos, 9)?)
            .map_err(|_| node_deploy_error())?
            .to_string();
        let expires_at = u64::from_le_bytes(
            take_node_deploy(bytes, &mut pos, 8)?
                .try_into()
                .map_err(|_| node_deploy_error())?,
        );
        let nonce: [u8; 32] = take_node_deploy(bytes, &mut pos, 32)?
            .try_into()
            .map_err(|_| node_deploy_error())?;
        if pos != bytes.len() {
            return Err(node_deploy_error());
        }
        let result = NodeDeployIntent {
            kind,
            node_id,
            server_ip,
            platform,
            version,
            artifact_sha256,
            task_id,
            expires_at,
            nonce,
        };
        if encode_node_deploy_intent(&result)? != bytes {
            return Err(node_deploy_error());
        }
        Ok(result)
    }

    pub fn node_deploy_signing_preimage(payload: &[u8]) -> Result<Vec<u8>, CodecError> {
        decode_node_deploy_intent(payload)?;
        let mut value = Vec::with_capacity(NODE_DEPLOY_SIGNING_DOMAIN.len() + payload.len());
        value.extend_from_slice(NODE_DEPLOY_SIGNING_DOMAIN);
        value.extend_from_slice(payload);
        Ok(value)
    }
}
