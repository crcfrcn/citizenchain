//! 从统一机构原语读取CID、全称及中英文简称。 / Read CID, full name and Chinese and English abbreviations from the original language of the unified institution.

use crate::council::GovernanceOverview;
use crate::council::InstitutionListItem;
use crate::council::InstitutionType;
use primitives::cid::country::country_cb::CountryCb;
use primitives::cid::country::country_cb::COUNTRY_CB;
use primitives::cid::country::country_cb::{NRC_HE_ACCOUNT, SAFETY_FUND_ACCOUNT};
use primitives::cid::country::country_ch::CountryCh;
use primitives::cid::country::country_ch::COUNTRY_CH;

#[derive(Clone, Copy)]
pub enum InstitutionRef {
    Nrc(&'static CountryCb),
    Prc(&'static CountryCb),
    Prb(&'static CountryCh),
}

impl InstitutionRef {
    pub fn full_name(self) -> &'static str {
        match self {
            crate::registry::InstitutionRef::Nrc(item)
            | crate::registry::InstitutionRef::Prc(item) => item.full_name,
            crate::registry::InstitutionRef::Prb(item) => item.full_name,
        }
    }

    pub(crate) fn short_name(self) -> &'static str {
        match self {
            crate::registry::InstitutionRef::Nrc(item)
            | crate::registry::InstitutionRef::Prc(item) => item.short_name,
            crate::registry::InstitutionRef::Prb(item) => item.short_name,
        }
    }

    pub(crate) fn full_name_zh(self) -> &'static str {
        match self {
            Self::Nrc(item) | Self::Prc(item) => item.full_name_zh,
            Self::Prb(item) => item.full_name_zh,
        }
    }

    pub(crate) fn short_name_zh(self) -> &'static str {
        match self {
            Self::Nrc(item) | Self::Prc(item) => item.short_name_zh,
            Self::Prb(item) => item.short_name_zh,
        }
    }

    pub(crate) fn full_name_en(self) -> &'static str {
        match self {
            crate::registry::InstitutionRef::Nrc(item)
            | crate::registry::InstitutionRef::Prc(item) => item.full_name_en,
            crate::registry::InstitutionRef::Prb(item) => item.full_name_en,
        }
    }

    pub(crate) fn short_name_en(self) -> &'static str {
        match self {
            crate::registry::InstitutionRef::Nrc(item)
            | crate::registry::InstitutionRef::Prc(item) => item.short_name_en,
            crate::registry::InstitutionRef::Prb(item) => item.short_name_en,
        }
    }

    pub(crate) fn cid_number(self) -> &'static str {
        match self {
            crate::registry::InstitutionRef::Nrc(item)
            | crate::registry::InstitutionRef::Prc(item) => item.cid_number,
            crate::registry::InstitutionRef::Prb(item) => item.cid_number,
        }
    }

    pub(crate) fn org_type(self) -> InstitutionType {
        match self {
            crate::registry::InstitutionRef::Nrc(_) => crate::council::InstitutionType::Nrc,
            crate::registry::InstitutionRef::Prc(_) => crate::council::InstitutionType::Prc,
            crate::registry::InstitutionRef::Prb(_) => crate::council::InstitutionType::Prb,
        }
    }

    pub(crate) fn main_account_id(self) -> String {
        match self {
            crate::registry::InstitutionRef::Nrc(item)
            | crate::registry::InstitutionRef::Prc(item) => {
                format!("0x{}", hex::encode(item.main_account))
            }
            crate::registry::InstitutionRef::Prb(item) => {
                format!("0x{}", hex::encode(item.main_account))
            }
        }
    }

    pub(crate) fn fee_account_id(self) -> String {
        match self {
            crate::registry::InstitutionRef::Nrc(item)
            | crate::registry::InstitutionRef::Prc(item) => {
                format!("0x{}", hex::encode(item.fee_account))
            }
            crate::registry::InstitutionRef::Prb(item) => {
                format!("0x{}", hex::encode(item.fee_account))
            }
        }
    }

    pub(crate) fn stake_account_id(self) -> Option<String> {
        match self {
            crate::registry::InstitutionRef::Prb(item) => {
                Some(format!("0x{}", hex::encode(item.stake_account)))
            }
            crate::registry::InstitutionRef::Nrc(_) | crate::registry::InstitutionRef::Prc(_) => {
                None
            }
        }
    }

    pub(crate) fn fund_account_id(self) -> Option<String> {
        match self {
            crate::registry::InstitutionRef::Nrc(_) => {
                Some(format!("0x{}", hex::encode(SAFETY_FUND_ACCOUNT)))
            }
            crate::registry::InstitutionRef::Prc(_) | crate::registry::InstitutionRef::Prb(_) => {
                None
            }
        }
    }

    pub(crate) fn he_account_id(self) -> Option<String> {
        match self {
            Self::Nrc(_) => Some(format!("0x{}", hex::encode(NRC_HE_ACCOUNT))),
            Self::Prc(_) | Self::Prb(_) => None,
        }
    }

    pub(crate) fn to_list_item(self) -> InstitutionListItem {
        let org_type = self.org_type();
        InstitutionListItem {
            full_name: self.full_name().to_string(),
            short_name: self.short_name().to_string(),
            full_name_zh: self.full_name_zh().to_string(),
            short_name_zh: self.short_name_zh().to_string(),
            full_name_en: self.full_name_en().to_string(),
            short_name_en: self.short_name_en().to_string(),
            cid_number: self.cid_number().to_string(),
            org_type: org_type as u8,
            org_type_label: org_type.label().to_string(),
            main_account_id: self.main_account_id(),
        }
    }
}

pub(crate) fn governance_overview() -> GovernanceOverview {
    GovernanceOverview {
        national_councils: COUNTRY_CB
            .first()
            .map(|item| crate::registry::InstitutionRef::Nrc(item).to_list_item())
            .into_iter()
            .collect(),
        provincial_councils: COUNTRY_CB
            .iter()
            .skip(1)
            .map(|item| crate::registry::InstitutionRef::Prc(item).to_list_item())
            .collect(),
        provincial_banks: COUNTRY_CH
            .iter()
            .map(|item| crate::registry::InstitutionRef::Prb(item).to_list_item())
            .collect(),
        warning: None,
    }
}

pub fn find_institution(cid_number: &str) -> Option<InstitutionRef> {
    if let Some(index) = COUNTRY_CB
        .iter()
        .position(|item| item.cid_number == cid_number)
    {
        return Some(if index == 0 {
            crate::registry::InstitutionRef::Nrc(&COUNTRY_CB[index])
        } else {
            crate::registry::InstitutionRef::Prc(&COUNTRY_CB[index])
        });
    }

    COUNTRY_CH
        .iter()
        .find(|item| item.cid_number == cid_number)
        .map(crate::registry::InstitutionRef::Prb)
}

#[cfg(test)]
#[path = "../tests/integration.rs"]
mod integration_tests;
