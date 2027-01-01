//! 升级步骤和历史存储校验。 / Runtime upgrades and historical storage checks.

use frame_support::{
    storage::{types::StorageValue, unhashed, with_storage_layer},
    traits::{OnRuntimeUpgrade, StorageInstance},
    weights::{Weight, WeightMeter},
};
use genesis::{
    accounts::{AccountKind, RESERVED_NAME_PAY},
    core_const::CC58_FORMAT,
};

use crate::{AccountId, Runtime};

/// 公民投票从身份记录重建 UTC 人数，升级时清理身份模块退役的统计存储。
pub struct RetireIdentityPopulation;

impl OnRuntimeUpgrade for RetireIdentityPopulation {
    fn on_runtime_upgrade() -> Weight {
        use frame_support::traits::PalletInfoAccess;
        use sp_runtime::DispatchError;

        let limits = crate::configs::RuntimeBlockWeights::get();
        let mut meter = WeightMeter::with_limit(limits.max_block.saturating_sub(limits.base_block));
        let db = <Runtime as frame_system::Config>::DbWeight::get();
        let exhausted = DispatchError::Other("身份人口统计清理超出升级预算");
        let tables: &[&[u8]] = &[
            b"CountryVotingCount", b"ProvinceVotingCount", b"CityVotingCount", b"TownVotingCount",
            b"PopulationReadyDate", b"PopulationTransitionCountByDate",
            b"PopulationTransitionCursorByDate", b"PopulationTransitions", b"PopulationMaintenanceFault",
        ];
        with_storage_layer(|| -> Result<(), DispatchError> {
            let read = db.reads(1).saturating_add(Weight::from_parts(0, 4_096));
            for table in tables {
                let prefix = frame_support::storage::storage_prefix(crate::Identity::name().as_bytes(), table);
                meter.try_consume(read).map_err(|_| exhausted)?;
                if sp_io::storage::exists(&prefix) {
                    meter.try_consume(db.writes(1)).map_err(|_| exhausted)?;
                    sp_io::storage::clear(&prefix);
                }
                let mut cursor = prefix.to_vec();
                loop {
                    meter.try_consume(read).map_err(|_| exhausted)?;
                    let Some(key) = sp_io::storage::next_key(&cursor).filter(|key| key.starts_with(&prefix)) else {
                        break;
                    };
                    meter.try_consume(db.writes(1)).map_err(|_| exhausted)?;
                    sp_io::storage::clear(&key);
                    cursor = key;
                }
            }
            Ok(())
        }).expect("退役人口统计必须在升级块清理完成");
        meter.consumed()
    }
}

/// 只供升级与历史区块审计使用。模块 19 的现行业务只读写 Offbank。
pub const OFFBANK_FROZEN_NAME: &str = "OffchainTransaction";
pub const OFFBANK_PREVIOUS_NAME: &str = "Offchain";
pub(crate) const OFFBANK_SOURCE: &[u8] = OFFBANK_PREVIOUS_NAME.as_bytes();

/// WASM 迁移和节点历史守卫共用，只替换模块及表前缀，保留原始键后缀。
pub(crate) fn offbank_migration_target(key: &[u8]) -> Option<alloc::vec::Vec<u8>> {
    use frame_support::traits::PalletInfoAccess;
    use sp_io::hashing::twox_128;

    let module = key.get(..16)?;
    let table = key.get(16..32)?;
    let previous = module == twox_128(OFFBANK_SOURCE);
    if !previous && module != twox_128(OFFBANK_FROZEN_NAME.as_bytes()) {
        return None;
    }
    let target = crate::Offbank::name().as_bytes();
    let renamed: &[(&[u8], &[u8])] = &[
        (b"BankAccountCount", b"OffbankAccountCount"),
        (b"BankTotalDeposits", b"OffbankTotalDeposits"),
        (b"ClearingBankNodes", b"OffbankNodes"),
        (b"LastClearingBatchSeq", b"LastOffbankBatchSeq"),
    ];
    for (old, new) in renamed {
        if table == twox_128(old) {
            let prefix = frame_support::storage::storage_prefix(target, new);
            return Some([prefix.as_slice(), &key[32..]].concat());
        }
    }
    let unchanged: &[&[u8]] = &[
        b"Accounts", b"L2FeeRateBp", b"L2FeeRateProposed", b"MaxL2FeeRateBp",
        b"RegistrationId", b"NodePeerToInstitution", b":__STORAGE_VERSION__:",
    ];
    if previous && !unchanged.iter().any(|name| table == twox_128(name)) {
        return None;
    }
    Some([twox_128(target).as_slice(), &key[16..]].concat())
}

pub struct MoveOffbankStorage;

impl MoveOffbankStorage {
    pub(crate) fn migrate(budget: Weight) -> Result<Weight, sp_runtime::DispatchError> {
        use frame_support::traits::PalletInfoAccess;
        use sp_runtime::DispatchError;
        let db = DbWeight::get();
        let mut meter = WeightMeter::with_limit(budget);
        let mut charge = |weight| meter.try_consume(weight)
            .map_err(|_| DispatchError::Other("清算行迁移超出升级块预算"));
        let old = sp_io::hashing::twox_128(OFFBANK_SOURCE);
        let new = sp_io::hashing::twox_128(crate::Offbank::name().as_bytes());
        let probe = db.reads(1).saturating_add(Weight::from_parts(0, 512));
        with_storage_layer(|| {
            charge(probe.saturating_mul(2))?;
            frame_support::ensure!(!sp_io::storage::exists(&old), "清算行源键不完整");
            let Some(mut key) = sp_io::storage::next_key(&old).filter(|k| k.starts_with(&old))
                else { return Ok::<_, DispatchError>(()) };
            // 禁止把两套账本合并，FRAME 预先建立的同版本标记除外。
            let marker = frame_support::storage::storage_prefix(crate::Offbank::name().as_bytes(), b":__STORAGE_VERSION__:");
            charge(probe.saturating_mul(4))?;
            let mut first = sp_io::storage::next_key(&new);
            if first.as_deref() == Some(&marker[..]) {
                frame_support::ensure!(sp_io::storage::get(&marker).as_deref() == Some(&[0,0][..]), "清算行目标版本不符");
                first = sp_io::storage::next_key(&marker);
            }
            frame_support::ensure!(!sp_io::storage::exists(&new) && !first.is_some_and(|k| k.starts_with(&new)), "清算行目标非空");
            loop {
                charge(probe.saturating_mul(4))?;
                let target = offbank_migration_target(&key).ok_or(DispatchError::Other("清算行迁移键无效"))?;
                let len = sp_io::storage::read(&key, &mut [], 0).ok_or(DispatchError::Other("清算行源键丢失"))?;
                charge(Weight::from_parts(100_000_000, u64::from(len).saturating_add(512)).saturating_add(db.writes(2)))?;
                let raw = unhashed::get_raw(&key).ok_or(DispatchError::Other("清算行源值丢失"))?;
                if target == marker {
                    frame_support::ensure!(raw == [0,0], "清算行源版本不符");
                } else {
                    frame_support::ensure!(!sp_io::storage::exists(&target), "清算行目标键冲突");
                }
                sp_io::storage::set(&target, &raw);
                sp_io::storage::clear(&key);
                let Some(next) = sp_io::storage::next_key(&key).filter(|k| k.starts_with(&old)) else { return Ok(()) };
                key = next;
            }
        })?;
        Ok(meter.consumed())
    }
}

impl OnRuntimeUpgrade for MoveOffbankStorage {
    fn on_runtime_upgrade() -> Weight {
        let limits = crate::configs::RuntimeBlockWeights::get();
        Self::migrate(limits.max_block.saturating_sub(limits.base_block))
            .expect("清算行键迁移必须完整完成")
    }
}

/// 原子迁移 9 号投票模块的存储，原样归档历史投票人快照。 / Move pallet 9 storage atomically and archive historical voter snapshots.
pub struct MoveVoteEngineStorage;
const OLD_VOTE_ENGINE: &[u8] = b"VotingEngine";

/// 节点守卫复用升级声明核对同块物理键搬迁。 / Let the node guard verify same-block key moves against the upgrade declaration.
pub fn guard_vote_engine_migration_target(key: &[u8]) -> Option<alloc::vec::Vec<u8>> {
    use frame_support::traits::PalletInfoAccess;
    let old = sp_io::hashing::twox_128(OLD_VOTE_ENGINE);
    let suffix = key.strip_prefix(old.as_slice())?;
    let snapshots = frame_support::storage::storage_prefix(OLD_VOTE_ENGINE, b"VoterSnapshot");
    if suffix.len() < 16 || key.starts_with(&snapshots) {
        return None;
    }
    let new = sp_io::hashing::twox_128(crate::VoteEngine::name().as_bytes());
    Some([new.as_slice(), suffix].concat())
}

impl MoveVoteEngineStorage {
    pub(crate) fn migrate(budget: Weight) -> Result<Weight, sp_runtime::DispatchError> {
        use frame_support::traits::PalletInfoAccess;
        use sp_runtime::DispatchError;

        let old = sp_io::hashing::twox_128(OLD_VOTE_ENGINE);
        let new = sp_io::hashing::twox_128(crate::VoteEngine::name().as_bytes());
        let snapshots = frame_support::storage::storage_prefix(OLD_VOTE_ENGINE, b"VoterSnapshot");
        let cleanups = frame_support::storage::storage_prefix(OLD_VOTE_ENGINE, b"PendingProposalCleanups");
        let db = DbWeight::get();
        let mut meter = WeightMeter::with_limit(budget);
        let mut charge = |weight| meter.try_consume(weight)
            .map_err(|_| DispatchError::Other("投票引擎迁移超出升级块预算"));
        let probe = db.reads(1).saturating_add(Weight::from_parts(0, 512));

        with_storage_layer(|| {
            charge(probe.saturating_mul(2))?;
            frame_support::ensure!(!sp_io::storage::exists(&old), "投票引擎迁移源键不完整");
            let Some(mut key) = sp_io::storage::next_key(&old).filter(|key| key.starts_with(&old)) else {
                return Ok::<_, DispatchError>(());
            };
            // FRAME 在自定义迁移前初始化新模块版本。仅允许这个键，且双方版本都须为 1。
            // FRAME preinitializes the new pallet. Only the matching v1 marker may exist.
            let source = frame_support::storage::storage_prefix(OLD_VOTE_ENGINE, b":__STORAGE_VERSION__:");
            let marker = frame_support::storage::storage_prefix(crate::VoteEngine::name().as_bytes(), b":__STORAGE_VERSION__:");
            let expected = 1u16.to_le_bytes();
            charge(probe.saturating_mul(5))?;
            frame_support::ensure!(sp_io::storage::get(&source).as_deref() == Some(&expected[..]), "投票引擎源版本不符");
            let mut first = sp_io::storage::next_key(&new);
            if first.as_deref() == Some(&marker[..]) {
                frame_support::ensure!(sp_io::storage::get(&marker).as_deref() == Some(&expected[..]), "投票引擎目标版本不符");
                first = sp_io::storage::next_key(&marker);
            }
            frame_support::ensure!(
                !sp_io::storage::exists(&new)
                    && !first.is_some_and(|key| key.starts_with(&new)),
                "投票引擎迁移目标已存在"
            );
            loop {
                charge(db.reads(1))?;
                let len = sp_io::storage::read(&key, &mut [], 0)
                    .ok_or(DispatchError::Other("投票引擎迁移源键缺失"))?;
                // 先预留值和读写的预算，再取完整值，避免越过证明预算。 / Reserve proof and I/O weight before loading the entire value.
                charge(Weight::from_parts(100_000_000, u64::from(len).saturating_add(512)))?;
                charge(db.writes(1))?;
                if key.starts_with(&snapshots) {
                    charge(db.reads_writes(2, 1))?;
                    let archive = [frame_support::storage::storage_prefix(b"RuntimeMigrations", b"VoterSnapshot").as_slice(), &key[32..]].concat();
                    frame_support::ensure!(!sp_io::storage::exists(&archive), "历史投票快照归档冲突");
                    let raw = unhashed::get_raw(&key).ok_or(DispatchError::Other("历史快照缺失"))?;
                    sp_io::storage::set(&archive, &raw);
                } else {
                    charge(db.reads_writes(1, 1))?;
                    let mut value = unhashed::get_raw(&key)
                        .ok_or(DispatchError::Other("投票引擎迁移源值缺失"))?;
                    // 旧钱包快照移入归档；排队任务从旧阶段 6 转到原下一阶段 2。机构提案到期时清理其归档。
                    if key.starts_with(&cleanups) && value == [6] {
                        value = codec::Encode::encode(&voteengine::PendingCleanupStage::InstitutionTicketCounts);
                    }
                    let target = guard_vote_engine_migration_target(&key)
                        .ok_or(DispatchError::Other("投票引擎迁移源键不完整"))?;
                    sp_io::storage::set(&target, &value);
                }
                sp_io::storage::clear(&key);
                charge(probe)?;
                let Some(next) = sp_io::storage::next_key(&key).filter(|key| key.starts_with(&old)) else {
                    return Ok(());
                };
                key = next;
            }
        })?;
        Ok(meter.consumed())
    }
}

impl OnRuntimeUpgrade for MoveVoteEngineStorage {
    fn on_runtime_upgrade() -> Weight {
        let limits = crate::configs::RuntimeBlockWeights::get();
        Self::migrate(limits.max_block.saturating_sub(limits.base_block))
            .expect("投票引擎存储迁移必须完整通过校验")
    }
}

/// 只在升级时冻结旧清理队列边界；搬迁由 VoteEngine 在后续块分批完成。
pub struct StartInstitutionCleanupMigration;

impl OnRuntimeUpgrade for StartInstitutionCleanupMigration {
    fn on_runtime_upgrade() -> Weight {
        crate::VoteEngine::start_institution_cleanup_migration()
    }
}

pub struct RetireAddressRegistry;

struct AddressRetirement;
impl StorageInstance for AddressRetirement {
    fn pallet_prefix() -> &'static str { "RuntimeMigrations" }
    const STORAGE_PREFIX: &'static str = "AddressRetired";
}
type AddressRetired = StorageValue<AddressRetirement, bool>;

const RETIRED_ADDRESS_PREFIXES: &[&[u8]] = &[b"Address", b"AddressRegistry"];

impl RetireAddressRegistry {
    pub(crate) fn migrate(budget: Weight) -> Result<(Weight, u32, u32), sp_runtime::DispatchError> {
        use sp_runtime::DispatchError;
        let db = DbWeight::get();
        let mut meter = WeightMeter::with_limit(budget);
        let mut charge = |item| meter.try_consume(item)
            .map_err(|_| DispatchError::Other("地址模块清理超过升级块预算"));
        let read = db.reads(1).saturating_add(Weight::from_parts(0, 256));
        charge(read)?;
        if AddressRetired::get() == Some(true) {
            return Ok((meter.consumed(), 0, 0));
        }
        let (storage, permissions) = with_storage_layer(|| {
            let mut storage = 0u32;
            let mut permissions = 0u32;
            for pallet in RETIRED_ADDRESS_PREFIXES {
                for table in [b"AddressNameHashes".as_slice(), b"AddressHashes"] {
                    let prefix = frame_support::storage::storage_prefix(pallet, table);
                    charge(read)?;
                    frame_support::ensure!(
                        !sp_io::storage::next_key(&prefix).is_some_and(|key| key.starts_with(&prefix)),
                        "存在活动链上地址，须核对导入后方可清理"
                    );
                }
                let prefix = sp_io::hashing::twox_128(pallet);
                let mut cursor = prefix.to_vec();
                loop {
                    charge(read)?;
                    let Some(key) = sp_io::storage::next_key(&cursor).filter(|key| key.starts_with(&prefix)) else { break };
                    charge(db.writes(1))?;
                    sp_io::storage::clear(&key);
                    cursor = key;
                    storage = storage.saturating_add(1);
                }
            }
            macro_rules! clean_permissions {
                ($entity:ident) => {{
                    let mut updates = alloc::vec::Vec::new();
                    let mut records = $entity::InstitutionRolePermissions::<Runtime>::iter();
                    loop {
                        charge(read)?;
                        let Some((cid, role, mut grants)) = records.next() else { break };
                        let before = grants.len();
                        grants.retain(|grant| grant.business_action_id.module_tag.as_slice() != b"addr-reg");
                        if grants.len() != before {
                            charge(db.writes(1))?;
                            permissions = permissions.saturating_add((before - grants.len()) as u32);
                            updates.push((cid, role, grants));
                        }
                    }
                    for (cid, role, grants) in updates {
                        if grants.is_empty() {
                            $entity::InstitutionRolePermissions::<Runtime>::remove(&cid, &role);
                        } else {
                            $entity::InstitutionRolePermissions::<Runtime>::insert(&cid, &role, grants);
                        }
                    }
                }};
            }
            clean_permissions!(publicentity);
            clean_permissions!(privateentity);
            charge(db.writes(1))?;
            AddressRetired::put(true);
            Ok::<_, DispatchError>((storage, permissions))
        })?;
        Ok((meter.consumed(), storage, permissions))
    }
}

impl OnRuntimeUpgrade for RetireAddressRegistry {
    fn on_runtime_upgrade() -> Weight {
        let limits = crate::configs::RuntimeBlockWeights::get();
        Self::migrate(limits.max_block.saturating_sub(limits.base_block))
            .expect("链上地址退役必须完整通过校验").0
    }
}

/// 仅允许清除最终块 1680 已核准的十个退役键。任何增删或值变化都必须重新复核。
pub struct RetireLegacyStorage;
pub const RETIRED_SQUARE: &[u8] = b"Square";
pub const PERSONAL_VERSIONS: [&[u8]; 2] = [b"PersonalManage", b"PersonalAdmins"];

pub fn approved_square_rows(rows: &[(alloc::vec::Vec<u8>, alloc::vec::Vec<u8>)]) -> bool {
    if rows.len() != 10 { return false; }
    // 按物理键顺序，键和值都以小端 u32 字节长度开头。这里不保存历史订阅原文。
    let mut bytes = alloc::vec::Vec::new();
    for (key, value) in rows {
        if key.len() > 96 || value.len() > 64 { return false; }
        for field in [key, value] {
            bytes.extend_from_slice(&(field.len() as u32).to_le_bytes());
            bytes.extend_from_slice(field);
        }
    }
    sp_io::hashing::blake2_256(&bytes) == [155,214,7,133,144,69,50,5,6,232,141,157,45,154,251,17,156,151,156,46,199,83,84,154,99,98,86,168,89,152,195,53]
}

impl RetireLegacyStorage {
    pub(crate) fn migrate(budget: Weight) -> Result<Weight, sp_runtime::DispatchError> {
        use sp_runtime::DispatchError;
        let db = DbWeight::get();
        let mut meter = WeightMeter::with_limit(budget);
        let mut charge = |w| meter.try_consume(w)
            .map_err(|_| DispatchError::Other("退役清理超出升级预算"));
        let read = db.reads(1).saturating_add(Weight::from_parts(0, 1024));
        let mut rows = alloc::vec::Vec::new();
        let mut versions = alloc::vec::Vec::new();
        for name in [RETIRED_SQUARE, PERSONAL_VERSIONS[0], PERSONAL_VERSIONS[1]] {
            let prefix = sp_io::hashing::twox_128(name);
            charge(read)?;
            frame_support::ensure!(!sp_io::storage::exists(&prefix), "退役前缀异常");
            let mut cursor = prefix.to_vec();
            loop {
                charge(read)?;
                let Some(key) = sp_io::storage::next_key(&cursor).filter(|k| k.starts_with(&prefix)) else {break};
                charge(read.saturating_mul(2))?;
                frame_support::ensure!(key.len() <= 96 && sp_io::storage::read(&key, &mut [], 0)
                    .is_some_and(|n| n <= 64), "未核准的退役记录");
                let value = unhashed::get_raw(&key).ok_or(DispatchError::Other("退役记录缺失"))?;
                cursor = key.clone();
                if name == RETIRED_SQUARE {
                    frame_support::ensure!(rows.len() < 10, "出现未授权的广场记录");
                    rows.push((key, value));
                } else {
                    frame_support::ensure!(key == frame_support::storage::storage_prefix(name, b":__STORAGE_VERSION__:")
                        && value == [0, 0], "旧个人模块仍有业务记录");
                    versions.push(key);
                }
            }
        }
        if !rows.is_empty() {
            charge(Weight::from_parts(100_000_000, 0))?;
            frame_support::ensure!(approved_square_rows(&rows), "退役广场记录与已核准状态不符");
        }
        // 完整校验并预扣全部权重后才执行删除，不新增迁移标记。
        charge(db.writes((rows.len() + versions.len()) as u64))?;
        for key in versions.iter().chain(rows.iter().map(|(key, _)| key)) {
            sp_io::storage::clear(key);
        }
        Ok(meter.consumed())
    }
}

impl OnRuntimeUpgrade for RetireLegacyStorage {
    fn on_runtime_upgrade() -> Weight {
        let limits = crate::configs::RuntimeBlockWeights::get();
        Self::migrate(limits.max_block.saturating_sub(limits.base_block))
            .expect("退役清理前须确认本链旧记录全部属于授权范围")
    }
}

/// 模块 15 只改物理前缀，五张表的键后缀及值均原样保留。
pub struct MoveManageStorage;

pub fn guard_manage_target(key: &[u8]) -> Option<alloc::vec::Vec<u8>> {
    use frame_support::traits::PalletInfoAccess;
    let suffix = key.strip_prefix(sp_io::hashing::twox_128(b"manage").as_slice())?;
    let table = suffix.get(..16)?;
    let valid = [
        b"CurrentGrandpaKeys".as_slice(),
        b"GrandpaKeyOwnerByKey",
        b"ReservedGrandpaKeys",
        b"NextGrandpaKeyProofNonce",
        b"PendingGrandpaKeyChange",
        b":__STORAGE_VERSION__:",
    ].iter().enumerate().any(|(i, name)| {
        table == sp_io::hashing::twox_128(name)
            && if i < 4 { suffix.len() > 32 } else { suffix.len() == 16 }
    });
    valid.then(|| [sp_io::hashing::twox_128(crate::Manage::name().as_bytes()).as_slice(), suffix].concat())
}

impl MoveManageStorage {
    pub(crate) fn migrate(budget: Weight) -> Result<Weight, sp_runtime::DispatchError> {
        use frame_support::traits::PalletInfoAccess;
        use sp_runtime::DispatchError;
        let db = DbWeight::get();
        let mut meter = WeightMeter::with_limit(budget);
        let mut charge = |weight| meter.try_consume(weight)
            .map_err(|_| DispatchError::Other("管理模块迁移超出升级块预算"));
        let old = sp_io::hashing::twox_128(b"manage");
        let new = sp_io::hashing::twox_128(crate::Manage::name().as_bytes());
        let probe = db.reads(1).saturating_add(Weight::from_parts(0, 512));
        with_storage_layer(|| {
            charge(probe.saturating_mul(2))?;
            frame_support::ensure!(!sp_io::storage::exists(&old), "管理模块源键不完整");
            // 以旧前缀清空为完成条件，不依赖更早的 GrandpaKeyToManage 标记。
            let Some(mut key) = sp_io::storage::next_key(&old).filter(|k| k.starts_with(&old))
                else { return Ok::<_, DispatchError>(()) };
            charge(probe.saturating_mul(4))?;
            // FRAME 在自定义迁移前为新模块写入版本键，只接受已知版本的标记。
            let marker = frame_support::storage::storage_prefix(crate::Manage::name().as_bytes(), b":__STORAGE_VERSION__:");
            let mut first = sp_io::storage::next_key(&new);
            if first.as_deref() == Some(&marker[..]) {
                frame_support::ensure!(sp_io::storage::get(&marker).as_deref() == Some(&[0, 0][..]), "管理模块目标版本不符");
                first = sp_io::storage::next_key(&marker);
            }
            frame_support::ensure!(!sp_io::storage::exists(&new)
                && !first.is_some_and(|k| k.starts_with(&new)), "管理模块目标已占用");
            let version = frame_support::storage::storage_prefix(b"manage", b":__STORAGE_VERSION__:");
            loop {
                charge(probe.saturating_mul(3))?;
                let target = guard_manage_target(&key).ok_or(DispatchError::Other("管理模块迁移键无效"))?;
                let len = sp_io::storage::read(&key, &mut [], 0).ok_or(DispatchError::Other("管理模块源键丢失"))?;
                charge(Weight::from_parts(100_000_000, u64::from(len).saturating_add(512)).saturating_add(db.writes(2)))?;
                let value = unhashed::get_raw(&key).ok_or(DispatchError::Other("管理模块源值丢失"))?;
                frame_support::ensure!(key != version || value == [0, 0], "管理模块版本不符");
                sp_io::storage::set(&target, &value);
                sp_io::storage::clear(&key);
                let Some(next) = sp_io::storage::next_key(&key).filter(|k| k.starts_with(&old)) else { return Ok(()) };
                key = next;
            }
        })?;
        Ok(meter.consumed())
    }
}

impl OnRuntimeUpgrade for MoveManageStorage {
    fn on_runtime_upgrade() -> Weight {
        let limits = crate::configs::RuntimeBlockWeights::get();
        Self::migrate(limits.max_block.saturating_sub(limits.base_block))
            .expect("管理模块存储必须完整迁移")
    }
}

/// 将已登记及待生效的 GRANDPA 密钥状态迁入系统管理。 / Move GRANDPA key state to Manage.
pub struct MoveGrandpaKeys;
impl OnRuntimeUpgrade for MoveGrandpaKeys {
    fn on_runtime_upgrade() -> Weight {
        let limits = crate::configs::RuntimeBlockWeights::get();
        const RETIRED_GRANDPA_PERMISSION: &[u8] = b"gra-key";
        use frame_support::storage::with_storage_layer;
        if ::manage::grandpakey::grandpa_keys_migrated() { return DbWeight::get().reads(1); }
        let budget = limits.max_block.saturating_sub(limits.base_block);
        with_storage_layer(|| {
            let mut weight = ::manage::grandpakey::migrate_grandpa_keys::<Runtime>(budget)?.saturating_add(DbWeight::get().reads(1));
            let role = publicentity::RoleCodeOf::truncate_from(entitybase::roles::ROLE_CODE_COMMITTEE_MEMBER.to_vec());
            for entry in genesis::cid::country::country_cb::COUNTRY_CB.iter() {
                let cid = publicentity::CidNumberOf::<Runtime>::truncate_from(entry.cid_number.as_bytes().to_vec());
                weight = weight.saturating_add(DbWeight::get().reads(1));
                let Some(mut permissions) = publicentity::InstitutionRolePermissions::<Runtime>::try_get(&cid, &role).ok() else { continue };
                let count = permissions.len();
                permissions.retain(|entry| entry.business_action_id.module_tag.as_slice() != RETIRED_GRANDPA_PERMISSION);
                if permissions.len() != count {
                    publicentity::InstitutionRolePermissions::<Runtime>::insert(cid, &role, permissions);
                    weight = weight.saturating_add(DbWeight::get().writes(1));
                }
            }
            frame_support::ensure!(!weight.any_gt(budget), "GRANDPA 迁移总权重超过升级预算");
            Ok::<_, sp_runtime::DispatchError>(weight)
        }).expect("GRANDPA 密钥状态及旧权限须完整迁移")
    }
}

/// 核对公私权机构登记归属，并补齐创世目录和属地规则可确定的记录。 / Validate registrar indexes and restore proven ownership.
pub struct ReassignLocalPublicRegistrars;

struct RegistrarMigration;
impl StorageInstance for RegistrarMigration {
    fn pallet_prefix() -> &'static str { "RuntimeMigrations" }
    const STORAGE_PREFIX: &'static str = "InstitutionRegistrars";
}
type RegistrarsReassigned = StorageValue<RegistrarMigration, bool>;

impl ReassignLocalPublicRegistrars {
    pub(crate) fn migrate(budget: Weight) -> Result<(Weight, usize), sp_runtime::DispatchError> {
        use entitybase::roles::requires_municipal_registrar;
        use genesis::cid::{
            country::country_zf::FEDERAL_REGISTRY_CID,
            number::{cid_scope_codes, parse_cid_number_parts_bytes},
            official_derive::builtin_institution_name,
        };
        use publicentity::{InstitutionRegistrarByCid as Registrars, Institutions};
        use sp_runtime::DispatchError;

        let mut meter = WeightMeter::with_limit(budget);
        let mut charge = |weight| meter.try_consume(weight)
            .map_err(|_| DispatchError::Other("机构归属核对超过单块预算"));
        let db = DbWeight::get();
        // 顺序扫描共用紧凑证明的路径节点。归属索引须遍历键和读取值，各记录只读取一次。
        // Sequential scans share trie branches in the compact proof; registrar iteration reads each key and value once.
        let key_read = db.reads(1).saturating_add(Weight::from_parts(5_000_000, 224));
        let registrar_read = db.reads(2).saturating_add(Weight::from_parts(5_000_000, 224));
        let record_read = db.reads(1).saturating_add(Weight::from_parts(0, 2_048));
        charge(registrar_read)?;
        if RegistrarsReassigned::get() == Some(true) {
            return Ok((meter.consumed(), 0));
        }
        let federal = Cid::try_from(FEDERAL_REGISTRY_CID.as_bytes().to_vec())
            .map_err(|_| DispatchError::Other("联邦注册局 CID 无效"))?;
        let mut public = alloc::collections::BTreeMap::new();
        let mut cities = alloc::collections::BTreeMap::new();
        for cid in Institutions::<Runtime>::iter_keys() {
            charge(key_read)?;
            let parts = parse_cid_number_parts_bytes(&cid).map_err(DispatchError::Other)?;
            if parts.institution == *b"CREG" {
                let scope = cid_scope_codes(&cid).map_err(DispatchError::Other)?;
                frame_support::ensure!(cities.insert(scope, cid.clone()).is_none(), "同一市存在多个市注册局");
            }
            public.insert(cid, (parts.institution, None));
        }
        frame_support::ensure!(public.get(&federal).is_some_and(|(code, _)| *code == genesis::cid::code::FRG), "缺少联邦注册局");
        let mut private = alloc::collections::BTreeMap::new();
        for cid in privateentity::Institutions::<Runtime>::iter_keys() {
            charge(key_read)?;
            parse_cid_number_parts_bytes(&cid).map_err(DispatchError::Other)?;
            frame_support::ensure!(!public.contains_key(&cid), "机构 CID 在公私权重复登记");
            private.insert(cid, None);
        }
        for (cid, owner) in Registrars::<Runtime>::iter() {
            charge(registrar_read)?;
            let (_, registrar) = public.get_mut(&cid)
                .ok_or(DispatchError::Other("公权归属索引缺少机构本体"))?;
            *registrar = Some(owner);
        }
        for (cid, owner) in privateentity::InstitutionRegistrarByCid::<Runtime>::iter() {
            charge(registrar_read)?;
            let registrar = private.get_mut(&cid)
                .ok_or(DispatchError::Other("私权归属索引缺少机构本体"))?;
            *registrar = Some(owner);
        }
        let valid_registrar = |target: &Cid, owner: &Cid| -> bool {
            owner == &federal || cid_scope_codes(target).ok().and_then(|scope| cities.get(&scope)) == Some(owner)
        };
        let mut public_updates = alloc::vec::Vec::new();
        for (cid, (code, current)) in public {
            let target = if code == *b"CREG" || cid == federal {
                federal.clone()
            } else if requires_municipal_registrar(code) {
                let scope = cid_scope_codes(&cid).map_err(DispatchError::Other)?;
                cities.get(&scope).ok_or(DispatchError::Other("市镇公权机构缺少属地市注册局"))?.clone()
            } else if let Some(owner) = current.as_ref() {
                frame_support::ensure!(valid_registrar(&cid, owner), "公权机构登记归属无效");
                continue;
            } else {
                charge(record_read.saturating_add(Weight::from_parts(300_000_000, 0)))?;
                // 创世登记既含固定目录，也含按省市派生的完整 CID。 / Genesis includes fixed catalog entries and exact region-derived CIDs.
                frame_support::ensure!(Institutions::<Runtime>::get(&cid).is_some_and(|info|
                    info.institution_code == code && info.created_at == 0) && builtin_institution_name(&cid).is_some(),
                    "普通公权机构缺少可验证的登记归属");
                federal.clone()
            };
            if current.as_ref() != Some(&target) {
                charge(db.writes(1))?;
                public_updates.push((cid, target));
            }
        }
        let mut private_updates = alloc::vec::Vec::new();
        for (cid, owner) in private {
            match owner {
                Some(owner) => frame_support::ensure!(valid_registrar(&cid, &owner), "私权机构登记归属无效"),
                None if cid.as_slice() == genesis::genesis::CITIZENCHAIN_FOUNDATION.cid_number.as_bytes() => {
                    charge(db.writes(1))?;
                    private_updates.push(cid);
                }
                None => return Err(DispatchError::Other("普通私权机构缺少可验证的登记归属")),
            }
        }
        charge(db.writes(1))?;
        let count = public_updates.len() + private_updates.len();
        for (cid, owner) in public_updates {
            Registrars::<Runtime>::insert(cid, owner);
        }
        for cid in private_updates {
            privateentity::InstitutionRegistrarByCid::<Runtime>::insert(cid, &federal);
        }
        RegistrarsReassigned::put(true);
        Ok((meter.consumed(), count))
    }
}

impl OnRuntimeUpgrade for ReassignLocalPublicRegistrars {
    fn on_runtime_upgrade() -> Weight {
        let limits = crate::configs::RuntimeBlockWeights::get();
        let (weight, _) = Self::migrate(limits.max_block.saturating_sub(limits.base_block))
            .expect("市镇公权机构归属迁移必须在升级块完成");
        weight
    }
}

/// 将已激活的个人多签阈值移入个人模块。 / Move active personal thresholds into the personal pallet.
pub struct MovePersonalThresholds;

mod retired_personal {
    use super::*;
    use frame_support::{storage::types::StorageMap, Blake2_128Concat};

    pub(super) struct Prefix;
    impl StorageInstance for Prefix {
        const STORAGE_PREFIX: &'static str = "ActivePersonalThresholds";

        fn pallet_prefix() -> &'static str {
            "InternalVote"
        }
    }

    pub(super) type ActivePersonalThresholds = StorageMap<Prefix, Blake2_128Concat, AccountId, u32>;
}

impl MovePersonalThresholds {
    fn budget() -> Weight {
        crate::configs::RuntimeBlockWeights::get()
            .max_block
            .saturating_div(32)
    }

    fn plan(
        meter: &mut WeightMeter,
    ) -> Result<Option<alloc::vec::Vec<(AccountId, u32)>>, sp_runtime::DispatchError> {
        use voteengine::ProposalSubject;
        use frame_support::traits::{GetStorageVersion, StorageVersion};

        let db = DbWeight::get();
        let read = db.reads(1).saturating_add(Weight::from_parts(0, 4_096));
        let mut charge = |weight| {
            meter
                .try_consume(weight)
                .map_err(|_| sp_runtime::DispatchError::Other("个人多签阈值迁移超过预算"))
        };
        charge(read)?;
        if personal::Pallet::<Runtime>::on_chain_storage_version() >= StorageVersion::new(1) {
            return Ok(None);
        }

        let mut active = voteengine::ActiveProposalsBySubject::<Runtime>::iter();
        loop {
            charge(read)?;
            let Some((subject, ids)) = active.next() else {
                break;
            };
            frame_support::ensure!(
                !matches!(subject, ProposalSubject::PersonalAccount(_)) || ids.is_empty(),
                "个人多签旧提案尚未结清"
            );
        }

        for storage in [
            b"PendingPersonalThresholds".as_slice(),
            b"PendingPersonalAdminChangeThresholds",
        ] {
            charge(read)?;
            let prefix = frame_support::storage::storage_prefix(b"InternalVote", storage);
            frame_support::ensure!(
                !sp_io::storage::next_key(&prefix).is_some_and(|key| key.starts_with(&prefix)),
                "个人多签旧阈值待处理"
            );
        }
        charge(read.saturating_mul(2))?;
        frame_support::ensure!(
            personal::PendingPersonalCreate::<Runtime>::iter_keys()
                .next()
                .is_none()
                && personal::PendingCloseProposal::<Runtime>::iter_keys()
                    .next()
                    .is_none(),
            "个人多签旧开户或销户尚未结清"
        );

        // 门禁和迁移共同核对每条记录，并预留正式迁移的全部写入预算。 / Both paths verify each row and reserve the complete write budget.
        let mut rows = alloc::vec::Vec::new();
        let mut old = retired_personal::ActivePersonalThresholds::iter();
        loop {
            charge(read)?;
            let Some((account, threshold)) = old.next() else {
                break;
            };
            charge(read.saturating_add(db.writes(2)))?;
            frame_support::ensure!(
                !personal::ActiveThresholds::<Runtime>::contains_key(&account),
                "个人多签阈值迁移冲突"
            );
            rows.push((account, threshold));
        }
        charge(db.writes(1))?;
        Ok(Some(rows))
    }

    pub(crate) fn ready() -> bool {
        Self::plan(&mut WeightMeter::with_limit(Self::budget())).is_ok()
    }

    pub(crate) fn migrate(budget: Weight) -> (Weight, sp_runtime::DispatchResult) {
        use frame_support::traits::StorageVersion;

        let mut meter = WeightMeter::with_limit(budget);
        let result = Self::plan(&mut meter).and_then(|rows| {
            if let Some(rows) = rows {
                with_storage_layer(|| -> sp_runtime::DispatchResult {
                    for (account, threshold) in rows {
                        personal::ActiveThresholds::<Runtime>::insert(&account, threshold);
                        retired_personal::ActivePersonalThresholds::remove(account);
                    }
                    StorageVersion::new(1).put::<personal::Pallet<Runtime>>();
                    Ok(())
                })?;
            }
            Ok(())
        });
        (meter.consumed(), result)
    }
}

impl OnRuntimeUpgrade for MovePersonalThresholds {
    fn on_runtime_upgrade() -> Weight {
        let (used, result) = Self::migrate(Self::budget());
        if let Err(sp_runtime::DispatchError::Other(reason)) = result {
            sp_runtime::print(reason);
        }
        used
    }

    #[cfg(feature = "try-runtime")]
    fn post_upgrade(_: alloc::vec::Vec<u8>) -> Result<(), sp_runtime::TryRuntimeError> {
        use frame_support::traits::{GetStorageVersion, StorageVersion};

        frame_support::ensure!(
            personal::Pallet::<Runtime>::on_chain_storage_version() == StorageVersion::new(1)
                && retired_personal::ActivePersonalThresholds::iter_keys()
                    .next()
                    .is_none(),
            "个人多签阈值迁移未完成"
        );
        Ok(())
    }
}

const OLD_NAME: &[u8] = "费用账户".as_bytes();
// 最终块 1677 的 49,594 条记录共生成 28,138,630 字节紧凑证明。发布前须按完整升级重放复核。 / The 49,594 entries at finalized block 1677 produced a 28,138,630-byte compact proof. Replay the whole upgrade before release.
pub(crate) const RENAME_ENTRY_PROOF_BYTES: u64 = 576;
type Cid = publicentity::CidNumberOf<Runtime>;
type Name = publicentity::AccountNameOf<Runtime>;
type Account = publicentity::InstitutionAccountInfoOf<Runtime>;
type DbWeight = <Runtime as frame_system::Config>::DbWeight;

pub struct RenameInstitutionPayAccounts;

struct RenameStateKey;

impl StorageInstance for RenameStateKey {
    const STORAGE_PREFIX: &'static str = "State";

    fn pallet_prefix() -> &'static str {
        "InstitutionPayAccountRename"
    }
}

// 只用于消费旧迁移键，保留其物理位置。 / Only used to consume the previous migration key at its existing location.
type RenameState = StorageValue<RenameStateKey, u8>;
const PREVIOUS_RENAME_COMPLETE: &[u8] = &[2];

#[derive(Clone, Copy)]
enum Entity {
    Public,
    Private,
}

struct Names {
    old: Name,
    new: Name,
}

impl Names {
    fn new() -> Self {
        Self {
            old: Name::truncate_from(OLD_NAME.to_vec()),
            new: Name::truncate_from(RESERVED_NAME_PAY.to_vec()),
        }
    }
}

impl Entity {
    fn rename_all(self, names: &Names, meter: &mut WeightMeter) -> sp_runtime::DispatchResult {
        let cids = match self {
            Self::Public => publicentity::Institutions::<Runtime>::iter_keys(),
            Self::Private => privateentity::Institutions::<Runtime>::iter_keys(),
        };
        // 遍历机构键；计算权重覆盖单行最坏读写，证明权重按整次迁移的紧凑证明计量。 / Scan institution keys; charge worst-case per-row database work and the compact proof measured for the whole migration.
        let entry = DbWeight::get()
            .reads_writes(6, 3)
            .saturating_add(Weight::from_parts(20_000_000, RENAME_ENTRY_PROOF_BYTES));
        for cid in cids {
            meter
                .try_consume(entry)
                .map_err(|_| sp_runtime::DispatchError::Other("公民付账户更名超过单块预算"))?;
            if let Some(account) = self
                .check(&cid, names)
                .map_err(sp_runtime::DispatchError::Other)?
            {
                self.rename(&cid, names, account);
            }
        }
        Ok(())
    }

    fn check(self, cid: &Cid, names: &Names) -> Result<Option<Account>, &'static str> {
        use {privateentity as private, publicentity as public};

        let account = match self {
            Self::Public => public::InstitutionAccounts::<Runtime>::get(cid, &names.old),
            Self::Private => private::InstitutionAccounts::<Runtime>::get(cid, &names.old),
        };
        let Some(account) = account else {
            return Ok(None);
        };
        let address =
            AccountId::new(AccountKind::InstitutionPay { cid_number: cid }.derive(CC58_FORMAT));
        if account.account_id != address {
            let named = AccountId::new(
                AccountKind::InstitutionNamed {
                    cid_number: cid,
                    account_name: &names.old,
                }
                .derive(CC58_FORMAT),
            );
            if account.account_id == named {
                return Ok(None);
            }
            return Err("旧费用账户地址与机构公民付派生地址不符");
        }
        let (new_exists, reverse, other_exists) = match self {
            Self::Public => (
                public::InstitutionAccounts::<Runtime>::contains_key(cid, &names.new),
                public::AccountRegisteredCid::<Runtime>::get(&address),
                private::AccountRegisteredCid::<Runtime>::contains_key(&address),
            ),
            Self::Private => (
                private::InstitutionAccounts::<Runtime>::contains_key(cid, &names.new),
                private::AccountRegisteredCid::<Runtime>::get(&address),
                public::AccountRegisteredCid::<Runtime>::contains_key(&address),
            ),
        };
        if new_exists || other_exists {
            return Err("公民付目标登记冲突");
        }
        if !reverse.is_some_and(|row| row.cid_number == *cid && row.account_name == names.old) {
            return Err("旧费用账户正反向登记不一致");
        }
        Ok(Some(account))
    }

    fn rename(self, cid: &Cid, names: &Names, account: Account) {
        use {privateentity as private, publicentity as public};

        let address = account.account_id.clone();
        let reverse = entitybase::RegisteredInstitution {
            cid_number: cid.clone(),
            account_name: names.new.clone(),
        };
        // 同一 Runtime 步写入完整账户记录和反向索引，再移除旧键。地址和资金账本均不写入。
        match self {
            Self::Public => {
                public::InstitutionAccounts::<Runtime>::insert(cid, &names.new, account);
                public::AccountRegisteredCid::<Runtime>::insert(address, reverse);
                public::InstitutionAccounts::<Runtime>::remove(cid, &names.old);
            }
            Self::Private => {
                private::InstitutionAccounts::<Runtime>::insert(cid, &names.new, account);
                private::AccountRegisteredCid::<Runtime>::insert(address, reverse);
                private::InstitutionAccounts::<Runtime>::remove(cid, &names.old);
            }
        }
    }
}

impl OnRuntimeUpgrade for RenameInstitutionPayAccounts {
    fn on_runtime_upgrade() -> Weight {
        let weights = crate::configs::RuntimeBlockWeights::get();
        let (used, result) = Self::migrate(weights.max_block.saturating_sub(weights.base_block));
        match result {
            Ok(()) => (),
            Err(sp_runtime::DispatchError::Other(reason)) => sp_runtime::print(reason),
            Err(_) => sp_runtime::print("公民付账户更名事务启动失败"),
        }
        used
    }

    #[cfg(feature = "try-runtime")]
    fn post_upgrade(_state: alloc::vec::Vec<u8>) -> Result<(), sp_runtime::TryRuntimeError> {
        frame_support::ensure!(!RenameState::exists(), "公民付账户未在升级块全部更名");
        Ok(())
    }
}

impl RenameInstitutionPayAccounts {
    pub(crate) fn migrate(budget: Weight) -> (Weight, sp_runtime::DispatchResult) {
        let mut meter = WeightMeter::with_limit(budget);
        let over_budget = sp_runtime::DispatchError::Other("公民付账户更名超过单块预算");
        let result = (|| {
            meter
                .try_consume(
                    DbWeight::get()
                        .reads(1)
                        .saturating_add(Weight::from_parts(0, 2_048)),
                )
                .map_err(|_| over_budget)?;
            let Some(previous) = unhashed::get_raw(&RenameState::hashed_key()) else {
                return Ok(());
            };
            meter
                .try_consume(DbWeight::get().writes(1))
                .map_err(|_| over_budget)?;
            if previous.as_slice() == PREVIOUS_RENAME_COMPLETE {
                RenameState::kill();
                return Ok(());
            }
            frame_support::ensure!(
                matches!(previous.as_slice(), [0 | 1, ..] | [3 | 4]),
                "无法识别上一版公民付更名状态"
            );
            // 预留两个迭代器末尾查询及失败时已取得的候选键。 / Reserve the iterator tail reads and the candidate key read before a budget rejection.
            meter
                .try_consume(
                    DbWeight::get()
                        .reads(3)
                        .saturating_add(Weight::from_parts(0, 16_384)),
                )
                .map_err(|_| over_budget)?;
            with_storage_layer(|| {
                let names = Names::new();
                Entity::Public.rename_all(&names, &mut meter)?;
                Entity::Private.rename_all(&names, &mut meter)?;
                RenameState::kill();
                Ok(())
            })
        })();
        (meter.consumed(), result)
    }
}

/// Replace the retired provincial posts with the single vacant federal role.
pub struct ConsolidateFederalRegistryCommissioners;

/// 区分联邦安全局局长与省储行董事。 / Distinguish the bureau director from a bank board director.
pub struct RenameFederalSecurityBureauDirector;

impl OnRuntimeUpgrade for RenameFederalSecurityBureauDirector {
    fn on_runtime_upgrade() -> Weight {
        let renamed =
            Self::migrate().expect("preserve the federal security bureau director atomically");
        if renamed {
            let entries = u64::from(entitybase::roles::capacity(&entitybase::roles::FSC_DIRECTOR,
                <Runtime as publicentity::Config>::MaxRoleEntries::get()));
            DbWeight::get().reads_writes(8, 7u64.saturating_add(entries.saturating_mul(2)))
                .saturating_add(Weight::from_parts(100_000_000, 4096).saturating_mul(entries.saturating_mul(2).saturating_add(1)))
        } else {
            DbWeight::get().reads(1)
        }
    }
}

impl RenameFederalSecurityBureauDirector {
    pub(crate) fn migrate() -> Result<bool, sp_runtime::DispatchError> {
        use entitybase::roles::FSC_DIRECTOR;
        use genesis::cid::{code::FSC, country::country_zf::COUNTRY_ZF};
        use publicentity::{
            InstitutionRoleAssignments, InstitutionRolePermissions, InstitutionRoles, RoleCodeOf,
            UsedRoleCodes,
        };

        let cid = COUNTRY_ZF
            .iter()
            .find(|entry| {
                genesis::cid::code::institution_code_from_cid_number(entry.cid_number)
                    == Some(FSC)
            })
            .expect("federal security bureau identity");
        let cid = Cid::truncate_from(cid.cid_number.as_bytes().to_vec());
        let old = RoleCodeOf::truncate_from(b"DIRECTOR".to_vec());
        let new = RoleCodeOf::truncate_from(FSC_DIRECTOR.role_code.as_bytes().to_vec());
        let Some(mut role) = InstitutionRoles::<Runtime>::get(&cid, &old) else {
            return Ok(false);
        };

        with_storage_layer(|| {
            frame_support::ensure!(
                role.cid_number == cid
                    && role.role_code == old
                    && !InstitutionRoles::<Runtime>::contains_key(&cid, &new)
                    && !InstitutionRoleAssignments::<Runtime>::contains_key(&cid, &new)
                    && !InstitutionRolePermissions::<Runtime>::contains_key(&cid, &new),
                "联邦安全局局长岗位登记冲突"
            );
            let mut members = crate::PublicEntity::take_role_assignments(&cid, &old);
            frame_support::ensure!(
                entitybase::roles::valid_assignment_count(FSC_DIRECTOR.seats, members.len()),
                "联邦安全局局长任职人数不符"
            );
            for member in members.iter_mut() {
                frame_support::ensure!(
                    member.cid_number == cid && member.role_code == old,
                    "联邦安全局局长任职索引不一致"
                );
                member.role_code = new.clone();
            }
            let mut permissions = InstitutionRolePermissions::<Runtime>::take(&cid, &old);
            for permission in permissions.iter_mut() {
                frame_support::ensure!(
                    permission.role_subject.cid_number == cid
                        && permission.role_subject.role_code == old,
                    "联邦安全局局长权限索引不一致"
                );
                permission.role_subject.role_code = new.clone();
            }
            role.role_code = new.clone();
            InstitutionRoles::<Runtime>::remove(&cid, &old);
            InstitutionRoles::<Runtime>::insert(&cid, &new, role);
            crate::PublicEntity::put_role_assignments(&cid, &new, members);
            InstitutionRolePermissions::<Runtime>::insert(&cid, &new, permissions);
            UsedRoleCodes::<Runtime>::insert(&cid, &new, true);
            Ok(true)
        })
    }
}

/// 清理联邦注册局历史内部投票阈值，保留其他机构的共享存储。 / Remove only the Federal Registry's retired internal voting threshold.
pub struct RemoveFederalRegistryGovernanceThreshold;

impl OnRuntimeUpgrade for RemoveFederalRegistryGovernanceThreshold {
    fn on_runtime_upgrade() -> Weight {
        use genesis::cid::country::country_zf::FEDERAL_REGISTRY_CID;
        use publicentity::InstitutionGovernanceThresholds;

        let cid = Cid::truncate_from(FEDERAL_REGISTRY_CID.as_bytes().to_vec());
        if !InstitutionGovernanceThresholds::<Runtime>::contains_key(&cid) {
            return DbWeight::get().reads(1);
        }
        InstitutionGovernanceThresholds::<Runtime>::remove(cid);
        DbWeight::get().reads_writes(1, 1)
    }
}

impl OnRuntimeUpgrade for ConsolidateFederalRegistryCommissioners {
    fn on_runtime_upgrade() -> Weight {
        use entitybase::roles::FEDERAL_REGISTRY_COMMISSIONER;
        use genesis::cid::{
            code::PROVINCE_CODE_INFOS, country::country_zf::FEDERAL_REGISTRY_CID,
        };
        use publicentity::{
            InstitutionRolePermissions, InstitutionRoles, Institutions,
            RoleCodeOf, UsedRoleCodes,
        };

        let cid = Cid::truncate_from(FEDERAL_REGISTRY_CID.as_bytes().to_vec());
        if !Institutions::<Runtime>::contains_key(&cid) {
            return DbWeight::get().reads(1);
        }
        let spec = FEDERAL_REGISTRY_COMMISSIONER;
        let role: RoleCodeOf = spec
            .role_code
            .as_bytes()
            .to_vec()
            .try_into()
            .expect("FRG role code fits");
        if InstitutionRoles::<Runtime>::contains_key(&cid, &role) {
            return DbWeight::get().reads(2);
        }

        let removed = with_storage_layer(|| {
            let mut removed = 0u64;
            for province in &PROVINCE_CODE_INFOS {
                let retired: RoleCodeOf = [
                    b"PROVINCE_COMMISSIONER_".as_slice(),
                    &province.province_code,
                ]
                .concat()
                .try_into()
                .expect("historical FRG role code fits");
                InstitutionRoles::<Runtime>::remove(&cid, &retired);
                removed = removed.saturating_add(crate::PublicEntity::take_role_assignments(&cid, &retired).len() as u64);
                InstitutionRolePermissions::<Runtime>::remove(&cid, &retired);
                UsedRoleCodes::<Runtime>::remove(&cid, &retired);
            }
            InstitutionRoles::<Runtime>::insert(
                &cid,
                &role,
                entitybase::InstitutionRole {
                    cid_number: cid.clone(),
                    role_code: role.clone(),
                    role_name: spec
                        .role_name
                        .as_bytes()
                        .to_vec()
                        .try_into()
                        .expect("FRG role name fits"),
                    term_required: false,
                    role_status: entitybase::InstitutionRoleStatus::Active,
                    seats: entitybase::roles::capacity(
                        &spec,
                        <Runtime as publicentity::Config>::MaxRoleEntries::get(),
                    ),
                },
            );
            UsedRoleCodes::<Runtime>::insert(&cid, &role, true);
            publicentity::Pallet::<Runtime>::store_genesis_fixed_role_permissions(&cid, &role)?;
            Ok::<_, sp_runtime::DispatchError>(removed)
        })
        .expect("replace the FRG provincial roles atomically");

        DbWeight::get()
            .reads_writes(4 + PROVINCE_CODE_INFOS.len() as u64, PROVINCE_CODE_INFOS.len() as u64 * 4 + 3 + removed)
            .saturating_add(Weight::from_parts(100_000_000, 4096).saturating_mul(removed))
            .saturating_add(Weight::from_parts(50_000_000, 512 * 1024))
    }
}

#[cfg(feature = "std")]
pub(crate) mod history {
    //! 供归档节点从创世同步时只读核验历史存储布局。 / Read-only historical storage validation for archive nodes syncing from genesis.

    use alloc::vec::Vec;
    use codec::{Decode, DecodeAll, Encode};
    use entitybase::roles::{
        fixed_role_seats_by_identity, member_composition_by_identity,
        ROLE_CODE_LEGAL_REPRESENTATIVE,
    };
    use frame_support::{
        traits::{ConstU32, PalletInfoAccess, StorageVersion},
        BoundedVec,
    };
    use genesis::cid::{code::InstitutionCode, number::parse_cid_number_parts_bytes};
    use sp_runtime::DispatchError;

    use crate::{AccountId, BlockNumber, Runtime};

    pub(crate) const PROGRESS: &[u8] = b":citizenchain:entity-migration:progress:v1";
    pub(crate) const RESULT: &[u8] = b":citizenchain:entity-migration:result:v1";
    const VERSION: u16 = 1;
    const NAME_VERSION: u16 = 2;
    pub(crate) const NAME_PROGRESS: &[u8] = b":citizenchain:institution-names:progress:v2";
    pub(crate) const NAME_RESULT: &[u8] = b":citizenchain:institution-names:result:v2";

    /// 布局由实际元数据及所属迁移进度确定，不通过试解码选择。 / Select layout from metadata and owned migration progress, never from decode fallback.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum InstitutionLayout {
        Legacy,
        Person,
        Names,
    }

    /// 已部署v9的六字段机构；法代已经使用人员CID。 / Deployed v9 institutions have six fields and person-CID representatives.
    #[derive(Encode, Decode, scale_info::TypeInfo)]
    pub(crate) struct PersonInstitution {
        pub(crate) cid_full_name: Name,
        pub(crate) cid_short_name: Name,
        pub(crate) town_code: Name,
        pub(crate) legal_representative: Option<entitybase::LegalRepresentative<Name, Cid>>,
        pub(crate) institution_code: InstitutionCode,
        pub(crate) created_at: BlockNumber,
    }

    #[derive(Clone, Debug, Default, PartialEq, Eq, Encode, Decode)]
    pub(crate) struct NameProgress {
        pub(crate) table: u8,
        pub(crate) cursor: Option<BoundedVec<u8, ConstU32<512>>>,
        pub(crate) counts: [u64; 2],
    }

    const OLD_CAPACITY: u32 = 1989;
    const SEAT_BATCH: usize = 24;
    const INVALID: &str = "旧机构状态不符合迁移合同";

    type Cid = publicentity::CidNumberOf<Runtime>;
    type Name = publicentity::AccountNameOf<Runtime>;
    type RoleCode = publicentity::RoleCodeOf;
    type SourceRef = publicentity::roles::AssignmentSourceRefOf;
    type Assignment = publicentity::InstitutionAssignmentOf<Runtime>;
    type Assignments = BoundedVec<Assignment, ConstU32<OLD_CAPACITY>>;
    type Prefix = [u8; 32];

    #[derive(Encode, Decode)]
    pub(crate) struct OldRole {
        pub(crate) cid_number: Cid,
        pub(crate) role_code: RoleCode,
        pub(crate) role_name: Name,
        pub(crate) term_required: bool,
        pub(crate) role_status: entitybase::InstitutionRoleStatus,
    }

    #[derive(Encode, Decode)]
    pub(crate) struct OldAssignment {
        pub(crate) cid_number: Cid,
        pub(crate) account_id: AccountId,
        pub(crate) role_code: RoleCode,
        pub(crate) term_start: u32,
        pub(crate) term_end: u32,
        pub(crate) assignment_source: entitybase::InstitutionAssignmentSource,
        pub(crate) assignment_source_ref: SourceRef,
        pub(crate) assignment_status: entitybase::InstitutionAssignmentStatus,
    }

    type OldAssignments = BoundedVec<OldAssignment, ConstU32<OLD_CAPACITY>>;

    #[derive(Encode, Decode, scale_info::TypeInfo)]
    pub(crate) struct OldRepresentative {
        pub(crate) family_name: Name,
        pub(crate) given_name: Name,
        pub(crate) cid_number: Cid,
        pub(crate) account_id: AccountId,
    }

    #[derive(Encode, Decode, scale_info::TypeInfo)]
    pub(crate) struct OldInstitution {
        pub(crate) full_name: Name,
        pub(crate) short_name: Name,
        pub(crate) town_code: Name,
        pub(crate) legal_representative: Option<OldRepresentative>,
        pub(crate) institution_code: InstitutionCode,
        pub(crate) created_at: BlockNumber,
    }

    #[derive(Clone, Debug, Default, PartialEq, Eq, Encode, Decode)]
    pub(crate) struct Counts {
        pub(crate) public: u64,
        pub(crate) private: u64,
        pub(crate) accounts: u64,
        pub(crate) assignments: u64,
        pub(crate) missing_people: u64,
    }

    #[derive(Debug, Encode, Decode, Default)]
    struct Progress {
        table: u8,
        cursor: Option<BoundedVec<u8, ConstU32<512>>>,
        offset: u32,
        counts: Counts,
    }

    /// 节点核验所用的迁移阶段；不公开或复制内部游标编码。 / The migration stage used for node verification; do not disclose or copy the internal cursor code.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum MigrationState {
        /// 尚未安排机构迁移；具体物理命名空间仍由执行元数据确定。 / The institutional migration has not been arranged; the specific physical namespace is still determined by the execution metadata.
        NotStarted,
        /// 有界迁移正在进行，普通机构写入仍受原调用过滤器限制。 / Boundary migration is in progress, and ordinary institutional writing is still limited by the original call filter.
        Running,
        /// 完成记录及两个实体存储版本均通过核验。 / The completed record and the two entity storage versions have passed the verification.
        Complete,
    }

    /// 机构迁移唯一来源和目标；只供迁移阶段的存储核验，不是普通业务读取别名。 / The only source and target of institutional migration; only for storage verification in the migration stage, not ordinary business reading alias.
    pub fn guard_entity_names(public: bool) -> (&'static [u8], &'static [u8]) {
        let (source, target, _) = names(public);
        (source, target)
    }

    /// FRAME在升级钩子前初始化目标版本；迁移中它可与尚未删除的来源版本共存。 / FRAME INITIALIZES THE TARGET VERSION BEFORE UPGRADING THE HOOK; DURING MIGRATION, IT CAN COEXIST WITH THE SOURCE VERSION THAT HAS NOT BEEN DELETED.
    /// 版本由执行Runtime的已核验机构布局确定，不能拿节点当前编译版本核验历史块。 / Derive the version from the executed runtime's verified institution layout, never the node's compiled version.
    pub fn guard_entity_versions(
        layout: InstitutionLayout,
        source: &[u8],
        target: &[u8],
    ) -> Result<(), DispatchError> {
        let _: StorageVersion = decode(source)?;
        let expected = match layout {
            InstitutionLayout::Person => StorageVersion::new(VERSION),
            InstitutionLayout::Names => StorageVersion::new(NAME_VERSION),
            InstitutionLayout::Legacy => return Err(invalid()),
        };
        frame_support::ensure!(decode::<StorageVersion>(target)? == expected, invalid());
        Ok(())
    }

    /// 迁移完成后禁止残留或重新写入的旧机构、管理员及已搬迁模块命名空间。 / After the migration is completed, it is forbidden to leave or rewrite the namespaces of old institutions, administrators and relocated modules.
    pub fn guard_retired_key(key: &[u8]) -> bool {
        key.starts_with(&sp_io::hashing::twox_128(OLD_GRANDPA))
            || super::RETIRED_ADDRESS_PREFIXES.iter().any(|prefix| {
                key.starts_with(&sp_io::hashing::twox_128(prefix))
            })
            || renamed_pallets()
                .iter()
                .any(|(source, _)| key.starts_with(&sp_io::hashing::twox_128(source.as_bytes())))
            || [true, false].into_iter().any(|public| {
                let (source, _, admin) = names(public);
                [source, admin]
                    .into_iter()
                    .any(|name| key.starts_with(&sp_io::hashing::twox_128(name)))
            })
    }

    /// 返回迁移已声明来源键的唯一目标；机构来源中的未知表或短键拒绝解释。 / Returns the migration to the only target of the declared source key; the unknown table or short key in the source of the institution refuses to explain.
    pub fn guard_migration_target(key: &[u8]) -> Result<Option<Vec<u8>>, DispatchError> {
        // GRANDPA资料还会转换主键和值；这里只声明命名空间，不把它误作字节不变搬迁。 / GRANDPA data will also convert the primary key and value; only the namespace is declared here, and it is not mistaken for byte unchanged relocation.
        if key.starts_with(&sp_io::hashing::twox_128(OLD_GRANDPA)) {
            frame_support::ensure!(
                key.len() >= 32
                    && GRANDPA_TABLES
                        .iter()
                        .any(|table| key[16..32] == sp_io::hashing::twox_128(table)),
                invalid()
            );
            return Ok(Some(
                [
                    sp_io::hashing::twox_128(
                        b"GrandpaKey",
                    )
                    .as_slice(),
                    &key[16..],
                ]
                .concat(),
            ));
        }
        for (source, target) in renamed_pallets() {
            if key.starts_with(&sp_io::hashing::twox_128(source.as_bytes())) {
                frame_support::ensure!(key.len() >= 32, invalid());
                if target == crate::Offbank::name() {
                    return super::offbank_migration_target(key).map(Some).ok_or_else(invalid);
                }
                return Ok(Some(
                    [
                        sp_io::hashing::twox_128(target.as_bytes()).as_slice(),
                        &key[16..],
                    ]
                    .concat(),
                ));
            }
        }
        for public in [true, false] {
            let (source, target, _) = names(public);
            if key.starts_with(&sp_io::hashing::twox_128(source)) {
                frame_support::ensure!(key.len() >= 32, invalid());
                frame_support::ensure!(
                    TABLES
                        .iter()
                        .copied()
                        .chain([b":__STORAGE_VERSION__:".as_slice()])
                        .any(|table| key[16..32] == sp_io::hashing::twox_128(table)),
                    invalid()
                );
                return Ok(Some(
                    [sp_io::hashing::twox_128(target).as_slice(), &key[16..]].concat(),
                ));
            }
        }
        Ok(None)
    }

    /// 只读解释所属进度记录，损坏、互斥标记冲突或伪完成状态均拒绝。 / Read-only explain the progress record to which it belongs, and the damage, mutual exclusion mark conflict or pseudo-complete status are all rejected.
    pub fn guard_entity_migration_state(
        read: impl Fn(&[u8]) -> Option<Vec<u8>>,
    ) -> Result<MigrationState, DispatchError> {
        match (read(PROGRESS), read(RESULT)) {
            (None, None) => Ok(MigrationState::NotStarted),
            (Some(raw), None) => {
                let progress: Progress = decode(&raw)?;
                frame_support::ensure!(
                    progress.table <= END
                        && progress.offset <= OLD_CAPACITY
                        && (matches!(progress.table, 2 | 3) || progress.offset == 0)
                        && (progress.offset as usize % SEAT_BATCH == 0)
                        && (progress.table != END || progress.cursor.is_none()),
                    invalid()
                );
                if let Some(cursor) = &progress.cursor {
                    let (pallet, table) = if progress.table < PURGE {
                        (
                            names(progress.table % 2 == 0).0,
                            TABLES[usize::from(progress.table / 2)],
                        )
                    } else {
                        let index = progress.table.checked_sub(PURGE).ok_or_else(invalid)?;
                        let table = ADMIN_TABLES
                            .get(usize::from(index / 2))
                            .ok_or_else(invalid)?;
                        (names(index % 2 == 0).2, *table)
                    };
                    frame_support::ensure!(cursor.starts_with(&prefix(pallet, table)), invalid());
                }
                Ok(MigrationState::Running)
            }
            (None, Some(raw)) => {
                let _: Counts = decode(&raw)?;
                for public in [true, false] {
                    let version = read(&prefix(names(public).1, b":__STORAGE_VERSION__:"))
                        .ok_or_else(invalid)?;
                    let expected = if read(NAME_RESULT).is_some() {
                        NAME_VERSION
                    } else {
                        VERSION
                    };
                    frame_support::ensure!(decode::<u16>(&version)? == expected, invalid());
                }
                Ok(MigrationState::Complete)
            }
            (Some(_), Some(_)) => Err(invalid()),
        }
    }

    /// 迁移阶段只能前进；同一行的偏移、表和游标均由迁移所有者核对。 / The migration stage can only move forward; the offset, table and cursor of the same line are checked by the migration owner.
    /// 完成记录不可改写，完成后的旧前缀空集另由节点枚举真实状态验证。 / The completion record cannot be rewritten, and the old prefix empty set after completion is verified by the node enumeration of the real state.
    fn guard_entity_transition(
        parent: impl Fn(&[u8]) -> Option<Vec<u8>>,
        post: impl Fn(&[u8]) -> Option<Vec<u8>>,
    ) -> Result<(), DispatchError> {
        match (
            guard_entity_migration_state(&parent)?,
            guard_entity_migration_state(&post)?,
        ) {
            (MigrationState::Complete, MigrationState::Complete) => {
                frame_support::ensure!(parent(RESULT) == post(RESULT), invalid());
            }
            (MigrationState::Complete, _)
            | (MigrationState::Running, MigrationState::NotStarted) => return Err(invalid()),
            (MigrationState::Running, MigrationState::Running) => {
                let before = parent(PROGRESS).ok_or_else(invalid)?;
                let after = post(PROGRESS).ok_or_else(invalid)?;
                let a: Progress = decode(&before)?;
                let b: Progress = decode(&after)?;
                let before_position = (a.table, a.cursor.as_ref().map(|c| c.as_slice()), a.offset);
                let after_position = (b.table, b.cursor.as_ref().map(|c| c.as_slice()), b.offset);
                frame_support::ensure!(after_position >= before_position, invalid());
                frame_support::ensure!(
                    after_position != before_position || before == after,
                    invalid()
                );
            }
            _ => {}
        }
        Ok(())
    }

    /// 为永久事实核验读取准确布局，不恢复旧账户授权、不尝试另一种编码回退。 / Read the accurate layout for permanent fact verification, do not restore the authorization of the old account, and do not try another code to go back.
    /// 历史字段只在迁移所有者内部解码；当时不存在的译名为空，不能作为六字段登记写入。 / The old field is only decoded internally by the migration owner, and the node obtains the same institutional disclosure facts.
    fn name_progress(raw: &[u8]) -> Result<NameProgress, DispatchError> {
        let progress: NameProgress = decode(raw)?;
        frame_support::ensure!(progress.table <= 2, invalid());
        if let Some(cursor) = &progress.cursor {
            frame_support::ensure!(progress.table < 2, invalid());
            let table = prefix(names(progress.table == 0).1, b"Institutions");
            let _ = one_key::<Cid>(cursor.strip_prefix(table.as_slice()).ok_or_else(invalid)?)?;
            frame_support::ensure!(progress.counts[usize::from(progress.table)] > 0, invalid());
        } else if progress.table < 2 {
            frame_support::ensure!(progress.counts[usize::from(progress.table)] == 0, invalid());
        }
        frame_support::ensure!(progress.table > 0 || progress.counts[1] == 0, invalid());
        Ok(progress)
    }

    /// 名称补齐独立于已经完成的v1搬迁；旧完成证明始终保留。 / Name conversion is separate from completed v1 relocation; retain its proof.
    pub fn guard_migration_state(
        read: impl Fn(&[u8]) -> Option<Vec<u8>>,
    ) -> Result<MigrationState, DispatchError> {
        let entity = guard_entity_migration_state(&read)?;
        match (read(NAME_PROGRESS), read(NAME_RESULT)) {
            (None, None) => Ok(entity),
            (Some(raw), None) => {
                frame_support::ensure!(entity == MigrationState::Complete, invalid());
                name_progress(&raw)?;
                Ok(MigrationState::Running)
            }
            (None, Some(raw)) => {
                let _: [u64; 2] = decode(&raw)?;
                frame_support::ensure!(entity == MigrationState::Complete, invalid());
                Ok(MigrationState::Complete)
            }
            (Some(_), Some(_)) => Err(invalid()),
        }
    }

    /// 两次迁移各自单向推进；v2不能重置或覆盖v1完成结果。 / Both migrations advance independently; v2 cannot reset or overwrite v1 completion.
    pub fn guard_migration_transition(
        parent: impl Fn(&[u8]) -> Option<Vec<u8>>,
        post: impl Fn(&[u8]) -> Option<Vec<u8>>,
    ) -> Result<(), DispatchError> {
        guard_entity_transition(&parent, &post)?;
        guard_migration_state(&parent)?;
        guard_migration_state(&post)?;
        if let Some(before) = parent(NAME_RESULT) {
            frame_support::ensure!(post(NAME_RESULT) == Some(before), invalid());
        }
        if let Some(before) = parent(NAME_PROGRESS) {
            let a = name_progress(&before)?;
            if let Some(after) = post(NAME_PROGRESS) {
                let b = name_progress(&after)?;
                let position = |p: &NameProgress| (p.table, p.cursor.clone());
                frame_support::ensure!(
                    position(&b) >= position(&a)
                        && b.counts.iter().zip(a.counts).all(|(b, a)| *b >= a)
                        && (position(&b) != position(&a) || a == b),
                    invalid()
                );
            } else {
                let counts: [u64; 2] = decode(&post(NAME_RESULT).ok_or_else(invalid)?)?;
                frame_support::ensure!(
                    counts.iter().zip(a.counts).all(|(b, a)| *b >= a),
                    invalid()
                );
            }
        }
        Ok(())
    }

    /// 同键补齐期间只按所属游标决定六/十字段，不按值试解码。 / During in-place conversion only the owned cursor selects six versus ten fields.
    pub fn guard_institution_state_layout(
        declared: InstitutionLayout,
        key: &[u8],
        read: impl Fn(&[u8]) -> Option<Vec<u8>>,
    ) -> Result<InstitutionLayout, DispatchError> {
        let Some(raw) = read(NAME_PROGRESS) else {
            return Ok(declared);
        };
        frame_support::ensure!(declared == InstitutionLayout::Names, invalid());
        let progress = name_progress(&raw)?;
        for (table, public) in [(0, true), (1, false)] {
            if key.starts_with(&prefix(names(public).1, b"Institutions")) {
                return Ok(
                    if table < progress.table
                        || table == progress.table
                            && progress
                                .cursor
                                .as_ref()
                                .is_some_and(|cursor| key <= cursor.as_slice())
                    {
                        InstitutionLayout::Names
                    } else {
                        InstitutionLayout::Person
                    },
                );
            }
        }
        Err(invalid())
    }

    pub fn guard_institution(
        raw: &[u8],
        layout: InstitutionLayout,
    ) -> Result<entitybase::InstitutionInfo<BlockNumber, Vec<u8>, Vec<u8>>, DispatchError> {
        let (full_name, short_name, town_code, legal_representative, institution_code, created_at) =
            match layout {
                InstitutionLayout::Names => return decode(raw),
                InstitutionLayout::Legacy => {
                    let old: OldInstitution = decode(raw)?;
                    (
                        old.full_name,
                        old.short_name,
                        old.town_code,
                        old.legal_representative
                            .map(|person| entitybase::LegalRepresentative {
                                family_name: person.family_name,
                                given_name: person.given_name,
                                person_cid: person.cid_number,
                            }),
                        old.institution_code,
                        old.created_at,
                    )
                }
                InstitutionLayout::Person => {
                    let old: PersonInstitution = decode(raw)?;
                    (
                        old.cid_full_name,
                        old.cid_short_name,
                        old.town_code,
                        old.legal_representative,
                        old.institution_code,
                        old.created_at,
                    )
                }
            };
        Ok(entitybase::InstitutionInfo {
            full_name: full_name.into_inner(),
            short_name: short_name.into_inner(),
            full_name_zh: Vec::new(),
            short_name_zh: Vec::new(),
            full_name_en: Vec::new(),
            short_name_en: Vec::new(),
            town_code: town_code.into_inner(),
            legal_representative: legal_representative.map(|person| {
                entitybase::LegalRepresentative {
                    family_name: person.family_name.into_inner(),
                    given_name: person.given_name.into_inner(),
                    person_cid: person.person_cid.into_inner(),
                }
            }),
            institution_code,
            created_at,
        })
    }

    /// 读取明确布局的岗位。旧岗位容量只由同一迁移容量规则补出，不产生业务授权。 / Read the clearly arranged positions. The capacity of old posts can only be made up by the same migration capacity rule, and no business authorization will be generated.
    pub fn guard_role(
        raw: &[u8],
        legacy: bool,
    ) -> Result<entitybase::InstitutionRole<Vec<u8>, Vec<u8>, Vec<u8>>, DispatchError> {
        if !legacy {
            return decode(raw);
        }
        let role: OldRole = decode(raw)?;
        let capacity = seats(
            &role.cid_number,
            &role.role_code,
            cid_code(&role.cid_number)?,
        );
        Ok(entitybase::InstitutionRole {
            cid_number: role.cid_number.into_inner(),
            role_code: role.role_code.into_inner(),
            role_name: role.role_name.into_inner(),
            term_required: role.term_required,
            role_status: role.role_status,
            seats: capacity,
        })
    }

    /// 历史任职核验的身份事实；Wallet仅用于证明旧状态连续性，不能用于授予新权限。 / Identity facts verified by historical positions; Wallet is only used to prove the continuity of the old state and cannot be used to grant new permissions.
    #[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
    pub enum MigrationPerson {
        /// 尚未迁移的历史签名账户。 / Historical signature accounts that have not been migrated.
        Wallet(AccountId),
        /// 已迁移的永久人员CID。 / The permanent personnel CID has been migrated.
        Cid(Vec<u8>),
    }

    /// 只读任职事实，不公开旧SCALE编码或内部迁移游标。 / Read appointment facts only; do not expose legacy SCALE encodings or internal migration cursors.
    pub struct MigrationAssignment {
        /// 任职机构CID。 / The service institution CID.
        pub cid_number: Vec<u8>,
        /// 机构内岗位码。 / Post code in the institution.
        pub role_code: Vec<u8>,
        /// 按已确认布局读取的人员标识。 / The personnel identification read according to the confirmed layout.
        pub person: MigrationPerson,
        /// 原任期起点。 / The starting point of the original term.
        pub term_start: u32,
        /// 原任期终点。 / The end of the original term.
        pub term_end: u32,
        /// 原任职有效状态。 / The original effective status of the position.
        pub status: entitybase::InstitutionAssignmentStatus,
    }

    /// 严格读取任职事实，节点不解码旧钱包任职结构。 / Strictly read the facts of service, and the node does not decode the service structure of the old wallet.
    pub fn guard_assignments(
        raw: &[u8],
        legacy: bool,
    ) -> Result<Vec<MigrationAssignment>, DispatchError> {
        if legacy {
            let rows: OldAssignments = decode(raw)?;
            Ok(rows
                .into_iter()
                .map(|row| MigrationAssignment {
                    cid_number: row.cid_number.into_inner(),
                    role_code: row.role_code.into_inner(),
                    person: MigrationPerson::Wallet(row.account_id),
                    term_start: row.term_start,
                    term_end: row.term_end,
                    status: row.assignment_status,
                })
                .collect())
        } else {
            let rows: Assignments = decode(raw)?;
            Ok(rows
                .into_iter()
                .map(|row| MigrationAssignment {
                    cid_number: row.cid_number.into_inner(),
                    role_code: row.role_code.into_inner(),
                    person: MigrationPerson::Cid(row.person_cid.into_inner()),
                    term_start: row.term_start,
                    term_end: row.term_end,
                    status: row.assignment_status,
                })
                .collect())
        }
    }

    /// 固定组成岗位的旧任职按当前有效绑定准确转换；不是正常业务的旧结构读取入口。 / The old position of the fixed composition position is accurately converted according to the current effective binding; the old structure reading entrance that is not normal business.
    pub fn guard_member_conversion(
        raw: &[u8],
        read: impl Fn(&[u8]) -> Result<Option<Vec<u8>>, DispatchError>,
    ) -> Result<Vec<u8>, DispatchError> {
        let old: OldAssignments = decode(raw)?;
        let mut result: Assignments = Default::default();
        for row in old {
            let spec = member_composition_by_identity(cid_code(&row.cid_number)?, &row.cid_number)
                .filter(|spec| spec.role_code == row.role_code.as_slice())
                .ok_or_else(invalid)?;
            frame_support::ensure!(
                spec.institution.cid_number.as_bytes() == row.cid_number.as_slice(),
                invalid()
            );
            if let Some(cid) = crate::Identity::person_cid_at(&row.account_id, &read)? {
                if cid_code(&cid)? != *b"CTZN" {
                    continue;
                }
                frame_support::ensure!(!result.iter().any(|a| a.person_cid == cid), invalid());
                result
                    .try_push(Assignment {
                        cid_number: row.cid_number,
                        person_cid: cid,
                        role_code: row.role_code,
                        term_start: row.term_start,
                        term_end: row.term_end,
                        assignment_source: row.assignment_source,
                        assignment_source_ref: row.assignment_source_ref,
                        assignment_status: row.assignment_status,
                    })
                    .map_err(|_| invalid())?;
            }
        }
        Ok(result.encode())
    }

    /// 核验同一迁移行的有界任职目标，允许来源保留到最后一批，但拒绝任意影子目标。 / Verify the bounded service target of the same migration line, allowing the source to be retained to the last batch, but rejecting arbitrary shadow targets.
    pub fn guard_partial_assignments(
        key: &[u8],
        source: &[u8],
        target: &[u8],
        read: impl Fn(&[u8]) -> Result<Option<Vec<u8>>, DispatchError>,
    ) -> Result<(), DispatchError> {
        let progress: Progress = decode(&read(PROGRESS)?.ok_or_else(invalid)?)?;
        frame_support::ensure!(
            matches!(progress.table, 2 | 3) && progress.offset > 0,
            invalid()
        );
        let public = progress.table == 2;
        let table = prefix(names(public).1, b"InstitutionRoleAssignments");
        let suffix = key.strip_prefix(table.as_slice()).ok_or_else(invalid)?;
        let (cid, role): (Cid, RoleCode) = two_keys(suffix)?;
        let source_key = [
            prefix(names(public).0, b"InstitutionRoleAssignments").as_slice(),
            suffix,
        ]
        .concat();
        frame_support::ensure!(
            progress
                .cursor
                .as_ref()
                .is_none_or(|cursor| cursor.as_slice() < source_key.as_slice()),
            invalid()
        );
        // 固定组成岗位有界行使用同一人员解析。其它岗位继续由实际迁移执行器核验， / The fixed composition of the position has a boundary line and uses the same personnel to analyze. Other positions will continue to be verified by the actual migration actuator,
        // 此处只在双物理记录同时存在的读取中使用，不尝试把两个值拼成新任职。 / Here, it is only used in readings where dual physical records exist at the same time, and do not try to put two values together into a new job.
        let rows: OldAssignments = decode(source)?;
        let offset = progress.offset as usize;
        frame_support::ensure!(
            offset < rows.len()
                && offset % SEAT_BATCH == 0
                && rows
                    .iter()
                    .all(|r| r.cid_number == cid && r.role_code == role),
            invalid()
        );
        let mut expected: Assignments = Default::default();
        for row in &rows[..offset] {
            frame_support::ensure!(!founder_role(public, &cid, &role), invalid());
            let Some(person_cid) = crate::Identity::person_cid_at(&row.account_id, &read)? else {
                continue;
            };
            if public && cid_code(&person_cid)? != *b"CTZN" {
                continue;
            }
            frame_support::ensure!(
                !expected.iter().any(|r| r.person_cid == person_cid),
                invalid()
            );
            expected
                .try_push(Assignment {
                    cid_number: cid.clone(),
                    person_cid,
                    role_code: role.clone(),
                    term_start: row.term_start,
                    term_end: row.term_end,
                    assignment_source: row.assignment_source,
                    assignment_source_ref: row.assignment_source_ref.clone(),
                    assignment_status: row.assignment_status,
                })
                .map_err(|_| invalid())?;
        }
        frame_support::ensure!(expected.encode() == target, invalid());
        Ok(())
    }

    /// 按实际元数据值类型辨别机构布局；不按模块名称、版本号或解码失败猜测旧格式。 / Identify the institutional layout according to the actual metadata value type; do not guess the old format according to the module name, version number or decoding failure.
    pub fn guard_institution_layout(
        types: &scale_info::PortableRegistry,
        value_type: u32,
    ) -> Result<InstitutionLayout, DispatchError> {
        use scale_info::TypeDef;
        let TypeDef::Composite(institution) =
            &types.resolve(value_type).ok_or_else(invalid)?.type_def
        else {
            return Err(invalid());
        };
        let names: Vec<_> = institution
            .fields
            .iter()
            .map(|f| f.name.as_deref())
            .collect();
        // 历史记录按已部署SCALE位置和类型识别；名称标签不参与旧字节解码。
        // 当前记录必须严格使用全部六个标准名称字段。
        let legacy_layout = names.len() == 6
            && (names[..2] == [Some("full_name"), Some("short_name")]
                || names[..2] == [Some("cid_full_name"), Some("cid_short_name")])
            && names[2..]
                == [
                    Some("town_code"),
                    Some("legal_representative"),
                    Some("institution_code"),
                    Some("created_at"),
                ];
        let current_layout = names
            == [
                Some("full_name"),
                Some("short_name"),
                Some("full_name_zh"),
                Some("short_name_zh"),
                Some("full_name_en"),
                Some("short_name_en"),
                Some("town_code"),
                Some("legal_representative"),
                Some("institution_code"),
                Some("created_at"),
            ];
        frame_support::ensure!(legacy_layout || current_layout, invalid());
        for field in &institution.fields[..if legacy_layout { 3 } else { 7 }] {
            let mut definition = &types.resolve(field.ty.id).ok_or_else(invalid)?.type_def;
            // FRAME的BoundedVec在metadata中是单字段包装，SCALE字节仍是Vec<u8>。
            if let TypeDef::Composite(wrapper) = definition {
                frame_support::ensure!(
                    wrapper.fields.len() == 1 && wrapper.fields[0].name.is_none(),
                    invalid()
                );
                definition = &types
                    .resolve(wrapper.fields[0].ty.id)
                    .ok_or_else(invalid)?
                    .type_def;
            }
            let TypeDef::Sequence(bytes) = definition else {
                return Err(invalid());
            };
            frame_support::ensure!(
                matches!(
                    types
                        .resolve(bytes.type_param.id)
                        .ok_or_else(invalid)?
                        .type_def,
                    TypeDef::Primitive(scale_info::TypeDefPrimitive::U8)
                ),
                invalid()
            );
        }
        let representative_index = if legacy_layout { 3 } else { 7 };
        let TypeDef::Variant(option) = &types
            .resolve(institution.fields[representative_index].ty.id)
            .ok_or_else(invalid)?
            .type_def
        else {
            return Err(invalid());
        };
        frame_support::ensure!(option.variants.len() == 2, invalid());
        let some = option
            .variants
            .iter()
            .find(|v| v.index == 1 && v.name == "Some")
            .ok_or_else(invalid)?;
        frame_support::ensure!(some.fields.len() == 1, invalid());
        let TypeDef::Composite(person) = &types
            .resolve(some.fields[0].ty.id)
            .ok_or_else(invalid)?
            .type_def
        else {
            return Err(invalid());
        };
        let fields: Vec<_> = person.fields.iter().map(|f| f.name.as_deref()).collect();
        if fields
            == [
                Some("family_name"),
                Some("given_name"),
                Some("cid_number"),
                Some("account_id"),
            ]
        {
            frame_support::ensure!(legacy_layout, invalid());
            Ok(InstitutionLayout::Legacy)
        } else if fields == [Some("family_name"), Some("given_name"), Some("person_cid")] {
            Ok(if legacy_layout {
                InstitutionLayout::Person
            } else {
                InstitutionLayout::Names
            })
        } else {
            Err(invalid())
        }
    }

    // 先迁岗位和任职，再核对法定代表人；先核验账户正向记录，再搬反向索引。 / First move the position and position, and then check the legal representative; first verify the positive record of the account, and then move the reverse index.
    const TABLES: &[&[u8]] = &[
        b"InstitutionRoles",
        b"InstitutionRoleAssignments",
        b"UsedRoleCodes",
        b"Institutions",
        b"InstitutionRolePermissions",
        b"InstitutionGovernanceThresholds",
        b"InstitutionRoleNonce",
        b"InstitutionAccounts",
        b"AccountRegisteredCid",
    ];
    const ADMIN_TABLES: &[&[u8]] = &[
        b"AdminAccounts",
        b"AdminWallets",
        b"WalletRoleBindings",
        b":__STORAGE_VERSION__:",
    ];
    const PURGE: u8 = (TABLES.len() * 2) as u8;
    const END: u8 = PURGE + (ADMIN_TABLES.len() * 2) as u8;

    /// 历史区块中的旧前缀和对应的运行时注册名。 / Former storage prefixes and their registered pallet names.
    pub(crate) fn renamed_pallets() -> [(&'static str, &'static str); 15] {
        macro_rules! renamed {
            ($old:literal, $pallet:ty) => {
                ($old, <$pallet as PalletInfoAccess>::name())
            };
        }
        [
            renamed!("OnchainTransaction", crate::Onchain),
            renamed!("ProvincialBankInterest", crate::PrbBankIssue),
            renamed!("FullnodeIssuance", crate::FullnodeIssue),
            renamed!("ResolutionIssuance", crate::ResolutionIssue),
            renamed!("CitizenIdentity", crate::Identity),
            renamed!("CitizenIssuance", crate::CitizenIssue),
            renamed!("RuntimeUpgrade", crate::Upgrade),
            renamed!("ResolutionDestroy", crate::Destroy),
            renamed!("PowDifficulty", crate::Difficulty),
            renamed!("MultisigTransfer", crate::Multisig),
            renamed!("GenesisPallet", crate::Genesis),
            (super::OFFBANK_FROZEN_NAME, crate::Offbank::name()),
            (super::OFFBANK_PREVIOUS_NAME, crate::Offbank::name()),
            renamed!("LegislationYuan", crate::Legislation),
            renamed!("CitizenElection", crate::Election),
        ]
    }

    const OLD_GRANDPA: &[u8] = b"GrandpaKeyChange";
    const GRANDPA_TABLES: &[&[u8]] = &[
        b"CurrentGrandpaKeys",
        b"GrandpaKeyOwnerByKey",
        b"ReservedGrandpaKeys",
        b"NextGrandpaKeyProofNonce",
        b"ActiveEmergencyRecoveryByInstitution",
        b"PendingGrandpaKeyChange",
        b":__STORAGE_VERSION__:",
    ];

    pub(crate) fn prefix(pallet: &[u8], table: &[u8]) -> Prefix {
        frame_support::storage::storage_prefix(pallet, table)
    }

    fn names(public: bool) -> (&'static [u8], &'static [u8], &'static [u8]) {
        if public {
            (b"PublicManage", b"PublicEntity", b"PublicAdmins")
        } else {
            (b"PrivateManage", b"PrivateEntity", b"PrivateAdmins")
        }
    }

    fn invalid() -> DispatchError {
        DispatchError::Other(INVALID)
    }

    fn decode<T: DecodeAll>(bytes: &[u8]) -> Result<T, DispatchError> {
        T::decode_all(&mut &bytes[..]).map_err(|_| invalid())
    }

    fn take_key<T: Decode + Encode>(suffix: &mut &[u8]) -> Result<T, DispatchError> {
        let original = *suffix;
        let hash = original.get(..16).ok_or_else(invalid)?;
        *suffix = original.get(16..).ok_or_else(invalid)?;
        let value = T::decode(suffix).map_err(|_| invalid())?;
        frame_support::ensure!(
            sp_io::hashing::blake2_128(&value.encode()) == hash,
            invalid()
        );
        Ok(value)
    }

    fn one_key<T: Decode + Encode>(mut suffix: &[u8]) -> Result<T, DispatchError> {
        let value = take_key(&mut suffix)?;
        frame_support::ensure!(suffix.is_empty(), invalid());
        Ok(value)
    }

    fn two_keys<T: Decode + Encode, U: Decode + Encode>(
        mut suffix: &[u8],
    ) -> Result<(T, U), DispatchError> {
        let first = take_key(&mut suffix)?;
        let second = one_key(suffix)?;
        Ok((first, second))
    }

    fn cid_code(cid: &Cid) -> Result<InstitutionCode, DispatchError> {
        let text = core::str::from_utf8(cid.as_slice()).map_err(|_| invalid())?;
        frame_support::ensure!(text.trim() == text, invalid());
        parse_cid_number_parts_bytes(cid.as_slice())
            .map(|parts| parts.institution)
            .map_err(|_| invalid())
    }

    /// 仅识别原链已有的五个创世岗位；机构身份沿用所属公开常量。 / Only the five creation positions in the original chain are identified; the identity of the institution is followed by the public constant.
    fn founder_role(public: bool, cid: &[u8], role: &[u8]) -> bool {
        use genesis::cid::country::country_zf;
        use genesis::genesis::CITIZENCHAIN_FOUNDATION;
        if !public {
            return cid == CITIZENCHAIN_FOUNDATION.cid_number.as_bytes()
                && entitybase::roles::fixed_role(role).is_some();
        }
        country_zf::COUNTRY_ZF.iter().any(|institution| {
            institution_code_from_bytes(institution.cid_number.as_bytes())
                == Some(genesis::cid::code::FSC)
                && institution.cid_number.as_bytes() == cid
                && matches!(role, b"LR" | b"DIRECTOR")
        })
    }

    fn institution_code_from_bytes(cid: &[u8]) -> Option<InstitutionCode> {
        parse_cid_number_parts_bytes(cid)
            .ok()
            .map(|parts| parts.institution)
    }

    fn seats(cid: &Cid, role: &RoleCode, code: InstitutionCode) -> u32 {
        if role.as_slice() == ROLE_CODE_LEGAL_REPRESENTATIVE {
            return 1;
        }
        if code == genesis::cid::code::FSC && founder_role(true, cid, role) {
            return 1;
        }
        if cid.as_slice() == genesis::cid::country::country_zf::FEDERAL_REGISTRY_CID.as_bytes()
            && role
                .as_slice()
                .strip_prefix(b"PROVINCE_COMMISSIONER_")
                .is_some_and(|province| {
                    genesis::cid::code::PROVINCE_CODE_INFOS
                        .iter()
                        .any(|entry| entry.province_code.as_slice() == province)
                })
        {
            return 5;
        }
        if cid.as_slice()
            == genesis::genesis::CITIZENCHAIN_FOUNDATION
                .cid_number
                .as_bytes()
        {
            if let Some(spec) = entitybase::roles::fixed_role(role.as_slice()) {
                return spec.seats;
            }
        }
        if let Some(spec) = member_composition_by_identity(code, cid.as_slice()) {
            if spec.role_code == role.as_slice() {
                return spec.max_members;
            }
        }
        fixed_role_seats_by_identity(code, cid.as_slice(), role.as_slice()).unwrap_or(OLD_CAPACITY)
    }
}

pub struct InitializePresidentialOffice;

impl frame_support::traits::OnRuntimeUpgrade for InitializePresidentialOffice {
    fn on_runtime_upgrade() -> Weight {
        let db = <Runtime as frame_system::Config>::DbWeight::get();
        if crate::PublicEntity::initialize_presidential_office().is_err() {
            sp_runtime::print("Presidential Office role initialization failed");
        }
        db.reads_writes(24, 10)
    }
}

/// 将原 36 号模块的公钥登记迁入交易认证存储。 / Move former pallet 36 account keys to transaction authentication.
pub struct MoveAccountKeys;

impl MoveAccountKeys {
    pub(crate) fn migrate(budget: Weight) -> Result<Weight, sp_runtime::DispatchError> {
        use codec::DecodeAll;
        use sp_runtime::DispatchError;
        use crate::extrinsic::PqPublicKey;

        let mut meter = WeightMeter::with_limit(budget);
        let db = DbWeight::get();
        let old = frame_support::storage::storage_prefix(b"Mldsa", b"PqPublicKey");
        let legacy = sp_io::hashing::twox_128(b"Mldsa");
        let storage_version = frame_support::storage::storage_prefix(b"Mldsa", b":__STORAGE_VERSION__:");
        let budget_error = DispatchError::Other("抗量子公钥迁移超出升级预算");
        with_storage_layer(|| {
            let mut cursor = legacy.to_vec();
            loop {
                meter.try_consume(db.reads(1).saturating_add(Weight::from_parts(0, 512)))
                    .map_err(|_| budget_error)?;
                let Some(key) = sp_io::storage::next_key(&cursor).filter(|key| key.starts_with(&legacy)) else {
                    return Ok::<_, DispatchError>(());
                };
                if key == storage_version {
                    meter.try_consume(db.writes(1)).map_err(|_| budget_error)?;
                    sp_io::storage::clear(&key);
                    cursor = key;
                    continue;
                }
                let account = key.strip_prefix(old.as_slice())
                    .ok_or(DispatchError::Other("原 Mldsa 存储表未知"))?;
                let account = AccountId::decode_all(&mut &account[..])
                    .map_err(|_| DispatchError::Other("原抗量子公钥账户无效"))?;
                meter.try_consume(db.reads_writes(2, 2).saturating_add(Weight::from_parts(0, 4_608)))
                    .map_err(|_| budget_error)?;
                let value = unhashed::get_raw(&key).ok_or(DispatchError::Other("原抗量子公钥缺失"))?;
                let public = crate::mldsa::PublicKey::decode_all(&mut value.as_slice())
                    .map_err(|_| DispatchError::Other("原抗量子公钥无效"))?;
                frame_support::ensure!(AccountId::new(crate::mldsa::account_id(&public)) == account,
                    "原抗量子公钥与账户不匹配");
                frame_support::ensure!(PqPublicKey::get(&account).is_none_or(|existing| existing == public),
                    "抗量子公钥迁移目标冲突");
                PqPublicKey::insert(account, public);
                sp_io::storage::clear(&key);
                cursor = key;
            }
        })?;
        Ok(meter.consumed())
    }
}

impl OnRuntimeUpgrade for MoveAccountKeys {
    fn on_runtime_upgrade() -> Weight {
        let limits = crate::configs::RuntimeBlockWeights::get();
        Self::migrate(limits.max_block.saturating_sub(limits.base_block))
            .expect("账户公钥迁移必须在升级块完成")
    }
}

/// 为既有跨链客户端记录显式的最终性规则。 / Record the finality rule for existing cross-chain clients.
pub struct CrossChainFinality;

impl OnRuntimeUpgrade for CrossChainFinality {
    fn on_runtime_upgrade() -> Weight {
        use codec::{Decode, DecodeAll};
        use crosschain::proof::{Authorities, ChainHeader, ClientState, PendingChange};
        use genesis::core_const::FinalityRule;
        use sp_runtime::DispatchError;

        #[derive(Decode)]
        struct OldPending { activate_at: u32, authorities: Authorities }
        #[derive(Decode)]
        struct OldClient {
            header: ChainHeader,
            authorities: Authorities,
            set_id: u64,
            pending: Option<OldPending>,
        }
        struct Migration;
        impl StorageInstance for Migration {
            fn pallet_prefix() -> &'static str { "RuntimeMigrations" }
            const STORAGE_PREFIX: &'static str = "CrossChainFinality";
        }
        type Applied = StorageValue<Migration, bool>;
        let db = DbWeight::get();
        let weights = crate::configs::RuntimeBlockWeights::get();
        let mut meter = WeightMeter::with_limit(weights.max_block.saturating_sub(weights.base_block));
        with_storage_layer(|| {
            let error = DispatchError::Other("跨链最终性规则迁移超出升级预算");
            let read = db.reads(1).saturating_add(Weight::from_parts(0, 384));
            meter.try_consume(read).map_err(|_| error)?;
            if Applied::get() == Some(true) { return Ok::<_, DispatchError>(()); }
            let prefix = frame_support::storage::storage_prefix(b"CrossChain", b"Clients");
            let mut cursor = prefix.to_vec();
            loop {
                meter.try_consume(read).map_err(|_| error)?;
                let Some(key) = sp_io::storage::next_key(&cursor).filter(|key| key.starts_with(&prefix)) else { break; };
                let raw = unhashed::get_raw(&key).ok_or(DispatchError::Other("跨链客户端状态缺失"))?;
                meter.try_consume(db.reads_writes(1, 1).saturating_add(Weight::from_parts(0, raw.len() as u64)))
                    .map_err(|_| error)?;
                let prior = OldClient::decode_all(&mut raw.as_slice())
                    .map_err(|_| DispatchError::Other("旧跨链客户端状态无效"))?;
                let next = ClientState {
                    header: prior.header, authorities: prior.authorities, set_id: prior.set_id,
                    pending: prior.pending.map(|p| PendingChange {
                        activate_at: p.activate_at, authorities: p.authorities, rule: FinalityRule::Standard,
                    }),
                    rule: FinalityRule::Standard,
                };
                unhashed::put(&key, &next);
                cursor = key;
            }
            meter.try_consume(db.writes(1)).map_err(|_| error)?;
            Applied::put(true);
            Ok(())
        }).expect("跨链最终性规则必须在升级块登记");
        meter.consumed()
    }
}

/// 升级只登记人员任职索引回填，实际扫描使用各实体模块的剩余权重。
pub struct StartAssignmentIndexes;
impl OnRuntimeUpgrade for StartAssignmentIndexes {
    fn on_runtime_upgrade() -> Weight {
        crate::PublicEntity::start_assignment_index()
            .saturating_add(crate::PrivateEntity::start_assignment_index())
    }
}



/// 将本次升级核准的 17 个存量 CID 一次换绑为一主两副。
pub struct ReplaceCitizenWallets;

pub(crate) struct WalletMigration;
impl StorageInstance for WalletMigration {
    fn pallet_prefix() -> &'static str {
        "RuntimeMigrations"
    }

    const STORAGE_PREFIX: &'static str = "CitizenWalletsReplaced";
}
pub(crate) type WalletsReplaced = StorageValue<WalletMigration, bool>;

pub(crate) struct WalletBinding {
    pub cid: &'static [u8],
    pub previous: [u8; 32],
    pub accounts: [[u8; 32]; 3],
}

// 原主账户取自 #1707 的最终状态。只列入用户核准更换的第 1–17 个 CID。
pub(crate) const WALLET_BINDINGS: [WalletBinding; 17] = [
    WalletBinding {
        cid: b"CN739-CTZN3-996321164-2026",
        previous: hex_literal::hex!("089083a3cc675ecd00992888ea5f07a1a33a75aae6028b8b9647e322cca4446d"),
        accounts: [
            hex_literal::hex!("0cee28a7e183635e6b36aabeb31d113c6bf4fe131ffaada47e5a8329213c826a"),
            hex_literal::hex!("82c8086cf4d0739fc3b04c8fedbf8047072435a89b55eac70ec18f81ad34e15f"),
            hex_literal::hex!("b0af9d67efdac4b9b2892cbee8b4deccc9e9613e660c086db2611f06ceeda304"),
        ],
    },
    WalletBinding {
        cid: b"CN265-CTZN5-781816549-2026",
        previous: hex_literal::hex!("92f660e7847590e0ec2477292c08a2a636eb434e8e90d046f50aee9e46950c02"),
        accounts: [
            hex_literal::hex!("a03350327874f07fe0f7437ad4ff743a8673096a401d04694b6782dd40c47d12"),
            hex_literal::hex!("32b810af4535d20ee64cad5ed331967fe885f03c639b7ba05caf5f68067f6337"),
            hex_literal::hex!("141f373e54039ee74f734b8c670ee3db8258aca38fa0f587ad2491b82fe96a49"),
        ],
    },
    WalletBinding {
        cid: b"CN295-CTZN2-562181171-2026",
        previous: hex_literal::hex!("b8178d5bd83863384a434978d60690a0d1878b378fef0e871d1c055e22a90677"),
        accounts: [
            hex_literal::hex!("4c528ce0a69954cf5a57bd205a18a81addec07c847e61e45a0140c7235188e38"),
            hex_literal::hex!("9671befd5b1fc1e660f0ebe495f484c478f7ff824a818b0cb700bbbe5a922279"),
            hex_literal::hex!("905e5101abe4cc006d02d30fd706816b5e5adf11e641ff3ae1eee87a65b9b032"),
        ],
    },
    WalletBinding {
        cid: b"CN478-CTZN4-525187860-2026",
        previous: hex_literal::hex!("240a846236c82599cb3579b4a3f603bfa154c9e1fcc2148de7f87976fdcad503"),
        accounts: [
            hex_literal::hex!("0239145f87fa6824f4042010e9ad87de0f92113b553bec6064ed605093411504"),
            hex_literal::hex!("465427406c5ec01900f57b712cf7965e19fbfcfb73d63a14741d3d127c021e5f"),
            hex_literal::hex!("ee15b591ddbbfe6fd166db8fb86708795afffbed7d07e21a0df0d503756bb958"),
        ],
    },
    WalletBinding {
        cid: b"CN738-CTZN5-451082199-2026",
        previous: hex_literal::hex!("1853095cb03fa48f31d79664de8a6b6d5dcbb0a1df4c849d984aea94cb38b838"),
        accounts: [
            hex_literal::hex!("84448ad8753ac8b93201cba475946103e695b60b00f43164846971a8f03c5d14"),
            hex_literal::hex!("18dd8f4755f5af9be7383b449a151678abda3d6e8fb7ada3bb42a73c80e1b911"),
            hex_literal::hex!("c8128430ba2b0f534fd101246fdb57fe448ddc2adbfa3804c8446a3c63fe8f0a"),
        ],
    },
    WalletBinding {
        cid: b"CN575-CTZN5-637448608-2026",
        previous: hex_literal::hex!("c2ac72d5a5ded1bd353e3f8b9e12e4cc26b3a964abc86f3d36fedf7aa7801041"),
        accounts: [
            hex_literal::hex!("daec622ef49bd46edad712e930bd73e05d4e950444e56a33ca7740c1f3b98072"),
            hex_literal::hex!("5250e0ae6017e2810e3f88be013772c4d98c45a6beaae2057c667d1d905a1d3e"),
            hex_literal::hex!("a6d583494a402cc470a42f391dc40b377a922a9041fa0c7d709d2f2d1d44486c"),
        ],
    },
    WalletBinding {
        cid: b"CN430-CTZN6-468214182-2026",
        previous: hex_literal::hex!("e4af7f1dd82567cbef1c27e10fc17fc4c51db98856a3c13043ff85bfb2c96171"),
        accounts: [
            hex_literal::hex!("7066e0092b8ac395e9d6be6e291d3df40345cc8ae30c03cbda82f163ee127515"),
            hex_literal::hex!("ac8b8b5c24599915b79fb0e02ff87ed947bea5fa57da1b0859963233b395ec2c"),
            hex_literal::hex!("ac30f0acb978bafd4fc7e452589ee648fd748198fb95e0d1651b986f38ac974d"),
        ],
    },
    WalletBinding {
        cid: b"CN103-CTZN5-618038105-2026",
        previous: hex_literal::hex!("b214e383f128cb490205848fa14d81461269b4a3f6e4ca9a1c7c931f5f1ec967"),
        accounts: [
            hex_literal::hex!("1e2992348b461a92ee08140d9db33e8fa037bb9a05af14e14e5e65544a19ff0a"),
            hex_literal::hex!("78f30d2e39e78dc9a212295784f6b2776ef7aeaf0d23959bd5348f283047dd0e"),
            hex_literal::hex!("ac78fd7b7a4a84256115e39dc52585c2bf643a1327f5f3ea1162b52b8148a92e"),
        ],
    },
    WalletBinding {
        cid: b"CN471-CTZN9-160977443-2026",
        previous: hex_literal::hex!("5040647c9dc3b24a91068781d2bac726df955480d94a0c3e535b0f3cc661297b"),
        accounts: [
            hex_literal::hex!("68948f00867c0d037931feb3234a4ac4515662c5ecd4653aa92ddd737b556418"),
            hex_literal::hex!("16e74c08ccf29b219bd0016db324f62f2945e9dcabdfaae8d6ff2f0daef2ef41"),
            hex_literal::hex!("bc2cd576a868bb5180515189c77f96fb89219c3e467cb4d7639e227ab905732b"),
        ],
    },
    WalletBinding {
        cid: b"CN788-CTZN7-471409183-2026",
        previous: hex_literal::hex!("eef25f0dc68a1e1e250d61ea431c3e9b17ad1a1da79a05dffe4649e086fa9c38"),
        accounts: [
            hex_literal::hex!("2269f3ed0df8e5e4a65e822586b3fd56d0a74cb20f77449ddfe7b27b562f2958"),
            hex_literal::hex!("2eb1ff8dcea1d41045b1c4e72d0f94a25f011f0201a31ce10773d66347e66c11"),
            hex_literal::hex!("e2864f29f1de79267c2126b78dc90b8f815ca15826447b1746ffbbad9c06f250"),
        ],
    },
    WalletBinding {
        cid: b"CN477-CTZN2-905234875-2026",
        previous: hex_literal::hex!("00339746be531077a625d4cae0c9ed8a6d96822f1c1a1ab1d5230b1f3614a842"),
        accounts: [
            hex_literal::hex!("12985e6122c419b75639d4aa23fc29f5a1a33b5823d08a3037a5f1b2f0660914"),
            hex_literal::hex!("56d3911345a6d1ce659ec84af8195f8db8a1d80e2761b447008856207f65320a"),
            hex_literal::hex!("bca66dc15b326ca989b981fdf029d898457dbadc55bac41e98c9566cf268b16a"),
        ],
    },
    WalletBinding {
        cid: b"CN711-CTZN5-106388365-2026",
        previous: hex_literal::hex!("0ce3e7c321eae667130725a2ed824d793944dcf940755a65f6e1ce88a4c1a951"),
        accounts: [
            hex_literal::hex!("a87f8cf6774eeba29e70dee89f4101f9bf37ee3d32360e69133c6ae743fcb50c"),
            hex_literal::hex!("12c346157686a685a45e87542f57513cb188bbbb0e2ced8f3035b0655739eb39"),
            hex_literal::hex!("e61dc52e8dce321ec728aac580efc77693de2d0b08979228c5c88c5decc2bc5f"),
        ],
    },
    WalletBinding {
        cid: b"CN513-CTZN6-121990394-2026",
        previous: hex_literal::hex!("34b8ac7127c63ecc5023d68a5cee90383624a588a376def423ee0af888ba9664"),
        accounts: [
            hex_literal::hex!("ca71f05226f2437b004bd400a4f57bbc8bb7f19ea64a59500adef2494349b532"),
            hex_literal::hex!("9a431b454ce180df214753dc712715543411ae23bdd304a2f44271c6065cd814"),
            hex_literal::hex!("1cd90d329583ac0198de29a798a7b7a2eba34521a82595b93b2e5f8f10fc031f"),
        ],
    },
    WalletBinding {
        cid: b"CN752-CTZN7-143438907-2026",
        previous: hex_literal::hex!("2edb16bf528f3ff1495f1a78be229efe506538db8f122f1a676f59209711b763"),
        accounts: [
            hex_literal::hex!("8c34c9716ba0729e1fee66e8de99611689200943507b1692f3d617b4fff48245"),
            hex_literal::hex!("aa561f79578bf420b6c912a400d7fa15501f967325206f11498307930d21c60d"),
            hex_literal::hex!("72334d67150024ad88a803ac445d1d45ba01cb824e8b2d9debf3f41f48d0534c"),
        ],
    },
    WalletBinding {
        cid: b"CN868-CTZN7-886851403-2026",
        previous: hex_literal::hex!("6c5cd20ac500c37a7204d8137101259edfa84499ce1b05b5e9a6a6adc17d0403"),
        accounts: [
            hex_literal::hex!("b8b1124379b4334e9ea539a9bbeeb602a748760642cca1d08791ee31a462ad1d"),
            hex_literal::hex!("6cf011c4c1d400fee6e9002f9d32f7c18023860f2b055a2abb2fb2317fc91c3b"),
            hex_literal::hex!("246a4f25d981e05f0a64da93d247155a84b39b299eb0b947db90b21d49bf1924"),
        ],
    },
    WalletBinding {
        cid: b"CN847-CTZN1-100389040-2026",
        previous: hex_literal::hex!("36450c6c0a2bf7e8efade878819d9d64a8358123ec2dc6af00420e96a3734706"),
        accounts: [
            hex_literal::hex!("0ac047931b40f968c74a083a3debba1bdcf0219a09a17fda1d10b4f6f54d6d0a"),
            hex_literal::hex!("460afbd8bd4555e70e6e601f5c081a0280546d7af2d80b5603660c737455e203"),
            hex_literal::hex!("5e0aa2ecd78f441719be372277d3675247ef1254fffcebf054962efaeb6e8d24"),
        ],
    },
    WalletBinding {
        cid: b"CN207-CTZN5-737386949-2026",
        previous: hex_literal::hex!("ac1e28c5926304e9277e015b48b947c7f4fac939374f1e906849bfd89cd43d41"),
        accounts: [
            hex_literal::hex!("5a9e39a6ea5edb3e0aa56ce714b82ba38f5c3887adf37173880ff11a5f1ad728"),
            hex_literal::hex!("4869644869145dce0184de23b4bfc23631702972282ec37431db92b2a9ae8356"),
            hex_literal::hex!("e802fdf5da4d099a0b337688910b96a65c62c0d6dc1b3b729441b51c5d14bb46"),
        ],
    },
];

impl ReplaceCitizenWallets {
    fn migrate() -> Result<(), sp_runtime::DispatchError> {
        use alloc::{collections::BTreeSet, vec::Vec};
        use frame_support::ensure;
        use identity::{AccountIdByCid, BackupAccountsByCid, CidByAccountId, CidRecordStatus, CidRegistry};
        use sp_runtime::DispatchError;

        with_storage_layer(|| {
            let mut cids = BTreeSet::new();
            let mut new_wallets = BTreeSet::new();
            let mut replacements = Vec::with_capacity(WALLET_BINDINGS.len());

            // 预检全部目标，登记状态、主账户或副账户有变化就整批停止。
            for binding in &WALLET_BINDINGS {
                let cid = identity::CidNumberBound::try_from(binding.cid.to_vec())
                    .map_err(|_| DispatchError::Other("钱包升级清单的 CID 无效"))?;
                ensure!(cids.insert(cid.clone()), "钱包升级清单的 CID 重复");
                ensure!(
                    CidRegistry::<Runtime>::get(&cid).is_some_and(|record| {
                        record.status == CidRecordStatus::Active
                            && record.revoked_at.is_none()
                            && record.registrar_cid_number.as_slice() == identity::SELF_OCCUPY_REGISTRAR
                    }),
                    "钱包升级目标 CID 已发生变化"
                );
                let previous = AccountId::new(binding.previous);
                ensure!(
                    AccountIdByCid::<Runtime>::get(&cid).as_ref() == Some(&previous)
                        && CidByAccountId::<Runtime>::get(&previous).as_ref() == Some(&cid)
                        && !BackupAccountsByCid::<Runtime>::contains_key(&cid),
                    "钱包升级目标的原绑定已发生变化"
                );
                let accounts = binding.accounts.map(AccountId::new);
                for account in &accounts {
                    ensure!(
                        new_wallets.insert(account.clone())
                            && !CidByAccountId::<Runtime>::contains_key(account),
                        "钱包升级的新账户重复或已绑定"
                    );
                }

                replacements.push((cid, previous, accounts));
            }

            for (cid, previous, [main, first, second]) in replacements {
                CidByAccountId::<Runtime>::remove(&previous);
                AccountIdByCid::<Runtime>::insert(&cid, &main);
                BackupAccountsByCid::<Runtime>::insert(&cid, [first.clone(), second.clone()]);
                for account in [&main, &first, &second] {
                    crate::Identity::register_binding_account(&cid, account);
                }
                ensure!(
                    crate::Identity::binding_accounts(&cid) == Some([main, first, second])
                        && !CidByAccountId::<Runtime>::contains_key(&previous),
                    "钱包升级写入后校验失败"
                );
            }

            Ok(())
        })
    }
}

impl OnRuntimeUpgrade for ReplaceCitizenWallets {
    fn on_runtime_upgrade() -> Weight {
        use frame_support::traits::Get;

        let db = DbWeight::get();
        if crate::System::block_hash(0) != sp_core::H256::from(genesis::genesis::GENESIS_HASH) {
            return db.reads(1);
        }
        if WalletsReplaced::exists() {
            return db.reads(2);
        }

        let result = Self::migrate();
        if result.is_err() {
            sp_runtime::print("公民钱包升级校验失败，全部绑定原样保留");
        }
        WalletsReplaced::put(result.is_ok());

        let per_cid = db.reads_writes(13, 6)
            .saturating_add(Weight::from_parts(50_000_000, 48_000))
            .saturating_add(crate::ethereum::EvmAccountMapping::get().saturating_mul(3));
        db.reads_writes(2, 1)
            .saturating_add(per_cid.saturating_mul(WALLET_BINDINGS.len() as u64))
    }
}



/// 钱包迁移完成后，按已确认的调试清单补齐 1–18 号的竞选身份。
pub struct InstallCandidateIdentities;

pub(crate) struct CandidateMigration;
impl StorageInstance for CandidateMigration {
    fn pallet_prefix() -> &'static str {
        "RuntimeMigrations"
    }
    const STORAGE_PREFIX: &'static str = "CandidatesInstalled";
}
pub(crate) type CandidatesInstalled = StorageValue<CandidateMigration, bool>;

fn migrated_candidate_cids() -> impl Iterator<Item = &'static [u8]> {
    WALLET_BINDINGS.iter().map(|item| item.cid)
        .chain(core::iter::once(appointments::REMAINING[0]))
}

impl InstallCandidateIdentities {
    fn migrate() -> Result<(), sp_runtime::DispatchError> {
        use frame_support::ensure;
        use genesis::cid::country::country_zf::FEDERAL_REGISTRY_CID;
        use identity::CitizenSex::{Female, Male};
        use identity::{
            CandidateIdentityPayload, CitizenSex, CitizenStatus, VotingIdentityPayload,
        };
        use sp_runtime::DispatchError;

        struct CandidateProfile {
            family_name: &'static str,
            given_name: &'static str,
            citizen_sex: CitizenSex,
            birth_date: u32,
            province: &'static [u8; 2],
            birth_city: &'static [u8; 3],
        }

        // 顺序与钱包迁移的 1–17 号及任职名册的 18 号一致，19 号已有竞选身份。
        const PROFILES: [CandidateProfile; WALLET_BINDINGS.len() + 1] = [
            CandidateProfile {
                family_name: "陈",
                given_name: "近南",
                citizen_sex: Male,
                birth_date: 1972_08_14,
                province: b"HB",
                birth_city: b"001",
            },
            CandidateProfile {
                family_name: "陈",
                given_name: "瑾岚",
                citizen_sex: Female,
                birth_date: 1990_03_25,
                province: b"GD",
                birth_city: b"002",
            },
            CandidateProfile {
                family_name: "风",
                given_name: "青杨",
                citizen_sex: Male,
                birth_date: 1975_06_17,
                province: b"GX",
                birth_city: b"003",
            },
            CandidateProfile {
                family_name: "令狐",
                given_name: "冲",
                citizen_sex: Male,
                birth_date: 1988_09_09,
                province: b"GZ",
                birth_city: b"004",
            },
            CandidateProfile {
                family_name: "张",
                given_name: "无忌",
                citizen_sex: Male,
                birth_date: 1996_04_22,
                province: b"CQ",
                birth_city: b"005",
            },
            CandidateProfile {
                family_name: "张",
                given_name: "敏",
                citizen_sex: Female,
                birth_date: 1991_10_16,
                province: b"XJ",
                birth_city: b"006",
            },
            CandidateProfile {
                family_name: "张",
                given_name: "三丰",
                citizen_sex: Male,
                birth_date: 1968_03_06,
                province: b"HB",
                birth_city: b"007",
            },
            CandidateProfile {
                family_name: "段",
                given_name: "誉",
                citizen_sex: Male,
                birth_date: 1995_12_04,
                province: b"LJ",
                birth_city: b"008",
            },
            CandidateProfile {
                family_name: "张",
                given_name: "锦",
                citizen_sex: Female,
                birth_date: 1987_12_05,
                province: b"HE",
                birth_city: b"009",
            },
            CandidateProfile {
                family_name: "慕容",
                given_name: "雪",
                citizen_sex: Female,
                birth_date: 1997_03_12,
                province: b"SX",
                birth_city: b"010",
            },
            CandidateProfile {
                family_name: "林",
                given_name: "黛玉",
                citizen_sex: Female,
                birth_date: 1998_09_21,
                province: b"HN",
                birth_city: b"011",
            },
            CandidateProfile {
                family_name: "陈",
                given_name: "瑾瑜",
                citizen_sex: Female,
                birth_date: 1994_05_07,
                province: b"SC",
                birth_city: b"012",
            },
            CandidateProfile {
                family_name: "戴",
                given_name: "颜澜",
                citizen_sex: Female,
                birth_date: 1992_12_15,
                province: b"ZJ",
                birth_city: b"013",
            },
            CandidateProfile {
                family_name: "乔",
                given_name: "峰",
                citizen_sex: Male,
                birth_date: 1984_06_28,
                province: b"YN",
                birth_city: b"014",
            },
            CandidateProfile {
                family_name: "白",
                given_name: "映月",
                citizen_sex: Female,
                birth_date: 1993_09_03,
                province: b"HE",
                birth_city: b"015",
            },
            CandidateProfile {
                family_name: "王",
                given_name: "培燕",
                citizen_sex: Female,
                birth_date: 1986_05_24,
                province: b"HE",
                birth_city: b"016",
            },
            CandidateProfile {
                family_name: "林",
                given_name: "枫",
                citizen_sex: Male,
                birth_date: 1990_02_11,
                province: b"GZ",
                birth_city: b"017",
            },
            CandidateProfile {
                family_name: "何",
                given_name: "清风",
                citizen_sex: Male,
                birth_date: 1982_05_19,
                province: b"GZ",
                birth_city: b"018",
            },
        ];
        const VALID_FROM: u32 = 2026_01_01;
        const VALID_UNTIL: u32 = 2035_12_31;

        ensure!(
            WalletsReplaced::get() == Some(true),
            "竞选身份迁移须先完成钱包迁移"
        );
        ensure!(
            (VALID_FROM..=VALID_UNTIL).contains(&crate::Identity::current_date_int()),
            "竞选身份迁移护照未在有效期内"
        );
        // Executive 在初始化新块高度前执行升级，身份记录须标记本次升级生效的块。
        let updated_at = crate::System::block_number()
            .checked_add(1)
            .ok_or(DispatchError::Other("竞选身份迁移区块高度溢出"))?;
        let registrar =
            identity::CidNumberBound::try_from(FEDERAL_REGISTRY_CID.as_bytes().to_vec())
                .map_err(|_| DispatchError::Other("竞选身份迁移注册局 CID 无效"))?;
        let area = |code: &[u8]| {
            identity::AreaCodeBound::try_from(code.to_vec())
                .map_err(|_| DispatchError::Other("竞选身份迁移行政区代码超出长度限制"))
        };
        let local_code = area(b"001")?;

        with_storage_layer(|| {
            for (number, profile) in migrated_candidate_cids().zip(PROFILES) {
                let cid_number = identity::CidNumberBound::try_from(number.to_vec())
                    .map_err(|_| DispatchError::Other("竞选身份迁移 CID 无效"))?;
                let account_id = crate::Identity::person_account(&cid_number)
                    .ok_or(DispatchError::Other("竞选身份迁移主账户无效"))?;
                let province = area(profile.province)?;
                let payload = CandidateIdentityPayload {
                    voting: VotingIdentityPayload {
                        cid_number,
                        account_id,
                        passport_valid_from: VALID_FROM,
                        passport_valid_until: VALID_UNTIL,
                        citizen_status: CitizenStatus::Normal,
                        residence_province_code: province.clone(),
                        residence_city_code: local_code.clone(),
                        residence_town_code: local_code.clone(),
                    },
                    birth_province_code: province,
                    birth_city_code: area(profile.birth_city)?,
                    birth_town_code: local_code.clone(),
                    family_name: identity::FamilyName::try_from(
                        profile.family_name.as_bytes().to_vec(),
                    )
                    .map_err(|_| DispatchError::Other("竞选身份迁移姓超出长度限制"))?,
                    given_name: identity::GivenName::try_from(
                        profile.given_name.as_bytes().to_vec(),
                    )
                    .map_err(|_| DispatchError::Other("竞选身份迁移名超出长度限制"))?,
                    citizen_sex: profile.citizen_sex,
                    birth_date: profile.birth_date,
                };
                crate::Identity::migrate_candidate_identity(&registrar, &payload, updated_at)?;
            }
            Ok(())
        })
    }
}

impl OnRuntimeUpgrade for InstallCandidateIdentities {
    fn on_runtime_upgrade() -> Weight {
        let db = DbWeight::get();
        if crate::System::block_hash(0) != sp_core::H256::from(genesis::genesis::GENESIS_HASH) {
            return db.reads(1);
        }
        if CandidatesInstalled::exists() {
            return db.reads(2);
        }

        let result = Self::migrate();
        if result.is_err() {
            sp_runtime::print("竞选身份迁移校验失败，整批身份原样保留");
        }
        CandidatesInstalled::put(result.is_ok());

        let per_cid = db
            .reads_writes(24, 12)
            .saturating_add(Weight::from_parts(100_000_000, 64_000));
        db.reads_writes(5, 1)
            .saturating_add(per_cid.saturating_mul((WALLET_BINDINGS.len() + 1) as u64))
    }
}

/// 仅复核席位人口索引。旧身份和资格记录继续由原迁移及登记入口管理。
pub struct ReviewMigratedSeatResidences;

pub(crate) struct SeatResidenceMigration;
impl StorageInstance for SeatResidenceMigration {
    fn pallet_prefix() -> &'static str {
        "RuntimeMigrations"
    }
    const STORAGE_PREFIX: &'static str = "SeatResidencesReviewed";
}
type SeatResidencesReviewed = StorageValue<SeatResidenceMigration, bool>;

impl OnRuntimeUpgrade for ReviewMigratedSeatResidences {
    fn on_runtime_upgrade() -> Weight {
        let db = DbWeight::get();
        if SeatResidencesReviewed::exists() || CandidatesInstalled::get() != Some(true) {
            return db.reads(2);
        }

        for number in migrated_candidate_cids() {
            let cid = identity::CidNumberBound::truncate_from(number.to_vec());
            crate::Identity::review_migrated_seat_residence(&cid);
        }
        SeatResidencesReviewed::put(true);
        let per_cid = db.reads_writes(5, 2)
            .saturating_add(Weight::from_parts(30_000_000, 16_384));
        db.reads_writes(2, 1)
            .saturating_add(per_cid.saturating_mul((WALLET_BINDINGS.len() + 1) as u64))
    }
}

/// 在获准的升级中一次写入六家机构的完整任职名册。
pub struct InstallAppointments;

pub(crate) struct AppointmentMigration;
impl StorageInstance for AppointmentMigration {
    fn pallet_prefix() -> &'static str { "RuntimeMigrations" }
    const STORAGE_PREFIX: &'static str = "AppointmentsInstalled";
}
pub(crate) type AppointmentsInstalled = StorageValue<AppointmentMigration, bool>;

pub(crate) mod appointments {
    use super::*;
    use alloc::{collections::BTreeSet, vec::Vec};
    use entitybase::{
        appointments::SystemAppointment,
        roles::*,
        InstitutionAssignmentSource, InstitutionAssignmentStatus, InstitutionLegalRepresentativeChange,
        InstitutionRole, InstitutionRoleStatus,
    };
    use frame_support::ensure;
    use genesis::cid::country::{
        country_cb::COUNTRY_CB,
        country_sf::COUNTRY_SF,
        country_zf::{COUNTRY_ZF, FEDERAL_REGISTRY_CID},
    };
    use publicentity::roles::{InstitutionRoleOf, RoleAssignmentsOf, RoleCodeOf};
    use sp_runtime::DispatchError;

    pub(crate) type Members = (&'static [u8], &'static [u8]);

    const ALL: &[u8] = &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19];
    const COMMON: &[Members] = &[
        (ROLE_CODE_LEGAL_REPRESENTATIVE, &[19]),
        (ROLE_CODE_SYSTEM_ADMINISTRATOR, &[19, 18, 17]),
        (ROLE_CODE_ACCOUNT_ADMINISTRATOR, &[19, 18, 17]),
    ];

    // 序号 1–17 沿用上面的钱包迁移清单。18、19 的一主两副保持原有绑定。
    pub(crate) const REMAINING: [&[u8]; 2] = [
        b"CN583-CTZN2-763721825-2026", b"CN220-CTZN2-198805200-2026",
    ];

    pub(crate) struct Plan {
        pub cid: &'static str,
        pub private: bool,
        pub roles: &'static [Members],
    }

    pub(crate) const PLANS: &[Plan] = &[
        Plan { cid: COUNTRY_CB[0].cid_number, private: false, roles: &[
            (ROLE_CODE_CHAIR, &[19]),
            (ROLE_CODE_VICE_CHAIR, &[18]),
            (ROLE_CODE_COMMITTEE_MEMBER, ALL),
        ] },
        Plan { cid: COUNTRY_SF[0].cid_number, private: false, roles: &[
            (ROLE_CODE_JUDICIAL_YUAN_PRESIDENT, &[19]),
            (ROLE_CODE_DEPUTY_JUDICIAL_YUAN_PRESIDENT, &[19]),
            (ROLE_CODE_CHIEF_JUSTICE, &[19]),
            (ROLE_CODE_DEPUTY_CHIEF_JUSTICE, &[19, 18]),
            (ROLE_CODE_JUSTICE, &[19, 18, 17, 7, 8]),
            (ROLE_CODE_CONSTITUTION_GUARD, &[19, 18, 17, 1, 2, 3, 4]),
        ] },
        Plan { cid: COUNTRY_ZF[0].cid_number, private: false, roles: &[
            (ROLE_CODE_PRESIDENT, &[19]),
            (ROLE_CODE_VICE_PRESIDENT, &[9]),
        ] },
        Plan { cid: FEDERAL_REGISTRY_CID, private: false, roles: &[
            (ROLE_CODE_BUREAU_DIRECTOR, &[19]),
            (ROLE_CODE_FEDERAL_REGISTRY_COMMISSIONER, ALL),
        ] },
        Plan { cid: COUNTRY_ZF[1].cid_number, private: false, roles: &[
            (ROLE_CODE_BUREAU_DIRECTOR, &[19]),
        ] },
        Plan { cid: genesis::genesis::CITIZENCHAIN_FOUNDATION.cid_number, private: true, roles: &[
            (ROLE_CODE_GENESIS_PRODUCT_MANAGER, &[19]),
            (ROLE_CODE_GENESIS_PROGRAMMER, &[19]),
        ] },
    ];

    fn cid(raw: &[u8]) -> Result<Cid, DispatchError> {
        Cid::try_from(raw.to_vec()).map_err(|_| "任职迁移 CID 无效".into())
    }

    struct RoleUpdate {
        key: RoleCodeOf,
        new_role: Option<(RoleSpec, InstitutionRoleOf<Runtime>)>,
        assignments: RoleAssignmentsOf<Runtime>,
        changed: bool,
    }

    fn prepare(plan: &Plan, org: &Cid, people: &[Cid]) -> Result<Vec<RoleUpdate>, DispatchError> {
        let roles = if plan.private {
            privateentity::InstitutionRoles::<Runtime>::iter_prefix(org).collect::<Vec<_>>()
        } else {
            publicentity::InstitutionRoles::<Runtime>::iter_prefix(org).collect::<Vec<_>>()
        };
        let previous = if plan.private {
            privateentity::InstitutionRoleAssignments::<Runtime>::iter_prefix(org).collect::<Vec<_>>()
        } else {
            publicentity::InstitutionRoleAssignments::<Runtime>::iter_prefix(org).collect::<Vec<_>>()
        };
        let planned = || COMMON.iter().chain(plan.roles);
        ensure!(previous.iter().all(|(key, rows)| {
            rows.is_empty() || planned().any(|(role, _)| *role == key.as_slice())
        }), "存在最终清单未覆盖的在册岗位");

        planned().map(|(role, numbers)| {
            let key = RoleCodeOf::try_from(role.to_vec())
                .map_err(|_| DispatchError::Other("任职迁移岗位代码无效"))?;
            let spec = for_institution(org.as_slice())
                .find(|spec| spec.role_code.as_bytes() == *role)
                .ok_or(DispatchError::Other("岗位不存在于机构目录"))?;
            let targets = numbers.iter().map(|number| {
                let offset = number.checked_sub(1).ok_or(DispatchError::Other("任职序号无效"))?;
                people.get(usize::from(offset)).cloned().ok_or(DispatchError::Other("任职序号越界"))
            }).collect::<Result<BTreeSet<_>, DispatchError>>()?;
            ensure!(targets.len() == numbers.len() && valid_assignment_count(spec.seats, targets.len()),
                "任职名单重复或超出法定席位");

            let role_definition = if *role == ROLE_CODE_SYSTEM_ADMINISTRATOR {
                if plan.private { crate::PrivateEntity::system_administrator(org) }
                else { crate::PublicEntity::system_administrator(org) }
            } else {
                roles.iter().find(|(existing, _)| *existing == key).map(|(_, value)| value.clone())
            };
            let (definition, new_role) = match role_definition {
                Some(definition) => (definition, None),
                None => {
                    let max = <Runtime as publicentity::Config>::MaxRoleEntries::get();
                    let definition = InstitutionRole {
                        cid_number: org.clone(),
                        role_code: key.clone(),
                        role_name: Name::try_from(spec.role_name.as_bytes().to_vec())
                            .map_err(|_| DispatchError::Other("岗位名称超出长度限制"))?,
                        term_required: false,
                        role_status: InstitutionRoleStatus::Active,
                        seats: capacity(&spec, max),
                    };
                    (definition.clone(), Some((*spec, definition)))
                },
            };
            ensure!(definition.cid_number == *org && definition.role_code == key
                && definition.role_status == InstitutionRoleStatus::Active
                && targets.len() <= definition.seats as usize, "链上岗位状态或席位与清单不符");

            let old = previous.iter().find(|(code, _)| *code == key)
                .map(|(_, rows)| rows.clone()).unwrap_or_default();
            let mut assignments = RoleAssignmentsOf::<Runtime>::default();
            let mut included = BTreeSet::new();
            for row in &old {
                if row.assignment_status != InstitutionAssignmentStatus::Active || !people.contains(&row.person_cid) {
                    continue;
                }
                ensure!(row.cid_number == *org && row.role_code == key && targets.contains(&row.person_cid)
                    && included.insert(row.person_cid.clone()), "名单内现任岗位与核准清单冲突");
                assignments.try_push(row.clone()).map_err(|_| DispatchError::Other("保留任职超出容量"))?;
            }
            let reference = entitybase::institution_governance::registration_reference(
                b"runtime-appointments", &(genesis::genesis::GENESIS_HASH, org, &key, numbers),
            );
            for person in targets.difference(&included) {
                let mut row = if plan.private {
                    crate::PrivateEntity::appointment_record(&definition, person.to_vec(), 0, 0, reference)?
                } else {
                    crate::PublicEntity::appointment_record(&definition, person.to_vec(), 0, 0, reference)?
                };
                row.assignment_source = InstitutionAssignmentSource::InstitutionGovernance;
                assignments.try_push(row).map_err(|_| DispatchError::Other("拟任名单超出容量"))?;
            }
            let changed = assignments != old;
            Ok(RoleUpdate { key, new_role, assignments, changed })
        }).collect()
    }

    pub(super) fn migrate() -> Result<(), DispatchError> {
        ensure!(WalletsReplaced::get() == Some(true), "任职迁移须先完成核准的存量钱包迁移");
        ensure!(CandidatesInstalled::get() == Some(true), "任职迁移须先完成竞选身份迁移");
        let people = WALLET_BINDINGS.iter().map(|item| item.cid).chain(REMAINING)
            .map(cid).collect::<Result<Vec<_>, _>>()?;
        ensure!(people.len() == 19 && people.iter().collect::<BTreeSet<_>>().len() == people.len(),
            "任职人员清单重复或数量不符");
        for person in &people {
            ensure!(crate::Identity::person_account(person).is_some()
                && crate::Identity::binding_accounts(person).is_some()
                && crate::Identity::has_registered_candidate(person),
                "任职人员尚未具备有效的三账户绑定及竞选身份");
        }
        let representative = &people[18];
        let name = identity::CandidateIdentityByCid::<Runtime>::get(representative)
            .ok_or(DispatchError::Other("法定代表人缺少链上竞选姓名"))?;
        ensure!(entitybase::valid_legal_representative_name(&name.family_name)
            && entitybase::valid_legal_representative_name(&name.given_name), "法定代表人链上姓名无效");
        let actor = crate::Identity::person_account(representative)
            .ok_or(DispatchError::Other("任职迁移法定代表人钱包无效"))?;
        let mut institutions = Vec::with_capacity(PLANS.len());
        for plan in PLANS {
            let org = cid(plan.cid.as_bytes())?;
            let public = publicentity::Institutions::<Runtime>::get(&org);
            let private = privateentity::Institutions::<Runtime>::get(&org);
            ensure!((public.is_some(), private.is_some()) == (!plan.private, plan.private),
                "任职目标机构归属与清单不符");
            let institution = public.or(private).ok_or(DispatchError::Other("任职目标机构不存在"))?;
            let updates = prepare(plan, &org, &people)?;
            let lr = updates.first().ok_or(DispatchError::Other("任职清单缺少法代"))?;
            ensure!(institution.legal_representative.as_ref()
                .is_some_and(|current| current.person_cid == *representative) != lr.changed,
                "法定代表人资料和任职名册不一致");
            institutions.push((plan.private, org, updates));
        }

        with_storage_layer(|| {
            for (private, org, updates) in institutions {
                let lr_changed = updates.first().is_some_and(|update| update.changed);
                let changed = updates.iter().any(|update| update.changed);
                for update in updates {
                    if let Some((spec, role)) = update.new_role {
                        if update.key.as_slice() == ROLE_CODE_ACCOUNT_ADMINISTRATOR {
                            // 与既有账户管理员任免相同，只写岗位并标记已使用代码。
                            if private {
                                privateentity::InstitutionRoles::<Runtime>::insert(&org, &update.key, role);
                                privateentity::UsedRoleCodes::<Runtime>::insert(&org, &update.key, true);
                            } else {
                                publicentity::InstitutionRoles::<Runtime>::insert(&org, &update.key, role);
                                publicentity::UsedRoleCodes::<Runtime>::insert(&org, &update.key, true);
                            }
                        } else {
                            ensure!(!private && update.key.as_slice() != ROLE_CODE_SYSTEM_ADMINISTRATOR,
                                "不能创建超出升级清单的岗位");
                            crate::PublicEntity::store_vacant_genesis_role(&org, spec)?;
                        }
                    }
                    if !update.changed { continue; }
                    if update.key.as_slice() == ROLE_CODE_LEGAL_REPRESENTATIVE {
                        // 法代镜像和任职索引由既有任免接口一起写入。
                        let change = SystemAppointment::Representative(InstitutionLegalRepresentativeChange::Set {
                            family_name: name.family_name.to_vec(),
                            given_name: name.given_name.to_vec(),
                            person_cid: representative.to_vec(),
                        });
                        if private { crate::PrivateEntity::apply_system_appointment(actor.clone(), org.clone(), change)?; }
                        else { crate::PublicEntity::apply_system_appointment(actor.clone(), org.clone(), change)?; }
                    } else if private {
                        crate::PrivateEntity::put_role_assignments(&org, &update.key, update.assignments);
                    } else {
                        crate::PublicEntity::put_role_assignments(&org, &update.key, update.assignments);
                    }
                }
                if changed && !lr_changed {
                    // 使按旧名册准备的未决任免失效。
                    let advance = |revision: &mut u64| -> Result<(), DispatchError> {
                        *revision = revision.checked_add(1).ok_or(DispatchError::Other("任免修订号已用尽"))?;
                        Ok(())
                    };
                    if private { privateentity::AppointmentRevision::<Runtime>::try_mutate(&org, advance)?; }
                    else { publicentity::AppointmentRevision::<Runtime>::try_mutate(&org, advance)?; }
                }
            }
            Ok(())
        })
    }
}

impl OnRuntimeUpgrade for InstallAppointments {
    fn on_runtime_upgrade() -> Weight {
        let db = DbWeight::get();
        if crate::System::block_hash(0) != sp_core::H256::from(genesis::genesis::GENESIS_HASH) {
            return db.reads(1);
        }
        if AppointmentsInstalled::exists() { return db.reads(2); }

        let result = appointments::migrate();
        if result.is_err() {
            sp_runtime::print("六家机构任职迁移校验失败，整批任职原样保留");
        }
        AppointmentsInstalled::put(result.is_ok());

        // 为六家现有岗位的核验、任职正反索引及岗位目录写入预留升级权重。
        db.reads_writes(1_200, 400).saturating_add(Weight::from_parts(60_000_000_000, 9 * 1024 * 1024))
    }
}

/// 本轮用户指定的两个矿工钱包之间一次性划转；不读取或保存钱包私钥。
pub struct TransferMinerFunds;
struct MinerFunds;
impl StorageInstance for MinerFunds {
    fn pallet_prefix() -> &'static str { "RuntimeMigrations" }
    const STORAGE_PREFIX: &'static str = "MinerFundsTransferred";
}
type MinerFundsTransferred = StorageValue<MinerFunds, bool>;
impl TransferMinerFunds {
    pub(crate) fn accounts() -> (AccountId, AccountId) {
        (
            AccountId::new(hex_literal::hex!("faa834601ddf8761e2568a3eb0e0ad7c850b9aba15f30294204db0249f8a858c")),
            AccountId::new(hex_literal::hex!("2a6ae7dd6faffff19c24a46abb141fec6c06bc60a548efc8152e1128c76bde65")),
        )
    }
    pub(crate) fn migrate() -> Result<u128, sp_runtime::DispatchError> {
        use frame_support::traits::{Currency, ExistenceRequirement};
        with_storage_layer(|| {
            if MinerFundsTransferred::get() == Some(true) { return Ok(0); }
            frame_support::ensure!(crate::System::block_hash(0) == sp_core::H256::from(genesis::genesis::GENESIS_HASH), "矿工划转只允许指定创世链");
            let (from, to) = Self::accounts();
            let data = crate::System::account(&from).data;
            // 不解除冻结或保留，不把他人账户和后续新增收款纳入重复划转。
            frame_support::ensure!(data.reserved == 0 && data.frozen == 0, "矿工钱包存在保留或冻结资金");
            let issuance = crate::Balances::total_issuance();
            let amount = data.free;
            if amount != 0 {
                <crate::Balances as Currency<AccountId>>::transfer(&from, &to, amount, ExistenceRequirement::AllowDeath)?;
            }
            frame_support::ensure!(crate::Balances::free_balance(&from) == 0, "矿工来源余额未清空");
            frame_support::ensure!(crate::Balances::total_issuance() == issuance, "矿工划转不得改变总发行量");
            MinerFundsTransferred::put(true);
            Ok(amount)
        })
    }
}
impl OnRuntimeUpgrade for TransferMinerFunds {
    fn on_runtime_upgrade() -> Weight {
        // 其它创世链不适用本次定向操作，也不得写入完成标记。
        if crate::System::block_hash(0) != sp_core::H256::from(genesis::genesis::GENESIS_HASH) { return DbWeight::get().reads(1); }
        Self::migrate().expect("指定矿工钱包资金必须原子划转，禁止解除冻结或保留限制");
        DbWeight::get().reads_writes(8, 6).saturating_add(Weight::from_parts(100_000_000, 8_192))
    }
}
