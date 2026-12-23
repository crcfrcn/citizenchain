//! 装配节点原生RPC、CID绑定查询及PoW账户签名交易入口。 / Assembly node native RPC, CID binding query and PoW account signature transaction entrance.

#![warn(missing_docs)]
use codec::Decode;
use codec::Encode;
use jsonrpsee::RpcModule;
use nodedesktop::security::consume_miner_transfer_token;
use nodemining::pow::POW_AUTHOR_KEY_TYPE;
use runtime::opaque::Block;
use runtime::AccountId;
use runtime::Balance;
use runtime::Nonce;
use sc_client_api::StorageProvider;
use sc_transaction_pool_api::TransactionPool;
use sc_transaction_pool_api::TransactionSource;
use sp_api::Core as CoreApi;
use sp_api::ProvideRuntimeApi;
use sp_block_builder::BlockBuilder;
use sp_blockchain::Error as BlockChainError;
use sp_blockchain::HeaderBackend;
use sp_blockchain::HeaderMetadata;
use sp_keystore::Keystore;
use sp_runtime::OpaqueExtrinsic;

use std::sync::Arc;
use std::sync::Mutex;

use substrate_frame_rpc_system::AccountNonceApi;

/// 在同一既有finalized快照下严格读取最小绑定；不读取注册历史或投票等级。 / Strictly read the minimum binding under the same existing finalized snapshot; do not read the registration history or voting level.
pub(crate) fn identity_binding(
    cid: &identity::CidNumberBound,
    account: &AccountId,
    genesis: runtime::Hash,
    info: &sp_blockchain::Info<Block>,
    mut read: impl FnMut(
        runtime::Hash,
        Vec<u8>,
    ) -> Result<Option<Vec<u8>>, jsonrpsee::types::ErrorObjectOwned>,
) -> Result<Option<serde_json::Value>, jsonrpsee::types::ErrorObjectOwned> {
    if info.genesis_hash != genesis {
        return Err(jsonrpsee::types::ErrorObjectOwned::owned(
            -32013,
            "chain_genesis_mismatch",
            None::<()>,
        ));
    }
    let at = info.finalized_hash;
    fn decoded<T: Decode>(
        raw: Option<Vec<u8>>,
    ) -> Result<Option<T>, jsonrpsee::types::ErrorObjectOwned> {
        raw.map(|bytes| {
            let mut input = bytes.as_slice();
            let value = T::decode(&mut input).map_err(|_| {
                jsonrpsee::types::ErrorObjectOwned::owned(
                    -32010,
                    "identity_state_unavailable",
                    None::<()>,
                )
            })?;
            if !input.is_empty() {
                return Err(jsonrpsee::types::ErrorObjectOwned::owned(
                    -32010,
                    "identity_state_unavailable",
                    None::<()>,
                ));
            }
            Ok(value)
        })
        .transpose()
    }
    let registry = decoded::<identity::CidRecord<u32>>(read(
        at,
        identity::CidRegistry::<runtime::Runtime>::hashed_key_for(cid),
    )?)?;
    let Some(registry) = registry else {
        return Ok(None);
    };
    if registry.status != identity::CidRecordStatus::Active || registry.revoked_at.is_some() {
        return Err(jsonrpsee::types::ErrorObjectOwned::owned(
            -32011,
            "identity_revoked",
            None::<()>,
        ));
    }
    let mismatch = || jsonrpsee::types::ErrorObjectOwned::owned(
        -32012, "identity_binding_mismatch", None::<()>,
    );
    let main = decoded::<AccountId>(read(
        at, identity::AccountIdByCid::<runtime::Runtime>::hashed_key_for(cid),
    )?)?.ok_or_else(mismatch)?;
    let backups = decoded::<[AccountId; 2]>(read(
        at, identity::BackupAccountsByCid::<runtime::Runtime>::hashed_key_for(cid),
    )?)?;
    let accounts = match backups {
        Some([first, second]) => {
            let complete = [main, first, second];
            if !runtime::Identity::distinct_accounts(&complete) {
                return Err(mismatch());
            }
            complete.map(Some)
        }
        None => [Some(main), None, None],
    };
    if !accounts.iter().flatten().any(|member| member == account) {
        return Err(mismatch());
    }
    for member in accounts.iter().flatten() {
        let reverse = decoded::<identity::CidNumberBound>(read(
            at, identity::CidByAccountId::<runtime::Runtime>::hashed_key_for(member),
        )?)?;
        if reverse.as_ref() != Some(cid) {
            return Err(mismatch());
        }
    }
    let cid = std::str::from_utf8(cid.as_slice()).map_err(|_| {
        jsonrpsee::types::ErrorObjectOwned::owned(-32010, "identity_state_unavailable", None::<()>)
    })?;
    Ok(Some(
        serde_json::json!({
            "block": format!("0x{}", hex::encode(at.as_bytes())),
            "cid_number": cid,
            "account_id": format!("0x{}", hex::encode(account.encode())),
            "accounts": accounts.map(|member| member.map(|account| format!("0x{}", hex::encode(account.encode())))),
        }),
    ))
}


/// 全客户端依赖。 / Full client dependencies.
pub(crate) struct FullDeps<C, P> {
    /// 要使用的客户端实例。 / The client instance to use.
    pub client: Arc<C>,
    /// 交易池实例。 / Transaction pool instance.
    pub pool: Arc<P>,
    /// Keystore（用于签名奖励账户绑定交易和矿工热账户交易）。 / Keystore (used to sign reward account binding transactions and miner hot account transactions).
    pub keystore: sp_keystore::KeystorePtr,
    /// 同一矿工的 nonce 查询、签名和入池共用一把锁。 / The same miner's nonce query, signature and pool access share a lock.
    pub miner_signing: Arc<Mutex<()>>,
    /// CPU 哈希率查询函数（hashes/sec）。 / CPU hash rate query function (hashes/sec).
    pub cpu_hashrate_fn: fn() -> f64,
    /// GPU 哈希率查询函数（仅在 gpu-mining feature 启用且有 GPU 时为 Some）。 / GPU hash rate query function (Some only when gpu-mining feature is enabled and GPU is available).
    pub gpu_hashrate_fn: Option<fn() -> f64>,
}

/// 矿工 RPC 与桌面维护共用 V5 签名及正常入池路径；返回官方交易状态流。 / Miner RPC and desktop maintenance share V5 signature and normal pool path; return to the official transaction status flow.
pub(crate) fn submit_powr_signed_tx<C, P>(
    client: &Arc<C>,
    pool: &Arc<P>,
    keystore: &sp_keystore::KeystorePtr,
    miner_signing: &Mutex<()>,
    call: runtime::RuntimeCall,
    expected_payer: Option<&AccountId>,
    expected_request: Option<&exchange::transaction::Prepared>,
) -> Result<
    (
        String,
        std::pin::Pin<Box<sc_transaction_pool_api::TransactionStatusStreamFor<P>>>,
    ),
    jsonrpsee::types::ErrorObjectOwned,
>
where
    C: ProvideRuntimeApi<Block> + Send + Sync,
    C: HeaderBackend<Block> + 'static,
    C::Api: AccountNonceApi<Block, AccountId, Nonce> + CoreApi<Block> + BlockBuilder<Block> + genesis::core_const::CrossChainFeeApi<Block>,
    P: TransactionPool<Block = Block> + 'static,
{
    submit_powr_signed_tx_with_handoff(client, pool, keystore, miner_signing, call, expected_payer, expected_request, None)
}

pub(crate) fn submit_powr_signed_tx_with_handoff<C, P>(
    client: &Arc<C>,
    pool: &Arc<P>,
    keystore: &sp_keystore::KeystorePtr,
    miner_signing: &Mutex<()>,
    call: runtime::RuntimeCall,
    expected_payer: Option<&AccountId>,
    expected_request: Option<&exchange::transaction::Prepared>,
    handoff: Option<&dyn Fn(&[u8]) -> Result<(), String>>,
) -> Result<
    (
        String,
        std::pin::Pin<Box<sc_transaction_pool_api::TransactionStatusStreamFor<P>>>,
    ),
    jsonrpsee::types::ErrorObjectOwned,
>
where
    C: ProvideRuntimeApi<Block> + Send + Sync,
    C: HeaderBackend<Block> + 'static,
    C::Api: AccountNonceApi<Block, AccountId, Nonce> + CoreApi<Block> + BlockBuilder<Block> + genesis::core_const::CrossChainFeeApi<Block>,
    P: TransactionPool<Block = Block> + 'static,
{
    use jsonrpsee::types::error::ErrorObject;
    use substrate_frame_rpc_system::{System, SystemApiServer};

    // 持锁直到正常交易池确认接收，防止热钱包与维护备注同时取得同一 nonce。 / Hold the lock until the normal trading pool confirms the receipt to prevent the hot wallet and the maintenance notes from obtaining the same nonce at the same time.
    let _signing = miner_signing
        .lock()
        .map_err(|_| ErrorObject::owned(-1, "矿工签名锁异常", None::<()>))?;

    // 1. 从 keystore 取 powr 公钥 / 1. Take powr public key from keystore
    let keys = keystore.sr25519_public_keys(POW_AUTHOR_KEY_TYPE);
    let public = keys
        .first()
        .copied()
        .ok_or_else(|| ErrorObject::owned(-1, "未找到矿工密钥，请先启动节点", None::<()>))?;

    // 2. 推导 AccountId / 2. Derive AccountId
    let miner_account_id: AccountId = runtime::Transaction::account_id_from_public(public);
    if expected_payer.is_some_and(|payer|payer!=&miner_account_id) {
        return Err(ErrorObject::owned(-1,"矿工签名账户已改变，请重新选择付款钱包",None::<()>));
    }

    // 3. 查询链信息 / 3. Query chain information
    let info = (*client).info();
    let best_hash = info.best_hash;
    let genesis_hash = client
        .hash(0)
        .map_err(|e| ErrorObject::owned(-1, format!("查询创世块哈希失败: {e}"), None::<()>))?
        .ok_or_else(|| ErrorObject::owned(-1, "创世块不存在", None::<()>))?;

    // 4. 使用官方 System 接口，计入本账户在交易池中的连续 nonce。 / 4. Use the official System interface to count the continuous nonce of this account in the trading pool.
    let nonce = futures::executor::block_on(
        System::new(client.clone(), pool.clone()).nonce(miner_account_id),
    )?;

    // 4b. 查询链上 WASM 运行时的版本号（不使用 native 编译时常量， / 4b. Query the on-chain WASM Runtime version, rather than native compile-time constants,
    //     避免 spec_version 升级后 native 与链上 WASM 不一致导致 BadProof） / Avoid the inconsistency between native and WASM on the chain after the spec_version upgrade, resulting in BadProof)
    let on_chain_version = client
        .runtime_api()
        .version(best_hash)
        .map_err(|e| ErrorObject::owned(-1, format!("查询运行时版本失败: {e}"), None::<()>))?;

    // 5. 使用共享签名材料，版本号取链上 WASM。 / 5. Use the shared signing material and obtain version numbers from the on-chain WASM Runtime.
    // 与普通热签共用同一锁和System nonce，在锁内核对当前best版本及报价。 / Share the signing lock and System nonce; validate the current best version and quote while locked.
    if let Some(request)=expected_request {
        use genesis::core_const::CrossChainFeeApi;
        let fee=match &call {
            runtime::RuntimeCall::CrossChain(runtime::crosschain::Call::send{asset_origin,amount,..}|runtime::crosschain::Call::transfer_foreign{asset_origin,amount,..})=>client.runtime_api().quote_fee(best_hash,*asset_origin,*amount).map_err(|e|ErrorObject::owned(-1,e.to_string(),None::<()>))?.map_err(|e|ErrorObject::owned(-1,format!("{e:?}"),None::<()>))?,
            runtime::RuntimeCall::AssetConversion(_)=>0,
            _=>return Err(ErrorObject::owned(-1,"不允许的exchange调用",None::<()>)),
        };
        exchange::transaction::validate_snapshot(request,genesis_hash,nonce,(on_chain_version.spec_version,on_chain_version.transaction_version),fee).map_err(|e|ErrorObject::owned(-1,e,None::<()>))?;
    }

    let material = runtime::Transaction::build_signing_material_from_call(
        call,
        genesis_hash,
        nonce,
        on_chain_version.spec_version,
        on_chain_version.transaction_version,
    );
    let signature = keystore.sr25519_sign(
        POW_AUTHOR_KEY_TYPE,
        &public,
        &material.signing_message(&public.0),
    );
    let signature = signature
        .map_err(|e| ErrorObject::owned(-1, format!("keystore 签名失败: {e}"), None::<()>))?
        .ok_or_else(|| ErrorObject::owned(-1, "keystore 未返回签名", None::<()>))?;

    // 6. 组装 UncheckedExtrinsic / 6. Assemble UncheckedExtrinsic
    let extrinsic = runtime::Transaction::assemble_signed_extrinsic(material, public, signature);

    // 7. 编码并提交到交易池 / 7. Encode and submit to the transaction pool.
    let encoded = extrinsic.encode();
    let opaque = OpaqueExtrinsic::try_from_encoded_extrinsic(&encoded)
        .map_err(|_| ErrorObject::owned(-1, "交易编码失败", None::<()>))?;

    let tx_hash = pool.hash_of(&opaque);
    if let Some(handoff) = handoff {
        handoff(&encoded).map_err(|e|ErrorObject::owned(-1,e,None::<()>))?;
    }
    // 官方状态流用于维护任务等待最终性；普通 RPC 返回后即可释放其观察者。 / The official status stream is used to maintain tasks and wait for the finality; ordinary RPCs can release their observers after returning.
    let status = futures::executor::block_on(pool.submit_and_watch(
        best_hash,
        TransactionSource::Local,
        opaque,
    ))
    .map_err(|e| ErrorObject::owned(-1, format!("提交交易到交易池失败: {e}"), None::<()>))?;

    Ok((format!("{tx_hash:?}"), status))
}

/// 从唯一文本格式解析 AccountId：小写 `0x` + 64 位十六进制。 / Parse AccountId from a unique text format: lowercase `0x` + 64-bit hexadecimal.
fn parse_account_id(account_id: &str) -> Result<AccountId, jsonrpsee::types::ErrorObjectOwned> {
    use jsonrpsee::types::error::ErrorObject;
    if account_id.len() != 66
        || !account_id.starts_with("0x")
        || !account_id[2..]
            .chars()
            .all(|value| value.is_ascii_hexdigit() && !value.is_ascii_uppercase())
    {
        return Err(ErrorObject::owned(
            -1,
            "账户 ID 格式无效，应为小写 0x + 64 位十六进制",
            None::<()>,
        ));
    }
    let bytes = hex::decode(&account_id[2..])
        .map_err(|e| ErrorObject::owned(-1, format!("账户 ID 解码失败: {e}"), None::<()>))?;
    let raw: [u8; 32] = bytes
        .try_into()
        .map_err(|_| ErrorObject::owned(-1, "账户 ID 必须是 32 字节", None::<()>))?;
    Ok(AccountId::from(raw))
}

/// 构造 smoldot 轻节点 checkpoint。 / Construct smoldot light node checkpoint.
///
/// 所有客户端共用完整链规；本接口提供动态同步证明，不产生另一份配置文件。 / All clients share the complete specification; this endpoint supplies sync proofs only.
/// smoldot 因此还需要一个 finalized header + GRANDPA authority set 作为轻节点 / Smoldot therefore also needs a finalized header + GRANDPA authority set as a light node.
/// 启动锚点；这里只返回这两个字段,避免把完整 chainspec 塞进 RPC 响应触发大小限制。 / Start the anchor point; only these two fields are returned here to avoid stuffing the complete chainspec into the RPC response trigger size limit.
fn build_light_sync_state<C>(
    client: &Arc<C>,
) -> Result<serde_json::Value, jsonrpsee::types::ErrorObjectOwned>
where
    C: HeaderBackend<Block> + StorageProvider<Block, sc_service::TFullBackend<Block>> + 'static,
{
    use jsonrpsee::types::error::ErrorObject;

    let finalized_hash = client.info().finalized_hash;
    let finalized_header = client
        .header(finalized_hash)
        .map_err(|e| {
            ErrorObject::owned(-1, format!("获取 finalized header 失败: {e}"), None::<()>)
        })?
        .ok_or_else(|| ErrorObject::owned(-1, "finalized header 不存在", None::<()>))?;
    let finalized_header_hex = format!("0x{}", hex::encode(finalized_header.encode()));

    // Grandpa::CurrentSetId 的 storage key = twox_128("Grandpa") ++ twox_128("CurrentSetId")。 / Grandpa::CurrentSetId's storage key = twox_128("Grandpa") ++ twox_128("CurrentSetId").
    let grandpa_set_id_key = {
        let mut k = Vec::new();
        k.extend_from_slice(&sp_io::hashing::twox_128(b"Grandpa"));
        k.extend_from_slice(&sp_io::hashing::twox_128(b"CurrentSetId"));
        k
    };
    let set_id_bytes = client
        .storage(finalized_hash, &sp_storage::StorageKey(grandpa_set_id_key))
        .map_err(|e| ErrorObject::owned(-1, format!("读取 GRANDPA set_id 失败: {e}"), None::<()>))?
        .ok_or_else(|| ErrorObject::owned(-1, "GRANDPA set_id 不存在", None::<()>))?;
    let set_id = u64::decode(&mut &set_id_bytes.0[..]).map_err(|e| {
        ErrorObject::owned(-1, format!("解码 GRANDPA set_id 失败: {e}"), None::<()>)
    })?;

    // Grandpa::Authorities 已经是 Vec<(AuthorityId, u64)> 的 SCALE 编码。 / Grandpa::Authorities is already the SCALE code of Vec<(AuthorityId, u64)>.
    let grandpa_authorities_key = {
        let mut k = Vec::new();
        k.extend_from_slice(&sp_io::hashing::twox_128(b"Grandpa"));
        k.extend_from_slice(&sp_io::hashing::twox_128(b"Authorities"));
        k
    };
    let auth_bytes = client
        .storage(
            finalized_hash,
            &sp_storage::StorageKey(grandpa_authorities_key),
        )
        .map_err(|e| {
            ErrorObject::owned(
                -1,
                format!("读取 GRANDPA authorities 失败: {e}"),
                None::<()>,
            )
        })?
        .ok_or_else(|| ErrorObject::owned(-1, "GRANDPA authorities 不存在", None::<()>))?;
    if auth_bytes.0.is_empty() {
        return Err(ErrorObject::owned(
            -1,
            "GRANDPA authorities 为空,无法生成 lightSyncState",
            None::<()>,
        ));
    }

    // smoldot 的 grandpaAuthoritySet 期望完整 AuthoritySet 编码: / Smoldot's grandpaAuthoritySet expects the complete AuthoritySet encoding:
    // Vec<(AuthorityId, u64)> + set_id + 空 pending_standard_changes/ / Vec<(AuthorityId, u64)> + set_id + empty pending_standard_changes/
    // pending_forced_changes/authority_set_changes。
    let set_id_encoded = set_id.encode();
    let mut combined = Vec::with_capacity(auth_bytes.0.len() + set_id_encoded.len() + 4);
    combined.extend_from_slice(&auth_bytes.0);
    combined.extend_from_slice(&set_id_encoded);
    combined.push(0x00u8); // ForkTree roots: Compact<0>
    combined.push(0x00u8); // ForkTree best_finalized_number: Option::None
    combined.push(0x00u8); // Vec<PendingChange>: Compact<0>
    combined.push(0x00u8); // Vec<(u64, u32)>: Compact<0>

    Ok(serde_json::json!({
        "finalizedBlockHeader": finalized_header_hex,
        "grandpaAuthoritySet": format!("0x{}", hex::encode(&combined)),
    }))
}

/// 创建全部全节点 RPC 扩展。 / Instantiate all full RPC extensions.
pub(crate) fn create_full<C, P>(
    deps: FullDeps<C, P>,
) -> Result<RpcModule<()>, Box<dyn std::error::Error + Send + Sync>>
where
    C::Api: genesis::core_const::CrossChainFeeApi<Block>,
    C: ProvideRuntimeApi<Block>,
    C: HeaderBackend<Block> + HeaderMetadata<Block, Error = BlockChainError> + 'static,
    C: StorageProvider<Block, sc_service::TFullBackend<Block>> + sc_client_api::BlockBackend<Block> + 'static,
    C: Send + Sync + 'static,
    C::Api: substrate_frame_rpc_system::AccountNonceApi<Block, AccountId, Nonce>,
    C::Api: pallet_transaction_payment_rpc::TransactionPaymentRuntimeApi<Block, Balance>,
    C::Api: BlockBuilder<Block>,
    C::Api: CoreApi<Block> + sp_api::Metadata<Block>,
    P: TransactionPool<Block = Block> + 'static,
{
    use pallet_transaction_payment_rpc::{TransactionPayment, TransactionPaymentApiServer};
    use substrate_frame_rpc_system::{System, SystemApiServer};

    let mut module = RpcModule::new(());
    let FullDeps {
        client,
        pool,
        keystore,
        miner_signing,
        cpu_hashrate_fn,
        gpu_hashrate_fn,
    } = deps;

    // 银行方法只在核验过来源和身份的 HTTPS 服务上注册。
    // 此只读方法只聚合本地既有存储；不增加端口、不改变共识或最终性规则。 / This read-only method aggregates existing local storage only; it adds no ports and changes neither consensus nor finality rules.
    {
        let client = client.clone();
        module.register_method("identity_getBinding", move |params, _, _| {
            let (cid, account, genesis): (String, String, String) = params.parse()?;
            let cid: identity::CidNumberBound = cid.into_bytes().try_into().map_err(|_| {
                jsonrpsee::types::ErrorObjectOwned::owned(-32602, "invalid_cid", None::<()>)
            })?;
            if cid.is_empty() || !cid.iter().all(|b| b.is_ascii_alphanumeric() || *b == b'-') {
                return Err(jsonrpsee::types::ErrorObjectOwned::owned(
                    -32602,
                    "invalid_cid",
                    None::<()>,
                ));
            }
            let account_bytes = account
                .strip_prefix("0x")
                .and_then(|s| hex::decode(s).ok())
                .and_then(|v| <[u8; 32]>::try_from(v).ok())
                .ok_or_else(|| {
                    jsonrpsee::types::ErrorObjectOwned::owned(-32602, "invalid_account", None::<()>)
                })?;
            let account = AccountId::new(account_bytes);
            let genesis: runtime::Hash = genesis.parse().map_err(|_| {
                jsonrpsee::types::ErrorObjectOwned::owned(-32602, "invalid_genesis", None::<()>)
            })?;
            let info = client.info();
            identity_binding(&cid, &account, genesis, &info, |at, key| {
                client
                    .storage(at, &sp_storage::StorageKey(key))
                    .map(|v| v.map(|v| v.0))
                    .map_err(|_| {
                        jsonrpsee::types::ErrorObjectOwned::owned(
                            -32010,
                            "identity_state_unavailable",
                            None::<()>,
                        )
                    })
            })
        })?;
    }

    module.merge(System::new(client.clone(), pool.clone()).into_rpc())?;
    module.merge(TransactionPayment::new(client.clone()).into_rpc())?;

    // 公民宪法 RPC：直接 RAW 读链上立法院模块存储(law_id=0,tier=宪法)的**当前生效版本**, / Civic Constitution RPC: **Current effective version** of the Legislative Yuan module storage (law_id=0, tier=constitution) on the direct RAW reading chain**,
    // 据 章>节>条>款 + 中英双语重建为 HTML(复用原 CSS 外壳,样式与迁移前一致)。 / According to Chapter > Section > Article > Paragraph + Chinese and English Bilingual Reconstruction to HTML (reuse the original CSS shell, the style is the same as before migration).
    // 故意不走 runtime API —— API 属可升级 runtime,恶意升级可伪造返回;RAW 读的正是 L2 守卫 / Deliberately do not go to runtime API - API belongs to upgradeable runtime, malicious upgrade can be forged return; RAW reads exactly L2 guard
    // 所保护的存储。读显式 effective_version,避免提前展示修宪待生效版(立法与宪法协议)。 / Protected storage. Read the explicit effective_version and avoid showing the pending version of the constitutional amendment (legislation and constitutional agreement) in advance.
    {
        let client = client.clone();
        use nodeguard::constitution::{self, CONSTITUTION_LAW_ID};
        module.register_method("constitution_getDocument", move |_params, _, _| {
            use jsonrpsee::types::error::ErrorObject;
            use sp_storage::StorageKey;

            let best_hash = client.info().best_hash;
            let raw =
                |key: Vec<u8>| -> Result<Option<Vec<u8>>, jsonrpsee::types::ErrorObjectOwned> {
                    client
                        .storage(best_hash, &StorageKey(key))
                        .map(|opt| opt.map(|d| d.0))
                        .map_err(|e| {
                            ErrorObject::owned(-1, format!("读取链上宪法存储失败: {e}"), None::<()>)
                        })
                };

            // 1. RAW 读 Law(0),解出显式 effective_version。 / 1. RAW read Law(0), and solve the explicit effective_version.
            let law_bytes =
                raw(constitution::storage_key::law(CONSTITUTION_LAW_ID))?.ok_or_else(|| {
                    ErrorObject::owned(-1, "链上宪法 Law 不存在(law_id=0)", None::<()>)
                })?;
            let version = nodeguard::constitution::render::effective_version_of_law(&law_bytes)
                .map_err(|e| ErrorObject::owned(-1, e, None::<()>))?;

            // 2. RAW 读该版本 LawVersion 字节。 / 2. RAW reads this version of LawVersion bytes.
            let version_bytes = raw(constitution::storage_key::law_version(
                CONSTITUTION_LAW_ID,
                version,
            ))?
            .ok_or_else(|| {
                ErrorObject::owned(-1, format!("链上宪法版本不存在(v{version})"), None::<()>)
            })?;
            let version_label_bytes = raw(constitution::storage_key::law_version_label(
                CONSTITUTION_LAW_ID,
                version,
            ))?;

            // 3. RAW 读不可修改条款 manifest,用于展示「不可修改条款」徽章。 / 3. RAW reads the non-modifying clause manifest, which is used to display the "non-modifying clause" badge.
            let manifest_bytes = raw(constitution::storage_key::manifest())?.ok_or_else(|| {
                ErrorObject::owned(-1, "链上宪法不可修改条款 manifest 不存在", None::<()>)
            })?;
            let immutable_article_numbers =
                nodeguard::constitution::render::immutable_article_numbers(&manifest_bytes)
                    .map_err(|e| ErrorObject::owned(-1, e, None::<()>))?;

            // 4. 重建 HTML 并按内容计算摘要。 / 4. Rebuild HTML and calculate the summary by content.
            let html = nodeguard::constitution::render::render_constitution_html(
                &version_bytes,
                &immutable_article_numbers,
                version_label_bytes.as_deref(),
            )
            .map_err(|e| ErrorObject::owned(-1, e, None::<()>))?;
            let digest = sp_crypto_hashing::blake2_256(html.as_bytes());

            Ok::<serde_json::Value, jsonrpsee::types::ErrorObjectOwned>(serde_json::json!({
                "html": html,
                "blake2_256": format!("0x{}", hex::encode(digest)),
                "source": "legislation-raw",
            }))
        })?;
    }

    // sync_state_genLightSyncState: 返回小体积 checkpoint,供 CitizenApp 注入 / sync_state_genLightSyncState: Returns a small-volume checkpoint for CitizenApp injection
    // smoldot chainspec。旧的 full spec 响应会超过 RPC 限制,这里不再返回完整 chainspec。 / Smoldot chainspec. The old full spec response will exceed the RPC limit, and the complete chainspec will no longer be returned here.
    {
        let client = client.clone();
        module.register_method("sync_state_genLightSyncState", move |_params, _, _| {
            build_light_sync_state(&client)
        })?;
    }

    // CPU 哈希率 RPC：mining_cpuHashrate / CPU hash rate RPC: mining_cpuHashrate
    // 返回值：当前 CPU 全线程合计哈希率（hashes/sec），u64 整数。 / Return value: the current CPU full-thread total hash rate (hashes/sec), u64 integer.
    module.register_method("mining_cpuHashrate", move |_, _, _| {
        cpu_hashrate_fn() as u64
    })?;

    // GPU 哈希率 RPC：mining_gpuHashrate / GPU hash rate RPC: mining_gpuHashrate
    // 返回值：当前 GPU 哈希率（hashes/sec），u64 整数。 / Return value: current GPU hash rate (hashes/sec), u64 integer.
    if let Some(get_hashrate) = gpu_hashrate_fn {
        module.register_method("mining_gpuHashrate", move |_, _, _| get_hashrate() as u64)?;
    }

    // reward_bindAccount(reward_account_id: String)
    // 由 node 端签名并提交 bind_reward_account 交易。 / Signed by the node side and submit the bind_reward_account transaction.
    {
        let client = client.clone();
        let pool = pool.clone();
        let keystore = keystore.clone();
        let miner_signing = miner_signing.clone();
        module.register_method("reward_bindAccount", move |params, _, _| {
            let reward_account_id: String = params.one()?;
            let reward_account_id = parse_account_id(&reward_account_id)?;
            let call = runtime::RuntimeCall::FullnodeIssue(
                fullnodeissue::pallet::Call::bind_reward_account { reward_account_id },
            );
            let _submission =
                submit_powr_signed_tx(&client, &pool, &keystore, &miner_signing, call, None, None)?;
            Ok::<&str, jsonrpsee::types::ErrorObjectOwned>("ok")
        })?;
    }

    // reward_rebindAccount(new_reward_account_id: String)
    // 由 node 端签名并提交 rebind_reward_account 交易。 / Signed by the node side and submit the rebind_reward_account transaction.
    {
        let client = client.clone();
        let pool = pool.clone();
        let keystore = keystore.clone();
        let miner_signing = miner_signing.clone();
        module.register_method("reward_rebindAccount", move |params, _, _| {
            let new_reward_account_id: String = params.one()?;
            let new_reward_account_id = parse_account_id(&new_reward_account_id)?;
            let call = runtime::RuntimeCall::FullnodeIssue(
                fullnodeissue::pallet::Call::rebind_reward_account {
                    new_reward_account_id,
                },
            );
            let _submission =
                submit_powr_signed_tx(&client, &pool, &keystore, &miner_signing, call, None, None)?;
            Ok::<&str, jsonrpsee::types::ErrorObjectOwned>("ok")
        })?;
    }

    // 业务校验归exchange，宿主只提供既有矿工签名与交易池。 / Exchange owns validation; the host supplies existing miner signing and pool submission.
    {
        let client=client.clone();let pool=pool.clone();let keystore=keystore.clone();let miner_signing=miner_signing.clone();
        module.register_method("exchange_submitMiner",move|params,_,_|{
            use jsonrpsee::types::error::ErrorObject;
            let (request,token):(exchange::transaction::Prepared,String)=params.parse()?;
            if !consume_miner_transfer_token(&token){return Err(ErrorObject::owned(-1,"矿工提交令牌无效",None::<()>));}
            let call=exchange::transaction::decode_request(&request).map_err(|e|ErrorObject::owned(-32602,e,None::<()>))?;
            let payer=AccountId::new(*request.account.as_fixed_bytes());
            let service=exchange::transaction::Service::get(request.genesis).map_err(|e|ErrorObject::owned(-1,e,None::<()>))?;
            if let Some(hash)=service.existing(&request).map_err(|e|ErrorObject::owned(-1,e,None::<()>))? {
                return Ok(serde_json::json!({"txHash":hash}));
            }
            let from=client.info().finalized_number;
            let persist=|encoded:&[u8]| service.track(&request,&format!("0x{}",hex::encode(encoded)),from).map(|_|());
            let submitted=submit_powr_signed_tx_with_handoff(&client,&pool,&keystore,&miner_signing,call,Some(&payer),Some(&request),Some(&persist));
            let tx_hash=match submitted {
                Ok((hash,_))=>hash,
                Err(error)=>match service.existing(&request).map_err(|e|ErrorObject::owned(-1,e,None::<()>))? {
                    Some(hash)=>hash,
                    None=>return Err(error),
                },
            };
            Ok::<_,jsonrpsee::types::ErrorObjectOwned>(serde_json::json!({"txHash":tx_hash}))
        })?;
    }

    // transaction_submitMinerTransfer(account_id, mode, transfers, token) -> tx_hash
    // 复用唯一调用构造器及本机powr签名器，清单只有一次外层签名。 / Reuse the unique call constructor and the local powr signer, and there is only one outer signature in the list.
    {
        let client = client.clone();
        let pool = pool.clone();
        let keystore = keystore.clone();
        let miner_signing = miner_signing.clone();
        module.register_method("transaction_submitMinerTransfer", move |params, _, _| {
            use jsonrpsee::types::error::ErrorObject;

            let (account_id, mode, transfers, auth_token): (String,nodeonchain::types::TransferMode, Vec<nodeonchain::types::TransferItem>, String) = params.parse()?;
            if !consume_miner_transfer_token(&auth_token) {
                return Err(ErrorObject::owned(-1, "矿工热钱包提交令牌无效", None::<()>));
            }
            let payer=parse_account_id(&account_id)?;
            let call = nodeonchain::transfer::build_transfer_call(mode, &transfers)
                .map_err(|e| ErrorObject::owned(-32602, e, None::<()>))?;
            let (tx_hash, _) =
                submit_powr_signed_tx(&client, &pool, &keystore, &miner_signing, call, Some(&payer), None)?;
            Ok::<String, jsonrpsee::types::ErrorObjectOwned>(tx_hash)
        })?;
    }

    {
        let client=client.clone();
        module.register_method("transaction_transferPolicy",move |_params,_,_| {
            use sp_api::Metadata;
            let invalid=|e:String|jsonrpsee::types::ErrorObjectOwned::owned(-1,e,None::<()>);
            let at=client.info().finalized_hash;
            let metadata=client.runtime_api().metadata(at).map_err(|e|invalid(e.to_string()))?;
            let (execution,mut batch)=nodeguard::guard::runtime_policy::transfer_policy(metadata.as_slice()).map_err(invalid)?;
            if batch {
                let errors=std::cell::RefCell::new(None);
                let state=runtime::guard_migration_state(|key|match client.storage(at,&sp_storage::StorageKey(key.to_vec())) {Ok(v)=>v.map(|v|v.0),Err(e)=>{*errors.borrow_mut()=Some(e.to_string());None}}).map_err(|e|invalid(format!("迁移状态非法: {e:?}")))?;
                if let Some(error)=errors.into_inner(){return Err(invalid(error));}
                batch=state!=runtime::MigrationState::Running;
            }
            Ok::<_,jsonrpsee::types::ErrorObjectOwned>(serde_json::json!({"executionFee":execution,"batchEnabled":batch}))
        })?;
    }

    // 最终块分页查询；不新建索引、不签名、不重发。 / Final block paging query; no new index, no signature, no resend.
    {
        let client = client.clone();
        module.register_method("transaction_getTransferResult", move |params, _, _| {
            use sp_api::Metadata;
            use sp_runtime::traits::Header;
            let (tx_hash, cursor, limit): (String, u32, u32) = params.parse()?;
            let invalid = |message: String| jsonrpsee::types::ErrorObjectOwned::owned(-32602,message,None::<()>);
            let wanted = tx_hash.strip_prefix("0x").and_then(|s| hex::decode(s).ok()).filter(|v|v.len()==32).ok_or_else(||invalid("交易哈希格式非法".into()))?;
            if limit == 0 || limit > 32 { return Err(invalid("查询分页必须在1到32块之间".into())); }
            let info = client.info();
            let last = cursor.saturating_add(limit).min(info.finalized_number);
            for number in cursor.saturating_add(1)..=last {
                let hash = client.hash(number).map_err(|e|invalid(e.to_string()))?.ok_or_else(||invalid("最终块缺失".into()))?;
                let header = client.header(hash).map_err(|e|invalid(e.to_string()))?.ok_or_else(||invalid("最终块头缺失".into()))?;
                let body = client.block_body(hash).map_err(|e|invalid(e.to_string()))?.ok_or_else(||invalid("归档区块体缺失".into()))?;
                for (index, xt) in body.iter().enumerate() {
                    if sp_io::hashing::blake2_256(&xt.encode()).as_slice() != wanted.as_slice() { continue; }
                    let metadata = client.runtime_api().metadata(*header.parent_hash()).map_err(|e|invalid(e.to_string()))?;
                    let raw = client.storage(hash,&sp_storage::StorageKey(nodeguard::guard::runtime_policy::storage_key::events())).map_err(|e|invalid(e.to_string()))?.ok_or_else(||invalid("最终块事件缺失".into()))?;
                    let result = nodeguard::guard::runtime_policy::transfer_outcome(xt,&raw.0,metadata.as_slice(),index as u32).map_err(invalid)?;
                    let fees = result.fees.iter().try_fold(0u128,|s,f|s.checked_add(*f)).ok_or_else(||invalid("实际费用合计溢出".into()))?;
                    return Ok::<_,jsonrpsee::types::ErrorObjectOwned>(serde_json::json!({
                        "state":result.state,"cursor":number,"blockHash":format!("{hash:#x}"),"index":index,"feeFen":fees.to_string(),"error":result.error,
                        "items":result.items.iter().zip(result.fees.iter()).map(|(state,fee)|serde_json::json!({"state":state,"feeFen":fee.to_string()})).collect::<Vec<_>>()
                    }));
                }
            }
            Ok(serde_json::json!({"state":"pending","cursor":last.max(cursor)}))
        })?;
    }

    // 从本机最终链倒序读取钱包记录；有界分页，无本地索引或写入。 / Read the wallet record from the final chain of the machine in reverse order; bounded paging, no local index or write.
    {
        let client = client.clone();
        module.register_method("transaction_getHistory", move |params, _, _| {
            use sp_api::Metadata;
            use sp_runtime::traits::Header;
            use nodeonchain::types::{TransactionCursor, TransactionHistory, TransactionRecord};
            #[derive(serde::Deserialize)]
            struct HistoryRange(Vec<String>, Option<TransactionCursor>, #[serde(default)] u32);
            let HistoryRange(accounts, cursor, after) = params.parse()?;
            let invalid=|message:String|jsonrpsee::types::ErrorObjectOwned::owned(-32602,message,None::<()>);
            let accounts=accounts.iter().map(|account| {
                account.strip_prefix("0x").and_then(|value|hex::decode(value).ok()).and_then(|value|<[u8;32]>::try_from(value).ok()).ok_or_else(||invalid("交易记录钱包账户无效".into()))
            }).collect::<Result<Vec<_>,_>>()?;
            if accounts.is_empty(){return Ok(TransactionHistory{records:Vec::new(),cursor:None});}
            transaction_history_page(client.info().finalized_number,cursor,after,|number| {
                let hash=client.hash(number).map_err(|error|error.to_string())?.ok_or("历史最终块缺失")?;
                let header=client.header(hash).map_err(|error|error.to_string())?.ok_or("历史块头缺失")?;
                let body=client.block_body(hash).map_err(|error|error.to_string())?.ok_or("历史区块体缺失")?;
                let metadata=client.runtime_api().metadata(*header.parent_hash()).map_err(|error|error.to_string())?;
                let raw=client.storage(hash,&sp_storage::StorageKey(nodedesktop::storage::prefix(b"System",b"Events"))).map_err(|error|error.to_string())?.ok_or("历史事件缺失")?;
                let time=client.storage(hash,&sp_storage::StorageKey(nodedesktop::storage::prefix(b"Timestamp",b"Now"))).map_err(|error|error.to_string())?.ok_or("历史时间缺失")?;
                let timestamp=u64::decode(&mut time.0.as_slice()).map_err(|error|error.to_string())?;
                if time.0.len()!=8 {return Err("历史时间格式无效".into());}
                let activities=nodeclient::codec::transaction_activity(&body,&raw.0,metadata.as_slice(),&accounts)?;
                let event_count=activities.event_count;
                let records=activities.records.into_iter().map(|activity| {
                    let index=activity.event_index;
                    let record=TransactionRecord{block_number:number,timestamp,tx_hash:activity.extrinsic_index.map(|index|format!("0x{}",hex::encode(sp_io::hashing::blake2_256(&body[index as usize].encode())))),
                        event_index:index,account_id:format!("0x{}",hex::encode(activity.account_id)),
                        direction:activity.direction.into(),mode:activity.mode,transfer_count:activity.transfer_count,
                        amount_fen:activity.amount_fen.to_string(),fee_fen:activity.fee_fen.to_string(),state:activity.state.into()};
                    (index,record)
                }).collect();
                Ok(HistoryBlock{event_count,records})
            }).map_err(invalid)
        })?;
    }

    // fee_blockFees(block_hash_hex: String) -> u128
    // 读取指定区块的 System::Events，累加所有 FeePaid.fee。 / Read the System::Events of the specified block and add all FeePaid.fee.
    // tip 在协议层强制为零，不再读取框架 TransactionFeePaid 事件拼接第二种口径。 / Tip is forced to be zero at the protocol layer, and the second caliber of the framework TransactionFeePaid event splicing is no longer read.
    {
        let client = client.clone();
        module.register_method("fee_blockFees", move |params, _, _| {
            use jsonrpsee::types::error::ErrorObject;

            let hash_hex: String = params.one()?;
            let hash_bytes = hex::decode(hash_hex.trim_start_matches("0x"))
                .map_err(|e| ErrorObject::owned(-1, format!("无效区块哈希: {e}"), None::<()>))?;
            if hash_bytes.len() != 32 {
                return Err(ErrorObject::owned(-1, "区块哈希长度错误", None::<()>));
            }
            let block_hash = sp_core::H256::from_slice(&hash_bytes);

            // System::Events 的 storage key = twox_128("System") ++ twox_128("Events") / System::Events' storage key = twox_128("System") ++ twox_128("Events")
            let key = {
                let mut k = Vec::with_capacity(32);
                k.extend_from_slice(&sp_io::hashing::twox_128(b"System"));
                k.extend_from_slice(&sp_io::hashing::twox_128(b"Events"));
                k
            };
            let storage = client
                .storage(block_hash, &sp_storage::StorageKey(key))
                .map_err(|e| ErrorObject::owned(-1, format!("读取存储失败: {e}"), None::<()>))?;

            let Some(data) = storage else {
                return Ok(0u128);
            };

            type EventRecord = frame_system::EventRecord<runtime::RuntimeEvent, sp_core::H256>;
            let events: Vec<EventRecord> = Decode::decode(&mut &data.0[..])
                .map_err(|e| ErrorObject::owned(-1, format!("解码事件失败: {e}"), None::<()>))?;

            let mut total_fee: u128 = 0;
            for record in &events {
                if let runtime::RuntimeEvent::Onchain(onchain::pallet::Event::FeePaid {
                    fee, ..
                }) = &record.event
                {
                    // FeePaid.fee 就是完整链上交易费或投票费。 / FeePaid.fee is the full on-chain transaction fee or voting fee.
                    total_fee = total_fee.saturating_add(*fee);
                }
            }

            Ok(total_fee)
        })?;
    }

    // 即使未登记或未解锁，通用公民链 RPC 也不得暴露清算行接口。
    if module.method_names().any(|name| name.starts_with("offbank_")) {
        return Err("清算行方法不允许出现在通用节点 RPC".into());
    }
    Ok(module)
}


/// 一次块读取的原始事件数及相关收支，仅用于本机历史分页。 / The number of original events and related income and expenditure read by a block are only used for local history paging.
pub(crate) struct HistoryBlock {
    pub event_count: usize,
    pub records: Vec<(u32, nodeonchain::types::TransactionRecord)>,
}

/// 最多读取16个最终块；约20条收支为一页，同一事件的收支两侧不会在边界漏掉。 / Read up to 16 final blocks; about 20 income and expenditure on one page, and both sides of the income and expenditure of the same event will not be missed at the boundary.
pub(crate) fn transaction_history_page(
    finalized: u32, cursor: Option<nodeonchain::types::TransactionCursor>, after: u32,
    mut read: impl FnMut(u32) -> Result<HistoryBlock,String>,
) -> Result<nodeonchain::types::TransactionHistory,String> {
    use nodeonchain::types::{TransactionCursor,TransactionHistory};
    let upper=cursor.as_ref().map_or(finalized,|cursor|cursor.block_number);
    if upper>finalized || upper==0 && cursor.as_ref().is_some_and(|cursor|cursor.event_index.is_some()) {return Err("交易记录游标超出最终链".into());}
    // 增量窗口为 (after, upper]，翻页不得越过已读的最终块。
    if upper <= after {return Ok(TransactionHistory{records:vec![],cursor:None});}
    let lower=upper.saturating_sub(15).max(after+1);
    let mut records=Vec::new();
    for number in (lower..=upper).rev() {
        let block=read(number)?;
        let start=cursor.as_ref().filter(|cursor|cursor.block_number==number).and_then(|cursor|cursor.event_index);
        if start.is_some_and(|index|index as usize>=block.event_count){return Err("历史事件索引无效".into());}
        let mut pending=block.records.into_iter().rev().filter(|(index,_)|start.is_none_or(|start|*index<=start)).peekable();
        while let Some((index,record))=pending.next() {
            records.push(record);
            if records.len()>=20 && pending.peek().is_none_or(|(next,_)|*next!=index) {
                let cursor=if index>0 {Some(TransactionCursor{block_number:number,event_index:Some(index-1)})} else if number>after+1 {Some(TransactionCursor{block_number:number-1,event_index:None})} else {None};
                return Ok(TransactionHistory{records,cursor});
            }
        }
    }
    Ok(TransactionHistory{records,cursor:if lower>after+1 {Some(TransactionCursor{block_number:lower-1,event_index:None})} else {None}})
}


/// 银行请求使用专属 HTTPS 连接，禁止公共节点 RPC 和业务参数注入银行身份。
pub(crate) mod offbank {
    use nodeoffbank::rpc::{OffbankRpcImpl as Offbank,OffbankRpcServer};
    use serde_json::{json,Value};
    use std::{sync::Arc,io::{Read,Write},time::Duration};
    use rustls::{ServerConfig, ServerConnection, StreamOwned};

    pub(super) struct Request {
        path:String,host:String,flow:Option<String>,token:Option<String>,body:Value,
    }
    // 默认 HTTPS 端口可以省略。仅规范化 443，其他端口必须精确匹配。
    fn offbank_host(host: &str) -> &str {
        host.strip_suffix(":443").filter(|name| !name.contains(':')).unwrap_or(host)
    }

    // 根路径仅表示 HTTPS 可达。每个连接处理一次请求，GET 不进入资金或身份分发。
    #[derive(Debug, PartialEq, Eq)]
    enum HttpError {
        BadRequest,
        NotFound,
        Method(&'static str),
    }

    fn read_request(io: &mut impl Read, expected: &str) -> Result<Option<Request>, HttpError> {
        use HttpError::BadRequest;
        let mut raw = Vec::new();
        while !raw.ends_with(b"\r\n\r\n") {
            if raw.len() >= 16384 { return Err(BadRequest); }
            let mut byte = [0];
            io.read_exact(&mut byte).map_err(|_| BadRequest)?;
            raw.push(byte[0]);
        }
        let mut lines = std::str::from_utf8(&raw).map_err(|_| BadRequest)?.split("\r\n");
        let mut parts = lines.next().ok_or(BadRequest)?.split(' ');
        let method = parts.next().ok_or(BadRequest)?;
        let path = parts.next().ok_or(BadRequest)?;
        if method.is_empty() || !method.bytes().all(|b| b.is_ascii_uppercase()) ||
            !path.starts_with('/') || parts.next()!=Some("HTTP/1.1") || parts.next().is_some() {
            return Err(BadRequest);
        }
        let mut headers = std::collections::BTreeMap::new();
        for line in lines.take_while(|l| !l.is_empty()) {
            let (name, value) = line.split_once(':').ok_or(BadRequest)?;
            if name.is_empty() || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b==b'-')
                || !value.bytes().all(|b| matches!(b,32..=126))
                || headers.insert(name.to_ascii_lowercase(),value.trim()).is_some() {
                return Err(BadRequest);
            }
        }
        let host = headers.get("host").copied().ok_or(BadRequest)?;
        if host.is_empty() || offbank_host(host)!=offbank_host(expected)
            || headers.get("origin").is_some_and(|v| {
                v.strip_prefix("https://").map(offbank_host) != Some(offbank_host(host))
            })
            || ["transfer-encoding","content-encoding","upgrade","expect"].iter().any(|k| headers.contains_key(*k)) {
            return Err(BadRequest);
        }
        let path = match path {
            "/" => "/",
            "/session" => "/session",
            nodeoffbank::health::IDENTITY_PATH => nodeoffbank::health::IDENTITY_PATH,
            "/offbank/batch" => "/offbank/batch",
            "/offbank/batch/lookup" => "/offbank/batch/lookup",
            _ => return Err(HttpError::NotFound),
        };
        if method=="GET" && path=="/" {
            if headers.get("content-length").is_some_and(|n| *n!="0") {return Err(BadRequest);}
            return Ok(None);
        }
        if method!="POST" {
            return Err(HttpError::Method(if path=="/" {"GET, POST"} else {"POST"}));
        }
        if headers.get("content-type").and_then(|v| v.split(';').next()).map(str::trim)!=Some("application/json")
            || (path==nodeoffbank::health::IDENTITY_PATH && (headers.contains_key("authorization") || headers.contains_key("cookie"))) {
            return Err(BadRequest);
        }
        let n = headers.get("content-length").ok_or(BadRequest)?;
        if !n.bytes().all(|b| b.is_ascii_digit()) { return Err(BadRequest); }
        let size = n.parse::<usize>().map_err(|_| BadRequest)?;
        if !(1..=65536).contains(&size) || (path==nodeoffbank::health::IDENTITY_PATH && size>128) {
            return Err(BadRequest);
        }
        let mut bytes = vec![0;size];
        io.read_exact(&mut bytes).map_err(|_| BadRequest)?;
        let token = match headers.get("authorization") {
            Some(v) => Some(v.strip_prefix("Bearer ").ok_or(BadRequest)?.to_owned()),
            None => None,
        };
        let flow = headers.get("cookie").and_then(|v| v.split(';').find_map(|x| x.trim().strip_prefix("__Host-offbank-flow="))).map(str::to_owned);
        let body = serde_json::from_slice(&bytes).map_err(|_| BadRequest)?;
        Ok(Some(Request {path:path.to_owned(), host:host.to_owned(), token, flow, body}))
    }

    fn session(offbank:&Offbank,r:&Request)->Option<(Value,Option<String>)>{
        let data=r.body.as_object()?;
        if let Some(token)=&r.token {
            if data.is_empty(){return Some((offbank.refresh(token)?,None));}
            if r.body==json!({"logout":true}) && offbank.logout(token){return Some((json!(true),None));}
            return None;
        }
        if data.len()!=2{return None;}
        if let Some(cid)=data.get("offbank") {
            let wallet=data.get("wallet")?.as_str()?;
            let (id,flow,system,end)=offbank.begin_login(cid.as_str()?,wallet).ok()?;
            let body=nodeon::qr::login_request_body(&system,wallet).ok()?;
            let qr=nodeon::qr::SignRequestEnvelope::new(id.clone(),(end/1000) as i64-600,(end/1000) as i64,body);
            return Some((json!({"loginId":id,"requestJson":serde_json::to_string(&qr).ok()?,"expiresAtMs":end}),Some(flow)));
        }
        let id=data.get("loginId")?.as_str()?;
        let response=nodeon::qr::parse_sign_response(data.get("responseJson")?.as_str()?).ok()?;
        if response.id.as_deref()!=Some(id) || response.body.current_account_id.is_some(){return None;}
        let end=u64::try_from(response.expires_at?).ok()?.checked_mul(1000)?;
        Some((offbank.finish_login(id,r.flow.as_deref()?,&response.body.account_id,end,&response.body.signature)?,None))
    }

    // 身份入口不接收资金参数，不读账本、不开会话、不调用岗位签名器。
    fn dispatch(identity:&nodeoffbank::health::Identity, funds:Option<Arc<Offbank>>,
        sign:impl FnOnce(Vec<u8>)->Option<(Vec<u8>,Vec<u8>)>,
        r:Request,cert:Option<&[u8]>,handle:&tokio::runtime::Handle)->Option<(Value,Option<String>)>{
        // 即使旧隧道仍在转发，管理 Host 也不得访问资金或身份接口。
        if offbank_host(&r.host).eq_ignore_ascii_case(nodeoffbank::tls::MANAGEMENT_HOST) {return None;}
        if r.path==nodeoffbank::health::IDENTITY_PATH {
            if cert.is_some() || r.token.is_some() || r.flow.is_some(){return None;}
            return Some((identity.prove(offbank_host(&r.host),&r.body,sign)?,None));
        }
        let offbank=funds?;
        let offbank=offbank.as_ref();
        if offbank_host(&r.host) != offbank_host(&offbank.origin().ok()?) {return None;}
        if r.path=="/session"{return session(offbank,&r);}
        if r.path.starts_with("/offbank/") {
            if r.token.is_some() || r.flow.is_some(){return None;}
            return Some((offbank.interbank(cert?,&r.path,r.body).ok()?,None));
        }
        let scoped=match (&r.token,cert) {
            (Some(t),None)=>offbank.with_token(t)?,
            (None,Some(c))=>offbank.with_certificate(c)?,
            (None,None)=>offbank.clone(),
            _=>return None,
        };
        let data=r.body.as_object()?;
        let method=data.get("method")?.as_str()?;
        if data.len()!=4 || data.get("jsonrpc")?!="2.0" || !method.starts_with("offbank_"){return None;}
        if (matches!(method,"offbank_queryBalance"|"offbank_prepareClose"|"offbank_prepareWithdraw") && r.token.is_none())
            || (method=="offbank_receipt" && r.token.is_none() && cert.is_none()){return None;}
        let params=data.get("params")?.as_array()?.clone();
        let count=match method {
            "offbank_queryFeeRate"|"offbank_prepareClose"=>1,
            "offbank_queryBalance"|"offbank_queryAccount"|"offbank_prepareWithdraw"|
            "offbank_pay"|"offbank_cancel"|"offbank_receipt"=>2,
            "offbank_challenge"|"offbank_authorize"|"offbank_charge"=>3,
            _=>return Some((json!({"jsonrpc":"2.0","id":data.get("id"),"error":{"code":-32601,"message":"未登记的方法"}}),None)),
        };
        if params.len()!=count{return Some((json!({"jsonrpc":"2.0","id":data.get("id"),"error":{"code":-32602,"message":"参数无效"}}),None));}
        let id=data.get("id")?;
        if !id.is_string() && !id.is_number(){return None;}
        let module=scoped.into_rpc();
        let out=match handle.block_on(module.call::<_,Value>(method,params)) {
            Ok(result)=>json!({"jsonrpc":"2.0","id":id,"result":result}),
            Err(jsonrpsee::core::server::MethodsError::JsonRpc(error))=>json!({"jsonrpc":"2.0","id":id,"error":error}),
            Err(_)=>return None,
        };
        Some((out,None))
    }

    fn serve(stream:std::net::TcpStream, tls:Arc<ServerConfig>, expected:&str,
        handle:impl FnOnce(Request,Option<&[u8]>)->Option<(Value,Option<String>)>)->Option<()>{
        stream.set_read_timeout(Some(Duration::from_secs(8))).ok()?;
        stream.set_write_timeout(Some(Duration::from_secs(8))).ok()?;
        let mut io=StreamOwned::new(ServerConnection::new(tls).ok()?,stream);
        match read_request(&mut io, expected) {
            Ok(None) => io.write_all(b"HTTP/1.1 204 No Content\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n").ok()?,
            result => {
                let (status, body, extra) = match result {
                    Ok(Some(req)) => {
                        let peer=io.conn.peer_certificates().and_then(|v|v.first()).map(|c|c.as_ref());
                        match handle(req,peer) {
                            Some((value,cookie)) => ("200 OK",value.to_string(),cookie.map(|v|format!(
                                "Set-Cookie: __Host-offbank-flow={v}; Path=/; Secure; HttpOnly; SameSite=Strict; Max-Age=600\r\n"
                            )).unwrap_or_default()),
                            None => ("401 Unauthorized","{}".into(),String::new()),
                        }
                    }
                    Err(HttpError::NotFound) => ("404 Not Found","{}".into(),String::new()),
                    Err(HttpError::Method(allow)) => ("405 Method Not Allowed","{}".into(),format!("Allow: {allow}\r\n")),
                    _ => ("400 Bad Request","{}".into(),String::new()),
                };
                write!(io,"HTTP/1.1 {status}\r\nContent-Type: application/json\r\nCache-Control: no-store\r\n{extra}Connection: close\r\nContent-Length: {}\r\n\r\n{body}",body.len()).ok()?;
            }
        }
        io.flush().ok()?;
        io.conn.send_close_notify();
        io.flush().ok()
    }

    // 单一任务持有监听器。切换前先完成证书和端口预检，失败时不影响原服务。
    #[derive(Default)]
    struct Listener {
        socket: Option<tokio::net::TcpListener>,
        clients: Vec<std::sync::Weak<std::net::TcpStream>>,
        jobs: tokio::task::JoinSet<()>,
    }

    impl Listener {
        async fn bind(&self, address: std::net::SocketAddr) -> Result<Option<tokio::net::TcpListener>,String> {
            if self.socket.as_ref().and_then(|s|s.local_addr().ok()) == Some(address) {
                return Ok(None);
            }
            tokio::net::TcpListener::bind(address).await.map(Some).map_err(|_|"银行 HTTPS 无法监听".into())
        }

        fn disconnect(&mut self) {
            for stream in self.clients.drain(..).filter_map(|s|s.upgrade()) {
                let _ = stream.shutdown(std::net::Shutdown::Both);
            }
        }

        async fn stop(&mut self) {
            self.socket.take();
            self.disconnect();
            while self.jobs.join_next().await.is_some() {}
        }
    }

    impl Drop for Listener {
        fn drop(&mut self) { self.disconnect(); }
    }

    #[derive(Default)]
    struct BankServer {
        listener: Listener,
        endpoint: Option<Arc<nodeoffbank::Endpoint>>,
        config: Option<(Arc<ServerConfig>,String)>,
    }

    impl BankServer {
        async fn update(&mut self, control: &mut nodeoffbank::Control, profile: nodeoffbank::tls::Profile,
            config: Option<(Arc<ServerConfig>,bool)>, save:bool) -> Result<(),String> {
            let host = profile.authority()?;
            if self.endpoint.as_ref().is_some_and(|ep|ep.identity.offbank_cid!=profile.cid) {
                return Err("请先核对已关联机构".into());
            }
            let profile = Arc::new(profile);
            let next = match &self.endpoint {
                Some(ep) => ep.clone(),
                None => control.endpoint(profile.clone())?,
            };
            let same = next.profile()?.same_business(&profile);
            let pending = if profile.enabled {
                let (tls,trusted) = config.ok_or("缺少服务端身份")?;
                Some((tls,trusted,self.listener.bind(profile.listen).await?))
            } else { None };
            if save {
                let dir = control.base.clone();
                let candidate = profile.clone();
                tokio::task::spawn_blocking(move||candidate.write(&dir)).await.map_err(|_|"保存 HTTPS 设置中断")??;
            }
            if pending.is_none() || !same {
                let keep = if pending.as_ref().is_some_and(|(_,_,s)|s.is_none()) { self.listener.socket.take() } else { None };
                self.listener.stop().await;
                self.listener.socket = keep;
                self.config = None;
                nodeoffbank::tls::listening(None);
                if let Some(old) = self.endpoint.clone() {
                    tokio::task::spawn_blocking(move||old.pause()).await.map_err(|_|"停止资金服务中断")??;
                }
            }
            next.replace_profile(profile)?;
            if let Some((tls,trusted,socket)) = pending {
                if let Some(socket) = socket { self.listener.socket = Some(socket); }
                self.config = Some((tls,host));
                control.activate(&next,trusted)?;
                nodeoffbank::tls::listening(Some(&next));
            }
            self.endpoint = Some(next);
            Ok(())
        }
    }

    pub(crate) async fn run(mut control:nodeoffbank::Control,
        sign:impl Fn(Vec<u8>)->Option<(Vec<u8>,Vec<u8>)> + Send + Sync + 'static)->Result<(),String>{
        use futures::StreamExt;
        let mut server = BankServer::default();
        let dir = control.base.clone();
        // 缺配置、停用或启动失败仍保留控制入口，允许本机关联和重试。
        let initial = tokio::task::spawn_blocking(move|| -> Result<_,String> {
            let Some(mut profile) = nodeoffbank::tls::Profile::load(&dir)?.filter(|p|p.enabled) else {
                return Ok(None);
            };
            let config = profile.prepare()?;
            Ok(Some((profile,config)))
        }).await.map_err(|_|"网络身份加载中断")?;
        let result = match initial {
            Ok(Some((p,c))) => server.update(&mut control,p,Some(c),false).await,
            Ok(None) => Ok(()),
            Err(e) => Err(e),
        };
        control.finish_startup();
        if let Err(e)=result {log::warn!("清算行 HTTPS 启动失败：{e}");}
        let sign=Arc::new(sign);
        loop {
            let listener=&mut server.listener;
            while listener.jobs.try_join_next().is_some() {}
            tokio::select! {
                biased;
                change = control.changes.next() => {
                    let Some(change) = change else {return Ok(())};
                    let result=server.update(&mut control,change.profile,change.config,true).await;
                    let _ = change.reply.send(result);
                }
                _ = listener.jobs.join_next(), if listener.jobs.len()>=64 => {}
                incoming = async {
                    match listener.socket.as_ref() {
                        Some(socket)=>socket.accept().await.map(|(s,_)|s),
                        None=>std::future::pending().await,
                    }
                }, if listener.jobs.len()<64 => {
                    let stream=incoming.map_err(|_|"银行连接中断")?.into_std().map_err(|_|"银行连接不可用")?;
                    stream.set_nonblocking(false).map_err(|_|"银行连接不可用")?;
                    let guard=Arc::new(stream.try_clone().map_err(|_|"银行连接不可用")?);
                    listener.clients.retain(|v|v.strong_count()>0);
                    listener.clients.push(Arc::downgrade(&guard));
                    let (tls,host)=server.config.clone().ok_or("缺少服务端证书")?;
                    let endpoint=server.endpoint.clone().ok_or("缺少机构身份")?;
                    let sign=sign.clone();
                    let handle=tokio::runtime::Handle::current();
                    listener.jobs.spawn_blocking(move||{
                        let _guard=guard;
                        serve(stream,tls,&host,|req,peer| {
                            dispatch(&endpoint.identity,endpoint.funds(),&*sign,req,peer,&handle)
                        });
                    });
                }
            }
        }
    }

    #[test]
    fn offbank_live_start_stop_reload_and_conflict() {
        let _ = rustls::crypto::ring::default_provider().install_default();
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let pair = libp2p_identity::Keypair::generate_ed25519();
        let peer = pair.public().to_peer_id().to_string();
        let dir = std::env::temp_dir().join(format!("offbank-live-{peer}"));
        std::fs::create_dir(&dir).unwrap();
        let dir = dir.canonicalize().unwrap();
        let mut control = nodeoffbank::Control::probe(&dir,[1;32],peer).unwrap();
        let cid = genesis::cid::official_derive::city_registry_cid(b"GZ018").unwrap();
        let occupied = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = occupied.local_addr().unwrap();
        let profile = |enabled| serde_json::from_value::<nodeoffbank::tls::Profile>(json!({
            "cid":cid,"domain":"offbank.example","port":443,"listen":addr,"enabled":enabled,
            "server":{"chain":[],"protected":"fixture"},"client":null,"roots":[]
        })).unwrap();
        let config = || {
            let cert=rcgen::generate_simple_self_signed(vec!["offbank.example".into()]).unwrap();
            Arc::new(ServerConfig::builder().with_no_client_auth().with_single_cert(
                vec![cert.cert.der().clone()],rustls::pki_types::PrivatePkcs8KeyDer::from(cert.key_pair.serialize_der()).into()).unwrap())
        };
        let mut server = BankServer::default();
        let tls = config();
        rt.block_on(async {
            assert!(server.update(&mut control,profile(true),Some((tls.clone(),false)),true).await.is_err());
            assert!(nodeoffbank::tls::Profile::load(&dir).unwrap().is_none());
            drop(occupied);
            for _ in 0..100 {
                server.update(&mut control,profile(true),Some((tls.clone(),false)),true).await.unwrap();
                let original = server.endpoint.clone().unwrap();
                assert!(original.funds().is_none());
                assert!(std::net::TcpListener::bind(addr).is_err());
                server.update(&mut control,profile(true),Some((tls.clone(),false)),true).await.unwrap();
                assert!(Arc::ptr_eq(&original,server.endpoint.as_ref().unwrap()));
                server.update(&mut control,profile(false),None,true).await.unwrap();
                assert!(server.listener.socket.is_none() && server.listener.jobs.is_empty());
                assert!(original.funds().is_none());
                assert!(std::net::TcpListener::bind(addr).is_ok());
            }
            assert!(!nodeoffbank::tls::Profile::load(&dir).unwrap().unwrap().enabled);
            server.update(&mut control,profile(true),Some((tls.clone(),false)),true).await.unwrap();
            assert!(server.update(&mut control,profile(true),None,true).await.is_err());
            assert!(Arc::ptr_eq(&server.config.as_ref().unwrap().0,&tls));
            let replacement = config();
            server.update(&mut control,profile(true),Some((replacement.clone(),false)),true).await.unwrap();
            assert!(Arc::ptr_eq(&server.config.as_ref().unwrap().0,&replacement));
            server.update(&mut control,profile(false),None,true).await.unwrap();
        });
        // 复用同一节点身份，实际穿过控制队列和 HTTPS 监听循环，不连接公网或真实账本。
        let (send, receive) = futures::channel::mpsc::unbounded();
        control.changes = receive;
        let cert = rcgen::generate_simple_self_signed(vec!["127.0.0.1".into()]).unwrap();
        let client = reqwest::Client::builder().no_proxy().https_only(true)
            .add_root_certificate(reqwest::Certificate::from_der(cert.cert.der()).unwrap())
            .timeout(Duration::from_secs(5)).build().unwrap();
        let tls = Arc::new(ServerConfig::builder().with_no_client_auth().with_single_cert(
            vec![cert.cert.der().clone()],rustls::pki_types::PrivatePkcs8KeyDer::from(cert.key_pair.serialize_der()).into()).unwrap());
        rt.block_on(async {
            let worker = tokio::spawn(run(control,move|raw|Some((pair.public().encode_protobuf(),pair.sign(&raw).ok()?))));
            let change = |enabled| {
                let mut p=profile(enabled);
                p.domain="127.0.0.1".into();
                p.port=addr.port();
                let (reply, rx)=std::sync::mpsc::channel();
                send.unbounded_send(nodeoffbank::tls::Change{profile:p,config:enabled.then(||(tls.clone(),false)),reply}).unwrap();
                tokio::task::spawn_blocking(move||rx.recv_timeout(Duration::from_secs(5)).unwrap().unwrap())
            };
            for _ in 0..2 {
                change(true).await.unwrap();
                let res=client.post(format!("https://{addr}/offbank/identity"))
                    .json(&json!({"challenge":"11".repeat(32)})).send().await.unwrap();
                assert_eq!(res.status(),200);
                assert!(!res.headers().contains_key("set-cookie"));
                let body:Value=res.json().await.unwrap();
                assert_eq!(body["identity"]["offbankCid"],cid);
                let request=client.post(format!("https://{addr}/session")).json(&json!({})).send().await.unwrap();
                assert_eq!(request.status(),401);
                let stale=tokio::net::TcpStream::connect(addr).await.unwrap();
                change(false).await.unwrap();
                assert!(tokio::net::TcpStream::connect(addr).await.is_err());
                drop(stale);
            }
            drop(send);
            worker.await.unwrap().unwrap();
        });
        std::fs::remove_file(dir.join("offbank-https.json")).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn offbank_probe_only_denies_every_financial_route() {
        let rt=tokio::runtime::Builder::new_current_thread().build().unwrap();
        let id=nodeoffbank::health::Identity {
            genesis_hash:"11".repeat(32),offbank_cid:"fixture".into(),peer_id:"fixture".into()
        };
        let deny=|path:&str,body:Value| {
            let request=Request {path:path.into(),host:"offbank.example".into(),body,token:None,flow:None};
            assert!(dispatch(&id,None,|_|panic!("不得调用节点签名器"),request,None,rt.handle()).is_none());
        };
        for path in ["/session","/offbank/batch","/offbank/batch/lookup"] {deny(path,json!({}));}
        for method in ["queryBalance","queryAccount","queryFeeRate","challenge","prepareWithdraw",
            "prepareClose","pay","authorize","cancel","charge","receipt"] {
            deny("/",json!({"jsonrpc":"2.0","method":format!("offbank_{method}"),"params":[],"id":1}));
        }
        for method in ["system_properties","system_localPeerId"] {
            deny("/",json!({"jsonrpc":"2.0","method":method,"params":[],"id":1}));
        }
        for extra in ["Cookie: x=y\r\n","Authorization: Bearer fixture\r\n"] {
            let raw=format!("POST /offbank/identity HTTP/1.1\r\nHost: offbank.example\r\nContent-Type: application/json\r\nContent-Length: 2\r\n{extra}\r\n{{}}");
            assert!(read_request(&mut raw.as_bytes(),"offbank.example:9443").is_err());
        }
    }

    #[test]
    fn offbank_https_probe_without_ledger_or_client_identity() {
        let _=rustls::crypto::ring::default_provider().install_default();
        let cert=rcgen::generate_simple_self_signed(vec!["127.0.0.1".into()]).unwrap();
        let tls=Arc::new(ServerConfig::builder().with_no_client_auth().with_single_cert(
            vec![cert.cert.der().clone()],rustls::pki_types::PrivatePkcs8KeyDer::from(cert.key_pair.serialize_der()).into()).unwrap());
        let listener=std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let host=listener.local_addr().unwrap().to_string();
        let pair=libp2p_identity::Keypair::generate_ed25519();
        let id=nodeoffbank::health::Identity {
            genesis_hash:"22".repeat(32),offbank_cid:"fixture".into(),peer_id:pair.public().to_peer_id().to_string()
        };
        let expected=serde_json::to_value(&id).unwrap();
        let expected_host=host.clone();
        let worker=std::thread::spawn(move||{
            let rt=tokio::runtime::Builder::new_current_thread().build().unwrap();
            let (stream,_)=listener.accept().unwrap();
            serve(stream,tls,&expected_host,|req,peer|dispatch(&id,None,|raw|Some((pair.public().encode_protobuf(),
                pair.sign(&raw).unwrap())),req,peer,rt.handle())).unwrap();
        });
        let client=reqwest::blocking::Client::builder().no_proxy().https_only(true)
            .timeout(Duration::from_secs(6)).add_root_certificate(reqwest::Certificate::from_der(cert.cert.der()).unwrap())
            .build().unwrap();
        let reply=client.post(format!("https://{host}/offbank/identity"))
            .json(&json!({"challenge":"11".repeat(32)})).send().unwrap();
        assert_eq!(reply.status(),200);
        assert!(!reply.headers().contains_key("set-cookie"));
        let body:Value=reply.json().unwrap();
        assert_eq!(body["identity"],expected);
        assert_eq!(body["signature"].as_str().unwrap().len(),128);
        worker.join().unwrap();
    }

    #[test]
    fn offbank_root_get_only_checks_reachability() {
        let read = |line:&str, host:&str, headers:&str| {
            let raw=format!("{line} HTTP/1.1\r\nHost: {host}\r\n{headers}\r\n");
            read_request(&mut raw.as_bytes(),"offbank.example")
        };
        assert!(matches!(read("GET /","offbank.example:443",""),Ok(None)));
        assert!(matches!(read("GET /","offbank.example","Content-Length: 0\r\n"),Ok(None)));
        assert!(matches!(read("GET /","other.example",""),Err(HttpError::BadRequest)));
        assert!(matches!(read("GET /","offbank.example","Content-Length: 1\r\n"),Err(HttpError::BadRequest)));
        assert!(matches!(read("GET /","offbank.example","Host: other.example\r\n"),Err(HttpError::BadRequest)));
        assert!(matches!(read("GET /","offbank.example","Transfer-Encoding: chunked\r\n"),Err(HttpError::BadRequest)));
        assert!(matches!(read("GET /missing","offbank.example",""),Err(HttpError::NotFound)));
        assert!(matches!(read("PUT /","offbank.example",""),Err(HttpError::Method("GET, POST"))));
        assert!(matches!(read("GET /session","offbank.example",""),Err(HttpError::Method("POST"))));
        assert!(matches!(read("POST /","offbank.example",""),Err(HttpError::BadRequest)));
    }

    #[test]
    fn offbank_https_default_port() {
        assert_eq!(offbank_host("offbank.example"), offbank_host("offbank.example:443"));
        assert_ne!(offbank_host("offbank.example:8443"), offbank_host("offbank.example:443"));
        assert_ne!(offbank_host("offbank.example:8443:443"), offbank_host("offbank.example:8443"));
        assert_ne!(offbank_host("other.example"), offbank_host("offbank.example:443"));
        for (host, origin, accepted) in [
            ("offbank.example", "offbank.example:443", true),
            ("offbank.example:443", "offbank.example", true),
            ("offbank.example:8443", "offbank.example", false),
            ("offbank.example", "other.example:443", false),
        ] {
            let raw = format!("POST / HTTP/1.1\r\nHost: {host}\r\nOrigin: https://{origin}\r\nContent-Type: application/json\r\nContent-Length: 2\r\n\r\n{{}}");
            assert_eq!(matches!(read_request(&mut raw.as_bytes(),host),Ok(Some(_))), accepted);
        }
    }

    #[test]
    fn offbank_http_rejects_ambiguous_framing_and_untrusted_origins() {
        let request=|extra:&str|{
            let raw=format!("POST /session HTTP/1.1\r\nHost: offbank.example:9443\r\nContent-Type: application/json\r\nContent-Length: 2\r\n{extra}\r\n{{}}");
            read_request(&mut raw.as_bytes(),"offbank.example:9443").ok().flatten()
        };
        assert!(request("").is_some());
        for path in ["/offbank/batch","/offbank/batch/lookup","/offbank/batch?override=1","/offbank/other"] {
            let raw=format!("POST {path} HTTP/1.1\r\nHost: offbank.example:9443\r\nContent-Type: application/json\r\nContent-Length: 2\r\n\r\n{{}}");
            assert_eq!(read_request(&mut raw.as_bytes(),"offbank.example:9443").ok().flatten().is_some(), matches!(path,"/offbank/batch"|"/offbank/batch/lookup"));
        }
        for extra in ["Content-Length: 2\r\n","Transfer-Encoding: chunked\r\n","Origin: https://other.example\r\n","Authorization: Basic abc\r\n","Host: bad\r\n"]{
            assert!(request(extra).is_none());
        }
    }

    #[test]
    fn offbank_login_envelope_preserves_system_and_deadline() {
        use base64::Engine;
        let fixture:Value=serde_json::from_str(include_str!("../../runtime/genesis/gold/domain.json")).unwrap();
        let row=&fixture["offbank_login"];
        let body=nodeon::qr::login_request_body(row["system"].as_str().unwrap(),row["wallet"].as_str().unwrap()).unwrap();
        let end=row["expires_at_ms"].as_i64().unwrap()/1000;
        let qr=json!(nodeon::qr::SignRequestEnvelope::new(row["login_id"].as_str().unwrap().into(),end-600,end,body));
        assert_eq!(qr["k"],1);
        assert_eq!(qr["b"]["a"],1);
        assert_eq!(qr["e"],end);
        assert_eq!(qr["i"],row["login_id"]);
        assert_eq!(base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(qr["b"]["d"].as_str().unwrap()).unwrap(),row["system"].as_str().unwrap().as_bytes());
    }

    #[test]
    fn offbank_tls_only_exposes_authenticated_peer_and_private_cookie() {
        let _ = rustls::crypto::ring::default_provider().install_default();
        let server = rcgen::generate_simple_self_signed(vec!["127.0.0.1".into()]).unwrap();
        let client = rcgen::generate_simple_self_signed(vec!["client.invalid".into()]).unwrap();
        let mut roots=rustls::RootCertStore::empty();
        roots.add(client.cert.der().clone()).unwrap();
        let verifier=rustls::server::WebPkiClientVerifier::builder(roots.into())
            .allow_unauthenticated().build().unwrap();
        let tls=Arc::new(ServerConfig::builder().with_client_cert_verifier(verifier)
            .with_single_cert(vec![server.cert.der().clone()],
                rustls::pki_types::PrivatePkcs8KeyDer::from(server.key_pair.serialize_der()).into()).unwrap());
        let listener=std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let origin=format!("https://{}",listener.local_addr().unwrap());
        let expected=client.cert.der().clone();
        let expected_host=listener.local_addr().unwrap().to_string();
        let worker=std::thread::spawn(move||{
            for authenticated in [false,true] {
                let (stream,_)=listener.accept().unwrap();
                serve(stream,tls.clone(),&expected_host,|req,peer|{
                    if authenticated {
                        assert_eq!(peer,Some(expected.as_ref()));
                        assert_eq!(req.path,"/");
                        assert_eq!(req.body["method"],"offbank_receipt");
                    } else {
                        assert!(peer.is_none());
                        assert_eq!(req.path,"/session");
                        assert_eq!(req.flow.as_deref(),Some("isolation"));
                    }
                    Some((json!({"ok":true}),None))
                }).unwrap();
            }
        });
        for authenticated in [false,true] {
            let mut builder=reqwest::blocking::Client::builder().no_proxy().https_only(true)
                .timeout(Duration::from_secs(6)).add_root_certificate(reqwest::Certificate::from_der(server.cert.der()).unwrap());
            if authenticated {
                use base64::Engine;
                let pem=format!("-----BEGIN CERTIFICATE-----\n{}\n-----END CERTIFICATE-----\n-----BEGIN PRIVATE KEY-----\n{}\n-----END PRIVATE KEY-----\n",
                    base64::engine::general_purpose::STANDARD.encode(client.cert.der()),
                    base64::engine::general_purpose::STANDARD.encode(client.key_pair.serialize_der()));
                builder=builder.identity(reqwest::Identity::from_pem(pem.as_bytes()).unwrap());
            }
            let transport=builder.build().unwrap();
            let reply=if authenticated {
                transport.post(&origin).json(&json!({"method":"offbank_receipt"}))
            } else {
                transport.post(format!("{origin}/session")).header("cookie","__Host-offbank-flow=isolation").json(&json!({}))
            }.send().unwrap();
            assert_eq!(reply.status(),200);
        }
        worker.join().unwrap();
    }
}
