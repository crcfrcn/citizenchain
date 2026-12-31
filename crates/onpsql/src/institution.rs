//! 节点共享 PostgreSQL 实例与按主体 CID 和模块选择业务库。

use crate::db::{self, ConnectionClass, Pool, embedded};
use postgres::Config;
#[cfg(test)]
use postgres::NoTls;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex, Weak},
    time::{Duration, Instant},
};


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

    pub fn data_dir(&self) -> &std::path::Path {
        &self.config.data
    }

    pub fn port(&self) -> u16 {
        self.config.port
    }

    pub fn maintenance_url(&self) -> String {
        self.config.maintenance()
    }
}

impl Drop for Cluster {
    fn drop(&mut self) {
        if self.owned {
            embedded::stop(&self.config);
        }
    }
}

/// 个人和机构按主体 CID 与模块分库。这里校验主体类型，调用方仍须核验链上权限。
#[derive(Clone, Copy)]
pub enum Application {
    Personal,
    Public,
    Private,
    Registry,
    Courtyard,
    Legislation,
    Judicial,
    CitizenPay,
    Food,
    Hotel,
    Ticket,
    Tour,
    Factory,
    Offbank,
}

impl Application {
    pub fn schema(self) -> &'static str {
        match self {
            Self::Food => "module_tuyufood",
            Self::Hotel => "module_tuyuhotel",
            Self::Factory => "module_tuyufactory",
            Self::Ticket | Self::Tour | Self::Offbank | Self::Personal | Self::Public | Self::Private
            | Self::Registry | Self::Courtyard | Self::Legislation | Self::Judicial | Self::CitizenPay => "public",
        }
    }

    pub fn module(self) -> &'static str {
        match self {
            Self::Personal => "personal",
            Self::Public => "public",
            Self::Private => "private",
            Self::Registry => "registry",
            Self::Courtyard => "courtyard",
            Self::Legislation => "legislation",
            Self::Judicial => "judicial",
            Self::CitizenPay => "citizenpay",
            Self::Food => "tuyufood",
            Self::Hotel => "tuyuhotel",
            Self::Ticket => "tuyuticket",
            Self::Tour => "tuyutour",
            Self::Factory => "tuyufactory",
            Self::Offbank => "offbank",
        }
    }

    pub fn from_module(id: &str) -> Result<Self, String> {
        [Self::Personal, Self::Public, Self::Private, Self::Registry, Self::Courtyard, Self::Judicial, Self::Legislation,
         Self::CitizenPay, Self::Offbank, Self::Food, Self::Tour, Self::Ticket, Self::Factory, Self::Hotel]
            .into_iter().find(|app| app.module() == id).ok_or_else(|| "未知数据库模块".into())
    }

    fn commercial(self) -> bool {
        matches!(self, Self::Food | Self::Hotel | Self::Ticket | Self::Tour | Self::Factory)
    }

    /// 仅接收规范 CID。个人多签账户不能充当人员或机构主体。
    pub fn database(self, cid: &str) -> Result<String, String> {
        use genesis::cid::code::{is_person_code, is_personal_code};
        let parts = genesis::cid::number::parse_cid_number_parts(cid).map_err(|_| "主体 CID 格式无效")?;
        let person = is_person_code(&parts.institution);
        if cid.trim() != cid || is_personal_code(&parts.institution) {
            return Err("无效的数据库主体".into());
        }
        match self {
            Self::Courtyard if parts.institution != genesis::cid::code::PRS
                || !genesis::cid::country::country_zf::COUNTRY_ZF.iter().any(|row| row.cid_number == cid) => {
                return Err("总统府模块仅接受总统府主体".into());
            }
            Self::Personal if !person => return Err("个人应用需要人员 CID".into()),
            Self::Personal => {}
            Self::CitizenPay if person => {
                genesis::accounts::derive_personal_pay_account(cid.as_bytes(), genesis::core_const::CC58_FORMAT)
                    .ok_or("个人公民付需要公民或居民 CID")?;
            }
            _ if person => return Err("该模块需要机构 CID".into()),
            _ => {}
        }
        let name = format!("{cid}_{}", self.module());
        if name.len() > 63 || name.contains('"') {
            return Err("模块数据库名称无效".into());
        }
        Ok(name)
    }

    fn role(self, cid: &str) -> Result<String, String> {
        // 数据库保留标准 CID，登录角色使用不含标点的受限标识符。
        let digest = Sha256::digest(self.database(cid)?.as_bytes());
        // PostgreSQL 标识符最多 63 字节。清算行角色使用 8 字节前缀和 54 个十六进制字符。
        let (prefix, size) = if matches!(self, Self::Offbank) {
            ("offbank", 27)
        } else if self.commercial() {
            ("tuyu", 28)
        } else {
            ("module", 28)
        };
        Ok(format!("{prefix}_{}", hex::encode(&digest[..size])))
    }

}

fn auth_role(name: &str) -> String {
    format!("auth_{}", hex::encode(&Sha256::digest(name.as_bytes())[..28]))
}

fn site_marker(name: &str) -> String {
    if name.ends_with("_offbank") {
        format!("offbank:{name}")
    } else if name.rsplit_once('_').is_some_and(|(_, module)| module.starts_with("tuyu")) {
        format!("tuyu:{name}")
    } else {
        format!("module:{name}")
    }
}

pub(crate) fn verify_site(client: &mut postgres::Client, name: &str) -> Result<(), String> {
        let marker = client.query_one("SELECT shobj_description(oid,'pg_database') FROM pg_database
            WHERE datname=current_database() AND datname=$1 AND pg_get_userbyid(datdba)=current_user", &[&name])
            .map_err(|e| e.to_string())?.get::<_, Option<String>>(0);
        if marker != Some(site_marker(name)) {
            return Err("途遇数据库归属不符".into());
        }
    Ok(())
}

pub struct ApplicationDatabase {
    pub host: String,
    pub port: u16,
    pub name: String,
    pub role: String,
}

/// 按应用和创世链隔离登记与登录状态。机构业务库仍按已核实 CID 选择。
pub struct ApplicationStore<'a> {
    db: Pool,
    subject: String,
    module: &'a str,
    chain: String,
}

impl ApplicationStore<'_> {
    const REGISTRATION: &'static str = "CREATE TABLE IF NOT EXISTS onapp.registration (
        request_id TEXT PRIMARY KEY, module_id TEXT NOT NULL, flow_id TEXT NOT NULL,
        chain_hash TEXT NOT NULL, nonce_value BIGINT NOT NULL, signing_hash TEXT NOT NULL,
        expires_at BIGINT NOT NULL, state_data JSONB, attempt_data JSONB
    );";

    pub fn initialize(&self) -> Result<(), String> {
        self.db.with_client(|db| {
            if self.module != Application::Personal.module() {
                db.batch_execute(
                "CREATE TABLE IF NOT EXISTS onapp.challenge (
                request_id TEXT PRIMARY KEY, module_id TEXT NOT NULL, flow_id TEXT NOT NULL,
                chain_hash TEXT NOT NULL, institution_cid TEXT NOT NULL, account_id TEXT NOT NULL,
                expires_at BIGINT NOT NULL
             );
             CREATE TABLE IF NOT EXISTS onapp.session (
                token_hash TEXT PRIMARY KEY, module_id TEXT NOT NULL, chain_hash TEXT NOT NULL,
                institution_cid TEXT NOT NULL, account_id TEXT NOT NULL, expires_at BIGINT NOT NULL
             );",
                ).map_err(|error| error.to_string())?;
            }
            db.batch_execute(Self::REGISTRATION).map_err(|error| error.to_string())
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
        if cid != self.subject { return Err("挑战主体不匹配".into()); }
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

    pub fn begin_personal_registration(
        &self, id: &str, flow: &str, nonce: u32, signing_hash: &str, expires: i64,
        state: &serde_json::Value, attempt: &serde_json::Value,
    ) -> Result<bool, String> {
        if self.module != Application::Personal.module() { return Err("登记模块不匹配".into()); }
        self.db.with_client(|db| db.execute(
            "INSERT INTO onapp.registration(request_id,module_id,flow_id,chain_hash,nonce_value,signing_hash,expires_at,state_data,attempt_data)
             VALUES($1,$2,$3,$4,$5,$6,$7,$8,$9) ON CONFLICT(request_id) DO NOTHING",
            &[&id, &self.module, &flow, &self.chain, &i64::from(nonce), &signing_hash, &expires, &state, &attempt],
        ).map(|count| count == 1).map_err(|error| error.to_string()))
    }

    pub fn update_personal_registration(
        &self, id: &str, flow: &str, hash: &str, result: &serde_json::Value,
    ) -> Result<(), String> {
        if self.module != Application::Personal.module() { return Err("登记模块不匹配".into()); }
        self.db.with_client(|db| db.execute(
            "UPDATE onapp.registration SET attempt_data=attempt_data || $6::jsonb
             WHERE request_id=$1 AND module_id=$2 AND flow_id=$3 AND chain_hash=$4
               AND attempt_data->>'hash'=$5 AND attempt_data->'result' IS NULL",
            &[&id, &self.module, &flow, &self.chain, &hash, &result],
        ).map(|_| ()).map_err(|error| error.to_string()))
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

/// 实例连接只用于目录和建库。业务连接按完整库名缓存，禁止回退到维护库。
#[derive(Clone)]
pub struct Store {
    fixture: Option<Pool>,
    config: Config,
    pools: Arc<StorePools>,
    scope: Arc<()>,
}

type HealthResult = Option<(Instant, Result<(), String>)>;

#[derive(Default)]
struct StorePools {
    connections: Mutex<BTreeMap<String, Pool>>,
    health: Mutex<HealthResult>,
}

// A URL is retained only while a store for that same login is in use.
static STORES: Mutex<BTreeMap<String, Weak<StorePools>>> = Mutex::new(BTreeMap::new());

tokio::task_local! {
    static MODULE_SCOPE: (Arc<()>, Pool);
}

impl Store {
    pub fn open(url: &str) -> Result<Self, String> {
        if !crate::database_url_targets_local_host_only(url)? {
            return Err("数据库实例必须位于本机".into());
        }
        let mut config = url.parse::<Config>().map_err(|error| error.to_string())?;
        config.dbname("postgres");
        let mut stores = STORES.lock().map_err(|_| "PostgreSQL 连接池不可用")?;
        stores.retain(|_, store| store.strong_count() != 0);
        let pools = if let Some(pools) = stores.get(url).and_then(Weak::upgrade) {
            pools
        } else {
            let pools = Arc::new(StorePools::default());
            stores.insert(url.to_owned(), Arc::downgrade(&pools));
            pools
        };
        Ok(Self { config, fixture: None, pools, scope: Arc::default() })
    }

    #[doc(hidden)]
    pub fn isolated(config: Config) -> Result<Self, String> {
        let fixture = Pool::connect(config.clone(), true)?;
        Ok(Self { config, fixture: Some(fixture), pools: Arc::default(), scope: Arc::default() })
    }

    #[doc(hidden)]
    pub fn empty() -> Self {
        Self { config: Config::new(), fixture: Some(Pool::empty()), pools: Arc::default(), scope: Arc::default() }
    }

    pub fn is_routed(&self) -> bool { self.fixture.is_none() }

    pub fn isolated_pool(&self) -> Option<Pool> { self.fixture.clone() }

    /// 维护连接不交给业务回调，只在内部查询实例目录。
    fn catalog<R: Send>(&self, read: impl FnOnce(&mut postgres::Client) -> Result<R,String> + Send) -> Result<R,String> {
        std::thread::scope(|s| s.spawn(|| {
            let mut conn = db::connect(&self.config, ConnectionClass::Maintenance)?;
            read(&mut conn)
        }).join().map_err(|_| "读取模块目录失败".to_owned())?)
    }

    pub fn check_health(&self) -> Result<(), String> {
        if let Some(pool) = &self.fixture {
            return pool.with_client(|conn| conn.simple_query("SELECT 1").map(|_| ()).map_err(|error| error.to_string()));
        }
        let mut last = self.pools.health.lock().map_err(|_| "PostgreSQL 健康检查不可用")?;
        if let Some((_, result)) = last.as_ref().filter(|(at, _)| at.elapsed() < Duration::from_secs(1)) {
            return result.clone();
        }
        let mut config = self.config.clone();
        let options = format!("{} -c statement_timeout=500", config.get_options().unwrap_or(""));
        config.connect_timeout(Duration::from_secs(1)).options(options.trim());
        let result = std::thread::scope(|scope| scope.spawn(|| {
            let mut conn = db::connect(&config, ConnectionClass::Health)?;
            conn.simple_query("SELECT 1").map(|_| ()).map_err(|error| db::postgres_error_text(&error))
        }).join().map_err(|_| "PostgreSQL 健康检查失败".to_owned())?);
        *last = Some((Instant::now(), result.clone()));
        result
    }

    pub fn subjects(&self, module: Application) -> Result<Vec<String>, String> {
        if !self.is_routed() { return Ok(Vec::new()); }
        let suffix = format!("_{}", module.module());
        self.catalog(|conn| {
            let rows = conn.query("SELECT datname,shobj_description(oid,'pg_database')
                FROM pg_database WHERE right(datname::text,length($1::text))=$1 AND datallowconn
                AND pg_get_userbyid(datdba)=current_user ORDER BY datname", &[&suffix])
                .map_err(|e| e.to_string())?;
            let mut subjects = Vec::new();
            for row in rows {
                let name: String = row.get(0);
                let Some(cid) = name.strip_suffix(&suffix) else { continue };
                if module.database(cid).as_deref() == Ok(name.as_str())
                    && row.get::<_, Option<String>>(1) == Some(site_marker(&name)) {
                    subjects.push(cid.to_owned());
                }
            }
            Ok(subjects)
        })
    }

    #[track_caller]
    pub fn with_scoped_client<R: Send>(
        &self,
        fallback: &Pool,
        call: impl FnOnce(&mut postgres::Client) -> Result<R, String> + Send,
    ) -> Result<R, String> {
        let pool = MODULE_SCOPE.try_with(|(instance, pool)| {
            Arc::ptr_eq(instance, &self.scope).then(|| pool.clone())
        }).ok().flatten().unwrap_or_else(|| fallback.clone());
        pool.with_client(call)
    }

    /// 只在验证主体后创建模块库。令牌、回执等查找只能打开既有库。
    pub async fn scope<T>(&self, cid: &str, module: Application, call: impl std::future::Future<Output = T>) -> Result<T, String> {
        let store = self.clone();
        let cid = cid.to_owned();
        let pool = tokio::task::spawn_blocking(move || store.subject(&cid, module))
            .await.map_err(|error| error.to_string())??;
        Ok(MODULE_SCOPE.scope((self.scope.clone(), pool), call).await)
    }

    pub fn application<'a>(&self, cid: &str, module: &'a str, chain: String, create: bool) -> Result<ApplicationStore<'a>, String> {
        let app = Application::from_module(module)?;
        if !app.commercial() && !matches!(app, Application::Private | Application::Offbank | Application::Personal) {
            return Err("该模块不使用商业登记或工作台认证".into());
        }
        let db = if let Some(pool) = &self.fixture {
            pool.clone()
        } else {
            let name = app.database(cid)?;
            if create {
                self.prepare_database(app, cid, None)?;
            }
            let key = format!("auth:{name}");
            let mut pools = self.pools.connections.lock().map_err(|_| "模块认证连接不可用")?;
            if let Some(pool) = pools.get(&key) { pool.clone() } else {
                let role = auth_role(&name);
                self.verify_database(&name, Some(&role))?;
                let mut config = self.config.clone();
                config.dbname(&name);
                let pool = Pool::connect_module(config, name, role)?;
                pools.insert(key, pool.clone());
                pool
            }
        };
        if create && self.fixture.is_some() {
            db.with_client(|conn| conn.batch_execute("CREATE SCHEMA IF NOT EXISTS onapp").map_err(|e|e.to_string()))?;
        }
        let records = ApplicationStore { db, module, chain, subject: cid.to_owned() };
        if create { records.initialize()?; }
        Ok(records)
    }

    /// 按 CID 和模块建库。受限登录角色只获得目标库连接和业务建表权限。
    pub fn application_database(
        &self,
        application: Application,
        cid: &str,
        secret: &str,
    ) -> Result<ApplicationDatabase, String> {
        if !application.commercial() {
            return Err("仅商业站点可领取数据库登录凭据".into());
        }
        self.prepare_database(application, cid, Some(secret))
    }

    /// 清算组件在最终块验权后调用，数据库角色不允许外部登录。
    pub fn offbank(&self, cid: &str) -> Result<Pool, String> {
        let db = self.prepare_database(Application::Offbank, cid, None)?;
        self.offbank_pool(db.name, db.role, false)
    }

    /// 注销预核与经营报表只连接已存在且归属正确的清算库，不准备库、角色或账本。
    pub fn offbank_reader(&self, cid: &str) -> Result<Pool, String> {
        if !self.is_routed() { return Err("缺少清算库路由".into()); }
        let name=Application::Offbank.database(cid)?;
        let role=Application::Offbank.role(cid)?;
        self.offbank_pool(name, role, true)
    }

    fn offbank_pool(&self, name: String, role: String, read_only: bool) -> Result<Pool, String> {
        let key = format!("offbank:{read_only}:{name}");
        let mut pools = self.pools.connections.lock().map_err(|_| "清算库连接池不可用")?;
        if let Some(pool) = pools.get(&key) {
            return Ok(pool.clone());
        }
        if read_only {
            self.verify_database(&name, Some(&role))?;
        }
        let mut config = self.config.clone();
        config.dbname(&name);
        if read_only {
            let options = format!("{} -c default_transaction_read_only=on", config.get_options().unwrap_or(""));
            config.options(options.trim());
        }
        let pool = Pool::connect_module(config, name, role)?;
        pools.insert(key, pool.clone());
        Ok(pool)
    }

    fn verify_database(&self, name: &str, role: Option<&str>) -> Result<(), String> {
        self.catalog(|conn| {
            let owned: bool = conn.query_one(
                "SELECT EXISTS (SELECT 1 FROM pg_database WHERE datname=$1 AND datallowconn
                    AND pg_get_userbyid(datdba)=current_user AND shobj_description(oid,'pg_database')=$2)
                    AND ($3::text IS NULL OR EXISTS (SELECT 1 FROM pg_roles WHERE rolname=$3))",
                &[&name, &site_marker(name), &role],
            ).map_err(|error| db::postgres_error_text(&error))?.get(0);
            if owned { Ok(()) } else { Err("未开通该主体模块或数据库归属不符".into()) }
        })
    }

    fn prepare_database(&self, application: Application, cid: &str, secret: Option<&str>) -> Result<ApplicationDatabase, String> {
        if !self.is_routed() {
            return Err("应用站点需要按机构分库".into());
        }
        if secret.is_some() && !application.commercial() {
            return Err("模块数据库授权方式不匹配".into());
        }
        if secret.is_some_and(|s| s.len() != 64 || !s.bytes().all(|byte| byte.is_ascii_hexdigit())) {
            return Err("应用数据库凭据格式无效".into());
        }
        let name = application.database(cid)?;
        let role = application.role(cid)?;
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
        std::thread::scope(|scope| scope.spawn(|| -> Result<(), String> {
            // CREATE DATABASE 不能放在事务中；使用独占连接持锁，所有返回路径均由断开连接释放。
            let (mut admin, connect_target) = db::connect_for_setup(&self.config, &target)?;
            admin.query_one("SELECT pg_advisory_lock(hashtextextended($1,0))", &[&name])
                .map_err(|e| e.to_string())?;
            let marker = site_marker(&name);
            let existing = admin.query_opt(
                "SELECT pg_get_userbyid(datdba)=current_user, shobj_description(oid,'pg_database')
                 FROM pg_database WHERE datname=$1", &[&name]).map_err(|e| e.to_string())?;
            if let Some(row) = existing {
                if !row.get::<_, bool>(0) || row.get::<_, Option<String>>(1).as_deref() != Some(marker.as_str()) {
                    return Err("途遇数据库归属不符".into());
                }
            } else {
                admin.batch_execute(&format!(r#"CREATE DATABASE "{name}" ALLOW_CONNECTIONS false"#))
                    .map_err(|e| e.to_string())?;
                admin.batch_execute(&format!(r#"REVOKE ALL ON DATABASE "{name}" FROM PUBLIC;
                    COMMENT ON DATABASE "{name}" IS '{marker}';
                    ALTER DATABASE "{name}" ALLOW_CONNECTIONS true"#)).map_err(|e| e.to_string())?;
            }
            let mut client = connect_target()?;
            let mut tx = client.transaction().map_err(|e| e.to_string())?;
            // 工作台只连接 onapp 认证结构。专用角色不能读取同库清算账本或站点表。
            if secret.is_none() && (application.commercial() || matches!(application, Application::Offbank | Application::Private | Application::Personal)) {
                let auth = auth_role(&name);
                if let Some(row) = tx.query_opt(
                    "SELECT NOT (rolcanlogin OR rolsuper OR rolcreatedb OR rolcreaterole OR rolreplication OR rolbypassrls)
                       AND shobj_description(oid,'pg_authid')=$2 AND NOT EXISTS
                       (SELECT 1 FROM pg_auth_members WHERE member=pg_roles.oid)
                     FROM pg_roles WHERE rolname=$1", &[&auth, &marker]).map_err(|e| e.to_string())? {
                    if row.get::<_, Option<bool>>(0) != Some(true) { return Err("认证角色归属无效".into()); }
                } else {
                    tx.batch_execute(&format!("CREATE ROLE {auth} NOLOGIN NOINHERIT;
                        COMMENT ON ROLE {auth} IS '{marker}'")).map_err(|e|e.to_string())?;
                }
                tx.batch_execute(&format!(r#"CREATE SCHEMA IF NOT EXISTS onapp AUTHORIZATION {auth};
                    REVOKE ALL ON SCHEMA onapp FROM PUBLIC;
                    GRANT CONNECT ON DATABASE "{name}" TO {auth}"#)).map_err(|e|e.to_string())?;
                if !tx.query_one("SELECT pg_get_userbyid(nspowner)=$1 FROM pg_namespace WHERE nspname='onapp'",
                    &[&auth]).map_err(|e|e.to_string())?.get::<_,bool>(0) {
                    return Err("认证结构归属无效".into());
                }
            }
            if secret.is_none() && application.commercial() {
                // 自主登记或登录先于业务站点初始化。节点认证表与商业站点角色隔离。
                tx.batch_execute("REVOKE ALL ON SCHEMA public FROM PUBLIC").map_err(|e|e.to_string())?;
                return tx.commit().map_err(|e| e.to_string());
            }
            if let Some(row) = tx.query_opt(
                "SELECT rolcanlogin=$3 AND NOT (rolsuper OR rolcreatedb OR rolcreaterole OR rolreplication OR rolbypassrls)
                    AND shobj_description(oid,'pg_authid')=$2 AND NOT EXISTS
                    (SELECT 1 FROM pg_auth_members WHERE member=pg_roles.oid)
                 FROM pg_roles WHERE rolname=$1", &[&role, &marker, &secret.is_some()]).map_err(|e| e.to_string())? {
                if row.get::<_, Option<bool>>(0) != Some(true) {
                    return Err("途遇数据库角色归属不符".into());
                }
            } else {
                let login = if secret.is_some() { "LOGIN" } else { "NOLOGIN" };
                tx.batch_execute(&format!("CREATE ROLE {role} {login} NOINHERIT;
                    COMMENT ON ROLE {role} IS '{marker}'")).map_err(|e| e.to_string())?;
            }
            let schema = application.schema();
            if schema != "public" {
                tx.batch_execute(&format!("CREATE SCHEMA IF NOT EXISTS {schema} AUTHORIZATION {role}"))
                    .map_err(|_| "创建途遇站点结构失败")?;
                if !tx.query_one("SELECT pg_get_userbyid(nspowner)=$2 FROM pg_namespace WHERE nspname=$1",
                    &[&schema, &role]).map_err(|e| e.to_string())?.get::<_, bool>(0) {
                    return Err("途遇站点结构归属不符".into());
                }
            }
            if !application.commercial() && !matches!(application, Application::Offbank) {
                tx.batch_execute(&format!("ALTER SCHEMA public OWNER TO {role}")).map_err(|e| e.to_string())?;
            }
            if let Some(password) = secret {
                tx.batch_execute(&format!("ALTER ROLE {role} PASSWORD '{password}'"))
                    .map_err(|_| "应用凭据设置失败".to_owned())?;
            }
            tx.batch_execute(&format!(r#"
                REVOKE ALL ON DATABASE "{name}" FROM PUBLIC;
                GRANT CONNECT, TEMPORARY ON DATABASE "{name}" TO {role};
                REVOKE ALL ON SCHEMA public FROM PUBLIC;
                GRANT USAGE, CREATE ON SCHEMA {schema} TO {role};
                ALTER ROLE {role} IN DATABASE "{name}" SET search_path TO {schema}, pg_catalog"#))
                .map_err(|_| "无法配置途遇数据库角色".to_owned())?;
            if secret.is_some() { TuyuWorkStore::initialize(&mut tx)?; }
            tx.commit().map_err(|_| "无法提交途遇数据库配置".to_owned())
        }).join().map_err(|_| "途遇数据库初始化任务中断") )??;
        Ok(ApplicationDatabase {
            host,
            port,
            name,
            role,
        })
    }

    /// 仅从会话定位已开通的主体库，客户端提交陌生 CID 不得触发建库。
    pub fn existing(&self, cid: &str, module: Application) -> Result<Pool, String> {
        if let Some(pool) = &self.fixture { return Ok(pool.clone()); }
        let name = module.database(cid)?;
        if module.commercial() || matches!(module, Application::Offbank) {
            return Err("专用账本或商业站点只能经所属模块访问".into());
        }
        if let Some(pool) = self.pools.connections.lock().map_err(|_| "连接池不可用")?.get(&name).cloned() {
            return Ok(pool);
        }
        if !self.subjects(module)?.iter().any(|value| value == cid) {
            return Err("未开通该主体模块".into());
        }
        self.subject(cid, module)
    }

    pub fn subject(&self, cid: &str, module: Application) -> Result<Pool, String> {
        if let Some(pool) = &self.fixture { return Ok(pool.clone()); }
        if module.commercial() || matches!(module, Application::Offbank) {
            return Err("专用业务库必须通过所属模块打开".into());
        }
        let name = module.database(cid)?;
        let mut pools = self.pools.connections.lock().map_err(|_| "模块数据库连接池不可用")?;
        if let Some(pool) = pools.get(&name) { return Ok(pool.clone()); }
        let db = self.prepare_database(module, cid, None)?;
        let mut config = self.config.clone();
        config.dbname(&name);
        let pool = Pool::connect_subject(config, name.clone(), db.role, module)?;
        pools.insert(name, pool.clone());
        Ok(pool)
    }

    fn site_pool(&self, cid: &str, application: Application) -> Result<Pool, String> {
        let name = application.database(cid)?;
        let mut pools = self.pools.connections.lock().map_err(|_| "机构数据库连接池不可用")?;
        if let Some(pool) = pools.get(&name) {
            return Ok(pool.clone());
        }
        self.verify_database(&name, None)?;
        let mut config = self.config.clone();
        config.dbname(&name);
        let pool = Pool::connect_site(config, name.clone())?;
        pool.with_client(|client| TuyuWorkStore::migrate_schema(client))?;
        pools.insert(name, pool.clone());
        Ok(pool)
    }

    /// 员工设备和操作回执只访问已开通的对应模块库。
    pub fn tuyuwork(&self, cid: &str, module: &str, chain: &str) -> Result<TuyuWorkStore, String> {
        let application = [Application::Food, Application::Hotel, Application::Tour,
            Application::Ticket, Application::Factory].into_iter()
            .find(|app| app.module() == module).ok_or("未知途遇模块")?;
        Ok(TuyuWorkStore {
            db: self.site_pool(cid, application)?,
            module: module.to_owned(),
            chain: chain.to_owned(),
        })
    }

    /// 当前只有餐饮店铺提供匿名操作回执。
    pub fn guest(&self, cid: &str) -> Result<GuestStore, String> {
        Ok(GuestStore(self.site_pool(cid, Application::Food)?))
    }

}

pub fn institution_cid(value: &str) -> Result<String, String> {
    let cid =
        genesis::cid::number::validate_cid_number_format(value).map_err(|_| "机构 CID 格式无效")?;
    let parts =
        genesis::cid::number::parse_cid_number_parts(&cid).map_err(|_| "机构 CID 格式无效")?;
    if genesis::cid::code::is_person_code(&parts.institution) || genesis::cid::code::is_personal_code(&parts.institution) {
        return Err("人员或个人账户 CID 不能用于开立机构数据库".into());
    }
    Ok(cid)
}

#[cfg(test)]
#[path = "../tests/institution.rs"]
mod tests;

/// 已登记的设备、会话摘要和写操作回执只保存在所属机构库。
#[derive(Clone)]
pub struct TuyuWorkStore {
    db: Pool,
    module: String,
    chain: String,
}

#[derive(Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TuyuWorkDevice {
    pub grant_id: String,
    pub person_cid: String,
    pub user_name: String,
    pub can_charge: bool,
    pub paired: bool,
}

pub struct TuyuWorkChallenge {
    pub person_cid: String,
    pub wallet: String,
    pub expires: i64,
}

pub enum WriteReceipt {
    First,
    Pending,
    Done(u16, String),
}

impl TuyuWorkStore {
    fn migrate_schema(db: &mut impl postgres::GenericClient) -> Result<(), String> {
        // 配对和写入回执原位更名，保留表、约束和已有数据。
        db.batch_execute(
            "DO $migration$
             BEGIN
                 PERFORM pg_advisory_xact_lock(hashtextextended('tuyuwork.schema', 0));
                 IF to_regnamespace('staff') IS NOT NULL THEN
                     IF to_regnamespace('tuyuwork') IS NOT NULL THEN
                         RAISE EXCEPTION '途遇工作端存在两套数据结构，停止更名';
                     END IF;
                     ALTER SCHEMA staff RENAME TO tuyuwork;
                 END IF;
             END;
             $migration$;",
        ).map_err(|error| db::postgres_error_text(&error))
    }

    fn initialize(db: &mut postgres::Transaction<'_>) -> Result<(), String> {
        Self::migrate_schema(db)?;
        db.batch_execute(
            "CREATE SCHEMA IF NOT EXISTS tuyuwork;
             CREATE TABLE IF NOT EXISTS tuyuwork.device (
                grant_id TEXT PRIMARY KEY, module_id TEXT NOT NULL, chain_hash TEXT NOT NULL,
                person_cid TEXT NOT NULL, user_name TEXT NOT NULL, can_charge BOOLEAN NOT NULL,
                invite_hash TEXT, invite_until BIGINT NOT NULL, device_id TEXT, wallet_code TEXT,
                challenge_id TEXT, challenge_device TEXT, challenge_wallet TEXT, challenge_until BIGINT,
                session_hash TEXT UNIQUE, session_until BIGINT, revoked_at BIGINT
             );
             CREATE TABLE IF NOT EXISTS tuyuwork.receipt (
                grant_id TEXT NOT NULL REFERENCES tuyuwork.device(grant_id), request_id TEXT NOT NULL,
                body_hash TEXT NOT NULL, http_status INTEGER, reply_body TEXT,
                PRIMARY KEY(grant_id,request_id)
             );
             CREATE SCHEMA IF NOT EXISTS guest;
             CREATE TABLE IF NOT EXISTS guest.receipt (
                session_hash TEXT NOT NULL, request_id TEXT NOT NULL, body_hash TEXT NOT NULL,
                http_status INTEGER, reply_body TEXT,
                PRIMARY KEY(session_hash,request_id)
             );").map_err(|error| error.to_string())
    }

    pub fn devices(&self) -> Result<Vec<TuyuWorkDevice>, String> {
        self.db.with_client(|db| db.query(
            "SELECT grant_id,person_cid,user_name,can_charge,device_id IS NOT NULL FROM tuyuwork.device
             WHERE module_id=$1 AND chain_hash=$2 AND revoked_at IS NULL
               AND (device_id IS NOT NULL OR invite_until > extract(epoch from now())) ORDER BY grant_id",
            &[&self.module, &self.chain],
        ).map(|rows| rows.iter().map(|row| TuyuWorkDevice { grant_id: row.get(0), person_cid: row.get(1),
            user_name: row.get(2), can_charge: row.get(3), paired: row.get(4) }).collect())
            .map_err(|error| error.to_string()))
    }

    pub fn invite(&self, grant: &TuyuWorkDevice, digest: &str, expires: i64) -> Result<(), String> {
        self.db.with_client(|db| db.execute(
            "INSERT INTO tuyuwork.device(grant_id,module_id,chain_hash,person_cid,user_name,can_charge,invite_hash,invite_until)
             VALUES($1,$2,$3,$4,$5,$6,$7,$8)",
            &[&grant.grant_id,&self.module,&self.chain,&grant.person_cid,&grant.user_name,&grant.can_charge,&digest,&expires],
        ).map(|_| ()).map_err(|error| error.to_string()))
    }

    pub fn revoke(&self, grant: &str, now: i64) -> Result<(), String> {
        self.db.with_client(|db| db.execute(
            "UPDATE tuyuwork.device SET revoked_at=$4,invite_hash=NULL,session_hash=NULL,challenge_id=NULL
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
    ) -> Result<TuyuWorkChallenge, String> {
        self.db.with_client(|db| db.query_opt(
            "UPDATE tuyuwork.device SET challenge_id=$6,challenge_device=$4,challenge_wallet=$5,challenge_until=$8
             WHERE grant_id=$1 AND module_id=$2 AND chain_hash=$3 AND revoked_at IS NULL
               AND ((device_id=$4 AND wallet_code=$5) OR (device_id IS NULL AND invite_hash=$9 AND invite_until>$7))
             RETURNING person_cid,challenge_wallet,challenge_until",
            &[&grant,&self.module,&self.chain,&device,&wallet,&challenge,&now,&expires,&invite],
        ).map_err(|error| error.to_string())?.map(|row| TuyuWorkChallenge { person_cid: row.get(0),
            wallet: row.get(1), expires: row.get(2) }).ok_or_else(|| "配对码或设备无效".into()))
    }

    pub fn consume(
        &self,
        grant: &str,
        device: &str,
        challenge: &str,
        now: i64,
    ) -> Result<Option<(TuyuWorkChallenge, String)>, String> {
        // 先领取原挑战再访问上游。重放同一个签名无法再次登录。
        self.db.with_client(|db| {
            db.query_opt(
                "UPDATE tuyuwork.device SET challenge_id=NULL
             WHERE grant_id=$1 AND module_id=$2 AND chain_hash=$3 AND revoked_at IS NULL
               AND challenge_device=$4 AND challenge_id=$5 AND challenge_until>$6
               AND (device_id IS NOT NULL OR invite_until>$6)
             RETURNING person_cid,challenge_wallet,challenge_until,user_name",
                &[&grant, &self.module, &self.chain, &device, &challenge, &now],
            )
            .map(|row| {
                row.map(|row| {
                    (
                        TuyuWorkChallenge {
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
            "UPDATE tuyuwork.device SET device_id=$4,wallet_code=$5,invite_hash=NULL,session_hash=$6,session_until=$8
             WHERE grant_id=$1 AND module_id=$2 AND chain_hash=$3 AND revoked_at IS NULL
               AND challenge_device=$4 AND challenge_wallet=$5 AND challenge_id IS NULL AND challenge_until>$7
               AND (device_id=$4 OR (device_id IS NULL AND invite_until>$7))",
            &[&grant,&self.module,&self.chain,&device,&wallet,&digest,&now,&expires],
        ).map(|count| count == 1).map_err(|error| error.to_string()))
    }

    pub fn session(&self, digest: &str, now: i64) -> Result<Option<TuyuWorkDevice>, String> {
        self.db.with_client(|db| db.query_opt(
            "SELECT grant_id,person_cid,user_name,can_charge FROM tuyuwork.device
             WHERE module_id=$1 AND chain_hash=$2 AND session_hash=$3 AND session_until>$4 AND revoked_at IS NULL",
            &[&self.module,&self.chain,&digest,&now],
        ).map(|row| row.map(|r| TuyuWorkDevice { grant_id:r.get(0),person_cid:r.get(1),user_name:r.get(2),
            can_charge:r.get(3),paired:true })).map_err(|error| error.to_string()))
    }

    pub fn sign_out(&self, digest: &str) -> Result<(), String> {
        self.db.with_client(|db| db.execute(
            "UPDATE tuyuwork.device SET session_hash=NULL WHERE module_id=$1 AND chain_hash=$2 AND session_hash=$3",
            &[&self.module,&self.chain,&digest],
        ).map(|_| ()).map_err(|error| error.to_string()))
    }

    pub fn claim(&self, grant: &str, request: &str, hash: &str) -> Result<WriteReceipt, String> {
        ReceiptStore::TuyuWork.claim(&self.db, grant, request, hash)
    }

    pub fn finish(
        &self,
        grant: &str,
        request: &str,
        status: u16,
        body: &str,
    ) -> Result<(), String> {
        ReceiptStore::TuyuWork.finish(&self.db, grant, request, status, body)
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
    TuyuWork,
    Guest,
}

impl ReceiptStore {
    fn table(&self) -> (&'static str, &'static str) {
        match self {
            Self::TuyuWork => ("tuyuwork.receipt", "grant_id"),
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
    fn with_site<R>(&self, application: Application, cid: &str,
        run: impl FnOnce(&mut postgres::Client) -> Result<R, String>) -> Result<R, String> {
        let name = application.database(cid)?;
        let mut config = self.config.clone();
        config.dbname(&name);
        let mut client = db::connect(&config, ConnectionClass::Maintenance)?;
        verify_site(&mut client, &name)?;
        run(&mut client)
    }

    pub fn ticket_extensions(&self, cid: &str) -> Result<(), String> {
        self.with_site(Application::Ticket, cid, |client| {
            let role = Application::Ticket.role(cid)?;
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
    /// 读取 Voyant 发布件的原版 journal。在旅行独立库执行原始 SQL。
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
            entries.push((entry.when, name, raw, sql));
        }
        if entries.is_empty() {
            return Err("Voyant 发布件缺少迁移记录".into());
        }

        let role = Application::Tour.role(&cid)?;
        self.with_site(Application::Tour, &cid, |client| {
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
                SET LOCAL search_path TO public, pg_catalog;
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
                        "SELECT to_regclass('public.migrations') IS NOT NULL",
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
        let role = Application::Tour.role(&cid)?;
        self.with_site(Application::Tour, &cid, |client| {
            let mut tx = client.transaction().map_err(|_| "无法开始 Voyant 节点账号确认")?;
            tx.batch_execute(&format!("SET LOCAL ROLE {role}"))
                .map_err(|_| "无法进入机构旅行团应用角色")?;
            let number = tx.execute(
                r#"WITH verified AS (
                    UPDATE public."user" SET email_verified=true
                    WHERE email='onapp-operator@node.invalid' RETURNING id
                )
                UPDATE public.user_profiles AS profile SET is_super_admin=true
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
    /// 只有首次成功消费才返回 true，挑战内容与既有 JSONB 形状一致。
    pub fn consume_login_sign_request_conn(
        conn: &mut impl postgres::GenericClient,
        challenge_id: &str,
        challenge: &impl serde::Serialize,
    ) -> Result<bool, String> {
        let payload =
            serde_json::to_value(challenge).map_err(|error| format!("encode login request failed: {error}"))?;
        let count = conn
            .execute(
                crate::db::sql::auth::CONSUME_LOGIN_SIGN_REQUEST_CONN_UPDATE,
                &[&challenge_id, &payload],
            )
            .map_err(|error| format!("update login request failed: {error}"))?;
        Ok(count == 1)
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


/// 数据库只处理注销投影和文件清理记录，磁盘访问由档案模块负责。
pub mod registry_projection {
    use crate::db::{postgres_error_text, sql::projection::*};
    use chrono::{DateTime, Utc};
    use postgres::GenericClient;

    #[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
    pub enum EntityKind {
        Citizen,
        Public,
        Private,
    }

    impl EntityKind {
        fn record(self) -> &'static str {
            match self {
                Self::Citizen => "CITIZEN",
                Self::Public => "PUBLIC",
                Self::Private => "PRIVATE",
            }
        }
    }

    #[derive(Clone, Copy, Debug, Eq, PartialEq)]
    pub enum FileKind {
        Citizen,
        Institution,
    }

    impl FileKind {
        fn as_str(self) -> &'static str {
            match self {
                Self::Citizen => "citizen",
                Self::Institution => "institution",
            }
        }
    }

    pub struct FileCleanup {
        pub cid_number: String,
        pub file_kind: FileKind,
        pub file_path: String,
        retry_at: DateTime<Utc>,
    }

    /// 在现有投影事务中移除已确定归属的行，并持久化真实文件引用。
    pub fn deregister(tx: &mut postgres::Transaction<'_>, cid: &str, kind: EntityKind) -> Result<(), String> {
        let record = kind.record();
        let provinces: Vec<String> = tx.query(DEREGISTERED_PROVINCES, &[&cid, &record])
            .map_err(|error| postgres_error_text(&error))?
            .into_iter().map(|row| row.get(0)).collect();
        if provinces.is_empty() {
            return Ok(());
        }

        let statements: &[&str] = match kind {
            EntityKind::Citizen => &[
                QUEUE_CLEANUP,
                "DELETE FROM citizen WHERE cid_number=$1 AND province_code=ANY($2::text[])",
            ],
            EntityKind::Public => &[
                QUEUE_ATTACHMENTS,
                "DELETE FROM account WHERE cid_number=$1 AND province_code=ANY($2::text[])",
                "DELETE FROM government WHERE cid_number=$1 AND province_code=ANY($2::text[])",
            ],
            EntityKind::Private => &[
                QUEUE_ATTACHMENTS,
                "DELETE FROM account WHERE cid_number=$1 AND province_code=ANY($2::text[])",
            ],
        };
        for sql in statements.iter().copied().chain(std::iter::once(DEREGISTERED_AUDIT)) {
            tx.execute(sql, &[&cid, &provinces]).map_err(|error| postgres_error_text(&error))?;
        }
        if kind == EntityKind::Citizen {
            for sql in [
                "DELETE FROM operation WHERE cid_number=$1",
                "DELETE FROM passport WHERE cid_number=$1",
                "DELETE FROM realname WHERE cid_number=$1",
            ] {
                tx.execute(sql, &[&cid]).map_err(|error| postgres_error_text(&error))?;
            }
        }
        tx.execute("DELETE FROM subject WHERE cid_number=$1 AND record_kind=$2 AND province_code=ANY($3::text[])",
            &[&cid, &record, &provinces]).map_err(|error| postgres_error_text(&error))?;
        tx.execute("DELETE FROM identity WHERE cid_number=$1 AND record_kind=$2 AND province_code=ANY($3::text[])",
            &[&cid, &record, &provinces]).map_err(|error| postgres_error_text(&error))?;
        Ok(())
    }

    /// 上传持有与注销相同的 CID 锁后，再确认目标投影存在。
    pub fn archive_exists(conn: &mut impl GenericClient, cid: &str, province: &str, city: Option<&str>) -> Result<bool, String> {
        let row = match city {
            Some(city) => conn.query_opt(CITIZEN_ARCHIVE_EXISTS, &[&cid, &province, &city]),
            None => conn.query_opt(INSTITUTION_ARCHIVE_EXISTS, &[&cid, &province]),
        };
        row.map(|value| value.is_some()).map_err(|error| postgres_error_text(&error))
    }

    /// 领取失败时保留原任务，租期到期后可再次领取。
    pub fn claim(conn: &mut impl GenericClient) -> Result<Option<FileCleanup>, String> {
        conn.query_opt(CLAIM_CLEANUP, &[]).map_err(|error| postgres_error_text(&error))?
            .map(|row| {
                let file_kind = match row.get::<_, &str>(1) {
                    "citizen" => FileKind::Citizen,
                    "institution" => FileKind::Institution,
                    _ => return Err("未知档案文件来源".into()),
                };
                Ok(FileCleanup { cid_number: row.get(0), file_kind, file_path: row.get(2), retry_at: row.get(3) })
            }).transpose()
    }

    pub fn finish(conn: &mut impl GenericClient, file: &FileCleanup) -> Result<(), String> {
        conn.execute(FINISH_CLEANUP, &[&file.file_kind.as_str(), &file.file_path, &file.retry_at])
            .map(|_| ()).map_err(|error| postgres_error_text(&error))
    }
}

pub mod trade_proof {
    use crate::db::sql::documents::INSERT_DOCUMENT_INSERT;
    use chrono::Utc;
    use postgres::{Error, GenericClient};

    pub struct StagedProof<'a> {
        pub id: &'a str,
        pub registry: &'a str,
        pub actor: &'a str,
        pub name: &'a str,
        pub digest: &'a [u8],
        pub filename: &'a str,
        pub bytes: &'a [u8],
    }

    pub fn insert(conn: &mut impl GenericClient, proof: StagedProof<'_>) -> Result<(), Error> {
        // 台账仍要求两个摘要列，新上传统一从证书文件取值。
        conn.execute(
            "INSERT INTO tradeproof(proof_id,registry_cid,uploader_account,trade_name,holder_hash,file_digest,file_name,file_data)
             VALUES($1,$2,$3,$4,$5,$5,$6,$7)",
            &[&proof.id, &proof.registry, &proof.actor, &proof.name, &proof.digest, &proof.filename, &proof.bytes],
        ).map(|_| ())
    }

    pub fn trade_name_evidence(
        conn: &mut impl GenericClient, id: &str, registry: &str, actor: &str, name: &str,
    ) -> Result<Option<[u8; 32]>, String> {
        conn.query_opt(
            "SELECT file_digest FROM tradeproof WHERE proof_id=$1 AND registry_cid=$2 AND uploader_account=$3
             AND trade_name=$4 AND institution_cid IS NULL AND created_at > now() - interval '1 day'",
            &[&id, &registry, &actor, &name],
        ).map_err(|error| error.to_string())?.map(|row| {
            let digest: Vec<u8> = row.get(0);
            digest.try_into().map_err(|_| "invalid proof digest".to_owned())
        }).transpose()
    }

    pub fn bind_trade_name_proof(
        conn: &mut impl GenericClient, id: &str, registry: &str, actor: &str, cid: &str, digest: [u8; 32],
    ) -> Result<(), String> {
        let rows = conn.execute(
            "UPDATE tradeproof SET target_cid=$4 WHERE proof_id=$1 AND registry_cid=$2 AND uploader_account=$3
             AND institution_cid IS NULL AND (target_cid IS NULL OR target_cid=$4) AND file_digest=$5
             AND created_at > now() - interval '1 day'",
            &[&id, &registry, &actor, &cid, &&digest[..]],
        ).map_err(|error| error.to_string())?;
        if rows == 1 { Ok(()) } else { Err("证书已绑定另一笔登记或已经过期".into()) }
    }

    pub fn recoverable_trade_proof(
        conn: &mut impl GenericClient, id: &str, registry: &str, actor: &str, cid: &str,
    ) -> Result<bool, Error> {
        conn.query_opt(
            "SELECT 1 FROM tradeproof WHERE proof_id=$1 AND registry_cid=$2
             AND uploader_account=$3 AND target_cid=$4 AND institution_cid IS NULL",
            &[&id, &registry, &actor, &cid],
        ).map(|row| row.is_some())
    }

    pub fn finish_failed_trade_registration(
        conn: &mut impl GenericClient,
        request_id: &str,
        proof_id: &str,
        tx_hash: &str,
    ) -> Result<bool, Error> {
        conn.execute(
            "UPDATE signing SET consumed_at=now() WHERE request_id=$1 AND consumed_at IS NULL
             AND context_json->>'trade_proof_id'=$2 AND context_json->>'submitted_tx_hash'=$3
             AND NOT (context_json ? 'finalized_tx_hash')",
            &[&request_id, &proof_id, &tx_hash],
        ).map(|updated| updated == 1)
    }

    pub fn prune_trade_name_proofs(conn: &mut impl GenericClient) -> Result<u64, Error> {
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

    pub fn archive_trade_name_proof(
        tx: &mut impl GenericClient, id: &str, registry: &str, actor: &str, cid: &str,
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
        tx.query_one(INSERT_DOCUMENT_INSERT,
            &[&cid, &province, &city, &filename, &"商标注册证书", &size, &path, &actor, &Utc::now()],
        ).map(|_| ()).map_err(|error| error.to_string())
    }

    pub fn archived_bytes(
        conn: &mut impl GenericClient, id: &str, cid: &str,
    ) -> Result<Option<Vec<u8>>, Error> {
        conn.query_opt(
            "SELECT file_data FROM tradeproof WHERE proof_id=$1 AND institution_cid=$2",
            &[&id, &cid],
        ).map(|row| row.map(|value| value.get(0)))
    }
}

/// 任免决定的数据访问。调用方负责分库、授权和批准校验。
pub mod appointment {
    use postgres::{GenericClient, Row};
    use serde_json::Value;

    pub struct Record {
        pub decision_body: Value,
        pub approval_list: Value,
        pub request_id: Option<String>,
        pub receipt_hash: Option<String>,
        pub receipt_block: Option<i64>,
    }

    pub struct ListEntry {
        pub id: String,
        pub record: Record,
        pub failure_reason: Option<String>,
        pub unsubmitted_session_unavailable: bool,
    }

    fn record(row: &Row) -> Record {
        Record {
            decision_body: row.get(0),
            approval_list: row.get(1),
            request_id: row.get(2),
            receipt_hash: row.get(3),
            receipt_block: row.get(4),
        }
    }

    pub fn find(db: &mut impl GenericClient, id: &str) -> Result<Option<Record>, String> {
        db.query_opt(
            "SELECT decision_body, approval_list, request_id, receipt_hash, receipt_block
             FROM appointment WHERE decision_id=$1",
            &[&id],
        ).map(|row| row.as_ref().map(record)).map_err(|error| error.to_string())
    }

    // 一个条件写入同时保护决定内容、已有批准和唯一提交请求。
    pub fn save(
        db: &mut impl GenericClient, id: &str, body: &Value, approvals: &Value, request: Option<&str>,
    ) -> Result<bool, String> {
        db.execute(
            "INSERT INTO appointment(decision_id,decision_body,approval_list,request_id)
             VALUES($1,$2,$3,$4)
             ON CONFLICT(decision_id) DO UPDATE SET approval_list=EXCLUDED.approval_list, request_id=EXCLUDED.request_id
             WHERE appointment.decision_body=EXCLUDED.decision_body AND appointment.request_id IS NULL
             AND EXCLUDED.approval_list @> appointment.approval_list",
            &[&id, body, approvals, &request],
        ).map(|updated| updated == 1).map_err(|error| error.to_string())
    }

    const LIST: &str = "SELECT a.decision_body,a.approval_list,a.request_id,a.receipt_hash,a.receipt_block,
                    a.failure_reason,
                    CASE WHEN a.request_id IS NOT NULL AND a.receipt_hash IS NULL
                      AND (s.request_id IS NULL OR (s.expires_at<=now()
                        AND NOT (s.context_json ? 'submitted_tx_hash') AND NOT (s.context_json ? 'finalized_tx_hash')))
                    THEN true ELSE false END,a.decision_id
             FROM appointment a LEFT JOIN signing s ON s.request_id=a.request_id";

    fn entry(row: &Row) -> ListEntry {
        ListEntry {
            id: row.get(7),
            record: record(row),
            failure_reason: row.get(5),
            unsubmitted_session_unavailable: row.get(6),
        }
    }

    pub fn list(db: &mut impl GenericClient) -> Result<Vec<ListEntry>, String> {
        db.query(&format!("{LIST} ORDER BY a.created_at DESC,a.decision_id LIMIT 200"), &[])
            .map(|rows| rows.iter().map(entry).collect()).map_err(|error| error.to_string())
    }

    pub fn list_for_target(db: &mut impl GenericClient, cid: &str, page: u32) -> Result<Vec<ListEntry>, String> {
        let offset = i64::from(page) * 20;
        db.query(&format!("{LIST} WHERE a.decision_body->>'cidNumber'=$1
             ORDER BY a.created_at DESC,a.decision_id LIMIT 21 OFFSET $2"), &[&cid, &offset])
            .map(|rows| rows.iter().map(entry).collect()).map_err(|error| error.to_string())
    }

    pub fn find_for_target(db: &mut impl GenericClient, cid: &str, id: &str) -> Result<Option<ListEntry>, String> {
        db.query_opt(&format!("{LIST} WHERE a.decision_id=$1 AND a.decision_body->>'cidNumber'=$2"), &[&id, &cid])
            .map(|row| row.as_ref().map(entry)).map_err(|error| error.to_string())
    }

    pub fn matches_submission(
        db: &mut impl GenericClient, id: &str, request: &str, body: &Value, approvals: &Value,
    ) -> Result<bool, String> {
        db.query_one(
            "SELECT EXISTS (SELECT 1 FROM appointment WHERE decision_id=$1 AND request_id=$2
             AND decision_body=$3 AND approval_list=$4 AND receipt_hash IS NULL AND failure_reason IS NULL)",
            &[&id, &request, body, approvals],
        ).map(|row| row.get(0)).map_err(|error| error.to_string())
    }

    pub fn record_failure(
        db: &mut impl GenericClient, id: &str, request: &str, reason: &str,
    ) -> Result<bool, String> {
        db.execute(
            "UPDATE appointment SET failure_reason=$3 WHERE decision_id=$1 AND request_id=$2
             AND receipt_hash IS NULL AND (failure_reason IS NULL OR failure_reason=$3)",
            &[&id, &request, &reason],
        ).map(|updated| updated == 1).map_err(|error| error.to_string())
    }

    /// 使用调用者的事务，使任免回执与签名会话在同一事务完成。
    pub fn complete(
        tx: &mut postgres::Transaction<'_>, id: &str, request: &str, hash: &str, block: i64,
    ) -> Result<bool, String> {
        tx.execute(
            "UPDATE appointment SET receipt_hash=$3,receipt_block=$4
             WHERE decision_id=$1 AND request_id=$2 AND receipt_hash IS NULL AND failure_reason IS NULL",
            &[&id, &request, &hash, &block],
        ).map(|updated| updated == 1).map_err(|error| error.to_string())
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

/// 资金核销和经营审计在各自事务快照内使用同一负债口径。
pub fn offbank_liability(tx: &mut postgres::Transaction) -> Result<u128, String> {
    tx.query_one("SELECT (COALESCE((SELECT SUM(available_fen+frozen_fen) FROM accounts),0)
            + COALESCE((SELECT SUM(CASE WHEN request_state='internal' THEN fee_due ELSE total_debit END) FROM requests WHERE request_state IN ('pending','reserved','internal')),0)
            - COALESCE((SELECT SUM(total_debit) FROM requests WHERE request_state='received'),0))::text",&[])
            .map_err(|e| crate::postgres_error_text(&e))?.get::<_,String>(0).parse().map_err(|_|"负债总额越界".into())
}

/// 只能查询本行既有账本。检查点、账页和审计合计必须来自同一只读快照。
#[allow(clippy::too_many_arguments)]
pub fn offbank_report(store:&Store,cid:&str,genesis:[u8;32],hash:&[u8],seq:u64,accounts:u64,expected:u128,
    free:u128,view:&str,cursor:Option<String>)->Result<serde_json::Value,String>{
    let pool=store.offbank_reader(cid)?;
    pool.with_client(|db|{
        let mut tx=db.build_transaction().read_only(true)
            .isolation_level(postgres::IsolationLevel::RepeatableRead).start().map_err(|_|"无法创建只读快照")?;
        let checkpoint=tx.query_one("SELECT chain_hash,offbank_cid,block_height,block_hash,batch_seq::text FROM checkpoints",&[])
            .map_err(|_|"清算账本检查点无效")?;
        if checkpoint.get::<_,Vec<u8>>(0)!=genesis || checkpoint.get::<_,Vec<u8>>(1)!=cid.as_bytes(){
            return Err("清算账本归属错误".into());
        }
        let height=checkpoint.get::<_,i64>(2).to_string();
        let aligned=checkpoint.get::<_,Vec<u8>>(3)==hash && checkpoint.get::<_,String>(4)==seq.to_string();
        let mut rows=Vec::<Vec<String>>::new();
        let mut next=None;
        let mut matched=aligned;
        let columns=match view {
            "accounts"=>{
                let start=cursor.map(|v|hex::decode(v).map_err(|_|"账户游标无效")).transpose()?;
                if start.as_ref().is_some_and(|v|v.len()!=32){return Err("账户游标无效".into());}
                for row in tx.query("SELECT encode(account_id,'hex'),available_fen::text,frozen_fen::text,
                    deposit_id::text,withdraw_id::text FROM accounts WHERE ($1::bytea IS NULL OR account_id>$1)
                    ORDER BY account_id LIMIT 51",&[&start]).map_err(|_|"读取账户失败")? {
                    if rows.len()==50 {next=Some(rows[49][0][2..].to_string());break;}
                    rows.push(vec![format!("0x{}",row.get::<_,String>(0)),row.get(1),row.get(2),row.get(3),row.get(4)]);
                }
                vec!["钱包","可用（分）","冻结（分）","充值序号","提现序号"]
            }
            "entries"=>{
                let before=cursor.map(|v|v.parse::<i64>().map_err(|_|"流水游标无效")).transpose()?;
                for row in tx.query("SELECT entry_id::text,block_height::text,encode(account_id,'hex'),
                        COALESCE(entry_type,'未分类'),amount_fen::text,fee_fen::text,COALESCE(other_offbank,'')
                        FROM entries WHERE ($1::bigint IS NULL OR entry_id<$1) ORDER BY entries.entry_id DESC LIMIT 51",
                        &[&before]).map_err(|_|"读取资金流水失败")?{
                    if rows.len()==50{next=Some(rows[49][0].clone());break;}
                    let kind=match row.get::<_,&str>(3){
                        "deposit"=>"充值","withdraw"=>"提现","debit"=>"支付","credit"=>"收款",
                        "freeze"=>"冻结","release"=>"解冻",_=>"其他"};
                    rows.push(vec![row.get(0),row.get(1),format!("0x{}",row.get::<_,String>(2)),kind.into(),row.get(4),row.get(5),row.get(6)]);
                }
                vec!["序号","区块","钱包","类型","金额（分）","手续费（分）","对方清算行"]
            }
            "settlements"=>{
                if cursor.is_none(){
                    for row in tx.query("SELECT batch_seq::text,total_debit::text,encode(batch_hash,'hex'),
                        encode(transaction_hash,'hex') FROM settlements WHERE final_height IS NULL
                        ORDER BY settlements.batch_seq DESC LIMIT 51",&[]).map_err(|_|"读取未决批次失败")?{
                        let hash:Option<String>=row.get(3);
                        let state=if hash.is_some(){"待最终确认"}else{"待提交"};
                        rows.push(vec![row.get(0),state.into(),row.get(1),row.get(2),hash.unwrap_or_default(),
                            "—".into(),"—".into(),"—".into()]);
                    }
                }
                vec!["批次","状态","核销金额（分）","批次摘要","原交易哈希","最终块","手续费收入（分）","链上费（分）"]
            }
            "audit" if cursor.is_none()=>{
                let row=tx.query_one("SELECT count(*)::text,COALESCE(sum(available_fen),0)::text,COALESCE(sum(frozen_fen),0)::text FROM accounts",&[])
                    .map_err(|_|"读取账户汇总失败")?;
                let count:String=row.get(0);
                // 报表逐类展示未核销负债，独立核对链上总账，同行本金已转入收款人余额。
                let value=|raw:String|raw.parse::<u128>().map_err(|_|"负债金额越界");
                let available=value(row.get(1))?;
                let frozen=value(row.get(2))?;
                let outstanding=tx.query_one("SELECT
                    COALESCE(sum(total_debit) FILTER (WHERE request_state IN ('pending','reserved')),0)::text,
                    COALESCE(sum(fee_due) FILTER (WHERE request_state='internal'),0)::text,
                    COALESCE(sum(total_debit) FILTER (WHERE request_state='received'),0)::text
                    FROM requests",&[]).map_err(|_|"读取未结请求失败")?;
                let pending=value(outstanding.get(0))?;
                let income=value(outstanding.get(1))?;
                let receivable=value(outstanding.get(2))?;
                let detail=[available,frozen,pending,income].into_iter().try_fold(0u128,u128::checked_add)
                    .and_then(|liability| liability.checked_sub(receivable))
                    .ok_or("合计负债越界")?;
                let liability=offbank_liability(&mut tx)?;
                let ledger_seq:String=checkpoint.get(4);
                matched=aligned && detail==liability && free>=expected && count==accounts.to_string() && liability==expected;
                rows.push(vec!["开户数".into(),accounts.to_string(),count]);
                rows.push(vec!["批次序号".into(),seq.to_string(),ledger_seq]);
                rows.push(vec!["用户负债（分）".into(),expected.to_string(),liability.to_string()]);
                rows.push(vec!["可用余额合计（分）".into(),"—".into(),row.get(1)]);
                rows.push(vec!["冻结合计（分）".into(),"—".into(),row.get(2)]);
                rows.push(vec!["待交付及预留（分）".into(),"—".into(),pending.to_string()]);
                rows.push(vec!["同行未核销手续费（分）".into(),"—".into(),income.to_string()]);
                rows.push(vec!["跨行未核销应收（分）".into(),"—".into(),receivable.to_string()]);
                vec!["核对项目","链上","本行账本"]
            }
            _=>return Err("报表类型错误".into())
        };
        tx.commit().map_err(|_|"只读事务失败")?;
        Ok(serde_json::json!({"height":height,"matched":matched,"columns":columns,"rows":rows,"cursor":next}))
    })
}
