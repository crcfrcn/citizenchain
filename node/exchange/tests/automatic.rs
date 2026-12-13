//! 两条FRAME链通过真实GRANDPA/trie证明执行自动转账和退款；仅RPC传输被隔离。 / Two FRAME chains execute automated transfers and refunds with real GRANDPA/trie proofs; only transport is isolated.
use crate::{
    chain::testing,
    transaction::{self, Service},
};
use codec::{DecodeAll, Encode};
use frame_support::{
    derive_impl, parameter_types,
    traits::{fungibles::Inspect, Currency, Everything, ExistenceRequirement},
};
use runtime::crosschain::{
    self as x,
    proof::{self, ChainHeader},
};
use sp_core::{ed25519, Pair, H256};
use sp_runtime::{
    traits::{Dispatchable, Header as _, IdentityLookup},
    AccountId32, BuildStorage,
};
use sp_state_machine::Backend as _;
use std::{cell::RefCell, rc::Rc};

type Block = frame_system::mocking::MockBlockU32<Mini>;
frame_support::construct_runtime!(pub enum Mini {
    System:frame_system=0,
    Balances:pallet_balances=1,
    Assets:pallet_assets=24,
    CrossChain:x=28,
});
#[derive_impl(frame_system::config_preludes::TestDefaultConfig)]
impl frame_system::Config for Mini {
    type Block = Block;
    type AccountId = AccountId32;
    type Lookup = IdentityLookup<AccountId32>;
    type AccountData = pallet_balances::AccountData<u128>;
    type BaseCallFilter = Everything;
}
#[derive_impl(pallet_balances::config_preludes::TestDefaultConfig)]
impl pallet_balances::Config for Mini {
    type Balance = u128;
    type AccountStore = System;
}
#[derive_impl(pallet_assets::config_preludes::TestDefaultConfig)]
impl pallet_assets::Config for Mini {
    type Balance = u128;
    type Currency = Balances;
    type CreateOrigin =
        frame_support::traits::AsEnsureOriginWithArg<frame_system::EnsureSigned<AccountId32>>;
    type ForceOrigin = frame_system::EnsureRoot<AccountId32>;
}
parameter_types! {pub static Country:[u8;2]=*b"AA";pub const Decimals:u8=2;}
pub struct Clock;
impl frame_support::traits::Time for Clock {
    type Moment = u64;
    fn now() -> u64 {
        sp_io::storage::get(&proof::storage_key(b"Timestamp", b"Now"))
            .map(|v| u64::decode_all(&mut &v[..]).unwrap())
            .unwrap_or(1000)
    }
}
pub struct Registration;
impl frame_support::traits::Get<H256> for Registration {
    fn get() -> H256 {
        let c = Country::get();
        let country = std::str::from_utf8(&c).unwrap();
        let id = format!("citizenchain-{}", country.to_ascii_lowercase());
        x::registration_metadata(
            &format!("CitizenChain{country}"),
            &id,
            "Live",
            &id,
            c,
            1,
            "TEST",
            2,
            x::TRANSACTION_ALGORITHMS,
            x::FINALITY_ALGORITHMS,
        )
    }
}
pub struct Charge;
impl primitives::fee_policy::OnchainFeeCharger<AccountId32, u128> for Charge {
    fn charge(
        who: &AccountId32,
        amount: u128,
        remark: bool,
    ) -> Result<u128, sp_runtime::DispatchError> {
        let fee = primitives::fee_policy::calculate_transfer_fee(amount, remark);
        <Balances as Currency<AccountId32>>::transfer(
            who,
            &account(99),
            fee,
            ExistenceRequirement::KeepAlive,
        )?;
        Ok(fee)
    }
}
impl x::Config for Mini {
    type Currency = Balances;
    type Assets = Assets;
    type Time = Clock;
    type Country = Country;
    type NativeDecimals = Decimals;
    type RegistrationMetadata = Registration;
    type FeeCharger = Charge;
    type WeightInfo = ();
}
fn pair() -> sp_core::sr25519::Pair {
    sp_core::sr25519::Pair::from_seed(&[7; 32])
}
fn account(n: u8) -> AccountId32 {
    if n == 1 {
        pair().public().0.into()
    } else {
        [n; 32].into()
    }
}
struct State {
    header: ChainHeader,
    backend: sp_state_machine::InMemoryBackend<sp_core::Blake2Hasher>,
    body: Vec<String>,
    justification: Option<Vec<u8>>,
}
struct Chain {
    ext: sp_io::TestExternalities,
    country: [u8; 2],
    authority: ed25519::Pair,
    id: H256,
    states: Vec<State>,
    user_submissions: Vec<String>,
}
impl Chain {
    fn new(country: [u8; 2], seed: u8) -> Self {
        Country::set(country);
        let authority = ed25519::Pair::from_seed(&[seed; 32]);
        let mut storage = frame_system::GenesisConfig::<Mini>::default()
            .build_storage()
            .unwrap();
        pallet_balances::GenesisConfig::<Mini> {
            balances: vec![
                (account(1), 1_000_000),
                (account(2), 1000),
                (account(99), 1),
            ],
            dev_accounts: None,
        }
        .assimilate_storage(&mut storage)
        .unwrap();
        x::GenesisConfig::<Mini>::default()
            .assimilate_storage(&mut storage)
            .unwrap();
        storage
            .top
            .insert(b"cc58/test-registration-enabled".to_vec(), vec![1]);
        storage.top.insert(
            proof::storage_key(b"Grandpa", b"Authorities"),
            vec![(
                sp_consensus_grandpa::AuthorityId::from(authority.public()),
                1u64,
            )]
            .encode(),
        );
        let mut ext: sp_io::TestExternalities = storage.into();
        let backend = ext.as_backend();
        let header = ChainHeader::new(
            0,
            H256::zero(),
            *backend.root(),
            H256::zero(),
            Default::default(),
        );
        let id = header.hash();
        ext.execute_with(|| {
            frame_system::BlockHash::<Mini>::insert(0u32, id);
            System::set_block_number(1);
        });
        Self {
            ext,
            country,
            authority,
            id,
            states: vec![State {
                header,
                backend,
                body: vec![],
                justification: None,
            }],
            user_submissions: vec![],
        }
    }
    fn run<R>(&mut self, f: impl FnOnce() -> R) -> R {
        Country::set(self.country);
        self.ext.execute_with(f)
    }
    fn state(&self, hash: H256) -> Result<&State, String> {
        self.states
            .iter()
            .find(|s| s.header.hash() == hash)
            .ok_or_else(|| "unknown isolated state".into())
    }
    fn read(&self, key: &[u8], hash: H256) -> Result<Option<Vec<u8>>, String> {
        self.state(hash)?
            .backend
            .storage(key)
            .map_err(|e| e.to_string())
    }
    fn submit(&mut self, encoded: &str, time: Option<u64>) -> Result<H256, String> {
        let bytes = hex::decode(encoded.trim_start_matches("0x")).map_err(|e| e.to_string())?;
        let tx =
            runtime::UncheckedExtrinsic::decode_all(&mut &bytes[..]).map_err(|e| e.to_string())?;
        let is_user = matches!(
            &tx.0.function,
            runtime::RuntimeCall::CrossChain(
                x::Call::send { .. } | x::Call::transfer_foreign { .. }
            )
        );
        let call = match tx.0.function {
            runtime::RuntimeCall::CrossChain(call) => RuntimeCall::CrossChain(
                x::Call::<Mini>::decode_all(&mut &call.encode()[..]).map_err(|e| e.to_string())?,
            ),
            runtime::RuntimeCall::System(frame_system::Call::remark { remark }) => {
                RuntimeCall::System(frame_system::Call::remark { remark })
            }
            _ => return Err("unsupported isolated call".into()),
        };
        let number = self.states.len() as u32;
        let parent = self.states.last().unwrap().header.hash();
        let previous_time = self.run(<Clock as frame_support::traits::Time>::now);
        let time = time
            .unwrap_or(u64::from(number) * 1000)
            .max(previous_time + 1);
        self.run(|| {
            System::set_block_number(number);
            System::reset_events();
            sp_io::storage::set(&proof::storage_key(b"Timestamp", b"Now"), &time.encode());
            System::note_finished_initialize();
            if is_user {
                frame_system::Account::<Mini>::mutate(account(1), |a| a.nonce += 1);
            }
            let origin = if is_user {
                RuntimeOrigin::signed(account(1))
            } else {
                frame_system::RawOrigin::Authorized.into()
            };
            let result = call.dispatch(origin);
            let event = if result.is_ok() {
                frame_system::Event::<Mini>::ExtrinsicSuccess {
                    dispatch_info: Default::default(),
                }
            } else {
                frame_system::Event::<Mini>::ExtrinsicFailed {
                    dispatch_error: result.err().unwrap().error,
                    dispatch_info: Default::default(),
                }
            };
            System::deposit_event(event);
        });
        let backend = self.ext.as_backend();
        let header = ChainHeader::new(
            number,
            H256::zero(),
            *backend.root(),
            parent,
            Default::default(),
        );
        let precommit = finality_grandpa::Precommit {
            target_hash: header.hash(),
            target_number: number,
        };
        let signature = self
            .authority
            .sign(&sp_consensus_grandpa::localized_payload(
                1,
                0,
                &finality_grandpa::Message::Precommit(precommit.clone()),
            ))
            .into();
        let justification = bp_header_chain::justification::GrandpaJustification::<ChainHeader> {
            round: 1,
            commit: finality_grandpa::Commit {
                target_hash: header.hash(),
                target_number: number,
                precommits: vec![finality_grandpa::SignedPrecommit {
                    precommit,
                    signature,
                    id: self.authority.public().into(),
                }],
            },
            votes_ancestries: vec![],
        }
        .encode();
        let hash = header.hash();
        self.states.push(State {
            header,
            backend,
            body: vec![encoded.to_string()],
            justification: Some(justification),
        });
        if is_user {
            self.user_submissions.push(encoded.to_string());
        }
        transaction::signed_hash(encoded).map(|_| hash)
    }
    fn rpc(
        &mut self,
        method: &str,
        params: serde_json::Value,
    ) -> Result<serde_json::Value, String> {
        let latest = self.states.last().unwrap().header.hash();
        let get_hash = |value: &serde_json::Value| {
            value
                .as_str()
                .ok_or("hash")
                .and_then(|s| s.parse::<H256>().map_err(|_| "hash"))
        };
        Ok(match method {
            "chain_getBlockHash" => serde_json::json!(self
                .states
                .get(params[0].as_u64().ok_or("height")? as usize)
                .ok_or("height")?
                .header
                .hash()),
            "chain_getHeader" => serde_json::json!(self.state(get_hash(&params[0])?)?.header),
            "chain_getFinalizedHead" => serde_json::json!(latest),
            "chain_getBlock" => {
                let state = self.state(get_hash(&params[0])?)?;
                let justifications = state.justification.as_ref().map(|p| {
                    sp_runtime::Justifications::from((proof::GRANDPA_ENGINE_ID, p.clone()))
                });
                serde_json::json!({"block":{"extrinsics":state.body},"justifications":justifications})
            }
            "state_getMetadata" => serde_json::json!(format!(
                "0x{}",
                hex::encode(Vec::<u8>::from(Mini::metadata()))
            )),
            "state_getRuntimeVersion" => {
                serde_json::json!({"specVersion":1,"transactionVersion":1})
            }
            "state_getStorage" => {
                let key = hex::decode(params[0].as_str().ok_or("key")?.trim_start_matches("0x"))
                    .map_err(|e| e.to_string())?;
                let at = params
                    .get(1)
                    .filter(|v| !v.is_null())
                    .map(get_hash)
                    .transpose()?
                    .unwrap_or(latest);
                serde_json::json!(self
                    .read(&key, at)?
                    .map(|b| format!("0x{}", hex::encode(b))))
            }
            "state_getReadProof" => {
                let at = get_hash(&params[1])?;
                let keys = params[0]
                    .as_array()
                    .ok_or("keys")?
                    .iter()
                    .map(|v| {
                        hex::decode(v.as_str().ok_or("key")?.trim_start_matches("0x"))
                            .map_err(|_| "key")
                    })
                    .collect::<Result<Vec<_>, _>>()?;
                let proof = sp_state_machine::prove_read_on_trie_backend::<
                    _,
                    sp_core::Blake2Hasher,
                    _,
                >(&self.state(at)?.backend, keys)
                .map_err(|e| e.to_string())?;
                serde_json::json!({"at":at,"proof":proof.into_nodes().into_iter().map(|b|format!("0x{}",hex::encode(b))).collect::<Vec<_>>()})
            }
            "system_accountNextIndex" => {
                serde_json::json!(self.run(|| System::account_nonce(account(1))))
            }
            "state_call" => {
                let input =
                    hex::decode(params[1].as_str().ok_or("input")?.trim_start_matches("0x"))
                        .map_err(|e| e.to_string())?;
                let (origin, amount) =
                    <(H256, u128)>::decode_all(&mut &input[..]).map_err(|e| e.to_string())?;
                let fee = self.run(|| CrossChain::quote_fee(origin, amount));
                serde_json::json!(format!("0x{}", hex::encode(fee.encode())))
            }
            "author_submitExtrinsic" => {
                let raw = params[0].as_str().ok_or("extrinsic")?;
                self.submit(raw, None)?;
                serde_json::json!(transaction::signed_hash(raw)?)
            }
            _ => return Err(format!("unexpected isolated RPC {method}")),
        })
    }
}

fn automatic_case(refund: bool) {
    let nodes = Rc::new(RefCell::new(vec![
        Chain::new(*b"AA", if refund { 41 } else { 31 }),
        Chain::new(*b"BB", if refund { 42 } else { 32 }),
    ]));
    let a = nodes.borrow()[0].id;
    let b = nodes.borrow()[1].id;
    let root = std::env::temp_dir().join(format!(
        "citizenchain-auto-frame-{}-{}",
        std::process::id(),
        if refund { 41 } else { 31 }
    ));
    std::fs::create_dir_all(&root).unwrap();
    let root = root.canonicalize().unwrap();
    let mut service = Service::new(root.join("journal.json"), a).unwrap();
    let source_url = service.local_url.clone();
    let transport = nodes.clone();
    let requested = Rc::new(RefCell::new(Vec::new()));
    let calls = requested.clone();
    testing::with_networks(
        vec![
            (a, "https://isolated-a".into()),
            (b, "https://isolated-b".into()),
        ],
        || {
            testing::with_rpc(
                move |url, method, params| {
                    let index = if url == source_url || url == "https://isolated-a" {
                        0
                    } else if url == "https://isolated-b" {
                        1
                    } else {
                        return Err("unselected network contacted".into());
                    };
                    calls.borrow_mut().push(url.to_string());
                    transport.borrow_mut()[index].rpc(method, params)
                },
                || {
                    for _ in 0..20 {
                        if service.prepare_step(b, a).unwrap() {
                            break;
                        }
                        service.tick();
                    }
                    assert!(
                        service.prepare_step(b, a).unwrap(),
                        "selected peers must be automatically registered"
                    );
                    let from = (nodes.borrow()[0].states.len() - 1) as u32;
                    let req = crate::transfer::prepare(
                        &service.local_url,
                        H256::from(pair().public().0),
                        Some(b),
                        Some(a),
                        H256::from([2; 32]),
                        1000,
                        Some(if refund { 10_000 } else { 1_000_000 }),
                    )
                    .unwrap();
                    let material = runtime::transaction::build_signing_material_from_call(
                        transaction::decode_request(&req).unwrap(),
                        a,
                        req.nonce,
                        1,
                        1,
                    );
                    let sig = runtime::transaction::sign_material_with_pair(&material, &pair());
                    let raw =
                        transaction::assemble(&req, &format!("0x{}", hex::encode(sig.0))).unwrap();
                    let hash = service.track(&req, &raw, from).unwrap();
                    nodes.borrow_mut()[0]
                        .rpc("author_submitExtrinsic", serde_json::json!([raw]))
                        .unwrap();
                    // 重启在源链扣款之后发生，恢复只使用已保存的那一笔签名。
                    service.stop();
                    service = Service::new(root.join("journal.json"), a).unwrap();
                    if refund {
                        let remark = runtime::RuntimeCall::System(frame_system::Call::remark {
                            remark: vec![1],
                        });
                        let material =
                            runtime::transaction::build_signing_material_from_call(remark, b, 0, 1, 1);
                        let sig = runtime::transaction::sign_material_with_pair(&material, &pair());
                        let tx = runtime::transaction::assemble_signed_extrinsic(
                            material,
                            pair().public(),
                            sig,
                        );
                        nodes.borrow_mut()[1]
                            .submit(&runtime::transaction::signed_extrinsic_hex(&tx), Some(200_000))
                            .unwrap();
                    }
                    for _ in 0..80 {
                        service.tick();
                        let result = service.result(&hash).unwrap().unwrap();
                        if result["state"] != "pending" {
                            break;
                        }
                    }
                    let result = service.result(&hash).unwrap().unwrap();
                    assert_eq!(
                        result["state"],
                        if refund { "failed" } else { "finalized" },
                        "{result:?}; chains={:?}",
                        nodes
                            .borrow_mut()
                            .iter_mut()
                            .map(|n| (
                                n.country,
                                n.states.len(),
                                n.ext.execute_with(|| (
                                    x::Outbound::<Mini>::iter().collect::<Vec<_>>(),
                                    x::Receipts::<Mini>::iter().collect::<Vec<_>>(),
                                    x::Clients::<Mini>::iter()
                                        .map(|(id, c)| (id, *c.header.number()))
                                        .collect::<Vec<_>>()
                                ))
                            ))
                            .collect::<Vec<_>>()
                    );
                    assert_eq!(result["refunded"], refund);
                    assert_eq!(nodes.borrow()[0].user_submissions, vec![raw]);
                    let mut nodes = nodes.borrow_mut();
                    assert_eq!(
                        nodes[0].run(|| Balances::free_balance(account(1))),
                        if refund { 999_990 } else { 998_990 }
                    );
                    assert_eq!(nodes[0].run(|| Balances::free_balance(account(99))), 11);
                    assert!(nodes[0].run(|| x::Outbound::<Mini>::get(1)).is_none());
                    assert_eq!(
                        nodes[1].run(|| x::ForeignAssets::<Mini>::get(a)
                            .map(|id| <Assets as Inspect<AccountId32>>::balance(id, &account(2)))
                            .unwrap_or(0)),
                        if refund { 0 } else { 1000 }
                    );
                },
            )
        },
    );
    service.stop();
    std::fs::remove_dir_all(root).unwrap();
    assert!(requested
        .borrow()
        .iter()
        .all(|u| u == &format!("node://{:x}/", a)
            || u == "https://isolated-a"
            || u == "https://isolated-b"));
}
#[test]
fn automated_transfer_and_restart_use_real_finality_and_storage_proofs() {
    automatic_case(false);
}
#[test]
fn automated_expiry_refunds_principal_only_after_verified_nonreceipt() {
    automatic_case(true);
}

#[test]
fn foreign_asset_uses_only_selected_destination_and_its_issuer_then_settles_parent() {
    let nodes = Rc::new(RefCell::new(vec![
        Chain::new(*b"AA", 51),
        Chain::new(*b"BB", 52),
        Chain::new(*b"CC", 53),
    ]));
    let ids = nodes.borrow().iter().map(|n| n.id).collect::<Vec<_>>();
    let root = std::env::temp_dir().join(format!("citizenchain-auto-three-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    let root = root.canonicalize().unwrap();
    let networks = ids
        .iter()
        .enumerate()
        .map(|(i, id)| (*id, format!("https://isolated-{i}")))
        .collect();
    let transport = nodes.clone();
    let known = ids.clone();
    testing::with_networks(networks, || {
        testing::with_rpc(
            move |url, method, params| {
                let index = known
                    .iter()
                    .enumerate()
                    .find(|(i, id)| {
                        url == format!("https://isolated-{i}") || url == format!("node://{id:x}/")
                    })
                    .map(|(i, _)| i)
                    .ok_or("unselected network contacted")?;
                transport.borrow_mut()[index].rpc(method, params)
            },
            || {
                for (source, destination, recipient, amount) in
                    [(0, 1, account(1), 1000u128), (1, 2, account(2), 400u128)]
                {
                    let service =
                        Service::new(root.join(format!("{source}.json")), ids[source]).unwrap();
                    for _ in 0..60 {
                        if service.prepare_step(ids[destination], ids[0]).unwrap() {
                            break;
                        }
                    }
                    assert!(service.prepare_step(ids[destination], ids[0]).unwrap());
                    let request = crate::transfer::prepare(
                        &service.local_url,
                        H256::from(pair().public().0),
                        Some(ids[destination]),
                        Some(ids[0]),
                        H256::from_slice(recipient.as_ref()),
                        amount,
                        Some(10_000_000),
                    )
                    .unwrap();
                    let material = transaction::material(&request).unwrap();
                    let sig = runtime::transaction::sign_material_with_pair(&material, &pair());
                    let raw = transaction::assemble(&request, &format!("0x{}", hex::encode(sig.0)))
                        .unwrap();
                    let from = (nodes.borrow()[source].states.len() - 1) as u32;
                    let hash = service.track(&request, &raw, from).unwrap();
                    nodes.borrow_mut()[source]
                        .rpc("author_submitExtrinsic", serde_json::json!([raw]))
                        .unwrap();
                    for _ in 0..160 {
                        service.tick();
                        if service.result(&hash).unwrap().unwrap()["state"] != "pending" {
                            break;
                        }
                    }
                    let result = service.result(&hash).unwrap().unwrap();
                    assert_eq!(result["state"], "finalized", "{result:?}");
                    assert_eq!(nodes.borrow()[source].user_submissions, vec![raw]);
                    service.stop();
                }
                let mut nodes = nodes.borrow_mut();
                assert_eq!(
                    nodes[1].run(|| <Assets as Inspect<AccountId32>>::balance(
                        x::ForeignAssets::<Mini>::get(ids[0]).unwrap(),
                        &account(1)
                    )),
                    600
                );
                assert_eq!(
                    nodes[2].run(|| <Assets as Inspect<AccountId32>>::balance(
                        x::ForeignAssets::<Mini>::get(ids[0]).unwrap(),
                        &account(2)
                    )),
                    400
                );
                for node in &mut *nodes {
                    assert_eq!(node.run(|| x::Outbound::<Mini>::iter().count()), 0);
                }
            },
        )
    });
    std::fs::remove_dir_all(root).unwrap();
}
