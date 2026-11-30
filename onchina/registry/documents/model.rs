//! 定义公民证件资料记录及接口序列化字段。 / Define the data records and interface serialization fields of citizens' certificates.

use chrono::{DateTime, Utc};
use serde::Serialize;
pub(crate) const CITIZEN_DOCUMENT_TYPES: [&str; 4] =
    ["护照相片", "出生证明", "监护人护照", "其他材料"];

/// 公民独立资料库文件元数据。 / Civil independent database file metadata.
///
/// 公民资料库必须独立于机构 docs 表;文件本体存磁盘, / The citizen database must be independent of the institutional docs table; file ontology storage disk,
/// citizen_documents 只保存当前公民资料文件的元数据和内容哈希。 / citizen_documents only saves the metadata and content hash of the current citizen information file.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CitizenDocument {
    pub(crate) id: u64,
    pub(crate) cid_number: String,
    pub(crate) file_name: String,
    pub(crate) document_type: String,
    pub(crate) file_size: u64,
    pub(crate) file_hash: String,
    pub(crate) uploader_account_id: String,
    pub(crate) uploaded_at: DateTime<Utc>,
}
