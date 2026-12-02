//! 28号公民链互通模块：动态链登记、最终性验收和按发行链结算资产。 / CitizenChain interoperability module 28: dynamic chain registration, finality verification, and asset settlement by issuing chain.
#![cfg_attr(not(feature = "std"), no_std)]
extern crate alloc;
use alloc::boxed::Box;
use alloc::vec::Vec;
use codec::{Decode, DecodeAll, DecodeWithMemTracking, Encode, MaxEncodedLen};
use frame_support::{
    pallet_prelude::*,
    traits::{
        fungibles::{Create, Inspect, Mutate},
        tokens::{Fortitude, Precision, Preservation},
        Currency, ExistenceRequirement, Time,
    },
    transactional, PalletId,
};
use primitives::cid::code::CountryCode;
use scale_info::TypeInfo;
use sp_core::H256;
use sp_runtime::{
    traits::{AccountIdConversion, Header as HeaderT},
    AccountId32,
};
#[cfg(feature = "runtime-benchmarks")]
#[path = "../tests/benchmarks.rs"]
mod benchmarks;
pub mod proof;
pub mod weights;
pub use pallet::*;
use proof::{ChainHeader, ClientState, EncodedProof, Headers};
use weights::WeightInfo;

pub const PROTOCOL_VERSION: u16 = 1;
const MODULE_ID: PalletId = PalletId(*b"cc/xfer!");

/// 原生签名能力声明；链上阶段策略仍决定当前允许的算法。 / Native signature capability declaration; the on-chain stage strategy still determines the currently allowed algorithm.
pub const TRANSACTION_ALGORITHMS: &[&str] = &["sr25519", "ml-dsa-65"];
/// 当前互通协议复用GRANDPA的Ed25519最终性。 / The current interoperability protocol reuses the Ed25519 finality of GRANDPA.
pub const FINALITY_ALGORITHMS: &[&str] = &["ed25519"];

/// 只包含准入业务字段；介绍、网站和单独核对的创世哈希均不进入摘要。 / Only the access business field is included; the introduction, website and separately checked creation hash do not enter the summary.
#[allow(clippy::too_many_arguments)]
pub fn registration_metadata(
    name: &str,
    id: &str,
    chain_type: &str,
    protocol_id: &str,
    country: CountryCode,
    prefix: u16,
    symbol: &str,
    decimals: u8,
    transaction: &[&str],
    finality: &[&str],
) -> H256 {
    let mut transaction = transaction.to_vec();
    transaction.sort_unstable();
    let mut finality = finality.to_vec();
    finality.sort_unstable();
    sp_io::hashing::blake2_256(
        &(
            b"CitizenChain/registration/v1".as_slice(),
            name,
            id,
            chain_type,
            protocol_id,
            country,
            prefix,
            symbol,
            decimals,
            transaction,
            finality,
        )
            .encode(),
    )
    .into()
}

/// CC58条目的确定性准入投影，不复制或维护另一份国家名单。 / The deterministic access projection of CC58 entries does not copy or maintain another country list.
#[derive(Clone, Encode, Decode, DecodeWithMemTracking, PartialEq, Eq, Debug)]
pub struct RegisteredNetwork {
    pub genesis: H256,
    pub country: CountryCode,
    pub decimals: u8,
    pub metadata: H256,
}
impl RegisteredNetwork {
    pub fn from_entry(entry: &cc58::RegistryEntry) -> Option<Self> {
        use core::str::FromStr;
        let country: CountryCode = entry.properties.country_code.as_bytes().try_into().ok()?;
        if !country.iter().all(u8::is_ascii_uppercase) {
            return None;
        }
        let expected_name = alloc::format!("CitizenChain{}", entry.properties.country_code);
        let expected_id =
            alloc::format!("citizenchain-{}", entry.properties.country_code.to_ascii_lowercase());
        if entry.name != expected_name
            || entry.id != expected_id
            || entry.protocol_id != expected_id
            || entry.chain_type != "Live"
        {
            return None;
        }
        let p = &entry.properties;
        if !(1..=cc58::CHINA_PREFIX).contains(&p.cc58_format)
            || (country == primitives::cid::code::COUNTRY_CN)
                != (p.cc58_format == cc58::CHINA_PREFIX)
        {
            return None;
        }
        let symbol = p.token_symbol?;
        if symbol.is_empty() || symbol.chars().any(char::is_whitespace) {
            return None;
        }
        let decimals = p.token_decimals?;
        if decimals > 18 {
            return None;
        }
        let algorithms = &entry.properties.signature_algorithms;
        if algorithms.transaction.is_empty() || algorithms.finality.is_empty() {
            return None;
        }
        for (list, supported) in [
            (algorithms.transaction, TRANSACTION_ALGORITHMS),
            (algorithms.finality, FINALITY_ALGORITHMS),
        ] {
            for (index, algorithm) in list.iter().enumerate() {
                if !supported.contains(algorithm) || list[..index].contains(algorithm) {
                    return None;
                }
            }
        }
        let hash = entry.properties.genesis_hash?;
        if hash.len() != 66
            || !hash.starts_with("0x")
            || !hash[2..]
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        {
            return None;
        }
        let genesis = H256::from_str(hash).ok()?;
        if genesis == H256::zero() {
            return None;
        }
        Some(Self {
            genesis,
            country,
            decimals,
            metadata: registration_metadata(
                entry.name,
                entry.id,
                entry.chain_type,
                entry.protocol_id,
                country,
                p.cc58_format,
                symbol,
                decimals,
                algorithms.transaction,
                algorithms.finality,
            ),
        })
    }
}
fn registered_network(genesis: H256) -> Result<RegisteredNetwork, DispatchError> {
    #[cfg(any(test, feature = "test-helpers"))]
    if let Some(raw) = sp_io::storage::get(&fixture_registration_key(genesis)) {
        let record = RegisteredNetwork::decode_all(&mut &raw[..])
            .map_err(|_| DispatchError::Other("invalid fixture registration"))?;
        if record.genesis == genesis {
            return Ok(record);
        }
        return Err(DispatchError::Other("fixture genesis mismatch"));
    }
    cc58::REGISTRY
        .iter()
        .filter_map(RegisteredNetwork::from_entry)
        .find(|entry| entry.genesis == genesis)
        .ok_or(DispatchError::Other(
            "CC58 registration incomplete or genesis mismatch",
        ))
}

/// 仅隔离测试和FRAME基准使用，普通Runtime不包含这些入口。 / Only isolated tests and FRAME benchmarks are used, and ordinary Runtime does not include these entrances.
#[cfg(any(test, feature = "test-helpers"))]
pub fn fixture_registration_key(genesis: H256) -> Vec<u8> {
    [b"cc58/test-registration/".as_slice(), genesis.as_bytes()].concat()
}
#[cfg(any(test, feature = "test-helpers"))]
pub fn install_registration_fixture(record: RegisteredNetwork) {
    sp_io::storage::set(&fixture_registration_key(record.genesis), &record.encode());
}
#[cfg(any(test, feature = "test-helpers"))]
pub fn allow_registration_fixtures() {
    sp_io::storage::set(b"cc58/test-registration-enabled", &[1]);
}
#[cfg(any(test, feature = "test-helpers"))]
fn discover_registration_fixture(genesis: &ChainHeader, encoded: &EncodedProof) {
    if sp_io::storage::get(b"cc58/test-registration-enabled").is_none()
        || sp_io::storage::exists(&fixture_registration_key(genesis.hash()))
    {
        return;
    }
    if let Ok(mut proof) = proof::checker(*genesis.state_root(), encoded) {
        let country = proof.read_and_decode_mandatory_value::<Descriptor>(&proof::storage_key(
            b"CrossChain",
            b"LocalDescriptor",
        ));
        let metadata = proof.read_and_decode_mandatory_value::<H256>(&proof::storage_key(
            b"CrossChain",
            b"LocalRegistrationHash",
        ));
        if let (Ok(info), Ok(metadata)) = (country, metadata) {
            install_registration_fixture(RegisteredNetwork {
                genesis: genesis.hash(),
                country: info.country,
                decimals: info.decimals,
                metadata,
            });
        }
    }
}

/// 本链唯一常量库提供国家码和货币精度；创世与升级使用同一个描述。 / The unique constant library of this chain provides country code and currency accuracy; creation and upgrade use the same description.
#[derive(
    Clone, Encode, Decode, DecodeWithMemTracking, PartialEq, Eq, Debug, TypeInfo, MaxEncodedLen,
)]
pub struct Descriptor {
    pub version: u16,
    pub country: CountryCode,
    pub decimals: u8,
}

#[derive(
    Clone,
    Copy,
    Encode,
    Decode,
    DecodeWithMemTracking,
    PartialEq,
    Eq,
    Debug,
    TypeInfo,
    MaxEncodedLen,
)]
pub struct PacketId {
    pub source: H256,
    pub nonce: u64,
}

/// origin 标识发行链。target 是本次结算对端，destination 是最终接收链。 / Origin identification distribution chain. Target is the end of this settlement, and destination is the final receiving chain.
#[derive(
    Clone, Encode, Decode, DecodeWithMemTracking, PartialEq, Eq, Debug, TypeInfo, MaxEncodedLen,
)]
pub struct Packet {
    pub id: PacketId,
    pub target: H256,
    pub destination: H256,
    pub origin: H256,
    pub sender: AccountId32,
    pub recipient: AccountId32,
    pub amount: u128,
    pub expires_at: u64,
}

#[derive(
    Clone, Encode, Decode, DecodeWithMemTracking, PartialEq, Eq, Debug, TypeInfo, MaxEncodedLen,
)]
pub enum Receipt {
    Success,
    Rejected,
    Forwarded(PacketId),
}

#[derive(
    Clone, Encode, Decode, DecodeWithMemTracking, PartialEq, Eq, Debug, TypeInfo, MaxEncodedLen,
)]
pub struct Outgoing {
    pub packet: Packet,
    /// 发行链内部转发的来源消息及应恢复的原对端准备金。 / The source information forwarded within the distribution chain and the original reserve that should be restored.
    pub parent: Option<(PacketId, H256)>,
}


#[frame_support::pallet]
pub mod pallet {
    use super::*;
    use primitives::fee_policy::OnchainFeeCharger;
    use frame_system::pallet_prelude::*;
    use sp_runtime::transaction_validity::{
        InvalidTransaction, TransactionValidityWithRefund, ValidTransaction,
    };

    #[pallet::config]
    pub trait Config:
        frame_system::Config<AccountId = AccountId32, Hash = H256, RuntimeEvent: From<Event<Self>>>
    {
        type Currency: Currency<AccountId32, Balance = u128>;
        type Assets: Create<AccountId32, AssetId = u32, Balance = u128> + Mutate<AccountId32>;
        type Time: Time<Moment = u64>;
        type Country: Get<CountryCode>;
        type NativeDecimals: Get<u8>;
        type RegistrationMetadata: Get<H256>;
        type FeeCharger: primitives::fee_policy::OnchainFeeCharger<AccountId32, u128>;
        type WeightInfo: WeightInfo;
    }

    #[pallet::pallet]
    #[pallet::without_storage_info]
    pub struct Pallet<T>(_);

    #[pallet::storage]
    pub type LocalDescriptor<T> = StorageValue<_, Descriptor, OptionQuery>;
    /// 本国实际接口参数的摘要，不含介绍、网站或创世哈希。 / The summary of the actual interface parameters of the country does not include the introduction, website or creation hash.
    #[pallet::storage]
    pub type LocalRegistrationHash<T> = StorageValue<_, H256, OptionQuery>;
    /// 已通过来源链状态证明核对的登记摘要；旧Peers不因此自动获准。 / The registration summary has been checked by the source chain status certificate; the old Peers is not automatically approved.
    #[pallet::storage]
    pub type VerifiedRegistrations<T> = StorageMap<_, Blake2_128Concat, H256, H256, OptionQuery>;
    #[pallet::storage]
    pub type Clients<T> = StorageMap<_, Blake2_128Concat, H256, ClientState, OptionQuery>;
    #[pallet::storage]
    pub type Peers<T> = StorageMap<_, Blake2_128Concat, H256, Descriptor, OptionQuery>;
    #[pallet::storage]
    pub type Countries<T> = StorageMap<_, Blake2_128Concat, CountryCode, H256, OptionQuery>;
    #[pallet::storage]
    pub type NextNonce<T> = StorageValue<_, u64, ValueQuery>;
    #[pallet::storage]
    pub type Outbound<T> = StorageMap<_, Blake2_128Concat, u64, Outgoing, OptionQuery>;
    #[pallet::storage]
    pub type Receipts<T> = StorageMap<_, Blake2_128Concat, PacketId, Receipt, OptionQuery>;
    #[pallet::storage]
    pub type ForeignAssets<T> = StorageMap<_, Blake2_128Concat, H256, u32, OptionQuery>;
    #[pallet::storage]
    pub type ForeignOrigins<T> = StorageMap<_, Blake2_128Concat, u32, H256, OptionQuery>;
    #[pallet::storage]
    pub type NextForeignId<T> = StorageValue<_, u32, ValueQuery>;

    #[pallet::genesis_config]
    #[derive(frame_support::DefaultNoBound)]
    pub struct GenesisConfig<T: Config> {
        pub _phantom: core::marker::PhantomData<T>,
    }
    #[pallet::genesis_build]
    impl<T: Config> BuildGenesisConfig for GenesisConfig<T> {
        fn build(&self) {
            Pallet::<T>::initialize_descriptor();
        }
    }
    #[pallet::hooks]
    impl<T: Config> Hooks<BlockNumberFor<T>> for Pallet<T> {
        fn on_runtime_upgrade() -> Weight {
            let mut weight = T::DbWeight::get().reads(2);
            if !LocalDescriptor::<T>::exists() {
                Self::initialize_descriptor();
                weight = weight.saturating_add(T::DbWeight::get().writes(3));
            }
            if LocalRegistrationHash::<T>::get() != Some(T::RegistrationMetadata::get()) {
                LocalRegistrationHash::<T>::put(T::RegistrationMetadata::get());
                weight = weight.saturating_add(T::DbWeight::get().writes(1));
            }
            weight
        }
    }

    #[pallet::event]
    #[pallet::generate_deposit(pub(super) fn deposit_event)]
    pub enum Event<T: Config> {
        ChainBootstrapped {
            genesis: H256,
        },
        ChainRegistered {
            genesis: H256,
            country: CountryCode,
        },
        HeaderAccepted {
            genesis: H256,
            height: u32,
        },
        Sent {
            id: PacketId,
            target: H256,
            fee: u128,
        },
        Received {
            id: PacketId,
            receipt: Receipt,
        },
        Settled {
            id: PacketId,
            refunded: bool,
        },
        ForeignTransferred {
            origin: H256,
            from: AccountId32,
            to: AccountId32,
            amount: u128,
        },
    }
    #[pallet::error]
    pub enum Error<T> {
        InvalidProof,
        UnknownChain,
        InvalidDescriptor,
        CountryConflict,
        InvalidTarget,
        InvalidPacket,
        Expired,
        NotExpired,
        AlreadyRegistered,
        MissingReceipt,
        StillForwarding,
        UnknownTransfer,
        ZeroAmount,
        Overflow,
        AssetUnavailable,
        InsufficientReserve,
        Uninitialized,
        RegistrationMismatch,
        RegistrationNotProven,
    }

    #[pallet::call]
    impl<T: Config> Pallet<T> {
        /// 从块0状态证明读取真实初始权威；可由任意已签名账户提交。 / Read the real initial authority from the block 0 status certificate; it can be submitted by any signed account.
        #[pallet::call_index(0)]
        #[pallet::authorize(|_source, genesis: &Box<ChainHeader>, proof: &EncodedProof| Self::authorize_protocol(Call::<T>::register_chain { genesis: genesis.clone(), proof: proof.clone() }))]
        #[pallet::weight_of_authorize(T::WeightInfo::proof(proof.len() as u32, 0))]
        #[pallet::weight(T::WeightInfo::proof(proof.len() as u32, 0))]
        #[transactional]
        pub fn register_chain(
            origin: OriginFor<T>,
            genesis: Box<ChainHeader>,
            proof: EncodedProof,
        ) -> DispatchResult {
            Self::ensure_protocol_origin(origin)?;
            let id = genesis.hash();
            #[cfg(any(test, feature = "test-helpers"))]
            discover_registration_fixture(&genesis, &proof);
            let registration = registered_network(id)?;
            ensure!(registration.genesis == id, Error::<T>::RegistrationMismatch);
            ensure!(id != Self::genesis()?, Error::<T>::InvalidTarget);
            if Clients::<T>::contains_key(id) {
                return Ok(());
            }
            let client =
                proof::bootstrap(*genesis, &proof).map_err(|_| Error::<T>::InvalidProof)?;
            // 新链的描述在创世；历史链则在协议启用后首次提交头部时完成绑定。 / The description of the new chain is in creation; the historical chain is bound when the header is submitted for the first time after the protocol is enabled.
            Self::bind_descriptor(id, *client.header.state_root(), &proof)?;
            Clients::<T>::insert(id, client);
            Self::deposit_event(Event::ChainBootstrapped { genesis: id });
            Ok(())
        }

        #[pallet::call_index(1)]
        #[pallet::authorize(|_source, chain: &H256, headers: &Headers, justification: &EncodedProof, state_proof: &EncodedProof| Self::authorize_protocol(Call::<T>::submit_headers { chain: *chain, headers: headers.clone(), justification: justification.clone(), state_proof: state_proof.clone() }))]
        #[pallet::weight_of_authorize(T::WeightInfo::proof((justification.len() + state_proof.len() + headers.encoded_size()) as u32, headers.len() as u32))]
        #[pallet::weight(T::WeightInfo::proof((justification.len() + state_proof.len() + headers.encoded_size()) as u32, headers.len() as u32))]
        #[transactional]
        pub fn submit_headers(
            origin: OriginFor<T>,
            chain: H256,
            headers: Headers,
            justification: EncodedProof,
            state_proof: EncodedProof,
        ) -> DispatchResult {
            Self::ensure_protocol_origin(origin)?;
            let client = Clients::<T>::get(chain).ok_or(Error::<T>::UnknownChain)?;
            let next = proof::advance(&client, &headers, &justification)
                .map_err(|_| Error::<T>::InvalidProof)?;
            Self::bind_descriptor(chain, *next.header.state_root(), &state_proof)?;
            Self::deposit_event(Event::HeaderAccepted {
                genesis: chain,
                height: *next.header.number(),
            });
            Clients::<T>::insert(chain, next);
            Ok(())
        }

        /// origin 为资产发行链；外来资产经发行链结算至 destination。 / Origin is the asset issuance chain; foreign assets are settled to the destination through the issuance chain.
        #[pallet::call_index(2)]
        #[pallet::weight(T::WeightInfo::transfer())]
        #[transactional]
        pub fn send(
            origin: OriginFor<T>,
            destination: H256,
            asset_origin: H256,
            recipient: AccountId32,
            amount: u128,
            expires_at: u64,
        ) -> DispatchResult {
            let sender = ensure_signed(origin)?;
            let local = Self::genesis()?;
            ensure!(destination != local, Error::<T>::InvalidTarget);
            Self::ensure_registered_peer(destination)?;
            ensure!(amount > 0, Error::<T>::ZeroAmount);
            ensure!(expires_at > T::Time::now(), Error::<T>::Expired);
            let target = if asset_origin == local {
                destination
            } else {
                asset_origin
            };
            Self::ensure_registered_peer(target)?;
            let fee = T::FeeCharger::charge(&sender, Self::fee_base(asset_origin, amount)?, false)?;
            if asset_origin == local {
                T::Currency::transfer(
                    &sender,
                    &Self::reserve(destination),
                    amount,
                    ExistenceRequirement::KeepAlive,
                )?;
            } else {
                let asset =
                    ForeignAssets::<T>::get(asset_origin).ok_or(Error::<T>::AssetUnavailable)?;
                T::Assets::burn_from(
                    asset,
                    &sender,
                    amount,
                    Preservation::Expendable,
                    Precision::Exact,
                    Fortitude::Polite,
                )?;
            }
            Self::enqueue(
                Packet {
                    id: PacketId {
                        source: local,
                        nonce: 0,
                    },
                    target,
                    destination,
                    origin: asset_origin,
                    sender,
                    recipient,
                    amount,
                    expires_at,
                },
                None,
                fee,
            )?;
            Ok(())
        }

        #[pallet::call_index(3)]
        #[pallet::authorize(|_source, packet: &Packet, proof: &EncodedProof| Self::authorize_protocol(Call::<T>::receive { packet: packet.clone(), proof: proof.clone() }))]
        #[pallet::weight_of_authorize(T::WeightInfo::proof(proof.len() as u32, 0))]
        #[pallet::weight(T::WeightInfo::proof(proof.len() as u32, 0))]
        #[transactional]
        pub fn receive(
            origin: OriginFor<T>,
            packet: Packet,
            proof: EncodedProof,
        ) -> DispatchResult {
            Self::ensure_protocol_origin(origin)?;
            ensure!(packet.target == Self::genesis()?, Error::<T>::InvalidTarget);
            Self::verify_value(
                packet.id.source,
                &proof,
                &Self::outbound_key(packet.id.nonce),
                |raw| {
                    let outgoing = Outgoing::decode_all(&mut raw.ok_or(Error::<T>::InvalidProof)?)
                        .map_err(|_| Error::<T>::InvalidProof)?;
                    ensure!(outgoing.packet == packet, Error::<T>::InvalidPacket);
                    Ok(())
                },
            )?;
            if Receipts::<T>::contains_key(packet.id) {
                return Ok(());
            }
            ensure!(T::Time::now() < packet.expires_at, Error::<T>::Expired);
            let local = Self::genesis()?;
            // 第三国描述尚未同步时等待登记，保留原消息以供自动重试。 / Wait for registration when the description of the third country has not been synchronized, and keep the original message for automatic retry.
            ensure!(
                packet.origin != local
                    || packet.destination == local
                    || Peers::<T>::contains_key(packet.destination),
                Error::<T>::UnknownChain
            );
            // 收款执行失败也留下可证明的拒绝回执，资金回滚后供源链退款。 / If the collection execution fails, there will also be a certificable rejection receipt, and the supply chain will be refunded after the funds are rolled back.
            let receipt =
                frame_support::storage::with_transaction(|| match Self::deliver(&packet) {
                    Ok(receipt) => {
                        frame_support::storage::TransactionOutcome::Commit(Ok::<_, DispatchError>(
                            receipt,
                        ))
                    }
                    Err(error) => frame_support::storage::TransactionOutcome::Rollback(Err(error)),
                })
                .unwrap_or(Receipt::Rejected);
            Receipts::<T>::insert(packet.id, &receipt);
            Self::deposit_event(Event::Received {
                id: packet.id,
                receipt,
            });
            Ok(())
        }

        #[pallet::call_index(4)]
        #[pallet::authorize(|_source, nonce: &u64, proof: &EncodedProof| Self::authorize_protocol(Call::<T>::acknowledge { nonce: *nonce, proof: proof.clone() }))]
        #[pallet::weight_of_authorize(T::WeightInfo::proof(proof.len() as u32, 0))]
        #[pallet::weight(T::WeightInfo::proof(proof.len() as u32, 0))]
        #[transactional]
        pub fn acknowledge(
            origin: OriginFor<T>,
            nonce: u64,
            proof: EncodedProof,
        ) -> DispatchResult {
            Self::ensure_protocol_origin(origin)?;
            let Some(outgoing) = Outbound::<T>::get(nonce) else {
                return Ok(());
            };
            let receipt = Self::verify_value(
                outgoing.packet.target,
                &proof,
                &Self::receipt_key(outgoing.packet.id),
                |raw| {
                    Receipt::decode_all(&mut raw.ok_or(Error::<T>::MissingReceipt)?)
                        .map_err(|_| Error::<T>::InvalidProof.into())
                },
            )?;
            match receipt {
                Receipt::Success => Self::settle(outgoing, false),
                Receipt::Rejected => Self::settle(outgoing, true),
                Receipt::Forwarded(_) => Err(Error::<T>::StillForwarding.into()),
            }
        }

        #[pallet::call_index(5)]
        #[pallet::authorize(|_source, nonce: &u64, proof: &EncodedProof| Self::authorize_protocol(Call::<T>::refund { nonce: *nonce, proof: proof.clone() }))]
        #[pallet::weight_of_authorize(T::WeightInfo::proof(proof.len() as u32, 0))]
        #[pallet::weight(T::WeightInfo::proof(proof.len() as u32, 0))]
        #[transactional]
        pub fn refund(origin: OriginFor<T>, nonce: u64, proof: EncodedProof) -> DispatchResult {
            Self::ensure_protocol_origin(origin)?;
            let Some(outgoing) = Outbound::<T>::get(nonce) else {
                return Ok(());
            };
            Self::ensure_registered_peer(outgoing.packet.target)?;
            let client =
                Clients::<T>::get(outgoing.packet.target).ok_or(Error::<T>::UnknownChain)?;
            let mut check = proof::checker(*client.header.state_root(), &proof)
                .map_err(|_| Error::<T>::InvalidProof)?;
            let time: u64 = check
                .read_and_decode_mandatory_value(&proof::storage_key(b"Timestamp", b"Now"))
                .map_err(|_| Error::<T>::InvalidProof)?;
            ensure!(time >= outgoing.packet.expires_at, Error::<T>::NotExpired);
            ensure!(
                check
                    .read_value(&Self::receipt_key(outgoing.packet.id))
                    .map_err(|_| Error::<T>::InvalidProof)?
                    .is_none(),
                Error::<T>::MissingReceipt
            );
            Self::settle(outgoing, true)
        }

        #[pallet::call_index(6)]
        #[pallet::weight(T::WeightInfo::transfer())]
        #[transactional]
        pub fn transfer_foreign(
            origin: OriginFor<T>,
            asset_origin: H256,
            to: AccountId32,
            amount: u128,
        ) -> DispatchResult {
            let from = ensure_signed(origin)?;
            ensure!(amount > 0, Error::<T>::ZeroAmount);
            let asset =
                ForeignAssets::<T>::get(asset_origin).ok_or(Error::<T>::AssetUnavailable)?;
            T::FeeCharger::charge(&from, Self::fee_base(asset_origin, amount)?, false)?;
            T::Assets::transfer(asset, &from, &to, amount, Preservation::Expendable)?;
            Self::deposit_event(Event::ForeignTransferred {
                origin: asset_origin,
                from,
                to,
                amount,
            });
            Ok(())
        }
    }

    impl<T: Config> Pallet<T> {
        fn ensure_protocol_origin(origin: OriginFor<T>) -> DispatchResult {
            if frame_system::ensure_authorized(origin.clone()).is_ok() {
                return Ok(());
            }
            frame_system::ensure_signed(origin)
                .map(|_| ())
                .map_err(Into::into)
        }

        fn authorize_protocol(call: Call<T>) -> TransactionValidityWithRefund {
            let stale = match &call {
                Call::register_chain { genesis, .. } => Clients::<T>::contains_key(genesis.hash()),
                Call::submit_headers { chain, headers, .. } => Clients::<T>::get(chain)
                    .is_some_and(|state| {
                        headers
                            .last()
                            .is_some_and(|head| head.number() <= state.header.number())
                    }),
                Call::receive { packet, .. } => Receipts::<T>::contains_key(packet.id),
                Call::acknowledge { nonce, .. } | Call::refund { nonce, .. } => {
                    !Outbound::<T>::contains_key(nonce)
                }
                _ => true,
            };
            if stale {
                return Err(InvalidTransaction::Stale.into());
            }
            let tag = sp_io::hashing::blake2_256(&call.encode());
            // 完整执行同一证明验收逻辑，所有写入和事件在验证结束时回滚。 / The same proof acceptance logic is completely executed, and all writes and events are rolled back at the end of verification.
            let checked: DispatchResult = frame_support::storage::with_transaction(|| {
                let origin = frame_system::RawOrigin::Authorized.into();
                let result = match call {
                    Call::register_chain { genesis, proof } => {
                        Self::register_chain(origin, genesis, proof)
                    }
                    Call::submit_headers {
                        chain,
                        headers,
                        justification,
                        state_proof,
                    } => Self::submit_headers(origin, chain, headers, justification, state_proof),
                    Call::receive { packet, proof } => Self::receive(origin, packet, proof),
                    Call::acknowledge { nonce, proof } => Self::acknowledge(origin, nonce, proof),
                    Call::refund { nonce, proof } => Self::refund(origin, nonce, proof),
                    _ => Err(Error::<T>::InvalidPacket.into()),
                };
                frame_support::storage::TransactionOutcome::Rollback(result)
            });
            checked.map_err(|_| InvalidTransaction::Call)?;
            Ok((
                ValidTransaction::with_tag_prefix("CrossChain")
                    .and_provides(tag)
                    .longevity(64)
                    .propagate(true)
                    .build()?,
                Weight::zero(),
            ))
        }

        fn initialize_descriptor() {
            LocalDescriptor::<T>::put(Descriptor {
                version: PROTOCOL_VERSION,
                country: T::Country::get(),
                decimals: T::NativeDecimals::get(),
            });
            NextForeignId::<T>::put(u32::MAX);
            LocalRegistrationHash::<T>::put(T::RegistrationMetadata::get());
        }

        pub fn genesis() -> Result<H256, DispatchError> {
            let hash = frame_system::Pallet::<T>::block_hash(BlockNumberFor::<T>::default());
            ensure!(hash != H256::zero(), Error::<T>::Uninitialized);
            Ok(hash)
        }

        /// 按资产发行身份读取已验收精度，同面额计费不依赖兑换池。 / Read verified issuer precision; nominal fee bases do not depend on pools.
        fn fee_base(asset_origin: H256, amount: u128) -> Result<u128, DispatchError> {
            ensure!(amount > 0, Error::<T>::ZeroAmount);
            let decimals = if asset_origin == Self::genesis()? {
                T::NativeDecimals::get()
            } else {
                Self::ensure_registered_peer(asset_origin)?;
                Peers::<T>::get(asset_origin).ok_or(Error::<T>::UnknownChain)?.decimals
            };
            primitives::fee_policy::transfer_fee_base(amount, decimals, T::NativeDecimals::get())
                .ok_or_else(|| Error::<T>::Overflow.into())
        }

        /// 与实际执行期收费器使用同一公式；币种始终为本链本币。 / Share the execution charger's formula; the fee currency is always local native currency.
        pub fn quote_fee(asset_origin: H256, amount: u128) -> Result<u128, DispatchError> {
            Ok(primitives::fee_policy::calculate_transfer_fee(Self::fee_base(asset_origin, amount)?, false))
        }

        pub fn reserve(peer: H256) -> AccountId32 {
            MODULE_ID.into_sub_account_truncating(peer)
        }

        pub fn outbound_key(nonce: u64) -> Vec<u8> {
            Outbound::<T>::hashed_key_for(nonce)
        }
        pub fn receipt_key(id: PacketId) -> Vec<u8> {
            Receipts::<T>::hashed_key_for(id)
        }

        fn bind_descriptor(chain: H256, root: H256, encoded: &EncodedProof) -> DispatchResult {
            let registration = registered_network(chain)?;
            let mut check = proof::checker(root, encoded).map_err(|_| Error::<T>::InvalidProof)?;
            let raw = check
                .read_value(&proof::storage_key(b"CrossChain", b"LocalDescriptor"))
                .map_err(|_| Error::<T>::InvalidProof)?;
            let Some(raw) = raw else { return Ok(()) };
            let info =
                Descriptor::decode_all(&mut &raw[..]).map_err(|_| Error::<T>::InvalidProof)?;
            let metadata = check
                .read_and_decode_opt_value::<H256>(&proof::storage_key(
                    b"CrossChain",
                    b"LocalRegistrationHash",
                ))
                .map_err(|_| Error::<T>::InvalidProof)?;
            let Some(metadata) = metadata else {
                return Ok(());
            };
            ensure!(
                registration.country == info.country
                    && registration.decimals == info.decimals
                    && registration.metadata == metadata,
                Error::<T>::RegistrationMismatch
            );
            ensure!(
                info.version == PROTOCOL_VERSION
                    && info.country.iter().all(u8::is_ascii_uppercase)
                    && info.decimals <= 18,
                Error::<T>::InvalidDescriptor
            );
            ensure!(
                info.country != T::Country::get(),
                Error::<T>::CountryConflict
            );
            if let Some(existing) = Countries::<T>::get(info.country) {
                ensure!(existing == chain, Error::<T>::CountryConflict)
            }
            if let Some(existing) = Peers::<T>::get(chain) {
                ensure!(existing == info, Error::<T>::InvalidDescriptor);
                VerifiedRegistrations::<T>::insert(chain, metadata);
                return Ok(());
            }
            Countries::<T>::insert(info.country, chain);
            Peers::<T>::insert(chain, &info);
            VerifiedRegistrations::<T>::insert(chain, metadata);
            Self::deposit_event(Event::ChainRegistered {
                genesis: chain,
                country: info.country,
            });
            Ok(())
        }

        fn ensure_registered_peer(chain: H256) -> DispatchResult {
            let entry = registered_network(chain)?;
            let peer = Peers::<T>::get(chain).ok_or(Error::<T>::UnknownChain)?;
            ensure!(
                peer.country == entry.country
                    && peer.decimals == entry.decimals
                    && VerifiedRegistrations::<T>::get(chain) == Some(entry.metadata),
                Error::<T>::RegistrationNotProven
            );
            Ok(())
        }

        fn verify_value<R>(
            chain: H256,
            encoded: &EncodedProof,
            key: &[u8],
            read: impl FnOnce(Option<&[u8]>) -> Result<R, DispatchError>,
        ) -> Result<R, DispatchError> {
            Self::ensure_registered_peer(chain)?;
            let client = Clients::<T>::get(chain).ok_or(Error::<T>::UnknownChain)?;
            let mut check = proof::checker(*client.header.state_root(), encoded)
                .map_err(|_| Error::<T>::InvalidProof)?;
            let value = check
                .read_value(key)
                .map_err(|_| Error::<T>::InvalidProof)?;
            read(value.as_deref())
        }

        fn enqueue(
            mut packet: Packet,
            parent: Option<(PacketId, H256)>,
            fee: u128,
        ) -> Result<PacketId, DispatchError> {
            let nonce = NextNonce::<T>::get()
                .checked_add(1)
                .ok_or(Error::<T>::Overflow)?;
            packet.id.nonce = nonce;
            NextNonce::<T>::put(nonce);
            Self::deposit_event(Event::Sent {
                id: packet.id,
                target: packet.target,
                fee,
            });
            let id = packet.id;
            Outbound::<T>::insert(nonce, Outgoing { packet, parent });
            Ok(id)
        }

        fn foreign_asset(origin: H256) -> Result<u32, DispatchError> {
            if let Some(id) = ForeignAssets::<T>::get(origin) {
                return Ok(id);
            }
            let mut id = NextForeignId::<T>::get();
            // 与已有资产共用内核，只分配空闲编号，扫描成本有固定上限。 / Share the kernel with existing assets, only assign idle numbers, and have a fixed upper limit on the scanning cost.
            for _ in 0..32 {
                ensure!(id > 0, Error::<T>::AssetUnavailable);
                if !T::Assets::asset_exists(id) {
                    T::Assets::create(id, MODULE_ID.into_account_truncating(), true, 1)?;
                    ForeignAssets::<T>::insert(origin, id);
                    ForeignOrigins::<T>::insert(id, origin);
                    NextForeignId::<T>::put(id - 1);
                    return Ok(id);
                }
                id -= 1;
            }
            Err(Error::<T>::AssetUnavailable.into())
        }

        fn deliver(packet: &Packet) -> Result<Receipt, DispatchError> {
            let local = Self::genesis()?;
            ensure!(packet.amount > 0, Error::<T>::InvalidPacket);
            if packet.origin != local {
                ensure!(
                    packet.origin == packet.id.source && packet.destination == local,
                    Error::<T>::InvalidPacket
                );
                let asset = Self::foreign_asset(packet.origin)?;
                T::Assets::mint_into(asset, &packet.recipient, packet.amount)?;
                return Ok(Receipt::Success);
            }
            let reserve = Self::reserve(packet.id.source);
            ensure!(
                T::Currency::free_balance(&reserve) >= packet.amount,
                Error::<T>::InsufficientReserve
            );
            if packet.destination == local {
                Self::release(packet.id.source, &packet.recipient, packet.amount)?;
                return Ok(Receipt::Success);
            }
            Self::ensure_registered_peer(packet.destination)?;
            Self::release(
                packet.id.source,
                &Self::reserve(packet.destination),
                packet.amount,
            )?;
            let child = Self::enqueue(
                Packet {
                    id: PacketId {
                        source: local,
                        nonce: 0,
                    },
                    target: packet.destination,
                    destination: packet.destination,
                    origin: local,
                    sender: packet.sender.clone(),
                    recipient: packet.recipient.clone(),
                    amount: packet.amount,
                    expires_at: packet.expires_at,
                },
                Some((packet.id, packet.id.source)),
                0,
            )?;
            Ok(Receipt::Forwarded(child))
        }

        fn release(peer: H256, recipient: &AccountId32, amount: u128) -> DispatchResult {
            let reserve = Self::reserve(peer);
            let balance = T::Currency::free_balance(&reserve);
            ensure!(balance >= amount, Error::<T>::InsufficientReserve);
            // 保留其他持有人的准备金，避免原生账本的 dust 清理烧掉剩余担保。 / Keep the reserves of other holders to avoid the dust cleaning of the original ledger and burning the remaining guarantees.
            let preservation = if balance == amount {
                ExistenceRequirement::AllowDeath
            } else {
                ExistenceRequirement::KeepAlive
            };
            T::Currency::transfer(&reserve, recipient, amount, preservation)
        }

        fn settle(outgoing: Outgoing, refund: bool) -> DispatchResult {
            let packet = outgoing.packet;
            if refund {
                if packet.origin == Self::genesis()? {
                    let recipient = outgoing
                        .parent
                        .as_ref()
                        .map(|(_, peer)| Self::reserve(*peer))
                        .unwrap_or_else(|| packet.sender.clone());
                    Self::release(packet.target, &recipient, packet.amount)?;
                } else {
                    let asset = ForeignAssets::<T>::get(packet.origin)
                        .ok_or(Error::<T>::AssetUnavailable)?;
                    T::Assets::mint_into(asset, &packet.sender, packet.amount)?;
                }
            }
            if let Some((parent, _)) = outgoing.parent {
                Receipts::<T>::insert(
                    parent,
                    if refund {
                        Receipt::Rejected
                    } else {
                        Receipt::Success
                    },
                );
            }
            Outbound::<T>::remove(packet.id.nonce);
            Self::deposit_event(Event::Settled {
                id: packet.id,
                refunded: refund,
            });
            Ok(())
        }
    }
}

#[cfg(test)]
#[path = "../tests/mod.rs"]
mod tests;
