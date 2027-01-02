// This is free and unencumbered software released into the public domain.
//
// Anyone is free to copy, modify, publish, use, compile, sell, or
// distribute this software, either in source code form or as a compiled
// binary, for any purpose, commercial or non-commercial, and by any
// means.
//
// In jurisdictions that recognize copyright laws, the author or authors
// of this software dedicate any and all copyright interest in the
// software to the public domain. We make this dedication for the benefit
// of the public at large and to the detriment of our heirs and
// successors. We intend this dedication to be an overt act of
// relinquishment in perpetuity of all present and future rights to this
// software under copyright law.
//
// THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND,
// EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF
// MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT.
// IN NO EVENT SHALL THE AUTHORS BE LIABLE FOR ANY CLAIM, DAMAGES OR
// OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE,
// ARISING FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR
// OTHER DEALINGS IN THE SOFTWARE.
//
// For more information, please refer to <http://unlicense.org>

//! 实现主Runtime公开API，提供区块、交易、metadata及治理查询。 / Implement the main Runtime public API and provide blocks, transactions, metadata and governance queries.

use alloc::{vec, vec::Vec};
use frame_support::{
    genesis_builder_helper::{build_state, get_preset},
    weights::Weight,
};
use sp_api::impl_runtime_apis;
use sp_consensus_grandpa::{AuthorityId, AuthorityList, OpaqueKeyOwnershipProof, SetId};
use sp_core::{crypto::KeyTypeId, OpaqueMetadata};
use sp_runtime::{
    traits::Block as BlockT,
    transaction_validity::{TransactionSource, TransactionValidity},
    ApplyExtrinsicResult,
};
use sp_version::RuntimeVersion;

// 本地模块导入。 / Local module imports
use super::{
    AccountId, Balance, Block, BlockNumber, Executive, Grandpa, InherentDataExt, Legislation,
    Nonce, Runtime, RuntimeCall, RuntimeGenesisConfig, System, TransactionPayment, VERSION,
};

sp_api::decl_runtime_apis! {
    /// 宿主按同一最终块核对清算节点正反登记、机构资格、岗位与实际主账户。
    #[api_version(2)]
    pub trait OffbankApi {
        /// 仅读取当前绑定和固定收款账户，不触发个人账户写入。
        fn offbank_parties(payer:AccountId, cid:Vec<u8>, recipient:AccountId, subject:offbank::Recipient) -> bool;
        fn offbank_signature(wallet:AccountId, digest:[u8;32], proof:Vec<u8>) -> bool;
        fn offbank_mandate(offbank:offbank::InstitutionCidNumber, wallet:AccountId,
            id:[u8;32]) -> (u128,bool);
        fn offbank_person(wallet:AccountId, cid:Vec<u8>) -> bool;
        fn offbank_closing(offbank:offbank::InstitutionCidNumber) -> Option<u32>;
        fn offbank_closing_peer(offbank:offbank::InstitutionCidNumber) -> Option<offbank::InstitutionCidNumber>;
        fn offbank_batch_ready(offbank:offbank::InstitutionCidNumber, batch:Vec<offbank::Item>,
            debits:offbank::Debits, proofs:Vec<offbank::PaymentProof>, seq:u64, hash:sp_core::H256)
            -> Result<(), sp_runtime::DispatchError>;
        fn offbank_operator(offbank: offbank::InstitutionCidNumber, peer: offbank::OffbankPeerId,
            role: offbank::ActorRoleCode, signer: AccountId) -> Option<AccountId>;
    }

    #[api_version(9)]
    pub trait InstitutionApi {
        /// 读取私权机构的现行注册地、登记归属和签署状态。
        fn private_registration(cid: Vec<u8>) -> Option<(privateentity::InstitutionAreaStatus, Vec<u8>, Option<[u8; 32]>)>;
        /// 签署机构资料变更前读取授权钱包的绑定状态。
        fn wallet_binding_state(wallet: AccountId) -> Option<[u8; 32]>;
        /// 查询人员迁居授权应绑定的当前状态。
        fn residence_state(cid: Vec<u8>) -> Option<[u8; 32]>;
        /// 按当前区块查询已登记机构的固定系统管理员岗位。 / Query the fixed system administrator role for a registered institution at this block.
        fn system_administrator(cid: Vec<u8>) -> Option<entitybase::InstitutionRole<Vec<u8>, Vec<u8>, Vec<u8>>>;
        /// 签署任职变更时的状态摘要。 / Review hash for a proposed appointment.
        fn appointment_state_hash(cid: Vec<u8>, change: entitybase::institution_governance::InstitutionAppointment) -> Option<[u8; 32]>;
        /// 任免审阅同时返回目标状态与必要签署岗位。 / Return the reviewed target state and required roles for an appointment.
        fn appointment_review(
            cid: Vec<u8>, actor: Vec<u8>, role: Vec<u8>, who: crate::AccountId,
            change: entitybase::institution_governance::InstitutionAppointment,
        ) -> Option<entitybase::institution_governance::ConfigurationState>;
        /// 审阅总统府对外岗位配置。 / Review external role configuration by the Presidential Office.
        fn presidential_configuration_review(
            cid: Vec<u8>, actor: Vec<u8>, role: Vec<u8>, who: crate::AccountId,
        ) -> Option<entitybase::institution_governance::ConfigurationState>;
        /// 当前配置摘要和具有签署资格的岗位人员。 / Reviewed configuration hash and eligible role occupants.
        fn configuration_state(cid: Vec<u8>) -> Option<entitybase::institution_governance::ConfigurationState>;
        /// 读取系统管理联署状态。 / Read the institutional system management snapshot.
        fn system_management_state(cid: Vec<u8>) -> Option<entitybase::configuration::ConfigurationState>;
        /// 已登记机构的固定岗位，以及岗位当前最少和最多任职人数。
        fn fixed_role_catalog(cid: Vec<u8>) -> Option<Vec<(Vec<u8>, Vec<u8>, u32, u32)>>;
        /// 按辖区查询登记公民人口和未映射的登记数，回填期间返回空值。
        fn registered_seat_population(area: identity::ResidentArea) -> Option<u64>;
        fn government_office_status(cid: Vec<u8>) -> Vec<entitybase::institution_governance::GovernmentOfficeStatus>;
        /// 按目标职务及程序阶段核对人员查询的任免机关。
        fn government_office_can_lookup(
            cid: Vec<u8>, actor: Vec<u8>, actor_role: Vec<u8>, who: crate::AccountId,
            role: Vec<u8>, action: entitybase::institution_governance::GovernmentOfficeAction,
        ) -> bool;
        fn can_sign_payment(cid: Vec<u8>, id: u128, who: crate::AccountId) -> bool;
        fn can_sign_org_payout(cid: Vec<u8>, id: u128, who: crate::AccountId) -> bool;
    }
}

pallet_revive::impl_runtime_apis_plus_revive_traits!(Runtime, Revive, Executive, crate::EthExtraImpl,
    impl sp_api::Core<Block> for Runtime {
        fn version() -> RuntimeVersion {
            VERSION
        }

        fn execute_block(block: <Block as BlockT>::LazyBlock) {
            Executive::execute_block(block);
        }

        fn initialize_block(header: &<Block as BlockT>::Header) -> sp_runtime::ExtrinsicInclusionMode {
            Executive::initialize_block(header)
        }
    }

    impl sp_api::Metadata<Block> for Runtime {
        fn metadata() -> OpaqueMetadata {
            Runtime::metadata_at_version(16).expect("统一V5认证必须提供完整V16 metadata")
        }

        fn metadata_at_version(version: u32) -> Option<OpaqueMetadata> {
            Runtime::metadata_at_version(version)
        }

        fn metadata_versions() -> Vec<u32> {
            Runtime::metadata_versions()
        }
    }

    impl frame_support::view_functions::runtime_api::RuntimeViewFunction<Block> for Runtime {
        fn execute_view_function(id: frame_support::view_functions::ViewFunctionId, input: Vec<u8>) -> Result<Vec<u8>, frame_support::view_functions::ViewFunctionDispatchError> {
            Runtime::execute_view_function(id, input)
        }
    }

    impl crate::apis::OffbankApi<Block> for Runtime {
        fn offbank_parties(payer:AccountId, cid:Vec<u8>, recipient:AccountId, subject:offbank::Recipient) -> bool {
            use citizenpay::AccountPolicy;
            type Policy = <Runtime as citizenpay::Config>::AccountPolicy;
            let subject = match subject {
                offbank::Recipient::Institution(id) => citizenpay::RecipientSubject::Institution(id),
                offbank::Recipient::Person(id) => citizenpay::RecipientSubject::Person(id),
                _ => return false,
            };
            Policy::person_cid(&payer).is_some_and(|bound| bound.as_slice()==cid.as_slice())
                && Policy::eligible_recipient(&subject,&recipient)
        }
        fn offbank_signature(wallet:AccountId,digest:[u8;32],proof:Vec<u8>)->bool {
            <Runtime as offbank::OperatorVerifier>::verify(&wallet,&digest,&proof)
        }
        fn offbank_mandate(offbank:offbank::InstitutionCidNumber,wallet:AccountId,id:[u8;32])->(u128,bool) {
            let (used, revoked, _) = offbank::Mandates::<Runtime>::get(offbank,(wallet,id));
            (used, revoked)
        }
        fn offbank_person(wallet:AccountId,cid:Vec<u8>)->bool {
            identity::Pallet::<Runtime>::person_cid(&wallet).is_some_and(|actual| actual.as_slice()==cid.as_slice())
        }
        fn offbank_closing(offbank:offbank::InstitutionCidNumber)->Option<u32> {
            offbank::Pallet::<Runtime>::closing_cutoff(&offbank)
        }
        fn offbank_closing_peer(offbank:offbank::InstitutionCidNumber)->Option<offbank::InstitutionCidNumber> {
            offbank::ClearingPeers::<Runtime>::iter_key_prefix(offbank).next()
        }
        fn offbank_batch_ready(offbank:offbank::InstitutionCidNumber, batch:Vec<offbank::Item>,
            debits:offbank::Debits, proofs:Vec<offbank::PaymentProof>, seq:u64, hash:sp_core::H256)
            -> Result<(), sp_runtime::DispatchError> {
            use frame_support::storage::{with_transaction, TransactionOutcome};
            if proofs.len() > 128 || batch.len() > 128 {
                return Err(sp_runtime::DispatchError::Exhausted);
            }
            with_transaction(|| {
                TransactionOutcome::Rollback(
                    offbank::settlement::execute::<Runtime>(&offbank,&batch,&debits,&proofs,seq,hash).map(|_| ()),
                )
            })
        }
        fn offbank_operator(offbank: offbank::InstitutionCidNumber, peer: offbank::OffbankPeerId,
            role: offbank::ActorRoleCode, signer: AccountId) -> Option<AccountId> {
            use offbank::offbank_check::{CidAccountQuery, ACCOUNT_NAME_MAIN};
            type Query = <Runtime as offbank::Config>::CidAccountQuery;
            let node = offbank::OffbankNodes::<Runtime>::get(&offbank)?;
            if node.peer_id != peer || offbank::NodePeerToInstitution::<Runtime>::get(&peer).as_ref() != Some(&offbank)
                || offbank::offbank_check::ensure_registered::<Runtime>(&offbank).is_err()
                || !Query::is_institution_role_authorized(&offbank, &role, &signer,
                    entitybase::business_action::ACTION_OFFBANK_SUBMIT_BATCH) {
                return None;
            }
            Query::find_account(&offbank, ACCOUNT_NAME_MAIN)
        }
    }

    impl crate::apis::InstitutionApi<Block> for Runtime {
        fn private_registration(cid: Vec<u8>) -> Option<(privateentity::InstitutionAreaStatus, Vec<u8>, Option<[u8; 32]>)> {
            let cid = privateentity::CidNumberOf::<Runtime>::try_from(cid).ok()?;
            if !privateentity::Institutions::<Runtime>::contains_key(&cid) {
                return None;
            }
            Some((
                crate::PrivateEntity::registration_area_status(&cid),
                privateentity::InstitutionRegistrarByCid::<Runtime>::get(&cid)?.into_inner(),
                crate::PrivateEntity::registration_change_state(&cid),
            ))
        }

        fn wallet_binding_state(wallet: AccountId) -> Option<[u8; 32]> {
            crate::Identity::wallet_binding_state(&wallet)
        }

        fn residence_state(cid: Vec<u8>) -> Option<[u8; 32]> {
            crate::Identity::residence_state(&identity::CidNumberBound::try_from(cid).ok()?)
        }

        fn can_sign_payment(cid: Vec<u8>, id: u128, who: crate::AccountId) -> bool {
            entitybase::payment::PaymentCid::try_from(cid).ok()
                .is_some_and(|cid| crate::Multisig::can_sign_payment(&who, &cid, id))
        }

        fn can_sign_org_payout(cid: Vec<u8>, id: u128, who: crate::AccountId) -> bool {
            citizenpay::RecipientCid::try_from(cid).ok()
                .is_some_and(|cid| crate::CitizenPay::can_sign_org_payout(&who, &cid, id))
        }

        fn government_office_status(cid: Vec<u8>) -> Vec<entitybase::institution_governance::GovernmentOfficeStatus> {
            let Ok(cid) = publicentity::CidNumberOf::<Runtime>::try_from(cid) else { return Vec::new() };
            crate::PublicEntity::government_office_status(&cid)
        }

        fn government_office_can_lookup(
            cid: Vec<u8>, actor: Vec<u8>, actor_role: Vec<u8>, who: crate::AccountId,
            role: Vec<u8>, action: entitybase::institution_governance::GovernmentOfficeAction,
        ) -> bool {
            let (Ok(cid), Ok(actor), Ok(actor_role), Ok(role)) = (
                publicentity::CidNumberOf::<Runtime>::try_from(cid),
                publicentity::CidNumberOf::<Runtime>::try_from(actor),
                publicentity::RoleCodeOf::try_from(actor_role),
                publicentity::RoleCodeOf::try_from(role),
            ) else { return false };
            crate::PublicEntity::government_office_can_lookup(&who, &cid, &actor, &actor_role, &role, action)
        }

        fn registered_seat_population(area: identity::ResidentArea) -> Option<u64> {
            crate::Identity::registered_seat_population(area)
        }

        fn fixed_role_catalog(cid: Vec<u8>) -> Option<Vec<(Vec<u8>, Vec<u8>, u32, u32)>> {
            let cid = publicentity::CidNumberOf::<Runtime>::try_from(cid).ok()?;
            let capacity = match (
                publicentity::Institutions::<Runtime>::contains_key(&cid),
                privateentity::Institutions::<Runtime>::contains_key(&cid),
            ) {
                (true, false) => <<Runtime as publicentity::Config>::MaxRoleEntries as frame_support::traits::Get<u32>>::get(),
                (false, true) => <<Runtime as privateentity::Config>::MaxRoleEntries as frame_support::traits::Get<u32>>::get(),
                _ => return None,
            };
            use entitybase::seats::{limit, SeatLimit};
            Some(entitybase::roles::for_institution(&cid).filter_map(|role| {
                let maximum = match limit::<crate::configs::RuntimeSeatPopulation>(&cid,role.role_code.as_bytes()) {
                    SeatLimit::Other => entitybase::roles::capacity(role, capacity),
                    SeatLimit::Known(seats) => seats,
                    // 未完成统计的席位不发布数值。
                    SeatLimit::Unknown => return None,
                };
                Some((
                    role.role_code.as_bytes().to_vec(),
                    role.role_name.as_bytes().to_vec(),
                    if role.seats.allow_vacancy { 0 } else { role.seats.min },
                    maximum,
                ))
            }).collect())
        }

        fn system_administrator(cid: Vec<u8>) -> Option<entitybase::InstitutionRole<Vec<u8>, Vec<u8>, Vec<u8>>> {
            let role = match (
                crate::PublicEntity::system_administrator(&cid),
                crate::PrivateEntity::system_administrator(&cid),
            ) {
                (Some(role), None) | (None, Some(role)) => role,
                _ => return None,
            };
            Some(entitybase::InstitutionRole {
                cid_number: role.cid_number.into_inner(),
                role_code: role.role_code.into_inner(),
                role_name: role.role_name.into_inner(),
                term_required: role.term_required,
                role_status: role.role_status,
                seats: role.seats,
            })
        }

        fn appointment_state_hash(
            cid: Vec<u8>,
            change: entitybase::institution_governance::InstitutionAppointment,
        ) -> Option<[u8; 32]> {
            let cid = publicentity::CidNumberOf::<Runtime>::try_from(cid).ok()?;
            match (
                publicentity::Institutions::<Runtime>::contains_key(&cid),
                privateentity::Institutions::<Runtime>::contains_key(&cid),
            ) {
                (true, false) => crate::PublicEntity::appointment_state_hash(&cid, &change),
                (false, true) => crate::PrivateEntity::appointment_state_hash(&cid, &change),
                _ => None,
            }
        }
        fn appointment_review(
            cid: Vec<u8>, actor: Vec<u8>, role: Vec<u8>, who: crate::AccountId,
            change: entitybase::institution_governance::InstitutionAppointment,
        ) -> Option<entitybase::institution_governance::ConfigurationState> {
            let cid = publicentity::CidNumberOf::<Runtime>::try_from(cid).ok()?;
            let actor = publicentity::CidNumberOf::<Runtime>::try_from(actor).ok()?;
            let role = publicentity::RoleCodeOf::try_from(role).ok()?;
            let (hash, signers) = match (
                publicentity::Institutions::<Runtime>::contains_key(&cid),
                privateentity::Institutions::<Runtime>::contains_key(&cid),
            ) {
                (true, false) => (
                    crate::PublicEntity::appointment_state_hash(&cid, &change)?,
                    crate::PublicEntity::appointment_signers(&who, &cid, &actor, &role, &change)?,
                ),
                (false, true) => (
                    crate::PrivateEntity::appointment_state_hash(&cid, &change)?,
                    crate::PrivateEntity::appointment_signers(&who, &cid, &actor, &role, &change)?,
                ),
                _ => return None,
            };
            Some(entitybase::institution_governance::ConfigurationState {
                hash: entitybase::institution_governance::appointment_review_hash(hash, &actor, &signers),
                signers,
            })
        }
        fn presidential_configuration_review(
            cid: Vec<u8>, actor: Vec<u8>, role: Vec<u8>, who: crate::AccountId,
        ) -> Option<entitybase::institution_governance::ConfigurationState> {
            let cid = publicentity::CidNumberOf::<Runtime>::try_from(cid).ok()?;
            let actor = publicentity::CidNumberOf::<Runtime>::try_from(actor).ok()?;
            let role = publicentity::RoleCodeOf::try_from(role).ok()?;
            crate::PublicEntity::presidential_configuration_review(&who, &cid, &actor, &role)
        }
        fn system_management_state(cid: Vec<u8>) -> Option<entitybase::configuration::ConfigurationState> {
            crate::Manage::governance_state(&cid)
        }

        fn configuration_state(cid: Vec<u8>) -> Option<entitybase::institution_governance::ConfigurationState> {
            let cid = publicentity::CidNumberOf::<Runtime>::try_from(cid).ok()?;
            match (
                publicentity::Institutions::<Runtime>::contains_key(&cid),
                privateentity::Institutions::<Runtime>::contains_key(&cid),
            ) {
                (true, false) => crate::PublicEntity::configuration_state(&cid),
                (false, true) => crate::PrivateEntity::configuration_state(&cid),
                _ => None,
            }
        }
    }

    impl sp_block_builder::BlockBuilder<Block> for Runtime {
        fn apply_extrinsic(extrinsic: <Block as BlockT>::Extrinsic) -> ApplyExtrinsicResult {
            Executive::apply_extrinsic(extrinsic)
        }

        fn finalize_block() -> <Block as BlockT>::Header {
            Executive::finalize_block()
        }

        fn inherent_extrinsics(data: sp_inherents::InherentData) -> Vec<<Block as BlockT>::Extrinsic> {
            data.create_extrinsics()
        }

        fn check_inherents(
            block: <Block as BlockT>::LazyBlock,
            data: sp_inherents::InherentData,
        ) -> sp_inherents::CheckInherentsResult {
            data.check_extrinsics(&block)
        }
    }

    impl sp_transaction_pool::runtime_api::TaggedTransactionQueue<Block> for Runtime {
        fn validate_transaction(
            source: TransactionSource,
            tx: <Block as BlockT>::Extrinsic,
            block_hash: <Block as BlockT>::Hash,
        ) -> TransactionValidity {
            Executive::validate_transaction(source, tx, block_hash)
        }
    }

    impl sp_offchain::OffchainWorkerApi<Block> for Runtime {
        fn offchain_worker(header: &<Block as BlockT>::Header) {
            Executive::offchain_worker(header)
        }
    }

    impl sp_session::SessionKeys<Block> for Runtime {
        fn generate_session_keys(
            owner: Vec<u8>,
            seed: Option<Vec<u8>>,
        ) -> sp_session::OpaqueGeneratedSessionKeys {
            super::opaque::SessionKeys::generate(&owner, seed).into()
        }

        fn decode_session_keys(encoded: Vec<u8>) -> Option<Vec<(Vec<u8>, KeyTypeId)>> {
            super::opaque::SessionKeys::decode_into_raw_public_keys(&encoded)
        }
    }

    impl sp_consensus_grandpa::GrandpaApi<Block> for Runtime {
        fn grandpa_authorities() -> AuthorityList {
            Grandpa::grandpa_authorities()
        }

        fn current_set_id() -> SetId {
            Grandpa::current_set_id()
        }

        fn submit_report_equivocation_unsigned_extrinsic(
            _equivocation_proof: sp_consensus_grandpa::EquivocationProof<
                <Block as BlockT>::Hash,
                sp_runtime::traits::NumberFor<Block>,
            >,
            _key_owner_proof: OpaqueKeyOwnershipProof,
        ) -> Option<()> {
            None
        }

        fn generate_key_ownership_proof(
            _set_id: SetId,
            _authority_id: AuthorityId,
        ) -> Option<OpaqueKeyOwnershipProof> {
            None
        }
    }

    impl frame_system_rpc_runtime_api::AccountNonceApi<Block, AccountId, Nonce> for Runtime {
        fn account_nonce(account: AccountId) -> Nonce {
            System::account_nonce(account)
        }
    }

    impl pallet_transaction_payment_rpc_runtime_api::TransactionPaymentApi<Block, Balance> for Runtime {
        fn query_info(
            uxt: <Block as BlockT>::Extrinsic,
            len: u32,
        ) -> pallet_transaction_payment_rpc_runtime_api::RuntimeDispatchInfo<Balance> {
            TransactionPayment::query_info(uxt, len)
        }
        fn query_fee_details(
            uxt: <Block as BlockT>::Extrinsic,
            len: u32,
        ) -> pallet_transaction_payment::FeeDetails<Balance> {
            TransactionPayment::query_fee_details(uxt, len)
        }
        fn query_weight_to_fee(weight: Weight) -> Balance {
            TransactionPayment::weight_to_fee(weight)
        }
        fn query_length_to_fee(length: u32) -> Balance {
            TransactionPayment::length_to_fee(length)
        }
    }

    impl pallet_transaction_payment_rpc_runtime_api::TransactionPaymentCallApi<Block, Balance, RuntimeCall>
        for Runtime
    {
        fn query_call_info(
            call: RuntimeCall,
            len: u32,
        ) -> pallet_transaction_payment::RuntimeDispatchInfo<Balance> {
            TransactionPayment::query_call_info(call, len)
        }
        fn query_call_fee_details(
            call: RuntimeCall,
            len: u32,
        ) -> pallet_transaction_payment::FeeDetails<Balance> {
            TransactionPayment::query_call_fee_details(call, len)
        }
        fn query_weight_to_fee(weight: Weight) -> Balance {
            TransactionPayment::weight_to_fee(weight)
        }
        fn query_length_to_fee(length: u32) -> Balance {
            TransactionPayment::length_to_fee(length)
        }
    }

    #[cfg(feature = "runtime-benchmarks")]
    impl frame_benchmarking::Benchmark<Block> for Runtime {
        fn benchmark_metadata(extra: bool) -> (
            Vec<frame_benchmarking::BenchmarkList>,
            Vec<frame_support::traits::StorageInfo>,
        ) {
            use frame_benchmarking::{baseline, BenchmarkList};
            use frame_support::traits::StorageInfoTrait;
            use frame_system_benchmarking::Pallet as SystemBench;
            use frame_system_benchmarking::extensions::Pallet as SystemExtensionsBench;
            use baseline::Pallet as BaselineBench;
            use super::*;

            let mut list = Vec::<BenchmarkList>::new();
            list_benchmarks!(list, extra);

            let storage_info = AllPalletsWithSystem::storage_info();

            (list, storage_info)
        }

        #[allow(non_local_definitions)]
        fn dispatch_benchmark(
            config: frame_benchmarking::BenchmarkConfig
        ) -> Result<Vec<frame_benchmarking::BenchmarkBatch>, alloc::string::String> {
            use frame_benchmarking::{baseline, BenchmarkBatch};
            use sp_storage::TrackedStorageKey;
            use frame_system_benchmarking::Pallet as SystemBench;
            use frame_system_benchmarking::extensions::Pallet as SystemExtensionsBench;
            use baseline::Pallet as BaselineBench;
            use super::*;

            impl frame_system_benchmarking::Config for Runtime {}
            impl baseline::Config for Runtime {}

            use frame_support::traits::WhitelistedStorageKeys;
            let whitelist: Vec<TrackedStorageKey> = AllPalletsWithSystem::whitelisted_storage_keys();

            let mut batches = Vec::<BenchmarkBatch>::new();
            let params = (&config, &whitelist);
            add_benchmarks!(params, batches);

            Ok(batches)
        }
    }

    #[cfg(feature = "try-runtime")]
    impl frame_try_runtime::TryRuntime<Block> for Runtime {
        #[allow(clippy::unwrap_used)]
        fn on_runtime_upgrade(checks: frame_try_runtime::UpgradeCheckSelect) -> (Weight, Weight) {
            // TryRuntime trait 不提供 Result 返回值；迁移前后检查失败必须立即停止并保留回溯。 / TryRuntime trait does not provide Result return value; check failure before and after migration must be stopped immediately and the backtracking must be retained.
            let weight = Executive::try_runtime_upgrade(checks).unwrap();
            (weight, super::configs::RuntimeBlockWeights::get().max_block)
        }

        #[allow(clippy::expect_used)]
        fn execute_block(
            block: <Block as BlockT>::LazyBlock,
            state_root_check: bool,
            signature_check: bool,
            select: frame_try_runtime::TryStateSelect
        ) -> Weight {
            // TryRuntime trait 不提供 Result 返回值；区块校验失败必须立即停止并保留回溯。 / TryRuntime trait does not provide Result return value; block verification failure must be stopped immediately and backtracking must be retained.
            Executive::try_execute_block(block, state_root_check, signature_check, select).expect("execute-block failed")
        }
    }

    impl genesis::genesis::LegislationApi<Block> for Runtime {
        fn list_laws(tier: u8, region: genesis::genesis::LawRegion) -> Vec<u64> {
            if !region.matches_tier(tier) { return Vec::new(); }
            let tier = match tier {
                0 => legislation::Tier::Constitution,
                1 => legislation::Tier::National,
                2 => legislation::Tier::Provincial,
                3 => legislation::Tier::Municipal,
                _ => return Vec::new(),
            };
            Legislation::list_laws(tier, region)
        }

        fn law(law_id: u64) -> Option<Vec<u8>> {
            Legislation::law(law_id).map(|l| codec::Encode::encode(&l))
        }

        fn law_version(law_id: u64, version: u32) -> Option<Vec<u8>> {
            Legislation::law_version(law_id, version).map(|v| codec::Encode::encode(&v))
        }

        fn law_version_label(law_id: u64, version: u32) -> Option<Vec<u8>> {
            Legislation::law_version_label(law_id, version)
                .map(|v| codec::Encode::encode(&v))
        }
    }

    // 报价直接转发上游；LP费用包含在include_fee报价中。 / Delegate quotes upstream; include_fee quotes already include LP fees.
    impl pallet_asset_conversion::AssetConversionApi<Block, Balance, crate::configs::ExchangeAsset> for Runtime {
        fn quote_price_exact_tokens_for_tokens(a: crate::configs::ExchangeAsset, b: crate::configs::ExchangeAsset, amount: Balance, include_fee: bool) -> Option<Balance> {
            if !crate::configs::exchange_pair_allowed(&a, &b) { return None; }
            crate::AssetConversion::quote_price_exact_tokens_for_tokens(a, b, amount, include_fee)
        }
        fn quote_price_tokens_for_exact_tokens(a: crate::configs::ExchangeAsset, b: crate::configs::ExchangeAsset, amount: Balance, include_fee: bool) -> Option<Balance> {
            if !crate::configs::exchange_pair_allowed(&a, &b) { return None; }
            crate::AssetConversion::quote_price_tokens_for_exact_tokens(a, b, amount, include_fee)
        }
        fn get_reserves(a: crate::configs::ExchangeAsset, b: crate::configs::ExchangeAsset) -> Option<(Balance, Balance)> {
            if !crate::configs::exchange_pair_allowed(&a, &b) { return None; }
            crate::AssetConversion::get_reserves(a, b).ok()
        }
    }

    impl genesis::core_const::CrossChainFeeApi<Block> for Runtime {
        fn quote_fee(asset_origin: sp_core::H256, amount: u128) -> Result<u128, sp_runtime::DispatchError> {
            crate::CrossChain::quote_fee(asset_origin, amount)
        }
    }

    impl genesis::genesis::ChainIdentityApi<Block> for Runtime {
        fn genesis_hash() -> [u8; 32] {
            // ValueQuery 缺键会返回零值，必须先确认实际链状态确实保存了块 0。 / The missing key of ValueQuery will return a zero value. You must first confirm that the actual chain status does save block 0.
            assert!(
                frame_system::BlockHash::<Runtime>::contains_key(0u32),
                "创世区块哈希缺失"
            );
            let genesis_hash: [u8; 32] = System::block_hash(0u32).into();
            assert!(genesis_hash != [0u8; 32], "创世区块哈希不得为零");
            // 只验证历史块 0 的哈希；当前状态根随运行变化，不能当作创世状态根。 / Only verify the hash of historical block 0; the current state root changes with the operation and cannot be regarded as the creation state root.
            assert_eq!(
                genesis_hash,
                genesis::genesis::GENESIS_HASH,
                "创世区块哈希与冻结身份不一致"
            );
            genesis_hash
        }
    }

    impl genesis::cid::country::BuiltinInstitutionNameApi<Block> for Runtime {
        fn builtin_institution_name_digest() -> [u8; 32] {
            genesis::cid::country::builtin_institution_name_digest()
        }
    }

    impl personal::AdminPolicyApi<Block> for Runtime {
        fn personal_multisig_cid_mandated() -> bool {
            // 死规则:个人多签永不强制公民 CID。若未来错误地翻真,节点升级守卫拒绝该候选。 / Death rule: Individuals who sign more than one will never force citizens CID. If it is mistakenly turned true in the future, the node upgrade guard will reject the candidate.
            false
        }

        fn personal_threshold_migration_ready() -> bool {
            crate::migrations::MovePersonalThresholds::ready()
        }
    }

    impl sp_genesis_builder::GenesisBuilder<Block> for Runtime {
        fn build_state(config: Vec<u8>) -> sp_genesis_builder::Result {
            build_state::<RuntimeGenesisConfig>(config)
        }

        fn get_preset(id: &Option<sp_genesis_builder::PresetId>) -> Option<Vec<u8>> {
            get_preset::<RuntimeGenesisConfig>(id, ::genesis::chain::get_preset::<RuntimeGenesisConfig>)
        }

        fn preset_names() -> Vec<sp_genesis_builder::PresetId> {
            ::genesis::chain::preset_names()
        }
    }
);
