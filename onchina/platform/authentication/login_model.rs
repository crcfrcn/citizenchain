//! 定义登录挑战、签名请求、管理员会话和接口响应模型。 / Define login challenges, signing requests, administrator sessions, and API response models.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[serde(rename_all = "camelCase")]
pub(crate) struct LoginSignRequest {
    pub(crate) challenge_id: String,
    /// 账户码确定唯一目标账户；签名请求创建后禁止再由响应方改写。 / The account code determines the sole target account; the responder must not change it after signing-request creation.
    pub(crate) account_id: String,
    pub(crate) challenge_text: String,
    pub(crate) challenge_token: String,
    pub(crate) qr_aud: String,
    pub(crate) qr_origin: String,
    pub(crate) origin: String,
    pub(crate) domain: String,
    pub(crate) session_id: String,
    pub(crate) nonce: String,
    pub(crate) issued_at: DateTime<Utc>,
    #[serde(with = "chrono::serde::ts_milliseconds")]
    pub(crate) expires_at: DateTime<Utc>,
    pub(crate) consumed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AdminSession {
    /// identity的真实个人绑定版本、人员CID及本次所选岗位。 / The real personal binding version of identity, personnel CID and the position selected this time.
    pub(crate) binding_revision: String,
    pub(crate) person_cid: String,
    pub(crate) role_code: String,
    /// 明文只来自本次请求，Serde不写入数据库；定位键另存原SHA-256。 / The plaintext only comes from this request, and Serde does not write to the database; the location key saves the original SHA-256.
    #[serde(skip)]
    pub(crate) token: String,
    pub(crate) account_id: String,
    pub(crate) institution_code: String,
    /// 会话签发时命中的链上机构候选。每次鉴权只定位本次所选任职，不从节点缓存取得授权。 / The on-chain institution candidate hit when the session is issued. Each authentication only locates the selected position this time, and does not obtain authorization from the node cache.
    pub(crate) candidate_id: String,
    /// 本次所选准确机构；受保护请求和广播前复核人员绑定及有效任职。 / The accurate institution selected this time; the protected request and the pre-broadcast review personnel bind and serve effectively.
    pub(crate) institution_cid_number: String,
    pub(crate) admin_level: Option<String>,
    pub(crate) family_name: String,
    pub(crate) given_name: String,
    pub(crate) scope_province_name: Option<String>,
    pub(crate) scope_city_name: Option<String>,
    pub(crate) scope_town_name: Option<String>,
    pub(crate) short_name: Option<String>,
    pub(crate) capabilities: crate::modules::capability::CapabilitySet,
    pub(crate) workspace: crate::workspace::InstitutionWorkspace,
    /// 首次密钥设置未完成时，只允许初始化通路；不保存凭证副本。 / When the first key setting is not completed, only the initialization path is allowed; the copy of the certificate is not saved.
    pub(crate) setup_required: bool,
    #[serde(with = "chrono::serde::ts_milliseconds")]
    pub(crate) expires_at: DateTime<Utc>,
    #[serde(with = "chrono::serde::ts_milliseconds")]
    pub(crate) last_active_at: DateTime<Utc>,
}

impl AdminSession {
    pub(crate) fn new(
        token: String,
        candidate_id: String,
        now: DateTime<Utc>,
        admin: AdminIdentifyOutput,
    ) -> Self {
        Self {
            token,
            candidate_id,
            expires_at: now + chrono::Duration::hours(8),
            last_active_at: now,
            binding_revision: admin.binding_revision,
            person_cid: admin.person_cid,
            role_code: admin.role_code,
            account_id: admin.account_id,
            institution_code: admin.institution_code,
            institution_cid_number: admin.institution_cid_number,
            admin_level: admin.admin_level,
            family_name: admin.family_name,
            given_name: admin.given_name,
            scope_province_name: admin.scope_province_name,
            scope_city_name: admin.scope_city_name,
            scope_town_name: admin.scope_town_name,
            short_name: admin.short_name,
            capabilities: admin.capabilities,
            workspace: admin.workspace,
            setup_required: admin.setup_required,
        }
    }

    pub(crate) fn context(&self) -> AdminAuthContext {
        AdminAuthContext {
            binding_revision: self.binding_revision.clone(),
            person_cid: self.person_cid.clone(),
            role_code: self.role_code.clone(),
            account_id: self.account_id.clone(),
            institution_code: self.institution_code.clone(),
            institution_cid_number: self.institution_cid_number.clone(),
            admin_level: self.admin_level.clone(),
            family_name: self.family_name.clone(),
            given_name: self.given_name.clone(),
            scope_province_name: self.scope_province_name.clone(),
            scope_city_name: self.scope_city_name.clone(),
            scope_town_name: self.scope_town_name.clone(),
            short_name: self.short_name.clone(),
        }
    }

    pub(crate) fn identify(&self) -> AdminIdentifyOutput {
        AdminIdentifyOutput {
            binding_revision: self.binding_revision.clone(),
            person_cid: self.person_cid.clone(),
            role_code: self.role_code.clone(),
            account_id: self.account_id.clone(),
            institution_code: self.institution_code.clone(),
            institution_cid_number: self.institution_cid_number.clone(),
            admin_level: self.admin_level.clone(),
            family_name: self.family_name.clone(),
            given_name: self.given_name.clone(),
            scope_province_name: self.scope_province_name.clone(),
            scope_city_name: self.scope_city_name.clone(),
            scope_town_name: self.scope_town_name.clone(),
            short_name: self.short_name.clone(),
            capabilities: self.capabilities,
            workspace: self.workspace.clone(),
            setup_required: self.setup_required,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[serde(rename_all = "camelCase")]
pub struct AdminInstitutionCandidate {
    pub candidate_id: String,
    pub person_cid: String,
    pub role_code: String,
    pub role_name: String,
    pub institution_code: String,
    pub admin_level: Option<String>,
    pub institution_cid_number: Option<String>,
    pub frg_province_code: Option<String>,
    pub full_name: Option<String>,
    pub short_name: Option<String>,
    pub full_name_zh: Option<String>,
    pub short_name_zh: Option<String>,
    pub full_name_en: Option<String>,
    pub short_name_en: Option<String>,
    pub scope_province_name: Option<String>,
    pub scope_city_name: Option<String>,
    pub scope_town_name: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[serde(rename_all = "camelCase")]
pub struct NodeInstitutionBinding {
    pub binding_id: String,
    /// 绑定只持久化链上身份键；名称和行政权限禁止写入绑定表，使用时从各自真源派生。 / Persist only on-chain identity keys in the binding; names and administrative permissions must not enter the binding table and are derived from their own authoritative sources when used.
    pub candidate_id: String,
    pub institution_code: String,
    pub institution_cid_number: String,
    pub bound_account_id: String,
    pub bound_at: DateTime<Utc>,
    pub status: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[serde(rename_all = "camelCase")]
pub(crate) struct NodeBindingChallenge {
    pub(crate) binding_challenge_id: String,
    pub(crate) account_id: String,
    pub(crate) candidates: Vec<AdminInstitutionCandidate>,
    #[serde(with = "chrono::serde::ts_milliseconds")]
    pub(crate) expires_at: DateTime<Utc>,
    pub(crate) consumed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[serde(rename_all = "camelCase")]
pub(crate) struct QrLoginResultRecord {
    pub(crate) session_id: String,
    pub(crate) access_token: String,
    #[serde(with = "chrono::serde::ts_milliseconds")]
    pub(crate) expires_at: DateTime<Utc>,
    pub(crate) account_id: String,
    pub(crate) institution_code: String,
    pub(crate) created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AdminAuthContext {
    /// identity的真实个人绑定版本、人员CID及本次所选岗位。 / The real personal binding version of identity, personnel CID and the position selected this time.
    pub binding_revision: String,
    pub person_cid: String,
    pub role_code: String,
    pub account_id: String,
    /// 当前会话绑定的准确机构 CID；机构码只负责分类，不能代替机构唯一身份。 / The exact institution CID bound to this session; the institution code classifies institutions and cannot replace their unique identity.
    pub institution_cid_number: String,
    /// 所属机构码(3/4 字符文本,前端据此渲染工作台入口与能力)。 / Belonging agency code (3/4 character text, the front-end renders the workbench entrance and ability according to it).
    pub institution_code: String,
    /// 行政层级标签(NATIONAL/PROVINCE/CITY/TOWN);私权法人/非法人无层级为 None。 / Administrative hierarchy label (NATIONAL/PROVINCE/CITY/TOWN); private legal person/unincorporated person has no hierarchy of None.
    pub admin_level: Option<String>,
    pub family_name: String,
    pub given_name: String,
    pub scope_province_name: Option<String>,
    /// 市级及以下机构有值：登记的市（用于列表按市过滤、生成时强制锁定）。 / Institutions at the municipal level and below have value: registered cities (used to filter the list by city, forced pinned when generating).
    pub scope_city_name: Option<String>,
    /// 镇级机构有值：登记的镇（用于列表按镇过滤、生成时强制锁定）。 / Town-level institutions have values: registered towns (used to filter the list by town and force pinned when generating).
    pub scope_town_name: Option<String>,
    /// 当前管理员所属机构简称,字段名与 subjects.short_name 保持唯一命名。 / The abbreviation of the current administrator's institution, the field name and subjects.short_name are uniquely named.
    pub short_name: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AdminAuthOutput {
    /// identity的真实个人绑定版本、人员CID及本次所选岗位。 / The real personal binding version of identity, personnel CID and the position selected this time.
    pub(crate) binding_revision: String,
    pub(crate) person_cid: String,
    pub(crate) role_code: String,
    pub(crate) setup_required: bool,
    pub(crate) ok: bool,
    pub(crate) account_id: String,
    pub(crate) institution_cid_number: String,
    pub(crate) institution_code: String,
    pub(crate) admin_level: Option<String>,
    /// 机构能力位(后端单源,前端据此渲染工作台入口)。 / Institutional capability position (back-end single source, front-end rendering workbench entrance according to it).
    pub(crate) capabilities: crate::modules::capability::CapabilitySet,
    /// 当前机构工作台清单,用于前端按机构类型挂载 UI。 / The current institutional workbench list is used for the front-end to mount UI by institutional type.
    pub(crate) workspace: crate::workspace::InstitutionWorkspace,
    pub(crate) family_name: String,
    pub(crate) given_name: String,
    pub(crate) scope_province_name: Option<String>,
    pub(crate) scope_city_name: Option<String>,
    pub(crate) scope_town_name: Option<String>,
    pub(crate) short_name: Option<String>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AdminIdentifyOutput {
    /// identity的真实个人绑定版本、人员CID及本次所选岗位。 / The real personal binding version of identity, personnel CID and the position selected this time.
    pub(crate) binding_revision: String,
    pub(crate) person_cid: String,
    pub(crate) role_code: String,
    pub(crate) setup_required: bool,
    pub(crate) account_id: String,
    /// 扫码登录成功后由节点激活绑定派生，禁止浏览器自报。 / Derive this from the node's activation binding after successful QR login; the browser must not supply its own value.
    pub(crate) institution_cid_number: String,
    pub(crate) institution_code: String,
    pub(crate) admin_level: Option<String>,
    /// 机构能力位(后端单源,前端据此渲染工作台入口)。 / Institutional capability position (back-end single source, front-end rendering workbench entrance according to it).
    pub(crate) capabilities: crate::modules::capability::CapabilitySet,
    /// 当前机构工作台清单,用于前端按机构类型挂载 UI。 / The current institutional workbench list is used for the front-end to mount UI by institutional type.
    pub(crate) workspace: crate::workspace::InstitutionWorkspace,
    pub(crate) family_name: String,
    pub(crate) given_name: String,
    pub(crate) scope_province_name: Option<String>,
    pub(crate) scope_city_name: Option<String>,
    pub(crate) scope_town_name: Option<String>,
    pub(crate) short_name: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AdminQrSignRequestInput {
    /// 管理员先出示的完整 QR_V1/k=5 钱包码；后端只从中读取规范 `b.account_id`。 / The administrator first shows the complete QR_V1/k=5 wallet code; the back-end only reads the specification `b.account_id` from it.
    pub(crate) identity_qr: String,
    pub(crate) origin: Option<String>,
    pub(crate) domain: Option<String>,
    pub(crate) session_id: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AdminQrSignRequestOutput {
    pub(crate) challenge_id: String,
    pub(crate) challenge_payload: String,
    pub(crate) login_qr_payload: String,
    pub(crate) origin: String,
    pub(crate) domain: String,
    pub(crate) session_id: String,
    pub(crate) expires_at: i64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AdminQrCompleteInput {
    pub(crate) challenge_id: String,
    pub(crate) session_id: Option<String>,
    pub(crate) account_id: String,
    pub(crate) signature: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AdminQrResultQuery {
    pub(crate) challenge_id: String,
    pub(crate) session_id: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AdminQrResultOutput {
    pub(crate) status: String,
    pub(crate) message: String,
    pub(crate) access_token: Option<String>,
    pub(crate) expires_at: Option<i64>,
    pub(crate) admin: Option<AdminIdentifyOutput>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
#[serde(rename_all = "camelCase")]
pub(crate) struct NodeBindingConfirmInput {
    pub(crate) binding_challenge_id: String,
    pub(crate) candidate_id: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct NodeBindingRequiredOutput {
    pub(crate) binding_challenge_id: String,
    pub(crate) account_id: String,
    pub(crate) candidates: Vec<AdminInstitutionCandidate>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AdminLoginCompleteOutput {
    pub(crate) status: String,
    pub(crate) access_token: Option<String>,
    pub(crate) expires_at: Option<i64>,
    pub(crate) admin: Option<AdminIdentifyOutput>,
    pub(crate) binding: Option<NodeBindingRequiredOutput>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AdminVerifyOutput {
    pub(crate) access_token: String,
    pub(crate) expires_at: i64,
    pub(crate) admin: AdminIdentifyOutput,
}

impl AdminAuthContext {
    pub(crate) fn matches_assignment(
        &self,
        a: &crate::institutions::InstitutionAssignmentView,
    ) -> bool {
        self.account_id == a.account_id
            && self.person_cid == a.person_cid
            && self.role_code == a.role_code
            && self.binding_revision == a.binding_revision
    }
}
