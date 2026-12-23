//! 链上中国专属档案和公民应用查询接口，不向其他产品装配。
use crate::*;
use axum::routing::{get, delete};

pub(crate) fn product_routes() -> Vec<modules::model::ModuleRoute> {
    vec![
        modules::model::ModuleRoute::new(
            "admin",
            "/api/institutions/{cid_number}/docs",
            &["GET", "POST"],
            get(documents::handler::list_documents)
                .post(documents::handler::upload_document)
                .layer(nodeon::upload_body_limit()),
        )
        .body_limit(nodeon::MAX_REQUEST_BYTES),
        modules::model::ModuleRoute::new(
            "admin",
            "/api/institutions/{cid_number}/docs/{doc_id}/download",
            &["GET"],
            get(documents::handler::download_document),
        ),
        modules::model::ModuleRoute::new(
            "admin",
            "/api/institutions/{cid_number}/docs/{doc_id}",
            &["DELETE"],
            delete(documents::handler::delete_document),
        ),
        modules::model::ModuleRoute::new(
            "app",
            "/api/app/institutions/search",
            &["GET"],
            get(citizenapp::chain_multisig_info::app_search_institutions),
        ),
        modules::model::ModuleRoute::new(
            "app",
            "/api/app/institutions/{cid_number}",
            &["GET"],
            get(citizenapp::chain_multisig_info::app_get_institution),
        ),
        modules::model::ModuleRoute::new(
            "app",
            "/api/app/institutions/{cid_number}/accounts",
            &["GET"],
            get(citizenapp::chain_multisig_info::app_list_accounts),
        ),
        modules::model::ModuleRoute::new(
            "app",
            "/api/app/public-institutions",
            &["GET"],
            get(citizenapp::public_institution::list_public_institutions),
        ),
        modules::model::ModuleRoute::new(
            "app",
            "/api/app/public-institutions/version",
            &["GET"],
            get(citizenapp::public_institution::public_institutions_version),
        ),
    ]
}
