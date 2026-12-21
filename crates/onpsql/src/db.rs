//! PostgreSQL 连接、事务、结构升级和随包实例实现。

use postgres::config::Host;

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
pub fn postgres_error_text(err: &postgres::Error) -> String {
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
        target: SchemaVersion { version: 17, tables: 33, columns: 243 },
        // 保留公权钱包代次，并允许固定私权来源限定的代次。
        sql: "ALTER TABLE credential DROP CONSTRAINT credential_binding_revision_check,
                  ADD CONSTRAINT credential_wallet_epoch_check
                  CHECK (wallet_epoch ~ '^([1-9][0-9]*|https://private[.]crcfrcn[.]com:[1-9][0-9]{19,38})$');
              ALTER TABLE ceremony DROP CONSTRAINT ceremony_binding_revision_check,
                  ADD CONSTRAINT ceremony_wallet_epoch_check
                  CHECK (wallet_epoch ~ '^([1-9][0-9]*|https://private[.]crcfrcn[.]com:[1-9][0-9]{19,38})$');
              ALTER TABLE assertion DROP CONSTRAINT assertion_binding_revision_check,
                  ADD CONSTRAINT assertion_wallet_epoch_check
                  CHECK (wallet_epoch ~ '^([1-9][0-9]*|https://private[.]crcfrcn[.]com:[1-9][0-9]{19,38})$')",
    },
];

fn schema_target(changes: &[SchemaChange]) -> &SchemaVersion {
    changes
        .last()
        .map(|change| &change.target)
        .unwrap_or(&SCHEMA_BASE)
}

struct Clients(Vec<Mutex<postgres::Client>>);

impl Drop for Clients {
    fn drop(&mut self) {
        let clients = std::mem::take(&mut self.0);
        // 同步客户端自带 Tokio 运行时，在独立线程释放最后一组连接。
        let _ = std::thread::spawn(move || drop(clients)).join();
    }
}

#[derive(Clone)]
pub struct Pool {
    clients: Arc<Clients>,
    config: Arc<postgres::Config>,
    role: Option<Arc<str>>,
    next_client_idx: Arc<AtomicUsize>,
}

impl Pool {
    /// 初始化或校验现有业务数据库，保留连接参数及结构版本。
    pub fn connect(config: postgres::Config, initialize: bool) -> Result<Self, String> {
        Self::connect_role(config, initialize, None)
    }

    pub(crate) fn connect_as(config: postgres::Config, role: &str) -> Result<Self, String> {
        Self::connect_role(config, false, Some(Arc::from(role)))
    }

    fn set_role(client: &mut postgres::Client, role: Option<&str>) -> Result<(), String> {
        if let Some(role) = role {
            if role.len() > 63
                || !role
                    .bytes()
                    .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_')
            {
                return Err("无效的 PostgreSQL 业务角色".into());
            }
            client
                .batch_execute(&format!("SET ROLE {role}"))
                .map_err(|error| error.to_string())?;
        }
        Ok(())
    }

    fn connect_role(
        config: postgres::Config,
        initialize: bool,
        role: Option<Arc<str>>,
    ) -> Result<Self, String> {
        let config = Arc::new(config);
        let pool_size = std::env::var("ONSTATE_PG_POOL_SIZE")
            .ok()
            .and_then(|value| value.parse::<usize>().ok())
            .filter(|value| *value > 0)
            .unwrap_or(4);
        let startup_config = Arc::clone(&config);
        let startup_role = role.clone();
        let handle = thread::spawn(move || {
            let mut bootstrap = startup_config
                .connect(postgres::NoTls)
                .map_err(|err| format!("connect postgres failed: {}", postgres_error_text(&err)))?;
            if initialize {
                Self::init_current_schema(&mut bootstrap)?;
            } else if !Self::schema_ready(&mut bootstrap)? {
                return Err("onstate database is not initialized".into());
            }
            Self::set_role(&mut bootstrap, startup_role.as_deref())?;
            let mut clients = Vec::with_capacity(pool_size);
            clients.push(Mutex::new(bootstrap));
            for _ in 1..pool_size {
                let mut client = startup_config.connect(postgres::NoTls).map_err(|err| {
                    format!(
                        "connect postgres pool client failed: {}",
                        postgres_error_text(&err)
                    )
                })?;
                Self::set_role(&mut client, startup_role.as_deref())?;
                clients.push(Mutex::new(client));
            }
            Ok::<Vec<Mutex<postgres::Client>>, String>(clients)
        });
        let clients = match handle.join() {
            Ok(result) => result?,
            Err(_) => return Err("postgres init thread panicked".to_string()),
        };
        Ok(Self {
            clients: Arc::new(Clients(clients)),
            config,
            role,
            next_client_idx: Arc::new(AtomicUsize::new(0)),
        })
    }

    /// 创建无连接句柄供 HTTP 路由夹具使用，意外访问会返回明确错误。
    #[doc(hidden)]
    pub fn empty() -> Self {
        Self {
            clients: Arc::new(Clients(Vec::new())),
            config: Arc::new(postgres::Config::new()),
            role: None,
            next_client_idx: Arc::new(AtomicUsize::new(0)),
        }
    }

    #[cfg(test)]
    fn from_test_connection(client: postgres::Client, config: postgres::Config) -> Self {
        Self {
            clients: Arc::new(Clients(vec![Mutex::new(client)])),
            config: Arc::new(config),
            role: None,
            next_client_idx: AtomicUsize::new(0).into(),
        }
    }

    #[track_caller]
    pub fn with_client<R>(
        &self,
        op: impl FnOnce(&mut postgres::Client) -> Result<R, String> + Send,
    ) -> Result<R, String>
    where
        R: Send,
    {
        if self.clients.0.is_empty() {
            return Err("postgres client pool is empty".to_string());
        }
        let index = self.next_client_idx.fetch_add(1, Ordering::Relaxed) % self.clients.0.len();
        let slot = &self.clients.0[index];
        let caller = std::panic::Location::caller();
        thread::scope(|scope| {
            let handle = scope.spawn(move || {
                let mut client = match slot.lock() {
                    Ok(client) => client,
                    Err(poisoned) => {
                        // 仅持锁替换连接，避免复用异常连接或并发重复重连。 / Replace the client under the lock to avoid reusing it or reconnecting concurrently.
                        let mut client = poisoned.into_inner();
                        let mut replacement = self.config.connect(postgres::NoTls).map_err(|_| {
                            tracing::warn!(slot = index, %caller, "postgres client reconnect failed");
                            "postgres client reconnect failed".to_string()
                        })?;
                        Self::set_role(&mut replacement, self.role.as_deref())?;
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
            FROM pg_catalog.pg_namespace n WHERE n.nspname=current_schema()", &[]).map_err(|e| format!("inspect onstate schema failed: {e}"))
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
        for target in
            std::iter::once(&SCHEMA_BASE).chain(changes.iter().map(|change| &change.target))
        {
            if format.as_deref() == Some(format!("onstate:{}", target.version).as_str())
                && Self::schema_matches(&row, target)
                && (target.version < REAL_NAME_SCHEMA_VERSION.version
                    || Self::real_name_schema_matches(conn)?)
            {
                return Ok(Some(target.version));
            }
        }
        // 第 13 版在注册局启动后可能已多出回执表；按第 14 版迁移认领，既有行原地保留。
        // A version 13 registry may have created the receipt table already. Version 14 adopts it in place.
        if format.as_deref() == Some("onstate:13")
            && schema_target(changes).version >= REAL_NAME_SCHEMA_VERSION.version
            && Self::schema_matches(&row, &REAL_NAME_SCHEMA_VERSION)
            && Self::real_name_schema_matches(conn)?
        {
            return Ok(Some(13));
        }
        Err("onstate database format mismatch; explicit data operation required".into())
    }

    // 模块只核验最终结构，所有原位更新均由宿主统一执行。 / Modules only inspect the final schema; the host owns all in-place changes.
    pub fn schema_ready(conn: &mut impl postgres::GenericClient) -> Result<bool, String> {
        match Self::schema_state(conn, SCHEMA_CHANGES)? {
            None => Ok(false),
            Some(version) if version == schema_target(SCHEMA_CHANGES).version => Ok(true),
            Some(_) => Err("onstate database format mismatch; host must update schema".into()),
        }
    }

    pub fn init_current_schema(conn: &mut postgres::Client) -> Result<(), String> {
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
        tx.query_one(
            "SELECT pg_advisory_xact_lock(current_schema()::regnamespace::oid::bigint)",
            &[],
        )
        .map_err(|e| format!("lock onstate schema failed: {}", postgres_error_text(&e)))?;
        let mut version = match Self::schema_state(&mut tx, changes)? {
            Some(version) if version == target.version => {
                return tx.commit().map_err(|e| e.to_string())
            }
            Some(version) => version,
            None => {
                Self::init_base_schema(&mut tx)?;
                if !Self::schema_matches(&Self::inspect_schema(&mut tx)?, &SCHEMA_BASE) {
                    return Err("onstate base schema initialization incomplete".into());
                }
                SCHEMA_BASE.version
            }
        };
        for change in changes {
            if change.target.version <= version {
                continue;
            }
            if version.checked_add(1) != Some(change.target.version) {
                return Err("onstate schema change sequence is incomplete".into());
            }
            tx.batch_execute(change.sql).map_err(|e| {
                format!("update onstate schema failed: {}", postgres_error_text(&e))
            })?;
            if !Self::schema_matches(&Self::inspect_schema(&mut tx)?, &change.target) {
                return Err("onstate schema change is incomplete".into());
            }
            version = change.target.version;
        }
        Self::set_schema_version(&mut tx, version)?;
        if Self::schema_state(&mut tx, changes)? != Some(target.version) {
            return Err("onstate schema initialization incomplete".into());
        }
        tx.commit()
            .map_err(|e| format!("commit onstate schema failed: {e}"))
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
        tx.batch_execute(PHOTO_SCHEMA)
            .map_err(|err| format!("init legal representative photos failed: {err}"))?;

        Ok(())
    }

    fn set_schema_version(
        conn: &mut impl postgres::GenericClient,
        version: u32,
    ) -> Result<(), String> {
        let comment: String = conn
            .query_one(
                "SELECT format('COMMENT ON SCHEMA %I IS %L',current_schema(),$1::text)",
                &[&format!("onstate:{version}")],
            )
            .map_err(|e| e.to_string())?
            .get(0);
        conn.batch_execute(&comment).map_err(|e| {
            format!(
                "write onstate schema format failed: {}",
                postgres_error_text(&e)
            )
        })?;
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

        for code in &genesis::cid::code::PROVINCE_CODES {
            let province =
                genesis::cid::code::province_code_text(code).ok_or("无效的省级分区代码")?;
            Self::create_subject_partitions(conn, province)?;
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

const PHOTO_SCHEMA: &str = "
    CREATE TABLE IF NOT EXISTS photo (
        file_path TEXT PRIMARY KEY,
        file_name TEXT NOT NULL,
        mime_type TEXT NOT NULL CHECK (mime_type IN ('image/jpeg', 'image/png', 'image/webp')),
        file_data BYTEA NOT NULL CHECK (octet_length(file_data) BETWEEN 1 AND 5242880),
        uploader_account TEXT NOT NULL,
        institution_cid TEXT UNIQUE,
        created_at TIMESTAMPTZ NOT NULL DEFAULT now()
    );
    CREATE INDEX IF NOT EXISTS legal_representative_photos_pending
        ON photo(created_at) WHERE institution_cid IS NULL;
";

pub fn database_url_targets_local_host_only(database_url: &str) -> Result<bool, String> {
    let config = database_url
        .parse::<postgres::Config>()
        .map_err(|e| format!("invalid DATABASE_URL: {e}"))?;
    Ok(config
        .get_hostaddrs()
        .iter()
        .all(|address| address.is_loopback())
        && config.get_hosts().iter().all(|host| match host {
            Host::Tcp(name) => {
                let lowered = name.to_ascii_lowercase();
                lowered == "localhost" || lowered == "127.0.0.1" || lowered == "::1"
            }
            // postgres仅在Unix宿主提供此枚举分支；Windows保留同一TCP本机判断。 / Postgres only provides this enumeration branch on the Unix host; Windows retains the same TCP native judgment.
            #[cfg(unix)]
            Host::Unix(_) => true,
        }))
}

pub mod embedded {
    //! 启动和停止随包私有PostgreSQL实例，管理本机数据及连接配置。 / Start and stop the private PostgreSQL instance with the package to manage the native data and connection configuration.

    use std::path::{Path, PathBuf};
    use std::process::Command;
    use std::time::Duration;

    /// 私有实例默认端口(避开系统 PG 的 5432)。 / The default port of the private instance (avoid the 5432 of the system PG).
    /// onstate 业务库名 / 超级用户名(本机 trust 鉴权,口令为空)。 / Onstate business library name / super user name (this machine trust authentication, password is empty).
    const PG_DB_NAME: &str = "onstate";
    const PG_SUPERUSER: &str = "postgres";
    /// 就绪探活:最多等待轮次 × 间隔。 / Ready to explore: the maximum waiting round × interval.
    const READY_MAX_ATTEMPTS: u32 = 60;
    const READY_INTERVAL: Duration = Duration::from_millis(500);

    /// 节点交付的 PostgreSQL 安装位置和现有数据目录。
    #[derive(Clone)]
    pub struct Config {
        pub bin: PathBuf,
        pub data: PathBuf,
        pub archive: Option<PathBuf>,
        pub port: u16,
    }

    impl Config {
        fn tool(&self, name: &str) -> PathBuf {
            self.bin
                .join(format!("{name}{}", std::env::consts::EXE_SUFFIX))
        }

        pub fn control(&self) -> String {
            self.database_url_for(PG_DB_NAME)
        }

        fn database_url_for(&self, database: &str) -> String {
            format!(
                "postgres://{PG_SUPERUSER}@127.0.0.1:{}/{database}",
                self.port
            )
        }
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

    // 只检查本仓实际访问的配置和PID文件；数据库内部格式仍由PostgreSQL管理。 / Guard the config and PID files used here; PostgreSQL owns its storage format.
    fn checked_pg_directory(path: &Path, create: bool) -> Result<private::Directory, String> {
        let directory = private::Directory::open(path, create)?;
        for name in [
            "PG_VERSION",
            "postgresql.conf",
            "postgresql.auto.conf",
            "pg_hba.conf",
            "postmaster.pid",
            "postmaster.opts",
        ] {
            directory.open_file(name)?;
        }
        Ok(directory)
    }

    /// 确保内嵌 PG 已就绪并返回 onstate 业务库的 `DATABASE_URL`。 / Make sure that the embedded PG is ready and returns the `DATABASE_URL` of the onstate business library.
    ///
    /// 幂等:已 initdb 不重做;postmaster 已在跑则复用;`onstate` 库存在则跳过建库。 / Idempotent: do not rerun initdb after initialization; reuse a running postmaster; skip database creation if the onstate database already exists.
    pub fn ensure_started(config: &Config) -> Result<bool, String> {
        let data_dir = &config.data;
        let _directory = checked_pg_directory(&data_dir, true)?;
        let port = config.port;

        // 1) 首启 initdb(以 `PG_VERSION` 文件判定是否已初始化)。 / 1) Start initdb for the first time (to determine whether it has been initialized by the `PG_VERSION` file).
        if !data_dir.join("PG_VERSION").is_file() {
            std::fs::create_dir_all(&data_dir)
                .map_err(|e| format!("create pg data dir failed: {e}"))?;
            let data = data_dir.to_string_lossy().to_string();
            run(
                &config.tool("initdb"),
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
        configure_postgresql_conf(data_dir, config.archive.as_deref().and_then(Path::to_str))?;

        // 2) 未运行则启动；已运行时重载本产品配置，不遗留旧归档命令。 / 2) Start if it is not running; reload this product configuration when it is running, and do not leave the old archive command.
        let already_running = is_running(config);
        if already_running {
            let data = data_dir.to_string_lossy().to_string();
            run(&config.tool("pg_ctl"), &["reload", "-D", data.as_str()])?;
        } else {
            let data = data_dir.to_string_lossy().to_string();
            let log = data_dir.join("postgres.log");
            let log_arg = log.to_string_lossy().to_string();
            // -o 透传 postmaster 选项:私有端口 + 只监听 127.0.0.1。 / -O Transmission postmaster option: private port + only listening 127.0.0.1.
            let options = format!("-p {port} -h 127.0.0.1");
            run(
                &config.tool("pg_ctl"),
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
        wait_ready(config)?;

        // 4) 幂等建 onstate 业务库。 / 4) Create the onstate application database idempotently.
        ensure_database(config)?;

        Ok(!already_running)
    }

    /// 退出期优雅停 PG(best-effort,不阻塞退出)。 / During the exit period, stop PG gracefully (best-effort, do not block exit).
    pub fn stop(config: &Config) {
        let data_dir = &config.data;
        if !data_dir.exists() {
            return;
        }
        let _directory = match checked_pg_directory(&data_dir, false) {
            Ok(directory) => directory,
            Err(error) => {
                tracing::warn!(%error, "refusing unsafe postgres stop directory");
                return;
            }
        };
        if !is_running(config) {
            return;
        }
        let data = data_dir.to_string_lossy().to_string();
        match run(
            &config.tool("pg_ctl"),
            &["stop", "-D", data.as_str(), "-m", "fast", "-w"],
        ) {
            Ok(()) => tracing::info!("embedded postgres stopped"),
            Err(err) => tracing::warn!(error = %err, "stop embedded postgres failed"),
        }
    }

    fn is_running(config: &Config) -> bool {
        let data = config.data.to_string_lossy().to_string();
        let mut cmd = Command::new(config.tool("pg_ctl"));
        cmd.args(["status", "-D", data.as_str()]);
        apply_pg_locale(&mut cmd);
        cmd.output().map(|o| o.status.success()).unwrap_or(false)
    }

    /// 生成归档命令；路径作为单个Shell参数，保留空格、引号和美元符号的原意。 / Generate archive commands; the path is used as a single Shell parameter, retaining the original meaning of spaces, quotation marks and dollar symbols.
    pub fn archive_command(directory: &str) -> String {
        if cfg!(windows) {
            format!("copy \"%p\" \"{directory}\\%f\"")
        } else {
            let target = format!("'{}/%f'", directory.replace('\'', "'\\''"));
            format!("test ! -f {target} && cp '%p' {target}")
        }
    }

    /// 只维护私有集群所属的四个设置，重复启动不追加重复配置、不改其它参数。 / Only maintain the four settings to which the private cluster belongs, and do not add duplicate configurations or change other parameters for repeated startup.
    pub fn configure_postgresql_conf(
        data_dir: &Path,
        archive_dir: Option<&str>,
    ) -> Result<(), String> {
        let conf = data_dir.join("postgresql.conf");
        let original = std::fs::read_to_string(&conf)
            .map_err(|e| format!("read postgresql.conf failed: {e}"))?;
        let marker = "# ── onstate 内嵌实例(Card 05)──";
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
            std::fs::write(&conf, updated)
                .map_err(|e| format!("write postgresql.conf failed: {e}"))?;
        }
        Ok(())
    }

    fn wait_ready(config: &Config) -> Result<(), String> {
        let admin_url = config.database_url_for("postgres");
        for _ in 0..READY_MAX_ATTEMPTS {
            if postgres::Client::connect(admin_url.as_str(), postgres::NoTls).is_ok() {
                return Ok(());
            }
            std::thread::sleep(READY_INTERVAL);
        }
        Err("embedded postgres did not become ready in time".to_string())
    }

    fn ensure_database(config: &Config) -> Result<(), String> {
        let admin_url = config.database_url_for("postgres");
        let mut client = postgres::Client::connect(admin_url.as_str(), postgres::NoTls)
            .map_err(|e| format!("connect embedded postgres failed: {e}"))?;
        let exists: bool = client
            .query_one(
                "SELECT EXISTS(SELECT 1 FROM pg_database WHERE datname = $1)",
                &[&PG_DB_NAME],
            )
            .map_err(|e| format!("query onstate database failed: {e}"))?
            .get(0);
        if !exists {
            // 库名为固定常量,无注入风险;CREATE DATABASE 不可在事务内。 / The library name is a fixed constant and there is no risk of injection; CREATE DATABASE cannot be in the transaction.
            client
                .batch_execute(&format!("CREATE DATABASE \"{PG_DB_NAME}\""))
                .map_err(|e| format!("create onstate database failed: {e}"))?;
            tracing::info!(db = PG_DB_NAME, "embedded postgres database created");
        }
        Ok(())
    }

    #[cfg(test)]
    #[test]
    fn pg_directory_and_pid_links_cannot_select_another_country_database() {
        let root = std::env::current_dir()
            .unwrap()
            .join("target")
            .join(format!("pg-leaf-link-{}", std::process::id()));
        let other = root.join("other-pg");
        std::fs::create_dir_all(&other).unwrap();
        std::fs::write(other.join("postmaster.pid"), b"foreign PID fixture").unwrap();
        let alias = root.join("national-pg");
        #[cfg(unix)]
        std::os::unix::fs::symlink(&other, &alias).unwrap();
        #[cfg(windows)]
        assert!(std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(&alias)
            .arg(&other)
            .status()
            .unwrap()
            .success());
        assert!(checked_pg_directory(&alias, false).is_err());
        let normal = root.join("normal-pg");
        std::fs::create_dir_all(&normal).unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(other.join("postmaster.pid"), normal.join("postmaster.pid"))
            .unwrap();
        #[cfg(windows)]
        std::os::windows::fs::symlink_file(
            other.join("postmaster.pid"),
            normal.join("postmaster.pid"),
        )
        .unwrap();
        assert!(checked_pg_directory(&normal, false).is_err());
        assert_eq!(
            std::fs::read(other.join("postmaster.pid")).unwrap(),
            b"foreign PID fixture"
        );
        std::fs::remove_dir_all(root).unwrap();
    }
}

#[cfg(test)]
#[path = "../tests/db.rs"]
mod tests;

/// 各产品模块使用的 PostgreSQL 语句。参数和业务结果由调用者按所属流程处理。
/// 业务提供参数和记录解释，PostgreSQL 查询、更新和事务由存储层执行。
pub trait SqlConnection: postgres::GenericClient {
    fn read_rows<T: postgres::ToStatement + ?Sized>(
        &mut self, statement: &T, values: &[&(dyn postgres::types::ToSql + Sync)],
    ) -> Result<Vec<postgres::Row>, postgres::Error> {
        self.query(statement, values)
    }

    fn read_optional<T: postgres::ToStatement + ?Sized>(
        &mut self, statement: &T, values: &[&(dyn postgres::types::ToSql + Sync)],
    ) -> Result<Option<postgres::Row>, postgres::Error> {
        self.query_opt(statement, values)
    }

    fn read_one<T: postgres::ToStatement + ?Sized>(
        &mut self, statement: &T, values: &[&(dyn postgres::types::ToSql + Sync)],
    ) -> Result<postgres::Row, postgres::Error> {
        self.query_one(statement, values)
    }

    fn write_rows<T: postgres::ToStatement + ?Sized>(
        &mut self, statement: &T, values: &[&(dyn postgres::types::ToSql + Sync)],
    ) -> Result<u64, postgres::Error> {
        self.execute(statement, values)
    }

    fn execute_batch(&mut self, statements: &str) -> Result<(), postgres::Error> {
        self.batch_execute(statements)
    }

    fn begin(&mut self) -> Result<postgres::Transaction<'_>, postgres::Error> {
        self.transaction()
    }
}

impl<C: postgres::GenericClient> SqlConnection for C {}

pub mod sql {
    pub mod audit {
        pub const ADMIN_LIST_AUDIT_LOGS_SELECT: &str =
            "SELECT row_id, action_kind, actor_account, target_cid, detail_json, created_at
                 FROM audit
                 WHERE ($8::boolean OR province_code = ANY($1::text[]))
                   AND ($2::text IS NULL OR city_code = $2)
                   AND ($3::text = '' OR action_kind = $3)
                   AND ($4::text = '' OR actor_account = $4)
                   AND ($5::text = '' OR target_cid = $5)
                   AND (
                        $6::text = ''
                        OR lower(detail_json::text) LIKE '%' || $6 || '%'
                        OR lower(action_kind) LIKE '%' || $6 || '%'
                        OR lower(COALESCE(actor_account, '')) LIKE '%' || $6 || '%'
                        OR lower(COALESCE(target_cid, '')) LIKE '%' || $6 || '%'
                   )
                 ORDER BY created_at DESC, row_id DESC
                 LIMIT $7";
        pub const APPEND_AUDIT_LOG_INSERT: &str = "INSERT INTO audit(
                province_code, city_code, actor_account, action_kind, target_cid, detail_json
             )
             VALUES ($1, $2, $3, $4, $5, $6)";
    }
    pub mod auth {
        pub const COMMIT_ADMIN_ACTION_SELECT: &str = "SELECT payload_json->>'actionId' FROM challenge WHERE payload_json->>'actionId'=$1 AND payload_json->>'actorAccountId'=$2 FOR UPDATE";
        pub const CONSUME_ADMIN_SECURITY_GRANT_SELECT: &str = "SELECT payload_json->>'grantId' FROM \"grant\" WHERE payload_json->>'grantId'=$1 AND payload_json->>'actorAccountId'=$2 FOR UPDATE";
        pub const ADMIN_SESSION_DELETE: &str = "DELETE FROM session WHERE token_hash=$1";
        pub const OBSERVE_AT_SELECT: &str = "SELECT wallet_epoch,checked_height,checked_hash FROM wallet WHERE genesis_hash=$1 AND person_cid=$2";
        pub const OBSERVE_AT_INSERT: &str =
            "INSERT INTO wallet(genesis_hash,person_cid,wallet_epoch,checked_height,checked_hash)
                         VALUES($1,$2,$3,$4,$5) ON CONFLICT(genesis_hash,person_cid) DO NOTHING";
        pub const OBSERVE_AT_UPDATE: &str = "UPDATE wallet SET wallet_epoch=$6,checked_height=$7,checked_hash=$8
                         WHERE genesis_hash=$1 AND person_cid=$2 AND wallet_epoch=$3 AND checked_height=$4 AND checked_hash=$5";
        pub const OBSERVE_AT_DELETE: &str =
            "DELETE FROM session WHERE payload_json->>'walletEpoch'=$1";
        pub const INSTITUTIONAL_WALLET_CHECKPOINT_ROTATES_EPOCH_ON_HIDDEN_REBINDING_INSERT: &str =
            "INSERT INTO session(token_hash,payload_json) VALUES($1,$2)";
        pub const INSTITUTIONAL_WALLET_CHECKPOINT_ROTATES_EPOCH_ON_HIDDEN_REBINDING_SELECT: &str =
            "SELECT EXISTS(SELECT 1 FROM session WHERE token_hash=$1)";
        pub const ISSUE_SESSION_FOR_CANDIDATE_SELECT: &str =
            "SELECT wallet_epoch FROM wallet WHERE wallet_epoch=$1 AND person_cid=$2 FOR UPDATE";
        pub const REVOKE_STALE_ADMIN_SESSIONS_ONCE_SELECT: &str =
            "SELECT token_hash,payload_json FROM session WHERE payload_json ? 'walletEpoch'";
        pub const INSERT_CREDENTIAL_CONN_INSERT: &str = "INSERT INTO credential(credential_id,person_cid,wallet_epoch,account_id,passkey_data,created_at) VALUES($1,$2,$3,$4,$5,now()) ON CONFLICT(credential_id) DO UPDATE SET passkey_data=EXCLUDED.passkey_data WHERE credential.person_cid=EXCLUDED.person_cid AND credential.wallet_epoch=EXCLUDED.wallet_epoch AND credential.account_id=EXCLUDED.account_id";
        pub const LIST_CREDENTIALS_CONN_SELECT: &str = "SELECT passkey_data FROM credential WHERE person_cid=$1 AND wallet_epoch=$2 AND account_id=$3";
        pub const UPDATE_CREDENTIAL_CONN_UPDATE: &str = "UPDATE credential SET passkey_data=$2 WHERE credential_id=$1 AND person_cid=$3 AND wallet_epoch=$4 AND account_id=$5";
        pub const INSERT_CEREMONY_CONN_INSERT: &str = "INSERT INTO ceremony(ceremony_id,person_cid,wallet_epoch,account_id,institution_cid,record_kind,state_data,expires_at) VALUES($1,$2,$3,$4,$5,$6,$7,$8)";
        pub const TAKE_CEREMONY_CONN_DELETE: &str = "DELETE FROM ceremony WHERE ceremony_id=$1 AND person_cid=$2 AND wallet_epoch=$3 AND account_id=$4 AND institution_cid=$5 AND record_kind=$6 AND expires_at>$7 RETURNING state_data";
        pub const INSERT_ASSERTION_CONN_INSERT: &str = "INSERT INTO assertion(assertion_id,person_cid,wallet_epoch,account_id,institution_cid,expires_at) VALUES($1,$2,$3,$4,$5,$6)";
        pub const HAS_CREDENTIAL_CONN_SELECT: &str = "SELECT EXISTS(SELECT 1 FROM credential WHERE person_cid=$1 AND wallet_epoch=$2 AND account_id=$3)";
        pub const CONSUME_ASSERTION_CONN_DELETE: &str = "DELETE FROM assertion WHERE assertion_id=$1 AND person_cid=$2 AND wallet_epoch=$3 AND account_id=$4 AND institution_cid=$5 AND expires_at>$6 RETURNING assertion_id";
        pub const CLEANUP_PASSKEY_STATE_CONN_DELETE: &str =
            "DELETE FROM ceremony WHERE expires_at<$1";
        pub const CLEANUP_PASSKEY_STATE_CONN_DELETE_2: &str =
            "DELETE FROM assertion WHERE expires_at<$1";
        pub const REGISTER_FINISH_SELECT: &str =
            "SELECT token_hash FROM session WHERE token_hash=$1 FOR UPDATE";
        pub const RESOLVE_BINDING_CANDIDATE_METADATA_CONN_SELECT: &str = "SELECT s.cid_number, s.full_name, s.short_name,
                    s.province_code, COALESCE(s.city_code, ''), COALESCE(s.town_code, ''), s.full_name_zh, s.short_name_zh, s.full_name_en, s.short_name_en
             FROM subject s
             WHERE s.cid_number = $1
             ORDER BY s.updated_at DESC
             LIMIT 1";
        pub const GET_ACTIVE_NODE_BINDING_CONN_SELECT: &str =
            "SELECT binding_id, candidate_id, institution_code, institution_cid,
                    bound_account, bound_at, state_code
             FROM binding
             WHERE state_code = 'ACTIVE'
             ORDER BY bound_at DESC
             LIMIT 1";
        pub const LOCK_NODE_BINDING_CONN_SELECT: &str =
            "SELECT pg_advisory_xact_lock(hashtextextended('onstate-node-binding', 0))";
        pub const UPSERT_ACTIVE_NODE_BINDING_CONN_UPDATE: &str = "UPDATE binding
         SET state_code = 'INACTIVE'
         WHERE state_code = 'ACTIVE'";
        pub const UPSERT_ACTIVE_NODE_BINDING_CONN_INSERT: &str = "INSERT INTO binding (
            binding_id, candidate_id, institution_code, institution_cid,
            bound_account, bound_at, state_code
         )
         VALUES ($1,$2,$3,$4,$5,$6,$7)";
        pub const DEACTIVATE_ACTIVE_NODE_BINDING_CONN_UPDATE: &str = "UPDATE binding
             SET state_code = 'INACTIVE'
             WHERE state_code = 'ACTIVE'";
        pub const INSERT_NODE_BINDING_CHALLENGE_CONN_INSERT: &str = "INSERT INTO enrollment(payload_json) VALUES($1) ON CONFLICT ((payload_json->>'bindingChallengeId')) DO UPDATE SET payload_json=EXCLUDED.payload_json";
        pub const GET_NODE_BINDING_CHALLENGE_CONN_SELECT: &str =
            "SELECT payload_json FROM enrollment WHERE payload_json->>'bindingChallengeId' = $1";
        pub const CONSUME_NODE_BINDING_CHALLENGE_CONN_UPDATE: &str = "UPDATE enrollment SET payload_json=jsonb_set(payload_json,'{consumed}','true') WHERE payload_json->>'bindingChallengeId'=$1 AND (payload_json->>'consumed')::boolean=false";
        pub const DELETE_ADMIN_RUNTIME_STATE_CONN_DELETE: &str =
            "DELETE FROM session WHERE payload_json->>'accountId' = $1";
        pub const DELETE_ADMIN_RUNTIME_STATE_CONN_DELETE_2: &str =
            "DELETE FROM challenge WHERE payload_json->>'actorAccountId' = $1";
        pub const DELETE_ADMIN_RUNTIME_STATE_CONN_DELETE_3: &str =
            "DELETE FROM \"grant\" WHERE payload_json->>'actorAccountId' = $1";
        pub const DELETE_ALL_ADMIN_SESSIONS_CONN_DELETE: &str =
            "DELETE FROM session WHERE payload_json->>'kind' IS DISTINCT FROM 'personal'";
        pub const CLEANUP_SECURITY_STATE_CONN_DELETE: &str = "DELETE FROM challenge WHERE (payload_json->>'consumed')::boolean OR (payload_json->>'expiresAt')::bigint < $1";
        pub const CLEANUP_SECURITY_STATE_CONN_DELETE_2: &str = "DELETE FROM \"grant\" WHERE (payload_json->>'consumed')::boolean OR (payload_json->>'expiresAt')::bigint < $1";
        pub const GET_ACTION_CHALLENGE_CONN_SELECT: &str = "SELECT payload_json FROM challenge WHERE payload_json->>'actionId' = $1 AND payload_json->>'actorAccountId' = $2";
        pub const UPSERT_ACTION_CHALLENGE_CONN_INSERT: &str = "INSERT INTO challenge(payload_json) VALUES($1) ON CONFLICT ((payload_json->>'actionId')) DO UPDATE SET payload_json=EXCLUDED.payload_json";
        pub const INSERT_SECURITY_GRANT_CONN_INSERT: &str = "INSERT INTO \"grant\"(payload_json) VALUES($1) ON CONFLICT ((payload_json->>'grantId')) DO UPDATE SET payload_json=EXCLUDED.payload_json";
        pub const GET_SECURITY_GRANT_CONN_SELECT: &str = "SELECT payload_json FROM \"grant\" WHERE payload_json->>'grantId'=$1 AND payload_json->>'actorAccountId'=$2";
        pub const CLEANUP_LOGIN_STATE_CONN_DELETE: &str = "DELETE FROM login WHERE (payload_json->>'expiresAt')::bigint < $1 OR ((payload_json->>'consumed')::boolean AND (payload_json->>'expiresAt')::bigint < $2)";
        pub const CLEANUP_LOGIN_STATE_CONN_DELETE_2: &str = "DELETE FROM result WHERE (payload_json->>'createdAt')::timestamptz < $1 OR (payload_json->>'expiresAt')::bigint < $2";
        pub const CLEANUP_LOGIN_STATE_CONN_DELETE_3: &str = "DELETE FROM enrollment WHERE (payload_json->>'expiresAt')::bigint < $1 OR ((payload_json->>'consumed')::boolean AND (payload_json->>'expiresAt')::bigint < $2)";
        pub const INSERT_LOGIN_SIGN_REQUEST_CONN_INSERT: &str = "INSERT INTO login(payload_json) VALUES($1) ON CONFLICT ((payload_json->>'challengeId')) DO UPDATE SET payload_json=EXCLUDED.payload_json";
        pub const GET_LOGIN_SIGN_REQUEST_CONN_SELECT: &str =
            "SELECT payload_json FROM login WHERE payload_json->>'challengeId' = $1";
        pub const CONSUME_LOGIN_SIGN_REQUEST_CONN_UPDATE: &str = "UPDATE login SET payload_json=$2 WHERE payload_json->>'challengeId'=$1 AND payload_json->>'consumed'='false'";
        pub const INSERT_ADMIN_SESSION_CONN_INSERT: &str = "INSERT INTO session(token_hash,payload_json) VALUES($1,$2) ON CONFLICT(token_hash) DO UPDATE SET payload_json=EXCLUDED.payload_json";
        pub const DELETE_ADMIN_SESSION_DELETE: &str = "DELETE FROM session WHERE token_hash = $1 AND payload_json->>'kind' IS DISTINCT FROM 'personal'";
        pub const GET_ADMIN_SESSION_CONN_SELECT: &str =
            "SELECT payload_json FROM session WHERE token_hash=$1";
        pub const TOUCH_ADMIN_SESSION_CONN_UPDATE: &str = "UPDATE session SET payload_json=jsonb_set(payload_json,'{lastActiveAt}',to_jsonb($2::bigint)) WHERE token_hash=$1";
        pub const COMPLETE_PASSKEY_SETUP_CONN_UPDATE: &str = "UPDATE session SET payload_json=jsonb_set(payload_json,'{setupRequired}','false'::jsonb) WHERE payload_json->>'accountId'=$1 AND payload_json->>'personCid'=$2 AND payload_json->>'walletEpoch'=$3 AND payload_json ? 'setupRequired'";
        pub const UPDATE_SESSION_WORKSPACE_CONN_UPDATE: &str = "UPDATE session SET payload_json=jsonb_set(payload_json,'{workspace}',$2) WHERE token_hash=$1";
        pub const CLEANUP_ADMIN_SESSIONS_CONN_DELETE: &str =
            "DELETE FROM session WHERE (payload_json->>'expiresAt')::bigint < $1";
        pub const CLEANUP_ADMIN_SESSIONS_CONN_DELETE_2: &str = "DELETE FROM session WHERE payload_json->>'institutionCode'='CREG' AND (payload_json->>'lastActiveAt')::bigint < $1";
        pub const INSERT_QR_LOGIN_RESULT_CONN_INSERT: &str = "INSERT INTO result(challenge_id,payload_json) VALUES($1,$2) ON CONFLICT(challenge_id) DO UPDATE SET payload_json=EXCLUDED.payload_json";
        pub const GET_QR_LOGIN_RESULT_CONN_SELECT: &str =
            "SELECT payload_json FROM result WHERE challenge_id = $1";
        pub const FIND_SELECT: &str = "SELECT payload_json FROM session WHERE token_hash=$1 AND payload_json->>'kind'='personal'";
        pub const FIND_UPDATE: &str = "UPDATE session SET payload_json = CASE WHEN (payload_json #>> '{checked,height}')::bigint < $3
             THEN jsonb_set(payload_json, '{checked}', $2) ELSE payload_json END
             WHERE token_hash=$1 AND payload_json->>'kind'='personal'";
        pub const DELETE_DELETE: &str =
            "DELETE FROM session WHERE token_hash=$1 AND payload_json->>'kind'='personal'";
    }
    pub mod client {
        const GOV_FROM_WHERE: &str = "
    FROM subject s
    LEFT JOIN government g ON g.province_code = s.province_code AND g.cid_number = s.cid_number
    LEFT JOIN subject par ON par.cid_number = s.parent_cid
    LEFT JOIN government pg ON pg.province_code = par.province_code AND pg.cid_number = par.cid_number
    WHERE s.record_kind IN ('PUBLIC', 'PRIVATE')
      AND (
            (s.record_kind = 'PUBLIC'
             AND g.source_kind = 'CHAIN'
             AND s.subject_kind = 'GOV_INSTITUTION')
            OR (s.institution_code IN ('SFGT', 'SFGP', 'UNIN')
                AND par.record_kind = 'PUBLIC'
                AND par.subject_kind = 'GOV_INSTITUTION'
                AND pg.source_kind = 'CHAIN')
          )
      AND s.province_code = $1
      AND ($2::text IS NULL OR s.city_code = $2)
";
        pub fn public_institutions() -> String {
            format!("SELECT s.cid_number,
                s.full_name, s.short_name, s.full_name_zh, s.short_name_zh, s.full_name_en, s.short_name_en, s.subject_kind,
                s.profit_kind,
                s.province_code AS province_code, s.city_code AS city_code,
                COALESCE(s.town_code, '') AS town_code,
                s.institution_code, s.parent_cid, s.legal_personality,
                (SELECT COUNT(*) FROM account a
                   WHERE a.province_code = s.province_code AND a.cid_number = s.cid_number) AS account_count,
	                s.created_at, s.family_name, s.given_name,
	                s.representative_cid, s.representative_account
	         {GOV_FROM_WHERE}
	           AND ($3::text IS NULL OR s.cid_number > $3)
	         ORDER BY s.cid_number ASC
	         LIMIT $4")
        }
        pub fn public_institution_count() -> String {
            format!("SELECT COUNT(*) {GOV_FROM_WHERE}")
        }
        pub const CUSTOM_ACCOUNT_NAMES_FOR_SELECT: &str = "SELECT cid_number, account_name
                 FROM account
                 WHERE province_code = $1
                   AND cid_number = ANY($2)
                   AND account_name <> ALL($3)
                 ORDER BY cid_number ASC, account_name ASC";
        pub const APP_SEARCH_INSTITUTIONS_SELECT: &str = "SELECT cid_number, full_name, short_name, subject_kind, province_code, city_code, full_name_zh, short_name_zh, full_name_en, short_name_en
                 FROM subject
                 WHERE record_kind IN ('PUBLIC', 'PRIVATE')
                   AND state_code = 'ACTIVE'
                   AND (
                        $1::text IS NULL
                        OR cid_number ILIKE '%' || $1 || '%'
                        OR COALESCE(full_name, '') ILIKE '%' || $1 || '%'
                        OR COALESCE(short_name, '') ILIKE '%' || $1 || '%'
                   )
                 ORDER BY province_code ASC, city_code ASC, COALESCE(short_name, '') ASC,
                          COALESCE(full_name, '') ASC, cid_number ASC
                 LIMIT $2";
    }
    pub mod documents {
        pub const LIST_DOCUMENTS_FOR_SUBJECT_SELECT: &str =
            "SELECT row_id, cid_number, file_name, doc_type, file_size, file_path,
                            uploader_account, uploaded_at
                     FROM attachment
                     WHERE cid_number = $1
                     ORDER BY uploaded_at DESC, row_id DESC";
        pub const INSERT_DOCUMENT_INSERT: &str = "INSERT INTO attachment (
                        cid_number, province_code, city_code, file_name, doc_type, file_size,
                        file_path, uploader_account, uploaded_at
                     ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
                     RETURNING row_id";
        pub const GET_DOCUMENT_SELECT: &str =
            "SELECT row_id, cid_number, file_name, doc_type, file_size, file_path,
                            uploader_account, uploaded_at
                     FROM attachment
                     WHERE cid_number = $1 AND row_id = $2";
        pub const DELETE_DOCUMENT_DELETE: &str =
            "DELETE FROM attachment WHERE cid_number = $1 AND row_id = $2";
    }
    pub mod health {
        pub const HEALTH_SELECT: &str = "SELECT 1";
    }
    pub mod index {
        pub const ENSURE_INDEXER_CHAIN_SELECT: &str = "SELECT genesis_hash,block_hash,block_number,state_code FROM projection WHERE projection_key=$1 FOR UPDATE";
        pub const ENSURE_INDEXER_CHAIN_SELECT_2: &str = "SELECT COUNT(*) FROM \"transaction\"";
        pub const ENSURE_INDEXER_CHAIN_INSERT: &str = "INSERT INTO projection(projection_key,genesis_hash,block_hash,block_number,item_count,account_count,state_code,synced_at) VALUES($1,$2,$2,0,0,0,'OK',now())";
        pub const READ_LAST_INDEXED_BLOCK_SELECT: &str =
            "SELECT block_number FROM projection WHERE projection_key=$1 AND state_code='OK'";
        pub const INSERT_BLOCK_RECORDS_INSERT: &str = "INSERT INTO \"transaction\"(block_number, extrinsic_index, event_index, tx_type, sender_account, recipient_account, amount_fen, fee_fen, block_timestamp)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)";
        pub const INSERT_BLOCK_RECORDS_UPDATE: &str = "UPDATE projection SET block_hash=$2,block_number=$3,item_count=$4,synced_at=now() WHERE projection_key=$1";
        pub const QUERY_TX_RECORDS_SELECT: &str = "SELECT EXISTS(SELECT 1 FROM projection p WHERE p.projection_key=$1 AND p.genesis_hash=$2 AND p.state_code='OK' AND p.block_number IS NOT NULL AND p.block_number>=0 AND p.block_hash IS NOT NULL AND p.block_hash<>'')";
        pub const QUERY_TX_RECORDS_SELECT_2: &str =
            "SELECT row_id, block_number, extrinsic_index, event_index, tx_type, \
         sender_account, recipient_account, amount_fen, fee_fen, block_timestamp \
         FROM \"transaction\" WHERE (sender_account=$1 OR recipient_account=$1)";
        pub const CURRENT_CHAIN_PROJECTION_SNAPSHOT_SELECT: &str = "SELECT genesis_hash,
                        COALESCE(block_hash, ''),
                        block_number,
                        synced_at::text,
                        item_count,
                        account_count
                 FROM projection
                 WHERE projection_key = $1 AND state_code = 'OK'";
        pub const CHAIN_PROJECTION_READY_SELECT: &str = "SELECT EXISTS(
                    SELECT 1 FROM projection
                    WHERE projection_key = $1 AND state_code = 'OK'
                 )";
        pub const CHAIN_PROJECTION_MATCHES_CURRENT_HEAD_BLOCKING_SELECT: &str =
            "SELECT genesis_hash,
                        COALESCE(block_hash, ''),
                        block_number,
                        item_count,
                        account_count
                 FROM projection
                 WHERE projection_key = $1 AND state_code = 'OK'";
        pub const WRITE_CHAIN_PROJECTION_CREATE: &str = "CREATE TEMP TABLE tmp_chain_gov_cids (
                province_code TEXT NOT NULL,
                cid_number TEXT NOT NULL,
                PRIMARY KEY (province_code, cid_number)
             ) ON COMMIT DROP;
             CREATE TEMP TABLE tmp_chain_gov_accounts (
                province_code TEXT NOT NULL,
                cid_number TEXT NOT NULL,
                account_name TEXT NOT NULL,
                PRIMARY KEY (province_code, cid_number, account_name)
             ) ON COMMIT DROP;";
        pub const WRITE_CHAIN_PROJECTION_DELETE: &str = "DELETE FROM account a
                 USING government g
                 WHERE g.province_code = a.province_code
                   AND g.cid_number = a.cid_number
                   AND g.source_kind = $1
                   AND NOT EXISTS (
                     SELECT 1 FROM tmp_chain_gov_accounts t
                     WHERE t.province_code = a.province_code
                       AND t.cid_number = a.cid_number
                       AND t.account_name = a.account_name
                   )";
        pub const WRITE_CHAIN_PROJECTION_INSERT: &str = "INSERT INTO projection (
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
                synced_at = now()";
        pub const INSERT_TMP_CIDS_INSERT: &str =
            "INSERT INTO tmp_chain_gov_cids(province_code, cid_number)
         SELECT province_code, cid_number
         FROM unnest($1::text[], $2::text[]) AS u(province_code, cid_number)
         ON CONFLICT DO NOTHING";
        pub const INSERT_TMP_ACCOUNTS_INSERT: &str = "INSERT INTO tmp_chain_gov_accounts(province_code, cid_number, account_name)
         SELECT province_code, cid_number, account_name
         FROM unnest($1::text[], $2::text[], $3::text[]) AS u(province_code, cid_number, account_name)
         ON CONFLICT DO NOTHING";
        pub const UPSERT_INSTITUTION_CHUNK_SELECT: &str = "SELECT i.cid_number, i.record_kind
             FROM identity i
             WHERE i.cid_number = ANY($1)
               AND i.record_kind <> 'PUBLIC'
             LIMIT 1";
        pub const UPSERT_INSTITUTION_CHUNK_INSERT: &str =
            "INSERT INTO identity (cid_number, record_kind, province_code, city_code)
         SELECT cid_number, 'PUBLIC', province_code, city_code
         FROM unnest($1::text[], $2::text[], $3::text[]) AS u(cid_number, province_code, city_code)
         ON CONFLICT (cid_number) DO UPDATE SET
            province_code = EXCLUDED.province_code,
            city_code = EXCLUDED.city_code
         WHERE identity.record_kind = 'PUBLIC'
           AND (identity.province_code IS DISTINCT FROM EXCLUDED.province_code
             OR identity.city_code IS DISTINCT FROM EXCLUDED.city_code)";
        pub const UPSERT_INSTITUTION_CHUNK_INSERT_2: &str = "INSERT INTO subject (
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
                OR subject.source_type IS DISTINCT FROM EXCLUDED.source_type";
        pub const UPSERT_INSTITUTION_CHUNK_INSERT_3: &str = "INSERT INTO government (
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
            OR government.source_kind IS DISTINCT FROM EXCLUDED.source_kind";
        pub const UPSERT_ACCOUNT_CHUNK_INSERT: &str = "INSERT INTO account (
            cid_number, province_code, city_code, account_name, account_id, created_at
         )
         SELECT cid_number, province_code, city_code, account_name, account_id, now()
         FROM unnest($1::text[], $2::text[], $3::text[], $4::text[], $5::text[])
              AS u(cid_number, province_code, city_code, account_name, account_id)
         ON CONFLICT (province_code, cid_number, account_name) DO UPDATE SET
            city_code = EXCLUDED.city_code,
            account_id = EXCLUDED.account_id
         WHERE account.city_code IS DISTINCT FROM EXCLUDED.city_code
            OR account.account_id IS DISTINCT FROM EXCLUDED.account_id";
        pub const DELETE_OBSOLETE_CHAIN_INSTITUTIONS_SELECT: &str =
            "SELECT province_code, cid_number
             FROM government g
             WHERE g.source_kind = $1
               AND NOT EXISTS (
                 SELECT 1 FROM tmp_chain_gov_cids t
                 WHERE t.province_code = g.province_code
                   AND t.cid_number = g.cid_number
               )";
        pub const DELETE_OBSOLETE_CHAIN_INSTITUTIONS_DELETE: &str =
            "DELETE FROM account WHERE province_code = $1 AND cid_number = $2";
        pub const DELETE_OBSOLETE_CHAIN_INSTITUTIONS_DELETE_2: &str =
            "DELETE FROM government WHERE province_code = $1 AND cid_number = $2";
        pub const DELETE_OBSOLETE_CHAIN_INSTITUTIONS_DELETE_3: &str = "DELETE FROM subject WHERE province_code = $1 AND cid_number = $2 AND record_kind = 'PUBLIC'";
        pub const DELETE_OBSOLETE_CHAIN_INSTITUTIONS_DELETE_4: &str =
            "DELETE FROM identity WHERE cid_number = $1 AND record_kind = 'PUBLIC'";
        pub const COUNT_CHAIN_INSTITUTIONS_SELECT: &str =
            "SELECT COUNT(*)::BIGINT FROM government WHERE source_kind = $1";
        pub const COUNT_CHAIN_ACCOUNTS_SELECT: &str = "SELECT COUNT(*)::BIGINT
             FROM account a
             JOIN government g ON g.province_code = a.province_code AND g.cid_number = a.cid_number
             WHERE g.source_kind = $1";
    }
    pub mod roles {
        pub const MEMBERSHIPS_SELECT: &str = "SELECT role_code FROM localrole WHERE binding_id=$1 AND institution_cid=$2 AND person_cids @> ARRAY[$3]::text[] ORDER BY role_code";
        pub const PERMISSIONS_SELECT: &str = "SELECT DISTINCT unnest(role_permissions) FROM localrole
            WHERE binding_id=$1 AND institution_cid=$2 AND role_code=ANY($3) AND person_cids @> ARRAY[$4]::text[]";
        pub const LIST_SELECT: &str =
            "SELECT role_code,role_name,role_permissions,person_cids FROM localrole
                WHERE binding_id=$1 AND institution_cid=$2 ORDER BY role_name, role_code";
        pub const REVISION_SELECT: &str =
            "SELECT role_revision FROM localrolestate WHERE binding_id=$1 AND institution_cid=$2";
        pub const WRITE_CHANGE_INSERT: &str = "INSERT INTO localrolestate(binding_id,institution_cid,role_revision) VALUES($1,$2,1)
            ON CONFLICT(binding_id,institution_cid) DO UPDATE SET role_revision=localrolestate.role_revision+1";
        pub const WRITE_CHANGE_INSERT_2: &str = "INSERT INTO localrole(binding_id,institution_cid,role_code,role_name,role_permissions,person_cids)
                 VALUES($1,$2,$3,$4,$5,$6) ON CONFLICT DO NOTHING";
        pub const WRITE_CHANGE_UPDATE: &str = "UPDATE localrole SET role_name=$4,role_permissions=$5,person_cids=$6 WHERE binding_id=$1 AND institution_cid=$2 AND role_code=$3";
        pub const WRITE_CHANGE_DELETE: &str =
            "DELETE FROM localrole WHERE binding_id=$1 AND institution_cid=$2 AND role_code=$3";
    }
    pub mod institutions {
        pub fn parent_candidates() -> String {
            let candidate_clause = "(
                  (s.institution_code IN ('GUN', 'SUN', 'JUN', 'GSCH', 'SFSC', 'JSCH')
                   AND s.province_code = $2 AND s.city_code = $3
                   AND ((s.institution_code IN ('SFLP', 'SFGQ', 'SFGF', 'SFGY', 'SFAS', 'SUN', 'JUN', 'SFSC', 'JSCH')
                         AND $4::text IS DISTINCT FROM 'G')
                        OR (s.subject_kind = 'GOV_INSTITUTION'
                            AND $4::text IS DISTINCT FROM 'S')))
                  OR (s.institution_code IN ('SFLP', 'SFGQ', 'SFGF', 'SFGY', 'SFAS', 'SUN', 'JUN', 'SFSC', 'JSCH')
                      AND s.institution_code NOT IN ('GUN', 'SUN', 'JUN', 'GSCH', 'SFSC', 'JSCH')
                      AND $4::text IS DISTINCT FROM 'G')
                  OR (s.subject_kind = 'GOV_INSTITUTION'
                      AND s.institution_code NOT IN ('GUN', 'SUN', 'JUN', 'GSCH', 'SFSC', 'JSCH')
                      AND $4::text IS DISTINCT FROM 'S'
                      AND (
                           s.institution_code IN (
                               'PRS','FSC','FIB','FSS','FPR','FRG','MFA','MDF','ARM','NAV','AIR',
                               'SPF','JOS','ARC','NVC','AFC','SFC','MHS','NGB','NGC','MCW','FDA',
                               'MHU','MAG','MCM','MFT','MEN','MTR','NLG','NSN','NRP','NJD','NSP',
                               'FAC','FAU','FIV','NED','NRC')
                           OR (s.institution_code IN (
                                   'PGV','PLG','PSN','PRP','PJD','PSP','PRC','PRB','PDF','PHS','PCW',
                                   'PHU','PAG','PCM','PFT','PEN','PTR')
                               AND s.province_code = $2)
                           OR (s.institution_code IN (
                                   'CGOV','CLEG','CSUP','CJUD','CEDU','CSLF','CDEF','CHSC','CCWF',
                                   'CHUD','CAGR','CCOM','CFIN','CENR','CTRN','CREG','CPOL',
                                   'TGOV','TCWF','THUD','TAGR','TFIN','TDEF','THSC','TCOM','TENR','TTRN',
                                   'TPOL','TSLF','TSUP','TJUD')
                               AND s.province_code = $2 AND s.city_code = $3)
                      ))
             )";
            format!("SELECT s.cid_number, s.full_name, s.private_type, s.partnership_kind, s.subject_kind,
                    s.profit_kind, s.province_code, s.city_code, COALESCE(s.town_code, '')
             FROM subject s
             WHERE s.record_kind IN ('PUBLIC', 'PRIVATE')
               AND COALESCE(s.full_name, '') <> ''
               AND {candidate_clause}
               AND (lower(s.cid_number) LIKE '%' || $1 || '%'
                    OR lower(COALESCE(s.full_name, '')) LIKE '%' || $1 || '%'
                    OR lower(COALESCE(s.short_name, '')) LIKE '%' || $1 || '%')
             ORDER BY COALESCE(s.short_name, '') ASC, COALESCE(s.full_name, '') ASC, s.cid_number ASC
             LIMIT 20")
        }

        pub fn list(filter_clause: &'static str) -> String {
            format!("SELECT s.cid_number, s.subject_kind,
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
	                             LIMIT $5")
        }

        pub fn delete_legacy_rows(table: &str) -> Result<String, String> {
            if !matches!(
                table,
                "subject"
                    | "citizen"
                    | "document"
                    | "government"
                    | "account"
                    | "attachment"
                    | "audit"
                    | "identity"
            ) {
                return Err("未知的数据维护表".into());
            }
            Ok(format!("DELETE FROM {table} WHERE cid_number = ANY($1)"))
        }

        pub fn delete_outside_province(table: &str) -> Result<String, String> {
            if !matches!(
                table,
                "subject" | "citizen" | "document" | "government" | "account" | "attachment"
            ) {
                return Err("未知的主体分区表".into());
            }
            Ok(format!(
                "DELETE FROM {table} WHERE cid_number = $1 AND province_code <> $2"
            ))
        }
        pub const PARSE_GOVERNANCE_CHANGES_CREATE: &str = "CREATE";
        pub const INSERT_LEGAL_REPRESENTATIVE_PHOTO_DELETE: &str = "DELETE FROM photo
                 WHERE institution_cid IS NULL AND created_at < now() - interval '24 hours'";
        pub const INSERT_LEGAL_REPRESENTATIVE_PHOTO_INSERT: &str = "INSERT INTO photo
                 (file_path, file_name, mime_type, file_data, uploader_account) VALUES ($1,$2,$3,$4,$5)";
        pub const READ_LEGAL_REPRESENTATIVE_PHOTO_SELECT: &str =
            "SELECT mime_type, file_data, uploader_account, institution_cid
                 FROM photo WHERE file_path = $1
                   AND (institution_cid IS NOT NULL OR created_at >= now() - interval '24 hours')";
        pub const SAVE_INSTITUTION_WITH_PHOTO_SELECT: &str = "SELECT cid_number FROM subject WHERE province_code = $1 AND cid_number = $2 FOR UPDATE";
        pub const SAVE_INSTITUTION_WITH_PHOTO_SELECT_2: &str =
            "SELECT uploader_account, institution_cid
                 FROM photo WHERE file_path = $1
                   AND (institution_cid IS NOT NULL OR created_at >= now() - interval '24 hours')
                 FOR UPDATE";
        pub const SAVE_INSTITUTION_WITH_PHOTO_DELETE: &str =
            "DELETE FROM photo WHERE institution_cid = $1 AND file_path <> $2";
        pub const SAVE_INSTITUTION_WITH_PHOTO_UPDATE: &str =
            "UPDATE photo SET institution_cid = $1 WHERE file_path = $2";
        pub const CHECK_FULL_NAME_SELECT: &str = "SELECT EXISTS (
                        SELECT 1 FROM subject
                        WHERE record_kind = 'PUBLIC' AND full_name = $1
                          AND province_code = $2 AND city_code = $3
                     )";
        pub const APPLY_INSTITUTION_PROJECTION_CONN_SELECT: &str =
            "SELECT cid_number FROM subject WHERE cid_number=$1 FOR UPDATE";
        pub const REFRESH_BOUND_INSTITUTION_SELECT: &str =
            "SELECT genesis_hash,block_number FROM projection WHERE projection_key=$1";
        pub const REFRESH_BOUND_INSTITUTION_UPDATE: &str =
            "UPDATE government SET source_kind='CHAIN' WHERE cid_number=$1";
        pub const REFRESH_BOUND_INSTITUTION_UPDATE_2: &str = "UPDATE subject SET state_code='REVOKED',chain_status='REVOKED_ON_CHAIN',updated_at=now() WHERE cid_number=$1";
        pub const REFRESH_BOUND_INSTITUTION_INSERT: &str = "INSERT INTO account(cid_number,province_code,city_code,account_name,account_id,created_at) VALUES($1,$2,$3,$4,$5,now()) ON CONFLICT(province_code,cid_number,account_name) DO UPDATE SET account_id=EXCLUDED.account_id,city_code=EXCLUDED.city_code";
        pub const REFRESH_BOUND_INSTITUTION_DELETE: &str =
            "DELETE FROM account WHERE cid_number=$1 AND NOT(account_name=ANY($2))";
        pub const REFRESH_BOUND_INSTITUTION_INSERT_2: &str = "INSERT INTO projection(projection_key,genesis_hash,block_hash,block_number,item_count,account_count,state_code,synced_at) VALUES($1,$2,$3,$4,$5,$6,'OK',now()) ON CONFLICT(projection_key) DO UPDATE SET genesis_hash=EXCLUDED.genesis_hash,block_hash=EXCLUDED.block_hash,block_number=EXCLUDED.block_number,item_count=EXCLUDED.item_count,account_count=EXCLUDED.account_count,state_code='OK',synced_at=now()";
        pub const FIND_GOVERNANCE_CITIZEN_BY_CID_SELECT: &str =
            "SELECT cid_number, family_name, given_name, account_id
                 FROM citizen WHERE cid_number = $1 ORDER BY created_at DESC LIMIT 1";
        pub const FULL_NAME_EXISTS_SELECT: &str = "SELECT EXISTS (
                        SELECT 1 FROM subject
                        WHERE record_kind IN ('PUBLIC', 'PRIVATE')
                          AND full_name = $1
                          AND ($2::text IS NULL OR province_code = $2)
                          AND ($3::text IS NULL OR city_code = $3)
                          AND ($4::text IS NULL OR cid_number <> $4)
                     )";
        pub const UPDATE_INSTITUTION_PARENT_SELECT: &str = "SELECT cid_number FROM subject
                 WHERE province_code = $1 AND cid_number = $2
                   AND record_kind IN ('PUBLIC', 'PRIVATE') AND institution_code = $3
                   AND profit_kind = $4 AND city_code = $5
                   AND COALESCE(town_code, '') = $6
                   AND parent_cid IS NOT DISTINCT FROM $7 AND state_code = $8
                 FOR UPDATE";
        pub const UPDATE_INSTITUTION_PARENT_UPDATE: &str =
            "UPDATE subject SET parent_cid = $1, updated_at = now()
                     WHERE province_code = $2 AND cid_number = $3";
        pub const CHAIN_PUBLIC_INSTITUTION_CID_BY_CODE_SELECT: &str = "SELECT cid_number
                     FROM government
                     WHERE source_kind = 'CHAIN'
                       AND institution_code = $1
                     ORDER BY cid_number ASC
                     LIMIT 2";
        pub const GET_INSTITUTION_WITH_ACCOUNTS_CONN_SELECT: &str = "SELECT s.cid_number, s.subject_kind,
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
	                     LIMIT 1";
        pub const GET_INSTITUTION_WITH_ACCOUNTS_CONN_SELECT_2: &str =
            "SELECT cid_number, account_name, account_id, created_at
                     FROM account
                     WHERE cid_number = $1
                     ORDER BY account_name ASC";
        pub const SEARCH_LEGAL_REPRESENTATIVE_CITIZENS_IN_SCOPE_SELECT: &str = "SELECT cid_number
                     FROM citizen
                     WHERE citizen_status = 'NORMAL'
                       AND ($1::text IS NULL OR province_code = $1)
                       AND ($2::text IS NULL OR city_code = $2)
                       AND cid_number ILIKE '%' || $3 || '%'
                     ORDER BY cid_number ASC
                     LIMIT $4";
        pub const PERSIST_REGISTERED_INSTITUTION_UPDATE: &str =
            "UPDATE subject SET registrar_cid = $3 WHERE province_code = $1 AND cid_number = $2";
        pub const PERSIST_REGISTERED_INSTITUTION_INSERT: &str = "INSERT INTO account (cid_number, province_code, city_code, account_name, account_id, created_at)
                 VALUES ($1, $2, $3, $4, $5, $6)
                 ON CONFLICT (province_code, cid_number, account_name) DO UPDATE SET account_id = EXCLUDED.account_id";
        pub const UPSERT_TARGET_SUBJECT_ROWS_INSERT: &str = "INSERT INTO subject (cid_number, record_kind, full_name, short_name, subject_kind, profit_kind, province_code, city_code, town_code, institution_code, education_type, private_type, partnership_kind, legal_personality, parent_cid, family_name, given_name, representative_cid, representative_account, creator_account, created_at, state_code, chain_status, full_name_zh, short_name_zh, full_name_en, short_name_en, updated_at) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17, $18, $19, $20, $21, $22, $23, $24, $25, $26, $27, now()) ON CONFLICT(province_code,cid_number) DO UPDATE SET record_kind=EXCLUDED.record_kind, full_name=EXCLUDED.full_name, short_name=EXCLUDED.short_name, subject_kind=EXCLUDED.subject_kind, profit_kind=EXCLUDED.profit_kind, city_code=EXCLUDED.city_code, town_code=EXCLUDED.town_code, institution_code=EXCLUDED.institution_code, education_type=EXCLUDED.education_type, private_type=EXCLUDED.private_type, partnership_kind=EXCLUDED.partnership_kind, legal_personality=EXCLUDED.legal_personality, parent_cid=EXCLUDED.parent_cid, family_name=EXCLUDED.family_name, given_name=EXCLUDED.given_name, representative_cid=EXCLUDED.representative_cid, representative_account=EXCLUDED.representative_account, creator_account=EXCLUDED.creator_account, state_code=EXCLUDED.state_code, chain_status=EXCLUDED.chain_status, full_name_zh=EXCLUDED.full_name_zh, short_name_zh=EXCLUDED.short_name_zh, full_name_en=EXCLUDED.full_name_en, short_name_en=EXCLUDED.short_name_en, updated_at=now()";
        pub const UPSERT_TARGET_SUBJECT_ROWS_DELETE: &str =
            "DELETE FROM government WHERE cid_number = $1";
        pub const UPSERT_TARGET_SUBJECT_ROWS_INSERT_2: &str = "INSERT INTO government (
                    cid_number, province_code, city_code, town_code, institution_code, source_kind
                 ) VALUES ($1, $2, $3, $4, $5, 'MANUAL')
                 ON CONFLICT (province_code, cid_number) DO UPDATE SET
                    city_code = EXCLUDED.city_code,
                    town_code = EXCLUDED.town_code,
                    institution_code = EXCLUDED.institution_code";
        pub const PURGE_LEGACY_CID_ROWS_SELECT: &str =
            "SELECT cid_number, record_kind FROM identity";
        pub const PURGE_LEGACY_CID_ROWS_SELECT_2: &str =
            "SELECT DISTINCT cid_number, record_kind FROM subject";
        pub const SCAN_ORPHAN_INSTITUTIONS_SELECT: &str =
            "SELECT province_code, cid_number, record_kind,
                            COALESCE(city_code, ''), COALESCE(town_code, ''),
                            ''::text AS town_name, COALESCE(subject_kind, ''),
                            COALESCE(institution_code, '')
                     FROM subject
                     WHERE town_code IS NOT NULL AND town_code <> ''";
        pub const DELETE_ORPHAN_INSTITUTIONS_BY_PROVINCE_DELETE: &str =
            "DELETE FROM account WHERE province_code = $1 AND cid_number = ANY($2)";
        pub const DELETE_ORPHAN_INSTITUTIONS_BY_PROVINCE_DELETE_2: &str =
            "DELETE FROM attachment WHERE province_code = $1 AND cid_number = ANY($2)";
        pub const DELETE_ORPHAN_INSTITUTIONS_BY_PROVINCE_DELETE_3: &str =
            "DELETE FROM audit WHERE province_code = $1 AND target_cid = ANY($2)";
        pub const DELETE_ORPHAN_INSTITUTIONS_BY_PROVINCE_DELETE_4: &str =
            "DELETE FROM government WHERE province_code = $1 AND cid_number = ANY($2)";
        pub const DELETE_ORPHAN_INSTITUTIONS_BY_PROVINCE_DELETE_5: &str =
            "DELETE FROM identity WHERE cid_number = ANY($1)";
        pub const DELETE_ORPHAN_INSTITUTIONS_BY_PROVINCE_DELETE_6: &str =
            "DELETE FROM subject WHERE province_code = $1 AND cid_number = ANY($2)";
        pub const LIST_OFFICIAL_INSTITUTIONS_SCOPE_SELECT: &str = "SELECT s.cid_number, s.subject_kind,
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
	                             LIMIT $4 OFFSET $5";
        pub const UPSERT_TARGET_ID_ROW_SELECT: &str =
            "SELECT record_kind FROM identity WHERE cid_number = $1";
        pub const UPSERT_TARGET_ID_ROW_UPDATE: &str =
            "UPDATE identity SET province_code = $2, city_code = $3 WHERE cid_number = $1";
        pub const UPSERT_TARGET_ID_ROW_INSERT: &str =
            "INSERT INTO identity (cid_number, record_kind, province_code, city_code)
                 VALUES ($1, $2, $3, $4)";
    }
    pub mod transactions {
        pub const COMMIT_PROJECTION_UPDATE: &str = "UPDATE signing SET consumed_at=now() WHERE request_id=$1 AND consumed_at IS NULL AND context_json->>'finalized_tx_hash'=$2";
        pub const RECOVER_CHAIN_SESSIONS_ONCE_SELECT: &str = "SELECT request_id FROM signing WHERE sign_purpose=ANY($1) AND consumed_at IS NULL AND (context_json ? 'submitted_tx_hash' OR context_json ? 'finalized_tx_hash') ORDER BY checked_at NULLS FIRST,created_at LIMIT 32";
        pub const INSERT_CHAIN_SIGN_SESSION_INSERT: &str = "INSERT INTO signing
                    (request_id, sign_purpose, account_id, call_data, nonce_value, signing_hash,
                     context_json, expires_at)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8)";
        pub const FIND_CHAIN_SIGN_SESSION_SELECT: &str =
            "SELECT request_id, sign_purpose, account_id, call_data, nonce_value, signing_hash,
                            context_json, expires_at, consumed_at
                     FROM signing WHERE request_id = $1";
        pub const DELETE_CHAIN_SIGN_SESSION_DELETE: &str =
            "DELETE FROM signing WHERE request_id = $1";
        pub const PROMOTE_CHAIN_SIGN_SESSION_UPDATE: &str = "UPDATE signing
                 SET sign_purpose = $2, call_data = $3, nonce_value = $4, signing_hash = $5, context_json = $6 || jsonb_build_object(
                     'origin_binding_id',context_json->'origin_binding_id',
                     'origin_institution_cid',context_json->'origin_institution_cid',
                     'origin_institution_code',context_json->'origin_institution_code')
                 WHERE request_id = $1 AND consumed_at IS NULL";
        pub const ACQUIRE_UPDATE: &str = "UPDATE signing SET processing_token=$2,processing_until=now()+interval '90 seconds',checked_at=now() WHERE request_id=$1 AND consumed_at IS NULL AND (processing_until IS NULL OR processing_until<now())";
        pub const ACQUIRE_UPDATE_2: &str = "UPDATE signing SET processing_until=now()+interval '90 seconds' WHERE request_id=$1 AND processing_token=$2 AND consumed_at IS NULL AND processing_until>now()";
        pub const UPDATE_CONTEXT_UPDATE: &str = "UPDATE signing SET context_json=$3 || jsonb_build_object('origin_binding_id',context_json->'origin_binding_id','origin_institution_cid',context_json->'origin_institution_cid','origin_institution_code',context_json->'origin_institution_code') WHERE request_id=$1 AND processing_token=$2 AND processing_until>now() AND consumed_at IS NULL";
        pub const VERIFY_CONN_SELECT: &str = "SELECT request_id FROM signing WHERE request_id=$1 AND processing_token=$2 AND processing_until>now() AND consumed_at IS NULL FOR UPDATE";
        pub const DROP_UPDATE: &str = "UPDATE signing SET processing_token=NULL,processing_until=NULL WHERE request_id=$1 AND processing_token=$2";
    }
    pub mod citizens {
        pub const FIND_CITIZEN_BY_ACCOUNT_ID_SELECT: &str =
            "SELECT COALESCE(row_id, 0), cid_number, passport_no, family_name,
                            given_name, citizen_sex, birth_date, account_id,
                            binding_block,
                            binding_hash, citizen_status, voting_eligible,
                            valid_from, valid_until, status_at,
                            province_code, city_code, town_code,
                            birth_province, birth_city, birth_town,
                            archive_hash, tx_hash, block_number, onchain_at,
                            creator_account, created_at, updater_account, updated_at
                     FROM citizen
                     WHERE account_id = $1
                     ORDER BY created_at DESC
                     LIMIT 1";
        pub const UPSERT_TARGET_CITIZEN_ROWS_SELECT: &str =
            "SELECT row_id FROM citizen WHERE cid_number=$1 LIMIT 1";
        pub const UPSERT_TARGET_CITIZEN_ROWS_INSERT: &str = "INSERT INTO subject (
                cid_number, record_kind, province_code, city_code, state_code, created_at, updated_at
             ) VALUES ($1, 'CITIZEN', $2, $3, $4, $5, now())
             ON CONFLICT (province_code, cid_number) DO UPDATE SET
                city_code = EXCLUDED.city_code,
                state_code = EXCLUDED.state_code,
                updated_at = now()";
        pub const UPSERT_TARGET_CITIZEN_ROWS_INSERT_2: &str = "INSERT INTO citizen (
                cid_number, passport_no, family_name, given_name,
                citizen_sex, birth_date, province_code, city_code, row_id,
                account_id, binding_block,
                binding_hash, citizen_status, voting_eligible, valid_from,
                valid_until, status_at, town_code, birth_province, birth_city,
                birth_town, archive_hash, tx_hash, block_number, onchain_at,
                creator_account, created_at, updater_account, updated_at
             ) VALUES (
                $1, $2, $3, $4, $5, $6, $7, $8, $9, $10,
                $11, $12, $13, $14, $15, $16, $17, $18, $19,
                $20, $21, $22, $23, $24, $25, $26, $27, $28, $29
             )
             ON CONFLICT (province_code, cid_number) DO UPDATE SET
                passport_no = EXCLUDED.passport_no,
                family_name = EXCLUDED.family_name,
                given_name = EXCLUDED.given_name,
                citizen_sex = EXCLUDED.citizen_sex,
                birth_date = EXCLUDED.birth_date,
                city_code = EXCLUDED.city_code,
                row_id = EXCLUDED.row_id,
                account_id = EXCLUDED.account_id,
                binding_block = EXCLUDED.binding_block,
                binding_hash = EXCLUDED.binding_hash,
                citizen_status = EXCLUDED.citizen_status,
                voting_eligible = EXCLUDED.voting_eligible,
                valid_from = EXCLUDED.valid_from,
                valid_until = EXCLUDED.valid_until,
                status_at = EXCLUDED.status_at,
                town_code = EXCLUDED.town_code,
                birth_province = EXCLUDED.birth_province,
                birth_city = EXCLUDED.birth_city,
                birth_town = EXCLUDED.birth_town,
                archive_hash = EXCLUDED.archive_hash,
                tx_hash = EXCLUDED.tx_hash,
                block_number = EXCLUDED.block_number,
                onchain_at = EXCLUDED.onchain_at,
                updater_account = EXCLUDED.updater_account,
                updated_at = EXCLUDED.updated_at
             WHERE citizen.binding_block IS NULL OR citizen.binding_block < EXCLUDED.binding_block
                OR (
                    citizen.binding_block IS NOT DISTINCT FROM EXCLUDED.binding_block
                    AND citizen.binding_hash IS NOT DISTINCT FROM EXCLUDED.binding_hash
                    AND citizen.account_id IS NOT DISTINCT FROM EXCLUDED.account_id
                )";
        pub const UPSERT_TARGET_CITIZEN_ROWS_INSERT_3: &str =
            "INSERT INTO passport (passport_no, cid_number, province_code, city_code, created_at)
                 VALUES ($1, $2, $3, $4, $5)
                 ON CONFLICT (passport_no) DO UPDATE SET
                    cid_number = EXCLUDED.cid_number,
                    province_code = EXCLUDED.province_code,
                    city_code = EXCLUDED.city_code";
        pub const LOCK_CITIZEN_CONN_SELECT: &str =
            "SELECT pg_advisory_xact_lock(hashtextextended($1, 0))";
        pub const ALLOCATE_CITIZEN_ID_CONN_SELECT: &str =
            "SELECT last_value FROM sequence WHERE seq_key='citizen_id'";
        pub const ALLOCATE_CITIZEN_ID_CONN_INSERT: &str = "INSERT INTO sequence(seq_key,last_value) SELECT 'citizen_id', COALESCE(MAX(row_id),0) FROM citizen ON CONFLICT (seq_key) DO NOTHING";
        pub const ALLOCATE_CITIZEN_ID_CONN_UPDATE: &str = "UPDATE sequence SET last_value=last_value+1 WHERE seq_key='citizen_id' AND last_value>=0 AND last_value<9223372036854775807 RETURNING last_value";
        pub const LIST_CITIZENS_PAGE_SELECT: &str =
            "SELECT COALESCE(c.row_id, 0), c.cid_number, c.passport_no, c.family_name,
                                    c.given_name, c.citizen_sex, c.birth_date,
                                    c.account_id,
                                    c.binding_block,
                                    c.binding_hash,
                                    c.citizen_status, c.voting_eligible,
                                    c.valid_from, c.valid_until, c.status_at,
                                    c.province_code, c.city_code, c.town_code,
                                    c.birth_province, c.birth_city, c.birth_town,
                                    c.archive_hash, c.tx_hash, c.block_number, c.onchain_at,
                                    c.creator_account, c.created_at, c.updater_account, c.updated_at
                             FROM citizen c
                             JOIN subject s
                               ON s.province_code = c.province_code
                              AND s.cid_number = c.cid_number
                              AND s.record_kind = 'CITIZEN'
                             WHERE ($1::text[] IS NULL OR c.province_code = ANY($1))
                               AND ($2::text IS NULL OR c.city_code = $2)
                               AND ($7::text IS NULL OR c.town_code = $7)
                               AND ($3::text = '' OR c.cid_number = $3)
                               AND (
                                    $4::timestamptz IS NULL
                                    OR c.created_at < $4
                                    OR (c.created_at = $4 AND COALESCE(c.row_id, 0) < $5)
                               )
                             ORDER BY c.created_at DESC, COALESCE(c.row_id, 0) DESC
                             LIMIT $6";
        pub const INSERT_CITIZEN_ONCHAIN_OPERATION_DELETE: &str =
            "DELETE FROM operation WHERE expires_at <= now()";
        pub const INSERT_CITIZEN_ONCHAIN_OPERATION_INSERT: &str = "INSERT INTO operation
                 (operation_id, registrar_account, institution_code, actor_role, cid_number,
                  citizen_account, identity_level, payload_hex,
                  identity_version, expires_at)
                 VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10)";
        pub const FIND_CITIZEN_ONCHAIN_OPERATION_SELECT: &str =
            "SELECT operation_id, registrar_account, institution_code, actor_role,
                        cid_number, citizen_account, identity_level, payload_hex,
                        identity_version, expires_at
                 FROM operation
                 WHERE operation_id = $1 AND signed_at IS NULL AND expires_at > now()";
        pub const CONSUME_CITIZEN_ONCHAIN_OPERATION_UPDATE: &str =
            "UPDATE operation SET signed_at = now()
             WHERE operation_id = $1 AND signed_at IS NULL AND expires_at > now()";
        pub const FIND_CITIZEN_BY_CID_CONN_SELECT: &str =
            "SELECT COALESCE(row_id, 0), cid_number, passport_no, family_name,
                            given_name, citizen_sex, birth_date, account_id,
                            binding_block,
                            binding_hash, citizen_status, voting_eligible,
                            valid_from, valid_until, status_at,
                            province_code, city_code, town_code,
                            birth_province, birth_city, birth_town,
                            archive_hash, tx_hash, block_number, onchain_at,
                            creator_account, created_at, updater_account, updated_at
                     FROM citizen
                     WHERE cid_number = $1
                     ORDER BY created_at DESC
                     LIMIT 1";
        pub const APP_VOTERS_COUNT_SELECT: &str = "SELECT COUNT(*)::BIGINT
                 FROM citizen
                 WHERE citizen_status = 'NORMAL'
                   AND voting_eligible = true";
        pub const PUBLIC_IDENTITY_SEARCH_SELECT: &str = "SELECT cid_number, account_id
                     FROM citizen
                     WHERE (
                            ($1::text <> '' AND cid_number = $1)
                            OR ($2::text <> '' AND account_id = $2)
                       )
                     ORDER BY created_at DESC
                     LIMIT 1";
        pub const MARK_CITIZEN_REVOKED_CONN_UPDATE: &str = "UPDATE citizen
                 SET account_id=NULL,citizen_status='REVOKED',binding_block=$2,binding_hash=$3,
                     status_at=extract(epoch from now())::bigint,tx_hash=$4,onchain_at=now(),
                     updater_account=$5,updated_at=now()
                 WHERE cid_number=$1 AND (binding_block IS NULL OR binding_block<$2
                     OR (binding_block=$2 AND binding_hash=$3 AND account_id IS NULL
                         AND citizen_status='REVOKED'))";
        pub const CONFIRM_CITIZEN_IDENTITY_ONCHAIN_CONN_UPDATE: &str = "UPDATE citizen
                 SET account_id=$2,binding_block=$3,binding_hash=$4,tx_hash=$5,
                     block_number=$3,onchain_at=now(),updater_account=$6,updated_at=now()
                 WHERE cid_number=$1 AND (binding_block IS NULL OR binding_block<$3
                     OR (binding_block=$3 AND binding_hash=$4 AND account_id=$2))";
        pub const PASSPORT_NO_EXISTS_SELECT: &str =
            "SELECT EXISTS(SELECT 1 FROM passport WHERE passport_no = $1)
             OR EXISTS(SELECT 1 FROM citizen WHERE passport_no = $1)";
        pub const ALLOCATE_SEQUENCE_INSERT: &str = "INSERT INTO sequence (seq_key, last_value)
             VALUES ($1, 1)
             ON CONFLICT (seq_key) DO UPDATE SET last_value = sequence.last_value + 1
             RETURNING last_value";
        pub const CLAIM_RECYCLED_PASSPORT_NO_SELECT: &str = "SELECT pool_id, passport_no
             FROM recycle
             WHERE used_at IS NULL
             ORDER BY released_at, pool_id
             LIMIT 1
             FOR UPDATE SKIP LOCKED";
        pub const CLAIM_RECYCLED_PASSPORT_NO_UPDATE: &str = "UPDATE recycle
             SET used_at = now(), used_cid = $1
             WHERE pool_id = $2 AND used_at IS NULL";
    }
    pub mod registry_documents {
        pub const LIST_CITIZEN_DOCUMENTS_SELECT: &str =
            "SELECT row_id, cid_number, file_name, document_type, file_size, file_hash,
                            uploader_account, uploaded_at
                     FROM document
                     WHERE province_code = $1 AND cid_number = $2
                     ORDER BY uploaded_at DESC, row_id DESC";
        pub const INSERT_CITIZEN_DOCUMENT_INSERT: &str = "INSERT INTO document (
                        cid_number, province_code, city_code, file_name, document_type,
                        file_size, file_path, file_hash, uploader_account, uploaded_at
                     ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)
                     RETURNING row_id";
        pub const GET_CITIZEN_DOCUMENT_SELECT: &str =
            "SELECT row_id, cid_number, file_name, document_type, file_size, file_path,
                            file_hash, uploader_account, uploaded_at
                     FROM document
                     WHERE province_code = $1 AND cid_number = $2 AND row_id = $3";
        pub const DELETE_CITIZEN_DOCUMENT_DELETE: &str =
            "DELETE FROM document WHERE province_code = $1 AND cid_number = $2 AND row_id = $3";
        pub const CITIZEN_PHOTO_ROUND_TRIP_INSERT: &str =
            "INSERT INTO session(token_hash,payload_json) VALUES($1,$2)";
        pub const CITIZEN_PHOTO_ROUND_TRIP_INSERT_2: &str = "INSERT INTO assertion(assertion_id,person_cid,wallet_epoch,account_id,institution_cid,expires_at)
                         VALUES($1,$2,'1',$3,$4,$5)";
        pub const CITIZEN_PHOTO_ROUND_TRIP_INSERT_3: &str = "INSERT INTO citizen(cid_number,province_code,city_code,citizen_status,voting_eligible,creator_account)
                     VALUES($1,'GD','001','ACTIVE',false,$2)";
        pub const CITIZEN_PHOTO_ROUND_TRIP_ALTER: &str =
            "ALTER TABLE document ADD CONSTRAINT fixture_reject_upload CHECK(file_size=0)";
    }
    pub mod projection {
        pub const READ_PROJECTION_CURSOR_CONN_SELECT: &str = "SELECT block_number,block_hash FROM projection WHERE projection_key=$1 AND genesis_hash=$2 AND state_code='OK'";
        pub const PREPARE_PROJECTION_SNAPSHOT_SELECT: &str =
            "SELECT cid_number FROM citizen WHERE province_code=$1 AND city_code=$2";
        pub const COMMIT_PROJECTION_BATCH_INSERT: &str = "INSERT INTO projection(projection_key,genesis_hash,block_hash,block_number,item_count,account_count,state_code,synced_at) VALUES($1,$2,$3,$4,$5,0,'OK',now()) ON CONFLICT(projection_key) DO UPDATE SET genesis_hash=EXCLUDED.genesis_hash,block_hash=EXCLUDED.block_hash,block_number=EXCLUDED.block_number,item_count=EXCLUDED.item_count,state_code='OK',synced_at=now()";
        pub const CITIZEN_EXISTS_SELECT: &str =
            "SELECT 1 FROM citizen WHERE province_code = $1 AND cid_number = $2";
        pub const INSTITUTION_EXISTS_SELECT: &str = "SELECT 1 FROM identity WHERE cid_number = $1";
        pub const QUEUE_REAL_NAME_INSERT: &str =
            "INSERT INTO realname (genesis_hash,cid_number,block_number,block_hash)
         VALUES ($1,$2,$3,$4)
         ON CONFLICT (genesis_hash,cid_number) DO UPDATE
         SET block_number=EXCLUDED.block_number,block_hash=EXCLUDED.block_hash,retry_at=now()
         WHERE realname.block_number < EXCLUDED.block_number";
        pub const SEND_REAL_NAME_WITH: &str = "WITH due AS (
                SELECT genesis_hash,cid_number FROM realname WHERE retry_at<=now()
                ORDER BY retry_at,block_number LIMIT 1 FOR UPDATE SKIP LOCKED
             )
             UPDATE realname r SET retry_at=now()+interval '1 minute' FROM due
             WHERE r.genesis_hash=due.genesis_hash AND r.cid_number=due.cid_number
             RETURNING r.genesis_hash,r.cid_number,r.block_number,r.block_hash";
        pub const SEND_REAL_NAME_DELETE: &str =
            "DELETE FROM realname WHERE genesis_hash=$1 AND cid_number=$2
             AND block_number=$3 AND block_hash=$4";
    }
    pub mod projects {
        pub const LIST_SELECT: &str = "SELECT project_id,project_name,amount_fen,payment_mode,revision_no FROM payproject WHERE chain_genesis=$1 AND owner_cid=$2 ORDER BY project_name,project_id";
        pub const SAVE_UPDATE: &str = "UPDATE payproject SET project_name=$4,amount_fen=$5,payment_mode=$6,revision_no=revision_no+1 WHERE chain_genesis=$1 AND owner_cid=$2 AND project_id=$3 AND revision_no=$7 RETURNING project_id,project_name,amount_fen,payment_mode,revision_no";
        pub const SAVE_INSERT: &str = "INSERT INTO payproject(chain_genesis,owner_cid,project_id,project_name,amount_fen,payment_mode,revision_no) VALUES($1,$2,$3,$4,$5,$6,1) RETURNING project_id,project_name,amount_fen,payment_mode,revision_no";
        pub const REQUEST_SELECT: &str = "SELECT project_id,project_name,amount_fen,payment_mode,revision_no FROM payproject WHERE chain_genesis=$1 AND owner_cid=$2 AND project_id=$3";
    }
    pub mod receipts {
        pub const CHECKPOINT_SELECT: &str =
            "SELECT block_height,block_hash,index_version FROM paycursor WHERE chain_genesis=$1";
        pub const INDEXED_OWNER_SELECT: &str = "SELECT DISTINCT owner_cid FROM payreceipt WHERE chain_genesis=$1 AND payment_id=$2 AND recipient_account=$3 AND block_height<$4 LIMIT 2";
        pub const RECORD_BLOCK_SELECT: &str =
            "SELECT pg_advisory_xact_lock(hashtextextended($1, 0))";
        pub const RECORD_BLOCK_SELECT_2: &str =
            "SELECT block_height,index_version FROM paycursor WHERE chain_genesis=$1";
        pub const RECORD_BLOCK_INSERT: &str = "INSERT INTO payreceipt(chain_genesis,owner_cid,payment_id,period_index,recipient_account,block_height,block_hash,receipt_data) VALUES($1,$2,$3,($4::text)::numeric,$5,$6,$7,$8) ON CONFLICT (chain_genesis,owner_cid,payment_id,period_index,block_height) DO UPDATE SET receipt_data=EXCLUDED.receipt_data";
        pub const RECORD_BLOCK_INSERT_2: &str = "INSERT INTO paycursor(chain_genesis,block_height,block_hash,index_version) VALUES($1,$2,$3,$4)
                    ON CONFLICT (chain_genesis) DO UPDATE SET block_height=EXCLUDED.block_height,
                    block_hash=EXCLUDED.block_hash, index_version=EXCLUDED.index_version";
        pub const LIST_SELECT: &str = "SELECT receipt_data,block_height,payment_id,period_index::text FROM (
                SELECT DISTINCT ON (payment_id,period_index) receipt_data,block_height,payment_id,period_index
                FROM payreceipt WHERE chain_genesis=$1 AND owner_cid=$2 AND block_height <= $3
                    AND ($7::text IS NULL OR recipient_account = $7)
                ORDER BY payment_id,period_index,block_height DESC
            ) AS latest
            WHERE ($4::bigint IS NULL OR (block_height,payment_id,period_index) < ($4,$5,($6::text)::numeric))
            AND ($8::text = '' OR strpos(payment_id, $8) > 0
                OR strpos(COALESCE(receipt_data->>'payer', ''), $8) > 0)
            ORDER BY block_height DESC,payment_id DESC,period_index DESC LIMIT $9";
    }
    pub mod laws {
        pub const RESOLVE_INSTITUTION_CID_NUMBER_SELECT: &str = "SELECT cid_number FROM subject \
                     WHERE institution_code = $1 AND province_code = $2 AND city_code = $3 \
                     ORDER BY cid_number LIMIT 2";
    }
}
