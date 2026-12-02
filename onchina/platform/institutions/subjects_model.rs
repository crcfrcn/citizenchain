//! 定义机构主体、法定代表人及机构账户的数据模型。 / Define the data model of the main body, legal representative and institutional account.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::codes::InstitutionCategory;

pub const EDUCATION_TYPE_NATIONAL_CITIZEN_EDU_COMMITTEE: &str = "NATIONAL_CITIZEN_EDU_COMMITTEE";
pub const EDUCATION_TYPE_CITY_CITIZEN_EDU_COMMITTEE: &str = "CITY_CITIZEN_EDU_COMMITTEE";

// ── 账户链上状态 ─────────────────────────────────────── / ── Status on the account chain ──────────────────────────────────

/// 机构账户链上状态。 / The status of the institutional account chain.
///
/// 账户是否激活只以链上事实为准。CID 创建账户时只是登记 / Whether the account is activated or not is subject to the facts on the chain. CID only registers when creating an account.
/// `(cid_number, account_name)`,默认 `NotOnChain`;链上机构注册或新增账户成功后, / `(cid_number, account_name)`, default `NotOnChain`; after the successful registration of the on-chain institution or the addition of the account,
/// 由同步接口写成 `ActiveOnChain`;链上注销后写成 `RevokedOnChain`。 / It is written as `ActiveOnChain` by the synchronization interface; it is written as `RevokedOnChain` after logging out on the chain.
/// 机构(每个 cid_number 唯一)。 / Agency (each cid_number is unique).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[serde(rename_all = "camelCase")]
pub struct Institution {
    /// 业务状态与链投影状态分别来自 subjects 实际字段，不由账户非空推断。 / The business status and the chain projection status come from the actual field of subjects respectively, and are not inferred from the non-empty of the account.
    pub status: String,
    pub subject_property: String,
    pub chain_status: Option<String>,
    /// CID 号,参与链上派生。 / CID number, participate in the derivation on the chain.
    pub cid_number: String,
    /// 机构全称。列表可用简称优先展示,详情页同时展示全称和简称。 / The full name of the institution. The list can be displayed first with abbreviations, and the full name and abbreviations are displayed on the details page at the same time.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub full_name: Option<String>,
    /// 机构简称。确定性公权机构必须写入规范简称,不得重复写全称。 / Abbreviation of the institution. Determinitive public authority institutions must be written in the standard abbreviation, and the full name must not be repeated.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub short_name: Option<String>,
    pub full_name_zh: Option<String>,
    pub short_name_zh: Option<String>,
    pub full_name_en: Option<String>,
    pub short_name_en: Option<String>,
    /// 机构展示分类(公权机构/私权机构)。法律主体类型由机构码和父级属性单独判定。 / Classification of institutional display (public authority institutions/private authority institutions). The type of legal subject is determined separately by the institutional code and parent attributes.
    pub category: InstitutionCategory,
    /// 盈利属性("0"/"1")。 / Profit attribute ("0"/"1").
    pub p1: String,
    /// 所属省名称(如"安徽省")。 / The name of the province to which it belongs (such as "Anhui Province").
    pub province_name: String,
    /// 所属市名称(如"合肥市")。 / The name of the city (such as "Hefei City").
    pub city_name: String,
    /// 所属镇名称。非镇目录机构为空。 / The name of the town. Non-town directory institutions are empty.
    #[serde(default)]
    pub town_name: String,
    /// 所属省代码(r5 前 2 字符)。 / Belonging province code (the first 2 characters of r5).
    pub province_code: String,
    /// 所属市代码(r5 后 3 字符)。链投影公权机构的稳定地域键,市名改动时保持不变。 / City code (the last 3 characters of r5). The stable geographical key of the chain projection public authority remains unchanged when the city name is changed.
    #[serde(default)]
    pub city_code: String,
    /// 所属镇代码。只有镇目录机构填写。 / The town code. Only the town directory agency can fill in.
    #[serde(default)]
    pub town_code: String,
    /// 机构类型代码(ZF/LF/SF/...)。 / Institution type code (ZF/LF/SF/...).
    pub institution_code: String,
    /// 教育机构业务分类。只用于教育 tab 分类,不参与 CID 号生成。 / Business classification of educational institutions. It is only used for educational tab classification and does not participate in CID number generation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub education_type: Option<String>,
    /// 私权机构类型。仅私权机构有值,取值见 `registry::institutions::private::common::PrivateType`。 / Types of private rights institutions. Only private rights institutions have value. See `registry::institutions::private::common::PrivateType` for value.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub private_type: Option<String>,
    /// 合伙企业形态。仅 private_type=PARTNERSHIP 时有值:GENERAL / LIMITED。 / The form of partnership. Only when private_type=PARTNERSHIP has the value: GENERAL / LIMITED.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub partnership_kind: Option<String>,
    /// 是否具有法人资格。仅私权机构有值;公权机构由主体属性 G 表达法人资格。 / Whether you have legal personality. Only private rights institutions have value; public rights institutions express their legal personality by the main attribute G.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub has_legal_personality: Option<bool>,
    /// 从属关系引用。字段值始终是另一个机构已有的 `cid_number`,不是第二套身份 ID。 / Subordinate reference. The field value is always the `cid_number` already in another institution, not the second set of identity IDs.
    /// - 需要挂靠的非法人组织(UNIN):指向所属法人。 / - Unincorporated organization (UNIN) that needs to be relied on: refers to the legal person to which it belongs.
    ///   个体经营(SFGT)和无限合伙(SFGP)是独立非法人,不填写本字段。 / Self-employment (SFGT) and unlimited partnership (SFGP) are independent unincorporated persons and do not fill in this field.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_cid_number: Option<String>,
    /// 法定代表人公开身份；初始化目录机构没有真实任免资料时允许为空。 / The legal representative discloses his identity; it is allowed to be empty when the initialization directory does not have real appointment and dismissal information.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub legal_representative: Option<LegalRepresentative>,
    /// 法定代表人证件照数据库记录的鉴权读取地址。 / The authentication reading address of the ID photo database record of the legal representative.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub photo_path: Option<String>,
    /// 法定代表人证件照原始文件名。 / The name of the original document of the ID photo of the legal representative.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub photo_name: Option<String>,
    /// 法定代表人证件照 MIME 类型。 / ID photo of the legal representative MIME type.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub photo_mime: Option<String>,
    /// 法定代表人证件照大小(字节)。 / The size of the ID photo of the legal representative (bytes).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub photo_size: Option<u64>,
    /// 创建人账户 ID；链上创世投影没有独立创建人时为空。 / Creator account ID; the creation projection on the chain is empty when there is no independent creator.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub creator_account_id: Option<String>,
    pub created_at: DateTime<Utc>,
}

impl Institution {
    /// 仅从既有机构码分类派生 G/S/F，不新增主体或行政区编码。 / Only derived from the existing institutional code classification G/S/F, no new subject or administrative code is added.
    pub fn subject_property_for_code(code: &str) -> Result<String, String> {
        let code = primitives::cid::code::institution_code_from_str(code)
            .ok_or("invalid institution code")?;
        let property = if primitives::cid::code::is_public_legal_code(&code) {
            "G"
        } else if primitives::cid::code::is_private_legal_code(&code) {
            "S"
        } else if primitives::cid::code::is_unincorporated_code(&code) {
            "F"
        } else {
            return Err("institution code has no institution subject property".into());
        };
        Ok(property.to_string())
    }
}

/// 法定代表人公开身份。人的姓名只保存分离的姓、名，不保存拼接姓名。 / The legal representative discloses his identity. People's names only save separate surnames and first names, and do not save spliced names.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
// CitizenApp 公开目录复用此唯一身份声明，保持已发布字段格式。 / CitizenApp public directory reuses this unique identity statement to maintain the published field format.
pub struct LegalRepresentative {
    pub family_name: String,
    pub given_name: String,
    /// 人员CID；公权只CTZN，私权允许CTZN或NATP。 / Personnel CID; public power only CTZN, private power allows CTZN or NATP.
    pub cid_number: String,
    /// 从identity当前绑定派生；不存在有效绑定时为None。 / Derived from the current binding of identity; None when there is no valid binding.
    pub account_id: Option<String>,
}

/// 内部 SQL 账户投影，保留完整 SELECT 列布局；HTTP 只使用真实链账户 DTO。 / Internal SQL account projection, retain the complete SELECT column layout; HTTP only uses the real chain account DTO.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
#[serde(rename_all = "camelCase")]
#[allow(dead_code)] // SQL 查询契约列，不能把未消费的缓存元数据伪造为链上状态。 / SQL query contract column cannot forge unconsumed cache metadata into an on-chain state.
pub struct InstitutionAccount {
    /// 所属机构的 cid_number。 / The cid_number of the affiliated institution.
    pub cid_number: String,
    /// 账户名称,**进链的 name 字段**。同 cid_number 下必须唯一。 / Account name, **name field in the chain**. It must be unique under the same cid_number.
    pub account_name: String,
    /// 链上派生的规范账户 ID。上链成功后填入。 / The standardized account ID derived on the chain. Fill in after the chaining is successful.
    pub account_id: Option<String>,
    pub creator_account_id: Option<String>,
    pub created_at: DateTime<Utc>,
}

/// 机构资料库文档(注册文件/许可证/章程等)。 / Institutional database documents (registration documents/licenses/articles of association, etc.).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[serde(rename_all = "camelCase")]
pub struct InstitutionDocument {
    /// 自增文档 ID。 / Self-increment document ID.
    pub id: u64,
    /// 所属机构 cid_number。 / Affiliated institution cid_number.
    pub cid_number: String,
    /// 原始文件名。 / The name of the original file.
    pub file_name: String,
    /// 文档类型(公司章程/营业许可证/股东会决议/法人授权书/其他)。 / Document type (articles of association/business license/shareholders' meeting resolution/legal person power of attorney/others).
    pub doc_type: String,
    /// 文件大小(字节)。 / File size (bytes).
    pub file_size: u64,
    /// 服务端存储路径(相对于 data/documents/)。 / Server-side storage path (relational to data/documents/).
    pub file_path: String,
    /// 上传人账户 ID。 / Uploader account ID.
    pub uploader_account_id: String,
    pub uploaded_at: DateTime<Utc>,
}

/// 文档类型枚举值。 / Document type enumeration value.
pub const VALID_DOC_TYPES: &[&str] =
    &["公司章程", "营业许可证", "股东会决议", "法人授权书", "其他"];

// ─── 请求/响应 DTO ────────────────────────────────────────────── / ─── Request/Response DTO ──────────────────────────────────────────

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
#[serde(rename_all = "camelCase")]
// serde 创建 DTO:字段是前端 JSON API 契约,7 个私权创建 handler 反序列化后按分支消费; / Serde creates DTO: The field is a front-end JSON API contract, and 7 private rights create handler deserialize and consume by branch;
// subject_property 为第 6 步原子创建业务预留(当前接口固定关闭),非死代码。 / subject_property creates a business reservation for step 6 atoms (the current interface is fixedly closed), non-dead code.
#[allow(dead_code)]
pub struct CreateInstitutionInput {
    /// 主体属性(G/F/S)。仅保留给第 6 步新原子创建业务的资料录入，当前接口固定关闭。 / Main attribute (G/F/S). Only keep the data entry for the new atom to create business in step 6, and the current interface is fixedly closed.
    pub subject_property: String,
    pub p1: Option<String>,
    pub province_name: Option<String>,
    pub city_name: String,
    /// 镇级公权机构运行期注册时必填;非镇级机构必须为空。 / It is required to fill in the registration of the operation period of the township-level public authority; non-township-level institutions must be blank.
    #[serde(default)]
    pub town_name: Option<String>,
    pub institution: String,
    /// 教育机构业务分类。仅 `institution=JY` 的教育入口使用,不参与 CID 号生成。 / Business classification of educational institutions. Only the educational entrance of `institution=JY` is used, and does not participate in the generation of CID number.
    #[serde(default)]
    pub education_type: Option<String>,
    /// 机构全称。私权、公权和教育新增都应在创建阶段写入 full_name。 / The full name of the institution. Private rights, public rights and education additions should be written into full_name at the creation stage.
    pub full_name: Option<String>,
    /// 所属法人身份ID。仅需要挂靠的非法人(F)使用;个体经营和无限合伙是独立非法人, / The identity ID of the legal person to which it belongs. Only non-incorporated persons (F) need to be used; self-employment and unlimited partnerships are independent and illegal persons.
    /// 不接受所属法人。 / The affiliated legal person is not accepted.
    #[serde(default)]
    pub parent_cid_number: Option<String>,
    pub short_name: Option<String>,
    pub full_name_zh: Option<String>,
    pub short_name_zh: Option<String>,
    pub full_name_en: Option<String>,
    pub short_name_en: Option<String>,
    /// 私权机构类型。私权入口创建时必传,由后端锁定主体属性和机构码。 / Types of private rights institutions. When the private right entrance is created, it must be passed on, and the main attribute and institutional code are pinned by the back-end.
    #[serde(default)]
    pub private_type: Option<String>,
    /// 合伙类型。private_type=PARTNERSHIP 时必传,其它类型不接收。 / Partnership type. private_type=PARTNERSHIP must be transmitted, and other types will not be accepted.
    #[serde(default)]
    pub partnership_kind: Option<String>,
}

/// 机构详情页提交的可编辑字段。私权类型由身份 ID 机构码决定,创建后不允许改。 / Editable fields submitted on the details page of the institution. The type of private rights is determined by the identity ID institution code, and it is not allowed to be changed after creation.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInstitutionInput {
    #[serde(default)]
    pub full_name: Option<String>,
    // 名称六字段只核对链投影；变更必须由链上登记交易最终确认。
    #[serde(default)]
    pub short_name: Option<String>,
    pub full_name_zh: Option<String>,
    pub short_name_zh: Option<String>,
    pub full_name_en: Option<String>,
    pub short_name_en: Option<String>,
    /// 所属法人 cid_number(仅 F 可设置;S/G 传值会被拒) / Affiliated legal person cid_number (only F can be set; S/G value transmission will be rejected)
    #[serde(default)]
    pub parent_cid_number: Option<String>,
    /// 法定代表人姓、名、CID 与证件照资料在机构编辑保存时必填。 / The surname, first name, CID and ID photo materials of the legal representative are required when editing and saving by the institution.
    #[serde(default)]
    pub family_name: Option<String>,
    #[serde(default)]
    pub given_name: Option<String>,
    #[serde(default)]
    pub representative_cid: Option<String>,
    #[serde(default)]
    pub photo_path: Option<String>,
    #[serde(default)]
    pub photo_name: Option<String>,
    #[serde(default)]
    pub photo_mime: Option<String>,
    #[serde(default)]
    pub photo_size: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
// CitizenApp 公开目录复用此唯一身份声明，保持已发布字段格式。 / CitizenApp public directory reuses this unique identity statement to maintain the published field format.
pub struct LegalRepresentativePhoto {
    pub file_path: String,
    pub file_name: String,
    pub mime_type: String,
    pub file_size: u64,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
#[serde(rename_all = "camelCase")]
pub struct CreateAccountInput {
    pub account_name: String,
    /// 发起人当前任职的机构岗位码;runtime 据此在 origin 处校验发起提案权限。 / The position code of the institution where the promoter is currently working; runtime hereby checks the authority to initiate the proposal at origin.
    pub proposer_role_code: String,
}

/// 关闭机构自定义账户提案的请求体。DELETE 也带 Json body 传岗位码, / Close the request body of the institution's custom account proposal. DELETE also has Json body post code,
/// 与新增账户一致由 runtime 在 origin 处以 `is_institution_admin` + 岗位码校验。 / Consistent with the new account, runtime checks with `is_institution_admin` + post code at origin.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
#[serde(rename_all = "camelCase")]
pub struct DeleteAccountInput {
    /// 发起人当前任职的机构岗位码。 / The position code of the institution where the promoter is currently working.
    pub proposer_role_code: String,
}

/// /api/institutions/list 的列表过滤维度(查询参数,不是存储 category)。 / The list filter dimension of /api/institutions/list (query parameters, not store category).
///
/// JY 教育机构统一归教育 tab,私权目标类型归 private tab,公权目录仍承接公权本体 / JY educational institutions are unified in the education tab, the target type of private rights belongs to private tab, and the public power catalog still undertakes the ontology of public rights.
/// 和公权下属非法人: / And unincorporated persons under public power:
/// - `Private`:私权 tab = 目标私权类型,可用 private_type 继续过滤; / - `Private`: Privacy tab = target privacy type, which can be used to continue filtering with private_type;
/// - `Gov`:公权 tab = 非 JY 公权机构 + 父级为公法人的非 JY 非法人; / - `Gov`: Public authority tab = non-JY public authority agency + non-JY non-JY legal person who is a public legal person at the parent level;
/// - `Education`:教育 tab = 确定性国家/市公民教育委员会 + 法人学校 + F+JY 分支机构。 / - `Education`: Education tab = Determine National/City Civic Education Committee + Legal School + F+JY Branch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstitutionListFilter {
    Private,
    Gov,
    Education,
}

impl InstitutionListFilter {
    /// 拼进列表 SQL 的静态过滤子句(三分支均为静态字面量,无注入面)。 / Static filter clauses of the stitching list SQL (all three branches are static literal quantities, no injection surface).
    pub fn sql_clause(&self) -> &'static str {
        match self {
            Self::Private => {
                "AND s.category = 'PRIVATE_INSTITUTION' AND s.private_type IS NOT NULL"
            }
            Self::Gov => {
                "AND ((s.category = 'GOV_INSTITUTION'
                       AND s.institution_code NOT IN ('NED', 'CEDU', 'GUN', 'SUN', 'GSCH', 'SFSC'))
                      OR (s.institution_code IN ('SFGT', 'SFGP', 'UNIN')
                          AND s.institution_code NOT IN ('NED', 'CEDU', 'GUN', 'SUN', 'GSCH', 'SFSC')
                          AND par.category = 'GOV_INSTITUTION')))"
            }
            Self::Education => {
                "AND s.institution_code IN ('GUN', 'SUN', 'GSCH', 'SFSC')"
            }
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstitutionListRow {
    pub status: String,
    pub subject_property: String,
    pub cid_number: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub full_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub short_name: Option<String>,
    pub full_name_zh: Option<String>,
    pub short_name_zh: Option<String>,
    pub full_name_en: Option<String>,
    pub short_name_en: Option<String>,
    pub category: InstitutionCategory,
    pub p1: String,
    pub province_name: String,
    pub city_name: String,
    #[serde(default)]
    pub town_name: String,
    pub institution_code: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub education_type: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub private_type: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub partnership_kind: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub has_legal_personality: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parent_cid_number: Option<String>,
    pub account_count: usize,
    pub created_at: DateTime<Utc>,
    /// 创建该机构的登录管理员姓；与管理员记录字段同名，不保存合并姓名。 / Create the login administrator surname of the institution; the same name as the administrator record field, and the merged name is not saved.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub creator_family_name: Option<String>,
    /// 创建该机构的登录管理员名；页面展示时再与姓合并。 / Create the login administrator name of the institution; merge it with the surname when the page is displayed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub creator_given_name: Option<String>,
    /// 创建者角色:"FEDERAL_REGISTRY" / "CITY_REGISTRY" / None / Creator role: "FEDERAL_REGISTRY" / "CITY_REGISTRY" / None
    #[serde(skip_serializing_if = "Option::is_none")]
    pub creator_institution_code: Option<String>,
}

/// 法人机构搜索结果项(用于 F 详情页"所属法人"选择器) / Search results for legal entities (used for the "affiliated legal person" selector on the F detail page)
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ParentInstitutionRow {
    pub cid_number: String,
    pub full_name: String,
    /// 私权机构类型。前端只用于展示父级机构事实,不派生链上业务角色。 / Types of private rights institutions. The front-end is only used to show the facts of the parent institution, and does not derive the business role on the chain.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub private_type: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub partnership_kind: Option<String>,
    pub category: InstitutionCategory,
    /// 盈利属性。非法人创建时前端按"盈利属性附属于所属法人"用它推导 F 的 p1 / Profitable attributes. When an unincorporated person is created, the front-end uses it to derive F's p1 according to "profit attribute attached to the legal person"
    /// (公法人父级恒 0;私法人父级继承该值),后端 `unincorporated_org::inherited_p1` 复核。 / (Public legal person parent level constant 0; private legal person parent level inherits the value), back-end `unincorporated_org::inherited_p1` review.
    pub p1: String,
    pub province_name: String,
    pub city_name: String,
    #[serde(default)]
    pub town_name: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstitutionDetailOutput {
    pub institution: Institution,
    pub accounts: Vec<crate::institutions::ChainAccountRow>,
    /// 创建该机构的登录管理员姓(仅显示业务记录中实际保存的历史资料) / Create the surname of the login administrator of the institution (only show the historical data actually saved in the business record)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub creator_family_name: Option<String>,
    /// 创建该机构的登录管理员名(仅显示业务记录中实际保存的历史资料) / Create the login administrator name of the institution (only display the historical data actually saved in the business record)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub creator_given_name: Option<String>,
    /// 创建者角色:"FEDERAL_REGISTRY" / "CITY_REGISTRY" / Creator role: "FEDERAL_REGISTRY" / "CITY_REGISTRY"
    #[serde(skip_serializing_if = "Option::is_none")]
    pub creator_institution_code: Option<String>,
}
