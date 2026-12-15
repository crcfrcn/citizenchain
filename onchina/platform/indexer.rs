// Finalized transaction indexing.

#[cfg(test)]
include!("tests/indexer.rs");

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

    use chrono::{DateTime, Utc};
    use postgres::Client;

    const WALLET_INDEX_KEY: &str = "wallet-transactions";

    /// 进度、链身份和完整解析锚点只归同一projection行，记录与锚点同事务提交。 / The progress, chain identity and complete parsing anchor points only belong to the same projection line, and the record and anchor point are submitted to the same transaction.
    /// 旧数据没有锚点时明确要求补录，不能把旧进度自动当成完整。 / When there is no anchor point for the old data, supplementary recording is clearly required, and the old progress cannot be automatically regarded as complete.
    pub(crate) fn ensure_indexer_chain(conn: &mut Client, genesis: &str) -> Result<(), String> {
        let mut tx = conn
            .transaction()
            .map_err(|e| format!("begin index anchor failed: {e}"))?;
        let anchor=tx.query_opt("SELECT genesis_hash,block_hash,block_number,state_code FROM projection WHERE projection_key=$1 FOR UPDATE", &[&WALLET_INDEX_KEY]).map_err(|e| format!("read index anchor failed: {e}"))?;
        if let Some(anchor) = anchor {
            let chain: String = anchor.get(0);
            let hash: String = anchor.get(1);
            let number: Option<i64> = anchor.get(2);
            let state: String = anchor.get(3);
            if chain != genesis
                || number.is_none_or(|number| number < 0)
                || hash.is_empty()
                || state != "OK"
            {
                return Err("wallet index anchor invalid; explicit repair required".into());
            }
        } else {
            let count: i64 = tx
                .query_one("SELECT COUNT(*) FROM \"transaction\"", &[])
                .map_err(|e| e.to_string())?
                .get(0);
            if count != 0 {
                return Err(
                    "wallet index has unverified historical data; explicit bounded backfill required"
                        .into(),
                );
            }
            tx.execute("INSERT INTO projection(projection_key,genesis_hash,block_hash,block_number,item_count,account_count,state_code,synced_at) VALUES($1,$2,$2,0,0,0,'OK',now())", &[&WALLET_INDEX_KEY,&genesis]).map_err(|e| format!("initialize index anchor failed: {e}"))?;
        }
        tx.commit()
            .map_err(|e| format!("commit index anchor failed: {e}"))
    }

    /// 一条待写入的交易记录。 / A transaction record to be written.
    pub(crate) struct TxRecordInsert {
        pub block_number: i64,
        pub extrinsic_index: Option<i16>,
        pub event_index: i16,
        pub tx_type: &'static str,
        pub sender_account_id: Option<String>,
        pub recipient_account_id: Option<String>,
        pub amount_fen: i64,
        pub fee_fen: Option<i64>,
        pub block_timestamp: Option<DateTime<Utc>>,
    }

    /// 从唯一投影锚点读取当前索引高度。 / Read the current index height from the unique projection anchor point.
    pub(crate) fn read_last_indexed_block(conn: &mut Client) -> Result<i64, String> {
        let row = conn
            .query_one(
                "SELECT block_number FROM projection WHERE projection_key=$1 AND state_code='OK'",
                &[&WALLET_INDEX_KEY],
            )
            .map_err(|e| format!("read index anchor failed: {e}"))?;
        row.try_get::<_, Option<i64>>(0)
            .map_err(|e| e.to_string())?
            .filter(|number| *number >= 0)
            .ok_or_else(|| "wallet index height missing or invalid".into())
    }

    /// 在一个事务中批量写入一个区块的所有交易记录，并更新索引进度。 / Batch write all the transaction records of a block in one transaction and update the index progress.
    pub(crate) fn insert_block_records(
        conn: &mut Client,
        block_number: i64,
        genesis: &str,
        block_hash: &str,
        parent_hash: &str,
        records: &[TxRecordInsert],
    ) -> Result<(), String> {
        let mut tx = conn.transaction().map_err(|e| format!("begin tx: {e}"))?;

        let anchor = tx.query_opt("SELECT genesis_hash,block_hash,block_number,state_code FROM projection WHERE projection_key=$1 FOR UPDATE", &[&WALLET_INDEX_KEY])
            .map_err(|error| format!("lock index anchor failed: {error}"))?
            .ok_or("wallet index anchor missing")?;
        let saved_chain: String = anchor.get(0);
        let saved_hash: String = anchor.get(1);
        let saved_number: Option<i64> = anchor.get(2);
        let status: String = anchor.get(3);
        let last = saved_number
            .filter(|number| *number >= 0)
            .ok_or("wallet index height missing or invalid")?;
        if saved_chain != genesis || saved_hash.is_empty() || status != "OK" {
            return Err("wallet index anchor does not match progress".into());
        }
        if block_number == last && block_hash == saved_hash {
            return Ok(());
        }
        if last.checked_add(1) != Some(block_number) || parent_hash != saved_hash {
            return Err("wallet index block is noncontiguous or has a different parent".into());
        }

        for r in records {
            if r.block_number != block_number {
                return Err("indexed record belongs to another block".into());
            }
            tx.execute(
                "INSERT INTO \"transaction\"(block_number, extrinsic_index, event_index, tx_type, sender_account, recipient_account, amount_fen, fee_fen, block_timestamp)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
                &[
                    &r.block_number,
                    &r.extrinsic_index,
                    &r.event_index,
                    &r.tx_type,
                    &r.sender_account_id,
                    &r.recipient_account_id,
                    &r.amount_fen,
                    &r.fee_fen,
                    &r.block_timestamp,
                ],
            )
            .map_err(|e| format!("insert tx_record: {e}"))?;
        }

        tx.execute("UPDATE projection SET block_hash=$2,block_number=$3,item_count=$4,synced_at=now() WHERE projection_key=$1", &[&WALLET_INDEX_KEY,&block_hash,&block_number,&i64::try_from(records.len()).map_err(|_| "index batch too large")?])
            .map_err(|error| format!("update index anchor failed: {error}"))?;

        tx.commit().map_err(|e| format!("commit: {e}"))?;
        Ok(())
    }

    /// 查询某账户的交易记录（游标分页）。 / Query the transaction record of an account (cursor paging).
    pub(crate) fn query_tx_records(
        conn: &mut Client,
        genesis: &str,
        account_id: &str,
        before_id: Option<i64>,
        tx_type_filter: Option<&str>,
        limit: i64,
    ) -> Result<Vec<TxRecordRow>, String> {
        // 无可信锚点的旧历史不能继续作为完整钱包流水返回。 / The old history without a reliable anchor point cannot continue to be returned as a complete wallet.
        let verified: bool = conn.query_one("SELECT EXISTS(SELECT 1 FROM projection p WHERE p.projection_key=$1 AND p.genesis_hash=$2 AND p.state_code='OK' AND p.block_number IS NOT NULL AND p.block_number>=0 AND p.block_hash IS NOT NULL AND p.block_hash<>'')", &[&WALLET_INDEX_KEY,&genesis]).map_err(|e| e.to_string())?.get(0);
        if !verified {
            return Err("wallet history is unverified; explicit historical repair required".into());
        }
        // 动态构建 SQL 以支持可选的 tx_type 筛选 / Dynamically build SQL to support optional tx_type filtering
        let mut sql = String::from(
            "SELECT row_id, block_number, extrinsic_index, event_index, tx_type, \
         sender_account, recipient_account, amount_fen, fee_fen, block_timestamp \
         FROM \"transaction\" WHERE (sender_account=$1 OR recipient_account=$1)",
        );
        let mut param_idx = 2u32;

        if before_id.is_some() {
            sql.push_str(&format!(" AND id < ${param_idx}"));
            param_idx += 1;
        }

        // tx_type_filter 是逗号分隔的多值，展开为 IN 子句 / tx_type_filter is a comma-separated multi-value, which is expanded into an IN clause.
        let type_values: Vec<String>;
        if let Some(filter) = tx_type_filter {
            type_values = filter.split(',').map(|s| s.trim().to_string()).collect();
            if !type_values.is_empty() {
                let placeholders: Vec<String> = type_values
                    .iter()
                    .enumerate()
                    .map(|(i, _)| format!("${}", param_idx + i as u32))
                    .collect();
                sql.push_str(&format!(" AND tx_type IN ({})", placeholders.join(",")));
            }
        } else {
            type_values = Vec::new();
        }

        sql.push_str(&format!(
            " ORDER BY id DESC LIMIT ${0}",
            param_idx + type_values.len() as u32
        ));

        // 构建参数列表 / Build a list of parameters
        let mut params: Vec<Box<dyn postgres::types::ToSql + Sync>> = Vec::new();
        params.push(Box::new(account_id.to_string()));
        if let Some(bid) = before_id {
            params.push(Box::new(bid));
        }
        for tv in &type_values {
            params.push(Box::new(tv.clone()));
        }
        params.push(Box::new(limit));

        let param_refs: Vec<&(dyn postgres::types::ToSql + Sync)> =
            params.iter().map(|p| p.as_ref()).collect();

        let rows = conn
            .query(&sql, &param_refs)
            .map_err(|e| format!("query tx_records: {e}"))?;

        Ok(rows
            .iter()
            .map(|row| TxRecordRow {
                id: row.get(0),
                block_number: row.get(1),
                extrinsic_index: row.get(2),
                event_index: row.get(3),
                tx_type: row.get(4),
                sender_account_id: row.get(5),
                recipient_account_id: row.get(6),
                amount_fen: row.get(7),
                fee_fen: row.get(8),
                block_timestamp: row.get(9),
            })
            .collect())
    }

    // DB SELECT 列序投影:字段按 row.get(索引) 位置读入,保留以对齐查询列顺序。 / DB SELECT column order projection: The field is read according to the row.get (index) position and reserved to align the query column order.
    #[allow(dead_code)]
    pub(crate) struct TxRecordRow {
        pub id: i64,
        pub block_number: i64,
        pub extrinsic_index: Option<i16>,
        pub event_index: i16,
        pub tx_type: String,
        pub sender_account_id: Option<String>,
        pub recipient_account_id: Option<String>,
        pub amount_fen: i64,
        pub fee_fen: Option<i64>,
        pub block_timestamp: Option<DateTime<Utc>>,
    }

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
        //! `PublicEntity::InstitutionAccounts`。OnChina PostgreSQL 只保存查询缓存: / `PublicEntity::InstitutionAccounts`. OnChina PostgreSQL only saves the query cache:
        //! 启动或显式同步时全量读取链上 storage,只把链上存在的机构投影到本地。 / When starting or explicitly synchronizing, read the entire storage on the chain, and only project the mechanism on the chain to the local area.
        //! 行政区 `china.sqlite` 仅用于校验/补充省市镇索引,不得反向生成机构。 / The administrative district `china.sqlite` is only used to verify/supplement provincial and municipal indexes, and cannot be reverse-generated institutions.

        use serde::Serialize;
        use std::collections::{BTreeMap, BTreeSet};

        use crate::codes::{code, parse_cid_number_parts};
        use crate::institutions::{
            EDUCATION_TYPE_CITY_CITIZEN_EDU_COMMITTEE, EDUCATION_TYPE_NATIONAL_CITIZEN_EDU_COMMITTEE,
        };
        use crate::Db;
        use crate::{chain_runtime, database::postgres_error_text};

        const PROJECTION_KEY_PUBLIC_GOV: &str = "public-gov";
        const GOV_SOURCE_CHAIN: &str = "CHAIN";

        #[derive(Debug, Clone, Default, Serialize)]
        #[serde(rename_all = "camelCase")]
        pub(crate) struct GovChainProjectionReport {
            pub(crate) chain_institutions: usize,
            pub(crate) chain_accounts: usize,
            pub(crate) local_institutions: i64,
            pub(crate) local_accounts: i64,
            pub(crate) institution_rows_changed: u64,
            pub(crate) account_rows_changed: u64,
            pub(crate) obsolete_subjects_removed: u64,
            pub(crate) obsolete_accounts_removed: u64,
            pub(crate) chain_genesis_hash: String,
        }

        #[derive(Debug, Clone, Serialize)]
        #[serde(rename_all = "camelCase")]
        pub(crate) struct ChainProjectionSnapshot {
            pub(crate) chain_genesis_hash: String,
            pub(crate) chain_block_hash: String,
            pub(crate) chain_block_number: Option<i64>,
            pub(crate) synced_at: String,
            pub(crate) item_count: i64,
            pub(crate) account_count: i64,
        }

        #[derive(Debug, Clone)]
        struct ChainInstitutionProjection {
            cid_number: String,
            full_name: String,
            short_name: String,
            full_name_zh: String,
            short_name_zh: String,
            full_name_en: String,
            short_name_en: String,
            category: &'static str,
            p1: String,
            province_code: String,
            city_code: String,
            town_code: String,
            institution_code: String,
            education_type: Option<String>,
            family_name: Option<String>,
            given_name: Option<String>,
            representative_cid: Option<String>,
            representative_account: Option<String>,
        }

        #[derive(Debug, Clone)]
        struct ChainAccountProjection {
            cid_number: String,
            province_code: String,
            city_code: Option<String>,
            account_name: String,
            account_id: String,
        }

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

        /// 当前链上投影锚点。CitizenApp 只把它作为缓存版本/校验线索,不把 OnChina 当真源。 / The current chain projected anchor point. CitizenApp only uses it as a cache version/check clue, and does not regard OnChina as the real source.
        pub(crate) fn current_chain_projection_snapshot(db: &Db) -> Option<ChainProjectionSnapshot> {
            db.with_client(|conn| {
                let row = conn
                    .query_opt(
                        "SELECT genesis_hash,
                        COALESCE(block_hash, ''),
                        block_number,
                        synced_at::text,
                        item_count,
                        account_count
                 FROM projection
                 WHERE projection_key = $1 AND state_code = 'OK'",
                        &[&PROJECTION_KEY_PUBLIC_GOV],
                    )
                    .map_err(|e| {
                        format!(
                            "query chain projection version failed: {}",
                            postgres_error_text(&e)
                        )
                    })?;
                Ok(row.map(|r| ChainProjectionSnapshot {
                    chain_genesis_hash: r.get(0),
                    chain_block_hash: r.get(1),
                    chain_block_number: r.get(2),
                    synced_at: r.get(3),
                    item_count: r.get(4),
                    account_count: r.get(5),
                }))
            })
            .ok()
            .flatten()
        }

        pub fn chain_projection_ready(db: &Db) -> Result<bool, String> {
            db.with_client(|conn| {
                let row = conn
                    .query_one(
                        "SELECT EXISTS(
                    SELECT 1 FROM projection
                    WHERE projection_key = $1 AND state_code = 'OK'
                 )",
                        &[&PROJECTION_KEY_PUBLIC_GOV],
                    )
                    .map_err(|e| {
                        format!(
                            "query chain projection readiness failed: {}",
                            postgres_error_text(&e)
                        )
                    })?;
                Ok(row.get(0))
            })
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
                let row = conn
                    .query_opt(
                        "SELECT genesis_hash,
                        COALESCE(block_hash, ''),
                        block_number,
                        item_count,
                        account_count
                 FROM projection
                 WHERE projection_key = $1 AND state_code = 'OK'",
                        &[&PROJECTION_KEY_PUBLIC_GOV],
                    )
                    .map_err(|e| {
                        format!(
                            "query chain projection anchor failed: {}",
                            postgres_error_text(&e)
                        )
                    })?;
                let Some(row) = row else {
                    return Ok(false);
                };
                let stored_genesis_hash: String = row.get(0);
                let stored_block_hash: String = row.get(1);
                let stored_block_number: Option<i64> = row.get(2);
                let item_count: i64 = row.get(3);
                let account_count: i64 = row.get(4);
                Ok(stored_genesis_hash == chain_genesis_hash
                    && stored_block_hash == anchor.block_hash
                    && stored_block_number == Some(anchor.block_number)
                    && item_count > 0
                    && account_count > 0)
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
            write_chain_projection(db, chain_genesis_hash, anchor, institutions, accounts)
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
                            normalized_city_code(item.city_code.as_str()),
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

        fn write_chain_projection(
            db: &Db,
            chain_genesis_hash: String,
            anchor: chain_runtime::ChainFinalizedAnchor,
            institutions: Vec<ChainInstitutionProjection>,
            accounts: Vec<ChainAccountProjection>,
        ) -> Result<GovChainProjectionReport, String> {
            if institutions.is_empty() {
                return Err("chain public institution projection is empty".to_string());
            }
            let chain_institutions = institutions.len();
            let chain_accounts = accounts.len();
            db.with_client(move |conn| {
                let mut tx = conn.transaction().map_err(|e| {
                    format!(
                        "begin gov chain projection sync failed: {}",
                        postgres_error_text(&e)
                    )
                })?;
                tx.batch_execute(
                    "CREATE TEMP TABLE tmp_chain_gov_cids (
                province_code TEXT NOT NULL,
                cid_number TEXT NOT NULL,
                PRIMARY KEY (province_code, cid_number)
             ) ON COMMIT DROP;
             CREATE TEMP TABLE tmp_chain_gov_accounts (
                province_code TEXT NOT NULL,
                cid_number TEXT NOT NULL,
                account_name TEXT NOT NULL,
                PRIMARY KEY (province_code, cid_number, account_name)
             ) ON COMMIT DROP;",
                )
                .map_err(|e| {
                    format!(
                        "create gov projection temp tables failed: {}",
                        postgres_error_text(&e)
                    )
                })?;

                let mut institution_rows_changed = 0u64;
                for chunk in institutions.chunks(5_000) {
                    insert_tmp_cids(&mut tx, chunk)?;
                    institution_rows_changed += upsert_institution_chunk(&mut tx, chunk)?;
                }

                let mut account_rows_changed = 0u64;
                for chunk in accounts.chunks(5_000) {
                    insert_tmp_accounts(&mut tx, chunk)?;
                    account_rows_changed += upsert_account_chunk(&mut tx, chunk)?;
                }

                let obsolete_accounts_removed = tx
                    .execute(
                        "DELETE FROM account a
                 USING government g
                 WHERE g.province_code = a.province_code
                   AND g.cid_number = a.cid_number
                   AND g.source_kind = $1
                   AND NOT EXISTS (
                     SELECT 1 FROM tmp_chain_gov_accounts t
                     WHERE t.province_code = a.province_code
                       AND t.cid_number = a.cid_number
                       AND t.account_name = a.account_name
                   )",
                        &[&GOV_SOURCE_CHAIN],
                    )
                    .map_err(|e| {
                        format!(
                            "delete obsolete chain accounts failed: {}",
                            postgres_error_text(&e)
                        )
                    })?;

                let obsolete_subjects_removed = delete_obsolete_chain_institutions(&mut tx)?;
                let local_institutions = count_chain_institutions(&mut tx)?;
                let local_accounts = count_chain_accounts(&mut tx)?;
                tx.execute(
                    "INSERT INTO projection (
                projection_key, genesis_hash, block_hash, block_number,
                item_count, account_count, state_code, synced_at
             ) VALUES ($1, $2, $3, $4, $5, $6, 'OK', now())
             ON CONFLICT (projection_key) DO UPDATE SET
                genesis_hash = EXCLUDED.genesis_hash,
                block_hash = EXCLUDED.block_hash,
                block_number = EXCLUDED.block_number,
                item_count = EXCLUDED.item_count,
                account_count = EXCLUDED.account_count,
                state_code = EXCLUDED.state_code,
                synced_at = now()",
                    &[
                        &PROJECTION_KEY_PUBLIC_GOV,
                        &chain_genesis_hash,
                        &anchor.block_hash,
                        &anchor.block_number,
                        &i64::try_from(chain_institutions)
                            .map_err(|_| "chain institution count exceeds i64".to_string())?,
                        &i64::try_from(chain_accounts)
                            .map_err(|_| "chain account count exceeds i64".to_string())?,
                    ],
                )
                .map_err(|e| {
                    format!(
                        "upsert chain projection state failed: {}",
                        postgres_error_text(&e)
                    )
                })?;
                tx.commit().map_err(|e| {
                    format!(
                        "commit gov chain projection sync failed: {}",
                        postgres_error_text(&e)
                    )
                })?;
                Ok(GovChainProjectionReport {
                    chain_institutions,
                    chain_accounts,
                    local_institutions,
                    local_accounts,
                    institution_rows_changed,
                    account_rows_changed,
                    obsolete_subjects_removed,
                    obsolete_accounts_removed,
                    chain_genesis_hash,
                })
            })
        }

        fn insert_tmp_cids(
            tx: &mut postgres::Transaction<'_>,
            chunk: &[ChainInstitutionProjection],
        ) -> Result<(), String> {
            let province_codes = chunk
                .iter()
                .map(|item| item.province_code.clone())
                .collect::<Vec<_>>();
            let cids = chunk
                .iter()
                .map(|item| item.cid_number.clone())
                .collect::<Vec<_>>();
            tx.execute(
                "INSERT INTO tmp_chain_gov_cids(province_code, cid_number)
         SELECT province_code, cid_number
         FROM unnest($1::text[], $2::text[]) AS u(province_code, cid_number)
         ON CONFLICT DO NOTHING",
                &[&province_codes, &cids],
            )
            .map_err(|e| {
                format!(
                    "insert tmp chain gov cids failed: {}",
                    postgres_error_text(&e)
                )
            })?;
            Ok(())
        }

        fn insert_tmp_accounts(
            tx: &mut postgres::Transaction<'_>,
            chunk: &[ChainAccountProjection],
        ) -> Result<(), String> {
            let province_codes = chunk
                .iter()
                .map(|item| item.province_code.clone())
                .collect::<Vec<_>>();
            let cids = chunk
                .iter()
                .map(|item| item.cid_number.clone())
                .collect::<Vec<_>>();
            let account_names = chunk
                .iter()
                .map(|item| item.account_name.clone())
                .collect::<Vec<_>>();
            tx.execute(
            "INSERT INTO tmp_chain_gov_accounts(province_code, cid_number, account_name)
         SELECT province_code, cid_number, account_name
         FROM unnest($1::text[], $2::text[], $3::text[]) AS u(province_code, cid_number, account_name)
         ON CONFLICT DO NOTHING",
            &[&province_codes, &cids, &account_names],
        )
        .map_err(|e| format!("insert tmp chain gov accounts failed: {}", postgres_error_text(&e)))?;
            Ok(())
        }

        fn upsert_institution_chunk(
            tx: &mut postgres::Transaction<'_>,
            chunk: &[ChainInstitutionProjection],
        ) -> Result<u64, String> {
            let cids = chunk
                .iter()
                .map(|item| item.cid_number.clone())
                .collect::<Vec<_>>();
            let conflict = tx
                .query_opt(
                    "SELECT i.cid_number, i.record_kind
             FROM identity i
             WHERE i.cid_number = ANY($1)
               AND i.record_kind <> 'PUBLIC'
             LIMIT 1",
                    &[&cids],
                )
                .map_err(|e| {
                    format!(
                        "query chain gov id conflict failed: {}",
                        postgres_error_text(&e)
                    )
                })?;
            if let Some(row) = conflict {
                let cid: String = row.get(0);
                let kind: String = row.get(1);
                return Err(format!(
                    "chain public institution cid_number {cid} already belongs to local {kind}"
                ));
            }

            let province_codes = chunk
                .iter()
                .map(|item| item.province_code.clone())
                .collect::<Vec<_>>();
            let city_codes = chunk
                .iter()
                .map(|item| normalized_city_code(item.city_code.as_str()))
                .collect::<Vec<Option<String>>>();
            let town_codes = chunk
                .iter()
                .map(|item| (!item.town_code.trim().is_empty()).then(|| item.town_code.clone()))
                .collect::<Vec<Option<String>>>();
            let full_names = chunk
                .iter()
                .map(|item| item.full_name.clone())
                .collect::<Vec<_>>();
            let short_names = chunk
                .iter()
                .map(|item| item.short_name.clone())
                .collect::<Vec<_>>();
            let full_name_zhs = chunk.iter().map(|item| item.full_name_zh.clone()).collect::<Vec<_>>();
            let short_name_zhs = chunk.iter().map(|item| item.short_name_zh.clone()).collect::<Vec<_>>();
            let full_name_ens = chunk.iter().map(|item| item.full_name_en.clone()).collect::<Vec<_>>();
            let short_name_ens = chunk.iter().map(|item| item.short_name_en.clone()).collect::<Vec<_>>();
            let categories = chunk
                .iter()
                .map(|item| item.category.to_string())
                .collect::<Vec<_>>();
            let p1_values = chunk.iter().map(|item| item.p1.clone()).collect::<Vec<_>>();
            let institution_codes = chunk
                .iter()
                .map(|item| item.institution_code.clone())
                .collect::<Vec<_>>();
            let education_types = chunk
                .iter()
                .map(|item| item.education_type.clone())
                .collect::<Vec<_>>();
            let family_names = chunk
                .iter()
                .map(|item| item.family_name.clone())
                .collect::<Vec<_>>();
            let given_names = chunk
                .iter()
                .map(|item| item.given_name.clone())
                .collect::<Vec<_>>();
            let legal_representative_cid_numbers = chunk
                .iter()
                .map(|item| item.representative_cid.clone())
                .collect::<Vec<_>>();
            let legal_representative_accounts = chunk
                .iter()
                .map(|item| item.representative_account.clone())
                .collect::<Vec<_>>();
            tx.execute(
                "INSERT INTO identity (cid_number, record_kind, province_code, city_code)
         SELECT cid_number, 'PUBLIC', province_code, city_code
         FROM unnest($1::text[], $2::text[], $3::text[]) AS u(cid_number, province_code, city_code)
         ON CONFLICT (cid_number) DO UPDATE SET
            province_code = EXCLUDED.province_code,
            city_code = EXCLUDED.city_code
         WHERE identity.record_kind = 'PUBLIC'
           AND (identity.province_code IS DISTINCT FROM EXCLUDED.province_code
             OR identity.city_code IS DISTINCT FROM EXCLUDED.city_code)",
                &[&cids, &province_codes, &city_codes],
            )
            .map_err(|e| format!("upsert chain gov ids failed: {}", postgres_error_text(&e)))?;

            let changed = tx
                .execute(
                    "INSERT INTO subject (
                cid_number, record_kind, full_name, short_name,
                subject_kind, profit_kind,
                province_code, city_code, town_code, institution_code,
                education_type, private_type, partnership_kind, legal_personality,
                parent_cid, family_name, given_name,
                representative_cid, representative_account,
                creator_account, updater_account, created_at, updated_at,
                source_type, state_code, chain_status,
                full_name_zh, short_name_zh, full_name_en, short_name_en
             )
             SELECT
                cid_number, 'PUBLIC', full_name, short_name,
                subject_kind, profit_kind,
                province_code, COALESCE(city_code, ''), COALESCE(town_code, ''), institution_code,
                education_type, NULL::text, NULL::text, NULL::boolean,
                NULL::text, family_name, given_name,
                representative_cid, representative_account,
                NULL::text, NULL::text, now(), now(),
                'CHAIN', 'ACTIVE', 'ACTIVE_ON_CHAIN', full_name_zh, short_name_zh, full_name_en, short_name_en
             FROM unnest(
                $1::text[], $2::text[], $3::text[], $4::text[], $5::text[],
                $6::text[], $7::text[], $8::text[], $9::text[], $10::text[],
                $11::text[], $12::text[], $13::text[], $14::text[],
                $15::text[], $16::text[], $17::text[], $18::text[]
             ) AS u(
                cid_number, full_name, short_name, subject_kind, profit_kind,
                institution_code, province_code, city_code, town_code,
                education_type, family_name, given_name,
                representative_cid, representative_account, full_name_zh, short_name_zh, full_name_en, short_name_en
             )
             ON CONFLICT (province_code, cid_number) DO UPDATE SET
                record_kind = EXCLUDED.record_kind,
                state_code = EXCLUDED.state_code,
                chain_status = EXCLUDED.chain_status,
                full_name = EXCLUDED.full_name,
                short_name = EXCLUDED.short_name,
                full_name_zh = EXCLUDED.full_name_zh,
                short_name_zh = EXCLUDED.short_name_zh,
                full_name_en = EXCLUDED.full_name_en,
                short_name_en = EXCLUDED.short_name_en,

                subject_kind = EXCLUDED.subject_kind,
                profit_kind = EXCLUDED.profit_kind,
                city_code = EXCLUDED.city_code,
                town_code = EXCLUDED.town_code,
                institution_code = EXCLUDED.institution_code,
                education_type = EXCLUDED.education_type,
                private_type = EXCLUDED.private_type,
                partnership_kind = EXCLUDED.partnership_kind,
                legal_personality = EXCLUDED.legal_personality,
                parent_cid = EXCLUDED.parent_cid,
                family_name = EXCLUDED.family_name,
                given_name = EXCLUDED.given_name,
                representative_cid = EXCLUDED.representative_cid,
                representative_account = EXCLUDED.representative_account,
                updater_account = NULL,
                updated_at = now(),
                source_type = EXCLUDED.source_type
             WHERE subject.state_code IS DISTINCT FROM EXCLUDED.state_code
                OR subject.chain_status IS DISTINCT FROM EXCLUDED.chain_status
                OR subject.record_kind IS DISTINCT FROM EXCLUDED.record_kind
                OR subject.full_name IS DISTINCT FROM EXCLUDED.full_name
                OR subject.short_name IS DISTINCT FROM EXCLUDED.short_name
                OR subject.full_name_zh IS DISTINCT FROM EXCLUDED.full_name_zh
                OR subject.short_name_zh IS DISTINCT FROM EXCLUDED.short_name_zh
                OR subject.full_name_en IS DISTINCT FROM EXCLUDED.full_name_en
                OR subject.short_name_en IS DISTINCT FROM EXCLUDED.short_name_en
                OR subject.subject_kind IS DISTINCT FROM EXCLUDED.subject_kind
                OR subject.profit_kind IS DISTINCT FROM EXCLUDED.profit_kind
                OR subject.city_code IS DISTINCT FROM EXCLUDED.city_code
                OR subject.town_code IS DISTINCT FROM EXCLUDED.town_code
                OR subject.institution_code IS DISTINCT FROM EXCLUDED.institution_code
                OR subject.education_type IS DISTINCT FROM EXCLUDED.education_type
                OR subject.family_name IS DISTINCT FROM EXCLUDED.family_name
                OR subject.given_name IS DISTINCT FROM EXCLUDED.given_name
                OR subject.representative_cid IS DISTINCT FROM EXCLUDED.representative_cid
                OR subject.representative_account IS DISTINCT FROM EXCLUDED.representative_account
                OR subject.source_type IS DISTINCT FROM EXCLUDED.source_type",
                    &[
                        &cids,
                        &full_names,
                        &short_names,
                        &categories,
                        &p1_values,
                        &institution_codes,
                        &province_codes,
                        &city_codes,
                        &town_codes,
                        &education_types,
                        &family_names,
                        &given_names,
                        &legal_representative_cid_numbers,
                        &legal_representative_accounts,
                        &full_name_zhs,
                        &short_name_zhs,
                        &full_name_ens,
                        &short_name_ens,
                    ],
                )
                .map_err(|e| {
                    format!(
                        "upsert chain gov subjects failed: {}",
                        postgres_error_text(&e)
                    )
                })?;

            tx.execute(
                "INSERT INTO government (
            cid_number, province_code, city_code, town_code, institution_code, source_kind
         )
         SELECT cid_number, province_code, city_code, town_code, institution_code,
                $6
         FROM unnest($1::text[], $2::text[], $3::text[], $4::text[], $5::text[])
              AS u(cid_number, province_code, city_code, town_code, institution_code)
         ON CONFLICT (province_code, cid_number) DO UPDATE SET
            city_code = EXCLUDED.city_code,
            town_code = EXCLUDED.town_code,
            institution_code = EXCLUDED.institution_code,
            source_kind = EXCLUDED.source_kind
         WHERE government.city_code IS DISTINCT FROM EXCLUDED.city_code
            OR government.town_code IS DISTINCT FROM EXCLUDED.town_code
            OR government.institution_code IS DISTINCT FROM EXCLUDED.institution_code
            OR government.source_kind IS DISTINCT FROM EXCLUDED.source_kind",
                &[
                    &cids,
                    &province_codes,
                    &city_codes,
                    &town_codes,
                    &institution_codes,
                    &GOV_SOURCE_CHAIN,
                ],
            )
            .map_err(|e| format!("upsert chain gov rows failed: {}", postgres_error_text(&e)))?;
            Ok(changed)
        }

        fn upsert_account_chunk(
            tx: &mut postgres::Transaction<'_>,
            chunk: &[ChainAccountProjection],
        ) -> Result<u64, String> {
            let cids = chunk
                .iter()
                .map(|item| item.cid_number.clone())
                .collect::<Vec<_>>();
            let province_codes = chunk
                .iter()
                .map(|item| item.province_code.clone())
                .collect::<Vec<_>>();
            let city_codes = chunk
                .iter()
                .map(|item| item.city_code.clone())
                .collect::<Vec<Option<String>>>();
            let account_names = chunk
                .iter()
                .map(|item| item.account_name.clone())
                .collect::<Vec<_>>();
            let accounts = chunk
                .iter()
                .map(|item| Some(item.account_id.clone()))
                .collect::<Vec<Option<String>>>();
            tx.execute(
                "INSERT INTO account (
            cid_number, province_code, city_code, account_name, account_id, created_at
         )
         SELECT cid_number, province_code, city_code, account_name, account_id, now()
         FROM unnest($1::text[], $2::text[], $3::text[], $4::text[], $5::text[])
              AS u(cid_number, province_code, city_code, account_name, account_id)
         ON CONFLICT (province_code, cid_number, account_name) DO UPDATE SET
            city_code = EXCLUDED.city_code,
            account_id = EXCLUDED.account_id
         WHERE account.city_code IS DISTINCT FROM EXCLUDED.city_code
            OR account.account_id IS DISTINCT FROM EXCLUDED.account_id",
                &[
                    &cids,
                    &province_codes,
                    &city_codes,
                    &account_names,
                    &accounts,
                ],
            )
            .map_err(|e| {
                format!(
                    "upsert chain gov accounts failed: {}",
                    postgres_error_text(&e)
                )
            })
        }

        fn delete_obsolete_chain_institutions(
            tx: &mut postgres::Transaction<'_>,
        ) -> Result<u64, String> {
            let rows = tx
                .query(
                    "SELECT province_code, cid_number
             FROM government g
             WHERE g.source_kind = $1
               AND NOT EXISTS (
                 SELECT 1 FROM tmp_chain_gov_cids t
                 WHERE t.province_code = g.province_code
                   AND t.cid_number = g.cid_number
               )",
                    &[&GOV_SOURCE_CHAIN],
                )
                .map_err(|e| {
                    format!(
                        "query obsolete chain gov rows failed: {}",
                        postgres_error_text(&e)
                    )
                })?;
            let mut total = 0u64;
            for row in rows {
                let province_code: String = row.get(0);
                let cid_number: String = row.get(1);
                tx.execute(
                    "DELETE FROM account WHERE province_code = $1 AND cid_number = $2",
                    &[&province_code, &cid_number],
                )
                .map_err(|e| {
                    format!(
                        "delete obsolete chain accounts failed: {}",
                        postgres_error_text(&e)
                    )
                })?;
                tx.execute(
                    "DELETE FROM government WHERE province_code = $1 AND cid_number = $2",
                    &[&province_code, &cid_number],
                )
                .map_err(|e| {
                    format!(
                        "delete obsolete chain gov row failed: {}",
                        postgres_error_text(&e)
                    )
                })?;
                tx.execute(
                "DELETE FROM subject WHERE province_code = $1 AND cid_number = $2 AND record_kind = 'PUBLIC'",
                &[&province_code, &cid_number],
            )
            .map_err(|e| {
                format!(
                    "delete obsolete chain subject failed: {}",
                    postgres_error_text(&e)
                )
            })?;
                tx.execute(
                    "DELETE FROM identity WHERE cid_number = $1 AND record_kind = 'PUBLIC'",
                    &[&cid_number],
                )
                .map_err(|e| {
                    format!(
                        "delete obsolete chain id failed: {}",
                        postgres_error_text(&e)
                    )
                })?;
                total = total.saturating_add(1);
            }
            Ok(total)
        }

        fn count_chain_institutions(tx: &mut postgres::Transaction<'_>) -> Result<i64, String> {
            let row = tx
                .query_one(
                    "SELECT COUNT(*)::BIGINT FROM government WHERE source_kind = $1",
                    &[&GOV_SOURCE_CHAIN],
                )
                .map_err(|e| {
                    format!(
                        "count chain gov institutions failed: {}",
                        postgres_error_text(&e)
                    )
                })?;
            Ok(row.get(0))
        }

        fn count_chain_accounts(tx: &mut postgres::Transaction<'_>) -> Result<i64, String> {
            let row = tx
                .query_one(
                    "SELECT COUNT(*)::BIGINT
             FROM account a
             JOIN government g ON g.province_code = a.province_code AND g.cid_number = a.cid_number
             WHERE g.source_kind = $1",
                    &[&GOV_SOURCE_CHAIN],
                )
                .map_err(|e| {
                    format!(
                        "count chain gov accounts failed: {}",
                        postgres_error_text(&e)
                    )
                })?;
            Ok(row.get(0))
        }

        fn education_type_for_code(institution_code: &str) -> Option<&'static str> {
            match institution_code {
                "NED" => Some(EDUCATION_TYPE_NATIONAL_CITIZEN_EDU_COMMITTEE),
                "CEDU" => Some(EDUCATION_TYPE_CITY_CITIZEN_EDU_COMMITTEE),
                _ => None,
            }
        }

        fn normalized_city_code(city_code: &str) -> Option<String> {
            let trimmed = city_code.trim();
            (!trimmed.is_empty() && trimmed != "000").then(|| trimmed.to_string())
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
