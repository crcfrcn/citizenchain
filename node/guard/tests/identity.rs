//! 验证守卫链身份与规范区块头和客户端状态读取。 / Verify the identity of the guard chain and standardize the block header and client status reading.

use super::*;

use crate::guard::testing::TestGenesisIdentity;
use crate::guard::verify_genesis_identity;
use crate::guard::verify_genesis_identity_against;
use runtime::opaque::Block;
use sp_blockchain::HeaderBackend;
use sp_core::H256;

#[derive(Clone)]
struct TestClient {
    recorded_hash: H256,
    indexed_hash: Option<H256>,
    header: Option<runtime::opaque::Header>,
    hash_read_error: bool,
    header_read_error: bool,
}

impl TestClient {
    fn canonical() -> Self {
        let recorded_hash = H256::from(genesis::genesis::GENESIS_HASH);
        Self {
            recorded_hash,
            indexed_hash: Some(recorded_hash),
            // 冻结块 0：空 parent/digest，以及空 extrinsics trie 的实际根。 / Freeze block 0: empty parent/digest, and the actual root of empty extrinsics trie.
            header: Some(runtime::opaque::Header::new(
                0,
                H256::from(hex_literal::hex!(
                    "03170a2e7597b7b7e3d84c05391d139a62b157e78786d8c082f29dcf4c111314"
                )),
                H256::from(genesis::genesis::GENESIS_STATE_ROOT),
                H256::zero(),
                Default::default(),
            )),
            hash_read_error: false,
            header_read_error: false,
        }
    }
}

impl HeaderBackend<Block> for TestClient {
    fn header(&self, hash: H256) -> sp_blockchain::Result<Option<runtime::opaque::Header>> {
        assert_eq!(Some(hash), self.indexed_hash);
        if self.header_read_error {
            return Err(sp_blockchain::Error::Backend("header read failed".into()));
        }
        Ok(self.header.clone())
    }

    fn info(&self) -> sp_blockchain::Info<Block> {
        sp_blockchain::Info {
            best_hash: self.recorded_hash,
            best_number: 0,
            genesis_hash: self.recorded_hash,
            finalized_hash: self.recorded_hash,
            finalized_number: 0,
            finalized_state: Some((self.recorded_hash, 0)),
            number_leaves: 1,
            block_gap: None,
        }
    }

    fn status(&self, hash: H256) -> sp_blockchain::Result<sp_blockchain::BlockStatus> {
        Ok(if Some(hash) == self.indexed_hash {
            sp_blockchain::BlockStatus::InChain
        } else {
            sp_blockchain::BlockStatus::Unknown
        })
    }

    fn number(&self, hash: H256) -> sp_blockchain::Result<Option<u32>> {
        Ok(self.header(hash)?.map(|header| *header.number()))
    }

    fn hash(&self, number: u32) -> sp_blockchain::Result<Option<H256>> {
        assert_eq!(number, 0);
        if self.hash_read_error {
            return Err(sp_blockchain::Error::Backend("hash read failed".into()));
        }
        Ok(self.indexed_hash)
    }
}

#[test]
fn canonical_genesis_passes_recomputed_header_and_startup_guard() {
    let client = crate::guard::genesis_identity_tests::TestClient::canonical();
    assert_eq!(verify_genesis_identity(&client), Ok(()));
}

#[test]
fn declared_test_identity_does_not_change_frozen_production_identity() {
    let mut client = crate::guard::genesis_identity_tests::TestClient::canonical();
    client
        .header
        .as_mut()
        .expect("header")
        .set_state_root(H256::repeat_byte(7));
    let identity = TestGenesisIdentity {
        hash: client.header.as_ref().expect("header").hash(),
        state_root: H256::repeat_byte(7),
    };
    client.recorded_hash = identity.hash;
    client.indexed_hash = Some(identity.hash);
    assert_eq!(
        verify_genesis_identity_against(&client, identity.hash, identity.state_root),
        Ok(())
    );
    assert!(verify_genesis_identity(&client).is_err());
    client
        .header
        .as_mut()
        .expect("header")
        .set_state_root(H256::repeat_byte(8));
    assert!(verify_genesis_identity_against(&client, identity.hash, identity.state_root).is_err());
    client = crate::guard::genesis_identity_tests::TestClient::canonical();
    assert!(verify_genesis_identity_against(&client, identity.hash, identity.state_root).is_err());
}

#[test]
fn invalid_or_unreadable_genesis_is_rejected_at_import_gate() {
    let canonical = crate::guard::genesis_identity_tests::TestClient::canonical();
    let mut cases = Vec::new();
    let mut client = canonical.clone();
    client.recorded_hash = H256::repeat_byte(1);
    cases.push(("客户端创世哈希不匹配", client));
    let mut client = canonical.clone();
    client.indexed_hash = Some(H256::repeat_byte(1));
    cases.push(("块 0 索引哈希不匹配", client));
    let mut client = canonical.clone();
    client.indexed_hash = None;
    cases.push(("块 0 哈希不存在", client));
    let mut client = canonical.clone();
    client.header = None;
    cases.push(("创世区块头不存在", client));
    let mut client = canonical.clone();
    client.hash_read_error = true;
    cases.push(("读取块 0 哈希失败", client));
    let mut client = canonical.clone();
    client.header_read_error = true;
    cases.push(("读取创世区块头失败", client));
    let mut client = canonical.clone();
    client
        .header
        .as_mut()
        .expect("canonical header")
        .set_number(1);
    cases.push(("创世区块高度不匹配", client));
    let mut client = canonical.clone();
    client
        .header
        .as_mut()
        .expect("canonical header")
        .set_state_root(H256::repeat_byte(1));
    cases.push(("创世状态根不匹配", client));
    let mut client = canonical;
    client
        .header
        .as_mut()
        .expect("canonical header")
        .set_extrinsics_root(H256::repeat_byte(1));
    cases.push(("创世区块头重算哈希不匹配", client));

    for (label, client) in cases {
        let error = verify_genesis_identity(&client).expect_err(label);
        assert!(error.contains(label), "{label}: {error}");
        let inner = super::finalize_issuance_tests::CountingImport::default();
        let result = futures::executor::block_on(crate::guard::import_if_verified(
            &inner,
            super::finalize_issuance_tests::import_params(0),
            Err(error),
        ))
        .unwrap();
        assert_eq!(result, sc_consensus::ImportResult::KnownBad);
        assert_eq!(inner.imports.load(std::sync::atomic::Ordering::SeqCst), 0);
    }
}

#[test]
fn borrowed_genesis_roots_match_sdk_memory_state_for_both_versions_and_children() {
    use crate::guard::GenesisState;
    for version in [sp_storage::StateVersion::V0, sp_storage::StateVersion::V1] {
        for with_child in [false, true] {
            let mut storage = sp_storage::Storage::default();
            storage.top.insert(b"key".to_vec(), vec![7; 80]);
            if with_child {
                let info = sp_storage::ChildInfo::new_default(b"fixture");
                storage.children_default.insert(
                    b"fixture".to_vec(),
                    sp_storage::StorageChild {
                        data: [(b"child-key".to_vec(), vec![9; 90])].into_iter().collect(),
                        child_info: info,
                    },
                );
            }
            let borrowed = GenesisState::storage_root(&storage, version);
            assert_eq!(
                borrowed,
                GenesisState::memory_state(&storage, version).0,
                "主/子trie根必须保持SDK原算法与状态版本语义"
            );
            storage.top.insert(b"key".to_vec(), vec![8; 80]);
            assert_ne!(
                borrowed,
                GenesisState::storage_root(&storage, version),
                "篡改任一主存储值必须改变根"
            );
            if with_child {
                let root = GenesisState::storage_root(&storage, version);
                storage
                    .children_default
                    .get_mut(b"fixture".as_slice())
                    .unwrap()
                    .data
                    .insert(b"child-key".to_vec(), vec![1; 90]);
                assert_ne!(
                    root,
                    GenesisState::storage_root(&storage, version),
                    "子存储不得遗漏"
                );
            }
            let empty = sp_storage::Storage::default();
            assert_eq!(
                GenesisState::storage_root(&empty, version),
                GenesisState::memory_state(&empty, version).0
            );
        }
    }
}

#[test]
fn prepared_genesis_releases_input_and_shares_only_required_references() {
    use crate::guard::{GenesisState, PreparedGenesis};
    use std::sync::Arc;
    let mut storage = sp_storage::Storage::default();
    storage
        .top
        .insert(b"unrelated-payload".to_vec(), vec![7; 1024 * 1024]);
    let input = Arc::new(GenesisState::from_storage(
        storage,
        sp_storage::StateVersion::V1,
    ));
    let weak = Arc::downgrade(&input);
    let prepared = Arc::new(PreparedGenesis::new(input));
    assert!(weak.upgrade().is_none(), "准备结果不得持有完整创世输入");
    assert!(
        prepared.constitution.is_err(),
        "缺失宪法不能被空基准冒充成功"
    );
    assert!(!prepared.issues.is_empty(), "原始制度检查失败必须保留");
    let shared = prepared.clone();
    assert!(Arc::ptr_eq(&shared, &prepared));
    assert_eq!(shared.hash, prepared.hash);
    assert_eq!(shared.state_root, prepared.state_root);
}
