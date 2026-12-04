//! 资产转移业务：登记、发送、接收、回执和退款；不执行兑换。 / Asset transfers: registration, sending, receipt, settlement and refunds, without swaps.

use super::*;
use frame_support::traits::{
    tokens::{Fortitude, Precision, Preservation},
    ExistenceRequirement,
};
use frame_system::ensure_signed;
use frame_system::pallet_prelude::{BlockNumberFor, OriginFor};
use primitives::fee_policy::OnchainFeeCharger;
use sp_runtime::{
    traits::AccountIdConversion,
    transaction_validity::{InvalidTransaction, TransactionValidityWithRefund, ValidTransaction},
};

impl<T: Config> Pallet<T> {
    pub(crate) fn do_register_chain(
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
        let client = proof::bootstrap(*genesis, &proof).map_err(|_| Error::<T>::InvalidProof)?;
        // 新链的描述在创世；历史链则在协议启用后首次提交头部时完成绑定。 / The description of the new chain is in creation; the historical chain is bound when the header is submitted for the first time after the protocol is enabled.
        Self::bind_descriptor(id, *client.header.state_root(), &proof)?;
        Clients::<T>::insert(id, client);
        Self::deposit_event(Event::ChainBootstrapped { genesis: id });
        Ok(())
    }

    pub(crate) fn do_submit_headers(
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

    pub(crate) fn do_send(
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

    pub(crate) fn do_receive(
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
        let receipt = frame_support::storage::with_transaction(|| match Self::deliver(&packet) {
            Ok(receipt) => {
                frame_support::storage::TransactionOutcome::Commit(Ok::<_, DispatchError>(receipt))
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

    pub(crate) fn do_acknowledge(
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

    pub(crate) fn do_refund(
        origin: OriginFor<T>,
        nonce: u64,
        proof: EncodedProof,
    ) -> DispatchResult {
        Self::ensure_protocol_origin(origin)?;
        let Some(outgoing) = Outbound::<T>::get(nonce) else {
            return Ok(());
        };
        Self::ensure_registered_peer(outgoing.packet.target)?;
        let client = Clients::<T>::get(outgoing.packet.target).ok_or(Error::<T>::UnknownChain)?;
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

    pub(crate) fn do_transfer_foreign(
        origin: OriginFor<T>,
        asset_origin: H256,
        to: AccountId32,
        amount: u128,
    ) -> DispatchResult {
        let from = ensure_signed(origin)?;
        ensure!(amount > 0, Error::<T>::ZeroAmount);
        let asset = ForeignAssets::<T>::get(asset_origin).ok_or(Error::<T>::AssetUnavailable)?;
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
    pub(crate) fn ensure_protocol_origin(origin: OriginFor<T>) -> DispatchResult {
        if frame_system::ensure_authorized(origin.clone()).is_ok() {
            return Ok(());
        }
        frame_system::ensure_signed(origin)
            .map(|_| ())
            .map_err(Into::into)
    }

    pub(crate) fn authorize_protocol(call: Call<T>) -> TransactionValidityWithRefund {
        let stale = match &call {
            Call::register_chain { genesis, .. } => Clients::<T>::contains_key(genesis.hash()),
            Call::submit_headers { chain, headers, .. } => {
                Clients::<T>::get(chain).is_some_and(|state| {
                    headers
                        .last()
                        .is_some_and(|head| head.number() <= state.header.number())
                })
            }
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

    pub(crate) fn initialize_descriptor() {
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
    pub(crate) fn fee_base(asset_origin: H256, amount: u128) -> Result<u128, DispatchError> {
        ensure!(amount > 0, Error::<T>::ZeroAmount);
        let decimals = if asset_origin == Self::genesis()? {
            T::NativeDecimals::get()
        } else {
            Self::ensure_registered_peer(asset_origin)?;
            Peers::<T>::get(asset_origin)
                .ok_or(Error::<T>::UnknownChain)?
                .decimals
        };
        primitives::fee_policy::transfer_fee_base(amount, decimals, T::NativeDecimals::get())
            .ok_or_else(|| Error::<T>::Overflow.into())
    }

    /// 与实际执行期收费器使用同一公式；币种始终为本链本币。 / Share the execution charger's formula; the fee currency is always local native currency.
    pub fn quote_fee(asset_origin: H256, amount: u128) -> Result<u128, DispatchError> {
        Ok(primitives::fee_policy::calculate_transfer_fee(
            Self::fee_base(asset_origin, amount)?,
            false,
        ))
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

    pub(crate) fn bind_descriptor(
        chain: H256,
        root: H256,
        encoded: &EncodedProof,
    ) -> DispatchResult {
        let registration = registered_network(chain)?;
        let mut check = proof::checker(root, encoded).map_err(|_| Error::<T>::InvalidProof)?;
        let raw = check
            .read_value(&proof::storage_key(b"CrossChain", b"LocalDescriptor"))
            .map_err(|_| Error::<T>::InvalidProof)?;
        let Some(raw) = raw else { return Ok(()) };
        let info = Descriptor::decode_all(&mut &raw[..]).map_err(|_| Error::<T>::InvalidProof)?;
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

    pub(crate) fn ensure_registered_peer(chain: H256) -> DispatchResult {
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

    pub(crate) fn verify_value<R>(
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

    pub(crate) fn enqueue(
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

    pub(crate) fn foreign_asset(origin: H256) -> Result<u32, DispatchError> {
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

    pub(crate) fn deliver(packet: &Packet) -> Result<Receipt, DispatchError> {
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

    pub(crate) fn release(peer: H256, recipient: &AccountId32, amount: u128) -> DispatchResult {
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

    pub(crate) fn settle(outgoing: Outgoing, refund: bool) -> DispatchResult {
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
                let asset =
                    ForeignAssets::<T>::get(packet.origin).ok_or(Error::<T>::AssetUnavailable)?;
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
