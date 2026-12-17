//! 复用 SDK 的 GRANDPA 验签和 trie 存储证明，跟踪每条链自己的权威集合。 / Reuse the GRANDPA signature verification and trie storage proof of the SDK to track each chain's own authoritative collection.
use alloc::vec::Vec;
use bp_header_chain::{
    justification::{
        verify_and_optimize_justification, GrandpaJustification, JustificationVerificationContext,
    },
    AuthoritySet,
};
use bp_runtime::StorageProofChecker;
use codec::{Decode, DecodeAll, DecodeWithMemTracking, Encode};
use frame_support::{pallet_prelude::ConstU32, BoundedVec};
use scale_info::TypeInfo;
use genesis::core_const::FinalityRule;
use sp_consensus_grandpa::ConsensusLog;
pub use sp_consensus_grandpa::GRANDPA_ENGINE_ID;
use sp_core::H256;
use sp_runtime::{
    generic::Header,
    traits::{BlakeTwo256, Header as HeaderT},
};

pub const MAX_PROOF_BYTES: u32 = 2_097_152;
pub const MAX_HEADERS: u32 = 1024;
pub const MAX_AUTHORITIES: u32 = 2048;
const MAX_PROOF_NODES: u32 = 16384;
const MAX_DECODE_MEMORY: usize = 16 * 1024 * 1024;

pub type ChainHeader = Header<u32, BlakeTwo256>;
pub type EncodedProof = BoundedVec<u8, ConstU32<MAX_PROOF_BYTES>>;
pub type Headers = BoundedVec<ChainHeader, ConstU32<MAX_HEADERS>>;
pub type Authorities =
    BoundedVec<(sp_consensus_grandpa::AuthorityId, u64), ConstU32<MAX_AUTHORITIES>>;

#[derive(Clone, Encode, Decode, DecodeWithMemTracking, PartialEq, Eq, Debug, TypeInfo)]
pub struct PendingChange {
    pub activate_at: u32,
    pub authorities: Authorities,
    pub rule: FinalityRule,
}

#[derive(Clone, Encode, Decode, DecodeWithMemTracking, PartialEq, Eq, Debug, TypeInfo)]
pub struct ClientState {
    pub header: ChainHeader,
    pub authorities: Authorities,
    pub set_id: u64,
    pub pending: Option<PendingChange>,
    pub rule: FinalityRule,
}

pub fn storage_key(pallet: &[u8], item: &[u8]) -> Vec<u8> {
    [
        sp_io::hashing::twox_128(pallet).as_slice(),
        sp_io::hashing::twox_128(item).as_slice(),
    ]
    .concat()
}

pub fn checker(
    root: H256,
    encoded: &EncodedProof,
) -> Result<StorageProofChecker<BlakeTwo256>, &'static str> {
    // 限制每个节点和节点数量；避免畸形 SCALE 长度触发无界分配。 / LIMIT EACH NODE AND THE NUMBER OF NODES; AVOID THE DEFORMED SCALE LENGTH TRIGGERING BOUNDLESS DISTRIBUTION.
    type Nodes = BoundedVec<BoundedVec<u8, ConstU32<MAX_PROOF_BYTES>>, ConstU32<MAX_PROOF_NODES>>;
    let nodes =
        Nodes::decode_all(&mut &encoded[..]).map_err(|_| "invalid storage proof encoding")?;
    StorageProofChecker::new(
        root,
        nodes.into_iter().map(|node| node.into_inner()).collect(),
    )
    .map_err(|_| "invalid storage proof")
}

pub fn bootstrap(header: ChainHeader, proof: &EncodedProof) -> Result<ClientState, &'static str> {
    if *header.number() != 0 || *header.parent_hash() != H256::zero() {
        return Err("expected genesis header");
    }
    let mut check = checker(*header.state_root(), proof)?;
    let mut authority_bytes = None;
    for name in [b"Grandpa".as_slice(), b"GrandpaFinality".as_slice()] {
        if let Ok(Some(value)) = check.read_value(&storage_key(name, b"Authorities")) {
            authority_bytes = Some(value);
            break;
        }
    }
    let authorities = Authorities::decode_all(
        &mut authority_bytes
            .as_deref()
            .ok_or("missing genesis authorities")?,
    )
    .map_err(|_| "invalid genesis authorities")?;
    validate_authorities(&authorities)?;
    Ok(ClientState {
        header,
        authorities,
        set_id: 0,
        pending: None,
        rule: FinalityRule::Standard,
    })
}

fn validate_authorities(authorities: &Authorities) -> Result<(), &'static str> {
    let unique: alloc::collections::BTreeSet<_> =
        authorities.iter().map(|(key, _)| key.encode()).collect();
    if authorities.is_empty()
        || unique.len() != authorities.len()
        || authorities.iter().any(|(_, weight)| *weight == 0)
    {
        return Err("invalid authority set");
    }
    Ok(())
}

/// 仅沿连续头部前进，换届块必须先由旧集合最终确认，再启用新集合。 / Only proceed along the continuous head, and the replacement block must be finally confirmed by the old set before the new set is enabled.
pub fn advance(
    client: &ClientState,
    headers: &Headers,
    encoded: &EncodedProof,
) -> Result<ClientState, &'static str> {
    let mut next = client.clone();
    for header in headers {
        if *header.number()
            != next
                .header
                .number()
                .checked_add(1)
                .ok_or("height overflow")?
            || *header.parent_hash() != next.header.hash()
        {
            return Err("non-contiguous headers");
        }
        if next
            .pending
            .as_ref()
            .is_some_and(|change| *header.number() > change.activate_at)
        {
            return Err("authority transition requires finality proof");
        }
        let announced = FinalityRule::announced(header.digest())?;
        let mut changes_rule = false;
        for log in header.digest().logs() {
            let Some((engine, value)) = log.as_consensus() else {
                continue;
            };
            if engine != GRANDPA_ENGINE_ID {
                continue;
            }
            match ConsensusLog::<u32>::decode_all(&mut &value[..])
                .map_err(|_| "invalid consensus log")?
            {
                ConsensusLog::ScheduledChange(change) => {
                    if next.pending.is_some() {
                        return Err("overlapping authority changes");
                    }
                    let authorities: Authorities = change
                        .next_authorities
                        .try_into()
                        .map_err(|_| "too many authorities")?;
                    validate_authorities(&authorities)?;
                    let rule = announced.unwrap_or(next.rule);
                    if announced.is_some() {
                        if !next.rule.successors(rule) || change.delay != 0 || authorities.len() != 44
                            || authorities.iter().any(|(_, weight)| *weight != 1)
                        {
                            return Err("invalid finality rule transition");
                        }
                        changes_rule = true;
                    }
                    next.pending = Some(PendingChange {
                        activate_at: header
                            .number()
                            .checked_add(change.delay)
                            .ok_or("height overflow")?,
                        authorities,
                        rule,
                    });
                }
                ConsensusLog::ForcedChange(_, _) => return Err("unsupported forced change"),
                _ => {}
            }
        }
        if announced.is_some() && !changes_rule { return Err("finality rule without authority transition"); }
        next.header = header.clone();
    }
    if headers.is_empty() {
        return Err("empty headers");
    }
    // SDK 解码的 proof 已被交易字节上限约束；使用 codec 的内存限制。 / The proof of SDK decoding has been constrained by the upper limit of the transaction byte; the memory limit of codec is used.
    use codec::DecodeWithMemLimit;
    let mut input = &encoded[..];
    let mut justification =
        GrandpaJustification::<ChainHeader>::decode_with_mem_limit(&mut input, MAX_DECODE_MEMORY)
            .map_err(|_| "invalid justification")?;
    if !input.is_empty() {
        return Err("trailing justification bytes");
    }
    let authorities = if next.rule == FinalityRule::Single {
        let [signed] = justification.commit.precommits.as_slice() else { return Err("expected one precommit"); };
        if next.authorities.len() != 44
            || !next.authorities.iter().any(|(key, _)| key == &signed.id)
            || signed.precommit.target_hash != next.header.hash()
            || signed.precommit.target_number != *next.header.number()
            || !justification.votes_ancestries.is_empty()
        {
            return Err("invalid single-authority finality proof");
        }
        alloc::vec![(signed.id.clone(), 1)]
    } else {
        next.authorities.to_vec()
    };
    let context = JustificationVerificationContext::try_from(AuthoritySet::new(
        authorities,
        next.set_id,
    ))
    .map_err(|_| "invalid authority set")?;
    verify_and_optimize_justification(
        (next.header.hash(), *next.header.number()),
        &context,
        &mut justification,
    )
    .map_err(|_| "invalid finality proof")?;
    if next
        .pending
        .as_ref()
        .is_some_and(|change| *next.header.number() == change.activate_at)
    {
        let change = next.pending.take().ok_or("missing transition")?;
        next.authorities = change.authorities;
        next.rule = change.rule;
        next.set_id = next.set_id.checked_add(1).ok_or("set id overflow")?;
    }
    Ok(next)
}

/// 仅基准和隔离验收使用的SDK证明资料。 / Only the SDK certification materials used for benchmarking and quarantine acceptance.
#[cfg(feature = "test-helpers")]
#[path = "../tests/proof_data.rs"]
pub mod data;
