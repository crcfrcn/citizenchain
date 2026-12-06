//! 原链机构存储迁移。旧编码仅在本模块解码，正常交易只消费新布局。 / Storage migration of the original chain mechanism. The old code is only decoded in this module, and normal transactions only consume the new layout.

use alloc::{collections::BTreeMap, vec::Vec};
use codec::{Decode, DecodeAll, Encode};
use frame_support::migrations::MultiStepMigrator;
use frame_support::{
    storage::{unhashed, with_transaction, TransactionOutcome},
    traits::{ConstU32, Get, OnRuntimeUpgrade, PalletInfoAccess, StorageVersion},
    weights::{constants::RocksDbWeight, Weight},
    BoundedVec,
};
use primitives::{
    account_derive::{RESERVED_NAME_FEE, RESERVED_NAME_MAIN},
    cid::{code::InstitutionCode, number::parse_cid_number_parts_bytes},
    governance_skeleton::fixed_role_seats_by_identity,
    institution_constraints::{
        member_composition_by_identity, ROLE_CODE_LEGAL_REPRESENTATIVE,
        ROLE_NAME_LEGAL_REPRESENTATIVE,
    },
};
use sp_runtime::DispatchError;

use crate::{AccountId, BlockNumber, PrivateEntity, PublicEntity, Runtime};

pub(crate) mod genesis_registry;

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
const ACTIVE_CHECK_LIMIT: u32 = 512;
const SEAT_BATCH: usize = 24;
const MAX_LEGACY_ASSIGNMENT_BYTES: usize = 600_000;
const MAX_ROW_BYTES: usize = 700_000;
const INVALID: &str = "旧机构状态不符合迁移合同";

type Cid = publicentity::CidNumberOf<Runtime>;
type Name = publicentity::AccountNameOf<Runtime>;
type RoleCode = publicentity::RoleCodeOf;
type SourceRef = publicentity::institution::role::AssignmentSourceRefOf;
type Role = publicentity::InstitutionRoleOf<Runtime>;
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
            .any(|(source, _, _)| key.starts_with(&sp_io::hashing::twox_128(source.as_bytes())))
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
    for (source, target, _) in renamed_pallets() {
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
const ACTIVE_PROPOSALS: &[u8] = b"ActiveProposalsBySubject";

/// 退役23号用户资产模块；只清理已核验的未启用状态和专用权限。 / Retire index 23, validating unused state before removing its data and permissions.
pub struct RetireUserTokenIssuance;
const USER_TOKEN_RETIRED: &[u8] = b":citizenchain:user-token-retired:v1";
const RETIRED_ASSET_TAG: &[u8] = b"onc-iss";

fn remove_retired_asset_permissions(permissions: &mut publicentity::RolePermissionsOf<Runtime>) {
    permissions.retain(|permission| {
        permission.business_action_id.module_tag.as_slice() != RETIRED_ASSET_TAG
    });
}

impl RetireUserTokenIssuance {
    pub(crate) fn migrate() -> Result<Weight, DispatchError> {
        with_transaction(|| match Self::prepare_and_apply() {
            Ok(weight) => TransactionOutcome::Commit(Ok(weight)),
            Err(error) => TransactionOutcome::Rollback(Err(error)),
        })
    }

    fn prepare_and_apply() -> Result<Weight, DispatchError> {
        let db = RocksDbWeight::get();
        if sp_io::storage::exists(USER_TOKEN_RETIRED) {
            let done = get::<u8>(USER_TOKEN_RETIRED)?;
            frame_support::ensure!(done == 1, invalid());
            return Ok(db.reads(3));
        }
        let maximum = crate::configs::RuntimeBlockWeights::get().max_block;
        let budget = Weight::from_parts(maximum.ref_time() / 4, maximum.proof_size() / 4);
        let mut used = db
            .reads_writes(13, 1)
            .saturating_add(Weight::from_parts(0, 8_192));
        let mut removals = Vec::new();
        let mut updates = Vec::new();
        let mut rows = 0usize;
        // The historical names are decoding-only migration inputs, never active pallets.
        for name in [b"OnchainIssuance".as_slice(), b"OnchainIssue".as_slice()] {
            let base = sp_io::hashing::twox_128(name);
            frame_support::ensure!(!sp_io::storage::exists(&base), invalid());
            let mut key = sp_io::storage::next_key(&base).filter(|key| key.starts_with(&base));
            while let Some(source) = key {
                rows += 1;
                frame_support::ensure!(rows <= 4096, invalid());
                let length = sp_io::storage::read(&source, &mut [], 0).ok_or_else(invalid)?;
                used =
                    used.saturating_add(db.reads_writes(4, 1))
                        .saturating_add(Weight::from_parts(
                            0,
                            u64::from(length) * 2 + source.len() as u64 * 2 + 1_024,
                        ));
                frame_support::ensure!(
                    length <= 65_536 && !used.any_gt(budget),
                    DispatchError::Other("user-token retirement budget exceeded")
                );
                if source == prefix(name, b"Blacklist") {
                    let words: Vec<Vec<u8>> = get(&source)?;
                    frame_support::ensure!(
                        words.len() <= 256 && words.iter().all(|word| word.len() <= 32),
                        invalid()
                    );
                } else if source == prefix(name, b"NextAssetId") {
                    frame_support::ensure!(
                        get::<u32>(&source)? == 1,
                        DispatchError::Other("retired asset identifier indicates prior use")
                    );
                } else if source == prefix(name, b":__STORAGE_VERSION__:") {
                    frame_support::ensure!(
                        get::<StorageVersion>(&source)? == StorageVersion::new(0),
                        DispatchError::Other("retired asset storage version unsupported")
                    );
                } else {
                    // Unexpected user-asset data requires an explicit migration, never a silent wipe.
                    return Err(DispatchError::Other(
                        "retired user-token pallet has unexpected business state",
                    ));
                }
                key = sp_io::storage::next_key(&source).filter(|key| key.starts_with(&base));
                removals.push(source);
            }
        }
        // 旧固定权限目录仅向NRC委员岗位授予该模块权限；精确读取四个迁移命名空间，避免扫描全国机构。 / The retired fixed capability belonged only to the NRC committee role; read its exact keys instead of scanning all institutions.
        let cid: Cid = primitives::cid::country::country_cb::COUNTRY_CB[0]
            .cid_number
            .as_bytes()
            .to_vec()
            .try_into()
            .map_err(|_| invalid())?;
        let role: RoleCode = primitives::governance_skeleton::ROLE_CODE_COMMITTEE_MEMBER
            .to_vec()
            .try_into()
            .map_err(|_| invalid())?;
        for name in [
            b"PublicManage".as_slice(),
            b"PrivateManage".as_slice(),
            b"PublicEntity".as_slice(),
            b"PrivateEntity".as_slice(),
        ] {
            let mut key = storage_key(name, b"InstitutionRolePermissions", &cid);
            add_key(&mut key, &role);
            used = used.saturating_add(db.reads(1));
            if !sp_io::storage::exists(&key) {
                continue;
            }
            let length = sp_io::storage::read(&key, &mut [], 0).ok_or_else(invalid)?;
            used = used
                .saturating_add(db.reads_writes(3, 1))
                .saturating_add(Weight::from_parts(
                    0,
                    u64::from(length) * 2 + key.len() as u64 * 2 + 1_024,
                ));
            frame_support::ensure!(
                length <= 65_536 && !used.any_gt(budget),
                DispatchError::Other("user-token retirement budget exceeded")
            );
            let mut permissions: publicentity::RolePermissionsOf<Runtime> = get(&key)
                .map_err(|_| DispatchError::Other("retired permission encoding invalid"))?;
            frame_support::ensure!(
                permissions
                    .iter()
                    .all(|permission| permission.role_subject.cid_number == cid
                        && permission.role_subject.role_code == role),
                DispatchError::Other("retired permission subject mismatch")
            );
            let old = permissions.len();
            remove_retired_asset_permissions(&mut permissions);
            if permissions.len() != old {
                updates.push((key, permissions.encode()));
            }
        }
        for key in removals {
            sp_io::storage::clear(&key);
        }
        for (key, value) in updates {
            sp_io::storage::set(&key, &value);
        }
        unhashed::put(USER_TOKEN_RETIRED, &1u8);
        Ok(used)
    }
}

impl OnRuntimeUpgrade for RetireUserTokenIssuance {
    fn on_runtime_upgrade() -> Weight {
        Self::migrate().expect("retired user-token state or permissions require review")
    }
}

/// 对齐 FRAME 初始化规则：显式版本沿模块声明，无版本声明时框架写入 0。 / Align FRAME initialization rules: the explicit version is declared along the module, and the framework is written to 0 when there is no version declaration.
trait InitializedVersion {
    fn initialized(self) -> StorageVersion;
}

impl InitializedVersion for StorageVersion {
    fn initialized(self) -> StorageVersion {
        self
    }
}

impl InitializedVersion for frame_support::traits::NoStorageVersionSet {
    fn initialized(self) -> StorageVersion {
        StorageVersion::new(0)
    }
}

/// 当前第一方 pallet 的前缀由各自的运行时注册名生成，旧名只用于原链读取。 / The prefix of the current first-party pallet is generated by their respective runtime registration names, and the old name is only used for the original chain reading.
/// 本轮唯一前缀搬迁清单；外部核验者复用相同来源、目标和存储版本合同。 / This round of unique prefix relocation list; external verifications reuse the same source, target and storage version contracts.
pub fn renamed_pallets() -> [(&'static str, &'static str, StorageVersion); 16] {
    macro_rules! renamed {
        ($old:literal, $pallet:ty) => {
            (
                $old,
                <$pallet as PalletInfoAccess>::name(),
                <$pallet as frame_support::traits::GetStorageVersion>::in_code_storage_version()
                    .initialized(),
            )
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
        renamed!("SquarePost", crate::Square),
    ]
}

/// FRAME 会先为新注册名初始化版本键；仅允许该单键及准确的代码版本， / FRAME will initialize the version key for the new registration name first; only the single key and accurate code version are allowed,
/// 任何业务记录、损坏值或不同版本仍是冲突，不覆盖真实目标状态。 / Any business records, damaged values or different versions are still conflicting and do not cover the real target status.
fn check_target_prefix(pallet: &[u8], version: StorageVersion) -> Result<(), DispatchError> {
    let pallet_prefix = sp_io::hashing::twox_128(pallet);
    frame_support::ensure!(!sp_io::storage::exists(&pallet_prefix), invalid());
    let Some(key) =
        sp_io::storage::next_key(&pallet_prefix).filter(|key| key.starts_with(&pallet_prefix))
    else {
        return Ok(());
    };
    frame_support::ensure!(
        key == prefix(pallet, b":__STORAGE_VERSION__:")
            && get::<StorageVersion>(&key)? == version
            && !sp_io::storage::next_key(&key).is_some_and(|next| next.starts_with(&pallet_prefix)),
        DispatchError::Other("pallet 迁移目标前缀已有数据"),
    );
    Ok(())
}

/// 其余升级钩子触发前完成改名，旧存储版本跟随原值搬迁。 / The rest of the upgrade hooks are renamed before they are triggered, and the old storage version is relocated according to the original value.
pub struct RenamePallets;

impl OnRuntimeUpgrade for RenamePallets {
    fn on_runtime_upgrade() -> Weight {
        let result: Result<Weight, DispatchError> =
            with_transaction(|| match Self::move_prefixes() {
                Ok(weight) => TransactionOutcome::Commit(Ok(weight)),
                Err(error) => TransactionOutcome::Rollback(Err(error)),
            });
        result.expect("第一方 pallet 存储前缀迁移失败")
    }
}

impl RenamePallets {
    fn move_prefixes() -> Result<Weight, DispatchError> {
        let maximum = crate::configs::RuntimeBlockWeights::get().max_block;
        let budget = Weight::from_parts(maximum.ref_time() / 4, maximum.proof_size() / 4);
        let db = RocksDbWeight::get();
        let mut used = Weight::from_parts(0, 4_096);
        let mut rows = Vec::new();
        for (old, new, version) in renamed_pallets() {
            let old_prefix = sp_io::hashing::twox_128(old.as_bytes());
            let new_prefix = sp_io::hashing::twox_128(new.as_bytes());
            let mut key =
                sp_io::storage::next_key(&old_prefix).filter(|key| key.starts_with(&old_prefix));
            used = used.saturating_add(db.reads(2).saturating_add(Weight::from_parts(0, 1_024)));
            frame_support::ensure!(!sp_io::storage::exists(&old_prefix), invalid());
            if key.is_none() {
                continue;
            }
            check_target_prefix(new.as_bytes(), version)?;
            used = used.saturating_add(db.reads(3).saturating_add(Weight::from_parts(0, 1_024)));
            while let Some(source) = key {
                frame_support::ensure!(source.len() >= 32, invalid());
                let length = sp_io::storage::read(&source, &mut [], 0).ok_or_else(invalid)?;
                // 同一来源的长度探测与取值共用trie证明，目标空前缀已在上方单独核验。 / The length detection and value of the same source share the trie proof, and the target empty prefix has been verified separately above.
                // 每条只计一份4KiB路径预留，键和值仍双份保守预留；不扩大四分之一预算。 / Each line only counts one 4KiB path reservation, and the key and value are still conservatively reserved; do not expand a quarter of the budget.
                // 最终状态回归用SDK真实证明记录器核对，真实Wasm仍须单独验收。 / The final state regression testing is checked with the SDK true proof recorder, and the real Wasm still needs to be accepted separately.
                let proof = 4_096u64
                    .saturating_add(2 * u64::from(length))
                    .saturating_add(2 * source.len() as u64);
                used = used
                    .saturating_add(Weight::from_parts(20_000_000, proof))
                    .saturating_add(db.reads_writes(3, 2));
                frame_support::ensure!(
                    used.all_lte(budget),
                    DispatchError::Other("pallet 前缀迁移超出单区块预算"),
                );
                let value = sp_io::storage::get(&source).ok_or_else(invalid)?;
                let mut target = new_prefix.to_vec();
                target.extend_from_slice(&source[old_prefix.len()..]);
                key =
                    sp_io::storage::next_key(&source).filter(|next| next.starts_with(&old_prefix));
                rows.push((source, target, value));
            }
        }
        frame_support::ensure!(used.all_lte(budget), invalid());
        // 预检所有前缀和预算后统一写入，值及键后缀逐字节沿用旧状态。 / After pre-checking all prefixes and budgets, they are written uniformly, and the values and key suffixes are used in the old state byte byte.
        for (source, target, value) in rows {
            sp_io::storage::set(&target, &value);
            sp_io::storage::clear(&source);
        }
        Ok(used)
    }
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
const GRANDPA_ROW_LIMIT: usize = 512;

/// 提案编号先按旧前缀扩宽，再把同一批 GRANDPA 原始状态原子交给新前缀。 / The proposal number is first expanded according to the old prefix, and then the same batch of GRANDPA original state atoms is handed over to the new prefix.
pub struct GrandpaKeys;

impl GrandpaKeys {
    fn migrate() -> Result<Weight, DispatchError> {
        let old_pallet = sp_io::hashing::twox_128(OLD_GRANDPA);
        let new_pallet = sp_io::hashing::twox_128(b"GrandpaKey");
        let db = RocksDbWeight::get();
        let mut cursor = old_pallet.to_vec();
        let mut rows = Vec::new();
        let mut keys = BTreeMap::new();
        let mut owners = BTreeMap::new();
        let allowed = primitives::cid::country::country_cb::COUNTRY_CB;
        let registered = |cid: &Cid| {
            allowed
                .iter()
                .any(|entry| entry.cid_number.as_bytes() == cid.as_slice())
        };

        while let Some(source) =
            sp_io::storage::next_key(&cursor).filter(|key| key.starts_with(&old_pallet))
        {
            frame_support::ensure!(
                rows.len() < GRANDPA_ROW_LIMIT && source.len() >= 32,
                invalid()
            );
            let table = GRANDPA_TABLES
                .iter()
                .position(|name| source[16..32] == sp_io::hashing::twox_128(name))
                .ok_or_else(invalid)?;
            let suffix = &source[32..];
            let mut target = new_pallet.to_vec();
            target.extend_from_slice(&source[16..]);
            frame_support::ensure!(
                !sp_io::storage::exists(&target)
                    || (table == 6 && get::<StorageVersion>(&target)? == StorageVersion::new(1)),
                invalid()
            );
            let value = sp_io::storage::get(&source).ok_or_else(invalid)?;
            frame_support::ensure!(value.len() <= 512, invalid());

            match table {
                0 => {
                    let cid: Cid = one_key(suffix)?;
                    frame_support::ensure!(registered(&cid), invalid());
                    frame_support::ensure!(
                        keys.insert(cid, decode::<[u8; 32]>(&value)?).is_none(),
                        invalid()
                    );
                }
                1 => {
                    let key: [u8; 32] = one_key(suffix)?;
                    let cid: Cid = decode(&value)?;
                    frame_support::ensure!(registered(&cid), invalid());
                    frame_support::ensure!(owners.insert(key, cid).is_none(), invalid());
                }
                2 => {
                    let _: [u8; 32] = one_key(suffix)?;
                    frame_support::ensure!(registered(&decode::<Cid>(&value)?), invalid());
                }
                3 => {
                    frame_support::ensure!(registered(&one_key::<Cid>(suffix)?), invalid());
                    let _: u64 = decode(&value)?;
                }
                4 => {
                    frame_support::ensure!(registered(&one_key::<Cid>(suffix)?), invalid());
                    let _: u128 = decode(&value)?;
                }
                5 => {
                    frame_support::ensure!(suffix.is_empty(), invalid());
                    let pending: grandpakey::PendingGrandpaKeyChangeState<AccountId, BlockNumber> =
                        decode(&value)?;
                    frame_support::ensure!(registered(&pending.actor_cid_number), invalid());
                }
                6 => {
                    frame_support::ensure!(
                        suffix.is_empty()
                            && decode::<StorageVersion>(&value)? == StorageVersion::new(0),
                        invalid()
                    );
                }
                _ => return Err(invalid()),
            }
            cursor = source.clone();
            rows.push((source, target, value));
        }

        if rows.is_empty() {
            return Ok(db
                .reads(1)
                .saturating_add(Weight::from_parts(10_000_000, 4_096)));
        }
        check_target_prefix(b"GrandpaKey", StorageVersion::new(1))?;
        frame_support::ensure!(
            keys.len() == allowed.len()
                && owners.len() == allowed.len()
                && keys.iter().all(|(cid, key)| owners.get(key) == Some(cid)),
            invalid()
        );
        let count = rows.len() as u64;
        // 全部验证后才搬迁。共识集合、权重和 set id 位于独立存储中。 / It will be relocated after all verification. The consensus set, weight and set id are located in the independent storage.
        for (source, target, value) in rows {
            sp_io::storage::set(&target, &value);
            sp_io::storage::clear(&source);
        }
        StorageVersion::new(1).put::<crate::GrandpaKey>();
        Ok(db
            .reads_writes(
                count.saturating_mul(3).saturating_add(5),
                count.saturating_mul(2).saturating_add(1),
            )
            .saturating_add(Weight::from_parts(
                20_000_000u64.saturating_mul(count),
                8_192u64.saturating_mul(count),
            )))
    }
}

impl OnRuntimeUpgrade for GrandpaKeys {
    fn on_runtime_upgrade() -> Weight {
        let moved: Result<Weight, DispatchError> = with_transaction(|| match Self::migrate() {
            Ok(weight) => TransactionOutcome::Commit(Ok(weight)),
            Err(error) => TransactionOutcome::Rollback(Err(error)),
        });
        moved.expect("GRANDPA 存储前缀迁移校验失败")
    }
}

pub struct Institutions;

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

pub(crate) fn storage_key<K: Encode>(pallet: &[u8], table: &[u8], key: &K) -> Vec<u8> {
    let mut bytes = prefix(pallet, table).to_vec();
    add_key(&mut bytes, key);
    bytes
}

pub(crate) fn add_key<K: Encode>(bytes: &mut Vec<u8>, key: &K) {
    let key = key.encode();
    bytes.extend_from_slice(&sp_io::hashing::blake2_128(&key));
    bytes.extend_from_slice(&key);
}

fn get<T: DecodeAll>(key: &[u8]) -> Result<T, DispatchError> {
    let size = sp_io::storage::read(key, &mut [], 0).ok_or_else(invalid)? as usize;
    frame_support::ensure!(size <= MAX_ROW_BYTES, invalid());
    decode(&sp_io::storage::get(key).ok_or_else(invalid)?)
}

fn next_key(prefix: &Prefix, cursor: Option<&[u8]>) -> Option<Vec<u8>> {
    // StorageVersion 是单值，键与表前缀完全相同。 / StorageVersion is a single value, and the key is exactly the same as the table prefix.
    if cursor.is_none() && sp_io::storage::exists(prefix) {
        return Some(prefix.to_vec());
    }
    sp_io::storage::next_key(cursor.unwrap_or(prefix)).filter(|key| key.starts_with(prefix))
}

fn cid_code(cid: &Cid) -> Result<InstitutionCode, DispatchError> {
    let text = core::str::from_utf8(cid.as_slice()).map_err(|_| invalid())?;
    frame_support::ensure!(text.trim() == text, invalid());
    parse_cid_number_parts_bytes(cid.as_slice())
        .map(|parts| parts.institution)
        .map_err(|_| invalid())
}

fn person(wallet: &AccountId, public: bool) -> Option<Cid> {
    let cid = crate::Identity::person_cid(wallet)?;
    if public && cid_code(&cid).ok()? != *b"CTZN" {
        return None;
    }
    Some(cid)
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

/// 旧法代资料保留永久 CID 与原钱包；当前钱包只通过 Identity 的双向索引验证。 / The old legal data retains the permanent CID and the original wallet; the current wallet is only verified by the two-way index of Identity.
fn founder_person(public: bool, cid: &Cid, wallet: &AccountId) -> Result<Cid, DispatchError> {
    let info: OldInstitution = get(&storage_key(names(public).0, b"Institutions", cid))?;
    let representative = info.legal_representative.ok_or_else(invalid)?;
    frame_support::ensure!(
        info.created_at == 0
            && representative.account_id == *wallet
            && !representative.family_name.is_empty()
            && !representative.given_name.is_empty()
            && cid_code(&representative.cid_number)? == *b"CTZN"
            && crate::Identity::person_account(&representative.cid_number).is_some()
            && identity::CidRegistry::<Runtime>::get(&representative.cid_number)
                .is_some_and(|record| record.registered_at == 0),
        invalid()
    );
    Ok(representative.cid_number)
}

fn founder_assignment(public: bool, row: &OldAssignment) -> Result<Cid, DispatchError> {
    frame_support::ensure!(
        row.term_start == 0
            && row.term_end == 0
            && row.assignment_source == entitybase::InstitutionAssignmentSource::Genesis
            && row.assignment_source_ref.is_empty()
            && row.assignment_status == entitybase::InstitutionAssignmentStatus::Active,
        invalid()
    );
    founder_person(public, &row.cid_number, &row.account_id)
}

/// 写入前交叉核对两份法代资料与五条原任职，不把旧钱包的当前持有人当作原任职人。 / Before writing, cross-check the two legal representative information with the original position of the five articles, and do not treat the current holder of the old wallet as the original person.
fn check_founder() -> Result<(), DispatchError> {
    use primitives::cid::country::{citizenchain, country_zf};
    let foundation = Cid::try_from(
        citizenchain::CITIZENCHAIN_FOUNDATION
            .cid_number
            .as_bytes()
            .to_vec(),
    )
    .map_err(|_| invalid())?;
    let security = country_zf::COUNTRY_ZF
        .iter()
        .find(|entry| {
            institution_code_from_bytes(entry.cid_number.as_bytes())
                == Some(primitives::cid::code::FSC)
        })
        .ok_or_else(invalid)?;
    let security = Cid::try_from(security.cid_number.as_bytes().to_vec()).map_err(|_| invalid())?;
    let foundation_key = storage_key(names(false).0, b"Institutions", &foundation);
    let security_key = storage_key(names(true).0, b"Institutions", &security);
    // 不含这两机构的旧状态不产生额外任职；命中其中一个时必须同时核对另一个。 / The old state that does not include these two institutions does not generate additional positions; when one of them is hit, the other must be checked at the same time.
    if !sp_io::storage::exists(&foundation_key) && !sp_io::storage::exists(&security_key) {
        return Ok(());
    }
    let foundation_info: OldInstitution = get(&foundation_key)?;
    let security_info: OldInstitution = get(&security_key)?;
    let a = foundation_info.legal_representative.ok_or_else(invalid)?;
    let b = security_info.legal_representative.ok_or_else(invalid)?;
    frame_support::ensure!(
        a.cid_number == b.cid_number
            && a.account_id == b.account_id
            && a.family_name == b.family_name
            && a.given_name == b.given_name,
        invalid()
    );
    for (public, cid, roles) in [
        (
            false,
            &foundation,
            citizenchain::CITIZENCHAIN_FIXED_ROLES
                .iter()
                .map(|role| role.role_code)
                .collect::<Vec<_>>(),
        ),
        (true, &security, country_zf::FSC_FIXED_ROLES.to_vec()),
    ] {
        for raw in roles {
            let role = RoleCode::try_from(raw.to_vec()).map_err(|_| invalid())?;
            let mut role_key = storage_key(names(public).0, b"InstitutionRoles", cid);
            add_key(&mut role_key, &role);
            let definition: OldRole = get(&role_key)?;
            frame_support::ensure!(
                definition.cid_number == *cid
                    && definition.role_code == role
                    && !definition.term_required
                    && definition.role_status == entitybase::InstitutionRoleStatus::Active,
                invalid()
            );
            let mut key = storage_key(names(public).0, b"InstitutionRoleAssignments", cid);
            add_key(&mut key, &role);
            let rows: OldAssignments = get(&key)?;
            frame_support::ensure!(rows.len() == 1, invalid());
            let row = &rows[0];
            frame_support::ensure!(
                row.cid_number == *cid
                    && row.role_code == role
                    && founder_assignment(public, row)? == a.cid_number,
                invalid()
            );
        }
    }
    Ok(())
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

fn convert_assignments(
    public: bool,
    suffix: &[u8],
    source: &[u8],
    target: &[u8],
    progress: &mut Progress,
) -> Result<bool, DispatchError> {
    let (cid, role_code): (Cid, RoleCode) = two_keys(suffix)?;
    let old: OldAssignments = get(source)?;
    let name = names(public).1;
    let mut role_key = storage_key(name, b"InstitutionRoles", &cid);
    add_key(&mut role_key, &role_code);
    let role: Role = get(&role_key)?;
    let offset = progress.offset as usize;
    frame_support::ensure!(
        offset <= old.len() && old.len() <= role.seats as usize,
        invalid()
    );
    let mut assigned: Assignments = if offset == 0 {
        frame_support::ensure!(!sp_io::storage::exists(target), invalid());
        Default::default()
    } else {
        get(target)?
    };
    let end = (offset + SEAT_BATCH).min(old.len());
    for row in &old[offset..end] {
        frame_support::ensure!(
            row.cid_number == cid && row.role_code == role_code,
            invalid()
        );
        let resolved = if founder_role(public, &cid, &role_code) {
            Some(founder_assignment(public, row)?)
        } else {
            person(&row.account_id, public)
        };
        let Some(person_cid) = resolved else {
            progress.counts.missing_people += 1;
            continue;
        };
        frame_support::ensure!(
            !assigned.iter().any(|item| item.person_cid == person_cid),
            invalid()
        );
        assigned
            .try_push(Assignment {
                cid_number: row.cid_number.clone(),
                person_cid,
                role_code: row.role_code.clone(),
                term_start: row.term_start,
                term_end: row.term_end,
                assignment_source: row.assignment_source,
                assignment_source_ref: row.assignment_source_ref.clone(),
                assignment_status: row.assignment_status,
            })
            .map_err(|_| invalid())?;
        progress.counts.assignments += 1;
    }
    let complete = end == old.len();
    progress.offset = if complete { 0 } else { end as u32 };
    sp_io::storage::set(target, &assigned.encode());
    Ok(complete)
}

fn check_account(
    public: bool,
    cid: &Cid,
    name: &Name,
    account: &AccountId,
) -> Result<(), DispatchError> {
    let (old, _, _) = names(public);
    let reverse: entitybase::RegisteredInstitution<Cid, Name> =
        get(&storage_key(old, b"AccountRegisteredCid", account))?;
    frame_support::ensure!(
        reverse.cid_number == *cid && reverse.account_name == *name,
        invalid()
    );
    let (old_peer, new_peer, _) = names(!public);
    for pallet in [old_peer, new_peer] {
        frame_support::ensure!(
            !sp_io::storage::exists(&storage_key(pallet, b"AccountRegisteredCid", account)),
            invalid()
        );
    }
    Ok(())
}

fn convert_institution(
    public: bool,
    cid: Cid,
    source: &[u8],
    progress: &mut Progress,
) -> Result<Vec<u8>, DispatchError> {
    let info: OldInstitution = get(source)?;
    frame_support::ensure!(cid_code(&cid)? == info.institution_code, invalid());
    let (old, new, _) = names(public);
    let (old_peer, new_peer, _) = names(!public);
    for pallet in [old_peer, new_peer] {
        frame_support::ensure!(
            !sp_io::storage::exists(&storage_key(pallet, b"Institutions", &cid)),
            invalid()
        );
    }
    let read_account = |raw: &[u8]| -> Result<AccountId, DispatchError> {
        let name = Name::try_from(raw.to_vec()).map_err(|_| invalid())?;
        let mut key = storage_key(old, b"InstitutionAccounts", &cid);
        add_key(&mut key, &name);
        let row: publicentity::InstitutionAccountInfoOf<Runtime> = get(&key)?;
        check_account(public, &cid, &name, &row.account_id)?;
        Ok(row.account_id)
    };
    frame_support::ensure!(
        read_account(RESERVED_NAME_MAIN)? != read_account(RESERVED_NAME_FEE)?,
        invalid()
    );

    let lr = RoleCode::try_from(ROLE_CODE_LEGAL_REPRESENTATIVE.to_vec()).map_err(|_| invalid())?;
    let mut role_key = storage_key(new, b"InstitutionRoles", &cid);
    add_key(&mut role_key, &lr);
    if !sp_io::storage::exists(&role_key) {
        let role = Role {
            cid_number: cid.clone(),
            role_code: lr.clone(),
            role_name: ROLE_NAME_LEGAL_REPRESENTATIVE
                .to_vec()
                .try_into()
                .map_err(|_| invalid())?,
            term_required: false,
            role_status: entitybase::InstitutionRoleStatus::Active,
            seats: 1,
        };
        sp_io::storage::set(&role_key, &role.encode());
        let mut used_key = storage_key(new, b"UsedRoleCodes", &cid);
        add_key(&mut used_key, &lr);
        sp_io::storage::set(&used_key, &true.encode());
    }
    let mut assigned_key = storage_key(new, b"InstitutionRoleAssignments", &cid);
    add_key(&mut assigned_key, &lr);
    let assigned: Assignments = if sp_io::storage::exists(&assigned_key) {
        get(&assigned_key)?
    } else {
        Default::default()
    };
    let founder = if founder_role(public, &cid, ROLE_CODE_LEGAL_REPRESENTATIVE) {
        let lr = info.legal_representative.as_ref().ok_or_else(invalid)?;
        Some(founder_person(public, &cid, &lr.account_id)?)
    } else {
        None
    };
    let legal_representative = info.legal_representative.and_then(|lr| {
        let person_cid = founder.or_else(|| person(&lr.account_id, public))?;
        if lr.cid_number != person_cid
            || lr.family_name.is_empty()
            || lr.given_name.is_empty()
            || !assigned.iter().any(|row| row.person_cid == person_cid)
        {
            return None;
        }
        Some(entitybase::LegalRepresentative {
            family_name: lr.family_name,
            given_name: lr.given_name,
            person_cid,
        })
    });
    // 资料与 LR 任职使用同一人员 CID；缺姓名或绑定证据时保留永久岗位和空缺。 / The information is the same person CID as the LR position; permanent positions and vacancies are retained when the name or binding evidence is missing.
    if legal_representative.is_none() && !assigned.is_empty() {
        progress.counts.missing_people += assigned.len() as u64;
        progress.counts.assignments -= assigned.len() as u64;
        sp_io::storage::clear(&assigned_key);
    }
    if public {
        progress.counts.public += 1;
    } else {
        progress.counts.private += 1;
    }
    let translated = primitives::cid::official_derive::builtin_institution_name(cid.as_slice())
        .ok_or(DispatchError::Other("institution six-field names required before upgrade",
        ))?;
    frame_support::ensure!(translated.full_name.as_bytes() == info.full_name.as_slice()
        && translated.short_name.as_bytes() == info.short_name.as_slice(), invalid());
    Ok(entitybase::InstitutionInfo {
        full_name_zh: Name::try_from(translated.full_name_zh.into_bytes()).map_err(|_| invalid())?,
        short_name_zh: Name::try_from(translated.short_name_zh.into_bytes()).map_err(|_| invalid())?,
        full_name_en: Name::try_from(translated.full_name_en.into_bytes()).map_err(|_| invalid())?,
        short_name_en: Name::try_from(translated.short_name_en.into_bytes()).map_err(|_| invalid())?,
        full_name: info.full_name,
        short_name: info.short_name,
        town_code: info.town_code,
        legal_representative,
        institution_code: info.institution_code,
        created_at: info.created_at,
    }
    .encode())
}

fn convert(
    public: bool,
    table: &[u8],
    suffix: &[u8],
    source: &[u8],
    progress: &mut Progress,
) -> Result<Vec<u8>, DispatchError> {
    let (_, new, _) = names(public);
    let value = match table {
        b"InstitutionRoles" => {
            let (cid, role_code): (Cid, RoleCode) = two_keys(suffix)?;
            let role: OldRole = get(source)?;
            frame_support::ensure!(
                role.cid_number == cid && role.role_code == role_code,
                invalid()
            );
            let capacity = seats(&cid, &role_code, cid_code(&cid)?);
            Role {
                cid_number: cid,
                role_code,
                role_name: role.role_name,
                term_required: role.term_required,
                role_status: role.role_status,
                seats: capacity,
            }
            .encode()
        }
        b"Institutions" => convert_institution(public, one_key(suffix)?, source, progress)?,
        b"InstitutionAccounts" => {
            let (cid, name): (Cid, Name) = two_keys(suffix)?;
            let row: publicentity::InstitutionAccountInfoOf<Runtime> = get(source)?;
            check_account(public, &cid, &name, &row.account_id)?;
            frame_support::ensure!(
                sp_io::storage::exists(&storage_key(new, b"Institutions", &cid)),
                invalid()
            );
            progress.counts.accounts += 1;
            row.encode()
        }
        b"AccountRegisteredCid" => {
            let account: AccountId = one_key(suffix)?;
            let row: entitybase::RegisteredInstitution<Cid, Name> = get(source)?;
            let mut key = storage_key(new, b"InstitutionAccounts", &row.cid_number);
            add_key(&mut key, &row.account_name);
            let forward: publicentity::InstitutionAccountInfoOf<Runtime> = get(&key)?;
            frame_support::ensure!(forward.account_id == account, invalid());
            row.encode()
        }
        b"InstitutionRolePermissions" => {
            let (cid, code): (Cid, RoleCode) = two_keys(suffix)?;
            let mut permissions: publicentity::RolePermissionsOf<Runtime> = get(source)?;
            frame_support::ensure!(
                permissions.iter().all(|p| {
                    p.role_subject.cid_number == cid && p.role_subject.role_code == code
                }),
                invalid()
            );
            remove_retired_asset_permissions(&mut permissions);
            permissions.encode()
        }
        b"InstitutionGovernanceThresholds" => {
            let cid: Cid = one_key(suffix)?;
            frame_support::ensure!(
                sp_io::storage::exists(&storage_key(new, b"Institutions", &cid)),
                invalid()
            );
            get::<u32>(source)?.encode()
        }
        b"InstitutionRoleNonce" => {
            let _: Cid = one_key(suffix)?;
            get::<u64>(source)?.encode()
        }
        b"UsedRoleCodes" => {
            let _: (Cid, RoleCode) = two_keys(suffix)?;
            get::<bool>(source)?.encode()
        }
        _ => return Err(invalid()),
    };
    Ok(value)
}

impl Institutions {
    pub(crate) fn pending() -> bool {
        sp_io::storage::exists(PROGRESS) || sp_io::storage::exists(NAME_PROGRESS)
    }

    fn begin_names() -> Weight {
        let db = RocksDbWeight::get();
        let versions = [
            StorageVersion::get::<PublicEntity>(),
            StorageVersion::get::<PrivateEntity>(),
        ];
        if versions
            .iter()
            .all(|version| *version == StorageVersion::new(NAME_VERSION))
        {
            return db.reads(2);
        }
        if !sp_io::storage::exists(RESULT)
            && [true, false]
                .into_iter()
                .all(|public| next_key(&prefix(names(public).1, b"Institutions"), None).is_none())
        {
            return db.reads(5);
        }
        // 仅补齐已完成v1的同名表，不能借名称升级重跑任职或机构搬迁。 / Convert only completed v1 tables without replaying assignments or relocation.
        assert!(
            versions
                .iter()
                .all(|version| *version == StorageVersion::new(VERSION))
                && guard_entity_migration_state(|key| sp_io::storage::get(key).map(|v| v.to_vec()))
                    == Ok(MigrationState::Complete),
            "机构名称迁移来源版本无效"
        );
        unhashed::put(NAME_PROGRESS, &NameProgress::default());
        db.reads_writes(6, 1)
    }

    fn name_row(progress: &mut NameProgress) -> Result<(), DispatchError> {
        if progress.table == 2 {
            StorageVersion::new(NAME_VERSION).put::<PublicEntity>();
            StorageVersion::new(NAME_VERSION).put::<PrivateEntity>();
            unhashed::put(NAME_RESULT, &progress.counts);
            unhashed::kill(NAME_PROGRESS);
            return Ok(());
        }
        let table = prefix(names(progress.table == 0).1, b"Institutions");
        let Some(key) = next_key(&table, progress.cursor.as_ref().map(|c| c.as_slice())) else {
            progress.table += 1;
            progress.cursor = None;
            unhashed::put(NAME_PROGRESS, progress);
            return Ok(());
        };
        let cid: Cid = one_key(&key[table.len()..])?;
        let old: PersonInstitution = get(&key)?;
        let translated =
            primitives::cid::official_derive::builtin_institution_name(&cid).ok_or_else(invalid)?;
        frame_support::ensure!(
            translated.full_name.as_bytes() == old.cid_full_name.as_slice()
                && translated.short_name.as_bytes() == old.cid_short_name.as_slice(),
            invalid()
        );
        let current = entitybase::InstitutionInfo {
            full_name: old.cid_full_name,
            short_name: old.cid_short_name,
            full_name_zh: Name::try_from(translated.full_name_zh.into_bytes())
                .map_err(|_| invalid())?,
            short_name_zh: Name::try_from(translated.short_name_zh.into_bytes())
                .map_err(|_| invalid())?,
            full_name_en: Name::try_from(translated.full_name_en.into_bytes())
                .map_err(|_| invalid())?,
            short_name_en: Name::try_from(translated.short_name_en.into_bytes())
                .map_err(|_| invalid())?,
            town_code: old.town_code,
            legal_representative: old.legal_representative,
            institution_code: old.institution_code,
            created_at: old.created_at,
        };
        sp_io::storage::set(&key, &current.encode());
        progress.counts[usize::from(progress.table)] += 1;
        progress.cursor = Some(key.try_into().map_err(|_| invalid())?);
        unhashed::put(NAME_PROGRESS, progress);
        Ok(())
    }

    fn step_names(budget: Weight) -> Weight {
        let db = RocksDbWeight::get();
        let mut used = Weight::from_parts(0, 65_536).saturating_add(db.reads(1));
        if !used.all_lte(budget) {
            return Weight::zero();
        }
        // 保守覆盖一行六名称、旧值、新值、游标和版本路径；不扩大原四分之一块预算。 / Reserve row values, six names, cursor and version paths within the existing quarter-block budget.
        let row = Weight::from_parts(240_000_000, 16_384).saturating_add(db.reads_writes(6, 4));
        while used.saturating_add(row).all_lte(budget) {
            let Some(mut progress) = unhashed::get::<NameProgress>(NAME_PROGRESS) else {
                break;
            };
            used = used.saturating_add(row);
            let result: Result<(), DispatchError> =
                with_transaction(|| match Self::name_row(&mut progress) {
                    Ok(()) => TransactionOutcome::Commit(Ok(())),
                    Err(error) => TransactionOutcome::Rollback(Err(error)),
                });
            if result.is_err() {
                sp_runtime::print("机构名称补齐失败，保留当前游标");
                break;
            }
        }
        used
    }

    pub(crate) fn legacy() -> bool {
        [true, false].into_iter().any(|public| {
            let (old, _, _) = names(public);
            next_key(&prefix(old, b"Institutions"), None).is_some()
        })
    }

    /// 共用只读行数预算；历史行与期限桶中的引用均计入，不创建链上游标或计数器。 / Share the read-only line budget; references in the historical row and the term bucket are included, and no link marker or counter is created.
    fn inspect_rows(
        pallet: &[u8],
        table: &[u8],
        remaining: &mut u32,
        mut inspect: impl FnMut(&[u8], &mut u32) -> Result<(), DispatchError>,
    ) -> Result<(), DispatchError> {
        let table_prefix = prefix(pallet, table);
        let mut cursor = None;
        while let Some(key) = next_key(&table_prefix, cursor.as_deref()) {
            *remaining = remaining
                .checked_sub(1)
                .ok_or(DispatchError::Other("旧链提案预检超过有界预算"))?;
            inspect(&key, remaining)?;
            cursor = Some(key);
        }
        Ok(())
    }

    /// 不依赖活跃索引判断结案；通过后释放索引的提案及孤儿执行待办同样拒绝。 / Do not rely on the active index to judge the case; the proposal released after passing the index and the orphan execution pending are also rejected.
    fn preflight_proposals() -> Result<(), DispatchError> {
        let mut remaining = ACTIVE_CHECK_LIMIT;
        let active_prefix = prefix(b"VotingEngine", ACTIVE_PROPOSALS);
        Self::inspect_rows(
            b"VotingEngine",
            ACTIVE_PROPOSALS,
            &mut remaining,
            |key, _| {
                // 已结案主体可保留空向量；非空、损坏或错误单值键均不能作为空闲状态。 / The closed subject can keep the empty vector; non-empty, damaged or wrong single-value keys cannot be used as idle.
                frame_support::ensure!(
                    key.len() > active_prefix.len()
                        && sp_io::storage::get(key).is_some_and(|bytes| bytes.as_ref() == [0u8]),
                    DispatchError::Other("旧链仍有活跃提案")
                );
                Ok(())
            },
        )?;
        let version = StorageVersion::get::<crate::VotingEngine>();
        frame_support::ensure!(
            version <= StorageVersion::new(1),
            DispatchError::Other("旧链投票存储版本不受支持")
        );
        let mut terminal = BTreeMap::new();
        Self::inspect_rows(b"VotingEngine", b"Proposals", &mut remaining, |key, _| {
            // 编号扩宽在机构预检之后：版本0读取原u64键，版本1读取现行u128键。 / After the pre-inspection of the number: version 0 reads the original u64 key, and version 1 reads the current u128 key.
            let id = if version == StorageVersion::new(0) {
                u128::from(one_key::<u64>(&key[32..])?)
            } else {
                one_key::<u128>(&key[32..])?
            };
            let proposal: engingcore::Proposal<BlockNumber, AccountId> = get(key)?;
            frame_support::ensure!(
                matches!(
                    proposal.status,
                    engingcore::STATUS_REJECTED
                        | engingcore::STATUS_EXECUTED
                        | engingcore::STATUS_EXECUTION_FAILED
                ),
                DispatchError::Other("旧链仍有未结案提案")
            );
            terminal.insert(id, ());
            Ok(())
        })?;

        // 这些表会继续执行业务、重试或终态副作用；即使缺提案或状态已终态也属不一致待办。 / These tables will continue to perform business, retry or end-state side effects; even if the proposal is missing or the state is in the final state, it is inconsistent to be done.
        for table in [
            b"PendingProposalExecutions".as_slice(),
            b"ProposalExecutionRetryStates",
            b"PendingExecutionRetryExpirations",
            b"PendingTerminalFinalizations",
            b"TerminalFinalizationDeadLetters",
            b"PendingTerminalCleanups",
            b"AutoFinalizeRetryStates",
            b"AutoFinalizeDeadLetters",
            b"CallbackExecutionScopes",
            b"PendingProposalCleanups",
            b"PendingCleanupQueue",
        ] {
            frame_support::ensure!(
                next_key(&prefix(b"VotingEngine", table), None).is_none(),
                DispatchError::Other("旧链仍有执行或终态待办")
            );
        }
        let queue_position = |table: &[u8]| -> Result<u64, DispatchError> {
            let key = prefix(b"VotingEngine", table);
            if sp_io::storage::exists(&key) {
                get(&key)
            } else {
                Ok(0)
            }
        };
        frame_support::ensure!(
            queue_position(b"PendingCleanupQueueHead")?
                == queue_position(b"PendingCleanupQueueTail")?,
            DispatchError::Other("旧链清理队列与游标不一致")
        );
        // 成功重试后期限桶可以尚未轮到清除；只允许空桶或指向已核验终态的历史引用。 / After a successful retry, the term bucket can be cleared before it is the turn; only empty barrels or historical references to verified end states are allowed.
        Self::inspect_rows(
            b"VotingEngine",
            b"ExecutionRetryDeadlines",
            &mut remaining,
            |key, remaining| {
                let _: BlockNumber = one_key(&key[32..])?;
                type Limit = <Runtime as engingcore::Config>::MaxExecutionRetryDeadlinesPerBlock;
                let ids: Vec<u128> = if version == StorageVersion::new(0) {
                    get::<BoundedVec<u64, Limit>>(key)?
                        .into_iter()
                        .map(u128::from)
                        .collect()
                } else {
                    get::<BoundedVec<u128, Limit>>(key)?.into_inner()
                };
                *remaining = remaining
                    .checked_sub(ids.len() as u32)
                    .ok_or(DispatchError::Other("旧链提案预检超过有界预算"))?;
                frame_support::ensure!(
                    ids.iter().all(|id| terminal.contains_key(id)),
                    DispatchError::Other("旧链重试期限与提案状态不一致")
                );
                Ok(())
            },
        )?;
        for (table, empty) in [
            (b"InternalProposalMutexes".as_slice(), [0u8; 5].as_slice()),
            (b"ProposalMutexBindings".as_slice(), [0u8; 1].as_slice()),
        ] {
            Self::inspect_rows(b"VotingEngine", table, &mut remaining, |key, _| {
                frame_support::ensure!(
                    key.len() > 32
                        && sp_io::storage::get(key).is_some_and(|raw| raw.as_ref() == empty),
                    DispatchError::Other("旧链提案互斥状态尚未释放")
                );
                Ok(())
            })?;
        }
        Ok(())
    }

    /// 旧个人账户不做兼容迁移；只检查业务表，保留版本键和已终态个人历史。 / The old personal account does not do compatibility migration; only check the business table and keep the version key and the personal history of the final state.
    fn preflight_personal(legacy: bool) -> Result<(), DispatchError> {
        for (pallet, table) in [
            (b"PersonalManage".as_slice(), b"PersonalAccounts".as_slice()),
            (b"PersonalManage", b"PendingPersonalCreate"),
            (b"PersonalManage", b"PendingCloseProposal"),
            (b"PersonalAdmins", b"AdminAccounts"),
        ] {
            frame_support::ensure!(
                next_key(&prefix(pallet, table), None).is_none(),
                DispatchError::Other("旧个人多签状态非空，不能升级")
            );
        }
        // 共享阈值表只在首次旧链切换前检查；不阻断完成迁移后新Personal的正常治理。 / The shared threshold table is only checked before the first old chain switch; it does not block the normal governance of the new Personal after the migration is completed.
        if legacy || StorageVersion::get::<PublicEntity>() < StorageVersion::new(VERSION) {
            for table in [
                b"ActivePersonalThresholds".as_slice(),
                b"PendingPersonalThresholds",
                b"PendingPersonalAdminChangeThresholds",
            ] {
                frame_support::ensure!(
                    next_key(&prefix(b"InternalVote", table), None).is_none(),
                    DispatchError::Other("旧个人多签阈值非空，不能升级")
                );
            }
        }
        Ok(())
    }

    fn preflight() -> Result<(), DispatchError> {
        check_founder()?;
        // 旧待执行机构操作只能在旧版本完成。检查在任何迁移进度写入前执行。 / The operation of the old pending mechanism can only be completed in the old version. Check the execution before any migration progress is written.
        for public in [true, false] {
            let (old, new, _) = names(public);
            for table in [
                b"InstitutionPendingClose".as_slice(),
                b"InstitutionPendingAdd",
            ] {
                frame_support::ensure!(next_key(&prefix(old, table), None).is_none(), invalid());
            }
            for table in TABLES {
                frame_support::ensure!(next_key(&prefix(new, table), None).is_none(), invalid());
            }
        }
        Ok(())
    }

    fn run_row(progress: &mut Progress) -> Result<(), DispatchError> {
        let table = progress.table;
        let cursor = progress.cursor.as_ref().map(|key| key.as_slice());
        let (from, to) = if table < PURGE {
            let (old, new, _) = names(table % 2 == 0);
            let table_name = TABLES[usize::from(table / 2)];
            (prefix(old, table_name), Some(prefix(new, table_name)))
        } else {
            let index = table - PURGE;
            let (_, _, old) = names(index % 2 == 0);
            (prefix(old, ADMIN_TABLES[usize::from(index / 2)]), None)
        };

        let Some(key) = next_key(&from, cursor) else {
            frame_support::ensure!(progress.offset == 0, invalid());
            progress.table += 1;
            progress.cursor = None;
            return Ok(());
        };
        let suffix = &key[from.len()..];
        if let Some(to) = to {
            let mut target = to.to_vec();
            target.extend_from_slice(suffix);
            let table_name = TABLES[usize::from(table / 2)];
            if table_name == b"InstitutionRoleAssignments" {
                if !convert_assignments(table % 2 == 0, suffix, &key, &target, progress)? {
                    return Ok(());
                }
            } else {
                frame_support::ensure!(!sp_io::storage::exists(&target), invalid());
                let value = convert(table % 2 == 0, table_name, suffix, &key, progress)?;
                sp_io::storage::set(&target, &value);
            }
            sp_io::storage::clear(&key);
        } else {
            sp_io::storage::clear(&key);
        }
        progress.cursor = Some(key.try_into().map_err(|_| invalid())?);
        Ok(())
    }

    fn finish(mut progress: Progress) -> Result<(), DispatchError> {
        for public in [true, false] {
            let (old, _, admin) = names(public);
            // 每个已知条目已完成；未知旧键留作失败证据，禁止整前缀盲删。 / Each known entry has been completed; the unknown old key is left as evidence of failure, and the blind deletion of the whole prefix is prohibited.
            let version = prefix(old, b":__STORAGE_VERSION__:");
            sp_io::storage::clear(&version);
            let mut old_prefix = sp_io::hashing::twox_128(old).to_vec();
            frame_support::ensure!(
                !sp_io::storage::next_key(&old_prefix).is_some_and(|k| k.starts_with(&old_prefix)),
                invalid()
            );
            old_prefix = sp_io::hashing::twox_128(admin).to_vec();
            frame_support::ensure!(
                !sp_io::storage::next_key(&old_prefix).is_some_and(|k| k.starts_with(&old_prefix)),
                invalid()
            );
        }
        Self::add_founder_assignments(&mut progress.counts)?;
        // 冻结布局的既有转换已经写十字段，直接记录v2，不能再按v9六字段补齐。 / Existing frozen-layout conversion already writes ten fields; record v2 directly.
        StorageVersion::new(NAME_VERSION).put::<PublicEntity>();
        StorageVersion::new(NAME_VERSION).put::<PrivateEntity>();
        unhashed::put(
            NAME_RESULT,
            &[progress.counts.public, progress.counts.private],
        );
        unhashed::put(RESULT, &progress.counts);
        unhashed::kill(PROGRESS);
        Ok(())
    }

    /// 补齐本次明确接替的七个岗位；五条原任职保留，人员及当前钱包取链上真源。 / Make up for the seven positions clearly taken over this time; five original positions are retained, and the personnel and current wallets are taken from the real source on the chain.
    fn add_founder_assignments(counts: &mut Counts) -> Result<(), DispatchError> {
        use primitives::cid::country::{citizenchain, country_cb::COUNTRY_CB};
        use primitives::governance_skeleton::{
            federal_registry_institution, fixed_institutions, province_commissioner_role_code,
            ROLE_CODE_CHIEF_JUSTICE, ROLE_CODE_COMMITTEE_MEMBER, ROLE_CODE_CONSTITUTION_GUARD,
            ROLE_CODE_DEPUTY_CHIEF_JUSTICE, ROLE_CODE_JUSTICE,
        };
        let foundation = Cid::try_from(
            citizenchain::CITIZENCHAIN_FOUNDATION
                .cid_number
                .as_bytes()
                .to_vec(),
        )
        .map_err(|_| invalid())?;
        let key = storage_key(names(false).1, b"Institutions", &foundation);
        if !sp_io::storage::exists(&key) {
            return Ok(());
        }
        let info: entitybase::InstitutionInfo<BlockNumber, Name, Cid> = get(&key)?;
        let representative = info.legal_representative.ok_or_else(invalid)?;
        let person_cid = representative.person_cid;
        frame_support::ensure!(
            cid_code(&person_cid)? == *b"CTZN"
                && crate::Identity::person_account(&person_cid).is_some(),
            invalid()
        );
        let nrc = COUNTRY_CB
            .iter()
            .find(|entry| {
                institution_code_from_bytes(entry.cid_number.as_bytes())
                    == Some(primitives::cid::code::NRC)
            })
            .ok_or_else(invalid)?;
        let judicial = fixed_institutions()
            .into_iter()
            .find(|entry| entry.code == primitives::cid::code::NJD)
            .ok_or_else(invalid)?;
        // N01、G01、Z01、J01、J08、J09、J11各补一席，不改变固定席位或治理阈值。 / N01, G01, Z01, J01, J08, J09, J11 each make up one seat, and do not change the fixed seats or governance threshold.
        for (raw_cid, raw_role) in [
            (nrc.cid_number, ROLE_CODE_COMMITTEE_MEMBER.to_vec()),
            (
                federal_registry_institution().cid_number,
                province_commissioner_role_code(*b"GZ"),
            ),
            (
                federal_registry_institution().cid_number,
                province_commissioner_role_code(*b"ZS"),
            ),
            (judicial.cid_number, ROLE_CODE_CONSTITUTION_GUARD.to_vec()),
            (judicial.cid_number, ROLE_CODE_CHIEF_JUSTICE.to_vec()),
            (judicial.cid_number, ROLE_CODE_DEPUTY_CHIEF_JUSTICE.to_vec()),
            (judicial.cid_number, ROLE_CODE_JUSTICE.to_vec()),
        ] {
            let cid = Cid::try_from(raw_cid.as_bytes().to_vec()).map_err(|_| invalid())?;
            let role_code = RoleCode::try_from(raw_role).map_err(|_| invalid())?;
            let institution: entitybase::InstitutionInfo<BlockNumber, Name, Cid> =
                get(&storage_key(names(true).1, b"Institutions", &cid))?;
            let mut key = storage_key(names(true).1, b"InstitutionRoles", &cid);
            add_key(&mut key, &role_code);
            let role: Role = get(&key)?;
            frame_support::ensure!(
                role.cid_number == cid
                    && role.role_code == role_code
                    && !role.term_required
                    && role.role_status == entitybase::InstitutionRoleStatus::Active
                    && fixed_role_seats_by_identity(institution.institution_code, &cid, &role_code)
                        == Some(role.seats),
                invalid()
            );
            let mut key = storage_key(names(true).1, b"InstitutionRoleAssignments", &cid);
            add_key(&mut key, &role_code);
            let mut rows: Assignments = if sp_io::storage::exists(&key) {
                get(&key)?
            } else {
                Default::default()
            };
            frame_support::ensure!(
                rows.iter()
                    .all(|row| row.cid_number == cid && row.role_code == role_code)
                    && rows.len() < role.seats as usize
                    && !rows.iter().any(|row| row.person_cid == person_cid),
                invalid()
            );
            // 记录真实迁移区块及本链身份，不伪造区块0已有任职或另存钱包。 / Record the real migration block and the identity of this chain, and do not forge block 0 to be in office or save the wallet.
            let source_ref = (
                frame_system::Pallet::<Runtime>::block_hash(0),
                frame_system::Pallet::<Runtime>::block_number(),
            )
                .encode();
            rows.try_push(Assignment {
                cid_number: cid,
                person_cid: person_cid.clone(),
                role_code,
                term_start: 0,
                term_end: 0,
                assignment_source: entitybase::InstitutionAssignmentSource::Genesis,
                assignment_source_ref: source_ref.try_into().map_err(|_| invalid())?,
                assignment_status: entitybase::InstitutionAssignmentStatus::Active,
            })
            .map_err(|_| invalid())?;
            sp_io::storage::set(&key, &rows.encode());
            counts.assignments += 1;
        }
        Ok(())
    }

    /// 预读与完整处理分别计价。false表示只完成有界预读，游标不动，下块继续。 / Pre-reading and complete processing are charged separately. False means that only the bounded pre-reading is completed, the cursor does not move, and the next block continues.
    fn row_weight(progress: &Progress, remaining: Weight) -> Option<(Weight, bool)> {
        let table = progress.table;
        let db = RocksDbWeight::get();
        if table < PURGE {
            // V0证明包含来源值；预读前先保留完整有界来源及路径空间。 / V0 certificate contains source values; keep the complete bounded source and path space before pre-reading.
            // 不再把尚未发生的目标写入、人员查询一并当作预读门槛。 / No longer write the goals that have not yet occurred and take personnel inquiries as the pre-reading threshold.
            let probe = Weight::from_parts(150_000_000, MAX_ROW_BYTES as u64 + 65_536 + 1_024)
                .saturating_add(db.reads(2));
            if !probe.all_lte(remaining) {
                return None;
            }
            let (old, _, _) = names(table % 2 == 0);
            let name = TABLES[usize::from(table / 2)];
            let source = prefix(old, name);
            let cursor = progress.cursor.as_ref().map(|key| key.as_slice());
            let Some(key) = next_key(&source, cursor) else {
                return Some((probe, true));
            };
            let mut head = [0; 5];
            let Some(size) = sp_io::storage::read(&key, &mut head, 0) else {
                return Some((probe, true));
            };
            let peek = Weight::from_parts(
                150_000_000,
                65_536u64
                    .saturating_add(u64::from(size))
                    .saturating_add(2 * key.len() as u64),
            )
            .saturating_add(db.reads(2));
            if size as usize > MAX_ROW_BYTES {
                return Some((probe, true));
            }
            let cost = if name == b"InstitutionRoleAssignments" {
                let Ok(codec::Compact(count)) = codec::Compact::<u32>::decode(&mut head.as_slice())
                else {
                    return Some((peek, true));
                };
                if size as usize > MAX_LEGACY_ASSIGNMENT_BYTES || count > OLD_CAPACITY {
                    return Some((peek, true));
                }
                let people =
                    u64::from(count.saturating_sub(progress.offset).min(SEAT_BATCH as u32));
                Weight::from_parts(
                    150_000_000u64.saturating_add(20_000_000 * people),
                    1_024u64
                        .saturating_add(u64::from(size) * 2)
                        .saturating_add(2 * key.len() as u64)
                        .saturating_add(u64::from(progress.offset) * 32)
                        .saturating_add(15_000 * people),
                )
                .saturating_add(db.reads_writes(20 + 4 * people, 4))
            } else {
                // 逐行值和键按实际编码长度双份预留；同一来源长度探测/取值 / Line-by-line values and keys are reserved in duplicate according to the actual coding length; the same source length detection/value
                // 共享证明，附加路径按真实交叉核验种类预留，不按重复读取叠加。 / Share the certificate, and the additional path is reserved according to the real cross-verification type, and does not overlap according to the repeated reading.
                let (paths, reads) = match name {
                    b"Institutions" => (2_048u64, 24),
                    b"InstitutionAccounts" => (1_024, 15),
                    b"AccountRegisteredCid" => (512, 11),
                    b"InstitutionRolePermissions" => (512, 9),
                    _ => (256, 10),
                };
                Weight::from_parts(
                    240_000_000,
                    paths
                        .saturating_add(u64::from(size) * 2)
                        .saturating_add(2 * key.len() as u64),
                )
                .saturating_add(db.reads_writes(reads, 6))
            };
            return Some(if cost.all_lte(remaining) {
                (cost, true)
            } else {
                (peek, false)
            });
        }
        Some((
            if table == END {
                // 保留原PRC处理预留，补记由两席增至七席的五组机构/岗位/任职读取与写入。 / Keep the original PRC processing reservation, and make up for the reading and writing of five groups of institutions/posts/positions from two seats to seven seats.
                // 不扩大每块四分之一预算；CPU预留按原两席处理量保守扩展至七席。 / Do not expand the budget of a quarter of each block; the CPU reservation is conservatively expanded to seven seats according to the original two-seat processing capacity.
                Weight::from_parts(2_100_000_000, 1_200_000)
                    .saturating_add(db.reads_writes(143, 69))
            } else {
                Weight::from_parts(120_000_000, 64_000).saturating_add(db.reads_writes(2, 2))
            },
            true,
        ))
    }

    pub(crate) fn step_with_budget(budget: Weight) -> Weight {
        if sp_io::storage::exists(NAME_PROGRESS) {
            return Self::step_names(budget);
        }
        let db = RocksDbWeight::get();
        let base = Weight::from_parts(0, 65_536).saturating_add(db.reads_writes(1, 1));
        if !base.all_lte(budget) {
            return Weight::zero();
        }
        let Some(mut progress) = unhashed::get::<Progress>(PROGRESS) else {
            return db.reads(1);
        };
        let mut used = base;
        loop {
            let Some((cost, process)) = Self::row_weight(&progress, budget.saturating_sub(used))
            else {
                break;
            };
            if cost == Weight::zero() || !used.saturating_add(cost).all_lte(budget) {
                break;
            }
            used = used.saturating_add(cost);
            if !process {
                break;
            }
            let done = progress.table == END;
            let result: Result<(), DispatchError> = with_transaction(|| {
                let step = if done {
                    let state = core::mem::take(&mut progress);
                    Self::finish(state)
                } else {
                    Self::run_row(&mut progress).map(|()| unhashed::put(PROGRESS, &progress))
                };
                match step {
                    Ok(()) => TransactionOutcome::Commit(Ok(())),
                    Err(error) => TransactionOutcome::Rollback(Err(error)),
                }
            });
            if result.is_err() {
                sp_runtime::print(INVALID);
                // 游标和原始证据保留在失败批次之前。升级验收必须先用最终状态排演。 / The cursor and original evidence are kept before the failed batch. The upgrade acceptance must be rerealled in the final state first.
                break;
            }
            if done {
                crate::configs::AddPrcFeeSweepPermissions::on_runtime_upgrade();
                break;
            }
        }
        used
    }
}

impl OnRuntimeUpgrade for Institutions {
    fn on_runtime_upgrade() -> Weight {
        let db = RocksDbWeight::get();
        if Self::pending() {
            return db.reads(1);
        }
        let legacy = Self::legacy();
        Self::preflight_personal(legacy).expect("旧个人多签预检失败");
        if legacy || StorageVersion::get::<PublicEntity>() < StorageVersion::new(VERSION) {
            Self::preflight_proposals().expect("旧链执行状态预检失败");
        }
        let weight = db.reads(128 + u64::from(ACTIVE_CHECK_LIMIT) * 3);
        if !legacy {
            return weight.saturating_add(Self::begin_names());
        }
        // 新 Runtime 启动前即核验旧链已处于可迁移状态，避免旧活动提案被新逻辑消费。 / Before the new Runtime starts, it is verified that the old chain is in a migrable state to avoid the old activity proposal being consumed by the new logic.
        Self::preflight().expect("机构迁移前置检查失败");
        unhashed::put(PROGRESS, &Progress::default());
        weight.saturating_add(db.writes(1))
    }
}

impl MultiStepMigrator for Institutions {
    fn ongoing() -> bool {
        Self::pending()
    }

    fn step() -> Weight {
        let max = crate::configs::RuntimeBlockWeights::get().max_block;
        Self::step_with_budget(Weight::from_parts(max.ref_time() / 4, max.proof_size() / 4))
    }
}

// EVM 账户迁移扫描实体前缀。机构迁移完成前保留原游标，按既有钩子随后继续。 / EVM account migration scans the entity prefix. Keep the original cursor before the institutional migration is completed, and continue with the existing hook.
const EVM_DEFERRED: &[u8] = b":citizenchain:entity-migration:evm-deferred:v1";
pub struct EvmBackfill;

#[derive(Clone)]
pub(crate) struct CidBindingMigration {
    pub cid: identity::CidNumberBound,
    pub main: crate::AccountId,
    pub revision: u64,
    pub backups: [crate::AccountId; 2],
}

pub(crate) fn migrate_cid_bindings(
    entries: &[CidBindingMigration],
) -> Result<frame_support::weights::Weight, DispatchError> {
    use identity::{
        AccountIdByCid, BackupAccountsByCid, BindingRevisionByCid, CidByAccountId, CidCount,
        CidRecordStatus, CidRegistry,
    };

    let count = u64::try_from(entries.len()).map_err(|_| invalid())?;
    frame_support::ensure!(CidCount::<crate::Runtime>::get() == count, invalid());

    let mut seen_cids = alloc::collections::BTreeSet::new();
    let mut seen_accounts = alloc::collections::BTreeSet::new();
    let mut revisions = Vec::with_capacity(entries.len());
    for CidBindingMigration { cid, main, revision, backups } in entries {
        frame_support::ensure!(seen_cids.insert(cid), invalid());
        frame_support::ensure!(
            CidRegistry::<crate::Runtime>::get(cid)
                .is_some_and(|record| record.status == CidRecordStatus::Active && record.revoked_at.is_none()),
            invalid()
        );
        frame_support::ensure!(
            AccountIdByCid::<crate::Runtime>::get(cid).as_ref() == Some(main)
                && CidByAccountId::<crate::Runtime>::get(main).as_ref() == Some(cid),
            invalid()
        );
        frame_support::ensure!(!BackupAccountsByCid::<crate::Runtime>::contains_key(cid), invalid());
        for account in backups {
            frame_support::ensure!(
                seen_accounts.insert(account) && !CidByAccountId::<crate::Runtime>::contains_key(account),
                invalid()
            );
        }
        frame_support::ensure!(
            *revision > 0 && BindingRevisionByCid::<crate::Runtime>::get(cid) == Some(*revision),
            invalid()
        );
        revisions.push(revision.checked_add(1).ok_or_else(invalid)?);
    }

    for (CidBindingMigration { cid, backups, .. }, revision) in entries.iter().zip(revisions) {
        for account in backups {
            crate::Identity::register_binding_account(cid, account);
        }
        BackupAccountsByCid::<crate::Runtime>::insert(cid, backups);
        BindingRevisionByCid::<crate::Runtime>::insert(cid, revision);
    }

    Ok(<crate::Runtime as frame_system::Config>::DbWeight::get()
        .reads_writes(1u64.saturating_add(count.saturating_mul(7)), count.saturating_mul(4))
        .saturating_add(
            <<crate::Runtime as identity::Config>::OnAccountRegistered as Get<frame_support::weights::Weight>>::get()
                .saturating_mul(count.saturating_mul(2)),
        ))
}

impl OnRuntimeUpgrade for EvmBackfill {
    fn on_runtime_upgrade() -> Weight {
        if Institutions::pending() {
            unhashed::put(EVM_DEFERRED, &true);
            return RocksDbWeight::get().reads_writes(1, 1);
        }
        crate::evm_accounts::BackfillEvmAccounts::on_runtime_upgrade()
    }

    #[cfg(feature = "try-runtime")]
    fn pre_upgrade() -> Result<Vec<u8>, sp_runtime::TryRuntimeError> {
        if Institutions::pending() || Institutions::legacy() {
            return Ok(None::<Vec<u8>>.encode());
        }
        let state = crate::evm_accounts::BackfillEvmAccounts::pre_upgrade()?;
        Ok(Some(state).encode())
    }

    #[cfg(feature = "try-runtime")]
    fn post_upgrade(state: Vec<u8>) -> Result<(), sp_runtime::TryRuntimeError> {
        let state = Option::<Vec<u8>>::decode_all(&mut state.as_slice())
            .map_err(|_| "EVM 回填预检状态无效")?;
        match state {
            Some(state) => crate::evm_accounts::BackfillEvmAccounts::post_upgrade(state),
            None if sp_io::storage::exists(EVM_DEFERRED) => Ok(()),
            None => Err("EVM 回填尚未安排到机构迁移之后".into()),
        }
    }
}

impl frame_support::traits::PostInherents for EvmBackfill {
    fn post_inherents() {
        let overhead = RocksDbWeight::get().reads(2);
        crate::System::register_extra_weight_unchecked(
            overhead,
            frame_support::dispatch::DispatchClass::Mandatory,
        );
        if Institutions::pending() {
            let used = Institutions::step();
            crate::System::register_extra_weight_unchecked(
                used,
                frame_support::dispatch::DispatchClass::Mandatory,
            );
            if Institutions::pending() {
                return;
            }
        }
        if sp_io::storage::exists(EVM_DEFERRED) {
            unhashed::kill(EVM_DEFERRED);
            let used = crate::evm_accounts::BackfillEvmAccounts::on_runtime_upgrade()
                .saturating_add(RocksDbWeight::get().reads_writes(2, 1));
            crate::System::register_extra_weight_unchecked(
                used,
                frame_support::dispatch::DispatchClass::Mandatory,
            );
        } else {
            <crate::evm_accounts::BackfillEvmAccounts as frame_support::traits::PostInherents>::post_inherents();
        }
    }
}
