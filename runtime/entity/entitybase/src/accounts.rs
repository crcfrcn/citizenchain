//! 机构账户、正反向登记和资金用途校验。 / Institution accounts, indexes and spending rules.

use crate::{AccountValidator, ProtectedSourceChecker, ReservedAccountGuard};
use alloc::{collections::BTreeSet, vec::Vec};
use codec::{Decode, Encode, FullCodec, MaxEncodedLen};
use frame_support::pallet_prelude::DecodeWithMemTracking;
use frame_support::{
    ensure,
    traits::{Currency, ReservableCurrency},
};
use frame_support::{
    storage::{StorageDoubleMap, StorageMap},
    traits::{Get, OnNewAccount},
};
use genesis::{
    accounts::{
        institution_kind_by_name, institution_protocol_account_name, AccountKind,
        InstitutionProtocolAccountKind,
    },
    cid::code::{institution_code_from_cid_number, InstitutionCode, FSC, NRC, PRB, SFGF, UNIN},
};
use scale_info::TypeInfo;
use sp_runtime::traits::Zero;

/// 机构资金执行动作。 / Institution fund operations.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Encode, Decode, TypeInfo, MaxEncodedLen)]
pub enum InstitutionAssetAction {
    /// 拨付机构的初始余额。 / Fund a new institution.
    InstitutionCreateFunding,
    /// 执行多签转账并扣除手续费。 / Execute a multisig transfer and charge its fee.
    MultisigTransferExecute,
    /// 关闭多签账户并转出余额。 / Close a multisig account and transfer its balance.
    MultisigCloseExecute,
    /// 从国家储委会安全基金转账。 / Transfer from the National Reserve Committee safety fund.
    #[codec(index = 4)]
    NrcSafetyFundTransfer,
    /// L3 自持账户向清算账户充值。 / Deposit from an L3 wallet into a clearing account.
    #[codec(index = 5)]
    L3DepositIn,
    /// 从清算账户提现到 L3 自持账户。 / Withdraw from a clearing account to an L3 wallet.
    #[codec(index = 6)]
    L3WithdrawOut,
    /// 从清算账户扣除 L2 本金和手续费。 / Debit L2 principal and fees from a clearing account.
    #[codec(index = 7)]
    L2ClearingDebit,
    /// 扣除已授权的公民付本金和费用。 / Debit authorized Citizen Pay principal and fees.
    #[codec(index = 8)]
    CitizenPayDebit,
}

/// 按资金源和执行动作检查支出权限。 / Check spending permission by source account and operation.
pub trait InstitutionAsset<AccountId> {
    fn can_spend(source: &AccountId, action: InstitutionAssetAction) -> bool;
}

impl<AccountId> InstitutionAsset<AccountId> for () {
    fn can_spend(_source: &AccountId, _action: InstitutionAssetAction) -> bool {
        true
    }
}

/// 已识别的受限资金来源。 / Restricted sources identified by the Runtime.
pub enum RestrictedSource {
    ReservedMain,
    ReserveSafetyFund,
    Clearing,
    FederalCitizenSecurityFund,
}

impl RestrictedSource {
    pub fn allows(self, action: InstitutionAssetAction) -> bool {
        use InstitutionAssetAction::*;
        match self {
            Self::ReservedMain => matches!(
                action,
                InstitutionCreateFunding
                    | MultisigTransferExecute
                    | MultisigCloseExecute
                    | CitizenPayDebit
            ),
            Self::ReserveSafetyFund => action == NrcSafetyFundTransfer,
            Self::Clearing => matches!(action, L2ClearingDebit | L3WithdrawOut),
            Self::FederalCitizenSecurityFund => action == MultisigTransferExecute,
        }
    }
}

/// 机构通用协议账户。 / Common institution accounts.
pub const COMMON_PROTOCOL_ACCOUNT_KINDS: &[InstitutionProtocolAccountKind] = &[
    InstitutionProtocolAccountKind::Main,
    InstitutionProtocolAccountKind::Pay,
];

/// 国家储委会必需账户。 / Required National Reserve Committee accounts.
pub const NRC_PROTOCOL_ACCOUNT_KINDS: &[InstitutionProtocolAccountKind] = &[
    InstitutionProtocolAccountKind::Main,
    InstitutionProtocolAccountKind::Pay,
    InstitutionProtocolAccountKind::SafetyFund,
    InstitutionProtocolAccountKind::He,
];

/// 省储行必需账户。 / Required provincial reserve bank accounts.
pub const PRB_PROTOCOL_ACCOUNT_KINDS: &[InstitutionProtocolAccountKind] = &[
    InstitutionProtocolAccountKind::Main,
    InstitutionProtocolAccountKind::Pay,
    InstitutionProtocolAccountKind::Stake,
];

/// 股份公司及其非法人分支的协议账户。 / Protocol accounts for joint-stock companies and their unincorporated branches.
pub const CORPORATION_PROTOCOL_ACCOUNT_KINDS: &[InstitutionProtocolAccountKind] = &[
    InstitutionProtocolAccountKind::Main,
    InstitutionProtocolAccountKind::Pay,
    InstitutionProtocolAccountKind::Clearing,
];

/// 联邦安全局的协议账户，含专属安全基金。 / Protocol accounts for the Federal Security Agency, including its dedicated safety fund.
pub const FSC_PROTOCOL_ACCOUNT_KINDS: &[InstitutionProtocolAccountKind] = &[
    InstitutionProtocolAccountKind::Main,
    InstitutionProtocolAccountKind::Pay,
    InstitutionProtocolAccountKind::FederalCitizenSecurityFund,
];

/// 从父级 CID 判断股份公司类型。登记状态由调用方检查。 / Check the parent CID for the joint-stock code. Callers check registration.
fn parent_is_joint_stock(parent_cid_number: Option<&[u8]>) -> bool {
    parent_cid_number
        .and_then(|raw| core::str::from_utf8(raw).ok())
        .and_then(institution_code_from_cid_number)
        == Some(SFGF)
}

/// 按主账户、公民付账户在前的顺序返回必需账户。 / Return required accounts with Main and Pay first.
/// CID 必须匹配机构码。 / The CID must match the institution code.
/// 仅股份公司及其非法人分支配清算账户。 / Clearing accounts are reserved for joint-stock companies and their unincorporated branches.
pub fn required_protocol_account_kinds(
    code: InstitutionCode,
    cid_number: &[u8],
    parent_cid_number: Option<&[u8]>,
) -> Option<&'static [InstitutionProtocolAccountKind]> {
    if institution_code_from_cid_number(core::str::from_utf8(cid_number).ok()?) != Some(code) {
        return None;
    }
    Some(match code {
        NRC => NRC_PROTOCOL_ACCOUNT_KINDS,
        PRB => PRB_PROTOCOL_ACCOUNT_KINDS,
        FSC => FSC_PROTOCOL_ACCOUNT_KINDS,
        SFGF => CORPORATION_PROTOCOL_ACCOUNT_KINDS,
        UNIN if parent_is_joint_stock(parent_cid_number) => CORPORATION_PROTOCOL_ACCOUNT_KINDS,
        _ => COMMON_PROTOCOL_ACCOUNT_KINDS,
    })
}

/// 校验链上账户时使用的允许集合。 / Allowed account kinds for on-chain validation.
/// 链上未保存非法人组织的父级，故清算账户可选。 / Clearing is optional for unincorporated entities because their parent is unstored.
pub fn allowed_protocol_account_kinds(
    code: InstitutionCode,
    cid_number: &[u8],
) -> Option<&'static [InstitutionProtocolAccountKind]> {
    if institution_code_from_cid_number(core::str::from_utf8(cid_number).ok()?) != Some(code) {
        return None;
    }
    if code == UNIN {
        return Some(CORPORATION_PROTOCOL_ACCOUNT_KINDS);
    }
    required_protocol_account_kinds(code, cid_number, None)
}

/// 公私机构各自提供存储和错误类型，共用派生、正反向登记和账户通知。
/// Public and private entities provide separate storage and errors for shared registration.
pub trait AccountRegistry {
    type AccountId: FullCodec + Clone + PartialEq;
    type Cid: FullCodec + Clone + AsRef<[u8]> + PartialEq + TryFrom<Vec<u8>>;
    type Name: FullCodec + Clone + AsRef<[u8]> + PartialEq + TryFrom<Vec<u8>>;
    type Balance: FullCodec + Zero + Copy + PartialEq;
    type Block: FullCodec + Copy;
    type Forward: StorageDoubleMap<
        Self::Cid,
        Self::Name,
        InstitutionAccountInfo<Self::AccountId, Self::Balance, Self::Block>,
        Query = Option<InstitutionAccountInfo<Self::AccountId, Self::Balance, Self::Block>>,
    >;
    type Reverse: StorageMap<
        Self::AccountId,
        RegisteredInstitution<Self::Cid, Self::Name>,
        Query = Option<RegisteredInstitution<Self::Cid, Self::Name>>,
    >;
    type RegistrationEpoch: StorageMap<Self::AccountId, u64, Query = u64>;
    type OnRegistered: OnNewAccount<Self::AccountId>;
    type Directory: InstitutionMultisigQuery<Self::AccountId>;
    type Prefix: Get<u16>;
    type Error;
    const INVALID_NAME: Self::Error;
    const DECODE_FAILED: Self::Error;
    const ALREADY_EXISTS: Self::Error;

    type Currency: ReservableCurrency<Self::AccountId, Balance = Self::Balance>;
    type Validator: AccountValidator<Self::AccountId>;
    type Reserved: ReservedAccountGuard<Self::AccountId>;
    type Protected: ProtectedSourceChecker<Self::AccountId>;
    const RESERVED_NAME: Self::Error;
    const DUPLICATE_NAME: Self::Error;
    const NAME_EXISTS: Self::Error;
    const RESERVED_ADDRESS: Self::Error;
    const INVALID_ACCOUNT: Self::Error;
    const PROTECTED: Self::Error;
    const MISSING: Self::Error;
    const CANNOT_CLOSE: Self::Error;
    const RESERVED_BALANCE: Self::Error;
    const TRANSFER_FAILED: Self::Error;

    fn check_new_address(id: &Self::AccountId) -> Result<(), Self::Error> {
        ensure!(!Self::Reverse::contains_key(id) && !Self::Directory::account_exists(id), Self::ALREADY_EXISTS);
        ensure!(Self::RegistrationEpoch::get(id) < u64::MAX, Self::ALREADY_EXISTS);
        ensure!(!Self::Reserved::is_reserved(id), Self::RESERVED_ADDRESS);
        ensure!(Self::Validator::is_valid(id), Self::INVALID_ACCOUNT);
        ensure!(!Self::Protected::is_protected(id), Self::PROTECTED);
        Ok(())
    }

    fn prepare_accounts(
        cid: &Self::Cid,
        names: &[Self::Name],
    ) -> Result<Vec<(Self::Name, Self::AccountId)>, Self::Error> {
        let mut seen = BTreeSet::new();
        let mut derived = Vec::with_capacity(names.len());
        for name in names {
            let raw = name.as_ref();
            ensure!(!raw.is_empty() && core::str::from_utf8(raw).is_ok_and(|text| text.trim() == text && !text.chars().any(char::is_control)), Self::INVALID_NAME);
            ensure!(
                genesis::accounts::is_registrable_custom_name(raw),
                Self::RESERVED_NAME
            );
            ensure!(seen.insert(raw), Self::DUPLICATE_NAME);
            ensure!(!Self::Forward::contains_key(cid, name), Self::NAME_EXISTS);
            let (address, _) = Self::derive_account(cid.as_ref(), raw)?;
            Self::check_new_address(&address)?;
            derived.push((name.clone(), address));
        }
        Ok(derived)
    }

    fn closable_account(cid: &Self::Cid, source: &Self::AccountId) -> Result<Self::Name, Self::Error> {
        let registered = Self::Reverse::get(source).ok_or(Self::MISSING)?;
        ensure!(Self::registered_to(source, Some(cid.as_ref())), Self::MISSING);
        ensure!(
            genesis::accounts::is_registrable_custom_name(registered.account_name.as_ref())
                && !Self::Protected::is_protected(source),
            Self::CANNOT_CLOSE
        );
        ensure!(Self::Currency::reserved_balance(source).is_zero(), Self::RESERVED_BALANCE);
        ensure!(Self::Currency::free_balance(source).is_zero(), Self::TRANSFER_FAILED);
        Ok(registered.account_name)
    }

    fn lookup_account(cid: &[u8], name: &[u8]) -> Option<Self::AccountId> {
        let cid = Self::Cid::try_from(cid.to_vec()).ok()?;
        let name = Self::Name::try_from(name.to_vec()).ok()?;
        let stored = Self::Forward::get(&cid, &name)?;
        let reverse = Self::Reverse::get(&stored.account_id)?;
        (reverse.account_name == name && Self::registered_to(&stored.account_id, Some(cid.as_ref())))
            .then_some(stored.account_id)
    }

    fn registered_to(address: &Self::AccountId, cid: Option<&[u8]>) -> bool {
        let Some(entry) = Self::Reverse::get(address) else {
            return false;
        };
        cid.is_none_or(|cid| entry.cid_number.as_ref() == cid)
            && Self::Forward::get(&entry.cid_number, &entry.account_name)
                .is_some_and(|stored| stored.account_id == *address)
            && Self::derive_account(entry.cid_number.as_ref(), entry.account_name.as_ref())
                .is_ok_and(|(derived, kind)| derived == *address
                    && kind.institution_protocol_kind().is_none_or(|kind| {
                        core::str::from_utf8(entry.cid_number.as_ref()).ok()
                            .and_then(institution_code_from_cid_number)
                            .and_then(|code| allowed_protocol_account_kinds(code, entry.cid_number.as_ref()))
                            .is_some_and(|allowed| allowed.contains(&kind))
                    }))
    }

    fn derive_account<'a>(
        cid: &'a [u8],
        name: &'a [u8],
    ) -> Result<(Self::AccountId, AccountKind<'a>), Self::Error> {
        let kind = institution_kind_by_name(cid, name).ok_or(Self::INVALID_NAME)?;
        let digest = kind.derive(Self::Prefix::get());
        let id = Self::AccountId::decode(&mut &digest[..]).map_err(|_| Self::DECODE_FAILED)?;
        Ok((id, kind))
    }

    /// Write the protocol-account records for a genesis institution in catalog order.
    fn seed_protocol_accounts(
        cid: &Self::Cid,
        code: InstitutionCode,
        main_and_pay: Option<([u8; 32], [u8; 32])>,
        now: Self::Block,
    ) {
        let kinds = required_protocol_account_kinds(code, cid.as_ref(), None)
            .expect("genesis institution CID must match its code");
        for kind in kinds {
            let name = institution_protocol_account_name(*kind);
            let given = match (kind, main_and_pay) {
                (InstitutionProtocolAccountKind::Main, Some((main, _))) => Some(main),
                (InstitutionProtocolAccountKind::Pay, Some((_, pay))) => Some(pay),
                _ => None,
            };
            let raw = given.unwrap_or_else(|| {
                institution_kind_by_name(cid.as_ref(), name)
                    .expect("genesis protocol account kind")
                    .derive(genesis::core_const::CC58_FORMAT)
            });
            let account = Self::AccountId::decode(&mut &raw[..]).expect("genesis protocol account address");
            let name = Self::Name::try_from(name.to_vec()).ok().expect("genesis protocol account name fits");
            Self::record_account(cid, name, &account, now);
        }
    }

    /// 在机构登记事务内创建所需协议账户。 / Called inside the institution registration transaction.
    fn register_protocol_accounts(
        cid: &Self::Cid,
        kinds: &[InstitutionProtocolAccountKind],
        now: Self::Block,
    ) -> Result<(), Self::Error> {
        for kind in kinds {
            let name = institution_protocol_account_name(*kind);
            let (id, _) = Self::derive_account(cid.as_ref(), name)?;
            if Self::Reverse::contains_key(&id) || Self::Directory::account_exists(&id) {
                return Err(Self::ALREADY_EXISTS);
            }
            let name = Self::Name::try_from(name.to_vec()).map_err(|_| Self::INVALID_NAME)?;
            Self::record_account(cid, name, &id, now);
        }
        Ok(())
    }

    /// 仅在调用方完成校验后写入，创世使用初始区块号。 / Record validated accounts using the caller's block height.
    fn record_account(
        cid: &Self::Cid,
        name: Self::Name,
        id: &Self::AccountId,
        created_at: Self::Block,
    ) {
        Self::Forward::insert(
            cid,
            &name,
            InstitutionAccountInfo {
                account_id: id.clone(),
                initial_balance: Self::Balance::zero(),
                created_at,
            },
        );
        Self::Reverse::insert(
            id,
            RegisteredInstitution {
                cid_number: cid.clone(),
                account_name: name,
            },
        );
        Self::RegistrationEpoch::mutate(id, |epoch| *epoch = epoch.saturating_add(1));
        Self::OnRegistered::on_new_account(id);
    }
}

/// CID 机构登记反向索引项：account_id → (cid_number, account_name)。 / CID institution registration reverse index item: account_id → (cid_number, account_name).
///
/// 由机构创建或机构新增账户流程与正向账户记录原子写入，用作反向校验。 / Institution creation or account-addition flows atomically write this together with the forward account record for reverse validation.
#[derive(
    Encode, Decode, DecodeWithMemTracking, Clone, Debug, TypeInfo, MaxEncodedLen, PartialEq, Eq,
)]
pub struct RegisteredInstitution<CidNumber, AccountName> {
    pub cid_number: CidNumber,
    pub account_name: AccountName,
}

/// 机构下某个账户名对应的链上账户信息。 / The on-chain account information corresponding to an account name under the institution.
#[derive(
    Encode, Decode, DecodeWithMemTracking, Clone, Debug, TypeInfo, MaxEncodedLen, PartialEq, Eq,
)]
pub struct InstitutionAccountInfo<AccountId, Balance, BlockNumber> {
    pub account_id: AccountId,
    /// 创建该逻辑账户时指定的初始余额，只是历史事实，不是当前余额真源。 / The initial balance specified when creating the logical account is only a historical fact, not the real source of the current balance.
    pub initial_balance: Balance,
    pub created_at: BlockNumber,
}

/// 关闭机构多签账户提案的业务数据(公权/私权通用,存入投票引擎 ProposalData)。 / Close the business data of the institution's multi-signing account proposal (public rights/private rights are common, deposited in the voting engine ProposalData).
/// 机构多签账户查询 trait，供交易、清算、验签等下游模块使用。 / The institution multisig-account query trait used by downstream transaction, clearing, and signature-verification modules.
///
/// 输入机构账户地址，查询所属机构 CID、机构码与账户登记状态。 / Enter the account address of the institution to check the CID, institution code and account registration status of the institution.
/// 公权/私权 pallet 各自实现本 trait，runtime 再提供聚合查询适配器。 / Public/private pallet implements this trait respectively, and provides aggregate query adapters at runtime.
pub trait InstitutionMultisigQuery<AccountId> {
    /// 按机构 CID 与账户名读取唯一账户，并同时核验正向记录和反向索引。 / Read the unique account according to the institutional CID and account name, and verify the forward record and reverse index at the same time.
    fn lookup_institution_account(cid_number: &[u8], account_name: &[u8]) -> Option<AccountId> {
        let _ = (cid_number, account_name);
        None
    }

    /// 精确确认账户属于指定机构 CID；实现不得只信任单向索引。 / Establish that the account belongs to the exact specified institution CID; implementations must not trust only a one-way index.
    fn account_belongs_to(cid_number: &[u8], addr: &AccountId) -> bool {
        Self::account_exists(addr) && Self::lookup_cid(addr).as_deref() == Some(cid_number)
    }

    fn registration_version(_cid: &[u8], _addr: &AccountId) -> Option<[u8; 32]> { None }
    fn is_named_account(_cid: &[u8], _addr: &AccountId) -> bool { false }

    /// 返回机构账户所属唯一 CID。个人多签没有 CID,不得返回伪 CID。 / Return the unique CID owning the institution account. Personal multisig accounts have no CID and must not receive a fabricated one.
    fn lookup_cid(addr: &AccountId) -> Option<Vec<u8>>;

    /// 返回机构账户所属机构码。 / Return to the institution code to which the institution account belongs.
    fn lookup_org(addr: &AccountId) -> Option<InstitutionCode>;

    /// 返回该机构账户是否存在于当前机构账户集合。 / Return whether the institutional account exists in the current institutional account set.
    fn account_exists(addr: &AccountId) -> bool;
}

impl<AccountId> InstitutionMultisigQuery<AccountId> for () {
    fn lookup_cid(_addr: &AccountId) -> Option<Vec<u8>> {
        None
    }

    fn lookup_org(_addr: &AccountId) -> Option<InstitutionCode> {
        None
    }

    fn account_exists(_addr: &AccountId) -> bool {
        false
    }
}

/// 开户提案冻结账户名和派生地址。 / Freeze account names and derived addresses at proposal time.
#[derive(Clone, Debug, PartialEq, Eq, Encode, Decode, DecodeWithMemTracking, TypeInfo, MaxEncodedLen)]
pub enum AccountOperation<Names, AccountId> {
    Open(Names),
    Close(AccountId),
}

#[derive(Clone, Debug, PartialEq, Eq, Encode, Decode, TypeInfo, MaxEncodedLen)]
pub struct AccountOperationRequest<Cid, Operation, Block> {
    pub operation: Operation,
    pub registration_state: [u8; 32],
    pub roster_hash: [u8; 32],
    pub required: u32,
    pub expires_at: Block,
    pub signers: frame_support::BoundedVec<Cid, frame_support::traits::ConstU32<1989>>,
    pub executed_at: Option<Block>,
}

/// 绑定本模块的账户索引、派生错误和查询。 / Bind pallet storage, derivation errors and account queries.
#[macro_export]
macro_rules! impl_institution_accounts {
    () => {
        impl<T: Config> AccountRegistry for Pallet<T> {
            type AccountId = T::AccountId;
            type Cid = CidNumberOf<T>;
            type Name = AccountNameOf<T>;
            type Balance = BalanceOf<T>;
            type Block = frame_system::pallet_prelude::BlockNumberFor<T>;
            type Forward = InstitutionAccounts<T>;
            type Reverse = AccountRegisteredCid<T>;
            type RegistrationEpoch = pallet::AccountRegistrationEpoch<T>;
            type OnRegistered = T::OnAccountRegistered;
            type Directory = T::InstitutionQuery;
            type Prefix = T::CC58Prefix;
            type Error = Error<T>;
            const INVALID_NAME: Self::Error = Error::<T>::EmptyAccountName;
            const DECODE_FAILED: Self::Error = Error::<T>::DerivedAccountDecodeFailed;
            const ALREADY_EXISTS: Self::Error = Error::<T>::AccountAlreadyExists;
            type Currency = T::Currency;
            type Validator = T::AccountValidator;
            type Reserved = T::ReservedAccountChecker;
            type Protected = T::ProtectedSourceChecker;
            const RESERVED_NAME: Self::Error = Error::<T>::ReservedAccountName;
            const DUPLICATE_NAME: Self::Error = Error::<T>::DuplicateAccountName;
            const NAME_EXISTS: Self::Error = Error::<T>::CidAlreadyRegistered;
            const RESERVED_ADDRESS: Self::Error = Error::<T>::AccountReserved;
            const INVALID_ACCOUNT: Self::Error = Error::<T>::InvalidAccount;
            const PROTECTED: Self::Error = Error::<T>::ProtectedSource;
            const MISSING: Self::Error = Error::<T>::AccountNotFound;
            const CANNOT_CLOSE: Self::Error = Error::<T>::CannotCloseProtectedInstitution;
            const RESERVED_BALANCE: Self::Error = Error::<T>::ReservedBalanceRemaining;
            const TRANSFER_FAILED: Self::Error = Error::<T>::TransferFailed;
        }

        impl<T: Config> Pallet<T> {
            pub fn derive_institution_account<'a>(
                cid_number: &'a [u8],
                account_name: &'a [u8],
            ) -> Result<(T::AccountId, AccountKind<'a>), DispatchError> {
                <Self as entitybase::accounts::AccountRegistry>::derive_account(
                    cid_number,
                    account_name,
                )
                .map_err(Into::into)
            }

            pub fn resolve_institution_code_for_account(
                account_id: &T::AccountId,
            ) -> Option<InstitutionCode> {
                let registered = AccountRegisteredCid::<T>::get(account_id)?;
                if !Self::registered_to(account_id, Some(&registered.cid_number)) { return None }
                Institutions::<T>::get(&registered.cid_number).map(|inst| inst.institution_code)
            }
        }

        impl<T: pallet::Config> InstitutionMultisigQuery<T::AccountId> for pallet::Pallet<T> {
            fn lookup_institution_account(
                cid_number: &[u8],
                account_name: &[u8],
            ) -> Option<T::AccountId> {
                Self::lookup_account(cid_number, account_name)
            }

            fn account_belongs_to(cid_number: &[u8], addr: &T::AccountId) -> bool {
                Self::registered_to(addr, Some(cid_number))
            }

            fn registration_version(cid: &[u8], addr: &T::AccountId) -> Option<[u8; 32]> {
                Self::registered_to(addr, Some(cid)).then(|| sp_io::hashing::blake2_256(
                    &(cid, addr, <Self as AccountRegistry>::RegistrationEpoch::get(addr)).encode()
                ))
            }

            fn is_named_account(cid: &[u8], addr: &T::AccountId) -> bool {
                Self::registered_to(addr, Some(cid))
                    && AccountRegisteredCid::<T>::get(addr).is_some_and(|row|
                        genesis::accounts::is_registrable_custom_name(row.account_name.as_slice()))
            }

            fn lookup_cid(addr: &T::AccountId) -> Option<Vec<u8>> {
                pallet::AccountRegisteredCid::<T>::get(addr)
                    .filter(|entry| Self::registered_to(addr, Some(&entry.cid_number)))
                    .map(|registered| registered.cid_number.to_vec())
            }

            fn lookup_org(addr: &T::AccountId) -> Option<InstitutionCode> {
                pallet::Pallet::<T>::resolve_institution_code_for_account(addr)
            }

            fn account_exists(addr: &T::AccountId) -> bool {
                Self::registered_to(addr, None)
            }
        }
    };
}

/// 账户管理员逐笔批准自定义账户开户和注销。
#[macro_export]
macro_rules! impl_account_operations {
    () => {
        impl<T: Config> Pallet<T> {
            pub(crate) fn apply_account_operation(
                who: T::AccountId,
                cid: CidNumberOf<T>,
                request_id: Option<u128>,
                operation: pallet::AccountOperationOf<T>,
            ) -> DispatchResult {
                use voteengine::CitizenIdentityReader as _;
                use entitybase::accounts::{AccountOperation, AccountOperationRequest};
                use sp_runtime::traits::{SaturatedConversion, Saturating};
                ensure!(Institutions::<T>::contains_key(&cid), Error::<T>::InstitutionNotFound);
                let person: CidNumberOf<T> = T::CitizenIdentityReader::person_cid(&who)
                    .and_then(|person| person.into_inner().try_into().ok())
                    .ok_or(Error::<T>::PermissionDenied)?;
                let mut roster = Self::account_administrator_roster(&cid);
                roster.sort_unstable_by(|a, b| a.0.cmp(&b.0));
                let minimum = entitybase::roles::ACCOUNT_ADMINISTRATOR.seats.min as usize;
                ensure!((minimum..=1989).contains(&roster.len()) && roster.windows(2).all(|pair| pair[0].0 != pair[1].0),
                    Error::<T>::InvalidAccountAdministratorRoster);
                ensure!(roster.binary_search_by(|entry| entry.0.cmp(&person)).is_ok(), Error::<T>::PermissionDenied);
                let roster_hash = sp_io::hashing::blake2_256(&roster.encode());
                let required = roster.len() as u32 / 2 + 1;
                let registration_state = match &operation {
                    AccountOperation::Open(names) => {
                        ensure!(!names.is_empty(), Error::<T>::EmptyAccountName);
                        let entries = Self::prepare_accounts(&cid, names)?;
                        let revisions = entries.iter().map(|(_, addr)| pallet::AccountRegistrationEpoch::<T>::get(addr)).collect::<Vec<_>>();
                        sp_io::hashing::blake2_256(&(&cid, entries, revisions).encode())
                    },
                    AccountOperation::Close(addr) => {
                        let name = Self::closable_account(&cid, addr)?;
                        sp_io::hashing::blake2_256(&(&cid, name, addr, pallet::AccountRegistrationEpoch::<T>::get(addr)).encode())
                    },
                };
                let now = frame_system::Pallet::<T>::block_number();
                if let Some(id) = request_id {
                    return pallet::AccountOperationRequests::<T>::try_mutate(&cid, id, |stored| {
                        let request = stored.as_mut().ok_or(Error::<T>::AccountOperationMissing)?;
                        ensure!(request.executed_at.is_none() && now < request.expires_at
                            && request.operation == operation && request.registration_state == registration_state
                            && request.roster_hash == roster_hash && request.required == required,
                            Error::<T>::AccountOperationChanged);
                        ensure!(!request.signers.contains(&person), Error::<T>::DuplicateAssignment);
                        request.signers.try_push(person.clone()).map_err(|_| Error::<T>::InvalidAccountAdministratorRoster)?;
                        let signed = request.signers.len() as u32;
                        Self::deposit_event(Event::<T>::AccountOperationSigned { cid_number: cid.clone(), request_id: id, person: person.clone(), signed });
                        if signed == required {
                            match &operation {
                                AccountOperation::Open(names) => {
                                    for (name, address) in Self::prepare_accounts(&cid, names)? {
                                        Self::record_account(&cid, name, &address, now);
                                    }
                                },
                                AccountOperation::Close(addr) => {
                                    let name = Self::closable_account(&cid, addr)?;
                                    InstitutionAccounts::<T>::remove(&cid, name);
                                    AccountRegisteredCid::<T>::remove(addr);
                                    pallet::AccountRegistrationEpoch::<T>::mutate(addr, |epoch| *epoch = (*epoch).max(1));
                                },
                            }
                            request.executed_at = Some(now);
                            Self::deposit_event(Event::<T>::AccountOperationExecuted { cid_number: cid.clone(), request_id: id });
                        }
                        Ok(())
                    });
                }
                let id = pallet::NextAccountOperationId::<T>::get(&cid);
                let next = id.checked_add(1).ok_or(Error::<T>::AccountOperationChanged)?;
                let expires_at = now.saturating_add(1200u32.saturated_into());
                ensure!(expires_at > now, Error::<T>::AccountOperationChanged);
                let mut signers = frame_support::BoundedVec::default();
                signers.try_push(person.clone()).map_err(|_| Error::<T>::InvalidAccountAdministratorRoster)?;
                pallet::AccountOperationRequests::<T>::insert(&cid, id, AccountOperationRequest {
                    operation, registration_state, roster_hash, required, expires_at, signers, executed_at: None,
                });
                pallet::NextAccountOperationId::<T>::insert(&cid, next);
                Self::deposit_event(Event::<T>::AccountOperationRequested { cid_number: cid, request_id: id, person, required });
                Ok(())
            }
        }
    };
}
