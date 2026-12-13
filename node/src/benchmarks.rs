//! 为节点基准构造真实备注和带备注转账交易。 / Construct real notes and transfer transactions with notes for node benchmarks.

#![allow(clippy::result_large_err)]
use nodeclient::types::FullClient;
use runtime::AccountId;
use runtime::Balance;
use runtime::SystemCall;
use sc_cli::Result;
use sc_client_api::BlockBackend;
use sp_inherents::InherentData;
use sp_inherents::InherentDataProvider;
use sp_keyring::Sr25519Keyring;
use sp_runtime::OpaqueExtrinsic;
use std::sync::Arc;
use std::time::Duration;

/// 为 benchmark overhead 命令生成 extrinsic。 / Generates extrinsics for the `benchmark overhead` command.
///
/// 注意：仅用于基准测试。 / Note: Should only be used for benchmarking.
pub(crate) struct RemarkBuilder {
    client: Arc<FullClient>,
}

impl RemarkBuilder {
    /// 使用给定客户端创建新的 Self 实例。 / Creates a new [`Self`] from the given client.
    pub fn new(client: Arc<FullClient>) -> Self {
        Self { client }
    }
}

impl frame_benchmarking_cli::ExtrinsicBuilder for RemarkBuilder {
    fn pallet(&self) -> &str {
        "system"
    }

    fn extrinsic(&self) -> &str {
        "remark"
    }

    fn build(&self, nonce: u32) -> std::result::Result<OpaqueExtrinsic, &'static str> {
        let acc = Sr25519Keyring::Bob.pair();
        let extrinsic: OpaqueExtrinsic = create_benchmark_extrinsic(
            self.client.as_ref(),
            acc,
            SystemCall::remark { remark: vec![] }.into(),
            nonce,
        )
        .into();

        Ok(extrinsic)
    }
}

/// 为基准测试生成 Onchain::transfer_with_remark extrinsic。 / Generates `Onchain::transfer_with_remark` extrinsics for the benchmarks.
///
/// 注意：仅用于基准测试。 / Note: Should only be used for benchmarking.
pub(crate) struct TransferWithRemarkBuilder {
    client: Arc<FullClient>,
    dest: AccountId,
    value: Balance,
}

impl TransferWithRemarkBuilder {
    /// 使用给定客户端创建新的 Self 实例。 / Creates a new [`Self`] from the given client.
    pub fn new(client: Arc<FullClient>, dest: AccountId, value: Balance) -> Self {
        Self {
            client,
            dest,
            value,
        }
    }
}

impl frame_benchmarking_cli::ExtrinsicBuilder for TransferWithRemarkBuilder {
    fn pallet(&self) -> &str {
        "onchain_transaction"
    }

    fn extrinsic(&self) -> &str {
        "transfer_with_remark"
    }

    fn build(&self, nonce: u32) -> std::result::Result<OpaqueExtrinsic, &'static str> {
        let acc = Sr25519Keyring::Bob.pair();
        let extrinsic: OpaqueExtrinsic = create_benchmark_extrinsic(
            self.client.as_ref(),
            acc,
            runtime::RuntimeCall::Onchain(onchain::pallet::Call::transfer_with_remark {
                beneficiary_account_id: self.dest.clone(),
                amount: self.value,
                remark: Default::default(),
            }),
            nonce,
        )
        .into();

        Ok(extrinsic)
    }
}

/// 使用给定 call 创建交易。 / Create a transaction using the given `call`.
///
/// 注意：仅用于基准测试。 / Note: Should only be used for benchmarking.
pub fn create_benchmark_extrinsic(
    client: &FullClient,
    sender: sp_core::sr25519::Pair,
    call: runtime::RuntimeCall,
    nonce: u32,
) -> runtime::UncheckedExtrinsic {
    let genesis_hash = client.block_hash(0).ok().flatten().unwrap_or_default();
    runtime::transaction::build_signed_extrinsic_local(call, genesis_hash, nonce, &sender)
}

/// 为 benchmark overhead 命令生成固有数据。 / Generates inherent data for the `benchmark overhead` command.
///
/// 注意：仅用于基准测试。 / Note: Should only be used for benchmarking.
pub(crate) fn inherent_benchmark_data() -> Result<InherentData> {
    let mut inherent_data = InherentData::new();
    let d = Duration::from_millis(0);
    let timestamp = sp_timestamp::InherentDataProvider::new(d.into());

    futures::executor::block_on(timestamp.provide_inherent_data(&mut inherent_data))
        .map_err(|e| format!("creating inherent data: {e:?}"))?;
    Ok(inherent_data)
}
