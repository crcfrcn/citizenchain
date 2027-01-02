//! 组装创世制度状态，在导入和升级边界执行节点守卫。 / Assemble the state of the creation system, and execute node guards in the introduction and upgrade of the boundary.

use codec::Decode;
use nodeclient::types::FullBackend;
use nodeclient::types::FullClient;
use runtime::opaque::Block;
use sc_client_api::backend::Backend as _;
use sc_client_api::backend::TrieCacheContext;
use sc_client_api::StorageProvider;
use sc_consensus::BlockCheckParams;
use sc_consensus::BlockImport;
use sc_consensus::BlockImportParams;
use sc_consensus::ImportResult;
use sc_consensus::StateAction;
use sc_consensus::StorageChanges;
use sp_api::ApiExt;
use sp_api::Core;
use sp_api::Metadata;
use sp_api::ProvideRuntimeApi;
use sp_block_builder::BlockBuilder;
use sp_blockchain::HeaderBackend;
use sp_consensus::Error as ConsensusError;
use sp_runtime::traits::Block as BlockT;
use sp_runtime::traits::Header as HeaderT;
use sp_storage::StorageKey;
use std::collections::BTreeMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use nodeclient::codec::RuntimeStorage;

/// 除宪法外的节点永久规则统一导入包装器。 / Except for the Constitution, the permanent rules of nodes are uniformly imported into the wrapper.
pub struct NodeGuard<I> {
    inner: I,
    client: Arc<FullClient>,
    backend: Arc<FullBackend>,
    cid_lifecycle: Option<Arc<crate::guard::cid_lifecycle::GenesisReference>>,
    genesis: Result<Arc<PreparedGenesis>, String>,
    expected_hash: sp_core::H256,
    expected_root: sp_core::H256,
    upgrade_rejection: Option<UpgradeRejection>,
}

/// 两层守卫仅交付父块和准确交易哈希，由节点服务拥有交易池操作。 / Guards deliver only the parent and exact transaction hash; the service owns pool mutation.
pub type UpgradeRejection = Arc<
    dyn Fn(sp_core::H256, sp_core::H256) -> Pin<Box<dyn Future<Output = ()> + Send>> + Send + Sync,
>;

/// 明确违反规则与无法完成检查必须分开；后者不能作为删池依据。 / Distinguish a rule violation from an unavailable verification before invalidating a transaction.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum GuardFailure {
    Violation(String),
    Unavailable(String),
}

impl From<String> for GuardFailure {
    fn from(reason: String) -> Self {
        Self::Unavailable(reason)
    }
}

impl From<&str> for GuardFailure {
    fn from(reason: &str) -> Self {
        Self::Unavailable(reason.into())
    }
}

impl std::fmt::Display for GuardFailure {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Violation(reason) | Self::Unavailable(reason) => formatter.write_str(reason),
        }
    }
}

/// 仅在已验证的当前父块上匹配非法程序或复核状态前缀，定位准确责任交易。 / Match intrinsically invalid code or verify state prefixes on the validated current parent.
pub(crate) fn rejected_upgrades(
    client: &Arc<FullClient>,
    params: &BlockImportParams<Block>,
    intrinsic: Option<sp_core::H256>,
    mut check: impl FnMut(&mut BlockImportParams<Block>) -> Result<bool, String>,
) -> Result<Vec<sp_core::H256>, String> {
    use codec::Encode;
    use sp_runtime::traits::{BlakeTwo256, Hash as _};
    let parent = *params.header.parent_hash();
    if parent != client.info().best_hash {
        return Ok(Vec::new());
    }
    let body = params.body.as_ref().ok_or("归因区块缺少正文")?;
    let metadata = client
        .runtime_api()
        .metadata(parent)
        .map_err(|_| "归因元数据不可读")?;
    let indices = crate::guard::runtime_policy::upgrade_indices(body, &metadata, intrinsic)?;
    // 接口本身明确非法时，已验证的后置:code就是责任证据；匹配相同程序的外层交易，不构造非法空块。 / A proven code-interface violation is intrinsic; match the verified resulting program without constructing an empty block.
    if intrinsic.is_some() {
        return Ok(indices
            .into_iter()
            .map(|index| BlakeTwo256::hash(&body[index].encode()))
            .collect());
    }
    let prefix = |length: usize| -> Result<BlockImportParams<Block>, String> {
        let mut api = client.runtime_api();
        // 与SDK BlockBuilder使用相同的上下文和事务提交语义，仅构造父Runtime的只读前缀。 / Match the SDK builder context and transaction semantics when rebuilding the parent-runtime prefix.
        api.set_call_context(sp_core::traits::CallContext::Onchain { import: false });
        let mut header = params.header.clone();
        header
            .digest_mut()
            .logs
            .retain(|item| !matches!(item, sp_runtime::DigestItem::Seal(_, _)));
        api.initialize_block(parent, &header)
            .map_err(|_| "归因初始化失败")?;
        for extrinsic in body[..length].iter().cloned() {
            api.execute_in_transaction(|api| match api.apply_extrinsic(parent, extrinsic) {
                Ok(Ok(_)) => sp_runtime::TransactionOutcome::Commit(Ok(())),
                Ok(Err(_)) => sp_runtime::TransactionOutcome::Rollback(Err("归因交易有效性失败")),
                Err(_) => sp_runtime::TransactionOutcome::Rollback(Err("归因执行不可用")),
            })?;
        }
        let header = api.finalize_block(parent).map_err(|_| "归因结束区块失败")?;
        let mut rebuilt = BlockImportParams::new(params.origin, header);
        rebuilt.body = Some(body[..length].to_vec());
        Ok(rebuilt)
    };
    for index in indices {
        if !has_user_transaction(index) {
            continue;
        }
        // 先前状态已违规时不能把当前WASM当成责任交易，也不信任网络传入的状态差量。 / An already-invalid prefix cannot implicate this WASM; never trust incoming state changes.
        if check(&mut prefix(index)?)? {
            return Ok(Vec::new());
        }
        if check(&mut prefix(index + 1)?)? {
            return Ok(vec![BlakeTwo256::hash(&body[index].encode())]);
        }
    }
    Ok(Vec::new())
}

pub(crate) fn remove_rejected_upgrade(
    client: &Arc<FullClient>,
    params: &BlockImportParams<Block>,
    callback: Option<&UpgradeRejection>,
    intrinsic: Option<sp_core::H256>,
    check: impl FnMut(&mut BlockImportParams<Block>) -> Result<bool, String>,
) -> impl Future<Output = ()> + Send + 'static {
    // 同步完成归因，异步删池只持有哈希，不跨await持有非Sync的区块导入参数。 / Finish attribution before awaiting; carry hashes rather than non-Sync import parameters.
    let rejected = if callback.is_some() {
        rejected_upgrades(client, params, intrinsic, check)
    } else {
        Ok(Vec::new())
    };
    let parent = *params.header.parent_hash();
    let client = client.clone();
    let callback = callback.cloned();
    async move {
        match rejected {
            Ok(hashes) => {
                if let Some(callback) = callback {
                    for hash in hashes {
                        if client.info().best_hash != parent {
                            break;
                        }
                        callback(parent, hash).await;
                    }
                }
            }
            // 只记录固定诊断，不输出原始交易或可能携带签名材料的解码错误。 / Do not log transaction bytes or decoding errors that could contain signature material.
            Err(_) => log::warn!(target: "node-guard", "WASM拒绝未能准确归因，保留交易池内容"),
        }
    }
}

/// 仅保存两层守卫后续实际使用的可信基准；不持有完整创世存储。
/// 网络与挖矿导入器共享同一个值，客户端身份检查不进入本缓存。
pub struct PreparedGenesis {
    hash: sp_core::H256,
    state_root: sp_core::H256,
    cid: Option<Arc<crate::guard::cid_lifecycle::GenesisReference>>,
    issues: Vec<String>,
    pub(crate) constitution: Result<Arc<crate::constitution::ImmutableReference>, String>,
}

impl PreparedGenesis {
    /// 消费本次准备所需的临时输入；返回后不再保留其 Arc、Storage 或内存 trie。
    pub fn new(state: Arc<GenesisState>) -> Self {
        let started = std::time::Instant::now();
        let mut startup_issues = Vec::new();
        let cid = {
            let read = |key: &[u8]| state.read_baseline(key);
            let keys = [
                crate::guard::national_body_composition::storage_key::threshold_prefix(),
                crate::guard::national_body_composition::storage_key::proposal_prefix(),
            ]
            .into_iter()
            .flat_map(|prefix| state.prefix_entries(prefix).map(|(key, _)| key))
            .collect::<Vec<_>>();
            // 冻结块0只存在准确的旧实体布局；按已验证创世输入核对真实成员， / Freeze block 0 only has an accurate old entity layout; check the real members according to the verified Genesis input,
            // 不能因新命名空间没有记录而误判为尚未组成。 / The new namespace should not be mistakenly judged as not yet to be composed because there is no record.
            let composition_error = std::cell::RefCell::new(None);
            let composition_read = |key: &[u8]| {
                if !state.is_frozen() {
                    return state.read(key);
                }
                let (source, target) = runtime::guard_entity_names(true);
                let target_prefix = sp_crypto_hashing::twox_128(target);
                let Some(suffix) = key.strip_prefix(target_prefix.as_slice()) else {
                    return read(key);
                };
                let physical = [sp_crypto_hashing::twox_128(source).as_slice(), suffix].concat();
                let raw = state.read(&physical)?;
                if suffix.get(..16) == Some(sp_crypto_hashing::twox_128(b"Institutions").as_slice())
                {
                    match runtime::guard_institution(&raw, runtime::InstitutionLayout::Legacy) {
                        Ok(info) => Some(codec::Encode::encode(&info)),
                        Err(error) => {
                            *composition_error.borrow_mut() =
                                Some(format!("冻结机构解码失败:{error:?}"));
                            None
                        }
                    }
                } else {
                    Some(raw)
                }
            };
            if let Err(reason) =
                crate::guard::national_body_composition::check_full_state_with_layout(
                    composition_read,
                    |_| state.is_frozen(),
                )
            {
                startup_issues.push(format!("国家机构组成校验失败:{reason:?}"));
            }
            if let Some(reason) = composition_error.into_inner() {
                startup_issues.push(reason);
            }
            if let Err(reason) =
                crate::guard::national_body_composition::check_vote_state_keys(&keys, &read)
            {
                startup_issues.push(format!("固定治理阈值校验失败:{reason:?}"));
            }
            if let Err(reason) = crate::guard::fullnode_issuance::check_genesis(&read) {
                startup_issues.push(format!("全节点发行校验失败:{reason:?}"));
            }
            let bank_keys = crate::guard::provincialbank_interest::relevant_import_keys();
            let bank_prefix = crate::guard::provincialbank_interest::storage_key::pallet_prefix();
            let mut bank = state
                .prefix_entries(bank_prefix.to_vec())
                .map(|(key, value)| (key, value.clone()))
                .collect::<BTreeMap<_, _>>();
            for key in bank_keys {
                if let Some(value) = read(&key) {
                    bank.insert(key, value);
                }
            }
            if let Err(reason) =
                crate::guard::provincialbank_interest::check_recorded_state(0, bank.iter())
            {
                startup_issues.push(format!("省储行固定发行校验失败:{reason:?}"));
            }
            let citizen_prefix = crate::guard::citizen_issuance::storage_key::pallet_prefix();
            let citizen = state
                .prefix_entries(citizen_prefix.to_vec())
                .collect::<Vec<_>>();
            if let Err(reason) = crate::guard::citizen_issuance::check_genesis_key_values(
                citizen.iter().map(|(key, value)| (key, *value)),
            ) {
                startup_issues.push(format!("公民认证发行校验失败:{reason:?}"));
            }
            if let Err(reason) = crate::guard::genesis_pallet::check_genesis(&read) {
                startup_issues.push(format!("创世固定事实校验失败:{reason:?}"));
            }
            let fee_prefix = sp_crypto_hashing::twox_128(b"Offbank");
            let fees = state
                .prefix_entries(fee_prefix.to_vec())
                .collect::<Vec<_>>();
            if let Err(reason) = crate::guard::runtime_policy::check_imported_state(
                fees.iter().map(|(key, value)| (key, *value)),
            ) {
                startup_issues.push(format!("手续费制度校验失败:{reason}"));
            }
            let reference = if state.is_frozen() {
                crate::guard::cid_lifecycle::GenesisReference::from_frozen(&state)
            } else {
                crate::guard::cid_lifecycle::GenesisReference::from_genesis(
                    &state.storage.top.keys().cloned().collect::<Vec<_>>(),
                    &read,
                )
            };
            match reference {
                Ok(reference) => Some(reference),
                Err(reason) => {
                    startup_issues.push(format!("CID创世基准校验失败:{reason:?}"));
                    None
                }
            }
        };
        let constitution =
            crate::constitution::guard::ConstitutionGuard::<()>::build_reference(Ok(state.clone()))
                .map(Arc::new);
        let prepared = Self {
            hash: state.hash,
            state_root: state.state_root,
            cid: cid.map(Arc::new),
            issues: startup_issues,
            constitution,
        };
        // 正式入口交付唯一输入引用；释放在返回之前完成，不让进程缓存延长整表生命周期。
        drop(state);
        eprintln!(
            "[节点守卫] 创世必要基准准备及输入释放耗时{}毫秒",
            started.elapsed().as_millis()
        );
        prepared
    }

    fn verify(&self, hash: sp_core::H256, root: sp_core::H256) -> Result<(), String> {
        if self.hash != hash || self.state_root != root {
            return Err("守卫创世输入与声明的状态根或区块哈希不匹配".into());
        }
        Ok(())
    }
}

/// 两类守卫共用的只读创世输入；字段私有，验证后不能改写存储内容。 / The two types of guards share the read-only Genesis input; the field is private, and the stored content cannot be rewritten after verification.
pub struct GenesisState {
    storage: sp_storage::Storage,
    hash: sp_core::H256,
    state_root: sp_core::H256,
}

impl GenesisState {
    /// 按冻结输入自身的状态版本计算全部主/子trie；只分配内存，不打开链库。 / Calculate all the main/sub-trie according to the frozen input of its own status version; only allocate memory and do not open the chain library.
    fn from_storage(storage: sp_storage::Storage, version: sp_storage::StateVersion) -> Self {
        use sp_runtime::traits::{BlakeTwo256, Hash as _};
        let state_root = Self::storage_root(&storage, version);
        let header = runtime::opaque::Header::new(
            0,
            BlakeTwo256::trie_root(Vec::new(), version),
            state_root,
            Default::default(),
            Default::default(),
        );
        Self {
            storage,
            hash: header.hash(),
            state_root,
        }
    }

    fn storage_root(
        storage: &sp_storage::Storage,
        version: sp_storage::StateVersion,
    ) -> sp_core::H256 {
        use sp_state_machine::Backend as _;
        let state = sp_state_machine::new_in_mem::<sp_runtime::traits::BlakeTwo256>();
        // SDK 负责子根并入主根；仅借用输入，不预先复制整张键值表。
        state
            .full_storage_root(
                storage
                    .top
                    .iter()
                    .map(|(key, value)| (key.as_slice(), Some(value.as_slice()))),
                storage.children_default.values().map(|child| {
                    (
                        &child.child_info,
                        child
                            .data
                            .iter()
                            .map(|(key, value)| (key.as_slice(), Some(value.as_slice()))),
                    )
                }),
                version,
            )
            .0
    }

    fn memory_state(
        storage: &sp_storage::Storage,
        version: sp_storage::StateVersion,
    ) -> (
        sp_core::H256,
        impl sp_state_machine::Backend<sp_runtime::traits::BlakeTwo256> + 'static,
    ) {
        use sp_runtime::traits::BlakeTwo256;
        let mut changes = vec![(
            None,
            storage
                .top
                .iter()
                .map(|(key, value)| (key.clone(), Some(value.clone())))
                .collect::<Vec<_>>(),
        )];
        changes.extend(storage.children_default.values().map(|child| {
            (
                Some(child.child_info.clone()),
                child
                    .data
                    .iter()
                    .map(|(key, value)| (key.clone(), Some(value.clone())))
                    .collect::<Vec<_>>(),
            )
        }));
        let mut state = sp_state_machine::new_in_mem::<BlakeTwo256>();
        state.insert(changes, version);
        (*state.root(), state)
    }

    /// 正式基准必须同时匹配冻结状态根和完整块0哈希。 / The official benchmark must match the frozen state root and the complete block 0 hash at the same time.
    pub fn new(
        storage: sp_storage::Storage,
        version: sp_storage::StateVersion,
    ) -> Result<Self, String> {
        let state = Self::from_storage(storage, version);
        state.verify(
            genesis::genesis::GENESIS_HASH.into(),
            genesis::genesis::GENESIS_STATE_ROOT.into(),
        )?;
        Ok(state)
    }

    fn verify(&self, hash: sp_core::H256, root: sp_core::H256) -> Result<(), String> {
        if self.hash != hash || self.state_root != root {
            return Err("守卫创世输入与声明的状态根或区块哈希不匹配".into());
        }
        Ok(())
    }

    pub(crate) fn read(&self, key: &[u8]) -> Option<Vec<u8>> {
        self.storage.top.get(key).cloned()
    }

    pub(crate) fn is_frozen(&self) -> bool {
        self.hash == sp_core::H256::from(genesis::genesis::GENESIS_HASH)
            && self.state_root == sp_core::H256::from(genesis::genesis::GENESIS_STATE_ROOT)
    }

    // 仅解释已验证冻结块0的原始存储命名；这些值的SCALE布局没有改变。 / ONLY EXPLAIN THE ORIGINAL STORAGE NAME OF BLOCK 0 THAT HAS BEEN VERIFIED; THE SCALE LAYOUT OF THESE VALUES HAS NOT CHANGED.
    // 不用于运行态查询，不先读新键再回退，也不生成或改写任何链状态。 / It is not used for running state queries, does not read the new key first and then reverts, and does not generate or rewrite any chain state.
    fn baseline_key(key: &[u8], frozen: bool) -> Vec<u8> {
        for (current, original) in [
            ("Legislation", "LegislationYuan"),
            ("FullnodeIssue", "FullnodeIssuance"),
            ("PrbBankIssue", "ProvincialBankInterest"),
            ("CitizenIssue", "CitizenIssuance"),
            ("Genesis", "GenesisPallet"),
            ("Offbank", runtime::OFFBANK_FROZEN_NAME),
            ("VoteEngine", "VotingEngine"),
        ] {
            let (from, to) = if frozen {
                (current, original)
            } else {
                (original, current)
            };
            if let Some(suffix) =
                key.strip_prefix(sp_crypto_hashing::twox_128(from.as_bytes()).as_slice())
            {
                return [
                    sp_crypto_hashing::twox_128(to.as_bytes()).to_vec(),
                    suffix.to_vec(),
                ]
                .concat();
            }
        }
        key.to_vec()
    }

    pub(crate) fn read_baseline(&self, key: &[u8]) -> Option<Vec<u8>> {
        if self.is_frozen() {
            self.read(&Self::baseline_key(key, true))
        } else {
            self.read(key)
        }
    }

    /// 只借用目标前缀中的值；逻辑键逐条交付，不复制整表或全部键。
    pub(crate) fn prefix_entries(
        &self,
        prefix: Vec<u8>,
    ) -> impl Iterator<Item = (Vec<u8>, &Vec<u8>)> {
        let physical = if self.is_frozen() {
            Self::baseline_key(&prefix, true)
        } else {
            prefix.clone()
        };
        self.storage
            .top
            .range(physical.clone()..)
            .take_while(move |(key, _)| key.starts_with(&physical))
            .map(move |(key, value)| ([prefix.as_slice(), &key[prefix.len()..]].concat(), value))
    }

    pub(crate) fn entries_with_prefix(
        &self,
        prefix: Vec<u8>,
    ) -> impl Iterator<Item = (&Vec<u8>, &Vec<u8>)> {
        self.storage
            .top
            .range(prefix.clone()..)
            .take_while(move |(key, _)| key.starts_with(&prefix))
    }
}

/// 只读取数据库中的真实块 0 头，不使用创世 storage 中的 BlockHash(0) 占位值。 / Read the actual block-0 header from the database, not the placeholder BlockHash(0) in genesis storage.
#[cfg(test)]
fn verify_genesis_identity<C: HeaderBackend<Block>>(client: &C) -> Result<(), String> {
    let expected_hash = sp_core::H256::from(genesis::genesis::GENESIS_HASH);
    let expected_root = sp_core::H256::from(genesis::genesis::GENESIS_STATE_ROOT);
    verify_genesis_identity_against(client, expected_hash, expected_root)
}

// 生产入口的期望值只来自冻结常量；共用核验不从客户端事实推导信任值。 / The expected value of the production entrance only comes from the frozen constant; the shared verification does not derive the trust value from the client's facts.
fn verify_genesis_identity_against<C: HeaderBackend<Block>>(
    client: &C,
    expected_hash: sp_core::H256,
    expected_root: sp_core::H256,
) -> Result<(), String> {
    let recorded_hash = client.info().genesis_hash;
    if recorded_hash != expected_hash {
        return Err(format!(
            "客户端创世哈希不匹配：期望 {expected_hash:?}，实际 {recorded_hash:?}"
        ));
    }
    let indexed_hash = client
        .hash(0)
        .map_err(|error| format!("读取块 0 哈希失败：{error}"))?
        .ok_or_else(|| "块 0 哈希不存在".to_string())?;
    if indexed_hash != expected_hash {
        return Err(format!(
            "块 0 索引哈希不匹配：期望 {expected_hash:?}，实际 {indexed_hash:?}"
        ));
    }
    let header = client
        .header(indexed_hash)
        .map_err(|error| format!("读取创世区块头失败：{error}"))?
        .ok_or_else(|| "创世区块头不存在".to_string())?;
    if *header.number() != 0 {
        return Err(format!(
            "创世区块高度不匹配：期望 0，实际 {}",
            header.number()
        ));
    }
    if *header.state_root() != expected_root {
        return Err(format!(
            "创世状态根不匹配：期望 {expected_root:?}，实际 {:?}",
            header.state_root()
        ));
    }
    let computed_hash = header.hash();
    if computed_hash != expected_hash {
        return Err(format!(
            "创世区块头重算哈希不匹配：期望 {expected_hash:?}，实际 {computed_hash:?}"
        ));
    }
    Ok(())
}

/// 合法 finalize 原生发行仅登记金额，由 `NodeGuard` 核对总发行差额。 / Legal finalize native issuance only registers the amount, and `NodeGuard` will check the total issuance difference.
#[derive(Debug, Default, Eq, PartialEq)]
pub(super) struct FinalizeIssuancePlan {
    total: u128,
}

/// 两层守卫共用的最终导入闸门：只有全部原生规则明确验证成功才允许调用内层导入器。 / The final import gate shared by the two-layer guard: only when all native rules are clearly verified successfully can the inner importer be called.
///
/// 把委派动作单独收口后，测试可以直接证明 `Err` 路径返回 `KnownBad` 且内层调用次数为零， / After closing the delegation action separately, the test can directly prove that the `Err` path returns to `KnownBad` and the number of inner calls is zero.
/// 避免某个包装器以后在日志分支中误调用内层导入器。 / Avoid a wrapler mistakenly calling the inner importer in the log branch in the future.
pub(crate) async fn import_if_verified<I>(
    inner: &I,
    params: BlockImportParams<Block>,
    verdict: Result<(), String>,
) -> Result<ImportResult, ConsensusError>
where
    I: BlockImport<Block, Error = ConsensusError> + Send + Sync,
{
    match verdict {
        Ok(()) => inner.import_block(params).await,
        Err(_) => Ok(ImportResult::KnownBad),
    }
}

/// 节点镜像的 `frame_system::AccountInfo<u32, pallet_balances::AccountData<u128>>`。 / `frame_system::AccountInfo<u32, pallet_balances::AccountData<u128>>` of node mirroring.
#[derive(Debug, Decode, codec::Encode, Eq, PartialEq)]
pub(super) struct MAccountInfo {
    nonce: u32,
    consumers: u32,
    providers: u32,
    sufficients: u32,
    data: MAccountData,
}

#[derive(Debug, Decode, codec::Encode, Eq, PartialEq)]
pub(super) struct MAccountData {
    free: u128,
    reserved: u128,
    frozen: u128,
    flags: u128,
}

fn decode_exact<T: Decode>(raw: &[u8], label: &str) -> Result<T, String> {
    let mut input = raw;
    let value = T::decode(&mut input).map_err(|_| format!("{label} SCALE 解码失败"))?;
    if !input.is_empty() {
        return Err(format!("{label} 存在尾随字节"));
    }
    Ok(value)
}

fn signed_delta(before: u128, after: u128) -> i128 {
    if after >= before {
        i128::try_from(after - before).unwrap_or(i128::MAX)
    } else {
        -i128::try_from(before - after).unwrap_or(i128::MAX)
    }
}

/// timestamp inherent 之外必须至少有一笔用户交易；在执行 runtime 前判断，避免空提案触发 panic。 / There must be at least one user transaction outside the timestamp inherent; judge before executing runtime to avoid empty proposals triggering panic.
fn has_user_transaction(extrinsic_count: usize) -> bool {
    extrinsic_count > 1
}

/// finalize 总发行增量必须等于各合法发行来源登记的金额。 / Finalize The total issuance increment must be equal to the amount registered by each legal distribution source.
fn verify_finalize_issuance<FPre, FPost>(
    pre: &FPre,
    post: &FPost,
    plan: &FinalizeIssuancePlan,
) -> Result<(), String>
where
    FPre: Fn(&[u8]) -> Option<Vec<u8>>,
    FPost: Fn(&[u8]) -> Option<Vec<u8>>,
{
    let total_key = crate::guard::fullnode_issuance::storage_key::total_issuance();
    let total_before: u128 = decode_exact(
        &pre(&total_key).ok_or("finalize 前缺少 Balances::TotalIssuance")?,
        "Balances::TotalIssuance",
    )?;
    let total_after: u128 = decode_exact(
        &post(&total_key).ok_or("finalize 后缺少 Balances::TotalIssuance")?,
        "Balances::TotalIssuance",
    )?;
    let total_delta = signed_delta(total_before, total_after);
    let expected_total = i128::try_from(plan.total).unwrap_or(i128::MAX);
    if total_delta != expected_total {
        return Err(format!(
            "finalize 总发行差额错误:期望 {},实际 {total_delta}",
            plan.total
        ));
    }

    Ok(())
}

#[path = "lifecycle.rs"]
pub mod cid_lifecycle;

#[path = "citizen.rs"]
pub mod citizen_issuance;

#[path = "fullnode.rs"]
pub mod fullnode_issuance;

#[path = "phase.rs"]
pub mod genesis_pallet;

#[path = "composition.rs"]
pub mod national_body_composition;

#[path = "interest.rs"]
pub mod provincialbank_interest;

#[cfg(test)]
#[path = "../tests/identity.rs"]
mod genesis_identity_tests;
#[path = "policy.rs"]
pub mod runtime_policy;

#[cfg(test)]
#[path = "../tests/integration.rs"]
mod finalize_issuance_tests;

#[cfg(any(test, feature = "test-support"))]
#[path = "../tests/support.rs"]
pub mod testing;

impl FinalizeIssuancePlan {
    pub(super) fn add(&mut self, amount: u128) -> Result<(), ()> {
        self.total = self.total.checked_add(amount).ok_or(())?;
        Ok(())
    }
}

impl<I> NodeGuard<I> {
    /// 启动自检只报告诊断；创世身份与规则校验在入链前继续严格执行。 / Start self-examination and only report diagnosis; Genesis identity and rule verification will continue to be strictly implemented before entering the chain.
    pub fn new(
        inner: I,
        client: Arc<FullClient>,
        backend: Arc<FullBackend>,
        genesis: Result<Arc<PreparedGenesis>, String>,
    ) -> Self {
        Self::assemble(
            inner,
            client,
            backend,
            genesis,
            genesis::genesis::GENESIS_HASH.into(),
            genesis::genesis::GENESIS_STATE_ROOT.into(),
        )
    }

    fn assemble(
        inner: I,
        client: Arc<FullClient>,
        backend: Arc<FullBackend>,
        genesis: Result<Arc<PreparedGenesis>, String>,
        expected_hash: sp_core::H256,
        expected_root: sp_core::H256,
    ) -> Self {
        let genesis = genesis.and_then(|state| {
            state.verify(expected_hash, expected_root)?;
            Ok(state)
        });
        let mut startup_issues = genesis
            .as_ref()
            .map(|state| state.issues.clone())
            .unwrap_or_else(|reason| vec![reason.clone()]);
        if let Err(reason) =
            verify_genesis_identity_against(client.as_ref(), expected_hash, expected_root)
        {
            startup_issues.push(reason);
        }
        let cid_lifecycle = genesis.as_ref().ok().and_then(|state| state.cid.clone());
        if startup_issues.is_empty() {
            log::info!(target: "node-guard", "节点守卫启动自检通过");
        } else {
            log::error!(target: "node-guard", "节点守卫启动自检诊断，服务继续运行，入链校验保持严格: {}", startup_issues.join("；"));
        }
        Self {
            inner,
            client,
            backend,
            cid_lifecycle,
            genesis,
            expected_hash,
            expected_root,
            upgrade_rejection: None,
        }
    }

    /// 接入节点服务的定向无效交易处理，不授予守卫网络RPC写权限。 / Attach service-owned invalidation without exposing a writable RPC.
    pub fn with_upgrade_rejection(mut self, callback: UpgradeRejection) -> Self {
        self.upgrade_rejection = Some(callback);
        self
    }

    fn check_identity(&self) -> Result<(), String> {
        self.genesis.as_ref().map_err(Clone::clone)?;
        verify_genesis_identity_against(
            self.client.as_ref(),
            self.expected_hash,
            self.expected_root,
        )
    }

    fn verify_imported_state(&self, params: &BlockImportParams<Block>) -> Result<(), String> {
        use sc_executor::RuntimeVersionOf;
        let imported = match &params.state_action {
            StateAction::ApplyChanges(StorageChanges::Import(imported)) => imported,
            _ => return Err("完整状态形态无效".into()),
        };
        if imported.block != params.post_hash() {
            return Err("完整状态的目标区块不匹配".into());
        }
        let mut storage = sp_storage::Storage::default();
        for level in &imported.state.0 {
            if level.parent_storage_keys.is_empty() && level.state_root.is_empty() {
                for (key, value) in &level.key_values {
                    if storage.top.insert(key.clone(), value.clone()).is_some() {
                        return Err("完整状态包含重复主存储键".into());
                    }
                }
            } else {
                if level.parent_storage_keys.is_empty() {
                    return Err("子状态缺少所属存储键".into());
                }
                for parent in &level.parent_storage_keys {
                    let (_, id) = sp_storage::ChildType::from_prefixed_key(
                        sp_storage::PrefixedStorageKey::new_ref(parent),
                    )
                    .ok_or("子状态所属存储键无效")?;
                    let child = storage
                        .children_default
                        .entry(id.to_vec())
                        .or_insert_with(|| sp_storage::StorageChild {
                            data: Default::default(),
                            child_info: sp_storage::ChildInfo::new_default(id),
                        });
                    for (key, value) in &level.key_values {
                        if child.data.insert(key.clone(), value.clone()).is_some() {
                            return Err("完整状态包含重复子存储键".into());
                        }
                    }
                }
            }
        }
        let code = storage
            .top
            .get(sp_storage::well_known_keys::CODE)
            .ok_or("完整状态缺少runtime代码")?;
        let fetcher = sp_core::traits::WrappedRuntimeCode(code.as_slice().into());
        let runtime_code = sp_core::traits::RuntimeCode {
            code_fetcher: &fetcher,
            heap_pages: None,
            hash: sp_crypto_hashing::blake2_256(code).to_vec(),
        };
        let executor = sc_executor::WasmExecutor::<sp_io::SubstrateHostFunctions>::default();
        let version = executor
            .runtime_version(
                &mut sp_state_machine::BasicExternalities::new_empty(),
                &runtime_code,
            )
            .map_err(|error| format!("完整状态runtime版本不可读:{error}"))?
            .state_version();
        let (root, memory) = GenesisState::memory_state(&storage, version);
        if root != *params.header.state_root() {
            return Err("完整状态根与区块头不匹配".into());
        }
        // 完整状态和普通执行块使用同一归属规则：布局由写入该块的Runtime确定。 / The complete state and the ordinary execution block use the same attribution rule: the layout is determined by the Runtime written to the block.
        // set_code所在块已存新代码，不能以新代码的元数据解释仍为旧布局的值。 / The block where set_code is located has stored a new code, and the metadata of the new code cannot be interpreted as the value of the old layout.
        // 无法证明写入者时明确拒绝，不猜测布局或用另一种解码回退。 / When the writer cannot be proved, it is clearly rejected, and the layout is not guessed or reverted with another decoding.
        let writer = if *params.header.number() == 0 {
            params.post_hash()
        } else {
            *params.header.parent_hash()
        };
        let metadata = self
            .client
            .runtime_api()
            .metadata(writer)
            .map_err(|e| format!("完整状态写入Runtime元数据不可读:{e}"))?;
        let physical = |key: &[u8]| Ok(storage.top.get(key).cloned());
        let layout = RuntimeStorage::from_metadata(&metadata)?.with_state(physical)?;
        let read_error = std::cell::RefCell::new(None);
        let read = |key: &[u8]| match layout.read(key, physical) {
            Ok(value) => value,
            Err(reason) => {
                *read_error.borrow_mut() = Some(reason);
                None
            }
        };
        let legacy = |key: &[u8]| match layout.read_raw(key, physical) {
            Ok(value) => value.is_some_and(|record| record.legacy),
            Err(reason) => {
                *read_error.borrow_mut() = Some(reason);
                false
            }
        };
        let relevant = Self::protected_storage();
        let mut keys = BTreeMap::new();
        for key in storage.top.keys() {
            if let Some(logical) = layout.protected_key(key, &relevant) {
                if !layout.physical_prefixes(&logical).contains(key) {
                    return Err("完整状态的受保护存储键归属错误".into());
                }
                keys.insert(logical, ());
            }
        }
        let keys: Vec<_> = keys.into_keys().collect();
        crate::guard::national_body_composition::check_full_state_with_layout(&read, legacy)
            .map_err(|e| format!("完整状态机构组成非法:{e:?}"))?;
        crate::guard::national_body_composition::check_vote_state_keys(&keys, &read)
            .map_err(|e| format!("完整状态治理阈值非法:{e:?}"))?;
        crate::guard::genesis_pallet::check_full_state(&read)
            .map_err(|e| format!("完整状态创世事实非法:{e:?}"))?;
        crate::guard::provincialbank_interest::check_full_state(*params.header.number(), &read)
            .map_err(|e| format!("完整状态省储行规则非法:{e:?}"))?;
        let values = keys
            .iter()
            .filter_map(|key| read(key).map(|value| (key.clone(), value)))
            .collect::<BTreeMap<_, _>>();
        crate::guard::runtime_policy::check_imported_state(values.iter())?;
        crate::guard::cid_lifecycle::check_full_state(
            &keys,
            &read,
            self.cid_lifecycle.as_ref().ok_or("CID创世基准不可验证")?,
        )
        .map_err(|e| format!("完整状态CID规则非法:{e:?}"))?;
        if let Some(reason) = read_error.into_inner() {
            return Err(reason);
        }
        // 与普通升级块复用同一候选runtime检查；内存状态精确来自下载态，不混入父状态。 / The same candidate runtime check is used as the ordinary upgrade block; the memory status is exactly from the download state and is not mixed into the parent state.
        crate::guard::runtime_policy::check_candidate_runtime(
            &memory,
            *params.header.parent_hash(),
            &BTreeMap::new(),
            code,
            None,
            crate::guard::runtime_policy::enforce_anonymous_name_policy(
                self.expected_hash, *params.header.number(), Some(code),
            ),
        )
        .map_err(|reason| reason.to_string())?;
        Ok(())
    }

    /// 变更视图只覆盖下方永久规则实际消费的表与键。 / Include only the tables and keys used by the permanent rules below.
    fn protected_storage() -> impl Fn(&[u8]) -> bool {
        use crate::guard::{cid_lifecycle, citizen_issuance, genesis_pallet};
        use crate::guard::{national_body_composition, provincialbank_interest, runtime_policy};

        let mut prefixes = cid_lifecycle::storage_key::relevant_prefixes();
        prefixes.extend([
            genesis_pallet::storage_key::pallet_prefix().to_vec(),
            provincialbank_interest::storage_key::pallet_prefix().to_vec(),
            citizen_issuance::storage_key::identity_claimed(&[])[..32].to_vec(),
            citizen_issuance::storage_key::account_rewarded(&[0; 32])[..32].to_vec(),
            national_body_composition::storage_key::threshold_prefix(),
            national_body_composition::storage_key::proposal_prefix(),
        ]);
        let mut exact: Vec<_> = entitybase::roles::member_composition_specs()
            .iter()
            .flat_map(national_body_composition::storage_key::composition_keys)
            .collect();
        exact.extend(genesis::cid::country::country_ch::COUNTRY_CH.iter().map(|bank| {
            provincialbank_interest::storage_key::system_account(&bank.stake_account)
        }));
        let fee_max = runtime_policy::storage_key::max_rate();
        let fee_prefixes = runtime_policy::storage_key::relevant_prefixes();
        for name in [runtime::OFFBANK_FROZEN_NAME, runtime::OFFBANK_PREVIOUS_NAME] {
            let prefix = sp_crypto_hashing::twox_128(name.as_bytes());
            prefixes.extend(
                fee_prefixes.iter().map(|key| [prefix.as_slice(), &key[16..]].concat()),
            );
            exact.push([prefix.as_slice(), &fee_max[16..]].concat());
        }
        prefixes.extend(fee_prefixes);
        move |key| {
            key == sp_storage::well_known_keys::CODE
                || key == fee_max
                || exact.iter().any(|item| key == item)
                || cid_lifecycle::matches_relevant_prefixes(key, &prefixes)
        }
    }

    /// 枚举运行态CID规范表供runtime升级全检；创世基准仅由已验证的内存输入提供。 / Enumeration of the running state CID specification table for runtime upgrade full inspection; the Genesis benchmark is only provided by verified memory input.
    fn cid_state_keys(
        client: &Arc<FullClient>,
        at: <Block as BlockT>::Hash,
        storage: &RuntimeStorage,
    ) -> Result<Vec<Vec<u8>>, String> {
        Self::state_keys_for_prefixes(
            client, at, crate::guard::cid_lifecycle::storage_key::enumerated_prefixes(), storage,
        )
    }

    /// 枚举保留的费率、提案和阈值存储子树。 / Enumerate the reserved rates, proposals and threshold storage subtrees.
    fn state_keys_for_prefixes(
        client: &Arc<FullClient>,
        at: <Block as BlockT>::Hash,
        prefixes: Vec<Vec<u8>>,
        storage: &RuntimeStorage,
    ) -> Result<Vec<Vec<u8>>, String> {
        let mut keys = BTreeMap::<Vec<u8>, ()>::new();
        for prefix in prefixes {
            for physical in storage.physical_prefixes(&prefix) {
                let iter = client
                    .storage_keys(at, Some(&StorageKey(physical)), None)
                    .map_err(|e| format!("枚举节点永久策略 storage 子树失败:{e}"))?;
                for key in iter {
                    let logical = storage.protected_key(&key.0, |key| key.starts_with(&prefix))
                        .ok_or("枚举到非所属的受保护存储键")?;
                    keys.insert(logical, ());
                }
            }
        }
        Ok(keys.into_keys().collect())
    }

    /// 对正常执行型区块统一预执行一次，并检查当前已注册的全部节点永久策略。 / Pre-execute the normal execution block once, and check the permanent policies of all currently registered nodes.
    fn detect_violation(
        &self,
        params: &mut BlockImportParams<Block>,
    ) -> Result<(bool, Option<sp_core::H256>), String> {
        let mut intrinsic = None;
        let violation = self.check_block_rules(params, true, false, &mut intrinsic)?;
        Ok((violation, intrinsic))
    }

    fn check_block_rules(
        &self,
        params: &mut BlockImportParams<Block>,
        require_user: bool,
        full_state: bool,
        intrinsic: &mut Option<sp_core::H256>,
    ) -> Result<bool, String> {
        let body = params
            .body
            .clone()
            .ok_or_else(|| "普通执行块缺少 body，无法验证状态".to_string())?;
        let extrinsic_count = body.len();
        if require_user && !has_user_transaction(extrinsic_count) {
            log::error!(
                target: "node-guard",
                "拒绝区块 #{} ({:?}):空块不允许上链",
                params.header.number(),
                params.post_hash(),
            );
            return Ok(true);
        }

        let parent_hash = *params.header.parent_hash();
        let parent_state = self
            .backend
            .state_at(parent_hash, TrieCacheContext::Untrusted)
            .map_err(|e| format!("取父状态失败:{e}"))?;

        // 第一阶段只执行 initialize + extrinsics，不运行 finalize，用来隔离 runtime on_finalize 的净变化。 / The first stage only executes initialize + extrinsics and does not run finalize, which is used to isolate the net change of runtime on_finalize.
        let pre_api = self.client.runtime_api();
        pre_api
            .initialize_block(parent_hash, &params.header)
            .map_err(|e| format!("初始化区块预执行失败:{e}"))?;
        for extrinsic in body.iter().cloned() {
            match pre_api.apply_extrinsic(parent_hash, extrinsic) {
                Ok(Ok(_)) => {}
                Ok(Err(e)) => return Err(format!("预执行交易有效性失败:{e:?}")),
                Err(e) => return Err(format!("预执行交易调用失败:{e}")),
            }
        }
        let pre_changes = pre_api
            .into_storage_changes(&parent_state, parent_hash)
            .map_err(|e| format!("提取 finalize 前存储变更失败:{e}"))?;
        let raw_pre_delta: BTreeMap<Vec<u8>, Option<Vec<u8>>> =
            pre_changes.main_storage_changes.into_iter().collect();

        // 第二阶段完整执行同一区块，得到 finalize 后状态；两阶段都只在 overlay 中执行，不提交后端。 / The second stage executes the same block completely and obtains the state after finalize; both stages are only executed in the overlay and do not submit the back-end.
        let block = Block::new(params.header.clone(), body.clone());
        let api = self.client.runtime_api();
        api.execute_block(parent_hash, block.into())
            .map_err(|e| format!("只读执行区块失败:{e}"))?;
        let changes = api
            .into_storage_changes(&parent_state, parent_hash)
            .map_err(|e| format!("提取存储变更失败:{e}"))?;
        let raw_post_delta: BTreeMap<Vec<u8>, Option<Vec<u8>>> =
            changes.main_storage_changes.iter().cloned().collect();

        // 元数据来自执行该块的父 Runtime。只建立规则读取视图；提交和候选 Wasm / The metadata comes from the parent Runtime that executes the block. Only establish a rule reading view; submit and candidate Wasm
        // 排演继续使用原始物理变更，不能把前缀定位结果写回真实状态或执行器。 / The rehearsal continues to use the original physical changes, and the prefix positioning result cannot be written back to the real state or actuator.
        let parent_metadata = self
            .client
            .runtime_api()
            .metadata(parent_hash)
            .map_err(|error| format!("读取父块 Runtime 元数据失败:{error}"))?;
        let raw_parent = |key: &[u8]| -> Result<Option<Vec<u8>>, String> {
            self.client
                .storage(parent_hash, &StorageKey(key.to_vec()))
                .map(|value| value.map(|data| data.0))
                .map_err(|error| format!("读取守卫父状态失败:{error}"))
        };
        let raw_pre = |key: &[u8]| -> Result<Option<Vec<u8>>, String> {
            match raw_pre_delta.get(key) {
                Some(value) => Ok(value.clone()),
                None => raw_parent(key),
            }
        };
        let raw_post = |key: &[u8]| -> Result<Option<Vec<u8>>, String> {
            match raw_post_delta.get(key) {
                Some(value) => Ok(value.clone()),
                None => raw_parent(key),
            }
        };
        // 父状态按写入它的Runtime解释；本块两个执行阶段按执行Runtime及各自进度解释。 / The parent state is explained according to the Runtime written to it; the two execution stages of this block are explained according to the execution Runtime and their respective progress.
        // set_code后的首块不能把尚未搬迁的父状态误当成已经完成的新存储。 / The first block after set_code cannot mistake the parent state that has not been relocated for a new storage that has been completed.
        let storage =
            RuntimeStorage::at_state(&self.client, parent_hash)?.with_state(&raw_parent)?;
        let pre_storage =
            RuntimeStorage::from_metadata(parent_metadata.as_slice())?.with_state(&raw_pre)?;
        let post_storage =
            RuntimeStorage::from_metadata(parent_metadata.as_slice())?.with_state(&raw_post)?;
        let phase_changed = storage.migration() != post_storage.migration();
        let stage_error = std::cell::RefCell::new(None);
        let stage_read = |value: Result<Option<Vec<u8>>, String>| match value {
            Ok(value) => value,
            Err(reason) => {
                *stage_error.borrow_mut() = Some(reason);
                None
            }
        };
        runtime::guard_migration_transition(
            |key| stage_read(raw_parent(key)),
            |key| stage_read(raw_post(key)),
        )
        .map_err(|e| format!("迁移阶段转换非法:{e:?}"))?;
        if let Some(reason) = stage_error.into_inner() {
            return Err(reason);
        }
        let relevant = Self::protected_storage();
        let pre_delta =
            storage.protected_changes(&pre_storage, &raw_pre_delta, &raw_parent, &relevant)?;
        let post_delta =
            storage.protected_changes(&post_storage, &raw_post_delta, &raw_parent, &relevant)?;
        // 既有规则接口用Option表达不存在，所有读取/解码错误另行保留，最终必须拒绝导入。 / The existing rule interface does not exist in Option expression, and all reading/decoding errors are kept separately, and the import must be refused in the end.
        let read_error = std::cell::RefCell::new(None);
        let checked = |result: Result<Option<Vec<u8>>, String>| match result {
            Ok(value) => value,
            Err(reason) => {
                *read_error.borrow_mut() = Some(reason);
                None
            }
        };
        let read_parent = |key: &[u8]| checked(storage.read(key, &raw_parent));
        let read_pre = |key: &[u8]| checked(pre_storage.read(key, &raw_pre));
        let read_post = |key: &[u8]| checked(post_storage.read(key, &raw_post));
        let parent_legacy = |key: &[u8]| match storage.read_raw(key, &raw_parent) {
            Ok(value) => value.is_some_and(|record| record.legacy),
            Err(reason) => {
                *read_error.borrow_mut() = Some(reason);
                false
            }
        };
        let post_legacy = |key: &[u8]| match post_storage.read_raw(key, &raw_post) {
            Ok(value) => value.is_some_and(|record| record.legacy),
            Err(reason) => {
                *read_error.borrow_mut() = Some(reason);
                false
            }
        };
        // 规则读取失败优先于派生的违规判断，不能把读取失败误作交易非法。 / A read failure takes precedence over a derived rule violation.
        let violation = || match read_error.borrow().as_ref() {
            Some(reason) => Err(reason.clone()),
            None => Ok(true),
        };

        if let Err(reason) = crate::guard::runtime_policy::check_transition(&post_delta, read_post)
        {
            log::error!(
                target: "node-guard",
                "拒绝区块 #{} ({:?}):手续费制度状态非法 —— {reason}",
                params.header.number(),
                params.post_hash(),
            );
            return violation();
        }
        // 事件由父块 Runtime 执行时编码；升级块不能用节点内置的新事件类型解码。 / The event is executed by the parent block Runtime; the upgrade block cannot be decoded with the new event type built into the node.
        if let Err(reason) =
            crate::guard::runtime_policy::check_block(&body, read_post, parent_metadata.as_slice())
        {
            log::error!(
                target: "node-guard",
                "拒绝区块 #{} ({:?}):实际手续费结果非法 —— {reason}",
                params.header.number(),
                params.post_hash(),
            );
            return violation();
        }

        let mut issuance_plan = crate::guard::FinalizeIssuancePlan::default();
        if let Err(reason) =
            crate::guard::genesis_pallet::check_transition(&post_delta, &read_parent, &read_post)
        {
            log::error!(target: "node-guard", "创世固定事实校验失败:{reason:?}");
            return violation();
        }

        if let Err(reason) = crate::guard::fullnode_issuance::check_transition(
            *params.header.number(),
            crate::guard::fullnode_issuance::author_from_header(&params.header),
            read_parent,
            read_pre,
            read_post,
            &mut issuance_plan,
        ) {
            log::error!(
                target: "node-guard",
                "拒绝区块 #{} ({:?}):全节点发行永久规则被破坏 —— {:?}",
                params.header.number(),
                params.post_hash(),
                reason,
            );
            return violation();
        }

        if let Err(reason) = crate::guard::citizen_issuance::check_transition(
            &post_delta,
            &read_parent,
            &read_pre,
            &read_post,
            &mut issuance_plan,
        ) {
            log::error!(
                target: "node-guard",
                "拒绝区块 #{} ({:?}):公民认证发行永久规则被破坏 —— {:?}",
                params.header.number(),
                params.post_hash(),
                reason,
            );
            return violation();
        }

        if let Err(reason) = crate::guard::provincialbank_interest::check_transition(
            *params.header.number(),
            &pre_delta,
            &post_delta,
            &read_parent,
            &read_pre,
            &read_post,
            &mut issuance_plan,
        ) {
            log::error!(
                target: "node-guard",
                "拒绝区块 #{} ({:?}):省储行固定发行永久规则被破坏 —— {:?}",
                params.header.number(),
                params.post_hash(),
                reason,
            );
            return violation();
        }

        if let Err(reason) = verify_finalize_issuance(&read_pre, &read_post, &issuance_plan) {
            log::error!(
                target: "node-guard",
                "拒绝区块 #{} ({:?}):finalize 统一发行核算失败 —— {reason}",
                params.header.number(),
                params.post_hash(),
            );
            return violation();
        }

        if let Some(cid_lifecycle) = self.cid_lifecycle.as_ref() {
            if let Err(reason) = crate::guard::cid_lifecycle::check_transition(
                *params.header.number(),
                &post_delta,
                read_parent,
                read_post,
                cid_lifecycle,
            ) {
                log::error!(
                    target: "node-guard",
                    "拒绝区块 #{} ({:?}):CID 生命周期永久规则被破坏 —— {:?}",
                    params.header.number(),
                    params.post_hash(),
                    reason,
                );
                return violation();
            }
        } else if post_delta
            .keys()
            .any(|key| crate::guard::cid_lifecycle::is_relevant_key(key))
            || crate::guard::cid_lifecycle::needs_full_check(&post_delta)
        {
            log::error!(
                target: "node-guard",
                "拒绝区块 #{} ({:?}):CID 生命周期启动基准不可用，不能验证受保护状态变更",
                params.header.number(),
                params.post_hash(),
            );
            return Err("CID 生命周期启动基准不可用".into());
        }

        if crate::guard::cid_lifecycle::needs_full_check(&post_delta) || phase_changed || full_state
        {
            let Some(cid_lifecycle) = self.cid_lifecycle.as_ref() else {
                log::error!(
                    target: "node-guard",
                    "拒绝区块 #{} ({:?}):CID 生命周期启动基准不可用，不能复核候选 runtime",
                    params.header.number(),
                    params.post_hash(),
                );
                return Err("CID 生命周期启动基准不可用".into());
            };
            let mut keys: BTreeMap<Vec<u8>, ()> =
                Self::cid_state_keys(&self.client, parent_hash, &storage)?
                    .into_iter()
                    .map(|key| (key, ()))
                    .collect();
            for key in post_delta
                .keys()
                .filter(|key| crate::guard::cid_lifecycle::is_relevant_key(key))
            {
                keys.insert(key.clone(), ());
            }
            let keys: Vec<Vec<u8>> = keys.into_keys().collect();
            if let Err(reason) =
                crate::guard::cid_lifecycle::check_full_state(&keys, read_post, cid_lifecycle)
            {
                log::error!(
                    target: "node-guard",
                    "拒绝区块 #{} ({:?}):runtime 升级后的 CID 规范表全检失败 —— {:?}",
                    params.header.number(),
                    params.post_hash(),
                    reason,
                );
                return violation();
            }
        }

        if post_delta.contains_key(sp_storage::well_known_keys::CODE) || full_state {
            // 候选 runtime 生效前全量复核当前/待生效清算行费率；不能只看升级块
            // 自己触及的 key，否则新 WASM 可以把存量非法值留到后续块再激活。 / The key you touch, otherwise the new WASM can leave the illegal value of the stock to the subsequent block before activating.
            let mut fee_keys = Self::state_keys_for_prefixes(
                &self.client,
                parent_hash,
                crate::guard::runtime_policy::storage_key::relevant_prefixes().to_vec(),
                &storage,
            )?
            .into_iter()
            .map(|key| (key, ()))
            .collect::<BTreeMap<_, _>>();
            fee_keys.insert(crate::guard::runtime_policy::storage_key::max_rate(), ());
            for key in post_delta
                .keys()
                .filter(|key| crate::guard::runtime_policy::storage_key::is_relevant(key))
            {
                fee_keys.insert(key.clone(), ());
            }
            let fee_state = fee_keys
                .into_keys()
                .filter_map(|key| read_post(&key).map(|value| (key, value)))
                .collect::<BTreeMap<_, _>>();
            if let Err(reason) =
                crate::guard::runtime_policy::check_imported_state(fee_state.iter())
            {
                log::error!(
                    target: "node-guard",
                    "拒绝区块 #{} ({:?}):候选 runtime 清算费率全检失败 —— {reason}",
                    params.header.number(),
                    params.post_hash(),
                );
                return violation();
            }
            if post_delta.contains_key(sp_storage::well_known_keys::CODE) {
                let candidate_code = read_post(sp_storage::well_known_keys::CODE)
                    .ok_or("runtime 升级后缺少 :code")?;
                if let Err(reason) = crate::guard::runtime_policy::check_candidate_runtime(
                    &parent_state,
                    parent_hash,
                    &raw_post_delta,
                    &candidate_code,
                    Some(parent_metadata.as_slice()),
                    crate::guard::runtime_policy::enforce_anonymous_name_policy(
                        self.expected_hash, *params.header.number(), None,
                    ),
                ) {
                    log::error!(
                        target: "node-guard",
                        "拒绝区块 #{} ({:?}):候选 runtime 接口策略非法 —— {reason}",
                        params.header.number(),
                        params.post_hash(),
                    );
                    let verdict = match reason {
                        GuardFailure::Violation(_) => violation(),
                        GuardFailure::Unavailable(reason) => Err(reason),
                    };
                    if matches!(&verdict, Ok(true)) {
                        *intrinsic = Some(sp_crypto_hashing::blake2_256(&candidate_code).into());
                    }
                    return verdict;
                }
            }
            if let Err(reason) = crate::guard::genesis_pallet::check_full_state(read_post) {
                log::error!(
                    target: "node-guard",
                    "拒绝区块 #{} ({:?}):runtime 升级后的创世模块全检失败 —— {:?}",
                    params.header.number(),
                    params.post_hash(),
                    reason,
                );
                return violation();
            }
            if let Err(reason) = crate::guard::provincialbank_interest::check_full_state(
                *params.header.number(),
                &read_post,
            ) {
                log::error!(
                    target: "node-guard",
                    "拒绝区块 #{} ({:?}):runtime 升级后的省储行固定发行全检失败 —— {:?}",
                    params.header.number(),
                    params.post_hash(),
                    reason,
                );
                return violation();
            }
        }

        // runtime 升级必须复核升级前已存在、升级后仍存在以及本块新增/删除的全部内部 / The runtime upgrade must review all the internals that exist before the upgrade, still exist after the upgrade, and all the new/deleted internals of this block.
        // 提案和阈值快照，防止新 WASM 通过移走旧 storage 绕过五类固定治理阈值语义。 / Proposals and threshold snapshots to prevent the new WASM from bypassing the five types of fixed governance threshold semantics by removing the old storage.
        let runtime_upgrade_vote_keys =
            if post_delta.contains_key(sp_storage::well_known_keys::CODE) || full_state {
                let mut keys = Self::state_keys_for_prefixes(
                    &self.client,
                    parent_hash,
                    vec![
                        crate::guard::national_body_composition::storage_key::threshold_prefix(),
                        crate::guard::national_body_composition::storage_key::proposal_prefix(),
                    ],
                    &storage,
                )?
                .into_iter()
                .map(|key| (key, ()))
                .collect::<BTreeMap<_, _>>();
                for key in post_delta.keys().filter(|key| {
                    key.starts_with(
                        &crate::guard::national_body_composition::storage_key::threshold_prefix(),
                    ) || key.starts_with(
                        &crate::guard::national_body_composition::storage_key::proposal_prefix(),
                    )
                }) {
                    keys.insert(key.clone(), ());
                }
                Some(keys.into_keys().collect::<Vec<_>>())
            } else {
                None
            };
        if phase_changed {
            crate::guard::national_body_composition::check_full_state_with_layout(
                &read_post,
                &post_legacy,
            )
            .map_err(|e| format!("迁移阶段机构组成全检失败:{e:?}"))?;
        }
        if let Err(reason) = crate::guard::national_body_composition::check_transition_with_layout(
            &post_delta,
            read_parent,
            read_post,
            parent_legacy,
            post_legacy,
            storage.migration() == runtime::MigrationState::Running
                || post_storage.migration() == runtime::MigrationState::Running,
            runtime_upgrade_vote_keys.as_deref(),
        ) {
            log::error!(
                target: "node-guard",
                "拒绝区块 #{} ({:?}):国家机构组成或固定治理阈值被破坏 —— {:?}",
                params.header.number(),
                params.post_hash(),
                reason,
            );
            return violation();
        }
        if let Some(reason) = read_error.into_inner() {
            return Err(reason);
        }
        // 普通执行块只导入本节点已验证的执行结果，不消费外来预计算变更。 / Ordinary execution blocks only import the verified execution results of this node, and do not consume external precalculation changes.
        if !matches!(&params.state_action, StateAction::Skip) {
            params.state_action = StateAction::ApplyChanges(StorageChanges::Changes(changes));
        }
        Ok(false)
    }
}

#[async_trait::async_trait]
impl<I> BlockImport<Block> for NodeGuard<I>
where
    I: BlockImport<Block, Error = ConsensusError> + Send + Sync,
{
    type Error = ConsensusError;

    async fn check_block(
        &self,
        block: BlockCheckParams<Block>,
    ) -> Result<ImportResult, Self::Error> {
        if let Err(reason) = self.check_identity() {
            log::error!(target: "node-guard", "拒绝区块预检:{reason}");
            return Ok(ImportResult::KnownBad);
        }
        self.inner.check_block(block).await
    }

    async fn import_block(
        &self,
        mut params: BlockImportParams<Block>,
    ) -> Result<ImportResult, Self::Error> {
        if let Err(reason) = self.check_identity() {
            log::error!(target: "node-guard", "拒绝区块导入:{reason}");
            return Ok(ImportResult::KnownBad);
        }
        if params.with_state() {
            let verdict = self.verify_imported_state(&params);
            if let Err(reason) = &verdict {
                log::error!(target: "node-guard", "拒绝完整状态导入:{reason}");
            }
            return import_if_verified(&self.inner, params, verdict).await;
        }

        let verdict = match self.detect_violation(&mut params) {
            Ok((true, intrinsic)) => {
                remove_rejected_upgrade(
                    &self.client,
                    &params,
                    self.upgrade_rejection.as_ref(),
                    intrinsic,
                    |prefix| self.check_block_rules(prefix, false, true, &mut None),
                )
                .await;
                Err("节点永久规则明确判定为违规".to_string())
            }
            Ok((false, _)) => Ok(()),
            // 沿用现有 fail-closed 口径：无法完成节点规则检查时不导入未经验证的区块。 / Follow the existing fail-closed caliber: do not import unverified blocks when the node rule check cannot be completed.
            Err(reason) => {
                log::error!(
                    target: "node-guard",
                    "节点守卫判定失败,fail-closed 拒块 ({:?}):{reason}",
                    params.post_hash(),
                );
                Err(reason)
            }
        };
        import_if_verified(&self.inner, params, verdict).await
    }
}
