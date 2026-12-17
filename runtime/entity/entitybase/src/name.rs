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
        update_names(
            old,
            new,
            scope,
            |key| Self::Counts::get(key) != 0 || Self::Sibling::institution_name_count(key) != 0,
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
