//! 账户生命周期、手续费、公民付和清算。 / Account lifecycle, fees, Citizen Pay and clearing.

use super::*;
use alloc::vec::Vec;

use onchain::NrcAccountProvider as _;
pub fn is_stake_account(address: &AccountId) -> bool {
    genesis::cid::country::country_ch::COUNTRY_CH
        .iter()
        .any(|n| address == &AccountId::new(n.stake_account))
}

fn is_reserved_pay_account(address: &AccountId) -> bool {
    genesis::cid::country::country_ch::COUNTRY_CH
        .iter()
        .any(|n| address == &AccountId::new(n.pay_account))
}

/// 检查是否为国家储委会安全基金账户。 / Check whether it is a safety fund account of the National Reserve Board.
fn is_safety_fund_account(address: &AccountId) -> bool {
    address == &AccountId::new(genesis::cid::country::country_cb::SAFETY_FUND_ACCOUNT)
}

/// 检查是否为国家储委会两和基金账户。 / Check whether this is the National Reserve Committee Reconciliation Fund account.
fn is_nrc_he_account(address: &AccountId) -> bool {
    address == &AccountId::new(genesis::cid::country::country_cb::NRC_HE_ACCOUNT)
}

/// 检查是否为储委会公民付账户（44 个机构的 pay_account）。 / Check whether it is the Citizen Pay account of the Reserve Committee (pay_account of 44 institutions).
fn is_cb_pay_account(address: &AccountId) -> bool {
    genesis::cid::country::country_cb::COUNTRY_CB
        .iter()
        .any(|n| address == &AccountId::new(n.pay_account))
}

/// 检查是否为公民链技术发展基金会公民付账户。 / Check whether it is a CitizenChain technology development foundation Citizen Pay account.
fn is_citizenchain_pay_account(address: &AccountId) -> bool {
    address
        == &AccountId::new(
            genesis::genesis::CITIZENCHAIN_FOUNDATION.pay_account,
        )
}

fn is_reserved_main_account(address: &AccountId) -> bool {
    let raw: &[u8] = address.as_ref();
    if raw.len() != 32 {
        return false;
    }
    let mut addr = [0u8; 32];
    addr.copy_from_slice(raw);
    genesis::cid::country::country_zb::is_reserved_main_account(&addr)
}

/// 是否为某私法人股份公司（SFGF）的【清算账户】（承载 L2 用户存款准备金）。 / Whether it is the [clearing account] of a private legal entity joint stock company (SFGF) (carrying the deposit reserve of L2 users).
///
/// 清算账户是运行期动态注册的私权机构账户，不在任何创世保留表内，故用私法人反查 / The liquidation account is a private institutional account that is dynamically registered during the operation period. It is not in any creation reservation form, so it is counter-checked by a private legal person.
/// 索引 `privateentity::AccountRegisteredCid` 按 `account_name == "清算账户"` 判定。 / The index `privateentity::AccountRegisteredCid` is judged according to `account_name == "clearing account"`.
/// 清算行已确认是私法人（SFGF），只查 privateentity。
fn is_clearing_account(address: &AccountId) -> bool {
    privateentity::AccountRegisteredCid::<Runtime>::get(address)
        .map(|info| info.account_name.as_slice() == genesis::accounts::RESERVED_NAME_CLEARING)
        .unwrap_or(false)
}

/// 是否为联邦安全局（FSC）的【联邦公民安全基金】账户。 / Whether it is a [Federal Citizen safety fund] account of the Federal Security Service (FSC).
///
/// FSC 是总统府下属公权机构，故查 `publicentity::AccountRegisteredCid` 反查索引， / FSC is a public authority under the Presidential Office, so check the `publicentity::AccountRegisteredCid` reverse index,
/// 按 `account_name == "联邦公民安全基金"` 判定。该基金为 FSC 专属，其他机构没有。 / Judged by `account_name == "Federal citizen safety fund"`. This fund is exclusive to FSC, not for other institutions.
fn is_federal_citizen_security_fund_account(address: &AccountId) -> bool {
    publicentity::AccountRegisteredCid::<Runtime>::get(address)
        .map(|info| info.account_name.as_slice() == genesis::accounts::RESERVED_NAME_FCSF)
        .unwrap_or(false)
}

type AccountData = pallet_balances::AccountData<Balance>;
type ReapedNonces = StorageMap<ReapedNonceStore, Blake2_128Concat, AccountId, Nonce, OptionQuery>;

struct ReapedNonceStore;

impl StorageInstance for ReapedNonceStore {
    fn pallet_prefix() -> &'static str {
        "Runtime"
    }

    const STORAGE_PREFIX: &'static str = "ReapedNonces";
}

fn register_nonce_weight(weight: Weight) {
    if System::block_number() != 0 {
        System::register_extra_weight_unchecked(
            weight.saturating_add(RocksDbWeight::get().reads(1)),
            DispatchClass::Mandatory,
        );
    }
}

/// FRAME 回收记录前留下已用账户的 nonce。零余额期间只保存该序号。 / FRAME Leave the nonce of the used account before recycling the record. Only the serial number is saved during the period of zero balance.
pub struct SaveAccountNonce;

impl OnKilledAccount<AccountId> for SaveAccountNonce {
    fn on_killed_account(who: &AccountId) {
        let nonce = System::account_nonce(who);
        let db = RocksDbWeight::get();
        let mut weight = db.reads(1);
        if nonce != 0 {
            ReapedNonces::mutate(who, |stored| {
                *stored = Some(stored.unwrap_or_default().max(nonce));
            });
            weight = weight.saturating_add(
                Weight::from_parts(2_000_000, 3_593).saturating_add(db.reads_writes(1, 1)),
            );
        }
        register_nonce_weight(weight);
    }
}

/// 入金路径还原已回收账号的 nonce，随后由原 System 账户记录继续维护。 / The deposit path restores the nonce of the recovered account, and then continues to be maintained by the original System account record.
pub struct RuntimeBalanceAccounts;

impl StoredMap<AccountId, AccountData> for RuntimeBalanceAccounts {
    fn get(who: &AccountId) -> AccountData {
        <System as StoredMap<AccountId, AccountData>>::get(who)
    }

    fn try_mutate_exists<R, E: From<sp_runtime::DispatchError>>(
        who: &AccountId,
        mutate: impl FnOnce(&mut Option<AccountData>) -> Result<R, E>,
    ) -> Result<R, E> {
        <System as StoredMap<AccountId, AccountData>>::try_mutate_exists(who, |data| {
            let old = data.as_ref().cloned().unwrap_or_default();
            let before = old.free.saturating_add(old.reserved);
            let funded = data.as_ref().is_some_and(|account| account.free != 0);
            let result = mutate(data)?;
            let new = data.as_ref().cloned().unwrap_or_default();
            let after = new.free.saturating_add(new.reserved);
            let settles_reserve = new.free == old.free && new.reserved < old.reserved
                && new.frozen <= old.frozen;
            if (before > after || new.reserved > old.reserved || new.frozen > old.frozen)
                && !settles_reserve
                && System::block_number() != 0
            {
                register_nonce_weight(RocksDbWeight::get().reads(4));
                if inactivity::institution_wallet_closing(who) && !inactivity::is_cleanup()
                    && offbank::ClosingDebit::<Runtime>::get().as_ref() != Some(who) {
                    return Err(sp_runtime::DispatchError::Other("机构账户已停办").into());
                }
            }
            if before != after && System::block_number() != 0 {
                inactivity::BalanceChanges::insert(who, ());
                register_nonce_weight(RocksDbWeight::get().writes(1));
            }
            if after > before && System::block_number() != 0 {
                // Balances 的转账在借方扣款后入账。底层入账不能在此拒绝，
                // 业务入口先验目标；退款等内部来款提交后让清扫重查。
                inactivity::credited(who);
            }
            if !funded && data.as_ref().is_some_and(|account| account.free != 0) {
                let db = RocksDbWeight::get();
                let mut weight = Weight::from_parts(2_000_000, 3_593).saturating_add(db.reads(1));
                // Balances 已建立正常提供者引用，System 随后只更新余额字段。 / Balances has established a normal provider reference, and System then only updates the balance field.
                if let Some(nonce) = ReapedNonces::take(who) {
                    frame_system::Account::<Runtime>::mutate(who, |account| {
                        account.nonce = account.nonce.max(nonce);
                    });
                    weight = weight.saturating_add(db.reads_writes(1, 2));
                }
                register_nonce_weight(weight);
            }
            Ok(result)
        })
    }
}

mod inactivity {
    use super::*;
    use alloc::collections::{BTreeMap, BTreeSet};
    use codec::{Decode, Encode, MaxEncodedLen};
    use frame_support::{
        pallet_prelude::{OptionQuery, ValueQuery},
        storage::{
            types::{StorageDoubleMap, StorageValue},
            with_storage_layer,
        },
        traits::Currency,
    };
    use sp_runtime::{DispatchError, DispatchResult};

    type Cid = identity::CidNumberBound;
    const WINDOW: BlockNumber = 17_520;
    const PERSON_LIMIT: Balance = 10_000;
    const ENTITY_LIMIT: Balance = 100_000;
    const CLEANUP_ROWS: u32 = 128;
    const CLEANUP_PER_BLOCK: u32 = 4;
    type Transfers =
        frame_support::BoundedVec<(BlockNumber, u32), frame_support::traits::ConstU32<WINDOW>>;

    #[derive(Clone, Default, Decode, Encode, MaxEncodedLen)]
    struct Activity {
        first: BlockNumber,
        low: Option<BlockNumber>,
        transfers: Transfers,
    }

    #[derive(Clone, Default, Decode, Encode, MaxEncodedLen)]
    struct Sweep {
        after: Option<SweepCursor>,
        blocked: bool,
        done: bool,
    }

    macro_rules! prefix {
        ($($name:ident),+ $(,)?) => {$(
            pub(super) struct $name;
            impl StorageInstance for $name {
                fn pallet_prefix() -> &'static str { "RuntimeInactivity" }
                const STORAGE_PREFIX: &'static str = stringify!($name);
            }
        )+};
    }
    prefix!(
        BalanceChangesStore,
        ActivityStore,
        DueStore,
        CursorStore,
        BackfillStore,
        DeletedStore,
        DeletedCidsStore,
        CleanupCursorStore,
        CleanupStore,
        SweepStore
    );
    pub(super) type BalanceChanges =
        StorageMap<BalanceChangesStore, Blake2_128Concat, AccountId, (), OptionQuery>;
    type Activities = StorageMap<ActivityStore, Blake2_128Concat, Cid, Activity, OptionQuery>;
    type Due = StorageDoubleMap<
        DueStore,
        Blake2_128Concat,
        BlockNumber,
        Blake2_128Concat,
        Cid,
        (),
        OptionQuery,
    >;
    type Cursor = StorageValue<CursorStore, BlockNumber, OptionQuery>;
    type Backfill = StorageValue<BackfillStore, (u8, Option<Cid>), ValueQuery>;
    use entitybase::institution::closing::{Deadlines, Job, Jobs};
    type CleanupCursor = StorageValue<CleanupCursorStore, Cid, OptionQuery>;
    type Cleanup = StorageValue<CleanupStore, (), OptionQuery>;
    type SweepCursor = frame_support::BoundedVec<u8, frame_support::traits::ConstU32<256>>;
    type Sweeps = StorageMap<SweepStore, Blake2_128Concat, Cid, Sweep, ValueQuery>;
    type Deleted = StorageMap<DeletedStore, Blake2_128Concat, Cid, BlockNumber, OptionQuery>;
    type DeletedCids = StorageValue<
        DeletedCidsStore,
        frame_support::BoundedVec<Cid, frame_support::traits::ConstU32<CLEANUP_PER_BLOCK>>,
        ValueQuery,
    >;

    pub(super) fn proof(cid: &Cid) -> (Vec<u8>, Vec<u8>) {
        (
            Deleted::hashed_key_for(cid),
            Activities::hashed_key_for(cid),
        )
    }

    pub(super) fn institution_wallet_closing(who: &AccountId) -> bool {
        publicentity::AccountRegisteredCid::<Runtime>::get(who)
            .map(|row| row.cid_number)
            .or_else(|| {
                privateentity::AccountRegisteredCid::<Runtime>::get(who).map(|row| row.cid_number)
            })
            .is_some_and(|cid| {
                entitybase::institution::closing::stopped(&cid, System::block_number())
            })
    }

    pub(super) fn is_cleanup() -> bool {
        Cleanup::exists()
    }

    pub(super) fn credited(who: &AccountId) {
        let cid = publicentity::AccountRegisteredCid::<Runtime>::get(who)
            .map(|row| row.cid_number)
            .or_else(|| {
                privateentity::AccountRegisteredCid::<Runtime>::get(who).map(|row| row.cid_number)
            });
        register_nonce_weight(RocksDbWeight::get().reads(3));
        if let Some(cid) = cid.filter(|cid| Jobs::contains_key(cid)) {
            Sweeps::remove(cid);
            register_nonce_weight(RocksDbWeight::get().writes(1));
        }
    }

    pub(super) fn person_due(raw: &[u8], now: BlockNumber) -> bool {
        use codec::DecodeAll;
        let Ok(mut activity) = Activity::decode_all(&mut &raw[..]) else {
            return false;
        };
        activity
            .transfers
            .retain(|(block, _)| block.saturating_add(WINDOW) > now);
        activity.first != 0 && due_at(&activity, PERSON_LIMIT, now) <= now
    }

    enum Subject {
        Person(Option<AccountId>),
        Public(Option<AccountId>),
        Private(Option<AccountId>),
    }

    impl Subject {
        fn get(cid: &Cid) -> Option<Self> {
            if identity::CidRegistry::<Runtime>::contains_key(cid) {
                let parts = genesis::cid::number::parse_cid_number_parts_bytes(cid).ok()?;
                if !matches!(&parts.institution, b"CTZN" | b"NATP") {
                    return None;
                }
                return Some(Self::Person(identity::AccountIdByCid::<Runtime>::get(cid)));
            }
            if entitybase::institution::fixed_institution_by_cid(cid).is_some() {
                return None;
            }
            let account = || {
                RuntimeInstitutionQuery::lookup_institution_account(
                    cid,
                    genesis::accounts::RESERVED_NAME_MAIN,
                )
            };
            if let Some(info) = publicentity::Institutions::<Runtime>::get(cid) {
                return (info.created_at != 0).then(|| Self::Public(account()));
            }
            privateentity::Institutions::<Runtime>::get(cid)
                .filter(|info| info.created_at != 0)
                .map(|_| Self::Private(account()))
        }

        fn wallet(&self) -> Option<&AccountId> {
            match self {
                Self::Person(wallet) | Self::Public(wallet) | Self::Private(wallet) => {
                    wallet.as_ref()
                }
            }
        }

        fn threshold(&self) -> Balance {
            match self {
                Self::Person(_) => PERSON_LIMIT,
                _ => ENTITY_LIMIT,
            }
        }
    }

    fn cid_of(account: &AccountId) -> Option<Cid> {
        identity::CidByAccountId::<Runtime>::get(account)
            .or_else(|| {
                publicentity::AccountRegisteredCid::<Runtime>::get(account)
                    .map(|entry| entry.cid_number)
            })
            .or_else(|| {
                privateentity::AccountRegisteredCid::<Runtime>::get(account)
                    .map(|entry| entry.cid_number)
            })
    }

    fn main_cid(account: &AccountId) -> Option<Cid> {
        let cid = cid_of(account)?;
        (Subject::get(&cid)?.wallet() == Some(account)).then_some(cid)
    }

    fn clearing_cid(account: &AccountId) -> Option<Cid> {
        let claim = privateentity::AccountRegisteredCid::<Runtime>::get(account)?;
        (claim.account_name.as_slice() == genesis::accounts::RESERVED_NAME_CLEARING)
            .then_some(claim.cid_number)
    }

    fn due_at(activity: &Activity, threshold: Balance, now: BlockNumber) -> BlockNumber {
        let mut total = 0u128;
        let mut trade_due = now;
        for (block, amount) in activity.transfers.iter().rev() {
            total += Balance::from(*amount);
            if total >= threshold {
                trade_due = block.saturating_add(WINDOW);
                break;
            }
        }
        let balance_due = activity
            .low
            .map_or(BlockNumber::MAX, |low| low.saturating_add(WINDOW - 1));
        balance_due
            .min(trade_due)
            .max(activity.first.saturating_add(WINDOW - 1))
    }

    fn observe(cid: &Cid, amount: Balance, now: BlockNumber) {
        if entitybase::institution::closing::stopped(cid, now) {
            return;
        }
        let Some(subject) = Subject::get(cid) else {
            return;
        };
        let mut activity = Activities::get(cid).unwrap_or(Activity {
            first: now,
            ..Default::default()
        });
        let threshold = subject.threshold();
        activity
            .transfers
            .retain(|(block, _)| block.saturating_add(WINDOW) > now);
        if amount != 0 {
            let amount = amount.min(threshold) as u32;
            if let Some((block, last)) = activity
                .transfers
                .last_mut()
                .filter(|(block, _)| *block == now)
            {
                debug_assert_eq!(*block, now);
                *last = last.saturating_add(amount).min(threshold as u32);
            } else {
                // 每个区块只合计一条，到期行已清除，最多保留一个窗口。
                let _ = activity.transfers.try_push((now, amount));
            }
        }
        let low = subject
            .wallet()
            .map_or(0, <Balances as Currency<AccountId>>::total_balance)
            < threshold;
        activity.low = low.then(|| activity.low.unwrap_or(now));
        if let Some(previous) = Deadlines::get(cid) {
            Due::remove(previous, cid);
        }
        let next = due_at(&activity, threshold, now);
        Due::insert(next, cid, ());
        Deadlines::insert(cid, next);
        Activities::insert(cid, activity);
        Cursor::mutate(|cursor| *cursor = Some(cursor.map_or(now, |old| old.min(now))));
    }

    fn enroll(observed: &mut BTreeMap<Cid, Balance>) {
        let (mut kind, mut after) = Backfill::get();
        if kind > 2 {
            return;
        }
        for _ in 0..64 {
            let current = match kind {
                0 => after.as_ref().map_or_else(
                    || identity::CidRegistry::<Runtime>::iter_keys().next(),
                    |cid| {
                        identity::CidRegistry::<Runtime>::iter_from_key(cid)
                            .next()
                            .map(|(key, _)| key)
                    },
                ),
                1 => after.as_ref().map_or_else(
                    || publicentity::Institutions::<Runtime>::iter_keys().next(),
                    |cid| {
                        publicentity::Institutions::<Runtime>::iter_from_key(cid)
                            .next()
                            .map(|(key, _)| key)
                    },
                ),
                2 => after.as_ref().map_or_else(
                    || privateentity::Institutions::<Runtime>::iter_keys().next(),
                    |cid| {
                        privateentity::Institutions::<Runtime>::iter_from_key(cid)
                            .next()
                            .map(|(key, _)| key)
                    },
                ),
                _ => break,
            };
            if let Some(cid) = current {
                if !Activities::contains_key(&cid) {
                    observed.entry(cid.clone()).or_default();
                }
                after = Some(cid);
            } else {
                kind += 1;
                after = None;
            }
        }
        Backfill::put((kind, after));
        register_nonce_weight(RocksDbWeight::get().reads_writes(130, 1));
    }

    fn release_balance(account: &AccountId) -> Result<bool, DispatchError> {
        use frame_support::traits::fungible::{Inspect, InspectHold};
        use frame_support::traits::tokens::{Fortitude, Preservation};
        use pallet_revive::{AccountId32Mapper, AddressMapper};

        // 地址映射押金由 Revive 按原业务规则解除。其他押金保留所属模块的结清入口。
        let reason = pallet_revive::HoldReason::AddressMapping.into();
        if <Balances as InspectHold<AccountId>>::balance_on_hold(&reason, account) != 0 {
            type Mapper = AccountId32Mapper<Runtime>;
            frame_support::ensure!(
                Mapper::to_account_id(&Mapper::to_address(account)) == *account,
                DispatchError::Other("地址映射押金归属不符")
            );
            Mapper::unmap(account)?;
        }
        Ok(<Balances as Inspect<AccountId>>::reducible_balance(
            account,
            Preservation::Expendable,
            Fortitude::Polite,
        ) == <Balances as Currency<AccountId>>::total_balance(account))
    }

    fn sweep(account: &AccountId, fund: &AccountId) -> DispatchResult {
        let amount = Balances::total_balance(account);
        if amount != 0 {
            let expected = Balances::free_balance(fund)
                .checked_add(amount)
                .ok_or(DispatchError::Other("安全基金余额溢出"))?;
            <Balances as Currency<AccountId>>::transfer(
                account,
                fund,
                amount,
                frame_support::traits::ExistenceRequirement::AllowDeath,
            )?;
            frame_support::ensure!(
                Balances::total_balance(account) == 0 && Balances::free_balance(fund) == expected,
                DispatchError::Other("机构余额未结清")
            );
        }
        Ok(())
    }

    macro_rules! sweep_accounts {
        ($cid:expr, $fund:expr, $entity:ident, $pallet:ident) => {{
            let mut sweep_state = Sweeps::get($cid);
            if sweep_state.done {
                return $pallet::deregister($cid, CLEANUP_ROWS);
            }
            let account = match sweep_state.after.take() {
                Some(cursor) => $entity::InstitutionAccounts::<Runtime>::iter_prefix_from(
                    $cid,
                    cursor.into_inner(),
                )
                .next(),
                None => $entity::InstitutionAccounts::<Runtime>::iter_prefix($cid).next(),
            };
            if let Some((name, account)) = account {
                frame_support::ensure!(
                    RuntimeInstitutionQuery::account_belongs_to($cid, &account.account_id),
                    DispatchError::Other("注销账户归属不符")
                );
                let next = SweepCursor::try_from(
                    $entity::InstitutionAccounts::<Runtime>::hashed_key_for($cid, &name),
                )
                .map_err(|_| DispatchError::Other("机构账户游标越界"))?;
                if name.as_slice() != genesis::accounts::RESERVED_NAME_CLEARING {
                    if release_balance(&account.account_id)? {
                        sweep(&account.account_id, $fund)?;
                        if genesis::accounts::institution_protocol_kind_by_name(&name).is_none() {
                            $pallet::remove_empty_account($cid, &name)?;
                        }
                    } else {
                        sweep_state.blocked = true;
                    }
                }
                sweep_state.after = Some(next);
            } else {
                sweep_state.done = !sweep_state.blocked;
                sweep_state.blocked = false;
            }
            Sweeps::insert($cid, sweep_state);
            Ok(false)
        }};
    }

    fn retire(cid: &Cid, subject: Subject) -> Result<bool, DispatchError> {
        let fund = AccountId::new(genesis::cid::country::country_cb::SAFETY_FUND_ACCOUNT);
        match subject {
            Subject::Person(_) => {
                CitizenVote::remove_identity(cid)?;
                if !PublicEntity::remove_person_assignments(cid)?
                    || !PrivateEntity::remove_person_assignments(cid)?
                {
                    return Ok(false);
                }
                let scopes: Vec<_> =
                    publicentity::GovernmentResidenceQualifications::<Runtime>::iter_key_prefix(
                        cid,
                    )
                    .take(CLEANUP_ROWS as usize)
                    .collect();
                if !scopes.is_empty() {
                    for scope in scopes {
                        publicentity::GovernmentResidenceQualifications::<Runtime>::remove(
                            cid, scope,
                        );
                    }
                    return Ok(false);
                }
                crate::Identity::deregister(cid, CLEANUP_ROWS)
            }
            Subject::Public(_) => sweep_accounts!(cid, &fund, publicentity, PublicEntity),
            Subject::Private(_) => {
                if let Some(reserve) = RuntimeInstitutionQuery::lookup_institution_account(
                    cid,
                    genesis::accounts::RESERVED_NAME_CLEARING,
                ) {
                    if offbank::RegistrationId::<Runtime>::contains_key(cid)
                        && !offbank::ClosingSeals::<Runtime>::contains_key(cid)
                    {
                        return Ok(false);
                    }
                    if !release_balance(&reserve)? {
                        // 其他账户继续结清，清算账户的原路退款在所属模块解除限制后恢复。
                        if Sweeps::get(cid).done {
                            return Ok(false);
                        }
                        return sweep_accounts!(cid, &fund, privateentity, PrivateEntity);
                    }
                    let (payments, finished) = offbank::deposit::refund_step::<Runtime>(
                        cid,
                        &reserve,
                        &fund,
                        CLEANUP_ROWS,
                    )?;
                    for (recipient, amount) in payments {
                        if let Some(other) = clearing_cid(&recipient) {
                            offbank::deposit::credit::<Runtime>(&other, &reserve, 0, amount)?;
                        }
                    }
                    if !finished {
                        return Ok(false);
                    }
                }
                sweep_accounts!(cid, &fund, privateentity, PrivateEntity)
            }
        }
    }

    fn admit(now: BlockNumber) {
        let Some(mut block) = Cursor::get() else {
            return;
        };
        let db = RocksDbWeight::get();
        let weight = db
            .reads_writes(10, 7)
            .saturating_add(Weight::from_parts(10_000_000, 150_000));
        let maximum = RuntimeBlockWeights::get().max_block;
        for _ in 0..64 {
            if block > now
                || !System::block_weight()
                    .total()
                    .saturating_add(weight)
                    .all_lte(maximum)
            {
                break;
            }
            register_nonce_weight(weight);
            let Some(cid) = Due::iter_key_prefix(block).next() else {
                block = block.saturating_add(1);
                continue;
            };
            Due::remove(block, &cid);
            let Some(subject) = Subject::get(&cid) else {
                Activities::remove(&cid);
                Deadlines::remove(&cid);
                continue;
            };
            if Deadlines::get(&cid) != Some(block) {
                continue;
            }
            // 下一个区块即拒绝该主体的新业务，即使本块的推进预算已经用完。
            Jobs::insert(&cid, Job { started: block });
            Deadlines::remove(&cid);
            if matches!(subject, Subject::Person(_)) {
                let _ = with_storage_layer(|| CitizenVote::remove_identity(&cid));
            }
        }
        Cursor::put(block);
    }

    fn process(now: BlockNumber) {
        admit(now);
        let weight = RocksDbWeight::get()
            .reads_writes(4_096, 4_096)
            .saturating_add(Weight::from_parts(100_000_000, 2_000_000));
        let maximum = RuntimeBlockWeights::get().max_block;
        let mut visited = BTreeSet::new();
        let mut cursor = CleanupCursor::get();
        for _ in 0..CLEANUP_PER_BLOCK {
            if !System::block_weight()
                .total()
                .saturating_add(weight)
                .all_lte(maximum)
            {
                break;
            }
            let next = cursor
                .as_ref()
                .and_then(|cid| Jobs::iter_keys_from_key(cid).next())
                .or_else(|| Jobs::iter_keys().next());
            let Some(cid) = next else {
                cursor = None;
                break;
            };
            if !visited.insert(cid.clone()) {
                break;
            }
            cursor = Some(cid.clone());
            register_nonce_weight(weight);
            let Some(subject) = Subject::get(&cid) else {
                continue;
            };
            let person = matches!(subject, Subject::Person(_));
            let result = with_storage_layer(|| {
                let issuance = Balances::total_issuance();
                Cleanup::put(());
                let finished = retire(&cid, subject)?;
                Cleanup::kill();
                frame_support::ensure!(
                    Balances::total_issuance() == issuance,
                    DispatchError::Other("注销改变了总发行量")
                );
                if finished {
                    if person {
                        Deleted::insert(&cid, now);
                        DeletedCids::try_mutate(|cids| {
                            cids.try_push(cid.clone())
                                .map_err(|_| DispatchError::Other("注销超出区块预算"))
                        })?;
                    }
                    Activities::remove(&cid);
                    Sweeps::remove(&cid);
                    offbank::ClosingSeals::<Runtime>::remove(&cid);
                    Jobs::remove(&cid);
                }
                Ok::<(), DispatchError>(())
            });
            if result.is_err() {
                sp_io::misc::print_utf8("注销清理待完成".as_bytes());
            }
        }
        CleanupCursor::set(cursor);
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn inactivity_observes_the_full_window_and_either_threshold() {
            let first = 20;
            let mature = first + WINDOW - 1;
            let mut activity = Activity {
                first,
                ..Default::default()
            };
            assert_eq!(due_at(&activity, PERSON_LIMIT, first), mature);
            assert_eq!(due_at(&activity, PERSON_LIMIT, mature), mature);

            activity
                .transfers
                .try_push((first, PERSON_LIMIT as u32))
                .unwrap();
            assert_eq!(due_at(&activity, PERSON_LIMIT, mature), mature + 1);
            activity.low = Some(first);
            assert_eq!(due_at(&activity, PERSON_LIMIT, mature), mature);
            activity.low = None;
            assert_eq!(due_at(&activity, ENTITY_LIMIT, mature), mature);
        }
    }

    pub(super) fn run() {
        let now = System::block_number();
        for cid in DeletedCids::take() {
            Deleted::remove(cid);
        }
        let changed: BTreeSet<_> = BalanceChanges::drain().map(|(wallet, _)| wallet).collect();
        let mut observed = BTreeMap::<Cid, Balance>::new();
        let mut receipts = BTreeMap::<(Option<u32>, AccountId, Cid), Balance>::new();
        let mut credited = BTreeMap::<(Option<u32>, AccountId, Cid), Balance>::new();
        let mut settlements = BTreeSet::<(Option<u32>, AccountId)>::new();
        for record in System::read_events_no_consensus() {
            let index = match record.phase {
                frame_system::Phase::ApplyExtrinsic(index) => Some(index),
                _ => None,
            };
            match record.event {
                RuntimeEvent::Balances(pallet_balances::Event::Transfer { from, to, amount }) => {
                    if let Some(cid) = main_cid(&from) {
                        if cid_of(&to).as_ref() != Some(&cid) {
                            let volume = observed.entry(cid).or_default();
                            *volume = volume.saturating_add(amount);
                        }
                    }
                    if let Some(cid) = clearing_cid(&to) {
                        let receipt = receipts.entry((index, from, cid)).or_default();
                        *receipt = receipt.saturating_add(amount);
                    }
                }
                RuntimeEvent::Offbank(offbank::Event::Deposited {
                    user,
                    offbank_cid,
                    amount,
                    ..
                })
                | RuntimeEvent::Offbank(offbank::Event::OffbankRegistered {
                    registrar_account_id: user,
                    cid_number: offbank_cid,
                    amount,
                    ..
                }) => {
                    let credit = credited.entry((index, user, offbank_cid)).or_default();
                    *credit = credit.saturating_add(amount);
                }
                RuntimeEvent::Offbank(offbank::Event::OffbankBatchSettled {
                    offbank_cid, ..
                }) => {
                    if let Some(reserve) = RuntimeInstitutionQuery::lookup_institution_account(
                        &offbank_cid,
                        genesis::accounts::RESERVED_NAME_CLEARING,
                    ) {
                        settlements.insert((index, reserve));
                    }
                }
                RuntimeEvent::Identity(
                    identity::Event::CidOccupied { cid_number, .. }
                    | identity::Event::CidSelfOccupied { cid_number, .. }
                    | identity::Event::VotingIdentityRegistered { cid_number, .. }
                    | identity::Event::CidAccountIdRebound {
                        cid_number,
                        slot: identity::CidSlot::Main,
                        ..
                    },
                )
                | RuntimeEvent::PublicEntity(publicentity::Event::InstitutionRegistered {
                    cid_number,
                    ..
                })
                | RuntimeEvent::PrivateEntity(
                    privateentity::Event::InstitutionRegistered { cid_number, .. }
                    | privateentity::Event::InstitutionSelfRegistered { cid_number, .. },
                ) => {
                    observed.entry(cid_number).or_default();
                }
                _ => {}
            }
        }
        for ((index, source, cid), amount) in receipts {
            if settlements.contains(&(index, source.clone())) {
                continue;
            }
            let amount = amount.saturating_sub(
                credited
                    .remove(&(index, source.clone(), cid.clone()))
                    .unwrap_or(0),
            );
            if amount != 0 && offbank::deposit::credit::<Runtime>(&cid, &source, 0, amount).is_err()
            {
                sp_io::misc::print_utf8("清算账户入金来源记账失败".as_bytes());
            }
        }
        for wallet in changed {
            if let Some(cid) = main_cid(&wallet) {
                observed.entry(cid).or_default();
            }
        }
        enroll(&mut observed);
        for (cid, amount) in observed {
            observe(&cid, amount, now);
            register_nonce_weight(
                RocksDbWeight::get()
                    .reads_writes(8, 4)
                    .saturating_add(Weight::from_parts(8_000_000, 150_000)),
            );
        }
        process(now);
    }
}

pub struct DeregisterInactive;
impl frame_support::traits::PostTransactions for DeregisterInactive {
    fn post_transactions() {
        inactivity::run();
    }
}

pub fn inactivity_proof_keys(cid: &identity::CidNumberBound) -> (Vec<u8>, Vec<u8>) {
    inactivity::proof(cid)
}

pub fn inactive_person_due(raw: &[u8], now: BlockNumber) -> bool {
    inactivity::person_due(raw, now)
}

pub struct RuntimeNrcAccountProvider;

impl onchain::NrcAccountProvider<AccountId> for RuntimeNrcAccountProvider {
    fn nrc_account() -> Option<AccountId> {
        Some(AccountId::new(
            genesis::cid::country::country_cb::COUNTRY_CB[0].pay_account,
        ))
    }
}

pub struct RuntimeSafetyFundAccountProvider;

impl onchain::SafetyFundAccountProvider<AccountId> for RuntimeSafetyFundAccountProvider {
    fn safety_fund_account() -> AccountId {
        AccountId::new(genesis::cid::country::country_cb::SAFETY_FUND_ACCOUNT)
    }
}

pub struct RuntimeDustHandler;

impl OnUnbalanced<Credit<AccountId, Balances>> for RuntimeDustHandler {
    fn on_nonzero_unbalanced(amount: Credit<AccountId, Balances>) {
        if let Some(nrc_account) = RuntimeNrcAccountProvider::nrc_account() {
            if let Err(remaining) = Balances::resolve(&nrc_account, amount) {
                drop(remaining);
            }
        } else {
            drop(amount);
        }
    }
}

pub struct RuntimeFeeRouter;

// Node 在生成最终交易前使用与 Runtime 完全相同的联署门槛。
pub use ::manage::approval::configuration_quorum as offbank_quorum;

/// 只允许三个官方入口包含非空、无嵌套的普通转账清单。 / Only three official entrances are allowed to contain non-empty and unnested general transfer lists.
pub fn batch_calls_limit() -> u32 {
    crate::Utility::pallet_constants_metadata()
        .into_iter()
        .find(|c| c.name == "batched_calls_limit")
        .and_then(|c| u32::decode(&mut c.value.as_slice()).ok())
        .unwrap_or(0)
}

pub(crate) fn transfer_batch(call: &RuntimeCall) -> Option<&[RuntimeCall]> {
    let calls = match call {
        RuntimeCall::Utility(
            pallet_utility::Call::batch { calls }
            | pallet_utility::Call::batch_all { calls }
            | pallet_utility::Call::force_batch { calls },
        ) => calls,
        _ => return None,
    };
    if calls.is_empty() || calls.len() > batch_calls_limit() as usize {
        return None;
    }
    calls
        .iter()
        .all(|call| {
            matches!(
                call,
                RuntimeCall::Onchain(onchain::pallet::Call::transfer_with_remark { .. })
            )
        })
        .then_some(calls.as_slice())
}

fn transfer_fee_route(
    who: &AccountId,
    fee_amount: Balance,
) -> genesis::core_const::FeeRoute<AccountId, Balance> {
    genesis::core_const::FeeRoute::Onchain {
        fee_amount,
        payer_account_id: who.clone(),
        timing: genesis::core_const::TRANSFER_FEE_TIMING,
    }
}

fn signer_onchain_route(
    who: &AccountId,
    transaction_amount: Balance,
) -> genesis::core_const::FeeRoute<AccountId, Balance> {
    genesis::core_const::FeeRoute::Onchain {
        fee_amount: genesis::core_const::calculate_onchain_fee(transaction_amount),
        payer_account_id: who.clone(),
        timing: genesis::core_const::FeeTiming::Outer,
    }
}

fn signer_vote_route(who: &AccountId) -> genesis::core_const::FeeRoute<AccountId, Balance> {
    genesis::core_const::FeeRoute::Vote {
        payer_account_id: who.clone(),
    }
}

/// 严格读取 `(cid_number, 公民付账户)`；公权/私权重复、正反索引不一致或账户缺失均失败。 / Strictly read `(cid_number, Citizen Pay account)`; duplicate public/private rights, inconsistent positive and negative indexes or missing accounts all fail.
fn exact_institution_pay_account(cid_number: &[u8]) -> Option<AccountId> {
    RuntimeInstitutionQuery::lookup_institution_account(
        cid_number,
        genesis::accounts::RESERVED_NAME_PAY,
    )
}

/// 登记调用在其存储事务内支付本金和分账手续费。
pub(crate) fn settle_registration_payment(
    payer: &AccountId, registrar: &[u8], private: bool,
) -> frame_support::dispatch::DispatchResult {
    use frame_support::traits::{Currency, ExistenceRequirement};
    use genesis::core_const::OnchainFeeCharger;
    let recipient = exact_institution_pay_account(registrar)
        .ok_or(sp_runtime::DispatchError::Other("Registrar Citizen Pay account unavailable"))?;
    if payer == &recipient {
        return Err(sp_runtime::DispatchError::Other("Registration payer must differ from the registrar account"));
    }
    let (principal, _) = genesis::core_const::institution_registration_quote(private);
    <Balances as Currency<AccountId>>::transfer(payer, &recipient, principal, ExistenceRequirement::KeepAlive)?;
    onchain::OnchainExecutionFeeCharger::<Runtime, Balances, OnchainExecutionFeeDistributor>::charge(
        payer, principal, false,
    )?;
    Ok(())
}

/// 账户型机构交易必须显式携带同一 CID 下的具体机构账户，禁止由账户反推或跨 CID 使用。 / Account-type institutional transactions must explicitly carry specific institutional accounts under the same CID, and it is prohibited to be pushed back by the account or used across CID.
fn exact_institution_account_matches(cid_number: &[u8], account: &AccountId) -> bool {
    RuntimeInstitutionQuery::account_belongs_to(cid_number, account)
}

/// 机构代付只依据本次调用声明的有效岗位，避免遍历机构的全部岗位任职。 / The agency's payment is only based on the valid position of this call statement, and avoids all the positions of the agency.
fn is_authorized_institution_actor(who: &AccountId, cid_number: &[u8], role_code: &[u8]) -> bool {
    match institution_role_directory(cid_number) {
        Some(true) => PublicEntity::is_active_assignment(cid_number, who, role_code),
        Some(false) => PrivateEntity::is_active_assignment(cid_number, who, role_code),
        None => false,
    }
}

fn institution_charge(cid_number: &[u8]) -> genesis::core_const::FeeRoute<AccountId, Balance> {
    match exact_institution_pay_account(cid_number) {
        Some(payer_account_id) => genesis::core_const::FeeRoute::Onchain {
            fee_amount: genesis::core_const::ONCHAIN_MIN_FEE,
            payer_account_id,
            timing: genesis::core_const::FeeTiming::Outer,
        },
        None => genesis::core_const::FeeRoute::Reject,
    }
}

fn institution_onchain_route(
    who: &AccountId,
    cid_number: &[u8],
    role_code: &[u8],
) -> genesis::core_const::FeeRoute<AccountId, Balance> {
    if is_authorized_institution_actor(who, cid_number, role_code) {
        institution_charge(cid_number)
    } else {
        genesis::core_const::FeeRoute::Reject
    }
}

fn system_management_route(
    who: &AccountId, cid: &[u8], role: &[u8],
    mode: entitybase::configuration::GovernanceMode, sponsored: bool,
) -> genesis::core_const::FeeRoute<AccountId, Balance> {
    use entitybase::configuration::GovernanceMode;
    use entitybase::roles::{ROLE_CODE_LEGAL_REPRESENTATIVE, ROLE_CODE_SYSTEM_ADMINISTRATOR};
    let authorized_role = role == ROLE_CODE_SYSTEM_ADMINISTRATOR
        || (mode == GovernanceMode::LrAdministrators && role == ROLE_CODE_LEGAL_REPRESENTATIVE);
    if !authorized_role || !is_authorized_institution_actor(who, cid, role) {
        return genesis::core_const::FeeRoute::Reject;
    }
    if sponsored { institution_charge(cid) } else { signer_onchain_route(who, 0) }
}

fn institution_account_onchain_route(
    who: &AccountId,
    cid_number: &[u8],
    role_code: &[u8],
    institution_account_id: &AccountId,
) -> genesis::core_const::FeeRoute<AccountId, Balance> {
    if !exact_institution_account_matches(cid_number, institution_account_id) {
        return genesis::core_const::FeeRoute::Reject;
    }
    institution_onchain_route(who, cid_number, role_code)
}

/// 政策代付同时核验该实体的治理发起权，防止其它有效岗位消耗机构操作费。 / Policy payment also checks the governance initiator right of the entity to prevent other valid positions from consuming institutional operating fees.
fn proposal_operation_route(
    who: &AccountId,
    proposal_id: u128,
) -> genesis::core_const::FeeRoute<AccountId, Balance> {
    use genesis::core_const::FeeRoute;
    let Some(proposal) = voteengine::Pallet::<Runtime>::proposals(proposal_id) else {
        return FeeRoute::Reject;
    };
    let Some(cid) = proposal.actor_cid_number else {
        return signer_onchain_route(who, 0);
    };
    let Some(plan) = voteengine::Pallet::<Runtime>::proposal_vote_plan(proposal_id) else {
        return FeeRoute::Reject;
    };
    // 重试和取消仍由发起机构的公民付账户代付，签名人须持有该机构仍有效的冻结岗位。 / Retry and cancellation are still paid by the Citizen Pay account of the sponsoring institution, and the signatory must hold the still valid frozen position of the institution.
    let eligible = plan.voter_subjects.into_iter().any(|subject| {
        let entitybase::AuthorizationSubject::Institution(role) = &subject else {
            return false;
        };
        role.cid_number == cid
            && is_authorized_institution_actor(who, cid.as_slice(), role.role_code.as_slice())
            && voteengine::Pallet::<Runtime>::is_subject_voter_in_snapshot(
                proposal_id,
                subject,
                who,
            )
    });
    if eligible {
        institution_charge(&cid)
    } else {
        FeeRoute::Reject
    }
}

impl onchain::CallFeeRoute<AccountId, RuntimeCall, Balance> for RuntimeFeeRouter {
    fn fee_route(
        who: &AccountId,
        call: &RuntimeCall,
    ) -> genesis::core_const::FeeRoute<AccountId, Balance> {
        use genesis::core_const::FeeRoute;

        match call {
            RuntimeCall::AssetConversion(_) => {
                if exchange_same_account(who, call) {
                    FeeRoute::Free
                } else {
                    FeeRoute::Reject
                }
            }
            RuntimeCall::PoolAssets(_) => FeeRoute::Reject,
            RuntimeCall::CrossChain(
                crosschain::Call::send {
                    asset_origin,
                    amount,
                    ..
                }
                | crosschain::Call::transfer_foreign {
                    asset_origin,
                    amount,
                    ..
                },
            ) => match crate::CrossChain::quote_fee(*asset_origin, *amount) {
                Ok(fee) => transfer_fee_route(who, fee),
                Err(_) => FeeRoute::Reject,
            },
            RuntimeCall::CrossChain(
                crosschain::Call::register_chain { .. }
                | crosschain::Call::submit_headers { .. }
                | crosschain::Call::receive { .. }
                | crosschain::Call::acknowledge { .. }
                | crosschain::Call::refund { .. },
            ) => FeeRoute::Free,
            RuntimeCall::CrossChain(_) => FeeRoute::Reject,
            // 金额只做严格整分转换，费用分类和计算仍走既有 signer_onchain_route。 / The amount is only strictly converted, and the cost classification and calculation still follow the existing signer_onchain_route.
            RuntimeCall::Revive(pallet_revive::Call::eth_call { dest, value, .. })
                if !value.is_zero() && {
                    use pallet_revive::{AccountId32Mapper, AddressMapper};
                    inactivity::institution_wallet_closing(&AccountId32Mapper::<Runtime>::to_account_id(dest))
                } => FeeRoute::Reject,
            RuntimeCall::Revive(
                pallet_revive::Call::eth_call { value, .. }
                | pallet_revive::Call::eth_instantiate_with_code { value, .. },
            ) => match pallet_revive::BalanceWithDust::<Balance>::from_value::<Runtime>(*value) {
                Ok(value) => signer_onchain_route(who, value.deconstruct().0),
                Err(_) => FeeRoute::Reject,
            },
            RuntimeCall::Revive(_) => FeeRoute::Reject,
            RuntimeCall::Onchain(onchain::pallet::Call::transfer_with_remark {
                beneficiary_account_id,
                amount,
                remark,
                ..
            }) if !inactivity::institution_wallet_closing(beneficiary_account_id) => transfer_fee_route(
                who,
                genesis::core_const::calculate_transfer_fee(*amount, !remark.is_empty()),
            ),
            RuntimeCall::CitizenPay(
                citizenpay::Call::pay_once {
                    payer_account_id,
                    amount,
                    actor,
                    ..
                },
            ) => {
                if actor.is_none() {
                    transfer_fee_route(
                        payer_account_id,
                        genesis::core_const::calculate_onchain_fee(*amount),
                    )
                } else {
                    FeeRoute::Reject
                }
            }
            RuntimeCall::CitizenPay(citizenpay::Call::citizenpay_perout { payout, .. }) => {
                transfer_fee_route(
                    &payout.source_account_id,
                    genesis::core_const::calculate_onchain_fee(payout.amount),
                )
            }
            RuntimeCall::CitizenPay(citizenpay::Call::citizenpay_orgout { .. } | citizenpay::Call::sign_org_payout { .. }) => {
                signer_onchain_route(who, 0)
            }
            RuntimeCall::CitizenPay(_) => FeeRoute::Reject,
            RuntimeCall::Utility(_) => {
                let Some(calls) = transfer_batch(call) else {
                    return FeeRoute::Reject;
                };
                match calls.iter().try_fold(0u128, |sum, call| {
                    let RuntimeCall::Onchain(onchain::pallet::Call::transfer_with_remark {
                        beneficiary_account_id,
                        amount,
                        remark,
                        ..
                    }) = call
                    else {
                        return None;
                    };
                    if inactivity::institution_wallet_closing(beneficiary_account_id) {
                        return None;
                    }
                    sum.checked_add(genesis::core_const::calculate_transfer_fee(
                        *amount,
                        !remark.is_empty(),
                    ))
                }) {
                    Some(fee) => transfer_fee_route(who, fee),
                    None => FeeRoute::Reject,
                }
            }

            RuntimeCall::Personal(_) => signer_onchain_route(who, 0),

            RuntimeCall::PublicEntity(publicentity::Call::register_institution {
                actor_cid_number, actor_role_code, registration, ..
            })
            | RuntimeCall::PrivateEntity(privateentity::Call::register_institution {
                actor_cid_number, actor_role_code, registration, ..
            }) => {
                if !is_authorized_institution_actor(who, actor_cid_number, actor_role_code) {
                    return FeeRoute::Reject;
                }
                let Some(payment) = &registration.payment else { return FeeRoute::Reject };
                let private = matches!(call, RuntimeCall::PrivateEntity(_));
                let (_, fee) = genesis::core_const::institution_registration_quote(private);
                transfer_fee_route(&AccountId::new(payment.wallet), fee)
            }
            RuntimeCall::PrivateEntity(privateentity::Call::self_registration { .. }) => {
                let (_, fee) = genesis::core_const::institution_registration_quote(true);
                transfer_fee_route(who, fee)
            }
            RuntimeCall::PublicEntity(
                publicentity::pallet::Call::update_institution {
                    actor_cid_number,
                    actor_role_code,
                    ..
                },
            ) => institution_onchain_route(who, actor_cid_number, actor_role_code),
            RuntimeCall::PrivateEntity(
                privateentity::pallet::Call::update_institution {
                    source,
                    role,
                    ..
                },
            ) => institution_onchain_route(who, source, role),
            RuntimeCall::PublicEntity(
                publicentity::pallet::Call::appoint_institution { .. }
                | publicentity::pallet::Call::presidential_institution { .. },
            )
            | RuntimeCall::PrivateEntity(
                privateentity::pallet::Call::appoint_institution { .. },
            ) => signer_onchain_route(who, 0),
            RuntimeCall::PublicEntity(
                publicentity::pallet::Call::institution_governance {
                    actor_cid_number,
                    proposer_role_code,
                    ..
                },
            )
            | RuntimeCall::PrivateEntity(
                privateentity::pallet::Call::institution_governance {
                    actor_cid_number,
                    proposer_role_code,
                    ..
                },
            ) => institution_onchain_route(who, actor_cid_number, proposer_role_code),
            RuntimeCall::PublicEntity(publicentity::pallet::Call::configure_institution {
                cid_number,
                role_code,
                ..
            })
            | RuntimeCall::PrivateEntity(privateentity::pallet::Call::configure_institution {
                cid_number,
                role_code,
                ..
            }) => {
                use entitybase::roles::{
                    ROLE_CODE_LEGAL_REPRESENTATIVE, ROLE_CODE_SYSTEM_ADMINISTRATOR,
                };
                if matches!(
                    role_code.as_slice(),
                    ROLE_CODE_LEGAL_REPRESENTATIVE | ROLE_CODE_SYSTEM_ADMINISTRATOR
                ) {
                    institution_onchain_route(who, cid_number, role_code)
                } else {
                    FeeRoute::Reject
                }
            }
            RuntimeCall::PublicEntity(
                publicentity::pallet::Call::add_institution_account { .. }
                | publicentity::pallet::Call::close_institution_account { .. },
            ) | RuntimeCall::PrivateEntity(
                privateentity::pallet::Call::add_institution_account { .. }
                | privateentity::pallet::Call::close_institution_account { .. },
            ) => signer_onchain_route(who, 0),
            RuntimeCall::System(_)
            | RuntimeCall::Timestamp(_)
            | RuntimeCall::CitizenIssue(_)
            | RuntimeCall::Grandpa(_) => FeeRoute::Free,
            RuntimeCall::ResolutionIssue(resolutionissue::pallet::Call::propose_issuance {
                actor_cid_number,
                proposer_role_code,
                ..
            }) => institution_onchain_route(
                who,
                actor_cid_number.as_slice(),
                proposer_role_code.as_slice(),
            ),
            RuntimeCall::Destroy(destroy::pallet::Call::propose_destroy {
                actor_cid_number,
                proposer_role_code,
                institution_account_id,
                ..
            }) => institution_account_onchain_route(
                who,
                actor_cid_number.as_slice(),
                proposer_role_code.as_slice(),
                institution_account_id,
            ),

            RuntimeCall::VoteEngine(voteengine::pallet::Call::finalize_proposal { .. }) => {
                FeeRoute::Free
            }
            RuntimeCall::VoteEngine(
                voteengine::pallet::Call::retry_passed_proposal { proposal_id }
                | voteengine::pallet::Call::cancel_passed_proposal { proposal_id, .. },
            ) => proposal_operation_route(who, *proposal_id),

            RuntimeCall::Identity(
                identity::pallet::Call::self_occupy_cid { .. }
                | identity::pallet::Call::bind_backups { .. }
                | identity::pallet::Call::self_rebind_cid_account_id { .. }
                | identity::pallet::Call::dual_rebind_cid_account_id { .. },
            ) => signer_onchain_route(who, 0),
            RuntimeCall::Identity(
                identity::pallet::Call::occupy_cid {
                    actor_cid_number,
                    actor_role_code,
                    ..
                }
                | identity::pallet::Call::registrar_rebind_cid {
                    actor_cid_number,
                    actor_role_code,
                    ..
                },
            ) => {
                if is_authorized_institution_actor(
                    who,
                    actor_cid_number.as_slice(),
                    actor_role_code.as_slice(),
                ) {
                    signer_onchain_route(who, 0)
                } else {
                    FeeRoute::Reject
                }
            }

            RuntimeCall::Identity(identity::Call::change_residence { source, role, .. }) => {
                if is_authorized_institution_actor(who, source, role) {
                    signer_onchain_route(who, 0)
                } else {
                    FeeRoute::Reject
                }
            }
            RuntimeCall::Identity(
                identity::pallet::Call::register_voting_identity {
                    actor_cid_number,
                    actor_role_code,
                    ..
                }
                | identity::pallet::Call::register_real_name_identity {
                    actor_cid_number,
                    actor_role_code,
                    ..
                }
                | identity::pallet::Call::upgrade_to_candidate_identity {
                    actor_cid_number,
                    actor_role_code,
                    ..
                }
                | identity::pallet::Call::update_voting_identity {
                    actor_cid_number,
                    actor_role_code,
                    ..
                }
                | identity::pallet::Call::update_candidate_identity {
                    actor_cid_number,
                    actor_role_code,
                    ..
                }
                | identity::pallet::Call::revoke_identity {
                    actor_cid_number,
                    actor_role_code,
                    ..
                }
                | identity::pallet::Call::revoke_cid {
                    actor_cid_number,
                    actor_role_code,
                    ..
                },
            ) => institution_onchain_route(
                who,
                actor_cid_number.as_slice(),
                actor_role_code.as_slice(),
            ),

            RuntimeCall::FullnodeIssue(
                fullnodeissue::pallet::Call::bind_reward_account { .. }
                | fullnodeissue::pallet::Call::rebind_reward_account { .. },
            ) => signer_onchain_route(who, 0),
            RuntimeCall::Upgrade(
                upgrade::pallet::Call::propose_runtime_upgrade {
                    actor_cid_number,
                    actor_role_code,
                    ..
                }
                | upgrade::pallet::Call::developer_direct_upgrade {
                    actor_cid_number,
                    actor_role_code,
                    ..
                },
            ) => institution_onchain_route(
                who,
                actor_cid_number.as_slice(),
                actor_role_code.as_slice(),
            ),
            RuntimeCall::Manage(::manage::Call::lr_administrators { cid, role, request, .. }) => {
                use entitybase::{appointments::SystemAppointment, configuration::GovernanceMode};
                system_management_route(who, cid, role, GovernanceMode::LrAdministrators,
                    !matches!(request.change, SystemAppointment::Representative(_) | SystemAppointment::Administrator { .. }))
            }
            RuntimeCall::Manage(::manage::Call::all_administrators { cid, role, request, .. }) => {
                use entitybase::{appointments::SystemAppointment, configuration::GovernanceMode};
                system_management_route(who, cid, role, GovernanceMode::AllAdministrators,
                    !matches!(request.change, SystemAppointment::Representative(_) | SystemAppointment::Administrator { .. }))
            }
            RuntimeCall::Manage(::manage::Call::grandpakey_change { cid, role, change, .. }
                | ::manage::Call::emergency_grandpakey_change { cid, role, change, .. }) =>
                system_management_route(who, cid, role, change.mode, true),
            RuntimeCall::Legislation(
                legislation::pallet::Call::propose_enact_law {
                    actor_cid_number,
                    proposer_role_code,
                    ..
                }
                | legislation::pallet::Call::propose_amend_law {
                    actor_cid_number,
                    proposer_role_code,
                    ..
                }
                | legislation::pallet::Call::propose_repeal_law {
                    actor_cid_number,
                    proposer_role_code,
                    ..
                },
            ) => institution_onchain_route(
                who,
                actor_cid_number.as_slice(),
                proposer_role_code.as_slice(),
            ),

            RuntimeCall::Multisig(
                multisig::pallet::Call::start_payment { .. }
                | multisig::pallet::Call::sign_payment { .. },
            ) => signer_onchain_route(who, 0),

            RuntimeCall::Multisig(_) => FeeRoute::Reject,
            RuntimeCall::Offbank(offbank::Call::open { amount, .. }
                | offbank::Call::deposit { amount, .. }) => signer_onchain_route(who, *amount),
            RuntimeCall::Offbank(offbank::Call::close { .. } | offbank::Call::revoke { .. }) =>
                signer_onchain_route(who, 0),
            RuntimeCall::Offbank(offbank::Call::confirm_closing { .. } | offbank::Call::seal_closing { .. }) =>
                signer_onchain_route(who, 0),
            RuntimeCall::Offbank(offbank::Call::withdraw { offbank_cid, amount, .. }) => {
                if !offbank::Accounts::<Runtime>::contains_key(offbank_cid, who) {
                    return FeeRoute::Reject;
                }
                match offbank::offbank_check::offbank_account_of::<Runtime>(offbank_cid) {
                    Ok(source) => transfer_fee_route(
                        &source,
                        genesis::core_const::calculate_transfer_fee(*amount, false),
                    ),
                    Err(_) => FeeRoute::Reject,
                }
            }
            RuntimeCall::Offbank(offbank::pallet::Call::settle {
                actor_cid_number,
                actor_role_code,
                institution_account_id,
                batch,
                ..
            }) => {
                if !exact_institution_account_matches(
                    actor_cid_number.as_slice(),
                    institution_account_id,
                ) {
                    return FeeRoute::Reject;
                }
                // 用户手续费由链下扣取，19:4 内部仅从清算账户支付收入对应的链上费。
                let allowed = if offbank::Pallet::<Runtime>::closing_cutoff(actor_cid_number).is_some() {
                    offbank::Pallet::<Runtime>::validate_settlement_operator(
                        actor_cid_number, actor_role_code, who,
                    ).is_ok()
                } else {
                    is_authorized_institution_actor(who, actor_cid_number, actor_role_code)
                };
                if !allowed {
                    return FeeRoute::Reject;
                }
                let Some(fee_amount) = batch.iter().try_fold(0u128, |sum, item| sum.checked_add(item.fee)) else {
                    return FeeRoute::Reject;
                };
                FeeRoute::Offbank {
                    fee_amount,
                    payer_account_id: genesis::core_const::OffbankFeePayer::BatchItemPayers,
                }
            }
            RuntimeCall::Offbank(offbank::pallet::Call::fee_rate {
                actor_cid_number,
                actor_role_code,
                institution_account_id,
                ..
            }) => institution_account_onchain_route(
                who,
                actor_cid_number.as_slice(),
                actor_role_code.as_slice(),
                institution_account_id,
            ),
            // 注册本金和外层手续费都由发起钱包承担，联署人不分摊。
            RuntimeCall::Offbank(offbank::Call::register_offbank { amount, .. }) =>
                signer_onchain_route(who, *amount),
            // 注销按签署的全部转出额收一次外层费，主账户完整收到清算余额。
            RuntimeCall::Offbank(offbank::Call::unregister_offbank { amount, .. }) =>
                signer_onchain_route(who, *amount),
            RuntimeCall::Offbank(offbank::Call::update_offbank { .. }) =>
                signer_onchain_route(who, 0),
            RuntimeCall::Offbank(offbank::pallet::Call::max_fee { .. }) => {
                FeeRoute::Free
            }

            // 只有实际投票/表决动作支付固定 1 元，并且始终由投票签名者本人支付。 / Only the actual voting/voting action is paid a fixed 1 yuan, and it is always paid by the voting signatory himself.
            RuntimeCall::InternalVote(internalvote::pallet::Call::cast { .. })
            | RuntimeCall::JointVote(jointvote::pallet::Call::cast_role_vote { .. })
            | RuntimeCall::LegislateVote(
                legislatevote::pallet::Call::cast_representative_vote { .. }
                | legislatevote::pallet::Call::cast_referendum_vote { .. }
                | legislatevote::pallet::Call::executive_sign { .. }
                | legislatevote::pallet::Call::override_sign { .. }
                | legislatevote::pallet::Call::guard_vote { .. },
            )
            | RuntimeCall::CitizenVote(
                citizenvote::pallet::Call::cast_referendum { .. }
                | citizenvote::pallet::Call::cast_popular_vote { .. }
                | citizenvote::pallet::Call::cast_mutual_vote { .. },
            ) => signer_vote_route(who),
            // FRAME call enum 为元数据稳定性生成 `__Ignore` 隐藏分支；每个业务 pallet / FRAME call enum generates `__Ignore` hidden branch for metadata stability; each business pallet
            // 仅把未显式列出的内部 call 归为 Reject。外层 RuntimeCall 不设通配分支， / Only internal calls that are not explicitly listed are classified as Reject. The outer layer RuntimeCall does not have a universal branch,
            // 因此新增 pallet 仍会触发编译期 non-exhaustive 错误。 / Therefore, adding pallet will still trigger non-exhaustive errors during the compilation period.
            RuntimeCall::Onchain(_)
            | RuntimeCall::FullnodeIssue(_)
            | RuntimeCall::ResolutionIssue(_)
            | RuntimeCall::VoteEngine(_)
            | RuntimeCall::InternalVote(_)
            | RuntimeCall::JointVote(_)
            | RuntimeCall::CitizenVote(_)
            | RuntimeCall::Identity(_)
            | RuntimeCall::Upgrade(_)
            | RuntimeCall::Destroy(_)
            | RuntimeCall::Manage(_)
            | RuntimeCall::Offbank(_)
            | RuntimeCall::Legislation(_)
            | RuntimeCall::LegislateVote(_)
            | RuntimeCall::PublicEntity(_)
            | RuntimeCall::PrivateEntity(_) => FeeRoute::Reject,

            // 两个内核 pallet 的外部入口被 BaseCallFilter 禁用；显式 Reject，不伪装成免费。 / The external entrance of the two kernel pallets is disabled by BaseCallFilter; explicit Reject, not disguised as free.
            RuntimeCall::Assets(_) | RuntimeCall::Balances(_) => FeeRoute::Reject,
        }
    }
}

pub struct RuntimeAccountValidator;

impl genesis::accounts::AccountValidator<AccountId> for RuntimeAccountValidator {
    fn is_valid(account: &AccountId) -> bool {
        // 禁止零账户。 / Zero accounts are prohibited.
        if account == &AccountId::new([0u8; 32]) {
            return false;
        }

        // 禁止占用“国家储委会/省储委会”的制度保留交易账户。 / It is forbidden to occupy the system of the "National Reserve Commission/Provincial Reserve Committee" to reserve trading accounts.
        if genesis::cid::country::country_cb::COUNTRY_CB
            .iter()
            .any(|n| account == &AccountId::new(n.main_account))
        {
            return false;
        }

        // 禁止占用“省储行”的制度保留交易账户。 / It is forbidden to occupy the system of "Provenal Reserve Bank" to reserve trading accounts.
        if genesis::cid::country::country_ch::COUNTRY_CH
            .iter()
            .any(|n| account == &AccountId::new(n.main_account))
        {
            return false;
        }

        // 禁止占用省储行公民付账户（BLAKE2-256 派生）。 / It is forbidden to occupy the Provincial Reserve Bank Citizen Pay account (BLAKE2-256 derivative).
        if genesis::cid::country::country_ch::COUNTRY_CH
            .iter()
            .any(|n| account == &AccountId::new(n.pay_account))
        {
            return false;
        }

        // 禁止占用国家储委会安全基金账户。 / It is forbidden to occupy the safety fund account of the National Reserve Committee.
        if is_safety_fund_account(account) {
            return false;
        }

        // 禁止占用国家储委会两和基金账户。 / The National Reserve Committee Reconciliation Fund account must not be claimed.
        if is_nrc_he_account(account) {
            return false;
        }

        // 禁止占用储委会公民付账户（44 个机构）。 / It is forbidden to occupy the Citizen Pay account of the Reserve Committee (44 institutions).
        if is_cb_pay_account(account) {
            return false;
        }

        true
    }
}

pub struct RuntimeReservedAccountGuard;

pub struct RuntimeProtectedSourceChecker;
pub struct RuntimeInstitutionAsset;

impl genesis::accounts::ProtectedSourceChecker<AccountId> for RuntimeProtectedSourceChecker {
    fn is_protected(address: &AccountId) -> bool {
        is_stake_account(address)
    }
}

// Node 通过公用类型构建 17:0 和 17:1，付款请求与最终事件由多签模块唯一维护。
pub use entitybase::payment::{InstitutionPayment, InstitutionPaymentKind};
pub use offbank::solvency::{MIN_CAPITAL, can_withdraw as can_withdraw_offbank};
pub use pallet_balances::Event as AccountEvent;
pub use multisig::{Call as PaymentCall, Event as PaymentEvent, TransferByNumber, TransferCount, TransferRequests};

impl entitybase::accounts::InstitutionAsset<AccountId> for RuntimeInstitutionAsset {
    fn offbank_withdrawal(cid: &[u8], source: &AccountId, registration: [u8;32], debit:u128) -> bool {
        if entitybase::institution::closing::stopped(cid, System::block_number()) {
            return false;
        }
        let Ok(offbank) = offbank::InstitutionCidNumber::try_from(cid.to_vec()) else {return false};
        offbank::solvency::withdrawal::<Runtime>(&offbank,source,registration,debit)
    }

    fn can_spend(source: &AccountId, action: entitybase::accounts::InstitutionAssetAction) -> bool {
        use entitybase::accounts::{InstitutionAssetAction, RestrictedSource};
        // 固定公民付地址也可能在保留主账户列表中，须先排除。 / Exclude pay addresses before checking reserved main accounts.
        if (inactivity::institution_wallet_closing(source)
            && !(action == InstitutionAssetAction::L2ClearingDebit
                && offbank::ClosingDebit::<Runtime>::get().as_ref() == Some(source)))
            || is_stake_account(source)
            || citizenpay::PersonalRecipientsByAccount::<Runtime>::contains_key(source)
            || is_reserved_pay_account(source)
            || is_cb_pay_account(source)
            || is_citizenchain_pay_account(source)
        {
            return false;
        }
        if source == &AccountId::new(genesis::cid::country::country_cb::SAFETY_FUND_ACCOUNT) {
            return RestrictedSource::ReserveSafetyFund.allows(action);
        }
        if is_reserved_main_account(source) {
            return RestrictedSource::ReservedMain.allows(action);
        }

        if let Some(account) = privateentity::AccountRegisteredCid::<Runtime>::get(source) {
            if genesis::accounts::is_institution_pay_account(
                account.cid_number.as_slice(),
                source.as_ref(),
                genesis::core_const::CC58_FORMAT,
            ) {
                return false;
            }
            if account.account_name.as_slice() == genesis::accounts::RESERVED_NAME_CLEARING {
                return RestrictedSource::Clearing.allows(action);
            }
        }

        // 联邦公民安全基金只能走统一逐笔签署的转账入口。
        if let Some(account) = publicentity::AccountRegisteredCid::<Runtime>::get(source) {
            if genesis::accounts::is_institution_pay_account(
                account.cid_number.as_slice(),
                source.as_ref(),
                genesis::core_const::CC58_FORMAT,
            ) {
                return false;
            }
            if account.account_name.as_slice() == genesis::accounts::RESERVED_NAME_FCSF {
                return RestrictedSource::FederalCitizenSecurityFund.allows(action);
            }
            // 复用同一次账户反查，仅市注册局主账户需要读达标记录。 / Reuse the same account for reverse check, only the main account of the municipal registration bureau needs to read the standard record.
            if publicentity::accounts::city_registry_main_cid::<Runtime>(&account).is_some_and(
                |cid| {
                    identity::CityRegistryProgress::<Runtime>::get(cid)
                        .rank
                        .is_none()
                },
            ) {
                return false;
            }
        }

        true
    }
}

impl genesis::accounts::ReservedAccountGuard<AccountId> for RuntimeReservedAccountGuard {
    fn is_reserved(account: &AccountId) -> bool {
        if citizenpay::PersonalRecipientsByAccount::<Runtime>::contains_key(account) {
            return true;
        }
        // 禁止占用省储行 stake_account（制度保留账户）。 / It is forbidden to occupy the Provincial Reserve Bank stake_account.
        if genesis::cid::country::country_ch::COUNTRY_CH
            .iter()
            .any(|n| account == &AccountId::new(n.stake_account))
        {
            return true;
        }

        // 禁止占用省储行公民付账户（BLAKE2-256 派生）。 / It is forbidden to occupy the Provincial Reserve Bank Citizen Pay account (BLAKE2-256 derivative).
        if genesis::cid::country::country_ch::COUNTRY_CH
            .iter()
            .any(|n| account == &AccountId::new(n.pay_account))
        {
            return true;
        }

        // 禁止占用国家储委会安全基金账户。 / It is forbidden to occupy the safety fund account of the National Reserve Committee.
        if is_safety_fund_account(account) {
            return true;
        }

        // 禁止占用国家储委会两和基金账户。 / The National Reserve Committee Reconciliation Fund account must not be claimed.
        if is_nrc_he_account(account) {
            return true;
        }

        // 禁止占用储委会公民付账户（44 个机构）。 / It is forbidden to occupy the Citizen Pay account of the Reserve Committee (44 institutions).
        if is_cb_pay_account(account) {
            return true;
        }

        // 禁止占用任一 SFGF 清算账户地址（承载 L2 用户存款准备金）。 / It is forbidden to occupy any SFGF clearing account address (carrying L2 user deposit reserves).
        // 按名注册已由 accounts::is_forbidden_account_name 挡下，此处补地址级保护。 / The registration by name has been blocked by accounts::is_forbidden_account_name, which is protected at the address level here.
        if is_clearing_account(account) {
            return true;
        }

        // 禁止占用联邦安全局的联邦公民安全基金账户地址。 / It is forbidden to occupy the federal citizen safety fund account address of the Federal Security Service.
        if is_federal_citizen_security_fund_account(account) {
            return true;
        }

        is_reserved_main_account(account)
    }
}

/// 执行期手续费分账适配器：把 `Currency` 产生的 `NegativeImbalance` / Execution period fee split adapter: the `NegativeImbalance` generated by `Currency`
/// 转成统一分账器接收的 `Credit`（80% 全节点 / 10% 国家储委会 / 10% 安全基金）。 / Converted to the "Credit" received by the unified divider (80% full node / 10% National Reserve Commission / 10% safety fund).
pub struct OnchainExecutionFeeDistributor;

impl frame_support::traits::OnUnbalanced<pallet_balances::NegativeImbalance<Runtime>>
    for OnchainExecutionFeeDistributor
{
    fn on_nonzero_unbalanced(amount: pallet_balances::NegativeImbalance<Runtime>) {
        use frame_support::traits::fungible::Balanced;
        // 将 NegativeImbalance 等额转换为统一分账器使用的 Credit。 / Convert the equivalent amount of NegativeImbalance into Credit used by the unified divider.
        let value = frame_support::traits::Imbalance::peek(&amount);
        // 消费 NegativeImbalance，让付款账户的余额变化正式生效。 / Consume NegativeImbalance, so that the balance change of the payment account officially takes effect.
        drop(amount);
        // 用 Balanced trait 从“零”铸造等额 Credit 并交给统一分账器。 / Use the Balanced trait to mint an equal amount of Credit from "zero" and hand it over to the unified divider.
        // 注意：drop(NegativeImbalance) 已将资金从流通中移除， / Note: drop (NegativeImbalance) has removed funds from circulation,
        // issue() 再铸回等额 Credit 让 router 分配，总量不变。 / Issue() Then cast back the same amount of Credit to the router to distribute, and the total amount remains unchanged.
        let credit = <Balances as Balanced<AccountId>>::issue(value);

        type DistributionRouter = onchain::OnchainFeeRouter<
            Runtime,
            Balances,
            PowDigestAuthor,
            RuntimeNrcAccountProvider,
            RuntimeSafetyFundAccountProvider,
        >;
        <DistributionRouter as frame_support::traits::tokens::imbalance::OnUnbalanced<_>>::on_unbalanced(credit);
    }
}

type InstitutionSettlement = multisig::payment::PaymentSettlement<
    Runtime,
    Balances,
    RuntimeInstitutionQuery,
    RuntimeInstitutionAsset,
    RuntimeProtectedSourceChecker,
    onchain::OnchainExecutionFeeCharger<Runtime, Balances, OnchainExecutionFeeDistributor>,
>;

pub struct RuntimeInstitutionSettlement;

impl entitybase::payment::InstitutionPaymentPolicy<AccountId> for RuntimeInstitutionSettlement {
    fn person(who: &AccountId) -> Option<entitybase::payment::PaymentCid> {
        InstitutionSettlement::person(who)
    }

    fn roster(
        cid: &entitybase::payment::PaymentCid,
    ) -> Vec<(entitybase::payment::PaymentCid, [u8; 32])> {
        InstitutionSettlement::roster(cid)
    }

    fn source_revision(payment: &InstitutionPayment<AccountId>) -> Option<[u8; 32]> {
        InstitutionSettlement::source_revision(payment)
    }

    fn check(payment: &InstitutionPayment<AccountId>) -> sp_runtime::DispatchResult {
        frame_support::ensure!(!inactivity::institution_wallet_closing(&payment.recipient),
            sp_runtime::DispatchError::Other("收款机构已停办"));
        InstitutionSettlement::check(payment)
    }

    #[frame_support::transactional]
    fn execute(
        id: u128,
        payment: &InstitutionPayment<AccountId>,
    ) -> Result<(AccountId, u128), sp_runtime::DispatchError> {
        frame_support::ensure!(!inactivity::institution_wallet_closing(&payment.recipient),
            sp_runtime::DispatchError::Other("收款机构已停办"));
        let (source, fee) = InstitutionSettlement::execute(id, payment)?;
        if matches!(
            payment.kind,
            InstitutionPaymentKind::OffbankWithdrawal { .. }
        ) {
            let debit = payment
                .amount
                .checked_add(fee)
                .ok_or(sp_runtime::DispatchError::Other("清算经营提款溢出"))?;
            offbank::deposit::spend_capital::<Runtime>(&payment.institution, debit)?;
            register_nonce_weight(offbank::weights::reserve_funds(
                RocksDbWeight::get(),
                offbank::batch_item::MAX_DEBITS,
            ));
        }
        Ok((source, fee))
    }
}

impl multisig::Config for Runtime {
    type RuntimeEvent = RuntimeEvent;
    type Currency = Balances;
    type PaymentPolicy = RuntimeInstitutionSettlement;
    #[cfg(feature = "runtime-benchmarks")]
    type BenchmarkSetup = crate::benchmarks::InstitutionPaymentBenchmark;
}

/// 公民付沿用机构正反向索引和岗位权限，签名钱包与付款账户可以分离。
pub struct RuntimeCitizenPayAccounts;

impl citizenpay::AccountPolicy<AccountId> for RuntimeCitizenPayAccounts {
    fn ready() -> bool {
        true
    }

    fn eligible_recipient(subject: &citizenpay::RecipientSubject, account: &AccountId) -> bool {
        use entitybase::InstitutionMultisigQuery;
        match subject {
            citizenpay::RecipientSubject::Institution(cid) => {
                institution_role_directory(cid).is_some()
                    && RuntimeInstitutionQuery::lookup_cid(account).as_deref()
                        == Some(cid.as_slice())
                    && exact_institution_pay_account(cid).as_ref() == Some(account)
            }
            citizenpay::RecipientSubject::Person(cid) => {
                genesis::accounts::derive_personal_pay_account(cid, CC58Prefix::get())
                    .is_some_and(|address| account == &AccountId::new(address))
                    && identity::Pallet::<Runtime>::person_account(cid).is_some()
                    && !identity::CidByAccountId::<Runtime>::contains_key(account)
                    && !publicentity::AccountRegisteredCid::<Runtime>::contains_key(account)
                    && !privateentity::AccountRegisteredCid::<Runtime>::contains_key(account)
            }
        }
    }

    fn can_manage(
        who: &AccountId,
        account: &AccountId,
        actor: Option<&citizenpay::InstitutionActor>,
    ) -> bool {
        use entitybase::InstitutionMultisigQuery;

        if citizenpay::PersonalRecipientsByAccount::<Runtime>::contains_key(account) {
            return false;
        }
        match actor {
            None => {
                who == account
                    && !publicentity::AccountRegisteredCid::<Runtime>::contains_key(account)
                    && !privateentity::AccountRegisteredCid::<Runtime>::contains_key(account)
            }
            Some(actor) => {
                let subject = entitybase::RoleSubject {
                    cid_number: actor.cid.to_vec(),
                    role_code: actor.role.to_vec(),
                };
                let action = entitybase::BusinessActionId {
                    module_tag: entitybase::business_action::MODULE_CITIZENPAY.to_vec(),
                    action_code: entitybase::business_action::ACTION_CITIZENPAY_OPERATE,
                };
                RuntimeInstitutionQuery::lookup_cid(account).as_deref()
                    == Some(actor.cid.as_slice())
                    && RuntimeInstitutionQuery::account_belongs_to(&actor.cid, account)
                    && RuntimeInstitutionRoleAuthorization::is_authorized(
                        who,
                        &subject,
                        &action,
                        RolePermissionOperation::Propose,
                    )
            }
        }
    }

    fn can_spend(account: &AccountId) -> bool {
        use entitybase::accounts::{InstitutionAsset, InstitutionAssetAction};
        !citizenpay::RetiredInstitutionPayers::<Runtime>::contains_key(account)
            && publicentity::AccountRegistrationEpoch::<Runtime>::get(account) == 0
            && privateentity::AccountRegistrationEpoch::<Runtime>::get(account) == 0
            && !publicentity::AccountRegisteredCid::<Runtime>::contains_key(account)
            && !privateentity::AccountRegisteredCid::<Runtime>::contains_key(account)
            && !is_reserved_main_account(account)
            && RuntimeInstitutionAsset::can_spend(account, InstitutionAssetAction::CitizenPayDebit)
    }

    fn person_cid(wallet: &AccountId) -> Option<citizenpay::RecipientCid> {
        identity::Pallet::<Runtime>::person_cid(wallet)
    }

    fn account_administrator_roster(
        cid: &citizenpay::RecipientCid,
    ) -> Vec<(citizenpay::RecipientCid, [u8; 32])> {
        match institution_role_directory(cid.as_slice()) {
            Some(true) => publicentity::Pallet::<Runtime>::account_administrator_roster(cid),
            Some(false) => privateentity::Pallet::<Runtime>::account_administrator_roster(cid),
            None => Vec::new(),
        }
    }

    fn person_wallets(cid: &citizenpay::RecipientCid) -> Option<[AccountId; 3]> {
        identity::Pallet::<Runtime>::binding_accounts(cid)
    }

    fn verify_payout_signature(account: &AccountId, message: &[u8; 32], signature: &[u8]) -> bool {
        if signature.len() == crate::mldsa::SIGNATURE_ENVELOPE_BYTES {
            return crate::mldsa::decode_pq_signature(signature).is_ok_and(|(public, signature)| {
                crate::mldsa::verify_account_signature(account.as_ref(), &public, message, &signature)
            });
        }
        crate::extrinsic::verify_account(account, message, signature)
    }

    #[cfg(feature = "runtime-benchmarks")]
    fn benchmark_orgout() -> (
        Vec<AccountId>,
        citizenpay::OrgPayoutActor,
        citizenpay::OrgPayout<AccountId>,
    ) {
        use frame_support::traits::Currency;
        let (wallets, institution) = crate::benchmarks::InstitutionPaymentBenchmark::account_administrator_fixture();
        let nrc = &genesis::cid::country::country_cb::COUNTRY_CB[0];
        let source_account_id = AccountId::new(nrc.pay_account);
        drop(Balances::make_free_balance_be(&source_account_id, 10_000));
        let payout = citizenpay::OrgPayout {
            source_account_id,
            recipient_account_id: AccountId::new([0xc8; 32]),
            amount: 500,
            max_fee: 10,
            valid_until_ms: crate::Timestamp::get() + 100_000,
        };
        (
            wallets,
            citizenpay::OrgPayoutActor {
                cid: institution,
                role: entitybase::roles::ROLE_CODE_ACCOUNT_ADMINISTRATOR
                    .to_vec()
                    .try_into()
                    .unwrap(),
            },
            payout,
        )
    }

    #[cfg(feature = "runtime-benchmarks")]
    fn benchmark_approvals(
        cid: &citizenpay::RecipientCid,
        message: &[u8; 32],
    ) -> [(AccountId, Vec<u8>); 2] {
        // 仅在基准环境绑定两只测试钱包，执行真实的完整出款验签。
        let approvals = [0x82, 0x83].map(|fixture| {
            let (public, signature) = crate::mldsa::sign_with_public(&[fixture; 32], message)
                .expect("benchmark payout signature");
            let wallet = AccountId::new(crate::mldsa::account_id(&public));
            identity::CidByAccountId::<Runtime>::insert(&wallet, cid);
            (wallet, crate::mldsa::encode_pq_signature(&public, &signature))
        });
        identity::BackupAccountsByCid::<Runtime>::insert(
            cid, [approvals[0].0.clone(), approvals[1].0.clone()],
        );
        approvals
    }

    #[cfg(feature = "runtime-benchmarks")]
    fn benchmark_personal_recipient() -> (citizenpay::RecipientSubject, AccountId) {
        let (cid, _) = Self::benchmark_personal_payer();
        let address = genesis::accounts::derive_personal_pay_account(&cid, CC58Prefix::get())
            .expect("benchmark citizen CID");
        (citizenpay::RecipientSubject::Person(cid), AccountId::new(address))
    }

    #[cfg(feature = "runtime-benchmarks")]
    fn benchmark_personal_payer() -> (citizenpay::RecipientCid, AccountId) {
        let wallet = frame_benchmarking::account("citizenpay", 0, 0);
        crate::benchmarks::seed_benchmark_identities(core::slice::from_ref(&wallet));
        let cid = Self::person_cid(&wallet).expect("benchmark registered wallet");
        (cid, wallet)
    }
}

// 链下交易清算模块配置 / Configuration of off-chain transaction clearing module
/// CID 机构登记表查询实现。 / CID institution registration form query realization.
///
/// 由 runtime 路由到所属公私实体，并以岗位业务权限校验签名。 / Route from runtime to the public and private entity to which it belongs, and proofread the signature verification name with the job business authority.
pub struct MultisigCidAccountQuery;

impl offbank::offbank_check::CidAccountQuery<AccountId> for MultisigCidAccountQuery {
    fn person_cid(account: &AccountId) -> Option<offbank::InstitutionCidNumber> {
        identity::Pallet::<Runtime>::person_cid(account)
    }
    fn administrators(cid: &[u8]) -> u64 {
        <RuntimeSystemInstitutions as ::manage::Institutions<AccountId>>::administrator_count(cid)
    }

    fn management_approved(cid: &[u8], who: &AccountId, role: &[u8], expected: [u8;32],
        expires_at: u64, payload: &[u8], approvals: &[offbank::RoleApproval<AccountId>]) -> bool {
        use ::manage::{Institutions, approval::{approval_signers, configuration_quorum}};
        use frame_support::traits::UnixTime;
        let Some(state) = RuntimeSystemInstitutions::state(cid) else { return false };
        let now = crate::Timestamp::now().as_secs();
        if state.hash != expected || expires_at <= now ||
            expires_at - now > genesis::sign::QR_SIGN_REQUEST_LIFETIME_SECS {
            return false;
        }
        // 现任席位、发起钱包、重复签署及两种法定门槛均由机构共用实现判断。
        approval_signers(&state.signers, approvals, who, role, RuntimeSystemInstitutions::person,
            |wallet, signer, signature| {
                let message = offbank::batch_item::approval_message(payload, signer);
                RuntimeSystemInstitutions::verify(wallet,
                    &offbank::batch_item::management_digest(&message), signature)
            }).is_some_and(|signed| configuration_quorum(&state.signers, &signed))
    }

    fn accept_pay_account(recipient: &offbank::Recipient, account: &AccountId) -> bool {
        use citizenpay::{AccountPolicy, RecipientSubject};
        let subject = match recipient {
            offbank::Recipient::Person(cid) => RecipientSubject::Person(cid.clone()),
            offbank::Recipient::Institution(cid) => RecipientSubject::Institution(cid.clone()),
            offbank::Recipient::Offbank(_) => return false,
        };
        if !RuntimeCitizenPayAccounts::eligible_recipient(&subject, account) {
            return false;
        }
        if let RecipientSubject::Person(cid) = subject {
            if let Some(owner) = citizenpay::PersonalRecipientsByAccount::<Runtime>::get(account) {
                return owner == cid;
            }
            citizenpay::PersonalRecipientsByAccount::<Runtime>::insert(account, cid);
        }
        true
    }

    fn account_info(addr: &AccountId) -> Option<(Vec<u8>, Vec<u8>)> {
        publicentity::AccountRegisteredCid::<Runtime>::get(addr)
            .map(|info| (info.cid_number.to_vec(), info.account_name.to_vec()))
            .or_else(|| {
                privateentity::AccountRegisteredCid::<Runtime>::get(addr)
                    .map(|info| (info.cid_number.to_vec(), info.account_name.to_vec()))
            })
    }

    fn find_account(cid_number: &[u8], account_name: &[u8]) -> Option<AccountId> {
        let public_id: publicentity::CidNumberOf<Runtime> = cid_number.to_vec().try_into().ok()?;
        let public_name: publicentity::AccountNameOf<Runtime> =
            account_name.to_vec().try_into().ok()?;
        if let Some(info) =
            publicentity::InstitutionAccounts::<Runtime>::get(&public_id, &public_name)
        {
            return Some(info.account_id);
        }

        let private_id: privateentity::CidNumberOf<Runtime> =
            cid_number.to_vec().try_into().ok()?;
        let private_name: privateentity::AccountNameOf<Runtime> =
            account_name.to_vec().try_into().ok()?;
        privateentity::InstitutionAccounts::<Runtime>::get(&private_id, &private_name)
            .map(|info| info.account_id)
    }

    fn account_exists(addr: &AccountId) -> bool {
        RuntimeInstitutionQuery::account_exists(addr)
    }

    fn is_institution_role_authorized(
        cid_number: &[u8],
        role_code: &[u8],
        who: &AccountId,
        action_code: u32,
    ) -> bool {
        // 清算签名固定为本行有效系统管理员，钱包归属由当前链上绑定核验。
        if action_code == entitybase::business_action::ACTION_OFFBANK_SUBMIT_BATCH {
            return role_code == entitybase::roles::ROLE_CODE_SYSTEM_ADMINISTRATOR
                && <privateentity::Pallet<Runtime> as entitybase::InstitutionRoleQuery<AccountId>>
                    ::is_active_assignment(cid_number, who, role_code);
        }
        if entitybase::institution::closing::stopped(cid_number, System::block_number()) {
            return false;
        }
        RuntimeInstitutionRoleAuthorization::is_authorized(
            who,
            &entitybase::RoleSubject {
                cid_number: cid_number.to_vec(),
                role_code: role_code.to_vec(),
            },
            &entitybase::BusinessActionId {
                module_tag: entitybase::business_action::MODULE_OFFBANK.to_vec(),
                action_code,
            },
            RolePermissionOperation::Propose,
        )
    }

    /// 登记清算行和新增业务共用同一资格。自主登记记录即使没有上级也必须拒绝。
    fn is_offbank_eligible(addr: &AccountId) -> bool {
        use genesis::cid::{code, number};
        use offbank::offbank_check::{ACCOUNT_NAME_CLEARING, ACCOUNT_NAME_MAIN};
        use privateentity::{CidNumberOf, Institutions, InstitutionRegistrarByCid, RegisteredParent, SelfRegistrations};
        let Some((raw, name)) = Self::account_info(addr) else { return false };
        let Ok(cid) = CidNumberOf::<Runtime>::try_from(raw) else { return false };
        if name != ACCOUNT_NAME_MAIN || Self::find_account(&cid, ACCOUNT_NAME_MAIN).as_ref() != Some(addr) {
            return false;
        }
        let registered = |id: &CidNumberOf<Runtime>| {
            if SelfRegistrations::<Runtime>::contains_key(id) { return None; }
            let registrar = InstitutionRegistrarByCid::<Runtime>::get(id)?;
            let office = number::parse_cid_number_parts_bytes(&registrar).ok()?.institution;
            if office != code::FRG && office != *b"CREG" { return None; }
            let kind = Institutions::<Runtime>::get(id)?.institution_code;
            (number::parse_cid_number_parts_bytes(id).ok()?.institution == kind).then_some(kind)
        };
        match registered(&cid) {
            Some(code::SFGF) => {},
            Some(code::UNIN) => {
                let Some(parent) = RegisteredParent::<Runtime>::get(&cid) else { return false };
                if registered(&parent) != Some(code::SFGF)
                    || !entitybase::institution::institution_parent_covers(&parent, &cid) { return false; }
            }
            _ => return false,
        }
        Self::find_account(&cid, ACCOUNT_NAME_CLEARING)
            .and_then(|account| Self::account_info(&account))
            .is_some_and(|(owner, name)| owner.as_slice() == cid.as_slice() && name == ACCOUNT_NAME_CLEARING)
    }

    /// 判定 `bank` 主账户对应的机构是否 / Determine whether the corresponding institution of `bank` main account
    /// 已声明为清算行节点(链上 `OffbankNodes` 存在该 cid_number 记录)。 / It has been declared as a clearing line node (the cid_number record exists in `OffbankNodes` on the chain).
    fn is_registered_offbank_node(offbank: &AccountId) -> bool {
        let Some((cid_number, _account_name)) = Self::account_info(offbank) else {
            return false;
        };
        let key: offbank::InstitutionCidNumber = match cid_number.try_into() {
            Ok(b) => b,
            Err(_) => return false,
        };
        offbank::pallet::OffbankNodes::<Runtime>::contains_key(&key)
    }
}
