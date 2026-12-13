//! Runtime 升级处理及归档节点的历史存储校验。

use codec::{Decode, Encode, MaxEncodedLen};
use frame_support::{
    dispatch::DispatchClass,
    storage::types::StorageValue,
    traits::{OnRuntimeUpgrade, PostInherents, StorageInstance},
    weights::{Weight, WeightMeter},
};
use primitives::{
    account_derive::{AccountKind, RESERVED_NAME_PAY},
    core_const::CC58_FORMAT,
};

use crate::{AccountId, Runtime, System};

const OLD_NAME: &[u8] = "费用账户".as_bytes();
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

type RenameState = StorageValue<RenameStateKey, State>;

#[derive(Clone, Copy, Encode, Decode, MaxEncodedLen)]
enum Entity {
    Public,
    Private,
}

#[derive(Encode, Decode, MaxEncodedLen)]
struct Cursor {
    entity: Entity,
    last: Option<Cid>,
}

impl Cursor {
    fn start() -> Self {
        Self { entity: Entity::Public, last: None }
    }

    fn next(&mut self) -> Option<(Entity, Cid)> {
        // 遍历机构键，避免更名时插入或删除的账户键干扰顺序。
        let cid = match (self.entity, &self.last) {
            (Entity::Public, None) => publicentity::Institutions::<Runtime>::iter_keys().next(),
            (Entity::Private, None) => privateentity::Institutions::<Runtime>::iter_keys().next(),
            (Entity::Public, Some(last)) => {
                publicentity::Institutions::<Runtime>::iter_keys_from_key(last).next()
            }
            (Entity::Private, Some(last)) => {
                privateentity::Institutions::<Runtime>::iter_keys_from_key(last).next()
            }
        };
        if let Some(cid) = cid {
            self.last = Some(cid.clone());
            return Some((self.entity, cid));
        }
        if matches!(self.entity, Entity::Public) {
            self.entity = Entity::Private;
            self.last = None;
            return self.next();
        }
        None
    }
}

#[derive(Encode, Decode, MaxEncodedLen)]
enum State {
    Checking { cursor: Cursor, found: bool },
    Applying(Cursor),
    Complete,
    Rejected,
    Halted,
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
    fn check(self, cid: &Cid, names: &Names) -> Result<Option<Account>, &'static str> {
        use {privateentity as private, publicentity as public};

        let account = match self {
            Self::Public => public::InstitutionAccounts::<Runtime>::get(cid, &names.old),
            Self::Private => private::InstitutionAccounts::<Runtime>::get(cid, &names.old),
        };
        let Some(account) = account else { return Ok(None) };
        let address = AccountId::new(AccountKind::InstitutionPay { cid_number: cid }.derive(CC58_FORMAT));
        if account.account_id != address {
            let named = AccountId::new(AccountKind::InstitutionNamed {
                cid_number: cid,
                account_name: &names.old,
            }.derive(CC58_FORMAT));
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
        if RenameState::exists() {
            return DbWeight::get().reads(1);
        }
        RenameState::put(State::Checking { cursor: Cursor::start(), found: false });
        DbWeight::get().reads_writes(1, 1)
    }
}

impl RenameInstitutionPayAccounts {
    pub(crate) fn step_with_budget(budget: Weight) -> Weight {
        let mut meter = WeightMeter::with_limit(budget);
        let read_state = DbWeight::get().reads(1).saturating_add(Weight::from_parts(0, 2_048));
        if meter.try_consume(read_state).is_err() {
            return meter.consumed();
        }
        let Some(mut state @ (State::Checking { .. } | State::Applying(_))) = RenameState::get()
        else {
            return meter.consumed();
        };
        if meter.try_consume(DbWeight::get().writes(1)).is_err() {
            return meter.consumed();
        }
        let names = Names::new();
        // 覆盖前缀末尾向下一命名空间推进、双向查重及同址写入的最坏路径。
        let entry = DbWeight::get().reads_writes(6, 3).saturating_add(Weight::from_parts(20_000_000, 16_384));
        while meter.try_consume(entry).is_ok() {
            match state {
                State::Checking { ref mut cursor, ref mut found } => {
                    let Some((entity, cid)) = cursor.next() else {
                        state = if *found { State::Applying(Cursor::start()) } else { State::Complete };
                        break;
                    };
                    match entity.check(&cid, &names) {
                        Ok(Some(_)) => *found = true,
                        Ok(None) => (),
                        Err(reason) => {
                            sp_runtime::print(reason);
                            state = State::Rejected;
                            break;
                        }
                    }
                }
                State::Applying(ref mut cursor) => {
                    let Some((entity, cid)) = cursor.next() else {
                        state = State::Complete;
                        break;
                    };
                    match entity.check(&cid, &names) {
                        Ok(Some(account)) => entity.rename(&cid, &names, account),
                        Ok(None) => (),
                        Err(reason) => {
                            sp_runtime::print(reason);
                            state = State::Halted;
                            break;
                        }
                    }
                }
                _ => return meter.consumed(),
            }
        }
        RenameState::put(state);
        meter.consumed()
    }
}

impl PostInherents for RenameInstitutionPayAccounts {
    fn post_inherents() {
        // 随正常非空块推进，保留本链的用户交易要求。
        let max = crate::configs::RuntimeBlockWeights::get().max_block;
        let used = Self::step_with_budget(Weight::from_parts(max.ref_time() / 4, max.proof_size() / 4));
        System::register_extra_weight_unchecked(used, DispatchClass::Mandatory);
    }
}

#[cfg(feature = "std")]
pub(crate) mod history {
    //! 供归档节点从创世同步时只读核验历史存储布局。 / Read-only historical storage validation for archive nodes syncing from genesis.

    use alloc::vec::Vec;
    use codec::{Decode, DecodeAll, Encode};
    use frame_support::{
        traits::{ConstU32, PalletInfoAccess, StorageVersion},
        BoundedVec,
    };
    use primitives::{
        cid::{code::InstitutionCode, number::parse_cid_number_parts_bytes},
        governance_skeleton::fixed_role_seats_by_identity,
        institution_constraints::{member_composition_by_identity, ROLE_CODE_LEGAL_REPRESENTATIVE},
    };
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
    type SourceRef = publicentity::institution::role::AssignmentSourceRefOf;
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
                        <crate::GrandpaKey as PalletInfoAccess>::name().as_bytes(),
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
                    let version =
                        read(&prefix(names(public).1, b":__STORAGE_VERSION__:")).ok_or_else(invalid)?;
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
            (MigrationState::Complete, _) | (MigrationState::Running, MigrationState::NotStarted) => {
                return Err(invalid())
            }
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
                frame_support::ensure!(counts.iter().zip(a.counts).all(|(b, a)| *b >= a), invalid());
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
            legal_representative: legal_representative.map(|person| entitybase::LegalRepresentative {
                    family_name: person.family_name.into_inner(),
                    given_name: person.given_name.into_inner(),
                    person_cid: person.person_cid.into_inner(),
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
        let TypeDef::Composite(institution) = &types.resolve(value_type).ok_or_else(invalid)?.type_def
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
        let legacy_layout = names.len() == 6 && (names[..2] == [Some("full_name"), Some("short_name")]
                || names[..2] == [Some("cid_full_name"), Some("cid_short_name")])
            && names[2..] == [Some("town_code"),
            Some("legal_representative"), Some("institution_code"), Some("created_at"),
                ];
        let current_layout = names == [Some("full_name"), Some("short_name"), Some("full_name_zh"),
            Some("short_name_zh"), Some("full_name_en"), Some("short_name_en"), Some("town_code"),
            Some("legal_representative"), Some("institution_code"), Some("created_at"),
            ];
        frame_support::ensure!(legacy_layout || current_layout, invalid());
        for field in &institution.fields[..if legacy_layout { 3 } else { 7 }] {
            let mut definition = &types.resolve(field.ty.id).ok_or_else(invalid)?.type_def;
            // FRAME的BoundedVec在metadata中是单字段包装，SCALE字节仍是Vec<u8>。
            if let TypeDef::Composite(wrapper) = definition {
                frame_support::ensure!(wrapper.fields.len() == 1 && wrapper.fields[0].name.is_none(), invalid());
                definition = &types.resolve(wrapper.fields[0].ty.id).ok_or_else(invalid)?.type_def;
            }
            let TypeDef::Sequence(bytes) = definition else { return Err(invalid()); };
            frame_support::ensure!(matches!(types.resolve(bytes.type_param.id).ok_or_else(invalid)?.type_def,
                TypeDef::Primitive(scale_info::TypeDefPrimitive::U8)), invalid());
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
            renamed!("OffchainTransaction", crate::Offchain),
            renamed!("LegislationYuan", crate::Legislation),
            renamed!("CitizenElection", crate::Election),
            renamed!("AddressRegistry", crate::Address),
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
        use primitives::cid::country::{citizenchain, country_zf};
        if !public {
            return cid == citizenchain::CITIZENCHAIN_FOUNDATION.cid_number.as_bytes()
                && citizenchain::fixed_role(role).is_some();
        }
        country_zf::COUNTRY_ZF.iter().any(|institution| {
            institution_code_from_bytes(institution.cid_number.as_bytes())
                == Some(primitives::cid::code::FSC)
                && institution.cid_number.as_bytes() == cid
                && country_zf::FSC_FIXED_ROLES.contains(&role)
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
        if code == primitives::cid::code::FSC && founder_role(true, cid, role) {
            return 1;
        }
        if cid.as_slice()
            == primitives::cid::country::citizenchain::CITIZENCHAIN_FOUNDATION
                .cid_number
                .as_bytes()
        {
            if let Some(spec) = primitives::cid::country::citizenchain::fixed_role(role.as_slice()) {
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
