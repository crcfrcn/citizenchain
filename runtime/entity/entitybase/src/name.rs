//! 机构名称规范化、冲突检查及索引补齐。 / Normalize names, check conflicts and backfill indexes.

use alloc::borrow::Cow;
use codec::{Decode, DecodeWithMemTracking, Encode, MaxEncodedLen};
use genesis::cid::{code, number};
use scale_info::TypeInfo;
use sp_runtime::traits::{BlakeTwo256, Hash};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    Full,
    Chinese,
    English,
}

impl Field {
    pub const ALL: [Self; 3] = [Self::Full, Self::Chinese, Self::English];

    pub const fn index(self) -> usize {
        match self {
            Self::Full => 0,
            Self::Chinese => 2,
            Self::English => 4,
        }
    }

    pub fn normalize(self, name: &str) -> Cow<'_, str> {
        let name = name.trim();
        match self {
            Self::English => Cow::Owned(name.to_ascii_lowercase()),
            _ => Cow::Borrowed(name),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope {
    City([u8; 2], [u8; 3]),
    Nationwide,
}

pub fn public_school(code: &code::InstitutionCode) -> bool {
    matches!(code::institution_code_text(code), Some("GUN" | "GSCH"))
}

pub fn public_school_key(
    province: [u8; 2], city: [u8; 3], code: code::InstitutionCode, field: Field, name: &str,
) -> NameKey {
    BlakeTwo256::hash_of(&(b"public-school", province, city, code, field.index() as u8, field.normalize(name).as_bytes())).0
}

pub fn public_registration_keys(cid: &[u8], town: &[u8], names: [&[u8]; 3]) -> Result<alloc::vec::Vec<NameKey>, &'static str> {
    use code::AdminLevel;
    let parts = number::parse_cid_number_parts_bytes(cid)?;
    let code = parts.institution;
    if !code::is_public_legal_code(&code) {
        return Ok(alloc::vec::Vec::new());
    }
    let (province, city) = number::cid_scope_codes(cid)?;
    if public_school(&code) {
        return Field::ALL.into_iter().zip(names).filter(|(_, name)| !name.is_empty())
            .map(|(field, name)| Ok(public_school_key(province, city, code, field, core::str::from_utf8(name).map_err(|_| "Invalid school name")?)))
            .collect();
    }
    let key = match code::admin_level(&code).ok_or("Invalid public institution level")? {
        AdminLevel::National => BlakeTwo256::hash_of(&(b"public-national", code)),
        AdminLevel::Province => BlakeTwo256::hash_of(&(b"public-province", province, code)),
        AdminLevel::City => BlakeTwo256::hash_of(&(b"public-city", province, city, code)),
        AdminLevel::Town => {
            if !genesis::cid::country::area::town_belongs_to_city(parts.r5.as_bytes(), town) {
                return Err("Invalid town registration scope");
            }
            BlakeTwo256::hash_of(&(b"public-town", province, city, town, code))
        }
    };
    Ok(alloc::vec![key.0])
}

/// 商号键与地域、机构类型无关。
pub const TRADE_SUFFIXES: &[&str] = &[
    "科技", "旅行", "旅游", "技术", "信息", "咨询", "贸易", "商贸", "网络", "文化", "教育",
    "传媒", "物流", "酒店", "餐饮", "电子", "软件", "实业", "投资", "服务", "制造",
];
pub const MAX_TRADE_NAME_BYTES: usize = 96;
pub type TradeText = frame_support::BoundedVec<u8, frame_support::traits::ConstU32<96>>;

#[derive(codec::Encode, codec::Decode, codec::DecodeWithMemTracking, codec::MaxEncodedLen, scale_info::TypeInfo, Clone, Copy, Debug, PartialEq, Eq)]
pub enum TradeArea {
    ProvinceCity,
    Province,
    City,
    None,
    ShortProvinceCity,
    ShortProvince,
    ShortCity,
}

#[derive(codec::Encode, codec::Decode, codec::DecodeWithMemTracking, codec::MaxEncodedLen, scale_info::TypeInfo, Clone, Debug, PartialEq, Eq)]
pub struct TradeProof {
    pub root: TradeText,
    pub holder: [u8; 32],
    pub certificate: [u8; 32],
    pub evidence: [u8; 32],
}

#[derive(codec::Encode, codec::Decode, codec::DecodeWithMemTracking, codec::MaxEncodedLen, scale_info::TypeInfo, Clone, Debug, PartialEq, Eq)]
pub struct TradeName {
    pub area: TradeArea,
    pub name: TradeText,
    pub proof: Option<TradeProof>,
}

pub fn normalize_trade_name(name: &[u8]) -> Result<alloc::string::String, &'static str> {
    let name = core::str::from_utf8(name).map_err(|_| "商号编码无效")?.trim();
    if name.is_empty() || name.len() > MAX_TRADE_NAME_BYTES {
        return Err("商号为空或超过长度限制");
    }
    name.chars().map(|character| {
        let character = match character as u32 {
            code @ 0xff10..=0xff19 | code @ 0xff21..=0xff3a | code @ 0xff41..=0xff5a =>
                char::from_u32(code - 0xfee0).ok_or("商号字符无效")?,
            _ => character,
        };
        if character.is_ascii_alphanumeric() || matches!(character, '\u{3400}'..='\u{4dbf}' | '\u{4e00}'..='\u{9fff}') {
            Ok(character.to_ascii_lowercase())
        } else {
            Err("商号只能使用汉字、英文字母和数字")
        }
    }).collect()
}

/// 从完整名称开始，只沿末尾行业词向前检查，优先匹配最长保护来源。
pub fn trade_name_candidates(normalized: &str) -> alloc::vec::Vec<&str> {
    let mut positions = [false; MAX_TRADE_NAME_BYTES + 1];
    if normalized.len() > MAX_TRADE_NAME_BYTES { return alloc::vec::Vec::new(); }
    positions[normalized.len()] = true;
    let mut candidates = alloc::vec::Vec::new();
    for end in (1..=normalized.len()).rev() {
        if !positions[end] { continue; }
        let prefix = &normalized[..end];
        candidates.push(prefix);
        for suffix in TRADE_SUFFIXES {
            if let Some(root) = prefix.strip_suffix(suffix) { positions[root.len()] = true; }
        }
    }
    candidates
}

pub fn trade_name_key(normalized: &str) -> NameKey {
    BlakeTwo256::hash_of(&(b"private-trade-name", normalized.as_bytes())).0
}

impl TradeArea {
    pub fn parse(value: &str) -> Result<Self, &'static str> {
        match value {
            "provinceCity" => Ok(Self::ShortProvinceCity),
            "province" => Ok(Self::ShortProvince),
            "city" => Ok(Self::ShortCity),
            "none" => Ok(Self::None),
            _ => Err("行政区名称写法无效"),
        }
    }
}

impl TradeName {
    pub fn unregistered(area: TradeArea, name: &[u8]) -> Result<Self, &'static str> {
        normalize_trade_name(name)?;
        Ok(Self { area, name: name.to_vec().try_into().map_err(|_| "商号过长")?, proof: None })
    }

    pub fn full_names(&self, cid: &[u8]) -> Result<[alloc::vec::Vec<u8>; 6], &'static str> {
        let full = trade_full_name(cid, self)?.into_bytes();
        Ok(core::array::from_fn(|index| if index % 2 == 0 { full.clone() } else { self.name.to_vec() }))
    }
}

pub fn trade_full_name(cid: &[u8], trade: &TradeName) -> Result<alloc::string::String, &'static str> {
    normalize_trade_name(&trade.name)?;
    let parts = number::parse_cid_number_parts_bytes(cid)?;
    trade_full_name_at(parts.r5.as_bytes(), &parts.institution, trade)
}

pub fn trade_full_name_at(r5: &[u8], code: &code::InstitutionCode, trade: &TradeName) -> Result<alloc::string::String, &'static str> {
    normalize_trade_name(&trade.name)?;
    let area = genesis::cid::country::area::city_area(r5).ok_or("商号登记地无效")?;
    // 保留历史抬头的编码和生成规则，新登记使用简写或无行政区。
    let short = |name: &'static str| {
        ["特别行政区", "自治区", "自治州", "自治县", "自治旗", "地区", "省", "市", "盟", "区", "县", "旗"]
            .iter().find_map(|suffix| name.strip_suffix(suffix)).unwrap_or(name)
    };
    let province_short = short(area.province_name);
    let city_short = short(area.city_name);
    let (province, city) = match trade.area {
        TradeArea::ProvinceCity => (area.province_name, area.city_name),
        TradeArea::Province => (area.province_name, ""),
        TradeArea::City => ("", area.city_name),
        TradeArea::None => ("", ""),
        TradeArea::ShortProvinceCity => (province_short, city_short),
        TradeArea::ShortProvince => (province_short, ""),
        TradeArea::ShortCity => ("", city_short),
    };
    let kind = code::institution_code_label(code).ok_or("机构类型无效")?;
    let name = core::str::from_utf8(&trade.name).map_err(|_| "商号编码无效")?.trim();
    Ok(alloc::format!("{province}{city}{name}{kind}"))
}

pub type NameKey = [u8; 32];

#[derive(Encode)]
enum IndexScope {
    Any,
    Nationwide,
    City([u8; 2], [u8; 3]),
}

fn key(field: Field, scope: IndexScope, name: &str) -> NameKey {
    BlakeTwo256::hash_of(&(field.index() as u8, scope, name.as_bytes())).0
}

pub fn conflict_keys(field: Field, name: &str, scope: Scope) -> [Option<NameKey>; 2] {
    let name = field.normalize(name);
    match scope {
        Scope::Nationwide => [Some(key(field, IndexScope::Any, &name)), None],
        Scope::City(province, city) => [
            Some(key(field, IndexScope::Nationwide, &name)),
            Some(key(field, IndexScope::City(province, city), &name)),
        ],
    }
}

fn index_keys(field: Field, name: &str, scope: Scope) -> [NameKey; 2] {
    let specific = match scope {
        Scope::Nationwide => IndexScope::Nationwide,
        Scope::City(province, city) => IndexScope::City(province, city),
    };
    [
        key(field, IndexScope::Any, name),
        key(field, specific, name),
    ]
}

pub fn index_existing_names(names: [&[u8]; 3], scope: Scope, mut insert: impl FnMut(NameKey)) {
    for (field, name) in Field::ALL.into_iter().zip(names) {
        if let Ok(name) = core::str::from_utf8(name) {
            let name = field.normalize(name);
            if !name.is_empty() {
                index_keys(field, &name, scope)
                    .into_iter()
                    .for_each(&mut insert);
            }
        }
    }
}

/// 先校验全部变更名称，再更新名称占用。名称未变更的字段保留原有索引。 / Validate all changed names before updating reservations. Keep the existing index entries for fields whose names did not change.
pub fn update_names(
    old: [&[u8]; 3],
    new: [&[u8]; 3],
    scope: Scope,
    mut is_taken: impl FnMut(&NameKey) -> bool,
    mut update: impl FnMut(NameKey, bool),
) -> Result<(), ()> {
    let mut changes = alloc::vec::Vec::new();
    for ((field, old), new) in Field::ALL.into_iter().zip(old).zip(new) {
        let old = field.normalize(core::str::from_utf8(old).unwrap_or_default());
        let new = field.normalize(core::str::from_utf8(new).map_err(|_| ())?);
        if old == new {
            continue;
        }
        if conflict_keys(field, &new, scope)
            .iter()
            .flatten()
            .any(&mut is_taken)
        {
            return Err(());
        }
        changes.push((field, old, new));
    }
    for (field, old, new) in changes {
        if !old.is_empty() {
            for key in index_keys(field, &old, scope) {
                update(key, false);
            }
        }
        for key in index_keys(field, &new, scope) {
            update(key, true);
        }
    }
    Ok(())
}

#[derive(Clone, Default, Encode, Decode, DecodeWithMemTracking, TypeInfo, MaxEncodedLen)]
pub struct IndexProgress<Cid> {
    pub cursor: Option<Cid>,
    pub ready: bool,
}

impl Scope {
    pub fn for_cid(cid: &[u8]) -> Result<Self, &'static str> {
        let parts = number::parse_cid_number_parts_bytes(cid)?;
        if code::is_public_legal_code(&parts.institution) {
            let (province, city) = number::cid_scope_codes(cid)?;
            Ok(Self::City(province, city))
        } else {
            Ok(Self::Nationwide)
        }
    }

    pub fn conflicts_with(self, other: Self) -> bool {
        self == Self::Nationwide || other == Self::Nationwide || self == other
    }
}

use crate::{InstitutionCidQuery, InstitutionInfo};
use frame_support::{
    storage::{StorageMap, StorageValue},
    weights::{RuntimeDbWeight, Weight},
};

pub trait NameIndex {
    type Cid: codec::FullCodec + AsRef<[u8]>;
    type Name: AsRef<[u8]>;
    type Block;
    type Counts: StorageMap<NameKey, u32, Query = u32>;
    type Progress: StorageValue<IndexProgress<Self::Cid>, Query = IndexProgress<Self::Cid>>;
    type Sibling: InstitutionCidQuery<Self::Cid>;
    type Error;
    const BUILDING: Self::Error;
    const INVALID_CID: Self::Error;
    const CONFLICT: Self::Error;
    fn entries(
        cursor: Option<&Self::Cid>,
    ) -> impl Iterator<
        Item = (
            Self::Cid,
            InstitutionInfo<Self::Block, Self::Name, Self::Cid>,
        ),
    >;
    fn db_weight() -> RuntimeDbWeight;

    fn update_name_index(
        cid: &Self::Cid,
        old: [&[u8]; 3],
        new: [&[u8]; 3],
    ) -> Result<(), Self::Error> {
        if old == new {
            return Ok(());
        }
        if !Self::Progress::get().ready || !Self::Sibling::institution_names_ready() {
            return Err(Self::BUILDING);
        }
        let scope = Scope::for_cid(cid.as_ref()).map_err(|_| Self::INVALID_CID)?;
        let school = number::parse_cid_number_parts_bytes(cid.as_ref())
            .ok().is_some_and(|parts| public_school(&parts.institution));
        update_names(
            old,
            new,
            scope,
            |key| !school && (Self::Counts::get(key) != 0 || Self::Sibling::institution_name_count(key) != 0),
            Self::change_name_count,
        )
        .map_err(|_| Self::CONFLICT)
    }

    fn change_name_count(key: NameKey, add: bool) {
        Self::Counts::mutate_exists(key, |count| {
            let previous = count.unwrap_or_default();
            let next = if add {
                previous.saturating_add(1)
            } else {
                previous.saturating_sub(1)
            };
            *count = (next != 0).then_some(next);
        });
    }

    /// Historic duplicates are counted, so renaming one institution cannot free the other one's name.
    /// The cursor and counts advance together in the same block; name writes wait for both indexes.
    fn backfill_names(remaining: Weight) -> Weight {
        let db = Self::db_weight();
        let base = db.reads(1).saturating_add(Weight::from_parts(0, 4096));
        let finish = db.writes(1);
        let row = db
            .reads_writes(8, 6)
            .saturating_add(Weight::from_parts(15_000_000, 32_768));
        if !base.all_lte(remaining) {
            return Weight::zero();
        }
        let mut progress = Self::Progress::get();
        if progress.ready
            || !base
                .saturating_add(finish)
                .saturating_add(row)
                .all_lte(remaining)
        {
            return base;
        }
        let cursor = progress.cursor.take();
        let mut entries = Self::entries(cursor.as_ref());
        let mut used = base.saturating_add(finish);
        for _ in 0..128 {
            if !used.saturating_add(row).all_lte(remaining) {
                break;
            }
            used = used.saturating_add(row);
            let Some((cid, info)) = entries.next() else {
                progress.ready = true;
                progress.cursor = None;
                break;
            };
            if let Ok(scope) = Scope::for_cid(cid.as_ref()) {
                index_existing_names(
                    [
                        info.full_name.as_ref(),
                        info.full_name_zh.as_ref(),
                        info.full_name_en.as_ref(),
                    ],
                    scope,
                    |key| Self::change_name_count(key, true),
                );
            }
            progress.cursor = Some(cid);
        }
        Self::Progress::put(progress);
        used
    }
}
