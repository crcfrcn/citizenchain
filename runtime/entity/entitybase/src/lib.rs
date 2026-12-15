//! 提供实体生命周期、机构资料和账户查询的共用类型及接口。 / Provide the common types and interfaces of entity lifecycle, institutional information and account inquiries.

#![cfg_attr(not(feature = "std"), no_std)]

//! 实体生命周期共用类型与 trait。 / Entity lifecycle shares types and traits.
//!
//! 本 crate 是 `runtime/entity` 下唯一共享模块，集中机构生命周期共用类型 / This crate is the only shared module under `runtime/entity`, which is a shared type of centralized lifecycle.
//! (`RegisteredInstitution`/`InstitutionInfo` 等, / (`RegisteredInstitution`/`InstitutionInfo` etc.,
//! 由 publicentity / privateentity re-export)与统一查询 trait,本 crate 不持有 storage。 / By publicentity / privateentity re-export) and unified query trait, this crate does not hold storage.
//! 公权机构、私权机构分别以 CID 和账户记录是否存在表达当前事实； / Public authorities and private authorities express the current facts with the existence of CID and account records respectively;
//! 个人多签继续在自己的 pallet 保存个人账户生命周期状态； / Individuals continue to save the lifecycle status of personal account in their own pallet;
//! 下游模块通过这里的 trait 做统一查询，不直接读取某个实体 pallet 的 storage。 / The downstream module makes a unified query through the trait here, and does not directly read the storage of an entity pallet.

extern crate alloc;

use alloc::vec::Vec;
use codec::{Decode, Encode, MaxEncodedLen};
use frame_support::pallet_prelude::DecodeWithMemTracking;
use primitives::cid::code::InstitutionCode;
use scale_info::TypeInfo;
use sp_runtime::Debug;

// 机构与个人多签共用的账户合法性、保留地址、保护地址检查 trait / Legality of shared accounts between institutions and individuals, retention of address, and protection of address inspection trait
// 仍以 primitives::multisig 为唯一真源，entitybase 只做实体侧统一出口。 / Still with primitives::multisig as the only true source, entitybase only acts as a unified export on the entity side.
pub use primitives::multisig::{AccountValidator, ProtectedSourceChecker, ReservedAccountGuard};

#[path = "business.rs"]
pub mod business_action;
#[path = "governance.rs"]
pub mod institution_governance;
#[path = "name.rs"]
pub mod institution_name;
#[path = "role.rs"]
pub mod institution_role;
pub mod payment;
pub use business_action::{
    fixed_institution_capability_allows, fixed_role_permission_specs, FixedRolePermissionSpec,
};
pub use institution_governance::{
    InstitutionAssignmentTarget, InstitutionGovernanceAction, InstitutionGovernanceProposal,
    InstitutionGovernanceResult, InstitutionGovernanceResultHandler,
    InstitutionLegalRepresentativeChange, InstitutionPolicyAction,
    InstitutionRoleAssignmentChange, InstitutionRoleMutation, InstitutionRoleRegistration,
    RolePermissionChange, RolePermissionSpec,
};
pub use institution_role::{
    generate_dynamic_role_code, AuthorizationSubject, BusinessActionId, InstitutionAssignment,
    InstitutionAssignmentSource, InstitutionAssignmentStatus, InstitutionCapabilityPolicy,
    InstitutionRole, InstitutionRoleAuthorizationQuery, InstitutionRoleQuery,
    InstitutionRoleStatus, RoleBusinessPermission, RolePermissionOperation, RoleSubject,
    ASSIGNMENT_SOURCE_REF_MAX_BYTES, BUSINESS_MODULE_TAG_MAX_BYTES,
    INSTITUTION_ROLE_CODE_MAX_BYTES, MAX_ROLE_PERMISSIONS_PER_ROLE,
};

// ===== 机构生命周期共用 storage 值类型(唯一真源) ===== / ===== Institutional lifecycle shared storage value type (unique true source) =====
// publicentity / privateentity 逐字段一致地复用以下类型;两 pallet 各自 / Publicentity / privateentity reuses the following types consistently by field; the two pallets have their own
// `pub use entitybase::{...}` 出口,保持既有对外 API(`publicentity::InstitutionInfo` 等)不变。 / `pub use entitybase::{...} ` Export, keep the existing external API (`publicentity::InstitutionInfo`, etc.) unchanged.
// 均为 SCALE 存储值类型:字段顺序、derive 集合、枚举判别值必须与既有链上编码一致。 / They are all SCALE storage value types: field order, derive set, and enumeration discrimination values must be consistent with the existing on-chain coding.

/// CID 机构登记反向索引项：account_id → (cid_number, account_name)。 / CID institution registration reverse index item: account_id → (cid_number, account_name).
///
/// 由机构创建或机构新增账户流程与正向账户记录原子写入，用作反向校验。 / Institution creation or account-addition flows atomically write this together with the forward account record for reverse validation.
#[derive(
    Encode, Decode, DecodeWithMemTracking, Clone, Debug, TypeInfo, MaxEncodedLen, PartialEq, Eq,
)]
pub struct RegisteredInstitution<CidNumber, AccountName> {
    pub cid_number: CidNumber,
    pub account_name: AccountName,
}

/// 机构当前法定代表人的公开人员信息。 / Public personnel information of the current legal representative of the institution.
///
/// 人的姓名在全仓只使用 `family_name`、`given_name`；“法定代表人”语义由外层 / The name of the person only uses `family_name` and `given_name` in the whole warehouse; the semantics of "legal representative" is from the outer layer
/// `legal_representative` 字段表达，不再另造合并姓名或带身份前缀的姓名字段。 / The `legal_representative` field is expressed, and no more merged names or name fields with identity prefixes are created.
#[derive(
    Encode, Decode, DecodeWithMemTracking, Clone, Debug, TypeInfo, MaxEncodedLen, PartialEq, Eq,
)]
pub struct LegalRepresentative<AccountName, CidNumber> {
    pub family_name: AccountName,
    pub given_name: AccountName,
    pub person_cid: CidNumber,
}

/// 代表人姓名须是非空、规范的 UTF-8 文本。 / Representative names must be nonblank, normalized UTF-8 text.
pub fn valid_legal_representative_name(raw: &[u8]) -> bool {
    core::str::from_utf8(raw).is_ok_and(|name| {
        !name.is_empty() && name.trim() == name && !name.chars().any(char::is_control)
    })
}

/// 机构信息(链上最小集)。 / Institutional information (the smallest set on the chain).
///
/// 链上只保存全国可见的机构身份事实:`cid_number` 作 storage key 已编码省/市/机构码/法人/盈利; / Only the national visible institutional identity facts are saved on the chain: `cid_number` as the storage key has been coded province/city/institution code/legal person/profit;
/// 镇归属使用统一字段 `town_code`:镇行政区公权机构由注册局创建时写入,当前私权机构写空值; / Town affiliation uses the unified field `town_code`: the public authority of the town administrative district is written when it is created by the registry, and the current private authority is written empty value;
/// 主账户/公民付账户由 `(cid_number, 保留名)` 派生且常驻 `InstitutionAccounts`,故不在此重复存; / Main account / Citizen Pay account is derived from `(cid_number, reserved name)` and resides in `InstitutionAccounts`, so it is not duplicated here;
/// 岗位任职和治理阈值由所属实体分别保存。 / The position and governance thresholds are kept separately by the entities to which they belong.
/// 公权/私权机构名称均以上链字段为准;OnChina 只保留查询缓存。 / The names of public/private institutions shall be subject to the above chain fields; OnChina only retains the query cache.
#[derive(
    Encode, Decode, DecodeWithMemTracking, Clone, Debug, TypeInfo, MaxEncodedLen, PartialEq, Eq,
)]
pub struct InstitutionInfo<BlockNumber, AccountName, CidNumber> {
    /// 机构全称。 / The full name of the institution.
    pub full_name: AccountName,
    /// 机构简称。 / Abbreviation of the institution.
    pub short_name: AccountName,
    /// 中文全称。 / Chinese full name.
    pub full_name_zh: AccountName,
    /// 中文简称。 / Chinese short name.
    pub short_name_zh: AccountName,
    /// 英文全称。 / English full name.
    pub full_name_en: AccountName,
    /// 英文简称。 / English short name.
    pub short_name_en: AccountName,
    /// 所属镇代码。非镇行政区机构与当前私权机构写空值;镇行政区公权机构由注册局创建时写入。 / The town code. Write empty values for non-town administrative institutions and current private institutions; write empty values for public institutions in township administrative regions when they are created by the Registration Bureau.
    pub town_code: AccountName,
    /// 法定代表人公开人员信息。创世没有真实任免资料时为 None。 / The legal representative discloses personnel information. When there is no real appointment and dismissal information in Genesis, it is None.
    pub legal_representative: Option<LegalRepresentative<AccountName, CidNumber>>,
    /// 机构分类和业务路由使用的机构码。 / The agency code used for institutional classification and business routing.
    pub institution_code: InstitutionCode,
    /// 机构注册创建区块号。 / The institution registers and creates the block number.
    pub created_at: BlockNumber,
}

/// 机构下某个账户名对应的链上账户信息。 / The on-chain account information corresponding to an account name under the institution.
#[derive(
    Encode, Decode, DecodeWithMemTracking, Clone, Debug, TypeInfo, MaxEncodedLen, PartialEq, Eq,
)]
pub struct InstitutionAccountInfo<AccountId, Balance, BlockNumber> {
    pub account_id: AccountId,
    /// 创建该逻辑账户时指定的初始余额，只是历史事实，不是当前余额真源。 / The initial balance specified when creating the logical account is only a historical fact, not the real source of the current balance.
    pub initial_balance: Balance,
    pub created_at: BlockNumber,
}

/// 关闭机构多签账户提案的业务数据(公权/私权通用,存入投票引擎 ProposalData)。 / Close the business data of the institution's multi-signing account proposal (public rights/private rights are common, deposited in the voting engine ProposalData).
#[derive(Clone, Debug, PartialEq, Eq, Encode, Decode, TypeInfo, MaxEncodedLen)]
pub struct CloseInstitutionAction<AccountId, CidNumber> {
    pub actor_cid_number: CidNumber,
    pub institution_account_id: AccountId,
    pub beneficiary_account_id: AccountId,
    pub proposer_account_id: AccountId,
}

/// 创建机构时用户填写的账户初始余额项。 / The initial balance of the account filled in by the user when creating the institution.
#[derive(
    Encode, Decode, DecodeWithMemTracking, Clone, Debug, TypeInfo, MaxEncodedLen, PartialEq, Eq,
)]
pub struct InstitutionInitialAccount<AccountName, Balance> {
    pub account_name: AccountName,
    pub amount: Balance,
}

/// 机构注册交易的账户项，保存已经派生好的地址，避免重复解释账户名。 / The account items registered by the institution should be stored in the derived address to avoid repeating the account name.
#[derive(
    Encode, Decode, DecodeWithMemTracking, Clone, Debug, TypeInfo, MaxEncodedLen, PartialEq, Eq,
)]
pub struct CreateInstitutionAccount<AccountName, AccountId, Balance> {
    pub account_name: AccountName,
    pub account_id: AccountId,
    pub amount: Balance,
}

/// runtime 内实体生命周期分类。 / The entity lifecycle classification in runtime.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EntityKind {
    /// 公权机构生命周期，由 `publicentity` 承载。 / The public power institution lifecycle is carried by `publicentity`.
    PublicInstitution,
    /// 私权机构生命周期，由 `privateentity` 承载。 / The private rights institution lifecycle is carried by `privateentity`.
    PrivateInstitution,
    /// 个人多签生命周期，由 `personal` 承载。 / Personal multi-sign lifecycle, carried by `personal`.
    PersonalMultisig,
}

/// 机构多签账户查询 trait，供交易、清算、验签等下游模块使用。 / The institution multisig-account query trait used by downstream transaction, clearing, and signature-verification modules.
///
/// 输入机构账户地址，查询所属机构 CID、机构码与账户登记状态。 / Enter the account address of the institution to check the CID, institution code and account registration status of the institution.
/// 公权/私权 pallet 各自实现本 trait，runtime 再提供聚合查询适配器。 / Public/private pallet implements this trait respectively, and provides aggregate query adapters at runtime.
pub trait InstitutionMultisigQuery<AccountId> {
    /// 按机构 CID 与账户名读取唯一账户，并同时核验正向记录和反向索引。 / Read the unique account according to the institutional CID and account name, and verify the forward record and reverse index at the same time.
    fn lookup_institution_account(cid_number: &[u8], account_name: &[u8]) -> Option<AccountId> {
        let _ = (cid_number, account_name);
        None
    }

    /// 精确确认账户属于指定机构 CID；实现不得只信任单向索引。 / Establish that the account belongs to the exact specified institution CID; implementations must not trust only a one-way index.
    fn account_belongs_to(cid_number: &[u8], addr: &AccountId) -> bool {
        Self::account_exists(addr) && Self::lookup_cid(addr).as_deref() == Some(cid_number)
    }

    /// 返回机构账户所属唯一 CID。个人多签没有 CID,不得返回伪 CID。 / Return the unique CID owning the institution account. Personal multisig accounts have no CID and must not receive a fabricated one.
    fn lookup_cid(addr: &AccountId) -> Option<Vec<u8>>;

    /// 返回机构账户所属机构码。 / Return to the institution code to which the institution account belongs.
    fn lookup_org(addr: &AccountId) -> Option<InstitutionCode>;

    /// 返回该机构账户是否存在于当前机构账户集合。 / Return whether the institutional account exists in the current institutional account set.
    fn account_exists(addr: &AccountId) -> bool;
}

/// 机构 CID 是否已在某个实体生命周期 pallet 中登记。 / Whether the institution CID has been registered in an entity lifecycle pallet.
///
/// 用于 public/private 两个机构生命周期模块互相查询，防止同一 CID / It is used for public/private two institutional lifecycle modules to query each other to prevent the same CID
/// 在两个模块中重复登记。本 trait 不持有 storage，不形成第二个共享真源。 / Repeat the registration in two modules. This trait does not hold storage and does not form a second shared true source.
pub trait InstitutionCidQuery<CidNumber> {
    /// CID 是否已存在。 / Whether CID already exists.
    fn cid_exists(cid_number: &CidNumber) -> bool;

    fn institution_names_ready() -> bool {
        true
    }

    fn institution_name_count(_key: &institution_name::NameKey) -> u32 {
        0
    }
}

/// 机构法定代表人查询接口。 / The query interface of the legal representative of the institution.
///
/// 法定代表人是机构公开信息。人员 CID 以本机构 `InstitutionInfo` 为准，当前钱包由 identity 解析。 / The legal representative is the information disclosed by the institution. Personnel CID is subject to the institution's `InstitutionInfo`, and the current wallet is analyzed by identity.
pub trait InstitutionLegalRepresentativeQuery<AccountId> {
    /// 按机构唯一 CID 读取当前已任命的法定代表人账户。 / Read the currently appointed legal representative account according to the unique CID of the institution.
    fn legal_representative(cid_number: &[u8]) -> Option<AccountId>;

    /// 按机构 CID 读取法定代表人的人员 CID。公权使用 CTZN，私权可使用 CTZN 或 NATP。 / Read the personnel CID of the legal representative according to the CID of the institution. CTZN can be used for public rights, and CTZN or NATP can be used for private rights.
    fn legal_representative_cid(_cid_number: &[u8]) -> Option<Vec<u8>> {
        None
    }
}

impl<CidNumber> InstitutionCidQuery<CidNumber> for () {
    fn cid_exists(_cid_number: &CidNumber) -> bool {
        false
    }
}

impl<AccountId> InstitutionLegalRepresentativeQuery<AccountId> for () {
    fn legal_representative(_cid_number: &[u8]) -> Option<AccountId> {
        None
    }
}

impl<AccountId> InstitutionMultisigQuery<AccountId> for () {
    fn lookup_cid(_addr: &AccountId) -> Option<Vec<u8>> {
        None
    }

    fn lookup_org(_addr: &AccountId) -> Option<InstitutionCode> {
        None
    }

    fn account_exists(_addr: &AccountId) -> bool {
        false
    }
}

/// 注册局登记/维护权限抽象。 / Abstract of the registration/maintenance authority of the registry.
///
/// 以签名、注册局机构 CID 和岗位码确定行权人员，再按目标机构的登记权限和辖区校验。 / Determine the acting person from the signature, registrar institution CID, and role code, then validate registration permissions and jurisdiction for the target institution.
pub trait RegistryAuthority<AccountId> {
    /// 当前 origin 是否可代表 actor CID 登记/维护目标机构。 / Can the current origin register/maintain the target institution on behalf of actor CID?
    fn can_register_institution_origin(
        registrar: &AccountId,
        actor_cid_number: &[u8],
        actor_role_code: &[u8],
        target_cid_number: &[u8],
        target_institution_code: InstitutionCode,
    ) -> bool;

    /// 按专员当前任职和行政辖区校验受保护任免。 / Check the commissioner's current appointment and jurisdiction for a protected appointment.
    fn can_appoint(_who: &AccountId, _actor: &[u8], _role: &[u8], _target: &[u8], _code: InstitutionCode) -> bool {
        false
    }

    /// 岗位审批的离线签署。 / Detached role approval.
    fn verify_role_signature(_who: &AccountId, _message: &[u8; 32], _signature: &[u8]) -> bool {
        false
    }
}

impl<AccountId> RegistryAuthority<AccountId> for () {
    fn can_register_institution_origin(
        _registrar: &AccountId,
        _actor_cid_number: &[u8],
        _actor_role_code: &[u8],
        _target_cid_number: &[u8],
        _target_institution_code: InstitutionCode,
    ) -> bool {
        false
    }
}



#[cfg(test)]
#[path = "../tests/mod.rs"]
mod tests;

/// 只读链阶段，用于私权机构保留既有的法定代表人资料校验规则。 / In the read-only chain stage, it is used for private rights institutions to retain the existing legal representative information verification rules.
pub trait ChainPhaseCheck {
    fn is_operation() -> bool;
}

impl ChainPhaseCheck for () {
    fn is_operation() -> bool {
        false
    }
}
