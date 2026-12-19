//! FRAME测量实际证明、授权与资金路径；复用SDK证明资料和协议调用。 / FRAME measures the actual certificate, authorization and fund path; reuse SDK certification data and protocol calls.
use crate::proof::{self, ChainHeader, ClientState, EncodedProof};
use crate::{
    install_registration_fixture, LocalRegistrationHash, RegisteredNetwork, VerifiedRegistrations,
};
use crate::{
    Call, Clients, Config, Descriptor, ForeignAssets, LocalDescriptor, NextForeignId, NextNonce,
    Outbound, Outgoing, Packet, PacketId, Pallet, Peers, Receipt, Receipts, MODULE_ID,
};
use alloc::boxed::Box;
use alloc::vec;
use codec::Encode;
use frame_benchmarking::v2::*;
use frame_support::traits::{
    fungibles::{Create, Mutate},
    Currency, Get,
};
use frame_system::{pallet_prelude::BlockNumberFor, RawOrigin};
use proof::data;
use sp_core::H256;
use sp_runtime::traits::{SaturatedConversion, Zero};
use sp_runtime::{
    traits::{AccountIdConversion, Header as _},
    AccountId32,
};

fn local<T: Config>() -> H256 {
    let id = H256::repeat_byte(9);
    frame_system::Pallet::<T>::set_block_number(1u32.saturated_into());
    frame_system::BlockHash::<T>::insert(BlockNumberFor::<T>::zero(), id);
    LocalDescriptor::<T>::put(Descriptor {
        version: 1,
        country: T::Country::get(),
        decimals: 2,
    });
    NextForeignId::<T>::put(u32::MAX);
    LocalRegistrationHash::<T>::put(T::RegistrationMetadata::get());
    id
}
fn descriptor<T: Config>() -> Descriptor {
    Descriptor {
        version: 1,
        country: if T::Country::get() == *b"ZZ" {
            *b"YY"
        } else {
            *b"ZZ"
        },
        decimals: 2,
    }
}
fn admit<T: Config>(id: H256) {
    let desc = descriptor::<T>();
    let metadata = T::RegistrationMetadata::get();
    install_registration_fixture(RegisteredNetwork {
        genesis: id,
        country: desc.country,
        decimals: desc.decimals,
        metadata,
    });
    VerifiedRegistrations::<T>::insert(id, metadata);
}
fn client<T: Config>(root: H256, count: u32) -> (H256, ClientState) {
    let header = ChainHeader::new(0, H256::zero(), root, H256::zero(), Default::default());
    let id = header.hash();
    let state = ClientState {
        header,
        authorities: data::authorities(count),
        set_id: 0,
        pending: None,
        rule: genesis::core_const::FinalityRule::Standard,
    };
    Clients::<T>::insert(id, &state);
    Peers::<T>::insert(id, descriptor::<T>());
    admit::<T>(id);
    (id, state)
}
fn quantity<T: Config>() -> u128 {
    T::Currency::minimum_balance()
        .saturating_mul(10)
        .saturating_add(1000)
}
fn fund<T: Config>(who: &AccountId32) {
    drop(T::Currency::make_free_balance_be(
        who,
        quantity::<T>()
            .saturating_mul(100)
            .saturating_add(genesis::core_const::calculate_transfer_fee(quantity::<T>(), false)),
    ));
}
fn packet<T: Config>(source: H256, origin: H256, destination: H256) -> Packet {
    Packet {
        id: PacketId { source, nonce: 1 },
        target: Pallet::<T>::genesis().unwrap(),
        destination,
        origin,
        sender: [1; 32].into(),
        recipient: [2; 32].into(),
        amount: quantity::<T>(),
        expires_at: u64::MAX - 1,
    }
}
fn install_outgoing<T: Config>(receipt: Option<Receipt>, expiry: bool) -> (u64, EncodedProof) {
    let id = local::<T>();
    let peer = H256::repeat_byte(7);
    let mut p = packet::<T>(id, id, peer);
    p.target = peer;
    let time = proof::storage_key(b"Timestamp", b"Now");
    let key = Pallet::<T>::receipt_key(p.id);
    let mut entries = vec![(
        time.clone(),
        (if expiry { u64::MAX } else { 0u64 }).encode(),
    )];
    if let Some(receipt) = receipt {
        entries.push((key.clone(), receipt.encode()));
    }
    let (root, proof) = data::state(&entries, &[key, time], 0);
    Clients::<T>::insert(
        peer,
        ClientState {
            header: ChainHeader::new(1, H256::zero(), root, H256::zero(), Default::default()),
            authorities: data::authorities(1),
            set_id: 0,
            pending: None,
            rule: genesis::core_const::FinalityRule::Standard,
        },
    );
    Peers::<T>::insert(peer, descriptor::<T>());
    admit::<T>(peer);
    Outbound::<T>::insert(
        1,
        Outgoing {
            packet: p,
            parent: None,
        },
    );
    fund::<T>(&Pallet::<T>::reserve(peer));
    (1, proof)
}
#[benchmarks]
pub(crate) mod benchmarks {
    use super::*;
    #[benchmark]
    fn verify_storage_proof(b: Linear<0, 2040>) {
        let key = b"benchmark".to_vec();
        let (root, encoded) = data::state(
            &[(key.clone(), vec![1; 128])],
            &[key.clone()],
            b as usize * 1024,
        );
        #[block]
        {
            let mut checker = proof::checker(root, &encoded).unwrap();
            assert!(checker.read_value(&key).unwrap().is_some());
        }
    }
    #[benchmark]
    fn verify_finality(h: Linear<1, 1024>, a: Linear<1, 2048>) {
        let state = ClientState {
            header: ChainHeader::new(
                0,
                H256::zero(),
                H256::zero(),
                H256::zero(),
                Default::default(),
            ),
            authorities: data::authorities(a),
            set_id: 0,
            pending: None,
            rule: genesis::core_const::FinalityRule::Standard,
        };
        let headers = data::headers(&state.header, h, H256::repeat_byte(3));
        let encoded = data::justification(headers.last().unwrap(), a, 0);
        #[block]
        {
            assert_eq!(
                *proof::advance(&state, &headers, &encoded)
                    .unwrap()
                    .header
                    .number(),
                h
            );
        }
    }
    #[benchmark]
    fn register_chain() {
        local::<T>();
        let auth = proof::storage_key(b"Grandpa", b"Authorities");
        let desc = proof::storage_key(b"CrossChain", b"LocalDescriptor");
        let metadata_key = proof::storage_key(b"CrossChain", b"LocalRegistrationHash");
        let (root, proof) = data::state(
            &[
                (
                    auth.clone(),
                    data::authorities(proof::MAX_AUTHORITIES).encode(),
                ),
                (desc.clone(), descriptor::<T>().encode()),
                (
                    metadata_key.clone(),
                    T::RegistrationMetadata::get().encode(),
                ),
            ],
            &[auth, desc, metadata_key],
            0,
        );
        let genesis = Box::new(ChainHeader::new(
            0,
            H256::zero(),
            root,
            H256::zero(),
            Default::default(),
        ));
        let id = genesis.hash();
        admit::<T>(id);
        #[extrinsic_call]
        _(RawOrigin::Authorized, genesis, proof);
        assert!(Peers::<T>::contains_key(id));
    }
    #[benchmark]
    fn submit_headers() {
        local::<T>();
        let key = proof::storage_key(b"CrossChain", b"LocalDescriptor");
        let metadata_key = proof::storage_key(b"CrossChain", b"LocalRegistrationHash");
        let (root, state_proof) = data::state(
            &[
                (key.clone(), descriptor::<T>().encode()),
                (
                    metadata_key.clone(),
                    T::RegistrationMetadata::get().encode(),
                ),
            ],
            &[key, metadata_key],
            0,
        );
        let (chain, state) = client::<T>(root, proof::MAX_AUTHORITIES);
        let headers = data::headers(&state.header, proof::MAX_HEADERS, root);
        let justification = data::justification(headers.last().unwrap(), proof::MAX_AUTHORITIES, 0);
        #[extrinsic_call]
        _(
            RawOrigin::Authorized,
            chain,
            headers,
            justification,
            state_proof,
        );
        assert_eq!(
            *Clients::<T>::get(chain).unwrap().header.number(),
            proof::MAX_HEADERS
        );
    }
    #[benchmark]
    fn send() {
        local::<T>();
        let who: AccountId32 = whitelisted_caller();
        fund::<T>(&who);
        let destination = H256::repeat_byte(7);
        Peers::<T>::insert(destination, descriptor::<T>());
        admit::<T>(destination);
        let origin = Pallet::<T>::genesis().unwrap();
        let amount = quantity::<T>();
        #[extrinsic_call]
        _(
            RawOrigin::Signed(who),
            destination,
            origin,
            [2; 32].into(),
            amount,
            u64::MAX - 1,
        );
        assert_eq!(NextNonce::<T>::get(), 1);
    }
    #[benchmark]
    fn receive() {
        let id = local::<T>();
        let source = H256::repeat_byte(7);
        let packet = packet::<T>(source, source, id);
        let key = Pallet::<T>::outbound_key(1);
        let (root, proof) = data::state(
            &[(
                key.clone(),
                Outgoing {
                    packet: packet.clone(),
                    parent: None,
                }
                .encode(),
            )],
            &[key],
            0,
        );
        Clients::<T>::insert(
            source,
            ClientState {
                header: ChainHeader::new(1, H256::zero(), root, H256::zero(), Default::default()),
                authorities: data::authorities(1),
                set_id: 0,
                pending: None,
                rule: genesis::core_const::FinalityRule::Standard,
            },
        );
        Peers::<T>::insert(source, descriptor::<T>());
        admit::<T>(source);
        let packet_id = packet.id;
        #[extrinsic_call]
        _(RawOrigin::Authorized, packet, proof);
        assert_eq!(Receipts::<T>::get(packet_id), Some(Receipt::Success));
    }
    #[benchmark]
    fn forward() {
        let local = local::<T>();
        let source = H256::repeat_byte(7);
        let destination = H256::repeat_byte(8);
        let packet = packet::<T>(source, local, destination);
        let key = Pallet::<T>::outbound_key(1);
        let (root, proof) = data::state(
            &[(
                key.clone(),
                Outgoing {
                    packet: packet.clone(),
                    parent: None,
                }
                .encode(),
            )],
            &[key],
            0,
        );
        Clients::<T>::insert(
            source,
            ClientState {
                header: ChainHeader::new(1, H256::zero(), root, H256::zero(), Default::default()),
                authorities: data::authorities(1),
                set_id: 0,
                pending: None,
                rule: genesis::core_const::FinalityRule::Standard,
            },
        );
        Peers::<T>::insert(source, descriptor::<T>());
        admit::<T>(source);
        Peers::<T>::insert(destination, descriptor::<T>());
        admit::<T>(destination);
        fund::<T>(&Pallet::<T>::reserve(source));
        let id = packet.id;
        #[block]
        {
            Pallet::<T>::receive(RawOrigin::Authorized.into(), packet, proof).unwrap();
        }
        assert!(matches!(
            Receipts::<T>::get(id),
            Some(Receipt::Forwarded(_))
        ));
    }
    #[benchmark]
    fn acknowledge() {
        let (nonce, proof) = install_outgoing::<T>(Some(Receipt::Success), false);
        #[extrinsic_call]
        _(RawOrigin::Authorized, nonce, proof);
        assert!(!Outbound::<T>::contains_key(nonce));
    }
    #[benchmark]
    fn refund() {
        let (nonce, proof) = install_outgoing::<T>(None, true);
        #[extrinsic_call]
        _(RawOrigin::Authorized, nonce, proof);
        assert!(!Outbound::<T>::contains_key(nonce));
    }
    #[benchmark]
    fn transfer_foreign() {
        local::<T>();
        let from: AccountId32 = whitelisted_caller();
        fund::<T>(&from);
        let origin = H256::repeat_byte(7);
        Peers::<T>::insert(origin, descriptor::<T>());
        admit::<T>(origin);
        let asset = u32::MAX;
        T::Assets::create(asset, MODULE_ID.into_account_truncating(), true, 1).unwrap();
        ForeignAssets::<T>::insert(origin, asset);
        let amount = quantity::<T>();
        T::Assets::mint_into(asset, &from, amount).unwrap();
        #[extrinsic_call]
        _(RawOrigin::Signed(from), origin, [2; 32].into(), amount);
    }
    #[benchmark]
    fn authorize_receive() {
        use frame_support::traits::Authorize;
        let local = local::<T>();
        let source = H256::repeat_byte(7);
        let packet = packet::<T>(source, source, local);
        let key = Pallet::<T>::outbound_key(1);
        let (root, proof) = data::state(
            &[(
                key.clone(),
                Outgoing {
                    packet: packet.clone(),
                    parent: None,
                }
                .encode(),
            )],
            &[key],
            0,
        );
        Clients::<T>::insert(
            source,
            ClientState {
                header: ChainHeader::new(1, H256::zero(), root, H256::zero(), Default::default()),
                authorities: data::authorities(1),
                set_id: 0,
                pending: None,
                rule: genesis::core_const::FinalityRule::Standard,
            },
        );
        Peers::<T>::insert(source, descriptor::<T>());
        admit::<T>(source);
        let id = packet.id;
        let call = Call::<T>::receive { packet, proof };
        #[block]
        {
            assert!(call
                .authorize(sp_runtime::transaction_validity::TransactionSource::External)
                .unwrap()
                .is_ok());
        }
        assert!(!Receipts::<T>::contains_key(id));
    }
    #[cfg(test)]
    pub(crate) fn test_case<T: Config>(name: &[u8]) -> Result<(), BenchmarkError> {
        Pallet::<T>::test_bench_by_name(name)
    }
}
