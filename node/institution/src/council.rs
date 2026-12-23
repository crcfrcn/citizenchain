//! 装配机构治理概览、岗位与账户余额的桌面命令响应。 / Overview of the governance of the assembly institution, the desktop command response of the position and account balance.

#![allow(clippy::too_many_arguments)]
use crate::registry::InstitutionRef;
use serde::Serialize;
use tauri::AppHandle;

fn internal_threshold(org_type: InstitutionType) -> u32 {
    // 阈值单一真源 = genesis::core_const，桌面端不再硬编码。 / Threshleshle true source = genesis::core_const, and the desktop is no longer hard-coded.
    use genesis::core_const::{
        NRC_INTERNAL_THRESHOLD, PRB_INTERNAL_THRESHOLD, PRC_INTERNAL_THRESHOLD,
    };
    match org_type {
        crate::council::InstitutionType::Nrc => NRC_INTERNAL_THRESHOLD,
        crate::council::InstitutionType::Prc => PRC_INTERNAL_THRESHOLD,
        crate::council::InstitutionType::Prb => PRB_INTERNAL_THRESHOLD,
    }
}

fn joint_vote_weight(org_type: InstitutionType) -> u32 {
    // 联合投票票数单一真源 = genesis::core_const。 / Joint vote number single true source = genesis::core_const.
    use genesis::core_const::{
        NRC_JOINT_VOTE_WEIGHT, PRB_JOINT_VOTE_WEIGHT, PRC_JOINT_VOTE_WEIGHT,
    };
    match org_type {
        crate::council::InstitutionType::Nrc => NRC_JOINT_VOTE_WEIGHT,
        crate::council::InstitutionType::Prc => PRC_JOINT_VOTE_WEIGHT,
        crate::council::InstitutionType::Prb => PRB_JOINT_VOTE_WEIGHT,
    }
}

#[derive(Clone, Default)]
pub(crate) struct InstitutionBalances {
    balance_fen: Option<String>,
    staking_balance_fen: Option<String>,
    pay_balance_fen: Option<String>,
    cb_pay_fen: Option<String>,
    nrc_pay_fen: Option<String>,
    fund_balance_fen: Option<String>,
    he_balance_fen: Option<String>,
}

struct ChainQueryContext {
    running: bool,
    block_hash: Option<String>,
    warnings: Vec<String>,
}

fn join_warnings(warnings: Vec<String>) -> Option<String> {
    if warnings.is_empty() {
        None
    } else {
        Some(warnings.join("；"))
    }
}

fn build_chain_query_context(app: &AppHandle) -> Result<ChainQueryContext, String> {
    let status = nodecontrol::identity::current_status(app)?;
    if !status.running {
        return Ok(ChainQueryContext {
            running: false,
            block_hash: None,
            warnings: vec!["节点未运行，无法查询链上数据".to_string()],
        });
    }

    let mut warnings = Vec::new();
    let block_hash = match nodeclient::query::fetch_finalized_head() {
        Ok(hash) => Some(hash),
        Err(e) => {
            warnings.push(format!("查询最新区块失败: {e}"));
            None
        }
    };
    Ok(ChainQueryContext {
        running: true,
        block_hash,
        warnings,
    })
}

fn load_balance_at_block(
    account_id: &str,
    block_hash: Option<&str>,
    label: &str,
    warnings: &mut Vec<String>,
) -> Option<String> {
    let hash = block_hash?;

    match crate::balance::fetch_balance_at(account_id, Some(hash)) {
        Ok(balance) => balance.map(|value| value.to_string()),
        Err(e) => {
            warnings.push(format!("查询{label}失败: {e}"));
            None
        }
    }
}

fn collect_roles(
    cid: &str,
    at: Option<&str>,
    warnings: &mut Vec<String>,
) -> Vec<crate::roles::InstitutionRoleInfo> {
    let Some(at) = at else { return Vec::new() };
    match crate::storage::display_roles(cid, at) {
        Ok(Some(state)) => state.roles,
        Ok(None) => {
            warnings.push("机构实体缺失".into());
            Vec::new()
        }
        Err(e) => {
            warnings.push(format!("岗位任职读取失败:{e}"));
            Vec::new()
        }
    }
}

// 详情与余额监听共享已确认余额；失败时把告警交给界面，下一次仍允许重试。
fn collect_institution_balances(
    entry: InstitutionRef, block_hash: Option<&str>, warnings: &mut Vec<String>,
) -> InstitutionBalances {
    static CACHE: crate::storage::DisplayCache<InstitutionBalances> =
        std::sync::Mutex::new(std::collections::BTreeMap::new());
    let Some(at) = block_hash else { return InstitutionBalances::default() };
    let mut partial = InstitutionBalances::default();
    crate::storage::read_snapshot(&CACHE, entry.cid_number(), at, || {
        let mut errors = Vec::new();
        partial = read_balances(entry, Some(at), &mut errors);
        if errors.is_empty() { Ok(partial.clone()) } else { Err(errors.join("；")) }
    }).unwrap_or_else(|error| { warnings.push(error); partial })
}

fn read_balances(
    entry: InstitutionRef,
    block_hash: Option<&str>,
    warnings: &mut Vec<String>,
) -> InstitutionBalances {
    let main_account_id = entry.main_account_id();
    let mut balances = InstitutionBalances {
        balance_fen: load_balance_at_block(&main_account_id, block_hash, "主账户余额", warnings),
        ..crate::council::InstitutionBalances::default()
    };

    match entry {
        crate::registry::InstitutionRef::Nrc(_) => {
            let pay_account_id = entry.pay_account_id();
            balances.nrc_pay_fen =
                load_balance_at_block(&pay_account_id, block_hash, "公民付账户余额", warnings);
            if let Some(account_id) = entry.fund_account_id() {
                balances.fund_balance_fen =
                    load_balance_at_block(&account_id, block_hash, "安全基金账户余额", warnings);
            } else {
                warnings.push("国家储委会安全基金账户 AccountId 缺失".to_string());
            }
            if let Some(account_id) = entry.he_account_id() {
                balances.he_balance_fen =
                    load_balance_at_block(&account_id, block_hash, "两和基金账户余额", warnings);
            }
        }
        crate::registry::InstitutionRef::Prc(_) => {
            let pay_account_id = entry.pay_account_id();
            balances.cb_pay_fen =
                load_balance_at_block(&pay_account_id, block_hash, "公民付账户余额", warnings);
        }
        crate::registry::InstitutionRef::Prb(_) => {
            let Some(stake_account_id) = entry.stake_account_id() else {
                warnings.push("省储行永久质押账户 AccountId 缺失".to_string());
                return balances;
            };
            let pay_account_id = entry.pay_account_id();
            balances.staking_balance_fen =
                load_balance_at_block(&stake_account_id, block_hash, "永久质押账户余额", warnings);
            balances.pay_balance_fen =
                load_balance_at_block(&pay_account_id, block_hash, "公民付账户余额", warnings);
        }
    }

    balances
}

fn build_institution_detail_sync(
    app: &AppHandle,
    cid_number: &str,
) -> Result<InstitutionDetail, String> {
    let entry = crate::registry::find_institution(cid_number)
        .ok_or_else(|| format!("未知的机构 cidNumber: {cid_number}"))?;
    let org_type = entry.org_type();
    let mut context = build_chain_query_context(app)?;
    let roles = if context.running {
        collect_roles(
            cid_number,
            context.block_hash.as_deref(),
            &mut context.warnings,
        )
    } else {
        Vec::new()
    };
    let balances =
        collect_institution_balances(entry, context.block_hash.as_deref(), &mut context.warnings);
    let (stake_account_id, pay_account_id, cb_account_id, nrc_account_id, fund_account_id) =
        match entry {
            crate::registry::InstitutionRef::Nrc(_) => (
                None,
                None,
                None,
                Some(entry.pay_account_id()),
                entry.fund_account_id(),
            ),
            crate::registry::InstitutionRef::Prc(_) => {
                (None, None, Some(entry.pay_account_id()), None, None)
            }
            crate::registry::InstitutionRef::Prb(_) => (
                entry.stake_account_id(),
                Some(entry.pay_account_id()),
                None,
                None,
                None,
            ),
        };

    Ok(InstitutionDetail {
        full_name: entry.full_name().to_string(),
        short_name: entry.short_name().to_string(),
        full_name_zh: entry.full_name_zh().to_string(),
        short_name_zh: entry.short_name_zh().to_string(),
        full_name_en: entry.full_name_en().to_string(),
        short_name_en: entry.short_name_en().to_string(),
        cid_number: cid_number.to_string(),
        org_type: org_type as u8,
        org_type_label: org_type.label().to_string(),
        main_account_id: entry.main_account_id(),
        balance_fen: balances.balance_fen,
        roles,
        internal_threshold: internal_threshold(org_type),
        joint_vote_weight: joint_vote_weight(org_type),
        stake_account_id,
        staking_balance_fen: balances.staking_balance_fen,
        pay_account_id,
        pay_balance_fen: balances.pay_balance_fen,
        cb_account_id,
        cb_pay_fen: balances.cb_pay_fen,
        nrc_account_id,
        nrc_pay_fen: balances.nrc_pay_fen,
        fund_account_id,
        fund_balance_fen: balances.fund_balance_fen,
        he_account_id: entry.he_account_id(),
        he_balance_fen: balances.he_balance_fen,
        warning: join_warnings(context.warnings),
    })
}

pub(crate) fn build_institution_balance_update_sync(
    app: &AppHandle,
    cid_number: &str,
) -> Result<InstitutionBalanceUpdate, String> {
    let entry = crate::registry::find_institution(cid_number)
        .ok_or_else(|| format!("未知的机构 cidNumber: {cid_number}"))?;
    let mut context = build_chain_query_context(app)?;
    let balances =
        collect_institution_balances(entry, context.block_hash.as_deref(), &mut context.warnings);

    Ok(InstitutionBalanceUpdate {
        cid_number: cid_number.to_string(),
        balance_fen: balances.balance_fen,
        staking_balance_fen: balances.staking_balance_fen,
        pay_balance_fen: balances.pay_balance_fen,
        cb_pay_fen: balances.cb_pay_fen,
        nrc_pay_fen: balances.nrc_pay_fen,
        fund_balance_fen: balances.fund_balance_fen,
        he_balance_fen: balances.he_balance_fen,
        warning: join_warnings(context.warnings),
    })
}

/// 获取治理首页机构分类列表（直接读取 runtime 常量，不依赖节点运行）。 / Obtain the classification list of governance home page institutions (directly read the runtime constant, do not rely on node operation).
#[tauri::command]
pub async fn get_governance_overview() -> Result<GovernanceOverview, String> {
    Ok(crate::registry::governance_overview())
}

/// 获取指定机构的详细信息（地址来自 runtime 常量，金额来自链上 finalized 快照）。 / Get the detailed information of the designated institution (the address comes from the runtime constant, and the amount comes from the finalized snapshot on the chain).
#[tauri::command]
pub async fn get_institution_detail(
    app: AppHandle,
    cid_number: String,
) -> Result<InstitutionDetail, String> {
    tauri::async_runtime::spawn_blocking(move || build_institution_detail_sync(&app, &cid_number))
        .await
        .map_err(|e| format!("institution detail task failed: {e}"))?
}

/// 机构类型枚举，数值与链上 `org` 编码一致。 / The institutional type is enumerated, and the value is consistent with the `org` code on the chain.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum InstitutionType {
    /// 国家储委会 National Reserve Committee / National Reserve Committee
    Nrc = 0,
    /// 省储委会 Provincial Reserve Committee / Provincial Reserve Committee
    Prc = 1,
    /// 省储行 Provincial Reserve Bank / Provincial Reserve Bank Provincial Reserve Bank
    Prb = 2,
}

impl InstitutionType {
    pub fn label(&self) -> &'static str {
        match self {
            crate::council::InstitutionType::Nrc => "国家储委会",
            crate::council::InstitutionType::Prc => "省储委会",
            crate::council::InstitutionType::Prb => "省储行",
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstitutionDetail {
    /// 机构本国语言全称,字段唯一对齐 runtime/CID 的 `full_name`。 / The native full name of the institution, the field is uniquely aligned with runtime/CID `full_name`.
    pub full_name: String,
    /// 机构本国语言简称,字段唯一对齐 runtime/CID 的 `short_name`。 / The native short name of the institution is `short_name` uniquely aligned with runtime/CID in the field.
    pub short_name: String,
    pub full_name_zh: String,
    pub short_name_zh: String,
    /// 机构英文全称,读取当前固定 runtime/CID 接口 `full_name_en`。 / The full English name of the institution, read the current fixed runtime/CID interface `full_name_en`.
    pub full_name_en: String,
    /// 机构英文简称,读取当前固定 runtime/CID 接口 `short_name_en`。 / The English abbreviation of the institution reads the current fixed runtime/CID interface `short_name_en`.
    pub short_name_en: String,
    /// 链上身份标识。 / Identity on the chain.
    pub cid_number: String,
    /// 机构类型：0=NRC, 1=PRC, 2=PRB。 / Institution type: 0=NRC, 1=PRC, 2=PRB.
    pub org_type: u8,
    /// 机构类型显示标签。 / The type of institution displays the label.
    pub org_type_label: String,
    /// 主账户 ID，固定为小写 `0x` + 64 位十六进制。 / Main account ID, fixed as lowercase `0x` + 64-bit hexadecimal.
    pub main_account_id: String,
    /// 主账户链上余额（分），节点未运行时为 null。 / Main account on-chain balance (points), null when the node is not running.
    pub balance_fen: Option<String>,
    pub roles: Vec<crate::roles::InstitutionRoleInfo>,
    /// 内部投票通过阈值。 / Internal vote to pass the threshold.
    pub internal_threshold: u32,
    /// 联合投票权重。 / Joint voting weight.
    pub joint_vote_weight: u32,
    /// 永久质押账户 AccountId hex（仅 PRB）。 / Permanent staking account AccountId hex (PRB only).
    pub stake_account_id: Option<String>,
    /// 永久质押账户余额（分，仅 PRB）。 / Permanent staking account balance (points, PRB only).
    pub staking_balance_fen: Option<String>,
    /// 公民付账户 AccountId hex（仅 PRB）。 / Citizen Pay account AccountId hex (PRB only).
    pub pay_account_id: Option<String>,
    /// 公民付账户余额（分，仅 PRB）。 / Citizen Pay account balance (points, PRB only).
    pub pay_balance_fen: Option<String>,
    /// 储委会公民付账户 AccountId hex（省储委会，仅 PRC）。 / Reserve Committee Citizen Pay account AccountId hex (Provincial Reserve Committee, PRC only).
    pub cb_account_id: Option<String>,
    /// 储委会公民付账户余额（分，仅 PRC）。 / Reserve committee Citizen Pay account balance (points, PRC only).
    pub cb_pay_fen: Option<String>,
    /// 国家储委会公民付账户 AccountId hex（仅 NRC）。 / National Reserve Committee Citizen Pay account AccountId hex (NRC only).
    pub nrc_account_id: Option<String>,
    /// 国家储委会公民付账户余额（分，仅 NRC）。 / The balance of the Citizen Pay account of the National Reserve Board (points, NRC only).
    pub nrc_pay_fen: Option<String>,
    /// 国家储委会安全基金账户 AccountId hex（仅 NRC）。 / National Reserve Commission safety fund account AccountId hex (NRC only).
    pub fund_account_id: Option<String>,
    /// 国家储委会安全基金账户余额（分，仅 NRC）。 / National Reserve Committee safety fund account balance (points, NRC only).
    pub fund_balance_fen: Option<String>,
    /// 国家储委会两和基金账户 AccountId hex（仅 NRC）。 / AccountId hex for the National Reserve Committee Reconciliation Fund account (NRC only).
    pub he_account_id: Option<String>,
    /// 国家储委会两和基金账户余额（分，仅 NRC）。 / National Reserve Committee Reconciliation Fund account balance, in fen (NRC only).
    pub he_balance_fen: Option<String>,
    /// 告警信息。 / Alarm information.
    pub warning: Option<String>,
}

/// 治理详情页余额更新事件，仅覆盖链上金额和告警，不改页面结构。 / The balance update event on the governance details page only covers the amount and alarm on the chain, and does not change the page structure.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstitutionBalanceUpdate {
    /// 链上身份标识，用于前端过滤当前页面事件。 / On-chain identification is used to filter current page events at the front end.
    pub cid_number: String,
    /// 主账户链上余额（分）。 / Main account on-chain balance (points).
    pub balance_fen: Option<String>,
    /// 永久质押账户链上余额（分，仅 PRB）。 / Permanent staking account on-chain balance (points, PRB only).
    pub staking_balance_fen: Option<String>,
    /// 公民付账户链上余额（分，仅 PRB）。 / Citizen Pay account on-chain balance (points, PRB only).
    pub pay_balance_fen: Option<String>,
    /// 省储委会公民付账户链上余额（分，仅 PRC）。 / Provincial Reserve Committee Citizen Pay account on-chain balance (points, PRC only).
    pub cb_pay_fen: Option<String>,
    /// 国家储委会公民付账户链上余额（分，仅 NRC）。 / National Reserve Committee Citizen Pay account on-chain balance (points, NRC only).
    pub nrc_pay_fen: Option<String>,
    /// 国家储委会安全基金账户链上余额（分，仅 NRC）。 / Balance on the chain of the safety fund account of the National Reserve Commission (points, NRC only).
    pub fund_balance_fen: Option<String>,
    /// 国家储委会两和基金账户余额（分，仅 NRC）。 / National Reserve Committee Reconciliation Fund account balance, in fen (NRC only).
    pub he_balance_fen: Option<String>,
    /// 链上查询告警。 / On-chain query alarm.
    pub warning: Option<String>,
}

/// 机构列表项，用于治理首页机构列表。 / The list of institutions is used to govern the list of institutions on the home page.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstitutionListItem {
    /// 机构本国语言全称,字段唯一对齐 runtime/CID 的 `full_name`。 / The native full name of the institution, the field is uniquely aligned with runtime/CID `full_name`.
    pub full_name: String,
    /// 机构本国语言简称,字段唯一对齐 runtime/CID 的 `short_name`。 / The native short name of the institution is `short_name` uniquely aligned with runtime/CID in the field.
    pub short_name: String,
    pub full_name_zh: String,
    pub short_name_zh: String,
    /// 机构英文全称,读取当前固定 runtime/CID 接口 `full_name_en`。 / The full English name of the institution, read the current fixed runtime/CID interface `full_name_en`.
    pub full_name_en: String,
    /// 机构英文简称,读取当前固定 runtime/CID 接口 `short_name_en`。 / The English abbreviation of the institution reads the current fixed runtime/CID interface `short_name_en`.
    pub short_name_en: String,
    pub cid_number: String,
    pub org_type: u8,
    pub org_type_label: String,
    /// 主账户 ID，固定为小写 `0x` + 64 位十六进制。 / Main account ID, fixed as lowercase `0x` + 64-bit hexadecimal.
    pub main_account_id: String,
}

/// 治理首页聚合数据。 / Manage the aggregate data of the home page.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GovernanceOverview {
    /// 国家储委会列表。 / List of the National Reserve Committee.
    pub national_councils: Vec<InstitutionListItem>,
    /// 省储委会列表。 / List of provincial reserve committees.
    pub provincial_councils: Vec<InstitutionListItem>,
    /// 省储行列表。 / List of Provincial Reserve Bank.
    pub provincial_banks: Vec<InstitutionListItem>,
    pub warning: Option<String>,
}
