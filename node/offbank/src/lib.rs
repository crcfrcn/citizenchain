//! 清算行按本机 PeerId、岗位、密钥及最终链状态显式启用。普通节点不开户。
pub mod commands;
pub mod health;
pub mod keystore;
pub mod ledger;
pub mod rpc;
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
}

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
        self.client
            .storage(at.hash, &StorageKey(key))
            .map_err(|_| "最终块读取失败")?
            .map(|raw| {
                V::decode_all(&mut raw.0.as_slice()).map_err(|_| "清算存储编码不符".to_string())
            })
            .transpose()
    }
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

/// 节点保留身份签名所需的公开上下文，关联机构无需重建公民链服务。
pub struct Control {
    pub base: std::path::PathBuf,
    pub changes: futures::channel::mpsc::UnboundedReceiver<tls::Change>,
    genesis: [u8;32],
    peer: String,
    cid: Option<String>,
    launch: Option<Box<dyn FnOnce(Arc<Endpoint>) + Send>>,
}

impl Control {
    /// 仅构造身份探测环境，不分配任何资金能力。
    pub fn probe(base: &Path, genesis: [u8;32], peer: String) -> Result<Self,String> {
        Ok(Self {base:base.to_owned(), changes:tls::attach(base)?, genesis, peer, cid:None, launch:None})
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
        self.launch.take();
    }

    pub fn activate(&mut self, endpoint: &Arc<Endpoint>, trusted: bool) -> Result<(),String> {
        if trusted {
            endpoint.resume()?;
            if let Some(launch) = self.launch.take() { launch(endpoint.clone()); }
        }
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
    // 管理命令使用独立的一次性授权，不需要 TLS 身份，不打开账本或启动结算。
    if access.as_ref().is_some_and(|a| a.management()) {
        let result = (|| -> Result<(), String> {
            let access = access.ok_or("未提供岗位凭据")?;
            let cid = offbank_cid.ok_or("缺少清算行")?;
            let role = offbank_role.ok_or("缺少结算岗位")?;
            let id: InstitutionCidNumber = cid.as_bytes().to_vec().try_into().map_err(|_| "机构越界")?;
            let at = client.info().finalized_hash;
            let registration = if access.removal() { [0;32] } else {
                let storage = StorageKey(offbank::RegistrationId::<runtime::Runtime>::hashed_key_for(&id));
                let value = client.storage(at, &storage).map_err(|_| "登记不可读")?.ok_or("清算行未最终登记")?;
                <[u8;32]>::decode_all(&mut value.0.as_slice()).map_err(|_| "清算登记无效")?
            };
            let store = OffbankKeystore{base, genesis:client.info().genesis_hash,cid,role,registration};
            store.apply(access, |key| {
                let latest = client.info().finalized_hash;
                let storage = StorageKey(offbank::RegistrationId::<runtime::Runtime>::hashed_key_for(&id));
                let current = client.storage(latest,&storage).map_err(|_| "登记不可读")?.ok_or("登记已撤销")?;
                if current.0.as_slice()!=registration {return Err("登记已变化".into());}
                account_state(&client,latest,key)?;
                client.runtime_api().offbank_operator(latest,id.clone(),
                    peer.as_bytes().to_vec().try_into().map_err(|_|"节点编号越界")?,
                    role.as_bytes().to_vec().try_into().map_err(|_|"岗位越界")?,key.account())
                    .map_err(|_|"岗位查询失败")?.ok_or("未授权的清算岗位")?;
                Ok(())
            })?;
            Ok(())
        })();
        match result {
            Ok(()) => log::info!("清算岗位凭据操作完成，未解锁资金服务"),
            Err(e) => log::warn!("清算岗位凭据操作失败：{e}"),
        }
        return None;
    }
    let mut control = Control::probe(base,client.info().genesis_hash.0,peer.clone())
        .map_err(|e|log::warn!("{e}")).ok()?;
    let base = base.to_owned();
    let role = offbank_cid.and(offbank_role).map(str::to_owned);
    let handle = manager.spawn_handle();
    // 仅在监听和信任根就绪后消费一次岗位凭据，启停不复制口令。
    let launch = Box::new(move |endpoint: Arc<Endpoint>| {
        let weak = Arc::downgrade(&endpoint);
        let profile = endpoint.tls.clone();
        let cid = endpoint.identity.offbank_cid.clone();
        handle.spawn_blocking("offbank", Some("offbank"), async move {
        let (Some(role),Some(access),Some(database)) = (role,access,database) else {
            log::warn!("清算行仅提供身份自测，资金配置未齐备");
            return;
        };
        let Ok(id) = InstitutionCidNumber::try_from(cid.as_bytes().to_vec()) else {return};
        let registration_key=StorageKey(offbank::RegistrationId::<runtime::Runtime>::hashed_key_for(&id));
        // 登记仅入池或仅出现在最佳块时，仍只允许身份自测。
        let registration=loop {
            let Some(current) = weak.upgrade() else {return};
            if !current.running.read().is_ok_and(|v| *v) {
                tokio::time::sleep(std::time::Duration::from_secs(3)).await;
                continue;
            }
            let finalized=client.info().finalized_hash;
            if let Ok(Some(value))=client.storage(finalized,&registration_key) {
                if let Ok(registration)=<[u8;32]>::decode_all(&mut value.0.as_slice()) {
                    break registration;
                }
            }
            tokio::time::sleep(std::time::Duration::from_secs(3)).await;
        };
        let prepare = || -> Result<Operator,String> {
            if role.trim().is_empty() {return Err("缺少岗位或解锁凭据".into());}
            if has_unverified_ledger(&base).map_err(|_| "无法核对原账本")? {
                return Err("存在未核验原账本，禁止开空库".into());
            }
            let store=OffbankKeystore{base:&base,genesis:client.info().genesis_hash,cid:&cid,role:&role,registration};
            let signing=store.apply(access,|key|account_state(&client,client.info().finalized_hash,key).map(|_| ()))?
                .ok_or("未解锁清算岗位")?;
            Ok(Operator {
                client,
                offbank: id,
                tls: profile,
                registration,
                peer: peer.into_bytes().try_into().map_err(|_| "PeerId 过长")?,
                role: role.into_bytes().try_into().map_err(|_| "结算岗位码过长")?,
                signer: signing.account(),
                key: RwLock::new(Some(signing)),
            })
        };
        let prepared = {
            let Some(current) = weak.upgrade() else {return};
            let Ok(running) = current.running.read() else {return};
            if !*running {return;}
            prepare()
        };
        let operator = match prepared {
            Ok(op)=>Arc::new(op),
            Err(reason)=>{log::warn!("清算行仅提供身份自测：{reason}");return;}
        };
        let period = std::time::Duration::from_secs(interval.unwrap_or(300));
        let mut checked = None;
        let mut last_head = None;
        let mut timer = tokio::time::interval(std::time::Duration::from_secs(3));
        timer.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        let mut next_sync = std::time::Instant::now();
        loop {
            timer.tick().await;
            let Some(endpoint)=weak.upgrade() else {return};
            let Ok(running) = endpoint.running.read() else {return};
            if !*running {last_head=None;next_sync=std::time::Instant::now();continue;}
            let at=operator.head();
            let now=std::time::Instant::now();
            // 等待最终块期间仅查资格。授权变化立即关停，资金调度仍每 30 秒一次。
            if last_head==Some(at) && now<next_sync {continue;}
            last_head=Some(at);
            if operator.authorize(at).is_err() {
                let _ = endpoint.publish(None);
                if let Ok(mut slot) = operator.key.write() { slot.take(); }
                return;
            }
            let service=match endpoint.funds() {
                Some(_) if now<next_sync => continue,
                Some(rpc)=>rpc,
                None=>{
                    let result=std::thread::scope(|scope|scope.spawn(||connect(&operator,&database)).join());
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
            let result=sync_finalized(&operator,ledger,&service.sessions).and_then(|_| {
                operator.authorize(operator.head())?;
                if ledger.has_pending()? {
                    submitter::settle(&operator,ledger,&pool)?;
                    checked=Some(std::time::Instant::now());
                } else if !period.is_zero() && checked.is_none_or(|t:std::time::Instant|t.elapsed()>=period) {
                    check_reserve(&operator,ledger,operator.head())?;
                    checked=Some(std::time::Instant::now());
                }
                Ok::<(),String>(())
            });
            if let Err(error)=result {
                log::warn!("清算业务暂停，保留原流水：{error}");
                if endpoint.publish(None).is_err() {return;}
            } else if endpoint.publish(Some(service)).is_err() {return;}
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

use nodeon::offbank::Execution;

type Executions = std::collections::BTreeMap<(InstitutionCidNumber, u64), Execution>;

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
                check_pending(expected, &body, &records, &checked)?;
            }
            checked
        } else {
            Executions::new()
        };
        let audit = if has_batch || next == tip {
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

/// 已提交且未知时只认原哈希。失败不核销、不释放、不自动重签，保留原批次待核对。
fn check_pending(
    expected: H256,
    body: &[sp_runtime::OpaqueExtrinsic],
    records: &[Record],
    proofs: &Executions,
) -> Result<(), String> {
    if proofs.values().any(|p| p.transaction == expected) {
        return Ok(());
    }
    let Some(index) = body
        .iter()
        .position(|xt| H256::from(sp_io::hashing::blake2_256(&xt.encode())) == expected)
    else {
        return Ok(());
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
    log::warn!("本行结算交易最终失败，保留原哈希及未核销应付");
    Ok(())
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
    let source = ledger::reserve_account(offbank);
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
        frame_system::Account::<runtime::Runtime>::hashed_key_for(ledger::reserve_account(&ledger.offbank));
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
