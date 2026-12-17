//! 维护CID及账户绑定、投票参选身份和人口快照，执行注册局授权写入。 / Maintain CID and account binding, voting identity and population snapshots, and execute the authorization of the registry to write.

#![cfg_attr(not(feature = "std"), no_std)]

extern crate alloc;

pub use pallet::*;
#[cfg(feature = "runtime-benchmarks")]
#[path = "../tests/benchmarks.rs"]
mod benchmarks;
mod qualify;
pub mod weights;

use alloc::vec::Vec;
use codec::{Decode, DecodeWithMemTracking, Encode, MaxEncodedLen};
use frame_support::pallet_prelude::ConstU32;
use frame_support::BoundedVec;
use scale_info::TypeInfo;
use sp_io::hashing::blake2_256;
use sp_runtime::Debug;

use core::marker::PhantomData;

/// CID 的有效身份等级。投票和竞选记录优先于独立的实名登记记录。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum IdentityStage {
    Anonymous,
    RealName,
    Voting,
    Candidate,
}

impl IdentityStage {
    pub const fn from_records(real_name: bool, voting: bool, candidate: bool) -> Self {
        if candidate {
            Self::Candidate
        } else if voting {
            Self::Voting
        } else if real_name {
            Self::RealName
        } else {
            Self::Anonymous
        }
    }

    pub fn can_upgrade_to(self, target: Self) -> bool {
        self < target
    }
}

pub type CidNumberBound = BoundedVec<u8, ConstU32<32>>;
pub type AreaCodeBound = BoundedVec<u8, ConstU32<16>>;
pub type RoleCodeBound = BoundedVec<u8, ConstU32<64>>;

/// 占号、注册局换绑和身份写入授权的最长有效期。 / Maximum lifetime for occupancy, registrar rebinding and identity authorizations.
pub const MAX_CID_AUTHORIZATION_LIFETIME_SECS: u64 =
    genesis::sign::QR_SIGN_REQUEST_LIFETIME_SECS;

#[derive(Clone, Copy, Encode, Decode, DecodeWithMemTracking, Eq, PartialEq, Debug, TypeInfo, MaxEncodedLen)]
pub enum CidSlot {
    Main,
    First,
    Second,
}

impl CidSlot {
    fn index(self) -> usize {
        match self { Self::Main => 0, Self::First => 1, Self::Second => 2 }
    }
}

#[derive(Clone, Copy, Encode, Decode, DecodeWithMemTracking, Eq, PartialEq, Debug, TypeInfo, MaxEncodedLen)]
pub enum RebindMode {
    #[codec(index = 1)]
    SelfSigned,
    #[codec(index = 2)]
    DualSigned,
}

#[derive(Clone, Encode, Decode, DecodeWithMemTracking, Eq, PartialEq, Debug, TypeInfo, MaxEncodedLen)]
pub struct CidRebindAuthorization<Hash, AccountId> {
    pub genesis_hash: Hash,
    pub cid_number: CidNumberBound,
    pub slot: CidSlot,
    pub current_account_id: AccountId,
    pub new_account_id: AccountId,
    pub accounts: [Option<AccountId>; 3],
    pub expires_at: u64,
}

#[derive(Clone, Encode, Decode, DecodeWithMemTracking, Eq, PartialEq, Debug, TypeInfo, MaxEncodedLen)]
pub struct SelfRebindAuthorization<Hash, AccountId> {
    pub mode: RebindMode,
    pub genesis_hash: Hash,
    pub cid_number: CidNumberBound,
    pub slot: CidSlot,
    pub current_account_id: AccountId,
    pub new_account_id: AccountId,
    pub accounts: [Option<AccountId>; 3],
    pub expires_at: u64,
}

#[derive(Clone, Encode, Decode, DecodeWithMemTracking, Eq, PartialEq, Debug, TypeInfo, MaxEncodedLen)]
pub struct CidOccupyAuthorization<Hash, AccountId> {
    pub genesis_hash: Hash,
    pub cid_number: CidNumberBound,
    pub accounts: [AccountId; 3],
    pub add_backups: bool,
    pub expires_at: u64,
}

/// 自助占号(公民本人、无注册局)时写入 `CidRecord.registrar_cid_number` 的 sentinel。 / Write the sentinel of `CidRecord.registrar_cid_number` when self-occupying the number (citizen himself, no registry).
/// 区别于注册局代占(存注册局机构 CID);自助记录 registrar = `SELF`、居住地空。 / It is different from the registrar's occupation (deposit in the registry CID); self-service record registrar = `SELF`, the place of residence is empty.
pub const SELF_OCCUPY_REGISTRAR: &[u8] = b"SELF";
/// 公民姓、名各自的最大字节数；与管理员人员姓名字段保持一致。 / The maximum number of bytes of citizens' surnames and first names; consistent with the administrator's name field.
pub const PERSON_NAME_MAX_BYTES: u32 = 128;
/// 姓。结构本身已经限定公民语义，字段和类型都不再重复增加 `citizen_` 前缀。 / Surname. The structure itself has defined the semantics of citizens, and the fields and types no longer repeatedly add the `citizen_` prefix.
pub type FamilyName = BoundedVec<u8, ConstU32<PERSON_NAME_MAX_BYTES>>;
/// 名。与 `family_name` 分开保存，不生成或存储合并姓名。 / Name. Save it separately from `family_name`, and do not generate or store the merged name.
pub type GivenName = BoundedVec<u8, ConstU32<PERSON_NAME_MAX_BYTES>>;
pub const MIN_ONCHAIN_CITIZEN_AGE_YEARS: u8 = 16;

/// 从 Runtime 最大区块权重派生公民人口日期维护的独立预算。 / The independent budget for the maintenance of the citizen population date is derived from the maximum block weight of Runtime.
///
/// 日期推进只使用 `on_idle` 的剩余权重，并进一步受本预算、每日转换数量和推进天数 / Date promotion only uses the remaining weight of `on_idle`, and is further subject to this budget, the number of daily conversions and the number of days of promotion.
/// 三重上限约束，避免集中到期的人口变化挤占业务交易。 / Triple upper limit constraints to avoid crowded business transactions due to population changes.
pub struct PopulationMaintenanceWeightFraction<T, const DIVISOR: u64>(PhantomData<T>);

impl<T: frame_system::Config, const DIVISOR: u64>
    frame_support::traits::Get<frame_support::weights::Weight>
    for PopulationMaintenanceWeightFraction<T, DIVISOR>
{
    fn get() -> frame_support::weights::Weight {
        let divisor = DIVISOR.max(1);
        let max = <T as frame_system::Config>::BlockWeights::get().max_block;
        frame_support::weights::Weight::from_parts(
            max.ref_time() / divisor,
            max.proof_size() / divisor,
        )
    }
}

/// CID 占号登记状态:吊销走墓碑,存储项永不删除、号码永不复用。 / CID account registration status: the tombstone is revoked, the storage items will never be deleted, and the number will never be reused.
#[derive(
    Clone,
    Copy,
    Encode,
    Decode,
    DecodeWithMemTracking,
    Eq,
    PartialEq,
    Debug,
    TypeInfo,
    MaxEncodedLen,
)]
#[repr(u8)]
pub enum CidRecordStatus {
    Active = 0,
    Revoked = 1,
}

/// CID 占号登记记录:链上写入时原子查重的唯一仲裁真源。 / CID number registration record: the only arbitration source for atomic weighting when written on the chain.
///
/// 只含号码归属与承诺哈希,不含姓名生日等隐私;居住地码用于吊销时的 / It only contains the number attribution and commitment hash, excluding privacy such as name, birthday, etc.; the residence code is used for cancellation.
/// 注册局作用域授权;承诺哈希用于建档落库失败后的幂等续用识别。 / Registrar-scope authorization; the commitment hash identifies idempotent retries after a failure to persist the local record.
#[derive(
    Clone, Encode, Decode, DecodeWithMemTracking, Eq, PartialEq, Debug, TypeInfo, MaxEncodedLen,
)]
pub struct CidRecord<BlockNumber> {
    /// 首次成功办理占号或身份登记的注册局机构 CID；自助占号尚未归属时为 SELF。 / Registry CID of the first successful number or identity registration, or SELF while unassigned.
    pub registrar_cid_number: CidNumberBound,
    pub commitment: [u8; 32],
    pub residence_province_code: AreaCodeBound,
    pub residence_city_code: AreaCodeBound,
    pub status: CidRecordStatus,
    pub registered_at: BlockNumber,
    pub revoked_at: Option<BlockNumber>,
}

/// days since 1970-01-01 → 公历 (年, 月, 日)。 / Days since 1970-01-01 → Gregorian calendar (year, month, day).
///
/// Howard Hinnant civil-from-days 整数算法,与 chrono 等价;no_std 下自带, / Howard Hinnant civil-from-days integer algorithm, equivalent to chrono; self-contained under no_std,
/// 供护照有效期(YYYYMMDD)与链上时间戳比对。 / For the passport validity period (YYYYMMDD) to be compared with the time stamp on the chain.
pub fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let year = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let year = if month <= 2 { year + 1 } else { year };
    (year, month, day)
}

#[derive(
    Clone,
    Copy,
    Encode,
    Decode,
    DecodeWithMemTracking,
    Eq,
    PartialEq,
    Debug,
    TypeInfo,
    MaxEncodedLen,
)]
#[repr(u8)]
#[derive(Default)]
pub enum CitizenStatus {
    #[default]
    Normal = 0,
    Revoked = 1,
}

/// 公民性别(参选身份公开档案字段)。 / Citizen gender (identity disclosure file field).
#[derive(
    Clone,
    Copy,
    Encode,
    Decode,
    DecodeWithMemTracking,
    Eq,
    PartialEq,
    Debug,
    TypeInfo,
    MaxEncodedLen,
)]
#[repr(u8)]
pub enum CitizenSex {
    Male = 0,
    Female = 1,
}

#[derive(
    Clone,
    Copy,
    Encode,
    Decode,
    DecodeWithMemTracking,
    Eq,
    PartialEq,
    Debug,
    TypeInfo,
    MaxEncodedLen,
)]
#[repr(u8)]
pub enum CitizenIdentityLevel {
    Voting = 1,
    Candidate = 2,
    RealName = 3,
}

/// 公民授权主体。 / The subject of citizen authorization.
///
/// 公民 CID 与账户必须同时匹配 `identity` 的有效双向绑定：CID 是唯一 / The citizen CID and the account must match the valid two-way binding of `identity` at the same time: CID is unique
/// 身份主键并承载身份权益，当前账户只证明本次操作获得该 CID 控制者授权。 / The identity primary key and carries the identity rights and interests. The current account only proves that this operation is authorized by the CID controller.
/// 本结构只在读取时构造，不作为新的身份或权限 Storage。 / This structure is only constructed when reading, and is not used as a new identity or permission Storage.
#[derive(
    Clone, Encode, Decode, DecodeWithMemTracking, Eq, PartialEq, Debug, TypeInfo, MaxEncodedLen,
)]
pub struct CitizenSubject<AccountId> {
    /// 公民 CID 号；由本模块保存的有效身份提供，消费方不得自行生成或修改。 / Citizen CID number; provided by the valid identity saved in this module, the consumer shall not generate or modify it by itself.
    pub cid_number: CidNumberBound,
    /// 公民账户；用于验证签名，并与 `cid_number` 共同确认公民主体。 / Citizen account; used to verify the signature and confirm the citizen subject together with `cid_number`.
    pub account_id: AccountId,
}

#[derive(
    Clone, Encode, Decode, DecodeWithMemTracking, Eq, PartialEq, Debug, TypeInfo, MaxEncodedLen,
)]
pub struct RealNameIdentityPayload<AccountId> {
    pub cid_number: CidNumberBound,
    /// 本次实名授权所选的当前绑定钱包。
    pub account_id: AccountId,
    pub registrar_cid_number: CidNumberBound,
    pub archive_commitment: [u8; 32],
    pub residence_province_code: AreaCodeBound,
    pub residence_city_code: AreaCodeBound,
}

#[derive(
    Clone, Encode, Decode, DecodeWithMemTracking, Eq, PartialEq, Debug, TypeInfo, MaxEncodedLen,
)]
pub struct VotingIdentityPayload<AccountId> {
    pub cid_number: CidNumberBound,
    pub account_id: AccountId,
    pub passport_valid_from: u32,
    pub passport_valid_until: u32,
    pub citizen_status: CitizenStatus,
    pub residence_province_code: AreaCodeBound,
    pub residence_city_code: AreaCodeBound,
    pub residence_town_code: AreaCodeBound,
}

#[derive(
    Clone, Encode, Decode, DecodeWithMemTracking, Eq, PartialEq, Debug, TypeInfo, MaxEncodedLen,
)]
pub struct CandidateIdentityPayload<AccountId> {
    /// 公民的完整投票身份载荷；竞选身份必须建立在有效投票身份之上。 / The full voting status of citizens; the campaign status must be based on the valid voting status.
    pub voting: VotingIdentityPayload<AccountId>,
    /// 出生省级行政区代码；表示出生地，不表示当前居住地。 / The provincial administrative code of birth indicates the place of birth, not the current place of residence.
    pub birth_province_code: AreaCodeBound,
    /// 出生市级行政区代码；表示出生地，不表示当前居住地。 / The code of the municipal administrative district of birth; indicates the place of birth, not the current place of residence.
    pub birth_city_code: AreaCodeBound,
    /// 出生镇级行政区代码；表示出生地，不表示当前居住地。 / The code of the township-level administrative district of birth; indicates the place of birth, not the current place of residence.
    pub birth_town_code: AreaCodeBound,
    /// 姓；直接使用公民身份真源中的 `family_name`，不生成合并姓名。 / Surname; directly use `family_name` in the true source of citizenship, and do not generate a combined name.
    pub family_name: FamilyName,
    /// 名；直接使用公民身份真源中的 `given_name`，不生成合并姓名。 / Name; directly use the `given_name` in the true source of citizenship, and do not generate a combined name.
    pub given_name: GivenName,
    /// 公民性别；用于竞选资格校验和竞选信息展示。 / Citizen gender; used for campaign qualification check and campaign information display.
    pub citizen_sex: CitizenSex,
    /// 出生日期(YYYYMMDD 整数)。仅竞选身份携带,写入后不可修改; / Date of birth (YYYYMMDD integer). Only carry the campaign identity, and cannot be modified after writing;
    /// 链上凭此实时计算竞选公民年龄(见 `candidate_age`)。 / Calculate the age of candidate citizens in real time on the chain (see `candidate_age`).
    pub birth_date: u32,
}

/// 公民对本次身份写入的同意授权；四端共用，字段声明顺序即 SCALE 协议顺序。 / Citizens agree to authorize this identity entry; the four ends are shared, and the order of field declaration is the SCALE protocol order.
///
/// `genesis_hash` 由链上注入，锁定授权只对本链有效； / `genesis_hash` is injected on the chain, and the pinned authorization is only valid for this chain;
/// `expected_identity_version` 必须等于该 CID 当前身份版本，锁死历史载荷回滚； / `expected_identity_version` must be equal to the current identity version of the CID, and the historical load rollback is locked;
/// `expires_at` 为 Unix 秒，上限 [`MAX_CID_AUTHORIZATION_LIFETIME_SECS`]。 / `expires_at` is Unix seconds, and the upper limit is [`MAX_CID_AUTHORIZATION_LIFETIME_SECS`].
#[derive(
    Clone, Encode, Decode, DecodeWithMemTracking, Eq, PartialEq, Debug, TypeInfo, MaxEncodedLen,
)]
pub struct CitizenIdentityAuthorization<Hash, Payload> {
    pub genesis_hash: Hash,
    pub payload: Payload,
    pub expected_identity_version: u64,
    /// Unix 秒；必须晚于当前链上时间，且不得超过当前时间 600 秒。 / Unix seconds; must be later than the current on-chain time, and must not exceed 600 seconds in the current time.
    pub expires_at: u64,
}

#[derive(
    Clone, Encode, Decode, DecodeWithMemTracking, Eq, PartialEq, Debug, TypeInfo, MaxEncodedLen,
)]
pub struct VotingIdentity<BlockNumber> {
    pub passport_valid_from: u32,
    pub passport_valid_until: u32,
    pub citizen_status: CitizenStatus,
    pub residence_province_code: AreaCodeBound,
    pub residence_city_code: AreaCodeBound,
    pub residence_town_code: AreaCodeBound,
    pub updated_at: BlockNumber,
}

#[derive(
    Clone, Encode, Decode, DecodeWithMemTracking, Eq, PartialEq, Debug, TypeInfo, MaxEncodedLen,
)]
pub struct CandidateIdentity<BlockNumber> {
    /// 生成该竞选身份时采用的出生省级行政区代码。 / The provincial administrative district code of birth used to generate the campaign identity.
    pub birth_province_code: AreaCodeBound,
    /// 生成该竞选身份时采用的出生市级行政区代码。 / The city-level administrative district code of birth used to generate the campaign status.
    pub birth_city_code: AreaCodeBound,
    /// 生成该竞选身份时采用的出生镇级行政区代码。 / The birth town-level administrative district code used to generate the campaign identity.
    pub birth_town_code: AreaCodeBound,
    /// 生成该竞选身份时采用的姓。 / The surname used to generate the campaign identity.
    pub family_name: FamilyName,
    /// 生成该竞选身份时采用的名。 / The name used to generate the campaign identity.
    pub given_name: GivenName,
    /// 生成该竞选身份时采用的公民性别。 / The gender of the citizen used to generate the campaign identity.
    pub citizen_sex: CitizenSex,
    /// 出生日期(YYYYMMDD 整数),写一次即锁定,后续更新不得变更。 / Date of birth (YYYYMMDD integer), write once and pinned, and subsequent updates cannot be changed.
    pub birth_date: u32,
    /// 最近一次写入或更新该竞选身份的区块号；不代表现实世界时间。 / The block number that was last written or updated to the campaign identity; it does not represent real-world time.
    pub updated_at: BlockNumber,
}

#[derive(
    Clone, Encode, Decode, DecodeWithMemTracking, Eq, PartialEq, Debug, TypeInfo, MaxEncodedLen,
)]
pub enum PopulationScope {
    Country,
    Province(AreaCodeBound),
    City(AreaCodeBound, AreaCodeBound),
    Town(AreaCodeBound, AreaCodeBound, AreaCodeBound),
}

#[derive(
    Clone, Encode, Decode, DecodeWithMemTracking, Eq, PartialEq, Debug, TypeInfo, MaxEncodedLen,
)]
pub struct PopulationData {
    pub scope: PopulationScope,
    pub eligible_total: u64,
    /// 读取人口数据时已经提交的最后一个身份资格版本。 / The last version of identity qualification that has been submitted when reading the population data.
    pub eligibility_revision: u64,
    /// 读取人口数据时的 UTC+8 日期，投票引擎据此冻结护照判定日期。 / The UTC+8 date when reading the population data, the voting engine freezes the passport judgment date accordingly.
    /// 该人口数据用于资格历史判定的 UTC+8 日期；本字段不是身份模块快照标识。 / The population data is used for the UTC+8 date of qualification history; this field is not the snapshot identification of the identity module.
    pub eligibility_date: u32,
}

/// 护照日期变化对四级有效人口的影响。 / The impact of the change of passport date on the fourth-level effective population.
#[derive(
    Clone,
    Copy,
    Encode,
    Decode,
    DecodeWithMemTracking,
    Eq,
    PartialEq,
    Debug,
    TypeInfo,
    MaxEncodedLen,
)]
#[repr(u8)]
pub enum PopulationTransitionKind {
    /// 护照从本日开始生效，满足其他身份条件时加入四级人口。 / The passport will take effect from today, and you can join the fourth-level population when you meet other identity conditions.
    Activate = 0,
    /// 护照有效期已于前一日结束，满足同一身份 revision 时退出四级人口。 / The validity period of the passport has expired on the previous day, and the fourth-level population will be withdrawn when the same identity revision is met.
    Deactivate = 1,
}

/// 单个永久 CID 的日期人口转换项。 / Date population conversion of a single permanent CID.
///
/// 只保存 CID、身份 revision 和转换种类；账户、姓名、居住地和身份全文继续从 / Only save CID, identity revision and conversion type; the full text of the account, name, place of residence and identity continues from
/// `identity` 唯一真源读取，不在日期队列重复保存。 / `identity` is the only true source read, and it is not saved repeatedly in the date queue.
#[derive(
    Clone, Encode, Decode, DecodeWithMemTracking, Eq, PartialEq, Debug, TypeInfo, MaxEncodedLen,
)]
pub struct PopulationTransition {
    pub cid_number: CidNumberBound,
    pub eligibility_revision: u64,
    pub transition_kind: PopulationTransitionKind,
}

/// 四级人口维护发现的不可恢复不变量错误。 / Unrecoverable invariant errors found in the fourth-level population maintenance.
///
/// 一旦写入故障状态，人口读取和身份人口变更全部 fail-closed；本模块不提供管理员 / Once the write fails, the population reading and identity population changes are all fail-closed; this module does not provide administrators.
/// 清除入口，防止绕过链上人口真源。 / Clear the entrance to prevent bypassing the true source of population on the chain.
#[derive(
    Clone,
    Copy,
    Encode,
    Decode,
    DecodeWithMemTracking,
    Eq,
    PartialEq,
    Debug,
    TypeInfo,
    MaxEncodedLen,
)]
#[repr(u8)]
pub enum PopulationFault {
    DateMovedBackwards = 0,
    InvalidReadyDate = 1,
    CounterOverflow = 2,
    CounterUnderflow = 3,
    MissingTransition = 4,
}

/// 单个账户的一段不可变投票资格历史。 / An immummable voting qualification history of a single account.
///
/// 全局 revision 区分同一区块内的多次身份写入；`valid_until_revision` 为开区间上界。 / Global revision distinguishes multiple identity writes in the same block; `valid_until_revision` is the upper boundary of the open interval.
/// 公投按 snapshot revision 二分定位版本，不依赖投票时的当前身份。 / The referendum is based on the snapshot revision binary positioning version, which does not depend on the current identity at the time of voting.
#[derive(
    Clone, Encode, Decode, DecodeWithMemTracking, Eq, PartialEq, Debug, TypeInfo, MaxEncodedLen,
)]
pub struct VotingEligibilityVersion<BlockNumber> {
    pub identity: VotingIdentity<BlockNumber>,
    pub valid_from_revision: u64,
    pub valid_until_revision: Option<u64>,
}

/// Polkadot SDK 官方 benchmark helper 模式：在 benchmark externalities 的临时 / Polkadot SDK official benchmark helper mode: temporary in benchmark externalities
/// keystore 中生成 sr25519 签名者并签署真实消息。helper 只能准备计时区间外的夹具， / Generate sr25519 signers in keystore and sign real messages. Helper can only prepare fixtures outside the timing interval,
/// 不得改变正式验签结果。 / The official signature verification result shall not be changed.
#[cfg(feature = "runtime-benchmarks")]
pub trait BenchmarkHelper<AccountId, Signature> {
    fn signer() -> (sp_core::sr25519::Public, AccountId);
    fn sign(signer: &sp_core::sr25519::Public, message: &[u8]) -> Signature;

    fn registration_wallet(seed: u8) -> AccountId;
    fn registration_sign(seed: u8, message: &[u8], envelope: bool) -> Signature;
}

pub trait CitizenIdentityAuthority<AccountId, Signature> {
    fn can_manage_voting_identity(
        registrar: &AccountId,
        actor_cid_number: &[u8],
        actor_role_code: &[u8],
        residence_province_code: &[u8],
        residence_city_code: &[u8],
        level: CitizenIdentityLevel,
        action_code: u32,
    ) -> bool;

    fn verify_citizen_signature(
        account_id: &AccountId,
        payload: &[u8],
        signature: &Signature,
    ) -> bool;

    fn verify_registration_signature(
        account_id: &AccountId,
        payload: &[u8],
        signature: &Signature,
    ) -> bool {
        Self::verify_citizen_signature(account_id, payload, signature)
    }

    /// 校验当前绑定账户对匿名 CID 自助换绑的授权签名(op_tag `OP_SIGN_CID_REBIND`); / Verify the authorization signature of the current binding account for anonymous CID self-service binding (op_tag `OP_SIGN_CID_REBIND`);
    /// 与 `verify_citizen_signature` 同 sr25519 校验、不同签名域(域分离防重放)。 / Check with `verify_citizen_signature` and sr25519, different signature domains (domain separation to prevent replay).
    fn verify_rebind_signature(
        account_id: &AccountId,
        payload: &[u8],
        signature: &Signature,
    ) -> bool;

    /// 匿名 CID 管理鉴权(注册局占号/换绑):任一在册注册局(CREG 市级 / FRG 省级) / Anonymous CID management authentication (registrar account number/re-binding): any registered registry (CREG municipal level / FRG provincial level)
    /// 持 identity 管理权即可,**不做辖区匹配**——CID 是全国号、匿名无省市归属。 / Just hold the identity management right, **do not do jurisdiction matching** - CID is the national number, anonymous and does not belong to provinces and cities.
    /// 与 `can_manage_voting_identity`(需居住地作用域精确匹配)分离。 / Separated from `can_manage_voting_identity` (needs accurate matching of the scope of residence).
    fn can_manage_anonymous_cid(
        registrar: &AccountId,
        actor_cid_number: &[u8],
        actor_role_code: &[u8],
        action_code: u32,
    ) -> bool;

    /// 校验用户对注册局首次绑定 [`CidOccupyAuthorization`] 的授权签名 / Verify the authorization signature of the user's first binding of the registry [`CidOccupyAuthorization`]
    /// (op_tag `OP_SIGN_CID_OCCUPY`)，证明新账户受控。 / (op_tag `OP_SIGN_CID_OCCUPY`), proves that the new account is under control.
    fn verify_occupy_signature(
        account_id: &AccountId,
        payload: &[u8],
        signature: &Signature,
    ) -> bool;

    /// 校验注册局代匿名或实名 CID 换绑时，新账户对 [`CidRebindAuthorization`] 的 / When the registry changes the binding on behalf of anonymous or real-name CID, the new account is [`CidRebindAuthorization`]'s
    /// 控制证明(op_tag `OP_SIGN_CID_REGISTRAR_REBIND`)；与占号域分离，防止跨动作重放。 / Control proof (op_tag `OP_SIGN_CID_REGISTRAR_REBIND`); separate from the accounting domain to prevent cross-action replay.
    fn verify_registrar_rebind_signature(
        account_id: &AccountId,
        payload: &[u8],
        signature: &Signature,
    ) -> bool;

    /// 为三钱包登记权重基准准备满员市注册局。
    #[cfg(feature = "runtime-benchmarks")]
    fn benchmark_registration_authority() -> Option<(
        AccountId,
        CidNumberBound,
        RoleCodeBound,
        AreaCodeBound,
        AreaCodeBound,
    )> {
        Self::benchmark_authority()
    }

    /// 为 FRAME benchmark 返回一组真实注册局岗位授权主体。 / Return a group of authorized subjects for real registry positions for FRAME benchmark.
    ///
    /// 具体 runtime 必须从其正式创世机构、岗位和任职目录选择主体；benchmark / The specific runtime must select the subject from its official creation body, position and service catalog; benchmark
    /// 只在计时区间外准备夹具，计时区间内仍走与生产一致的岗位授权读取。 / Only prepare fixtures outside the timing interval, and still read the post authorization consistent with the production within the timing interval.
    #[cfg(feature = "runtime-benchmarks")]
    fn benchmark_authority() -> Option<(
        AccountId,
        CidNumberBound,
        RoleCodeBound,
        AreaCodeBound,
        AreaCodeBound,
    )> {
        None
    }

    /// 调整 benchmark externalities 的链上时间；仅用于覆盖人口日期推进路径。 / Adjust the on-chain time of benchmark externalities; it is only used to cover the population date promotion path.
    #[cfg(feature = "runtime-benchmarks")]
    fn benchmark_set_timestamp(_timestamp_millis: u64) {}
}

impl<AccountId, Signature> CitizenIdentityAuthority<AccountId, Signature> for () {
    fn can_manage_voting_identity(
        _registrar: &AccountId,
        _actor_cid_number: &[u8],
        _actor_role_code: &[u8],
        _residence_province_code: &[u8],
        _residence_city_code: &[u8],
        _level: CitizenIdentityLevel,
        _action_code: u32,
    ) -> bool {
        false
    }

    fn verify_citizen_signature(
        _account_id: &AccountId,
        _payload: &[u8],
        _signature: &Signature,
    ) -> bool {
        false
    }

    fn verify_rebind_signature(
        _account_id: &AccountId,
        _payload: &[u8],
        _signature: &Signature,
    ) -> bool {
        false
    }

    fn can_manage_anonymous_cid(
        _registrar: &AccountId,
        _actor_cid_number: &[u8],
        _actor_role_code: &[u8],
        _action_code: u32,
    ) -> bool {
        false
    }

    fn verify_occupy_signature(
        _account_id: &AccountId,
        _payload: &[u8],
        _signature: &Signature,
    ) -> bool {
        false
    }

    fn verify_registrar_rebind_signature(
        _account_id: &AccountId,
        _payload: &[u8],
        _signature: &Signature,
    ) -> bool {
        false
    }
}

pub trait OnVotingIdentityRegistered<AccountId> {
    fn on_voting_identity_registered(_who: &AccountId, _cid_number: &CidNumberBound) {}
}

impl<AccountId> OnVotingIdentityRegistered<AccountId> for () {}

pub trait OnVotingIdentityRegisteredWeight {
    fn on_voting_identity_registered_weight() -> frame_support::weights::Weight {
        frame_support::weights::Weight::zero()
    }
}

impl OnVotingIdentityRegisteredWeight for () {}

pub trait CitizenIdentityProvider<AccountId> {
    /// 读取经过 CID 状态和 CID↔账户双向绑定校验的完整公民主体。 / Read the complete citizen subject that has been verified by CID status and CID↔ account two-way binding.
    fn citizen_subject(who: &AccountId) -> Option<CitizenSubject<AccountId>>;
    /// 返回当前日期在指定作用域内有效的完整投票公民主体。 / Return the full voting citizen subject valid within the specified scope on the current date.
    fn voting_subject(
        who: &AccountId,
        scope: &PopulationScope,
    ) -> Option<CitizenSubject<AccountId>>;
    /// 返回当前日期在指定作用域内有效的完整竞选公民主体。 / Return the complete campaign citizen subject valid within the specified scope on the current date.
    fn candidate_subject(
        who: &AccountId,
        scope: &PopulationScope,
    ) -> Option<CitizenSubject<AccountId>>;
    /// 只在四级人口已经完整推进到当前 UTC+8 日期时返回数据。 / The data will only be returned when the fourth-level population has fully advanced to the current UTC+8 date.
    fn population_data(scope: &PopulationScope) -> Option<PopulationData>;
    /// 按投票引擎冻结的人口数据返回完整投票公民主体。 / Return to the full voting citizen subject according to the population data frozen by the voting engine.
    fn voting_subject_at(
        who: &AccountId,
        population_data: &PopulationData,
    ) -> Option<CitizenSubject<AccountId>>;
}

impl<AccountId> CitizenIdentityProvider<AccountId> for () {
    fn citizen_subject(_who: &AccountId) -> Option<CitizenSubject<AccountId>> {
        None
    }

    fn voting_subject(
        _who: &AccountId,
        _scope: &PopulationScope,
    ) -> Option<CitizenSubject<AccountId>> {
        None
    }

    fn candidate_subject(
        _who: &AccountId,
        _scope: &PopulationScope,
    ) -> Option<CitizenSubject<AccountId>> {
        None
    }

    fn population_data(_scope: &PopulationScope) -> Option<PopulationData> {
        None
    }

    fn voting_subject_at(
        _who: &AccountId,
        _population_data: &PopulationData,
    ) -> Option<CitizenSubject<AccountId>> {
        None
    }
}

#[frame_support::pallet]
pub mod pallet {
    use super::*;
    use crate::weights::WeightInfo;
    use frame_support::{pallet_prelude::*, Blake2_128Concat};
    use frame_system::pallet_prelude::*;

    /// 创世链直接采用当前存储结构，不保留历史迁移或兼容分支。 / Genesis Chain directly adopts the current storage structure and does not retain historical migration or compatible branches.
    pub const STORAGE_VERSION: StorageVersion = StorageVersion::new(0);

    pub type SignatureOf<T> = BoundedVec<u8, <T as Config>::MaxCitizenSignatureLength>;

    #[pallet::config]
    pub trait Config: frame_system::Config {
        #[allow(deprecated)]
        type RuntimeEvent: From<Event<Self>> + IsType<<Self as frame_system::Config>::RuntimeEvent>;

        #[pallet::constant]
        type MaxCitizenSignatureLength: Get<u32>;

        type CitizenIdentityAuthority: CitizenIdentityAuthority<Self::AccountId, SignatureOf<Self>>;

        /// 绑定过程可能声明尚未入金的账户；也要登记其收款别名。 / Binding may declare an unfunded account; register its receive alias.
        type OnAccountRegistered: frame_support::traits::OnNewAccount<Self::AccountId> + Get<Weight>;

        /// 只负责为 FRAME benchmark 生成真实账户和签名，不参与生产鉴权。 / Only responsible for generating real accounts and signatures for FRAME benchmark, not participating in production authentication.
        #[cfg(feature = "runtime-benchmarks")]
        type BenchmarkHelper: BenchmarkHelper<Self::AccountId, SignatureOf<Self>>;

        type OnVotingIdentityRegistered: OnVotingIdentityRegistered<Self::AccountId>
            + OnVotingIdentityRegisteredWeight;

        /// 链上时间源(pallet-timestamp),用于投票时校验护照有效期窗口。 / The on-chain time source (pallet-timestamp) is used to check the passport validity window when voting.
        type TimeProvider: frame_support::traits::UnixTime;

        /// 单个区块最多推进的自然日数量；空日期同样受此上限保护。 / The maximum number of natural days promoted by a single block; empty dates are also protected by this upper limit.
        #[pallet::constant]
        type MaxPopulationDaysPerBlock: Get<u32>;

        /// 单个区块最多处理的护照生效或到期转换项数量。 / The maximum number of passport conversions in effect or expiration processed in a single block.
        #[pallet::constant]
        type MaxPopulationTransitionsPerBlock: Get<u32>;

        /// 人口日期维护在单个区块内可使用的独立最大权重。 / Population date maintenance is the independent maximum weight that can be used in a single block.
        type MaxPopulationMaintenanceWeightPerBlock: Get<frame_support::weights::Weight>;

        type WeightInfo: crate::weights::WeightInfo;
    }

    #[pallet::pallet]
    #[pallet::storage_version(STORAGE_VERSION)]
    pub struct Pallet<T>(_);

    /// 市注册局自规则启用以来的累计正式登记人数和首次达标名次。 / The cumulative number of official registrations of the Municipal Registration Bureau since the introduction of the rules and the first standard meeting.
    #[pallet::storage]
    pub type CityRegistryProgress<T: Config> =
        StorageMap<_, Blake2_128Concat, CidNumberBound, qualify::Progress, ValueQuery>;

    /// 全国已达标的市注册局数量。 / The number of municipal registration bureaus that have met the standards in the country.
    #[pallet::storage]
    pub type QualifiedCityCount<T> = StorageValue<_, u32, ValueQuery>;

    #[pallet::storage]
    /// 永久公民 CID 到投票身份。CID 是身份主键，账户不参与身份寻址。 / Permanent citizen CID to voting status. CID is the primary key of identity, and the account does not participate in identity addressing.
    pub type VotingIdentityByCid<T: Config> = StorageMap<
        _,
        Blake2_128Concat,
        CidNumberBound,
        VotingIdentity<BlockNumberFor<T>>,
        OptionQuery,
    >;

    /// 永久公民 CID 到竞选身份。更换签名账户不会搬迁竞选资料。 / Permanent citizenship CID to campaign status. Changing the signature account will not relocate the campaign materials.
    #[pallet::storage]
    pub type CandidateIdentityByCid<T: Config> = StorageMap<
        _,
        Blake2_128Concat,
        CidNumberBound,
        CandidateIdentity<BlockNumberFor<T>>,
        OptionQuery,
    >;

    /// 永久 CID 的主账户。 / The main account of the permanent CID.
    #[pallet::storage]
    pub type AccountIdByCid<T: Config> =
        StorageMap<_, Blake2_128Concat, CidNumberBound, T::AccountId, OptionQuery>;

    #[pallet::storage]
    pub type BackupAccountsByCid<T: Config> =
        StorageMap<_, Blake2_128Concat, CidNumberBound, [T::AccountId; 2], OptionQuery>;

    /// 三个账户各自反查同一个永久 CID。 / All three signers resolve to the same permanent CID.
    #[pallet::storage]
    pub type CidByAccountId<T: Config> =
        StorageMap<_, Blake2_128Concat, T::AccountId, CidNumberBound, OptionQuery>;

    /// 有效期内已经消费的换绑授权。以到期时间段索引，过期后分批清理。
    #[pallet::storage]
    pub type ConsumedRebindProofs<T: Config> =
        StorageDoubleMap<_, Twox64Concat, u64, Blake2_128Concat, [u8; 32], (), OptionQuery>;

    #[pallet::storage]
    pub type RebindPruneBucket<T: Config> = StorageValue<_, u64, OptionQuery>;

    /// 迁移期间分块清理退役的键空间，清空后移除此标记。
    #[pallet::storage]
    pub type RetiredBindingKeysPending<T: Config> = StorageValue<_, bool, ValueQuery>;

    /// CID 占号登记表:发号全局唯一的链上真源(占号先行,墓碑不删除)。 / CID account registration form: the only real source on the chain in the global issuance of the number (the account first, the tombstone is not deleted).
    #[pallet::storage]
    pub type CidRegistry<T: Config> =
        StorageMap<_, Blake2_128Concat, CidNumberBound, CidRecord<BlockNumberFor<T>>, OptionQuery>;

    /// 实名认证成功保存档案承诺。以独立键保存，兼容旧 CID 记录编码。
    #[pallet::storage]
    pub type RealNameIdentityByCid<T: Config> =
        StorageMap<_, Blake2_128Concat, CidNumberBound, [u8; 32], OptionQuery>;

    /// 当前有效(Active)CID 数量:占号 +1、吊销 −1,恒等于 `CidRegistry` 里 Active 记录数。 / The number of current valid (Active) CID: occupant number +1, cancellation −1, which is always equal to the number of Active records in `CidRegistry`.
    ///
    /// `CidRegistry` 保留吊销墓碑,直接数键会把墓碑一起算进去;本计数只反映当前有效号, / `CidRegistry` retains the revocation of the tombstone, and the direct count key will count the tombstone together; this count only reflects the current valid number,
    /// 且是定长单值,避免为了拿一个数字去做全表前缀扫描。 / And it is a fixed-length single value to avoid scanning the prefix of the whole table in order to take a number.
    #[pallet::storage]
    pub type CidCount<T> = StorageValue<_, u64, ValueQuery>;

    #[pallet::storage]
    pub type CountryVotingCount<T> = StorageValue<_, u64, ValueQuery>;

    #[pallet::storage]
    pub type ProvinceVotingCount<T: Config> =
        StorageMap<_, Blake2_128Concat, AreaCodeBound, u64, ValueQuery>;

    #[pallet::storage]
    pub type CityVotingCount<T: Config> =
        StorageMap<_, Blake2_128Concat, (AreaCodeBound, AreaCodeBound), u64, ValueQuery>;

    #[pallet::storage]
    pub type TownVotingCount<T: Config> = StorageMap<
        _,
        Blake2_128Concat,
        (AreaCodeBound, AreaCodeBound, AreaCodeBound),
        u64,
        ValueQuery,
    >;

    /// 四级人口计数已经完整推进至的 UTC+8 日期；`0` 表示尚未初始化。 / The fourth-level population count has been fully advanced to the date of UTC+8; `0` means that it has not been initialized.
    #[pallet::storage]
    pub type PopulationReadyDate<T> = StorageValue<_, u32, ValueQuery>;

    /// 指定日期已经登记的转换项数量，同时作为该日期下一个顺序号。 / Specify the number of conversion items that have been registered on the date, and use it as the next sequence number on that date.
    #[pallet::storage]
    pub type PopulationTransitionCountByDate<T> =
        StorageMap<_, Blake2_128Concat, u32, u64, ValueQuery>;

    /// 指定日期尚未处理的第一个转换项顺序号。 / Specify the sequence number of the first conversion item that has not been processed on the specified date.
    #[pallet::storage]
    pub type PopulationTransitionCursorByDate<T> =
        StorageMap<_, Blake2_128Concat, u32, u64, ValueQuery>;

    /// `(UTC+8 日期, 日期内顺序号)` 到人口转换项。 / `(UTC+8 date, sequence number within the date)` to the population conversion item.
    #[pallet::storage]
    pub type PopulationTransitions<T> = StorageDoubleMap<
        _,
        Blake2_128Concat,
        u32,
        Blake2_128Concat,
        u64,
        PopulationTransition,
        OptionQuery,
    >;

    /// 人口维护故障；存在时身份人口变更和新人口快照均永久 fail-closed。 / Population maintenance failure; identity population changes and new population snapshots are permanently fail-closed when they exist.
    #[pallet::storage]
    pub type PopulationMaintenanceFault<T> = StorageValue<_, PopulationFault, OptionQuery>;

    /// 全局身份资格修订号。每次投票身份写入严格递增，用于冻结同区块交易顺序。 / Global identity qualification revision number. Each voting identity is written in strict increment, which is used to freeze the transaction order of the same block.
    #[pallet::storage]
    pub type NextEligibilityRevision<T> = StorageValue<_, u64, ValueQuery>;

    /// 单个永久 CID 的历史版本数量；版本索引为 0..count，支持按 revision 有界二分。 / The number of historical versions of a single permanent CID; the version index is 0..count, and it supports bounded division by revision.
    #[pallet::storage]
    pub type VotingEligibilityVersionCount<T: Config> =
        StorageMap<_, Blake2_128Concat, CidNumberBound, u64, ValueQuery>;

    /// 永久 CID 的不可变投票资格历史：(CID, 版本序号) → 资格区间。 / The immutable voting qualification history of permanent CID: (CID, version serial number) → qualification interval.
    #[pallet::storage]
    pub type VotingEligibilityVersions<T: Config> = StorageDoubleMap<
        _,
        Blake2_128Concat,
        CidNumberBound,
        Blake2_128Concat,
        u64,
        VotingEligibilityVersion<BlockNumberFor<T>>,
        OptionQuery,
    >;

    /// 创世身份绑定配置。 / Creation identity binding configuration.
    ///
    /// 每项依次为 `(cid_number, account_id, registrar_cid_number)`。创世只建立 / Each item is `(cid_number, account_id, registrar_cid_number)` in order. Creation only establishes
    /// Active CID 登记和 CID↔AccountId 双向闭环，不凭空生成投票或竞选身份。 / Active CID registration and CID↔AccountId are two-way closed-loop, and voting or campaign identity is not generated out of thin air.
    #[pallet::genesis_config]
    #[derive(frame_support::DefaultNoBound)]
    pub struct GenesisConfig<T: Config> {
        pub initial_cid_bindings: Vec<(CidNumberBound, T::AccountId, CidNumberBound)>,
    }

    #[pallet::genesis_build]
    impl<T: Config> BuildGenesisConfig for GenesisConfig<T> {
        fn build(&self) {
            for (index, (cid_number, account_id, registrar_cid_number)) in
                self.initial_cid_bindings.iter().enumerate()
            {
                assert!(!cid_number.is_empty(), "创世 CID 不能为空");
                assert!(
                    !registrar_cid_number.is_empty(),
                    "创世 CID 的登记来源不能为空"
                );
                Pallet::<T>::ensure_valid_self_registrable_cid(cid_number)
                    .expect("创世 CID 必须是合法的 CTZN 或 NATP 人主体号码");
                for (previous_cid, previous_account_id, _) in
                    self.initial_cid_bindings[..index].iter()
                {
                    assert!(previous_cid != cid_number, "创世 CID 不能重复");
                    assert!(
                        previous_account_id != account_id,
                        "创世 AccountId 不能绑定多个 CID"
                    );
                }
                assert!(
                    !CidRegistry::<T>::contains_key(cid_number),
                    "创世 CID 已存在登记记录"
                );
                assert!(
                    !AccountIdByCid::<T>::contains_key(cid_number),
                    "创世 CID 已存在账户绑定"
                );
                assert!(
                    !CidByAccountId::<T>::contains_key(account_id),
                    "创世 AccountId 已存在 CID 反向绑定"
                );

                let record = CidRecord {
                    registrar_cid_number: registrar_cid_number.clone(),
                    commitment: blake2_256(&account_id.encode()),
                    residence_province_code: AreaCodeBound::default(),
                    residence_city_code: AreaCodeBound::default(),
                    status: CidRecordStatus::Active,
                    registered_at: BlockNumberFor::<T>::default(),
                    revoked_at: None,
                };
                CidRegistry::<T>::insert(cid_number, record);
                AccountIdByCid::<T>::insert(cid_number, account_id);
                CidByAccountId::<T>::insert(account_id, cid_number);
                <T::OnAccountRegistered as frame_support::traits::OnNewAccount<T::AccountId>>::on_new_account(account_id);

            }
            // 创世登记全部是 Active(上面逐条断言过 CID 不重复),计数直接取条数。 / The creation registration is all Active (the assertions above are not repeated after CID), and the count is directly taken.
            CidCount::<T>::put(self.initial_cid_bindings.len() as u64);
        }
    }

    #[pallet::event]
    #[pallet::generate_deposit(pub(super) fn deposit_event)]
    pub enum Event<T: Config> {
        VotingIdentityRegistered {
            account_id: T::AccountId,
            cid_number: CidNumberBound,
        },
        VotingIdentityUpdated {
            account_id: T::AccountId,
            cid_number: CidNumberBound,
        },
        CandidateIdentityUpgraded {
            account_id: T::AccountId,
            cid_number: CidNumberBound,
        },
        CandidateIdentityUpdated {
            account_id: T::AccountId,
            cid_number: CidNumberBound,
        },
        CitizenIdentityRevoked {
            account_id: T::AccountId,
            cid_number: CidNumberBound,

        },
        CidOccupied {
            cid_number: CidNumberBound,
            registrar_cid_number: CidNumberBound,

        },
        /// 公民自助占号(匿名):本人自签占号 + 占即绑账户,无注册局、无公民档。 / Citizen self-service account (anonymous): I self-sign the account + occupy the account immediately, no registration office, no citizen file.
        CidSelfOccupied {
            cid_number: CidNumberBound,
            account_id: T::AccountId,

        },
        /// CID 完成换绑；业务数据仍由永久 CID 寻址。 / CID completes the rebinding; the business data is still addressed by the permanent CID.
        CidAccountIdRebound {
            cid_number: CidNumberBound,
            slot: CidSlot,
            previous_account_id: T::AccountId,
            new_account_id: T::AccountId,

        },
        CidRevoked {
            cid_number: CidNumberBound,

        },
        /// 四级人口已经完整推进至该 UTC+8 日期。 / The fourth-level population has been fully advanced to the UTC+8 date.
        PopulationDateReady { eligibility_date: u32 },
        /// 日期推进发现计数或日期不变量损坏，人口读取随即 fail-closed。 / Date advancement finds that the count or date invariant is damaged, and the population reading is immediately fail-closed.
        PopulationMaintenanceFaulted {
            eligibility_date: u32,
            fault: PopulationFault,
        },
        CidBackupsBound {
            cid_number: CidNumberBound,

        },
        RealNameIdentityRegistered {
            cid_number: CidNumberBound,
            registrar_cid_number: CidNumberBound,
            archive_commitment: [u8; 32],
        },
    }

    #[pallet::error]
    pub enum Error<T> {
        EmptyCidNumber,
        EmptyResidenceScope,
        EmptyBirthScope,
        EmptyFamilyName,
        EmptyGivenName,
        /// 出生日期非法(非 YYYYMMDD 或无法计算年龄)。 / The date of birth is illegal (not YYYYMMDD or the age cannot be calculated).
        InvalidBirthDate,
        /// 出生日期写入后不可修改,更新竞选身份时不得变更。 / The date of birth cannot be modified after it is written, and it cannot be changed when updating the campaign status.
        BirthDateImmutable,
        /// 出生省市镇、性别写入竞选档后不可修改(D4a:填后锁定)。 / The province, city, town and gender of birth cannot be modified after being written into the campaign file (D4a: pinned after filling in).
        CandidateProfileImmutable,
        InvalidDateRange,
        InvalidCitizenCode,
        UnauthorizedRegistrar,
        InvalidCitizenSignature,
        /// 注册局占号:用户对占号账户的授权签名无效。 / Registration account: The user's authorization signature of the account is invalid.
        InvalidOccupySignature,
        /// 竞选身份未达最低参选年龄；投票资格不设年龄门，本错误只用于竞选档。 / The campaign status has not reached the minimum age of election; there is no age gate for voting qualification, and this error is only used for the election file.
        UnderCandidateAge,
        /// 该永久 CID 已经建立投票身份；登记入口不得兼作更新入口。 / The permanent CID has established a voting status; the registration entrance shall not be used as an updated entrance.
        VotingIdentityAlreadyExists,
        /// 调用声明的身份版本不是该 CID 当前身份版本；旧签名重放与状态回滚在此拒死。 / The identity version of the call declaration is not the current identity version of the CID; the old signature replay and status rollback refuse to die here.
        IdentityVersionMismatch,
        /// CID 与入参账户不符合当前双向绑定。 / CID and the inbound account are not in line with the current two-way binding.
        CidAccountIdBindingMismatch,
        /// 入参账户已经绑定另一个永久 CID。 / The entry account has been bound to another permanent CID.
        AccountIdAlreadyBoundToAnotherCid,
        /// 自助换绑:该 CID 当前未绑定任何账户(号未占或已吊销)。 / Self-service binding: This CID is not currently bound to any account (the number is not occupied or has been revoked).
        NotBoundToAnyCid,
        DuplicateBindingAccount,
        RebindAccountIdUnchanged,
        /// 本次换绑授权已经消费。
        RebindAuthorizationConsumed,
        /// 换绑授权已过期，或 expires_at 不晚于当前链上时间。 / The binding authorization has expired, or expires_at is no later than the current time on the chain.
        CidAuthorizationExpired,
        /// CID 首次绑定或换绑授权有效期超过 600 秒。 / The validity of the first binding or rebinding authorization of CID is more than 600 seconds.
        CidAuthorizationLifetimeTooLong,
        /// 自助换绑:当前绑定账户的授权签名无效。 / Self-service binding: The authorization signature of the current binding account is invalid.
        InvalidRebindSignature,
        /// 注册局代换绑:新账户的控制证明签名无效。 / Registration Bureau replacement binding: The signature of the control certificate of the new account is invalid.
        InvalidRegistrarRebindSignature,
        CidNotFound,
        VotingIdentityNotFound,
        CidAlreadyOccupied,
        CidNotOccupied,
        CidAlreadyRevoked,
        /// 身份资格修订号达到 u64 上限。 / The identity qualification revision number has reached the u64 upper limit.
        EligibilityRevisionOverflow,
        /// 单个永久 CID 的身份历史版本数达到 u64 上限。 / The number of identity history versions of a single permanent CID reaches the u64 upper limit.
        EligibilityVersionOverflow,
        /// 四级人口尚未完整推进到当前 UTC+8 日期。 / The fourth-level population has not been fully advanced to the current UTC+8 date.
        PopulationDataNotReady,
        /// 四级人口维护已经进入故障状态。 / The fourth-level population maintenance has entered a malfunctioning state.
        PopulationMaintenanceFaulted,
        /// 指定日期的转换项顺序号达到 u64 上限。 / The conversion item sequence number of the specified date reaches the u64 upper limit.
        PopulationTransitionOverflow,
        /// 四级人口计数加法溢出。 / The fourth-level population count addition overflows.
        PopulationCounterOverflow,
        /// 四级人口计数减法下溢，说明人口不变量已经损坏。 / The four-level population count subtraction method overflows, indicating that the population invariant has been damaged.
        PopulationCounterUnderflow,
        BackupAccountsAlreadyBound,
        RealNameIdentityAlreadyRegistered,
        InvalidArchiveCommitment,
        CandidateIdentityAlreadyExists,
        CandidateIdentityNotFound,
    }

    #[pallet::hooks]
    impl<T: Config> Hooks<BlockNumberFor<T>> for Pallet<T> {
        fn on_runtime_upgrade() -> Weight {
            let prefix = Self::retired_binding_prefix();
            let db = T::DbWeight::get();
            if sp_io::storage::next_key(&prefix).is_some_and(|key| key.starts_with(&prefix)) {
                Self::schedule_retired_binding_cleanup();
                db.reads_writes(1, 1)
            } else {
                db.reads(1)
            }
        }

        /// Timestamp inherent 已在 `on_idle` 前写入；人口日期只在剩余权重内有界推进。 / Timestamp inherent has been written before `on_idle`; the population date is only bounded within the remaining weight.
        fn on_idle(
            _n: BlockNumberFor<T>,
            remaining_weight: frame_support::weights::Weight,
        ) -> frame_support::weights::Weight {
            let retired = Self::clear_retired_binding_keys(remaining_weight);
            let pruned = retired.saturating_add(Self::prune_consumed_rebind_proofs(remaining_weight.saturating_sub(retired)));
            pruned.saturating_add(Self::process_population_maintenance(remaining_weight.saturating_sub(pruned)))
        }
    }

    #[pallet::call]
    impl<T: Config> Pallet<T> {
        #[pallet::call_index(0)]
        #[pallet::weight(T::WeightInfo::register_voting_identity().saturating_add(T::DbWeight::get().reads(4)))]
        pub fn register_voting_identity(
            origin: OriginFor<T>,
            actor_cid_number: CidNumberBound,
            actor_role_code: RoleCodeBound,
            payload: VotingIdentityPayload<T::AccountId>,
            expected_identity_version: u64,
            expires_at: u64,
            citizen_signature: SignatureOf<T>,
        ) -> DispatchResult {
            let registrar = ensure_signed(origin)?;
            Self::ensure_valid_voting_payload(&payload)?;
            Self::ensure_authorized(
                &registrar,
                actor_cid_number.as_slice(),
                actor_role_code.as_slice(),
                payload.residence_province_code.as_slice(),
                payload.residence_city_code.as_slice(),
                CitizenIdentityLevel::Voting,
                0,
            )?;
            Self::ensure_identity_authorization(
                &payload.cid_number,
                expected_identity_version,
                expires_at,
            )?;
            Self::ensure_registration_signature(
                &payload.cid_number,
                &payload.account_id,
                &Self::citizen_identity_authorization(
                    payload.clone(),
                    expected_identity_version,
                    expires_at,
                )
                .encode(),
                &citizen_signature,
            )?;
            let mut record = Self::cid_for_registrar(&payload.cid_number, &actor_cid_number, true)?;
            use crate::IdentityStage;
            let stage = IdentityStage::from_records(
                false,
                VotingIdentityByCid::<T>::contains_key(&payload.cid_number),
                CandidateIdentityByCid::<T>::contains_key(&payload.cid_number),
            );
            ensure!(stage.can_upgrade_to(IdentityStage::Voting), Error::<T>::VotingIdentityAlreadyExists);
            // 账户已在占号阶段绑定(占即绑);登记只做纯升级,校验现有绑定不重绑。 / The account has been bound in the account-occupying stage (tying is tied); registration is only for pure upgrade, and the verification of the existing binding is not re-binding.
            Self::ensure_current_account_id_binding(&payload.cid_number, &payload.account_id)?;

            let identity = Self::identity_from_payload(&payload);
            Self::replace_voting_identity(payload.cid_number.clone(), identity, None)?;
            if record.registrar_cid_number.as_slice() == SELF_OCCUPY_REGISTRAR {
                record.registrar_cid_number = actor_cid_number.clone();
                CidRegistry::<T>::insert(&payload.cid_number, record);
            }
            T::OnVotingIdentityRegistered::on_voting_identity_registered(
                &payload.account_id,
                &payload.cid_number,
            );
            Self::record_city_registration(&actor_cid_number);
            Self::deposit_event(Event::<T>::VotingIdentityRegistered {
                account_id: payload.account_id,
                cid_number: payload.cid_number,
            });
            Ok(())
        }

        #[pallet::call_index(1)]
        #[pallet::weight(<T as Config>::WeightInfo::upgrade_to_candidate_identity().saturating_add(T::DbWeight::get().reads(3)))]
        pub fn upgrade_to_candidate_identity(
            origin: OriginFor<T>,
            actor_cid_number: CidNumberBound,
            actor_role_code: RoleCodeBound,
            payload: CandidateIdentityPayload<T::AccountId>,
            expected_identity_version: u64,
            expires_at: u64,
            citizen_signature: SignatureOf<T>,
        ) -> DispatchResult {
            let registrar = ensure_signed(origin)?;
            Self::ensure_valid_candidate_payload(&payload)?;
            Self::ensure_authorized(
                &registrar,
                actor_cid_number.as_slice(),
                actor_role_code.as_slice(),
                payload.voting.residence_province_code.as_slice(),
                payload.voting.residence_city_code.as_slice(),
                CitizenIdentityLevel::Candidate,
                1,
            )?;
            Self::ensure_identity_authorization(
                &payload.voting.cid_number,
                expected_identity_version,
                expires_at,
            )?;
            Self::ensure_registration_signature(
                &payload.voting.cid_number,
                &payload.voting.account_id,
                &Self::citizen_identity_authorization(
                    payload.clone(),
                    expected_identity_version,
                    expires_at,
                )
                .encode(),
                &citizen_signature,
            )?;
            let mut record = Self::cid_for_registrar(&payload.voting.cid_number, &actor_cid_number, true)?;
            // 账户已在占号阶段绑定(占即绑);升级只做纯升级,校验现有绑定不重绑。 / The account has been bound in the account-occupying stage (occupying is binding); the upgrade is only for pure upgrade, and the verification of the existing binding is not re-binding.
            Self::ensure_current_account_id_binding(
                &payload.voting.cid_number,
                &payload.voting.account_id,
            )?;

            use crate::IdentityStage;
            let stage = IdentityStage::from_records(
                false, false, CandidateIdentityByCid::<T>::contains_key(&payload.voting.cid_number),
            );
            ensure!(stage.can_upgrade_to(IdentityStage::Candidate), Error::<T>::CandidateIdentityAlreadyExists);

            let old = VotingIdentityByCid::<T>::get(&payload.voting.cid_number);
            // 竞选身份可作为公民首次上链(第 3 条:不强制先投票)。首次即建投票身份时, / Campaign status can be on the chain for the first time as a citizen (Article 3: Voting first is not compulsory). When the voting identity is established for the first time,
            // 与投票身份首次登记同权,触发一次性公民认证发行;已有投票身份的升级不再触发。 / It has the same right as the first registration of voting status, which triggers the issuance of one-time citizen authentication; the upgrade of already voting status will no longer be triggered.
            let is_first_onchain_identity = old.is_none();
            let identity = Self::identity_from_payload(&payload.voting);
            Self::replace_voting_identity(payload.voting.cid_number.clone(), identity, old)?;
            if record.registrar_cid_number.as_slice() == SELF_OCCUPY_REGISTRAR {
                record.registrar_cid_number = actor_cid_number.clone();
                CidRegistry::<T>::insert(&payload.voting.cid_number, record);
            }
            if is_first_onchain_identity {
                T::OnVotingIdentityRegistered::on_voting_identity_registered(
                    &payload.voting.account_id,
                    &payload.voting.cid_number,
                );
            }
            CandidateIdentityByCid::<T>::insert(
                &payload.voting.cid_number,
                CandidateIdentity {
                    birth_province_code: payload.birth_province_code,
                    birth_city_code: payload.birth_city_code,
                    birth_town_code: payload.birth_town_code,
                    family_name: payload.family_name,
                    given_name: payload.given_name,
                    citizen_sex: payload.citizen_sex,
                    birth_date: payload.birth_date,
                    updated_at: frame_system::Pallet::<T>::block_number(),
                },
            );
            if is_first_onchain_identity {
                Self::record_city_registration(&actor_cid_number);
            }
            Self::deposit_event(Event::<T>::CandidateIdentityUpgraded {
                account_id: payload.voting.account_id,
                cid_number: payload.voting.cid_number,
            });
            Ok(())
        }

        #[pallet::call_index(2)]
        #[pallet::weight(<T as Config>::WeightInfo::update_voting_identity())]
        pub fn update_voting_identity(
            origin: OriginFor<T>,
            actor_cid_number: CidNumberBound,
            actor_role_code: RoleCodeBound,
            payload: VotingIdentityPayload<T::AccountId>,
            expected_identity_version: u64,
            expires_at: u64,
            citizen_signature: SignatureOf<T>,
        ) -> DispatchResult {
            let registrar = ensure_signed(origin)?;
            Self::ensure_valid_voting_payload(&payload)?;
            Self::ensure_authorized(
                &registrar,
                actor_cid_number.as_slice(),
                actor_role_code.as_slice(),
                payload.residence_province_code.as_slice(),
                payload.residence_city_code.as_slice(),
                CitizenIdentityLevel::Voting,
                2,
            )?;
            Self::ensure_identity_authorization(
                &payload.cid_number,
                expected_identity_version,
                expires_at,
            )?;
            Self::ensure_citizen_signature(
                &payload.account_id,
                &Self::citizen_identity_authorization(
                    payload.clone(),
                    expected_identity_version,
                    expires_at,
                )
                .encode(),
                &citizen_signature,
            )?;
            Self::cid_for_registrar(&payload.cid_number, &actor_cid_number, false)?;
            Self::ensure_current_account_id_binding(&payload.cid_number, &payload.account_id)?;

            let old = VotingIdentityByCid::<T>::get(&payload.cid_number)
                .ok_or(Error::<T>::VotingIdentityNotFound)?;
            let identity = Self::identity_from_payload(&payload);
            Self::replace_voting_identity(payload.cid_number.clone(), identity, Some(old))?;
            Self::deposit_event(Event::<T>::VotingIdentityUpdated {
                account_id: payload.account_id,
                cid_number: payload.cid_number,
            });
            Ok(())
        }

        #[pallet::call_index(3)]
        #[pallet::weight(<T as Config>::WeightInfo::update_candidate_identity())]
        pub fn update_candidate_identity(
            origin: OriginFor<T>,
            actor_cid_number: CidNumberBound,
            actor_role_code: RoleCodeBound,
            payload: CandidateIdentityPayload<T::AccountId>,
            expected_identity_version: u64,
            expires_at: u64,
            citizen_signature: SignatureOf<T>,
        ) -> DispatchResult {
            let registrar = ensure_signed(origin)?;
            Self::ensure_valid_candidate_payload(&payload)?;
            Self::ensure_authorized(
                &registrar,
                actor_cid_number.as_slice(),
                actor_role_code.as_slice(),
                payload.voting.residence_province_code.as_slice(),
                payload.voting.residence_city_code.as_slice(),
                CitizenIdentityLevel::Candidate,
                3,
            )?;
            Self::ensure_identity_authorization(
                &payload.voting.cid_number,
                expected_identity_version,
                expires_at,
            )?;
            Self::ensure_citizen_signature(
                &payload.voting.account_id,
                &Self::citizen_identity_authorization(
                    payload.clone(),
                    expected_identity_version,
                    expires_at,
                )
                .encode(),
                &citizen_signature,
            )?;
            Self::cid_for_registrar(&payload.voting.cid_number, &actor_cid_number, false)?;
            Self::ensure_current_account_id_binding(
                &payload.voting.cid_number,
                &payload.voting.account_id,
            )?;

            Self::ensure_candidate_locked_immutable(&payload.voting.cid_number, &payload)?;

            let old = VotingIdentityByCid::<T>::get(&payload.voting.cid_number)
                .ok_or(Error::<T>::VotingIdentityNotFound)?;
            let identity = Self::identity_from_payload(&payload.voting);
            Self::replace_voting_identity(payload.voting.cid_number.clone(), identity, Some(old))?;
            CandidateIdentityByCid::<T>::insert(
                &payload.voting.cid_number,
                CandidateIdentity {
                    birth_province_code: payload.birth_province_code,
                    birth_city_code: payload.birth_city_code,
                    birth_town_code: payload.birth_town_code,
                    family_name: payload.family_name,
                    given_name: payload.given_name,
                    citizen_sex: payload.citizen_sex,
                    birth_date: payload.birth_date,
                    updated_at: frame_system::Pallet::<T>::block_number(),
                },
            );
            Self::deposit_event(Event::<T>::CandidateIdentityUpdated {
                account_id: payload.voting.account_id,
                cid_number: payload.voting.cid_number,
            });
            Ok(())
        }

        #[pallet::call_index(4)]
        #[pallet::weight(<T as Config>::WeightInfo::revoke_identity())]
        pub fn revoke_identity(
            origin: OriginFor<T>,
            actor_cid_number: CidNumberBound,
            actor_role_code: RoleCodeBound,
            cid_number: CidNumberBound,
        ) -> DispatchResult {
            let registrar = ensure_signed(origin)?;
            ensure!(!cid_number.is_empty(), Error::<T>::EmptyCidNumber);
            Self::cid_for_registrar(&cid_number, &actor_cid_number, false)?;
            let account = AccountIdByCid::<T>::get(&cid_number).ok_or(Error::<T>::CidNotFound)?;
            let old = VotingIdentityByCid::<T>::get(&cid_number)
                .ok_or(Error::<T>::VotingIdentityNotFound)?;
            Self::ensure_authorized(
                &registrar,
                actor_cid_number.as_slice(),
                actor_role_code.as_slice(),
                old.residence_province_code.as_slice(),
                old.residence_city_code.as_slice(),
                CitizenIdentityLevel::Voting,
                4,
            )?;


            let mut revoked = old.clone();
            revoked.citizen_status = CitizenStatus::Revoked;
            revoked.updated_at = frame_system::Pallet::<T>::block_number();
            Self::replace_voting_identity(cid_number.clone(), revoked, Some(old))?;
            CandidateIdentityByCid::<T>::remove(&cid_number);
            Self::tombstone_cid_record(&cid_number);
            Self::deposit_event(Event::<T>::CitizenIdentityRevoked {
                account_id: account,
                cid_number,

            });
            Ok(())
        }

        /// 主账户发起注册，两副账户共同授权完整名单。 / The main account submits and both backups consent to the complete list.
        #[pallet::call_index(5)]
        #[pallet::weight(<T as Config>::WeightInfo::self_occupy_cid().saturating_add(crate::weights::occupancy_overhead::<T>()).saturating_add(<T::OnAccountRegistered as Get<Weight>>::get().saturating_mul(3)))]
        pub fn self_occupy_cid(
            origin: OriginFor<T>,
            cid_number: CidNumberBound,
            backups: [T::AccountId; 2],
            expires_at: u64,
            signatures: [SignatureOf<T>; 2],
        ) -> DispatchResult {
            let account_id = ensure_signed(origin)?;
            let [first, second] = backups;
            let accounts = [account_id.clone(), first, second];
            let payload = Self::occupy_authorization(&cid_number, &accounts, expires_at)?;
            for (backup, signature) in accounts[1..].iter().zip(&signatures) {
                Self::ensure_occupy_signature(backup, &payload, signature)?;
            }
            let registrar = CidNumberBound::truncate_from(SELF_OCCUPY_REGISTRAR.to_vec());
            Self::register_accounts(&registrar, &cid_number, accounts)?;
            Self::deposit_event(Event::<T>::CidSelfOccupied {
                cid_number,
                account_id,

            });
            Ok(())
        }

        /// 已有主账户的 CID 一次绑定两个副账户。 / A CID with a main account binds both backups in one call.
        #[pallet::call_index(11)]
        #[pallet::weight(<T as Config>::WeightInfo::bind_backups().saturating_add(crate::weights::occupancy_overhead::<T>()).saturating_add(<T::OnAccountRegistered as Get<Weight>>::get().saturating_mul(2)))]
        pub fn bind_backups(
            origin: OriginFor<T>,
            cid_number: CidNumberBound,
            backups: [T::AccountId; 2],
            expires_at: u64,
            signatures: [SignatureOf<T>; 2],
        ) -> DispatchResult {
            let main = ensure_signed(origin)?;
            Self::ensure_cid_occupied_active(&cid_number)?;
            Self::ensure_current_account_id_binding(&cid_number, &main)?;
            ensure!(
                !BackupAccountsByCid::<T>::contains_key(&cid_number),
                Error::<T>::BackupAccountsAlreadyBound
            );
            let [first, second] = backups;
            let accounts = [main, first, second];
            let payload = Self::binding_authorization(
                &cid_number, &accounts, true, expires_at,
            )?;
            for (backup, signature) in accounts[1..].iter().zip(&signatures) {
                Self::ensure_occupy_signature(backup, &payload, signature)?;
            }
            let [_, first, second] = accounts;
            Self::register_backups(&cid_number, [first, second]);

            Self::deposit_event(Event::<T>::CidBackupsBound {
                cid_number,

            });
            Ok(())
        }

        /// 被替换钱包授权，新钱包提交。 / The replaced wallet authorizes and the new wallet submits.
        #[pallet::call_index(9)]
        #[pallet::weight(<T as Config>::WeightInfo::self_rebind_cid_account_id().saturating_add(crate::weights::rebind_overhead::<T>()).saturating_add(<T::OnAccountRegistered as Get<Weight>>::get()))]
        pub fn self_rebind_cid_account_id(
            origin: OriginFor<T>,
            cid_number: CidNumberBound,
            slot: CidSlot,
            expires_at: u64,
            current_account_signature: SignatureOf<T>,
        ) -> DispatchResult {
            let new_account_id = ensure_signed(origin)?;
            let accounts = Self::rebind_accounts(&cid_number, slot, &new_account_id)?;
            let old = accounts[slot.index()]
                .as_ref()
                .ok_or(Error::<T>::CidAccountIdBindingMismatch)?;
            let payload = SelfRebindAuthorization {
                mode: RebindMode::SelfSigned,
                genesis_hash: frame_system::Pallet::<T>::block_hash(BlockNumberFor::<T>::default()),
                cid_number: cid_number.clone(),
                slot,
                current_account_id: old.clone(),
                new_account_id: new_account_id.clone(),
                accounts: accounts.clone(),
                expires_at,
            }.encode();
            Self::ensure_rebind_signature(old, &payload, &current_account_signature)?;
            let proof = Self::check_rebind_proof(&payload, expires_at)?;
            Self::apply_rebind(cid_number, slot, accounts, new_account_id, proof)
        }

        /// 注册局保留既有权限及辖区，新钱包授权。 / The registrar retains existing authority and scope; the new wallet authorizes.
        #[pallet::call_index(7)]
        #[pallet::weight(<T as Config>::WeightInfo::registrar_rebind_cid().saturating_add(crate::weights::rebind_overhead::<T>()).saturating_add(T::DbWeight::get().reads(2)).saturating_add(<T::OnAccountRegistered as Get<Weight>>::get()))]
        #[allow(clippy::too_many_arguments)]
        pub fn registrar_rebind_cid(
            origin: OriginFor<T>,
            actor_cid_number: CidNumberBound,
            actor_role_code: RoleCodeBound,
            cid_number: CidNumberBound,
            slot: CidSlot,
            new_account_id: T::AccountId,
            expires_at: u64,
            new_account_signature: SignatureOf<T>,
        ) -> DispatchResult {
            let registrar = ensure_signed(origin)?;
            let accounts = Self::rebind_accounts(&cid_number, slot, &new_account_id)?;
            let record = Self::cid_for_registrar(&cid_number, &actor_cid_number, false)?;
            Self::ensure_registrar_maintenance(&registrar, &actor_cid_number, &actor_role_code, &cid_number, &record, 7)?;
            let payload = CidRebindAuthorization {
                genesis_hash: frame_system::Pallet::<T>::block_hash(BlockNumberFor::<T>::default()),
                cid_number: cid_number.clone(),
                slot,
                current_account_id: accounts[slot.index()].clone()
                    .ok_or(Error::<T>::CidAccountIdBindingMismatch)?,
                new_account_id: new_account_id.clone(),
                accounts: accounts.clone(),
                expires_at,
            }.encode();
            Self::ensure_registrar_rebind_signature(&new_account_id, &payload, &new_account_signature)?;
            let proof = Self::check_rebind_proof(&payload, expires_at)?;
            Self::apply_rebind(cid_number, slot, accounts, new_account_id, proof)
        }

        /// 注册局提交占号，三个账户签署同一份授权。 / The registrar submits and all three accounts sign the same authorization.
        #[pallet::call_index(6)]
        #[pallet::weight(<T as Config>::WeightInfo::occupy_cid().saturating_add(crate::weights::occupancy_overhead::<T>()).saturating_add(<T::OnAccountRegistered as Get<Weight>>::get().saturating_mul(3)))]
        pub fn occupy_cid(
            origin: OriginFor<T>,
            actor_cid_number: CidNumberBound,
            actor_role_code: RoleCodeBound,
            cid_number: CidNumberBound,
            accounts: [T::AccountId; 3],
            expires_at: u64,
            signatures: [SignatureOf<T>; 3],
        ) -> DispatchResult {
            let registrar = ensure_signed(origin)?;
            ensure!(
                T::CitizenIdentityAuthority::can_manage_anonymous_cid(
                    &registrar,
                    actor_cid_number.as_slice(),
                    actor_role_code.as_slice(),
                    6,
                ),
                Error::<T>::UnauthorizedRegistrar
            );
            let payload = Self::occupy_authorization(&cid_number, &accounts, expires_at)?;
            for (account, signature) in accounts.iter().zip(&signatures) {
                Self::ensure_occupy_signature(account, &payload, signature)?;
            }
            Self::register_accounts(&actor_cid_number, &cid_number, accounts)
        }

        /// 保留的两位共同授权：一位签交易，另一位签换绑载荷。 / The two retained accounts must authorize: one signs the call and the other signs the payload.
        #[pallet::call_index(10)]
        #[pallet::weight(<T as Config>::WeightInfo::self_rebind_cid_account_id().saturating_add(crate::weights::rebind_overhead::<T>()).saturating_add(<T::OnAccountRegistered as Get<Weight>>::get()))]
        pub fn dual_rebind_cid_account_id(
            origin: OriginFor<T>,
            cid_number: CidNumberBound,
            slot: CidSlot,
            new_account_id: T::AccountId,
            expires_at: u64,
            other_signature: SignatureOf<T>,
        ) -> DispatchResult {
            let signer = ensure_signed(origin)?;
            let accounts = Self::rebind_accounts(&cid_number, slot, &new_account_id)?;
            let [Some(main), Some(first), Some(second)] = &accounts else {
                return Err(Error::<T>::CidAccountIdBindingMismatch.into());
            };
            let bound = [main, first, second];
            let index = slot.index();
            let signer_index = bound.iter().position(|account| *account == &signer)
                .filter(|signer_index| *signer_index != index)
                .ok_or(Error::<T>::CidAccountIdBindingMismatch)?;
            let other_index = 3 - index - signer_index;
            let payload = SelfRebindAuthorization {
                mode: RebindMode::DualSigned,
                genesis_hash: frame_system::Pallet::<T>::block_hash(BlockNumberFor::<T>::default()),
                cid_number: cid_number.clone(),
                slot,
                current_account_id: bound[index].clone(),
                new_account_id: new_account_id.clone(),
                accounts: accounts.clone(),
                expires_at,
            }.encode();
            Self::ensure_rebind_signature(bound[other_index], &payload, &other_signature)?;
            let proof = Self::check_rebind_proof(&payload, expires_at)?;
            Self::apply_rebind(cid_number, slot, accounts, new_account_id, proof)
        }

        /// 首次实名认证，同时接收本人自助占号形成的无归属 CID。
        #[pallet::call_index(12)]
        #[pallet::weight(T::WeightInfo::register_voting_identity().saturating_add(T::DbWeight::get().reads_writes(7, 2)))]
        pub fn register_real_name_identity(
            origin: OriginFor<T>,
            actor_cid_number: CidNumberBound,
            actor_role_code: RoleCodeBound,
            payload: RealNameIdentityPayload<T::AccountId>,
            expected_identity_version: u64,
            expires_at: u64,
            citizen_signature: SignatureOf<T>,
        ) -> DispatchResult {
            let registrar = ensure_signed(origin)?;
            Self::ensure_valid_self_registrable_cid(&payload.cid_number)?;
            ensure!(payload.registrar_cid_number == actor_cid_number, Error::<T>::UnauthorizedRegistrar);
            ensure!(payload.archive_commitment != [0; 32], Error::<T>::InvalidArchiveCommitment);
            Self::ensure_authorized(
                &registrar,
                actor_cid_number.as_slice(),
                actor_role_code.as_slice(),
                payload.residence_province_code.as_slice(),
                payload.residence_city_code.as_slice(),
                CitizenIdentityLevel::RealName,
                12,
            )?;
            let mut record = Self::cid_for_registrar(&payload.cid_number, &actor_cid_number, true)?;
            use crate::IdentityStage;
            let stage = IdentityStage::from_records(
                RealNameIdentityByCid::<T>::contains_key(&payload.cid_number),
                VotingIdentityByCid::<T>::contains_key(&payload.cid_number),
                CandidateIdentityByCid::<T>::contains_key(&payload.cid_number),
            );
            ensure!(stage.can_upgrade_to(IdentityStage::RealName), Error::<T>::RealNameIdentityAlreadyRegistered);
            Self::ensure_identity_authorization(&payload.cid_number, expected_identity_version, expires_at)?;
            ensure!(
                Self::person_cid(&payload.account_id).as_ref() == Some(&payload.cid_number),
                Error::<T>::CidAccountIdBindingMismatch
            );
            let mut bytes = b"CID_REAL_NAME_V1".to_vec();
            bytes.extend(Self::citizen_identity_authorization(
                payload.clone(),
                expected_identity_version,
                expires_at,
            ).encode());
            ensure!(
                T::CitizenIdentityAuthority::verify_registration_signature(&payload.account_id, &bytes, &citizen_signature),
                Error::<T>::InvalidCitizenSignature
            );

            if record.registrar_cid_number.as_slice() == SELF_OCCUPY_REGISTRAR {
                record.registrar_cid_number = actor_cid_number.clone();
            }
            record.residence_province_code = payload.residence_province_code;
            record.residence_city_code = payload.residence_city_code;
            CidRegistry::<T>::insert(&payload.cid_number, record);
            RealNameIdentityByCid::<T>::insert(&payload.cid_number, payload.archive_commitment);
            Self::deposit_event(Event::<T>::RealNameIdentityRegistered {
                cid_number: payload.cid_number,
                registrar_cid_number: actor_cid_number,
                archive_commitment: payload.archive_commitment,
            });
            Ok(())
        }

        /// 吊销由归属注册局办理，并按已登记的投票或实名居住地核验辖区。
        #[pallet::call_index(8)]
        #[pallet::weight(<T as Config>::WeightInfo::revoke_cid().saturating_add(T::DbWeight::get().reads(1)))]
        pub fn revoke_cid(
            origin: OriginFor<T>,
            actor_cid_number: CidNumberBound,
            actor_role_code: RoleCodeBound,
            cid_number: CidNumberBound,
        ) -> DispatchResult {
            let registrar = ensure_signed(origin)?;
            let record = Self::cid_for_registrar(&cid_number, &actor_cid_number, false)?;
            Self::ensure_registrar_maintenance(&registrar, &actor_cid_number, &actor_role_code, &cid_number, &record, 8)?;

            if AccountIdByCid::<T>::contains_key(&cid_number) {
                Self::revoke_bound_identity(&cid_number)?;
            }
            Self::tombstone_cid_record(&cid_number);
            Self::deposit_event(Event::<T>::CidRevoked {
                cid_number,

            });
            Ok(())
        }
    }

    impl<T: Config> Pallet<T> {
        /// 公民 CID 号全量校验(段结构+机构码+盈利位+校验和)单源 / Full verification of citizen CID number (segment structure + institution code + profit bit + checksum) single source
        /// genesis::cid,且机构码必须是公民人 CTZN。 / genesis::cid, and the institution code must be citizen CTZN.
        fn ensure_valid_citizen_cid(cid_number: &CidNumberBound) -> DispatchResult {
            ensure!(!cid_number.is_empty(), Error::<T>::EmptyCidNumber);
            let parts =
                genesis::cid::number::parse_cid_number_parts_bytes(cid_number.as_slice())
                    .map_err(|_| Error::<T>::InvalidCitizenCode)?;
            ensure!(
                parts.institution == *b"CTZN",
                Error::<T>::InvalidCitizenCode
            );
            Ok(())
        }

        /// 自助占号可注册的匿名身份类型:公民 CTZN 或 居民 NATP,用户自选(q3)。 / The anonymous identity type that can be registered by self-service account: citizen CTZN or resident NATP, user's choice (q3).
        /// 投票/竞选公民只能经注册局线下注册(q1),自助只出匿名 CID(智能人 SMTP 与机构码均拒)。 / Voting/running for citizens can only be registered offline through the registry (q1), and self-service can only be issued anonymous CID (smart people SMTP and institution code are rejected).
        fn ensure_valid_self_registrable_cid(cid_number: &CidNumberBound) -> DispatchResult {
            ensure!(!cid_number.is_empty(), Error::<T>::EmptyCidNumber);
            let parts =
                genesis::cid::number::parse_cid_number_parts_bytes(cid_number.as_slice())
                    .map_err(|_| Error::<T>::InvalidCitizenCode)?;
            ensure!(
                parts.institution == *b"CTZN" || parts.institution == *b"NATP",
                Error::<T>::InvalidCitizenCode
            );
            Ok(())
        }

        /// 身份写入前置:CID 必须已占号且未吊销(占号先行铁律)。 / Identity writing prefix: CID must have occupied the number and not be revoked (the iron rule of occupying the number first).
        fn ensure_cid_occupied_active(cid_number: &CidNumberBound) -> DispatchResult {
            match CidRegistry::<T>::get(cid_number) {
                Some(rec) if rec.status == CidRecordStatus::Active => Ok(()),
                Some(_) => Err(Error::<T>::CidAlreadyRevoked.into()),
                None => Err(Error::<T>::CidNotOccupied.into()),
            }
        }

        ///
        fn tombstone_cid_record(cid_number: &CidNumberBound) {
            CidRegistry::<T>::mutate(cid_number, |record| {
                if let Some(record) = record {
                    debug_assert_eq!(record.status, CidRecordStatus::Active);
                    record.status = CidRecordStatus::Revoked;
                    record.revoked_at = Some(frame_system::Pallet::<T>::block_number());
                    // 只在真的把一条 Active 记录改成墓碑时减 1；helper 契约要求首个写入 / Only subtract 1 when you really change an Active record to a tombstone; the helper contract requires the first write
                    // 之后不可失败，故用 saturating_sub，不做断言也不返回错误。 / After that, it can't fail, so use saturating_sub, don't do assertions and don't return errors.
                    CidCount::<T>::mutate(|count| *count = count.saturating_sub(1));
                }
            });

        }

        fn ensure_registrar_maintenance(
            registrar: &T::AccountId,
            actor_cid: &CidNumberBound,
            role: &RoleCodeBound,
            cid: &CidNumberBound,
            record: &CidRecord<BlockNumberFor<T>>,
            action: u32,
        ) -> DispatchResult {
            if let Some(identity) = VotingIdentityByCid::<T>::get(cid) {
                return Self::ensure_authorized(
                    registrar, actor_cid, role, &identity.residence_province_code,
                    &identity.residence_city_code, CitizenIdentityLevel::Voting, action,
                );
            }
            if !record.residence_province_code.is_empty() && !record.residence_city_code.is_empty()
                && RealNameIdentityByCid::<T>::contains_key(cid)
            {
                return Self::ensure_authorized(
                    registrar, actor_cid, role, &record.residence_province_code,
                    &record.residence_city_code, CitizenIdentityLevel::RealName, action,
                );
            }
            ensure!(
                T::CitizenIdentityAuthority::can_manage_anonymous_cid(registrar, actor_cid, role, action),
                Error::<T>::UnauthorizedRegistrar
            );
            Ok(())
        }

        /// 读取归属；启用自助 CID 处理时只接受本局或 SELF。
        fn cid_for_registrar(
            cid_number: &CidNumberBound,
            registrar: &CidNumberBound,
            may_claim: bool,
        ) -> Result<CidRecord<BlockNumberFor<T>>, DispatchError> {
            let record = CidRegistry::<T>::get(cid_number).ok_or(Error::<T>::CidNotOccupied)?;
            ensure!(record.status == CidRecordStatus::Active, Error::<T>::CidAlreadyRevoked);
            ensure!(
                entitybase::roles::registry_can_handle_person(
                    registrar.as_slice(), record.registrar_cid_number.as_slice(), may_claim,
                ),
                Error::<T>::UnauthorizedRegistrar
            );
            if record.registrar_cid_number.as_slice() == SELF_OCCUPY_REGISTRAR {
                ensure!(
                    !RealNameIdentityByCid::<T>::contains_key(cid_number)
                        && !VotingIdentityByCid::<T>::contains_key(cid_number)
                        && !CandidateIdentityByCid::<T>::contains_key(cid_number),
                    Error::<T>::UnauthorizedRegistrar
                );
            }
            Ok(record)
        }

        /// 占号核心:链上原子「验格式+查重+登记」。 / Occupy number core: on-chain atom "check format + check weight + register".
        /// 同注册局+同承诺哈希的重复提交幂等放行(建档落库失败恢复路径)。 / Accept repeated submissions from the same registrar with the same commitment hash idempotently, allowing recovery after local-record persistence fails.
        fn do_occupy_cid(
            registrar_cid_number: &CidNumberBound,
            cid_number: &CidNumberBound,
            commitment: &[u8; 32],
            residence_province_code: &AreaCodeBound,
            residence_city_code: &AreaCodeBound,
        ) -> DispatchResult {
            // CID 号类型校验由各调用方负责；注册局与自助入口均只允许 CTZN|NATP。 / Each caller is responsible for the type verification of the CID number; only CTZN|NATP is allowed in the registry and self-service entrance.
            match CidRegistry::<T>::get(cid_number) {
                None => {
                    CidRegistry::<T>::insert(
                        cid_number,
                        CidRecord {
                            registrar_cid_number: registrar_cid_number.clone(),
                            commitment: *commitment,
                            residence_province_code: residence_province_code.clone(),
                            residence_city_code: residence_city_code.clone(),
                            status: CidRecordStatus::Active,
                            registered_at: frame_system::Pallet::<T>::block_number(),
                            revoked_at: None,
                        },
                    );
                    // 只有真正新登记才加 1；下面的幂等重入分支不写库，也绝不能计数。 / Increment by 1 only for a genuinely new registration; the idempotent reentry branch below neither writes storage nor increments the count.
                    CidCount::<T>::mutate(|count| *count = count.saturating_add(1));
                    Self::deposit_event(Event::<T>::CidOccupied {
                        cid_number: cid_number.clone(),
                        registrar_cid_number: registrar_cid_number.clone(),

                    });
                    Ok(())
                }
                Some(rec)
                    if rec.status == CidRecordStatus::Active
                        && rec.registrar_cid_number == *registrar_cid_number
                        && rec.commitment == *commitment =>
                {
                    Ok(())
                }
                Some(_) => Err(Error::<T>::CidAlreadyOccupied.into()),
            }
        }

        /// 吊销已绑定的链上身份:状态置 Revoked、退出人口分母、移除参选档案。 / Revoke the bound on-chain identity: set the status to Revoked, exit the population denominator, and remove the candidate file.
        fn revoke_bound_identity(cid_number: &CidNumberBound) -> DispatchResult {
            if let Some(old) = VotingIdentityByCid::<T>::get(cid_number) {
                if old.citizen_status != CitizenStatus::Revoked {
                    let mut revoked = old.clone();
                    revoked.citizen_status = CitizenStatus::Revoked;
                    revoked.updated_at = frame_system::Pallet::<T>::block_number();
                    Self::replace_voting_identity(cid_number.clone(), revoked, Some(old))?;
                    CandidateIdentityByCid::<T>::remove(cid_number);
                }
            }
            Ok(())
        }

        fn ensure_valid_voting_payload(
            payload: &VotingIdentityPayload<T::AccountId>,
        ) -> DispatchResult {
            Self::ensure_valid_citizen_cid(&payload.cid_number)?;
            ensure!(
                !payload.residence_province_code.is_empty()
                    && !payload.residence_city_code.is_empty()
                    && !payload.residence_town_code.is_empty(),
                Error::<T>::EmptyResidenceScope
            );
            ensure!(
                Self::is_plausible_yyyymmdd(payload.passport_valid_from)
                    && Self::is_plausible_yyyymmdd(payload.passport_valid_until)
                    && payload.passport_valid_from <= payload.passport_valid_until,
                Error::<T>::InvalidDateRange
            );
            // 投票身份不在链上计算或存储年龄:能否投票由 citizen_status=Normal + 护照有效期窗口 / Voting identity is not calculated or stored on the chain age: can vote by citizen_status=Normal + passport validity window
            // 判定,最小年龄门只在竞选身份按 birth_date 实时校验(见 ensure_valid_candidate_payload)。 / Determination, the minimum age gate is only verified in real time according to birth_date in the campaign status (see ensure_valid_candidate_payload).
            Ok(())
        }

        fn ensure_valid_candidate_payload(
            payload: &CandidateIdentityPayload<T::AccountId>,
        ) -> DispatchResult {
            Self::ensure_valid_voting_payload(&payload.voting)?;
            ensure!(
                !payload.birth_province_code.is_empty()
                    && !payload.birth_city_code.is_empty()
                    && !payload.birth_town_code.is_empty(),
                Error::<T>::EmptyBirthScope
            );
            ensure!(!payload.family_name.is_empty(), Error::<T>::EmptyFamilyName);
            ensure!(!payload.given_name.is_empty(), Error::<T>::EmptyGivenName);
            ensure!(
                Self::is_plausible_yyyymmdd(payload.birth_date),
                Error::<T>::InvalidBirthDate
            );
            // 出生日期决定竞选公民年龄:必须能算出年龄且不低于法定最小年龄。 / Date of birth determines the age of running for citizenship: the age must be able to be calculated and not lower than the legal minimum age.
            let age = Self::age_from_birth_date(payload.birth_date)
                .ok_or(Error::<T>::InvalidBirthDate)?;
            ensure!(
                age >= MIN_ONCHAIN_CITIZEN_AGE_YEARS as u32,
                Error::<T>::UnderCandidateAge
            );
            Ok(())
        }

        /// 校验注册局对该居住地、该身份档次的管辖权。 / Check the jurisdiction of the registry over the place of residence and the status level.
        fn ensure_authorized(
            registrar: &T::AccountId,
            actor_cid_number: &[u8],
            actor_role_code: &[u8],
            residence_province_code: &[u8],
            residence_city_code: &[u8],
            level: CitizenIdentityLevel,
            action_code: u32,
        ) -> DispatchResult {
            ensure!(
                T::CitizenIdentityAuthority::can_manage_voting_identity(
                    registrar,
                    actor_cid_number,
                    actor_role_code,
                    residence_province_code,
                    residence_city_code,
                    level,
                    action_code,
                ),
                Error::<T>::UnauthorizedRegistrar
            );
            Ok(())
        }

        /// 校验调用声明的身份版本等于该 CID 链上当前身份版本。 / The identity version of the verification call declaration is equal to the current identity version on the CID chain.
        ///
        /// 版本由 [`VotingEligibilityVersionCount`] 承载，每次身份写入单调 +1，尚无身份时为 0。 / The version is supported by [`VotingEligibilityVersionCount`]. Each time the identity is written monotonous +1, it is 0 when there is no identity.
        fn ensure_expected_identity_version(
            cid_number: &CidNumberBound,
            expected_identity_version: u64,
        ) -> DispatchResult {
            ensure!(
                VotingEligibilityVersionCount::<T>::get(cid_number) == expected_identity_version,
                Error::<T>::IdentityVersionMismatch
            );
            Ok(())
        }

        /// 构造四端共用的公民身份写入授权；字段声明顺序即 SCALE 协议顺序。 / Construct the citizenship writing authorization shared by the four ends; the field declaration order is the SCALE protocol order.
        fn citizen_identity_authorization<Payload>(
            payload: Payload,
            expected_identity_version: u64,
            expires_at: u64,
        ) -> CitizenIdentityAuthorization<T::Hash, Payload> {
            CitizenIdentityAuthorization {
                genesis_hash: frame_system::Pallet::<T>::block_hash(BlockNumberFor::<T>::default()),
                payload,
                expected_identity_version,
                expires_at,
            }
        }

        /// 身份写入四入口共用的防重放前置；必须在验签之前调用。 / The identity is written to the anti-replay prefix shared by the four entrances; it must be called before signature verification.
        fn ensure_identity_authorization(
            cid_number: &CidNumberBound,
            expected_identity_version: u64,
            expires_at: u64,
        ) -> DispatchResult {
            Self::ensure_cid_authorization_window(expires_at)?;
            Self::ensure_expected_identity_version(cid_number, expected_identity_version)
        }

        fn ensure_registration_signature(
            cid_number: &CidNumberBound,
            main_account: &T::AccountId,
            payload: &[u8],
            signature: &SignatureOf<T>,
        ) -> DispatchResult {
            let verify = |account: &T::AccountId| {
                T::CitizenIdentityAuthority::verify_registration_signature(account, payload, signature)
            };
            if verify(main_account) {
                return Ok(());
            }
            ensure!(
                Self::binding_accounts(cid_number).is_some_and(|[_, first, second]|
                    verify(&first) || verify(&second)
                ),
                Error::<T>::InvalidCitizenSignature
            );
            Ok(())
        }

        fn ensure_citizen_signature(
            account_id: &T::AccountId,
            payload: &[u8],
            signature: &SignatureOf<T>,
        ) -> DispatchResult {
            ensure!(
                T::CitizenIdentityAuthority::verify_citizen_signature(
                    account_id, payload, signature,
                ),
                Error::<T>::InvalidCitizenSignature
            );
            Ok(())
        }

        /// 校验当前绑定账户对匿名 CID 自助换绑的授权签名(op_tag OP_SIGN_CID_REBIND)。 / Check the authorization signature (op_tag OP_SIGN_CID_REBIND) of the current binding account for anonymous CID self-service binding.
        fn ensure_rebind_signature(
            account_id: &T::AccountId,
            payload: &[u8],
            signature: &SignatureOf<T>,
        ) -> DispatchResult {
            ensure!(
                T::CitizenIdentityAuthority::verify_rebind_signature(
                    account_id, payload, signature,
                ),
                Error::<T>::InvalidRebindSignature
            );
            Ok(())
        }

        /// 校验用户对注册局首次绑定 [`CidOccupyAuthorization`] 的授权签名 / Verify the authorization signature of the user's first binding of the registry [`CidOccupyAuthorization`]
        /// (op_tag OP_SIGN_CID_OCCUPY)。
        fn ensure_occupy_signature(
            account_id: &T::AccountId,
            payload: &[u8],
            signature: &SignatureOf<T>,
        ) -> DispatchResult {
            ensure!(
                T::CitizenIdentityAuthority::verify_occupy_signature(
                    account_id, payload, signature,
                ),
                Error::<T>::InvalidOccupySignature
            );
            Ok(())
        }

        /// 校验注册局代换绑时新账户的控制证明签名(op_tag OP_SIGN_CID_REGISTRAR_REBIND)。 / Check the control certificate signature (op_tag OP_SIGN_CID_REGISTRAR_REBIND) of the new account when the registry replaces the binding.
        fn ensure_registrar_rebind_signature(
            account_id: &T::AccountId,
            payload: &[u8],
            signature: &SignatureOf<T>,
        ) -> DispatchResult {
            ensure!(
                T::CitizenIdentityAuthority::verify_registrar_rebind_signature(
                    account_id, payload, signature,
                ),
                Error::<T>::InvalidRegistrarRebindSignature
            );
            Ok(())
        }

        fn occupy_authorization(
            cid_number: &CidNumberBound,
            accounts: &[T::AccountId; 3],
            expires_at: u64,
        ) -> Result<Vec<u8>, DispatchError> {
            Self::ensure_valid_self_registrable_cid(cid_number)?;
            ensure!(
                !CidRegistry::<T>::contains_key(cid_number)
                    && !AccountIdByCid::<T>::contains_key(cid_number)
                    && !BackupAccountsByCid::<T>::contains_key(cid_number),
                Error::<T>::CidAlreadyOccupied
            );
            Self::binding_authorization(cid_number, accounts, false, expires_at)
        }

        fn binding_authorization(
            cid_number: &CidNumberBound,
            accounts: &[T::AccountId; 3],
            add_backups: bool,
            expires_at: u64,
        ) -> Result<Vec<u8>, DispatchError> {
            ensure!(Self::distinct_accounts(accounts), Error::<T>::DuplicateBindingAccount);
            let first_free_slot = usize::from(add_backups);
            for account in &accounts[first_free_slot..] {
                ensure!(!CidByAccountId::<T>::contains_key(account), Error::<T>::AccountIdAlreadyBoundToAnotherCid);
            }
            Self::ensure_cid_authorization_window(expires_at)?;
            Ok(CidOccupyAuthorization {
                genesis_hash: frame_system::Pallet::<T>::block_hash(BlockNumberFor::<T>::default()),
                cid_number: cid_number.clone(),
                accounts: accounts.clone(),
                add_backups,
                expires_at,
            }.encode())
        }

        pub fn distinct_accounts(accounts: &[T::AccountId; 3]) -> bool {
            accounts[0] != accounts[1] && accounts[0] != accounts[2] && accounts[1] != accounts[2]
        }

        pub fn cid_for_signer(who: &T::AccountId) -> Option<CidNumberBound> {
            let cid_number = CidByAccountId::<T>::get(who)?;
            let main = AccountIdByCid::<T>::get(&cid_number)?;
            if &main == who {
                return Some(cid_number);
            }
            BackupAccountsByCid::<T>::get(&cid_number)
                .filter(|backups| !backups.contains(&main) && backups[0] != backups[1] && backups.contains(who))
                .map(|_| cid_number)
        }

        pub fn binding_accounts(cid_number: &CidNumberBound) -> Option<[T::AccountId; 3]> {
            let main = AccountIdByCid::<T>::get(cid_number)?;
            let [first, second] = BackupAccountsByCid::<T>::get(cid_number)?;
            let accounts = [main, first, second];
            (Self::distinct_accounts(&accounts) && accounts.iter().all(|account|
                CidByAccountId::<T>::get(account).as_ref() == Some(cid_number)
            )).then_some(accounts)
        }

        /// 身份资料更新只能使用该永久 CID 当前绑定的账户；CID 主键和账户绑定都不属于本入口可变字段。 / Identity information update can only use the account currently bound by the permanent CID; the CID primary key and the account binding are not part of the variable fields of this entrance.
        fn ensure_current_account_id_binding(
            cid_number: &CidNumberBound,
            account: &T::AccountId,
        ) -> DispatchResult {
            ensure!(
                AccountIdByCid::<T>::get(cid_number).as_ref() == Some(account)
                    && CidByAccountId::<T>::get(account).as_ref() == Some(cid_number),
                Error::<T>::CidAccountIdBindingMismatch
            );
            Ok(())
        }

        fn register_accounts(
            registrar: &CidNumberBound,
            cid_number: &CidNumberBound,
            accounts: [T::AccountId; 3],
        ) -> DispatchResult {
            let commitment = blake2_256(&accounts[0].encode());
            let empty_area = AreaCodeBound::default();
            Self::do_occupy_cid(registrar, cid_number, &commitment, &empty_area, &empty_area)?;
            let [main, first, second] = accounts;
            AccountIdByCid::<T>::insert(cid_number, &main);
            Self::register_binding_account(cid_number, &main);
            Self::register_backups(cid_number, [first, second]);

            Ok(())
        }

        fn register_backups(cid_number: &CidNumberBound, backups: [T::AccountId; 2]) {
            for account in &backups {
                Self::register_binding_account(cid_number, account);
            }
            BackupAccountsByCid::<T>::insert(cid_number, backups);
        }

        pub fn register_binding_account(cid_number: &CidNumberBound, account: &T::AccountId) {
            CidByAccountId::<T>::insert(account, cid_number);
            <T::OnAccountRegistered as frame_support::traits::OnNewAccount<T::AccountId>>::on_new_account(account);
        }

        fn rebind_accounts(
            cid_number: &CidNumberBound,
            slot: CidSlot,
            new_account_id: &T::AccountId,
        ) -> Result<[Option<T::AccountId>; 3], DispatchError> {
            let main = AccountIdByCid::<T>::get(cid_number).ok_or(Error::<T>::NotBoundToAnyCid)?;
            Self::ensure_cid_occupied_active(cid_number)?;
            let accounts = if BackupAccountsByCid::<T>::contains_key(cid_number) {
                Self::binding_accounts(cid_number)
                    .ok_or(Error::<T>::CidAccountIdBindingMismatch)?
                    .map(Some)
            } else {
                ensure!(
                    CidByAccountId::<T>::get(&main).as_ref() == Some(cid_number),
                    Error::<T>::CidAccountIdBindingMismatch
                );
                [Some(main), None, None]
            };
            let current = accounts[slot.index()].as_ref()
                .ok_or(Error::<T>::CidAccountIdBindingMismatch)?;
            ensure!(current != new_account_id, Error::<T>::RebindAccountIdUnchanged);
            ensure!(!accounts.iter().flatten().any(|account| account == new_account_id), Error::<T>::DuplicateBindingAccount);
            ensure!(!CidByAccountId::<T>::contains_key(new_account_id), Error::<T>::AccountIdAlreadyBoundToAnotherCid);
            Ok(accounts)
        }

        fn apply_rebind(
            cid_number: CidNumberBound,
            slot: CidSlot,
            mut accounts: [Option<T::AccountId>; 3],
            new_account_id: T::AccountId,
            proof: (u64, [u8; 32]),
        ) -> DispatchResult {
            let previous_account_id = accounts[slot.index()].replace(new_account_id.clone())
                .ok_or(Error::<T>::CidAccountIdBindingMismatch)?;
            match slot {
                CidSlot::Main => AccountIdByCid::<T>::insert(&cid_number, &new_account_id),
                CidSlot::First | CidSlot::Second => {
                    let [_, Some(first), Some(second)] = accounts else {
                        return Err(Error::<T>::CidAccountIdBindingMismatch.into());
                    };
                    BackupAccountsByCid::<T>::insert(&cid_number, [first, second]);
                }
            }
            CidByAccountId::<T>::remove(&previous_account_id);
            Self::register_binding_account(&cid_number, &new_account_id);

            let (bucket, digest) = proof;
            ConsumedRebindProofs::<T>::insert(bucket, digest, ());
            RebindPruneBucket::<T>::mutate(|old| {
                *old = Some(old.map_or(bucket, |old| old.min(bucket)));
            });
            Self::deposit_event(Event::<T>::CidAccountIdRebound {
                cid_number,
                slot,
                previous_account_id,
                new_account_id,

            });
            Ok(())
        }

        fn check_rebind_proof(payload: &[u8], expires_at: u64) -> Result<(u64, [u8; 32]), DispatchError> {
            Self::ensure_cid_authorization_window(expires_at)?;
            let bucket = expires_at / MAX_CID_AUTHORIZATION_LIFETIME_SECS;
            let digest = blake2_256(payload);
            ensure!(!ConsumedRebindProofs::<T>::contains_key(bucket, digest), Error::<T>::RebindAuthorizationConsumed);
            Ok((bucket, digest))
        }

        pub fn schedule_retired_binding_cleanup() {
            RetiredBindingKeysPending::<T>::put(true);
        }

        fn retired_binding_prefix() -> [u8; 32] {
            use frame_support::traits::PalletInfoAccess;

            frame_support::storage::storage_prefix(Self::name().as_bytes(), b"BindingRevisionByCid")
        }

        fn clear_retired_binding_keys(remaining: Weight) -> Weight {
            let db = T::DbWeight::get();
            let chunk = db.reads_writes(18, 17).saturating_add(Weight::from_parts(20_000_000, 65_536));
            if chunk.any_gt(remaining) { return Weight::zero(); }
            if !RetiredBindingKeysPending::<T>::get() { return db.reads(1); }
            let prefix = Self::retired_binding_prefix();
            if matches!(sp_io::storage::clear_prefix(&prefix, Some(16)), sp_io::KillStorageResult::AllRemoved(_)) {
                RetiredBindingKeysPending::<T>::kill();
            }
            chunk
        }

        fn prune_consumed_rebind_proofs(remaining: Weight) -> Weight {
            let db = T::DbWeight::get();
            let startup = db.reads(2).saturating_add(db.writes(1));
            let step = Weight::from_parts(1_000_000, 6_144).saturating_add(db.reads_writes(2, 1));
            if startup.saturating_add(step).any_gt(remaining) { return Weight::zero(); }
            let Some(mut bucket) = RebindPruneBucket::<T>::get() else { return db.reads(1); };
            let initial_bucket = bucket;
            let live_bucket = <T::TimeProvider as frame_support::traits::UnixTime>::now().as_secs()
                / MAX_CID_AUTHORIZATION_LIFETIME_SECS;
            let mut spent = startup;
            for _ in 0..16 {
                if bucket >= live_bucket || spent.saturating_add(step).any_gt(remaining) { break; }
                spent = spent.saturating_add(step);
                if let Some(key) = ConsumedRebindProofs::<T>::iter_key_prefix(bucket).next() {
                    ConsumedRebindProofs::<T>::remove(bucket, key);
                } else {
                    bucket = bucket.saturating_add(1);
                }
            }
            if bucket != initial_bucket { RebindPruneBucket::<T>::put(bucket); }
            spent
        }

        fn ensure_cid_authorization_window(expires_at: u64) -> DispatchResult {
            let now = <T::TimeProvider as frame_support::traits::UnixTime>::now().as_secs();
            ensure!(expires_at > now, Error::<T>::CidAuthorizationExpired);
            ensure!(
                expires_at <= now.saturating_add(MAX_CID_AUTHORIZATION_LIFETIME_SECS),
                Error::<T>::CidAuthorizationLifetimeTooLong
            );
            Ok(())
        }

        fn identity_from_payload(
            payload: &VotingIdentityPayload<T::AccountId>,
        ) -> VotingIdentity<BlockNumberFor<T>> {
            VotingIdentity {
                passport_valid_from: payload.passport_valid_from,
                passport_valid_until: payload.passport_valid_until,
                citizen_status: payload.citizen_status,
                residence_province_code: payload.residence_province_code.clone(),
                residence_city_code: payload.residence_city_code.clone(),
                residence_town_code: payload.residence_town_code.clone(),
                updated_at: frame_system::Pallet::<T>::block_number(),
            }
        }

        /// 身份状态基础校验；人口分母还必须同时满足护照日期、CID 和账户绑定规则。 / Basic verification of identity status; the population denominator must also meet the passport date, CID and account binding rules at the same time.
        fn identity_counts_as_voter(identity: &VotingIdentity<BlockNumberFor<T>>) -> bool {
            identity.citizen_status == CitizenStatus::Normal
        }

        /// 链上当前日期(UTC+8,YYYYMMDD 整数;时间戳未初始化时返回 0,fail-closed)。 / The current date on the chain (UTC+8,YYYYMMDD integer; return 0 when the timestamp is not initialized, fail-closed).
        pub fn current_date_int() -> u32 {
            let secs = <T::TimeProvider as frame_support::traits::UnixTime>::now().as_secs();
            if secs == 0 {
                return 0;
            }
            let days = (secs as i64 + 8 * 3600) / 86_400;
            let (year, month, day) = crate::civil_from_days(days);
            if !(1900..=9999).contains(&year) {
                return 0;
            }
            (year as u32) * 10_000 + month * 100 + day
        }

        /// 严格校验 YYYYMMDD 公历日期（年 1900–9999，含大小月和闰年）。 / Strictly verify the YYYYMMDD Gregorian date (year 1900–9999, including large and small months and leap years).
        pub fn is_plausible_yyyymmdd(date: u32) -> bool {
            let year = date / 10_000;
            let month = (date / 100) % 100;
            let day = date % 100;
            if !(1900..=9999).contains(&year) || !(1..=12).contains(&month) || day == 0 {
                return false;
            }
            let leap =
                year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400));
            let days_in_month = match month {
                2 if leap => 29,
                2 => 28,
                4 | 6 | 9 | 11 => 30,
                _ => 31,
            };
            day <= days_in_month
        }

        /// 返回严格公历日期的下一自然日；`99991231` 没有可表示后继日。 / Return to the next natural day of the strict Gregorian date; `99991231` has no successor day to represent.
        pub fn next_calendar_date(date: u32) -> Option<u32> {
            if !Self::is_plausible_yyyymmdd(date) || date == 99_991_231 {
                return None;
            }
            let year = date / 10_000;
            let month = (date / 100) % 100;
            let candidate = if Self::is_plausible_yyyymmdd(date.saturating_add(1)) {
                date.saturating_add(1)
            } else if month == 12 {
                year.checked_add(1)?.checked_mul(10_000)?.checked_add(101)?
            } else {
                year.checked_mul(10_000)?
                    .checked_add(month.checked_add(1)?.checked_mul(100)?)?
                    .checked_add(1)?
            };
            Self::is_plausible_yyyymmdd(candidate).then_some(candidate)
        }

        /// 由出生日期(YYYYMMDD)与链上当前日期(UTC+8)计算周岁。 / The first year is calculated by the date of birth (YYYYMMDD) and the current date on the chain (UTC+8).
        /// 整数除法自动判断今年生日是否已过;当前日期未初始化(时间戳=0)、 / Integer division automatically determines whether this year's birthday has passed; the current date has not been initialized (time stamp =0),
        /// 出生日期为 0 或落在未来一律返回 `None`(fail-closed)。 / If the date of birth is 0 or falls in the future, it will return `None` (fail-closed).
        pub fn age_from_birth_date(birth_date: u32) -> Option<u32> {
            let today = Self::current_date_int();
            if today == 0 || birth_date == 0 || birth_date > today {
                return None;
            }
            Some((today - birth_date) / 10_000)
        }

        /// 读取某当前账户所绑定永久 CID 的竞选身份并计算周岁；无有效主体返回 `None`。 / Read the campaign identity of the permanent CID bound by a current account and calculate the first year; no valid subject returns `None`.
        /// 出生日期是链上公开信息,任何调用方可据此实时计算竞选公民年龄。 / The date of birth is public information on the chain, and any caller can calculate the age of the campaign in real time.
        pub fn candidate_age(account: &T::AccountId) -> Option<u32> {
            let subject = Self::citizen_subject(account)?;
            let identity = CandidateIdentityByCid::<T>::get(subject.cid_number)?;
            Self::age_from_birth_date(identity.birth_date)
        }

        /// 竞选资料更新只维护已存在的竞选档案，出生地、出生日期和性别保持锁定。
        fn ensure_candidate_locked_immutable(
            cid_number: &CidNumberBound,
            incoming: &CandidateIdentityPayload<T::AccountId>,
        ) -> DispatchResult {
            let existing = CandidateIdentityByCid::<T>::get(cid_number)
                .ok_or(Error::<T>::CandidateIdentityNotFound)?;
            ensure!(existing.birth_date == incoming.birth_date, Error::<T>::BirthDateImmutable);
            ensure!(
                existing.birth_province_code == incoming.birth_province_code
                    && existing.birth_city_code == incoming.birth_city_code
                    && existing.birth_town_code == incoming.birth_town_code
                    && existing.citizen_sex == incoming.citizen_sex,
                Error::<T>::CandidateProfileImmutable
            );
            Ok(())
        }

        /// 护照有效期窗口校验:valid_from ≤ 今日 ≤ valid_until。 / Passport validity window verification: valid_from ≤ today ≤ valid_until.
        /// 过期或未生效的护照不能投票;时间戳缺失时按不可投票处理。 / Expired or ineffective passports cannot be voted; if the time stamp is missing, it will be treated as non-voting.
        fn passport_window_valid(identity: &VotingIdentity<BlockNumberFor<T>>) -> bool {
            let today = Self::current_date_int();
            Self::passport_window_valid_on(identity, today)
        }

        fn passport_window_valid_on(
            identity: &VotingIdentity<BlockNumberFor<T>>,
            date: u32,
        ) -> bool {
            date != 0
                && identity.passport_valid_from <= date
                && date <= identity.passport_valid_until
        }

        /// 身份人口变更只能在四级人口已经完整推进至当前日期且没有故障时执行。 / The change of identity population can only be carried out when the fourth-level population has been fully advanced to the current date and there is no failure.
        fn ensure_population_ready() -> Result<u32, DispatchError> {
            ensure!(
                PopulationMaintenanceFault::<T>::get().is_none(),
                Error::<T>::PopulationMaintenanceFaulted
            );
            let current_date = Self::current_date_int();
            ensure!(current_date != 0, Error::<T>::PopulationDataNotReady);
            ensure!(
                PopulationReadyDate::<T>::get() == current_date,
                Error::<T>::PopulationDataNotReady
            );
            Ok(current_date)
        }

        /// 当前永久 CID 与账户必须形成唯一双向闭环。 / The current permanent CID and the account must form a unique two-way closed loop.
        fn cid_account_id_binding_complete(cid_number: &CidNumberBound) -> bool {
            AccountIdByCid::<T>::get(cid_number).is_some_and(|account| {
                CidByAccountId::<T>::get(&account).as_ref() == Some(cid_number)
            })
        }

        /// 身份是否属于指定日期的四级有效人口。 / Whether the identity belongs to the fourth-level effective population on the specified date.
        fn identity_eligible_on(identity: &VotingIdentity<BlockNumberFor<T>>, date: u32) -> bool {
            Self::identity_counts_as_voter(identity)
                && Self::passport_window_valid_on(identity, date)
        }

        fn replace_voting_identity(
            cid_number: CidNumberBound,
            next: VotingIdentity<BlockNumberFor<T>>,
            old: Option<VotingIdentity<BlockNumberFor<T>>>,
        ) -> DispatchResult {
            let ready_date = Self::ensure_population_ready()?;
            frame_support::storage::with_transaction(|| {
                match Self::do_replace_voting_identity(cid_number, next, old, ready_date) {
                    Ok(()) => frame_support::storage::TransactionOutcome::Commit(Ok(())),
                    Err(err) => frame_support::storage::TransactionOutcome::Rollback(Err(err)),
                }
            })
        }

        fn do_replace_voting_identity(
            cid_number: CidNumberBound,
            next: VotingIdentity<BlockNumberFor<T>>,
            old: Option<VotingIdentity<BlockNumberFor<T>>>,
            ready_date: u32,
        ) -> DispatchResult {
            let revision = NextEligibilityRevision::<T>::get()
                .checked_add(1)
                .ok_or(Error::<T>::EligibilityRevisionOverflow)?;
            let version_count = VotingEligibilityVersionCount::<T>::get(&cid_number);
            if let Some(old_identity) = old {
                if Self::identity_eligible_on(&old_identity, ready_date) {
                    Self::decrement_scope_counts(&old_identity)?;
                }
                if version_count > 0 {
                    VotingEligibilityVersions::<T>::mutate(
                        &cid_number,
                        version_count.saturating_sub(1),
                        |version| {
                            if let Some(version) = version {
                                version.valid_until_revision = Some(revision);
                            }
                        },
                    );
                }
            }
            if Self::identity_eligible_on(&next, ready_date) {
                Self::increment_scope_counts(&next)?;
            }
            let next_version_count = version_count
                .checked_add(1)
                .ok_or(Error::<T>::EligibilityVersionOverflow)?;
            VotingEligibilityVersions::<T>::insert(
                &cid_number,
                version_count,
                VotingEligibilityVersion {
                    identity: next.clone(),
                    valid_from_revision: revision,
                    valid_until_revision: None,
                },
            );
            VotingEligibilityVersionCount::<T>::insert(&cid_number, next_version_count);
            NextEligibilityRevision::<T>::put(revision);
            VotingIdentityByCid::<T>::insert(&cid_number, &next);
            Self::schedule_identity_transitions(&cid_number, &next, revision, ready_date)?;
            Ok(())
        }

        fn schedule_identity_transitions(
            cid_number: &CidNumberBound,
            identity: &VotingIdentity<BlockNumberFor<T>>,
            revision: u64,
            ready_date: u32,
        ) -> DispatchResult {
            if identity.citizen_status != CitizenStatus::Normal {
                return Ok(());
            }
            if identity.passport_valid_from > ready_date {
                Self::append_population_transition(
                    identity.passport_valid_from,
                    PopulationTransition {
                        cid_number: cid_number.clone(),
                        eligibility_revision: revision,
                        transition_kind: PopulationTransitionKind::Activate,
                    },
                )?;
            }
            if let Some(deactivate_date) = Self::next_calendar_date(identity.passport_valid_until) {
                if deactivate_date > ready_date {
                    Self::append_population_transition(
                        deactivate_date,
                        PopulationTransition {
                            cid_number: cid_number.clone(),
                            eligibility_revision: revision,
                            transition_kind: PopulationTransitionKind::Deactivate,
                        },
                    )?;
                }
            }
            Ok(())
        }

        fn append_population_transition(
            date: u32,
            transition: PopulationTransition,
        ) -> DispatchResult {
            let index = PopulationTransitionCountByDate::<T>::get(date);
            let next = index
                .checked_add(1)
                .ok_or(Error::<T>::PopulationTransitionOverflow)?;
            PopulationTransitions::<T>::insert(date, index, transition);
            PopulationTransitionCountByDate::<T>::insert(date, next);
            Ok(())
        }

        fn increment_scope_counts(identity: &VotingIdentity<BlockNumberFor<T>>) -> DispatchResult {
            Self::write_adjusted_scope_counts(identity, true).map_err(|fault| match fault {
                PopulationFault::CounterOverflow => Error::<T>::PopulationCounterOverflow.into(),
                _ => Error::<T>::PopulationCounterUnderflow.into(),
            })
        }

        fn decrement_scope_counts(identity: &VotingIdentity<BlockNumberFor<T>>) -> DispatchResult {
            Self::write_adjusted_scope_counts(identity, false).map_err(|fault| match fault {
                PopulationFault::CounterUnderflow => Error::<T>::PopulationCounterUnderflow.into(),
                _ => Error::<T>::PopulationCounterOverflow.into(),
            })
        }

        /// 先读取并验证四级结果，再一次性写入，避免中途溢出留下部分更新。 / Read and verify the results of Level 4 first, and then write them all at once to avoid overflowing and leaving some updates in the middle.
        fn write_adjusted_scope_counts(
            identity: &VotingIdentity<BlockNumberFor<T>>,
            increment: bool,
        ) -> Result<(), PopulationFault> {
            let province_key = identity.residence_province_code.clone();
            let city_key = (
                identity.residence_province_code.clone(),
                identity.residence_city_code.clone(),
            );
            let town_key = (
                identity.residence_province_code.clone(),
                identity.residence_city_code.clone(),
                identity.residence_town_code.clone(),
            );
            let adjust = |value: u64| {
                if increment {
                    value.checked_add(1).ok_or(PopulationFault::CounterOverflow)
                } else {
                    value
                        .checked_sub(1)
                        .ok_or(PopulationFault::CounterUnderflow)
                }
            };
            let country = adjust(CountryVotingCount::<T>::get())?;
            let province = adjust(ProvinceVotingCount::<T>::get(&province_key))?;
            let city = adjust(CityVotingCount::<T>::get(&city_key))?;
            let town = adjust(TownVotingCount::<T>::get(&town_key))?;
            CountryVotingCount::<T>::put(country);
            ProvinceVotingCount::<T>::insert(province_key, province);
            CityVotingCount::<T>::insert(city_key, city);
            TownVotingCount::<T>::insert(town_key, town);
            Ok(())
        }

        fn current_identity_revision(cid_number: &CidNumberBound) -> Option<u64> {
            let count = VotingEligibilityVersionCount::<T>::get(cid_number);
            if count == 0 {
                return None;
            }
            VotingEligibilityVersions::<T>::get(cid_number, count.checked_sub(1)?)
                .map(|version| version.valid_from_revision)
        }

        fn process_population_transition(
            date: u32,
            transition: &PopulationTransition,
        ) -> Result<(), PopulationFault> {
            if Self::current_identity_revision(&transition.cid_number)
                != Some(transition.eligibility_revision)
            {
                // 身份已更新或吊销，旧任务自然失效。 / The identity has been updated or revoked, and the old task will naturally be invalidated.
                return Ok(());
            }
            let identity = VotingIdentityByCid::<T>::get(&transition.cid_number)
                .ok_or(PopulationFault::MissingTransition)?;
            let active_cid = CidRegistry::<T>::get(&transition.cid_number)
                .is_some_and(|record| record.status == CidRecordStatus::Active);
            if !active_cid || !Self::cid_account_id_binding_complete(&transition.cid_number) {
                return Err(PopulationFault::MissingTransition);
            }
            match transition.transition_kind {
                PopulationTransitionKind::Activate => {
                    if identity.citizen_status == CitizenStatus::Normal
                        && identity.passport_valid_from == date
                        && Self::passport_window_valid_on(&identity, date)
                    {
                        Self::write_adjusted_scope_counts(&identity, true)?;
                    }
                }
                PopulationTransitionKind::Deactivate => {
                    if identity.citizen_status == CitizenStatus::Normal
                        && Self::next_calendar_date(identity.passport_valid_until) == Some(date)
                    {
                        Self::write_adjusted_scope_counts(&identity, false)?;
                    }
                }
            }
            Ok(())
        }

        fn record_population_fault(date: u32, fault: PopulationFault) {
            if PopulationMaintenanceFault::<T>::get().is_none() {
                PopulationMaintenanceFault::<T>::put(fault);
                Self::deposit_event(Event::<T>::PopulationMaintenanceFaulted {
                    eligibility_date: date,
                    fault,
                });
            }
        }

        /// 在当块剩余权重和独立预算内推进四级人口日期。 / Promote the fourth-level population date within the remaining weight and independent budget.
        pub fn process_population_maintenance(
            remaining_weight: frame_support::weights::Weight,
        ) -> frame_support::weights::Weight {
            let configured = T::MaxPopulationMaintenanceWeightPerBlock::get();
            let max_weight = frame_support::weights::Weight::from_parts(
                remaining_weight.ref_time().min(configured.ref_time()),
                remaining_weight.proof_size().min(configured.proof_size()),
            );
            let base_weight = T::WeightInfo::population_maintenance_base();
            if base_weight.any_gt(max_weight) {
                return frame_support::weights::Weight::zero();
            }
            let mut used = base_weight;
            if PopulationMaintenanceFault::<T>::get().is_some() {
                return used;
            }
            let current_date = Self::current_date_int();
            if current_date == 0 {
                return used;
            }

            let mut ready_date = PopulationReadyDate::<T>::get();
            if ready_date == 0 {
                let initialize_weight = T::WeightInfo::initialize_population_date();
                if used.saturating_add(initialize_weight).any_gt(max_weight) {
                    return used;
                }
                PopulationReadyDate::<T>::put(current_date);
                Self::deposit_event(Event::<T>::PopulationDateReady {
                    eligibility_date: current_date,
                });
                return used.saturating_add(initialize_weight);
            }
            if !Self::is_plausible_yyyymmdd(ready_date) {
                Self::record_population_fault(ready_date, PopulationFault::InvalidReadyDate);
                return used;
            }
            if ready_date > current_date {
                Self::record_population_fault(current_date, PopulationFault::DateMovedBackwards);
                return used;
            }

            let max_days = T::MaxPopulationDaysPerBlock::get();
            let max_transitions = T::MaxPopulationTransitionsPerBlock::get();
            let mut processed_days = 0u32;
            let mut processed_transitions = 0u32;
            let mut last_completed_date = None;

            'dates: while ready_date < current_date && processed_days < max_days {
                let Some(date) = Self::next_calendar_date(ready_date) else {
                    Self::record_population_fault(ready_date, PopulationFault::InvalidReadyDate);
                    break;
                };
                let day_weight = T::WeightInfo::advance_population_day();
                if used.saturating_add(day_weight).any_gt(max_weight) {
                    break;
                }
                used = used.saturating_add(day_weight);

                let transition_count = PopulationTransitionCountByDate::<T>::get(date);
                let mut cursor = PopulationTransitionCursorByDate::<T>::get(date);
                if cursor > transition_count {
                    Self::record_population_fault(date, PopulationFault::MissingTransition);
                    break;
                }
                while cursor < transition_count {
                    if processed_transitions >= max_transitions {
                        break 'dates;
                    }
                    let transition_weight = T::WeightInfo::process_population_transition();
                    if used.saturating_add(transition_weight).any_gt(max_weight) {
                        break 'dates;
                    }
                    let Some(transition) = PopulationTransitions::<T>::get(date, cursor) else {
                        Self::record_population_fault(date, PopulationFault::MissingTransition);
                        return used;
                    };
                    if let Err(fault) = Self::process_population_transition(date, &transition) {
                        Self::record_population_fault(date, fault);
                        return used.saturating_add(transition_weight);
                    }
                    PopulationTransitions::<T>::remove(date, cursor);
                    cursor = cursor.saturating_add(1);
                    PopulationTransitionCursorByDate::<T>::insert(date, cursor);
                    processed_transitions = processed_transitions.saturating_add(1);
                    used = used.saturating_add(transition_weight);
                }
                if cursor < transition_count {
                    break;
                }

                PopulationTransitionCountByDate::<T>::remove(date);
                PopulationTransitionCursorByDate::<T>::remove(date);
                PopulationReadyDate::<T>::put(date);
                ready_date = date;
                processed_days = processed_days.saturating_add(1);
                last_completed_date = Some(date);
            }

            if let Some(eligibility_date) = last_completed_date {
                Self::deposit_event(Event::<T>::PopulationDateReady { eligibility_date });
            }
            used
        }

        fn scope_matches(
            identity: &VotingIdentity<BlockNumberFor<T>>,
            scope: &PopulationScope,
        ) -> bool {
            match scope {
                PopulationScope::Country => true,
                PopulationScope::Province(p) => &identity.residence_province_code == p,
                PopulationScope::City(p, c) => {
                    &identity.residence_province_code == p && &identity.residence_city_code == c
                }
                PopulationScope::Town(p, c, t) => {
                    &identity.residence_province_code == p
                        && &identity.residence_city_code == c
                        && &identity.residence_town_code == t
                }
            }
        }

        pub fn population_count_for_scope(scope: &PopulationScope) -> u64 {
            match scope {
                PopulationScope::Country => CountryVotingCount::<T>::get(),
                PopulationScope::Province(p) => ProvinceVotingCount::<T>::get(p.clone()),
                PopulationScope::City(p, c) => CityVotingCount::<T>::get((p.clone(), c.clone())),
                PopulationScope::Town(p, c, t) => {
                    TownVotingCount::<T>::get((p.clone(), c.clone(), t.clone()))
                }
            }
        }

        /// 从当前绑定钱包查询唯一有效人员 CID，适用于公民 CTZN 和居民 NATP。 / Query the only valid person CID from the current binding wallet, which is applicable to citizen CTZN and resident NATP.
        /// 任一方向的绑定缺失或错配、CID 非法或登记无效时返回 `None`。 / Return `None` when the binding in either direction is missing or mismatched, CID is illegal or the registration is invalid.
        pub fn person_cid(wallet: &T::AccountId) -> Option<CidNumberBound> {
            Self::person_cid_at(wallet, |key| {
                Ok(sp_io::storage::get(key).map(|v| v.to_vec()))
            })
            .ok()
            .flatten()
        }

        /// 查询有效人员 CID 当前绑定的唯一钱包，校验与 `person_cid` 相同。 / Query the unique wallet currently bound by the valid person CID, and check the same as `person_cid`.
        pub fn person_account(person_cid: &CidNumberBound) -> Option<T::AccountId> {
            Self::person_account_at(person_cid, |key| {
                Ok(sp_io::storage::get(key).map(|v| v.to_vec()))
            })
            .ok()
            .flatten()
        }

        /// 在指定只读状态上核对人员双向绑定，迁移核验与普通业务共用唯一规则。 / Check the two-way binding of personnel on the specified read-only state, and the migration verification shares the unique rules with ordinary business.
        /// 读取或编码错误单独返回，不能把损坏状态解释为未绑定。 / Reading or encoding errors are returned separately, and the damaged status cannot be interpreted as unbound.
        pub fn person_cid_at(
            wallet: &T::AccountId,
            read: impl Fn(&[u8]) -> Result<Option<Vec<u8>>, DispatchError>,
        ) -> Result<Option<CidNumberBound>, DispatchError> {
            let Some(cid) = Self::read_person_value::<CidNumberBound>(
                &CidByAccountId::<T>::hashed_key_for(wallet),
                &read,
            )?
            else {
                return Ok(None);
            };
            let Some(main) = Self::read_person_value::<T::AccountId>(
                &AccountIdByCid::<T>::hashed_key_for(&cid),
                &read,
            )? else {
                return Ok(None);
            };
            if &main != wallet {
                let backups = Self::read_person_value::<[T::AccountId; 2]>(
                    &BackupAccountsByCid::<T>::hashed_key_for(&cid),
                    &read,
                )?;
                if !backups.is_some_and(|accounts|
                    !accounts.contains(&main) && accounts[0] != accounts[1] && accounts.contains(wallet)
                ) {
                    return Ok(None);
                }
            }
            Ok(Self::active_person_at(&cid, &read)?.then_some(cid))
        }

        /// 指定状态中的人员CID正向查询；缺失或错配返回空，损坏状态返回错误。 / Personnel CID in the specified state is a positive query; missing or mismatch returns empty, and the damaged status returns an error.
        pub fn person_account_at(
            person_cid: &CidNumberBound,
            read: impl Fn(&[u8]) -> Result<Option<Vec<u8>>, DispatchError>,
        ) -> Result<Option<T::AccountId>, DispatchError> {
            let Some(wallet) = Self::read_person_value::<T::AccountId>(
                &AccountIdByCid::<T>::hashed_key_for(person_cid),
                &read,
            )?
            else {
                return Ok(None);
            };
            if Self::read_person_value::<CidNumberBound>(
                &CidByAccountId::<T>::hashed_key_for(&wallet),
                &read,
            )?
            .as_ref()
                != Some(person_cid)
            {
                return Ok(None);
            }
            Ok(Self::active_person_at(person_cid, &read)?.then_some(wallet))
        }

        fn active_person_at(
            person_cid: &CidNumberBound,
            read: &impl Fn(&[u8]) -> Result<Option<Vec<u8>>, DispatchError>,
        ) -> Result<bool, DispatchError> {
            // 共用解析器允许输入去除首尾空白，存储键必须使用规范 CID 原文。 / The shared parser allows the input to remove the beginning and end blanks, and the storage key must use the specification CID original text.
            let Ok(text) = core::str::from_utf8(person_cid.as_slice()) else {
                return Ok(false);
            };
            if text.trim() != text || Self::ensure_valid_self_registrable_cid(person_cid).is_err() {
                return Ok(false);
            }
            Ok(Self::read_person_value::<CidRecord<BlockNumberFor<T>>>(
                &CidRegistry::<T>::hashed_key_for(person_cid),
                &read,
            )?
            .is_some_and(|record| {
                record.status == CidRecordStatus::Active && record.revoked_at.is_none()
            }))
        }

        fn read_person_value<V: Decode>(
            key: &[u8],
            read: &impl Fn(&[u8]) -> Result<Option<Vec<u8>>, DispatchError>,
        ) -> Result<Option<V>, DispatchError> {
            use codec::DecodeAll;
            read(key)?
                .map(|raw| {
                    V::decode_all(&mut raw.as_slice())
                        .map_err(|_| DispatchError::Other("人员绑定状态编码错误"))
                })
                .transpose()
        }

        /// 从身份 Storage 构造完整公民主体。 / Construct a complete citizen from identity Storage.
        ///
        /// 账户反向 CID、CID 正向账户、CID 身份和 CID 登记状态必须同时一致；身份或 / Account reverse CID, CID forward account, CID identity and CID registration status must be consistent at the same time; identity or
        /// CID 已吊销、任一方向绑定缺失或错配都返回 `None`，不得退化为裸账户授权。 / CID has been revoked, missing or mismatched binding in any direction will return `None` and shall not be degenerated into bare account authorization.
        pub fn citizen_subject(who: &T::AccountId) -> Option<CitizenSubject<T::AccountId>> {
            let cid_number = Self::cid_for_signer(who)?;
            let identity = VotingIdentityByCid::<T>::get(&cid_number)?;
            if identity.citizen_status != CitizenStatus::Normal {
                return None;
            }
            let record = CidRegistry::<T>::get(&cid_number)?;
            if record.status != CidRecordStatus::Active {
                return None;
            }
            Some(CitizenSubject {
                cid_number,
                account_id: who.clone(),
            })
        }

        pub fn has_registered_candidate(cid: &CidNumberBound) -> bool {
            VotingIdentityByCid::<T>::get(cid)
                .is_some_and(|identity| identity.citizen_status == CitizenStatus::Normal)
                && CandidateIdentityByCid::<T>::contains_key(cid)
        }

        /// 返回投票引擎生成提案快照所需的同源人口数据。 / Return to the same-source population data required by the voting engine to generate a snapshot of the proposal.
        ///
        /// 本函数只读取 identity 自有的四级人口计数、资格 revision 和日期， / This function reads only the four levels of population counts, qualification revision, and date owned by identity,
        /// 不创建、保存或释放任何投票快照。 / Do not create, save or release any voting snapshots.
        pub fn governance_population_data(scope: &PopulationScope) -> Option<PopulationData> {
            if PopulationMaintenanceFault::<T>::get().is_some() {
                return None;
            }
            let current_date = Self::current_date_int();
            if current_date == 0 || PopulationReadyDate::<T>::get() != current_date {
                return None;
            }
            Some(PopulationData {
                scope: scope.clone(),
                eligible_total: Self::population_count_for_scope(scope),
                eligibility_revision: NextEligibilityRevision::<T>::get(),
                eligibility_date: current_date,
            })
        }

        /// 按快照 revision 二分定位永久 CID 当时的身份版本。 / According to the snapshot revision, locate the identity version of the permanent CID at that time.
        fn identity_at_revision(
            cid_number: &CidNumberBound,
            revision: u64,
        ) -> Option<VotingIdentity<BlockNumberFor<T>>> {
            let count = VotingEligibilityVersionCount::<T>::get(cid_number);
            if count == 0 {
                return None;
            }
            let mut low = 0u64;
            let mut high = count;
            while low < high {
                let mid = low.saturating_add(high.saturating_sub(low) / 2);
                let version = VotingEligibilityVersions::<T>::get(cid_number, mid)?;
                if version.valid_from_revision <= revision {
                    low = mid.saturating_add(1);
                } else {
                    high = mid;
                }
            }
            if low == 0 {
                return None;
            }
            let version = VotingEligibilityVersions::<T>::get(cid_number, low.saturating_sub(1))?;
            if version
                .valid_until_revision
                .map(|until| revision >= until)
                .unwrap_or(false)
            {
                return None;
            }
            Some(version.identity)
        }

        /// 使用 identity 自有历史验证账户在投票引擎快照时点是否具备资格。 / Use identity to verify whether the account is qualified at the time of the voting engine snapshot.
        pub fn voting_subject_at_population_data(
            who: &T::AccountId,
            population_data: &PopulationData,
        ) -> Option<CitizenSubject<T::AccountId>> {
            let cid_number = Self::cid_for_signer(who)?;
            let identity =
                Self::identity_at_revision(&cid_number, population_data.eligibility_revision)?;
            (Self::identity_counts_as_voter(&identity)
                && Self::passport_window_valid_on(&identity, population_data.eligibility_date)
                && Self::scope_matches(&identity, &population_data.scope))
            .then(|| CitizenSubject {
                cid_number,
                account_id: who.clone(),
            })
        }
    }

    impl<T: Config> crate::CitizenIdentityProvider<T::AccountId> for Pallet<T> {
        fn citizen_subject(who: &T::AccountId) -> Option<CitizenSubject<T::AccountId>> {
            Pallet::<T>::citizen_subject(who)
        }

        // 消费端全量校验:身份存在(注册时已锁定 CID↔账户一对一并验公民签名)、 / Full verification of the consumer terminal: identity exists (pinned CID↔ account one-on-one and citizen signature at the time of registration),
        // 状态 NORMAL、护照有效期窗口内、居住地在作用域内。 / Status NORMAL, within the validity window of the passport, and the place of residence within the scope.
        fn voting_subject(
            who: &T::AccountId,
            scope: &PopulationScope,
        ) -> Option<CitizenSubject<T::AccountId>> {
            let subject = Pallet::<T>::citizen_subject(who)?;
            VotingIdentityByCid::<T>::get(&subject.cid_number).and_then(|identity| {
                (Self::identity_counts_as_voter(&identity)
                    && Self::passport_window_valid(&identity)
                    && Self::scope_matches(&identity, scope))
                .then_some(subject)
            })
        }

        fn candidate_subject(
            who: &T::AccountId,
            scope: &PopulationScope,
        ) -> Option<CitizenSubject<T::AccountId>> {
            let subject = Self::voting_subject(who, scope)?;
            CandidateIdentityByCid::<T>::contains_key(&subject.cid_number).then_some(subject)
        }

        fn population_data(scope: &PopulationScope) -> Option<PopulationData> {
            Self::governance_population_data(scope)
        }

        fn voting_subject_at(
            who: &T::AccountId,
            population_data: &PopulationData,
        ) -> Option<CitizenSubject<T::AccountId>> {
            Self::voting_subject_at_population_data(who, population_data)
        }
    }
}

#[cfg(test)]
#[path = "../tests/mod.rs"]
mod tests;
