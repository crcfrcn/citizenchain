//! 注册局公民资料库入口；机构资料库由平台 documents 功能拥有。 / The entrance of the citizen database of the registry; the institutional database is owned by the documents function of the platform.
pub(crate) mod handler {
    //! 公民证件资料库，保持原有接口、鉴权和文件访问行为。 / The citizen certificate database maintains the original interface, authentication and document access behavior.
    #![allow(clippy::result_large_err)]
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
                    .query(
                        "SELECT row_id, cid_number, file_name, document_type, file_size, file_hash,
                            uploader_account, uploaded_at
                     FROM document
                     WHERE province_code = $1 AND cid_number = $2
                     ORDER BY uploaded_at DESC, row_id DESC",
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
                    .query_one(
                        "INSERT INTO document (
                        cid_number, province_code, city_code, file_name, document_type,
                        file_size, file_path, file_hash, uploader_account, uploaded_at
                     ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)
                     RETURNING row_id",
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
                    .query_opt(
                        "SELECT row_id, cid_number, file_name, document_type, file_size, file_path,
                            file_hash, uploader_account, uploaded_at
                     FROM document
                     WHERE province_code = $1 AND cid_number = $2 AND row_id = $3",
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
                    .execute(
                        "DELETE FROM document WHERE province_code = $1 AND cid_number = $2 AND row_id = $3",
                        &[&province_code, &cid_number, &doc_id],
                    )
                    .map_err(|e| format!("delete citizen document failed: {e}"))?;
                Ok(affected > 0)
            })
        }
    }

    async fn ensure_citizen_document_scope(
        state: &AppState,
        auth_ctx: &onchina::authentication::login::AdminAuthContext,
        cid_number: &str,
    ) -> Result<CitizenRecord, axum::response::Response> {
        onchina::authorization::rules::ensure_registry_admin(auth_ctx)?;
        let scope = onchina::authorization::get_visible_scope(auth_ctx);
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
            onchina::codes::china::area_name_by_codes(record.province_code.as_str(), None, None)
                .map(|(province, _, _)| province.to_string())
                .unwrap_or_default();
        let city_name = onchina::codes::china::area_name_by_codes(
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
        if !onchina::documents::valid_file_size(file_data.len()) {
            return api_error(StatusCode::BAD_REQUEST, 1001, "文件大小不能超过 10MB");
        }

        // 公民资料属于本地写，必须先消费一次性 Passkey 再创建文件或元数据。 / Citizen data is written locally, and you must first consume a one-time Passkey before creating files or metadata.
        if let Err(resp) = onchina::authentication::passkey::require_passkey_assertion(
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
        let data_root = || private::national_data_dir(primitives::core_const::CHAIN_ID);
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
        onchina::audit_runtime::append_audit_log(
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
        if let Err(resp) = onchina::authentication::passkey::require_passkey_assertion(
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
        onchina::audit_runtime::append_audit_log(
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
        use super::*;
        use axum::{Extension, Router, body::to_bytes, http::Request};
        use onchina::{database::IsolatedTestDb, modules::model::ModuleBusiness};
        use tower::ServiceExt;

        #[tokio::test]
        #[ignore = "由控制台提供隔离 PostgreSQL 和临时文件目录"]
        async fn citizen_photo_round_trip() {
            let sandbox = IsolatedTestDb::new();
            let root = PathBuf::from(std::env::var_os("CITIZENCHAIN_WORK_DIR").unwrap())
                .join(Uuid::new_v4().to_string());
            std::fs::create_dir(&root).unwrap();
            let cid = onchina::testing::person_for("CTZN", "registry-photo-fixture");
            let institution = format!(
                "GD001-CREG{}-000000001-2026",
                primitives::cid::number::checksum_char_m1("GD001CREG0000000012026", false),
            );
            let institution_for_db = institution.clone();
            let (_, city_name, _) = onchina::codes::china::area_name_by_codes("GD", Some("001"), None).unwrap();
            let person = onchina::testing::person_cid();
            let account = format!("0x{}", "51".repeat(32));
            let token = "registry-photo-fixture-session";
            let cid_for_db = cid.clone();
            let account_for_db = account.clone();
            sandbox.db.with_client(move |conn| {
                let now = Utc::now();
                let institution = institution_for_db.as_str();
                let binding = authentication::login::NodeInstitutionBinding {
                    binding_id: "photo-fixture-binding".into(),
                    candidate_id: "photo-fixture-candidate".into(),
                    institution_code: "CREG".into(),
                    institution_cid_number: institution.into(),
                    bound_account_id: account_for_db.clone(),
                    bound_at: now,
                    status: "ACTIVE".into(),
                };
                authentication::repo::upsert_active_node_binding_conn(conn, &binding)?;
                let expires = now + chrono::Duration::minutes(10);
                let session = serde_json::json!({
                    "walletEpoch":"1","personCid":person,"accountId":account_for_db,
                    "institutionCode":"CREG","institutionCidNumber":institution,"adminLevel":"CITY",
                    "familyName":"测","givenName":"试","capabilities":modules::capability::EMPTY,
                    "workspace":{"workspace_kind":"registry","workspace_title":"fixture",
                        "workspace_sections":[],"workspace_modules":[]},
                    "setupRequired":false,"expiresAt":expires.timestamp_millis(),
                    "lastActiveAt":now.timestamp_millis()
                });
                let token_hash = hex::encode(Sha256::digest(token.as_bytes()));
                conn.execute("INSERT INTO session(token_hash,payload_json) VALUES($1,$2)",
                    &[&token_hash, &session]).map_err(|e| e.to_string())?;
                for assertion in ["photo-upload", "photo-delete", "photo-write-failure"] {
                    conn.execute(
                        "INSERT INTO assertion(assertion_id,person_cid,wallet_epoch,account_id,institution_cid,expires_at)
                         VALUES($1,$2,'1',$3,$4,$5)",
                        &[&assertion,&person,&account_for_db,&institution,&expires],
                    ).map_err(|e| e.to_string())?;
                }
                conn.execute(
                    "INSERT INTO citizen(cid_number,province_code,city_code,citizen_status,voting_eligible,creator_account)
                     VALUES($1,'GD','001','ACTIVE',false,$2)",
                    &[&cid_for_db,&account_for_db],
                ).map_err(|e| e.to_string())?;
                Ok(())
            }).unwrap();

            // 调用实际登记的资料路由，隔离会话与断言代替外部链登录。 / Exercise the registered document routes with an isolated session and assertion in place of external chain login.
            let module = Arc::new(crate::module::Module::default());
            let mut router = Router::new();
            for route in module.routes().into_iter().filter(|route| {
                route.description.path.starts_with("/api/admin/citizens/{cid_number}/documents")
            }) {
                router = router.route(&route.description.path, route.handler);
            }
            let router = router.layer(Extension(root.clone()))
                .with_state(onchina::testing::state_for(sandbox.db.clone(), module));
            use crate::citizens::chain_identity::TEST_CITIZEN_REGISTRAR;
            use onchina::chain_identity::{FinalizedCidStatus, FinalizedCitizenIdentity};
            let snapshot = FinalizedCitizenIdentity {
                genesis_hash: [0; 32],
                finalized_block_hash: [0; 32],
                finalized_block_number: 1,
                chain_now_seconds: 0,
                cid_status: FinalizedCidStatus::Active,
                registrar_cid_number: Some(institution.as_bytes().to_vec()),
                commitment: None,
                residence_province_code: b"GD".to_vec(),
                residence_city_code: b"001".to_vec(),
                account_id: None,
                backups: None,
                identity_version: 0,
                supports_real_name: true,
                real_name: None,
                voting: None,
                candidate: None,
            };
            let context = authentication::login::AdminAuthContext {
                wallet_epoch: "1".into(),
                person_cid: onchina::testing::person_cid(),
                account_id: account,
                institution_cid_number: institution,
                institution_code: "CREG".into(),
                admin_level: Some("CITY".into()),
                roles: vec![authentication::login::AdminRole {
                    code: "CITY_REGISTRY_COMMISSIONER".into(),
                    province: Some("广东省".into()),
                    city: city_name.map(str::to_owned),
                    town: None,
                }],
                family_name: "测".into(),
                given_name: "试".into(),
                scope_province_name: Some("广东省".into()),
                scope_city_name: city_name.map(str::to_owned),
                scope_town_name: None,
                short_name: None,
            };
            let scenario = TEST_CITIZEN_REGISTRAR.scope((cid.clone(), snapshot.clone()), async {
                let path = format!("/api/admin/citizens/{cid}/documents");
                let photo = hex::decode(concat!(
                    "89504e470d0a1a0a0000000d4948445200000001000000010804000000b51c0c02",
                    "0000000b4944415478da63fcff1f0003030200ee7e6cf70000000049454e44ae426082",
                )).unwrap();
                let upload = |field: &str, assertion: Option<&str>| {
                    let mut builder = Request::builder().method("POST").uri(&path)
                        .header("authorization", format!("Bearer {token}"))
                        .header("content-type", "multipart/form-data; boundary=photo-fixture");
                    if let Some(assertion) = assertion {
                        builder = builder.header("x-passkey-assertion", assertion);
                    }
                    let mut body = b"--photo-fixture\r\nContent-Disposition: form-data; name=\"file\"; filename=\"photo.png\"\r\nContent-Type: image/png\r\n\r\n".to_vec();
                    body.extend_from_slice(&photo);
                    body.extend_from_slice(format!(
                        "\r\n--photo-fixture\r\nContent-Disposition: form-data; name=\"{field}\"\r\n\r\n证件照片\r\n--photo-fixture--\r\n"
                    ).as_bytes());
                    builder.body(Body::from(body)).unwrap()
                };
                for (field, assertion, status) in [
                    ("documentType", Some("photo-upload"), StatusCode::BAD_REQUEST),
                    ("document_type", None, StatusCode::FORBIDDEN),
                ] {
                    let response = router.clone().oneshot(upload(field, assertion)).await.unwrap();
                    assert_eq!(response.status(), status);
                    assert!(std::fs::read_dir(&root).unwrap().next().is_none());
                }
                let response = router.clone().oneshot(upload("document_type", Some("photo-upload"))).await.unwrap();
                let status = response.status();
                let uploaded: serde_json::Value = serde_json::from_slice(
                    &to_bytes(response.into_body(), 16_384).await.unwrap(),
                ).unwrap();
                assert_eq!(status, StatusCode::OK, "{uploaded}");
                let id = uploaded["data"]["id"].as_u64().unwrap();
                assert_eq!(uploaded["data"]["documentType"], "证件照片");
                assert_eq!(uploaded["data"]["fileName"], "photo.png");
                assert_eq!(uploaded["data"]["fileHash"], format!("0x{}", hex::encode(Sha256::digest(&photo))));
                let stored = sandbox.db.get_citizen_document("GD", &cid, id).unwrap().unwrap();
                let photo_path = std::path::Path::new(&stored.file_path);
                assert_eq!(photo_path.parent().unwrap(), root.join("citizen-documents").join(&cid));
                assert_eq!(std::fs::read(photo_path).unwrap(), photo);
                assert_eq!(router.clone().oneshot(upload("document_type", Some("photo-upload")))
                    .await.unwrap().status(), StatusCode::FORBIDDEN);

                let request = |method: &str, uri: &str, assertion: Option<&str>| {
                    let mut builder = Request::builder().method(method).uri(uri)
                        .header("authorization", format!("Bearer {token}"));
                    if let Some(assertion) = assertion {
                        builder = builder.header("x-passkey-assertion", assertion);
                    }
                    builder.body(Body::empty()).unwrap()
                };
                let mut foreign = snapshot.clone();
                foreign.registrar_cid_number = Some(primitives::cid::country::country_zf::FEDERAL_REGISTRY_CID.as_bytes().to_vec());
                let denied = TEST_CITIZEN_REGISTRAR.scope(
                    (cid.clone(), foreign),
                    router.clone().oneshot(request("GET", &path, None)),
                ).await.unwrap();
                assert_eq!(denied.status(), StatusCode::FORBIDDEN);
                let response = router.clone().oneshot(request("GET", &path, None)).await.unwrap();
                assert_eq!(response.status(), StatusCode::OK);
                let listing: serde_json::Value = serde_json::from_slice(
                    &to_bytes(response.into_body(), 16_384).await.unwrap(),
                ).unwrap();
                let documents = listing["data"].as_array().unwrap();
                assert_eq!(documents.len(), 1);
                for field in ["id", "documentType", "fileName", "fileSize", "fileHash"] {
                    assert_eq!(documents[0][field], uploaded["data"][field]);
                }
                let download = format!("{path}/{id}/download");
                let response = router.clone().oneshot(request("GET", &download, None)).await.unwrap();
                assert_eq!(response.status(), StatusCode::OK);
                assert_eq!(to_bytes(response.into_body(), 4096).await.unwrap().as_ref(), photo.as_slice());

                let file = format!("{path}/{id}");
                let response = router.clone().oneshot(request("DELETE", &file, Some("photo-delete"))).await.unwrap();
                assert_eq!(response.status(), StatusCode::OK);
                assert!(!photo_path.exists());
                assert!(sandbox.db.list_citizen_documents("GD", &cid).unwrap().is_empty());
                assert_eq!(router.clone().oneshot(request("GET", &download, None))
                    .await.unwrap().status(), StatusCode::NOT_FOUND);

                sandbox.db.with_client(|conn| {
                    conn.batch_execute("ALTER TABLE document ADD CONSTRAINT fixture_reject_upload CHECK(file_size=0)")
                        .map_err(|e| e.to_string())
                }).unwrap();
                let response = router.oneshot(upload("document_type", Some("photo-write-failure"))).await.unwrap();
                assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
                assert!(std::fs::read_dir(photo_path.parent().unwrap()).unwrap().next().is_none());
                assert!(sandbox.db.list_citizen_documents("GD", &cid).unwrap().is_empty());
                std::fs::remove_dir_all(root).unwrap();
            });
            authentication::login::with_test_admin(token, context, scenario).await;
        }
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

    #[test]
    fn real_name_documents_depend_on_person_type_and_age() {
        assert_eq!(required_real_name_documents(false, false), ["护照相片", "出生证明"]);
        assert_eq!(required_real_name_documents(false, true), ["护照相片", "监护人护照"]);
        assert_eq!(required_real_name_documents(true, false), ["证件照片"]);
        assert_eq!(required_real_name_documents(true, true), ["证件照片"]);
    }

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
