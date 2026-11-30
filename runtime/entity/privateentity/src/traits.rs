//! 导出私权机构使用的实体共用生命周期和权限接口。 / Export the entity-shared lifecycle and permission interface used by private rights institutions.

pub use entitybase::{
    AccountValidator, InstitutionCidQuery, InstitutionLegalRepresentativeQuery,
    InstitutionMultisigQuery, ProtectedSourceChecker, RegistryAuthority, ReservedAccountGuard,
};
