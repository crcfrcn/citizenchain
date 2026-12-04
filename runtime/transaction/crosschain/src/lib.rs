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
        Currency, Time,
    },
    transactional, PalletId,
};
use primitives::cid::code::CountryCode;
use scale_info::TypeInfo;
use sp_core::H256;
use sp_runtime::{traits::Header as HeaderT, AccountId32};
#[cfg(feature = "runtime-benchmarks")]
#[path = "../tests/benchmarks.rs"]
mod benchmarks;
pub mod exchange;
pub mod proof;
mod transfer;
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
        let country: CountryCode = entry.properties.country_code.as_bytes().try_into().ok()?;
        if !country.iter().all(u8::is_ascii_uppercase) {
            return None;
        }
        // 复用登记条目比较，不另拼接国别名称，也不以本国选择判断中国2027保留身份。 / Compare with registered fields without another naming rule or using the local selector for China's reserved identity.
        let registered = primitives::cid::code::country_entry(country)?;
        if entry.name != registered.name
            || entry.id != registered.id
            || entry.protocol_id != registered.protocol_id
            || entry.properties.cc58_format != registered.properties.cc58_format
            || entry.chain_type != "Live"
        {
            return None;
        }
        let p = &entry.properties;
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
        let mut genesis_bytes = [0u8; 32];
        hex::decode_to_slice(&hash[2..], &mut genesis_bytes).ok()?;
        let genesis = H256::from(genesis_bytes);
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
    use frame_system::pallet_prelude::*;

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
            Self::do_register_chain(origin, genesis, proof)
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
            Self::do_submit_headers(origin, chain, headers, justification, state_proof)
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
            Self::do_send(
                origin,
                destination,
                asset_origin,
                recipient,
                amount,
                expires_at,
            )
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
            Self::do_receive(origin, packet, proof)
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
            Self::do_acknowledge(origin, nonce, proof)
        }

        #[pallet::call_index(5)]
        #[pallet::authorize(|_source, nonce: &u64, proof: &EncodedProof| Self::authorize_protocol(Call::<T>::refund { nonce: *nonce, proof: proof.clone() }))]
        #[pallet::weight_of_authorize(T::WeightInfo::proof(proof.len() as u32, 0))]
        #[pallet::weight(T::WeightInfo::proof(proof.len() as u32, 0))]
        #[transactional]
        pub fn refund(origin: OriginFor<T>, nonce: u64, proof: EncodedProof) -> DispatchResult {
            Self::do_refund(origin, nonce, proof)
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
            Self::do_transfer_foreign(origin, asset_origin, to, amount)
        }
    }
}

#[cfg(test)]
#[path = "../tests/mod.rs"]
mod tests;
