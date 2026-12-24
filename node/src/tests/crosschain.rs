//! 三个真实Wasm节点客户端与RocksDB归档，经现有RPC模块运行完整转发器；不连接现网。 / Three real Wasm node clients and RocksDB archives, and the complete repeater is run by the existing RPC module; do not connect to the current network.
use super::*;
use codec::{Decode, DecodeAll};
use exchange::chain::testing;
use exchange::transaction as tx;
use exchange::transfer::delivery as relay;
use runtime::crosschain::{self as x, proof::data};
use sc_client_api::{Finalizer, StorageProvider};
use sp_api::ProvideRuntimeApi;
use sp_consensus_grandpa::GrandpaApi;
use sp_runtime::traits::Header as _;
use std::{cell::RefCell, rc::Rc};

// 只在显式闭环测试中选择公开钱包账户；普通回归沿用Alice。 / Select public wallet accounts only for explicit cold-loop runs; normal tests retain Alice.
fn cold_account() -> sp_runtime::AccountId32 {
    let Ok(root) = std::env::var("CITIZENCHAIN_COLD_TEST_DIR") else {
        return Sr25519Keyring::Alice.to_account_id();
    };
    let accounts: serde_json::Value = serde_json::from_slice(
        &std::fs::read(std::path::Path::new(&root).join("accounts.json")).unwrap(),
    )
    .unwrap();
    let algorithm = std::env::var("CITIZENCHAIN_COLD_ALGORITHM").unwrap();
    sp_runtime::AccountId32::new(
        hex::decode(
            accounts[algorithm]
                .as_str()
                .unwrap()
                .trim_start_matches("0x"),
        )
        .unwrap()
        .try_into()
        .unwrap(),
    )
}
// 原生TLS转发到真实隔离链；不模拟成功、不关闭证书验证、不连接现网。 / Native TLS forwards to real isolated chains without fabricated success or disabled certificate checks.
type ColdRpc = (
    String,
    serde_json::Value,
    tokio::sync::oneshot::Sender<Result<serde_json::Value, String>>,
);
struct ColdGateway {
    receiver: std::sync::mpsc::Receiver<ColdRpc>,
    task: tokio::task::JoinHandle<()>,
    root: std::path::PathBuf,
}
impl ColdGateway {
    fn new(rt: &tokio::runtime::Runtime) -> Option<Self> {
        let root = std::path::PathBuf::from(std::env::var_os("CITIZENCHAIN_COLD_TEST_DIR")?);
        assert!(root.is_absolute() && root.is_dir());
        let port = nodedesktop::rpc::current_rpc_port();
        assert_ne!(port, 9944, "不得占用现网端口");
        nodedesktop::tls::prepare_desktop_rpc_tls().unwrap();
        let (sender, receiver) = std::sync::mpsc::channel::<ColdRpc>();
        let mut module = RpcModule::new(());
        for method in [
            "state_getRuntimeVersion",
            "chain_getBlockHash",
            "system_accountNextIndex",
            "chain_getFinalizedHead",
            "state_getStorage",
            "state_getMetadata",
            "state_call",
            "chain_getHeader",
            "author_submitExtrinsic",
        ] {
            let sender = sender.clone();
            module
                .register_async_method(method, move |params, _, _| {
                    let sender = sender.clone();
                    async move {
                        let params = params.parse::<serde_json::Value>()?;
                        let (tx, rx) = tokio::sync::oneshot::channel();
                        sender.send((method.to_string(), params, tx)).map_err(|e| {
                            jsonrpsee::types::ErrorObjectOwned::owned(
                                -32000,
                                e.to_string(),
                                None::<()>,
                            )
                        })?;
                        rx.await
                            .map_err(|e| {
                                jsonrpsee::types::ErrorObjectOwned::owned(
                                    -32000,
                                    e.to_string(),
                                    None::<()>,
                                )
                            })?
                            .map_err(|e| {
                                jsonrpsee::types::ErrorObjectOwned::owned(-32000, e, None::<()>)
                            })
                    }
                })
                .unwrap();
        }
        let tls = nodedesktop::tls::desktop_rpc_tls().unwrap();
        let task = rt.spawn(async move {
            tls.run(vec![endpoint(([127, 0, 0, 1], port).into())], module)
                .await
                .unwrap();
        });
        std::thread::sleep(Duration::from_millis(100));
        Some(Self {
            receiver,
            task,
            root,
        })
    }
    fn submit(
        &self,
        chains: &Rc<RefCell<Vec<Chain>>>,
        handle: &tokio::runtime::Handle,
        index: usize,
        request: &tx::Prepared,
    ) -> Result<serde_json::Value, String> {
        let request = request.clone();
        let root = self.root.clone();
        let thread = std::thread::spawn(move || -> Result<String, String> {
            // 与exchange_cold_request相同，先通过原业务预检查，不能绕过TLS或状态核对。 / Run the real business precheck before QR creation, as exchange_cold_request does.
            exchange::transaction::validate_request(
                &nodedesktop::rpc::local_rpc_http_url()?,
                &request,
            )?;
            let call = hex::decode(&request.call_hex[2..]).unwrap();
            let account = format!("{:#x}", request.account);
            let wire = nodeclient::signing::build_sign_request_from_call_data(
                &account,
                request.account.as_bytes(),
                &call,
            )?;
            let json: serde_json::Value = serde_json::from_str(&wire.request_json).unwrap();
            assert_eq!(
                json["b"]["d"],
                nodeclient::signing::payload_b64(&hex::decode(&request.payload_hex[2..]).unwrap())
            );
            assert_eq!(wire.sign_nonce, request.nonce);
            std::fs::write(
                root.join(format!("{}.session.json", wire.request_id)),
                serde_json::to_vec(&wire).unwrap(),
            )
            .unwrap();
            std::fs::write(
                root.join(format!("{}.prepared.json", wire.request_id)),
                serde_json::to_vec(&request).unwrap(),
            )
            .unwrap();
            let input = root.join(format!("{}.request.json", wire.request_id));
            let partial = input.with_extension("partial");
            std::fs::write(&partial, &wire.request_json).unwrap();
            std::fs::rename(partial, input).unwrap();
            let output = root.join(format!("{}.response.json", wire.request_id));
            let deadline = std::time::Instant::now() + Duration::from_secs(90);
            while !output.is_file() {
                let error = root.join(format!("{}.error", wire.request_id));
                assert!(
                    !error.exists(),
                    "钱包拒绝真实请求：{}",
                    std::fs::read_to_string(error).unwrap_or_default()
                );
                assert!(std::time::Instant::now() < deadline, "钱包响应超时");
                std::thread::sleep(Duration::from_millis(30));
            }
            let response = std::fs::read_to_string(output).unwrap();
            // 和exchange_submit_cold一样，在响应返回后再次检查当前链状态。 / Recheck current chain state after the response, as exchange_submit_cold does.
            exchange::transaction::validate_request(
                &nodedesktop::rpc::local_rpc_http_url()?,
                &request,
            )?;
            let parsed: nodeclient::signing::QrSignResponse =
                serde_json::from_str(&response).unwrap();
            let mut signature =
                hex::decode(parsed.body.signature.trim_start_matches("0x")).unwrap();
            signature[0] ^= 1;
            let mut bad: serde_json::Value = serde_json::from_str(&response).unwrap();
            let forged = nodeclient::signing::build_sign_request_from_call_data(
                &account,
                request.account.as_bytes(),
                &call,
            )?;
            bad["i"] = serde_json::json!(forged.request_id);
            bad["b"]["s"] = serde_json::json!(nodeclient::signing::payload_b64(&signature));
            assert!(nodeclient::signing::verify_and_submit(
                &forged.request_id,
                &account,
                &forged.expected_payload_hash,
                &call,
                forged.sign_nonce,
                forged.sign_block_number,
                &bad.to_string()
            )
            .is_err());
            let amount_offset = if call[0] == 29 {
                9
            } else if call[1] == 2 {
                98
            } else {
                66
            };
            let recipient_offset = if call[0] == 29 {
                41
            } else if call[1] == 2 {
                66
            } else {
                34
            };
            for offset in [amount_offset, recipient_offset] {
                let mut changed = call.clone();
                changed[offset] ^= 1;
                let forged = nodeclient::signing::build_sign_request_from_call_data(
                    &account,
                    request.account.as_bytes(),
                    &changed,
                )?;
                let mut bad: serde_json::Value = serde_json::from_str(&response).unwrap();
                bad["i"] = serde_json::json!(forged.request_id);
                assert!(
                    nodeclient::signing::verify_and_submit(
                        &forged.request_id,
                        &account,
                        &forged.expected_payload_hash,
                        &changed,
                        forged.sign_nonce,
                        forged.sign_block_number,
                        &bad.to_string()
                    )
                    .is_err(),
                    "篡改签入字段不能通过节点验签"
                );
            }

            assert!(nodeclient::signing::verify_and_submit(
                "wrong-request",
                &account,
                &wire.expected_payload_hash,
                &call,
                wire.sign_nonce,
                wire.sign_block_number,
                &response
            )
            .is_err());
            let result = nodeclient::signing::verify_and_submit(
                &wire.request_id,
                &account,
                &wire.expected_payload_hash,
                &call,
                wire.sign_nonce,
                wire.sign_block_number,
                &response,
            );
            assert!(nodeclient::signing::verify_and_submit(
                &wire.request_id,
                &account,
                &wire.expected_payload_hash,
                &call,
                wire.sign_nonce,
                wire.sign_block_number,
                &response
            )
            .is_err());
            result.map(|v| v.tx_hash)
        });
        while !thread.is_finished() {
            match self.receiver.recv_timeout(Duration::from_millis(30)) {
                Ok((method, params, reply)) => {
                    let result = chains.borrow_mut()[index].rpc(handle, &method, params);
                    let _ = reply.send(result);
                }
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                Err(e) => panic!("冷签TLS通道关闭：{e}"),
            }
        }
        thread.join().expect("冷签线程异常").map(|hash|serde_json::json!({"txHash":hash,"finalizedNumber":chains.borrow()[index].finalized_number()}))
    }
}
impl Drop for ColdGateway {
    fn drop(&mut self) {
        self.task.abort();
    }
}

struct Chain {
    config: Configuration,
    partial: Option<Service>,
    module: Option<RpcModule<()>>,
    seed: u32,
    importer: Option<Box<dyn BlockImport<Block, Error = sp_consensus::Error>>>,
    identity: nodeguard::guard::testing::TestGenesisIdentity,
    genesis: Result<Arc<nodeguard::guard::PreparedGenesis>, String>,
}
impl Chain {
    fn new(handle: tokio::runtime::Handle, seed: u32, country: [u8; 2]) -> Self {
        Self::with_config(test_config(&format!("crosschain-{seed}"), handle), seed, country, true)
    }
    fn with_config(mut config: Configuration, seed: u32, country: [u8; 2], national_chain: bool) -> Self {
        let mut storage = config
            .chain_spec
            .as_storage_builder()
            .build_storage()
            .unwrap();
        // 为公开测试账户复制原余额夹具；只影响本测试生成的隔离创世。 / Fund public test accounts in isolated genesis only.
        if std::env::var_os("CITIZENCHAIN_COLD_TEST_DIR").is_some() {
            type Info = frame_system::AccountInfo<
                u32,
                <runtime::Runtime as frame_system::Config>::AccountData,
            >;
            let source = frame_system::Account::<runtime::Runtime>::hashed_key_for(
                Sr25519Keyring::Alice.to_account_id(),
            );
            let info = Info::decode_all(&mut &storage.top[&source][..]).unwrap();
            storage.top.insert(
                frame_system::Account::<runtime::Runtime>::hashed_key_for(cold_account()),
                info.encode(),
            );
            // 复用Runtime跨链库公开的存储键接口，定位余额模块的总发行量。 / Locate balance total issuance through the Runtime cross-chain library’s public storage-key interface.
            let key = x::proof::storage_key(b"Balances", b"TotalIssuance");
            let issuance = u128::decode_all(&mut &storage.top[key.as_slice()][..]).unwrap();
            storage
                .top
                .insert(key, (issuance + info.data.free).encode());
        }
        // 同一国家制度夹具只替换公开互通描述和测试权威；本国制度Fork适配属于U1。 / The same national system fixtures only replace the public interoperability description and test authority; the domestic system Fork adaptation belongs to U1.
        storage.top.insert(
            x::proof::storage_key(b"CrossChain", b"LocalDescriptor"),
            x::Descriptor {
                version: 1,
                country,
                decimals: 2,
            }
            .encode(),
        );
        let authorities = data::authorities_from(seed, 1);
        if national_chain {
            register_test_grandpa_authority(&mut storage, &authorities[0].0);
        }
        storage.top.insert(
            x::proof::storage_key(b"Grandpa", b"Authorities"),
            authorities.to_vec().encode(),
        );
        let code = core::str::from_utf8(&country).unwrap();
        let id = format!("citizenchain-{}", code.to_ascii_lowercase());
        let metadata = x::registration_metadata(
            &format!("CitizenChain{code}"),
            &id,
            "Live",
            &id,
            country,
            1,
            "TEST",
            2,
            x::TRANSACTION_ALGORITHMS,
            x::FINALITY_ALGORITHMS,
        );
        storage.top.insert(
            x::proof::storage_key(b"CrossChain", b"LocalRegistrationHash"),
            metadata.encode(),
        );
        storage
            .top
            .insert(b"cc58/test-registration-enabled".to_vec(), vec![1]);
        config.chain_spec.set_storage(storage);
        let identity = nodeguard::guard::testing::TestGenesisIdentity::from_chain_spec(
            config.chain_spec.as_ref(),
        )
        .unwrap();
        let genesis = nodeguard::guard::testing::TestGenesisIdentity::genesis_state(
            config.chain_spec.as_ref(),
        );
        let partial = crate::service::testing::new_partial_for_test(&config).unwrap();
        let mut module = native(&partial);
        module.extensions_mut().insert(sc_rpc_api::DenyUnsafe::Yes);
        let importer: Option<Box<dyn BlockImport<Block, Error = sp_consensus::Error>>> =
            Some(if national_chain {
                Self::importer(&partial, identity, genesis.clone())
            } else {
                // 提交专项复用 PoW 和 GRANDPA 导入；国链状态守卫由完整跨链测试覆盖。
                // Use PoW and GRANDPA imports here; the full relay test covers national state checks.
                Box::new(sc_consensus_pow::PowBlockImport::new(
                    partial.other.0.clone(),
                    partial.client.clone(),
                    nodemining::pow::SimplePow::new(partial.client.clone()),
                    0,
                    partial.select_chain.clone(),
                    |_, ()| async { Ok((sp_timestamp::InherentDataProvider::from_system_time(),)) },
                ))
            });
        println!("隔离链 {:?} 已初始化真实WASM与归档库", country);

        Self {
            config,
            partial: Some(partial),
            module: Some(module),
            seed,
            importer,
            identity,
            genesis,
        }
    }
    fn importer(
        partial: &Service,
        identity: nodeguard::guard::testing::TestGenesisIdentity,
        genesis: Result<Arc<nodeguard::guard::PreparedGenesis>, String>,
    ) -> Box<dyn BlockImport<Block, Error = sp_consensus::Error>> {
        let raw = sc_consensus_pow::PowBlockImport::new(
            partial.other.0.clone(),
            partial.client.clone(),
            nodemining::pow::SimplePow::new(partial.client.clone()),
            0,
            partial.select_chain.clone(),
            |_, ()| async { Ok((sp_timestamp::InherentDataProvider::from_system_time(),)) },
        );
        let guarded = nodeguard::guard::NodeGuard::new_for_test(
            raw,
            partial.client.clone(),
            partial.backend.clone(),
            identity,
            genesis.clone(),
        );
        Box::new(nodeguard::constitution::guard::ConstitutionGuard::new(
            guarded,
            partial.client.clone(),
            partial.backend.clone(),
            genesis,
        ))
    }
    fn id(&self) -> H256 {
        self.partial.as_ref().unwrap().client.info().genesis_hash
    }
    fn read(&self, key: Vec<u8>) -> Option<Vec<u8>> {
        let client = &self.partial.as_ref().unwrap().client;
        client
            .storage(client.info().finalized_hash, &sp_storage::StorageKey(key))
            .unwrap()
            .map(|v| v.0)
    }
    fn balance(&self) -> u128 {
        nodeclient::codec::decode_account(
            &self
                .read(frame_system::Account::<runtime::Runtime>::hashed_key_for(
                    cold_account(),
                ))
                .unwrap(),
        )
        .unwrap()
        .data
        .free
    }
    fn foreign(&self, issuer: H256) -> u128 {
        self.foreign_at(issuer, cold_account())
    }
    fn foreign_at(&self, issuer: H256, account: sp_runtime::AccountId32) -> u128 {
        let Some(encoded) = self.read(x::ForeignAssets::<runtime::Runtime>::hashed_key_for(issuer))
        else {
            return 0;
        };
        let asset = u32::decode_all(&mut &encoded[..]).unwrap();
        // 固定SDK的Assets.Account键及首字段balance，只用于验证真实账本结果。 / Fix the Assets.Account key and the first field balance of the SDK, which is only used to verify the real ledger results.
        let mut key = x::proof::storage_key(b"Assets", b"Account");
        let asset = asset.encode();
        key.extend(sp_crypto_hashing::blake2_128(&asset));
        key.extend(asset);
        let account = account.encode();
        key.extend(sp_crypto_hashing::blake2_128(&account));
        key.extend(account);
        self.read(key)
            .map(|v| u128::decode(&mut &v[..]).unwrap())
            .unwrap_or(0)
    }
    fn reserves(&mut self, handle: &tokio::runtime::Handle, asset: u32) -> (u128, u128) {
        let pair = (
            runtime::configs::ExchangeAsset::Native,
            runtime::configs::ExchangeAsset::WithId(asset),
        );
        let at = self.partial.as_ref().unwrap().client.info().finalized_hash;
        let value = self
            .rpc(
                handle,
                "state_call",
                serde_json::json!([
                    "AssetConversionApi_get_reserves",
                    format!("0x{}", hex::encode(pair.encode())),
                    at
                ]),
            )
            .unwrap();
        Option::<(u128, u128)>::decode_all(
            &mut &hex::decode(value.as_str().unwrap().trim_start_matches("0x")).unwrap()[..],
        )
        .unwrap()
        .expect("真实资金池储备")
    }
    fn events(&self) -> Vec<frame_system::EventRecord<runtime::RuntimeEvent, H256>> {
        Vec::decode_all(
            &mut &self
                .read(x::proof::storage_key(b"System",b"Events"))
                .unwrap()[..],
        )
        .unwrap()
    }
    fn successful_swap(&self) {
        let events = self.events();
        assert!(events.iter().any(|e| matches!(
            &e.event,
            runtime::RuntimeEvent::System(frame_system::Event::ExtrinsicSuccess { .. })
        )));
        assert!(
            !events.iter().any(|e| matches!(
                &e.event,
                runtime::RuntimeEvent::Onchain(onchain::pallet::Event::FeePaid { .. })
            )),
            "兑换不能额外扣转账费"
        );
    }
    fn pending(&self) -> u64 {
        self.read(x::proof::storage_key(b"CrossChain", b"NextNonce"))
            .map(|v| u64::decode_all(&mut &v[..]).unwrap())
            .unwrap_or(0)
    }
    fn finalized_number(&self) -> u32 {
        self.partial
            .as_ref()
            .unwrap()
            .client
            .info()
            .finalized_number
    }
    fn mine(&mut self, handle: &tokio::runtime::Handle, encoded: &str) {
        let partial = self.partial.as_ref().unwrap();
        let xt =
            OpaqueExtrinsic::from_bytes(&hex::decode(encoded.strip_prefix("0x").unwrap()).unwrap())
                .unwrap();
        let parent = partial.client.info().best_hash;
        let api = partial.client.runtime_api();
        let set_id = api.current_set_id(parent).unwrap();
        let authorities = api.grandpa_authorities(parent).unwrap();
        let signer = data::authorities_from(self.seed, 1);
        assert!(
            authorities.contains(&signer[0]),
            "隔离检查点签名公钥未进入父块的 GRANDPA 集合 {set_id}"
        );
        let timestamp = 1_782_950_406_000
            + u64::from(partial.client.info().best_number)
                * genesis::pow_const::POW_TARGET_BLOCK_TIME_MS;
        let block = proposal(&partial.client, parent, vec![xt], timestamp);
        let hash = block.post_hash();
        let header = x::proof::ChainHeader::decode_all(&mut &block.header.encode()[..]).unwrap();
        // post_digests中的PoW seal属于最终头部，证明必须签最终块哈希。 / The PoW seal in post_digests belongs to the final header, which proves that the final block hash must be signed.
        let mut finalized_header = header;
        for digest in &block.post_digests {
            finalized_header.digest_mut().push(digest.clone());
        }
        assert_eq!(finalized_header.hash(), hash);
        let imported = handle
            .block_on(self.importer.as_ref().unwrap().import_block(block))
            .unwrap();
        assert!(matches!(imported, ImportResult::Imported(_)), "{imported:?}");
        // 换届块按父块集合签名，下一块才使用新集合。 / Sign the transition block with the parent set, and switch for its successor.
        let proof = data::justification_from(&finalized_header, self.seed, 1, set_id);
        partial
            .client
            .finalize_block(
                hash,
                Some((x::proof::GRANDPA_ENGINE_ID, proof.into_inner())),
                true,
            )
            .unwrap();
    }
    fn rpc(
        &mut self,
        handle: &tokio::runtime::Handle,
        method: &str,
        params: serde_json::Value,
    ) -> Result<serde_json::Value, String> {
        let body = serde_json::json!({"jsonrpc":"2.0","id":1,"method":method,"params":params});
        let (raw, _) = handle
            .block_on(
                self.module
                    .as_ref()
                    .unwrap()
                    .raw_json_request(&body.to_string(), 1),
            )
            .map_err(|e| e.to_string())?;
        let result: serde_json::Value = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
        if let Some(error) = result.get("error") {
            return Err(error.to_string());
        }
        if method == "author_submitExtrinsic" {
            self.mine(handle, params[0].as_str().ok_or("extrinsic hex")?);
        }
        Ok(result["result"].clone())
    }
    fn restart(&mut self, rt: &tokio::runtime::Runtime) {
        let expected = self.partial.as_ref().unwrap().client.info().finalized_hash;
        drop(self.importer.take());
        drop(self.module.take());
        let old = self.partial.take().unwrap();
        crate::service::testing::stop_partial(old, rt);
        let _entered = rt.enter();
        let partial = crate::service::testing::new_partial_for_test(&self.config).unwrap();
        assert_eq!(partial.client.info().finalized_hash, expected);
        self.importer = Some(Self::importer(
            &partial,
            self.identity,
            self.genesis.clone(),
        ));
        let mut module = native(&partial);
        module.extensions_mut().insert(sc_rpc_api::DenyUnsafe::Yes);
        self.module = Some(module);
        self.partial = Some(partial);
    }
}
impl Drop for Chain {
    fn drop(&mut self) {
        drop(self.importer.take());
        drop(self.module.take());
        drop(self.partial.take());
    }
}
// 已有转账验收完成后，复用上游建池、报价和两种兑换调用核对同钱包账本。 / After transfer checks, reuse upstream pools, quotes and both swaps to verify the same-wallet ledger.
fn cold_swaps(
    chains: &Rc<RefCell<Vec<Chain>>>,
    handle: &tokio::runtime::Handle,
    cold: &ColdGateway,
    issuer: H256,
) {
    use runtime::{configs::ExchangeAsset, pallet_asset_conversion::Call};
    let local = chains.borrow()[0].id();
    let who = H256::from(<[u8; 32]>::from(cold_account()));
    let asset = u32::decode_all(
        &mut &chains.borrow()[0]
            .read(x::ForeignAssets::<runtime::Runtime>::hashed_key_for(issuer))
            .unwrap()[..],
    )
    .unwrap();
    // Alice 提供 2,000 单位流动性并保留 1 单位最低余额。 / Alice supplies 2,000 units of liquidity and keeps the one-unit minimum balance.
    let fund = exchange::transfer::prepare(
        "https://isolated-0",
        who,
        None,
        Some(issuer),
        H256::from(Sr25519Keyring::Alice.public().0),
        2_001,
        None,
    )
    .unwrap();
    let before = chains.borrow()[0].balance();
    cold.submit(chains, handle, 0, &fund).unwrap();
    assert_eq!(chains.borrow()[0].balance(), before - 10);
    for call in [
        Call::create_pool {
            asset1: Box::new(ExchangeAsset::Native),
            asset2: Box::new(ExchangeAsset::WithId(asset)),
        },
        Call::add_liquidity {
            asset1: Box::new(ExchangeAsset::Native),
            asset2: Box::new(ExchangeAsset::WithId(asset)),
            amount1_desired: 100_000,
            amount2_desired: 2000,
            amount1_min: 100_000,
            amount2_min: 2000,
            mint_to: Sr25519Keyring::Alice.to_account_id(),
        },
    ] {
        let value = chains.borrow_mut()[0]
            .rpc(
                handle,
                "system_accountNextIndex",
                serde_json::json!([Sr25519Keyring::Alice.to_account_id()]),
            )
            .unwrap();
        let nonce = value.as_u64().unwrap() as u32;
        let tx = runtime::Transaction::build_signed_extrinsic_local(
            runtime::RuntimeCall::AssetConversion(call),
            local,
            nonce,
            &Sr25519Keyring::Alice.pair(),
        );
        chains.borrow_mut()[0]
            .rpc(
                handle,
                "author_submitExtrinsic",
                serde_json::json!([format!("0x{}", hex::encode(tx.encode()))]),
            )
            .unwrap();
        let events = chains.borrow()[0].events();
        assert!(
            events.iter().any(|record| matches!(
                &record.event,
                runtime::RuntimeEvent::System(frame_system::Event::ExtrinsicSuccess { .. })
            )),
            "隔离资金池初始化交易执行失败：{events:?}"
        );
    }
    assert_eq!(
        chains.borrow_mut()[0].reserves(handle, asset),
        (100_000, 2000)
    );
    let quote =
        exchange::crosschain::quote("https://isolated-0", None, Some(asset), 100_000, false).unwrap();
    assert_eq!(quote.lp_fee_parts, 1000);
    assert_eq!(quote.amount_out, "999");
    let request = exchange::crosschain::prepare(
        "https://isolated-0",
        who,
        None,
        Some(asset),
        100_000,
        999,
        false,
    )
    .unwrap();
    assert_eq!(request.fee, "0");
    let balances = (
        chains.borrow()[0].balance(),
        chains.borrow()[0].foreign(issuer),
    );
    cold.submit(chains, handle, 0, &request).unwrap();
    assert_eq!(
        (
            chains.borrow()[0].balance(),
            chains.borrow()[0].foreign(issuer)
        ),
        (balances.0 - 100_000, balances.1 + 999)
    );
    assert_eq!(
        chains.borrow_mut()[0].reserves(handle, asset),
        (200_000, 1001)
    );
    chains.borrow()[0].successful_swap();
    let quote =
        exchange::crosschain::quote("https://isolated-0", Some(asset), None, 10_000, true).unwrap();
    let input = quote.amount_in.parse::<u128>().unwrap();
    let request = exchange::crosschain::prepare(
        "https://isolated-0",
        who,
        Some(asset),
        None,
        10_000,
        input,
        true,
    )
    .unwrap();
    assert_eq!(request.fee, "0");
    let balances = (
        chains.borrow()[0].balance(),
        chains.borrow()[0].foreign(issuer),
    );
    cold.submit(chains, handle, 0, &request).unwrap();
    assert_eq!(
        (
            chains.borrow()[0].balance(),
            chains.borrow()[0].foreign(issuer)
        ),
        (balances.0 + 10_000, balances.1 - input)
    );
    assert_eq!(
        chains.borrow_mut()[0].reserves(handle, asset),
        (190_000, 1001 + input)
    );
    chains.borrow()[0].successful_swap();
    // 无法满足的最低到账必须失败，不能留下部分扣款或资金池变化。 / An unsatisfied minimum output must fail without partial balance or reserve changes.
    let balances = (
        chains.borrow()[0].balance(),
        chains.borrow()[0].foreign(issuer),
    );
    let reserves = chains.borrow_mut()[0].reserves(handle, asset);
    let request = exchange::crosschain::prepare(
        "https://isolated-0",
        who,
        None,
        Some(asset),
        1000,
        u128::MAX,
        false,
    )
    .unwrap();
    if cold.submit(chains, handle, 0, &request).is_ok() {
        assert!(chains.borrow()[0].events().iter().any(|e| matches!(
            &e.event,
            runtime::RuntimeEvent::System(frame_system::Event::ExtrinsicFailed { .. })
        )));
    }
    assert_eq!(
        (
            chains.borrow()[0].balance(),
            chains.borrow()[0].foreign(issuer)
        ),
        balances
    );
    assert_eq!(chains.borrow_mut()[0].reserves(handle, asset), reserves);
    println!("冷签两种兑换及失败回滚通过：LP费0.1%，无额外转账费");
}

#[test]
fn safe_rpc_submission_checks_pool_and_finalized_events() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let handle = rt.handle().clone();
    let chain = Rc::new(RefCell::new({
        let _entered = rt.enter();
        // 创世存储用原生夹具快速准备，入池和入块仍执行实际 Wasm。
        // Prepare genesis storage natively; pool validation and block execution still use Wasm.
        use sp_runtime::BuildStorage;
        let wasm = runtime::WASM_BINARY.unwrap();
        let spec = crate::chain::ChainSpec::builder(wasm, crate::chain::Extensions::default())
            .with_name("Safe RPC acceptance")
            .with_id("ethereum-rpc-acceptance")
            .with_chain_type(ChainType::Development)
            .build();
        let mut config = test_config_with_spec(
            "safe-rpc", handle.clone(), rpc_test_directory("safe-rpc"), Box::new(spec),
        );
        let mut genesis = runtime::RuntimeGenesisConfig::default();
        genesis.balances.balances = vec![(Sr25519Keyring::Alice.to_account_id(), 1_000_000_000_000)];
        let mut storage = genesis.build_storage().unwrap();
        storage.top.insert(
            sp_storage::well_known_keys::CODE.to_vec(),
            wasm.to_vec(),
        );
        config.chain_spec.set_storage(storage);
        Chain::with_config(config, 39, *b"AA", false)
    }));
    let mut chain_ref = chain.borrow_mut();
    let refused = chain_ref.rpc(&handle, "system_dryRun", serde_json::json!(["0x"]));
    assert!(refused.unwrap_err().contains("-32601"), "隔离节点必须禁用对外模拟 RPC");

    let client = &chain_ref.partial.as_ref().unwrap().client;
    let genesis = chain_ref.id();
    let xt = native_remark(client, 0);
    let bytes = format!("0x{}", hex::encode(xt.encode()));
    let expected_hash = tx::signed_hash(&bytes).unwrap();
    assert_eq!(
        chain_ref.rpc(&handle, "author_submitExtrinsic", serde_json::json!([bytes])).unwrap(),
        serde_json::json!(expected_hash),
    );
    assert!(chain_ref.events().iter().any(|record| matches!(
        &record.event,
        runtime::RuntimeEvent::System(frame_system::Event::ExtrinsicSuccess { .. })
    )));
    let stale_bytes = blockchain_harness::alice_system_remark_extrinsic_hex(
        &format!("{genesis:?}"),
        0,
        runtime::VERSION.spec_version,
        runtime::VERSION.transaction_version,
        b"old nonce",
    ).unwrap();
    let stale = chain_ref.rpc(&handle, "author_submitExtrinsic", serde_json::json!([stale_bytes])).unwrap_err();
    assert!(stale.contains("1010") && stale.contains("Transaction is outdated"), "{stale}");
    assert_eq!(chain_ref.finalized_number(), 1);
    let block = chain_ref.rpc(&handle, "chain_getBlockHash", serde_json::json!([1])).unwrap();
    let body = chain_ref.rpc(&handle, "chain_getBlock", serde_json::json!([block])).unwrap();
    assert!(body["block"]["extrinsics"].as_array().unwrap().iter().any(|raw|
        tx::signed_hash(raw.as_str().unwrap()).as_deref() == Ok(expected_hash.as_str())
    ));
    drop(chain_ref);

    let node = chain.clone();
    let clock = handle.clone();
    testing::with_rpc(
        move |url, method, params| {
            assert_eq!(url, "https://isolated-0");
            node.borrow_mut().rpc(&clock, method, params)
        },
        || {
            use runtime::{configs::ExchangeAsset, pallet_asset_conversion::Call};
            let account = H256::from(Sr25519Keyring::Alice.public().0);
            let request = tx::prepare_call(
                "https://isolated-0",
                account,
                runtime::RuntimeCall::AssetConversion(Call::swap_exact_tokens_for_tokens {
                    path: vec![Box::new(ExchangeAsset::Native), Box::new(ExchangeAsset::WithId(7))],
                    amount_in: 1_000,
                    amount_out_min: 1,
                    send_to: Sr25519Keyring::Alice.to_account_id(),
                    keep_alive: true,
                }),
            ).unwrap();
            assert_eq!(request.genesis, genesis);
            let material = runtime::Transaction::build_signing_material(
                &hex::decode(&request.call_hex[2..]).unwrap(),
                request.genesis.as_fixed_bytes(),
                request.nonce,
                request.spec_version,
                request.transaction_version,
            ).unwrap();
            let signature = runtime::Transaction::sign_material_with_pair(&material, &Sr25519Keyring::Alice.pair());
            let bad = format!("0x{}", "00".repeat(64));
            assert!(tx::submit_signed("https://isolated-0", &request, &bad).unwrap_err().contains("signature rejected"));
            assert_eq!(chain.borrow().finalized_number(), 1);

            // 不存在交易池的兑换应由 Runtime 记失败事件，提交器按最终结果返回失败。 / A swap with no liquidity pool must fail on-chain.
            let error = tx::submit_signed("https://isolated-0", &request, &format!("0x{}", hex::encode(signature.0))).unwrap_err();
            assert!(error.contains("已最终确认但执行失败"), "{error}");
            assert_eq!(chain.borrow().finalized_number(), 2);
        },
    );
    let root = chain.borrow().config.base_path.path().to_path_buf();
    drop(chain);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn three_wasm_chains_relay_user_transfers_sender_fees_and_restart() {
    assert!(runtime::WASM_BINARY.is_some(), "U7验收必须嵌入本次源码WASM");
    let marker = b"cc58/test-registration-enabled";
    assert_eq!(
        runtime::WASM_BINARY
            .unwrap()
            .windows(marker.len())
            .any(|part| part == marker),
        std::env::var("CITIZENCHAIN_CROSSCHAIN_TEST_FIXTURE").as_deref() == Ok("1"),
        "准入测试模式必须与实际嵌入的WASM特性一致"
    );
    let rt = tokio::runtime::Runtime::new().unwrap();
    let handle = rt.handle().clone();
    let chains = Rc::new(RefCell::new({
        let _enter = rt.enter();
        vec![
            Chain::new(handle.clone(), 31, *b"AA"),
            Chain::new(handle.clone(), 32, *b"BB"),
        ]
    }));
    let cold = ColdGateway::new(&rt);
    let refused = chains.borrow_mut()[0].rpc(&handle, "system_dryRun", serde_json::json!(["0x"]));
    assert!(refused.unwrap_err().contains("-32601"), "隔离节点必须禁用对外模拟 RPC");
    let roots = Rc::new(RefCell::new(Vec::new()));
    let node = chains.clone();
    let clock = handle.clone();
    testing::with_rpc(
        move |url, method, params| {
            let index = url
                .strip_prefix("https://isolated-")
                .and_then(|s| s.parse::<usize>().ok())
                .ok_or("只允许隔离端点")?;
            node.borrow_mut()
                .get_mut(index)
                .ok_or("节点未启动")?
                .rpc(&clock, method, params)
        },
        || {
            let a = chains.borrow()[0].id();
            let b = chains.borrow()[1].id();
            let urls = vec![
                "https://isolated-0".to_string(),
                "https://isolated-1".to_string(),
            ];
            if std::env::var("CITIZENCHAIN_CROSSCHAIN_TEST_FIXTURE").as_deref() != Ok("1") {
                assert!(
                    relay::relay(&urls, true, 1).is_err(),
                    "普通Runtime必须拒绝未完整登记的测试国家"
                );
                for chain in chains.borrow().iter() {
                    assert!(chain
                        .read(x::VerifiedRegistrations::<runtime::Runtime>::hashed_key_for(a))
                        .is_none());
                    assert!(chain
                        .read(x::VerifiedRegistrations::<runtime::Runtime>::hashed_key_for(b))
                        .is_none());
                    roots
                        .borrow_mut()
                        .push(chain.config.base_path.path().to_path_buf());
                }
                println!("普通WASM已拒绝未登记/不完整的国家，未建立准入记录");
                return;
            }
            relay::relay(&urls, true, 1).unwrap();
            println!("两条隔离链已通过完整登记测试资料与真实RPC自动登记");
            let initial: Vec<_> = chains.borrow().iter().map(Chain::balance).collect();
            let alice = H256::from(<[u8; 32]>::from(cold_account()));
            let send =
                |index: usize, destination: Option<H256>, issuer: Option<H256>, amount: u128| {
                    let request = exchange::transfer::prepare(
                        &format!("https://isolated-{index}"),
                        alice,
                        destination,
                        issuer,
                        alice,
                        amount,
                        destination.map(|_| 9_000_000_000_000),
                    )
                    .unwrap();
                    if let Some(cold) = &cold {
                        return cold.submit(&chains, &handle, index, &request).unwrap();
                    }
                    let material = runtime::Transaction::build_signing_material(
                        &hex::decode(&request.call_hex[2..]).unwrap(),
                        request.genesis.as_fixed_bytes(),
                        request.nonce,
                        request.spec_version,
                        request.transaction_version,
                    )
                    .unwrap();
                    let signature = runtime::Transaction::sign_material_with_pair(
                        &material,
                        &Sr25519Keyring::Alice.pair(),
                    );
                    tx::submit_signed(
                        &format!("https://isolated-{index}"),
                        &request,
                        &format!("0x{}", hex::encode(signature.0)),
                    )
                    .unwrap()
                };
            let first = send(0, Some(b), None, 10_000);
            let first_block = first["finalizedNumber"].as_u64().unwrap() as u32;
            let nonce = chains.borrow()[0].pending();
            assert_eq!(
                exchange::transfer::status(&urls, a, nonce).unwrap()["state"],
                "AwaitingDelivery"
            );
            for _ in 0..3 {
                relay::relay(&urls, true, 1).unwrap();
            }
            println!("首笔真实用户转账已到账，检查源链收费");
            assert_eq!(chains.borrow()[1].foreign(a), 10_000);
            assert_eq!(chains.borrow()[0].balance(), initial[0] - 10_010);
            assert_eq!(chains.borrow()[1].balance(), initial[1]);
            assert_eq!(
                exchange::transfer::status_from(&urls, a, nonce, Some(first_block)).unwrap()
                    ["state"],
                "SettledSuccess"
            );
            send(1, Some(a), None, 8_000);
            for _ in 0..3 {
                relay::relay(&urls, true, 1).unwrap();
            }
            assert_eq!(chains.borrow()[0].foreign(b), 8_000);
            assert_eq!(chains.borrow()[1].balance(), initial[1] - 8_010);
            let before = chains.borrow()[0].finalized_number();
            {
                let _enter = rt.enter();
                chains
                    .borrow_mut()
                    .push(Chain::new(handle.clone(), 33, *b"CC"));
            }
            let c = chains.borrow()[2].id();
            let urls = vec![
                urls[0].clone(),
                urls[1].clone(),
                "https://isolated-2".to_string(),
            ];
            for _ in 0..2 {
                relay::relay(&urls, true, 1).unwrap();
            }
            assert_eq!(chains.borrow()[0].id(), a);
            assert_eq!(chains.borrow()[1].id(), b);
            assert!(chains.borrow()[0].finalized_number() > before);
            let balances: Vec<_> = chains.borrow().iter().map(Chain::balance).collect();
            send(0, Some(c), Some(b), 3_000);
            for _ in 0..4 {
                relay::relay(&urls, true, 1).unwrap();
            }
            assert_eq!(chains.borrow()[0].foreign(b), 5_000);
            assert_eq!(chains.borrow()[2].foreign(b), 3_000);
            assert_eq!(chains.borrow()[0].balance(), balances[0] - 10);
            assert_eq!(chains.borrow()[1].balance(), balances[1]);
            assert_eq!(chains.borrow()[2].balance(), balances[2]);
            let bob = H256::from(Sr25519Keyring::Bob.public().0);
            let local = exchange::transfer::prepare(
                "https://isolated-2",
                alice,
                None,
                Some(b),
                bob,
                1000,
                None,
            )
            .unwrap();
            if let Some(cold) = &cold {
                cold.submit(&chains, &handle, 2, &local).unwrap();
            } else {
                let material = runtime::Transaction::build_signing_material(
                    &hex::decode(&local.call_hex[2..]).unwrap(),
                    local.genesis.as_fixed_bytes(),
                    local.nonce,
                    local.spec_version,
                    local.transaction_version,
                )
                .unwrap();
                let signature = runtime::Transaction::sign_material_with_pair(
                    &material,
                    &Sr25519Keyring::Alice.pair(),
                );
                tx::submit_signed(
                    "https://isolated-2",
                    &local,
                    &format!("0x{}", hex::encode(signature.0)),
                )
                .unwrap();
            }
            assert_eq!(chains.borrow()[2].foreign(b), 2000);
            assert_eq!(
                chains.borrow()[2].foreign_at(b, Sr25519Keyring::Bob.to_account_id()),
                1000
            );
            assert_eq!(chains.borrow()[2].balance(), balances[2] - 10);
            send(2, Some(b), Some(b), 2_000);
            for _ in 0..4 {
                relay::relay(&urls, true, 1).unwrap();
            }
            assert_eq!(chains.borrow()[2].foreign(b), 0);
            assert_eq!(chains.borrow()[1].balance(), balances[1] + 2_000);
            assert_eq!(chains.borrow()[2].balance(), balances[2] - 20);
            for chain in chains.borrow_mut().iter_mut() {
                chain.restart(&rt);
            }
            assert_eq!(chains.borrow()[0].foreign(b), 5_000);
            assert_eq!(
                chains.borrow()[2].foreign_at(b, Sr25519Keyring::Bob.to_account_id()),
                1000
            );
            for _ in 0..2 {
                relay::relay(&urls, true, 1).unwrap();
            }
            assert_eq!(chains.borrow()[0].foreign(b), 5_000);
            if let Some(cold) = &cold {
                cold_swaps(&chains, &handle, cold, b);
            }
            for chain in chains.borrow().iter() {
                roots
                    .borrow_mut()
                    .push(chain.config.base_path.path().to_path_buf());
            }
        },
    );
    let mut chains = Rc::try_unwrap(chains).ok().unwrap().into_inner();
    for chain in &mut chains {
        drop(chain.importer.take());
        drop(chain.module.take());
        if let Some(partial) = chain.partial.take() {
            crate::service::testing::stop_partial(partial, &rt);
        }
    }
    drop(chains);
    for root in roots.borrow().iter() {
        std::fs::remove_dir_all(root).unwrap();
    }
}

#[test]
fn exchange_cli_uses_optional_native_side_and_integer_amounts() {
    use clap::Parser;
    let cli = crate::cli::Cli::try_parse_from([
        "citizenchain",
        "exchange",
        "quote",
        "--rpc",
        "https://127.0.0.1:9944",
        "--asset-out",
        "42",
        "--amount",
        "1000",
    ])
    .unwrap();
    assert!(matches!(
        cli.subcommand,
        Some(crate::cli::Subcommand::Exchange(
            crate::cli::ExchangeCommand::Quote {
                asset_in: None,
                asset_out: Some(42),
                amount: 1000,
                exact_output: false,
                ..
            }
        ))
    ));
    assert!(crate::cli::Cli::try_parse_from([
        "citizenchain",
        "exchange",
        "quote",
        "--rpc",
        "https://127.0.0.1:9944",
        "--asset-out",
        "42",
        "--amount",
        "1e3"
    ])
    .is_err());
}
