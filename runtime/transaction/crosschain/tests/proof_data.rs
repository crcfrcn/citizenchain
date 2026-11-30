//! 使用SDK trie与真实Ed25519签名构造隔离验收资料；不进入普通生产构建。 / Use SDK trie and real Ed25519 signature construction to isolate acceptance materials; do not enter ordinary production construction.
use super::*;
use alloc::vec;
use ed25519_dalek::{Signer, SigningKey};
use sp_trie::{
    recorder_ext::RecorderExt, LayoutV1, MemoryDB, Recorder, Trie, TrieDBBuilder, TrieDBMutBuilder,
    TrieMut,
};

pub fn state(
    entries: &[(Vec<u8>, Vec<u8>)],
    keys: &[Vec<u8>],
    padding: usize,
) -> (H256, EncodedProof) {
    let mut db = MemoryDB::<BlakeTwo256>::new(&[0]);
    let mut root = H256::zero();
    {
        let mut trie = TrieDBMutBuilder::<LayoutV1<BlakeTwo256>>::new(&mut db, &mut root).build();
        for (key, value) in entries {
            trie.insert(key, value).expect("fixture insert");
        }
    }
    let mut recorder = Recorder::<LayoutV1<BlakeTwo256>>::new();
    {
        let trie = TrieDBBuilder::<LayoutV1<BlakeTwo256>>::new(&db, &root)
            .with_recorder(&mut recorder)
            .build();
        for key in keys {
            trie.get(key).expect("fixture read");
        }
    }
    let mut nodes = recorder.into_raw_storage_proof();
    if padding > 0 {
        nodes.push(vec![42u8; padding]);
    }
    (
        root,
        nodes.encode().try_into().expect("fixture proof bound"),
    )
}
pub fn authorities(count: u32) -> Authorities {
    authorities_from(0, count)
}
pub fn authorities_from(start: u32, count: u32) -> Authorities {
    (start..start + count)
        .map(|i| {
            let mut seed = [0u8; 32];
            seed[..4].copy_from_slice(&i.to_le_bytes());
            let key = SigningKey::from_bytes(&seed);
            (
                sp_core::ed25519::Public::from_raw(key.verifying_key().to_bytes()).into(),
                1,
            )
        })
        .collect::<Vec<_>>()
        .try_into()
        .expect("authority bound")
}
pub fn justification(header: &ChainHeader, count: u32, set_id: u64) -> EncodedProof {
    justification_from(header, 0, count, set_id)
}
pub fn justification_from(
    header: &ChainHeader,
    start: u32,
    count: u32,
    set_id: u64,
) -> EncodedProof {
    let precommit = finality_grandpa::Precommit {
        target_hash: header.hash(),
        target_number: *header.number(),
    };
    let message = finality_grandpa::Message::Precommit(precommit.clone());
    let payload = sp_consensus_grandpa::localized_payload(1, set_id, &message);
    let signed = (start..start + count)
        .map(|i| {
            let mut seed = [0u8; 32];
            seed[..4].copy_from_slice(&i.to_le_bytes());
            let key = SigningKey::from_bytes(&seed);
            finality_grandpa::SignedPrecommit {
                precommit: precommit.clone(),
                signature: sp_core::ed25519::Signature::from_raw(key.sign(&payload).to_bytes())
                    .into(),
                id: sp_core::ed25519::Public::from_raw(key.verifying_key().to_bytes()).into(),
            }
        })
        .collect();
    GrandpaJustification::<ChainHeader> {
        round: 1,
        commit: finality_grandpa::Commit {
            target_hash: header.hash(),
            target_number: *header.number(),
            precommits: signed,
        },
        votes_ancestries: vec![],
    }
    .encode()
    .try_into()
    .expect("justification bound")
}
pub fn headers(parent: &ChainHeader, count: u32, root: H256) -> Headers {
    let mut previous = parent.clone();
    let mut headers = Vec::new();
    for _ in 0..count {
        let h = ChainHeader::new(
            previous.number() + 1,
            H256::zero(),
            root,
            previous.hash(),
            Default::default(),
        );
        headers.push(h.clone());
        previous = h;
    }
    headers.try_into().expect("header bound")
}
