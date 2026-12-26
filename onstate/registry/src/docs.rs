//! 注册局档案。公民证件与机构资料按各自的主体、辖区和授权规则处理。
pub(crate) mod handler {
    //! 公民证件资料库，保持原有接口、鉴权和文件访问行为。 / The citizen certificate database maintains the original interface, authentication and document access behavior.
    #![allow(clippy::result_large_err)]
    use onpsql::db::SqlConnection;
    use crate::citizens::chain_identity::IdentityOperations;
    use axum::{
        body::Body,
        extract::{Multipart, Path, State},
        http::{header, HeaderMap, StatusCode},
        response::IntoResponse,
    };
    use chrono::Utc;
    use sha2::{Digest, Sha256};
    #[cfg(test)]
    use std::path::PathBuf;
    use uuid::Uuid;

    use crate::*;

    pub(crate) struct StoredCitizenDocument {
        meta: CitizenDocument,
        file_path: String,
    }

    /// 注册局本地数据库扩展；复用平台连接，原SQL与事务顺序保持。 / The local database of the registry is expanded; the platform connection is reused, and the original SQL and transaction order are maintained.
    pub(crate) trait CitizenDocuments {
        fn list_citizen_documents(
            &self,
            province_code: &str,
            cid_number: &str,
        ) -> Result<Vec<CitizenDocument>, String>;
        fn insert_citizen_document(
            &self,
            doc: &CitizenDocument,
            province_code: &str,
            city_code: &str,
            file_path: &str,
        ) -> Result<CitizenDocument, String>;
        fn get_citizen_document(
            &self,
            province_code: &str,
            cid_number: &str,
            doc_id: u64,
        ) -> Result<Option<StoredCitizenDocument>, String>;
        fn delete_citizen_document(
            &self,
            province_code: &str,
            cid_number: &str,
            doc_id: u64,
        ) -> Result<bool, String>;
    }

    impl CitizenDocuments for Db {
        fn list_citizen_documents(
            &self,
            province_code: &str,
            cid_number: &str,
        ) -> Result<Vec<CitizenDocument>, String> {
            let province_code = province_code.trim().to_string();
            let cid_number = cid_number.trim().to_string();
            self.with_client(move |conn| {
                let rows = conn
                    .read_rows(
                        nodeon::sql::registry_documents::LIST_CITIZEN_DOCUMENTS_SELECT,
                        &[&province_code, &cid_number],
                    )
                    .map_err(|e| format!("query citizen documents failed: {e}"))?;
                rows.iter()
                    .map(|row| {
                        let id: i64 = row.get(0);
                        let file_size: i64 = row.get(4);
                        Ok(CitizenDocument {
                            id: u64::try_from(id).unwrap_or(0),
                            cid_number: row.get(1),
                            file_name: row.get(2),
                            document_type: row.get(3),
                            file_size: u64::try_from(file_size).unwrap_or(0),
                            file_hash: row.get(5),
                            uploader_account_id: row.get(6),
                            uploaded_at: row.get(7),
                        })
                    })
                    .collect()
            })
        }

        fn insert_citizen_document(
            &self,
            doc: &CitizenDocument,
            province_code: &str,
            city_code: &str,
            file_path: &str,
        ) -> Result<CitizenDocument, String> {
            let doc = doc.clone();
            let province_code = province_code.to_string();
            let city_code = city_code.to_string();
            let file_path = file_path.to_string();
            self.with_client(move |conn| {
                let file_size = i64::try_from(doc.file_size)
                    .map_err(|_| "citizen document file size too large".to_string())?;
                let row = conn
                    .read_one(
                        nodeon::sql::registry_documents::INSERT_CITIZEN_DOCUMENT_INSERT,
                        &[
                            &doc.cid_number,
                            &province_code,
                            &city_code,
                            &doc.file_name,
                            &doc.document_type,
                            &file_size,
                            &file_path,
                            &doc.file_hash,
                            &doc.uploader_account_id,
                            &doc.uploaded_at,
                        ],
                    )
                    .map_err(|e| format!("insert citizen document failed: {e}"))?;
                let id: i64 = row.get(0);
                Ok(CitizenDocument {
                    id: u64::try_from(id).unwrap_or(0),
                    ..doc
                })
            })
        }

        fn get_citizen_document(
            &self,
            province_code: &str,
            cid_number: &str,
            doc_id: u64,
        ) -> Result<Option<StoredCitizenDocument>, String> {
            let province_code = province_code.trim().to_string();
            let cid_number = cid_number.trim().to_string();
            let doc_id =
                i64::try_from(doc_id).map_err(|_| "citizen document id too large".to_string())?;
            self.with_client(move |conn| {
                let row = conn
                    .read_optional(
                        nodeon::sql::registry_documents::GET_CITIZEN_DOCUMENT_SELECT,
                        &[&province_code, &cid_number, &doc_id],
                    )
                    .map_err(|e| format!("query citizen document failed: {e}"))?;
                Ok(row.map(|row| {
                    let id: i64 = row.get(0);
                    let file_size: i64 = row.get(4);
                    StoredCitizenDocument {
                        meta: CitizenDocument {
                            id: u64::try_from(id).unwrap_or(0),
                            cid_number: row.get(1),
                            file_name: row.get(2),
                            document_type: row.get(3),
                            file_size: u64::try_from(file_size).unwrap_or(0),
                            file_hash: row.get(6),
                            uploader_account_id: row.get(7),
                            uploaded_at: row.get(8),
                        },
                        file_path: row.get(5),
                    }
                }))
            })
        }

        fn delete_citizen_document(
            &self,
            province_code: &str,
            cid_number: &str,
            doc_id: u64,
        ) -> Result<bool, String> {
            let province_code = province_code.trim().to_string();
            let cid_number = cid_number.trim().to_string();
            let doc_id =
                i64::try_from(doc_id).map_err(|_| "citizen document id too large".to_string())?;
            self.with_client(move |conn| {
                let affected = conn
                    .write_rows(
                        nodeon::sql::registry_documents::DELETE_CITIZEN_DOCUMENT_DELETE,
                        &[&province_code, &cid_number, &doc_id],
                    )
                    .map_err(|e| format!("delete citizen document failed: {e}"))?;
                Ok(affected > 0)
            })
        }
    }

    async fn ensure_citizen_document_scope(
        state: &AppState,
        auth_ctx: &nodeon::authentication::login::AdminAuthContext,
        cid_number: &str,
    ) -> Result<CitizenRecord, axum::response::Response> {
        onstate::access::ensure_registry_business(auth_ctx)?;
        let scope = onstate::access::registry_business_scope(auth_ctx);
        if !scope.can_write {
            return Err(api_error(
                StatusCode::FORBIDDEN,
                1003,
                "当前登录无公民资料库权限",
            ));
        }
        let record = match state.db.find_citizen_by_cid(cid_number) {
            Ok(Some(v)) => v,
            Ok(None) => {
                return Err(api_error(StatusCode::NOT_FOUND, 1004, "公民档案不存在"));
            }
            Err(err) => {
                tracing::error!(error = %err, "query citizen for document scope failed");
                return Err(api_error(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    1004,
                    "公民档案查询失败",
                ));
            }
        };
        let province_name =
            nodeon::cid::china::area_name_by_codes(record.province_code.as_str(), None, None)
                .map(|(province, _, _)| province.to_string())
                .unwrap_or_default();
        let city_name = nodeon::cid::china::area_name_by_codes(
            record.province_code.as_str(),
            Some(record.city_code.as_str()),
            None,
        )
        .and_then(|(_, city, _)| city.map(str::to_string))
        .unwrap_or_default();
        if !scope.includes_province(province_name.as_str()) || !scope.includes_city(city_name.as_str())
        {
            return Err(api_error(
                StatusCode::FORBIDDEN,
                1003,
                "公民档案不在当前注册局办理范围内",
            ));
        }
        crate::citizens::chain_identity::require_citizen_registrar(auth_ctx, cid_number, true).await?;
        Ok(record)
    }

    pub(crate) async fn list_citizen_documents(
        State(state): State<AppState>,
        headers: HeaderMap,
        Path(cid_number): Path<String>,
    ) -> impl IntoResponse {
        let ctx = match require_admin_any(&state, &headers) {
            Ok(v) => v,
            Err(resp) => return resp,
        };
        let record = match ensure_citizen_document_scope(&state, &ctx, cid_number.as_str()).await {
            Ok(v) => v,
            Err(resp) => return resp,
        };
        let docs = match state
            .db
            .list_citizen_documents(record.province_code.as_str(), cid_number.as_str())
        {
            Ok(v) => v,
            Err(err) => {
                tracing::error!(error = %err, "list citizen documents failed");
                return api_error(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    1004,
                    "公民资料库查询失败",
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

    pub(crate) async fn upload_citizen_document(
        State(state): State<AppState>,
        headers: HeaderMap,
        Path(cid_number): Path<String>,
        #[cfg(test)] data_root: Option<axum::Extension<PathBuf>>,
        mut multipart: Multipart,
    ) -> impl IntoResponse {
        let ctx = match require_admin_any(&state, &headers) {
            Ok(v) => v,
            Err(resp) => return resp,
        };
        let record = match ensure_citizen_document_scope(&state, &ctx, cid_number.as_str()).await {
            Ok(v) => v,
            Err(resp) => return resp,
        };

        let mut file_name: Option<String> = None;
        let mut file_data: Option<Vec<u8>> = None;
        let mut document_type: Option<String> = None;
        loop {
            let field = match multipart.next_field().await {
                Ok(Some(field)) => field,
                Ok(None) => break,
                Err(error) => return api_error(error.status(), 1001, "资料上传流无效或超过请求体限制"),
            };
            let name = field.name().unwrap_or("").to_string();
            match name.as_str() {
                "file" => {
                    file_name = field.file_name().map(str::to_string);
                    match field.bytes().await {
                        Ok(bytes) => file_data = Some(bytes.to_vec()),
                        Err(e) => {
                            let message = format!("读取文件失败: {e}");
                            return api_error(e.status(), 1001, message.as_str());
                        }
                    }
                }
                "document_type" => match field.text().await {
                    Ok(text) => document_type = Some(text.trim().to_string()),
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
        let document_type =
            match document_type.filter(|value| CITIZEN_DOCUMENT_TYPES.contains(&value.as_str())) {
                Some(v) => v,
                None => {
                    return api_error(
                        StatusCode::BAD_REQUEST,
                        1001,
                        "invalid citizen document_type",
                    )
                }
            };
        if !nodeon::valid_file_size(file_data.len()) {
            return api_error(StatusCode::BAD_REQUEST, 1001, "文件大小不能超过 10MB");
        }

        // 公民资料属于本地写，必须先消费一次性 Passkey 再创建文件或元数据。 / Citizen data is written locally, and you must first consume a one-time Passkey before creating files or metadata.
        if let Err(resp) = nodeon::authentication::passkey::require_passkey_assertion(
            &state,
            &headers,
            &ctx.account_id,
        ) {
            return resp;
        }
        let mut hasher = Sha256::new();
        hasher.update(&file_data);
        let file_hash = format!("0x{}", hex::encode(hasher.finalize()));
        #[cfg(not(test))]
        let data_root = || private::national_data_dir(genesis::core_const::CHAIN_ID);
        #[cfg(test)]
        let data_root = || data_root.map(|axum::Extension(root)| root)
            .ok_or_else(|| "document test data directory required".to_string());
        let stored_path = match data_root().and_then(|root| {
            // 文件名由服务端生成，上传原名只保存在资料记录。 / The server chooses the storage name; the uploaded name stays in document metadata.
            let dir = private::country_dir(&root.join("citizen-documents"), &record.cid_number)?;
            private::Directory::open(&dir, true)?;
            dir.join(Uuid::new_v4().simple().to_string())
                .into_os_string().into_string()
                .map_err(|_| "invalid document storage path encoding".to_string())
        }) {
            Ok(path) => path,
            Err(error) => {
                tracing::error!(%error, "create citizen document dir failed");
                return api_error(StatusCode::INTERNAL_SERVER_ERROR, 1004, "create dir failed");
            }
        };
        if let Err(error) = private::write_secret_bytes_atomic(std::path::Path::new(&stored_path), &file_data) {
            tracing::error!(%error, "write citizen document file failed");
            return api_error(StatusCode::INTERNAL_SERVER_ERROR, 1004, "write file failed");
        }

        let doc = CitizenDocument {
            id: 0,
            cid_number: record.cid_number.clone(),
            file_name,
            document_type,
            file_size: file_data.len() as u64,
            file_hash,
            uploader_account_id: ctx.account_id.clone(),
            uploaded_at: Utc::now(),
        };
        let doc = match state.db.insert_citizen_document(
            &doc,
            record.province_code.as_str(),
            record.city_code.as_str(),
            stored_path.as_str(),
        ) {
            Ok(v) => v,
            Err(err) => {
                tracing::error!(error = %err, "insert citizen document failed");
                if let Err(remove_err) = std::fs::remove_file(stored_path.as_str()) {
                    if remove_err.kind() != std::io::ErrorKind::NotFound {
                        tracing::warn!(
                            error = %remove_err,
                            path = %stored_path,
                            "remove orphan citizen document file failed"
                        );
                    }
                }
                return api_error(StatusCode::INTERNAL_SERVER_ERROR, 1004, "公民资料落库失败");
            }
        };
        nodeon::audit_runtime::append_audit_log(
            &state,
            "CITIZEN_DOCUMENT_UPLOAD",
            &ctx.account_id,
            Some(record.cid_number.clone()),
            serde_json::json!({
                "cidNumber": record.cid_number,
                "documentType": doc.document_type,
                "fileName": doc.file_name,
                "fileSize": doc.file_size,
                "fileHash": doc.file_hash,
                "requestId": request_id_from_headers(&headers),
                "actorIp": actor_ip_from_headers(&headers),
            }),
        );
        Json(ApiResponse {
            code: 0,
            message: "ok".to_string(),
            data: doc,
        })
        .into_response()
    }

    pub(crate) async fn download_citizen_document(
        State(state): State<AppState>,
        headers: HeaderMap,
        Path((cid_number, doc_id)): Path<(String, u64)>,
    ) -> impl IntoResponse {
        let ctx = match require_admin_any(&state, &headers) {
            Ok(v) => v,
            Err(resp) => return resp,
        };
        let record = match ensure_citizen_document_scope(&state, &ctx, cid_number.as_str()).await {
            Ok(v) => v,
            Err(resp) => return resp,
        };
        let Some(doc) = (match state.db.get_citizen_document(
            record.province_code.as_str(),
            cid_number.as_str(),
            doc_id,
        ) {
            Ok(v) => v,
            Err(err) => {
                tracing::error!(error = %err, "get citizen document failed");
                return api_error(StatusCode::INTERNAL_SERVER_ERROR, 1004, "公民资料查询失败");
            }
        }) else {
            return api_error(StatusCode::NOT_FOUND, 1004, "公民资料不存在");
        };
        let bytes = match std::fs::read(doc.file_path.as_str()) {
            Ok(v) => v,
            Err(err) => {
                tracing::error!(error = %err, path = %doc.file_path, "read citizen document failed");
                return api_error(StatusCode::NOT_FOUND, 1004, "公民资料文件不存在");
            }
        };
        let file_name = doc.meta.file_name.replace(['\r', '\n', '"'], "_");
        (
            [
                (header::CONTENT_TYPE, "application/octet-stream".to_string()),
                (
                    header::CONTENT_DISPOSITION,
                    format!("attachment; filename=\"{file_name}\""),
                ),
            ],
            Body::from(bytes),
        )
            .into_response()
    }

    pub(crate) async fn delete_citizen_document(
        State(state): State<AppState>,
        headers: HeaderMap,
        Path((cid_number, doc_id)): Path<(String, u64)>,
    ) -> impl IntoResponse {
        let ctx = match require_admin_any(&state, &headers) {
            Ok(v) => v,
            Err(resp) => return resp,
        };
        let record = match ensure_citizen_document_scope(&state, &ctx, cid_number.as_str()).await {
            Ok(v) => v,
            Err(resp) => return resp,
        };
        let Some(doc) = (match state.db.get_citizen_document(
            record.province_code.as_str(),
            cid_number.as_str(),
            doc_id,
        ) {
            Ok(v) => v,
            Err(err) => {
                tracing::error!(error = %err, "get citizen document before delete failed");
                return api_error(StatusCode::INTERNAL_SERVER_ERROR, 1004, "公民资料查询失败");
            }
        }) else {
            return api_error(StatusCode::NOT_FOUND, 1004, "公民资料不存在");
        };
        if let Err(resp) = nodeon::authentication::passkey::require_passkey_assertion(
            &state,
            &headers,
            &ctx.account_id,
        ) {
            return resp;
        }
        match state.db.delete_citizen_document(
            record.province_code.as_str(),
            cid_number.as_str(),
            doc_id,
        ) {
            Ok(true) => {}
            Ok(false) => return api_error(StatusCode::NOT_FOUND, 1004, "公民资料不存在"),
            Err(err) => {
                tracing::error!(error = %err, "delete citizen document failed");
                return api_error(StatusCode::INTERNAL_SERVER_ERROR, 1004, "公民资料删除失败");
            }
        }
        if let Err(err) = std::fs::remove_file(doc.file_path.as_str()) {
            if err.kind() != std::io::ErrorKind::NotFound {
                tracing::warn!(error = %err, path = %doc.file_path, "remove citizen document file failed");
            }
        }
        nodeon::audit_runtime::append_audit_log(
            &state,
            "CITIZEN_DOCUMENT_DELETE",
            &ctx.account_id,
            Some(record.cid_number.clone()),
            serde_json::json!({
                "cidNumber": record.cid_number,
                "docId": doc_id,
                "documentType": doc.meta.document_type,
                "fileName": doc.meta.file_name,
                "fileHash": doc.meta.file_hash,
                "requestId": request_id_from_headers(&headers),
                "actorIp": actor_ip_from_headers(&headers),
            }),
        );
        Json(ApiResponse {
            code: 0,
            message: "ok".to_string(),
            data: "ok",
        })
        .into_response()
    }

    #[cfg(test)]
    #[allow(clippy::unwrap_used)]
    mod tests {
        registry_document_tests!(citizen_docs);
    }
}
pub(crate) mod model {
    //! 定义公民证件资料记录及接口序列化字段。 / Define the data records and interface serialization fields of citizens' certificates.

    use chrono::{DateTime, Utc};
    use serde::Serialize;
    pub(crate) const CITIZEN_DOCUMENT_TYPES: [&str; 5] =
        ["护照相片", "出生证明", "监护人护照", "证件照片", "其他材料"];

    pub(crate) fn required_real_name_documents(
        resident: bool,
        minor: bool,
    ) -> &'static [&'static str] {
        match (resident, minor) {
            (true, _) => &["证件照片"],
            (false, true) => &["护照相片", "监护人护照"],
            (false, false) => &["护照相片", "出生证明"],
        }
    }

    #[cfg(test)]
    registry_document_tests!(document_types);

    /// 公民独立资料库文件元数据。 / Civil independent database file metadata.
    ///
    /// 公民资料库必须独立于机构 docs 表;文件本体存磁盘, / The citizen database must be independent of the institutional docs table; file ontology storage disk,
    /// document 表只保存文件元数据和内容哈希。 / The document table stores file metadata and the content hash.
    #[derive(Debug, Clone, Serialize)]
    #[serde(rename_all = "camelCase")]
    pub(crate) struct CitizenDocument {
        pub(crate) id: u64,
        pub(crate) cid_number: String,
        pub(crate) file_name: String,
        pub(crate) document_type: String,
        pub(crate) file_size: u64,
        pub(crate) file_hash: String,
        pub(crate) uploader_account_id: String,
        pub(crate) uploaded_at: DateTime<Utc>,
    }
}

pub(crate) mod institution {
    //! 机构档案列表、上传、下载、删除与文件元数据。

    use onpsql::db::SqlConnection;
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
    use nodeon::institutions::ensure_institution_visible_to_admin;
    use crate::response::ApiResponse;
    use crate::*;

    use chrono::DateTime;
    use serde::{Deserialize, Serialize};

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
    fn list_documents_for_subject(
        db: &Db,
        cid_number: &str,
    ) -> Result<Vec<InstitutionDocument>, String> {
        let cid_number = cid_number.trim().to_string();
        db.with_client(move |conn| {
            let rows = conn
                .read_rows(
                    onpsql::db::sql::documents::LIST_DOCUMENTS_FOR_SUBJECT_SELECT,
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

    fn insert_document(db: &Db, doc: &InstitutionDocument) -> Result<InstitutionDocument, String> {
        let doc = doc.clone();
        db.with_client(move |conn| {
            let (province_code, city_code) = Db::scope_codes_from_cid(doc.cid_number.as_str());
            let file_size = i64::try_from(doc.file_size)
                .map_err(|_| "document file size too large".to_string())?;
            let row = conn
                .read_one(
                    onpsql::db::sql::documents::INSERT_DOCUMENT_INSERT,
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
        db: &Db,
        cid_number: &str,
        doc_id: u64,
    ) -> Result<Option<InstitutionDocument>, String> {
        let cid_number = cid_number.trim().to_string();
        let doc_id = i64::try_from(doc_id).map_err(|_| "document id too large".to_string())?;
        db.with_client(move |conn| {
            let row = conn
                .read_optional(
                    onpsql::db::sql::documents::GET_DOCUMENT_SELECT,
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

    fn remove_document(db: &Db, cid_number: &str, doc_id: u64) -> Result<bool, String> {
        let cid_number = cid_number.trim().to_string();
        let doc_id = i64::try_from(doc_id).map_err(|_| "document id too large".to_string())?;
        db.with_client(move |conn| {
            let affected = conn
                .write_rows(
                    onpsql::db::sql::documents::DELETE_DOCUMENT_DELETE,
                    &[&cid_number, &doc_id],
                )
                .map_err(|e| format!("delete document failed: {e}"))?;
            Ok(affected > 0)
        })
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
        if onstate::access::is_registry_context(&ctx) {
            if let Err(response) = crate::institutions::registration::require_institution_registrar(&ctx, &cid_number, None).await {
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
        if let Err(resp) = ensure_institution_visible_to_admin(&inst, &onstate::access::registry_business_scope(&ctx)) {
            return resp;
        }
        let docs = match list_documents_for_subject(&state.db, &cid_number) {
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

    struct TradeProofUpload {
        filename: String,
        bytes: Vec<u8>,
        name: String,
        holder: Vec<u8>,
    }

    async fn read_trade_proof_upload(mut body: Multipart) -> Result<TradeProofUpload, axum::response::Response> {
        use sha2::{Digest, Sha256};
        let invalid = |message: &str| api_error(StatusCode::BAD_REQUEST, 1001, message);
        let (mut file, mut name, mut holder) = (None, None, None);
        while let Some(field) = body.next_field().await.map_err(|_| invalid("商标证书上传格式有误"))? {
            match field.name() {
                Some("file") if file.is_none() => {
                    let filename = field.file_name().filter(|value| !value.is_empty() && value.len() <= 255)
                        .ok_or_else(|| invalid("证书文件名无效"))?.to_owned();
                    let bytes = field.bytes().await.map_err(|_| invalid("证书读取失败或超过大小上限"))?;
                    if bytes.len() > 5 * 1024 * 1024 || !matches!(
                        bytes.as_ref(), [b'%', b'P', b'D', b'F', b'-', ..] | [0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, ..] | [0xff, 0xd8, 0xff, ..]
                    ) {
                        return Err(invalid("商标证书仅支持 5 MB 以内的 PDF、PNG 或 JPEG"));
                    }
                    file = Some((filename, bytes.to_vec()));
                }
                Some("tradeName") if name.is_none() => {
                    let text = field.text().await.map_err(|_| invalid("商号无效"))?;
                    name = Some(entitybase::institution_name::normalize_trade_name(text.as_bytes()).map_err(invalid)?);
                }
                Some("holder") if holder.is_none() => {
                    let text = field.text().await.map_err(|_| invalid("权利人标识无效"))?;
                    let text = text.trim();
                    if text.is_empty() || text.len() > 128 || text.chars().any(char::is_control) {
                        return Err(invalid("请输入商标权利人标识"));
                    }
                    holder = Some(Sha256::digest(text.as_bytes()).to_vec());
                }
                _ => return Err(invalid("商标证书字段无效或重复")),
            }
        }
        let name = name.ok_or_else(|| invalid("请先填写商号"))?;
        let (filename, bytes) = file.ok_or_else(|| invalid("请选择商标证书"))?;
        let holder = holder.ok_or_else(|| invalid("请输入商标权利人标识"))?;
        Ok(TradeProofUpload { filename, bytes, name, holder })
    }

    pub(crate) async fn upload_trade_name_proof(
        State(state): State<AppState>, headers: HeaderMap, body: Multipart,
    ) -> Result<impl IntoResponse, axum::response::Response> {
        use sha2::{Digest, Sha256};
        let ctx = crate::institutions::registration::require_registration_permission(&state, &headers).await?;
        nodeon::authentication::passkey::require_passkey_assertion(&state, &headers, &ctx.account_id)?;
        let TradeProofUpload { filename, bytes, name, holder } = read_trade_proof_upload(body).await?;
        let digest = Sha256::digest(&bytes).to_vec();
        let id = Uuid::new_v4().to_string();
        let record = id.clone();
        let label = filename.clone();
        state.db.with_client(move |conn| {
            conn.write_rows(
                "INSERT INTO tradeproof(proof_id,registry_cid,uploader_account,trade_name,holder_hash,file_digest,file_name,file_data) VALUES($1,$2,$3,$4,$5,$6,$7,$8)",
                &[&record, &ctx.institution_cid_number, &ctx.account_id, &name, &holder, &digest, &filename, &bytes],
            ).map(|_| ()).map_err(|error| error.to_string())
        }).map_err(|error| {
            tracing::error!(%error, "保存注册局商标档案失败");
            api_error(StatusCode::INTERNAL_SERVER_ERROR, 1004, "保存商标证书失败")
        })?;
        Ok(Json(ApiResponse { code: 0, message: "ok".into(), data: serde_json::json!({ "id": id, "fileName": label }) }))
    }

    pub(crate) fn recoverable_trade_proof(
        conn: &mut impl postgres::GenericClient, id: &str, registry: &str, actor: &str, cid: &str,
    ) -> Result<bool, postgres::Error> {
        conn.query_opt(
            "SELECT 1 FROM tradeproof WHERE proof_id=$1 AND registry_cid=$2
             AND uploader_account=$3 AND target_cid=$4 AND institution_cid IS NULL",
            &[&id, &registry, &actor, &cid],
        ).map(|row| row.is_some())
    }

    pub(crate) fn finish_failed_trade_registration(
        conn: &mut impl postgres::GenericClient,
        request_id: &str,
        proof_id: &str,
        tx_hash: &str,
    ) -> Result<bool, postgres::Error> {
        conn.execute(
            "UPDATE signing SET consumed_at=now() WHERE request_id=$1 AND consumed_at IS NULL
             AND context_json->>'trade_proof_id'=$2 AND context_json->>'submitted_tx_hash'=$3
             AND NOT (context_json ? 'finalized_tx_hash')",
            &[&request_id, &proof_id, &tx_hash],
        ).map(|updated| updated == 1)
    }

    pub(crate) fn prune_trade_name_proofs(conn: &mut impl postgres::GenericClient) -> Result<u64, postgres::Error> {
        // 已绑定的证书多保留一天，覆盖签名会话写入前的窗口。
        conn.execute(
            "DELETE FROM tradeproof AS proof WHERE institution_cid IS NULL
             AND created_at <= now() - CASE WHEN target_cid IS NULL THEN interval '1 day' ELSE interval '2 days' END
             AND NOT EXISTS (
                 SELECT 1 FROM signing WHERE consumed_at IS NULL
                 AND context_json->>'trade_proof_id'=proof.proof_id
                 AND (expires_at > now() OR processing_until > now()
                      OR context_json ? 'submitted_tx_hash' OR context_json ? 'finalized_tx_hash')
             )",
            &[],
        )
    }

    pub(crate) async fn trade_name_proof_worker(db: Db) {
        let mut tick = tokio::time::interval(std::time::Duration::from_secs(3600));
        loop {
            tick.tick().await;
            let db = db.clone();
            match tokio::task::spawn_blocking(move || db.with_client(|conn| {
                prune_trade_name_proofs(conn).map_err(|error| error.to_string())
            })).await {
                Ok(Ok(_)) => {}
                Ok(Err(error)) => tracing::warn!(%error, "清理过期商标证书暂存失败"),
                Err(error) => tracing::warn!(%error, "商标证书暂存清理任务失败"),
            }
        }
    }

    pub(crate) fn trade_name_evidence(
        db: &Db, id: &str, registry: &str, actor: &str, name: &str,
    ) -> Result<Option<([u8; 32], [u8; 32])>, String> {
        let (id, registry, actor, name) = (id.to_owned(), registry.to_owned(), actor.to_owned(), name.to_owned());
        db.with_client(move |conn| {
            conn.read_optional(
                "SELECT holder_hash,file_digest FROM tradeproof WHERE proof_id=$1 AND registry_cid=$2 AND uploader_account=$3
                 AND trade_name=$4 AND institution_cid IS NULL AND created_at > now() - interval '1 day'",
                &[&id, &registry, &actor, &name],
            ).map_err(|error| error.to_string())?.map(|row| {
                let holder: Vec<u8> = row.get(0);
                let digest: Vec<u8> = row.get(1);
                Ok((holder.try_into().map_err(|_| "invalid proof holder")?, digest.try_into().map_err(|_| "invalid proof digest")?))
            }).transpose()
        })
    }

    pub(crate) fn bind_trade_name_proof(
        db: &Db, id: &str, registry: &str, actor: &str, cid: &str, digest: [u8; 32],
    ) -> Result<(), String> {
        let (id, registry, actor, cid) = (id.to_owned(), registry.to_owned(), actor.to_owned(), cid.to_owned());
        db.with_client(move |conn| {
            let rows = conn.write_rows(
                "UPDATE tradeproof SET target_cid=$4 WHERE proof_id=$1 AND registry_cid=$2 AND uploader_account=$3
                 AND institution_cid IS NULL AND (target_cid IS NULL OR target_cid=$4) AND file_digest=$5
                 AND created_at > now() - interval '1 day'",
                &[&id, &registry, &actor, &cid, &&digest[..]],
            ).map_err(|error| error.to_string())?;
            if rows == 1 { Ok(()) } else { Err("证书已绑定另一笔登记或已经过期".into()) }
        })
    }

    pub(crate) fn archive_trade_name_proof(
        tx: &mut impl postgres::GenericClient, id: &str, registry: &str, actor: &str, cid: &str,
        province: &str, city: &str,
    ) -> Result<(), String> {
        let row = tx.query_opt(
            "UPDATE tradeproof SET institution_cid=$4 WHERE proof_id=$1 AND registry_cid=$2 AND uploader_account=$3
             AND target_cid=$4 AND institution_cid IS NULL RETURNING file_name,octet_length(file_data)::bigint",
            &[&id, &registry, &actor, &cid],
        ).map_err(|error| error.to_string())?;
        let Some(row) = row else {
            return tx.query_opt(
                "SELECT 1 FROM tradeproof WHERE proof_id=$1 AND registry_cid=$2 AND uploader_account=$3
                 AND target_cid=$4 AND institution_cid=$4",
                &[&id, &registry, &actor, &cid],
            ).map_err(|error| error.to_string())?.map(|_| ()).ok_or("商标档案与登记回执不符".into());
        };
        let filename: String = row.get(0);
        let size: i64 = row.get(1);
        let path = format!("registry-db:trade-name:{id}");
        tx.query_one(onpsql::db::sql::documents::INSERT_DOCUMENT_INSERT,
            &[&cid, &province, &city, &filename, &"商标注册证书", &size, &path, &actor, &Utc::now()],
        ).map(|_| ()).map_err(|error| error.to_string())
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
        if onstate::access::is_registry_context(&ctx) {
            if let Err(response) = crate::institutions::registration::require_institution_registrar(&ctx, &cid_number, None).await {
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
        if let Err(resp) = ensure_institution_visible_to_admin(&inst, &onstate::access::registry_business_scope(&ctx)) {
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
        if !nodeon::valid_file_size(file_data.len()) {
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
        let doc = match insert_document(&state.db, &doc) {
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
        if onstate::access::is_registry_context(&ctx) {
            if let Err(response) = crate::institutions::registration::require_institution_registrar(&ctx, &cid_number, None).await {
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
        if let Err(resp) = ensure_institution_visible_to_admin(&inst, &onstate::access::registry_business_scope(&ctx)) {
            return resp;
        }
        let doc = match get_document(&state.db, &cid_number, doc_id) {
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
        let data = if let Some(id) = doc.file_path.strip_prefix("registry-db:trade-name:") {
            if let Err(response) = crate::institutions::registration::require_registration_permission(&state, &headers).await {
                return response;
            }
            let id = id.to_owned();
            let cid = cid_number.clone();
            match state.db.with_client(move |conn| {
                conn.read_optional("SELECT file_data FROM tradeproof WHERE proof_id=$1 AND institution_cid=$2", &[&id, &cid])
                    .map(|row| row.map(|value| value.get::<_, Vec<u8>>(0))).map_err(|error| error.to_string())
            }) {
                Ok(Some(bytes)) => bytes,
                _ => return api_error(StatusCode::NOT_FOUND, 1004, "商标证书档案不可用"),
            }
        } else {
            match std::fs::read(&doc.file_path) {
                Ok(bytes) => bytes,
                Err(_) => return api_error(StatusCode::NOT_FOUND, 1004, "file not found"),
            }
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
        if onstate::access::is_registry_context(&ctx) {
            if let Err(response) = crate::institutions::registration::require_institution_registrar(&ctx, &cid_number, None).await {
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
        if let Err(resp) = ensure_institution_visible_to_admin(&inst, &onstate::access::registry_business_scope(&ctx)) {
            return resp;
        }
        let doc = match get_document(&state.db, &cid_number, doc_id) {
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
        if doc.file_path.starts_with("registry-db:trade-name:") {
            return api_error(StatusCode::FORBIDDEN, 1003, "登记凭据不可通过普通档案删除");
        }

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
        if let Err(err) = remove_document(&state.db, &cid_number, doc_id) {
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

    #[cfg(test)]
    #[allow(clippy::expect_used, clippy::unwrap_used)]
    mod tests {
        registry_document_tests!(institution_docs);

        #[tokio::test]
        async fn trade_proof_upload_rejects_the_retired_review_request() {
            use axum::{
                Router, body::Body, extract::Multipart,
                http::{Request, StatusCode, header}, response::IntoResponse, routing::post,
            };
            use tower::ServiceExt;

            let router = Router::new().route("/proof", post(|body: Multipart| async {
                super::read_trade_proof_upload(body).await
                    .map(|_| StatusCode::NO_CONTENT).into_response()
            }));
            let name = "content-disposition: form-data; name=\"tradeName\"\r\n\r\n途遇\r\n";
            let upload = concat!(
                "content-disposition: form-data; name=\"holder\"\r\n\r\nholder\r\n--proof\r\n",
                "content-disposition: form-data; name=\"file\"; filename=\"certificate.pdf\"\r\n\r\n%PDF-fixture\r\n",
            );
            let retired = "content-disposition: form-data; name=\"reviewId\"\r\n\r\nold-proof\r\n";
            for (fields, expected) in [(upload, StatusCode::NO_CONTENT), (retired, StatusCode::BAD_REQUEST)] {
                let response = router.clone().oneshot(Request::post("/proof")
                    .header(header::CONTENT_TYPE, "multipart/form-data; boundary=proof")
                    .body(Body::from(format!("--proof\r\n{name}--proof\r\n{fields}--proof--\r\n"))).unwrap())
                    .await.unwrap();
                assert_eq!(response.status(), expected);
            }
        }

        #[test]
        #[ignore = "需要独占的 PostgreSQL 测试库"]
        fn trade_name_proof_is_archived_once_in_the_original_registry() {
            let config: postgres::Config = std::env::var("ONPSQL_TEST_DATABASE_URL").unwrap().parse().unwrap();
            assert!(config.get_dbname().is_some_and(|name| name.starts_with("onpsql_test")));
            #[cfg(unix)]
            assert!(config.get_hosts().iter().all(|host| matches!(host, postgres::config::Host::Unix(_))));
            let mut connection = config.connect(postgres::NoTls).unwrap();
            let mut tx = connection.transaction().unwrap();
            tx.batch_execute("CREATE TEMP TABLE tradeproof (
                proof_id TEXT PRIMARY KEY, registry_cid TEXT, uploader_account TEXT, target_cid TEXT,
                institution_cid TEXT, file_name TEXT, file_data BYTEA, created_at TIMESTAMPTZ DEFAULT now());
                CREATE TEMP TABLE signing (
                request_id TEXT PRIMARY KEY, consumed_at TIMESTAMPTZ, expires_at TIMESTAMPTZ,
                processing_until TIMESTAMPTZ, context_json JSONB);
                CREATE TEMP TABLE attachment (
                row_id BIGSERIAL PRIMARY KEY, cid_number TEXT, province_code TEXT, city_code TEXT,
                file_name TEXT, doc_type TEXT, file_size BIGINT, file_path TEXT, uploader_account TEXT,
                uploaded_at TIMESTAMPTZ);").unwrap();
            let certificate: &[u8] = b"%PDF-certificate fixture";
            tx.execute(
                "INSERT INTO tradeproof(proof_id,registry_cid,uploader_account,target_cid,file_name,file_data,created_at)
                 VALUES ('proof','registry','officer','target','certificate.pdf',$1,now()-interval '3 days'),
                        ('unused','registry','officer',NULL,'unused.pdf',$1,now()-interval '2 days'),
                        ('abandoned','registry','officer','abandoned','abandoned.pdf',$1,now()-interval '3 days'),
                        ('busy','registry','officer','busy','busy.pdf',$1,now()-interval '3 days'),
                        ('waiting','registry','officer','waiting','waiting.pdf',$1,now()-interval '3 days'),
                        ('seen','registry','officer','seen','seen.pdf',$1,now()-interval '3 days'),
                        ('failed','registry','officer','failed','failed.pdf',$1,now()-interval '3 days'),
                        ('fresh','registry','officer',NULL,'fresh.pdf',$1,now())", &[&certificate],
            ).unwrap();
            for (id, key) in [
                ("proof", "finalized_tx_hash"), ("seen", "submitted_tx_hash"),
                ("busy", "processing"), ("waiting", "unsubmitted"), ("failed", "submitted_tx_hash"),
            ] {
                tx.execute("INSERT INTO signing(request_id, context_json, expires_at, processing_until)
                    VALUES ($1::text, jsonb_build_object('trade_proof_id',$1::text,$2::text,'active'),
                    now() + CASE WHEN $2='unsubmitted' THEN interval '1 hour' ELSE interval '-1 hour' END,
                    CASE WHEN $2='processing' THEN now()+interval '1 minute' END)", &[&id, &key]).unwrap();
            }
            assert_eq!(super::prune_trade_name_proofs(&mut tx).unwrap(), 2);
            assert!(!super::finish_failed_trade_registration(&mut tx, "proof", "proof", "active").unwrap());
            assert!(!super::finish_failed_trade_registration(&mut tx, "waiting", "waiting", "active").unwrap());
            assert!(!super::finish_failed_trade_registration(&mut tx, "failed", "seen", "active").unwrap());
            assert!(!super::finish_failed_trade_registration(&mut tx, "failed", "failed", "wrong-hash").unwrap());
            assert!(super::finish_failed_trade_registration(&mut tx, "failed", "failed", "active").unwrap());
            assert!(!super::finish_failed_trade_registration(&mut tx, "failed", "failed", "active").unwrap());
            assert_eq!(super::prune_trade_name_proofs(&mut tx).unwrap(), 1);
            let remaining: Vec<String> = tx.query("SELECT proof_id FROM tradeproof ORDER BY proof_id", &[])
                .unwrap().iter().map(|row| row.get(0)).collect();
            assert_eq!(remaining, ["busy", "fresh", "proof", "seen", "waiting"]);
            assert!(super::archive_trade_name_proof(&mut tx, "proof", "other-registry", "officer", "target", "GD", "001").is_err());
            assert!(super::archive_trade_name_proof(&mut tx, "proof", "registry", "other-officer", "target", "GD", "001").is_err());
            assert!(super::archive_trade_name_proof(&mut tx, "proof", "registry", "officer", "other-target", "GD", "001").is_err());
            super::archive_trade_name_proof(&mut tx, "proof", "registry", "officer", "target", "GD", "001").unwrap();
            super::archive_trade_name_proof(&mut tx, "proof", "registry", "officer", "target", "GD", "001").unwrap();
            tx.execute("DELETE FROM signing", &[]).unwrap();
            assert_eq!(super::prune_trade_name_proofs(&mut tx).unwrap(), 3);
            let row = tx.query_one(
                "SELECT t.file_data, a.cid_number, a.doc_type FROM tradeproof t JOIN attachment a
                 ON a.file_path='registry-db:trade-name:' || t.proof_id AND a.cid_number=t.institution_cid", &[],
            ).unwrap();
            assert_eq!(row.get::<_, Vec<u8>>(0), certificate);
            assert_eq!(row.get::<_, String>(1), "target");
            assert_eq!(row.get::<_, String>(2), "商标注册证书");
            tx.rollback().unwrap();
        }

    }
}
