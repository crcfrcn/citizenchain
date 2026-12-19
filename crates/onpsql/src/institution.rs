//! 节点共享 PostgreSQL 实例与按机构 CID 选择业务库。

use crate::db::{Pool, embedded};
use postgres::{Config, NoTls};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex},
};

const DATABASE_PREFIX: &str = "onpsql_";

/// 节点拥有的内嵌实例。宿主和模块退出只释放各自的数据库连接。
pub struct Cluster {
    config: embedded::Config,
    owned: bool,
}

impl Cluster {
    pub fn start(config: embedded::Config) -> Result<Self, String> {
        let owned = embedded::ensure_started(&config)?;
        Ok(Self { config, owned })
    }

    pub fn control_url(&self) -> String {
        self.config.control()
    }
}

impl Drop for Cluster {
    fn drop(&mut self) {
        if self.owned {
            embedded::stop(&self.config);
        }
    }
}

/// 应用站点仅使用所属机构数据库及自己的 schema。
#[derive(Clone, Copy)]
pub enum Application {
    Food,
    Hotel,
    Ticket,
    Tour,
    Factory,
}

impl Application {
    pub fn schema(self) -> &'static str {
        match self {
            Self::Food => "module_ury",
            Self::Hotel => "module_kamra",
            Self::Ticket => "module_hi_events",
            Self::Tour => "module_voyant",
            Self::Factory => "module_factory",
        }
    }

    fn role(self) -> &'static str {
        match self {
            Self::Food => "food",
            Self::Hotel => "hotel",
            Self::Ticket => "ticket",
            Self::Tour => "tour",
            Self::Factory => "factory",
        }
    }
}

pub struct ApplicationDatabase {
    pub host: String,
    pub port: u16,
    pub name: String,
    pub role: String,
}

/// 按应用和创世链隔离登记与登录状态。机构业务库仍按已核实 CID 选择。
pub struct ApplicationStore<'a> {
    db: &'a Pool,
    module: &'a str,
    chain: String,
}

impl ApplicationStore<'_> {
    pub fn initialize(&self) -> Result<(), String> {
        self.db.with_client(|db| {
            db.batch_execute(
                "CREATE SCHEMA IF NOT EXISTS onapp;
             CREATE TABLE IF NOT EXISTS onapp.challenge (
                request_id TEXT PRIMARY KEY, module_id TEXT NOT NULL, flow_id TEXT NOT NULL,
                chain_hash TEXT NOT NULL, institution_cid TEXT NOT NULL, account_id TEXT NOT NULL,
                expires_at BIGINT NOT NULL
             );
             CREATE TABLE IF NOT EXISTS onapp.session (
                token_hash TEXT PRIMARY KEY, module_id TEXT NOT NULL, chain_hash TEXT NOT NULL,
                institution_cid TEXT NOT NULL, account_id TEXT NOT NULL, expires_at BIGINT NOT NULL
             );
             CREATE TABLE IF NOT EXISTS onapp.registration (
                request_id TEXT PRIMARY KEY, module_id TEXT NOT NULL, flow_id TEXT NOT NULL,
                chain_hash TEXT NOT NULL, nonce_value BIGINT NOT NULL, signing_hash TEXT NOT NULL,
                expires_at BIGINT NOT NULL, state_data JSONB, attempt_data JSONB
             );
             CREATE TABLE IF NOT EXISTS onapp.proof (
                module_id TEXT NOT NULL, flow_id TEXT NOT NULL, chain_hash TEXT NOT NULL,
                person_cid TEXT NOT NULL, signed_name JSONB NOT NULL, expires_at BIGINT NOT NULL,
                PRIMARY KEY (module_id, flow_id, chain_hash, person_cid)
             );",
            )
            .map_err(|error| error.to_string())
        })
    }

    pub fn put_challenge(
        &self,
        id: &str,
        flow: &str,
        cid: &str,
        wallet: &str,
        now: i64,
        expiry: i64,
    ) -> Result<(), String> {
        self.db.with_client(|db| {
            let mut tx = db.transaction().map_err(|error| error.to_string())?;
            tx.execute(
                "DELETE FROM onapp.challenge WHERE expires_at <= $1",
                &[&now],
            )
            .map_err(|error| error.to_string())?;
            tx.execute(
                "INSERT INTO onapp.challenge VALUES($1,$2,$3,$4,$5,$6,$7)",
                &[
                    &id,
                    &self.module,
                    &flow,
                    &self.chain,
                    &cid,
                    &wallet,
                    &expiry,
                ],
            )
            .map_err(|error| error.to_string())?;
            tx.commit().map_err(|error| error.to_string())
        })
    }

    pub fn challenge(&self, id: &str, flow: &str) -> Result<(String, String, i64), String> {
        self.db.with_client(|db| {
            let row = db
                .query_opt(
                    "SELECT institution_cid,account_id,expires_at FROM onapp.challenge
                 WHERE request_id=$1 AND module_id=$2 AND flow_id=$3 AND chain_hash=$4",
                    &[&id, &self.module, &flow, &self.chain],
                )
                .map_err(|error| error.to_string())?
                .ok_or("登录请求不存在")?;
            Ok((row.get(0), row.get(1), row.get(2)))
        })
    }

    /// 删除与会话发放在一个事务中，两个并发请求只能有一个通过。
    pub fn redeem_challenge(
        &self,
        id: &str,
        flow: &str,
        digest: &str,
        now: i64,
        expires: i64,
    ) -> Result<(), String> {
        self.db.with_client(|db| {
            let mut tx = db.transaction().map_err(|error| error.to_string())?;
            let row = tx.query_opt(
                "DELETE FROM onapp.challenge WHERE request_id=$1 AND module_id=$2
                 AND flow_id=$3 AND chain_hash=$4 AND expires_at > $5 RETURNING institution_cid,account_id",
                &[&id, &self.module, &flow, &self.chain, &now],
            ).map_err(|error| error.to_string())?.ok_or("登录请求已过期或已使用")?;
            let cid: String = row.get(0);
            let wallet: String = row.get(1);
            tx.execute("DELETE FROM onapp.session WHERE expires_at <= $1", &[&now])
                .map_err(|error| error.to_string())?;
            tx.execute("INSERT INTO onapp.session VALUES($1,$2,$3,$4,$5,$6)",
                &[&digest, &self.module, &self.chain, &cid, &wallet, &expires])
                .map_err(|error| error.to_string())?;
            tx.commit().map_err(|error| error.to_string())
        })
    }

    pub fn session_cid(&self, digest: &str, now: i64) -> Result<Option<String>, String> {
        self.db.with_client(|db| {
            db.query_opt(
                "SELECT institution_cid FROM onapp.session
             WHERE token_hash=$1 AND module_id=$2 AND chain_hash=$3 AND expires_at>$4",
                &[&digest, &self.module, &self.chain, &now],
            )
            .map(|row| row.map(|row| row.get(0)))
            .map_err(|error| error.to_string())
        })
    }

    /// 配对授权需复核管理员当前任职，返回主机会话所验证的账户。
    pub fn session_actor(
        &self,
        digest: &str,
        now: i64,
    ) -> Result<Option<(String, String)>, String> {
        self.db.with_client(|db| {
            db.query_opt(
                "SELECT institution_cid,account_id FROM onapp.session
             WHERE token_hash=$1 AND module_id=$2 AND chain_hash=$3 AND expires_at>$4",
                &[&digest, &self.module, &self.chain, &now],
            )
            .map(|row| row.map(|value| (value.get(0), value.get(1))))
            .map_err(|error| error.to_string())
        })
    }

    pub fn remove_session(&self, digest: &str) -> Result<(), String> {
        self.db.with_client(|db| {
            db.execute(
                "DELETE FROM onapp.session WHERE token_hash=$1 AND module_id=$2 AND chain_hash=$3",
                &[&digest, &self.module, &self.chain],
            )
            .map(|_| ())
            .map_err(|error| error.to_string())
        })
    }

    pub fn put_name(
        &self,
        flow: &str,
        cid: &str,
        packet: &serde_json::Value,
        now: i64,
        expires: i64,
    ) -> Result<(), String> {
        self.db.with_client(|db| {
            let mut tx = db.transaction().map_err(|error| error.to_string())?;
            tx.execute("DELETE FROM onapp.proof WHERE expires_at <= $1", &[&now])
                .map_err(|error| error.to_string())?;
            tx.execute(
                "INSERT INTO onapp.proof VALUES($1,$2,$3,$4,$5,$6)
                 ON CONFLICT (module_id,flow_id,chain_hash,person_cid)
                 DO UPDATE SET signed_name=EXCLUDED.signed_name,expires_at=EXCLUDED.expires_at",
                &[&self.module, &flow, &self.chain, &cid, &packet, &expires],
            )
            .map_err(|error| error.to_string())?;
            tx.commit().map_err(|error| error.to_string())
        })
    }

    pub fn name(
        &self,
        flow: &str,
        cid: &str,
        now: i64,
    ) -> Result<Option<serde_json::Value>, String> {
        self.db.with_client(|db| db.query_opt(
                "SELECT signed_name FROM onapp.proof
             WHERE module_id=$1 AND flow_id=$2 AND chain_hash=$3 AND person_cid=$4 AND expires_at>$5",
            &[&self.module, &flow, &self.chain, &cid, &now],
        ).map(|row| row.map(|record| record.get(0))).map_err(|error| error.to_string()))
    }

    pub fn prepare_registration(
        &self,
        id: &str,
        flow: &str,
        nonce: u32,
        signing_hash: &str,
        expires: i64,
    ) -> Result<(), String> {
        self.db.with_client(|db| db.execute(
            "INSERT INTO onapp.registration(request_id,module_id,flow_id,chain_hash,nonce_value,signing_hash,expires_at)
             VALUES($1,$2,$3,$4,$5,$6,$7)",
            &[&id, &self.module, &flow, &self.chain, &i64::from(nonce), &signing_hash, &expires],
        ).map(|_| ()).map_err(|error| error.to_string()))
    }

    pub fn save_registration(
        &self,
        id: &str,
        flow: &str,
        state: &serde_json::Value,
    ) -> Result<(), String> {
        self.db.with_client(|db| {
            if db.execute("UPDATE onapp.registration SET state_data=$5
                WHERE request_id=$1 AND module_id=$2 AND flow_id=$3 AND chain_hash=$4 AND state_data IS NULL",
                &[&id, &self.module, &flow, &self.chain, &state],
            ).map_err(|error| error.to_string())? != 1 { return Err("登记请求不可保存".into()); }
            Ok(())
        })
    }

    pub fn registration(
        &self,
        id: &str,
        flow: &str,
    ) -> Result<Option<(serde_json::Value, Option<serde_json::Value>)>, String> {
        self.db.with_client(|db| db.query_opt(
            "SELECT state_data,attempt_data FROM onapp.registration
             WHERE request_id=$1 AND module_id=$2 AND flow_id=$3 AND chain_hash=$4 AND state_data IS NOT NULL",
            &[&id, &self.module, &flow, &self.chain],
        ).map(|row| row.map(|row| (row.get(0), row.get(1)))).map_err(|error| error.to_string()))
    }

    pub fn registration_signature(
        &self,
        id: &str,
        flow: &str,
    ) -> Result<(i64, String, i64), String> {
        self.db.with_client(|db| {
            db.query_one(
                "SELECT nonce_value,signing_hash,expires_at FROM onapp.registration
             WHERE request_id=$1 AND module_id=$2 AND flow_id=$3 AND chain_hash=$4",
                &[&id, &self.module, &flow, &self.chain],
            )
            .map(|row| (row.get(0), row.get(1), row.get(2)))
            .map_err(|error| error.to_string())
        })
    }

    pub fn begin_registration(
        &self,
        id: &str,
        flow: &str,
        attempt: &serde_json::Value,
    ) -> Result<bool, String> {
        self.db.with_client(|db| db.execute(
            "UPDATE onapp.registration SET attempt_data=$5
             WHERE request_id=$1 AND module_id=$2 AND flow_id=$3 AND chain_hash=$4 AND attempt_data IS NULL",
            &[&id, &self.module, &flow, &self.chain, &attempt],
        ).map(|count| count == 1).map_err(|error| error.to_string()))
    }

    pub fn reject_registration(
        &self,
        id: &str,
        flow: &str,
        hash: &serde_json::Value,
        reason: &str,
    ) -> Result<(), String> {
        self.db.with_client(|db| db.execute(
            "UPDATE onapp.registration SET attempt_data=jsonb_set(attempt_data,'{pool_rejection}',to_jsonb($6::text))
             WHERE request_id=$1 AND module_id=$2 AND flow_id=$3 AND chain_hash=$4 AND attempt_data->'hash'=$5",
            &[&id, &self.module, &flow, &self.chain, &hash, &reason],
        ).map(|_| ()).map_err(|error| error.to_string()))
    }
}

/// 节点级登录资料与各机构业务库共享同一实例，连接池以机构 CID 为键。
#[derive(Clone)]
pub struct Store {
    control: Pool,
    config: Config,
    institutions: Arc<Mutex<BTreeMap<String, Pool>>>,
    routed: bool,
}

tokio::task_local! {
    static INSTITUTION_SCOPE: (Arc<Mutex<BTreeMap<String, Pool>>>, Pool);
}

impl Store {
    pub fn open(url: &str, initialize: bool) -> Result<Self, String> {
        let config = url.parse::<Config>().map_err(|error| error.to_string())?;
        let store = Self::with_config(config, initialize, true)?;
        if initialize {
            store.control.with_client(migrate_database_names)?;
        }
        Ok(store)
    }

    fn with_config(config: Config, initialize: bool, routed: bool) -> Result<Self, String> {
        let control = Pool::connect(config.clone(), initialize)?;
        Ok(Self {
            control,
            config,
            institutions: Arc::new(Mutex::new(BTreeMap::new())),
            routed,
        })
    }

    #[doc(hidden)]
    pub fn isolated(config: Config) -> Result<Self, String> {
        Self::with_config(config, true, false)
    }

    #[doc(hidden)]
    pub fn empty() -> Self {
        Self {
            control: Pool::empty(),
            config: Config::new(),
            institutions: Arc::new(Mutex::new(BTreeMap::new())),
            routed: false,
        }
    }

    /// 请求级连接只对创建该请求作用域的数据库实例有效。
    #[track_caller]
    pub fn with_scoped_client<R: Send>(
        &self,
        fallback: &Pool,
        call: impl FnOnce(&mut postgres::Client) -> Result<R, String> + Send,
    ) -> Result<R, String> {
        let pool = INSTITUTION_SCOPE.try_with(|(instance, pool)| {
            Arc::ptr_eq(instance, &self.institutions).then(|| pool.clone())
        }).ok().flatten().unwrap_or_else(|| fallback.clone());
        pool.with_client(call)
    }

    /// 从已核验的机构 CID 选择数据库，连接选择贯穿整个请求。
    pub async fn scope<T>(&self, cid: &str, call: impl std::future::Future<Output = T>) -> Result<T, String> {
        let store = self.clone();
        let cid = cid.to_owned();
        let pool = tokio::task::spawn_blocking(move || store.institution(&cid))
            .await.map_err(|error| error.to_string())??;
        Ok(INSTITUTION_SCOPE.scope((self.institutions.clone(), pool), call).await)
    }

    pub fn control(&self) -> &Pool {
        &self.control
    }

    pub fn application<'a>(&'a self, module: &'a str, chain: String) -> ApplicationStore<'a> {
        ApplicationStore {
            db: &self.control,
            module,
            chain,
        }
    }

    pub fn is_routed(&self) -> bool {
        self.routed
    }

    /// 只存令牌摘要和 CID，实际授权记录始终留在所属机构库。
    pub fn bind_session(
        &self,
        hash: &str,
        cid: &str,
        deadline: chrono::DateTime<chrono::Utc>,
    ) -> Result<(), String> {
        if !self.routed {
            return Ok(());
        }
        self.control.with_client(|conn| {
            let mut tx = conn.transaction().map_err(|error| error.to_string())?;
            tx.execute("DELETE FROM onpsql.session WHERE expires_at <= now()", &[])
                .map_err(|error| error.to_string())?;
            tx.execute(
                "INSERT INTO onpsql.session(token_hash,institution_cid,expires_at) VALUES($1,$2,$3)",
                &[&hash, &cid, &deadline],
            )
            .map_err(|error| error.to_string())?;
            tx.commit().map_err(|error| error.to_string())
        })
    }

    pub fn unbind_session(&self, hash: &str) -> Result<(), String> {
        if !self.routed {
            return Ok(());
        }
        self.control.with_client(|conn| {
            conn.execute("DELETE FROM onpsql.session WHERE token_hash=$1", &[&hash])
                .map(|_| ())
                .map_err(|error| error.to_string())
        })
    }

    pub fn institutions(&self) -> Result<Vec<String>, String> {
        if !self.routed {
            return Ok(Vec::new());
        }
        self.control.with_client(|conn| {
            let rows = conn.query("SELECT substring(shobj_description(oid,'pg_database') FROM 8)
                FROM pg_database WHERE starts_with(datname,$1) AND shobj_description(oid,'pg_database') LIKE 'onpsql:%'", &[&DATABASE_PREFIX])
                .map_err(|error| error.to_string())?;
            Ok(rows.iter().map(|row| row.get(0)).collect())
        })
    }

    pub fn session_cid(&self, hash: &str) -> Result<Option<String>, String> {
        self.control.with_client(|conn| {
            conn.query_opt("SELECT institution_cid FROM onpsql.session WHERE token_hash=$1 AND expires_at > now()", &[&hash])
                .map(|row| row.map(|row| row.get(0))).map_err(|error| error.to_string())
        })
    }

    /// 应用角色独立拥有自己的 schema，无权读取同机构的其他模块及公共表。
    pub fn application_database(
        &self,
        application: Application,
        cid: &str,
        secret: &str,
    ) -> Result<ApplicationDatabase, String> {
        if !self.routed {
            return Err("应用站点需要按机构分库".into());
        }
        let schema = application.schema();
        let cid = institution_cid(cid)?;
        if secret.len() != 64 || !secret.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return Err("应用数据库凭据格式无效".into());
        }
        let _pool = self.institution(&cid)?;
        let name = database_name(&cid);
        let prefix = application.role();
        let suffix = &name[DATABASE_PREFIX.len()..];
        // PostgreSQL 角色名最多 63 字节，保留完整的十六进制字节及既有短前缀名称。
        let length = suffix.len().min((63 - prefix.len() - 1) & !1);
        let role = format!("{prefix}_{}", &suffix[..length]);
        let mut target = self.config.clone();
        target.dbname(&name);
        let host = match target.get_hosts() {
            [postgres::config::Host::Tcp(host)] => host.clone(),
            #[cfg(unix)]
            [postgres::config::Host::Unix(path)] => {
                path.to_str().ok_or("数据库地址无效")?.to_owned()
            }
            _ => return Err("应用数据库需要唯一节点连接地址".into()),
        };
        let port = target.get_ports().first().copied().unwrap_or(5432);
        self.control.with_client(|control| {
            let mut client = target.connect(NoTls).map_err(|error| error.to_string())?;
            let mut tx = client.transaction().map_err(|error| error.to_string())?;
            tx.query_one(
                "SELECT pg_advisory_xact_lock(hashtextextended($1, 0))",
                &[&role],
            )
            .map_err(|error| error.to_string())?;
            if control
                .query_opt("SELECT rolname FROM pg_roles WHERE rolname=$1", &[&role])
                .map_err(|error| error.to_string())?
                .is_none()
            {
                tx.batch_execute(&format!(
                    "CREATE ROLE {role} LOGIN NOSUPERUSER NOCREATEROLE NOCREATEDB NOINHERIT"
                ))
                .map_err(|error| error.to_string())?;
            }
            let setup = format!(
                "ALTER ROLE {role} PASSWORD '{secret}';
                GRANT CONNECT ON DATABASE {name} TO {role};
                CREATE SCHEMA IF NOT EXISTS {schema} AUTHORIZATION {role};
                REVOKE ALL ON SCHEMA {schema} FROM PUBLIC;
                ALTER ROLE {role} IN DATABASE {name} SET search_path TO {schema}, pg_catalog"
            );
            tx.batch_execute(&setup)
                .map_err(|_| "无法配置机构应用数据库角色".to_owned())?;
            let owner: String = tx
                .query_one(
                    "SELECT pg_get_userbyid(nspowner) FROM pg_namespace WHERE nspname=$1",
                    &[&schema],
                )
                .map_err(|error| error.to_string())?
                .get(0);
            if owner != role {
                return Err("原应用 schema 的归属需要先核验".into());
            }
            tx.commit()
                .map_err(|_| "无法提交机构应用数据库配置".to_owned())
        })?;
        Ok(ApplicationDatabase {
            host,
            port,
            name,
            role,
        })
    }

    /// 只接受调用方已经从会话核验的机构 CID。库名和角色使用同一规范 CID 派生。
    pub fn institution(&self, cid: &str) -> Result<Pool, String> {
        if !self.routed {
            return Ok(self.control.clone());
        }
        let cid = institution_cid(cid)?;
        let mut pools = self
            .institutions
            .lock()
            .map_err(|_| "机构数据库连接池不可用")?;
        if let Some(pool) = pools.get(&cid) {
            return Ok(pool.clone());
        }
        let database = database_name(&cid);
        let mut target = self.config.clone();
        target.dbname(&database);

        // 同一节点上的链上中国宿主、模块和链上应用可能同时为同一机构开库。
        // 锁留在节点级连接，直到目标库完成结构初始化和权限设置。
        let pool = self.control.with_client(|control| {
            let lock = format!("onpsql:{cid}");
            control.query_one("SELECT pg_advisory_lock(hashtextextended($1, 0))", &[&lock])
                .map_err(|error| error.to_string())?;
            let result: Result<Pool, String> = (|| {
                let owner = control.query_opt(
                    "SELECT pg_get_userbyid(datdba) FROM pg_database WHERE datname=$1",
                    &[&database],
                ).map_err(|error| error.to_string())?;
                if let Some(row) = owner {
                    let actual: String = row.get(0);
                    if actual != database {
                        return Err("机构数据库所有者与机构 CID 不符".into());
                    }
                } else {
                    let role_exists = control.query_opt(
                        "SELECT rolname FROM pg_roles WHERE rolname=$1 AND NOT rolcanlogin AND NOT rolsuper",
                        &[&database],
                    ).map_err(|error| error.to_string())?.is_some();
                    if !role_exists {
                        control.batch_execute(&format!("CREATE ROLE {database} NOLOGIN"))
                            .map_err(|error| error.to_string())?;
                    }
                    control.batch_execute(&format!("CREATE DATABASE {database} OWNER {database}"))
                        .map_err(|error| error.to_string())?;
                }
                control.batch_execute(&format!("REVOKE CONNECT ON DATABASE {database} FROM PUBLIC"))
                    .map_err(|error| error.to_string())?;

                let mut client = target.connect(NoTls).map_err(|error| error.to_string())?;
                Pool::init_current_schema(&mut client)?;
                client.batch_execute(&format!(
                    "GRANT USAGE ON SCHEMA public TO {database};
                     GRANT SELECT, INSERT, UPDATE, DELETE ON ALL TABLES IN SCHEMA public TO {database};
                     GRANT USAGE, SELECT ON ALL SEQUENCES IN SCHEMA public TO {database}"
                )).map_err(|error| error.to_string())?;
                self.import_legacy(control, &mut client, &cid)?;
                drop(client);
                let pool = Pool::connect_as(target, &database)?;
                StaffStore::initialize(&pool)?;
                Ok(pool)
            })();
            let release = control.query_one(
                "SELECT pg_advisory_unlock(hashtextextended($1, 0))", &[&lock]
            ).map_err(|error| error.to_string());
            let pool = result?;
            release?;
            Ok(pool)
        })?;
        pools.insert(cid, pool.clone());
        Ok(pool)
    }

    /// 员工端只能访问节点已经开通的机构库。
    pub fn staff(&self, cid: &str, module: &str, chain: &str) -> Result<StaffStore, String> {
        let cid = institution_cid(cid)?;
        if !self.institutions()?.contains(&cid) {
            return Err("机构未开通应用主机".into());
        }
        Ok(StaffStore {
            db: self.institution(&cid)?,
            module: module.to_owned(),
            chain: chain.to_owned(),
        })
    }

    /// 店铺域名由业务模块核验。此接口只打开既有机构库的匿名操作回执。
    pub fn guest(&self, cid: &str) -> Result<GuestStore, String> {
        let cid = institution_cid(cid)?;
        if !self.institutions()?.contains(&cid) {
            return Err("机构未开通应用主机".into());
        }
        Ok(GuestStore(self.institution(&cid)?))
    }

    fn import_legacy(
        &self,
        source: &mut postgres::Client,
        target: &mut postgres::Client,
        cid: &str,
    ) -> Result<(), String> {
        // 只把原节点的唯一有效归属认作旧库的管理机构。未知归属仍留在原库供核对。
        let owners: Vec<String> = source
            .query("SELECT b.institution_cid FROM binding b WHERE b.state_code='ACTIVE'
             AND NOT EXISTS(SELECT 1 FROM binding other WHERE other.institution_cid<>b.institution_cid) LIMIT 2", &[])
            .map_err(|error| error.to_string())?
            .iter()
            .map(|row| row.get(0))
            .collect();
        let migrated: bool = target
            .query_one(
                "SELECT COALESCE(shobj_description(oid, 'pg_database')=$1, false)
             FROM pg_database WHERE datname=current_database()",
                &[&format!("onpsql:{cid}")],
            )
            .map_err(|error| error.to_string())?
            .get(0);
        if migrated {
            return Ok(());
        }

        if owners.as_slice() != [cid] {
            if !owners.is_empty() {
                tracing::info!("旧链上中国库未被确认为当前机构，原始数据留在原库");
            }
            let marker: String = target
                .query_one(
                    "SELECT format('COMMENT ON DATABASE %I IS %L', current_database(), $1::text)",
                    &[&format!("onpsql:{cid}")],
                )
                .map_err(|error| error.to_string())?
                .get(0);
            return target
                .batch_execute(&marker)
                .map_err(|error| error.to_string());
        }

        let mut snapshot = source
            .build_transaction()
            .isolation_level(postgres::IsolationLevel::RepeatableRead)
            .read_only(true)
            .start()
            .map_err(|error| error.to_string())?;
        let mut transaction = target.transaction().map_err(|error| error.to_string())?;
        let quoted: String = snapshot
            .query_one("SELECT quote_literal($1::text)", &[&cid])
            .map_err(|error| error.to_string())?
            .get(0);
        // 单归属节点的档案、索引和业务记录随原注册局迁移。登录、钱包及设备授权
        // 继续由节点级库核验，机构库不导入原节点的会话和签名请求。
        for table in [
            "identity",
            "subject",
            "citizen",
            "government",
            "account",
            "attachment",
            "document",
            "audit",
            "photo",
            "transaction",
            "projection",
            "realname",
            "payproject",
            "payreceipt",
            "paycursor",
            "sequence",
            "passport",
            "recycle",
            "binding",
            "localrolestate",
            "localrole",
            "credential",
        ] {
            // 带明确归属列的旧资料按机构过滤，跨机构收款项目或凭据留在源库。
            let filter = match table {
                "binding" | "localrolestate" | "localrole" => {
                    format!(" WHERE institution_cid={quoted}")
                }
                "payproject" | "payreceipt" => format!(" WHERE owner_cid={quoted}"),
                _ => String::new(),
            };
            let mut export = snapshot
                .copy_out(&format!(
                    "COPY (SELECT * FROM \"{table}\"{filter}) TO STDOUT BINARY"
                ))
                .map_err(|error| format!("读取旧库 {table} 失败: {error}"))?;
            let mut import = transaction
                .copy_in(&format!("COPY \"{table}\" FROM STDIN BINARY"))
                .map_err(|error| format!("写入机构库 {table} 失败: {error}"))?;
            std::io::copy(&mut export, &mut import).map_err(|error| error.to_string())?;
            import.finish().map_err(|error| error.to_string())?;
        }
        for table in ["transaction", "attachment", "audit", "document"] {
            let sequence: Option<String> = transaction
                .query_one(
                    "SELECT pg_get_serial_sequence(format('%I',$1::text),'row_id')",
                    &[&table],
                )
                .map_err(|error| error.to_string())?
                .get(0);
            if let Some(sequence) = sequence {
                let max: Option<i64> = transaction
                    .query_one(&format!("SELECT max(row_id)::bigint FROM \"{table}\""), &[])
                    .map_err(|error| error.to_string())?
                    .get(0);
                if let Some(max) = max {
                    transaction
                        .query_one(
                            "SELECT setval($1::text::regclass,$2,true)",
                            &[&sequence, &max],
                        )
                        .map_err(|error| error.to_string())?;
                }
            }
        }
        let marker: String = transaction
            .query_one(
                "SELECT format('COMMENT ON DATABASE %I IS %L', current_database(), $1::text)",
                &[&format!("onpsql:{cid}")],
            )
            .map_err(|error| error.to_string())?
            .get(0);
        transaction
            .batch_execute(&marker)
            .map_err(|error| error.to_string())?;
        transaction.commit().map_err(|error| error.to_string())?;
        snapshot.commit().map_err(|error| error.to_string())?;
        Ok(())
    }
}

pub fn institution_cid(value: &str) -> Result<String, String> {
    let cid =
        genesis::cid::number::validate_cid_number_format(value).map_err(|_| "机构 CID 格式无效")?;
    let parts =
        genesis::cid::number::parse_cid_number_parts(&cid).map_err(|_| "机构 CID 格式无效")?;
    if genesis::cid::code::is_person_code(&parts.institution) {
        return Err("人员或个人账户 CID 不能用于开立机构数据库".into());
    }
    Ok(cid)
}

fn database_name(cid: &str) -> String {
    let digest = Sha256::digest(cid.as_bytes());
    format!("{DATABASE_PREFIX}{}", hex::encode(&digest[..28]))
}

/// 在节点控制库原位更新旧命名。目录锁、所有者和归属标记核对通过后统一提交。
fn migrate_database_names(client: &mut postgres::Client) -> Result<(), String> {
    let mut tx = client.transaction().map_err(|error| error.to_string())?;
    tx.batch_execute(
        "SET LOCAL lock_timeout = '5s';
                      SELECT pg_advisory_xact_lock(hashtextextended('onpsql:names', 0));",
    )
    .map_err(|error| error.to_string())?;
    let old_schema: bool = tx
        .query_one("SELECT to_regnamespace('ondb') IS NOT NULL", &[])
        .map_err(|error| error.to_string())?
        .get(0);
    if old_schema {
        tx.batch_execute("ALTER SCHEMA ondb RENAME TO onpsql")
            .map_err(|error| {
                format!("控制库命名迁移失败: {}", crate::postgres_error_text(&error))
            })?;
    }
    let previous = tx
        .query(
            "SELECT db.datname::text, role.rolname::text, role.rolcanlogin OR role.rolsuper,
                shobj_description(db.oid,'pg_database')
         FROM pg_database db JOIN pg_roles role ON role.oid=db.datdba
         WHERE db.datname ~ '^ondb_[0-9a-f]{56}$' ORDER BY db.datname",
            &[],
        )
        .map_err(|error| error.to_string())?;
    for row in previous {
        let old: String = row.get(0);
        let owner: String = row.get(1);
        let privileged: bool = row.get(2);
        let marker: Option<String> = row.get(3);
        let suffix = old.strip_prefix("ondb_").ok_or("原机构库名无效")?;
        let name = format!("{DATABASE_PREFIX}{suffix}");
        if owner != old || privileged {
            return Err("原机构数据库所有者与库名不符".into());
        }
        let marker = marker
            .as_deref()
            .map(|value| {
                let cid = institution_cid(value.strip_prefix("ondb:").ok_or("原机构库归属无效")?)?;
                if database_name(&cid) != name {
                    return Err("原机构库名与 CID 不符".to_owned());
                }
                Ok(format!("onpsql:{cid}"))
            })
            .transpose()?;
        tx.batch_execute(&format!(
            "ALTER DATABASE {old} RENAME TO {name};
                                   ALTER ROLE {old} RENAME TO {name}"
        ))
        .map_err(|error| {
            format!(
                "机构数据库命名迁移失败: {}",
                crate::postgres_error_text(&error)
            )
        })?;
        if let Some(marker) = marker {
            let sql: String = tx
                .query_one(
                    "SELECT format('COMMENT ON DATABASE %I IS %L', $1::text, $2::text)",
                    &[&name, &marker],
                )
                .map_err(|error| error.to_string())?
                .get(0);
            tx.batch_execute(&sql).map_err(|error| error.to_string())?;
        }
    }
    tx.batch_execute(
        "CREATE SCHEMA IF NOT EXISTS onpsql;
                      CREATE TABLE IF NOT EXISTS onpsql.session (
                          token_hash TEXT PRIMARY KEY,
                          institution_cid TEXT NOT NULL,
                          expires_at TIMESTAMPTZ NOT NULL
                      )",
    )
    .map_err(|error| error.to_string())?;
    tx.commit().map_err(|error| error.to_string())
}

#[cfg(test)]
#[path = "../tests/institution.rs"]
mod tests;

/// 已登记的设备、会话摘要和写操作回执只保存在所属机构库。
#[derive(Clone)]
pub struct StaffStore {
    db: Pool,
    module: String,
    chain: String,
}

#[derive(Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StaffDevice {
    pub grant_id: String,
    pub person_cid: String,
    pub user_name: String,
    pub can_charge: bool,
    pub paired: bool,
}

pub struct StaffChallenge {
    pub person_cid: String,
    pub wallet: String,
    pub expires: i64,
}

pub enum WriteReceipt {
    First,
    Pending,
    Done(u16, String),
}

impl StaffStore {
    fn initialize(pool: &Pool) -> Result<(), String> {
        pool.with_client(|db| db.batch_execute(
            "CREATE SCHEMA IF NOT EXISTS staff;
             CREATE TABLE IF NOT EXISTS staff.device (
                grant_id TEXT PRIMARY KEY, module_id TEXT NOT NULL, chain_hash TEXT NOT NULL,
                person_cid TEXT NOT NULL, user_name TEXT NOT NULL, can_charge BOOLEAN NOT NULL,
                invite_hash TEXT, invite_until BIGINT NOT NULL, device_id TEXT, wallet_code TEXT,
                challenge_id TEXT, challenge_device TEXT, challenge_wallet TEXT, challenge_until BIGINT,
                session_hash TEXT UNIQUE, session_until BIGINT, revoked_at BIGINT
             );
             CREATE TABLE IF NOT EXISTS staff.receipt (
                grant_id TEXT NOT NULL REFERENCES staff.device(grant_id), request_id TEXT NOT NULL,
                body_hash TEXT NOT NULL, http_status INTEGER, reply_body TEXT,
                PRIMARY KEY(grant_id,request_id)
             );
             CREATE SCHEMA IF NOT EXISTS guest;
             CREATE TABLE IF NOT EXISTS guest.receipt (
                session_hash TEXT NOT NULL, request_id TEXT NOT NULL, body_hash TEXT NOT NULL,
                http_status INTEGER, reply_body TEXT,
                PRIMARY KEY(session_hash,request_id)
             );").map_err(|error| error.to_string()))
    }

    pub fn devices(&self) -> Result<Vec<StaffDevice>, String> {
        self.db.with_client(|db| db.query(
            "SELECT grant_id,person_cid,user_name,can_charge,device_id IS NOT NULL FROM staff.device
             WHERE module_id=$1 AND chain_hash=$2 AND revoked_at IS NULL
               AND (device_id IS NOT NULL OR invite_until > extract(epoch from now())) ORDER BY grant_id",
            &[&self.module, &self.chain],
        ).map(|rows| rows.iter().map(|row| StaffDevice { grant_id: row.get(0), person_cid: row.get(1),
            user_name: row.get(2), can_charge: row.get(3), paired: row.get(4) }).collect())
            .map_err(|error| error.to_string()))
    }

    pub fn invite(&self, grant: &StaffDevice, digest: &str, expires: i64) -> Result<(), String> {
        self.db.with_client(|db| db.execute(
            "INSERT INTO staff.device(grant_id,module_id,chain_hash,person_cid,user_name,can_charge,invite_hash,invite_until)
             VALUES($1,$2,$3,$4,$5,$6,$7,$8)",
            &[&grant.grant_id,&self.module,&self.chain,&grant.person_cid,&grant.user_name,&grant.can_charge,&digest,&expires],
        ).map(|_| ()).map_err(|error| error.to_string()))
    }

    pub fn revoke(&self, grant: &str, now: i64) -> Result<(), String> {
        self.db.with_client(|db| db.execute(
            "UPDATE staff.device SET revoked_at=$4,invite_hash=NULL,session_hash=NULL,challenge_id=NULL
             WHERE grant_id=$1 AND module_id=$2 AND chain_hash=$3 AND revoked_at IS NULL",
            &[&grant,&self.module,&self.chain,&now],
        ).map(|_| ()).map_err(|error| error.to_string()))
    }

    pub fn challenge(
        &self,
        grant: &str,
        device: &str,
        invite: Option<&str>,
        wallet: &str,
        challenge: &str,
        now: i64,
        expires: i64,
    ) -> Result<StaffChallenge, String> {
        self.db.with_client(|db| db.query_opt(
            "UPDATE staff.device SET challenge_id=$6,challenge_device=$4,challenge_wallet=$5,challenge_until=$8
             WHERE grant_id=$1 AND module_id=$2 AND chain_hash=$3 AND revoked_at IS NULL
               AND ((device_id=$4 AND wallet_code=$5) OR (device_id IS NULL AND invite_hash=$9 AND invite_until>$7))
             RETURNING person_cid,challenge_wallet,challenge_until",
            &[&grant,&self.module,&self.chain,&device,&wallet,&challenge,&now,&expires,&invite],
        ).map_err(|error| error.to_string())?.map(|row| StaffChallenge { person_cid: row.get(0),
            wallet: row.get(1), expires: row.get(2) }).ok_or_else(|| "配对码或设备无效".into()))
    }

    pub fn consume(
        &self,
        grant: &str,
        device: &str,
        challenge: &str,
        now: i64,
    ) -> Result<Option<(StaffChallenge, String)>, String> {
        // 先领取原挑战再访问上游。重放同一个签名无法再次登录。
        self.db.with_client(|db| {
            db.query_opt(
                "UPDATE staff.device SET challenge_id=NULL
             WHERE grant_id=$1 AND module_id=$2 AND chain_hash=$3 AND revoked_at IS NULL
               AND challenge_device=$4 AND challenge_id=$5 AND challenge_until>$6
               AND (device_id IS NOT NULL OR invite_until>$6)
             RETURNING person_cid,challenge_wallet,challenge_until,user_name",
                &[&grant, &self.module, &self.chain, &device, &challenge, &now],
            )
            .map(|row| {
                row.map(|row| {
                    (
                        StaffChallenge {
                            person_cid: row.get(0),
                            wallet: row.get(1),
                            expires: row.get(2),
                        },
                        row.get(3),
                    )
                })
            })
            .map_err(|error| error.to_string())
        })
    }

    pub fn activate(
        &self,
        grant: &str,
        device: &str,
        wallet: &str,
        digest: &str,
        now: i64,
        expires: i64,
    ) -> Result<bool, String> {
        self.db.with_client(|db| db.execute(
            "UPDATE staff.device SET device_id=$4,wallet_code=$5,invite_hash=NULL,session_hash=$6,session_until=$8
             WHERE grant_id=$1 AND module_id=$2 AND chain_hash=$3 AND revoked_at IS NULL
               AND challenge_device=$4 AND challenge_wallet=$5 AND challenge_id IS NULL AND challenge_until>$7
               AND (device_id=$4 OR (device_id IS NULL AND invite_until>$7))",
            &[&grant,&self.module,&self.chain,&device,&wallet,&digest,&now,&expires],
        ).map(|count| count == 1).map_err(|error| error.to_string()))
    }

    pub fn session(&self, digest: &str, now: i64) -> Result<Option<StaffDevice>, String> {
        self.db.with_client(|db| db.query_opt(
            "SELECT grant_id,person_cid,user_name,can_charge FROM staff.device
             WHERE module_id=$1 AND chain_hash=$2 AND session_hash=$3 AND session_until>$4 AND revoked_at IS NULL",
            &[&self.module,&self.chain,&digest,&now],
        ).map(|row| row.map(|r| StaffDevice { grant_id:r.get(0),person_cid:r.get(1),user_name:r.get(2),
            can_charge:r.get(3),paired:true })).map_err(|error| error.to_string()))
    }

    pub fn sign_out(&self, digest: &str) -> Result<(), String> {
        self.db.with_client(|db| db.execute(
            "UPDATE staff.device SET session_hash=NULL WHERE module_id=$1 AND chain_hash=$2 AND session_hash=$3",
            &[&self.module,&self.chain,&digest],
        ).map(|_| ()).map_err(|error| error.to_string()))
    }

    pub fn claim(&self, grant: &str, request: &str, hash: &str) -> Result<WriteReceipt, String> {
        ReceiptStore::Staff.claim(&self.db, grant, request, hash)
    }

    pub fn finish(
        &self,
        grant: &str,
        request: &str,
        status: u16,
        body: &str,
    ) -> Result<(), String> {
        ReceiptStore::Staff.finish(&self.db, grant, request, status, body)
    }
}

pub struct GuestStore(Pool);

impl GuestStore {
    pub fn claim(&self, session: &str, request: &str, hash: &str) -> Result<WriteReceipt, String> {
        ReceiptStore::Guest.claim(&self.0, session, request, hash)
    }

    pub fn finish(
        &self,
        session: &str,
        request: &str,
        status: u16,
        body: &str,
    ) -> Result<(), String> {
        ReceiptStore::Guest.finish(&self.0, session, request, status, body)
    }
}

// 两类会话复用同一领取、重投及回执逻辑，各自持有作用域。
enum ReceiptStore {
    Staff,
    Guest,
}

impl ReceiptStore {
    fn table(&self) -> (&'static str, &'static str) {
        match self {
            Self::Staff => ("staff.receipt", "grant_id"),
            Self::Guest => ("guest.receipt", "session_hash"),
        }
    }

    fn claim(
        &self,
        pool: &Pool,
        scope: &str,
        request: &str,
        hash: &str,
    ) -> Result<WriteReceipt, String> {
        let (table, field) = self.table();
        pool.with_client(|db| {
            if db.execute(&format!("INSERT INTO {table}({field},request_id,body_hash) VALUES($1,$2,$3)
                ON CONFLICT DO NOTHING"), &[&scope,&request,&hash]).map_err(|error|error.to_string())? == 1 {
                return Ok(WriteReceipt::First);
            }
            let row = db.query_one(&format!("SELECT body_hash,http_status,reply_body FROM {table} WHERE {field}=$1 AND request_id=$2"),
                &[&scope,&request]).map_err(|error|error.to_string())?;
            if row.get::<_,String>(0) != hash { return Err("同一请求号不能提交不同内容".into()); }
            match row.get::<_,Option<i32>>(1) {
                Some(status) => Ok(WriteReceipt::Done(status as u16,row.get(2))),
                None => Ok(WriteReceipt::Pending),
            }
        })
    }

    fn finish(
        &self,
        pool: &Pool,
        scope: &str,
        request: &str,
        status: u16,
        body: &str,
    ) -> Result<(), String> {
        let (table, field) = self.table();
        pool.with_client(|db| db.execute(
            &format!("UPDATE {table} SET http_status=$3,reply_body=$4 WHERE {field}=$1 AND request_id=$2 AND http_status IS NULL"),
            &[&scope,&request,&i32::from(status),&body],
        ).map(|_| ()).map_err(|error| error.to_string()))
    }
}

impl Store {
    pub fn ticket_extensions(&self, cid: &str) -> Result<(), String> {
        let pool = self.institution(cid)?;
        pool.with_client(|client| {
            let role = format!("ticket_{}", &database_name(cid)[DATABASE_PREFIX.len()..]);
            let mut tx = client.transaction().map_err(|_| "无法打开票务扩展配置")?;
            tx.query_one(
                "SELECT pg_advisory_xact_lock(hashtextextended($1,0))",
                &[&role],
            )
            .map_err(|_| "无法锁定票务扩展配置")?;
            tx.batch_execute(&format!(
                "CREATE SCHEMA IF NOT EXISTS tuyu_core;
                 GRANT USAGE ON SCHEMA tuyu_core TO {role};
                 CREATE EXTENSION IF NOT EXISTS pg_trgm WITH SCHEMA tuyu_core;"
            ))
            .map_err(|_| "无法配置票务原版查询扩展")?;
            tx.commit().map_err(|_| "无法保存票务扩展配置".to_owned())
        })
    }

}

#[derive(serde::Deserialize)]
struct VoyantJournal {
    entries: Vec<VoyantEntry>,
}

#[derive(serde::Deserialize)]
struct VoyantEntry {
    tag: String,
    when: i64,
}

impl Store {
    /// 读取 Voyant 发布件的原版 journal。执行时只将原版 public 引用落到机构模块 schema。
    pub fn migrate_voyant(&self, cid: &str, migrations: &std::path::Path) -> Result<(), String> {
        self.migrate_voyant_journal(cid, migrations, "__drizzle_migrations", true)
    }

    /// Node 工作流沿用 Voyant 原版数据库迁移，并在同一模块 schema 保留自己的账本。
    pub fn migrate_voyant_workflows(
        &self,
        cid: &str,
        migrations: &std::path::Path,
    ) -> Result<(), String> {
        self.migrate_voyant_journal(cid, migrations, "workflow", false)
    }

    fn migrate_voyant_journal(
        &self,
        cid: &str,
        migrations: &std::path::Path,
        table: &str,
        read_legacy: bool,
    ) -> Result<(), String> {
        use std::io::Read;
        let cid = institution_cid(cid)?;
        let directory = private::Directory::open(migrations, false)?;
        let meta = private::Directory::open(&migrations.join("meta"), false)?;
        let source = meta
            .open_file("_journal.json")?
            .ok_or("缺少 Voyant 原版迁移账本")?;
        let journal: VoyantJournal = serde_json::from_reader(source.take(1024 * 1024))
            .map_err(|_| "Voyant 迁移账本格式无效")?;
        let mut entries = Vec::new();
        for entry in journal.entries {
            if entry.tag.is_empty()
                || !entry
                    .tag
                    .bytes()
                    .all(|value| value.is_ascii_alphanumeric() || value == b'_')
                || entries
                    .last()
                    .is_some_and(|(previous, _, _, _)| *previous >= entry.when)
            {
                return Err("Voyant 迁移账本顺序或文件名无效".into());
            }
            let name = format!("{}.sql", entry.tag);
            let mut sql = String::new();
            directory
                .open_file(&name)?
                .ok_or("缺少账本声明的 Voyant 迁移")?
                .take(16 * 1024 * 1024 + 1)
                .read_to_string(&mut sql)
                .map_err(|_| "无法读取 Voyant 迁移")?;
            if sql.len() > 16 * 1024 * 1024 || sql.is_empty() {
                return Err("Voyant 迁移大小无效".into());
            }
            let raw = format!("{:x}", Sha256::digest(sql.as_bytes()));
            let sql = sql
                .replace(r#""public"."#, r#""module_voyant"."#)
                .replace("n.nspname = 'public'", "n.nspname = 'module_voyant'")
                .replace("table_schema = 'public'", "table_schema = 'module_voyant'");
            entries.push((entry.when, name, raw, sql));
        }
        if entries.is_empty() {
            return Err("Voyant 发布件缺少迁移记录".into());
        }

        let role = format!("tour_{}", &database_name(&cid)[DATABASE_PREFIX.len()..]);
        self.institution(&cid)?.with_client(|client| {
            let mut transaction = client.transaction().map_err(|_| "无法开始 Voyant 迁移")?;
            transaction
                .query_one(
                    "SELECT pg_advisory_xact_lock(hashtextextended($1,0))",
                    &[&role],
                )
                .map_err(|_| "无法锁定机构 Voyant 迁移")?;
            transaction
                .batch_execute(&format!(
                    "SET LOCAL ROLE {role};
                SET LOCAL search_path TO module_voyant, pg_catalog;
                CREATE TABLE IF NOT EXISTS {table} (
                    id serial PRIMARY KEY, hash text NOT NULL, created_at bigint
                );"
                ))
                .map_err(|_| "无法打开 Voyant 迁移账本")?;
            let rows = transaction
                .query(&format!("SELECT created_at, hash FROM {table}"), &[])
                .map_err(|_| "无法核验 Voyant 迁移账本")?;
            let installed: BTreeMap<i64, String> =
                rows.iter().map(|row| (row.get(0), row.get(1))).collect();
            if installed.len() != rows.len()
                || installed
                    .keys()
                    .any(|when| !entries.iter().any(|(slot, _, _, _)| slot == when))
            {
                return Err("Voyant 迁移账本含未知或重复版本".into());
            }
            let mut old = BTreeMap::new();
            if read_legacy && installed.is_empty()
                && transaction
                    .query_one(
                        "SELECT to_regclass('module_voyant.migrations') IS NOT NULL",
                        &[],
                    )
                    .map_err(|_| "无法核对旧旅行团迁移记录")?
                    .get::<_, bool>(0)
            {
                let rows = transaction
                    .query("SELECT migration_name,source_hash FROM migrations", &[])
                    .map_err(|_| "无法读取旧旅行团迁移记录")?;
                old = rows
                    .into_iter()
                    .map(|row| (row.get::<_, String>(0), row.get::<_, String>(1)))
                    .collect();
            }
            let mut not_applied = false;
            for (when, name, raw, sql) in entries {
                let revision = format!("{:x}", Sha256::digest(sql.as_bytes()));
                if let Some(hash) = installed.get(&when) {
                    if not_applied || hash != &revision {
                        return Err("Voyant 已应用迁移与固定发布件不符".into());
                    }
                    continue;
                }
                if let Some(hash) = old.get(&name) {
                    if not_applied || hash != &raw {
                        return Err("Voyant 旧迁移记录与固定发布件不符".into());
                    }
                } else {
                    not_applied = true;
                    for statement in sql
                        .split("--> statement-breakpoint")
                        .map(str::trim)
                        .filter(|value| !value.is_empty())
                    {
                        transaction.batch_execute(statement).map_err(|error| {
                            format!(
                                "Voyant {name} 执行失败（{}）",
                                error.code().map_or("未知", |state| state.code())
                            )
                        })?;
                    }
                }
                transaction
                    .execute(
                        &format!("INSERT INTO {table}(hash,created_at) VALUES ($1,$2)"),
                        &[&revision, &when],
                    )
                    .map_err(|_| "无法保存 Voyant 迁移回执")?;
            }
            transaction
                .commit()
                .map_err(|_| "无法提交 Voyant 迁移".into())
        })
    }

    /// 原版登录已核验节点保留账号的密码后，只在所属 CID 库确认该账号和管理员资料。
    pub fn verify_voyant_operator(&self, cid: &str) -> Result<(), String> {
        let cid = institution_cid(cid)?;
        let role = format!("tour_{}", &database_name(&cid)[DATABASE_PREFIX.len()..]);
        self.institution(&cid)?.with_client(|client| {
            let mut tx = client.transaction().map_err(|_| "无法开始 Voyant 节点账号确认")?;
            tx.batch_execute(&format!("SET LOCAL ROLE {role}"))
                .map_err(|_| "无法进入机构旅行团应用角色")?;
            let number = tx.execute(
                r#"WITH verified AS (
                    UPDATE module_voyant."user" SET email_verified=true
                    WHERE email='onapp-operator@node.invalid' RETURNING id
                )
                UPDATE module_voyant.user_profiles AS profile SET is_super_admin=true
                FROM verified WHERE profile.id=verified.id"#,
                &[],
            ).map_err(|_| "无法确认 Voyant 节点账号")?;
            if number != 1 {
                return Err("Voyant 节点账号不存在".into());
            }
            tx.commit().map_err(|_| "无法提交 Voyant 节点账号确认".into())
        })
    }
}

/// 认证记录的 PostgreSQL 读写。调用模块继续负责签名、岗位和会话范围的判定。
pub mod authentication {
    use chrono::{DateTime, Duration, Utc};
    use crate::postgres_error_text;

    use serde::{Deserialize, Serialize};

    #[derive(Debug, Clone, Serialize, Deserialize)]
    #[serde(deny_unknown_fields)]
    #[serde(rename_all = "camelCase")]
    pub struct NodeInstitutionBinding {
        pub binding_id: String,
        /// 绑定只持久化链上身份键；名称和行政权限禁止写入绑定表，使用时从各自真源派生。 / Persist only on-chain identity keys in the binding; names and administrative permissions must not enter the binding table and are derived from their own authoritative sources when used.
        pub candidate_id: String,
        pub institution_code: String,
        pub institution_cid_number: String,
        pub bound_account_id: String,
        pub bound_at: DateTime<Utc>,
        pub status: String,
    }

    fn binding_from_row(row: &postgres::Row) -> Result<NodeInstitutionBinding, String> {
        Ok(NodeInstitutionBinding {
            binding_id: row.get(0),
            candidate_id: row.get(1),
            institution_code: row.get(2),
            institution_cid_number: row.get(3),
            bound_account_id: row.get(4),
            bound_at: row.get(5),
            status: row.get(6),
        })
    }

    /// 候选展示资料只从所属机构投影读取，不授予任职或业务权限。 / Candidate display materials are only read from the projection of the affiliated institution, and are not granted position or business rights.
    pub type BindingCandidateMetadata = (
        String,
        Option<String>,
        Option<String>,
        String,
        String,
        String,
        Option<String>,
        Option<String>,
        Option<String>,
        Option<String>,
    );

    pub fn resolve_binding_candidate_metadata_conn(
        conn: &mut impl postgres::GenericClient,
        cid_number: &str,
    ) -> Result<Option<BindingCandidateMetadata>, String> {
        let row = conn
            .query_opt(
                crate::db::sql::auth::RESOLVE_BINDING_CANDIDATE_METADATA_CONN_SELECT,
                &[&cid_number],
            )
            .map_err(|e| {
                format!(
                    "query binding candidate metadata failed: {}",
                    postgres_error_text(&e)
                )
            })?;
        Ok(row.map(|r| (r.get(0), r.get(1), r.get(2), r.get(3), r.get(4), r.get(5), r.get(6), r.get(7), r.get(8), r.get(9))))
    }

    pub fn get_active_node_binding_conn(
        conn: &mut impl postgres::GenericClient,
    ) -> Result<Option<NodeInstitutionBinding>, String> {
        let row = conn
            .query_opt(
                crate::db::sql::auth::GET_ACTIVE_NODE_BINDING_CONN_SELECT,
                &[],
            )
            .map_err(|e| {
                format!(
                    "query active node binding failed: {}",
                    postgres_error_text(&e)
                )
            })?;
        row.as_ref().map(binding_from_row).transpose()
    }
    pub fn lock_node_binding_conn(conn: &mut impl postgres::GenericClient) -> Result<(), String> {
        conn.query_one(
            crate::db::sql::auth::LOCK_NODE_BINDING_CONN_SELECT,
            &[],
        )
        .map_err(|e| format!("lock node binding failed: {e}"))?;
        Ok(())
    }
    pub fn upsert_active_node_binding_conn(
        conn: &mut impl postgres::GenericClient,
        binding: &NodeInstitutionBinding,
    ) -> Result<(), String> {
        conn.execute(
            crate::db::sql::auth::UPSERT_ACTIVE_NODE_BINDING_CONN_UPDATE,
            &[],
        )
        .map_err(|e| {
            format!(
                "deactivate old node binding failed: {}",
                postgres_error_text(&e)
            )
        })?;
        conn.execute(
            crate::db::sql::auth::UPSERT_ACTIVE_NODE_BINDING_CONN_INSERT,
            &[
                &binding.binding_id,
                &binding.candidate_id,
                &binding.institution_code,
                &binding.institution_cid_number,
                &binding.bound_account_id,
                &binding.bound_at,
                &binding.status,
            ],
        )
        .map_err(|e| format!("insert node binding failed: {}", postgres_error_text(&e)))?;
        Ok(())
    }
    pub fn deactivate_active_node_binding_conn(
        conn: &mut impl postgres::GenericClient,
    ) -> Result<u64, String> {
        let changed = conn
            .execute(
                crate::db::sql::auth::DEACTIVATE_ACTIVE_NODE_BINDING_CONN_UPDATE,
                &[],
            )
            .map_err(|e| {
                format!(
                    "deactivate active node binding failed: {}",
                    postgres_error_text(&e)
                )
            })?;
        Ok(changed)
    }
    pub fn delete_admin_runtime_state_conn(
        conn: &mut impl postgres::GenericClient,
        account_id: &str,
    ) -> Result<(), String> {
        conn.execute(
            crate::db::sql::auth::DELETE_ADMIN_RUNTIME_STATE_CONN_DELETE,
            &[&account_id],
        )
        .map_err(|e| format!("delete admin sessions failed: {e}"))?;
        conn.execute(
            crate::db::sql::auth::DELETE_ADMIN_RUNTIME_STATE_CONN_DELETE_2,
            &[&account_id],
        )
        .map_err(|e| format!("delete admin action challenges failed: {e}"))?;
        conn.execute(
            crate::db::sql::auth::DELETE_ADMIN_RUNTIME_STATE_CONN_DELETE_3,
            &[&account_id],
        )
        .map_err(|e| format!("delete admin security grants failed: {e}"))?;
        Ok(())
    }
    pub fn delete_all_admin_sessions_conn(
        conn: &mut impl postgres::GenericClient,
    ) -> Result<u64, String> {
        conn.execute(crate::db::sql::auth::DELETE_ALL_ADMIN_SESSIONS_CONN_DELETE, &[])
            .map_err(|e| format!("delete all admin sessions failed: {e}"))
    }
    pub fn cleanup_security_state_conn(
        conn: &mut impl postgres::GenericClient,
        now: DateTime<Utc>,
    ) -> Result<(), String> {
        let now = now.timestamp_millis();
        conn.execute(crate::db::sql::auth::CLEANUP_SECURITY_STATE_CONN_DELETE, &[&now]).map_err(|e| format!("cleanup action challenges failed: {e}"))?;
        conn.execute(crate::db::sql::auth::CLEANUP_SECURITY_STATE_CONN_DELETE_2, &[&now]).map_err(|e| format!("cleanup security grants failed: {e}"))?;
        Ok(())
    }
    pub fn cleanup_login_state_conn(
        conn: &mut impl postgres::GenericClient,
        now: DateTime<Utc>,
    ) -> Result<(), String> {
        let stale_login = (now - Duration::minutes(10)).timestamp_millis();
        let consumed_login = now.timestamp_millis();
        conn.execute(crate::db::sql::auth::CLEANUP_LOGIN_STATE_CONN_DELETE, &[&stale_login,&consumed_login]).map_err(|e| format!("cleanup login requests failed: {e}"))?;
        let stale_created = now - Duration::hours(1);
        conn.execute(crate::db::sql::auth::CLEANUP_LOGIN_STATE_CONN_DELETE_2, &[&stale_created,&stale_login]).map_err(|e| format!("cleanup QR results failed: {e}"))?;
        conn.execute(crate::db::sql::auth::CLEANUP_LOGIN_STATE_CONN_DELETE_3, &[&stale_login,&consumed_login]).map_err(|e| format!("cleanup binding challenges failed: {e}"))?;
        Ok(())
    }
    pub fn cleanup_admin_sessions_conn(
        conn: &mut impl postgres::GenericClient,
        now: DateTime<Utc>,
        idle_timeout_minutes: i64,
    ) -> Result<(), String> {
        let expires_before = now.timestamp_millis();
        conn.execute(
            crate::db::sql::auth::CLEANUP_ADMIN_SESSIONS_CONN_DELETE,
            &[&expires_before],
        )
        .map_err(|e| format!("cleanup expired sessions failed: {e}"))?;
        let idle_before = (now - Duration::minutes(idle_timeout_minutes)).timestamp_millis();
        conn.execute(crate::db::sql::auth::CLEANUP_ADMIN_SESSIONS_CONN_DELETE_2, &[&idle_before]).map_err(|e| format!("cleanup idle sessions failed: {e}"))?;
        Ok(())
    }
    pub fn insert_node_binding_challenge_conn(
        conn: &mut impl postgres::GenericClient,
        challenge: &impl serde::Serialize,
    ) -> Result<(), String> {
        let payload = serde_json::to_value(challenge)
            .map_err(|e| format!("encode authentication record failed: {e}"))?;
        conn.execute(crate::db::sql::auth::INSERT_NODE_BINDING_CHALLENGE_CONN_INSERT, &[&payload]).map_err(|e| format!("store authentication record failed: {e}"))?;
        Ok(())
    }
    pub fn upsert_action_challenge_conn(
        conn: &mut impl postgres::GenericClient,
        challenge: &impl serde::Serialize,
    ) -> Result<(), String> {
        let payload = serde_json::to_value(challenge)
            .map_err(|e| format!("encode authentication record failed: {e}"))?;
        conn.execute(crate::db::sql::auth::UPSERT_ACTION_CHALLENGE_CONN_INSERT, &[&payload]).map_err(|e| format!("store authentication record failed: {e}"))?;
        Ok(())
    }
    pub fn insert_security_grant_conn(
        conn: &mut impl postgres::GenericClient,
        grant: &impl serde::Serialize,
    ) -> Result<(), String> {
        let payload = serde_json::to_value(grant)
            .map_err(|e| format!("encode authentication record failed: {e}"))?;
        conn.execute(crate::db::sql::auth::INSERT_SECURITY_GRANT_CONN_INSERT, &[&payload]).map_err(|e| format!("store authentication record failed: {e}"))?;
        Ok(())
    }
    pub fn insert_login_sign_request_conn(
        conn: &mut impl postgres::GenericClient,
        challenge: &impl serde::Serialize,
    ) -> Result<(), String> {
        cleanup_login_state_conn(conn, Utc::now())?;
        let payload =
            serde_json::to_value(challenge).map_err(|e| format!("encode login request failed: {e}"))?;
        conn.execute(crate::db::sql::auth::INSERT_LOGIN_SIGN_REQUEST_CONN_INSERT, &[&payload])
            .map_err(|e| format!("store login request failed: {e}"))?;
        Ok(())
    }
    pub fn insert_qr_login_result_conn(
        conn: &mut impl postgres::GenericClient,
        challenge_id: &str,
        result: &impl serde::Serialize,
    ) -> Result<(), String> {
        let payload =
            serde_json::to_value(result).map_err(|e| format!("encode QR result failed: {e}"))?;
        conn.execute(crate::db::sql::auth::INSERT_QR_LOGIN_RESULT_CONN_INSERT, &[&challenge_id,&payload]).map_err(|e| format!("store QR result failed: {e}"))?;
        Ok(())
    }
    pub fn get_node_binding_challenge_conn<T: serde::de::DeserializeOwned>(
        conn: &mut impl postgres::GenericClient,
        binding_challenge_id: &str,
    ) -> Result<Option<T>, String> {
        let row = conn
            .query_opt(
                crate::db::sql::auth::GET_NODE_BINDING_CHALLENGE_CONN_SELECT,
                &[&binding_challenge_id],
            )
            .map_err(|e| format!("query NodeBindingChallenge failed: {e}"))?;
        row.map(|row| serde_json::from_value::<T>(row.get(0)))
            .transpose()
            .map_err(|e| format!("decode NodeBindingChallenge failed: {e}"))
    }
    pub fn get_action_challenge_conn<T: serde::de::DeserializeOwned>(
        conn: &mut impl postgres::GenericClient,
        action_id: &str,
        actor_account_id: &str,
    ) -> Result<Option<T>, String> {
        let row = conn
            .query_opt(
                crate::db::sql::auth::GET_ACTION_CHALLENGE_CONN_SELECT,
                &[&action_id,&actor_account_id],
            )
            .map_err(|e| format!("query AdminActionChallenge failed: {e}"))?;
        row.map(|row| serde_json::from_value::<T>(row.get(0)))
            .transpose()
            .map_err(|e| format!("decode AdminActionChallenge failed: {e}"))
    }
    pub fn get_security_grant_conn<T: serde::de::DeserializeOwned>(
        conn: &mut impl postgres::GenericClient,
        grant_id: &str,
        actor_account_id: &str,
    ) -> Result<Option<T>, String> {
        let row = conn.query_opt(crate::db::sql::auth::GET_SECURITY_GRANT_CONN_SELECT, &[&grant_id,&actor_account_id]).map_err(|e| format!("query security grant failed: {e}"))?;
        row.map(|row| serde_json::from_value::<T>(row.get(0)))
            .transpose()
            .map_err(|e| format!("decode security grant failed: {e}"))
    }
    pub fn get_login_sign_request_conn<T: serde::de::DeserializeOwned>(
        conn: &mut impl postgres::GenericClient,
        challenge_id: &str,
    ) -> Result<Option<T>, String> {
        let row = conn
            .query_opt(
                crate::db::sql::auth::GET_LOGIN_SIGN_REQUEST_CONN_SELECT,
                &[&challenge_id],
            )
            .map_err(|e| format!("query LoginSignRequest failed: {e}"))?;
        row.map(|row| serde_json::from_value::<T>(row.get(0)))
            .transpose()
            .map_err(|e| format!("decode LoginSignRequest failed: {e}"))
    }
    pub fn get_qr_login_result_conn<T: serde::de::DeserializeOwned>(
        conn: &mut impl postgres::GenericClient,
        challenge_id: &str,
    ) -> Result<Option<T>, String> {
        let row = conn
            .query_opt(
                crate::db::sql::auth::GET_QR_LOGIN_RESULT_CONN_SELECT,
                &[&challenge_id],
            )
            .map_err(|e| format!("query QrLoginResultRecord failed: {e}"))?;
        row.map(|row| serde_json::from_value::<T>(row.get(0)))
            .transpose()
            .map_err(|e| format!("decode QrLoginResultRecord failed: {e}"))
    }
    pub fn issue_personal_session(
        conn: &mut postgres::Client, token_hash: &str, session: &serde_json::Value,
        challenge_id: &str, result: &impl serde::Serialize,
    ) -> Result<(), String> {
        let mut tx = conn.transaction().map_err(|error| error.to_string())?;
        tx.execute(crate::db::sql::auth::INSTITUTIONAL_WALLET_CHECKPOINT_ROTATES_EPOCH_ON_HIDDEN_REBINDING_INSERT,
            &[&token_hash, &session]).map_err(|error| error.to_string())?;
        insert_qr_login_result_conn(&mut tx, challenge_id, result)?;
        tx.commit().map_err(|error| error.to_string())
    }

    pub fn read_personal_session<T: serde::de::DeserializeOwned>(
        conn: &mut impl postgres::GenericClient, hash: &str,
    ) -> Result<Option<T>, String> {
        conn.query_opt(crate::db::sql::auth::FIND_SELECT, &[&hash])
            .map_err(|error| error.to_string())?
            .map(|row| serde_json::from_value(row.get(0))).transpose().map_err(|error| error.to_string())
    }

    pub fn advance_personal_checkpoint(
        conn: &mut impl postgres::GenericClient, hash: &str, checkpoint: &serde_json::Value, height: i64,
    ) -> Result<bool, String> {
        conn.execute(crate::db::sql::auth::FIND_UPDATE, &[&hash, &checkpoint, &height])
            .map(|changed| changed == 1).map_err(|error| error.to_string())
    }

    pub fn revoke_personal_session(conn: &mut impl postgres::GenericClient, hash: &str) -> Result<(), String> {
        conn.execute(crate::db::sql::auth::DELETE_DELETE, &[&hash])
            .map(|_| ()).map_err(|error| error.to_string())
    }

    pub fn save_session(conn: &mut impl postgres::GenericClient, hash: &str, payload: &serde_json::Value) -> Result<(), String> {
        conn.execute(crate::db::sql::auth::INSERT_ADMIN_SESSION_CONN_INSERT, &[&hash, &payload])
            .map(|_| ()).map_err(|e| format!("store session failed: {e}"))
    }

    pub fn read_session(conn: &mut impl postgres::GenericClient, hash: &str) -> Result<Option<serde_json::Value>, String> {
        conn.query_opt(crate::db::sql::auth::GET_ADMIN_SESSION_CONN_SELECT, &[&hash])
            .map(|row| row.map(|row| row.get(0))).map_err(|e| format!("query session failed: {e}"))
    }

    pub fn delete_session(conn: &mut impl postgres::GenericClient, hash: &str) -> Result<(), String> {
        conn.execute(crate::db::sql::auth::DELETE_ADMIN_SESSION_DELETE, &[&hash])
            .map(|_| ()).map_err(|e| format!("delete admin session failed: {e}"))
    }

    pub fn touch_session(conn: &mut impl postgres::GenericClient, hash: &str, active_at: i64) -> Result<(), String> {
        conn.execute(crate::db::sql::auth::TOUCH_ADMIN_SESSION_CONN_UPDATE, &[&hash, &active_at])
            .map(|_| ()).map_err(|e| format!("touch session failed: {e}"))
    }

    pub fn complete_passkey_setup(conn: &mut impl postgres::GenericClient, account: &str, person: &str, epoch: &str) -> Result<(), String> {
        conn.execute(crate::db::sql::auth::COMPLETE_PASSKEY_SETUP_CONN_UPDATE, &[&account, &person, &epoch])
            .map(|_| ()).map_err(|e| format!("complete session setup failed: {e}"))
    }

    pub fn update_session_workspace(
        conn: &mut impl postgres::GenericClient, hash: &str, workspace: &serde_json::Value,
    ) -> Result<(), String> {
        let count = conn.execute(crate::db::sql::auth::UPDATE_SESSION_WORKSPACE_CONN_UPDATE, &[&hash, &workspace])
            .map_err(|error| format!("complete login workspace failed: {error}"))?;
        if count == 1 { Ok(()) } else { Err("login session is no longer valid".into()) }
    }
}

/// 钱包索引的分页查询、区块落库及事务锚点。
pub mod wallet_index {
    use chrono::{DateTime, Utc};
    use postgres::Client;

    pub const WALLET_INDEX_KEY: &str = "wallet-transactions";

    /// 进度、链身份和完整解析锚点只归同一projection行，记录与锚点同事务提交。 / The progress, chain identity and complete parsing anchor points only belong to the same projection line, and the record and anchor point are submitted to the same transaction.
    /// 旧数据没有锚点时明确要求补录，不能把旧进度自动当成完整。 / When there is no anchor point for the old data, supplementary recording is clearly required, and the old progress cannot be automatically regarded as complete.
    pub fn ensure_indexer_chain(conn: &mut Client, genesis: &str) -> Result<(), String> {
        let mut tx = conn
            .transaction()
            .map_err(|e| format!("begin index anchor failed: {e}"))?;
        let anchor=tx.query_opt(crate::db::sql::index::ENSURE_INDEXER_CHAIN_SELECT, &[&WALLET_INDEX_KEY]).map_err(|e| format!("read index anchor failed: {e}"))?;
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
                .query_one(crate::db::sql::index::ENSURE_INDEXER_CHAIN_SELECT_2, &[])
                .map_err(|e| e.to_string())?
                .get(0);
            if count != 0 {
                return Err(
                    "wallet index has unverified historical data; explicit bounded backfill required"
                        .into(),
                );
            }
            tx.execute(crate::db::sql::index::ENSURE_INDEXER_CHAIN_INSERT, &[&WALLET_INDEX_KEY,&genesis]).map_err(|e| format!("initialize index anchor failed: {e}"))?;
        }
        tx.commit()
            .map_err(|e| format!("commit index anchor failed: {e}"))
    }

    /// 一条待写入的交易记录。 / A transaction record to be written.
    pub struct TxRecordInsert {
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
    pub fn read_last_indexed_block(conn: &mut Client) -> Result<i64, String> {
        let row = conn
            .query_one(
                crate::db::sql::index::READ_LAST_INDEXED_BLOCK_SELECT,
                &[&WALLET_INDEX_KEY],
            )
            .map_err(|e| format!("read index anchor failed: {e}"))?;
        row.try_get::<_, Option<i64>>(0)
            .map_err(|e| e.to_string())?
            .filter(|number| *number >= 0)
            .ok_or_else(|| "wallet index height missing or invalid".into())
    }

    /// 在一个事务中批量写入一个区块的所有交易记录，并更新索引进度。 / Batch write all the transaction records of a block in one transaction and update the index progress.
    pub fn insert_block_records(
        conn: &mut Client,
        block_number: i64,
        genesis: &str,
        block_hash: &str,
        parent_hash: &str,
        records: &[TxRecordInsert],
    ) -> Result<(), String> {
        let mut tx = conn.transaction().map_err(|e| format!("begin tx: {e}"))?;

        let anchor = tx.query_opt(crate::db::sql::index::ENSURE_INDEXER_CHAIN_SELECT, &[&WALLET_INDEX_KEY])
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
                crate::db::sql::index::INSERT_BLOCK_RECORDS_INSERT,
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

        tx.execute(crate::db::sql::index::INSERT_BLOCK_RECORDS_UPDATE, &[&WALLET_INDEX_KEY,&block_hash,&block_number,&i64::try_from(records.len()).map_err(|_| "index batch too large")?])
            .map_err(|error| format!("update index anchor failed: {error}"))?;

        tx.commit().map_err(|e| format!("commit: {e}"))?;
        Ok(())
    }

    /// 查询某账户的交易记录（游标分页）。 / Query the transaction record of an account (cursor paging).
    pub fn query_tx_records(
        conn: &mut Client,
        genesis: &str,
        account_id: &str,
        before_id: Option<i64>,
        tx_type_filter: Option<&str>,
        limit: i64,
    ) -> Result<Vec<TxRecordRow>, String> {
        // 无可信锚点的旧历史不能继续作为完整钱包流水返回。 / The old history without a reliable anchor point cannot continue to be returned as a complete wallet.
        let verified: bool = conn.query_one(crate::db::sql::index::QUERY_TX_RECORDS_SELECT, &[&WALLET_INDEX_KEY,&genesis]).map_err(|e| e.to_string())?.get(0);
        if !verified {
            return Err("wallet history is unverified; explicit historical repair required".into());
        }
        // 动态构建 SQL 以支持可选的 tx_type 筛选 / Dynamically build SQL to support optional tx_type filtering
        let mut sql = String::from(
            crate::db::sql::index::QUERY_TX_RECORDS_SELECT_2,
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
    pub struct TxRecordRow {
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

}

/// Passkey 凭证、短时仪式和一次性断言的存储。验证规则由认证模块负责。
pub mod passkey {
    use chrono::{DateTime, Utc};
    use postgres::GenericClient;

    pub struct PasskeySubject<'a> {
        pub person_cid: &'a str,
        pub epoch: &'a str,
        pub account_id: &'a str,
        pub institution_cid_number: &'a str,
    }

    pub fn insert_credential_conn(
        conn: &mut impl GenericClient,
        id: &str,
        subject: PasskeySubject<'_>,
        passkey: &impl serde::Serialize,
    ) -> Result<(), String> {
        let data = serde_json::to_value(passkey).map_err(|e| e.to_string())?;
        let count=conn.execute(crate::db::sql::auth::INSERT_CREDENTIAL_CONN_INSERT,&[&id,&subject.person_cid,&subject.epoch,&subject.account_id,&data]).map_err(|e|e.to_string())?;
        if count != 1 {
            return Err("http:forbidden:credential belongs to another person binding".into());
        }
        Ok(())
    }
    pub fn list_credentials_conn(
        conn: &mut impl GenericClient,
        subject: PasskeySubject<'_>,
    ) -> Result<Vec<serde_json::Value>, String> {
        conn.query(crate::db::sql::auth::LIST_CREDENTIALS_CONN_SELECT,
            &[&subject.person_cid, &subject.epoch, &subject.account_id])
            .map(|rows| rows.into_iter().map(|row| row.get(0)).collect())
            .map_err(|error| error.to_string())
    }
    pub fn update_credential_conn(
        conn: &mut impl GenericClient,
        id: &str,
        subject: PasskeySubject<'_>,
        passkey: &impl serde::Serialize,
    ) -> Result<(), String> {
        let data = serde_json::to_value(passkey).map_err(|e| e.to_string())?;
        conn.execute(crate::db::sql::auth::UPDATE_CREDENTIAL_CONN_UPDATE,&[&id,&data,&subject.person_cid,&subject.epoch,&subject.account_id]).map_err(|e|e.to_string())?;
        Ok(())
    }
    pub fn insert_ceremony_conn(
        conn: &mut impl GenericClient,
        id: &str,
        subject: PasskeySubject<'_>,
        kind: &str,
        state: &serde_json::Value,
        expires: DateTime<Utc>,
    ) -> Result<(), String> {
        conn.execute(crate::db::sql::auth::INSERT_CEREMONY_CONN_INSERT,&[&id,&subject.person_cid,&subject.epoch,&subject.account_id,&subject.institution_cid_number,&kind,state,&expires]).map_err(|e|e.to_string())?;
        Ok(())
    }
    pub fn take_ceremony_conn(
        conn: &mut impl GenericClient,
        id: &str,
        subject: PasskeySubject<'_>,
        kind: &str,
        now: DateTime<Utc>,
    ) -> Result<Option<serde_json::Value>, String> {
        conn.query_opt(crate::db::sql::auth::TAKE_CEREMONY_CONN_DELETE,&[&id,&subject.person_cid,&subject.epoch,&subject.account_id,&subject.institution_cid_number,&kind,&now]).map(|r|r.map(|r|r.get(0))).map_err(|e|e.to_string())
    }
    pub fn insert_assertion_conn(
        conn: &mut impl GenericClient,
        id: &str,
        subject: PasskeySubject<'_>,
        expires: DateTime<Utc>,
    ) -> Result<(), String> {
        conn.execute(crate::db::sql::auth::INSERT_ASSERTION_CONN_INSERT,&[&id,&subject.person_cid,&subject.epoch,&subject.account_id,&subject.institution_cid_number,&expires]).map_err(|e|e.to_string())?;
        Ok(())
    }
    pub fn has_credential_conn(
        conn: &mut impl GenericClient,
        subject: PasskeySubject<'_>,
    ) -> Result<bool, String> {
        conn.query_one(crate::db::sql::auth::HAS_CREDENTIAL_CONN_SELECT,&[&subject.person_cid,&subject.epoch,&subject.account_id]).map(|r|r.get(0)).map_err(|e|e.to_string())
    }
    /// 只消费当前人员绑定和所选机构岗位的断言；事务回滚会保留它。 / Only consume the assertions of the current personnel binding and the selected institutional position; the transaction rollback will keep it.
    pub fn consume_assertion_conn(
        conn: &mut impl GenericClient,
        id: &str,
        subject: PasskeySubject<'_>,
        now: DateTime<Utc>,
    ) -> Result<bool, String> {
        conn.query_opt(crate::db::sql::auth::CONSUME_ASSERTION_CONN_DELETE,&[&id,&subject.person_cid,&subject.epoch,&subject.account_id,&subject.institution_cid_number,&now]).map(|r|r.is_some()).map_err(|e|e.to_string())
    }
    pub fn cleanup_passkey_state_conn(
        conn: &mut impl GenericClient,
        now: DateTime<Utc>,
    ) -> Result<(), String> {
        conn.execute(crate::db::sql::auth::CLEANUP_PASSKEY_STATE_CONN_DELETE, &[&now])
            .map_err(|e| e.to_string())?;
        conn.execute(crate::db::sql::auth::CLEANUP_PASSKEY_STATE_CONN_DELETE_2, &[&now])
            .map_err(|e| e.to_string())?;
        Ok(())
    }
}


/// 公权机构投影的 PostgreSQL 存储。链数据校验和同步调度由调用模块负责。
pub mod government_projection {
    use crate::postgres_error_text;
    use serde::Serialize;

    pub fn normalized_city_code(city_code: &str) -> Option<String> {
        let trimmed = city_code.trim();
        (!trimmed.is_empty() && trimmed != "000").then(|| trimmed.to_string())
    }

    const PROJECTION_KEY_PUBLIC_GOV: &str = "public-gov";
    const GOV_SOURCE_CHAIN: &str = "CHAIN";

    #[derive(Debug, Clone, Default, Serialize)]
    #[serde(rename_all = "camelCase")]
    pub struct GovChainProjectionReport {
        pub chain_institutions: usize,
        pub chain_accounts: usize,
        pub local_institutions: i64,
        pub local_accounts: i64,
        pub institution_rows_changed: u64,
        pub account_rows_changed: u64,
        pub obsolete_subjects_removed: u64,
        pub obsolete_accounts_removed: u64,
        pub chain_genesis_hash: String,
    }

    #[derive(Debug, Clone, Serialize)]
    #[serde(rename_all = "camelCase")]
    pub struct ChainProjectionSnapshot {
        pub chain_genesis_hash: String,
        pub chain_block_hash: String,
        pub chain_block_number: Option<i64>,
        pub synced_at: String,
        pub item_count: i64,
        pub account_count: i64,
    }

    #[derive(Debug, Clone)]
    pub struct ChainInstitutionProjection {
        pub cid_number: String,
        pub full_name: String,
        pub short_name: String,
        pub full_name_zh: String,
        pub short_name_zh: String,
        pub full_name_en: String,
        pub short_name_en: String,
        pub category: &'static str,
        pub p1: String,
        pub province_code: String,
        pub city_code: String,
        pub town_code: String,
        pub institution_code: String,
        pub education_type: Option<String>,
        pub family_name: Option<String>,
        pub given_name: Option<String>,
        pub representative_cid: Option<String>,
        pub representative_account: Option<String>,
    }

    #[derive(Debug, Clone)]
    pub struct ChainAccountProjection {
        pub cid_number: String,
        pub province_code: String,
        pub city_code: Option<String>,
        pub account_name: String,
        pub account_id: String,
    }


    pub fn snapshot(conn: &mut postgres::Client) -> Result<Option<ChainProjectionSnapshot>, String> {
    let row = conn
        .query_opt(
            crate::db::sql::index::CURRENT_CHAIN_PROJECTION_SNAPSHOT_SELECT,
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
    }

    pub fn ready(conn: &mut postgres::Client) -> Result<bool, String> {
    let row = conn
        .query_one(
            crate::db::sql::index::CHAIN_PROJECTION_READY_SELECT,
            &[&PROJECTION_KEY_PUBLIC_GOV],
        )
        .map_err(|e| {
            format!(
                "query chain projection readiness failed: {}",
                postgres_error_text(&e)
            )
        })?;
    Ok(row.get(0))
    }

    pub fn matches_anchor(conn: &mut postgres::Client, chain_genesis_hash: &str, block_hash: &str, block_number: i64)
        -> Result<bool, String> {
    let row = conn
        .query_opt(
            crate::db::sql::index::CHAIN_PROJECTION_MATCHES_CURRENT_HEAD_BLOCKING_SELECT,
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
        && stored_block_hash == block_hash
        && stored_block_number == Some(block_number)
        && item_count > 0
        && account_count > 0)
    }
    pub fn write_projection(
        conn: &mut postgres::Client,
        chain_genesis_hash: String,
        block_hash: String,
        block_number: i64,
        institutions: Vec<ChainInstitutionProjection>,
        accounts: Vec<ChainAccountProjection>,
    ) -> Result<GovChainProjectionReport, String> {
        if institutions.is_empty() {
            return Err("chain public institution projection is empty".to_string());
        }
        let chain_institutions = institutions.len();
        let chain_accounts = accounts.len();
            let mut tx = conn.transaction().map_err(|e| {
                format!(
                    "begin gov chain projection sync failed: {}",
                    postgres_error_text(&e)
                )
            })?;
            tx.batch_execute(
                crate::db::sql::index::WRITE_CHAIN_PROJECTION_CREATE,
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
                    crate::db::sql::index::WRITE_CHAIN_PROJECTION_DELETE,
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
                crate::db::sql::index::WRITE_CHAIN_PROJECTION_INSERT,
                &[
                    &PROJECTION_KEY_PUBLIC_GOV,
                    &chain_genesis_hash,
                    &block_hash,
                    &block_number,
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
            crate::db::sql::index::INSERT_TMP_CIDS_INSERT,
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
        crate::db::sql::index::INSERT_TMP_ACCOUNTS_INSERT,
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
                crate::db::sql::index::UPSERT_INSTITUTION_CHUNK_SELECT,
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
            crate::db::sql::index::UPSERT_INSTITUTION_CHUNK_INSERT,
            &[&cids, &province_codes, &city_codes],
        )
        .map_err(|e| format!("upsert chain gov ids failed: {}", postgres_error_text(&e)))?;

        let changed = tx
            .execute(
                crate::db::sql::index::UPSERT_INSTITUTION_CHUNK_INSERT_2,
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
            crate::db::sql::index::UPSERT_INSTITUTION_CHUNK_INSERT_3,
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
            crate::db::sql::index::UPSERT_ACCOUNT_CHUNK_INSERT,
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
                crate::db::sql::index::DELETE_OBSOLETE_CHAIN_INSTITUTIONS_SELECT,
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
                crate::db::sql::index::DELETE_OBSOLETE_CHAIN_INSTITUTIONS_DELETE,
                &[&province_code, &cid_number],
            )
            .map_err(|e| {
                format!(
                    "delete obsolete chain accounts failed: {}",
                    postgres_error_text(&e)
                )
            })?;
            tx.execute(
                crate::db::sql::index::DELETE_OBSOLETE_CHAIN_INSTITUTIONS_DELETE_2,
                &[&province_code, &cid_number],
            )
            .map_err(|e| {
                format!(
                    "delete obsolete chain gov row failed: {}",
                    postgres_error_text(&e)
                )
            })?;
            tx.execute(
            crate::db::sql::index::DELETE_OBSOLETE_CHAIN_INSTITUTIONS_DELETE_3,
            &[&province_code, &cid_number],
        )
        .map_err(|e| {
            format!(
                "delete obsolete chain subject failed: {}",
                postgres_error_text(&e)
            )
        })?;
            tx.execute(
                crate::db::sql::index::DELETE_OBSOLETE_CHAIN_INSTITUTIONS_DELETE_4,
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
                crate::db::sql::index::COUNT_CHAIN_INSTITUTIONS_SELECT,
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
                crate::db::sql::index::COUNT_CHAIN_ACCOUNTS_SELECT,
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

}


/// 本地岗位的存储和版本事务。机构审批和链上任职由调用方核验。
pub mod roles {
    use crate::db::sql::roles as sql;
    use postgres::{Client, GenericClient};
    use serde::{Deserialize, Serialize};

    #[derive(Clone, Debug, Serialize, Deserialize)]
    #[serde(rename_all = "camelCase", deny_unknown_fields)]
    pub struct LocalRole {
        pub code: String,
        pub name: String,
        pub permissions: Vec<String>,
        pub people: Vec<String>,
    }

    pub enum LocalRoleChange {
        Create(LocalRole),
        Update(LocalRole),
        Delete(String),
    }

    pub fn member_roles(conn: &mut impl GenericClient, binding: &str, cid: &str, person: &str)
        -> Result<Vec<String>, String>
    {
        conn.query(sql::MEMBERSHIPS_SELECT, &[&binding, &cid, &person])
            .map(|rows| rows.iter().map(|row| row.get(0)).collect())
            .map_err(|error| error.to_string())
    }

    pub fn permissions(conn: &mut impl GenericClient, binding: &str, cid: &str, roles: &[&str], person: &str)
        -> Result<Vec<String>, String>
    {
        conn.query(sql::PERMISSIONS_SELECT, &[&binding, &cid, &roles, &person])
            .map(|rows| rows.iter().map(|row| row.get(0)).collect())
            .map_err(|error| error.to_string())
    }

    pub fn list(conn: &mut impl GenericClient, binding: &str, cid: &str) -> Result<Vec<LocalRole>, String> {
        conn.query(sql::LIST_SELECT, &[&binding, &cid])
            .map(|rows| rows.iter().map(|row| LocalRole {
                code: row.get(0), name: row.get(1), permissions: row.get(2), people: row.get(3),
            }).collect())
            .map_err(|error| error.to_string())
    }

    pub fn revision(conn: &mut impl GenericClient, binding: &str, cid: &str) -> Result<i64, String> {
        conn.query_opt(sql::REVISION_SELECT, &[&binding, &cid])
            .map(|row| row.map_or(0, |row| row.get(0))).map_err(|error| error.to_string())
    }

    pub fn write_change(conn: &mut Client, cid: &str, binding: &str, expected: i64, change: LocalRoleChange)
        -> Result<bool, String>
    {
        use super::authentication;
        let mut tx = conn.transaction().map_err(|e| e.to_string())?;
        authentication::lock_node_binding_conn(&mut tx)?;
        if !authentication::get_active_node_binding_conn(&mut tx)?.is_some_and(|current|
            current.binding_id == binding && current.institution_cid_number == cid
        ) || revision(&mut tx, binding, cid)? != expected {
            return Ok(false);
        }
        tx.execute(sql::WRITE_CHANGE_INSERT, &[&binding, &cid]).map_err(|e| e.to_string())?;
        let changed = match change {
            LocalRoleChange::Create(role) => tx.execute(sql::WRITE_CHANGE_INSERT_2,
                &[&binding, &cid, &role.code, &role.name, &role.permissions, &role.people]),
            LocalRoleChange::Update(role) => tx.execute(sql::WRITE_CHANGE_UPDATE,
                &[&binding, &cid, &role.code, &role.name, &role.permissions, &role.people]),
            LocalRoleChange::Delete(code) => tx.execute(sql::WRITE_CHANGE_DELETE, &[&binding, &cid, &code]),
        }.map_err(|e| e.to_string())?;
        if changed != 1 { return Ok(false); }
        tx.commit().map_err(|e| e.to_string())?;
        Ok(true)
    }
}
