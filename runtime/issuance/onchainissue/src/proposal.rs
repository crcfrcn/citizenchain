//! 定义代币业务及监管动作标识和投票提案载荷。 / Define the token business and regulatory action logo and voting proposal payload.

use crate::types::AssetClass;
use codec::{Decode, Encode};
use frame_support::pallet_prelude::*;
use scale_info::TypeInfo;
use sp_runtime::Debug;
use sp_std::vec::Vec;
// 业务 ACTION(走 InternalVote，机构岗位或个人多签主体内部执行) / Business ACTION (Go InternalVote, Internal Execution Of Institutional Positions Or Individual Multi-Signing Subjects)
pub const ACTION_ONCHAIN_ASSET_ISSUE: [u8; 4] = *b"OAIS";
pub const ACTION_ONCHAIN_ASSET_MINT: [u8; 4] = *b"OAMT";
pub const ACTION_ONCHAIN_ASSET_BURN: [u8; 4] = *b"OABN";
pub const ACTION_ONCHAIN_ASSET_CLOSE: [u8; 4] = *b"OACL";
pub const ACTION_ONCHAIN_ASSET_TRANSFER: [u8; 4] = *b"OATR";
// 监管 ACTION(走 JointVote,NRC 治理账户 + 全民兜底) / Regulatory actions use JointVote: the NRC governance account with a citizen-wide voting fallback.
pub const ACTION_ONCHAIN_ASSET_MONITOR_FREEZE: [u8; 4] = *b"OMFZ";
pub const ACTION_ONCHAIN_ASSET_MONITOR_UNFREEZE: [u8; 4] = *b"OMUF";
pub const ACTION_ONCHAIN_ASSET_MONITOR_CONFISCATE: [u8; 4] = *b"OMCF";
pub const ACTION_ONCHAIN_ASSET_MONITOR_FORCE_TRANSFER: [u8; 4] = *b"OMFT";
pub const ACTION_ONCHAIN_ASSET_MONITOR_FORCE_CLOSE: [u8; 4] = *b"OMFC";
// 提案体(SCALE 编解码,VotingEngine 透明承载) / Proposal body (SCALE coding and decoding, VotingEngine transparent support)
/// 创建资产提案体。 / Create an asset proposal body.
///
#[derive(Encode, Decode, DecodeWithMemTracking, Clone, Debug, TypeInfo)]
pub struct IssueProposal<AccountId, Balance> {
    /// 发行机构唯一身份。 / The unique identity of the issuing agency.
    pub actor_cid_number: Vec<u8>,
    /// 资产执行账户；只承载资产，不作为机构身份或管理员根。 / Asset execution account; only carries assets, not as an institutional identity or administrator root.
    pub execution_account_id: AccountId,
    /// 资产种类(第一期 Plain only)。 / Asset type (Plain only in the first phase).
    pub class: AssetClass,
    /// 名称(过黑名单)。bound 由 runtime 配置 MaxAssetNameLen。 / Name (blacklisted). Bound is configured by runtime MaxAssetNameLen.
    pub name: Vec<u8>,
    /// 符号(过黑名单)。bound 由 runtime 配置 MaxAssetSymbolLen。 / Symbol (blacklisted). Bound Configure MaxAssetSymbolLen by runtime.
    pub symbol: Vec<u8>,
    /// 描述(过黑名单)。bound 由 runtime 配置 MaxAssetDescriptionLen。 / Description (blacklisted). Bound is configured by runtime MaxAssetDescriptionLen.
    pub description: Vec<u8>,
    /// 小数位(0..=18)。 / The decimal place (0.. =18).
    pub decimals: u8,
    /// 初始发行量(链上记账整数,即 raw amount 含 decimals)。 / Initial circulation (on-chain bookkeeping integer, that is, raw amount containing decimals).
    pub initial_supply: Balance,
}

/// 增发提案体。 / Add proposals.
#[derive(Encode, Decode, DecodeWithMemTracking, Clone, Debug, TypeInfo)]
pub struct MintProposal<AccountId, Balance> {
    pub actor_cid_number: Vec<u8>,
    pub asset_id: u32,
    pub to_account_id: AccountId,
    pub amount: Balance,
}

/// 销毁提案体。 / Destroy the proposal body.
#[derive(Encode, Decode, DecodeWithMemTracking, Clone, Debug, TypeInfo)]
pub struct BurnProposal<AccountId, Balance> {
    pub actor_cid_number: Vec<u8>,
    pub asset_id: u32,
    pub from_account_id: AccountId,
    pub amount: Balance,
}

/// 关闭资产提案体(发行方主动)。 / Shut down the asset proposal (the issuer takes the initiative).
#[derive(Encode, Decode, DecodeWithMemTracking, Clone, Debug, TypeInfo)]
pub struct CloseProposal {
    pub actor_cid_number: Vec<u8>,
    pub asset_id: u32,
}

/// 转账提案体。 / Transfer proposal body.
#[derive(Encode, Decode, DecodeWithMemTracking, Clone, Debug, TypeInfo)]
pub struct TransferProposal<AccountId, Balance> {
    pub actor_cid_number: Vec<u8>,
    pub asset_id: u32,
    pub from_account_id: AccountId,
    pub to_account_id: AccountId,
    pub amount: Balance,
}
// 监管提案体(NRC 调用,JointVote) / Regulatory proposal body (NRC call, JointVote)
/// 监管:冻结 / 解冻持仓。 / Supervision: Freeze / Unfreeze Positions.
#[derive(Encode, Decode, DecodeWithMemTracking, Clone, Debug, TypeInfo)]
pub struct MonitorFreezeProposal<AccountId> {
    pub actor_cid_number: Vec<u8>,
    pub asset_id: u32,
    pub account_id: AccountId,
    pub reason_hash: [u8; 32],
}

/// 监管:强制 burn(扣押)。 / Supervision: compulsory burn (seal).
#[derive(Encode, Decode, DecodeWithMemTracking, Clone, Debug, TypeInfo)]
pub struct MonitorConfiscateProposal<AccountId, Balance> {
    pub actor_cid_number: Vec<u8>,
    pub asset_id: u32,
    pub account_id: AccountId,
    pub amount: Balance,
    pub reason_hash: [u8; 32],
}

/// 监管:强制划转。 / Supervision: compulsory transfer.
#[derive(Encode, Decode, DecodeWithMemTracking, Clone, Debug, TypeInfo)]
pub struct MonitorForceTransferProposal<AccountId, Balance> {
    pub actor_cid_number: Vec<u8>,
    pub asset_id: u32,
    pub from_account_id: AccountId,
    pub to_account_id: AccountId,
    pub amount: Balance,
    pub reason_hash: [u8; 32],
}

/// 监管:整币封禁(30 天后销毁)。 / Supervision: The whole currency is banned (destroyed after 30 days).
#[derive(Encode, Decode, DecodeWithMemTracking, Clone, Debug, TypeInfo)]
pub struct MonitorForceCloseProposal {
    pub actor_cid_number: Vec<u8>,
    pub asset_id: u32,
    pub reason_hash: [u8; 32],
}
