//! 组织机构资料库路由并校验上传正文和文件大小。 / Organize the database to route and verify the uploaded text and file size.

pub mod handler {
    //! 处理机构资料文件的列表、上传、下载和删除及元数据记录。 / Process the list, upload, download and deletion of institutional data files and metadata records.

    use axum::{
        body::Body,
        extract::{Multipart, Path, State},
        http::{header, HeaderMap, StatusCode},
        response::IntoResponse,
        Json,
    };
    use chrono::Utc;
    use uuid::Uuid;

    use crate::authentication::actions::require_admin_security_grant;
    use crate::authentication::login::require_admin_any;
    use crate::authentication::operation_auth::AdminActionType;
    use crate::institutions::ensure_institution_visible_to_admin;
    use crate::institutions::{InstitutionDocument, VALID_DOC_TYPES};
    use crate::response::ApiResponse;
    use crate::*;

    impl Db {
        fn list_documents_for_subject(
            &self,
            cid_number: &str,
        ) -> Result<Vec<InstitutionDocument>, String> {
            let cid_number = cid_number.trim().to_string();
            self.with_client(move |conn| {
                let rows = conn
                    .query(
                        "SELECT row_id, cid_number, file_name, doc_type, file_size, file_path,
                            uploader_account, uploaded_at
                     FROM attachment
                     WHERE cid_number = $1
                     ORDER BY uploaded_at DESC, row_id DESC",
                        &[&cid_number],
                    )
                    .map_err(|e| format!("query documents failed: {e}"))?;
                rows.iter()
                    .map(|row| {
                        let id: i64 = row.get(0);
                        let file_size: i64 = row.get(4);
                        Ok(InstitutionDocument {
                            id: u64::try_from(id).unwrap_or(0),
                            cid_number: row.get(1),
                            file_name: row.get(2),
                            doc_type: row.get(3),
                            file_size: u64::try_from(file_size).unwrap_or(0),
                            file_path: row.get(5),
                            uploader_account_id: row.get(6),
                            uploaded_at: row.get(7),
                        })
                    })
                    .collect()
            })
        }

        fn insert_document(&self, doc: &InstitutionDocument) -> Result<InstitutionDocument, String> {
            let doc = doc.clone();
            self.with_client(move |conn| {
                let (province_code, city_code) = Db::scope_codes_from_cid(doc.cid_number.as_str());
                let file_size = i64::try_from(doc.file_size)
                    .map_err(|_| "document file size too large".to_string())?;
                let row = conn
                    .query_one(
                        "INSERT INTO attachment (
                        cid_number, province_code, city_code, file_name, doc_type, file_size,
                        file_path, uploader_account, uploaded_at
                     ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
                     RETURNING row_id",
                        &[
                            &doc.cid_number,
                            &province_code,
                            &city_code,
                            &doc.file_name,
                            &doc.doc_type,
                            &file_size,
                            &doc.file_path,
                            &doc.uploader_account_id,
                            &doc.uploaded_at,
                        ],
                    )
                    .map_err(|e| format!("insert document failed: {e}"))?;
                let id: i64 = row.get(0);
                Ok(InstitutionDocument {
                    id: u64::try_from(id).unwrap_or(0),
                    ..doc
                })
            })
        }

        fn get_document(
            &self,
            cid_number: &str,
            doc_id: u64,
        ) -> Result<Option<InstitutionDocument>, String> {
            let cid_number = cid_number.trim().to_string();
            let doc_id = i64::try_from(doc_id).map_err(|_| "document id too large".to_string())?;
            self.with_client(move |conn| {
                let row = conn
                    .query_opt(
                        "SELECT row_id, cid_number, file_name, doc_type, file_size, file_path,
                            uploader_account, uploaded_at
                     FROM attachment
                     WHERE cid_number = $1 AND row_id = $2",
                        &[&cid_number, &doc_id],
                    )
                    .map_err(|e| format!("query document failed: {e}"))?;
                Ok(row.map(|row| {
                    let id: i64 = row.get(0);
                    let file_size: i64 = row.get(4);
                    InstitutionDocument {
                        id: u64::try_from(id).unwrap_or(0),
                        cid_number: row.get(1),
                        file_name: row.get(2),
                        doc_type: row.get(3),
                        file_size: u64::try_from(file_size).unwrap_or(0),
                        file_path: row.get(5),
                        uploader_account_id: row.get(6),
                        uploaded_at: row.get(7),
                    }
                }))
            })
        }

        fn delete_document(&self, cid_number: &str, doc_id: u64) -> Result<bool, String> {
            let cid_number = cid_number.trim().to_string();
            let doc_id = i64::try_from(doc_id).map_err(|_| "document id too large".to_string())?;
            self.with_client(move |conn| {
                let affected = conn
                    .execute(
                        "DELETE FROM attachment WHERE cid_number = $1 AND row_id = $2",
                        &[&cid_number, &doc_id],
                    )
                    .map_err(|e| format!("delete document failed: {e}"))?;
                Ok(affected > 0)
            })
        }
    }

    pub(crate) async fn list_documents(
        State(state): State<AppState>,
        headers: HeaderMap,
        Path(cid_number): Path<String>,
    ) -> impl IntoResponse {
        let ctx = match require_admin_any(&state, &headers) {
            Ok(v) => v,
            Err(resp) => return resp,
        };
        if crate::authorization::rules::is_registry_context(&ctx) {
            if let Err(response) = crate::chain_runtime::require_institution_registrar(&ctx, &cid_number, None).await {
                return response;
            }
        }
        let Some((inst, _)) = (match state.db.get_institution_with_accounts(&cid_number) {
            Ok(v) => v,
            Err(err) => {
                tracing::error!(error = %err, "query institution failed");
                return api_error(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    1004,
                    "institution query failed",
                );
            }
        }) else {
            return api_error(StatusCode::NOT_FOUND, 1004, "institution not found");
        };
        if let Err(resp) = ensure_institution_visible_to_admin(&inst, &ctx) {
            return resp;
        }
        let docs = match state.db.list_documents_for_subject(&cid_number) {
            Ok(v) => v,
            Err(err) => {
                tracing::error!(error = %err, "list documents failed");
                return api_error(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    1004,
                    "documents query failed",
                );
            }
        };
        Json(ApiResponse {
            code: 0,
            message: "ok".to_string(),
            data: docs,
        })
        .into_response()
    }

    pub(crate) async fn upload_document(
        State(state): State<AppState>,
        headers: HeaderMap,
        Path(cid_number): Path<String>,
        mut multipart: Multipart,
    ) -> impl IntoResponse {
        let ctx = match require_admin_any(&state, &headers) {
            Ok(v) => v,
            Err(resp) => return resp,
        };
        if crate::authorization::rules::is_registry_context(&ctx) {
            if let Err(response) = crate::chain_runtime::require_institution_registrar(&ctx, &cid_number, None).await {
                return response;
            }
        }
        let Some((inst, _)) = (match state.db.get_institution_with_accounts(&cid_number) {
            Ok(v) => v,
            Err(err) => {
                tracing::error!(error = %err, "query institution failed");
                return api_error(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    1004,
                    "institution query failed",
                );
            }
        }) else {
            return api_error(StatusCode::NOT_FOUND, 1004, "institution not found");
        };
        if let Err(resp) = ensure_institution_visible_to_admin(&inst, &ctx) {
            return resp;
        }

        let mut file_name: Option<String> = None;
        let mut file_data: Option<Vec<u8>> = None;
        let mut doc_type: Option<String> = None;
        loop {
            let field = match multipart.next_field().await {
                Ok(Some(field)) => field,
                Ok(None) => break,
                Err(error) => return api_error(error.status(), 1001, "资料上传流无效或超过请求体限制"),
            };
            let name = field.name().unwrap_or("").to_string();
            match name.as_str() {
                "file" => {
                    file_name = field.file_name().map(|s| s.to_string());
                    match field.bytes().await {
                        Ok(bytes) => file_data = Some(bytes.to_vec()),
                        Err(e) => {
                            let message = format!("读取文件失败: {e}");
                            return api_error(e.status(), 1001, message.as_str());
                        }
                    }
                }
                "doc_type" => match field.text().await {
                    Ok(text) => doc_type = Some(text.trim().to_string()),
                    Err(error) => return api_error(error.status(), 1001, "资料类型字段读取失败"),
                },
                _ => {}
            }
        }
        let file_name = match file_name.filter(|s| !s.trim().is_empty()) {
            Some(v) => v,
            None => return api_error(StatusCode::BAD_REQUEST, 1001, "file is required"),
        };
        let file_data = match file_data.filter(|d| !d.is_empty()) {
            Some(v) => v,
            None => return api_error(StatusCode::BAD_REQUEST, 1001, "file is empty"),
        };
        let doc_type = match doc_type.filter(|s| VALID_DOC_TYPES.contains(&s.as_str())) {
            Some(v) => v,
            None => return api_error(StatusCode::BAD_REQUEST, 1001, "invalid doc_type"),
        };
        if !super::valid_file_size(file_data.len()) {
            return api_error(StatusCode::BAD_REQUEST, 1001, "文件大小不能超过 10MB");
        }
        if let Err(resp) = require_admin_security_grant(
            &state,
            &headers,
            &ctx,
            AdminActionType::InstitutionUploadDocument,
            cid_number.as_str(),
            None,
        ) {
            return resp;
        }

        let doc_dir = format!("data/documents/{cid_number}");
        if let Err(e) = std::fs::create_dir_all(&doc_dir) {
            tracing::error!(error = %e, "create document dir failed");
            return api_error(StatusCode::INTERNAL_SERVER_ERROR, 1004, "create dir failed");
        }
        let file_ext = std::path::Path::new(&file_name)
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("bin");
        let stored_name = format!(
            "{}_{}.{}",
            Utc::now().format("%Y%m%d%H%M%S"),
            Uuid::new_v4().as_simple(),
            file_ext
        );
        let stored_path = format!("{doc_dir}/{stored_name}");
        if let Err(e) = std::fs::write(&stored_path, &file_data) {
            if let Err(cleanup) = std::fs::remove_file(&stored_path) {
                if cleanup.kind() != std::io::ErrorKind::NotFound {
                    tracing::error!(error = %cleanup, "remove partial upload failed");
                }
            }
            tracing::error!(error = %e, "write document file failed");
            return api_error(StatusCode::INTERNAL_SERVER_ERROR, 1004, "write file failed");
        }
        let doc = InstitutionDocument {
            id: 0,
            cid_number: cid_number.clone(),
            file_name,
            doc_type,
            file_size: file_data.len() as u64,
            file_path: stored_path.clone(),
            uploader_account_id: ctx.account_id.clone(),
            uploaded_at: Utc::now(),
        };
        let doc = match state.db.insert_document(&doc) {
            Ok(v) => v,
            Err(err) => {
                if let Err(cleanup) = std::fs::remove_file(&stored_path) {
                    if cleanup.kind() != std::io::ErrorKind::NotFound {
                        tracing::error!(error = %cleanup, "remove uncommitted upload failed");
                    }
                }
                tracing::error!(error = %err, "insert document failed");
                return api_error(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    1004,
                    "document write failed",
                );
            }
        };
        crate::audit_runtime::append_audit_log(
            &state,
            "INSTITUTION_DOCUMENT_UPLOAD",
            &ctx.account_id,
            Some(cid_number.clone()),
            serde_json::json!({
                "cidNumber": cid_number.clone(),
                "docId": doc.id,
                "fileName": doc.file_name.clone(),
                "docType": doc.doc_type.clone(),
                "fileSize": doc.file_size,
            }),
        );
        Json(ApiResponse {
            code: 0,
            message: "ok".to_string(),
            data: doc,
        })
        .into_response()
    }

    pub(crate) async fn download_document(
        State(state): State<AppState>,
        headers: HeaderMap,
        Path((cid_number, doc_id)): Path<(String, u64)>,
    ) -> impl IntoResponse {
        let ctx = match require_admin_any(&state, &headers) {
            Ok(v) => v,
            Err(resp) => return resp,
        };
        if crate::authorization::rules::is_registry_context(&ctx) {
            if let Err(response) = crate::chain_runtime::require_institution_registrar(&ctx, &cid_number, None).await {
                return response;
            }
        }
        let Some((inst, _)) = (match state.db.get_institution_with_accounts(&cid_number) {
            Ok(v) => v,
            Err(err) => {
                tracing::error!(error = %err, "query institution failed");
                return api_error(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    1004,
                    "institution query failed",
                );
            }
        }) else {
            return api_error(StatusCode::NOT_FOUND, 1004, "institution not found");
        };
        if let Err(resp) = ensure_institution_visible_to_admin(&inst, &ctx) {
            return resp;
        }
        let doc = match state.db.get_document(&cid_number, doc_id) {
            Ok(Some(v)) => v,
            Ok(None) => return api_error(StatusCode::NOT_FOUND, 1004, "document not found"),
            Err(err) => {
                tracing::error!(error = %err, "query document failed");
                return api_error(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    1004,
                    "document query failed",
                );
            }
        };
        let data = match std::fs::read(&doc.file_path) {
            Ok(v) => v,
            Err(_) => return api_error(StatusCode::NOT_FOUND, 1004, "file not found"),
        };
        crate::audit_runtime::append_audit_log(
            &state,
            "INSTITUTION_DOCUMENT_DOWNLOAD",
            &ctx.account_id,
            Some(cid_number.clone()),
            serde_json::json!({
                "cidNumber": cid_number.clone(),
                "docId": doc.id,
                "fileName": doc.file_name.clone(),
                "docType": doc.doc_type.clone(),
                "fileSize": doc.file_size,
            }),
        );
        let safe_name = doc
            .file_name
            .bytes()
            .map(|b: u8| {
                if b.is_ascii_alphanumeric() || b == b'.' || b == b'-' || b == b'_' {
                    b as char
                } else {
                    '_'
                }
            })
            .collect::<String>();
        (
            [
                (header::CONTENT_TYPE, "application/octet-stream".to_string()),
                (
                    header::CONTENT_DISPOSITION,
                    format!("attachment; filename=\"{safe_name}\""),
                ),
            ],
            Body::from(data),
        )
            .into_response()
    }

    pub(crate) async fn delete_document(
        State(state): State<AppState>,
        headers: HeaderMap,
        Path((cid_number, doc_id)): Path<(String, u64)>,
    ) -> impl IntoResponse {
        let ctx = match require_admin_any(&state, &headers) {
            Ok(v) => v,
            Err(resp) => return resp,
        };
        if crate::authorization::rules::is_registry_context(&ctx) {
            if let Err(response) = crate::chain_runtime::require_institution_registrar(&ctx, &cid_number, None).await {
                return response;
            }
        }
        let Some((inst, _)) = (match state.db.get_institution_with_accounts(&cid_number) {
            Ok(v) => v,
            Err(err) => {
                tracing::error!(error = %err, "query institution failed");
                return api_error(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    1004,
                    "institution query failed",
                );
            }
        }) else {
            return api_error(StatusCode::NOT_FOUND, 1004, "institution not found");
        };
        if let Err(resp) = ensure_institution_visible_to_admin(&inst, &ctx) {
            return resp;
        }
        let doc = match state.db.get_document(&cid_number, doc_id) {
            Ok(Some(v)) => v,
            Ok(None) => return api_error(StatusCode::NOT_FOUND, 1004, "document not found"),
            Err(err) => {
                tracing::error!(error = %err, "query document failed");
                return api_error(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    1004,
                    "document query failed",
                );
            }
        };
        if let Err(resp) = require_admin_security_grant(
            &state,
            &headers,
            &ctx,
            AdminActionType::InstitutionDeleteDocument,
            cid_number.as_str(),
            None,
        ) {
            return resp;
        }
        if let Err(err) = state.db.delete_document(&cid_number, doc_id) {
            tracing::error!(error = %err, "delete document failed");
            return api_error(
                StatusCode::INTERNAL_SERVER_ERROR,
                1004,
                "document delete failed",
            );
        }
        let _ = std::fs::remove_file(&doc.file_path);
        crate::audit_runtime::append_audit_log(
            &state,
            "INSTITUTION_DOCUMENT_DELETE",
            &ctx.account_id,
            Some(cid_number.clone()),
            serde_json::json!({
                "cidNumber": cid_number.clone(),
                "docId": doc.id,
                "fileName": doc.file_name.clone(),
                "docType": doc.doc_type.clone(),
                "fileSize": doc.file_size,
            }),
        );
        #[derive(serde::Serialize)]
        #[serde(rename_all = "camelCase")]
        struct DeleteOutput {
            deleted: bool,
        }
        Json(ApiResponse {
            code: 0,
            message: "ok".to_string(),
            data: DeleteOutput { deleted: true },
        })
        .into_response()
    }
}

/// 公民和机构资料共用文件上限；请求体额外允许有界 multipart 元数据。 / The upper limit of shared files for citizens and institutions; the request body also allows bounded multipart metadata.
pub(crate) const MAX_FILE_BYTES: usize = 10 * 1024 * 1024;
pub const MAX_REQUEST_BYTES: usize = MAX_FILE_BYTES + 64 * 1024;

pub fn upload_body_limit() -> axum::extract::DefaultBodyLimit {
    axum::extract::DefaultBodyLimit::max(MAX_REQUEST_BYTES)
}

pub fn valid_file_size(size: usize) -> bool {
    (1..=MAX_FILE_BYTES).contains(&size)
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
#[path = "tests/docs.rs"]
mod tests;
