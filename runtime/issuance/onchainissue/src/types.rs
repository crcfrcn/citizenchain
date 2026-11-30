//! 定义代币类别、状态、元数据及监管原因等共用模型。 / Define common models such as token categories, status, metadata and regulatory reasons.

use codec::{Decode, Encode, MaxEncodedLen};
use frame_support::pallet_prelude::*;
use scale_info::TypeInfo;
use sp_runtime::Debug;

/// 资产种类:第一期只 Plain,Pegged 协议位预留。 / Asset type: Only Plain, Pegged agreement bit reserved in the first phase.
///
/// Pegged 路径当前在 `validation::ensure_class_supported` reject, / The Pegged path is currently in `validation::ensure_class_supported` reject,
/// 启用时改为接受 + 校验 PegDeclaration。 / When enabled, change to accept + check PegDeclaration.
#[derive(
    Encode,
    Decode,
    DecodeWithMemTracking,
    Clone,
    Copy,
    Debug,
    TypeInfo,
    MaxEncodedLen,
    PartialEq,
    Eq,
)]
pub enum AssetClass {
    /// 无锚定声明(第一期唯一允许值)。 / No anchoring declaration (the only allowed value of the first phase).
    Plain,
    /// 有锚定声明(法币 / 资产凭证),当前 reject。 / There is an anchor statement (fiat currency / asset certificate), currently reject.
    Pegged,
}

/// 资产生命周期状态。 / Asset lifecycle status.
///
/// Active 是默认态;Closed 由发行方 `propose_close` 终态化; / Active is the default state; Closed is finalized by the issuer `propose_close`;
/// ForceClosed 由 NRC 监管 `monitor_force_close` 进入,30 天后自动销毁余额。 / ForceClosed is entered by NRC supervision `monitor_force_close`, and the balance will be automatically destroyed after 30 days.
#[derive(
    Encode,
    Decode,
    DecodeWithMemTracking,
    Clone,
    Copy,
    Debug,
    TypeInfo,
    MaxEncodedLen,
    PartialEq,
    Eq,
)]
pub enum AssetState {
    Active,
    Closed,
    ForceClosed { close_block: u32 },
}

/// 用户代币元数据(链端权威 storage)。 / User token metadata (chain-end authoritative storage).
///
/// storage key 是 `asset_id`；发行机构身份只使用 CID，资产账户只承担执行。 / The storage key is `asset_id`; the identity of the issuing institution only uses CID, and the asset account only undertakes the execution.
#[derive(
    Encode, Decode, DecodeWithMemTracking, Clone, Debug, TypeInfo, MaxEncodedLen, PartialEq, Eq,
)]
#[scale_info(skip_type_params(MaxName, MaxSymbol, MaxDescription))]
pub struct OnchainAssetMeta<AccountId> {
    /// 发行机构唯一 CID。 / The only CID of the issuing agency.
    pub actor_cid_number: engingcore::types::CidNumber,
    /// 资产执行账户；不得作为机构身份或管理员寻址 key。 / Asset execution account; shall not be used as an institutional identity or administrator address key.
    pub execution_account_id: AccountId,
    /// 资产种类(第一期只 Plain)。 / Asset type (only Plain in the first phase).
    pub class: AssetClass,
    /// 小数位(0..=18,链端校验)。 / The decimal place (0.. =18, chain verification).
    pub decimals: u8,
    /// 资产生命周期状态。 / Asset lifecycle status.
    pub state: AssetState,
}

/// NRC 监管动作的 reason hash(链下文书 sha256)。 / The reason hash (underchain document sha256) of NRC supervision action.
///
/// 链端只存 hash 不存文书原文,文书原文走链下司法/听证流程。 / Only hash is stored at the chain end, not the original text of the document, and the original text of the document goes through the judicial/hearing process under the chain.
pub type MonitorReasonHash = [u8; 32];
