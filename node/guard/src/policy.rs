//! 依据实际事件和metadata核对受保护账户及固定费用政策。 / Check the protected account and fixed fee policy according to actual events and metadata.

use crate::guard::decode_exact;
#[cfg(test)]
use codec::Decode;
use codec::Encode;
use frame_metadata::RuntimeMetadata;
#[cfg(test)]
use frame_metadata::RuntimeMetadataPrefixed;
#[cfg(test)]
use frame_system::Phase;
#[cfg(test)]
use runtime::{RuntimeCall, UncheckedExtrinsic};
use scale_value::Composite;
use scale_value::Value;
use scale_value::ValueDef;

use sp_runtime::traits::{BlakeTwo256, Hash as _};
#[cfg(test)]
use sp_runtime::traits::LazyExtrinsic;
use sp_state_machine::Backend;
use sp_state_machine::OverlayedChanges;
use sp_state_machine::Ext;
use crate::guard::GuardFailure;
use std::collections::BTreeMap;

// 最终块 1704 是姓、名免填规则启用前的公民链检查点。
pub(super) fn enforce_anonymous_name_policy(
    genesis: sp_core::H256,
    height: u32,
    imported_code: Option<&[u8]>,
) -> bool {
    const CITIZENCHAIN: &str = "18847a5dfd263272f2e7727836fe6582f8c4463ff48609df7b96d5e4d9dd24dd";
    const FINALIZED_V17_CODE: &str =
        "ffc8a9331953f6f7df684d6be88f56b11e15c078b0e67f3b268f141f3bc31f32";
    height > 1704
        && hex::encode(genesis) == CITIZENCHAIN
        // V17 已在链上执行过，此例外只用于导入其完整状态，不能作为随后升级的候选代码。
        && !imported_code.is_some_and(|code| hex::encode(sp_crypto_hashing::blake2_256(code)) == FINALIZED_V17_CODE)
}

const OFFBANK_PALLET: &[u8] = b"Offbank";

const OFFBANK_RATE: &[u8] = b"L2FeeRateBp";

const OFFBANK_RATE_PROPOSED: &[u8] = b"L2FeeRateProposed";

const OFFBANK_MAX_RATE: &[u8] = b"MaxL2FeeRateBp";

const SYSTEM_EVENTS: &[u8] = b"Events";

/// 链下费率字段内部仍按百分之一百分点计数；10 对应制度上限 0.1%。 / The off-chain rate field is still counted as a percentage point; 10 corresponds to the upper limit of the system of 0.1%.
const OFFBANK_MAX_RATE_UNITS: u32 = 10;

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum ProtectedFee {
    Exchange,
    Protocol,
    CrossChain { payer:[u8;32], issuer:[u8;32], amount:u128 },
    Transfers { payer: [u8; 32], mode: String, items: Vec<TransferSpec> },
    Onchain {
        payer_account_id: [u8; 32],
        amount: u128,
        has_remark: bool,
    },
    Personal {
        payer_account_id: [u8; 32],
        settles_transfer: bool,
    },
    Vote {
        payer_account_id: [u8; 32],
    },
}

fn protected_fee(
    call: &Value<()>,
    payer: Option<[u8; 32]>,
    remark_fee_enabled: bool,
    execution_fee: bool,
) -> Result<Option<ProtectedFee>, String> {
    if execution_fee {
        if let Some(rule) = transfer_rule(call, payer)? { return Ok(Some(rule)); }
    }
    let (pallet, fields) = variant(call).ok_or("交易缺少 RuntimeCall 类型")?;
    let call = only_field(fields).ok_or("交易 pallet 调用结构非法")?;
    let (name, fields) = variant(call).ok_or("交易缺少 pallet Call 类型")?;
    if pallet == "CrossChain" {
        return match name {
            "send" | "transfer_foreign" => {
                let payer=payer.ok_or("跨链转账缺少已验证签名账户")?;
                let issuer:[u8;32]=composite_field(fields,"asset_origin").and_then(bytes).ok_or("缺少发行链身份")?.try_into().map_err(|_|"发行链身份长度无效")?;
                let amount=composite_field(fields,"amount").and_then(integer).ok_or("跨链金额无效")?;
                Ok(Some(ProtectedFee::CrossChain{payer,issuer,amount}))
            }
            "register_chain"|"submit_headers"|"receive"|"acknowledge"|"refund" => Ok(Some(ProtectedFee::Protocol)),
            _ => Err("未知跨链调用".into()),
        };
    }
    if pallet == "AssetConversion" {
        let payer = payer.ok_or("兑换缺少已验证的签名账户")?;
        let receiver = match name {
            "swap_exact_tokens_for_tokens" | "swap_tokens_for_exact_tokens" => Some("send_to"),
            "add_liquidity" => Some("mint_to"),
            "remove_liquidity" => Some("withdraw_to"),
            "create_pool" | "touch" => None,
            _ => return Err("未知兑换调用".into()),
        };
        if let Some(field) = receiver {
            if composite_field(fields, field).and_then(bytes).as_deref() != Some(payer.as_slice()) {
                return Err("兑换所得必须回到同一签名账户".into());
            }
        }
        return Ok(Some(ProtectedFee::Exchange));
    }
    if pallet == "Personal" {
        match name {
            "create" | "change_members" | "transfer" | "close" | "confirm"
            | "finalize_expired" | "retry_execution" | "cancel_execution" => {
                return Ok(Some(ProtectedFee::Personal {
                    payer_account_id: payer.ok_or("个人多签缺少可验证的签名钱包")?,
                    settles_transfer: name == "retry_execution",
                }));
            }
            // 历史调用名称从旧区块元数据读取。 / Old block metadata identifies historical calls.
            _ => return Ok(None),
        }
    }
    if pallet == "Utility" {return Err("Utility缺少执行期收费规则".into());}
    let transfer =
        matches!(pallet, "Onchain" | "OnchainTransaction") && name == "transfer_with_remark";
    let vote = matches!(
        (pallet, name),
        ("InternalVote", "cast")
            | ("JointVote", "cast_role_vote" | "cast_admin")
            // 旧名称仅用于按历史区块的元数据验证收费。 / Legacy names verify fees against historical block metadata.
            | ("JointVote", "cast_referendum")
            | ("ElectionVote", "cast_popular_vote" | "cast_mutual_vote")
            | (
                "LegislateVote" | "LegislationVote",
                "cast_representative_vote"
                    | "cast_referendum_vote"
                    | "executive_sign"
                    | "override_sign"
                    | "guard_vote"
            )
            | ("CitizenVote", "cast_referendum" | "cast_popular_vote" | "cast_mutual_vote")
    );
    if !transfer && !vote {
        return Ok(None);
    }
    let payer_account_id = payer.ok_or("受保护收费调用缺少可验证的付款账户")?;
    Ok(Some(if transfer {
        ProtectedFee::Onchain {
            payer_account_id,
            amount: composite_field(fields, "amount")
                .and_then(integer)
                .ok_or("链上转账 amount 类型非法")?,
            has_remark: {
                let mut remark = composite_field(fields, "remark").ok_or("链上转账缺少 remark")?;
                // BoundedVec 的类型包装也会解成 Composite；借用解包，避免把空备注误判为非空。 / The type packaging of BoundedVec will also be decomprehed into Composite; borrow the unpacking to avoid misjudgement of empty notes as non-empty.
                loop {
                    match &remark.value {
                        ValueDef::Composite(Composite::Named(values)) if values.len() == 1 => {
                            remark = &values[0].1
                        }
                        ValueDef::Composite(Composite::Unnamed(values)) => {
                            if values.len() == 1
                                && matches!(&values[0].value, ValueDef::Composite(_))
                            {
                                remark = &values[0];
                            } else {
                                break remark_fee_enabled && !values.is_empty();
                            }
                        }
                        _ => return Err("链上转账 remark 类型非法".into()),
                    }
                }
            },
        }
    } else {
        ProtectedFee::Vote { payer_account_id }
    }))
}

fn expected_fee(rule: ProtectedFee) -> ([u8; 32], u128) {
    match rule {
        ProtectedFee::CrossChain{..}|ProtectedFee::Protocol => unreachable!("跨链按执行结果及发起链精度校验"),
        ProtectedFee::Exchange => unreachable!("兑换只核对无额外转账费"),
        ProtectedFee::Transfers { .. } => unreachable!("执行期转账由逐项事务结果核对"),
        crate::guard::runtime_policy::ProtectedFee::Onchain {
            payer_account_id,
            amount,
            has_remark,
        } => (
            payer_account_id,
            genesis::core_const::calculate_onchain_fee(amount).saturating_add(if has_remark {
                genesis::core_const::FLAT_FEE
            } else {
                0
            }),
        ),
        ProtectedFee::Personal { payer_account_id, .. } => {
            (payer_account_id, genesis::core_const::ONCHAIN_MIN_FEE)
        }
        crate::guard::runtime_policy::ProtectedFee::Vote { payer_account_id } => {
            (payer_account_id, genesis::core_const::FLAT_FEE)
        }
    }
}

/// System::Events 由执行本块的父块 Runtime 编码；不能用节点内置的 RuntimeEvent 解码。 / System::Events is encoded by Runtime, the parent block that executes this block; it cannot be decoded by the built-in RuntimeEvent of the node.
/// Runtime 升级块尤其会包含旧版无字段的 System::CodeUpdated，而新版定义附带 hash。 / In particular, the Runtime upgrade block will contain the old version of System::CodeUpdated without fields, while the new version of the definition comes with hash.
#[derive(Debug)]
pub(crate) enum FeeEvent {
    Paid {
        extrinsic: Option<u32>,
        account_id: [u8; 32],
        fee: u128,
    },
    PersonalTransfer {
        extrinsic: Option<u32>,
        funding_account: [u8; 32],
        fee: u128,
    },
    Settled {
        recipient_offbank_cid: Vec<u8>,
        transfer_amount: u128,
        fee_amount: u128,
    },
}

fn event_storage_type(metadata_raw: &[u8]) -> Result<(scale_info::PortableRegistry, u32), String> {
    let (types, event_type) = match nodeclient::codec::decode_runtime_metadata(metadata_raw)? {
        RuntimeMetadata::V14(meta) => {
            let ty = meta
                .pallets
                .iter()
                .find(|pallet| pallet.name == "System")
                .and_then(|pallet| pallet.storage.as_ref())
                .and_then(|storage| storage.entries.iter().find(|entry| entry.name == "Events"))
                .and_then(|entry| match &entry.ty {
                    frame_metadata::v14::StorageEntryType::Plain(ty) => Some(ty.id),
                    _ => None,
                });
            (meta.types, ty)
        }
        RuntimeMetadata::V15(meta) => {
            let ty = meta
                .pallets
                .iter()
                .find(|pallet| pallet.name == "System")
                .and_then(|pallet| pallet.storage.as_ref())
                .and_then(|storage| storage.entries.iter().find(|entry| entry.name == "Events"))
                .and_then(|entry| match &entry.ty {
                    frame_metadata::v15::StorageEntryType::Plain(ty) => Some(ty.id),
                    _ => None,
                });
            (meta.types, ty)
        }
        RuntimeMetadata::V16(meta) => {
            let ty = meta
                .pallets
                .iter()
                .find(|pallet| pallet.name == "System")
                .and_then(|pallet| pallet.storage.as_ref())
                .and_then(|storage| storage.entries.iter().find(|entry| entry.name == "Events"))
                .and_then(|entry| match &entry.ty {
                    frame_metadata::v16::StorageEntryType::Plain(ty) => Some(ty.id),
                    _ => None,
                });
            (meta.types, ty)
        }
        _ => unreachable!("元数据版本已校验"),
    };
    Ok((
        types,
        event_type.ok_or("父块 Runtime 元数据缺少 System::Events Plain 类型")?,
    ))
}

fn named_field<'a>(value: &'a Value<()>, name: &str) -> Option<&'a Value<()>> {
    match &value.value {
        ValueDef::Composite(fields) => composite_field(fields, name),
        _ => None,
    }
}

fn composite_field<'a>(fields: &'a Composite<()>, name: &str) -> Option<&'a Value<()>> {
    match fields {
        Composite::Named(fields) => fields
            .iter()
            .find_map(|(key, field)| (key == name).then_some(field)),
        Composite::Unnamed(_) => None,
    }
}

fn variant(value: &Value<()>) -> Option<(&str, &Composite<()>)> {
    match &value.value {
        ValueDef::Variant(variant) => Some((&variant.name, &variant.values)),
        _ => None,
    }
}

fn only_field(fields: &Composite<()>) -> Option<&Value<()>> {
    (fields.len() == 1)
        .then(|| fields.values().next())
        .flatten()
}

fn exact_fields(fields: &Composite<()>, expected: &[&str]) -> bool {
    matches!(fields, Composite::Named(values) if values.len() == expected.len()
        && expected.iter().all(|name| values.iter().any(|(field, _)| field == name)))
}

fn integer(value: &Value<()>) -> Option<u128> {
    value.as_u128().or_else(|| match &value.value {
        ValueDef::Composite(fields) => only_field(fields).and_then(integer),
        _ => None,
    })
}

fn bytes(value: &Value<()>) -> Option<Vec<u8>> {
    match &value.value {
        ValueDef::Composite(Composite::Unnamed(values)) => {
            if values.len() == 1 && matches!(&values[0].value, ValueDef::Composite(_)) {
                return bytes(&values[0]);
            }
            values
                .iter()
                .map(|part| u8::try_from(integer(part)?).ok())
                .collect()
        }
        ValueDef::Composite(Composite::Named(values)) if values.len() == 1 => bytes(&values[0].1),
        _ => None,
    }
}

fn decode_events<F>(read_post: &F, metadata_raw: &[u8]) -> Result<Vec<FeeEvent>, String>
where
    F: Fn(&[u8]) -> Option<Vec<u8>>,
{
    let Some(raw) = read_post(&crate::guard::runtime_policy::storage_key::events()) else {
        return Ok(Vec::new());
    };
    let mut fees = Vec::new();
    for (extrinsic,pallet,name,fields) in records(&raw,metadata_raw)? {
        let pallet=pallet.as_str();let name=name.as_str();let fields=&fields;
        if matches!(pallet, "Onchain" | "OnchainTransaction") && name == "FeePaid" {
            if !exact_fields(fields, &["account_id", "fee"]) {
                return Err("FeePaid 字段格式非法".into());
            }
            let account = composite_field(fields, "account_id")
                .and_then(bytes)
                .ok_or("FeePaid 账户格式非法")?;
            let account_id: [u8; 32] = account
                .try_into()
                .map_err(|_| "FeePaid 账户长度非法".to_string())?;
            let fee = composite_field(fields, "fee")
                .and_then(integer)
                .ok_or("FeePaid 金额格式非法")?;
            fees.push(crate::guard::runtime_policy::FeeEvent::Paid {
                extrinsic,
                account_id,
                fee,
            });
        } else if pallet == "Personal" && name == "TransferExecuted" {
            let funding_account = composite_field(fields, "funding_account_id")
                .and_then(bytes)
                .and_then(|value| value.try_into().ok())
                .ok_or("个人多签结算资金账户格式非法")?;
            let fee = composite_field(fields, "fee")
                .and_then(integer).ok_or("个人多签结算执行费格式非法")?;
            fees.push(FeeEvent::PersonalTransfer { extrinsic, funding_account, fee });
        } else if name == "PaymentSettled" && matches!(pallet, "Offbank" | runtime::OFFBANK_PREVIOUS_NAME | runtime::OFFBANK_FROZEN_NAME) {
            // 仅审计历史块的原始事件，当前清算行接口不接受历史字段。
            let (payer, recipient) = if pallet == "Offbank" {
                ("payer_offbank_cid", "recipient_offbank_cid")
            } else {
                ("payer_bank_cid", "recipient_bank_cid")
            };
            if !exact_fields(
                fields,
                &[
                    "tx_id",
                    "payer_account_id",
                    payer,
                    "recipient_account_id",
                    recipient,
                    "transfer_amount",
                    "fee_amount",
                ],
            ) {
                return Err("PaymentSettled 字段格式非法".into());
            }
            fees.push(crate::guard::runtime_policy::FeeEvent::Settled {
                recipient_offbank_cid: composite_field(fields, recipient)
                    .and_then(bytes)
                    .ok_or("PaymentSettled 收款行 CID 格式非法")?,
                transfer_amount: composite_field(fields, "transfer_amount")
                    .and_then(integer)
                    .ok_or("PaymentSettled 转账金额格式非法")?,
                fee_amount: composite_field(fields, "fee_amount")
                    .and_then(integer)
                    .ok_or("PaymentSettled 手续费格式非法")?,
            });
        }
    }
    Ok(fees)
}

/// 新兑换元数据必须保持编号及唯一LP费率；无该模块的历史版本按原规则验证。 / Enforce exchange indices and LP fee only for metadata containing the new module.
pub(crate) fn check_exchange_metadata(raw: &[u8]) -> Result<(), String> {
    let metadata = nodeclient::codec::decode_runtime_metadata(raw)?;
    let mut entries = Vec::new();
    macro_rules! collect {
        ($meta:expr) => {
            for p in $meta.pallets {
                if matches!(p.name.as_str(), "AssetConversion" | "PoolAssets") {
                    entries.push((
                        p.name,
                        p.index,
                        p.constants
                            .into_iter()
                            .map(|c| (c.name, c.value))
                            .collect::<BTreeMap<_, _>>(),
                    ));
                }
            }
        };
    }
    match metadata {
        RuntimeMetadata::V14(m) => collect!(m),
        RuntimeMetadata::V15(m) => collect!(m),
        RuntimeMetadata::V16(m) => collect!(m),
        _ => return Err("兑换metadata版本不受支持".into()),
    }
    if entries.is_empty() {
        return Ok(());
    }
    if entries.len() != 2 {
        return Err("兑换与LP资产模块必须同时登记".into());
    }
    for (name, index, constants) in entries {
        let expected = if name == "AssetConversion" { 29 } else { 37 };
        if index != expected {
            return Err("兑换或LP资产模块编号不符".into());
        }
        if name == "AssetConversion" {
            let raw = constants.get("LPFee").ok_or("兑换LP费率缺失")?;
            if decode_exact::<u32>(raw, "LP费率")?
                != genesis::core_const::EXCHANGE_LP_FEE.deconstruct()
            {
                return Err("兑换LP费率不符".into());
            }
            for key in ["PoolSetupFee"] {
                let raw = constants.get(key).ok_or("兑换额外收费参数缺失")?;
                if decode_exact::<u128>(raw, "建池费")? != 0 {
                    return Err("兑换不得额外收建池费".into());
                }
            }
            let raw = constants
                .get("LiquidityWithdrawalFee")
                .ok_or("撤资费参数缺失")?;
            if decode_exact::<u32>(raw, "撤资费")? != 0 {
                return Err("兑换不得额外收撤资费".into());
            }
        }
    }
    Ok(())
}

// 旧名称仅由父块或历史metadata解释；当前存储入口固定使用现行注册名。 / The old name is only interpreted by the parent block or historical metadata; the current storage entrance uses the current registration name.
fn remark_fee_enabled(
    metadata: &RuntimeMetadata,
    parent_enabled: Option<bool>,
) -> Result<bool, String> {
    let pallets: Vec<Vec<(&str, &[u8])>> = match metadata {
        RuntimeMetadata::V14(meta) => meta
            .pallets
            .iter()
            .filter(|p| matches!(p.name.as_str(), "Onchain" | "OnchainTransaction"))
            .map(|p| {
                p.constants
                    .iter()
                    .map(|c| (c.name.as_str(), c.value.as_slice()))
                    .collect()
            })
            .collect(),
        RuntimeMetadata::V15(meta) => meta
            .pallets
            .iter()
            .filter(|p| matches!(p.name.as_str(), "Onchain" | "OnchainTransaction"))
            .map(|p| {
                p.constants
                    .iter()
                    .map(|c| (c.name.as_str(), c.value.as_slice()))
                    .collect()
            })
            .collect(),
        RuntimeMetadata::V16(meta) => meta
            .pallets
            .iter()
            .filter(|p| matches!(p.name.as_str(), "Onchain" | "OnchainTransaction"))
            .map(|p| {
                p.constants
                    .iter()
                    .map(|c| (c.name.as_str(), c.value.as_slice()))
                    .collect()
            })
            .collect(),
        _ => return Err("费用 metadata 版本不受支持".into()),
    };
    let [constants] = pallets.as_slice() else {
        return Err("metadata 链上费用模块缺失或重复".into());
    };
    let mut policy = None;
    for &(name, raw) in constants {
        let enabled = match name {
            "FLAT_FEE" => true,
            "VoteFlatFee" => false,
            _ => continue,
        };
        if policy.is_some()
            || decode_exact::<u128>(raw, "定额费")? != genesis::core_const::FLAT_FEE
        {
            return Err("metadata 定额费重复或不等于 FLAT_FEE".into());
        }
        policy = Some(enabled);
    }
    let enabled = policy.ok_or("metadata 缺少定额费")?;
    if parent_enabled == Some(true) && !enabled {
        return Err("新定额费规则生效后禁止退回旧收费名称".into());
    }
    Ok(enabled)
}

/// 交易与事件共用父 Runtime 的真实类型；历史 V4 不能交给现行 V5 包装类型解码。 / Transactions and events share the real type of parent Runtime; historical V4 cannot be decoded by the current V5 packaging type.
struct ExtrinsicSchema {
    types: scale_info::PortableRegistry,
    address: u32,
    signature: u32,
    call: u32,
    versions: Vec<u8>,
    extensions: BTreeMap<u8, Vec<(String, u32)>>,
    remark_fee_enabled: bool,
    execution_fee: bool,
    upgrade: Option<String>,
}

impl ExtrinsicSchema {
    fn new(raw: &[u8]) -> Result<Self, String> {
        let metadata = nodeclient::codec::decode_runtime_metadata(raw)?;
        let upgrade = match &metadata {
            RuntimeMetadata::V14(m) => m.pallets.iter().find(|p| p.index == 12).map(|p| p.name.clone()),
            RuntimeMetadata::V15(m) => m.pallets.iter().find(|p| p.index == 12).map(|p| p.name.clone()),
            RuntimeMetadata::V16(m) => m.pallets.iter().find(|p| p.index == 12).map(|p| p.name.clone()),
            _ => None,
        };
        let remark_fee_enabled = remark_fee_enabled(&metadata, None)?;
        let execution_fee = execution_fee_enabled(&metadata)?;
        let (types, address, signature, call, versions, extensions) = match metadata {
            RuntimeMetadata::V14(meta) => {
                if !matches!(meta.extrinsic.version, 4 | 5) {
                    return Err("父 Runtime 声明的交易格式非法".into());
                }
                let xt = meta
                    .types
                    .resolve(meta.extrinsic.ty.id)
                    .ok_or("父 Runtime 缺少 extrinsic 类型")?;
                let param = |name: &str| {
                    xt.type_params
                        .iter()
                        .find(|param| param.name == name)
                        .and_then(|param| param.ty)
                        .map(|ty| ty.id)
                        .ok_or_else(|| format!("extrinsic 缺少 {name} 类型"))
                };
                let (address, signature, call) =
                    (param("Address")?, param("Signature")?, param("Call")?);
                let extensions = meta
                    .extrinsic
                    .signed_extensions
                    .into_iter()
                    .map(|ext| (ext.identifier, ext.ty.id))
                    .collect();
                (
                    meta.types,
                    address,
                    signature,
                    call,
                    Vec::new(),
                    BTreeMap::from([(0, extensions)]),
                )
            }
            RuntimeMetadata::V15(meta) => {
                if !matches!(meta.extrinsic.version, 4 | 5) {
                    return Err("父 Runtime 声明的交易格式非法".into());
                }
                let extensions = meta
                    .extrinsic
                    .signed_extensions
                    .into_iter()
                    .map(|ext| (ext.identifier, ext.ty.id))
                    .collect();
                (
                    meta.types,
                    meta.extrinsic.address_ty.id,
                    meta.extrinsic.signature_ty.id,
                    meta.extrinsic.call_ty.id,
                    Vec::new(),
                    BTreeMap::from([(0, extensions)]),
                )
            }
            RuntimeMetadata::V16(meta) => {
                if meta.extrinsic.versions.is_empty() {
                    return Err("父 Runtime 缺少交易格式声明".into());
                }
                let mut extensions = BTreeMap::new();
                for (version, indexes) in meta.extrinsic.transaction_extensions_by_version {
                    let mut pipeline = Vec::new();
                    for index in indexes {
                        let ext = meta
                            .extrinsic
                            .transaction_extensions
                            .get(index.0 as usize)
                            .ok_or("交易扩展元数据索引越界")?;
                        pipeline.push((ext.identifier.clone(), ext.ty.id));
                    }
                    extensions.insert(version, pipeline);
                }
                (
                    meta.types,
                    meta.extrinsic.address_ty.id,
                    meta.extrinsic.signature_ty.id,
                    meta.extrinsic.call_ty.id,
                    meta.extrinsic.versions,
                    extensions,
                )
            }
            _ => unreachable!("元数据版本已校验"),
        };
        Ok(Self {
            types,
            address,
            signature,
            call,
            versions,
            extensions,
            remark_fee_enabled,
            execution_fee,
            upgrade,
        })
    }

    fn decode(&self, input: &mut &[u8], ty: u32) -> Result<Value<()>, String> {
        scale_value::scale::decode_as_type(input, ty, &self.types)
            .map(Value::remove_context)
            .map_err(|error| format!("父 Runtime 交易类型解码失败:{error}"))
    }

    fn account(value: &Value<()>) -> Result<[u8; 32], String> {
        bytes(value)
            .and_then(|value| value.try_into().ok())
            .ok_or_else(|| "交易付款账户不是完整的32字节账户".into())
    }

    fn proof_account(value: &Value<()>) -> Result<[u8; 32], String> {
        // Authenticate 的透明组合包装只允许逐层唯一字段，不按字节偏移猜测账户。 / Authenticate's transparent combination packaging only allows layer-by-layer unique fields and does not guess accounts by byte offset.
        let mut value = value;
        while let ValueDef::Composite(fields) = &value.value {
            value = only_field(fields).ok_or("AccountAuth 包装字段非法")?;
        }
        let (name, fields) = variant(value).ok_or("AccountAuth 缺少认证证明")?;
        if !matches!(name, "Sr25519" | "First" | "Stored") {
            return Err("AccountAuth 认证证明类型非法".into());
        }
        Self::account(composite_field(fields, "account").ok_or("认证证明缺少 account")?)
    }

    fn call(&self, opaque: &sp_runtime::OpaqueExtrinsic) -> Result<(Option<[u8; 32]>, Value<()>), String> {
        let (&tag, mut input) = opaque.inner().split_first().ok_or("交易信封为空")?;
        if !matches!(tag, 0x04 | 0x05 | 0x84 | 0x45) {
            return Err("交易信封版本或类型非法".into());
        }
        // V14/V15 只记录单个格式号；V16 的完整版本表按原样约束。 / V14/V15 only records a single format number; the complete version table of V16 is constrained as it is.
        if !self.versions.is_empty() && !self.versions.contains(&(tag & 0x3f)) {
            return Err("父 Runtime 未声明该交易格式".into());
        }
        let mut payer = None;
        let extension_version = match tag {
            0x84 => {
                let address = self.decode(&mut input, self.address)?;
                let ("Id", fields) = variant(&address).ok_or("签名交易地址类型非法")?
                else {
                    return Err("签名交易必须提供完整账户地址".into());
                };
                payer = Some(Self::account(
                    only_field(fields).ok_or("签名账户字段非法")?,
                )?);
                self.decode(&mut input, self.signature)?;
                Some(0)
            }
            0x45 => {
                let (&version, remaining) = input.split_first().ok_or("交易缺少扩展版本")?;
                input = remaining;
                Some(version)
            }
            _ => None,
        };
        if let Some(version) = extension_version {
            let pipeline = self
                .extensions
                .get(&version)
                .ok_or("父 Runtime 未声明该交易扩展版本")?;
            for (identifier, ty) in pipeline {
                let value = self.decode(&mut input, *ty)?;
                if identifier == <runtime::extrinsic::Authenticate as
                    sp_runtime::traits::TransactionExtension<runtime::RuntimeCall>>::IDENTIFIER {
                    if payer.is_some() {
                        return Err("交易重复声明付款认证".into());
                    }
                    payer = Some(Self::proof_account(&value)?);
                }
            }
        }
        let call = self.decode(&mut input, self.call)?;
        if !input.is_empty() {
            return Err("交易包含尾随字节".into());
        }
        Ok((payer, call))
    }

    fn fee(&self, opaque: &sp_runtime::OpaqueExtrinsic) -> Result<Option<ProtectedFee>, String> {
        let (payer, call) = self.call(opaque)?;
        protected_fee(&call, payer, self.remark_fee_enabled, self.execution_fee)
    }
}

/// 按实际元数据识别携带WASM的外层交易；批量或代理内嵌调用仍归外层哈希。 / Locate WASM-bearing outer transactions using execution metadata, including nested calls.
pub(crate) fn upgrade_indices(body: &[sp_runtime::OpaqueExtrinsic], metadata: &[u8], code_hash: Option<sp_core::H256>) -> Result<Vec<usize>, String> {
    fn contains(value: &Value<()>, owner: &str, depth: usize, code_hash: Option<sp_core::H256>) -> Result<bool, String> {
        if depth > 64 { return Err("升级调用嵌套过深".into()); }
        if let Ok((pallet, name, fields)) = call_parts(value) {
            if pallet == owner && matches!(name, "developer_direct_upgrade" | "propose_runtime_upgrade") {
                return Ok(composite_field(fields, "code").and_then(bytes)
                    .is_some_and(|code| code_hash.is_none_or(|expected| BlakeTwo256::hash(&code) == expected)));
            }
        }
        let fields = match &value.value {
            ValueDef::Composite(fields) => Some(fields),
            ValueDef::Variant(variant) => Some(&variant.values),
            _ => None,
        };
        if let Some(fields) = fields {
            for child in fields.values() {
                if contains(child, owner, depth + 1, code_hash)? { return Ok(true); }
            }
        }
        Ok(false)
    }
    let schema = ExtrinsicSchema::new(metadata)?;
    let Some(owner) = &schema.upgrade else { return Ok(Vec::new()); };
    body.iter().enumerate().filter_map(|(index, opaque)| {
        match schema.call(opaque).and_then(|(_, call)| contains(&call, owner, 0, code_hash)) {
            Ok(true) => Some(Ok(index)),
            Ok(false) => None,
            Err(error) => Some(Err(error)),
        }
    }).collect()
}

fn decode_body(
    body: &[sp_runtime::OpaqueExtrinsic],
    metadata: &[u8],
) -> Result<Vec<Option<ProtectedFee>>, String> {
    let schema = ExtrinsicSchema::new(metadata)?;
    body.iter().map(|opaque| schema.fee(opaque)).collect()
}

fn offbank_fee(amount: u128, rate_units: u32) -> u128 {
    // rate_units 每单位为 0.01%；加 5_000 后按万分比四舍五入，最低 1 分。 / rate_units is 0.01% per unit; after adding 5_000, round up by 10,000 points, with a minimum of 1 point.
    amount
        .saturating_mul(u128::from(rate_units))
        .saturating_add(5_000)
        .checked_div(10_000)
        .unwrap_or_default()
        .max(genesis::core_const::OFFBANK_MIN_FEE)
}

fn check_rate_value(rate: u32) -> Result<(), String> {
    // 制度只冻结最高费率，不冻结费率下限；0% 仍按每笔最低 1 分收费。 / The system only freezes the highest rate, not the lower limit of the rate; 0% is still charged at a minimum of 1 point per transaction.
    if rate > OFFBANK_MAX_RATE_UNITS {
        return Err(format!("清算行费率 {rate} 超过固定上限 0.1%"));
    }
    Ok(())
}

fn check_max_rate(raw: Option<Vec<u8>>) -> Result<(), String> {
    let Some(raw) = raw else {
        // ValueQuery 的缺省 0 表示采用节点固定上限 0.1%。 / The default 0 of ValueQuery means that the node fixed upper limit is 0.1%.
        return Ok(());
    };
    let rate: u32 = decode_exact(&raw, "Offbank::MaxL2FeeRateBp")?;
    if rate != 0 {
        check_rate_value(rate)?;
    }
    Ok(())
}

fn settlement_rate_key(metadata: &[u8], cid: &[u8]) -> Result<Vec<u8>, String> {
    let metadata = nodeclient::codec::decode_runtime_metadata(metadata)?;
    let pallets: Vec<Option<String>> = match metadata {
        RuntimeMetadata::V14(m) => m
            .pallets
            .into_iter()
            .filter(|p| p.index == 19 || p.name == "Offbank")
            .map(|p| p.storage.filter(|s| p.index == 19 && s.prefix == p.name && matches!(p.name.as_str(), "Offbank" | runtime::OFFBANK_PREVIOUS_NAME | runtime::OFFBANK_FROZEN_NAME)).map(|s| s.prefix))
            .collect(),
        RuntimeMetadata::V15(m) => m
            .pallets
            .into_iter()
            .filter(|p| p.index == 19 || p.name == "Offbank")
            .map(|p| p.storage.filter(|s| p.index == 19 && s.prefix == p.name && matches!(p.name.as_str(), "Offbank" | runtime::OFFBANK_PREVIOUS_NAME | runtime::OFFBANK_FROZEN_NAME)).map(|s| s.prefix))
            .collect(),
        RuntimeMetadata::V16(m) => m
            .pallets
            .into_iter()
            .filter(|p| p.index == 19 || p.name == "Offbank")
            .map(|p| p.storage.filter(|s| p.index == 19 && s.prefix == p.name && matches!(p.name.as_str(), "Offbank" | runtime::OFFBANK_PREVIOUS_NAME | runtime::OFFBANK_FROZEN_NAME)).map(|s| s.prefix))
            .collect(),
        _ => return Err("费用metadata版本不受支持".into()),
    };
    let [Some(prefix)] = pallets.as_slice() else {
        return Err("metadata清算费用模块或存储缺失或重复".into());
    };
    Ok(storage_key::rate_in(prefix.as_bytes(), cid))
}

/// 校验普通区块实际产生的固定链上费用和链下清算费用。
/// 历史定额只由父metadata解释；当前路径统一使用本链收费公式和已验收资产精度。 / Historical flat fees are interpreted only from parent metadata; current fees use the local policy and verified asset precision.
fn crosschain_fee(issuer:[u8;32],amount:u128,read:&impl Fn(&[u8])->Option<Vec<u8>>,metadata:&[u8])->Result<u128,String>{
    let meta=nodeclient::codec::decode_runtime_metadata(metadata)?;
    macro_rules! old_fee {($m:expr)=>{$m.pallets.iter().find(|p|p.name=="CrossChain").and_then(|p|p.constants.iter().find(|c|c.name=="OutboundFee")).map(|c|c.value.clone())};}
    let old=match meta {RuntimeMetadata::V14(m)=>old_fee!(m),RuntimeMetadata::V15(m)=>old_fee!(m),RuntimeMetadata::V16(m)=>old_fee!(m),_=>None};
    if let Some(raw)=old{return decode_exact(&raw,"历史跨链定额费");}
    let local:sp_core::H256=decode_exact(&read(&frame_system::BlockHash::<runtime::Runtime>::hashed_key_for(0u32)).ok_or("缺少实际块0身份")?,"块0身份")?;
    let native=genesis::core_const::TOKEN_DECIMALS as u8;
    let decimals=if local.as_bytes()==issuer {native} else {
        let genesis=sp_core::H256::from(issuer);
        let peer:runtime::crosschain::Descriptor=decode_exact(&read(&runtime::crosschain::Peers::<runtime::Runtime>::hashed_key_for(genesis)).ok_or("缺少发行链精度")?,"发行链精度")?;
        if read(&runtime::crosschain::VerifiedRegistrations::<runtime::Runtime>::hashed_key_for(genesis)).is_none(){return Err("发行链未验收".into());}
        peer.decimals
    };
    let base=genesis::core_const::transfer_fee_base(amount,decimals,native).ok_or("跨链计费金额溢出")?;
    Ok(genesis::core_const::calculate_transfer_fee(base,false))
}

pub(crate) fn check_block<F>(
    body: &[sp_runtime::OpaqueExtrinsic],
    read_post: F,
    parent_metadata: &[u8],
) -> Result<(), String>
where
    F: Fn(&[u8]) -> Option<Vec<u8>>,
{
    let extrinsics = decode_body(body, parent_metadata)?;
    let events = decode_events(&read_post, parent_metadata)?;

    for (index, rule) in extrinsics.into_iter().enumerate() {
        let Some(rule) = rule else {
            continue;
        };
        if matches!(rule, ProtectedFee::Exchange | ProtectedFee::Protocol) {
            if events.iter().any(|event| matches!(event, FeeEvent::Paid { extrinsic: Some(i), .. } if *i == index as u32)) {
                return Err("公共证明和同账户兑换不得额外收取交易费".into());
            }
            continue;
        }
        if let ProtectedFee::CrossChain{payer,issuer,amount}=&rule {
            let raw=read_post(&storage_key::events()).ok_or("缺少跨链执行结果")?;
            let records=records(&raw,parent_metadata)?;
            let terminal:Vec<_>=records.iter().filter(|e|e.0==Some(index as u32)&&e.1=="System"&&matches!(e.2.as_str(),"ExtrinsicSuccess"|"ExtrinsicFailed")).collect();
            if terminal.len()!=1 {return Err("跨链执行结果缺失或重复".into());}
            let paid:Vec<_>=events.iter().filter(|e|matches!(e,FeeEvent::Paid{extrinsic:Some(i),..}if *i==index as u32)).collect();
            if terminal[0].2=="ExtrinsicFailed" {
                if !paid.is_empty(){return Err("失败的跨链转账不得扣费".into());}
                continue;
            }
            if *amount==0{return Err("跨链成功转账金额必须非零".into());}
            let expected=crosschain_fee(*issuer,*amount,&read_post,parent_metadata)?;
            if paid.len()!=1 || !matches!(paid[0],FeeEvent::Paid{account_id,fee,..}if account_id==payer&&*fee==expected) {return Err("跨链转账费用、付款账户或收费次数不符".into());}
            continue;
        }
        if let ProtectedFee::Transfers { payer, mode, items } = &rule {
            let raw = read_post(&storage_key::events()).ok_or("缺少转账结果事件")?;
            inspect_transfers(*payer, mode, items, &records(&raw, parent_metadata)?, index as u32)?;
            continue;
        }
        let personal = match &rule {
            ProtectedFee::Personal { settles_transfer, .. } => Some(*settles_transfer),
            _ => None,
        };
        let ordinary_transfer = matches!(rule, ProtectedFee::Onchain { .. });
        let (expected_payer, expected_amount) = expected_fee(rule);
        let mut paid = events.iter().filter(|record| {
            matches!(record, FeeEvent::Paid { extrinsic: Some(event_index), .. } if *event_index == index as u32)
        });
        let matches_expected = |record: &FeeEvent| {
            matches!(record, FeeEvent::Paid { account_id, fee, .. }
                if *account_id == expected_payer && *fee == expected_amount)
        };
        let found = if let Some(settles_transfer) = personal {
            // 外层费先扣；重试的独立执行费以本笔出账事件核对。 / Check the outer fee first, then match any retry execution fee to its transfer event.
            let mut transfers = events.iter().filter(|record| {
                matches!(record, FeeEvent::PersonalTransfer { extrinsic: Some(event_index), .. }
                    if *event_index == index as u32)
            });
            paid.next().is_some_and(matches_expected)
                && match (transfers.next(), paid.next()) {
                    (None, None) => true,
                    (
                        Some(FeeEvent::PersonalTransfer { funding_account, fee, .. }),
                        Some(FeeEvent::Paid { account_id, fee: actual, .. }),
                    ) => settles_transfer && funding_account == account_id && fee == actual
                        && transfers.next().is_none() && paid.next().is_none(),
                    _ => false,
                }
        } else if ordinary_transfer {
            paid.next().is_some_and(matches_expected) && paid.next().is_none()
        } else {
            paid.any(matches_expected)
        };
        if !found {
            return Err(format!(
                "第 {index} 笔交易 FeePaid 缺失、金额不符或普通转账重复收费:账户 0x{},金额 {expected_amount} 分",
                hex::encode(expected_payer)
            ));
        }
    }

    for record in &events {
        let crate::guard::runtime_policy::FeeEvent::Settled {
            recipient_offbank_cid,
            transfer_amount,
            fee_amount,
        } = record
        else {
            continue;
        };
        let raw = read_post(&settlement_rate_key(
            parent_metadata,
            recipient_offbank_cid.as_slice(),
        )?)
        .ok_or("链下清算结果缺少收款方清算行费率")?;
        let rate: u32 = decode_exact(&raw, "Offbank::L2FeeRateBp")?;
        check_rate_value(rate)?;
        let expected = offbank_fee(*transfer_amount, rate);
        if *fee_amount != expected {
            return Err(format!(
                "链下清算手续费错误:期望 {expected} 分,实际 {fee_amount} 分"
            ));
        }
    }
    Ok(())
}

/// 校验本块触及的清算行费率状态；全局上限永久不得超过 0.1%。
pub(crate) fn check_transition<F>(
    delta: &BTreeMap<Vec<u8>, Option<Vec<u8>>>,
    read_post: F,
) -> Result<(), String>
where
    F: Fn(&[u8]) -> Option<Vec<u8>>,
{
    // 历史前缀仅用于校验既存原始状态；不承接当前业务读写或提供旧名回退。 / The historical prefix is only used to check the existing original state; it does not undertake the current business reading and writing or provide the old name return.
    for pallet in [OFFBANK_PALLET, runtime::OFFBANK_FROZEN_NAME.as_bytes(), runtime::OFFBANK_PREVIOUS_NAME.as_bytes()] {
        check_max_rate(read_post(&storage_key::prefix_in(
            pallet,
            OFFBANK_MAX_RATE,
        )))?;
        let rate_prefix = storage_key::prefix_in(pallet, OFFBANK_RATE);
        let proposed_prefix = storage_key::prefix_in(pallet, OFFBANK_RATE_PROPOSED);
        for key in delta.keys() {
            if key.starts_with(&rate_prefix) {
                if let Some(raw) = read_post(key) {
                    check_rate_value(decode_exact(&raw, "清算行费率")?)?;
                }
            } else if key.starts_with(&proposed_prefix) {
                if let Some(raw) = read_post(key) {
                    let (rate, _effective_at): (u32, u32) = decode_exact(&raw, "清算行待生效费率")?;
                    check_rate_value(rate)?;
                }
            }
        }
    }
    Ok(())
}

/// 校验 runtime 升级时的清算行费率存量。
pub(crate) fn check_imported_state<'a, I>(entries: I) -> Result<(), String>
where
    I: IntoIterator<Item = (&'a Vec<u8>, &'a Vec<u8>)>,
{
    let state = entries.into_iter().collect::<BTreeMap<_, _>>();
    // 包括旧区块保留的原始键；每个实际值均校验，不以一个前缀替代另一个。 / Including the original keys retained by the old block; each actual value is checked, and one prefix is not replaced by another.
    for pallet in [OFFBANK_PALLET, runtime::OFFBANK_FROZEN_NAME.as_bytes(), runtime::OFFBANK_PREVIOUS_NAME.as_bytes()] {
        check_max_rate(
            state
                .get(&storage_key::prefix_in(pallet, OFFBANK_MAX_RATE))
                .map(|raw| (*raw).clone()),
        )?;
        let rate_prefix = storage_key::prefix_in(pallet, OFFBANK_RATE);
        let proposed_prefix = storage_key::prefix_in(pallet, OFFBANK_RATE_PROPOSED);
        for (key, raw) in &state {
            if key.starts_with(&rate_prefix) {
                check_rate_value(decode_exact(raw, "清算行费率")?)?;
            } else if key.starts_with(&proposed_prefix) {
                let (rate, _effective_at): (u32, u32) = decode_exact(raw, "清算行待生效费率")?;
                check_rate_value(rate)?;
            }
        }
    }
    Ok(())
}

fn call_candidate<B>(
    backend: &B,
    overlay: &mut OverlayedChanges<BlakeTwo256>,
    executor: &sc_executor::WasmExecutor<sp_io::SubstrateHostFunctions>,
    runtime_code: &sp_core::traits::RuntimeCode<'_>,
    parent_hash: sp_core::H256,
    method: &str,
    data: &[u8],
) -> Result<Vec<u8>, GuardFailure>
where
    B: Backend<BlakeTwo256>,
{
    use sp_core::traits::CodeExecutor;
    let mut extensions = Default::default();
    overlay.enter_runtime().map_err(|_| GuardFailure::Unavailable("候选执行上下文不可用".into()))?;
    let result = {
        let mut ext = Ext::new(overlay, backend, Some(&mut extensions));
        executor.call(&mut ext, runtime_code, method, data, sp_core::traits::CallContext::Onchain { import: false }).0
    };
    overlay.exit_runtime().map_err(|_| GuardFailure::Unavailable("候选执行上下文无法退出".into()))?;
    result.map_err(|error| {
        use sc_executor::error::{Error, WasmError};
        let reason = format!("候选runtime调用{method}失败（父块{parent_hash:?}）:{error}");
        match error {
            // 原锁SDK的Wasmtime将明确缺失导出交付为Other；只匹配其完整官方诊断，不把其它执行故障归为非法。 / The locked Wasmtime reports a missing export as Other; match only its exact diagnostic.
            Error::Other(message) if message == format!("Exported method {method} is not found") => GuardFailure::Violation(reason),
            Error::MethodNotFound(_) | Error::InvalidReturn | Error::InvalidMemoryReference
            | Error::HeapBaseNotFoundOrInvalid | Error::RuntimeHasStartFn
            | Error::RuntimeConstruction(WasmError::InvalidModule(_) | WasmError::CantDeserializeWasm | WasmError::InvalidMemory) => GuardFailure::Violation(reason),
            _ => GuardFailure::Unavailable(reason),
        }
    })
}

pub(in crate::guard) mod anonymous_probe {
    use super::{call_candidate, decode_exact, BlakeTwo256, GuardFailure, OverlayedChanges};
    use codec::{DecodeAll, Encode};
    use entitybase::{
        accounts::RegisteredInstitution,
        institution_name::{IndexProgress, TradeArea, TradeName},
        registration::{
            InitialInstitutionRoles, NewInstitutionRegistration, RegistrationPayment,
            RegistrationPaymentIntent,
        },
        roles::ROLE_CODE_FEDERAL_REGISTRY_COMMISSIONER,
        InstitutionAssignment, InstitutionAssignmentSource, InstitutionAssignmentStatus,
        InstitutionRole, InstitutionRoleStatus, LegalRepresentative,
    };
    use genesis::accounts::{AccountKind, RESERVED_NAME_PAY};
    use runtime::{
        mldsa,
        self_registration_contract::{
            approval_message, approval_payload, Administrator, RegistrationOf,
        },
        AccountId, Runtime, RuntimeCall, Transaction,
    };
    use sp_core::{traits::RuntimeCode, H256};
    use sp_runtime::{traits::Header, MultiAddress};
    use sp_state_machine::{BasicExternalities, InMemoryBackend};
    use voteengine::types::CidNumber;

    pub(in crate::guard) const TIMESTAMP: u64 = 1_782_950_406_000;
    const EXPIRES_AT: u64 = TIMESTAMP / 1000 + 60;
    const FEDERAL: &str = genesis::cid::country::country_zf::FEDERAL_REGISTRY_CID;
    const OFFICER_SEED: [u8; 32] = [0x52; 32];
    const ADMIN_SEEDS: [[u8; 32]; 5] = [[0x53; 32], [0x54; 32], [0x55; 32], [0x56; 32], [0x57; 32]];

    fn account(seed: &[u8; 32]) -> AccountId {
        AccountId::new(mldsa::account_id(&mldsa::public_key(seed)))
    }

    fn sign(seed: &[u8; 32], message: &[u8]) -> Vec<u8> {
        let (public, signature) =
            mldsa::sign_with_public(seed, message).expect("fixed probe signing input");
        mldsa::encode_pq_signature(&public, &signature)
    }

    fn cid(seed: &str, institution: &str) -> CidNumber {
        genesis::cid::generator::generate_cid_number(
            genesis::cid::generator::GenerateCidNumberInput {
                public_key: seed,
                p1: "1",
                province_code: "GD",
                province_name: "广东省",
                city_code: "001",
                city_name: "荔湾市",
                year: 2026,
                institution,
            },
        )
        .expect("valid probe CID")
        .into_bytes()
        .try_into()
        .expect("bounded probe CID")
    }

    fn pay_account(cid_number: &[u8]) -> [u8; 32] {
        AccountKind::InstitutionPay { cid_number }.derive(genesis::core_const::CC58_FORMAT)
    }

    struct Person {
        cid: CidNumber,
        seeds: [[u8; 32]; 3],
    }

    impl Person {
        fn accounts(&self) -> [AccountId; 3] {
            self.seeds.each_ref().map(account)
        }

        fn occupy_call(&self, genesis_hash: H256) -> RuntimeCall {
            let accounts = self.accounts();
            let payload = identity::CidOccupyAuthorization {
                genesis_hash,
                cid_number: self.cid.clone(),
                accounts: accounts.clone(),
                add_backups: false,
                expires_at: EXPIRES_AT,
            }
            .encode();
            let message =
                genesis::sign::signing_message(genesis::sign::OP_SIGN_CID_OCCUPY, &payload);
            let signatures: [identity::pallet::SignatureOf<Runtime>; 2] =
                [&self.seeds[1], &self.seeds[2]]
                    .map(|seed| sign(seed, &message).try_into().unwrap());
            let [_, first, second] = accounts;
            call(10, 5, (&self.cid, [first, second], EXPIRES_AT, signatures))
        }
    }

    pub(in crate::guard) struct RegistrationCall {
        pub(in crate::guard) cid: CidNumber,
        pub(in crate::guard) representative: CidNumber,
        pub(in crate::guard) call: RuntimeCall,
        pub(in crate::guard) seed: [u8; 32],
    }

    pub(in crate::guard) struct Fixture {
        resident: Person,
        citizen: Person,
        officer_cid: CidNumber,
        administrators: [CidNumber; 5],
    }

    fn call(pallet: u8, index: u8, args: impl Encode) -> RuntimeCall {
        RuntimeCall::decode_all(&mut &(pallet, index, args).encode()[..])
            .expect("existing probe call ABI")
    }

    impl Fixture {
        pub(in crate::guard) fn new() -> Self {
            Self {
                resident: Person {
                    cid: cid("anonymous-resident-probe", "NATP"),
                    seeds: [[0x51; 32], [0x58; 32], [0x59; 32]],
                },
                citizen: Person {
                    cid: cid("anonymous-citizen-probe", "CTZN"),
                    seeds: [[0x60; 32], [0x61; 32], [0x62; 32]],
                },
                officer_cid: cid("anonymous-officer-probe", "CTZN"),
                administrators: core::array::from_fn(|index| {
                    cid(&format!("anonymous-admin-probe-{index}"), "NATP")
                }),
            }
        }

        pub(in crate::guard) fn seed(&self, bind_representatives: bool) {
            let city = genesis::cid::official::city_registry_cid(b"GD001").unwrap();
            for (registry, code) in [
                (FEDERAL, genesis::cid::code::FRG),
                (city.as_str(), *b"CREG"),
            ] {
                let registry: CidNumber = registry.as_bytes().to_vec().try_into().unwrap();
                if !publicentity::Institutions::<Runtime>::contains_key(&registry) {
                    let name = || b"Isolated Registry".to_vec().try_into().unwrap();
                    publicentity::Institutions::<Runtime>::insert(
                        &registry,
                        publicentity::InstitutionInfoOf::<Runtime> {
                            full_name: name(),
                            short_name: name(),
                            full_name_zh: name(),
                            short_name_zh: name(),
                            full_name_en: name(),
                            short_name_en: name(),
                            town_code: Default::default(),
                            legal_representative: None,
                            institution_code: code,
                            created_at: 0,
                        },
                    );
                }
                let name = publicentity::AccountNameOf::<Runtime>::truncate_from(
                    RESERVED_NAME_PAY.to_vec(),
                );
                if !publicentity::InstitutionAccounts::<Runtime>::contains_key(&registry, &name) {
                    let account_id = AccountId::new(pay_account(&registry));
                    publicentity::InstitutionAccounts::<Runtime>::insert(
                        &registry,
                        &name,
                        publicentity::InstitutionAccountInfoOf::<Runtime> {
                            account_id: account_id.clone(),
                            initial_balance: 0,
                            created_at: 0,
                        },
                    );
                    publicentity::AccountRegisteredCid::<Runtime>::insert(
                        account_id,
                        RegisteredInstitution {
                            cid_number: registry,
                            account_name: name,
                        },
                    );
                }
            }

            let federal: CidNumber = FEDERAL.as_bytes().to_vec().try_into().unwrap();
            let role = publicentity::RoleCodeOf::truncate_from(
                ROLE_CODE_FEDERAL_REGISTRY_COMMISSIONER.to_vec(),
            );
            if !publicentity::InstitutionRoles::<Runtime>::contains_key(&federal, &role) {
                publicentity::InstitutionRoles::<Runtime>::insert(
                    &federal,
                    &role,
                    InstitutionRole {
                        cid_number: federal.clone(),
                        role_code: role.clone(),
                        role_name: b"Registry Commissioner".to_vec().try_into().unwrap(),
                        term_required: false,
                        role_status: InstitutionRoleStatus::Active,
                        seats: 8,
                    },
                );
            }
            let bind = |cid: &CidNumber, wallet: &AccountId| {
                identity::CidRegistry::<Runtime>::insert(
                    cid,
                    identity::CidRecord {
                        registrar_cid_number: federal.clone(),
                        commitment: [0; 32],
                        residence_province_code: Default::default(),
                        residence_city_code: Default::default(),
                        status: identity::CidRecordStatus::Active,
                        registered_at: 0u32,
                        revoked_at: None,
                    },
                );
                identity::AccountIdByCid::<Runtime>::insert(cid, wallet);
                identity::CidByAccountId::<Runtime>::insert(wallet, cid);
            };
            if bind_representatives {
                bind(&self.resident.cid, &account(&self.resident.seeds[0]));
                bind(&self.citizen.cid, &account(&self.citizen.seeds[0]));
            }
            bind(&self.officer_cid, &account(&OFFICER_SEED));
            for (cid, seed) in self.administrators.iter().zip(&ADMIN_SEEDS) {
                bind(cid, &account(seed));
            }
            identity::VotingIdentityByCid::<Runtime>::insert(
                &self.officer_cid,
                identity::VotingIdentity {
                    passport_valid_from: 19700101,
                    passport_valid_until: 29991231,
                    citizen_status: identity::CitizenStatus::Normal,
                    residence_province_code: Default::default(),
                    residence_city_code: Default::default(),
                    residence_town_code: Default::default(),
                    updated_at: 0,
                },
            );
            identity::CandidateIdentityByCid::<Runtime>::insert(
                &self.officer_cid,
                identity::CandidateIdentity {
                    birth_province_code: Default::default(),
                    birth_city_code: Default::default(),
                    birth_town_code: Default::default(),
                    family_name: b"Registry".to_vec().try_into().unwrap(),
                    given_name: b"Officer".to_vec().try_into().unwrap(),
                    citizen_sex: identity::CitizenSex::Male,
                    birth_date: 20000101,
                    updated_at: 0,
                },
            );
            publicentity::InstitutionRoleAssignments::<Runtime>::mutate(&federal, &role, |rows| {
                rows.try_push(InstitutionAssignment {
                    cid_number: federal.clone(),
                    person_cid: self.officer_cid.clone(),
                    role_code: role.clone(),
                    term_start: 0,
                    term_end: 0,
                    assignment_source: InstitutionAssignmentSource::Genesis,
                    assignment_source_ref: Default::default(),
                    assignment_status: InstitutionAssignmentStatus::Active,
                })
                .unwrap();
            });
            let ready = IndexProgress::<CidNumber> {
                cursor: None,
                ready: true,
            };
            publicentity::InstitutionNameIndex::<Runtime>::put(&ready);
            sp_io::storage::set(
                &nodedesktop::storage::prefix(b"PrivateEntity", b"InstitutionNameIndex"),
                &ready.encode(),
            );
            for seed in [
                &self.resident.seeds[0],
                &self.citizen.seeds[0],
                &OFFICER_SEED,
            ] {
                runtime::Balances::force_set_balance(
                    runtime::RuntimeOrigin::root(),
                    MultiAddress::Id(account(seed)),
                    1_000_000_000_000,
                )
                .unwrap();
            }
        }

        pub(in crate::guard) fn registrations(&self, genesis_hash: H256) -> [RegistrationCall; 2] {
            let self_cid = cid("anonymous-self-registration-probe", "SFLP");
            let city = genesis::cid::official::city_registry_cid(b"GD001").unwrap();
            let trade = TradeName::unregistered(TradeArea::City, b"GuardSelfRegistration").unwrap();
            let payer = account(&self.resident.seeds[0]);
            let mut registration = RegistrationOf::<Runtime> {
                names: trade
                    .full_names(&self_cid)
                    .unwrap()
                    .map(|name| name.try_into().unwrap()),
                parent_cid: None,
                representative: LegalRepresentative {
                    family_name: Default::default(),
                    given_name: Default::default(),
                    person_cid: self.resident.cid.clone(),
                },
                expires_at: EXPIRES_AT,
                administrators: self.administrators[..2]
                    .iter()
                    .zip(&ADMIN_SEEDS)
                    .map(|(cid, seed)| Administrator {
                        cid: cid.clone(),
                        wallet: account(seed),
                        signature: Default::default(),
                    })
                    .collect::<Vec<_>>()
                    .try_into()
                    .unwrap(),
                recipient: pay_account(city.as_bytes()),
                trade_name: Some(trade),
            };
            let payload = approval_payload(&genesis_hash, &self_cid, &payer, &registration);
            for (index, (admin, seed)) in registration
                .administrators
                .iter_mut()
                .zip(&ADMIN_SEEDS)
                .enumerate()
            {
                admin.signature = sign(seed, &approval_message(&payload, index as u32))
                    .try_into()
                    .unwrap();
            }
            let self_call = call(31, 7, (&self_cid, registration));

            let registry_cid = cid("anonymous-registry-registration-probe", "SFLP");
            let trade =
                TradeName::unregistered(TradeArea::City, b"GuardRegistryRegistration").unwrap();
            let recipient = pay_account(FEDERAL.as_bytes());
            let payer = account(&self.citizen.seeds[0]);
            let officer = account(&OFFICER_SEED);
            let mut registration = NewInstitutionRegistration {
                names: trade.full_names(&registry_cid).unwrap(),
                town_code: Vec::new(),
                parent_cid: None,
                trade_name: Some(trade),
                representative: LegalRepresentative {
                    family_name: Vec::new(),
                    given_name: Vec::new(),
                    person_cid: self.citizen.cid.to_vec(),
                },
                initial: InitialInstitutionRoles {
                    system_administrators: self.administrators[..2]
                        .iter()
                        .map(|cid| cid.to_vec())
                        .collect(),
                    account_administrators: self.administrators[2..]
                        .iter()
                        .map(|cid| cid.to_vec())
                        .collect(),
                    roles: Vec::new(),
                },
                payment: None,
            };
            let role = ROLE_CODE_FEDERAL_REGISTRY_COMMISSIONER;
            let (_, payload) = RegistrationPaymentIntent {
                genesis: genesis_hash.as_ref(),
                registrar_wallet: officer.as_ref(),
                cid: core::str::from_utf8(&registry_cid).unwrap(),
                registrar: FEDERAL,
                role,
                registration: &registration,
                wallet: payer.as_ref(),
                recipient: &recipient,
                private: true,
                expires_at: EXPIRES_AT,
            }
            .payload()
            .unwrap();
            let message =
                genesis::sign::signing_message(genesis::sign::OP_SIGN_ONSTATE_CONFIRM, &payload);
            registration.payment = Some(RegistrationPayment {
                wallet: *payer.as_ref(),
                recipient,
                expires_at: EXPIRES_AT,
                signature: sign(&self.citizen.seeds[0], &message).try_into().unwrap(),
            });
            let registry_call = call(
                31,
                0,
                (&registry_cid, registration, FEDERAL.as_bytes(), role),
            );
            [
                RegistrationCall {
                    cid: self_cid,
                    representative: self.resident.cid.clone(),
                    call: self_call,
                    seed: self.resident.seeds[0],
                },
                RegistrationCall {
                    cid: registry_cid,
                    representative: self.citizen.cid.clone(),
                    call: registry_call,
                    seed: OFFICER_SEED,
                },
            ]
        }
    }

    fn verify_person(
        overlay: &mut OverlayedChanges<BlakeTwo256>,
        person: &Person,
    ) -> Result<(), GuardFailure> {
        let cid = &person.cid;
        let [main, first, second] = person.accounts();
        let active = overlay
            .storage(&identity::CidRegistry::<Runtime>::hashed_key_for(cid))
            .flatten()
            .and_then(|raw| identity::CidRecord::<u32>::decode_all(&mut &raw[..]).ok())
            .is_some_and(|record| {
                record.status == identity::CidRecordStatus::Active && record.revoked_at.is_none()
            });
        let main_matches = overlay
            .storage(&identity::AccountIdByCid::<Runtime>::hashed_key_for(cid))
            .flatten()
            == Some(main.encode().as_slice());
        let backups_match = overlay
            .storage(&identity::BackupAccountsByCid::<Runtime>::hashed_key_for(
                cid,
            ))
            .flatten()
            == Some([&first, &second].encode().as_slice());
        let reverse_matches = [&main, &first, &second].into_iter().all(|wallet| {
            overlay
                .storage(&identity::CidByAccountId::<Runtime>::hashed_key_for(wallet))
                .flatten()
                == Some(cid.encode().as_slice())
        });
        if !(active && main_matches && backups_match && reverse_matches) {
            return Err(GuardFailure::Violation(
                "候选 Runtime 改变匿名 CID 或钱包绑定".into(),
            ));
        }
        check_anonymous_identity(overlay, cid)
    }

    pub(in crate::guard) fn check_anonymous_identity(
        overlay: &mut OverlayedChanges<BlakeTwo256>,
        cid: &CidNumber,
    ) -> Result<(), GuardFailure> {
        let identity_keys = [
            identity::RealNameIdentityByCid::<Runtime>::hashed_key_for(cid),
            identity::VotingIdentityByCid::<Runtime>::hashed_key_for(cid),
            identity::CandidateIdentityByCid::<Runtime>::hashed_key_for(cid),
        ];
        if identity_keys
            .iter()
            .any(|key| overlay.storage(key).flatten().is_some())
        {
            return Err(GuardFailure::Violation(
                "候选 Runtime 强制写入匿名人员的实名、投票或竞选资料".into(),
            ));
        }
        Ok(())
    }

    pub(super) fn check_anonymous_registration(
        executor: &sc_executor::WasmExecutor<sp_io::SubstrateHostFunctions>,
        code: &RuntimeCode<'_>,
        version: &sc_executor::RuntimeVersion,
    ) -> Result<(), GuardFailure> {
        // 隔离内存不读取父块账户，也不提交写入。使用固定测试创世签名域和候选的交易版本。
        let fixture = Fixture::new();
        let genesis = H256::repeat_byte(0xa7);
        let mut ext = BasicExternalities::new_empty();
        ext.execute_with(|| {
            fixture.seed(false);
            frame_system::BlockHash::<Runtime>::insert(0u32, genesis);
            frame_system::LastRuntimeUpgrade::<Runtime>::put(
                frame_system::LastRuntimeUpgradeInfo::from(version.clone()),
            );
        });
        let backend: InMemoryBackend<BlakeTwo256> =
            (ext.into_storages(), version.state_version()).into();
        let mut overlay = OverlayedChanges::default();
        let header = runtime::opaque::Header::new(
            1,
            H256::zero(),
            H256::zero(),
            genesis,
            Default::default(),
        );
        call_candidate(
            &backend,
            &mut overlay,
            executor,
            code,
            genesis,
            "Core_initialize_block",
            &header.encode(),
        )?;

        let apply = |overlay: &mut OverlayedChanges<BlakeTwo256>, label, bytes: Vec<u8>| {
            let result = call_candidate(
                &backend,
                overlay,
                executor,
                code,
                genesis,
                "BlockBuilder_apply_extrinsic",
                &bytes,
            )?;
            match decode_exact::<sp_runtime::ApplyExtrinsicResult>(&result, "匿名保护校验交易回执")
                .map_err(GuardFailure::Violation)?
            {
                Ok(Ok(())) => Ok(()),
                failure => Err(GuardFailure::Violation(format!(
                    "候选 Runtime 不接受无需姓名或实名的{label}（{failure:?}）"
                ))),
            }
        };
        let signed = |call, nonce, seed: &[u8; 32], first| {
            Transaction::build_pq_signed_extrinsic(
                call,
                genesis,
                nonce,
                version.spec_version,
                version.transaction_version,
                seed,
                first,
            )
            .encode()
        };
        let timestamp: runtime::UncheckedExtrinsic =
            sp_runtime::generic::UncheckedExtrinsic::new_bare(RuntimeCall::Timestamp(
                runtime::TimestampCall::set { now: TIMESTAMP },
            ))
            .into();
        apply(&mut overlay, "校验时间戳", timestamp.encode())?;
        for (person, name) in [
            (&fixture.resident, "匿名居民占号"),
            (&fixture.citizen, "匿名公民占号"),
        ] {
            apply(
                &mut overlay,
                name,
                signed(person.occupy_call(genesis), 0, &person.seeds[0], true),
            )?;
            verify_person(&mut overlay, person)?;
        }
        let [self_registration, registry_registration] = fixture.registrations(genesis);
        for (test, nonce, first, name) in [
            (self_registration, 1, false, "私权自主注册"),
            (registry_registration, 0, true, "注册局私权登记"),
        ] {
            apply(
                &mut overlay,
                name,
                signed(test.call, nonce, &test.seed, first),
            )?;
            let key = crate::guard::cid_lifecycle::storage_key::institution(
                crate::guard::cid_lifecycle::Namespace::Private,
                &test.cid,
            );
            let legal = overlay
                .storage(&key)
                .flatten()
                .and_then(|raw| {
                    entitybase::InstitutionInfo::<u32, Vec<u8>, Vec<u8>>::decode_all(&mut &raw[..])
                        .ok()
                })
                .and_then(|record| record.legal_representative);
            if !legal.is_some_and(|legal| {
                legal.person_cid == test.representative.as_slice()
                    && legal.family_name.is_empty()
                    && legal.given_name.is_empty()
            }) {
                return Err(GuardFailure::Violation(format!(
                    "候选 Runtime 改变{name}的无姓名登记结果"
                )));
            }
            verify_person(&mut overlay, &fixture.resident)?;
            verify_person(&mut overlay, &fixture.citizen)?;
            for cid in &fixture.administrators {
                check_anonymous_identity(&mut overlay, cid)?;
            }
        }
        Ok(())
    }
}

fn has_personal_operations(metadata: &RuntimeMetadata) -> bool {
    macro_rules! has_storage {
        ($metadata:expr) => {
            $metadata.pallets.iter().any(|pallet| {
                pallet.name == "Personal"
                    && pallet.storage.as_ref().is_some_and(|storage| {
                        storage.entries.iter().any(|entry| entry.name == "Operations")
                    })
            })
        };
    }
    match metadata {
        RuntimeMetadata::V14(metadata) => has_storage!(metadata),
        RuntimeMetadata::V15(metadata) => has_storage!(metadata),
        RuntimeMetadata::V16(metadata) => has_storage!(metadata),
        _ => false,
    }
}

/// 验证候选 Runtime 的接口与已启用的强制规则。
pub(crate) fn check_candidate_runtime<B>(
    backend: &B,
    parent_hash: sp_core::H256,
    post_delta: &BTreeMap<Vec<u8>, Option<Vec<u8>>>,
    candidate_code: &[u8],
    parent_metadata: Option<&[u8]>,
    check_anonymous_names: bool,
) -> Result<(), GuardFailure>
where
    B: Backend<BlakeTwo256>,
{
    use std::borrow::Cow;
    let mut overlay = OverlayedChanges::<BlakeTwo256>::default();
    for (key, value) in post_delta {
        overlay.set_storage(key.clone(), value.clone());
    }
    let fetcher = sp_core::traits::WrappedRuntimeCode(Cow::Borrowed(candidate_code));
    let runtime_code = sp_core::traits::RuntimeCode {
        code_fetcher: &fetcher,
        heap_pages: None,
        hash: sp_crypto_hashing::blake2_256(candidate_code).to_vec(),
    };
    let executor = sc_executor::WasmExecutor::<sp_io::SubstrateHostFunctions>::default();

    let version_raw = call_candidate(
        backend,
        &mut overlay,
        &executor,
        &runtime_code,
        parent_hash,
        "Core_version",
        &[],
    )?;
    let version: sc_executor::RuntimeVersion = decode_exact(&version_raw, "候选 RuntimeVersion").map_err(GuardFailure::Violation)?;
    let benchmark_api_id =
        <dyn frame_benchmarking::Benchmark<runtime::Block> as sp_api::RuntimeApiInfo>::ID;
    if version
        .apis
        .iter()
        .any(|(api_id, _)| api_id == &benchmark_api_id)
    {
        return Err(GuardFailure::Violation("候选 runtime 暴露 Benchmark runtime API，禁止作为正式 :code".into()));
    }

    let metadata_raw = call_candidate(
        backend,
        &mut overlay,
        &executor,
        &runtime_code,
        parent_hash,
        "Metadata_metadata",
        &[],
    )?;
    let metadata: sp_core::OpaqueMetadata = decode_exact(&metadata_raw, "候选 metadata").map_err(GuardFailure::Violation)?;
    check_exchange_metadata(&metadata).map_err(GuardFailure::Violation)?;
    let parent_execution = parent_metadata.map(|raw| execution_fee_enabled(&nodeclient::codec::decode_runtime_metadata(raw)?)).transpose()?.unwrap_or(false);
    let candidate_metadata = nodeclient::codec::decode_runtime_metadata(&metadata).map_err(GuardFailure::Violation)?;
    let candidate_execution=execution_fee_enabled(&candidate_metadata).map_err(GuardFailure::Violation)?;
    if parent_execution && !candidate_execution {
        return Err(GuardFailure::Violation("普通转账成功收费规则生效后禁止退回外层预扣".into()));
    }
    let parent_enabled = parent_metadata
        .map(|raw| remark_fee_enabled(&nodeclient::codec::decode_runtime_metadata(raw)?, None))
        .transpose()?;
    remark_fee_enabled(
        &candidate_metadata,
        parent_enabled,
    ).map_err(GuardFailure::Violation)?;

    // 节点二进制级死规则:个人多签禁强制公民 CID。候选 runtime 必须暴露 `AdminPolicyApi` / Node binary death rule: Individual multi-signation prohibits forced citizen CID. Candidate runtime must expose `AdminPolicyApi`
    // 且 `personal_multisig_cid_mandated() == false`;返回 true(强制)或缺失该 API(下方 / And `personal_multisig_cid_mandated() == false`; return true (force) or miss the API (below
    // `?` 传播 Err)一律判 KnownBad,防 runtime 升级把个人多签 CID 改成强制或移除守卫。 / `? ` Spread Err) All are known Bad, and the anti-runtime upgrade changes the individual's multi-sign CID to force or remove the guard.
    let cid_mandated_raw = call_candidate(
        backend,
        &mut overlay,
        &executor,
        &runtime_code,
        parent_hash,
        "AdminPolicyApi_personal_multisig_cid_mandated",
        &[],
    )?;
    let cid_mandated: bool = decode_exact(
        &cid_mandated_raw,
        "候选 AdminPolicyApi 个人多签 CID 强制策略",
    ).map_err(GuardFailure::Violation)?;
    if cid_mandated {
        return Err(GuardFailure::Violation("候选 runtime 违规强制个人多签提供公民 CID(禁强制死规则)".into()));
    }

    if let Some(parent_metadata) = parent_metadata {
        let parent = nodeclient::codec::decode_runtime_metadata(parent_metadata)
            .map_err(GuardFailure::Violation)?;
        if !has_personal_operations(&parent) && has_personal_operations(&candidate_metadata) {
            let ready = call_candidate(
                backend, &mut overlay, &executor, &runtime_code, parent_hash,
                "AdminPolicyApi_personal_threshold_migration_ready", &[],
            )?;
            if !decode_exact::<bool>(&ready, "个人多签迁移门禁").map_err(GuardFailure::Violation)? {
                return Err(GuardFailure::Violation("旧个人多签状态尚不能完整迁移".into()));
            }
        }
    }

    if check_anonymous_names {
        anonymous_probe::check_anonymous_registration(&executor, &runtime_code, &version)?;
    }
    Ok(())
}

pub mod storage_key {
    use super::*;
    use crate::guard::runtime_policy::OFFBANK_MAX_RATE;
    use crate::guard::runtime_policy::OFFBANK_PALLET;
    use crate::guard::runtime_policy::OFFBANK_RATE;
    use crate::guard::runtime_policy::OFFBANK_RATE_PROPOSED;
    use crate::guard::runtime_policy::SYSTEM_EVENTS;
    use sp_crypto_hashing::blake2_128;
    use sp_crypto_hashing::twox_128;

    fn prefix(item: &[u8]) -> Vec<u8> {
        prefix_in(OFFBANK_PALLET, item)
    }

    pub(super) fn prefix_in(pallet: &[u8], item: &[u8]) -> Vec<u8> {
        [twox_128(pallet), twox_128(item)].concat()
    }

    pub fn events() -> Vec<u8> {
        [twox_128(b"System"), twox_128(SYSTEM_EVENTS)].concat()
    }

    pub fn rate_prefix() -> Vec<u8> {
        prefix(OFFBANK_RATE)
    }

    pub fn proposed_prefix() -> Vec<u8> {
        prefix(OFFBANK_RATE_PROPOSED)
    }

    pub fn max_rate() -> Vec<u8> {
        prefix(OFFBANK_MAX_RATE)
    }

    pub fn rate(offbank_cid: &[u8]) -> Vec<u8> {
        rate_in(OFFBANK_PALLET, offbank_cid)
    }

    pub(super) fn rate_in(pallet: &[u8], offbank_cid: &[u8]) -> Vec<u8> {
        // CID键使用所属块storage前缀及原BoundedVec SCALE。 / The CID key uses the block storage prefix and the original BoundedVec SCALE.
        let encoded = offbank_cid.to_vec().encode();
        [
            prefix_in(pallet, OFFBANK_RATE),
            blake2_128(&encoded).to_vec(),
            encoded,
        ]
        .concat()
    }

    pub fn relevant_prefixes() -> [Vec<u8>; 2] {
        [rate_prefix(), proposed_prefix()]
    }

    pub fn is_relevant(key: &[u8]) -> bool {
        key == max_rate()
            || relevant_prefixes()
                .iter()
                .any(|prefix| key.starts_with(prefix))
    }
}
#[cfg(test)]
#[path = "../tests/policy.rs"]
mod tests;


/// 由父metadata解释收费时点；缺失仅对应部署前的历史规则。 / The charging point is explained by the parent metadata; the missing only corresponds to the historical rules before deployment.
fn execution_fee_enabled(metadata: &RuntimeMetadata) -> Result<bool, String> {
    macro_rules! find { ($m:expr) => { $m.pallets.iter().filter(|p| matches!(p.name.as_str(), "Onchain" | "OnchainTransaction")).flat_map(|p| p.constants.iter()).filter(|c| c.name == "TransferFeeTiming").map(|c| c.value.as_slice()).collect::<Vec<_>>() }; }
    let values = match metadata { RuntimeMetadata::V14(m) => find!(m), RuntimeMetadata::V15(m) => find!(m), RuntimeMetadata::V16(m) => find!(m), _ => return Err("费用metadata版本非法".into()) };
    match values.as_slice() {
        [] => Ok(false),
        [raw] if decode_exact::<genesis::core_const::FeeTiming>(raw, "转账收费时点")? == genesis::core_const::FeeTiming::Execution => Ok(true),
        _ => Err("普通转账收费时点重复或非法".into()),
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct TransferSpec { to: [u8; 32], amount: u128, remark: Vec<u8> }

fn call_parts(call: &Value<()>) -> Result<(&str, &str, &Composite<()>), String> {
    let (pallet, fields) = variant(call).ok_or("调用类型非法")?;
    let (name, fields) = variant(only_field(fields).ok_or("调用包装非法")?).ok_or("调用类型非法")?;
    Ok((pallet, name, fields))
}
fn spec(fields: &Composite<()>) -> Result<TransferSpec, String> {
    Ok(TransferSpec {
        to: bytes(composite_field(fields, "beneficiary_account_id").ok_or("转账缺少收款人")?).and_then(|v| v.try_into().ok()).ok_or("收款账户非法")?,
        amount: integer(composite_field(fields, "amount").ok_or("转账缺少金额")?).ok_or("金额非法")?,
        remark: bytes(composite_field(fields, "remark").ok_or("转账缺少备注")?).ok_or("备注非法")?,
    })
}
fn transfer_rule(call: &Value<()>, payer: Option<[u8; 32]>) -> Result<Option<ProtectedFee>, String> {
    let (pallet, name, fields) = call_parts(call)?;
    if pallet == "Onchain" && name == "transfer_with_remark" {
        return Ok(Some(ProtectedFee::Transfers { payer: payer.ok_or("缺少签名付款人")?, mode: "transfer".into(), items: vec![spec(fields)?] }));
    }
    if pallet != "Utility" { return Ok(None); }
    if !matches!(name, "batch" | "batch_all" | "force_batch") { return Err("禁止其它Utility入口".into()); }
    let calls = composite_field(fields, "calls").ok_or("缺少批次清单")?;
    let ValueDef::Composite(Composite::Unnamed(calls)) = &calls.value else { return Err("批次清单类型非法".into()); };
    if calls.is_empty() || calls.len() > runtime::configs::batch_calls_limit() as usize { return Err("批次数量非法".into()); }
    let items = calls.iter().map(|call| {
        let (p, n, f) = call_parts(call)?;
        if p != "Onchain" || n != "transfer_with_remark" { return Err("批次包含非普通转账或嵌套".into()); }
        spec(f)
    }).collect::<Result<Vec<_>, String>>()?;
    Ok(Some(ProtectedFee::Transfers { payer: payer.ok_or("批次缺少签名付款人")?, mode: name.into(), items }))
}

type Record = (Option<u32>, String, String, Composite<()>);
fn records(raw: &[u8], metadata: &[u8]) -> Result<Vec<Record>, String> {
    let (types, ty) = event_storage_type(metadata)?;
    let mut input = raw;
    let value = scale_value::scale::decode_as_type(&mut input, ty, &types).map_err(|e| format!("父Runtime事件解码失败: {e}"))?.remove_context();
    if !input.is_empty() { return Err("事件尾随字节".into()); }
    let ValueDef::Composite(Composite::Unnamed(values)) = value.value else { return Err("事件列表非法".into()); };
    values.iter().map(|v| {
        let phase = named_field(v, "phase").and_then(variant).ok_or("事件phase非法")?;
        let index = match phase { ("ApplyExtrinsic", f) => Some(only_field(f).and_then(integer).and_then(|n| u32::try_from(n).ok()).ok_or("事件索引非法")?), ("Initialization" | "Finalization", f) if f.is_empty() => None, _ => return Err("事件phase非法".into()) };
        let (p, f) = named_field(v, "event").and_then(variant).ok_or("事件类型非法")?;
        let (n, f) = only_field(f).and_then(variant).ok_or("事件包装非法")?;
        Ok((index, p.into(), n.into(), f.clone()))
    }).collect()
}

/// 维护备注和转账查询共用按执行父metadata解码的成功判定。 / Maintenance notes and transfer query sharing according to the successful decoding of the parent metadata.
pub fn extrinsic_succeeded(raw: &[u8], metadata: &[u8], index: u32) -> Result<(), String> {
    if result_flag(&records(raw,metadata)?,index)? {Ok(())} else {Err("交易执行失败".into())}
}
fn result_flag(values:&[Record],index:u32)->Result<bool,String>{
    let result=values.iter().filter(|(i,p,n,_)|*i==Some(index)&&p=="System"&&matches!(n.as_str(),"ExtrinsicSuccess"|"ExtrinsicFailed")).map(|(_,_,n,_)|n.as_str()).collect::<Vec<_>>();
    match result.as_slice(){["ExtrinsicSuccess"]=>Ok(true),["ExtrinsicFailed"]=>Ok(false),_=>Err("交易没有唯一执行结果".into())}
}

/// 只读结果，不持有Credit，不做事后退款。 / Read-only outcome data: it owns no Credit and performs no post-execution refunds.
pub struct TransferOutcome { pub state: &'static str, pub fees: Vec<u128>, pub items: Vec<&'static str>, pub error: Option<String> }

fn inspect_transfers(payer: [u8; 32], mode: &str, items: &[TransferSpec], values: &[Record], index: u32) -> Result<TransferOutcome, String> {
    let events = values.iter().filter(|e| e.0 == Some(index)).collect::<Vec<_>>();
    let results = events.iter().filter(|e| e.1 == "System" && matches!(e.2.as_str(), "ExtrinsicSuccess" | "ExtrinsicFailed")).collect::<Vec<_>>();
    if results.len() != 1 { return Err("缺少唯一外层结果".into()); }
    let failed = results[0].2 == "ExtrinsicFailed";
    let burn_count=events.iter().filter(|e| e.1=="Onchain" && e.2=="FeeShareBurnt").count();
    let mut segment=(0usize,0usize,0usize);
    let mut paid = Vec::new(); let mut principals = Vec::new(); let mut status = Vec::new(); let mut terminal = Vec::new();
    for e in &events {
        let f = &e.3;
        match (e.1.as_str(), e.2.as_str()) {
            ("Onchain", "FeeShareBurnt") => {segment.2+=1;},
            ("Onchain", "FeePaid") => {
                if !exact_fields(f,&["account_id","fee"]){return Err("手续费事件字段非法".into());}
                segment.0+=1;
                let account = composite_field(f,"account_id").and_then(bytes).ok_or("手续费付款账户非法")?;
                if account.as_slice() != payer { return Err("错误的手续费付款人".into()); }
                paid.push(composite_field(f,"fee").and_then(integer).ok_or("费用金额非法")?);
            },
            ("Onchain", "TransferWithRemark") => {
                if !exact_fields(f,&["from_account_id","beneficiary_account_id","amount","remark"]){return Err("本金事件字段非法".into());}
                segment.1+=1;
                if composite_field(f,"from_account_id").and_then(bytes).as_deref() != Some(payer.as_slice()) { return Err("本金付款人错误".into()); }
                principals.push(spec(f)?);
            },
            ("Utility", "ItemCompleted") => {if !f.is_empty()||segment.0!=1||segment.1!=1 {return Err("成功项缺少唯一的本金或费用事件".into());} segment=(0,0,0);status.push("success");},
            ("Utility", "ItemFailed") => {if !exact_fields(f,&["error"])||segment!=(0,0,0){return Err("失败项仍留下本金、收费或分账".into());}status.push("failed");},
            ("Utility", "BatchInterrupted") => {
                if !exact_fields(f,&["index","error"])||segment!=(0,0,0){return Err("中断项仍留下本金、收费或分账".into());}
                if composite_field(f,"index").and_then(integer) != Some(status.len() as u128) { return Err("批次中断索引错误".into()); }
                status.push("failed"); terminal.push("BatchInterrupted");
            },
            ("Utility", "BatchCompleted" | "BatchCompletedWithErrors") => terminal.push(e.2.as_str()),
            _ => {},
        }
    }
    if failed {
        if burn_count!=0 || !paid.is_empty() || !principals.is_empty() || !status.is_empty() || !terminal.is_empty() { return Err("失败或整组回滚仍留下本金或收费".into()); }
        return Ok(TransferOutcome { state: if mode == "batch_all" { "rolled_back" } else { "failed" }, fees: vec![0;items.len()], items: vec![if mode == "batch_all" { "rolled_back" } else { "failed" };items.len()], error: Some(format!("{:?}",results[0].3)) });
    }
    if mode!="transfer"&&segment!=(0,0,0){return Err("批次终态后残留未归属业务事件".into());}
    if mode == "transfer" {
        if !status.is_empty() || !terminal.is_empty() { return Err("单笔包含批次事件".into()); } status.push("success");
    } else {
        if mode == "batch" && terminal == ["BatchInterrupted"] { status.resize(items.len(), "not_executed"); }
        else if status.len() != items.len() || terminal.len() != 1 || terminal[0] != (if status.contains(&"failed") { "BatchCompletedWithErrors" } else { "BatchCompleted" }) { return Err("批次终态与逐项结果不符".into()); }
        if mode == "batch_all" && status.iter().any(|s| *s != "success") { return Err("原子批次出现部分成功".into()); }
        if mode == "batch" && terminal != ["BatchInterrupted"] && status.contains(&"failed") { return Err("batch失败后仍继续".into()); }
    }
    if status.len() != items.len() { return Err("子项数量不符".into()); }
    let expected = items.iter().zip(&status).filter(|(_,s)| **s == "success").map(|(i,_)| i.clone()).collect::<Vec<_>>();
    let fees = expected.iter().map(|i| genesis::core_const::calculate_transfer_fee(i.amount,!i.remark.is_empty())).collect::<Vec<_>>();
    if (fees.is_empty() && burn_count!=0) || principals != expected || paid != fees { return Err("成功项本金或逐笔手续费缺失、重复或不符".into()); }
    let all_fees = items.iter().zip(&status).map(|(i,s)| if *s == "success" { genesis::core_const::calculate_transfer_fee(i.amount,!i.remark.is_empty()) } else {0}).collect();
    Ok(TransferOutcome { state: if status.iter().all(|s| *s == "success") {"success"} else if status.contains(&"success") {"partial"} else {"failed"}, fees: all_fees, items: status, error: None })
}

/// 本地只读RPC复用与永久守卫相同的解析和金额校验。 / Local read-only RPC reuses the same analysis and amount verification as permanent guard.
pub fn transfer_outcome(opaque: &sp_runtime::OpaqueExtrinsic, raw: &[u8], metadata: &[u8], index: u32) -> Result<TransferOutcome, String> {
    let schema = ExtrinsicSchema::new(metadata)?;
    let values = records(raw,metadata)?;
    match schema.fee(opaque)?.ok_or("不是普通转账")? {
        ProtectedFee::Transfers { payer, mode, items } => inspect_transfers(payer,&mode,&items,&values,index),
        rule @ ProtectedFee::Onchain { .. } => {
            let (payer,fee) = expected_fee(rule);
            let paid = decode_events(&|key| (key == storage_key::events()).then(||raw.to_vec()),metadata)?;
            let matching = paid.iter().filter(|e| matches!(e,FeeEvent::Paid{extrinsic:Some(i),..} if *i == index)).collect::<Vec<_>>();
            if matching.len() != 1 || !matches!(matching[0],FeeEvent::Paid{account_id,fee:f,..} if *account_id==payer && *f==fee) { return Err("历史单笔收费不符".into()); }
            let success=result_flag(&values,index)?;
            Ok(TransferOutcome { state:if success {"success"} else {"failed"},fees:vec![fee],items:vec![if success {"success"} else {"failed"}],error:None })
        },
        _ => Err("不是普通转账".into()),
    }
}

/// UI按真实父Runtime能力启用批量入口，部署前普通单笔继续遵守旧费用规则。 / UI enables batch entrance according to the real parent Runtime ability, and ordinary single orders continue to abide by the old fee rules before deployment.
pub fn transfer_policy(raw: &[u8]) -> Result<(bool,bool),String> {
    let metadata=nodeclient::codec::decode_runtime_metadata(raw)?;
    let execution=execution_fee_enabled(&metadata)?;
    let utility=match &metadata {RuntimeMetadata::V14(m)=>m.pallets.iter().any(|p|p.name=="Utility"&&p.index==27),RuntimeMetadata::V15(m)=>m.pallets.iter().any(|p|p.name=="Utility"&&p.index==27),RuntimeMetadata::V16(m)=>m.pallets.iter().any(|p|p.name=="Utility"&&p.index==27),_=>false};
    Ok((execution,execution&&utility))
}
