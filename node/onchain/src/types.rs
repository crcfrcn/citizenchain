//! 定义转账签名准备及提交结果的公开模型。 / Define the public model of transfer signature preparation and submission results.

use serde::{Deserialize, Serialize};

/// 转账签名请求结果（前端用于显示 QR 码）。 / The result of the transfer signature request (the front-end is used to display the QR code).
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TransferSignRequestResult {
    pub request_json: String,
    pub request_id: String,
    pub expected_payload_hash: String,
    pub sign_nonce: u32,
    pub sign_block_number: u64,
    /// call_data 的 hex 编码（提交时需要回传）。 / Hex encoding of call_data (need to be sent back when submitting).
    pub call_data_hex: String,
    /// 全部成功时的整分报价，不代表已经扣款。 / The whole quotation when all of them are successful does not mean that the money has been deducted.
    pub fee_fen: String,
    /// 最终结果分页查询的起点。 / The starting point of the final result paging query.
    pub scan_from: u32,
}

/// 转账提交结果。 / Transfer and submit the results.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TransferSubmitResult {
    pub tx_hash: String,
    /// 最终结果分页查询的起点。 / The starting point of the final result paging query.
    pub scan_from: u32,
}

/// 一套清单合同供首页、冷热签和矿工RPC共用；单笔不改变链上4/0调用。 / A set of list contracts is shared by the home page, hot and cold signature and miner RPC; a single transaction does not change the 4/0 call on the chain.
#[derive(Debug, Clone, Copy, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TransferMode { Transfer, Batch, BatchAll, ForceBatch }

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TransferItem {
    pub to_address: String,
    pub amount_fen: String,
    pub remark: String,
}

/// 最终链历史的下一条读取位置；不依赖本地索引或缓存。 / The next read position of the final chain history; does not depend on the local index or cache.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TransactionCursor {
    pub block_number: u32,
    pub event_index: Option<u32>,
}

/// 一个钱包的一笔实际收入或支出，以原始余额事件定位。 / An actual income or expenditure of a wallet is located by the original balance event.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TransactionRecord {
    pub block_number: u32,
    pub timestamp: u64,
    pub tx_hash: Option<String>,
    pub event_index: u32,
    pub account_id: String,
    pub direction: String,
    pub mode: String,
    pub transfer_count: u32,
    pub amount_fen: String,
    pub fee_fen: String,
    pub state: String,
}

/// 本机最终块分页结果；游标为空表示已读到链起点。 / The final block paging result of this machine; the cursor is empty to indicate that the starting point of the chain has been read.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TransactionHistory {
    pub records: Vec<TransactionRecord>,
    pub cursor: Option<TransactionCursor>,
}
