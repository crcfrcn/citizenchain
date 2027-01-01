//! 清算行按本机 PeerId、岗位、密钥及最终链状态显式启用。普通节点不开户。
pub mod commands;
pub mod health;
pub mod keystore;
pub mod ledger;
pub mod rpc;
pub mod relay;
pub mod submitter;
pub mod tls;
use crate::{
    keystore::OffbankKeystore,
    keystore::SigningKey,
    ledger::{Event, Head, OffbankLedger},
};
use codec::{DecodeAll, Encode};
use nodeclient::types::FullClient;
use offbank::{ActorRoleCode, OffbankPeerId, InstitutionCidNumber};
use runtime::apis::OffbankApi;
use sc_client_api::{BlockBackend, StorageProvider};
use sp_api::{Core, ProvideRuntimeApi};
use sp_blockchain::HeaderBackend;
use sp_core::H256;
use sp_runtime::traits::Header;
use sp_runtime::AccountId32;
use sp_storage::StorageKey;
use std::{
    path::Path,
    sync::{Arc, RwLock},
};

pub(crate) struct Operator {
    pub client: Arc<FullClient>,
    pub offbank: InstitutionCidNumber,
    pub role: ActorRoleCode,
    pub peer: OffbankPeerId,
    pub signer: AccountId32,
    registration: [u8;32],
    pub(crate) tls: Arc<NetworkIdentity>,
    pub key: RwLock<Option<SigningKey>>,
    generation: std::sync::atomic::AtomicU64,
}

/// 单一运行中签名器槽。轮换与批次提交互斥，已发交易继续由账本核对。
pub(crate) struct Handover {
    pub old: [u8;32],
    pub author: AccountId32,
}

pub(crate) enum Setup {
    First(keystore::Record),
    Replace(Handover),
}

pub(crate) struct PendingSigner {
    pub cid: String,
    pub registration: [u8;32],
    pub key: SigningKey,
    pub expires: u64,
    pub setup: Setup,
}
pub(crate) static SIGNER_CHANGE: std::sync::Mutex<Option<PendingSigner>> = std::sync::Mutex::new(None);
pub(crate) static HANDOVER_FAILURE: std::sync::Mutex<Option<(String,String)>> = std::sync::Mutex::new(None);
pub(crate) static SIGNER_GENERATION: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
use std::sync::atomic::Ordering;

/// 先检查最终登记，再核对解锁密钥，最后用同一最终块查询岗位。任何一步失败即停止。
fn check_access(
    current: Option<[u8;32]>, registration: [u8;32], key: &RwLock<Option<SigningKey>>,
    signer: &AccountId32, role: impl FnOnce() -> Result<AccountId32,String>,
) -> Result<AccountId32,String> {
    if current != Some(registration) {return Err("清算行登记已失效".into());}
    SigningKey::with_key(key, |key| {
        if &key.account() != signer {
            return Err("结算签名人已变更".into());
        }
        Ok(())
    })?;
    role()
}

/// 以同一块的链阶段及公钥登记约束当前签名算法，历史回放不套用今天的阶段。
fn account_state(client: &FullClient, at: H256, key: &SigningKey) -> Result<bool, String> {
    let account = key.account();
    let stored = client.storage(at, &StorageKey(runtime::extrinsic::PqPublicKey::hashed_key_for(&account)))
        .map_err(|_| "无法读取岗位公钥登记")?;
    match key {
        SigningKey::Sr(_) => {
            let phase = client.storage(at, &StorageKey(genesis::chain::Phase::<runtime::Runtime>::hashed_key().to_vec()))
                .map_err(|_| "链阶段不可用")?
                .map(|v| genesis::chain::ChainPhase::decode_all(&mut v.0.as_slice()))
                .transpose().map_err(|_| "链阶段编码错误")?.unwrap_or_default();
            if stored.is_some() || phase == genesis::chain::ChainPhase::Operation ||
                !runtime::extrinsic::legacy_derivation_allowed() {
                return Err("当前链阶段或账户不允许 sr25519".into());
            }
            Ok(false)
        }
        SigningKey::Ml {public,..} => {
            if let Some(value) = stored {
                let pk = runtime::mldsa::PublicKey::decode_all(&mut value.0.as_slice())
                    .map_err(|_| "岗位公钥登记无效")?;
                if &pk != public.as_ref() {return Err("岗位公钥不符".into());}
                Ok(true)
            } else { Ok(false) }
        }
    }
}

impl Operator {
    pub fn head(&self) -> Head {
        let info = self.client.info();
        Head {
            height: info.finalized_number,
            hash: info.finalized_hash,
        }
    }

    pub fn authorize(&self, at: Head) -> Result<AccountId32, String> {
        if self.generation.load(Ordering::Acquire) != SIGNER_GENERATION.load(Ordering::Acquire) {
            return Err("清算签名钱包已更换或删除".into());
        }
        // 旧登记即使以同一 CID、节点和岗位重新注册，也不能继承已解锁的资金会话。
        let current = self.value::<[u8;32]>(at,
            offbank::RegistrationId::<runtime::Runtime>::hashed_key_for(&self.offbank))?;
        check_access(current, self.registration, &self.key, &self.signer, || {
            SigningKey::with_key(&self.key, |key| account_state(&self.client, at.hash, key))?;
            self.authorized_main(at)
        })
    }

    fn authorized_main(&self, at: Head) -> Result<AccountId32,String> {
        let api = self.client.runtime_api();
        let version = api.version(at.hash).map_err(|_| "不能读取最终协议版本")?;
        if version.spec_version != runtime::VERSION.spec_version
            || version.transaction_version != runtime::VERSION.transaction_version
            || version.spec_name != runtime::VERSION.spec_name
        {
            return Err("清算协议版本不匹配".into());
        }
        api.offbank_operator(
            at.hash,
            self.offbank.clone(),
            self.peer.clone(),
            self.role.clone(),
            self.signer.clone(),
        )
        .map_err(|_| "目标链不支持清算资格查询")?
        .ok_or_else(|| "清算资格、节点或岗位不符".into())
    }

    pub fn value<V: DecodeAll>(&self, at: Head, key: Vec<u8>) -> Result<Option<V>, String> {
        finalized_value(&self.client, at, key)
    }
}

fn finalized_value<V: DecodeAll>(
    client: &FullClient,
    at: Head,
    key: Vec<u8>,
) -> Result<Option<V>, String> {
    client
        .storage(at.hash, &StorageKey(key))
        .map_err(|_| "最终块读取失败")?
        .map(|raw| V::decode_all(&mut raw.0.as_slice()).map_err(|_| "清算存储编码不符".into()))
        .transpose()
}

pub(crate) fn initialize(
    store: &onpsql::Store,
    operator: &Operator,
) -> Result<Arc<OffbankLedger>, String> {
    let at = operator.head();
    operator.authorize(at)?;
    let offbank = &operator.offbank;
    let count = operator
        .value::<u64>(
            at,
            offbank::OffbankAccountCount::<runtime::Runtime>::hashed_key_for(offbank),
        )?
        .unwrap_or_default();
    let total = operator
        .value::<u128>(
            at,
            offbank::OffbankTotalDeposits::<runtime::Runtime>::hashed_key_for(offbank),
        )?
        .unwrap_or_default();
    let seq = operator
        .value::<u64>(
            at,
            offbank::LastOffbankBatchSeq::<runtime::Runtime>::hashed_key_for(offbank),
        )?
        .unwrap_or_default();
    let pool = store.offbank(std::str::from_utf8(offbank).map_err(|_| "无效银行 CID")?)?;
    Ok(Arc::new(OffbankLedger::open(
        pool,
        offbank.clone(),
        operator.client.info().genesis_hash,
        at,
        seq,
        count == 0 && total == 0,
    )?))
}

/// 只更新网络身份，暂停和重新加载均不复制岗位解锁凭据。
pub(crate) struct NetworkIdentity(RwLock<Arc<tls::Profile>>);

impl NetworkIdentity {
    pub(crate) fn can_deliver(&self) -> bool {
        self.0.read().is_ok_and(|p|p.can_deliver())
    }

    pub(crate) fn interbank(&self, server:&str) -> Result<rustls::ClientConfig,String> {
        self.0.read().map_err(|_|"清算网络身份不可用")?.interbank(server)
    }

    pub(crate) fn interbank_relay(&self,leaf:rustls::pki_types::CertificateDer<'static>)->Result<rustls::ClientConfig,String>{
        self.0.read().map_err(|_|"清算网络身份不可用")?.interbank_relay(leaf)
    }

    pub(crate) fn merchant(&self) -> Result<rustls::ClientConfig, String> {
        self.0.read().map_err(|_| "清算网络身份不可用")?.merchant()
    }
}

/// 身份探测只依赖节点身份，资金入口在最终授权并同步账本后才发布。
pub struct Endpoint {
    pub identity: health::Identity,
    tls: Arc<NetworkIdentity>,
    active: RwLock<Option<Arc<rpc::OffbankRpcImpl>>>,
    running: RwLock<bool>,
}

impl Endpoint {
    pub fn profile(&self) -> Result<Arc<tls::Profile>,String> {
        self.tls.0.read().map(|p|p.clone()).map_err(|_|"清算网络身份不可用".into())
    }

    pub fn replace_profile(&self, profile: Arc<tls::Profile>) -> Result<(),String> {
        if self.identity.offbank_cid != profile.cid {return Err("清算行机构不匹配".into());}
        *self.tls.0.write().map_err(|_|"清算网络身份不可用")? = profile;
        Ok(())
    }

    pub(crate) fn commit_probe(&self, profile: Arc<tls::Profile>,
        save: impl FnOnce() -> Result<(),String>) -> Result<(),String> {
        let mut live = self.tls.0.write().map_err(|_|"清算网络身份不可用")?;
        if !live.matches_probe(&profile) { return Err("实际监听与待接管端点不符".into()); }
        save()?;
        *live = profile;
        Ok(())
    }

    // 暂停时等在执行的结算完成，再清空会话。恢复后必须重新核验最终块和账本。
    pub fn pause(&self) -> Result<(), String> {
        let mut running = self.running.write().map_err(|_| "清算任务锁异常")?;
        *running = false;
        self.publish(None)
    }

    pub fn resume(&self) -> Result<(), String> {
        *self.running.write().map_err(|_| "清算任务锁异常")? = true;
        Ok(())
    }

    pub fn funds(&self) -> Option<Arc<rpc::OffbankRpcImpl>> {
        self.active.read().ok()?.clone()
    }

    fn publish(&self, value: Option<Arc<rpc::OffbankRpcImpl>>) -> Result<(), String> {
        let mut slot = self.active.write().map_err(|_| "清算入口锁异常")?;
        if value.is_none() {
            if let Some(old) = slot.take() {
                *old.sessions.lock().map_err(|_| "清算会话锁异常")? = rpc::Sessions::default();
            }
        } else {
            *slot = value;
        }
        Ok(())
    }
}

/// 桌面内置数据库也只能在岗位核验通过后取得连接。
pub type Database = Box<dyn Fn() -> Result<String,String> + Send + Sync>;

fn authorized<T>(check: impl FnOnce() -> Result<AccountId32,String>,
    open: impl FnOnce() -> Result<T,String>) -> Result<T,String> {
    check()?;
    open()
}

fn connect(operator:&Arc<Operator>, database:&Database) -> Result<Arc<rpc::OffbankRpcImpl>,String> {
    authorized(|| operator.authorize(operator.head()), || {
        let url = database()?;
        if !onpsql::database_url_targets_local_host_only(&url)? {
            return Err("仅允许本机数据库".into());
        }
        let store = onpsql::Store::open(&url).map_err(|_| "无法访问节点数据库")?;
        let ledger = initialize(&store,operator)?;
        let sessions = Arc::new(std::sync::Mutex::new(rpc::Sessions::default()));
        sync_finalized(operator,&ledger,&sessions)?;
        let head=operator.head();
        operator.authorize(head)?;
        check_reserve(operator,&ledger,head)?;
        Ok(Arc::new(rpc::OffbankRpcImpl {
            sessions, reader: None, access_key: None, ledger, operator: operator.clone(),
        }))
    })
}

/// 只有取得入口锁和旧签名锁之后，才调用交接提交逻辑。
fn with_handover_locks<A,K,T>(active:&RwLock<A>, old_key:Option<&RwLock<K>>,
    commit:impl FnOnce(&mut A,Option<&mut K>)->Result<T,String>) -> Result<T,String> {
    let mut slot=active.write().map_err(|_|"清算入口锁异常")?;
    let mut old=old_key.map(|key|key.write()).transpose().map_err(|_|"原签名锁异常")?;
    commit(&mut slot,old.as_deref_mut())
}

fn signing_now() -> Option<u64> { nodeclient::signing::now_secs().ok() }

fn retire_live(store:&OffbankKeystore<'_>,endpoint:&Endpoint,operator:&Arc<Operator>) {
    if !endpoint.funds().is_some_and(|rpc| Arc::ptr_eq(&rpc.operator,operator)) {return;}
    if let Err(error)=store.finish_retirement(&operator.signer,|digest|SigningKey::sign_batch(&operator.key,digest)){
        log::warn!("新签名钱包已接管，旧凭据留待回收：{error}");
    }
}

/// 节点保留身份签名所需的公开上下文，关联机构无需重建公民链服务。
pub struct Control {
    pub base: std::path::PathBuf,
    pub changes: futures::channel::mpsc::UnboundedReceiver<tls::Change>,
    genesis: [u8;32],
    peer: String,
    cid: Option<String>,
    launch: Option<Box<dyn FnOnce(Arc<Endpoint>) + Send>>,
    startup: Arc<std::sync::Mutex<Option<keystore::Access>>>,
}

impl Control {
    pub fn genesis(&self) -> [u8;32] { self.genesis }
    pub fn peer_id(&self) -> &str { &self.peer }

    /// 仅构造身份探测环境，不分配任何资金能力。
    pub fn probe(base: &Path, genesis: [u8;32], peer: String) -> Result<Self,String> {
        Ok(Self {base:base.to_owned(), changes:tls::attach(base)?, genesis, peer, cid:None, launch:None,startup:Default::default()})
    }

    pub fn endpoint(&self, profile: Arc<tls::Profile>) -> Result<Arc<Endpoint>,String> {
        if self.cid.as_ref().is_some_and(|cid| cid != &profile.cid) {
            return Err("启动机构与 HTTPS 配置不一致".into());
        }
        let identity = health::Identity::new(self.genesis, &profile.cid, &self.peer)?;
        Ok(Arc::new(Endpoint {identity, tls:Arc::new(NetworkIdentity(RwLock::new(profile))), active:RwLock::new(None),running:RwLock::new(false)}))
    }

    // 一次性 CLI 凭据只参与本次节点初始化，不能等待未来任意一次界面启动。
    pub fn finish_startup(&mut self) {
        if let Ok(mut startup)=self.startup.lock(){startup.take();}
    }

    /// 钱包资金服务由最终登记、岗位签名器与账本校验控制。
    /// 客户端 CA 只决定能否取得商户或银行间的双向 TLS 身份。
    pub fn activate(&mut self, endpoint:&Arc<Endpoint>)->Result<(),String>{
        endpoint.resume()?;
        if let Some(launch)=self.launch.take(){launch(endpoint.clone());}
        Ok(())
    }

}

#[allow(clippy::too_many_arguments)]
pub fn start_from_cli(
    offbank_cid: Option<&str>,
    offbank_role: Option<&str>,
    access: Option<keystore::Access>,
    interval: Option<u64>,
    base: &Path,
    client: Arc<FullClient>,
    pool: Arc<crate::submitter::TxPool>,
    manager: &sc_service::TaskManager,
    peer: String,
    database: Option<Database>,
) -> Option<Control> {
    let mut control = Control::probe(base,client.info().genesis_hash.0,peer.clone())
        .map_err(|e|log::warn!("{e}")).ok()?;
    let base = base.to_owned();
    let role = offbank_cid.and(offbank_role).map(str::to_owned);
    let handle = manager.spawn_handle();
    // 启动口令仍是一次性的。设置页交付的新密钥从唯一运行槽读取。
    *control.startup.lock().ok()?=access;
    let startup=control.startup.clone();
    let launch = Box::new(move |endpoint: Arc<Endpoint>| {
        let weak = Arc::downgrade(&endpoint);
        let profile = endpoint.tls.clone();
        let cid = endpoint.identity.offbank_cid.clone();
        let mut access=startup.lock().ok().and_then(|mut slot|slot.take());
        handle.spawn_blocking("offbank", Some("offbank"), async move {
        let Some(database)=database else {return;};
        let system_role=entitybase::roles::ROLE_CODE_SYSTEM_ADMINISTRATOR;
        let Ok(role_code): Result<ActorRoleCode,_> = system_role.to_vec().try_into() else {return};
        let Ok(id) = InstitutionCidNumber::try_from(cid.as_bytes().to_vec()) else {return};
        let Ok(peer_code): Result<OffbankPeerId,_> = peer.into_bytes().try_into() else {return};
        let registration_key=StorageKey(offbank::RegistrationId::<runtime::Runtime>::hashed_key_for(&id));
        let mut operator:Option<Arc<Operator>>=None;
        let period = std::time::Duration::from_secs(interval.unwrap_or(300));
        let mut checked = None;
        let mut last_head = None;
        let mut checked_exit = None;
        let mut next_exit = std::time::Instant::now();
        let mut retired = false;
        let mut timer = tokio::time::interval(std::time::Duration::from_secs(3));
        timer.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        let mut next_sync = std::time::Instant::now();
        loop {
            timer.tick().await;
            let Some(endpoint)=weak.upgrade() else {return};
            let Ok(running) = endpoint.running.read() else {return};
            // 交接和批次提交串行。只有当前轮完成后，候选才可进入接管流程。
            let Ok(mut change)=SIGNER_CHANGE.lock() else {return};
            let chain=client.info();
            let finalized=chain.finalized_hash;
            let lookup=client.storage(finalized,&registration_key);
            let missing=matches!(&lookup,Ok(None));
            let registration=lookup.ok().flatten()
                .and_then(|value| <[u8;32]>::decode_all(&mut value.0.as_slice()).ok());
            let Some(registration)=registration else {
                let previous=endpoint.funds();
                if endpoint.publish(None).is_err() {return;}
                let now=std::time::Instant::now();
                if missing && !retired && (checked_exit!=Some(finalized) || now>=next_exit) {
                    checked_exit=Some(finalized);
                    next_exit=now+std::time::Duration::from_secs(30);
                    let tip=Head{height:chain.finalized_number,hash:finalized};
                    match finish_deregistration(&client,&database,&id,tip,previous.as_deref()) {
                        Ok(done)=>retired=done,
                        Err(error)=>log::warn!("最终注销待核对：{error}"),
                    }
                }
                if let Some(old)=operator.take(){
                    if let Ok(mut key)=old.key.write(){key.take();}
                }
                if let Some(pending)=change.take() {
                    if matches!(pending.setup,Setup::Replace(_)) {
                        let stored=OffbankKeystore{base:&base,genesis:client.info().genesis_hash,cid:&cid,
                            role:std::str::from_utf8(system_role).expect("系统管理员岗位码"),registration:pending.registration};
                        let _=stored.discard_staged();
                        if let Ok(mut failure)=HANDOVER_FAILURE.lock(){
                            *failure=Some((cid.clone(),"无法读取最终登记，保留原签名钱包".into()));
                        }
                    }
                }
                // 保留磁盘上的当前记录。稍后按最终登记复核，不能在未知状态接管。
                last_head=None;
                continue;
            };
            checked_exit=None;
            retired=false;
            if !matches!(client.storage(finalized,&StorageKey(
                entitybase::institution::closing::Jobs::hashed_key_for(&id)
            )), Ok(None)) {
                if endpoint.publish(None).is_err() {return;}
                if let Some(old)=operator.take() {
                    if let Ok(mut key)=old.key.write() {key.take();}
                }
                last_head=None;
                continue;
            }
            let store=OffbankKeystore{base:&base,genesis:client.info().genesis_hash,cid:&cid,
                role:std::str::from_utf8(system_role).expect("系统管理员岗位码"),registration};
            let expired=change.as_ref().is_some_and(|pending|signing_now().is_none_or(|now|pending.expires<=now));
            if change.is_none() || expired {
                if let Err(error)=store.discard_staged() {
                    log::warn!("无法清理未接管的候选密钥：{error}");
                }
                if expired {
                    change.take();
                    if let Ok(mut failure)=HANDOVER_FAILURE.lock(){
                        *failure=Some((cid.clone(),"钱包接管请求已过期，原凭据保持不变".into()));
                    }
                }
            }
            if !*running {last_head=None;next_sync=std::time::Instant::now();continue;}
            let generation=SIGNER_GENERATION.load(Ordering::Acquire);
            let build_operator=|key:SigningKey| Arc::new(Operator{client:client.clone(),offbank:id.clone(),
                registration,peer:peer_code.clone(),role:role_code.clone(),signer:key.account(),
                tls:profile.clone(),key:RwLock::new(Some(key)),generation:std::sync::atomic::AtomicU64::new(generation)});

            if let Some(pending)=change.take() {
                let attempt=(|| -> Result<Arc<Operator>,String> {
                    if pending.cid!=cid || pending.registration!=registration {
                        return Err("清算行登记已变化".into());
                    }
                    if has_unverified_ledger(&base).map_err(|_|"无法核对原账本")? {
                        return Err("存在未核验原账本".into());
                    }
                    let next=build_operator(pending.key);
                    let preflight=std::thread::scope(|s|s.spawn(||connect(&next,&database)).join())
                        .map_err(|_|"新签名器账本预检中断")??;
                    let latest=next.head();
                    next.authorize(latest)?;
                    if let Setup::Replace(ref handover)=pending.setup {
                        client.runtime_api().offbank_operator(latest.hash,id.clone(),peer_code.clone(),
                            role_code.clone(),handover.author.clone())
                            .map_err(|_|"无法复核更换授权")?.ok_or("更换授权钱包已失效")?;
                    }
                    let old_key=operator.as_ref().map(|old|&old.key);
                    with_handover_locks(&endpoint.active,old_key,|slot,old_key|{
                        let now=|| {
                            if next.head()!=latest {return Err("最终块已变化，请重新设置".to_owned());}
                            signing_now().ok_or_else(||"系统时间不可用".to_owned())
                        };
                        if pending.expires<=now()? {return Err("签名钱包设置请求已过期".into());}
                        let previous=slot.replace(preflight);
                        let sign=|digest:&[u8;32]|SigningKey::sign_batch(&next.key,digest);
                        let persisted=match pending.setup {
                            Setup::First(record)=>store.install(record,next.signer.clone().into(),pending.expires,now,sign),
                            Setup::Replace(handover)=>store.promote(handover.old,next.signer.clone().into(),now,sign),
                        };
                        if let Err(error)=persisted {
                            *slot=previous;
                            return Err(error);
                        }
                        let epoch=generation.wrapping_add(1);
                        next.generation.store(epoch,Ordering::Release);
                        SIGNER_GENERATION.store(epoch,Ordering::Release);
                        if let Some(key)=old_key{key.take();}
                        Ok(())
                    })?;
                    Ok(next)
                })();
                match attempt {
                    Ok(next)=>{
                        operator=Some(next.clone());
                        last_head=None;
                        next_sync=std::time::Instant::now();
                        // 新服务已经发布，才回收已经确认接管的旧凭据。
                        retire_live(&store,&endpoint,&next);
                    }
                    Err(error)=>{
                        let detail=if store.discard_staged().is_ok() {error}
                            else {format!("{error}，未能清理候选凭据")};
                        if let Ok(mut failure)=HANDOVER_FAILURE.lock(){
                            *failure=Some((cid.clone(),detail));
                        }
                    }
                }
            }

            if operator.is_none() && !has_unverified_ledger(&base).unwrap_or(true) {
                if let Some(unlock)=access.take() {
                    if role.as_deref().map(str::as_bytes)==Some(system_role) {
                        match store.apply(unlock,|key|account_state(&client,finalized,key).map(|_|())) {
                            Ok(Some(key))=>operator=Some(build_operator(key)),
                            Ok(None)=>{},
                            Err(error)=>log::warn!("清算岗位解锁失败：{error}"),
                        }
                    }
                }
            }
            let Some(active)=operator.clone() else {continue;};
            let at=active.head();
            let now=std::time::Instant::now();
            // 等待最终块期间仅查资格。授权变化立即关停，资金调度仍每 30 秒一次。
            if last_head==Some(at) && now<next_sync {continue;}
            last_head=Some(at);
            if active.authorize(at).is_err() {
                let _ = endpoint.publish(None);
                if let Ok(mut slot) = active.key.write() { slot.take(); }
                operator=None;
                continue;
            }
            let service=match endpoint.funds() {
                Some(_) if now<next_sync => continue,
                Some(rpc)=>rpc,
                None=>{
                    let result=std::thread::scope(|scope|scope.spawn(||connect(&active,&database)).join());
                    match result {
                        Ok(Ok(rpc))=>rpc,
                        _=>{
                            log::warn!("清算行账本尚未核验，保留身份自测");
                            next_sync=now+std::time::Duration::from_secs(30);
                            continue;
                        }
                    }
                }
            };
            next_sync=now+std::time::Duration::from_secs(30);
            let ledger=&service.ledger;
            let result=sync_finalized(&active,ledger,&service.sessions).and_then(|_| {
                active.authorize(active.head())?;
                if ledger.has_pending()? || active.closing(active.head(), &active.offbank)?.is_some() {
                    submitter::settle(&active,ledger,&pool)?;
                    checked=Some(std::time::Instant::now());
                } else if let Some(peer) = active.next_unpaired(active.head())? {
                    submitter::register_pair(&active, &pool, &peer)?;
                } else if !period.is_zero() && checked.is_none_or(|t:std::time::Instant|t.elapsed()>=period) {
                    check_reserve(&active,ledger,active.head())?;
                    checked=Some(std::time::Instant::now());
                }
                Ok::<(),String>(())
            });
            if let Err(error)=result {
                log::warn!("清算业务暂停，保留原流水：{error}");
                if endpoint.publish(None).is_err() {return;}
            } else {
                if endpoint.publish(Some(service)).is_err() {return;}
                retire_live(&store,&endpoint,&active);
            }
        }
        });
    });
    control.cid = offbank_cid.map(str::to_owned);
    control.launch = Some(launch);
    Some(control)
}

#[cfg(test)]
#[path = "../tests/integration.rs"]
mod tests;

/// 只按最终链顺序补读事件。
type Record = frame_system::EventRecord<runtime::RuntimeEvent, H256>;

use onapp_offbank::operations::settlement::Execution;

type Executions = std::collections::BTreeMap<(InstitutionCidNumber, u64), Execution>;

fn deregistration_seq(
    client: &FullClient,
    cid: &InstitutionCidNumber,
    at: Head,
    records: &[Record],
) -> Result<Option<u64>, String> {
    if !records.iter().any(|record| matches!(&record.event,
        runtime::RuntimeEvent::PrivateEntity(privateentity::Event::InstitutionDeregistered { cid_number })
            if cid_number == cid))
    {
        return Ok(None);
    }
    if client
        .storage(
            at.hash,
            &StorageKey(privateentity::Institutions::<runtime::Runtime>::hashed_key_for(cid)),
        )
        .map_err(|_| "无法核对最终机构注销")?
        .is_some()
        || finalized_value::<[u8; 32]>(
            client,
            at,
            offbank::RegistrationId::<runtime::Runtime>::hashed_key_for(cid),
        )?
        .is_some()
        || finalized_value::<u64>(
            client,
            at,
            offbank::OffbankAccountCount::<runtime::Runtime>::hashed_key_for(cid),
        )?
        .unwrap_or_default()
            != 0
        || finalized_value::<u128>(
            client,
            at,
            offbank::OffbankTotalDeposits::<runtime::Runtime>::hashed_key_for(cid),
        )?
        .unwrap_or_default()
            != 0
    {
        return Err("最终注销和清算账务状态不符".into());
    }
    Ok(Some(
        finalized_value::<u64>(
            client,
            at,
            offbank::LastOffbankBatchSeq::<runtime::Runtime>::hashed_key_for(cid),
        )?
        .unwrap_or_default(),
    ))
}

fn finish_deregistration(
    client: &FullClient,
    database: &Database,
    cid: &InstitutionCidNumber,
    tip: Head,
    active: Option<&rpc::OffbankRpcImpl>,
) -> Result<bool, String> {
    if client
        .storage(
            tip.hash,
            &StorageKey(privateentity::Institutions::<runtime::Runtime>::hashed_key_for(cid)),
        )
        .map_err(|_| "无法核对最终机构注销")?
        .is_some()
    {
        return Ok(false);
    }
    let genesis = client.info().genesis_hash;
    if let Some(service) = active {
        return clear_finalized_ledger(client, &service.ledger, tip);
    }

    // 重启或暂停后先读已存在且归属正确的账本。查到最终注销事件后才打开写连接。
    let url = database()?;
    if !onpsql::database_url_targets_local_host_only(&url)? {
        return Err("仅允许本机数据库".into());
    }
    let store = onpsql::Store::open(&url).map_err(|_| "无法访问节点数据库")?;
    let text = std::str::from_utf8(cid).map_err(|_| "无效银行 CID")?;
    let pool = match store.offbank_reader(text) {
        Ok(pool) => pool,
        Err(reason) if reason == "未开通该主体模块或数据库归属不符" => {
            return Ok(false);
        }
        Err(reason) => return Err(reason),
    };
    let ledger = OffbankLedger::existing(pool, cid.clone(), genesis);
    let previous = ledger.retirement_head()?;
    let Some((at, seq)) = find_deregistration(client, cid, previous, tip)? else {
        return Ok(false);
    };
    if at != previous {
        OffbankLedger::existing(store.offbank(text)?, cid.clone(), genesis)
            .deregister_confirmed(previous, at, seq, closing_sealed(client, cid, at)?)?;
    }
    Ok(true)
}

fn clear_finalized_ledger(
    client: &FullClient,
    ledger: &OffbankLedger,
    tip: Head,
) -> Result<bool, String> {
    let previous = ledger.head()?;
    let Some((at, seq)) = find_deregistration(client, &ledger.offbank, previous, tip)? else {
        return Ok(false);
    };
    ledger.deregister_confirmed(previous, at, seq, closing_sealed(client, &ledger.offbank, at)?)?;
    Ok(true)
}

fn closing_sealed(client: &FullClient, cid: &InstitutionCidNumber, at: Head) -> Result<bool, String> {
    let header = client.header(at.hash).map_err(|_|"无法核对注销区块头")?
        .ok_or("缺少注销区块头")?;
    let parent = Head { height: at.height.checked_sub(1).ok_or("注销高度无效")?, hash:*header.parent_hash() };
    let cutoff = finalized_value::<u32>(client, parent,
        offbank::ClosingSeals::<runtime::Runtime>::hashed_key_for(cid))?;
    Ok(cutoff.is_some_and(|cutoff| cutoff <= parent.height))
}

fn find_deregistration(
    client: &FullClient,
    cid: &InstitutionCidNumber,
    previous: Head,
    tip: Head,
) -> Result<Option<(Head, u64)>, String> {
    if previous.height > tip.height
        || client.hash(tip.height).map_err(|_| "无法核对最终块")? != Some(tip.hash)
        || client.hash(previous.height).map_err(|_| "无法核对历史块")? != Some(previous.hash)
    {
        return Err("历史游标不属于当前最终链".into());
    }
    for height in (previous.height..=tip.height).rev() {
        let hash = client
            .hash(height)
            .map_err(|_| "区块读取失败")?
            .ok_or("最终块尚未就绪")?;
        let at = Head { height, hash };
        let records = finalized_value::<Vec<Record>>(
            client,
            at,
            frame_support::storage::storage_prefix(b"System", b"Events").to_vec(),
        )?
        .unwrap_or_default();
        if let Some(seq) = deregistration_seq(client, cid, at, &records)? {
            return Ok(Some((at, seq)));
        }
    }
    Ok(None)
}

/// 同一阶段的证据只读一次，不能拿同块另一笔交易的划转或成功事件补位。
fn block_executions(
    genesis: H256,
    records: &[Record],
    body: &[sp_runtime::OpaqueExtrinsic],
) -> Result<Executions, String> {
    let mut grouped = std::collections::BTreeMap::<u32, Vec<&runtime::RuntimeEvent>>::new();
    for r in records {
        if let frame_system::Phase::ApplyExtrinsic(i) = r.phase {
            grouped.entry(i).or_default().push(&r.event);
        } else if matches!(
            &r.event,
            runtime::RuntimeEvent::Offbank(Event::OffbankBatchSettled { .. })
        ) {
            return Err("结算事件缺少交易索引".into());
        }
    }
    let mut checked = Executions::new();
    for (i, events) in grouped {
        if !events.iter().any(|e| {
            matches!(
                e,
                runtime::RuntimeEvent::Offbank(Event::OffbankBatchSettled { .. })
            )
        }) {
            continue;
        }
        let raw = body.get(i as usize).ok_or("交易索引越界")?.encode();
        let proof = Execution::verify(genesis, &raw, &events)?;
        if checked
            .insert((proof.offbank.clone(), proof.seq), proof)
            .is_some()
        {
            return Err("同一最终块重复结算".into());
        }
    }
    Ok(checked)
}

pub(crate) struct PendingSettlement {
    pub offbank: InstitutionCidNumber,
    pub seq: u64,
    pub hash: H256,
    pub signer: AccountId32,
    pub cross_bank: bool,
    nonce: u32,
}

pub(crate) fn pending_settlement(raw: &[u8]) -> Result<PendingSettlement, String> {
    use runtime::extrinsic::Proof;
    use sp_runtime::{generic::Preamble, traits::ExtensionVariant};

    let xt = runtime::UncheckedExtrinsic::decode_all(&mut &raw[..])
        .map_err(|_| "原批次交易编码无效")?;
    let runtime::RuntimeCall::Offbank(offbank::Call::settle {
        actor_cid_number, batch_seq, batch_hash, batch, ..
    }) = xt.0.function else { return Err("原交易不是清算批次".into()); };
    let Preamble::General(ExtensionVariant::Other(pipeline)) = xt.0.preamble else {
        return Err("原批次缺少账户认证".into());
    };
    let (auth, checks) = pipeline.extension;
    let account = match auth.0 {
        Proof::Sr25519 { account, .. }
        | Proof::First { account, .. }
        | Proof::Stored { account, .. } => account,
    };
    Ok(PendingSettlement {
        offbank: actor_cid_number,
        seq: batch_seq,
        hash: batch_hash,
        signer: AccountId32::new(account),
        cross_bank: batch.iter().any(|item| matches!(&item.recipient_subject, offbank::Recipient::Offbank(_))),
        nonce: checks.7.0,
    })
}

/// 只在同次银行登记且原批次从未执行时，用最终状态证明原交易序号已经失效。
pub(crate) fn stale_settlement(operator: &Operator, at: Head, batch: &PendingSettlement,
    registration: H256,
) -> Result<bool, String> {
    use frame_system_rpc_runtime_api::AccountNonceApi;

    let current = operator.value::<[u8;32]>(at,
        offbank::RegistrationId::<runtime::Runtime>::hashed_key_for(&batch.offbank))?;
    let last = operator.value::<u64>(at,
        offbank::LastOffbankBatchSeq::<runtime::Runtime>::hashed_key_for(&batch.offbank))?
        .unwrap_or_default();
    if current.map(H256::from) != Some(registration) || last.checked_add(1) != Some(batch.seq) {
        return Ok(false);
    }
    let live = operator.client.runtime_api().account_nonce(at.hash, batch.signer.clone())
        .map_err(|_| "无法核对最终账户序号")?;
    let mut key = frame_support::storage::storage_prefix(b"Runtime", b"ReapedNonces").to_vec();
    let account = batch.signer.encode();
    key.extend(sp_io::hashing::blake2_128(&account));
    key.extend(account);
    let reaped = operator.value::<u32>(at, key)?.unwrap_or_default();
    Ok(live.max(reaped) > batch.nonce)
}

fn sync_finalized(
    operator: &Operator,
    ledger: &OffbankLedger,
    sessions: &std::sync::Mutex<crate::rpc::Sessions>,
) -> Result<(), String> {
    let tip = operator.head();
    if let Err(reason) = operator.authorize(tip) {
        // 注销最终确认后即使登记已经移除，也必须立即撤销本行会话并停止新业务。
        *sessions.lock().map_err(|_| "银行会话不可用")? = crate::rpc::Sessions::default();
        return Err(reason);
    }
    let mut cursor = ledger.head()?;
    if cursor.height > tip.height
        || operator
            .client
            .hash(cursor.height)
            .map_err(|_| "无法核对历史块")?
            != Some(cursor.hash)
    {
        return Err("历史游标不属于当前最终链".into());
    }
    while cursor.height < tip.height {
        let height = cursor.height + 1;
        let hash = operator
            .client
            .hash(height)
            .map_err(|_| "区块读取失败")?
            .ok_or("最终块尚未就绪")?;
        let next = Head { height, hash };
        let header = operator
            .client
            .header(hash)
            .map_err(|_| "区块头读取失败")?
            .ok_or("缺少最终区块头")?;
        let records = operator
            .value::<Vec<Record>>(
                next,
                frame_support::storage::storage_prefix(b"System", b"Events").to_vec(),
            )?
            .ok_or("缺少最终块事件")?;
        if let Some(seq)=deregistration_seq(&operator.client,&ledger.offbank,next,&records)? {
            *sessions.lock().map_err(|_| "银行会话不可用")?=crate::rpc::Sessions::default();
            if *header.parent_hash()!=cursor.hash {
                return Err("最终注销块不连续".into());
            }
            ledger.deregister_confirmed(cursor,next,seq,closing_sealed(&operator.client,&ledger.offbank,next)?)?;
            cursor=next;
            continue;
        }
        let pending = ledger.pending_hash()?;
        let has_batch = records.iter().any(|r| {
            matches!(
                &r.event,
                runtime::RuntimeEvent::Offbank(Event::OffbankBatchSettled { .. })
            )
        });
        let mut proofs = if has_batch || pending.is_some() {
            let body = operator
                .client
                .block_body(hash)
                .map_err(|_| "读取结算区块失败")?
                .ok_or("缺少最终结算区块体")?;
            let checked = block_executions(ledger.genesis, &records, &body)?;
            if let Some(expected) = pending {
                if check_pending(expected, &body, &records, &checked)? {
                    ledger.record_failure(next, expected)?;
                }
            }
            checked
        } else {
            Executions::new()
        };
        let sealed = operator.value::<u32>(next,
            offbank::ClosingSeals::<runtime::Runtime>::hashed_key_for(&ledger.offbank))?.is_some();
        let audit = if !sealed && (has_batch || next == tip) {
            Some(chain_state(operator, ledger, next)?)
        } else {
            None
        };
        if let Some(after) = audit.filter(|_| has_batch) {
            reconcile_block(
                &ledger.offbank,
                chain_state(operator, ledger, cursor)?,
                after,
                &records,
                &proofs,
            )?;
        }
        // 跨行网络调用不占用会话锁，不以未核实的资金增加可用余额。
        for proof in proofs.values() {
            let offbank_cid = &proof.offbank;
            if offbank_cid == &ledger.offbank {
                continue;
            }
            let staged = ledger.staged(offbank_cid, proof.seq, proof.hash)?;
            if !proof.items.iter().any(|item|matches!(&item.recipient_subject,offbank::Recipient::Offbank(b) if b==&ledger.offbank)){
                if staged.is_some(){return Err("原交易不含本行预留".into());}
                continue;
            }
            let delivery = match staged {
                Some(d) => d,
                None => operator.recover(ledger, offbank_cid, proof.seq, proof.hash)?,
            };
            let v = delivery.verify(ledger.genesis, &ledger.offbank)?;
            if v.payer != proof.offbank
                || v.hash != proof.hash
                || v.seq != proof.seq
                || v.signer != proof.signer
                || v.role != proof.role
                || v.main != proof.main
                || v.items != proof.items
                || v.signature != proof.signature
            {
                return Err("原交付与最终结算不符".into());
            }
            ledger.stage(cursor, &delivery)?;
        }
        // 连续回放每一块，A→B→A 也必须撤销旧会话。发布新进度前先失效。
        let mut state = sessions.lock().map_err(|_| "银行会话不可用")?;
        let mut events = Vec::new();
        for record in records {
            match &record.event {
                runtime::RuntimeEvent::Identity(identity::Event::CidAccountIdRebound {
                    previous_account_id,
                    ..
                }) => state.revoke(previous_account_id),
                runtime::RuntimeEvent::Offbank(Event::Closed { offbank_cid, user })
                    if offbank_cid == &ledger.offbank =>
                {
                    state.revoke(user)
                }
                runtime::RuntimeEvent::Offbank(
                    Event::OffbankEndpointUpdated { cid_number, .. }
                    | Event::OffbankRegistered { cid_number, .. }
                    | Event::OffbankUnregistered { cid_number, .. },
                ) if cid_number == &ledger.offbank => *state = crate::rpc::Sessions::default(),
                _ => {}
            }
            let runtime::RuntimeEvent::Offbank(event) = record.event else {
                continue;
            };
            events.push(event);
        }
        ledger.finalize_checked(next, *header.parent_hash(), &events, &mut proofs, audit)?;
        cursor = next;
    }
    Ok(())
}

#[cfg(test)]
#[path = "../tests/listener.rs"]
mod listener_tests;

/// 核对原交易在同一最终块内的执行结果。
fn check_pending(
    expected: H256,
    body: &[sp_runtime::OpaqueExtrinsic],
    records: &[Record],
    proofs: &Executions,
) -> Result<bool, String> {
    if proofs.values().any(|p| p.transaction == expected) {
        return Ok(false);
    }
    let Some(index) = body
        .iter()
        .position(|xt| H256::from(sp_io::hashing::blake2_256(&xt.encode())) == expected)
    else {
        return Ok(false);
    };
    let mut failed = false;
    for r in records
        .iter()
        .filter(|r| r.phase == frame_system::Phase::ApplyExtrinsic(index as u32))
    {
        match &r.event {
            runtime::RuntimeEvent::System(frame_system::Event::ExtrinsicFailed { .. })
                if !failed =>
            {
                failed = true
            }
            runtime::RuntimeEvent::System(
                frame_system::Event::ExtrinsicSuccess { .. }
                | frame_system::Event::ExtrinsicFailed { .. },
            ) => return Err("原交易终态与结算事件不符".into()),
            _ => {}
        }
    }
    if !failed {
        return Err("原结算交易没有最终结果".into());
    }
    Ok(true)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ChainState {
    count: u64,
    seq: u64,
    liability: u128,
    balance: u128,
}

/// 逐个最终块复算资金变化。按整块处理同块充值、提现及机构转账，不能把它们归入结算。
fn reconcile_block(
    offbank: &InstitutionCidNumber,
    mut before: ChainState,
    after: ChainState,
    records: &[Record],
    proofs: &Executions,
) -> Result<(), String> {
    use runtime::{RuntimeEvent as E, configs::AccountEvent as A};
    let source = onapp_offbank::operations::settlement::reserve_account(offbank);
    for r in records {
        match &r.event {
            E::Balances(A::Transfer { from, to, amount }) => {
                if from == &source {
                    before.balance = before
                        .balance
                        .checked_sub(*amount)
                        .ok_or("清算本金支出越界")?;
                }
                if to == &source {
                    before.balance = before
                        .balance
                        .checked_add(*amount)
                        .ok_or("清算本金收入越界")?;
                }
            }
            E::Balances(
                A::Deposit { who, amount }
                | A::Minted { who, amount }
                | A::Unreserved { who, amount },
            ) if who == &source => {
                before.balance = before
                    .balance
                    .checked_add(*amount)
                    .ok_or("清算余额增加越界")?;
            }
            E::Balances(
                A::Withdraw { who, amount }
                | A::Burned { who, amount }
                | A::Reserved { who, amount },
            ) if who == &source => {
                before.balance = before
                    .balance
                    .checked_sub(*amount)
                    .ok_or("清算余额扣减越界")?;
            }
            E::Offbank(Event::Opened { offbank_cid, .. }) if offbank_cid == offbank => {
                before.count = before.count.checked_add(1).ok_or("开户数越界")?;
            }
            E::Offbank(Event::Closed { offbank_cid, .. }) if offbank_cid == offbank => {
                before.count = before.count.checked_sub(1).ok_or("销户数越界")?;
            }
            E::Offbank(Event::Deposited {
                offbank_cid, amount, ..
            }) if offbank_cid == offbank => {
                before.liability = before
                    .liability
                    .checked_add(*amount)
                    .ok_or("充值负债越界")?;
            }
            E::Offbank(Event::Withdrawn {
                offbank_cid,
                amount,
                fee,
                ..
            }) if offbank_cid == offbank => {
                before.liability = before
                    .liability
                    .checked_sub(*amount)
                    .and_then(|n| n.checked_sub(*fee))
                    .ok_or("提现负债越界")?;
            }
            E::Offbank(Event::OffbankBatchSettled {
                offbank_cid,
                batch_seq,
                ..
            }) => {
                let proof = proofs
                    .get(&(offbank_cid.clone(), *batch_seq))
                    .ok_or("缺少最终批次")?;
                if offbank_cid == offbank {
                    if before.seq.checked_add(1) != Some(*batch_seq) {
                        return Err("本行最终批次不连续".into());
                    }
                    before.seq = *batch_seq;
                    before.liability = before
                        .liability
                        .checked_sub(proof.total)
                        .ok_or("清算负债不足")?;
                } else {
                    for item in &proof.items {
                        if matches!(&item.recipient_subject,offbank::Recipient::Offbank(target) if target==offbank)
                        {
                            if item.recipient_account_id != source {
                                return Err("跨行本金目标错误".into());
                            }
                            before.liability = before
                                .liability
                                .checked_add(item.amount)
                                .ok_or("跨行负债越界")?;
                        }
                    }
                }
            }
            _ => {}
        }
    }
    if before != after || after.balance < after.liability {
        return Err("最终块资金变动与本行账户、负债或序号不符".into());
    }
    Ok(())
}

/// 在同一最终块核对本行账本和链上总负债。
fn chain_state(
    operator: &Operator,
    ledger: &OffbankLedger,
    at: Head,
) -> Result<ChainState, String> {
    let key = offbank::OffbankTotalDeposits::<runtime::Runtime>::hashed_key_for(&ledger.offbank);
    let expected = operator.value::<u128>(at, key)?.unwrap_or_default();
    let count = operator
        .value::<u64>(
            at,
            offbank::OffbankAccountCount::<runtime::Runtime>::hashed_key_for(&ledger.offbank),
        )?
        .unwrap_or_default();
    let seq = operator
        .value::<u64>(
            at,
            offbank::LastOffbankBatchSeq::<runtime::Runtime>::hashed_key_for(&ledger.offbank),
        )?
        .unwrap_or_default();
    // 只使用同一最终块的清算账户可用余额，机构自有资金不计入用户负债。
    type Info = frame_system::AccountInfo<
        runtime::Nonce,
        <runtime::Runtime as frame_system::Config>::AccountData,
    >;
    let account =
        frame_system::Account::<runtime::Runtime>::hashed_key_for(onapp_offbank::operations::settlement::reserve_account(&ledger.offbank));
    let balance = operator
        .value::<Info>(at, account)?
        .ok_or("清算账户缺失")?
        .data
        .free;
    Ok(ChainState {
        count,
        seq,
        liability: expected,
        balance,
    })
}

fn check_reserve(operator: &Operator, ledger: &OffbankLedger, at: Head) -> Result<u128, String> {
    let ChainState {
        count,
        seq,
        liability: expected,
        balance,
    } = chain_state(operator, ledger, at)?;
    ledger.reconcile(at, count, seq, expected)?;
    // 注册资金可承担经营费。低于注册金额仍可经营，绝不能动用用户负债。
    balance
        .checked_sub(expected)
        .ok_or_else(|| "清算账户未足额覆盖用户负债".into())
}

#[cfg(test)]
#[path = "../tests/reserve.rs"]
mod reserve_tests;

/// 首期文件账本按节点根目录下的存储布局识别，目录改名不能绕过开库前检查。
fn has_unverified_ledger(base: &Path) -> std::io::Result<bool> {
    for entry in std::fs::read_dir(base)? {
        let entry = entry?;
        if !entry.file_name().to_string_lossy().ends_with("_step1") {
            continue;
        }
        let kind = entry.file_type()?;
        if kind.is_symlink() || !kind.is_dir() {
            return Ok(true);
        }
        match std::fs::symlink_metadata(entry.path().join("ledger.enc")) {
            Ok(_) => return Ok(true),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
    }
    Ok(false)
}
