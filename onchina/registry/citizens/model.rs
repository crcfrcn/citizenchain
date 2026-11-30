//! 定义公民电子护照档案、状态和查询响应，并映射数据库行。 / Define the citizen's electronic passport file, status and query response, and map the database row.

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub(crate) enum CitizenStatus {
    Normal,
    Revoked,
}

/// 公民电子护照记录。 / Citizen's electronic passport record.
///
/// `account_id` 是链上推送阶段的可选绑定信息；本地新增儿童或未绑定链账户的公民 / `account_id` is the optional binding information in the on-chain push stage; local new children or citizens who have not bound chain accounts
/// 保持为空。数据库只保存规范化账户 ID，CC58 地址仅在返回展示数据时派生。 / Keep it empty. The database only saves the standardized account ID, and the CC58 address is only derived when returning the display data.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CitizenRecord {
    pub(crate) id: u64,
    pub(crate) cid_number: String,
    pub(crate) passport_no: String,
    pub(crate) family_name: String,
    pub(crate) given_name: String,
    pub(crate) citizen_sex: String,
    pub(crate) citizen_birth_date: String,
    #[serde(default)]
    pub(crate) account_id: Option<String>,
    /// finalized 当前绑定版本；0 只允许表示尚未上链的本地档案。 / Finalized current binding version; 0 only allows local files that have not been chained.
    #[serde(default)]
    pub(crate) binding_revision: u64,
    #[serde(default)]
    pub(crate) binding_block_number: Option<i64>,
    #[serde(default)]
    pub(crate) binding_block_hash: Option<String>,
    pub(crate) citizen_status: CitizenStatus,
    #[serde(default)]
    pub(crate) voting_eligible: bool,
    pub(crate) passport_valid_from: String,
    pub(crate) passport_valid_until: String,
    #[serde(default)]
    pub(crate) status_updated_at: Option<i64>,
    pub(crate) province_code: String,
    pub(crate) city_code: String,
    pub(crate) town_code: String,
    pub(crate) birth_province_code: String,
    pub(crate) birth_city_code: String,
    pub(crate) birth_town_code: String,
    #[serde(default)]
    pub(crate) archive_hash: Option<String>,
    #[serde(default)]
    pub(crate) onchain_tx_hash: Option<String>,
    #[serde(default)]
    pub(crate) onchain_block_number: Option<i64>,
    #[serde(default)]
    pub(crate) onchain_at: Option<DateTime<Utc>>,
    pub(crate) creator_account_id: String,
    pub(crate) created_at: DateTime<Utc>,
    #[serde(default)]
    pub(crate) updater_account_id: Option<String>,
    pub(crate) updated_at: DateTime<Utc>,
}

impl CitizenRecord {
    pub(crate) fn computed_identity_status(&self) -> CitizenStatus {
        self.computed_identity_status_on_date(Utc::now().date_naive())
    }

    pub(crate) fn computed_identity_status_on_date(&self, today: NaiveDate) -> CitizenStatus {
        if self.citizen_status != CitizenStatus::Normal {
            return CitizenStatus::Revoked;
        }
        let Some(valid_from) = parse_passport_date(self.passport_valid_from.as_str()) else {
            return CitizenStatus::Revoked;
        };
        let Some(valid_until) = parse_passport_date(self.passport_valid_until.as_str()) else {
            return CitizenStatus::Revoked;
        };
        if valid_from <= today && today <= valid_until {
            CitizenStatus::Normal
        } else {
            CitizenStatus::Revoked
        }
    }

    pub(crate) fn computed_vote_status(&self) -> CitizenStatus {
        if self.voting_eligible && self.computed_identity_status() == CitizenStatus::Normal {
            CitizenStatus::Normal
        } else {
            CitizenStatus::Revoked
        }
    }
}

fn parse_passport_date(value: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(value.trim(), "%Y-%m-%d").ok()
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CitizensQuery {
    pub(crate) keyword: Option<String>,
    pub(crate) province_name: Option<String>,
    pub(crate) city_name: Option<String>,
    pub(crate) cursor: Option<String>,
    pub(crate) page_size: Option<usize>,
    pub(crate) limit: Option<usize>,
    pub(crate) offset: Option<usize>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PublicIdentitySearchQuery {
    pub(crate) identity_code: Option<String>,
    pub(crate) account_id: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PublicIdentitySearchOutput {
    pub(crate) found: bool,
    pub(crate) identity_code: Option<String>,
    pub(crate) account_id: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CitizenRow {
    pub(crate) id: u64,
    pub(crate) cid_number: String,
    pub(crate) passport_no: String,
    pub(crate) family_name: String,
    pub(crate) given_name: String,
    pub(crate) citizen_sex: String,
    pub(crate) citizen_birth_date: String,
    pub(crate) account_id: Option<String>,
    pub(crate) binding_revision: u64,
    pub(crate) binding_block_number: Option<i64>,
    pub(crate) binding_block_hash: Option<String>,
    pub(crate) citizen_status: CitizenStatus,
    pub(crate) voting_eligible: bool,
    pub(crate) vote_status: CitizenStatus,
    pub(crate) identity_status: CitizenStatus,
    pub(crate) passport_valid_from: String,
    pub(crate) passport_valid_until: String,
    pub(crate) status_updated_at: Option<i64>,
    pub(crate) province_code: String,
    pub(crate) city_code: String,
    pub(crate) town_code: String,
    pub(crate) province_name: Option<String>,
    pub(crate) city_name: Option<String>,
    pub(crate) town_name: Option<String>,
    pub(crate) birth_province_code: String,
    pub(crate) birth_city_code: String,
    pub(crate) birth_town_code: String,
    pub(crate) birth_province_name: Option<String>,
    pub(crate) birth_city_name: Option<String>,
    pub(crate) birth_town_name: Option<String>,
    pub(crate) archive_hash: Option<String>,
    pub(crate) onchain_tx_hash: Option<String>,
    pub(crate) onchain_block_number: Option<i64>,
    pub(crate) onchain_at: Option<DateTime<Utc>>,
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
#[path = "../tests/citizens_model.rs"]
mod tests;

// 公民行展示转换归属注册局；字段和省市名称读取保持。 / The display and conversion of the citizen bank belongs to the registration bureau; the field and the name of the province and city are read and maintained.
use onchina::citizen_region_names;
pub(crate) fn citizen_status_text(status: &CitizenStatus) -> &'static str {
    match status {
        CitizenStatus::Normal => "NORMAL",
        CitizenStatus::Revoked => "REVOKED",
    }
}
pub(crate) fn citizen_row_from_record(record: &CitizenRecord) -> CitizenRow {
    let (province_name, city_name, town_name) = citizen_region_names(
        Some(record.province_code.as_str()),
        Some(record.city_code.as_str()),
        Some(record.town_code.as_str()),
    );
    let (birth_province_name, birth_city_name, birth_town_name) = citizen_region_names(
        Some(record.birth_province_code.as_str()),
        Some(record.birth_city_code.as_str()),
        Some(record.birth_town_code.as_str()),
    );
    CitizenRow {
        id: record.id,
        cid_number: record.cid_number.clone(),
        passport_no: record.passport_no.clone(),
        family_name: record.family_name.clone(),
        given_name: record.given_name.clone(),
        citizen_sex: record.citizen_sex.clone(),
        citizen_birth_date: record.citizen_birth_date.clone(),
        account_id: record.account_id.clone(),
        binding_revision: record.binding_revision,
        binding_block_number: record.binding_block_number,
        binding_block_hash: record.binding_block_hash.clone(),
        citizen_status: record.citizen_status.clone(),
        voting_eligible: record.voting_eligible,
        vote_status: record.computed_vote_status(),
        identity_status: record.computed_identity_status(),
        passport_valid_from: record.passport_valid_from.clone(),
        passport_valid_until: record.passport_valid_until.clone(),
        status_updated_at: record.status_updated_at,
        province_code: record.province_code.clone(),
        city_code: record.city_code.clone(),
        town_code: record.town_code.clone(),
        province_name,
        city_name,
        town_name,
        birth_province_code: record.birth_province_code.clone(),
        birth_city_code: record.birth_city_code.clone(),
        birth_town_code: record.birth_town_code.clone(),
        birth_province_name,
        birth_city_name,
        birth_town_name,
        archive_hash: record.archive_hash.clone(),
        onchain_tx_hash: record.onchain_tx_hash.clone(),
        onchain_block_number: record.onchain_block_number,
        onchain_at: record.onchain_at,
    }
}
