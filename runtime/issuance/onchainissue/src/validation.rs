//! 校验代币机构上下文、精度、支持类别及禁词。 / Check the context, accuracy, support categories and forbidden words of the token institution.

use crate::types::AssetClass;
use sp_std::vec::Vec;

/// decimals 范围铁律：`0..=18`（与 ERC-20 主流上限对齐，与 GMB 2 位精度兼容）。 / The decimals range is 0..=18, matching the common ERC-20 upper bound and accommodating GMB with 2 decimal places.
pub const MIN_DECIMALS: u8 = 0;
pub const MAX_DECIMALS: u8 = 18;

/// 校验发行机构 CID 与资产执行账户。 / Check the issuing institution CID and asset execution account.
///
/// 具体“CID 是否已注册、执行账户是否属于 CID、发起人是否在 CID 的 admins 中” / Specific "Whether CID has been registered, whether the executive account belongs to CID, and whether the promoter is in the admins of CID"
/// 由 pallet 通过 entity/admins 唯一真源完成；本函数只做空值拒绝。 / It is completed by pallet through the only true source of entity/admins; this function only rejects empty values.
pub fn ensure_institution_context<AccountId: codec::Encode>(
    actor_cid_number: &[u8],
    execution_account_id: &AccountId,
) -> Result<(), &'static str> {
    if actor_cid_number.is_empty() || execution_account_id.encode().is_empty() {
        Err("institution_context_not_allowed")
    } else {
        Ok(())
    }
}

/// 校验 decimals 在合法区间。 / Check decimals within the legal interval.
pub fn ensure_decimals_in_range(decimals: u8) -> Result<(), &'static str> {
    if (MIN_DECIMALS..=MAX_DECIMALS).contains(&decimals) {
        Ok(())
    } else {
        Err("decimals_out_of_range")
    }
}

/// 校验资产 class 是否被第一期支持。 / Check whether the asset class is supported by the first phase.
///
/// Pegged 协议位预留,当前一律 reject,避免锚定语义滑入。 / Pegged protocol bits are reserved, and all are currently rejected to avoid anchoring semantics slipping in.
pub fn ensure_class_supported(class: &AssetClass) -> Result<(), &'static str> {
    match class {
        AssetClass::Plain => Ok(()),
        AssetClass::Pegged => Err("unsupported_asset_class"),
    }
}

/// 检查字段是否命中黑名单(忽略大小写,中文直接字节匹配)。 / Check whether the field is blacklisted (ignore case, Chinese direct byte matching).
///
/// 输入字段先全部 ASCII 小写化,再与黑名单逐词 substring 匹配。 / The input fields are all subscribed in ASCII first, and then matched with the blacklist word-by-word substring.
/// 中文 UTF-8 字节固定,直接匹配。本函数是 O(N×M) 朴素扫描, / Chinese UTF-8 bytes fixed, direct matching. This function is O(N×M) simple scan,
/// 词表规模小(<256 条)+ 字段长度小(<256 字节)下足够,无需 Aho-Corasick。 / A small word list size (<256) + small field length (<256 bytes) is sufficient, no need for Aho-Corasick.
pub fn contains_blacklisted_word(field: &[u8], blacklist: &[Vec<u8>]) -> bool {
    let lowered: Vec<u8> = field
        .iter()
        .map(|&b| if b.is_ascii_uppercase() { b + 32 } else { b })
        .collect();
    blacklist.iter().any(|word| {
        if word.is_empty() || word.len() > lowered.len() {
            return false;
        }
        lowered.windows(word.len()).any(|w| w == word.as_slice())
    })
}
