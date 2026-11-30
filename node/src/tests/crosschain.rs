//! 三个真实Wasm节点客户端与RocksDB归档，经现有RPC模块运行完整转发器；不连接现网。 / Three real Wasm node clients and RocksDB archives, and the complete repeater is run by the existing RPC module; do not connect to the current network.
use super::*;
use codec::{Decode, DecodeAll};
use nodeclient::crosschain::{self as relay, transaction as tx};
use runtime::crosschain::{self as x, proof::data};
use sc_client_api::{Finalizer, StorageProvider};
use sp_runtime::traits::Header as _;
use std::{cell::RefCell, rc::Rc};

struct Chain {
    config: Configuration,
    partial: Option<Service>,
    module: Option<RpcModule<()>>,
    seed: u32,
    importer: Option<Box<dyn BlockImport<Block, Error = sp_consensus::Error>>>,
    identity: nodeguard::guard::testing::TestGenesisIdentity,
    genesis: Result<Arc<nodeguard::guard::GenesisState>, String>,
}
impl Chain {
    fn new(handle: tokio::runtime::Handle, seed: u32, country: [u8; 2]) -> Self {
        let mut config = test_config(&format!("crosschain-{seed}"), handle);
        let mut storage = config
            .chain_spec
            .as_storage_builder()
            .build_storage()
            .unwrap();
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
        storage.top.insert(
            x::proof::storage_key(b"Grandpa", b"Authorities"),
            data::authorities_from(seed, 1).to_vec().encode(),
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
        let module = native(&partial);
        let importer = Some(Self::importer(&partial, identity, genesis.clone()));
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
        genesis: Result<Arc<nodeguard::guard::GenesisState>, String>,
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
                    Sr25519Keyring::Alice.to_account_id(),
                ))
                .unwrap(),
        )
        .unwrap()
        .data
        .free
    }
    fn foreign(&self, issuer: H256) -> u128 {
        self.foreign_at(issuer, Sr25519Keyring::Alice.to_account_id())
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
        let timestamp = 1_782_950_406_000
            + u64::from(partial.client.info().best_number)
                * primitives::pow_const::POW_TARGET_BLOCK_TIME_MS;
        let block = proposal(&partial.client, parent, vec![xt], timestamp);
        let hash = block.post_hash();
        let header = x::proof::ChainHeader::decode_all(&mut &block.header.encode()[..]).unwrap();
        // post_digests中的PoW seal属于最终头部，证明必须签最终块哈希。 / The PoW seal in post_digests belongs to the final header, which proves that the final block hash must be signed.
        let mut finalized_header = header;
        for digest in &block.post_digests {
            finalized_header.digest_mut().push(digest.clone());
        }
        assert_eq!(finalized_header.hash(), hash);
        assert!(matches!(
            handle
                .block_on(self.importer.as_ref().unwrap().import_block(block))
                .unwrap(),
            ImportResult::Imported(_)
        ));
        let proof = data::justification_from(&finalized_header, self.seed, 1, 0);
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
        self.module = Some(native(&partial));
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
    let roots = Rc::new(RefCell::new(Vec::new()));
    let node = chains.clone();
    let clock = handle.clone();
    relay::testing::with_rpc(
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
            let alice = H256::from(Sr25519Keyring::Alice.public().0);
            let send =
                |index: usize, destination: Option<H256>, issuer: Option<H256>, amount: u128| {
                    let request = tx::prepare(
                        &format!("https://isolated-{index}"),
                        alice,
                        destination,
                        issuer,
                        alice,
                        amount,
                        destination.map(|_| 9_000_000_000_000),
                    )
                    .unwrap();
                    let material = chain_signing::build_signing_material(
                        &hex::decode(&request.call_hex[2..]).unwrap(),
                        request.genesis.as_fixed_bytes(),
                        request.nonce,
                        request.spec_version,
                        request.transaction_version,
                    )
                    .unwrap();
                    let signature = chain_signing::sign_material_with_pair(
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
                tx::status(&urls, a, nonce).unwrap()["state"],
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
                tx::status_from(&urls, a, nonce, Some(first_block)).unwrap()["state"],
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
            let local =
                tx::prepare("https://isolated-2", alice, None, Some(b), bob, 1000, None).unwrap();
            let material = chain_signing::build_signing_material(
                &hex::decode(&local.call_hex[2..]).unwrap(),
                local.genesis.as_fixed_bytes(),
                local.nonce,
                local.spec_version,
                local.transaction_version,
            )
            .unwrap();
            let signature =
                chain_signing::sign_material_with_pair(&material, &Sr25519Keyring::Alice.pair());
            tx::submit_signed(
                "https://isolated-2",
                &local,
                &format!("0x{}", hex::encode(signature.0)),
            )
            .unwrap();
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
