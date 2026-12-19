//! 三个独立状态实例，使用真实 GRANDPA 签名和 SDK trie 证明往返资产。 / Three independent state instances, using real GRANDPA signature and SDK trie to prove the round-trip assets.
use super::*;
use bp_header_chain::justification::GrandpaJustification;
use frame_support::{
    assert_noop, assert_ok, derive_impl, parameter_types,
    traits::{Everything, ExistenceRequirement},
};
use sp_consensus_grandpa::{AuthorityId, AuthoritySignature};
use sp_core::{ed25519, Pair};
use sp_runtime::{generic::Digest, traits::IdentityLookup, BuildStorage};

mod exchange;

type Block = frame_system::mocking::MockBlockU32<Test>;
frame_support::construct_runtime!(pub enum Test {
    System: frame_system = 0,
    Balances: pallet_balances = 1,
    Assets: pallet_assets = 2,
    CrossChain: crate = 28,
});
#[derive_impl(frame_system::config_preludes::TestDefaultConfig)]
impl frame_system::Config for Test {
    type Block = Block;
    type AccountId = AccountId32;
    type Lookup = IdentityLookup<AccountId32>;
    type AccountData = pallet_balances::AccountData<u128>;
    type BaseCallFilter = Everything;
}
#[derive_impl(pallet_balances::config_preludes::TestDefaultConfig)]
impl pallet_balances::Config for Test {
    type Balance = u128;
    type AccountStore = System;
}
#[derive_impl(pallet_assets::config_preludes::TestDefaultConfig)]
impl pallet_assets::Config for Test {
    type Balance = u128;
    type Currency = Balances;
    type CreateOrigin =
        frame_support::traits::AsEnsureOriginWithArg<frame_system::EnsureSigned<AccountId32>>;
    type ForceOrigin = frame_system::EnsureRoot<AccountId32>;
}
parameter_types! {
    pub static Country: [u8; 2] = *b"AA";
    pub const Decimals: u8 = 2;
}
pub struct Clock;
impl Time for Clock {
    type Moment = u64;
    fn now() -> u64 {
        sp_io::storage::get(&proof::storage_key(b"Timestamp", b"Now"))
            .map(|v| u64::decode_all(&mut &v[..]).unwrap())
            .unwrap_or(1000)
    }
}
pub struct TestRegistrationMetadata;
impl frame_support::traits::Get<H256> for TestRegistrationMetadata {
    fn get() -> H256 {
        test_metadata(Country::get())
    }
}
fn test_metadata(country: [u8; 2]) -> H256 {
    let code = core::str::from_utf8(&country).unwrap();
    let id = format!("citizenchain-{}", code.to_ascii_lowercase());
    registration_metadata(
        &format!("CitizenChain{code}"),
        &id,
        "Live",
        &id,
        country,
        1,
        "TEST",
        2,
        TRANSACTION_ALGORITHMS,
        FINALITY_ALGORITHMS,
    )
}
pub struct Charge;
impl genesis::core_const::OnchainFeeCharger<AccountId32, u128> for Charge {
    fn charge(who: &AccountId32, amount: u128, has_remark: bool) -> Result<u128, DispatchError> {
        let amount = genesis::core_const::calculate_transfer_fee(amount, has_remark);
        <Balances as Currency<AccountId32>>::transfer(
            who,
            &account(99),
            amount,
            ExistenceRequirement::KeepAlive,
        )
        .map(|_| amount)
    }
}
impl Config for Test {
    type Currency = Balances;
    type Assets = Assets;
    type Time = Clock;
    type Country = Country;
    type NativeDecimals = Decimals;
    type RegistrationMetadata = TestRegistrationMetadata;
    type FeeCharger = Charge;
    type WeightInfo = ();
}
fn account(n: u8) -> AccountId32 {
    [n; 32].into()
}
fn signer() -> RuntimeOrigin {
    RuntimeOrigin::signed(account(1))
}
fn key_info() -> Vec<u8> {
    proof::storage_key(b"CrossChain", b"LocalDescriptor")
}

struct Chain {
    ext: sp_io::TestExternalities,
    country: [u8; 2],
    id: H256,
    pair: ed25519::Pair,
    headers: Vec<ChainHeader>,
    initial_proof: EncodedProof,
}
impl Chain {
    fn new(country: [u8; 2], seed: u8) -> Self {
        Country::set(country);
        let pair = ed25519::Pair::from_seed(&[seed; 32]);
        let mut storage = frame_system::GenesisConfig::<Test>::default()
            .build_storage()
            .unwrap();
        pallet_balances::GenesisConfig::<Test> {
            balances: vec![
                (account(1), 1_000_000),
                (account(2), 1000),
                (account(99), 1),
            ],
            dev_accounts: None,
        }
        .assimilate_storage(&mut storage)
        .unwrap();
        crate::GenesisConfig::<Test>::default()
            .assimilate_storage(&mut storage)
            .unwrap();
        storage
            .top
            .insert(b"cc58/test-registration-enabled".to_vec(), vec![1]);
        let authority: AuthorityId = pair.public().into();
        let authority_key = proof::storage_key(b"Grandpa", b"Authorities");
        storage
            .top
            .insert(authority_key.clone(), vec![(authority, 1u64)].encode());
        let mut ext: sp_io::TestExternalities = storage.into();
        let backend = ext.as_backend();
        let header = ChainHeader::new(
            0,
            H256::zero(),
            *backend.root(),
            H256::zero(),
            Digest::default(),
        );
        let initial_proof: EncodedProof =
            sp_state_machine::prove_read::<_, sp_core::Blake2Hasher, _>(
                backend,
                [
                    authority_key,
                    key_info(),
                    proof::storage_key(b"CrossChain", b"LocalRegistrationHash"),
                ],
            )
            .unwrap()
            .into_nodes()
            .into_iter()
            .collect::<Vec<_>>()
            .encode()
            .try_into()
            .unwrap();
        let id = header.hash();
        ext.execute_with(|| {
            frame_system::BlockHash::<Test>::insert(0u32, id);
            System::set_block_number(1);
        });
        Self {
            ext,
            country,
            id,
            pair,
            headers: vec![header],
            initial_proof,
        }
    }
    fn run<R>(&mut self, f: impl FnOnce() -> R) -> R {
        Country::set(self.country);
        self.ext.execute_with(f)
    }
    fn proof(&mut self, keys: Vec<Vec<u8>>) -> EncodedProof {
        let backend = self.ext.as_backend();
        sp_state_machine::prove_read::<_, sp_core::Blake2Hasher, _>(backend, keys)
            .unwrap()
            .into_nodes()
            .into_iter()
            .collect::<Vec<_>>()
            .encode()
            .try_into()
            .unwrap()
    }
    fn checkpoint(&mut self, keys: Vec<Vec<u8>>) -> (EncodedProof, EncodedProof) {
        let number = self.headers.len() as u32;
        self.run(|| System::set_block_number(number));
        let backend = self.ext.as_backend();
        let header = ChainHeader::new(
            number,
            H256::zero(),
            *backend.root(),
            self.headers.last().unwrap().hash(),
            Digest::default(),
        );
        let precommit = finality_grandpa::Precommit {
            target_hash: header.hash(),
            target_number: number,
        };
        let message = finality_grandpa::Message::Precommit(precommit.clone());
        let signature: AuthoritySignature = self
            .pair
            .sign(&sp_consensus_grandpa::localized_payload(1, 0, &message))
            .into();
        let justification = GrandpaJustification::<ChainHeader> {
            round: 1,
            commit: finality_grandpa::Commit {
                target_hash: header.hash(),
                target_number: number,
                precommits: vec![finality_grandpa::SignedPrecommit {
                    precommit,
                    signature,
                    id: self.pair.public().into(),
                }],
            },
            votes_ancestries: vec![],
        }
        .encode()
        .try_into()
        .unwrap();
        self.headers.push(header);
        let mut keys = keys;
        keys.push(key_info());
        keys.push(proof::storage_key(b"CrossChain", b"LocalRegistrationHash"));
        (justification, self.proof(keys))
    }
    fn sync(&mut self, peer: &mut Chain, keys: Vec<Vec<u8>>) -> EncodedProof {
        let (justification, proof) = peer.checkpoint(keys);
        let peer_id = peer.id;
        let initial = peer.initial_proof.clone();
        let genesis = peer.headers[0].clone();
        self.run(|| {
            assert_ok!(CrossChain::register_chain(
                signer(),
                Box::new(genesis),
                initial
            ));
        });
        let number = self.run(|| *Clients::<Test>::get(peer_id).unwrap().header.number());
        let headers = peer.headers[(number as usize + 1)..]
            .to_vec()
            .try_into()
            .unwrap();
        self.run(|| {
            assert_ok!(CrossChain::submit_headers(
                signer(),
                peer_id,
                headers,
                justification,
                proof.clone()
            ));
        });
        proof
    }
    fn fees(&mut self) -> u128 {
        self.run(|| Balances::free_balance(account(99)) - 1)
    }
    fn foreign(&mut self, origin: H256, who: u8) -> u128 {
        self.run(|| {
            ForeignAssets::<Test>::get(origin)
                .map(|id| <Assets as Inspect<AccountId32>>::balance(id, &account(who)))
                .unwrap_or(0)
        })
    }
    fn packet(&mut self, nonce: u64) -> Packet {
        self.run(|| Outbound::<Test>::get(nonce).unwrap().packet)
    }
}

#[test]
fn independent_chains_register_transfer_redeem_and_charge_only_sender() {
    let mut a = Chain::new(*b"AA", 1);
    let mut b = Chain::new(*b"BB", 2);
    a.sync(&mut b, vec![]);
    b.sync(&mut a, vec![]);
    let (a_id, b_id) = (a.id, b.id);
    a.run(|| {
        assert_ok!(CrossChain::send(
            signer(),
            b_id,
            a_id,
            account(1),
            1000,
            100_000
        ));
    });
    let packet = a.packet(1);
    let proof = b.sync(&mut a, vec![CrossChain::outbound_key(1)]);
    b.run(|| {
        assert_ok!(CrossChain::receive(signer(), packet.clone(), proof.clone()));
        assert_ok!(CrossChain::receive(signer(), packet, proof));
    });
    assert_eq!(b.foreign(a_id, 1), 1000);
    assert_eq!((a.fees(), b.fees()), (10, 0));
    b.run(|| {
        assert_ok!(CrossChain::send(
            signer(),
            a_id,
            a_id,
            account(1),
            1000,
            100_000
        ));
    });
    let packet = b.packet(1);
    let proof = a.sync(&mut b, vec![CrossChain::outbound_key(1)]);
    a.run(|| {
        assert_ok!(CrossChain::receive(signer(), packet, proof));
    });
    assert_eq!(b.foreign(a_id, 1), 0);
    assert_eq!((a.fees(), b.fees()), (10, 10));
    assert_eq!(a.run(|| Balances::free_balance(account(1))), 999_990);
    let proof = b.sync(
        &mut a,
        vec![CrossChain::receipt_key(PacketId {
            source: b_id,
            nonce: 1,
        })],
    );
    b.run(|| {
        assert_ok!(CrossChain::acknowledge(signer(), 1, proof.clone()));
        assert_ok!(CrossChain::acknowledge(signer(), 1, proof));
    });
}

#[test]
fn third_country_joins_without_changing_existing_chains_and_receives_foreign_currency() {
    let mut a = Chain::new(*b"AA", 1);
    let mut b = Chain::new(*b"BB", 2);
    a.sync(&mut b, vec![]);
    b.sync(&mut a, vec![]);
    let mut c = Chain::new(*b"CC", 3);
    b.sync(&mut c, vec![]);
    c.sync(&mut a, vec![]);
    let (a_id, b_id, c_id) = (a.id, b.id, c.id);
    a.run(|| {
        assert_ok!(CrossChain::send(
            signer(),
            b_id,
            a_id,
            account(1),
            1000,
            100_000
        ));
    });
    let packet = a.packet(1);
    let proof = b.sync(&mut a, vec![CrossChain::outbound_key(1)]);
    b.run(|| {
        assert_ok!(CrossChain::receive(signer(), packet, proof));
    });
    b.run(|| {
        assert_ok!(CrossChain::send(
            signer(),
            c_id,
            a_id,
            account(2),
            1000,
            100_000
        ));
    });
    let packet = b.packet(1);
    let proof = a.sync(&mut b, vec![CrossChain::outbound_key(1)]);
    a.run(|| {
        assert_noop!(
            CrossChain::receive(signer(), packet.clone(), proof.clone()),
            Error::<Test>::UnknownChain
        );
        assert!(!Receipts::<Test>::contains_key(packet.id));
    });
    a.sync(&mut c, vec![]);
    a.run(|| {
        assert_ok!(CrossChain::receive(signer(), packet, proof));
    });
    let packet = a.packet(2);
    let proof = c.sync(&mut a, vec![CrossChain::outbound_key(2)]);
    c.run(|| {
        assert_ok!(CrossChain::receive(signer(), packet, proof));
    });
    assert_eq!(c.foreign(a_id, 2), 1000);
    assert_eq!(b.foreign(a_id, 1), 0);
    assert_eq!((a.fees(), b.fees(), c.fees()), (10, 10, 0));
    let proof = a.sync(
        &mut c,
        vec![CrossChain::receipt_key(PacketId {
            source: a_id,
            nonce: 2,
        })],
    );
    a.run(|| {
        assert_ok!(CrossChain::acknowledge(signer(), 2, proof));
    });
    let proof = b.sync(
        &mut a,
        vec![CrossChain::receipt_key(PacketId {
            source: b_id,
            nonce: 1,
        })],
    );
    b.run(|| {
        assert_ok!(CrossChain::acknowledge(signer(), 1, proof));
    });
    c.run(|| {
        assert_ok!(CrossChain::send(
            RuntimeOrigin::signed(account(2)),
            a_id,
            a_id,
            account(1),
            1000,
            100_000
        ));
    });
    let packet = c.packet(1);
    let proof = a.sync(&mut c, vec![CrossChain::outbound_key(1)]);
    a.run(|| {
        assert_ok!(CrossChain::receive(signer(), packet, proof));
    });
    assert_eq!(c.foreign(a_id, 2), 0);
    assert_eq!(
        a.run(|| Balances::free_balance(CrossChain::reserve(c_id))),
        0
    );
    assert_eq!((a.fees(), b.fees(), c.fees()), (10, 10, 10));
}

#[test]
fn invalid_proofs_replay_timeout_and_failed_send_preserve_funds() {
    let mut a = Chain::new(*b"AA", 1);
    let mut b = Chain::new(*b"BB", 2);
    a.sync(&mut b, vec![]);
    b.sync(&mut a, vec![]);
    let (a_id, b_id) = (a.id, b.id);
    a.run(|| {
        let before = Balances::free_balance(account(1));
        assert!(CrossChain::send(signer(), b_id, a_id, account(1), 2_000_000, 100_000).is_err());
        assert_eq!(Balances::free_balance(account(1)), before);
        assert_eq!(Balances::free_balance(account(99)), 1);
        assert_ok!(CrossChain::send(
            signer(),
            b_id,
            a_id,
            account(1),
            1000,
            100_000
        ));
    });
    let packet = a.packet(1);
    let proof = b.sync(&mut a, vec![CrossChain::outbound_key(1)]);
    let mut forged = packet.clone();
    forged.amount += 1;
    b.run(|| {
        assert_noop!(
            CrossChain::receive(signer(), forged, proof),
            Error::<Test>::InvalidPacket
        );
    });
    b.run(|| {
        sp_io::storage::set(
            &proof::storage_key(b"Timestamp", b"Now"),
            &100_000u64.encode(),
        )
    });
    let refund_proof = a.sync(
        &mut b,
        vec![
            CrossChain::receipt_key(packet.id),
            proof::storage_key(b"Timestamp", b"Now"),
        ],
    );
    a.run(|| {
        assert_ok!(CrossChain::refund(signer(), 1, refund_proof.clone()));
        assert_ok!(CrossChain::refund(signer(), 1, refund_proof));
    });
    assert_eq!(a.run(|| Balances::free_balance(account(1))), 999_990);
    assert_eq!(b.foreign(a_id, 1), 0);
}

#[test]
fn forged_finality_and_conflicting_country_cannot_change_registered_identity() {
    let mut a = Chain::new(*b"AA", 1);
    let mut b = Chain::new(*b"BB", 2);
    a.sync(&mut b, vec![]);
    let number = a.run(|| *Clients::<Test>::get(b.id).unwrap().header.number());
    let (valid, state_proof) = b.checkpoint(vec![]);
    let mut justification =
        GrandpaJustification::<ChainHeader>::decode_all(&mut &valid[..]).unwrap();
    justification.commit.precommits[0].signature = ed25519::Signature::from_raw([0; 64]).into();
    let forged: EncodedProof = justification.encode().try_into().unwrap();
    let headers: Headers = b.headers[(number as usize + 1)..]
        .to_vec()
        .try_into()
        .unwrap();
    a.run(|| {
        assert_noop!(
            CrossChain::submit_headers(signer(), b.id, headers, forged, state_proof),
            Error::<Test>::InvalidProof
        );
        assert_eq!(*Clients::<Test>::get(b.id).unwrap().header.number(), number);
    });
    let duplicate = Chain::new(*b"BB", 4);
    a.run(|| {
        assert_noop!(
            CrossChain::register_chain(
                signer(),
                Box::new(duplicate.headers[0].clone()),
                duplicate.initial_proof.clone()
            ),
            Error::<Test>::CountryConflict
        );
        assert_eq!(Countries::<Test>::get(*b"BB"), Some(b.id));
        assert!(!Clients::<Test>::contains_key(duplicate.id));
    });
}

fn signed(header: &ChainHeader, pair: &ed25519::Pair, set_id: u64) -> EncodedProof {
    let precommit = finality_grandpa::Precommit {
        target_hash: header.hash(),
        target_number: *header.number(),
    };
    let signature = pair
        .sign(&sp_consensus_grandpa::localized_payload(
            1,
            set_id,
            &finality_grandpa::Message::Precommit(precommit.clone()),
        ))
        .into();
    GrandpaJustification::<ChainHeader> {
        round: 1,
        commit: finality_grandpa::Commit {
            target_hash: header.hash(),
            target_number: *header.number(),
            precommits: vec![finality_grandpa::SignedPrecommit {
                precommit,
                signature,
                id: pair.public().into(),
            }],
        },
        votes_ancestries: vec![],
    }
    .encode()
    .try_into()
    .unwrap()
}

#[test]
fn delayed_authority_change_is_finalized_before_new_keys_can_be_used() {
    let a = ed25519::Pair::from_seed(&[1; 32]);
    let b = ed25519::Pair::from_seed(&[2; 32]);
    let genesis = ChainHeader::new(
        0,
        H256::zero(),
        H256::zero(),
        H256::zero(),
        Digest::default(),
    );
    let initial = ClientState {
        header: genesis.clone(),
        authorities: vec![(a.public().into(), 1)].try_into().unwrap(),
        set_id: 0,
        pending: None,
        rule: genesis::core_const::FinalityRule::Standard,
    };
    let change = sp_consensus_grandpa::ConsensusLog::<u32>::ScheduledChange(
        sp_consensus_grandpa::ScheduledChange {
            next_authorities: vec![(b.public().into(), 1)],
            delay: 2,
        },
    );
    let first = ChainHeader::new(
        1,
        H256::zero(),
        H256::zero(),
        genesis.hash(),
        Digest {
            logs: vec![sp_runtime::DigestItem::Consensus(
                sp_consensus_grandpa::GRANDPA_ENGINE_ID,
                change.encode(),
            )],
        },
    );
    let second = ChainHeader::new(
        2,
        H256::zero(),
        H256::zero(),
        first.hash(),
        Digest::default(),
    );
    let third = ChainHeader::new(
        3,
        H256::zero(),
        H256::zero(),
        second.hash(),
        Digest::default(),
    );
    let fourth = ChainHeader::new(
        4,
        H256::zero(),
        H256::zero(),
        third.hash(),
        Digest::default(),
    );
    let skipped: Headers = vec![first.clone(), second.clone(), third.clone(), fourth.clone()]
        .try_into()
        .unwrap();
    assert!(proof::advance(&initial, &skipped, &signed(&fourth, &a, 0)).is_err());
    let transition: Headers = vec![first, second, third.clone()].try_into().unwrap();
    let next = proof::advance(&initial, &transition, &signed(&third, &a, 0)).unwrap();
    assert_eq!(next.set_id, 1);
    let headers: Headers = vec![fourth.clone()].try_into().unwrap();
    assert!(proof::advance(&next, &headers, &signed(&fourth, &a, 0)).is_err());
    assert!(proof::advance(&next, &headers, &signed(&fourth, &b, 1)).is_ok());
}

#[test]
fn forwarded_timeout_restores_original_holder_without_extra_chain_fees() {
    let mut a = Chain::new(*b"AA", 1);
    let mut b = Chain::new(*b"BB", 2);
    let mut c = Chain::new(*b"CC", 3);
    a.sync(&mut b, vec![]);
    b.sync(&mut a, vec![]);
    a.sync(&mut c, vec![]);
    b.sync(&mut c, vec![]);
    c.sync(&mut a, vec![]);
    let (a_id, b_id, c_id) = (a.id, b.id, c.id);
    a.run(|| {
        assert_ok!(CrossChain::send(
            signer(),
            b_id,
            a_id,
            account(1),
            1000,
            100_000
        ));
    });
    let packet = a.packet(1);
    let proof = b.sync(&mut a, vec![CrossChain::outbound_key(1)]);
    b.run(|| {
        assert_ok!(CrossChain::receive(signer(), packet, proof));
    });
    b.run(|| {
        assert_ok!(CrossChain::send(
            signer(),
            c_id,
            a_id,
            account(1),
            1000,
            100_000
        ));
    });
    let packet = b.packet(1);
    let proof = a.sync(&mut b, vec![CrossChain::outbound_key(1)]);
    a.run(|| {
        assert_ok!(CrossChain::receive(signer(), packet, proof));
    });
    c.run(|| {
        sp_io::storage::set(
            &proof::storage_key(b"Timestamp", b"Now"),
            &100_000u64.encode(),
        )
    });
    let proof = a.sync(
        &mut c,
        vec![
            CrossChain::receipt_key(PacketId {
                source: a_id,
                nonce: 2,
            }),
            proof::storage_key(b"Timestamp", b"Now"),
        ],
    );
    a.run(|| {
        assert_ok!(CrossChain::refund(signer(), 2, proof));
    });
    let proof = b.sync(
        &mut a,
        vec![CrossChain::receipt_key(PacketId {
            source: b_id,
            nonce: 1,
        })],
    );
    b.run(|| {
        assert_ok!(CrossChain::acknowledge(signer(), 1, proof));
    });
    assert_eq!(b.foreign(a_id, 1), 1000);
    assert_eq!(
        a.run(|| Balances::free_balance(CrossChain::reserve(b_id))),
        1000
    );
    assert_eq!(
        a.run(|| Balances::free_balance(CrossChain::reserve(c_id))),
        0
    );
    assert_eq!((a.fees(), b.fees(), c.fees()), (10, 10, 0));
}

#[test]
fn foreign_currency_can_be_held_without_native_balance_and_transferred_locally() {
    let mut a = Chain::new(*b"AA", 1);
    let mut b = Chain::new(*b"BB", 2);
    a.sync(&mut b, vec![]);
    b.sync(&mut a, vec![]);
    let (a_id, b_id) = (a.id, b.id);
    a.run(|| {
        assert_ok!(CrossChain::send(
            signer(),
            b_id,
            a_id,
            account(1),
            1000,
            100_000
        ));
    });
    let packet = a.packet(1);
    let proof = b.sync(&mut a, vec![CrossChain::outbound_key(1)]);
    b.run(|| {
        assert_ok!(CrossChain::receive(signer(), packet, proof));
        assert_ok!(CrossChain::transfer_foreign(
            signer(),
            a_id,
            account(3),
            200
        ));
    });
    assert_eq!(b.foreign(a_id, 3), 200);
    assert_eq!(b.foreign(a_id, 1), 800);
    assert_eq!(b.run(|| Balances::free_balance(account(3))), 0);
    assert_eq!(b.fees(), 10);
}

#[test]
fn sdk_optimizer_accepts_authentic_nonminimal_node_justification() {
    let pair = ed25519::Pair::from_seed(&[1; 32]);
    let genesis = ChainHeader::new(
        0,
        H256::zero(),
        H256::zero(),
        H256::zero(),
        Digest::default(),
    );
    let next = ChainHeader::new(
        1,
        H256::zero(),
        H256::zero(),
        genesis.hash(),
        Digest::default(),
    );
    let state = ClientState {
        header: genesis,
        authorities: vec![(pair.public().into(), 1)].try_into().unwrap(),
        set_id: 0,
        pending: None,
        rule: genesis::core_const::FinalityRule::Standard,
    };
    let encoded = signed(&next, &pair, 0);
    let mut justification =
        GrandpaJustification::<ChainHeader>::decode_all(&mut &encoded[..]).unwrap();
    justification
        .commit
        .precommits
        .push(justification.commit.precommits[0].clone());
    let encoded = justification.encode().try_into().unwrap();
    assert!(proof::advance(&state, &vec![next].try_into().unwrap(), &encoded).is_ok());
}

#[test]
fn existing_chain_initializes_protocol_once_during_runtime_upgrade() {
    use frame_support::traits::Hooks;
    let mut chain = Chain::new(*b"AA", 1);
    chain.run(|| {
        LocalDescriptor::<Test>::kill();
        NextForeignId::<Test>::kill();
        let balances = Balances::free_balance(account(1));
        <CrossChain as Hooks<u32>>::on_runtime_upgrade();
        assert_eq!(LocalDescriptor::<Test>::get().unwrap().country, *b"AA");
        assert_eq!(
            LocalRegistrationHash::<Test>::get(),
            Some(test_metadata(*b"AA"))
        );
        assert_eq!(NextForeignId::<Test>::get(), u32::MAX);
        NextForeignId::<Test>::put(123);
        NextNonce::<Test>::put(45);
        LocalRegistrationHash::<Test>::kill();
        <CrossChain as Hooks<u32>>::on_runtime_upgrade();
        assert_eq!(NextForeignId::<Test>::get(), 123);
        assert_eq!(NextNonce::<Test>::get(), 45);
        assert_eq!(
            LocalRegistrationHash::<Test>::get(),
            Some(test_metadata(*b"AA"))
        );
        assert_eq!(Balances::free_balance(account(1)), balances);
    });
}

#[test]
fn sdk_authorization_verifies_proofs_read_only_and_rejects_replayed_registration() {
    use frame_support::traits::Authorize;
    use sp_runtime::transaction_validity::TransactionSource;
    let mut local = Chain::new(*b"AA", 1);
    let peer = Chain::new(*b"BB", 2);
    let call = RuntimeCall::CrossChain(Call::<Test>::register_chain {
        genesis: Box::new(peer.headers[0].clone()),
        proof: peer.initial_proof.clone(),
    });
    local.run(|| {
        assert!(call.authorize(TransactionSource::External).unwrap().is_ok());
        assert!(!Clients::<Test>::contains_key(peer.id));
        assert_ok!(CrossChain::register_chain(
            frame_system::RawOrigin::Authorized.into(),
            Box::new(peer.headers[0].clone()),
            peer.initial_proof.clone()
        ));
        assert!(call
            .authorize(TransactionSource::External)
            .unwrap()
            .is_err());
    });
}

#[cfg(feature = "runtime-benchmarks")]
#[test]
fn frame_benchmarks_execute_real_proof_authorization_and_fund_paths() {
    for name in [
        "verify_storage_proof",
        "verify_finality",
        "register_chain",
        "submit_headers",
        "send",
        "receive",
        "forward",
        "acknowledge",
        "refund",
        "transfer_foreign",
        "authorize_receive",
    ] {
        Chain::new(*b"AA", 1)
            .run(|| crate::benchmarks::benchmarks::test_case::<Test>(name.as_bytes()).unwrap());
    }
}

#[test]
fn cc58_admission_requires_every_business_field_and_ignores_website() {
    let cn = *cc58::REGISTRY
        .iter()
        .find(|row| row.properties.country_code == "CN")
        .unwrap();
    let expected = RegisteredNetwork::from_entry(&cn).unwrap();
    let mut changed = cn;
    changed.description = "";
    assert_eq!(
        RegisteredNetwork::from_entry(&changed),
        Some(expected.clone()),
        "介绍不参与准入"
    );
    changed.properties.website = "";
    assert_eq!(
        RegisteredNetwork::from_entry(&changed),
        Some(expected.clone())
    );
    changed.properties.website = "https://different.invalid";
    assert_eq!(RegisteredNetwork::from_entry(&changed), Some(expected));
    for field in [
        "genesis",
        "symbol",
        "decimals",
        "name",
        "id",
        "protocol",
        "type",
        "country",
        "prefix",
        "transaction",
        "finality",
    ] {
        let mut row = cn;
        match field {
            "genesis" => row.properties.genesis_hash = None,
            "symbol" => row.properties.token_symbol = None,
            "decimals" => row.properties.token_decimals = None,
            "name" => row.name = "",
            "id" => row.id = "",
            "protocol" => row.protocol_id = "wrong",
            "type" => row.chain_type = "Development",
            "country" => row.properties.country_code = "",
            "prefix" => row.properties.cc58_format = 0,
            "transaction" => row.properties.signature_algorithms.transaction = &[],
            "finality" => row.properties.signature_algorithms.finality = &[],
            _ => unreachable!(),
        }
        assert!(RegisteredNetwork::from_entry(&row).is_none(), "{field}");
    }
    let mut us = *cc58::REGISTRY
        .iter()
        .find(|row| row.properties.country_code == "US")
        .unwrap();
    us.properties.genesis_hash = None;
    us.properties.token_decimals = None;
    assert!(RegisteredNetwork::from_entry(&us).is_none());
    us.properties.genesis_hash =
        Some("0x1111111111111111111111111111111111111111111111111111111111111111");
    us.properties.token_decimals = Some(0);
    assert_eq!(
        RegisteredNetwork::from_entry(&us).unwrap().genesis,
        H256::repeat_byte(0x11)
    );
    us.properties.token_decimals = Some(19);
    assert!(RegisteredNetwork::from_entry(&us).is_none());
    let mut row = cn;
    row.properties.genesis_hash =
        Some("0x0000000000000000000000000000000000000000000000000000000000000000");
    assert!(RegisteredNetwork::from_entry(&row).is_none());
    row = cn;
    row.properties.signature_algorithms.transaction = &["sr25519", "sr25519"];
    assert!(RegisteredNetwork::from_entry(&row).is_none());
    row.properties.signature_algorithms.finality = &["unknown"];
    assert!(RegisteredNetwork::from_entry(&row).is_none());
}

#[test]
fn wrong_actual_genesis_or_metadata_cannot_create_a_peer() {
    let mut local = Chain::new(*b"AA", 1);
    let peer = Chain::new(*b"BB", 2);
    local.run(|| {
        sp_io::storage::clear(b"cc58/test-registration-enabled");
        assert!(CrossChain::register_chain(
            signer(),
            Box::new(peer.headers[0].clone()),
            peer.initial_proof.clone()
        )
        .is_err());
        assert!(!Clients::<Test>::contains_key(peer.id));
        let expected = RegisteredNetwork {
            genesis: peer.id,
            country: *b"BB",
            decimals: 2,
            metadata: H256::repeat_byte(99),
        };
        install_registration_fixture(expected);
        assert_noop!(
            CrossChain::register_chain(
                signer(),
                Box::new(peer.headers[0].clone()),
                peer.initial_proof.clone()
            ),
            Error::<Test>::RegistrationMismatch
        );
        assert!(!Clients::<Test>::contains_key(peer.id));
        assert!(!Peers::<Test>::contains_key(peer.id));
        let mut wrong = RegisteredNetwork {
            genesis: peer.id,
            country: *b"BB",
            decimals: 2,
            metadata: test_metadata(*b"BB"),
        };
        wrong.genesis = H256::repeat_byte(7);
        sp_io::storage::set(&fixture_registration_key(peer.id), &wrong.encode());
        assert!(CrossChain::register_chain(
            signer(),
            Box::new(peer.headers[0].clone()),
            peer.initial_proof.clone()
        )
        .is_err());
        assert!(!VerifiedRegistrations::<Test>::contains_key(peer.id));
    });
}

#[test]
fn old_descriptor_without_proven_registration_hash_does_not_admit_funds() {
    let mut a = Chain::new(*b"AA", 1);
    let mut b = Chain::new(*b"BB", 2);
    a.sync(&mut b, vec![]);
    let id = b.id;
    a.run(|| {
        VerifiedRegistrations::<Test>::remove(id);
        assert_noop!(
            CrossChain::send(
                signer(),
                id,
                CrossChain::genesis().unwrap(),
                account(2),
                1000,
                100000
            ),
            Error::<Test>::RegistrationNotProven
        );
    });
}

/// 大额本币与不同精度外来币按发送链本币计费，不要求存在兑换池。 / Large native and differently denominated foreign sends pay local native fees without a pool.
#[test]
fn nominal_fees_use_issuer_precision_and_only_charge_sending_native_currency() {
    let mut a = Chain::new(*b"AA", 31);
    let mut b = Chain::new(*b"BB", 32);
    a.sync(&mut b, vec![]);
    b.sync(&mut a, vec![]);
    let (a_id, b_id) = (a.id, b.id);
    a.run(|| {
        assert_eq!(CrossChain::quote_fee(a_id, 100_000).unwrap(), 100);
        assert_ok!(CrossChain::send(
            signer(),
            b_id,
            a_id,
            account(1),
            100_000,
            100_000
        ));
    });
    assert_eq!(a.fees(), 100);
    assert_eq!(b.fees(), 0);
    let packet = a.packet(1);
    let proof = b.sync(&mut a, vec![CrossChain::outbound_key(1)]);
    b.run(|| {
        assert_ok!(CrossChain::receive(signer(), packet, proof));
    });
    assert_eq!(b.foreign(a_id, 1), 100_000);
    b.run(|| {
        // 接入证明已验证精度；测试仅改变隔离状态以覆盖18位精度。 / The fixture changes isolated state only to exercise verified 18-decimal precision.
        Peers::<Test>::mutate(a_id, |p| p.as_mut().unwrap().decimals = 18);
        let metadata = VerifiedRegistrations::<Test>::get(a_id).unwrap();
        install_registration_fixture(RegisteredNetwork {
            genesis: a_id,
            country: *b"AA",
            decimals: 18,
            metadata,
        });
        assert_eq!(
            CrossChain::quote_fee(a_id, 1_000_000_000_000_000_000_000).unwrap(),
            100
        );
        let before = (
            Balances::free_balance(account(1)),
            Balances::free_balance(account(99)),
            Assets::balance(ForeignAssets::<Test>::get(a_id).unwrap(), account(1)),
        );
        assert!(CrossChain::send(
            signer(),
            a_id,
            a_id,
            account(1),
            1_000_000_000_000_000_000_000,
            100_000
        )
        .is_err());
        assert_eq!(
            before,
            (
                Balances::free_balance(account(1)),
                Balances::free_balance(account(99)),
                Assets::balance(ForeignAssets::<Test>::get(a_id).unwrap(), account(1))
            )
        );
        assert_eq!(
            CrossChain::quote_fee(a_id, u128::MAX).unwrap(),
            genesis::core_const::calculate_transfer_fee(u128::MAX / 10u128.pow(16), false)
        );
    });
}

#[test]
fn authenticated_finality_rule_changes_only_after_the_boundary_proof() {
    use genesis::core_const::{FinalityRule, FINALITY_RULE_ENGINE};
    use sp_consensus_grandpa::{AuthorityId, ConsensusLog, ScheduledChange};

    let keys = (1..=44).map(|index| ed25519::Pair::from_seed(&[index; 32])).collect::<Vec<_>>();
    let roster = keys.iter().map(|pair| (AuthorityId::from(pair.public()), 1)).collect::<Vec<_>>();
    let genesis = ChainHeader::new(0, H256::zero(), H256::zero(), H256::zero(), Digest::default());
    let initial = ClientState {
        header: genesis.clone(),
        authorities: vec![roster[0].clone()].try_into().unwrap(),
        set_id: 0,
        pending: None,
        rule: FinalityRule::Standard,
    };
    let change = |parent: &ChainHeader, rule: FinalityRule| {
        let authority_change = ConsensusLog::<u32>::ScheduledChange(ScheduledChange {
            next_authorities: roster.clone(), delay: 0,
        });
        ChainHeader::new(parent.number() + 1, H256::zero(), H256::zero(), parent.hash(),
            Digest { logs: vec![
                sp_runtime::DigestItem::Consensus(sp_consensus_grandpa::GRANDPA_ENGINE_ID, authority_change.encode()),
                sp_runtime::DigestItem::Consensus(FINALITY_RULE_ENGINE, rule.encode()),
            ] })
    };
    let activation = change(&genesis, FinalityRule::Single);
    let headers = vec![activation.clone()].try_into().unwrap();
    assert!(proof::advance(&initial, &headers, &signed(&activation, &keys[1], 0)).is_err());
    let single = proof::advance(&initial, &headers, &signed(&activation, &keys[0], 0)).unwrap();
    assert_eq!(single.rule, FinalityRule::Single);
    let operation = change(&activation, FinalityRule::Operation);
    let headers = vec![operation.clone()].try_into().unwrap();
    let standard = proof::advance(&single, &headers, &signed(&operation, &keys[1], 1)).unwrap();
    assert_eq!(standard.rule, FinalityRule::Operation);
    let next = ChainHeader::new(3, H256::zero(), H256::zero(), operation.hash(), Digest::default());
    let headers = vec![next.clone()].try_into().unwrap();
    assert!(proof::advance(&standard, &headers, &signed(&next, &keys[1], 2)).is_err());
}
