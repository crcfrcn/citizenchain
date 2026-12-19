// Finalized transaction indexing.

#[cfg(test)]
include!("../tests/indexer.rs");

// 组织链交易后台索引、结构化记录及公民端查询接口。 / Organization chain transaction background index, structured record and citizen-side query interface.

pub mod api {
    //! Indexer API 路由：按规范账户 ID 查询交易记录。 / Indexer API routing: query transaction records according to the standard account ID.

    use axum::{
        extract::{Path, Query, State},
        http::StatusCode,
        response::IntoResponse,
        Json,
    };
    use serde::{Deserialize, Serialize};

    use crate::{api_error, ApiResponse, AppState};

    use super::db;

    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    #[serde(rename_all = "camelCase")]
    pub(crate) struct TxQuery {
        pub limit: Option<i64>,
        pub before_id: Option<i64>,
        pub tx_type: Option<String>,
    }

    #[derive(Serialize)]
    #[serde(rename_all = "camelCase")]
    struct TxRecordOutput {
        id: i64,
        block_number: i64,
        tx_type: String,
        direction: &'static str,
        sender_account_id: Option<String>,
        recipient_account_id: Option<String>,
        amount_yuan: f64,
        fee_yuan: Option<f64>,
        block_timestamp: Option<String>,
    }

    #[derive(Serialize)]
    #[serde(rename_all = "camelCase")]
    struct TxListOutput {
        records: Vec<TxRecordOutput>,
        has_more: bool,
    }

    /// GET /api/app/accounts/{account_id}/transactions
    pub(crate) async fn account_transactions(
        State(state): State<AppState>,
        Path(account_id): Path<String>,
        Query(query): Query<TxQuery>,
    ) -> impl IntoResponse {
        let Some(account_id) = crate::crypto::pubkey::normalize_account_id(&account_id) else {
            return api_error(
                StatusCode::BAD_REQUEST,
                1001,
                "account_id must be lowercase 0x plus 64 hexadecimal characters",
            );
        };

        let limit = query.limit.unwrap_or(20).clamp(1, 100);
        // 多查一条以判断 has_more / Check one more to judge has_more
        let fetch_limit = limit + 1;

        let Some(genesis) = crate::chain_runtime::cached_chain_genesis_hash_hex() else {
            return api_error(
                StatusCode::SERVICE_UNAVAILABLE,
                1500,
                "wallet history is not ready",
            );
        };
        let result = state.db.with_client(|conn| {
            db::query_tx_records(
                conn,
                &genesis,
                &account_id,
                query.before_id,
                query.tx_type.as_deref(),
                fetch_limit,
            )
        });

        let rows = match result {
            Ok(r) => r,
            Err(err) => {
                tracing::warn!(error = %err, "query tx_records failed");
                return api_error(StatusCode::INTERNAL_SERVER_ERROR, 1500, "query failed");
            }
        };

        let has_more = rows.len() as i64 > limit;
        let rows_to_return = if has_more {
            &rows[..limit as usize]
        } else {
            &rows
        };

        let records: Vec<TxRecordOutput> = rows_to_return
            .iter()
            .map(|r| {
                let direction = determine_direction(
                    &account_id,
                    r.sender_account_id.as_deref(),
                    r.recipient_account_id.as_deref(),
                );
                TxRecordOutput {
                    id: r.id,
                    block_number: r.block_number,
                    tx_type: r.tx_type.clone(),
                    direction,
                    sender_account_id: r.sender_account_id.clone(),
                    recipient_account_id: r.recipient_account_id.clone(),
                    amount_yuan: r.amount_fen as f64 / 100.0,
                    fee_yuan: r.fee_fen.map(|f| f as f64 / 100.0),
                    block_timestamp: r.block_timestamp.map(|ts| ts.to_rfc3339()),
                }
            })
            .collect();

        Json(ApiResponse {
            code: 0,
            message: "ok".to_string(),
            data: TxListOutput { records, has_more },
        })
        .into_response()
    }

    /// 判断交易方向：out = 我是付款方，in = 我是收款方。 / Judge the transaction direction: out = I am the payer, in = I am the payee.
    fn determine_direction(my_account_id: &str, from: Option<&str>, to: Option<&str>) -> &'static str {
        if from.is_some_and(|f| f == my_account_id) {
            "out"
        } else if to.is_some_and(|t| t == my_account_id) {
            "in"
        } else {
            // 无 from/to 的系统事件（如 gov_issuance 汇总事件） / System events without from/to (such as gov_issue summary events)
            "info"
        }
    }
}
pub mod db {
    //! Indexer 数据库读写操作。 / Indexer database read and write operation.

    pub(crate) use onpsql::institution::wallet_index::{
        ensure_indexer_chain, insert_block_records, query_tx_records, read_last_indexed_block, TxRecordInsert,
    };

    #[cfg(test)]
    #[allow(clippy::unwrap_used)]
    mod tests {
        indexer_tests!(indexer_db);
    }

    /// 公共机构查询缓存；原投影实现整体迁移，CID及行政区接口不变。 / Public institutions query cache; the original projection realizes the overall migration, and the CID and administrative interface remain unchanged.
    pub mod government {
        //! 公权机构链上投影服务。 / On-chain projection service of public authorities.
        //!
        //! 公权机构唯一真源是链上 `PublicEntity::Institutions` 与 / The only true source of public authority institutions is `PublicEntity::Institutions` on the chain and
        //! `PublicEntity::InstitutionAccounts`。OnState PostgreSQL 只保存查询缓存: / `PublicEntity::InstitutionAccounts`. OnState PostgreSQL only saves the query cache:
        //! 启动或显式同步时全量读取链上 storage,只把链上存在的机构投影到本地。 / When starting or explicitly synchronizing, read the entire storage on the chain, and only project the mechanism on the chain to the local area.
        //! 行政区 `china.sqlite` 仅用于校验/补充省市镇索引,不得反向生成机构。 / The administrative district `china.sqlite` is only used to verify/supplement provincial and municipal indexes, and cannot be reverse-generated institutions.

        use std::collections::{BTreeMap, BTreeSet};

        use crate::cid::{code, parse_cid_number_parts};
        use crate::institutions::{
            EDUCATION_TYPE_CITY_CITIZEN_EDU_COMMITTEE, EDUCATION_TYPE_NATIONAL_CITIZEN_EDU_COMMITTEE,
        };
        use crate::Db;
        use crate::chain_runtime;

        pub(crate) use onpsql::institution::government_projection::{
            ChainProjectionSnapshot, GovChainProjectionReport,
        };
        use onpsql::institution::government_projection::{
            self as storage, ChainAccountProjection, ChainInstitutionProjection,
        };

        /// 当前链上投影版本。HTTP 列表接口只把它作为缓存游标回传,不再表达本地生成目录版本。 / The current on-chain projection version. The HTTP list interface only transmits it back as a cache cursor and no longer expresses the locally generated directory version.
        pub fn current_chain_projection_version(db: &Db) -> Option<String> {
            current_chain_projection_snapshot(db).map(|snapshot| {
                format!(
                    "{}:{}:{}:{}:{}",
                    snapshot.chain_genesis_hash,
                    snapshot.chain_block_hash,
                    snapshot
                        .chain_block_number
                        .map(|v| v.to_string())
                        .unwrap_or_default(),
                    snapshot.item_count,
                    snapshot.account_count
                )
            })
        }

        /// 当前链上投影锚点。CitizenApp 只把它作为缓存版本/校验线索,不把 OnState 当真源。 / The current chain projected anchor point. CitizenApp only uses it as a cache version/check clue, and does not regard OnState as the real source.
        pub(crate) fn current_chain_projection_snapshot(db: &Db) -> Option<ChainProjectionSnapshot> {
            db.with_client(storage::snapshot).ok().flatten()
        }

        pub fn chain_projection_ready(db: &Db) -> Result<bool, String> {
            db.with_client(storage::ready)
        }

        /// 检查本地公权机构投影是否已经对应当前链 finalized head。 / Check whether the projection of the local public authority has corresponded to the current chain finalized head.
        ///
        /// 本地 PostgreSQL 只是链上 `PublicEntity` 的查询缓存。启动时先读取链锚点, / Local PostgreSQL is just a query cache of `PublicEntity` on the chain. Read the chain anchor point first when starting,
        /// 只有 genesis/finalized head/count 都匹配时才跳过全量同步;任一不匹配就重新读链。 / Skip the full synchronization only when genesis/finalized head/count match; re-read the chain if there is any mismatch.
        pub(crate) fn chain_projection_matches_current_head_blocking(db: &Db) -> Result<bool, String> {
            let chain_genesis_hash = chain_runtime::cached_chain_genesis_hash_hex()
                .ok_or_else(|| "chain genesis hash not initialized".to_string())?;
            let rt = tokio::runtime::Runtime::new()
                .map_err(|e| format!("build gov projection anchor runtime failed: {e}"))?;
            let anchor = rt.block_on(chain_runtime::fetch_finalized_anchor())?;
            db.with_client(|conn| {
                storage::matches_anchor(conn, &chain_genesis_hash, &anchor.block_hash, anchor.block_number)
            })
        }

        /// 从链上唯一真源同步公权机构投影。 / Synchronous public power agency projection from the only true source on the chain.
        pub(crate) fn sync_gov_chain_projection_blocking(
            db: &Db,
        ) -> Result<GovChainProjectionReport, String> {
            let rt = tokio::runtime::Runtime::new()
                .map_err(|e| format!("build gov projection sync runtime failed: {e}"))?;
            let (chain_genesis_hash, anchor, (institutions, accounts)) = rt.block_on(async {
                let finalized = chain_runtime::FinalizedChainView::connect().await?;
                let genesis = format!("{:#x}", finalized.client.genesis_hash());
                let anchor = chain_runtime::ChainFinalizedAnchor {
                    block_hash: format!("{:#x}", finalized.block_hash),
                    block_number: i64::from(finalized.block_number),
                };
                let projection = read_chain_projection(&finalized).await?;
                Ok::<_, String>((genesis, anchor, projection))
            })?;
            db.with_client(move |conn| storage::write_projection(
                conn, chain_genesis_hash, anchor.block_hash, anchor.block_number, institutions, accounts,
            ))
        }

        async fn read_chain_projection(
            finalized: &chain_runtime::FinalizedChainView,
        ) -> Result<(Vec<ChainInstitutionProjection>, Vec<ChainAccountProjection>), String> {
            let mut institution_error: Option<String> = None;
            let mut institutions = Vec::new();
            chain_runtime::for_each_chain_institution_at(finalized, |cid, info| {
                if institution_error.is_some() {
                    return;
                }
                match parse_chain_institution(cid, info) {
                    Ok(item) => institutions.push(item),
                    Err(err) => institution_error = Some(err),
                }
            })
            .await?;
            if let Some(err) = institution_error {
                return Err(err);
            }
            // 链上公权机构 CID 必须唯一;重复即投影数据被污染,拒绝写库。 / The CID of the on-chain authority must be unique; repetition means that the projection data is contaminated and the library is refused to be written.
            assert_no_duplicate_chain_cids(&institutions)?;

            let scope_by_cid = institutions
                .iter()
                .map(|item| {
                    (
                        item.cid_number.clone(),
                        (
                            item.province_code.clone(),
                            storage::normalized_city_code(item.city_code.as_str()),
                        ),
                    )
                })
                .collect::<BTreeMap<_, _>>();
            let mut account_error: Option<String> = None;
            let mut accounts = Vec::new();
            chain_runtime::for_each_chain_institution_account_at(finalized, |item| {
                if account_error.is_some() {
                    return;
                }
                match parse_chain_account(item, &scope_by_cid) {
                    Ok(account) => accounts.push(account),
                    Err(err) => account_error = Some(err),
                }
            })
            .await?;
            if let Some(err) = account_error {
                return Err(err);
            }

            Ok((institutions, accounts))
        }

        fn parse_chain_institution(
            cid_bytes: Vec<u8>,
            info: chain_runtime::OnChainInstitution,
        ) -> Result<ChainInstitutionProjection, String> {
            let cid_number = String::from_utf8(cid_bytes)
                .map_err(|_| "chain institution cid_number must be utf-8".to_string())?;
            let parts = parse_cid_number_parts(cid_number.as_str())
                .map_err(|e| format!("chain institution cid_number {cid_number} invalid: {e}"))?;
            if !code::is_public_legal_code(&parts.institution) {
                return Err(format!(
                    "chain institution cid_number {cid_number} is not public legal code"
                ));
            }
            let code_from_storage =
                trim_institution_code(info.institution_code.as_slice()).map_err(|e| {
                    format!(
                        "chain institution {cid_number} {e}, raw={:?}",
                        info.institution_code
                    )
                })?;
            if code_from_storage != parts.institution_code_text {
                return Err(format!(
                    "chain institution {cid_number} code mismatch: cid={} storage={}",
                    parts.institution_code_text, code_from_storage
                ));
            }
            let province_code = parts
                .r5
                .get(0..2)
                .ok_or_else(|| format!("chain institution {cid_number} missing province code"))?
                .to_string();
            let city_code = parts
                .r5
                .get(2..5)
                .ok_or_else(|| format!("chain institution {cid_number} missing city code"))?
                .to_string();
            let town_code = String::from_utf8(info.town_code)
                .map_err(|_| format!("chain institution {cid_number} town_code must be utf-8"))?;
            let is_town_institution = matches!(
                code::admin_level(&parts.institution),
                Some(code::AdminLevel::Town)
            );
            if is_town_institution && town_code.trim().is_empty() {
                return Err(format!(
                    "chain town institution {cid_number} missing town_code"
                ));
            }
            if !is_town_institution && !town_code.trim().is_empty() {
                return Err(format!(
                    "chain non-town institution {cid_number} has town_code"
                ));
            }
            let (family_name, given_name, representative_cid, representative_account) = match info
                .legal_representative
            {
                Some(value) => (
                    Some(String::from_utf8(value.family_name).map_err(|_| {
                        format!("chain institution {cid_number} family_name must be utf-8")
                    })?),
                    Some(String::from_utf8(value.given_name).map_err(|_| {
                        format!("chain institution {cid_number} given_name must be utf-8")
                    })?),
                    Some(String::from_utf8(value.cid_number).map_err(|_| {
                        format!("chain institution {cid_number} legal representative cid must be utf-8")
                    })?),
                    value
                        .account_id
                        .map(|account| format!("0x{}", hex::encode(account))),
                ),
                None => (None, None, None, None),
            };
            Ok(ChainInstitutionProjection {
                full_name: String::from_utf8(info.full_name).map_err(|_| {
                    format!("chain institution {cid_number} full_name must be utf-8")
                })?,
                short_name: String::from_utf8(info.short_name).map_err(|_| {
                    format!("chain institution {cid_number} short_name must be utf-8")
                })?,
                full_name_zh: String::from_utf8(info.full_name_zh).map_err(|_| "institution name is not UTF-8")?,
                short_name_zh: String::from_utf8(info.short_name_zh).map_err(|_| "institution name is not UTF-8")?,
                full_name_en: String::from_utf8(info.full_name_en).map_err(|_| "institution name is not UTF-8")?,
                short_name_en: String::from_utf8(info.short_name_en).map_err(|_| "institution name is not UTF-8")?,
                category: "GOV_INSTITUTION",
                p1: if parts.profit { "1" } else { "0" }.to_string(),
                province_code,
                city_code,
                town_code,
                institution_code: parts.institution_code_text,
                education_type: education_type_for_code(&code_from_storage).map(str::to_string),
                family_name,
                given_name,
                representative_cid,
                representative_account,
                cid_number,
            })
        }

        fn parse_chain_account(
            item: chain_runtime::OnChainInstitutionAccount,
            scope_by_cid: &BTreeMap<String, (String, Option<String>)>,
        ) -> Result<ChainAccountProjection, String> {
            let cid_number = String::from_utf8(item.cid_number)
                .map_err(|_| "chain account cid_number must be utf-8".to_string())?;
            let account_name = String::from_utf8(item.account_name)
                .map_err(|_| format!("chain account {cid_number} account_name must be utf-8"))?;
            let Some((province_code, city_code)) = scope_by_cid.get(cid_number.as_str()) else {
                return Err(format!(
                    "chain account {cid_number}/{account_name} has no chain institution"
                ));
            };
            Ok(ChainAccountProjection {
                cid_number,
                province_code: province_code.clone(),
                city_code: city_code.clone(),
                account_name,
                account_id: format!("0x{}", hex::encode(item.account_id)),
            })
        }

        fn education_type_for_code(institution_code: &str) -> Option<&'static str> {
            match institution_code {
                "NED" => Some(EDUCATION_TYPE_NATIONAL_CITIZEN_EDU_COMMITTEE),
                "CEDU" => Some(EDUCATION_TYPE_CITY_CITIZEN_EDU_COMMITTEE),
                _ => None,
            }
        }



        fn trim_institution_code(raw: &[u8]) -> Result<String, String> {
            let end = raw.iter().position(|b| *b == 0).unwrap_or(raw.len());
            let code = std::str::from_utf8(&raw[..end])
                .map_err(|_| "chain institution_code must be ascii".to_string())?
                .trim()
                .to_string();
            if code.is_empty() {
                return Err("chain institution_code is empty".to_string());
            }
            Ok(code)
        }

        fn assert_no_duplicate_chain_cids(
            institutions: &[ChainInstitutionProjection],
        ) -> Result<(), String> {
            let mut seen = BTreeSet::new();
            for item in institutions {
                if !seen.insert(item.cid_number.as_str()) {
                    return Err(format!(
                        "duplicate chain public institution {}",
                        item.cid_number
                    ));
                }
            }
            Ok(())
        }
    }
}
pub mod event_parser {
    //! 动态解码链上余额变动事件，转换为可持久化交易记录。 / Dynamically decode the balance change events on the chain and convert them into persistent transaction records.

    use chrono::{DateTime, TimeZone, Utc};
    use codec::Decode;
    use subxt::events::{EventDetails, Phase};
    use subxt::ext::scale_value::{At, Composite, Value};
    use subxt::PolkadotConfig;

    use super::db::TxRecordInsert;

    /// 将链上 32 字节 AccountId 规范化为全仓唯一账户标识。 / Normalize the 32-byte AccountId on the chain as a unique account identification for the whole warehouse.
    fn account_id_text(bytes: &[u8; 32]) -> String {
        format!("0x{}", hex::encode(bytes))
    }

    /// 从 subxt scale_value::Value 提取 32 字节 AccountId。 / Extract 32-byte AccountId from subxt scale_value::Value.
    ///
    /// AccountId 在 scale-value 中通常表示为一个包含 32 个 u8 primitive 的 unnamed composite。 / AccountId is usually represented by an unnamed composite containing 32 u8 primitives in scale-value.
    fn extract_account_id<T>(val: &Value<T>) -> Option<[u8; 32]> {
        // 尝试从 composite 中提取 32 字节 / Try to extract 32 bytes from composite
        match &val.value {
            subxt::ext::scale_value::ValueDef::Composite(composite) => {
                extract_bytes_from_composite(composite)
            }
            _ => None,
        }
    }

    /// 从 Composite 提取 32 字节。 / Extract 32 bytes from Composite.
    fn extract_bytes_from_composite<T>(composite: &Composite<T>) -> Option<[u8; 32]> {
        byte_sequence(composite)?.try_into().ok()
    }

    /// scale-value 保留 AccountId32/BoundedVec 单字段包装；只解包真实单字段 composite。 / Scale-value retains AccountId32/BoundedVec single-field packaging; only unpacks the real single-field composite.
    fn byte_sequence<T>(composite: &Composite<T>) -> Option<Vec<u8>> {
        let values: Vec<_> = composite.values().collect();
        if values.len() == 1 {
            if let subxt::ext::scale_value::ValueDef::Composite(inner) = &values[0].value {
                return byte_sequence(inner);
            }
        }
        values
            .into_iter()
            .map(|value| u8::try_from(value.as_u128()?).ok())
            .collect()
    }

    /// 从 subxt Value 提取 u128 金额。 / Withdraw the amount of u128 from subxt Value.
    fn extract_balance<T>(val: &Value<T>) -> Option<u128> {
        val.as_u128()
    }

    /// 从事件字段(BoundedVec<u8> = u8 序列 Composite)提取 CID 号字符串。 / Extract the CID number string from the event field (BoundedVec<u8> = u8 sequence Composite).
    fn extract_cid_number<T>(val: &Value<T>) -> Option<String> {
        match &val.value {
            subxt::ext::scale_value::ValueDef::Composite(composite) => {
                String::from_utf8(byte_sequence(composite)?).ok()
            }
            _ => None,
        }
    }

    /// 扫描一个区块的事件,收集需要投影的公民/私权机构 CID(供 indexer 增量投影)。 / Scan the event of a block to collect the citizen/private authority CID that needs to be projected (for indexer incremental projection).
    ///
    /// `Identity` 事件的 `cid_number` = 目标公民;`PrivateEntity` 事件的 `cid_number` = / `cid_number` of `Identity` event = target citizen; `cid_number` of `PrivateEntity` event =
    /// 目标机构。返回去重后的 (公民 CID, 私权机构 CID)。作用域过滤由投影层按 residence/CID 市码判定。 / Target institution. After returning to the weight (citizen CID, private authority CID). The scope filter is determined by the projection layer according to the residence/CID city code.
    pub fn collect_entity_projection_cids(
        events: &subxt::events::Events<PolkadotConfig>,
    ) -> Result<(Vec<String>, Vec<String>), String> {
        let mut citizen_cids = Vec::new();
        let mut institution_cids = Vec::new();
        let mut decoded = 0u32;
        // 从真实字节解码长度前缀；Subxt的零事件回退不能吞掉损坏前缀。 / Decode the length prefix from the real byte; the zero event return of Subxt cannot swallow the damaged prefix.
        let mut cursor = events.bytes();
        if !cursor.is_empty() {
            codec::Compact::<u32>::decode(&mut cursor)
                .map_err(|e| format!("decode event count failed: {e}"))?;
        }
        let mut consumed = events.bytes().len() - cursor.len();
        for event_result in events.iter() {
            decoded += 1;
            let event = event_result.map_err(|e| format!("decode entity event failed: {e}"))?;
            consumed += event.bytes().len();
            let target = match event.pallet_name() {
                "Identity" => &mut citizen_cids,
                "PrivateEntity" => &mut institution_cids,
                _ => continue,
            };
            let fields = event
                .field_values()
                .map_err(|e| format!("decode entity fields failed: {e}"))?;
            // 与实体无关的事件可以没有 CID；存在 CID 字段却不可解码必须阻止游标前移。 / Events that are not related to the entity can be without CID; if there is a CID field but cannot be decoded, the cursor must be prevented from moving forward.
            if let Some(value) = fields.at("cid_number") {
                target.push(extract_cid_number(value).ok_or("invalid entity CID event field")?);
            }
        }
        if decoded != events.len() || consumed != events.bytes().len() {
            return Err("entity event count does not match encoded vector".into());
        }
        citizen_cids.sort();
        citizen_cids.dedup();
        institution_cids.sort();
        institution_cids.dedup();
        Ok((citizen_cids, institution_cids))
    }

    /// 数据库金额必须可无损表示；越界视为解析错误，禁止截断金额后推进进度。 / The amount of the database must be represented without loss; crossing the boundary is considered as an analysis error, and it is forbidden to advance the progress after cutting off the amount.
    fn balance_to_i64(amount: u128) -> Option<i64> {
        i64::try_from(amount).ok()
    }

    /// 解析一个区块的所有事件，返回需要写入的交易记录。 / Parse all the events in a block and return the transaction records that need to be written.
    pub(crate) fn parse_block_events(
        events: &subxt::events::Events<PolkadotConfig>,
        block_number: i64,
        block_timestamp_ms: Option<u64>,
    ) -> Result<Vec<TxRecordInsert>, String> {
        let block_ts = block_timestamp_ms
            .map(|ms| {
                let ms = i64::try_from(ms).map_err(|_| "block timestamp exceeds database capacity")?;
                Utc.timestamp_millis_opt(ms)
                    .single()
                    .ok_or("invalid block timestamp")
            })
            .transpose()?;

        let mut records = Vec::new();

        let mut decoded = 0u32;
        // 从真实字节解码长度前缀；Subxt的零事件回退不能吞掉损坏前缀。 / Decode the length prefix from the real byte; the zero event return of Subxt cannot swallow the damaged prefix.
        let mut cursor = events.bytes();
        if !cursor.is_empty() {
            codec::Compact::<u32>::decode(&mut cursor)
                .map_err(|e| format!("decode event count failed: {e}"))?;
        }
        let mut consumed = events.bytes().len() - cursor.len();
        for (event_index, event_result) in events.iter().enumerate() {
            decoded += 1;
            let event = event_result.map_err(|error| {
                format!(
                    "decode indexed event failed at block {block_number} event {event_index}: {error}"
                )
            })?;

            consumed += event.bytes().len();
            let pallet = event.pallet_name();
            let variant = event.variant_name();
            let ext_idx = match event.phase() {
                Phase::ApplyExtrinsic(i) => {
                    Some(i16::try_from(i).map_err(|_| "extrinsic index exceeds database capacity")?)
                }
                _ => None,
            };

            if let Some(mut rec) =
                match_event(pallet, variant, &event, block_number, ext_idx, block_ts)?
            {
                rec.event_index =
                    i16::try_from(event_index).map_err(|_| "event index exceeds database capacity")?;
                records.push(rec);
            }
        }

        if decoded != events.len() || consumed != events.bytes().len() {
            return Err("indexed event count does not match encoded vector".into());
        }
        Ok(records)
    }

    /// 匹配单个事件，返回 Some(TxRecordInsert) 如果是余额变动事件。 / Match a single event and return Some(TxRecordInsert) if it is a balance change event.
    fn match_event(
        pallet: &str,
        variant: &str,
        event: &EventDetails<PolkadotConfig>,
        block_number: i64,
        extrinsic_index: Option<i16>,
        block_ts: Option<DateTime<Utc>>,
    ) -> Result<Option<TxRecordInsert>, String> {
        // 无关事件无需解析字段；已登记事件的字段缺失、类型错误或越界必须失败。 / Unrelated events do not need to parse fields; registered events must fail if the fields are missing, type incorrect or cross-boundary.
        if !matches!(
            (pallet, variant),
            ("Balances", "Transfer" | "Withdraw" | "Deposit")
                | ("FullnodeIssue", "FullnodeIssuanceIssued")
                | ("PrbBankIssue", "ProvincialBankInterestMinted")
                | ("ResolutionIssue", "ResolutionIssuanceExecuted")
                | ("CitizenIssue", "CertificationRewardIssued")
                | ("Multisig", "TransferExecuted")
                | ("Personal", "PersonalCreated" | "PersonalClosed" | "TransferExecuted")
                | ("Destroy", "DestroyExecuted")
        ) {
            return Ok(None);
        }
        let fields = event
            .field_values()
            .map_err(|error| format!("decode {pallet}::{variant} fields failed: {error}"))?;
        let record = (|| -> Option<TxRecordInsert> {
            match (pallet, variant) {
                // pallet_balances 模块，索引为 2。 / ─── pallet_balances (index 2) ──────────────────────────────
                ("Balances", "Transfer") => {
                    let from = fields.at("from").and_then(extract_account_id)?;
                    let to = fields.at("to").and_then(extract_account_id)?;
                    let amount = fields.at("amount").and_then(extract_balance)?;
                    Some(TxRecordInsert {
                        block_number,
                        extrinsic_index,
                        event_index: 0,
                        tx_type: "transfer",
                        sender_account_id: Some(account_id_text(&from)),
                        recipient_account_id: Some(account_id_text(&to)),
                        amount_fen: balance_to_i64(amount)?,
                        fee_fen: None,
                        block_timestamp: block_ts,
                    })
                }
                ("Balances", "Withdraw") => {
                    let who = fields.at("who").and_then(extract_account_id)?;
                    let amount = fields.at("amount").and_then(extract_balance)?;
                    Some(TxRecordInsert {
                        block_number,
                        extrinsic_index,
                        event_index: 0,
                        tx_type: "fee_withdraw",
                        sender_account_id: Some(account_id_text(&who)),
                        recipient_account_id: None,
                        amount_fen: balance_to_i64(amount)?,
                        fee_fen: None,
                        block_timestamp: block_ts,
                    })
                }
                ("Balances", "Deposit") => {
                    let who = fields.at("who").and_then(extract_account_id)?;
                    let amount = fields.at("amount").and_then(extract_balance)?;
                    Some(TxRecordInsert {
                        block_number,
                        extrinsic_index,
                        event_index: 0,
                        tx_type: "fee_deposit",
                        sender_account_id: None,
                        recipient_account_id: Some(account_id_text(&who)),
                        amount_fen: balance_to_i64(amount)?,
                        fee_fen: None,
                        block_timestamp: block_ts,
                    })
                }

                // fullnodeissue 模块，索引为 6。 / ─── fullnodeissue (index 6) ──────────────────────────
                ("FullnodeIssue", "FullnodeIssuanceIssued") => {
                    let wallet = fields
                        .at("reward_account_id")
                        .and_then(extract_account_id)?;
                    let amount = fields.at("amount").and_then(extract_balance)?;
                    Some(TxRecordInsert {
                        block_number,
                        extrinsic_index,
                        event_index: 0,
                        tx_type: "block_reward",
                        sender_account_id: None,
                        recipient_account_id: Some(account_id_text(&wallet)),
                        amount_fen: balance_to_i64(amount)?,
                        fee_fen: None,
                        block_timestamp: block_ts,
                    })
                }

                // prbbankissue 模块，索引为 5。 / ─── prbbankissue (index 5) ─────────────────────
                ("PrbBankIssue", "ProvincialBankInterestMinted") => {
                    let account = fields.at("account_id").and_then(extract_account_id)?;
                    let amount = fields.at("amount").and_then(extract_balance)?;
                    Some(TxRecordInsert {
                        block_number,
                        extrinsic_index,
                        event_index: 0,
                        tx_type: "bank_interest",
                        sender_account_id: None,
                        recipient_account_id: Some(account_id_text(&account)),
                        amount_fen: balance_to_i64(amount)?,
                        fee_fen: None,
                        block_timestamp: block_ts,
                    })
                }

                // resolutionissue 模块，索引为 8。 / ─── resolutionissue (index 8) ──────────────────────
                ("ResolutionIssue", "ResolutionIssuanceExecuted") => {
                    let total = fields.at("total_amount").and_then(extract_balance)?;
                    Some(TxRecordInsert {
                        block_number,
                        extrinsic_index,
                        event_index: 0,
                        tx_type: "gov_issuance",
                        sender_account_id: None,
                        recipient_account_id: None,
                        amount_fen: balance_to_i64(total)?,
                        fee_fen: None,
                        block_timestamp: block_ts,
                    })
                }

                // citizenissue 模块，索引为 11。 / ─── citizenissue (index 11) ───────────────────
                ("CitizenIssue", "CertificationRewardIssued") => {
                    let who = fields.at("account_id").and_then(extract_account_id)?;
                    let reward = fields.at("reward").and_then(extract_balance)?;
                    Some(TxRecordInsert {
                        block_number,
                        extrinsic_index,
                        event_index: 0,
                        tx_type: "lightnode_reward",
                        sender_account_id: None,
                        recipient_account_id: Some(account_id_text(&who)),
                        amount_fen: balance_to_i64(reward)?,
                        fee_fen: None,
                        block_timestamp: block_ts,
                    })
                }

                // multisig_transfer 模块，索引为 19。 / ─── multisig_transfer (index 19) ────────────────────────
                ("Multisig", "TransferExecuted") => {
                    let beneficiary = fields
                        .at("beneficiary_account_id")
                        .and_then(extract_account_id)?;
                    let amount = fields.at("amount").and_then(extract_balance)?;
                    let fee = fields.at("fee").and_then(extract_balance)?;
                    Some(TxRecordInsert {
                        block_number,
                        extrinsic_index,
                        event_index: 0,
                        tx_type: "proposal_transfer",
                        sender_account_id: None,
                        recipient_account_id: Some(account_id_text(&beneficiary)),
                        amount_fen: balance_to_i64(amount)?,
                        fee_fen: Some(balance_to_i64(fee)?),
                        block_timestamp: block_ts,
                    })
                }

                ("Personal", "TransferExecuted") => {
                    let source = fields.at("funding_account_id").and_then(extract_account_id)?;
                    let beneficiary = fields.at("beneficiary_account_id").and_then(extract_account_id)?;
                    let amount = fields.at("amount").and_then(extract_balance)?;
                    let fee = fields.at("fee").and_then(extract_balance)?;
                    Some(TxRecordInsert {
                        block_number, extrinsic_index, event_index: 0,
                        tx_type: "proposal_transfer",
                        sender_account_id: Some(account_id_text(&source)),
                        recipient_account_id: Some(account_id_text(&beneficiary)),
                        amount_fen: balance_to_i64(amount)?,
                        fee_fen: Some(balance_to_i64(fee)?),
                        block_timestamp: block_ts,
                    })
                }

                // personal 模块，索引为 7。 / ─── personal (index 7) ──────────────────────────
                // 个人多签创建/关闭按 Runtime 的真实事件名读取; / Personal multi-sign creation/close reading by the real event name of Runtime;
                // 机构多签的创建/关闭事件名为 InstitutionCreated/InstitutionClosed,本 indexer 不收录。 / The name of the creation/closure event of the institution's multi-sign is InstitutionCreated/InstitutionClosed, and this indexer is not included.
                ("Personal", "PersonalCreated") => {
                    let multisig = fields.at("account_id").and_then(extract_account_id)?;
                    let creator = fields
                        .at("creator_account_id")
                        .and_then(extract_account_id)?;
                    let amount = fields.at("amount").and_then(extract_balance)?;
                    let fee = fields.at("fee").and_then(extract_balance)?;
                    Some(TxRecordInsert {
                        block_number,
                        extrinsic_index,
                        event_index: 0,
                        tx_type: "institution_multisig_create",
                        sender_account_id: Some(account_id_text(&creator)),
                        recipient_account_id: Some(account_id_text(&multisig)),
                        amount_fen: balance_to_i64(amount)?,
                        fee_fen: Some(balance_to_i64(fee)?),
                        block_timestamp: block_ts,
                    })
                }
                ("Personal", "PersonalClosed") => {
                    let multisig = fields.at("account_id").and_then(extract_account_id)?;
                    let beneficiary = fields
                        .at("beneficiary_account_id")
                        .and_then(extract_account_id)?;
                    let amount = fields.at("amount").and_then(extract_balance)?;
                    let fee = fields.at("fee").and_then(extract_balance)?;
                    Some(TxRecordInsert {
                        block_number,
                        extrinsic_index,
                        event_index: 0,
                        tx_type: "institution_multisig_close",
                        sender_account_id: Some(account_id_text(&multisig)),
                        recipient_account_id: Some(account_id_text(&beneficiary)),
                        amount_fen: balance_to_i64(amount)?,
                        fee_fen: Some(balance_to_i64(fee)?),
                        block_timestamp: block_ts,
                    })
                }

                // destroy 模块，索引为 14。 / ─── destroy (index 14) ───────────────────────
                ("Destroy", "DestroyExecuted") => {
                    let amount = fields.at("amount").and_then(extract_balance)?;
                    Some(TxRecordInsert {
                        block_number,
                        extrinsic_index,
                        event_index: 0,
                        tx_type: "fund_destroy",
                        sender_account_id: None,
                        recipient_account_id: None,
                        amount_fen: balance_to_i64(amount)?,
                        fee_fen: None,
                        block_timestamp: block_ts,
                    })
                }

                _ => None,
            }
        })();
        record.map(Some).ok_or_else(|| {
            format!("invalid required fields in {pallet}::{variant} at block {block_number}")
        })
    }

    #[cfg(test)]
    #[allow(clippy::unwrap_used)]
    mod tests {
        indexer_tests!(indexer_event_parser);
    }
}
pub mod worker {
    //! Indexer 后台 worker：持续订阅链上区块，解析事件，写入数据库。 / Indexer background worker: continuously subscribe to blocks on the chain, parse events, and write to the database.

    use std::time::Duration;

    use subxt::backend::legacy::LegacyRpcMethods;
    use subxt::ext::scale_value::At;
    use subxt::{OnlineClient, PolkadotConfig};
    use tracing::{error, info, warn};

    use crate::Db;

    use super::db;
    use super::event_parser;

    /// Indexer 后台任务入口。在 platform/security/server.rs 中通过 `tokio::spawn` 启动。 / Indexer background task entrance. Start through `tokio::spawn` in platform/security/server.rs.
    pub(crate) async fn indexer_worker(db_pool: Db) {
        let ws_url = match crate::chain_url::chain_ws_url() {
            Ok(url) => url,
            Err(err) => {
                warn!("indexer disabled: {err}");
                return;
            }
        };

        info!(url = %ws_url, "indexer worker starting");

        // 带 backoff 的重连循环 / Reconnection cycle with backoff
        let mut backoff_secs = 2u64;
        loop {
            match run_indexer_loop(&ws_url, &db_pool).await {
                Ok(()) => {
                    info!("indexer loop exited normally, restarting in {backoff_secs}s");
                }
                Err(err) => {
                    // 链节点未启动是允许的降级状态,只提示后台索引稍后重试。 / If the chain node is not started, it is a allowed downgrade state, and only prompts the background index to try again later.
                    if err.contains("connect rpc") {
                        warn!(
                            error = %err,
                            retry_in = backoff_secs,
                            "indexer chain rpc unavailable, will retry"
                        );
                    } else {
                        error!(
                            error = %err,
                            retry_in = backoff_secs,
                            "indexer loop failed, will retry"
                        );
                    }
                }
            }
            tokio::time::sleep(Duration::from_secs(backoff_secs)).await;
            backoff_secs = (backoff_secs * 2).min(60);
        }
    }

    /// 主索引循环：连接链，追赶历史区块，然后订阅新区块。 / Main index loop: connect the chain, catch up with the historical block, and then subscribe to the new block.
    async fn run_indexer_loop(ws_url: &str, db_pool: &Db) -> Result<(), String> {
        let rpc_client = crate::chain_url::rpc_client(ws_url)
            .await
            .map_err(|e| format!("connect rpc: {e}"))?;
        let rpc = LegacyRpcMethods::<PolkadotConfig>::new(rpc_client.clone());
        let client = OnlineClient::<PolkadotConfig>::from_rpc_client(rpc_client)
            .await
            .map_err(|e| format!("connect to chain: {e}"))?;

        info!("indexer connected to chain");

        let genesis = format!("{:#x}", client.genesis_hash());
        db_pool.with_client(|conn| db::ensure_indexer_chain(conn, &genesis))?;

        // 读取已核实的当前索引进度 / Read the verified current index progress
        let last_indexed = db_pool.with_client(db::read_last_indexed_block)?;
        info!(last_indexed_block = last_indexed, "indexer resuming");

        // 获取链上最新已最终化区块 / Get the latest finalized block on the chain
        let finalized_hash = rpc
            .chain_get_finalized_head()
            .await
            .map_err(|e| format!("fetch finalized head: {e}"))?;
        let finalized_header = rpc
            .chain_get_header(Some(finalized_hash))
            .await
            .map_err(|e| format!("fetch finalized header: {e}"))?
            .ok_or("finalized header not found")?;
        let latest_number = i64::from(finalized_header.number);
        if last_indexed > latest_number {
            return Err("wallet index progress is ahead of finalized chain".into());
        }
        info!(latest_finalized = latest_number, "chain tip");

        // 追赶历史区块 / Catch up with the historical block
        let mut next_block = last_indexed + 1;
        if next_block <= latest_number {
            info!(
                from = next_block,
                to = latest_number,
                "catching up historical blocks"
            );
        }
        while next_block <= latest_number {
            let hash = rpc
                .chain_get_block_hash(Some((next_block as u32).into()))
                .await
                .map_err(|e| format!("fetch block hash #{next_block}: {e}"))?
                .ok_or_else(|| format!("block #{next_block} not found"))?;
            process_block_at_hash(&client, db_pool, next_block, hash, &genesis).await?;
            if next_block % 1000 == 0 {
                info!(block = next_block, "indexer catch-up progress");
            }
            next_block += 1;
        }

        info!("indexer caught up, subscribing to new blocks");

        // 订阅已最终化的区块 / Subscribe to the finalized block
        let mut block_sub = client
            .blocks()
            .subscribe_finalized()
            .await
            .map_err(|e| format!("subscribe finalized blocks: {e}"))?;

        loop {
            let block = match block_sub.next().await {
                Some(Ok(b)) => b,
                Some(Err(e)) => return Err(format!("block subscription: {e}")),
                None => return Err("block subscription ended unexpectedly".to_string()),
            };
            let block_num = block.number() as i64;

            // 跳过已索引的区块 / Skip the indexed blocks
            let current_last = db_pool.with_client(db::read_last_indexed_block)?;
            if block_num <= current_last {
                continue;
            }

            // 按顺序处理缺失的区块 / Process the missing blocks in order
            let mut n = current_last + 1;
            while n < block_num {
                let hash = rpc
                    .chain_get_block_hash(Some((n as u32).into()))
                    .await
                    .map_err(|e| format!("fetch block hash #{n}: {e}"))?
                    .ok_or_else(|| format!("block #{n} not found"))?;
                process_block_at_hash(&client, db_pool, n, hash, &genesis).await?;
                n += 1;
            }

            // 处理当前区块（已有 block 对象） / Handle the current block (already block object)
            let events = block
                .events()
                .await
                .map_err(|e| format!("fetch events #{block_num}: {e}"))?;
            let block_ts = extract_block_timestamp_from_block(&block).await;
            let records = event_parser::parse_block_events(&events, block_num, block_ts)?;
            db_pool.with_client(|conn| {
                db::insert_block_records(
                    conn,
                    block_num,
                    &genesis,
                    &format!("{:#x}", block.hash()),
                    &format!("{:#x}", block.header().parent_hash),
                    &records,
                )
            })?;
        }
    }

    /// 通过 block hash 处理单个区块。 / Handle a single block through block hash.
    async fn process_block_at_hash(
        client: &OnlineClient<PolkadotConfig>,
        db_pool: &Db,
        block_number: i64,
        block_hash: subxt::utils::H256,
        genesis: &str,
    ) -> Result<(), String> {
        let block = client
            .blocks()
            .at(block_hash)
            .await
            .map_err(|e| format!("fetch block #{block_number}: {e}"))?;

        let events = block
            .events()
            .await
            .map_err(|e| format!("fetch events #{block_number}: {e}"))?;

        let block_ts = extract_block_timestamp_from_block(&block).await;
        let records = event_parser::parse_block_events(&events, block_number, block_ts)?;
        db_pool.with_client(|conn| {
            db::insert_block_records(
                conn,
                block_number,
                genesis,
                &format!("{block_hash:#x}"),
                &format!("{:#x}", block.header().parent_hash),
                &records,
            )
        })?;

        Ok(())
    }

    /// 绑定后无需等断链或新区块；独立投影循环每五秒重新确认当前绑定和持久游标。 / After binding, there is no need to wait for the broken chain or new block; the independent projection loop reconfirms the current binding and persistent cursor every five seconds.

    /// 从区块的 extrinsics 中提取 Timestamp::set 的值。 / Extract the value of Timestamp::set from the extrinsics of the block.
    async fn extract_block_timestamp_from_block(
        block: &subxt::blocks::Block<PolkadotConfig, OnlineClient<PolkadotConfig>>,
    ) -> Option<u64> {
        use subxt::ext::scale_value::Value;

        let extrinsics = block.extrinsics().await.ok()?;
        for ext in extrinsics.iter() {
            let pallet = ext.pallet_name().ok()?;
            let variant = ext.variant_name().ok()?;
            if pallet == "Timestamp" && variant == "set" {
                if let Ok(fields) = ext.field_values() {
                    let now_val: Option<&Value<u32>> = fields.at("now");
                    return now_val.and_then(|v| v.as_u128()).map(|v| v as u64);
                }
            }
        }
        None
    }

    /// 公共绑定机构每五秒刷新，与注册局模块是否装载无关。 / The public binding agency refreshes every five seconds, regardless of whether the registry module is loaded.
    pub(crate) async fn bound_institution_projection_worker(db: Db) {
        loop {
            if let Err(error) = crate::institutions::refresh_bound_institution(&db).await {
                warn!(error = %error, "bound institution projection paused");
            }
            tokio::time::sleep(Duration::from_secs(5)).await;
        }
    }
}

pub(crate) use worker::{bound_institution_projection_worker, indexer_worker};

pub(crate) fn init_chain_genesis_hash_blocking() -> Result<(), String> {
    let rt = tokio::runtime::Runtime::new()
        .map_err(|e| format!("build chain genesis init runtime failed: {e}"))?;
    rt.block_on(crate::chain_runtime::init_genesis_hash_from_chain())
}

pub(crate) fn log_gov_projection_report(
    label: &'static str,
    report: &db::government::GovChainProjectionReport,
) {
    tracing::info!(
        chain_institutions = report.chain_institutions,
        chain_accounts = report.chain_accounts,
        local_institutions = report.local_institutions,
        local_accounts = report.local_accounts,
        institution_rows_changed = report.institution_rows_changed,
        account_rows_changed = report.account_rows_changed,
        obsolete_subjects_removed = report.obsolete_subjects_removed,
        obsolete_accounts_removed = report.obsolete_accounts_removed,
        chain_genesis_hash = %report.chain_genesis_hash,
        label,
        "cid gov chain projection synced"
    );
}

pub(crate) fn run_gov_chain_projection_command(state: &crate::AppState, command: crate::security::BackendCommand) -> bool {
    use crate::security::BackendCommand;
    match command {
        BackendCommand::Serve => false,
        BackendCommand::AuditChainCatalog => {
            init_chain_genesis_hash_blocking()
                .unwrap_or_else(|e| panic!("init chain genesis hash failed: {e}"));
            state
                .modules
                .local
                .as_ref()
                .map(|module| module.audit_catalog())
                .unwrap_or_else(|| Err("catalog audit requires its module".into()))
                .unwrap_or_else(|e| panic!("audit-chain-catalog failed: {e}"));
            true
        }
        BackendCommand::SyncGov => {
            init_chain_genesis_hash_blocking()
                .unwrap_or_else(|e| panic!("init chain genesis hash failed: {e}"));
            let report =
                crate::indexer::db::government::sync_gov_chain_projection_blocking(&state.db)
                    .unwrap_or_else(|e| panic!("sync-gov failed: {e}"));
            log_gov_projection_report("sync-gov", &report);
            true
        }
        BackendCommand::PurgeLegacyCid { dry_run } => {
            crate::security::run_purge_legacy_cid(state, dry_run);
            true
        }
        BackendCommand::PurgeOrphanInstitutions {
            dry_run,
            backup_path,
        } => {
            crate::security::run_purge_orphan_institutions(state, dry_run, backup_path.as_deref());
            true
        }
    }
}
