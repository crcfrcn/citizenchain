//! 管理PostgreSQL连接池、短事务及最终结构的初始化和核验。 / Manage the initialization and verification of PostgreSQL connection pools, short transactions and final structures.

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
        let db_url = database_url.to_string();
        let pool_size = std::env::var("ONCHINA_PG_POOL_SIZE")
            .ok()
            .and_then(|value| value.parse::<usize>().ok())
            .filter(|value| *value > 0)
            .unwrap_or(4);
        let handle = thread::spawn(move || {
            let mut bootstrap = postgres::Client::connect(db_url.as_str(), postgres::NoTls)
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
                    postgres::Client::connect(db_url.as_str(), postgres::NoTls).map_err(|err| {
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
            next_client_idx: Arc::new(AtomicUsize::new(0)),
        })
    }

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
        let clients = Arc::clone(&self.clients);
        thread::scope(|scope| {
            let handle = scope.spawn(|| {
                let mut client = clients[index]
                    .lock()
                    .map_err(|_| "postgres client lock poisoned".to_string())?;
                op(&mut client)
            });
            match handle.join() {
                Ok(result) => result,
                Err(_) => Err("postgres worker thread panicked".to_string()),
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
            {
                return Ok(Some(target.version));
            }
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

        for province in crate::codes::china::provinces() {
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
include!("../tests/database_support.rs");

#[cfg(test)]
#[path = "../tests/database_schema_tests.rs"]
mod schema_tests;
