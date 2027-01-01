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
/// 链上中国操作确认。 / OnState operation confirmation.
pub const QR_ACTION_ONSTATE_CONFIRM: u16 = 3;
/// 本机岗位授权。 / Local role authorization.
pub const QR_ACTION_ROLE_ACCESS: u16 = 5;
/// Runtime 升级哈希直签。 / Direct Runtime upgrade hash signing.
pub const QR_ACTION_RUNTIME_UPGRADE_HASH: u16 = 7;
/// 广场账户动作使用 0x1D 域。 / Square account actions use domain 0x1D.
pub const QR_ACTION_SQUARE_ACCOUNT: u16 = 9;
/// 公民付资金批准签署完整出款载荷。 / Citizen Pay approval signs the complete payout.
pub const QR_ACTION_CITIZENPAY_PAYOUT_APPROVAL: u16 = 22;
pub const QR_ACTION_CITIZENPAY_AUTHORIZE: u16 = 33;
pub const QR_ACTION_OFFBANK_PAY: u16 = 35;
/// 机构联署清算行注册，发起钱包另签 19:7 交易。
pub const QR_ACTION_OFFBANK_APPROVAL: u16 = 36;
/// 清算行注销及全额归还所属机构主账户。
pub const QR_ACTION_OFFBANK_EXIT: u16 = 37;
/// 仅批准本节点单一签名钱包的更换。
pub const QR_ACTION_OFFBANK_KEY_CHANGE: u16 = 38;
/// 机构联署修改本行端点，发起钱包另签 19:8 交易。
pub const QR_ACTION_OFFBANK_ENDPOINT: u16 = 39;
pub const OFFBANK_KEY_CHANGE_DOMAIN: &[u8] = b"offbank/node-key-change/v2";

/// 机构配置逐岗审批，签署完整的 SCALE 配置请求。 / Approve an institution configuration in a specific role.
pub const QR_ACTION_INSTITUTION_CONFIGURATION_APPROVAL: u16 = 23;
pub const QR_ACTION_INSTITUTION_APPOINTMENT_APPROVAL: u16 = 24;
pub const QR_ACTION_LOCAL_ROLE_APPROVAL: u16 = 25;
pub const QR_ACTION_PRESIDENTIAL_CONFIGURATION_APPROVAL: u16 = 26;
pub const QR_ACTION_FEDERAL_REGISTRY_APPROVAL: u16 = 27;
pub const QR_ACTION_CITY_REGISTRY_APPROVAL: u16 = 28;
pub const QR_ACTION_SYSTEM_APPOINTMENT_APPROVAL: u16 = 29;
pub const QR_ACTION_GRANDPA_KEY_APPROVAL: u16 = 30;
/// 自主注册的系统管理员确认。 / Private institution self-registration approval.
pub const QR_ACTION_SELF_REGISTRATION_APPROVAL: u16 = 32;
/// 本机构联署及自主登记共用的最低有效系统管理员人数。 / Minimum number of eligible system administrators for institution approvals and self-registration.
pub const MIN_INSTITUTION_ADMINISTRATORS: usize = 2;
pub const SELF_REGISTRATION_APPROVAL_DOMAIN: &[u8] = b"private-registration-approval-v1";
pub const SYSTEM_APPOINTMENT_DOMAIN: &[u8; 18] = b"manage-appointment";
pub const GRANDPA_KEY_APPROVAL_DOMAIN: &[u8; 27] = b"manage-grandpa-key-approval";
pub const CITY_REGISTRY_APPOINTMENT_DOMAIN: &[u8; 25] = b"city-registry-appointment";
pub const FEDERAL_REGISTRY_APPOINTMENT_DOMAIN: &[u8; 28] = b"federal-registry-appointment";
pub const PRESIDENTIAL_CONFIGURATION_DOMAIN: &[u8; 26] = b"presidential-configuration";
pub const INSTITUTION_APPOINTMENT_DOMAIN: &[u8; 23] = b"institution-appointment";
/// 已由机构 Runtime 配置签名合同固定的原文前缀。 / Preimage prefix fixed by the institution Runtime.
pub const INSTITUTION_CONFIGURATION_DOMAIN: &[u8; 25] = b"institution-configuration";

/// 动作码高字节是 pallet，低字节是 call。 / The high byte is the pallet index and the low byte is the call index.
pub const fn qr_chain_action(pallet_index: u8, call_index: u8) -> u16 {
    ((pallet_index as u16) << 8) | call_index as u16
}

// 岗位授权直接签署原始载荷。其余现行哈希域见 SIGN_OP_TAGS。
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
pub const OP_SIGN_OFFBANK_BATCH: u8 = 0x16;
/// L2 确认。 / L2 acknowledgement.
pub const OP_SIGN_L2_ACK: u8 = 0x17;

/// 岗位授权签原始二进制载荷。 / Role authorization signs the raw binary payload.
pub const OP_SIGN_ROLE_ACCESS: u8 = 0x18;
/// 当前 CID 绑定账户授权 MLS 公钥登记。 / The CID-bound account authorizes MLS key registration.
pub const OP_SIGN_MLS_DEVICE_BIND: u8 = 0x1C;
/// 广场账户敏感操作的主钥授权。 / Primary-key authorization for sensitive Square actions.
pub const OP_SIGN_SQUARE_ACTION: u8 = 0x1D;
/// GRANDPA 换钥和恢复的持钥证明。 / Key possession proof for GRANDPA rotation and recovery.
pub const OP_SIGN_GRANDPA_KEY_CHANGE: u8 = 0x1E;
/// 注册局代换绑时由新账户签署版本化授权。 / The new account signs versioned authorization for registrar rebinding.
pub const OP_SIGN_CID_REGISTRAR_REBIND: u8 = 0x1F;
/// 链上中国操作确认签名域。 / OnState operation confirmation domain.
pub const OP_SIGN_ONSTATE_CONFIRM: u8 = 0x20;
/// 热钥用目标账户和挑战证明本机控制。 / The hot key proves local control of the target account using a challenge.
pub const OP_SIGN_WALLET_MODE: u8 = 0x23;
/// 本机发布授权须同时通过 Touch ID。 / Local release authorization also requires Touch ID.
pub const OP_SIGN_PUBLISH: u8 = 0x24;
/// 公民付余额出款授权。 / Citizen Pay balance payout authorization.
pub const OP_SIGN_CITIZENPAY_PAYOUT: u8 = 0x26;
/// 仅签原始 SCALE，动作编号不进入载荷。
pub const OP_SIGN_CITIZENPAY_AUTHORIZE: u8 = 0x27;
pub const OP_SIGN_OFFBANK_PAY: u8 = 0x29;

/// GMB 和操作标签合计四字节。 / GMB and the operation tag total four bytes.
pub const BINARY_PREFIX_LEN: usize = 4;
/// 岗位授权的固定 CID 槽长。 / Fixed CID slot for role authorization.
pub const ROLE_ACCESS_CID_LEN: usize = CID_NUMBER_MAX_BYTES as usize;
/// 岗位授权原文的总长度。 / Total length of the role signing preimage.
pub const ROLE_ACCESS_PAYLOAD_LEN: usize =
    BINARY_PREFIX_LEN + ROLE_ACCESS_CID_LEN + 4 + 1 + 32 + 8 + 16;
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

/// 现行哈希域标签及其金标范围。 / Active hash tags covered by golden vectors.
pub const SIGN_OP_TAGS: [u8; 18] = [
    OP_SIGN_CITIZEN_IDENTITY,
    OP_SIGN_CID_REBIND,
    OP_SIGN_CID_OCCUPY,
    OP_SIGN_INST,
    OP_SIGN_DEREGISTER,
    OP_SIGN_L3_PAY,
    OP_SIGN_OFFBANK_BATCH,
    OP_SIGN_L2_ACK,
    OP_SIGN_MLS_DEVICE_BIND,
    OP_SIGN_SQUARE_ACTION,
    OP_SIGN_GRANDPA_KEY_CHANGE,
    OP_SIGN_CID_REGISTRAR_REBIND,
    OP_SIGN_ONSTATE_CONFIRM,
    OP_SIGN_WALLET_MODE,
    OP_SIGN_PUBLISH,
    OP_SIGN_CITIZENPAY_PAYOUT,
    OP_SIGN_CITIZENPAY_AUTHORIZE,
    OP_SIGN_OFFBANK_PAY,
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

fn cid(bytes: &[u8]) -> bool {
    if !(26..=32).contains(&bytes.len())
        || bytes[5] != b'-'
        || bytes[11] != b'-'
        || bytes[21] != b'-'
    {
        return false;
    }
    let code = |b: &u8| b.is_ascii_uppercase() || b.is_ascii_digit();
    let year = &bytes[22..];
    bytes[..5].iter().all(code)
        && bytes[6..11].iter().all(code)
        && bytes[12..21].iter().all(u8::is_ascii_digit)
        && year.iter().all(u8::is_ascii_digit)
        && (year.len() == 4 || year[0] != b'0')
        && core::str::from_utf8(year)
            .ok()
            .and_then(|s| s.parse::<u32>().ok())
            .is_some()
}
fn offbank(bytes: &[u8]) -> bool {
    cid(bytes) && matches!(&bytes[6..10], b"SFGF" | b"UNIN")
}

pub fn valid_login_hex(value: &str) -> bool {
    value.len() == 64 && value.bytes().all(|c| c.is_ascii_digit() || matches!(c, b'a'..=b'f'))
}

/// 仅解析银行登录对象。开户、登记和端点由调用端按最终块核验。
pub fn offbank_login_parts(system: &str) -> Option<(&str, &str)> {
    let (genesis, institution) = system.strip_prefix("offbank/")?.split_once('/')?;
    (valid_login_hex(genesis.strip_prefix("0x")?) && offbank(institution.as_bytes()))
        .then_some((genesis, institution))
}

/// 动作 1 直接签 QR_V1 原文，调用端还须在消费时检查时钟与会话。
#[cfg(feature = "signing")]
pub fn offbank_login_message(id: &str, system: &str, expires_ms: u64, wallet: &str) -> Option<Vec<u8>> {
    offbank_login_parts(system)?;
    let account = wallet.strip_prefix("0x")?;
    if !valid_login_hex(id) || !valid_login_hex(account) || expires_ms % 1000 != 0
        || !(1000..=253_402_300_799_999).contains(&expires_ms) {
        return None;
    }
    Some(alloc::format!("QR_V1|2|{id}|{system}|{}|{account}", expires_ms / 1000).into_bytes())
}

/// 链下资金授权唯一编码。整数固定宽度小端，只有字符串和 CID 使用 Compact 字节长度。
#[cfg(feature = "mandate")]
pub mod mandate {
    use super::*;
    use alloc::vec::Vec;
    use parity_scale_codec::{Decode, DecodeAll, Encode, Error, Input, Output};

    pub const ORGANIZATION: u8 = 0;
    pub const PERSON: u8 = 1;
    pub const LAST_MS: u64 = 253_402_300_799_999;
    pub const SETTLEMENT_MS: u64 = 86_400_000;

    macro_rules! payload {
        ($name:ident,$tag:ident,$($field:ident:$ty:ty),+ $(,)?) => {
            #[derive(Clone,Debug,PartialEq,Eq)]
            pub struct $name {$(pub $field:$ty),+}
            impl Encode for $name {
                fn encode_to<W:Output+?Sized>(&self,out:&mut W){$(self.$field.encode_to(out);)+}
            }
            impl Decode for $name {
                fn decode<I:Input>(input:&mut I)->Result<Self,Error>{
                    Ok(Self{$($field:<$ty>::decode(input)?),+})
                }
            }
            impl $name {
                pub fn parse(bytes:&[u8])->Result<Self,Error>{
                    if bytes.len()>512{return Err("oversized authorization".into());}
                    let v=Self::decode_all(&mut &bytes[..])?;
                    if !v.valid() || v.encode()!=bytes{return Err("invalid authorization".into());}
                    Ok(v)
                }
                pub fn digest(&self)->[u8;32]{signing_message($tag,&self.encode())}
            }
        }
    }

    // subject 首字节 0 机构、1 个人，后跟标准 CID。
    payload!(Authorization,OP_SIGN_CITIZENPAY_AUTHORIZE,
        genesis_hash:[u8;32], offbank_cid:Vec<u8>, payer_cid:Vec<u8>, payer_account_id:[u8;32],
        recipient_subject:(u8,Vec<u8>), recipient_account_id:[u8;32],
        amount:u128, max_fee:u128, authorization_id:[u8;32], immediate:bool, valid_until_ms:u64,
        registration_id:[u8;32], recipient_offbank_cid:Vec<u8>, total_limit:u128, expires_at_ms:u64);

    // 单次付款绑定收款行和钱包，仅 request_id 用于本次挑战。
    payload!(OffbankPay,OP_SIGN_OFFBANK_PAY,
        genesis_hash:[u8;32], offbank_cid:Vec<u8>, payer_account_id:[u8;32],
        recipient_offbank_cid:Vec<u8>, recipient_account_id:[u8;32], amount:u128,
        max_fee:u128, request_id:[u8;32], valid_until_ms:u64, registration_id:[u8;32],
        expires_at_ms:u64);
    impl OffbankPay {
        pub fn valid(&self) -> bool {
            offbank(&self.offbank_cid) && offbank(&self.recipient_offbank_cid)
                && self.amount > 0 && self.amount.checked_add(self.max_fee).is_some()
                && self.request_id != [0; 32] && self.registration_id != [0;32]
                && (1..=LAST_MS).contains(&self.valid_until_ms)
                && (self.valid_until_ms..=LAST_MS).contains(&self.expires_at_ms)
                && self.expires_at_ms - self.valid_until_ms <= SETTLEMENT_MS
        }
    }
    fn person(bytes: &[u8]) -> bool {
        cid(bytes) && matches!(&bytes[6..10], b"CTZN" | b"NATP")
    }
    impl Authorization {
        pub fn valid(&self) -> bool {
            offbank(&self.offbank_cid)
                && person(&self.payer_cid)
                && cid(&self.recipient_subject.1)
                && (self.recipient_subject.0 == PERSON) == person(&self.recipient_subject.1)
                && matches!(self.recipient_subject.0, ORGANIZATION | PERSON)
                && self.payer_account_id != self.recipient_account_id
                && self.amount > 0
                && self.amount.checked_add(self.max_fee).is_some_and(|gross| gross <= self.total_limit)
                && (1..=LAST_MS).contains(&self.valid_until_ms)
                && (self.valid_until_ms..=LAST_MS).contains(&self.expires_at_ms)
                && self.authorization_id != [0; 32]
                && self.registration_id != [0;32]
                && (self.recipient_offbank_cid.is_empty() ||
                    (self.recipient_subject.0 == PERSON
                     && self.recipient_offbank_cid != self.offbank_cid
                     && offbank(&self.recipient_offbank_cid)))
        }
    }
}
