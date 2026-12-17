//! 受保护任免、联署及法代查询。 / Protected appointments, approvals and representative queries.

use alloc::vec::Vec;
use codec::MaxEncodedLen;
use codec::{Decode, DecodeWithMemTracking, Encode};
use scale_info::TypeInfo;
use sp_runtime::traits::{BlakeTwo256, Hash};

use crate::configuration::ConfigurationSigner;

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

impl<AccountId> InstitutionLegalRepresentativeQuery<AccountId> for () {
    fn legal_representative(_cid_number: &[u8]) -> Option<AccountId> {
        None
    }
}

/// 法定代表人公开信息目标变更。 / The objective of the legal representative's disclosure of information has been changed.
///
/// 姓、名和人员 CID 一起登记或更换，并与法定代表人岗位任职一致。 / Names and person CID are recorded or replaced together and match the representative appointment.
#[derive(Encode, Decode, DecodeWithMemTracking, Clone, Debug, TypeInfo, PartialEq, Eq)]
pub enum InstitutionLegalRepresentativeChange {
    /// 任命或更换法定代表人，完整公开人员字段必须同时写入。 / When appointing or replacing a legal representative, the full public personnel field must be written at the same time.
    Set {
        family_name: Vec<u8>,
        given_name: Vec<u8>,
        person_cid: Vec<u8>,
    },
    /// 解除现任法定代表人任职。 / Clear the current legal representative.
    Clear,
}

/// 全国统一的受保护任职变更。 / Protected institution appointments.
#[derive(Encode, Decode, DecodeWithMemTracking, Clone, Debug, TypeInfo, PartialEq, Eq)]
pub enum InstitutionAppointment {
    Representative(InstitutionLegalRepresentativeChange),
    Administrator {
        previous: Option<Vec<u8>>,
        person: Option<Vec<u8>>,
    },
    #[codec(index = 5)]
    GovernmentOffice {
        change: GovernmentOfficeChange,
        action: GovernmentOfficeAction,
    },
    #[codec(index = 6)]
    GovernmentResidence {
        person: Vec<u8>,
        province: Option<[u8; 2]>,
        completed_years: u8,
    },
    #[codec(index = 7)]
    AccountAdministrators(Vec<crate::InstitutionAssignmentTarget>),
    /// Complete roster of the target reserve institution's fixed committee or board.
    #[codec(index = 8)]
    ReserveMembers(Vec<Vec<u8>>),
}

/// 对一个政府职位做一次任免。 / One change to a government office.
#[derive(Encode, Decode, DecodeWithMemTracking, Clone, Debug, TypeInfo, PartialEq, Eq)]
pub struct GovernmentOfficeChange {
    pub role: Vec<u8>,
    pub previous: Option<Vec<u8>>,
    pub member: Option<CommissionerAppointment>,
}

#[derive(Encode, Decode, DecodeWithMemTracking, Clone, Copy, Debug, TypeInfo, PartialEq, Eq)]
pub enum GovernmentOfficeAction {
    Nominate,
    Apply,
}

#[derive(Encode, Decode, Clone, Debug, TypeInfo, PartialEq, Eq)]
pub enum GovernmentOfficeProcedure {
    Direct,
    Nomination,
    Legislature,
}

/// 任免审阅所需的链上进度。 / On-chain progress used to review a government appointment.
#[derive(Encode, Decode, Clone, Debug, TypeInfo, PartialEq, Eq)]
pub struct GovernmentOfficeStatus {
    pub role: Vec<u8>,
    pub procedure: GovernmentOfficeProcedure,
    pub regular_rejections: u8,
    pub major_rejections: u8,
    pub vote: Option<u128>,
    pub pending: Option<GovernmentOfficeChange>,
    pub approved: bool,
}

#[derive(Encode, Decode, DecodeWithMemTracking, Clone, Debug, TypeInfo, PartialEq, Eq)]
pub struct CommissionerAppointment {
    pub person: Vec<u8>,
    pub term_start: u32,
    pub term_end: u32,
}

/// 本机构的四类系统岗位任职。 / Appointments to an institution's own system roles.
#[derive(Encode, Decode, DecodeWithMemTracking, Clone, Debug, TypeInfo, PartialEq, Eq)]
pub enum SystemAppointment {
    Representative(InstitutionLegalRepresentativeChange),
    Administrator { previous: Option<Vec<u8>>, person: Option<Vec<u8>> },
    AccountAdministrators(Vec<Vec<u8>>),
    RegistryCommissioners(Vec<CommissionerAppointment>),
}

impl SystemAppointment {
    pub fn is_system_role(&self) -> bool {
        use crate::roles::{RoleClass, ACCOUNT_ADMINISTRATOR, CITY_REGISTRY_COMMISSIONER, FEDERAL_REGISTRY_COMMISSIONER, LEGAL_REPRESENTATIVE, SYSTEM_ADMINISTRATOR};
        match self {
            Self::Representative(_) => LEGAL_REPRESENTATIVE.class == Some(RoleClass::System),
            Self::Administrator { .. } => SYSTEM_ADMINISTRATOR.class == Some(RoleClass::System),
            Self::AccountAdministrators(_) => ACCOUNT_ADMINISTRATOR.class == Some(RoleClass::System),
            Self::RegistryCommissioners(_) => CITY_REGISTRY_COMMISSIONER.class == Some(RoleClass::System)
                && FEDERAL_REGISTRY_COMMISSIONER.class == Some(RoleClass::System),
        }
    }
}

#[derive(Encode, Decode, DecodeWithMemTracking, Clone, Debug, TypeInfo, PartialEq, Eq)]
pub struct SystemAppointmentRequest {
    pub change: SystemAppointment,
    pub expected: [u8; 32],
    pub expires_at: u64,
}

pub fn system_appointment_message<Hash: Encode>(
    genesis: &Hash, mode: crate::configuration::GovernanceMode, cid: &[u8],
    request: &SystemAppointmentRequest, signer: &ConfigurationSigner,
) -> [u8; 32] {
    BlakeTwo256::hash_of(&(genesis::sign::SYSTEM_APPOINTMENT_DOMAIN, genesis, mode, cid, request, signer)).into()
}

pub fn account_appointment_targets(people: Vec<Vec<u8>>) -> Vec<crate::InstitutionAssignmentTarget> {
    people.into_iter().map(|person_cid| crate::InstitutionAssignmentTarget {
        person_cid,
        term_start: 0,
        term_end: 0,
        assignment_source: crate::InstitutionAssignmentSource::InstitutionGovernance,
        assignment_source_ref: Vec::new(),
        assignment_status: crate::InstitutionAssignmentStatus::Active,
    }).collect()
}

#[derive(Encode, Decode, DecodeWithMemTracking, Clone, Debug, TypeInfo, PartialEq, Eq)]
pub struct AppointmentRequest {
    pub change: InstitutionAppointment,
    pub expected: [u8; 32],
    pub expires_at: u64,
}

pub fn appointment_message<Hash: Encode>(
    genesis: &Hash,
    cid: &[u8],
    request: &AppointmentRequest,
    role: &[u8],
    person: &[u8],
) -> [u8; 32] {
    BlakeTwo256::hash_of(&(
        genesis::sign::INSTITUTION_APPOINTMENT_DOMAIN,
        genesis,
        cid,
        request,
        role,
        person,
    ))
    .into()
}

pub fn federal_registry_appointment_message<Hash: Encode>(
    genesis: &Hash,
    cid: &[u8],
    request: &AppointmentRequest,
    role: &[u8],
    person: &[u8],
) -> [u8; 32] {
    BlakeTwo256::hash_of(&(
        genesis::sign::FEDERAL_REGISTRY_APPOINTMENT_DOMAIN,
        genesis,
        cid,
        request,
        role,
        person,
    )).into()
}

/// 联邦和市注册局使用同一联署门槛，各自绑定经办机构和签名域。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RegistryAppointmentAuthority {
    Federal,
    City,
}

impl RegistryAppointmentAuthority {
    pub fn for_actor(actor: &[u8], target: &[u8]) -> Option<Self> {
        use crate::roles::{is_registry_commissioner_role, ROLE_CODE_CITY_REGISTRY_COMMISSIONER};
        if actor == target {
            None
        } else if actor == genesis::cid::country::country_zf::FEDERAL_REGISTRY_CID.as_bytes() {
            Some(Self::Federal)
        } else if is_registry_commissioner_role(actor, ROLE_CODE_CITY_REGISTRY_COMMISSIONER) {
            Some(Self::City)
        } else {
            None
        }
    }

    pub fn commissioner_role(self) -> &'static [u8] {
        match self {
            Self::Federal => crate::roles::ROLE_CODE_FEDERAL_REGISTRY_COMMISSIONER,
            Self::City => crate::roles::ROLE_CODE_CITY_REGISTRY_COMMISSIONER,
        }
    }

    pub fn approval_action(self) -> u16 {
        match self {
            Self::Federal => genesis::sign::QR_ACTION_FEDERAL_REGISTRY_APPROVAL,
            Self::City => genesis::sign::QR_ACTION_CITY_REGISTRY_APPROVAL,
        }
    }

    pub fn quorum(self, signed: &alloc::collections::BTreeSet<ConfigurationSigner>) -> bool {
        let people = signed.iter().map(|s| &s.person).collect::<alloc::collections::BTreeSet<_>>();
        let commissioners = signed.iter().filter(|s| s.role == self.commissioner_role()).count();
        let administrators = signed.iter().filter(|s| s.role == crate::roles::ROLE_CODE_SYSTEM_ADMINISTRATOR).count();
        people.len() == signed.len()
            && matches!((signed.len(), commissioners, administrators), (2, 1, 1) | (3, 3, 0))
    }

    pub fn message<Hash: Encode>(
        self,
        genesis: &Hash,
        actor: &[u8],
        target: &[u8],
        request: &AppointmentRequest,
        role: &[u8],
        person: &[u8],
    ) -> [u8; 32] {
        match self {
            Self::Federal => federal_registry_appointment_message(genesis, target, request, role, person),
            Self::City => BlakeTwo256::hash_of(&(
                genesis::sign::CITY_REGISTRY_APPOINTMENT_DOMAIN,
                genesis,
                actor,
                target,
                request,
                role,
                person,
            )).into(),
        }
    }
}

pub fn appointment_review_hash(
    target_hash: [u8; 32],
    actor: &[u8],
    signers: &[ConfigurationSigner],
) -> [u8; 32] {
    if signers.is_empty() {
        target_hash
    } else {
        BlakeTwo256::hash_of(&(target_hash, actor, signers)).into()
    }
}

