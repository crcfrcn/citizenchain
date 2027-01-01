//! 实体共用模块与对外接口。 / Shared entity modules and public interfaces.

#![cfg_attr(not(feature = "std"), no_std)]

extern crate alloc;

pub use genesis::accounts::{AccountValidator, ProtectedSourceChecker, ReservedAccountGuard};

pub mod accounts;
pub mod institution;

pub mod appointments;
pub mod configuration;
pub mod registration;

#[path = "business.rs"]
pub mod business_action;
#[path = "governance.rs"]
pub mod institution_governance;
#[path = "name.rs"]
pub mod institution_name;
pub mod payment;
pub mod roles;
pub mod seats;
pub use business_action::{
    fixed_institution_capability_allows, fixed_role_permission_specs, FixedRolePermissionSpec,
};
pub use institution_governance::{
    InstitutionAssignmentTarget, InstitutionGovernanceAction, InstitutionGovernanceProposal,
    InstitutionGovernanceResult, InstitutionGovernanceResultHandler,
    InstitutionLegalRepresentativeChange, InstitutionPolicyAction, InstitutionRoleAssignmentChange,
    InstitutionRoleMutation, RolePermissionChange, RolePermissionSpec,
};
pub use roles::{
    generate_dynamic_role_code, AuthorizationSubject, BusinessActionId, InstitutionAssignment,
    InstitutionAssignmentSource, InstitutionAssignmentStatus, InstitutionCapabilityPolicy,
    InstitutionRole, InstitutionRoleAuthorizationQuery, InstitutionRoleQuery,
    InstitutionRoleStatus, RoleBusinessPermission, RolePermissionOperation, RoleSubject,
    ASSIGNMENT_SOURCE_REF_MAX_BYTES, BUSINESS_MODULE_TAG_MAX_BYTES,
    INSTITUTION_ROLE_CODE_MAX_BYTES, MAX_ROLE_PERMISSIONS_PER_ROLE,
};

pub use accounts::{
    InstitutionAccountInfo,
    InstitutionMultisigQuery, RegisteredInstitution,
};
pub use appointments::{
    valid_legal_representative_name, InstitutionLegalRepresentativeQuery, LegalRepresentative,
};
pub use institution::{EntityKind, InstitutionCidQuery, InstitutionInfo};
pub use registration::{ChainPhaseCheck, RegistryAuthority};

#[cfg(test)]
#[path = "../tests/mod.rs"]
mod tests;
