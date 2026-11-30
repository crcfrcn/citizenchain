//! 导出公权机构实体、账户及登记权限的共用接口。 / Export the shared interface of entities, accounts and registration authority of public authorities.

pub use entitybase::{
    AccountValidator, InstitutionCidQuery, InstitutionLegalRepresentativeQuery,
    InstitutionMultisigQuery, ProtectedSourceChecker, RegistryAuthority, ReservedAccountGuard,
};
