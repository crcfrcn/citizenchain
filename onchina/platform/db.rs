//! 管理PostgreSQL连接池、短事务及最终结构的初始化和核验。 / Manage the initialization and verification of PostgreSQL connection pools, short transactions and final structures.

use crate::cid::canonical_search_cid;
use crate::*;

#[cfg(test)]
include!("tests/db.rs");

// 主体分区初始化使用的完整表名清单。 / A complete list of table names used for the initialization of the main partition.
const PARTITIONED_TABLES: &[&str] = &[
    "subject",
    "citizen",
    "document",
    "government",
    "account",
    "attachment",
    "audit",
];

use std::{
    sync::{
        atomic::{AtomicUsize, Ordering},
        Arc, Mutex,
    },
    thread,
};

/// 展开 PostgreSQL 的 SQLSTATE、message、detail 和 hint，保留真实启动错误。 / Expand the SQLSTATE, message, detail and hint of PostgreSQL, and keep the real startup error.
pub(crate) fn postgres_error_text(err: &postgres::Error) -> String {
    let Some(db_error) = err.as_db_error() else {
        return err.to_string();
    };
    let mut parts = vec![format!("{} {}", db_error.code().code(), db_error.message())];
    if let Some(detail) = db_error.detail() {
        parts.push(format!("detail: {detail}"));
    }
    if let Some(hint) = db_error.hint() {
        parts.push(format!("hint: {hint}"));
    }
    parts.join("; ")
}

// 初始结构固定为已发布四版；今后字段变更只追加到此清单，新库和原库共用。 / Freeze the published version-four base; append field changes here for both new and existing databases.
#[derive(Clone, Copy)]
struct SchemaVersion {
    version: u32,
    tables: i64,
    columns: i64,
}

#[derive(Clone, Copy)]
struct SchemaChange {
    target: SchemaVersion,
    sql: &'static str,
}

const SCHEMA_BASE: SchemaVersion = SchemaVersion {
    version: 4,
    tables: 26,
    columns: 204,
};
const REAL_NAME_SCHEMA_VERSION: SchemaVersion = SchemaVersion {
    version: 14,
    tables: 31,
    columns: 235,
};
const REAL_NAME_SCHEMA: &str = "CREATE TABLE IF NOT EXISTS realname (
    genesis_hash TEXT NOT NULL,
    cid_number TEXT NOT NULL,
    block_number BIGINT NOT NULL,
    block_hash TEXT NOT NULL,
    retry_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (genesis_hash, cid_number)
)";
const SCHEMA_CHANGES: &[SchemaChange] = &[
    SchemaChange {
        target: SchemaVersion {
            version: 5,
            tables: 26,
            columns: 208,
        },
        sql: "ALTER TABLE subject
            ADD COLUMN full_name_zh TEXT,
            ADD COLUMN short_name_zh TEXT,
            ADD COLUMN full_name_en TEXT,
            ADD COLUMN short_name_en TEXT",
    },
    SchemaChange {
        target: SchemaVersion { version: 6, tables: 26, columns: 209 },
        sql: "ALTER TABLE subject ADD COLUMN registrar_cid TEXT",
    },
    SchemaChange {
        target: SchemaVersion { version: 7, tables: 26, columns: 209 },
        sql: "ALTER TABLE session DROP CONSTRAINT session_payload_json_check;
              ALTER TABLE session ADD CONSTRAINT session_payload_json_check CHECK ((
                  jsonb_typeof(payload_json) = 'object'
                  AND NOT (payload_json ? 'token')
                  AND CASE WHEN payload_json->>'kind' = 'personal' THEN
                      jsonb_typeof(payload_json->'expiresAt') = 'number'
                      AND jsonb_typeof(payload_json->'identity') = 'object'
                      AND (payload_json->'identity') ?& ARRAY['cid','wallet','mainWallet','genesisHash','bindingRevision']
                      AND jsonb_typeof(payload_json->'identity'->'cid') = 'string'
                      AND payload_json->'identity'->>'wallet' ~ '^0x[0-9a-f]{64}$'
                      AND payload_json->'identity'->>'mainWallet' ~ '^0x[0-9a-f]{64}$'
                      AND payload_json->'identity'->>'genesisHash' ~ '^0x[0-9a-f]{64}$'
                      AND payload_json->'identity'->>'bindingRevision' ~ '^[1-9][0-9]*$'
                  ELSE
                      payload_json ?& ARRAY['accountId','institutionCode','candidateId','expiresAt','lastActiveAt'] AND jsonb_typeof(payload_json->'accountId') = 'string' AND jsonb_typeof(payload_json->'institutionCode') = 'string' AND jsonb_typeof(payload_json->'candidateId') = 'string' AND jsonb_typeof(payload_json->'expiresAt') = 'number' AND jsonb_typeof(payload_json->'lastActiveAt') = 'number' AND payload_json->>'accountId' ~ '^0x[0-9a-f]{64}$'
                  END
              ) IS TRUE)",
    },
    SchemaChange {
        target: SchemaVersion { version: 8, tables: 26, columns: 209 },
        sql: "DELETE FROM session WHERE payload_json->>'kind' = 'personal';
              ALTER TABLE session DROP CONSTRAINT session_payload_json_check;
              ALTER TABLE session ADD CONSTRAINT session_payload_json_check CHECK ((
                  jsonb_typeof(payload_json) = 'object'
                  AND NOT (payload_json ? 'token')
                  AND CASE WHEN payload_json->>'kind' = 'personal' THEN
                      jsonb_typeof(payload_json->'expiresAt') = 'number'
                      AND jsonb_typeof(payload_json->'identity') = 'object'
                      AND (payload_json->'identity') ?& ARRAY['cid','wallet','mainWallet','genesisHash']
                      AND jsonb_typeof(payload_json->'identity'->'cid') = 'string'
                      AND payload_json->'identity'->>'wallet' ~ '^0x[0-9a-f]{64}$'
                      AND payload_json->'identity'->>'mainWallet' ~ '^0x[0-9a-f]{64}$'
                      AND payload_json->'identity'->>'genesisHash' ~ '^0x[0-9a-f]{64}$'
                      AND jsonb_typeof(payload_json->'checked') = 'object'
                      AND jsonb_typeof(payload_json #> '{checked,height}') = 'number'
                      AND CASE WHEN jsonb_typeof(payload_json #> '{checked,hash}') = 'array'
                          THEN jsonb_array_length(payload_json #> '{checked,hash}') = 32
                          ELSE FALSE END
                  ELSE
                      payload_json ?& ARRAY['accountId','institutionCode','candidateId','expiresAt','lastActiveAt'] AND jsonb_typeof(payload_json->'accountId') = 'string' AND jsonb_typeof(payload_json->'institutionCode') = 'string' AND jsonb_typeof(payload_json->'candidateId') = 'string' AND jsonb_typeof(payload_json->'expiresAt') = 'number' AND jsonb_typeof(payload_json->'lastActiveAt') = 'number' AND payload_json->>'accountId' ~ '^0x[0-9a-f]{64}$'
                  END
              ) IS TRUE)",
    },
    SchemaChange {
        target: SchemaVersion { version: 9, tables: 27, columns: 213 },
        sql: "DELETE FROM session WHERE payload_json ? 'bindingRevision';
              ALTER TABLE credential RENAME COLUMN binding_revision TO wallet_epoch;
              ALTER TABLE ceremony RENAME COLUMN binding_revision TO wallet_epoch;
              ALTER TABLE assertion RENAME COLUMN binding_revision TO wallet_epoch;
              ALTER TABLE citizen DROP COLUMN binding_revision;
              CREATE TABLE wallet (
                  genesis_hash BYTEA NOT NULL CHECK (octet_length(genesis_hash) = 32),
                  person_cid TEXT NOT NULL,
                  wallet_epoch TEXT NOT NULL UNIQUE CHECK (wallet_epoch ~ '^[1-9][0-9]{19,38}$'),
                  checked_height BIGINT NOT NULL CHECK (checked_height BETWEEN 0 AND 4294967295),
                  checked_hash BYTEA NOT NULL CHECK (octet_length(checked_hash) = 32),
                  PRIMARY KEY (genesis_hash, person_cid)
              )",
    },
    SchemaChange {
        target: SchemaVersion { version: 10, tables: 30, columns: 231 },
        sql: "CREATE TABLE payproject (
            chain_genesis TEXT NOT NULL, owner_cid TEXT NOT NULL, project_id TEXT NOT NULL,
            project_name TEXT NOT NULL, amount_fen TEXT NOT NULL, payment_mode TEXT NOT NULL,
            revision_no BIGINT NOT NULL CHECK (revision_no > 0),
            PRIMARY KEY (chain_genesis, owner_cid, project_id)
        );
        CREATE TABLE payreceipt (
            chain_genesis TEXT NOT NULL, owner_cid TEXT NOT NULL, payment_id TEXT NOT NULL,
            period_index NUMERIC(20) NOT NULL, recipient_account TEXT NOT NULL,
            block_height BIGINT NOT NULL, block_hash TEXT NOT NULL, receipt_data JSONB NOT NULL,
            PRIMARY KEY (chain_genesis, owner_cid, payment_id, period_index, block_height)
        );
        CREATE INDEX bypayreceipt ON payreceipt(chain_genesis, owner_cid, block_height DESC, payment_id DESC, period_index DESC);
        CREATE TABLE paycursor (
            chain_genesis TEXT PRIMARY KEY, block_height BIGINT NOT NULL, block_hash TEXT NOT NULL
        )",
    },
    SchemaChange {
        target: SchemaVersion { version: 11, tables: 30, columns: 229 },
        sql: "DELETE FROM session WHERE payload_json->>'kind' IS DISTINCT FROM 'personal';
              DELETE FROM login;
              DELETE FROM result;
              DELETE FROM enrollment;
              DELETE FROM ceremony;
              DELETE FROM assertion;
              ALTER TABLE ceremony DROP COLUMN role_code;
              ALTER TABLE assertion DROP COLUMN role_code;
              ALTER TABLE session DROP CONSTRAINT session_payload_json_check;
              ALTER TABLE session ADD CONSTRAINT session_payload_json_check CHECK ((
                  jsonb_typeof(payload_json) = 'object'
                  AND NOT (payload_json ? 'token')
                  AND CASE WHEN payload_json->>'kind' = 'personal' THEN
                      jsonb_typeof(payload_json->'expiresAt') = 'number'
                      AND jsonb_typeof(payload_json->'identity') = 'object'
                      AND (payload_json->'identity') ?& ARRAY['cid','wallet','mainWallet','genesisHash']
                      AND jsonb_typeof(payload_json->'identity'->'cid') = 'string'
                      AND payload_json->'identity'->>'wallet' ~ '^0x[0-9a-f]{64}$'
                      AND payload_json->'identity'->>'mainWallet' ~ '^0x[0-9a-f]{64}$'
                      AND payload_json->'identity'->>'genesisHash' ~ '^0x[0-9a-f]{64}$'
                      AND jsonb_typeof(payload_json->'checked') = 'object'
                      AND jsonb_typeof(payload_json #> '{checked,height}') = 'number'
                      AND CASE WHEN jsonb_typeof(payload_json #> '{checked,hash}') = 'array'
                          THEN jsonb_array_length(payload_json #> '{checked,hash}') = 32
                          ELSE FALSE END
                  ELSE
                      NOT (payload_json ?| ARRAY['roleCode','candidateId'])
                      AND jsonb_typeof(payload_json->'institutionCidNumber') = 'string'
                      AND jsonb_typeof(payload_json->'institutionCode') = 'string'
                      AND jsonb_typeof(payload_json->'personCid') = 'string'
                      AND jsonb_typeof(payload_json->'walletEpoch') = 'string'
                      AND jsonb_typeof(payload_json->'expiresAt') = 'number'
                      AND jsonb_typeof(payload_json->'lastActiveAt') = 'number'
                      AND payload_json->>'accountId' ~ '^0x[0-9a-f]{64}$'
                  END
              ) IS TRUE)",
    },
    SchemaChange {
        target: SchemaVersion { version: 12, tables: 30, columns: 230 },
        sql: "ALTER TABLE paycursor ADD COLUMN index_version INTEGER NOT NULL DEFAULT 1",
    },
    SchemaChange {
        target: SchemaVersion { version: 13, tables: 30, columns: 230 },
        // 第 9 版保留的旧 u64 值无法匹配当前高位随机会话标识。 / The retained legacy u64 values cannot match the current high-range random session identifiers.
        sql: "DELETE FROM credential
              WHERE CASE WHEN wallet_epoch ~ '^[1-9][0-9]{0,19}$'
                  THEN wallet_epoch::numeric <= 18446744073709551615
                  ELSE FALSE
              END",
    },
    SchemaChange {
        target: REAL_NAME_SCHEMA_VERSION,
        sql: REAL_NAME_SCHEMA,
    },
    SchemaChange {
        target: SchemaVersion { version: 15, tables: 31, columns: 234 },
        // 将已签期限保留为唯一截止时间；旧回签的签名载荷不得被延长。 / Keep the signed deadline as the only expiry without extending old signatures.
        sql: "UPDATE operation SET expires_at = to_timestamp(authorization_until);
              ALTER TABLE operation DROP COLUMN authorization_until",
    },
    SchemaChange {
        target: SchemaVersion { version: 16, tables: 33, columns: 243 },
        sql: "CREATE TABLE localrolestate (
                  binding_id TEXT NOT NULL, institution_cid TEXT NOT NULL,
                  role_revision BIGINT NOT NULL CHECK (role_revision >= 0),
                  PRIMARY KEY(binding_id, institution_cid)
              );
              CREATE TABLE localrole (
                  binding_id TEXT NOT NULL, institution_cid TEXT NOT NULL,
                  role_code TEXT NOT NULL, role_name TEXT NOT NULL,
                  role_permissions TEXT[] NOT NULL, person_cids TEXT[] NOT NULL,
                  PRIMARY KEY(binding_id, institution_cid, role_code),
                  FOREIGN KEY(binding_id, institution_cid) REFERENCES localrolestate(binding_id, institution_cid),
                  UNIQUE(binding_id, institution_cid, role_name)
              );
              CREATE INDEX localrole_people ON localrole USING GIN(person_cids)",
    },
    SchemaChange {
        target: SchemaVersion { version: 17, tables: 34, columns: 250 },
        sql: "CREATE TABLE rebind (
                  genesis_hash TEXT NOT NULL,
                  cid_number TEXT NOT NULL,
                  block_number BIGINT NOT NULL,
                  block_hash TEXT NOT NULL,
                  tx_hash TEXT NOT NULL,
                  signer_account TEXT NOT NULL,
                  retry_at TIMESTAMPTZ NOT NULL DEFAULT now(),
                  PRIMARY KEY(genesis_hash, tx_hash)
              )",
    },
];

fn schema_target(changes: &[SchemaChange]) -> &SchemaVersion {
    changes
        .last()
        .map(|change| &change.target)
        .unwrap_or(&SCHEMA_BASE)
}

#[derive(Clone)]
pub struct Db {
    /// 仅单元/隔离HTTP测试注入明确的人员任职快照；正式构建不存在此字段。 / Only unit/isolated HTTP test injects a snapshot of specific personnel; this field does not exist in the formal construction.
    #[cfg(test)]
    pub(crate) role_snapshot: Arc<Mutex<Option<crate::authentication::login::AdminAuthContext>>>,
    #[cfg(test)]
    pub(crate) role_permissions:
        Arc<Mutex<Vec<entitybase::RoleBusinessPermission<Vec<u8>, Vec<u8>, Vec<u8>>>>>,
    clients: Arc<Vec<Mutex<postgres::Client>>>,
    config: Arc<postgres::Config>,
    next_client_idx: Arc<AtomicUsize>,
}

impl Db {
    pub(crate) fn from_database_url(database_url: &str) -> Result<Self, String> {
        Self::connect_database(database_url, true)
    }
    /// 模块只连接宿主已初始化的数据库，不能重复初始化或启动PostgreSQL。 / The module only connects to the database that the host has initialized, and cannot repeat the initialization or start PostgreSQL.
    pub(crate) fn connect_existing(database_url: &str) -> Result<Self, String> {
        Self::connect_database(database_url, false)
    }
    fn connect_database(database_url: &str, initialize: bool) -> Result<Self, String> {
        let config = Arc::new(
            database_url
                .parse::<postgres::Config>()
                .map_err(|err| format!("connect postgres failed: {}", postgres_error_text(&err)))?,
        );
        let pool_size = std::env::var("ONCHINA_PG_POOL_SIZE")
            .ok()
            .and_then(|value| value.parse::<usize>().ok())
            .filter(|value| *value > 0)
            .unwrap_or(4);
        let startup_config = Arc::clone(&config);
        let handle = thread::spawn(move || {
            let mut bootstrap = startup_config.connect(postgres::NoTls)
                .map_err(|err| format!("connect postgres failed: {}", postgres_error_text(&err)))?;
            if initialize {
                Self::init_current_schema(&mut bootstrap)?;
            } else if !Self::schema_ready(&mut bootstrap)? {
                return Err("onchina database is not initialized".into());
            }
            let mut clients = Vec::with_capacity(pool_size);
            clients.push(Mutex::new(bootstrap));
            for _ in 1..pool_size {
                let client =
                    startup_config.connect(postgres::NoTls).map_err(|err| {
                        format!(
                            "connect postgres pool client failed: {}",
                            postgres_error_text(&err)
                        )
                    })?;
                clients.push(Mutex::new(client));
            }
            Ok::<Vec<Mutex<postgres::Client>>, String>(clients)
        });
        let clients = match handle.join() {
            Ok(result) => result?,
            Err(_) => return Err("postgres init thread panicked".to_string()),
        };
        Ok(Self {
            #[cfg(test)]
            role_snapshot: Arc::new(Mutex::new(None)),
            #[cfg(test)]
            role_permissions: Arc::new(Mutex::new(Vec::new())),
            clients: Arc::new(clients),
            config,
            next_client_idx: Arc::new(AtomicUsize::new(0)),
        })
    }

    #[track_caller]
    pub fn with_client<R>(
        &self,
        op: impl FnOnce(&mut postgres::Client) -> Result<R, String> + Send,
    ) -> Result<R, String>
    where
        R: Send,
    {
        if self.clients.is_empty() {
            return Err("postgres client pool is empty".to_string());
        }
        let index = self.next_client_idx.fetch_add(1, Ordering::Relaxed) % self.clients.len();
        let slot = &self.clients[index];
        let caller = std::panic::Location::caller();
        thread::scope(|scope| {
            let handle = scope.spawn(move || {
                let mut client = match slot.lock() {
                    Ok(client) => client,
                    Err(poisoned) => {
                        // 仅持锁替换连接，避免复用异常连接或并发重复重连。 / Replace the client under the lock to avoid reusing it or reconnecting concurrently.
                        let mut client = poisoned.into_inner();
                        let replacement = self.config.connect(postgres::NoTls).map_err(|_| {
                            tracing::warn!(slot = index, %caller, "postgres client reconnect failed");
                            "postgres client reconnect failed".to_string()
                        })?;
                        *client = replacement;
                        slot.clear_poison();
                        tracing::info!(slot = index, %caller, "postgres client reconnected");
                        client
                    }
                };
                op(&mut client)
            });
            match handle.join() {
                Ok(result) => result,
                Err(_) => {
                    // 写事务的结果可能已经提交，只报告失败，交由后续请求恢复连接。 / A write may already have committed. Report the failure and let a later request restore the client.
                    tracing::error!(slot = index, %caller, "postgres worker thread panicked");
                    Err("postgres worker thread panicked".to_string())
                }
            }
        })
    }

    /// 只读检查版本及所属结构；未知版本和损坏结构不自动处理。 / Inspect the recorded version and its shape without modifying unknown or damaged schemas.
    fn inspect_schema(conn: &mut impl postgres::GenericClient) -> Result<postgres::Row, String> {
        conn.query_one("SELECT obj_description(n.oid,'pg_namespace'),
            (SELECT count(*) FROM pg_catalog.pg_class c WHERE c.relnamespace=n.oid AND c.relkind IN ('r','p') AND NOT c.relispartition),
            (SELECT count(*) FROM pg_catalog.pg_attribute a JOIN pg_catalog.pg_class c ON c.oid=a.attrelid WHERE c.relnamespace=n.oid AND c.relkind IN ('r','p') AND NOT c.relispartition AND a.attnum>0 AND NOT a.attisdropped),
            NOT EXISTS(SELECT 1 FROM pg_catalog.pg_class c JOIN pg_catalog.pg_attribute a ON a.attrelid=c.oid WHERE c.relnamespace=n.oid AND c.relkind IN ('r','p') AND a.attnum>0 AND NOT a.attisdropped AND (c.relname !~ '^[a-z]+$' OR (a.attname !~ '^[a-z]+_[a-z]+$' AND NOT (a.attname IN ('full_name_zh','short_name_zh','full_name_en','short_name_en') AND (c.relname='subject' OR EXISTS(SELECT 1 FROM pg_catalog.pg_inherits i JOIN pg_catalog.pg_class p ON p.oid=i.inhparent WHERE i.inhrelid=c.oid AND p.relnamespace=n.oid AND p.relname='subject')))))),
            (SELECT count(*) FROM pg_catalog.pg_class c WHERE c.relnamespace=n.oid AND c.relkind IN ('r','p','v','m','f','S'))
            FROM pg_catalog.pg_namespace n WHERE n.nspname=current_schema()", &[]).map_err(|e| format!("inspect onchina schema failed: {e}"))
    }

    fn schema_matches(row: &postgres::Row, target: &SchemaVersion) -> bool {
        row.get::<_, i64>(1) == target.tables
            && row.get::<_, i64>(2) == target.columns
            && row.get::<_, bool>(3)
    }

    // 既有回执表须与正式结构一致，才可原地纳入宿主版本。 / Adopt an existing receipt table only when it matches the managed schema.
    fn real_name_schema_matches(conn: &mut impl postgres::GenericClient) -> Result<bool, String> {
        conn.query_one(
            "SELECT EXISTS (
                SELECT 1 FROM pg_catalog.pg_class c
                WHERE c.relnamespace=current_schema()::regnamespace
                  AND c.relname='realname' AND c.relkind='r' AND NOT c.relispartition
                  AND ARRAY(
                      SELECT a.attname || ':' || format_type(a.atttypid,a.atttypmod) || ':' ||
                             a.attnotnull::text || ':' || COALESCE(pg_get_expr(d.adbin,d.adrelid),'-')
                      FROM pg_catalog.pg_attribute a
                      LEFT JOIN pg_catalog.pg_attrdef d ON d.adrelid=a.attrelid AND d.adnum=a.attnum
                      WHERE a.attrelid=c.oid AND a.attnum>0 AND NOT a.attisdropped
                      ORDER BY a.attname
                  )=ARRAY['block_hash:text:true:-','block_number:bigint:true:-',
                          'cid_number:text:true:-','genesis_hash:text:true:-',
                          'retry_at:timestamp with time zone:true:now()']
                  AND EXISTS (
                      SELECT 1 FROM pg_catalog.pg_constraint p
                      WHERE p.conrelid=c.oid AND p.contype='p'
                        AND pg_get_constraintdef(p.oid)='PRIMARY KEY (genesis_hash, cid_number)'
                  )
            )",
            &[],
        )
        .map(|row| row.get(0))
        .map_err(|error| format!("inspect real-name receipt schema failed: {}", postgres_error_text(&error)))
    }

    fn schema_state(
        conn: &mut impl postgres::GenericClient,
        changes: &[SchemaChange],
    ) -> Result<Option<u32>, String> {
        let row = Self::inspect_schema(conn)?;
        let format: Option<String> = row.get(0);
        let objects: i64 = row.get(4);
        if objects == 0 && matches!(format.as_deref(), None | Some("standard public schema")) {
            return Ok(None);
        }
        for target in std::iter::once(&SCHEMA_BASE).chain(changes.iter().map(|change| &change.target)) {
            if format.as_deref() == Some(format!("onchina:{}", target.version).as_str())
                && Self::schema_matches(&row, target)
                && (target.version < REAL_NAME_SCHEMA_VERSION.version || Self::real_name_schema_matches(conn)?)
            {
                return Ok(Some(target.version));
            }
        }
        // 第 13 版在注册局启动后可能已多出回执表；按第 14 版迁移认领，既有行原地保留。
        // A version 13 registry may have created the receipt table already. Version 14 adopts it in place.
        if format.as_deref() == Some("onchina:13")
            && schema_target(changes).version >= REAL_NAME_SCHEMA_VERSION.version
            && Self::schema_matches(&row, &REAL_NAME_SCHEMA_VERSION)
            && Self::real_name_schema_matches(conn)?
        {
            return Ok(Some(13));
        }
        Err("onchina database format mismatch; explicit data operation required".into())
    }

    // 模块只核验最终结构，所有原位更新均由宿主统一执行。 / Modules only inspect the final schema; the host owns all in-place changes.
    fn schema_ready(conn: &mut impl postgres::GenericClient) -> Result<bool, String> {
        match Self::schema_state(conn, SCHEMA_CHANGES)? {
            None => Ok(false),
            Some(version) if version == schema_target(SCHEMA_CHANGES).version => Ok(true),
            Some(_) => Err("onchina database format mismatch; host must update schema".into()),
        }
    }

    fn init_current_schema(conn: &mut postgres::Client) -> Result<(), String> {
        Self::update_schema(conn, SCHEMA_CHANGES)
    }

    /// 新库先建固定初始结构，原库从已记录版本续跑；全部变更和最终标记同事务提交。 / New databases start from the fixed base and existing databases resume from their recorded version; commit all changes and the final marker together.
    fn update_schema(conn: &mut postgres::Client, changes: &[SchemaChange]) -> Result<(), String> {
        let target = schema_target(changes);
        if Self::schema_state(conn, changes)? == Some(target.version) {
            return Ok(());
        }
        let mut tx = conn.transaction().map_err(|e| e.to_string())?;
        // 命名空间锁覆盖空库及已有库；锁后重读，避免并发宿主重复建表或更新。 / A namespace-scoped transaction lock covers both empty and existing schemas; recheck after locking.
        tx.query_one("SELECT pg_advisory_xact_lock(current_schema()::regnamespace::oid::bigint)", &[])
            .map_err(|e| format!("lock onchina schema failed: {}", postgres_error_text(&e)))?;
        let mut version = match Self::schema_state(&mut tx, changes)? {
            Some(version) if version == target.version => return tx.commit().map_err(|e| e.to_string()),
            Some(version) => version,
            None => {
                Self::init_base_schema(&mut tx)?;
                if !Self::schema_matches(&Self::inspect_schema(&mut tx)?, &SCHEMA_BASE) {
                    return Err("onchina base schema initialization incomplete".into());
                }
                SCHEMA_BASE.version
            }
        };
        for change in changes {
            if change.target.version <= version {
                continue;
            }
            if version.checked_add(1) != Some(change.target.version) {
                return Err("onchina schema change sequence is incomplete".into());
            }
            tx.batch_execute(change.sql)
                .map_err(|e| format!("update onchina schema failed: {}", postgres_error_text(&e)))?;
            if !Self::schema_matches(&Self::inspect_schema(&mut tx)?, &change.target) {
                return Err("onchina schema change is incomplete".into());
            }
            version = change.target.version;
        }
        Self::set_schema_version(&mut tx, version)?;
        if Self::schema_state(&mut tx, changes)? != Some(target.version) {
            return Err("onchina schema initialization incomplete".into());
        }
        tx.commit().map_err(|e| format!("commit onchina schema failed: {e}"))
    }

    /// 固定的四版建表入口；后续字段不得在此单独增改。 / Fixed version-four base; subsequent field changes belong in SCHEMA_CHANGES.
    fn init_base_schema(tx: &mut postgres::Transaction<'_>) -> Result<(), String> {
        tx.batch_execute(
            "CREATE TABLE IF NOT EXISTS operation (
                operation_id TEXT PRIMARY KEY,
                registrar_account TEXT NOT NULL
                    CHECK (registrar_account ~ '^0x[0-9a-f]{64}$'),
                institution_code TEXT NOT NULL,
                actor_role TEXT NOT NULL,
                cid_number TEXT NOT NULL,
                citizen_account TEXT NOT NULL
                    CHECK (citizen_account ~ '^0x[0-9a-f]{64}$'),
                identity_level TEXT NOT NULL,
                payload_hex TEXT NOT NULL,
                identity_version BIGINT NOT NULL,
                authorization_until BIGINT NOT NULL,
                expires_at TIMESTAMPTZ NOT NULL,
                signed_at TIMESTAMPTZ
             );
             CREATE INDEX IF NOT EXISTS idx_citizen_onchain_operations_expiry
                ON operation(expires_at);

             CREATE TABLE IF NOT EXISTS signing (
                request_id TEXT PRIMARY KEY,
                sign_purpose TEXT NOT NULL,
                account_id TEXT NOT NULL
                    CHECK (account_id ~ '^0x[0-9a-f]{64}$'),
                call_data TEXT NOT NULL,
                nonce_value BIGINT NOT NULL,
                signing_hash TEXT NOT NULL,
                context_json JSONB NOT NULL,
                created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
                expires_at TIMESTAMPTZ NOT NULL,
                consumed_at TIMESTAMPTZ,
                processing_token TEXT,
                processing_until TIMESTAMPTZ,
                checked_at TIMESTAMPTZ
             );
             CREATE INDEX IF NOT EXISTS idx_chain_sign_sessions_expiry
                ON signing(expires_at) WHERE consumed_at IS NULL;

             CREATE TABLE IF NOT EXISTS challenge (
                payload_json JSONB NOT NULL CHECK (jsonb_typeof(payload_json) = 'object' AND payload_json ?& ARRAY['actionId','actorAccountId','actionType','expiresAt','consumed'] AND jsonb_typeof(payload_json->'actionId') = 'string' AND jsonb_typeof(payload_json->'actorAccountId') = 'string' AND jsonb_typeof(payload_json->'actionType') = 'string' AND jsonb_typeof(payload_json->'expiresAt') = 'number' AND jsonb_typeof(payload_json->'consumed') = 'boolean' AND payload_json->>'actorAccountId' ~ '^0x[0-9a-f]{64}$')
             );
             CREATE UNIQUE INDEX IF NOT EXISTS challenge_identity ON challenge((payload_json->>'actionId'));
             CREATE INDEX IF NOT EXISTS challenge_expiry ON challenge(((payload_json->>'expiresAt')::bigint));
             CREATE INDEX IF NOT EXISTS challenge_account ON challenge((payload_json->>'actorAccountId'));

             CREATE TABLE IF NOT EXISTS \"grant\" (
                payload_json JSONB NOT NULL CHECK (jsonb_typeof(payload_json) = 'object' AND payload_json ?& ARRAY['grantId','actorAccountId','actionType','expiresAt','consumed'] AND jsonb_typeof(payload_json->'grantId') = 'string' AND jsonb_typeof(payload_json->'actorAccountId') = 'string' AND jsonb_typeof(payload_json->'actionType') = 'string' AND jsonb_typeof(payload_json->'expiresAt') = 'number' AND jsonb_typeof(payload_json->'consumed') = 'boolean' AND payload_json->>'actorAccountId' ~ '^0x[0-9a-f]{64}$')
             );
             CREATE UNIQUE INDEX IF NOT EXISTS grant_identity ON \"grant\"((payload_json->>'grantId'));
             CREATE INDEX IF NOT EXISTS grant_expiry ON \"grant\"(((payload_json->>'expiresAt')::bigint));
             CREATE INDEX IF NOT EXISTS grant_account ON \"grant\"((payload_json->>'actorAccountId'));

             CREATE TABLE IF NOT EXISTS login (
                payload_json JSONB NOT NULL CHECK (jsonb_typeof(payload_json) = 'object' AND payload_json ?& ARRAY['challengeId','sessionId','accountId','expiresAt','consumed'] AND jsonb_typeof(payload_json->'challengeId') = 'string' AND jsonb_typeof(payload_json->'sessionId') = 'string' AND jsonb_typeof(payload_json->'accountId') = 'string' AND jsonb_typeof(payload_json->'expiresAt') = 'number' AND jsonb_typeof(payload_json->'consumed') = 'boolean' AND payload_json->>'accountId' ~ '^0x[0-9a-f]{64}$')
             );
             CREATE UNIQUE INDEX IF NOT EXISTS login_identity ON login((payload_json->>'challengeId'));
             CREATE INDEX IF NOT EXISTS login_expiry ON login(((payload_json->>'expiresAt')::bigint));
             CREATE INDEX IF NOT EXISTS login_account ON login((payload_json->>'accountId'));

             CREATE TABLE IF NOT EXISTS binding (
                binding_id TEXT PRIMARY KEY,
                candidate_id TEXT NOT NULL,
                institution_code TEXT NOT NULL,
                institution_cid TEXT NOT NULL,
                bound_account TEXT NOT NULL
                    CHECK (bound_account ~ '^0x[0-9a-f]{64}$'),
                bound_at TIMESTAMPTZ NOT NULL,
                state_code TEXT NOT NULL CHECK (state_code IN ('ACTIVE', 'INACTIVE'))
             );
             CREATE UNIQUE INDEX IF NOT EXISTS idx_node_binding_one_active
                ON binding ((state_code)) WHERE state_code = 'ACTIVE';

             CREATE TABLE IF NOT EXISTS enrollment (
                payload_json JSONB NOT NULL CHECK (jsonb_typeof(payload_json) = 'object' AND payload_json ?& ARRAY['bindingChallengeId','accountId','expiresAt','consumed'] AND jsonb_typeof(payload_json->'bindingChallengeId') = 'string' AND jsonb_typeof(payload_json->'accountId') = 'string' AND jsonb_typeof(payload_json->'expiresAt') = 'number' AND jsonb_typeof(payload_json->'consumed') = 'boolean' AND payload_json->>'accountId' ~ '^0x[0-9a-f]{64}$')
             );
             CREATE UNIQUE INDEX IF NOT EXISTS enrollment_identity ON enrollment((payload_json->>'bindingChallengeId'));
             CREATE INDEX IF NOT EXISTS enrollment_expiry ON enrollment(((payload_json->>'expiresAt')::bigint));
             CREATE INDEX IF NOT EXISTS enrollment_account ON enrollment((payload_json->>'accountId'));

             CREATE TABLE IF NOT EXISTS result (
                challenge_id TEXT PRIMARY KEY,
                payload_json JSONB NOT NULL CHECK (jsonb_typeof(payload_json) = 'object' AND payload_json ?& ARRAY['sessionId','accessToken','accountId','institutionCode','expiresAt','createdAt'] AND jsonb_typeof(payload_json->'sessionId') = 'string' AND jsonb_typeof(payload_json->'accessToken') = 'string' AND jsonb_typeof(payload_json->'accountId') = 'string' AND jsonb_typeof(payload_json->'institutionCode') = 'string' AND jsonb_typeof(payload_json->'expiresAt') = 'number' AND jsonb_typeof(payload_json->'createdAt') = 'string' AND payload_json->>'accountId' ~ '^0x[0-9a-f]{64}$')
             );
             CREATE INDEX IF NOT EXISTS result_expiry ON result(((payload_json->>'expiresAt')::bigint));
             CREATE INDEX IF NOT EXISTS result_account ON result((payload_json->>'accountId'));
             CREATE INDEX IF NOT EXISTS result_session ON result((payload_json->>'sessionId'));

             CREATE TABLE IF NOT EXISTS session (
                token_hash TEXT PRIMARY KEY CHECK(token_hash ~ '^[0-9a-f]{64}$'),
                payload_json JSONB NOT NULL CHECK (jsonb_typeof(payload_json) = 'object' AND payload_json ?& ARRAY['accountId','institutionCode','candidateId','expiresAt','lastActiveAt'] AND jsonb_typeof(payload_json->'accountId') = 'string' AND jsonb_typeof(payload_json->'institutionCode') = 'string' AND jsonb_typeof(payload_json->'candidateId') = 'string' AND jsonb_typeof(payload_json->'expiresAt') = 'number' AND jsonb_typeof(payload_json->'lastActiveAt') = 'number' AND payload_json->>'accountId' ~ '^0x[0-9a-f]{64}$' AND NOT (payload_json ? 'token'))
             );
             CREATE INDEX IF NOT EXISTS session_expiry ON session(((payload_json->>'expiresAt')::bigint));
             CREATE INDEX IF NOT EXISTS session_account ON session((payload_json->>'accountId'));
             CREATE INDEX IF NOT EXISTS session_activity ON session((payload_json->>'institutionCode'),((payload_json->>'lastActiveAt')::bigint));

             CREATE TABLE IF NOT EXISTS credential (
                credential_id TEXT PRIMARY KEY,
                person_cid TEXT NOT NULL,
                binding_revision TEXT NOT NULL CHECK (binding_revision ~ '^[1-9][0-9]*$'),
                account_id TEXT NOT NULL CHECK (account_id ~ '^0x[0-9a-f]{64}$'),
                passkey_data JSONB NOT NULL,
                created_at TIMESTAMPTZ NOT NULL DEFAULT now()
             );
             CREATE INDEX IF NOT EXISTS credential_binding
                ON credential(person_cid,binding_revision,account_id);

             CREATE TABLE IF NOT EXISTS ceremony (
                ceremony_id TEXT PRIMARY KEY,
                institution_cid TEXT NOT NULL,
                role_code TEXT NOT NULL,
                person_cid TEXT NOT NULL,
                binding_revision TEXT NOT NULL CHECK (binding_revision ~ '^[1-9][0-9]*$'),
                account_id TEXT NOT NULL CHECK (account_id ~ '^0x[0-9a-f]{64}$'),
                record_kind TEXT NOT NULL CHECK (record_kind IN ('REG', 'AUTH')),
                state_data JSONB NOT NULL,
                expires_at TIMESTAMPTZ NOT NULL
             );
             CREATE INDEX IF NOT EXISTS ceremony_expiry
                ON ceremony(expires_at);

             CREATE TABLE IF NOT EXISTS assertion (
                assertion_id TEXT PRIMARY KEY,
                institution_cid TEXT NOT NULL,
                role_code TEXT NOT NULL,
                person_cid TEXT NOT NULL,
                binding_revision TEXT NOT NULL CHECK (binding_revision ~ '^[1-9][0-9]*$'),
                account_id TEXT NOT NULL CHECK (account_id ~ '^0x[0-9a-f]{64}$'),
                expires_at TIMESTAMPTZ NOT NULL
             );
             CREATE INDEX IF NOT EXISTS assertion_expiry
                ON assertion(expires_at);

             CREATE TABLE IF NOT EXISTS \"transaction\" (
                row_id BIGSERIAL PRIMARY KEY,
                block_number BIGINT NOT NULL,
                extrinsic_index SMALLINT,
                event_index SMALLINT NOT NULL,
                tx_type TEXT NOT NULL,
                sender_account TEXT
                    CHECK (sender_account IS NULL OR sender_account ~ '^0x[0-9a-f]{64}$'),
                recipient_account TEXT
                    CHECK (recipient_account IS NULL OR recipient_account ~ '^0x[0-9a-f]{64}$'),
                amount_fen BIGINT NOT NULL,
                fee_fen BIGINT,
                block_timestamp TIMESTAMPTZ,
                created_at TIMESTAMPTZ NOT NULL DEFAULT now()
             );
             CREATE INDEX IF NOT EXISTS idx_tx_records_sender_account_id
                ON \"transaction\"(sender_account, block_number DESC);
             CREATE INDEX IF NOT EXISTS idx_tx_records_recipient_account_id
                ON \"transaction\"(recipient_account, block_number DESC);
             CREATE INDEX IF NOT EXISTS idx_tx_records_block
                ON \"transaction\"(block_number DESC);
             CREATE INDEX IF NOT EXISTS idx_tx_records_type ON \"transaction\"(tx_type);
             CREATE UNIQUE INDEX IF NOT EXISTS idx_tx_records_event
                ON \"transaction\"(block_number, event_index);

             CREATE TABLE IF NOT EXISTS projection (
                projection_key TEXT PRIMARY KEY,
                genesis_hash TEXT NOT NULL,
                block_hash TEXT NOT NULL DEFAULT '',
                block_number BIGINT,
                item_count BIGINT NOT NULL DEFAULT 0,
                account_count BIGINT NOT NULL DEFAULT 0,
                state_code TEXT NOT NULL CHECK (state_code IN ('OK', 'FAILED')),
                synced_at TIMESTAMPTZ NOT NULL DEFAULT now()
             );",
        )
        .map_err(|err| format!("init core schema failed: {}", postgres_error_text(&err)))?;
        Self::init_subject_partition_schema(tx)?;
        tx.batch_execute(crate::institutions::SCHEMA)
            .map_err(|err| format!("init legal representative photos failed: {err}"))?;

        Ok(())
    }

    fn set_schema_version(conn: &mut impl postgres::GenericClient, version: u32) -> Result<(), String> {
        let comment: String = conn
            .query_one(
                "SELECT format('COMMENT ON SCHEMA %I IS %L',current_schema(),$1::text)",
                &[&format!("onchina:{version}")],
            )
            .map_err(|e| e.to_string())?
            .get(0);
        conn.batch_execute(&comment)
            .map_err(|e| format!("write onchina schema format failed: {}", postgres_error_text(&e)))?;
        Ok(())
    }

    fn init_subject_partition_schema(
        conn: &mut impl postgres::GenericClient,
    ) -> Result<(), String> {
        conn.batch_execute(
            "CREATE TABLE IF NOT EXISTS identity (
                cid_number TEXT PRIMARY KEY,
                record_kind TEXT NOT NULL CHECK (record_kind IN ('CITIZEN', 'PUBLIC', 'PRIVATE')),
                province_code TEXT NOT NULL,
                city_code TEXT,
                created_at TIMESTAMPTZ NOT NULL DEFAULT now()
             );

             CREATE TABLE IF NOT EXISTS subject (
                cid_number TEXT NOT NULL,
                record_kind TEXT NOT NULL CHECK (record_kind IN ('CITIZEN', 'PUBLIC', 'PRIVATE')),
                full_name TEXT,
                short_name TEXT,
                state_code TEXT CHECK (state_code IN ('ACTIVE', 'REVOKED')),
                chain_status TEXT CHECK (chain_status IN ('ACTIVE_ON_CHAIN', 'REVOKED_ON_CHAIN')),
                subject_kind TEXT,
                profit_kind TEXT,
                province_code TEXT NOT NULL,
                city_code TEXT,
                town_code TEXT,
                institution_code TEXT,
                education_type TEXT,
                private_type TEXT,
                partnership_kind TEXT,
                legal_personality BOOLEAN,
                parent_cid TEXT,
                family_name TEXT,
                given_name TEXT,
                representative_cid TEXT,

                representative_account TEXT
                    CHECK (representative_account IS NULL OR
                           representative_account ~ '^0x[0-9a-f]{64}$'),
                source_type TEXT,
                creator_account TEXT
                    CHECK (creator_account IS NULL OR creator_account ~ '^0x[0-9a-f]{64}$'),
                updater_account TEXT
                    CHECK (updater_account IS NULL OR updater_account ~ '^0x[0-9a-f]{64}$'),
                created_at TIMESTAMPTZ NOT NULL,
                updated_at TIMESTAMPTZ NOT NULL,
                PRIMARY KEY (province_code, cid_number),
                -- 私权副表收敛到主体；仅已分类私权记录承接原有效值和市级必需约束。
                -- 法人属性保留主体原有NULL语义，不把旧副表派生的false写回主体。
                CONSTRAINT subject_private CHECK (
                    record_kind <> 'PRIVATE' OR private_type IS NULL OR (
                        private_type IN ('SOLE', 'PARTNERSHIP', 'COMPANY', 'CORPORATION',
                                         'WELFARE', 'ASSOCIATION')
                        AND city_code IS NOT NULL AND city_code NOT IN ('', '000')
                        AND institution_code IS NOT NULL
                        AND profit_kind IS NOT NULL AND profit_kind IN ('0', '1')
                        AND (partnership_kind IS NULL OR partnership_kind IN ('GENERAL', 'LIMITED'))
                    )
                )
             ) PARTITION BY LIST (province_code);

             CREATE TABLE IF NOT EXISTS citizen (
                cid_number TEXT NOT NULL,
                passport_no TEXT NOT NULL DEFAULT '',
                family_name TEXT NOT NULL DEFAULT '',
                given_name TEXT NOT NULL DEFAULT '',
                citizen_sex TEXT NOT NULL DEFAULT '',
                birth_date TEXT NOT NULL DEFAULT '',
                province_code TEXT NOT NULL,
                city_code TEXT NOT NULL,
                row_id BIGINT,
                account_id TEXT
                    CHECK (account_id IS NULL OR account_id ~ '^0x[0-9a-f]{64}$'),
                binding_revision BIGINT NOT NULL DEFAULT 0 CHECK (binding_revision >= 0),
                binding_block BIGINT,
                binding_hash TEXT CHECK (
                    binding_hash IS NULL OR
                    binding_hash ~ '^0x[0-9a-f]{64}$'
                ),
                citizen_status TEXT NOT NULL,
                voting_eligible BOOLEAN NOT NULL,
                valid_from TEXT NOT NULL DEFAULT '',
                valid_until TEXT NOT NULL DEFAULT '',
                status_at BIGINT,
                town_code TEXT NOT NULL DEFAULT '',
                birth_province TEXT NOT NULL DEFAULT '',
                birth_city TEXT NOT NULL DEFAULT '',
                birth_town TEXT NOT NULL DEFAULT '',
                archive_hash TEXT,
                tx_hash TEXT,
                block_number BIGINT,
                onchain_at TIMESTAMPTZ,
                creator_account TEXT NOT NULL
                    CHECK (creator_account ~ '^0x[0-9a-f]{64}$'),
                created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
                updater_account TEXT
                    CHECK (updater_account IS NULL OR updater_account ~ '^0x[0-9a-f]{64}$'),
                updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
                PRIMARY KEY (province_code, cid_number)
             ) PARTITION BY LIST (province_code);

             CREATE TABLE IF NOT EXISTS document (
                row_id BIGSERIAL,
                cid_number TEXT NOT NULL,
                province_code TEXT NOT NULL,
                city_code TEXT NOT NULL,
                file_name TEXT NOT NULL,
                document_type TEXT NOT NULL,
                file_size BIGINT NOT NULL DEFAULT 0,
                file_path TEXT NOT NULL,
                file_hash TEXT NOT NULL,
                uploader_account TEXT NOT NULL
                    CHECK (uploader_account ~ '^0x[0-9a-f]{64}$'),
                uploaded_at TIMESTAMPTZ NOT NULL DEFAULT now(),
                PRIMARY KEY (province_code, row_id)
             ) PARTITION BY LIST (province_code);

             CREATE TABLE IF NOT EXISTS government (
                cid_number TEXT NOT NULL,
                province_code TEXT NOT NULL,
                city_code TEXT,
                town_code TEXT,
                institution_code TEXT NOT NULL,
                source_kind TEXT NOT NULL DEFAULT 'CHAIN' CHECK (source_kind IN ('CHAIN', 'MANUAL')),
                PRIMARY KEY (province_code, cid_number)
             ) PARTITION BY LIST (province_code);

             CREATE TABLE IF NOT EXISTS account (
                cid_number TEXT NOT NULL,
                province_code TEXT NOT NULL,
                city_code TEXT,
                account_name TEXT NOT NULL,
                account_id TEXT
                    CHECK (account_id IS NULL OR account_id ~ '^0x[0-9a-f]{64}$'),
                created_at TIMESTAMPTZ NOT NULL,
                PRIMARY KEY (province_code, cid_number, account_name)
             ) PARTITION BY LIST (province_code);

             CREATE TABLE IF NOT EXISTS attachment (
                row_id BIGSERIAL,
                cid_number TEXT NOT NULL,
                province_code TEXT NOT NULL,
                city_code TEXT,
                file_name TEXT NOT NULL,
                doc_type TEXT NOT NULL,
                file_size BIGINT NOT NULL DEFAULT 0,
                file_path TEXT NOT NULL,
                uploader_account TEXT NOT NULL
                    CHECK (uploader_account ~ '^0x[0-9a-f]{64}$'),
                uploaded_at TIMESTAMPTZ NOT NULL,
                PRIMARY KEY (province_code, row_id)
             ) PARTITION BY LIST (province_code);

             CREATE TABLE IF NOT EXISTS audit (
                row_id BIGSERIAL,
                province_code TEXT NOT NULL,
                city_code TEXT,
                actor_account TEXT
                    CHECK (actor_account IS NULL OR actor_account ~ '^0x[0-9a-f]{64}$'),
                action_kind TEXT NOT NULL,
                target_cid TEXT,
                detail_json JSONB NOT NULL,
                created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
                PRIMARY KEY (province_code, row_id)
             ) PARTITION BY LIST (province_code);

             CREATE TABLE IF NOT EXISTS sequence (
                seq_key TEXT PRIMARY KEY,
                last_value BIGINT NOT NULL
             );
             CREATE TABLE IF NOT EXISTS passport (
                passport_no TEXT PRIMARY KEY,
                cid_number TEXT NOT NULL UNIQUE,
                province_code TEXT NOT NULL,
                city_code TEXT NOT NULL,
                created_at TIMESTAMPTZ NOT NULL DEFAULT now()
             );
             CREATE TABLE IF NOT EXISTS recycle (
                pool_id TEXT PRIMARY KEY,
                passport_no TEXT NOT NULL,
                source_cid TEXT NOT NULL DEFAULT '',
                deleted_at TIMESTAMPTZ NOT NULL DEFAULT now(),
                released_at TIMESTAMPTZ NOT NULL DEFAULT now(),
                used_at TIMESTAMPTZ,
                used_cid TEXT
             );

             CREATE INDEX IF NOT EXISTS idx_passport_number_recycle_available
                ON recycle(released_at, pool_id) WHERE used_at IS NULL;
             CREATE INDEX IF NOT EXISTS idx_subjects_city
                ON subject(province_code, city_code, record_kind, cid_number);
             CREATE INDEX IF NOT EXISTS idx_subjects_town
                ON subject(province_code, city_code, town_code, record_kind, cid_number);
             CREATE INDEX IF NOT EXISTS idx_subjects_scope_created
                ON subject(subject_kind, province_code, city_code, created_at DESC, cid_number DESC);
             CREATE INDEX IF NOT EXISTS idx_subjects_exact_lookup
                ON subject(subject_kind, province_code, city_code, cid_number, full_name, short_name);
             CREATE INDEX IF NOT EXISTS idx_subjects_legal_rep
                ON subject(province_code, representative_cid);
             CREATE INDEX IF NOT EXISTS idx_subjects_education
                ON subject(province_code, city_code, institution_code, education_type);
             CREATE INDEX IF NOT EXISTS idx_citizens_scope_created
                ON citizen(province_code, city_code, created_at DESC, row_id DESC);
             CREATE INDEX IF NOT EXISTS idx_citizens_province_created
                ON citizen(province_code, created_at DESC, row_id DESC);
             CREATE INDEX IF NOT EXISTS idx_citizens_exact_lookup
                ON citizen(province_code, city_code, cid_number, passport_no, account_id);
             CREATE INDEX IF NOT EXISTS idx_citizens_passport_no ON citizen(passport_no);
             CREATE INDEX IF NOT EXISTS idx_citizens_account_id
                ON citizen(account_id) WHERE account_id IS NOT NULL;
             CREATE INDEX IF NOT EXISTS idx_citizens_town_scope
                ON citizen(province_code, city_code, town_code, created_at DESC, row_id DESC);
             CREATE INDEX IF NOT EXISTS idx_citizens_birth_scope
                ON citizen(birth_province, birth_city, birth_town, created_at DESC, row_id DESC);
             CREATE INDEX IF NOT EXISTS idx_citizen_documents_cid
                ON document(province_code, cid_number, uploaded_at DESC, row_id DESC);
             CREATE INDEX IF NOT EXISTS idx_citizen_documents_type
                ON document(province_code, cid_number, document_type);
             CREATE INDEX IF NOT EXISTS idx_gov_city
                ON government(province_code, city_code, institution_code);
             CREATE INDEX IF NOT EXISTS idx_accounts_cid ON account(province_code, cid_number);
             CREATE INDEX IF NOT EXISTS idx_docs_cid
                ON attachment(province_code, cid_number, uploaded_at DESC);
             CREATE INDEX IF NOT EXISTS idx_audit_scope_time
                ON audit(province_code, city_code, created_at DESC);",
        )
        .map_err(|err| {
            format!(
                "init subject partition schema failed: {}",
                postgres_error_text(&err)
            )
        })?;

        for province in crate::cid::china::provinces() {
            Self::create_subject_partitions(conn, province.province_code)?;
        }
        Ok(())
    }

    fn create_subject_partitions(
        conn: &mut impl postgres::GenericClient,
        province_code: &str,
    ) -> Result<(), String> {
        for table in PARTITIONED_TABLES {
            let partition_name = format!("{}{}", table, province_code.to_ascii_lowercase());
            let sql = format!(
                "CREATE TABLE IF NOT EXISTS {partition_name} PARTITION OF {table} \
                 FOR VALUES IN ('{province_code}')"
            );
            conn.batch_execute(sql.as_str()).map_err(|err| {
                format!(
                    "init partition {partition_name} failed: {}",
                    postgres_error_text(&err)
                )
            })?;
        }
        Ok(())
    }
}

#[cfg(any(test, feature = "test-support"))]
database_fixtures!(isolated);

#[cfg(test)]
mod schema_tests {
    db_tests!(database_schema_tests);
}

pub(crate) mod embedded {
    //! 启动和停止随包私有PostgreSQL实例，管理本机数据及连接配置。 / Start and stop the private PostgreSQL instance with the package to manage the native data and connection configuration.

    use std::path::{Path, PathBuf};
    use std::process::Command;
    use std::time::Duration;

    /// 私有实例默认端口(避开系统 PG 的 5432)。 / The default port of the private instance (avoid the 5432 of the system PG).
    const DEFAULT_PG_PORT: &str = "5433";
    /// onchina 业务库名 / 超级用户名(本机 trust 鉴权,口令为空)。 / Onchina business library name / super user name (this machine trust authentication, password is empty).
    const PG_DB_NAME: &str = "onchina";
    const PG_SUPERUSER: &str = "postgres";
    /// 就绪探活:最多等待轮次 × 间隔。 / Ready to explore: the maximum waiting round × interval.
    const READY_MAX_ATTEMPTS: u32 = 60;
    const READY_INTERVAL: Duration = Duration::from_millis(500);

    /// 是否启用内嵌 PG(桌面安装默认开;大市外部托管 PG 时关)。 / Whether to enable embedded PG (desktop installation is turned on by default; large market external hosting PG time off).
    pub(crate) fn is_enabled() -> bool {
        std::env::var("ONCHINA_EMBEDDED_PG")
            .ok()
            .map(|v| {
                let v = v.trim().to_ascii_lowercase();
                v == "1" || v == "true" || v == "yes"
            })
            .unwrap_or(false)
    }

    fn pg_port() -> String {
        std::env::var("ONCHINA_PG_PORT")
            .ok()
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| DEFAULT_PG_PORT.to_string())
    }

    /// PG 二进制目录:`ONCHINA_PG_BIN_DIR`(node 从 Tauri resource 解析后传入); / PG binary directory:`ONCHINA_PG_BIN_DIR`(node is transmitted from Tauri resource analysis);
    /// 兜底用 onchina 可执行文件同目录(开发期 `cargo build` 后手动放置或软链)。 / Fall back to the onchina executable's directory, populated manually or through a symlink after cargo build during development.
    fn pg_bin_dir() -> PathBuf {
        if let Some(dir) = std::env::var("ONCHINA_PG_BIN_DIR")
            .ok()
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty())
        {
            return PathBuf::from(dir);
        }
        std::env::current_exe()
            .ok()
            .and_then(|exe| exe.parent().map(Path::to_path_buf))
            .unwrap_or_else(|| PathBuf::from("."))
    }

    /// PG 数据目录:`ONCHINA_PG_DATA_DIR`(node 传 `base_path/pgdata`);默认本国家目录下 `pgdata`。 / PG data directory: ONCHINA_PG_DATA_DIR, supplied by the node as base_path/pgdata; default to pgdata under the national directory.
    pub(crate) fn pg_data_dir() -> Result<PathBuf, String> {
        if let Some(dir) = std::env::var("ONCHINA_PG_DATA_DIR")
            .ok()
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty())
        {
            return Ok(PathBuf::from(dir));
        }
        Ok(private::national_data_dir(genesis::core_const::CHAIN_ID)?.join("pgdata"))
    }

    /// 解析某个 PG 可执行文件(带平台后缀)。 / Parse a PG executable file (with platform suffix).
    fn pg_tool(name: &str) -> PathBuf {
        let exe = if cfg!(windows) {
            format!("{name}.exe")
        } else {
            name.to_string()
        };
        pg_bin_dir().join(exe)
    }

    /// 给 PG 子进程注入保底 locale。`C` 三平台必带(macOS/Linux 无需生成、Windows 无害), / Inject the bottom locale into the PG subprocess. `C` three platforms must be brought (macOS/Linux does not need to be generated, Windows is harmless),
    /// 规避 macOS「postmaster became multithreaded during startup」(无有效 locale 时 / Avoid macOS "postmaster became multithreaded during startup" (when there is no valid locale
    /// CoreFoundation 触发多线程,postmaster 直接 FATAL 退出)。与集群 `--no-locale` / CoreFoundation triggers multithreading, and postmaster exits directly from FATAL). With the cluster `--no-locale`
    /// (C 排序)一致,不改语义;UTF8 是编码,中文数据存取不受影响。 / (C sorting) consistent, no semantics change; UTF8 is coded, and Chinese data access is not affected.
    ///
    /// 必须显式设置:双击启动(macOS LaunchServices)与 launchd 都是无 `LANG` 的精简 / Must be explicitly set: Double-click start (macOS LaunchServices) and launchd are simplified without `LANG`
    /// 环境,只有从 Terminal 启动才会带 shell 的 locale——不能依赖用户机器环境。 / Environment, only starting from Terminal will bring shell locale - cannot rely on the user's machine environment.
    fn apply_pg_locale(cmd: &mut Command) {
        cmd.env("LC_ALL", "C");
        cmd.env("LANG", "C");
    }

    fn run(tool: &Path, args: &[&str]) -> Result<(), String> {
        let mut cmd = Command::new(tool);
        cmd.args(args);
        apply_pg_locale(&mut cmd);
        let output = cmd
            .output()
            .map_err(|e| format!("run {} failed: {e}", tool.display()))?;
        if !output.status.success() {
            return Err(format!(
                "{} exited with {}: {}",
                tool.display(),
                output.status,
                String::from_utf8_lossy(&output.stderr).trim()
            ));
        }
        Ok(())
    }

    /// 本机 trust 鉴权下的连接串(无口令);`db` 指定连接库。 / The connection string under the native trust authentication (no password); `db` specifies the connection library.
    fn database_url_for(db: &str) -> String {
        format!("postgres://{PG_SUPERUSER}@127.0.0.1:{}/{db}", pg_port())
    }

    // 只检查本仓实际访问的配置和PID文件；数据库内部格式仍由PostgreSQL管理。 / Guard the config and PID files used here; PostgreSQL owns its storage format.
    fn checked_pg_directory(path: &Path, create: bool) -> Result<private::Directory, String> {
        let directory = private::Directory::open(path, create)?;
        for name in ["PG_VERSION", "postgresql.conf", "postgresql.auto.conf", "pg_hba.conf", "postmaster.pid", "postmaster.opts"] {
            directory.open_file(name)?;
        }
        Ok(directory)
    }

    /// 确保内嵌 PG 已就绪并返回 onchina 业务库的 `DATABASE_URL`。 / Make sure that the embedded PG is ready and returns the `DATABASE_URL` of the onchina business library.
    ///
    /// 幂等:已 initdb 不重做;postmaster 已在跑则复用;`onchina` 库存在则跳过建库。 / Idempotent: do not rerun initdb after initialization; reuse a running postmaster; skip database creation if the onchina database already exists.
    pub(crate) fn ensure_started() -> Result<String, String> {
        let data_dir = pg_data_dir()?;
        let _directory = checked_pg_directory(&data_dir, true)?;
        let port = pg_port();

        // 1) 首启 initdb(以 `PG_VERSION` 文件判定是否已初始化)。 / 1) Start initdb for the first time (to determine whether it has been initialized by the `PG_VERSION` file).
        if !data_dir.join("PG_VERSION").is_file() {
            std::fs::create_dir_all(&data_dir)
                .map_err(|e| format!("create pg data dir failed: {e}"))?;
            let data = data_dir.to_string_lossy().to_string();
            run(
                &pg_tool("initdb"),
                &[
                    "-D",
                    data.as_str(),
                    "-U",
                    PG_SUPERUSER,
                    "--auth-local=trust",
                    "--auth-host=trust",
                    "--encoding=UTF8",
                    "--no-locale",
                ],
            )?;
            tracing::info!(data_dir = %data_dir.display(), "embedded postgres initialized");
        }

        // 既有私有集群同样更新所属配置，修复旧生成值而不重建数据。 / Existing private clusters also update the configuration to repair the old generated value without reconstructing the data.
        let archive_dir = std::env::var("ONCHINA_PG_WAL_ARCHIVE_DIR").ok();
        configure_postgresql_conf(&data_dir, archive_dir.as_deref())?;

        // 2) 未运行则启动；已运行时重载本产品配置，不遗留旧归档命令。 / 2) Start if it is not running; reload this product configuration when it is running, and do not leave the old archive command.
        if is_running(&data_dir) {
            let data = data_dir.to_string_lossy().to_string();
            run(&pg_tool("pg_ctl"), &["reload", "-D", data.as_str()])?;
        } else {
            let data = data_dir.to_string_lossy().to_string();
            let log = data_dir.join("postgres.log");
            let log_arg = log.to_string_lossy().to_string();
            // -o 透传 postmaster 选项:私有端口 + 只监听 127.0.0.1。 / -O Transmission postmaster option: private port + only listening 127.0.0.1.
            let options = format!("-p {port} -h 127.0.0.1");
            run(
                &pg_tool("pg_ctl"),
                &[
                    "start",
                    "-D",
                    data.as_str(),
                    "-l",
                    log_arg.as_str(),
                    "-o",
                    options.as_str(),
                    "-w",
                    "-t",
                    "60",
                ],
            )?;
            tracing::info!(port = %port, "embedded postgres started");
        }

        // 3) 就绪探活(连 postgres 维护库)。 / 3) Ready to explore (even postgres maintenance library).
        wait_ready()?;

        // 4) 幂等建 onchina 业务库。 / 4) Create the onchina application database idempotently.
        ensure_database()?;

        Ok(database_url_for(PG_DB_NAME))
    }

    /// 退出期优雅停 PG(best-effort,不阻塞退出)。 / During the exit period, stop PG gracefully (best-effort, do not block exit).
    pub(crate) fn stop() {
        let data_dir = match pg_data_dir() {
            Ok(path) => path,
            Err(error) => {
                tracing::warn!(%error, "embedded postgres data directory unavailable");
                return;
            }
        };
        if !data_dir.exists() { return; }
        let _directory = match checked_pg_directory(&data_dir, false) {
            Ok(directory) => directory,
            Err(error) => { tracing::warn!(%error, "refusing unsafe postgres stop directory"); return; }
        };
        if !is_running(&data_dir) {
            return;
        }
        let data = data_dir.to_string_lossy().to_string();
        match run(
            &pg_tool("pg_ctl"),
            &["stop", "-D", data.as_str(), "-m", "fast", "-w"],
        ) {
            Ok(()) => tracing::info!("embedded postgres stopped"),
            Err(err) => tracing::warn!(error = %err, "stop embedded postgres failed"),
        }
    }

    fn is_running(data_dir: &Path) -> bool {
        let data = data_dir.to_string_lossy().to_string();
        let mut cmd = Command::new(pg_tool("pg_ctl"));
        cmd.args(["status", "-D", data.as_str()]);
        apply_pg_locale(&mut cmd);
        cmd.output().map(|o| o.status.success()).unwrap_or(false)
    }

    /// 生成归档命令；路径作为单个Shell参数，保留空格、引号和美元符号的原意。 / Generate archive commands; the path is used as a single Shell parameter, retaining the original meaning of spaces, quotation marks and dollar symbols.
    pub(crate) fn archive_command(directory: &str) -> String {
        if cfg!(windows) {
            format!("copy \"%p\" \"{directory}\\%f\"")
        } else {
            let target = format!("'{}/%f'", directory.replace('\'', "'\\''"));
            format!("test ! -f {target} && cp '%p' {target}")
        }
    }

    /// 只维护私有集群所属的四个设置，重复启动不追加重复配置、不改其它参数。 / Only maintain the four settings to which the private cluster belongs, and do not add duplicate configurations or change other parameters for repeated startup.
    pub(crate) fn configure_postgresql_conf(
        data_dir: &Path,
        archive_dir: Option<&str>,
    ) -> Result<(), String> {
        let conf = data_dir.join("postgresql.conf");
        let original =
            std::fs::read_to_string(&conf).map_err(|e| format!("read postgresql.conf failed: {e}"))?;
        let marker = "# ── onchina 内嵌实例(Card 05)──";
        let retained = original
            .lines()
            .filter(|line| {
                line.trim() != marker
                    && !line.split_once('=').is_some_and(|(key, _)| {
                        [
                            "listen_addresses",
                            "wal_level",
                            "archive_mode",
                            "archive_command",
                        ]
                        .contains(&key.trim())
                    })
            })
            .collect::<Vec<_>>()
            .join("\n");
        let mut extra = format!("\n{marker}\nlisten_addresses = '127.0.0.1'\n");
        if let Some(directory) = archive_dir.map(str::trim).filter(|value| !value.is_empty()) {
            std::fs::create_dir_all(directory)
                .map_err(|e| format!("create wal archive dir failed: {e}"))?;
            // PostgreSQL配置字符串先还原Shell命令，再由Shell解析路径，两个层级分别转义。 / PostgreSQL configuration string first restores the Shell command, and then Shell parses the path, and the two levels are escaped separately.
            let command = archive_command(directory)
                .replace('\\', "\\\\")
                .replace('\'', "''");
            extra.push_str("wal_level = replica\narchive_mode = on\n");
            extra.push_str(&format!("archive_command = '{command}'\n"));
        } else {
            extra.push_str("archive_mode = off\n");
        }
        let updated = format!("{}{extra}", retained.trim_end());
        if updated != original {
            std::fs::write(&conf, updated).map_err(|e| format!("write postgresql.conf failed: {e}"))?;
        }
        Ok(())
    }

    fn wait_ready() -> Result<(), String> {
        let admin_url = database_url_for("postgres");
        for _ in 0..READY_MAX_ATTEMPTS {
            if postgres::Client::connect(admin_url.as_str(), postgres::NoTls).is_ok() {
                return Ok(());
            }
            std::thread::sleep(READY_INTERVAL);
        }
        Err("embedded postgres did not become ready in time".to_string())
    }

    fn ensure_database() -> Result<(), String> {
        let admin_url = database_url_for("postgres");
        let mut client = postgres::Client::connect(admin_url.as_str(), postgres::NoTls)
            .map_err(|e| format!("connect embedded postgres failed: {e}"))?;
        let exists: bool = client
            .query_one(
                "SELECT EXISTS(SELECT 1 FROM pg_database WHERE datname = $1)",
                &[&PG_DB_NAME],
            )
            .map_err(|e| format!("query onchina database failed: {e}"))?
            .get(0);
        if !exists {
            // 库名为固定常量,无注入风险;CREATE DATABASE 不可在事务内。 / The library name is a fixed constant and there is no risk of injection; CREATE DATABASE cannot be in the transaction.
            client
                .batch_execute(&format!("CREATE DATABASE \"{PG_DB_NAME}\""))
                .map_err(|e| format!("create onchina database failed: {e}"))?;
            tracing::info!(db = PG_DB_NAME, "embedded postgres database created");
        }
        Ok(())
    }

    #[cfg(test)]
    #[test]
    fn pg_directory_and_pid_links_cannot_select_another_country_database() {
        let root=std::env::current_dir().unwrap().join("target").join(format!("pg-leaf-link-{}",std::process::id()));
        let other=root.join("other-pg");std::fs::create_dir_all(&other).unwrap();
        std::fs::write(other.join("postmaster.pid"),b"foreign PID fixture").unwrap();
        let alias=root.join("national-pg");
        #[cfg(unix)] std::os::unix::fs::symlink(&other,&alias).unwrap();
        #[cfg(windows)] assert!(std::process::Command::new("cmd").args(["/C","mklink","/J"]).arg(&alias).arg(&other).status().unwrap().success());
        assert!(checked_pg_directory(&alias,false).is_err());
        let normal=root.join("normal-pg");std::fs::create_dir_all(&normal).unwrap();
        #[cfg(unix)] std::os::unix::fs::symlink(other.join("postmaster.pid"),normal.join("postmaster.pid")).unwrap();
        #[cfg(windows)] std::os::windows::fs::symlink_file(other.join("postmaster.pid"),normal.join("postmaster.pid")).unwrap();
        assert!(checked_pg_directory(&normal,false).is_err());
        assert_eq!(std::fs::read(other.join("postmaster.pid")).unwrap(),b"foreign PID fixture");
        std::fs::remove_dir_all(root).unwrap();
    }
}

// 读取治理公民资料并映射结构化数据库记录。 / Read governance citizen data and map structured database records.

impl Db {
    /// 机构治理按账户读取最小身份投影，沿用原查询的空值、修剪和最新记录语义。 / Institutional governance reads the minimum identity projection by account, and follows the empty value, trimming and latest record semantics of the original query.

    /// 法定代表人治理按CID读取同一最小身份投影，不依赖注册局二进制。 / The legal representative governance reads the same minimum identity projection according to CID and does not rely on the registry binary.
    pub(crate) fn find_governance_citizen_by_cid(
        &self,
        cid_number: &str,
    ) -> Result<Option<crate::institutions::GovernanceCitizen>, String> {
        let cid_number = cid_number.trim().to_string();
        if cid_number.is_empty() {
            return Ok(None);
        }
        self.with_client(move |conn| {
            let row = conn
                .query_opt(
                    "SELECT cid_number, family_name, given_name, account_id
                 FROM citizen WHERE cid_number = $1 ORDER BY created_at DESC LIMIT 1",
                    &[&cid_number],
                )
                .map_err(|e| format!("query governance citizen by cid failed: {e}"))?;
            Ok(row.as_ref().map(governance_citizen_from_row))
        })
    }

    pub(crate) fn full_name_exists(
        &self,
        full_name: &str,
        province_code: Option<&str>,
        city_code: Option<&str>,
        exclude_cid_number: Option<&str>,
    ) -> Result<bool, String> {
        let full_name = full_name.trim().to_string();
        let province_code = province_code.map(str::to_string);
        let city_code = city_code.map(str::to_string);
        let exclude_cid_number = exclude_cid_number.map(str::to_string);
        self.with_client(move |conn| {
            let row = conn
                .query_one(
                    "SELECT EXISTS (
                        SELECT 1 FROM subject
                        WHERE record_kind IN ('PUBLIC', 'PRIVATE')
                          AND full_name = $1
                          AND ($2::text IS NULL OR province_code = $2)
                          AND ($3::text IS NULL OR city_code = $3)
                          AND ($4::text IS NULL OR cid_number <> $4)
                     )",
                    &[
                        &full_name,
                        &province_code,
                        &city_code,
                        &exclude_cid_number,
                    ],
                )
                .map_err(|e| format!("query full_name conflict failed: {e}"))?;
            Ok(row.get(0))
        })
    }

    pub fn get_institution_with_accounts(
        &self,
        cid_number: &str,
    ) -> Result<
        Option<(
            crate::institutions::Institution,
            Vec<crate::institutions::InstitutionAccount>,
        )>,
        String,
    > {
        let cid_number = cid_number.trim().to_string();
        self.with_client(move |conn| Self::get_institution_with_accounts_conn(conn, &cid_number))
    }

    /// 机构信息只更新所属法人；不回写旧快照中的名称、法代或照片。 / Update only the parent without writing back names, representatives or photos from a stale snapshot.
    pub(crate) fn update_institution_parent(
        &self,
        expected: &crate::institutions::Institution,
        parent_cid_number: Option<Option<&str>>,
    ) -> Result<Option<crate::institutions::Institution>, String> {
        let expected = expected.clone();
        let parent = parent_cid_number.map(|parent| parent.map(str::to_string));
        self.with_client(move |conn| {
            let mut tx = conn.transaction().map_err(|e| e.to_string())?;
            crate::authentication::repo::lock_node_binding_conn(&mut tx)?;
            // 保存期间锁定目标，只比较所属法人校验依赖的身份、地域、属性和原父级。 / Lock the target and retain the identity, locality, profit and parent used by validation.
            let row = tx.query_opt(
                "SELECT cid_number FROM subject
                 WHERE province_code = $1 AND cid_number = $2
                   AND record_kind IN ('PUBLIC', 'PRIVATE') AND institution_code = $3
                   AND profit_kind = $4 AND city_code = $5
                   AND COALESCE(town_code, '') = $6
                   AND parent_cid IS NOT DISTINCT FROM $7 AND state_code = $8
                 FOR UPDATE",
                &[&expected.province_code, &expected.cid_number, &expected.institution_code,
                  &expected.p1, &expected.city_code, &expected.town_code,
                  &expected.parent_cid_number, &expected.status],
            ).map_err(|e| format!("lock institution information failed: {e}"))?;
            if row.is_none() { return Ok(None); }
            if let Some(parent) = parent {
                tx.execute(
                    "UPDATE subject SET parent_cid = $1, updated_at = now()
                     WHERE province_code = $2 AND cid_number = $3",
                    &[&parent, &expected.province_code, &expected.cid_number],
                ).map_err(|e| format!("update institution parent failed: {e}"))?;
            }
            let stored = Self::get_institution_with_accounts_conn(&mut tx, &expected.cid_number)?
                .map(|(institution, _)| institution);
            tx.commit().map_err(|e| format!("commit institution information failed: {e}"))?;
            Ok(stored)
        })
    }

    pub(crate) fn chain_public_institution_cid_by_code(
        &self,
        institution_code: &str,
    ) -> Result<Option<String>, String> {
        let institution_code = institution_code.trim().to_string();
        self.with_client(move |conn| {
            let rows = conn
                .query(
                    "SELECT cid_number
                     FROM government
                     WHERE source_kind = 'CHAIN'
                       AND institution_code = $1
                     ORDER BY cid_number ASC
                     LIMIT 2",
                    &[&institution_code],
                )
                .map_err(|e| {
                    format!(
                        "query chain public institution by code failed: {}",
                        crate::database::postgres_error_text(&e)
                    )
                })?;
            if rows.len() > 1 {
                return Err(format!(
                    "chain public institution code {institution_code} is not unique in local projection"
                ));
            }
            rows.first()
                .map(|row| crate::institutions::institution_column(row, "cid_number"))
                .transpose()
                .map_err(|error| format!("decode federal registry code failed: {error}"))
        })
    }

    /// `get_institution_with_accounts` 的 conn 级版本,供已持有连接的 / The conn-level version of `get_institution_with_accounts`, for those who have been connected
    /// 注册局动作派发(workspace/actions.rs 注销校验）直接复用,避免嵌套 with_client。 / The workspace/actions.rs logout verification is directly reused to avoid nesting with_client.
    pub(crate) fn get_institution_with_accounts_conn(
        conn: &mut impl postgres::GenericClient,
        cid_number: &str,
    ) -> Result<
        Option<(
            crate::institutions::Institution,
            Vec<crate::institutions::InstitutionAccount>,
        )>,
        String,
    > {
        use crate::institutions::institution_column;
        let cid_number = cid_number.trim().to_string();
        {
            let row = conn
                .query_opt(
                    "SELECT s.cid_number, s.subject_kind,
                            s.profit_kind, s.province_code, s.city_code, s.institution_code,
                            s.private_type, s.partnership_kind, s.legal_personality,
                            s.parent_cid, s.creator_account, s.created_at,
                            s.full_name, s.short_name, s.town_code,
                            s.education_type, s.family_name, s.given_name, s.representative_cid,
	                            p.file_path, p.file_name,
		                            p.mime_type, octet_length(p.file_data)::bigint AS photo_size,
	                            s.representative_account, s.state_code, s.chain_status, s.full_name_zh, s.short_name_zh, s.full_name_en, s.short_name_en
		                     FROM subject s
		                     LEFT JOIN government g ON g.province_code = s.province_code AND g.cid_number = s.cid_number
                             LEFT JOIN photo p ON p.institution_cid = s.cid_number
	                     WHERE s.record_kind IN ('PUBLIC', 'PRIVATE') AND s.cid_number = $1
	                     LIMIT 1",
                    &[&cid_number],
                )
                .map_err(|e| format!("query institution failed: {e}"))?;
            let Some(row) = row else {
                return Ok(None);
            };
            let inst = institution_from_subject_row(&row)
                .map_err(|error| format!("decode institution detail failed: {error}"))?;
            let account_rows = conn
                .query(
                    "SELECT cid_number, account_name, account_id, created_at
                     FROM account
                     WHERE cid_number = $1
                     ORDER BY account_name ASC",
                    &[&cid_number],
                )
                .map_err(|e| format!("query institution accounts failed: {e}"))?;
            let mut accounts = Vec::with_capacity(account_rows.len());
            for row in account_rows {
                accounts.push(crate::institutions::InstitutionAccount {
                    cid_number: institution_column(&row, "cid_number")?,
                    account_name: institution_column(&row, "account_name")?,
                    account_id: institution_column(&row, "account_id")?,
                    creator_account_id: None,
                    created_at: institution_column(&row, "created_at")?,
                });
            }
            Ok(Some((inst, accounts)))
        }
    }

    /// 与读合并投影共用 CID 事务锁，避免同 CID 并发创建或链下正本被旧快照覆盖。 / Share the CID transaction lock with the read merger projection to avoid simultaneous creation with CID or the under-chain original being overwritten by the old snapshot.

    /// last_value 保存最后已分配值；首次启用只在原子插入时接续既有最大 ID。 / last_value saves the last allocated value; enable the existing maximum ID only when the atom is inserted for the first time.

    pub fn upsert_institution_row(
        &self,
        inst: &crate::institutions::Institution,
    ) -> Result<(), String> {
        let inst = inst.clone();
        self.with_client(move |conn| {
            let mut tx = conn
                .transaction()
                .map_err(|e| format!("begin institution write failed: {e}"))?;
            crate::authentication::repo::lock_node_binding_conn(&mut tx)?;
            Self::upsert_target_subject_rows(&mut tx, &inst)?;
            tx.commit()
                .map_err(|e| format!("commit institution write failed: {e}"))
        })
    }

    pub fn search_legal_representative_citizens_in_scope(
        &self,
        q: &str,
        page_size: usize,
        scope: &crate::institutions::LegalRepresentativeCitizenScope,
    ) -> Result<Vec<String>, String> {
        let q = q.trim().to_string();
        let province_code = scope.province_code().map(str::to_string);
        let city_code = scope.city_code().map(str::to_string);
        self.with_client(move |conn| {
            let limit = i64::try_from(page_size).map_err(|_| "page_size too large".to_string())?;
            let rows = conn
                .query(
                    "SELECT cid_number
                     FROM citizen
                     WHERE citizen_status = 'NORMAL'
                       AND ($1::text IS NULL OR province_code = $1)
                       AND ($2::text IS NULL OR city_code = $2)
                       AND cid_number ILIKE '%' || $3 || '%'
                     ORDER BY cid_number ASC
                     LIMIT $4",
                    &[&province_code, &city_code, &q, &limit],
                )
                .map_err(|e| format!("query legal representative citizens failed: {e}"))?;
            Ok(rows
                .iter()
                .map(|row| row.get::<_, String>(0))
                .collect::<Vec<_>>())
        })
    }

    pub fn persist_registered_institution(
        tx: &mut postgres::Transaction<'_>,
        inst: &crate::institutions::Institution,
        registrar: &str,
        accounts: &[crate::chain_runtime::OnChainInstitutionAccount],
    ) -> Result<(), String> {
        Self::upsert_target_subject_rows(tx, inst)?;
        tx.execute(
            "UPDATE subject SET registrar_cid = $3 WHERE province_code = $1 AND cid_number = $2",
            &[&inst.province_code, &inst.cid_number, &registrar],
        ).map_err(|error| error.to_string())?;
        for account in accounts {
            if account.cid_number != inst.cid_number.as_bytes() {
                return Err("confirmed institution account CID mismatch".into());
            }
            let account_name = std::str::from_utf8(&account.account_name).map_err(|error| error.to_string())?;
            let account_id = format!("0x{}", hex::encode(account.account_id));
            tx.execute(
                "INSERT INTO account (cid_number, province_code, city_code, account_name, account_id, created_at)
                 VALUES ($1, $2, $3, $4, $5, $6)
                 ON CONFLICT (province_code, cid_number, account_name) DO UPDATE SET account_id = EXCLUDED.account_id",
                &[&inst.cid_number, &inst.province_code, &inst.city_code, &account_name, &account_id, &inst.created_at],
            ).map_err(|error| error.to_string())?;
        }
        Ok(())
    }

    pub(crate) fn upsert_target_subject_rows<C: postgres::GenericClient>(
        conn: &mut C,
        inst: &crate::institutions::Institution,
    ) -> Result<(), String> {
        let kind = match inst.category {
            crate::cid::InstitutionCategory::PrivateInstitution => "PRIVATE",
            crate::cid::InstitutionCategory::GovInstitution => "PUBLIC",
        };
        let province_code = inst.province_code.clone();
        let city_code = if inst.city_code == "000" || inst.city_code.is_empty() {
            None
        } else {
            Some(inst.city_code.clone())
        };
        let town_code = if inst.town_code.trim().is_empty() {
            None
        } else {
            Some(inst.town_code.clone())
        };
        Self::upsert_target_id_row(
            conn,
            inst.cid_number.as_str(),
            kind,
            province_code.as_str(),
            city_code.as_deref(),
        )?;
        Self::delete_target_rows_outside_scope(
            conn,
            "subject",
            inst.cid_number.as_str(),
            province_code.as_str(),
        )?;
        let category = institution_category_text(inst.category);
        // 行政区名字不入库(china.sqlite 单源),只写 province_code/city_code/town_code。 / The name of the administrative district is not included in the library (china.sqlite single source), only write province_code/city_code/town_code.
        conn.execute(
            "INSERT INTO subject (cid_number, record_kind, full_name, short_name, subject_kind, profit_kind, province_code, city_code, town_code, institution_code, education_type, private_type, partnership_kind, legal_personality, parent_cid, family_name, given_name, representative_cid, representative_account, creator_account, created_at, state_code, chain_status, full_name_zh, short_name_zh, full_name_en, short_name_en, updated_at) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17, $18, $19, $20, $21, $22, $23, $24, $25, $26, $27, now()) ON CONFLICT(province_code,cid_number) DO UPDATE SET record_kind=EXCLUDED.record_kind, full_name=EXCLUDED.full_name, short_name=EXCLUDED.short_name, subject_kind=EXCLUDED.subject_kind, profit_kind=EXCLUDED.profit_kind, city_code=EXCLUDED.city_code, town_code=EXCLUDED.town_code, institution_code=EXCLUDED.institution_code, education_type=EXCLUDED.education_type, private_type=EXCLUDED.private_type, partnership_kind=EXCLUDED.partnership_kind, legal_personality=EXCLUDED.legal_personality, parent_cid=EXCLUDED.parent_cid, family_name=EXCLUDED.family_name, given_name=EXCLUDED.given_name, representative_cid=EXCLUDED.representative_cid, representative_account=EXCLUDED.representative_account, creator_account=EXCLUDED.creator_account, state_code=EXCLUDED.state_code, chain_status=EXCLUDED.chain_status, full_name_zh=EXCLUDED.full_name_zh, short_name_zh=EXCLUDED.short_name_zh, full_name_en=EXCLUDED.full_name_en, short_name_en=EXCLUDED.short_name_en, updated_at=now()",
            &[
                &inst.cid_number,
                &kind,
                &inst.full_name,
                &inst.short_name,
                &category,
                &inst.p1,
                &inst.province_code,
                &inst.city_code,
                &inst.town_code,
                &inst.institution_code,
                &inst.education_type,
                &inst.private_type,
                &inst.partnership_kind,
                &inst.has_legal_personality,
                &inst.parent_cid_number,
                &inst.legal_representative.as_ref().map(|value| value.family_name.as_str()),
                &inst.legal_representative.as_ref().map(|value| value.given_name.as_str()),
                &inst.legal_representative.as_ref().map(|value| value.cid_number.as_str()),
                &inst.legal_representative.as_ref().and_then(|value| value.account_id.as_deref()),
                &inst.creator_account_id,
                &inst.created_at,
                &inst.status,
                &inst.chain_status,
                &inst.full_name_zh,
                &inst.short_name_zh,
                &inst.full_name_en,
                &inst.short_name_en,
            ],
        )
        .map_err(|e| format!("upsert subjects failed: {e}"))?;

        if inst.category == crate::cid::InstitutionCategory::PrivateInstitution {
            // 私权事实唯一保存于subject；类别切换仍清理公权扩展。 / The fact of private rights is only stored in the subject; category switching still cleans up the expansion of public rights.
            conn.execute(
                "DELETE FROM government WHERE cid_number = $1",
                &[&inst.cid_number],
            )
            .map_err(|e| format!("delete gov row for private subject failed: {e}"))?;
        } else {
            Self::delete_target_rows_outside_scope(
                conn,
                "government",
                inst.cid_number.as_str(),
                province_code.as_str(),
            )?;
            conn.execute(
                "INSERT INTO government (
                    cid_number, province_code, city_code, town_code, institution_code, source_kind
                 ) VALUES ($1, $2, $3, $4, $5, 'MANUAL')
                 ON CONFLICT (province_code, cid_number) DO UPDATE SET
                    city_code = EXCLUDED.city_code,
                    town_code = EXCLUDED.town_code,
                    institution_code = EXCLUDED.institution_code",
                &[
                    &inst.cid_number,
                    &province_code,
                    &city_code,
                    &town_code,
                    &inst.institution_code,
                ],
            )
            .map_err(|e| format!("upsert gov failed: {e}"))?;
        }
        Ok(())
    }

    /// 机构文档(InstitutionDocument)按其机构 CID 的省/市分区。复用 genesis 的 CID 规则 / Institution Document (InstitutionDocument) according to the provincial/municial subdivision of its institution CID. Reuse genesis CID single source
    /// `cid_scope_codes`(机构 CID R5 = 省2 + 市3;人主体 CID 去地域化 → Err)。 / `cid_scope_codes` (institution CID R5 = province 2 + city 3; human body CID de-regionalization → Err).
    /// 仅收机构 CID;人主体 CID 或畸形号落兜底 "ZS"/None,不把号段误读成区划码。 / Accept only institution CIDs; personal-subject CIDs or malformed numbers fall back to ZS/None instead of misreading number segments as administrative codes.
    pub(crate) fn scope_codes_from_cid(cid_number: &str) -> (String, Option<String>) {
        let Ok((province, city)) = genesis::cid::number::cid_scope_codes(cid_number.as_bytes())
        else {
            return ("ZS".to_string(), None);
        };
        let province_code = String::from_utf8_lossy(&province).into_owned();
        let city_code = if &city == b"000" {
            None
        } else {
            Some(String::from_utf8_lossy(&city).into_owned())
        };
        (province_code, city_code)
    }

    // 删除所有不合规 CID 号在各号承载表里的行。判定唯一标准 = / Delete all rows of non-compliant CID numbers in the carrier table of each number. The only criterion for judging =
    // 过不了 `crate::cid::validate_cid_number_format`。 / Can't pass `crate::cid::validate_cid_number_format`.
    // dry_run 时在事务内删完即回滚,只回报计数,不改库。 / For dry_run, perform the deletions inside a transaction and then roll it back; report only the count and leave the database unchanged.
    pub(crate) fn purge_legacy_cid_rows(&self, dry_run: bool) -> Result<PurgeReport, String> {
        // 号承载表清单,无外键约束,删除顺序无关;主登记表 ids 放最后。 / The number carries the list of tables, no foreign key constraints, and the deletion order is irrelevant; the main registration form ids is placed at the end.
        const CID_TABLES: [&str; 7] = [
            "subject",
            "citizen",
            "document",
            "government",
            "account",
            "attachment",
            "identity",
        ];
        self.with_client(move |conn| {
            // 1. 收集号全集与 kind(ids 为准,subjects 补孤儿)。 / 1. Collection number complete collection and kind (ids shall prevail, subjects supplement orphans).
            let mut kind_by_cid: std::collections::HashMap<String, String> =
                std::collections::HashMap::new();
            for row in conn
                .query("SELECT cid_number, record_kind FROM identity", &[])
                .map_err(|e| format!("scan ids failed: {e}"))?
            {
                kind_by_cid.entry(row.get(0)).or_insert_with(|| row.get(1));
            }
            for row in conn
                .query("SELECT DISTINCT cid_number, record_kind FROM subject", &[])
                .map_err(|e| format!("scan subjects failed: {e}"))?
            {
                kind_by_cid.entry(row.get(0)).or_insert_with(|| row.get(1));
            }

            // 2. 筛旧号:过不了新格式校验的即旧号。 / 2. Screening the old number: If it cannot pass the new format verification, it is the old account.
            let legacy: Vec<String> = kind_by_cid
                .keys()
                .filter(|cid| crate::cid::validate_cid_number_format(cid).is_err())
                .cloned()
                .collect();
            let private_count = legacy
                .iter()
                .filter(|cid| kind_by_cid.get(*cid).map(String::as_str) == Some("PRIVATE"))
                .count();
            let citizen_count = legacy
                .iter()
                .filter(|cid| kind_by_cid.get(*cid).map(String::as_str) == Some("CITIZEN"))
                .count();

            if legacy.is_empty() {
                return Ok(PurgeReport {
                    legacy_count: 0,
                    private_count: 0,
                    citizen_count: 0,
                    per_table_deleted: CID_TABLES.iter().map(|table| (*table, 0)).collect(),
                    dry_run,
                });
            }

            // 3. 一事务内逐表删除,记录各表行数。 / 3. Delete table by table in a transaction and record the number of rows in each table.
            let mut tx = conn
                .transaction()
                .map_err(|e| format!("begin purge legacy cid tx failed: {e}"))?;
            let mut per_table_deleted = Vec::with_capacity(CID_TABLES.len());
            for table in CID_TABLES {
                let sql = format!("DELETE FROM {table} WHERE cid_number = ANY($1)");
                let deleted = tx
                    .execute(sql.as_str(), &[&legacy])
                    .map_err(|e| format!("delete legacy cid from {table} failed: {e}"))?;
                per_table_deleted.push((table, deleted));
            }
            if dry_run {
                tx.rollback()
                    .map_err(|e| format!("rollback purge legacy cid dry-run failed: {e}"))?;
            } else {
                tx.commit()
                    .map_err(|e| format!("commit purge legacy cid failed: {e}"))?;
            }

            Ok(PurgeReport {
                legacy_count: legacy.len(),
                private_count,
                citizen_count,
                per_table_deleted,
                dry_run,
            })
        })
    }

    // 扫出"孤儿机构"——subjects 中 town_code 非空、但该 / Scan out the "orphan institution" - the town_code in the subjects is not empty, but should
    // (province_code,city_code,town_code) 三元组在行政区划真源 china.sqlite 里不存在 / (province_code,city_code,town_code) The triplet does not exist in the administrative division true source china.sqlite
    // (town_code 指向已退役的镇)。判定只走 / (town_code points to the retired town). Judged to just go
    // 进程内内存树(crate::cid::china::town_exists),不在 PG 里 join china 数据(PG 无 towns 表)。 / The in-process memory tree (crate::cid::china::town_exists) does not join china data in PG (PG does not have towns table).
    // 白名单:town_code 为空/NULL 的行(市级机构/储委会/部委合法态)永远不是孤儿,直接跳过。 / Whitelist: town_code is empty/NULL line (municipal institutions/preservative committee/ministrial legal state) is never an orphan, skip it directly.
    // 只读扫描,不改库;删除由调用方拿到 cid 列表后逐省级联删。 / Read-only scan, do not change the library; deletion is deleted by provincial level after the caller gets the cid list.
    pub(crate) fn scan_orphan_institutions(&self) -> Result<Vec<OrphanInstitution>, String> {
        self.with_client(move |conn| {
            let rows = conn
                .query(
                    "SELECT province_code, cid_number, record_kind,
                            COALESCE(city_code, ''), COALESCE(town_code, ''),
                            ''::text AS town_name, COALESCE(subject_kind, ''),
                            COALESCE(institution_code, '')
                     FROM subject
                     WHERE town_code IS NOT NULL AND town_code <> ''",
                    &[],
                )
                .map_err(|e| {
                    format!(
                        "scan subjects for orphan institutions failed: {}",
                        crate::database::postgres_error_text(&e)
                    )
                })?;
            let mut orphans = Vec::new();
            for row in rows {
                let province_code: String = row.get(0);
                let cid_number: String = row.get(1);
                let kind: String = row.get(2);
                let city_code: String = row.get(3);
                let town_code: String = row.get(4);
                let town_name: String = row.get(5);
                let category: String = row.get(6);
                let institution_code: String = row.get(7);
                // 白名单:空 town_code 已在 SQL 过滤;此处再调 town_exists 内存树判定。 / Whitelist: empty town_code has been filtered in SQL; then adjust the town_exists memory tree judgment here.
                if crate::cid::china::town_exists(&province_code, &city_code, &town_code) {
                    continue;
                }
                orphans.push(OrphanInstitution {
                    province_code,
                    cid_number,
                    kind,
                    city_code,
                    town_code,
                    town_name,
                    category,
                    institution_code,
                });
            }
            Ok(orphans)
        })
    }

    // 把待删孤儿行(subject/government/account)文本导出到备份文件,删除唯一回滚保证。 / Export the text of the orphan line to be deleted (subject/government/account) to the backup file and delete the unique rollback guarantee.
    // 用 COPY ... TO STDOUT 抓 TSV(不依赖 pg_dump 外部进程),每张表一段,带表名分隔头。 / Use COPY... TO STDOUT grabs TSV (not dependent on pg_dump external process), each table segment, with table name separator.
    // 仅命中传入 cid 集合内的行(逐省 province_code + cid ANY 过滤),不会导出无关数据。 / Only hit the lines in the incoming cid set (provincial province_code + cid ANY filtering), and irrelevant data will not be exported.
    fn export_orphan_backup(
        &self,
        by_province: &std::collections::BTreeMap<String, Vec<String>>,
        backup_path: &str,
    ) -> Result<(), String> {
        use std::io::Write;
        let by_province = by_province.clone();
        let backup_path = backup_path.to_string();
        self.with_client(move |conn| {
            let mut file = std::fs::File::create(&backup_path)
                .map_err(|e| format!("create orphan backup file {backup_path} failed: {e}"))?;
            writeln!(
                file,
                "-- cid purge-orphan-institutions backup\n-- 删除前导出的待删孤儿行(TSV/COPY 格式),删除唯一回滚保证。"
            )
            .map_err(|e| format!("write orphan backup header failed: {e}"))?;
            // 按 (表, 主键关联列) 分别导出;subject/government/account 用 cid_number, / Press (table, primary key association column) to export separately; subject/government/account use cid_number,
            // docs 用 cid_number,audit 用 target_cid。 / Docs use cid_number, audit use target_cid.
            const EXPORTS: [(&str, &str); 5] = [
                ("subject", "cid_number"),
                ("government", "cid_number"),
                ("account", "cid_number"),
                ("attachment", "cid_number"),
                ("audit", "target_cid"),
            ];
            for (province, cids) in &by_province {
                for (table, key_col) in EXPORTS {
                    writeln!(file, "-- TABLE={table} P_CODE={province}")
                        .map_err(|e| format!("write orphan backup table header failed: {e}"))?;
                    let copy_sql = format!(
                        "COPY (SELECT * FROM {table} WHERE province_code = '{province}' AND {key_col} = ANY(ARRAY[{}])) TO STDOUT",
                        cids
                            .iter()
                            .map(|s| format!("'{}'", s.replace('\'', "''")))
                            .collect::<Vec<_>>()
                            .join(", ")
                    );
                    let mut reader = conn
                        .copy_out(copy_sql.as_str())
                        .map_err(|e| format!("copy out {table} for orphan backup failed: {e}"))?;
                    std::io::copy(&mut reader, &mut file)
                        .map_err(|e| format!("stream {table} copy to orphan backup failed: {e}"))?;
                }
            }
            file.flush()
                .map_err(|e| format!("flush orphan backup file failed: {e}"))?;
            Ok(())
        })
    }

    // 逐省单事务级联删孤儿机构。每省一条事务,WHERE province_code=$1 命中子分区, / Delete orphan institutions in a province-by-provincial single affairs. Each province has a transaction, WHERE province_code=$1 hit the sub-division,
    // cid_number = ANY($2) 限定本省孤儿集合;禁止跨省一条 SQL。级联删顺序遵守关联依赖: / cid_number = ANY($2) Limit the collection of orphans in the province; prohibit a cross-provincial SQL. The order of dassing deletion complies with the associated dependencies:
    // account → attachment → audit → government → identity → subject(子承载表先删,主登记表 ids / Account → attachment → audit → government → identity → subject (the sub-carrying table is deleted first, the main registration form ids
    // 与父表subject最后)。两类CID仍共同用于清理主体及关联记录。 / And the parent table subject at the end). The two types of CID are still commonly used to clean up the subject and associated records.
    // audit 关联列为 target_cid。ids 表不分区,仅按 cid_number 删。 / The audit association column is target_cid. The ids table is not partitioned, and only click cid_number to delete it.
    pub(crate) fn delete_orphan_institutions_by_province(
        &self,
        province: &str,
        gov_cids: &[String],
        private_cids: &[String],
    ) -> Result<u64, String> {
        let province = province.to_string();
        let gov_cids = gov_cids.to_vec();
        let private_cids = private_cids.to_vec();
        self.with_client(move |conn| {
            // 本省全部孤儿 cid(gov + private 合集),用于按 province_code 分区命中的表。 / All orphans in the province cid (gov + private collection), used for the table hit by province_code partition.
            let all_cids: Vec<String> = gov_cids
                .iter()
                .chain(private_cids.iter())
                .cloned()
                .collect();
            if all_cids.is_empty() {
                return Ok(0);
            }
            let mut tx = conn
                .transaction()
                .map_err(|e| format!("begin orphan purge tx for {province} failed: {e}"))?;

            // 1. accounts(province_code 分区,按 cid_number)。 / 1. accounts (province_code partition, according to cid_number).
            tx.execute(
                "DELETE FROM account WHERE province_code = $1 AND cid_number = ANY($2)",
                &[&province, &all_cids],
            )
            .map_err(|e| format!("delete accounts for {province} failed: {e}"))?;

            // 2. docs(province_code 分区,按 cid_number)。 / 2. docs (province_code partition, press cid_number).
            tx.execute(
                "DELETE FROM attachment WHERE province_code = $1 AND cid_number = ANY($2)",
                &[&province, &all_cids],
            )
            .map_err(|e| format!("delete docs for {province} failed: {e}"))?;

            // 3. audit(province_code 分区,关联列 target_cid)。 / 3. audit (province_code partition, associated column target_cid).
            tx.execute(
                "DELETE FROM audit WHERE province_code = $1 AND target_cid = ANY($2)",
                &[&province, &all_cids],
            )
            .map_err(|e| format!("delete audit for {province} failed: {e}"))?;

            // 4. 公权扩展；私权字段已随subject统一保存。 / 4. Public rights are extended; private rights fields have been preserved with the subject.
            if !gov_cids.is_empty() {
                tx.execute(
                    "DELETE FROM government WHERE province_code = $1 AND cid_number = ANY($2)",
                    &[&province, &gov_cids],
                )
                .map_err(|e| format!("delete gov for {province} failed: {e}"))?;
            }

            // 5. ids(不分区,主登记表,仅按 cid_number)。 / 5. ids (not partitioned, main registration form, only by cid_number).
            tx.execute(
                "DELETE FROM identity WHERE cid_number = ANY($1)",
                &[&all_cids],
            )
            .map_err(|e| format!("delete ids for {province} failed: {e}"))?;

            // 6. subjects(province_code 分区,父表最后删)。 / 6. subjects (province_code partition, the parent table is finally deleted).
            let deleted = tx
                .execute(
                    "DELETE FROM subject WHERE province_code = $1 AND cid_number = ANY($2)",
                    &[&province, &all_cids],
                )
                .map_err(|e| format!("delete subjects for {province} failed: {e}"))?;

            tx.commit()
                .map_err(|e| format!("commit orphan purge tx for {province} failed: {e}"))?;
            Ok(deleted)
        })
    }

    // 参数逐项对应稳定 SQL 过滤维度，封装结构会掩盖调用点的查询范围，故保持显式参数。 / The parameters correspond to the stable SQL filtering dimension one by one, and the encapsulation structure will cover the query range of the call point, so the explicit parameters are maintained.
    #[allow(clippy::too_many_arguments)]
    pub fn list_institutions_exact(
        &self,
        filter: crate::institutions::InstitutionListFilter,
        private_type: Option<&str>,
        province_codes: &[&str],
        city_code: Option<&str>,
        keyword: &str,
        cursor: Option<&str>,
        page_size: usize,
    ) -> Result<PageResult<crate::institutions::InstitutionListRow>, String> {
        let keyword = keyword.trim();
        let cursor = cursor.map(|cursor| {
            let (time, cid) = if keyword.is_empty() {
                let (time, cid) = cursor.split_once('|').ok_or("invalid page cursor")?;
                (Some(time.parse::<DateTime<Utc>>().map_err(|_| "invalid page cursor")?), cid)
            } else {
                (None, cursor)
            };
            crate::cid::validate_cid_number_format(cid).map_err(|_| "invalid page cursor")?;
            Ok::<_, &str>((time, cid.to_owned()))
        }).transpose()?;
        let private_type = private_type
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .map(str::to_string);
        let province_codes: Vec<_> = province_codes.iter().map(|code| (*code).to_owned()).collect();
        let city_code = city_code.map(str::to_string);
        let cid = canonical_search_cid(keyword);
        let keyword = keyword.to_owned();
        self.with_client(move |conn| {
            let cursor_created_at = cursor.as_ref().and_then(|c| c.0);
            let cursor_row_id = cursor.as_ref().map(|c| c.1.as_str());
            let fetch_limit = i64::try_from(page_size.saturating_add(1))
                .map_err(|_| "page_size too large".to_string())?;
            // 过滤子句来自 InstitutionListFilter 的静态字面量(教育=手动 JY 行, / The filter clause comes from the static literal of InstitutionListFilter (education = manual JY line,
            // 非法人按父级属性分流到公权/私权),无注入面;par 是子句依赖的父级别名, / Incorporated persons are diverted to public/private rights according to parent-level attributes), no injection surface; par is the parent-level name dependent on the clause,
            // 父级允许跨省(私法人全国),故只按 cid_number 关联不限定 province_code。 / The parent level allows cross-provincial (private legal person nationwide), so it is only linked by cid_number and does not limit province_code.
            let sql = format!(
		                    "SELECT s.cid_number, s.subject_kind,
		                                    s.profit_kind, s.province_code, s.city_code, s.institution_code,
				                                    s.private_type, s.partnership_kind, s.legal_personality,
				                                    s.parent_cid, s.creator_account, s.created_at,
				                                    COALESCE(ac.account_count, 0) AS account_count,
				                                    s.full_name, s.short_name, s.town_code,
				                                    s.education_type, s.state_code, s.chain_status, s.full_name_zh, s.short_name_zh, s.full_name_en, s.short_name_en, s.registrar_cid
		                             FROM subject s
		                             LEFT JOIN government g ON g.province_code = s.province_code AND g.cid_number = s.cid_number
		                             LEFT JOIN subject par ON par.cid_number = s.parent_cid
		                             LEFT JOIN (
	                                SELECT province_code, cid_number, COUNT(*)::BIGINT AS account_count
	                                FROM account
	                                WHERE province_code = ANY($1::text[])
	                                  AND ($2::text IS NULL OR city_code = $2)
	                                GROUP BY province_code, cid_number
	                             ) ac ON ac.province_code = s.province_code AND ac.cid_number = s.cid_number
	                             WHERE s.record_kind IN ('PUBLIC', 'PRIVATE')
	                               {filter_clause}
	                               AND ($6::text IS NULL OR s.private_type = $6)
	                               AND s.province_code = ANY($1::text[])
	                               AND ($2::text IS NULL OR s.city_code = $2)
	                               AND (
	                                    $3 = '' OR s.cid_number = $8::text
	                                    OR lower(COALESCE(s.full_name, '')) = lower($3)
	                                    OR lower(COALESCE(s.short_name, '')) = lower($3)
                                        OR lower(COALESCE(s.full_name_zh, '')) = lower($3)
                                        OR lower(COALESCE(s.short_name_zh, '')) = lower($3)
                                        OR lower(COALESCE(s.full_name_en, '')) = lower($3)
                                        OR lower(COALESCE(s.short_name_en, '')) = lower($3)
	                               )
	                               AND (
	                                    $7::text IS NULL
                                        OR ($3 = '' AND (s.created_at, s.cid_number COLLATE \"C\") < ($4::timestamptz, $7))
                                        OR ($3 <> '' AND s.cid_number COLLATE \"C\" > $7)
	                               )
	                             ORDER BY (CASE WHEN $3 = '' THEN s.created_at END) DESC,
	                                      (CASE WHEN $3 = '' THEN s.cid_number END) COLLATE \"C\" DESC,
	                                      s.cid_number COLLATE \"C\" ASC
	                             LIMIT $5",
                filter_clause = filter.sql_clause(),
            );
            let rows = conn
                .query(
                    sql.as_str(),
                    &[
                        &province_codes,
                        &city_code,
                        &keyword,
                        &cursor_created_at,
                        &fetch_limit,
                        &private_type,
                        &cursor_row_id,
                        &cid,
                    ],
                )
                .map_err(|e| format!("query subjects failed: {e}"))?;
            let has_more = rows.len() > page_size;
            let items = rows.iter().take(page_size)
                .map(institution_row_from_pg_row)
                .collect::<Result<Vec<_>, _>>()
                .map_err(|error| format!("decode institution list failed: {error}"))?;
            let next_cursor = has_more.then(|| items.last()).flatten()
                .map(|item| if keyword.is_empty() { format!("{}|{}", item.created_at.to_rfc3339(), item.cid_number) } else { item.cid_number.clone() });
            Ok(PageResult {
                items, page_size, next_cursor, has_more,
                manifest_version: None, catalog_status: None,
            })
        })
    }

    pub fn list_official_institutions_scope(
        &self,
        province_codes: &[&str],
        city_code: Option<&str>,
        town_code: Option<&str>,
        keyword: &str,
        institution_code_filter: Option<&str>,
        offset: usize,
        page_size: usize,
    ) -> Result<PageResult<crate::institutions::InstitutionListRow>, String> {
        let cid = canonical_search_cid(keyword);
        let keyword = keyword.trim().to_ascii_lowercase();
        let province_codes: Vec<_> = province_codes.iter().map(|code| (*code).to_owned()).collect();
        let city_code = city_code.map(str::to_string);
        let town_code = town_code.map(str::to_string);
        let institution_code_filter = institution_code_filter.map(str::to_string);
        self.with_client(move |conn| {
            let limit = i64::try_from(page_size.saturating_add(1))
                .map_err(|_| "page_size too large".to_string())?;
            let offset_i64 =
                i64::try_from(offset).map_err(|_| "page offset too large".to_string())?;
	            // 公权目录 = 链上 PublicEntity 投影(gov.source=CHAIN) / Public Authority Catalog = PublicEntity Projection on the Chain (gov.source=CHAIN)
	            // + 公权下属非法人(F,父级为公法人)。本地 pending/手工行不能作为公权机构真源。 / + Unincorporated person under public authority (F, the parent level is a public legal person). Local pending/manual line cannot be used as the true source of public power institutions.
            // 父级只按 cid_number 关联(cid 全局唯一,父级不限定本省分区)。 / The parent is only associated by cid_number (cid is unique in the global, and the parent is not limited to the provincial subdivision).
            let rows = conn
                .query(
                    "SELECT s.cid_number, s.subject_kind,
		                                    s.profit_kind, s.province_code, s.city_code, s.institution_code,
				                                    s.private_type, s.partnership_kind, s.legal_personality,
				                                    s.parent_cid, s.creator_account, s.created_at,
				                                    COALESCE(ac.account_count, 0) AS account_count,
				                                    s.full_name, s.short_name, s.town_code,
				                                    s.education_type, s.state_code, s.chain_status, s.full_name_zh, s.short_name_zh, s.full_name_en, s.short_name_en,
				                                    s.registrar_cid
	                             FROM subject s
	                             LEFT JOIN government g ON g.province_code = s.province_code AND g.cid_number = s.cid_number
	                             LEFT JOIN subject par ON par.cid_number = s.parent_cid
		                             LEFT JOIN (
	                                SELECT province_code, cid_number, COUNT(*)::BIGINT AS account_count
	                                FROM account
	                                WHERE province_code = ANY($1::text[])
	                                  AND ($2::text IS NULL OR city_code = $2)
	                                GROUP BY province_code, cid_number
	                             ) ac ON ac.province_code = s.province_code AND ac.cid_number = s.cid_number
	                             WHERE s.record_kind IN ('PUBLIC', 'PRIVATE')
			                               AND (
			                                    (s.subject_kind = 'GOV_INSTITUTION'
			                                     AND g.cid_number IS NOT NULL
			                                     AND g.source_kind = 'CHAIN'
			                                     AND s.institution_code NOT IN ('NED', 'CEDU', 'GUN', 'SUN', 'JUN', 'GSCH', 'SFSC', 'JSCH'))
		                                    OR (s.institution_code IN ('SFGT', 'SFGP', 'UNIN')
	                                        AND s.institution_code NOT IN ('NED', 'CEDU', 'GUN', 'SUN', 'GSCH', 'SFSC')
	                                        AND par.subject_kind = 'GOV_INSTITUTION')
	                               )
	                               AND s.province_code = ANY($1::text[])
	                               AND ($2::text IS NULL OR s.city_code = $2)
	                               AND ($7::text IS NULL OR s.town_code = $7 OR COALESCE(s.town_code, '') = '')
	                               AND ($6::text IS NULL OR s.institution_code = $6)
	                               AND (
	                                    $3::text = ''
	                                    OR s.cid_number = $8::text
                                    OR ($8::text IS NULL AND lower(s.cid_number) LIKE '%' || $3 || '%')
	                                    OR lower(COALESCE(s.full_name, '')) LIKE '%' || $3 || '%'
	                                    OR lower(COALESCE(s.short_name, '')) LIKE '%' || $3 || '%'
	                               )
	                             ORDER BY
		                                s.province_code ASC,
		                                s.city_code ASC NULLS LAST,
		                                s.town_code ASC NULLS LAST,
		                                CASE
                                        WHEN s.institution_code IN ('NLG','NSN','NRP','PLG','PSN','PRP','CLEG') THEN 1
                                        WHEN s.institution_code IN ('NJD','PJD','CJUD') THEN 2
                                        WHEN s.institution_code IN ('NSP','PSP','CSUP','FAC','FAU','FIV') THEN 3
                                        WHEN s.institution_code IN ('NRC','PRC','PRB') THEN 4
                                        ELSE 0
                                    END ASC,
	                                COALESCE(s.short_name, '') ASC,
	                                COALESCE(s.full_name, '') ASC,
	                                s.cid_number ASC
	                             LIMIT $4 OFFSET $5",
                    &[&province_codes, &city_code, &keyword, &limit, &offset_i64, &institution_code_filter, &town_code, &cid],
                )
                .map_err(|e| format!("query official institutions failed: {e}"))?;
            let items = rows.iter()
                .map(institution_row_from_pg_row)
                .collect::<Result<Vec<_>, _>>()
                .map_err(|error| format!("decode official institution list failed: {error}"))?;
            Ok(offset_page_from_window(items, offset, page_size))
        })
    }
}

// 机构与公民共用的查询索引写入，保持唯一实现。 / The query index writing shared by institutions and citizens remains unique.
impl Db {
    pub fn upsert_target_id_row<C: postgres::GenericClient>(
        conn: &mut C,
        cid_number: &str,
        kind: &str,
        province_code: &str,
        city_code: Option<&str>,
    ) -> Result<(), String> {
        // ids 是 cid_number 全局唯一索引,同号不能在身份大类之间静默改义。 / Ids is the global unique index of cid_number, and the same number cannot be silently modified between identity categories.
        let existing = conn
            .query_opt(
                "SELECT record_kind FROM identity WHERE cid_number = $1",
                &[&cid_number],
            )
            .map_err(|e| format!("query target id failed: {e}"))?;
        if let Some(row) = existing {
            let existing_kind: String = row.get(0);
            if existing_kind != kind {
                return Err(format!(
                    "cid_number {cid_number} already belongs to {existing_kind}, cannot write {kind}"
                ));
            }
            conn.execute(
                "UPDATE identity SET province_code = $2, city_code = $3 WHERE cid_number = $1",
                &[&cid_number, &province_code, &city_code],
            )
            .map_err(|e| format!("update target id failed: {e}"))?;
        } else {
            conn.execute(
                "INSERT INTO identity (cid_number, record_kind, province_code, city_code)
                 VALUES ($1, $2, $3, $4)",
                &[&cid_number, &kind, &province_code, &city_code],
            )
            .map_err(|e| format!("insert target id failed: {e}"))?;
        }
        Ok(())
    }
    pub fn delete_target_rows_outside_scope<C: postgres::GenericClient>(
        conn: &mut C,
        table: &str,
        cid_number: &str,
        province_code: &str,
    ) -> Result<(), String> {
        // 分区键按行政区划真源修正时,清掉同一 cid 留在原分区的查询行。 / When the partition key is modified according to the real source of the administrative division, the same cid is cleared of the query line left in the original subdivision.
        let sql = format!("DELETE FROM {table} WHERE cid_number = $1 AND province_code <> $2");
        conn.execute(sql.as_str(), &[&cid_number, &province_code])
            .map_err(|e| format!("delete {table} rows outside scope failed: {e}"))?;
        Ok(())
    }
}

/// 公共身份查询只映射治理需要的四个字段，不构造注册局完整档案。 / Public identity query only maps the four fields required for governance, and does not construct the complete file of the registry.
fn governance_citizen_from_row(row: &postgres::Row) -> crate::institutions::GovernanceCitizen {
    crate::institutions::GovernanceCitizen {
        cid_number: row.get(0),
        family_name: row.get(1),
        given_name: row.get(2),
        account_id: row.get(3),
    }
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
mod governance_citizen_tests {
    db_tests!(database_records_governance_citizen_tests);
}

// 解析后端维护命令，校验本地数据库目标并执行显式维护。 / Parse the back-end maintenance command, verify the local database target and perform explicit maintenance.

pub(crate) fn database_url_targets_local_host_only(database_url: &str) -> Result<bool, String> {
    let config = database_url
        .parse::<postgres::Config>()
        .map_err(|e| format!("invalid DATABASE_URL: {e}"))?;
    if config.get_hosts().is_empty() {
        return Ok(true);
    }
    Ok(config.get_hosts().iter().all(|host| match host {
        Host::Tcp(name) => {
            let lowered = name.to_ascii_lowercase();
            lowered == "localhost" || lowered == "127.0.0.1" || lowered == "::1"
        }
        // postgres仅在Unix宿主提供此枚举分支；Windows保留同一TCP本机判断。 / Postgres only provides this enumeration branch on the Unix host; Windows retains the same TCP native judgment.
        #[cfg(unix)]
        Host::Unix(_) => true,
    }))
}

#[cfg(test)]
mod database_host_tests {
    db_tests!(database_maintenance_database_host_tests);
}

pub(crate) fn disable_core_dumps() {
    #[cfg(unix)]
    {
        let limit = libc::rlimit {
            rlim_cur: 0,
            rlim_max: 0,
        };
        // 尽力加固，避免核心转储泄露内存中的机密。 / Best-effort hardening: avoid leaking in-memory secrets through coredumps.
        // SAFETY: `limit` 是栈上有效的 `libc::rlimit`,指针在调用期间始终有效; / SAFETY: `limit` is valid `libc::rlimit` on the stack, and the pointer is always valid during the call;
        // setrlimit 只读取该结构,不保存指针,失败仅返回非 0 不产生未定义行为。 / setrlimit only reads this structure and does not retain its pointer; failure merely returns a nonzero value and causes no undefined behavior.
        #[allow(unsafe_code)]
        let rc = unsafe { libc::setrlimit(libc::RLIMIT_CORE, &limit) };
        if rc != 0 {
            warn!(
                error = %std::io::Error::last_os_error(),
                "failed to disable core dumps"
            );
        }
    }
}

#[derive(Debug, Clone)]
pub(crate) enum BackendCommand {
    Serve,
    SyncGov,
    PurgeLegacyCid {
        dry_run: bool,
    },
    PurgeOrphanInstitutions {
        dry_run: bool,
        backup_path: Option<String>,
    },
    /// 创世机构目录全量链上双向比对(部署验收,注册与创世目录)。 / Two-way comparison on the full chain of Genesis institution catalog (deployment acceptance, registration and Genesis catalog).
    AuditChainCatalog,
}

pub(crate) fn parse_backend_command() -> BackendCommand {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    let Some(command) = args.first().map(String::as_str) else {
        return BackendCommand::Serve;
    };
    match command {
        "serve" => BackendCommand::Serve,
        "sync-gov" => BackendCommand::SyncGov,
        "audit-chain-catalog" => BackendCommand::AuditChainCatalog,
        "purge-legacy-cid" => BackendCommand::PurgeLegacyCid {
            dry_run: args.iter().any(|arg| arg == "--dry-run"),
        },
        "purge-orphan-institutions" => {
            // 默认 dry-run(只回报不删);必须显式 --apply 才落库,--apply 与 / Default dry-run (only return without deletion); must be explicitly --apply to be dropped into the library,--apply and
            // --dry-run 同时出现按 dry-run 处理(更安全)。--backup <path> 可覆盖默认备份文件名。 / --Dry-run is processed by dry-run at the same time (more secure). --backup <path> can override the default backup file name.
            let apply = args.iter().any(|arg| arg == "--apply");
            let dry_run = !apply || args.iter().any(|arg| arg == "--dry-run");
            BackendCommand::PurgeOrphanInstitutions {
                dry_run,
                backup_path: parse_cli_option(&args, "--backup"),
            }
        }
        other => panic!("unknown onchina command: {other}"),
    }
}

fn parse_cli_option(args: &[String], name: &str) -> Option<String> {
    args.windows(2)
        .find(|pair| pair[0] == name)
        .map(|pair| pair[1].trim().to_string())
        .filter(|v| !v.is_empty())
}

pub(crate) fn init_chain_genesis_hash_blocking() -> Result<(), String> {
    let rt = tokio::runtime::Runtime::new()
        .map_err(|e| format!("build chain genesis init runtime failed: {e}"))?;
    rt.block_on(crate::chain_runtime::init_genesis_hash_from_chain())
}

pub(crate) fn log_gov_projection_report(
    label: &'static str,
    report: &indexer::db::government::GovChainProjectionReport,
) {
    info!(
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

pub(crate) fn run_gov_chain_projection_command(state: &AppState, command: BackendCommand) -> bool {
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
            run_purge_legacy_cid(state, dry_run);
            true
        }
        BackendCommand::PurgeOrphanInstitutions {
            dry_run,
            backup_path,
        } => {
            run_purge_orphan_institutions(state, dry_run, backup_path.as_deref());
            true
        }
    }
}

#[derive(Debug)]
pub(crate) struct PurgeReport {
    legacy_count: usize,
    private_count: usize,
    citizen_count: usize,
    per_table_deleted: Vec<(&'static str, u64)>,
    dry_run: bool,
}

// 清掉所有不合规 CID 号。PUBLIC 公权机构删后只能从链上唯一真源重建投影; / Clear all non-compliant CID numbers. AFTER THE PUBLIC PUBLIC POWER AGENCY DELETS, IT CAN ONLY RECONSTRUCT THE PROJECTION FROM THE ONLY TRUE SOURCE ON THE CHAIN;
// PRIVATE 私权机构与公民属注册局直接录入,删后无法自动重建,需由注册局重新录入。 / PRIVATE private rights institutions and citizens are directly entered into the registry. After deletion, they cannot be automatically rebuilt and need to be re-entered by the registry.
pub(crate) fn run_purge_legacy_cid(state: &AppState, dry_run: bool) {
    let report = state
        .db
        .purge_legacy_cid_rows(dry_run)
        .unwrap_or_else(|e| panic!("purge-legacy-cid failed: {e}"));
    let per_table = report
        .per_table_deleted
        .iter()
        .map(|(table, count)| format!("{table}={count}"))
        .collect::<Vec<_>>()
        .join(", ");
    info!(
        dry_run = report.dry_run,
        legacy_count = report.legacy_count,
        private_permanently_deleted = report.private_count,
        citizen_permanently_deleted = report.citizen_count,
        per_table = %per_table,
        "cid legacy purge finished"
    );
    if report.dry_run {
        info!("purge-legacy-cid dry-run: no rows changed; re-run without --dry-run to apply");
        return;
    }
    if report.legacy_count == 0 {
        info!("purge-legacy-cid: no legacy cid rows; skip chain projection sync");
        return;
    }
    if report.private_count > 0 || report.citizen_count > 0 {
        warn!(
            private_permanently_deleted = report.private_count,
            citizen_permanently_deleted = report.citizen_count,
            "purge-legacy-cid removed user-created PRIVATE/CITIZEN rows; they must be re-created/re-bound to get new-scheme cid"
        );
    }
    init_chain_genesis_hash_blocking()
        .unwrap_or_else(|e| panic!("purge-legacy-cid init chain genesis hash failed: {e}"));
    let projection = crate::indexer::db::government::sync_gov_chain_projection_blocking(&state.db)
        .unwrap_or_else(|e| panic!("purge-legacy-cid chain projection sync failed: {e}"));
    log_gov_projection_report("purge-legacy-cid", &projection);
}

// 一条孤儿机构记录(subjects 行 town_code 指向 china.sqlite 已退役/不存在的镇)。 / An orphanage record (subjects line town_code points to china.sqlite retired/non-existent town).
#[derive(Debug, Clone)]
pub(crate) struct OrphanInstitution {
    province_code: String,
    cid_number: String,
    kind: String,
    city_code: String,
    town_code: String,
    town_name: String,
    category: String,
    institution_code: String,
}

// 清理孤儿机构 CLI。 / Clean up the orphanage CLI.
// `purge-orphan-institutions [--dry-run|--apply] [--backup <path>]`,默认 dry-run。 / `purge-orphan-institutions [--dry-run|--apply] [--backup <path>]`, default dry-run.
// 孤儿 = subjects.town_code 非空 + (province_code,city_code,town_code) 不在 china.sqlite 内存树。 / Orphan = subjects.town_code non-empty + (province_code,city_code,town_code) is not in the china.sqlite memory tree.
//   - dry-run:只打印孤儿清单(onchina/town/town_code/category/institution_code/原因)+ 总数, / - dry-run: Only print the orphan list (onchina/town/town_code/category/institution_code/reason) + the total number,
//     供人工核对无一命中冻结常量号(储委会/部委)。 / For manual verification of no hit frozen constant number (preservation committee/ministry).
//   - apply:先把待删行导出到 purge_orphan_backup_<...>.sql(删除唯一回滚保证), / - apply: First export the line to be deleted to purge_orphan_backup_<... >.sql (delete the unique rollback guarantee),
//     再逐省单事务级联删(accounts→docs→audit→gov|private→ids→subjects)。 / Then delete the accounts→docs→audit→gov|private→ids→subjects.
// 红线:绝不动 cid_number;绝不删空 town_code 行(已在扫描层白名单过滤);不碰号生成/链/省市码。 / Red line: never move cid_number; never delete the empty town_code line (it has been filtered in the white list of the scanning layer); do not touch the number to generate/chain/provincial city code.
pub(crate) fn run_purge_orphan_institutions(state: &AppState, dry_run: bool, backup_path: Option<&str>) {
    let orphans = state
        .db
        .scan_orphan_institutions()
        .unwrap_or_else(|e| panic!("purge-orphan-institutions scan failed: {e}"));

    if orphans.is_empty() {
        info!(
            dry_run,
            "purge-orphan-institutions: no orphan institutions found; nothing to do"
        );
        return;
    }

    // 打印孤儿清单(dry-run 与 apply 都先打,apply 时即删除前留痕)。 / Print the orphan list (dry-run and apply are typed first, and leave a mark before deleting when applying).
    for o in &orphans {
        info!(
            cid_number = %o.cid_number,
            kind = %o.kind,
            province_code = %o.province_code,
            city_code = %o.city_code,
            town_code = %o.town_code,
            town_name = %o.town_name,
            category = %o.category,
            institution_code = %o.institution_code,
            reason = "town (province_code,city_code,town_code) not found in china.sqlite (retired/reused town code)",
            "orphan institution"
        );
    }
    info!(
        dry_run,
        orphan_total = orphans.len(),
        "purge-orphan-institutions scan finished"
    );

    if dry_run {
        info!(
            "purge-orphan-institutions dry-run: no rows changed; review the list above (verify no frozen-constant cid e.g. reserve-committee/ministry is hit) then re-run with --apply to delete"
        );
        return;
    }

    // 按省分组 + 按 kind 拆 gov/private,供逐省事务级联删与备份导出复用。 / Group by province + divide gov/private by kind, for provincial transaction cascal deletion and backup export reuse.
    let mut gov_by_province: std::collections::BTreeMap<String, Vec<String>> =
        std::collections::BTreeMap::new();
    let mut private_by_province: std::collections::BTreeMap<String, Vec<String>> =
        std::collections::BTreeMap::new();
    let mut all_by_province: std::collections::BTreeMap<String, Vec<String>> =
        std::collections::BTreeMap::new();
    for o in &orphans {
        all_by_province
            .entry(o.province_code.clone())
            .or_default()
            .push(o.cid_number.clone());
        match o.kind.as_str() {
            "PRIVATE" => private_by_province
                .entry(o.province_code.clone())
                .or_default()
                .push(o.cid_number.clone()),
            // PUBLIC 及其它(默认按公权机构 gov 表处理)。 / PUBLIC and others (defaultly handled according to the gov form of the public authority).
            _ => gov_by_province
                .entry(o.province_code.clone())
                .or_default()
                .push(o.cid_number.clone()),
        }
    }

    // 1. 删除前导出待删行(删除唯一回滚保证)。 / 1. Export the line to be deleted before deleting (delete the unique rollback guarantee).
    let resolved_backup = backup_path.map(str::to_string).unwrap_or_else(|| {
        format!(
            "purge_orphan_backup_{}.sql",
            Utc::now().format("%Y%m%d%H%M%S")
        )
    });
    state
        .db
        .export_orphan_backup(&all_by_province, &resolved_backup)
        .unwrap_or_else(|e| panic!("purge-orphan-institutions backup failed: {e}"));
    info!(
        backup = %resolved_backup,
        provinces = all_by_province.len(),
        orphan_total = orphans.len(),
        "purge-orphan-institutions backup written before delete"
    );

    // 2. 逐省单事务级联删(禁止跨省一条 SQL)。 / 2. Provincial single transaction casced deletion (cross-provincial one SQL is prohibited).
    let mut deleted_total: u64 = 0;
    for province in all_by_province.keys() {
        let gov_cids = gov_by_province.get(province).cloned().unwrap_or_default();
        let private_cids = private_by_province
            .get(province)
            .cloned()
            .unwrap_or_default();
        let deleted = state
            .db
            .delete_orphan_institutions_by_province(province, &gov_cids, &private_cids)
            .unwrap_or_else(|e| panic!("purge-orphan-institutions delete failed: {e}"));
        info!(
            province_code = %province,
            gov_deleted = gov_cids.len(),
            private_deleted = private_cids.len(),
            subjects_deleted = deleted,
            "purge-orphan-institutions province purged"
        );
        deleted_total += deleted;
    }
    warn!(
        orphan_total = orphans.len(),
        subjects_deleted = deleted_total,
        backup = %resolved_backup,
        "purge-orphan-institutions applied: orphan institutions removed (rollback only via backup file)"
    );
}
