//! 机构登记与链上存储共用的全称字段及重名检查范围。 / Institution full-name fields and uniqueness scopes shared by registration and on-chain storage.

use alloc::borrow::Cow;
use codec::{Decode, DecodeWithMemTracking, Encode, MaxEncodedLen};
use primitives::cid::{code, number};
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
