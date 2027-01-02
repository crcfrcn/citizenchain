//! 按真实Runtime元数据定位存储，解码SCALE账户并安全截断UTF-8展示文本。 / Locate and store according to the real Runtime metadata, decode the SCALE account and safely truncate the UTF-8 display text.

#![allow(clippy::result_large_err)]
use runtime;
use std::collections::BTreeMap;

use codec::{Decode, Encode};

use frame_metadata::RuntimeMetadata;
use frame_metadata::RuntimeMetadataPrefixed;
use frame_metadata::META_RESERVED;

/// 原生规则使用编译期类型的键，物理存储名由执行区块的真实元数据决定。 / The native rule uses the keys of the compilation period type, and the physical storage name is determined by the real metadata of the execution block.
/// 按稳定 pallet 编号定位前缀；不修改键后缀、SCALE 值或链状态，也不按版本猜测名称。 / Position the prefix according to the stable pallet number; do not modify the key suffix, SCALE value or chain status, and do not guess the name by version.
#[derive(Clone)]
pub struct RuntimeStorage {
    prefixes: Vec<([u8; 16], [u8; 16])>,
    entity_layouts: [Option<runtime::InstitutionLayout>; 2],
    entity_migration: runtime::MigrationState,
    migration: runtime::MigrationState,
}

/// 原始记录及其已确定的物理布局；旧账户字段不代表人员资格。 / The original record and its determined physical layout; the old account field does not represent personnel qualifications.
pub struct StorageRecord {
    /// 节点从所查询物理键取得的原始SCALE值。 / The original SCALE value obtained by the node from the queryed physical key.
    pub bytes: Vec<u8>,
    /// 布局由实际元数据或已验证迁移来源确定，不能试解码猜测。 / Determine the layout from actual metadata or verified migration provenance; do not guess by attempting decodes.
    pub legacy: bool,
}

impl RuntimeStorage {
    fn names(bytes: &[u8]) -> Result<BTreeMap<u8, String>, String> {
        let metadata = decode_runtime_metadata(bytes)?;
        let names: Vec<_> = match metadata {
            frame_metadata::RuntimeMetadata::V14(value) => value
                .pallets
                .into_iter()
                .map(|p| (p.index, p.name, p.storage.map(|storage| storage.prefix)))
                .collect(),
            frame_metadata::RuntimeMetadata::V15(value) => value
                .pallets
                .into_iter()
                .map(|p| (p.index, p.name, p.storage.map(|storage| storage.prefix)))
                .collect(),
            frame_metadata::RuntimeMetadata::V16(value) => value
                .pallets
                .into_iter()
                .map(|p| (p.index, p.name, p.storage.map(|storage| storage.prefix)))
                .collect(),
            _ => return Err("节点守卫不支持该 Runtime 元数据".into()),
        };
        let mut indexed = BTreeMap::new();
        let mut occupied = std::collections::BTreeSet::new();
        let mut storage_prefixes = std::collections::BTreeSet::new();
        for (index, name, storage) in names {
            let prefix = storage.unwrap_or_else(|| name.clone());
            if name.is_empty()
                || prefix.is_empty()
                || indexed.insert(index, prefix.clone()).is_some()
                || !occupied.insert(name)
                || !storage_prefixes.insert(prefix)
            {
                return Err("Runtime 元数据包含空名称或重复 pallet 身份".into());
            }
        }
        Ok(indexed)
    }

    /// 根据执行 Runtime 的完整元数据建立存储定位，重复身份和受保护模块缺失均失败。 / Based on the complete metadata of running Runtime, storage positioning is established, and duplicate identities and missing protected modules fail.
    pub fn from_metadata(bytes: &[u8]) -> Result<Self, String> {
        let compiled =
            runtime::Runtime::metadata_at_version(16).ok_or("节点编译期缺少 V16 元数据")?;
        let actual = Self::names(bytes)?;
        let mut prefixes = Vec::new();
        for (index, name) in Self::names(compiled.as_slice())? {
            if let Some(owner) = actual.get(&index) {
                // 23 号先后用于旧发行模块和公民付。旧发行保留该历史区块的物理键归属。
                // Index 23 was reused for Citizen Pay. Historical issuance keeps its own storage namespace.
                if matches!(
                    (index, name.as_str(), owner.as_str()),
                    (23, "CitizenPay", "OnchainIssuance" | "OnchainIssue")
                ) {
                    continue;
                }
                let source = sp_crypto_hashing::twox_128(name.as_bytes());
                let target = sp_crypto_hashing::twox_128(owner.as_bytes());
                if source != target {
                    prefixes.push((source, target));
                }
            } else if matches!(name.as_str(), "System" | "Balances" | "Genesis") {
                return Err(format!("Runtime 元数据缺少受保护 pallet 编号 {index}"));
            }
        }
        let mut entity_layouts = [None, None];
        macro_rules! layouts {
            ($metadata:expr) => {
                for pallet in &$metadata.pallets {
                    if !matches!(pallet.index, 30 | 31) { continue; }
                    let storage = pallet.storage.as_ref().ok_or("实体元数据缺少存储声明")?;
                    let entry = storage.entries.iter().find(|s| s.name == "Institutions")
                        .ok_or("实体元数据缺少机构表")?;
                    let frame_metadata::v14::StorageEntryType::Map { value, .. } = &entry.ty
                    else { return Err("机构表不是映射".into()); };
                    entity_layouts[(pallet.index - 30) as usize] = Some(
                        runtime::guard_institution_layout(&$metadata.types, value.id)
                            .map_err(|e| format!("机构元数据布局非法:{e:?}"))?);
                }
            };
        }
        match decode_runtime_metadata(bytes)? {
            RuntimeMetadata::V14(value) => layouts!(value),
            RuntimeMetadata::V15(value) => layouts!(value),
            RuntimeMetadata::V16(value) => layouts!(value),
            _ => return Err("机构元数据版本不受支持".into()),
        }
        Ok(Self {
            prefixes,
            entity_layouts,
            entity_migration: runtime::MigrationState::NotStarted,
            migration: runtime::MigrationState::NotStarted,
        })
    }

    /// 机构原始值布局来自同一执行元数据；缺失声明不能视为新布局。 / The raw institution-value layout comes from the same execution metadata; a missing declaration does not imply the new layout.
    pub fn entity_legacy(&self, public: bool) -> Result<bool, String> {
        self.entity_layouts[usize::from(!public)]
            .map(|layout| layout == runtime::InstitutionLayout::Legacy)
            .ok_or("实体元数据缺失".into())
    }

    /// 迁移进度只经Runtime所属接口解析，错误记录不能退化成未迁移状态。 / Parse migration progress only through the Runtime-owned interface; an erroneous record must not degrade into a not-migrated state.
    pub fn with_state(
        mut self,
        read: impl Fn(&[u8]) -> Result<Option<Vec<u8>>, String>,
    ) -> Result<Self, String> {
        let error = std::cell::RefCell::new(None);
        let owned_read = |key: &[u8]| match read(key) {
            Ok(value) => value,
            Err(reason) => {
                *error.borrow_mut() = Some(reason);
                None
            }
        };
        let stage = runtime::guard_migration_state(&owned_read);
        let entity = runtime::guard_entity_migration_state(&owned_read);
        if let Some(reason) = error.into_inner() {
            return Err(reason);
        }
        self.migration = stage.map_err(|e| format!("迁移阶段非法:{e:?}"))?;
        self.entity_migration = entity.map_err(|e| format!("实体迁移阶段非法:{e:?}"))?;
        if self.migration != runtime::MigrationState::NotStarted
            && (self.entity_legacy(true)? || self.entity_legacy(false)?)
        {
            return Err("迁移标记与执行元数据布局冲突".into());
        }
        Ok(self)
    }

    /// 当前存储所属迁移阶段，仅供节点检查中间状态，不授予任何业务权限。 / The migration stage of the current storage is only for the node to check the intermediate status, and no business permissions are granted.
    pub fn migration(&self) -> runtime::MigrationState {
        self.migration
    }

    fn entity_key(key: &[u8]) -> Option<bool> {
        for public in [true, false] {
            let (_, target) = runtime::guard_entity_names(public);
            if key.starts_with(&sp_crypto_hashing::twox_128(target)) {
                return Some(public);
            }
        }
        None
    }

    /// 固定阶段内准确定位记录；迁移中才读取该迁移公开声明的未搬来源。 / Accurately locate the record in a fixed stage; only read the unmoved source of the migration public declaration during the migration.
    pub fn read_raw(
        &self,
        key: &[u8],
        read: impl Fn(&[u8]) -> Result<Option<Vec<u8>>, String>,
    ) -> Result<Option<StorageRecord>, String> {
        let actual = self.key(key, true);
        let primary = read(&actual)?;
        let Some(public) = Self::entity_key(key) else {
            return Ok(primary.map(|bytes| StorageRecord {
                bytes,
                legacy: false,
            }));
        };
        if self.entity_migration != runtime::MigrationState::Running {
            let legacy = self.entity_legacy(public)?;
            return Ok(primary.map(|bytes| StorageRecord { bytes, legacy }));
        }
        let (source, _) = runtime::guard_entity_names(public);
        let old_key = [sp_crypto_hashing::twox_128(source).as_slice(), &key[16..]].concat();
        let old = read(&old_key)?;
        match (primary, old) {
            (Some(bytes), Some(old)) => {
                if key.get(16..32)
                    == Some(sp_crypto_hashing::twox_128(b":__STORAGE_VERSION__:").as_slice())
                {
                    let layout = self.entity_layouts[usize::from(!public)]
                        .ok_or("实体元数据缺失")?;
                    runtime::guard_entity_versions(layout, &old, &bytes)
                        .map_err(|e| format!("FRAME初始化实体版本键非法:{e:?}"))?;
                    return Ok(Some(StorageRecord {
                        bytes,
                        legacy: false,
                    }));
                }
                if key.get(16..32)
                    != Some(sp_crypto_hashing::twox_128(b"InstitutionRoleAssignments").as_slice())
                {
                    return Err("迁移来源与目标记录冲突".into());
                }
                runtime::guard_partial_assignments(key, &old, &bytes, |key| {
                    read(key).map_err(|_| sp_runtime::DispatchError::Other("读取任职迁移状态失败"))
                })
                .map_err(|e| format!("任职迁移中间状态非法:{e:?}"))?;
                Ok(Some(StorageRecord {
                    bytes: old,
                    legacy: true,
                }))
            }
            (Some(bytes), _) => Ok(Some(StorageRecord {
                bytes,
                legacy: false,
            })),
            (None, Some(bytes)) => Ok(Some(StorageRecord {
                bytes,
                legacy: true,
            })),
            (None, None) => Ok(None),
        }
    }

    /// 永久事实统一由所属Runtime解释机构布局；其它值原样交给各自规则。 / The permanent fact is unified by the layout of the Runtime interpretation agency; other values are handed over to the respective rules as they are.
    pub fn read(
        &self,
        key: &[u8],
        read: impl Fn(&[u8]) -> Result<Option<Vec<u8>>, String>,
    ) -> Result<Option<Vec<u8>>, String> {
        let Some(record) = self.read_raw(key, &read)? else {
            return Ok(None);
        };
        if Self::entity_key(key).is_some()
            && key.get(16..32) == Some(sp_crypto_hashing::twox_128(b"Institutions").as_slice())
        {
            let public = Self::entity_key(key).ok_or("机构存储归属缺失")?;
            let declared = if record.legacy {
                runtime::InstitutionLayout::Legacy
            } else {
                self.entity_layouts[usize::from(!public)].ok_or("机构元数据缺失")?
            };
            let error = std::cell::RefCell::new(None);
            let layout =
                runtime::guard_institution_state_layout(declared, key, |key| match read(key) {
                    Ok(value) => value,
                    Err(reason) => {
                        *error.borrow_mut() = Some(reason);
                        None
                    }
                });
            if let Some(reason) = error.into_inner() {
                return Err(reason);
            }
            return runtime::guard_institution(&record.bytes,
                layout.map_err(|e| format!("机构记录布局非法:{e:?}"))?,
            )
                .map(|info| Some(info.encode()))
                .map_err(|e| format!("机构事实解码失败:{e:?}"));
        }
        Ok(Some(record.bytes))
    }

    /// 迁移中的来源键仍由Runtime声明解释，未知来源不能当作普通无关键。 / The source key in migration is still explained by the Runtime declaration, and the unknown source cannot be regarded as ordinary keyless.
    pub fn logical_key(&self, key: &[u8]) -> Result<Vec<u8>, String> {
        if self.entity_migration == runtime::MigrationState::Complete && runtime::guard_retired_key(key) {
            return Err("迁移完成后仍存在已退役来源键".into());
        }
        if self.entity_migration == runtime::MigrationState::Running {
            if let Some(target) =
                runtime::guard_migration_target(key).map_err(|e| format!("迁移键非法:{e:?}"))?
            {
                return Ok(target);
            }
        }
        Ok(self.key(key, false))
    }

    /// 枚举必须覆盖当前阶段的全部真实来源，不能漏掉尚未搬迁的机构记录。 / The enumeration must cover all the real sources at the current stage, and the records of the institutions that have not been relocated cannot be omitted.
    pub fn physical_prefixes(&self, logical: &[u8]) -> Vec<Vec<u8>> {
        let mut prefixes = vec![self.key(logical, true)];
        if self.entity_migration == runtime::MigrationState::Running {
            if let Some(public) = Self::entity_key(logical) {
                let (source, _) = runtime::guard_entity_names(public);
                let prefix = [
                    sp_crypto_hashing::twox_128(source).as_slice(),
                    &logical[16..],
                ]
                .concat();
                if !prefixes.contains(&prefix) {
                    prefixes.push(prefix);
                }
            }
        }
        prefixes
    }

    /// 定位永久规则读取的键。机构搬迁中，未搬来源仍属于同一逻辑记录。 / Locate keys read by permanent rules, including unmoved institutional records during relocation.
    pub fn protected_key(&self, key: &[u8], relevant: impl Fn(&[u8]) -> bool) -> Option<Vec<u8>> {
        let logical = self.key(key, false);
        if relevant(&logical) {
            return Some(logical);
        }
        if self.entity_migration == runtime::MigrationState::Running {
            for public in [true, false] {
                let (source, target) = runtime::guard_entity_names(public);
                let prefix = sp_crypto_hashing::twox_128(source);
                if let Some(suffix) = key.strip_prefix(prefix.as_slice()) {
                    let logical = [sp_crypto_hashing::twox_128(target).as_slice(), suffix].concat();
                    if relevant(&logical) {
                        return Some(logical);
                    }
                }
            }
        }
        None
    }

    /// 只投影永久规则观察的变更。按两个状态的真实布局读取，不验证其它模块的版本、改名或退役。 / Project only changes observed by permanent rules, using each state's actual layout.
    pub fn protected_changes(
        &self,
        post: &Self,
        raw: &BTreeMap<Vec<u8>, Option<Vec<u8>>>,
        read_parent: impl Fn(&[u8]) -> Result<Option<Vec<u8>>, String>,
        relevant: impl Fn(&[u8]) -> bool,
    ) -> Result<BTreeMap<Vec<u8>, Option<Vec<u8>>>, String> {
        let read_post = |key: &[u8]| match raw.get(key) {
            Some(value) => Ok(value.clone()),
            None => read_parent(key),
        };
        let mut touched = BTreeMap::<Vec<u8>, Vec<&Vec<u8>>>::new();
        for key in raw.keys() {
            let before_key = self.protected_key(key, &relevant);
            let after_key = post.protected_key(key, &relevant);
            let logical = match (before_key, after_key) {
                (Some(before), Some(after)) if before != after && before != *key => {
                    if after != *key {
                        return Err("受保护存储键归属冲突".into());
                    }
                    Some(before)
                }
                (before, after) => after.or(before),
            };
            if let Some(logical) = logical {
                touched.entry(logical).or_default().push(key);
            }
        }
        let mut delta = BTreeMap::new();
        for (logical, keys) in touched {
            let prior = self.physical_prefixes(&logical);
            let next = post.physical_prefixes(&logical);
            for key in keys {
                if raw[key].is_some() && !next.contains(key) {
                    return Err("变更写入了非所属的受保护存储命名空间".into());
                }
            }
            let mut moved = false;
            for source in prior.iter().filter(|source| !next.contains(source)) {
                if read_parent(source)?.is_none() {
                    continue;
                }
                if read_post(source)?.is_some() {
                    return Err("受保护存储搬迁后仍保留来源记录".into());
                }
                moved = true;
            }
            let after = post.read(&logical, &read_post)?;
            // 只省略等值的真实搬迁。普通同值写入、删除和变更仍交给永久规则。 / Only omit an actual unchanged relocation. Keep ordinary rewrites, deletions and changes.
            if moved && after.is_some() && self.read(&logical, &read_parent)? == after {
                continue;
            }
            delta.insert(logical, after);
        }
        Ok(delta)
    }

    /// 解释同一已执行区块的物理搬迁，只有已声明且真实存在的来源删除才能合并。 / Explain the physical relocation of the same executed block, and only the declared and real source deletion can be merged.
    /// 搬迁后立即消费仍保留逻辑删除，普通同值写入仍保留；不修改原始delta或提交状态。 / Immediately after relocation, consumption is still retained for logical deletion, and ordinary equivalent writing is still retained; the original delta or submission status is not modified.
    pub fn transition_changes(
        &self,
        post: &Self,
        raw: &BTreeMap<Vec<u8>, Option<Vec<u8>>>,
        read_parent: impl Fn(&[u8]) -> Result<Option<Vec<u8>>, String>,
    ) -> Result<BTreeMap<Vec<u8>, Option<Vec<u8>>>, String> {
        let read_post = |key: &[u8]| match raw.get(key) {
            Some(value) => Ok(value.clone()),
            None => read_parent(key),
        };
        let mut grouped = BTreeMap::<Vec<u8>, Vec<(&Vec<u8>, &Option<Vec<u8>>)>>::new();
        // 地址模块退役时只允许同步删除父状态的零版本键。 / Only retire the parent zero-version marker alongside AddressRetired.
        let storage_key = |module: &[u8], item: &[u8]| {
            [sp_crypto_hashing::twox_128(module), sp_crypto_hashing::twox_128(item)].concat()
        };
        let version = storage_key(b"Address", b":__STORAGE_VERSION__:");
        let retired = storage_key(b"RuntimeMigrations", b"AddressRetired");
        if raw.contains_key(&version) || raw.contains_key(&retired) {
            let prior = read_parent(&version)?;
            if raw.get(&retired).and_then(Option::as_deref) != Some(&[1][..])
                || read_parent(&retired)?.is_some()
                || !matches!((prior.as_deref(), raw.get(&version)), (Some([0, 0]), Some(None)) | (None, None))
            {
                return Err("地址模块退役版本键或完成标记不一致".into());
            }
        }
        let square = sp_crypto_hashing::twox_128(runtime::RETIRED_SQUARE);
        let obsolete = runtime::PERSONAL_VERSIONS.map(|p| sp_crypto_hashing::twox_128(p));
        let old_bank = sp_crypto_hashing::twox_128(runtime::OFFBANK_PREVIOUS_NAME.as_bytes());
        let bank = sp_crypto_hashing::twox_128(b"Offbank");
        let switching_bank = self.key(&bank, true) == old_bank && post.key(&bank, true) == bank;
        let mut removed = Vec::new();
        for (key, value) in raw {
            if switching_bank && key.starts_with(&square) {
                if value.is_some() || removed.len() >= 10 { return Err("退役广场写入或删除范围非法".into()); }
                let old = read_parent(key)?.ok_or("广场清理缺少原记录")?;
                removed.push((key.clone(), old));
                continue;
            }
            if switching_bank && obsolete.iter().any(|prefix| key.starts_with(prefix)) {
                if key.len() != 32 || key[16..] != version[16..] || value.is_some()
                    || read_parent(key)?.as_deref() != Some(&[0,0][..]) {
                    return Err("旧个人模块只能删除零版本键".into());
                }
                continue;
            }
            if switching_bank && key.starts_with(&old_bank) {
                let target = runtime::guard_migration_target(key).map_err(|_| "旧清算行键非法")?
                    .ok_or("旧清算行键无目标")?;
                let previous = read_parent(key)?.ok_or("旧清算行记录缺失")?;
                if value.is_some() || read_parent(&target)?.is_some()
                    || raw.get(&target).and_then(Option::as_ref) != Some(&previous) {
                    return Err("清算行迁移必须保留原值且目标为空".into());
                }
                grouped.entry(target).or_default().push((key,value));
                continue;
            }
            if key == &version {
                grouped.entry(key.clone()).or_default().push((key, value));
                continue;
            }
            let parent_key = self.logical_key(key)?;
            // 完成块必须删除最后的来源键；完成态禁止的是残留/重写，不能拒绝本次真实删除。 / The completion block must delete the last source key; the completion state prohibits residual/rewriting, and cannot refuse this real deletion.
            let post_key = if value.is_none()
                && self.entity_migration == runtime::MigrationState::Running
                && post.entity_migration == runtime::MigrationState::Complete
                && runtime::guard_retired_key(key)
            {
                parent_key.clone()
            } else {
                post.logical_key(key)?
            };
            let logical = if parent_key != *key {
                parent_key
            } else {
                post_key
            };
            grouped.entry(logical).or_default().push((key, value));
        }
        if !removed.is_empty() && !runtime::approved_square_rows(&removed) {
            return Err("广场退役必须与核准清单完全一致".into());
        }
        let mut delta = BTreeMap::new();
        let grandpa = sp_crypto_hashing::twox_128(b"GrandpaKey");
        let previous_manage = sp_crypto_hashing::twox_128(b"manage");
        let manage = sp_crypto_hashing::twox_128(b"Manage");
        let key_tables = [b"CurrentGrandpaKeys".as_slice(), b"GrandpaKeyOwnerByKey"]
            .map(sp_crypto_hashing::twox_128);
        let old_version = storage_key(b"GrandpaKey", b":__STORAGE_VERSION__:");
        for (logical, records) in grouped {
            let target = post.key(&logical, true);
            // 模块 15 切换前缀时，目标写入不能遗漏对应来源删除。
            if target.starts_with(&manage) {
                let prior = self.key(&logical, true);
                if prior.starts_with(&previous_manage) && raw.get(&prior) != Some(&None) {
                    return Err("管理模块迁移缺少来源删除".into());
                }
            }
            let mut source = None;
            for (key, value) in &records {
                let vote_engine_move = self.key(&logical, true) == **key
                    && runtime::guard_vote_engine_migration_target(key).as_ref() == Some(&logical);
                // 仅核对同一模块编号上的旧键删除与新键写入。 / Verify the source deletion and destination write at the same pallet index.
                let mut key_move = false;
                if key.starts_with(&previous_manage) && target.starts_with(&manage) {
                    // 旧模块 15 的同名表必须成对删除、写入，禁止覆盖或变更内容。
                    if value.is_some() || self.key(&logical, true) != **key
                        || runtime::guard_manage_target(key).as_ref() != Some(&target)
                        || read_parent(&target)?.is_some()
                    {
                        return Err("管理模块迁移来源或目标非法".into());
                    }
                    let previous = read_parent(key)?.ok_or("管理模块迁移来源缺失")?;
                    if raw.get(&target).and_then(Option::as_ref) != Some(&previous)
                        || (key.len() == 32 && key[16..] == old_version[16..] && previous != [0, 0])
                    {
                        return Err("管理模块迁移记录不一致".into());
                    }
                    key_move = true;
                }
                if value.is_none() && key.starts_with(&grandpa)
                    && (target.starts_with(&manage) || target.starts_with(&previous_manage))
                    && self.key(&logical, true) == **key && key[16..] == target[16..]
                {
                    let previous = read_parent(key)?.ok_or("旧终局性记录不存在")?;
                    let next = raw.get(&target).and_then(Option::as_deref).ok_or("缺少终局性迁移目标")?;
                    if read_parent(&target)?.is_some() {
                        return Err("终局性迁移目标已占用".into());
                    }
                    key_move = if **key == old_version {
                        previous == [1, 0] && next == [0, 0]
                    } else {
                        key.len() > 32 && key_tables.iter().any(|table| key[16..32] == *table)
                            && previous == next
                    };
                    if !key_move {
                        return Err("终局性迁移键或值不符".into());
                    }
                }
                // 删除记录的排序不代表来源身份；目标也可能在同一初始化中被消费。 / The sorting of deleted records does not represent the identity of the source; the target may also be consumed in the same initialization.
                if value.is_none()
                    && **key != target
                    && (key_move || vote_engine_move || runtime::guard_migration_target(key)
                        .map_err(|e| format!("迁移键非法:{e:?}"))?
                        .is_some_and(|target| target == logical))
                    && source.replace(*key).is_some()
                {
                    return Err("同一逻辑键存在多个声明迁移来源".into());
                }
            }
            let moved = if let Some(source) = source {
                (self.entity_migration == runtime::MigrationState::Running
                    || post.entity_migration == runtime::MigrationState::Running
                    || self.key(&logical, true) != target)
                    && read_parent(source)?.is_some()
                    && read_post(source)?.is_none()
            } else {
                false
            };
            if records.len() > 1
                && (!moved
                    || records.len() != 2
                    || !records.iter().all(|(key, _)| Some(*key) == source || **key == target)
                    // 双删除只允许消费刚搬入的目标，不能掩盖父状态已有的双来源冲突。 / Double deletion only allows consumption of newly moved targets, and cannot cover up the dual-source conflicts that are already in the parent state.
                    || raw.get(&target).is_some_and(Option::is_none)
                        && read_parent(&target)?.is_some())
            {
                return Err(format!(
                    "节点守卫存储键归属冲突：逻辑前缀{}，来源{}个，已验证搬迁{}",
                    hex::encode(&logical[..logical.len().min(32)]),
                    records.len(),
                    moved
                ));
            }
            let before = self.read(&logical, &read_parent)?;
            let after = post.read(&logical, &read_post)?;
            if moved && before == after && after.is_some() {
                continue;
            }
            for (key, value) in &records {
                if value.is_some()
                    && **key != post.key(&logical, true)
                    && !(post.entity_migration == runtime::MigrationState::Running
                        && runtime::guard_migration_target(key)
                            .map_err(|e| format!("迁移键非法:{e:?}"))?
                            .is_some_and(|target| target == logical))
                {
                    return Err("变更写入了非所属存储命名空间".into());
                }
            }
            delta.insert(logical, after);
        }
        Ok(delta)
    }

    /// 父状态归写入它的 Runtime 所有；set_code更新代码后的首块尚未执行名称迁移。 / The parent state belongs to the Runtime written to it; the name migration has not been performed on the first block after the set_code update code.
    pub fn at_state(
        client: &crate::types::FullClient,
        at: <runtime::opaque::Block as sp_runtime::traits::Block>::Hash,
    ) -> Result<Self, String> {
        use sp_api::{Metadata as _, ProvideRuntimeApi as _};
        use sp_runtime::traits::Header as _;
        let header = client
            .header(at)
            .map_err(|e| e.to_string())?
            .ok_or("存储所属区块不存在")?;
        let writer = if *header.number() == 0 {
            at
        } else {
            *header.parent_hash()
        };
        let metadata = client
            .runtime_api()
            .metadata(writer)
            .map_err(|e| e.to_string())?;
        Self::from_metadata(metadata.as_slice())
    }

    /// actual为true时定位真实读取键，为false时转为原生规则的键；后缀原样保留。 / When actual is true, it locates the real reading key, and when it is false, it turns into the key of the native rule; the suffix is kept as it is.
    pub fn key(&self, key: &[u8], actual: bool) -> Vec<u8> {
        for (compiled, runtime) in &self.prefixes {
            let (from, to) = if actual {
                (compiled, runtime)
            } else {
                (runtime, compiled)
            };
            if key.starts_with(from) {
                return [to.as_slice(), &key[16..]].concat();
            }
        }
        key.to_vec()
    }

    /// 为原生规则组织只读变更视图，保留删除事实并拒绝归属冲突。 / Organize a read-only change view for the native rule, retain the deletion of facts and refuse to attribute conflicts.
    pub fn changes(
        &self,
        raw: &BTreeMap<Vec<u8>, Option<Vec<u8>>>,
    ) -> Result<BTreeMap<Vec<u8>, Option<Vec<u8>>>, String> {
        let mut result = BTreeMap::new();
        for (key, value) in raw {
            if result.insert(self.key(key, false), value.clone()).is_some() {
                return Err("节点守卫存储键归属冲突".into());
            }
        }
        Ok(result)
    }
}

/// 父块事件解码和RPC能力探测只信任该块Runtime自身的完整元数据。 / Parent block event decoding and RPC capability detection only trust the complete metadata of the block Runtime itself.
pub fn decode_runtime_metadata(raw: &[u8]) -> Result<RuntimeMetadata, String> {
    let mut input = raw;
    let RuntimeMetadataPrefixed(prefix, metadata) = RuntimeMetadataPrefixed::decode(&mut input)
        .map_err(|_| "Runtime元数据SCALE解码失败".to_string())?;
    if prefix != META_RESERVED || !input.is_empty() {
        return Err("Runtime元数据前缀或尾随字节非法".into());
    }
    if !matches!(
        &metadata,
        RuntimeMetadata::V14(_) | RuntimeMetadata::V15(_) | RuntimeMetadata::V16(_)
    ) {
        return Err("Runtime元数据版本不受支持".into());
    }
    Ok(metadata)
}

// ──── SCALE 解码 ──── / ──── SCALE decoding ────

/// 使用本链真实 AccountInfo 类型，拒绝截断及尾随数据，不以固定偏移猜测余额。 / Use the real AccountInfo type of this chain, refuse truncation and tailing data, and do not guess the balance by fixed offset.
pub type AccountInfo = frame_system::AccountInfo<
    runtime::Nonce,
    <runtime::Runtime as frame_system::Config>::AccountData,
>;

pub fn decode_account(data: &[u8]) -> Result<AccountInfo, String> {
    use codec::DecodeAll;
    AccountInfo::decode_all(&mut &data[..]).map_err(|e| format!("System::Account 解码失败: {e}"))
}

/// 总余额包含保留资金及账户保留金；冻结额限制支出，不重复计入资产。 / The total balance includes reserved funds and account reserved funds; the frozen amount limits expenditure and is not duplicated into assets.
pub fn account_total(account: &AccountInfo) -> Result<u128, String> {
    account
        .data
        .free
        .checked_add(account.data.reserved)
        .ok_or_else(|| "System::Account 总余额溢出".to_string())
}

pub fn decode_hex_storage(hex_str: &str) -> Result<Vec<u8>, String> {
    let clean = hex_str.strip_prefix("0x").unwrap_or(hex_str);
    hex::decode(clean).map_err(|e| format!("hex 解码失败: {e}"))
}

/// 严格解码提案 ID 列表；拒绝旧宽度、截断或尾随字节。 / Strictly decode the list of proposal IDs; reject the old width, truncated or tailing bytes.
pub fn decode_u128_vec(data: &[u8]) -> Result<Vec<u128>, String> {
    use codec::DecodeAll;
    Vec::<u128>::decode_all(&mut &data[..]).map_err(|e| format!("提案 ID 列表解码失败: {e}"))
}

pub fn read_compact_u32(data: &[u8], offset: usize) -> Result<(u32, usize), String> {
    if offset >= data.len() {
        return Err("Compact<u32> 数据不足".to_string());
    }
    let first = data[offset];
    let mode = first & 0x03;
    match mode {
        0 => Ok(((first >> 2) as u32, 1)),
        1 => {
            if offset + 2 > data.len() {
                return Err("Compact<u32> two-byte 数据不足".to_string());
            }
            let value = (((data[offset + 1] as u32) << 8) | first as u32) >> 2;
            Ok((value, 2))
        }
        2 => {
            if offset + 4 > data.len() {
                return Err("Compact<u32> four-byte 数据不足".to_string());
            }
            let value = ((data[offset + 3] as u32) << 24)
                | ((data[offset + 2] as u32) << 16)
                | ((data[offset + 1] as u32) << 8)
                | (data[offset] as u32);
            Ok((value >> 2, 4))
        }
        _ => Err("Compact<u32> big-integer 模式暂不支持".to_string()),
    }
}

/// 从当前位置解码 SCALE `CidNumber`，并推进 offset。 / Decode SCALE `CidNumber` from the current position and promote offset.
pub fn decode_cid_number(data: &[u8], offset: &mut usize) -> Option<String> {
    let (len, len_len) = read_compact_u32(data, *offset).ok()?;
    *offset = offset.checked_add(len_len)?;
    let end = offset.checked_add(len as usize)?;
    if end > data.len() {
        return None;
    }
    let cid = core::str::from_utf8(&data[*offset..end]).ok()?.to_string();
    *offset = end;
    Some(cid)
}

/// 从当前位置解码 SCALE `RoleCode`，并推进 offset。 / Decode SCALE `RoleCode` from the current location and advance offset.
pub fn decode_role_code(data: &[u8], offset: &mut usize) -> Option<String> {
    let (len, len_len) = read_compact_u32(data, *offset).ok()?;
    *offset = offset.checked_add(len_len)?;
    let end = offset.checked_add(len as usize)?;
    if end > data.len() {
        return None;
    }
    let role_code = core::str::from_utf8(&data[*offset..end]).ok()?.to_string();
    *offset = end;
    Some(role_code)
}

pub fn decode_subject_cid_numbers(data: &[u8], offset: usize) -> Option<(Vec<String>, usize)> {
    let (count, count_len) = read_compact_u32(data, offset).ok()?;
    let mut pos = offset + count_len;
    let mut cids = Vec::with_capacity(count as usize);
    for _ in 0..count {
        let (len, len_len) = read_compact_u32(data, pos).ok()?;
        pos += len_len;
        let end = pos.checked_add(len as usize)?;
        if end > data.len() {
            return None;
        }
        cids.push(String::from_utf8_lossy(&data[pos..end]).to_string());
        pos = end;
    }
    Some((cids, pos))
}

// ──── summary 格式化(纯函数,便于单测) ──── / ──── summary formatting (pure function, convenient for single test) ────

/// 安全截断 UTF-8 字符串(按 Unicode 字符数计,避免切中 multi-byte 字符)。 / Securely truncate UTF-8 strings (count by the number of Unicode characters, avoid cutting multi-byte characters).
pub fn truncate_chars(s: &str, max_chars: usize) -> String {
    let mut chars = s.chars();
    let truncated: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        format!("{truncated}…")
    } else {
        truncated
    }
}

#[cfg(test)]
#[path = "../tests/codec.rs"]
mod tests;

/// 提案 ID 和年内序号在 JSON 边界使用十进制字符串，避免 JavaScript 丢失精度。 / Proposal ID and annual serial number use decimal strings at the JSON boundary to avoid JavaScript loss of accuracy.
pub fn serialize_decimal<S: serde::Serializer, T: core::fmt::Display>(
    value: &T,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    serializer.collect_str(value)
}

/// 最终链中单个钱包的一笔实际资金变化；不合并钱包，不按调用意图编造金额。 / The actual fund change of a single wallet in the final chain; do not merge the wallet and do not fabricate the amount according to the intention of the call.
#[derive(Debug)]
pub struct TransactionActivity {
    pub event_index: u32,
    pub extrinsic_index: Option<u32>,
    pub account_id: [u8;32],
    pub direction: &'static str,
    pub mode: String,
    pub transfer_count: u32,
    pub amount_fen: u128,
    pub fee_fen: u128,
    pub state: &'static str,
}

/// 事件总数用于稳定分页；非交易阶段的发行、奖励等收支也保留原事件位置。 / The total number of events is used to stabilize the paging; the issuance, reward and other income and expenditure in the non-transaction stage also retain the original event position.
#[derive(Debug)]
pub struct TransactionActivities {
    pub event_count: usize,
    pub records: Vec<TransactionActivity>,
}

/// 只按执行父元数据和实际余额事件生成逐钱包流水，不读取密钥、不写入链或索引。 / Only generate wallet-by-wallet flow according to the execution parent metadata and actual balance events, without reading the key, not writing to the chain or index.
pub fn transaction_activity(body:&[sp_runtime::OpaqueExtrinsic],raw:&[u8],metadata:&[u8],accounts:&[[u8;32]])->Result<TransactionActivities,String>{
    use scale_value::{Value,ValueDef,Composite};
    use std::collections::{BTreeSet,BTreeMap};
    fn field<'a>(v:&'a Value<()>,name:&str)->Option<&'a Value<()>>{
        match &v.value{ValueDef::Composite(Composite::Named(fields))|ValueDef::Variant(scale_value::Variant{values:Composite::Named(fields),..})=>fields.iter().find(|(n,_)|n==name).map(|(_,v)|v),_=>None}
    }
    fn parts(v:&Value<()>)->Result<(&str,Vec<&Value<()>>),String>{match &v.value{ValueDef::Variant(v)=>Ok((&v.name,v.values.values().collect())),_=>Err("查询变体类型无效".into())}}
    fn bytes(v:&Value<()>)->Option<Vec<u8>>{match &v.value{ValueDef::Composite(Composite::Unnamed(values))=>{if values.len()==1&&values[0].as_u128().is_none(){return bytes(&values[0]);}values.iter().map(|v|v.as_u128().and_then(|n|u8::try_from(n).ok())).collect()},_=>None}}
    fn account(v:&Value<()>)->Option<[u8;32]>{bytes(v)?.try_into().ok()}
    macro_rules! events {($m:expr)=>{{$m.pallets.iter().find(|p|p.name=="System").and_then(|p|p.storage.as_ref()).and_then(|s|s.entries.iter().find(|e|e.name=="Events")).and_then(|e|match e.ty{frame_metadata::v14::StorageEntryType::Plain(t)=>Some(t.id),_=>None}).ok_or("查询事件元数据缺失")?}};}
    let (types,event_ty)=match decode_runtime_metadata(metadata)?{RuntimeMetadata::V14(m)=>{let e=events!(m);(m.types,e)},RuntimeMetadata::V15(m)=>{let e=events!(m);(m.types,e)},RuntimeMetadata::V16(m)=>{let e=events!(m);(m.types,e)},_=>return Err("查询元数据版本不支持".into())};
    let mut input=raw;let events=scale_value::scale::decode_as_type(&mut input,event_ty,&types).map(Value::remove_context).map_err(|e|format!("查询SCALE解码失败：{e}"))?;
    if !input.is_empty(){return Err("查询事件有尾随字节".into());}
    let ValueDef::Composite(values)=&events.value else{return Err("查询事件列表无效".into());};
    let event_count=values.values().count();let accounts=accounts.iter().copied().collect::<BTreeSet<_>>();
    let mut statuses=BTreeMap::new();let mut decoded=vec![];
    for (position,record) in values.values().enumerate(){
        let event_index=u32::try_from(position).map_err(|_|"查询事件索引溢出")?;
        let (phase,fields)=parts(field(record,"phase").ok_or("查询事件阶段缺失")?)?;
        let index=match phase{"ApplyExtrinsic"=>{let n=fields.first().and_then(|v|v.as_u128()).and_then(|n|u32::try_from(n).ok()).ok_or("查询交易索引无效")?;if n as usize>=body.len(){return Err("查询交易索引无效".into());}Some(n)},"Initialization"|"Finalization"=>None,_=>return Err("查询事件阶段无效".into())};
        let (pallet,outer)=parts(field(record,"event").ok_or("查询事件缺失")?)?;let event=*outer.first().ok_or("查询事件包装缺失")?;let (name,_)=parts(event)?;
        if pallet=="System"{if let Some(index)=index{if name=="ExtrinsicSuccess"{statuses.insert(index,true);}else if name=="ExtrinsicFailed"{statuses.insert(index,false);}}}
        decoded.push((event_index,index,pallet,name,event));
    }
    let mut output=vec![];let mut generic=BTreeMap::new();let mut special=vec![];let mut paid=vec![];
    for &(event_index,index,pallet,name,event) in &decoded{
        let mut emit=|id:[u8;32],direction:&'static str,amount:u128,mode:&str|{if amount>0&&accounts.contains(&id){output.push(TransactionActivity{event_index,extrinsic_index:index,account_id:id,direction,mode:mode.into(),transfer_count:u32::from(mode=="transfer"),amount_fen:amount,fee_fen:0,state:"success"});}};
        if pallet=="Balances"&&matches!(name,"Transfer"|"ReserveRepatriated"){
            let from=field(event,"from").and_then(account).ok_or("查询付款账户缺失")?;let to=field(event,"to").and_then(account).ok_or("查询收款账户缺失")?;let amount=field(event,"amount").and_then(Value::as_u128).ok_or("查询金额缺失")?;
            if name=="Transfer"{*generic.entry((index,from,to,amount)).or_insert(0usize)+=1;}
            if name=="Transfer"||from!=to{emit(from,"sent",amount,"transfer");emit(to,"received",amount,"transfer");}
        }else if pallet=="Balances"{
            let direction=match name{"Deposit"|"Minted"|"Restored"=>Some("received"),"Withdraw"|"Burned"|"BurnedHeld"|"Suspended"|"Slashed"=>Some("sent"),_=>None};
            if let Some(direction)=direction{let id=field(event,"who").and_then(account).ok_or("查询资金账户缺失")?;let amount=field(event,"amount").and_then(Value::as_u128).ok_or("查询金额缺失")?;emit(id,direction,amount,if name=="Withdraw"{"withdraw"}else{"balance"});}
            if name=="DustLost"{let id=field(event,"account").and_then(account).ok_or("查询资金账户缺失")?;let amount=field(event,"amount").and_then(Value::as_u128).ok_or("查询金额缺失")?;emit(id,"sent",amount,"balance");}
            if matches!(name,"TransferOnHold"|"TransferAndHold"){
                let from=field(event,"source").and_then(account).ok_or("查询付款账户缺失")?;let to=field(event,"dest").and_then(account).ok_or("查询收款账户缺失")?;
                let amount=field(event,if name=="TransferAndHold"{"transferred"}else{"amount"}).and_then(Value::as_u128).ok_or("查询金额缺失")?;
                if from!=to{emit(from,"sent",amount,"transfer");emit(to,"received",amount,"transfer");}
            }
        }else if matches!(pallet,"Onchain"|"OnchainTransaction"){
            if name=="TransferWithRemark"{special.push((event_index,index,field(event,"from_account_id").and_then(account).ok_or("查询付款账户缺失")?,field(event,"beneficiary_account_id").and_then(account).ok_or("查询收款账户缺失")?,field(event,"amount").and_then(Value::as_u128).ok_or("查询金额缺失")?));}
            if name=="FeePaid"{paid.push((event_index,index,field(event,"account_id").and_then(account).ok_or("查询手续费付款账户缺失")?,field(event,"fee").and_then(Value::as_u128).ok_or("查询费用缺失")?));}
        }
    }
    // 同一实际转账的专用事件与Balances事件只记一次；重复同额转账按出现次数分别保留。 / The special event and Balances event of the same actual transfer are only recorded once; repeated same-amount transfers are kept separately according to the number of occurrences.
    for (event_index,index,from,to,amount) in special{
        let key=(index,from,to,amount);if let Some(count)=generic.get_mut(&key){if *count>0{*count-=1;continue;}}
        for (id,direction) in [(from,"sent"),(to,"received")]{if amount>0&&accounts.contains(&id){output.push(TransactionActivity{event_index,extrinsic_index:index,account_id:id,direction,mode:"transfer".into(),transfer_count:1,amount_fen:amount,fee_fen:0,state:"success"});}}
    }
    // 手续费扣款本身也是一笔支出；FeePaid只补充其费用分类，不重复制造扣款。 / The handling fee deduction itself is also an expense; FeePaid only supplements its expense classification and does not duplicate deductions.
    for (event_index,index,id,fee) in paid{if fee==0||!accounts.contains(&id){continue;}
        if let Some(row)=output.iter_mut().find(|row|row.extrinsic_index==index&&row.account_id==id&&row.mode=="withdraw"&&row.amount_fen==fee&&row.fee_fen==0){row.fee_fen=fee;row.mode="fee".into();}
        else{output.push(TransactionActivity{event_index,extrinsic_index:index,account_id:id,direction:"sent",mode:"fee".into(),transfer_count:0,amount_fen:fee,fee_fen:fee,state:"success"});}
    }
    for row in &mut output{if let Some(index)=row.extrinsic_index{let success=*statuses.get(&index).ok_or("查询交易结果缺失")?;if !success&&row.mode=="fee"{row.state="failed";}}}
    output.sort_by_key(|row|(row.event_index,row.account_id,row.direction));
    Ok(TransactionActivities{event_count,records:output})
}
