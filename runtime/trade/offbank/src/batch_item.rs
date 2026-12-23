//! 账户确认与清算批次的唯一 SCALE 签名结构。
use super::*;

/// 19:7 联署原文绑定出资钱包和执行时 nonce，登记交易不能更换付款人。
pub fn registration_payload(
    genesis: impl Encode,
    offbank: &[u8],
    role: &[u8],
    who: &AccountId32,
    peer: &[u8],
    domain: &[u8],
    port: u16,
    amount: u128,
    expected: [u8; 32],
    expires_at: u64,
    nonce: impl Encode,
) -> sp_std::vec::Vec<u8> {
    (
        genesis,
        [19u8, 7],
        offbank,
        role,
        who,
        peer,
        domain,
        port,
        amount,
        expected,
        expires_at,
        nonce,
    )
        .encode()
}

/// 注销绑定当前登记、节点、实际清算账户和唯一收款主账户。
pub fn exit_payload(
    genesis: impl Encode,
    offbank: &[u8],
    role: &[u8],
    who: &AccountId32,
    node: &OffbankNodeInfo<AccountId32, impl Encode>,
    registration_id: [u8; 32],
    reserve: &AccountId32,
    main: &AccountId32,
    amount: u128,
    expected: [u8; 32],
    expires_at: u64,
    nonce: impl Encode,
) -> Vec<u8> {
    (
        genesis,
        [19u8, 9],
        offbank,
        role,
        who,
        &node.peer_id,
        &node.rpc_domain,
        node.rpc_port,
        registration_id,
        reserve,
        main,
        amount,
        expected,
        expires_at,
        nonce,
    )
        .encode()
}

pub fn approval_message(
    payload: &[u8],
    signer: &crate::ConfigurationSigner,
) -> sp_std::vec::Vec<u8> {
    let mut bytes = payload.to_vec();
    signer.encode_to(&mut bytes);
    bytes
}

pub fn management_digest(message: &[u8]) -> [u8; 32] {
    // 创世哈希后的两个固定字节为模块号与调用号，由 Runtime 构造。
    let domain: &[u8] = if message.get(32..34) == Some(&[19, 9]) {
        b"offbank/exit/v1"
    } else {
        b"offbank/register/v1"
    };
    sp_io::hashing::blake2_256(&[domain, message].concat())
}

#[derive(
    Encode,
    Decode,
    DecodeWithMemTracking,
    Clone,
    Debug,
    Default,
    PartialEq,
    Eq,
    TypeInfo,
    MaxEncodedLen,
)]
pub struct Account {
    pub deposit_id: u64,
    pub withdraw_id: u64,
}

#[derive(
    Encode, Decode, DecodeWithMemTracking, Clone, Debug, PartialEq, Eq, TypeInfo, MaxEncodedLen,
)]
pub struct Approval<Block> {
    pub deposit_id: u64,
    pub withdraw_id: u64,
    pub max_fee: u128,
    pub expires_at: Block,
    pub actor_role_code: ActorRoleCode,
    pub signer: AccountId32,
    pub signature: OperatorProof,
}

#[derive(
    Encode,
    Decode,
    DecodeWithMemTracking,
    Clone,
    Debug,
    PartialEq,
    Eq,
    TypeInfo,
    MaxEncodedLen,
    Ord,
    PartialOrd,
)]
pub enum Recipient {
    Institution(InstitutionCidNumber),
    Person(InstitutionCidNumber),
    Offbank(InstitutionCidNumber),
}

#[derive(
    Encode, Decode, DecodeWithMemTracking, Clone, Debug, PartialEq, Eq, TypeInfo, MaxEncodedLen,
)]
pub struct Item {
    pub recipient_subject: Recipient,
    /// 正本金指向商户固定账户或对方清算账户。零本金只标记本行清算收入。
    pub recipient_account_id: AccountId32,
    pub amount: u128,
    pub fee: u128,
}

/// nonce 采用执行时系统账户值（外层交易已递增）。两种操作使用不同的调用编号。
pub fn approval_hash<T: Config>(
    genesis: T::Hash,
    nonce: T::Nonce,
    offbank: &InstitutionCidNumber,
    user: &AccountId32,
    amount: Option<u128>,
    a: &Approval<BlockNumberFor<T>>,
) -> [u8; 32] {
    sp_io::hashing::blake2_256(
        &(
            b"offbank/approval/v1",
            genesis,
            [19u8, if amount.is_some() { 2 } else { 3 }],
            offbank,
            user,
            nonce,
            amount,
            a.deposit_id,
            a.withdraw_id,
            a.max_fee,
            a.expires_at,
            &a.actor_role_code,
            &a.signer,
        )
            .encode(),
    )
}
pub fn batch_signing_hash<T: Config>(
    genesis: T::Hash,
    offbank: &InstitutionCidNumber,
    role: &ActorRoleCode,
    main: &AccountId32,
    seq: u64,
    hash: &T::Hash,
    items: &[Item],
) -> [u8; 32] {
    sp_io::hashing::blake2_256(
        &(
            b"offbank/settle/v1",
            genesis,
            offbank,
            role,
            main,
            seq,
            hash,
            items,
        )
            .encode(),
    )
}

/// 按钱包、请求号排序的单行分配清单。只在银行间传递，保持 19:4 编码不变。
pub type Allocation = ([u8; 32], AccountId32, u128);
pub type AllocationIndex = (InstitutionCidNumber, sp_core::H256);

pub fn allocation_hash(
    genesis: sp_core::H256,
    payer: &InstitutionCidNumber,
    seq: u64,
    recipient: &InstitutionCidNumber,
    rows: &[Allocation],
) -> sp_core::H256 {
    sp_io::hashing::blake2_256(&(genesis, payer, seq, recipient, rows).encode()).into()
}

/// 没有跨行项的批次继续只对汇总项取摘要。
pub fn settlement_hash(items: &[Item], index: &[AllocationIndex]) -> sp_core::H256 {
    let bytes = if index.is_empty() {
        items.encode()
    } else {
        (items, index).encode()
    };
    sp_io::hashing::blake2_256(&bytes).into()
}
