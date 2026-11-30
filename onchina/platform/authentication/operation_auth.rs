//! 定义读取、本地写入和链上写入的认证等级及动作角色约束。 / Define authentication tiers and action-role constraints for reads, local writes, and on-chain writes.

#![allow(clippy::result_large_err)]

use axum::http::StatusCode;
use serde::{Deserialize, Serialize};

use crate::api_error;
use crate::authentication::login::AdminAuthContext;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum AdminOperationAuth {
    /// 只读查询:仅需有效会话(会话已是链上已证管理员)。写动作不属此档。 / Read-only query: only a valid session is required (the session is already a certified administrator on the chain). Writing actions does not belong to this file.
    Session,
    /// 本地写:会话 + WebAuthn passkey 断言;只改 onchina 本地库、不产生 extrinsic。 / Local write: session + WebAuthn passkey assertions; only change onchina local library, do not generate extrinsic.
    Passkey,
    /// 链上写:会话 + passkey + 冷钱包对真实链载荷签名(signer ∈ 本机构链上 Active 集合)。 / On-chain writes require a session, a passkey, and a cold-wallet signature over the actual chain payload; the signer must belong to this institution's on-chain Active set.
    PasskeyColdSign,
}

/// 管理端动作类型(Tier 中性命名,决策②)。 / Management-end action type (Tier neutral naming, decision-making 2).
///
/// 注册局动作按分层命名——Governing = Tier1 创世注册局自身(本期 = 联邦注册局), / The actions of the registry are named hierarchically - Governance = Tier1 Genesis Registry itself (this issue = Federal Registry),
/// Subordinate = 其供给的 Tier2 下级注册局(本期 = 市注册局)。命名与具体机构码解耦, / Subordinate = Tier2 sub-registry provided by it (current period = municipal registry). The naming is decoupled from the specific institutional code,
/// 鉴权边界经 `is_tier1_registry` 谓词裁决,不再字面绑定 FRG/CREG。 / The authentication boundary is no longer literally bound to FRG/CREG by the predicate `is_tier1_registry`.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum AdminActionType {
    InstitutionCreate,
    InstitutionUpdate,
    InstitutionCreateAccount,
    InstitutionDeleteAccount,
    InstitutionUploadDocument,
    InstitutionDeleteDocument,
    /// 本节点解除当前机构绑定;解绑后必须重新扫码登录并绑定机构。 / This node unbinds the current institution; after unbinding, you must re-scan the code to log in and bind the institution.
    NodeBindingUnbind,
    // ───────── 立法与表决(卡 20260630-onchina-legislation-console-framework)───────── / ───────── Legislation and voting (card 20260630-onchina-legislation-console-framework)─────────
    // 全部产生链上交易(提交 extrinsic / 改提案状态),归 PasskeyColdSign 特殊档。 / All on-chain transactions (submit extrinsic / change proposal status) and return to PasskeyColdSign special files.
    /// 发起立法(新法)法律案。 / Initiate legislation (new law) laws.
    ProposeEnactLaw,
    /// 发起修法法律案。 / Launch a law-refinding case.
    ProposeAmendLaw,
    /// 发起废法法律案。 / Initiate a legal case to abolish the law.
    ProposeRepealLaw,
    /// 代表机构表决（管理员按当前机构席位投票）。 / Vote on behalf of the agency (administrator votes according to the current seat of the institution).
    CastRepresentativeVote,
    /// 特别案立法公投。 / Legislative referendum on special cases.
    CastReferendumVote,
    /// 行政签署 / 否决(总统/省长/市长;另线程接入)。 / Administrative signature/veto (President/Governor/Mayor; another thread access).
    ExecutiveSign,
    /// 三人会签救济(院长 + 参议长 + 众议长;另线程接入)。 / Three people will sign the relief (President + Speaker of the Council + Speaker of the House of Representatives; another thread access).
    OverrideSign,
    /// 护宪大法官终审(修宪;另线程接入)。 / The constitutional justice's final trial (constitutional amendment; another thread access).
    GuardVote,
    /// 发起任免案(政府;Phase 4 接入)。 / Launch the appointment and dismissal case (government; Phase 4 access).
    ProposePersonnel,
    /// 发起预算案(政府;Phase 4 接入)。 / Launch the budget (government; Phase 4 access).
    ProposeBudget,
    /// 注册局推送公民身份上链(prepare 生成公民待签载荷 + complete 验签绑定, / The registry pushes the citizenship on-chain (prepare to generate the citizen's signature payload + complete signature verification binding,
    /// 公民上链操作：一次 Passkey 后进入短期业务操作会话，最终链签独立完成。 / Citizen on-chain operation: enter the short-term business operation session after a Passkey, and finally complete the chain signature independently.
    CitizenOnchainPush,
    /// 模块扩展动作必须有实际登记及所属模块授权；不能自行降为只会话写入。 / Module extension actions require an actual registration and authorization from their owning module; they cannot downgrade themselves to session-only writes.
    #[serde(untagged)]
    Module(String),
}

// JSON与公开调度共用原解析器；模块字符串不能绕过已撤销动作名的拒绝规则。 / JSON and public dispatch share the original parser; module strings cannot bypass rejection of revoked action names.
impl<'de> Deserialize<'de> for AdminActionType {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let action = String::deserialize(deserializer)?;
        parse_action_type(&action).map_err(|_| serde::de::Error::custom("unknown action_type"))
    }
}

impl AdminActionType {
    pub fn as_str(&self) -> &str {
        match self {
            Self::InstitutionCreate => "INSTITUTION_CREATE",
            Self::InstitutionUpdate => "INSTITUTION_UPDATE",
            Self::InstitutionCreateAccount => "INSTITUTION_CREATE_ACCOUNT",
            Self::InstitutionDeleteAccount => "INSTITUTION_DELETE_ACCOUNT",
            Self::InstitutionUploadDocument => "INSTITUTION_UPLOAD_DOCUMENT",
            Self::InstitutionDeleteDocument => "INSTITUTION_DELETE_DOCUMENT",
            Self::NodeBindingUnbind => "NODE_BINDING_UNBIND",
            Self::ProposeEnactLaw => "PROPOSE_ENACT_LAW",
            Self::ProposeAmendLaw => "PROPOSE_AMEND_LAW",
            Self::ProposeRepealLaw => "PROPOSE_REPEAL_LAW",
            Self::CastRepresentativeVote => "CAST_REPRESENTATIVE_VOTE",
            Self::CastReferendumVote => "CAST_REFERENDUM_VOTE",
            Self::ExecutiveSign => "EXECUTIVE_SIGN",
            Self::OverrideSign => "OVERRIDE_SIGN",
            Self::GuardVote => "GUARD_VOTE",
            Self::ProposePersonnel => "PROPOSE_PERSONNEL",
            Self::ProposeBudget => "PROPOSE_BUDGET",
            Self::CitizenOnchainPush => "CITIZEN_ONCHAIN_PUSH",
            Self::Module(name) => name.as_str(),
        }
    }

    /// 动作 → 鉴权档(穷尽 match,新增动作漏标编译失败=默认拒绝)。 / Map actions to authentication tiers with an exhaustive match; omitting a new action causes compilation failure, enforcing default denial.
    ///
    /// 三档 = 读 / 本地写 / 链上写。AdminActionType 全是写动作,故只落 Passkey / PasskeyColdSign / Three gears = read / write locally / write on the chain. AdminActionType is all written actions, so only Passkey / PasskeyColdSign
    /// 两档;只读查询归 Session,由 `require_admin_any` 会话门保障,不经 AdminActionType。 / Two files; read-only query belongs to Session, which is guaranteed by the `require_admin_any` session gate, without AdminActionType.
    pub fn auth_type(&self) -> AdminOperationAuth {
        match self {
            // 本地写(Passkey):只改 onchina 本地库,不产生 extrinsic。 / Local write (Passkey): only change the local library of onchina and do not generate extrinsic.
            Self::InstitutionUpdate
            | Self::InstitutionUploadDocument
            | Self::InstitutionDeleteDocument
            | Self::NodeBindingUnbind
            // 最终管理员链签就是该角色唯一钱包签名,创建阶段只额外一次 passkey。 / The final administrator chain signature is the role's sole wallet signature; the creation stage adds only one passkey check.
            | Self::CitizenOnchainPush => AdminOperationAuth::Passkey,
            // 链上操作：创建链签会话时一次Passkey，最终真实交易载荷一次冷签。 / On-chain operation: One Passkey when creating a chain signature session, and the final real transaction load is a cold signature.
            Self::InstitutionCreate
            | Self::InstitutionCreateAccount
            | Self::InstitutionDeleteAccount
            // 立法与表决:全部产生链上交易。 / Legislation and voting: all generate on-chain transactions.
            | Self::ProposeEnactLaw
            | Self::ProposeAmendLaw
            | Self::ProposeRepealLaw
            | Self::CastRepresentativeVote
            | Self::CastReferendumVote
            | Self::ExecutiveSign
            | Self::OverrideSign
            | Self::GuardVote
            | Self::ProposePersonnel
            | Self::ProposeBudget
            | Self::Module(_) => AdminOperationAuth::PasskeyColdSign,
        }
    }

    pub(crate) fn requires_module(&self) -> bool {
        matches!(self, Self::InstitutionCreate | Self::Module(_))
    }

    /// 本地目录治理/解绑使用原挑战协议但不冷签；其它本地写直接消费Passkey。 / Local directory governance/unbinding uses the original challenge protocol but does not sign cold; other local writing directly consumes Passkey.
    pub(crate) fn can_prepare(&self) -> bool {
        self.auth_type() == AdminOperationAuth::PasskeyColdSign || self.is_governance()
    }

    pub(crate) fn is_governance(&self) -> bool {
        matches!(self, Self::NodeBindingUnbind)
    }
}

pub fn parse_action_type(action_type: &str) -> Result<AdminActionType, axum::response::Response> {
    match action_type {
        "INSTITUTION_CREATE" => Ok(AdminActionType::InstitutionCreate),
        "INSTITUTION_UPDATE" => Ok(AdminActionType::InstitutionUpdate),
        "INSTITUTION_CREATE_ACCOUNT" => Ok(AdminActionType::InstitutionCreateAccount),
        "INSTITUTION_DELETE_ACCOUNT" => Ok(AdminActionType::InstitutionDeleteAccount),
        "INSTITUTION_UPLOAD_DOCUMENT" => Ok(AdminActionType::InstitutionUploadDocument),
        "INSTITUTION_DELETE_DOCUMENT" => Ok(AdminActionType::InstitutionDeleteDocument),
        "NODE_BINDING_UNBIND" => Ok(AdminActionType::NodeBindingUnbind),
        "PROPOSE_ENACT_LAW" => Ok(AdminActionType::ProposeEnactLaw),
        "PROPOSE_AMEND_LAW" => Ok(AdminActionType::ProposeAmendLaw),
        "PROPOSE_REPEAL_LAW" => Ok(AdminActionType::ProposeRepealLaw),
        "CAST_REPRESENTATIVE_VOTE" => Ok(AdminActionType::CastRepresentativeVote),
        "CAST_REFERENDUM_VOTE" => Ok(AdminActionType::CastReferendumVote),
        "EXECUTIVE_SIGN" => Ok(AdminActionType::ExecutiveSign),
        "OVERRIDE_SIGN" => Ok(AdminActionType::OverrideSign),
        "GUARD_VOTE" => Ok(AdminActionType::GuardVote),
        "PROPOSE_PERSONNEL" => Ok(AdminActionType::ProposePersonnel),
        "PROPOSE_BUDGET" => Ok(AdminActionType::ProposeBudget),
        "CITIZEN_ONCHAIN_PUSH" => Ok(AdminActionType::CitizenOnchainPush),
        // 旧注册局名不是模块扩展动作，也不作为新名称的兼容别名。 / The old registry name is not a module extension, nor is it a compatible alias for the new name.
        other
            if !matches!(
                other,
                "CREATE_CITY_REGISTRY"
                    | "DELETE_CITY_REGISTRY"
                    | "CREATE_SUBORDINATE_REGISTRY"
                    | "DELETE_SUBORDINATE_REGISTRY"
            ) && !other.is_empty()
                && other.len() <= 128
                && other
                    .bytes()
                    .all(|v| v.is_ascii_uppercase() || v.is_ascii_digit() || v == b'_') =>
        {
            Ok(AdminActionType::Module(other.to_string()))
        }
        _ => Err(api_error(
            StatusCode::BAD_REQUEST,
            1001,
            "unknown action_type",
        )),
    }
}

pub(crate) fn ensure_action_role_allowed(
    ctx: &AdminAuthContext,
    action_type: &AdminActionType,
) -> Result<(), axum::response::Response> {
    if matches!(
        action_type,
        AdminActionType::InstitutionCreate
            | AdminActionType::CitizenOnchainPush
            | AdminActionType::InstitutionUpdate
            | AdminActionType::InstitutionUploadDocument
            | AdminActionType::InstitutionDeleteDocument
    ) {
        crate::authorization::rules::ensure_registry_admin(ctx)?;
    }
    Ok(())
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
#[path = "../tests/authentication_operation_auth.rs"]
mod tests;
