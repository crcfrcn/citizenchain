//! 通过统一内部投票治理机构和个人多签转账及安全基金资金操作。 / Through the unified internal voting governance agency and individual multi-sign transfer and safety fund fund operation.

#![cfg_attr(not(feature = "std"), no_std)]

use codec::{Decode, Encode, MaxEncodedLen};
use frame_support::{ensure, pallet_prelude::*, traits::Currency, BoundedVec};
use frame_system::pallet_prelude::*;
use scale_info::TypeInfo;
use sp_runtime::traits::{CheckedAdd, SaturatedConversion, Zero};

extern crate alloc;

use alloc::{vec, vec::Vec};

use primitives::account_derive::{RESERVED_NAME_FEE, RESERVED_NAME_MAIN};
use primitives::cid::country::country_cb::{COUNTRY_CB, SAFETY_FUND_ACCOUNT};
use primitives::fee_policy::OnchainFeeCharger;
use engingcore::{
    types::{
        institution_code_from_cid_number, AuthorizationSubject, BusinessActionId, CidNumber,
        InstitutionCode, RoleCode, RoleSubject, VotePlanOf, VotingEngineKind, NRC, PMUL,
    },
    InternalVoteResultCallback, ProposalExecutionOutcome, PROPOSAL_KIND_INTERNAL, STAGE_INTERNAL,
    STATUS_PASSED,
};

pub use pallet::*;
/// 模块标识前缀，用于在 ProposalData 中区分不同业务模块，防止跨模块误解码。 / The module identification prefix is used to distinguish different business modules in ProposalData to prevent cross-module misunderstanding codes.
pub const MODULE_TAG: &[u8] = b"multisig";
const SAFETY_FUND_OWNER_DATA: &[u8] = b"multisig:safety";
const SWEEP_OWNER_DATA: &[u8] = b"multisig:sweep";

#[cfg(feature = "runtime-benchmarks")]
#[path = "../tests/benchmarks.rs"]
mod benchmarks;
pub mod weights;

type BalanceOf<T> =
    <<T as pallet::Config>::Currency as Currency<<T as frame_system::Config>::AccountId>>::Balance;

/// 转账动作：记录一次转账提案的完整业务参数。 / Transfer action: record the complete business parameters of a transfer proposal.
#[derive(Clone, Debug, PartialEq, Eq, Encode, Decode, TypeInfo, MaxEncodedLen)]
#[scale_info(skip_type_params(MaxRemarkLen))]
pub struct TransferAction<AccountId, Balance, MaxRemarkLen: Get<u32>> {
    /// 机构转账必须存在 CID；个人多签没有 CID，严格使用 None。 / There must be CID for institutional transfer; there is no CID for personal multiple signatures, and None is strictly used.
    pub actor_cid_number: Option<CidNumber>,
    /// 实际转出资金的机构账户或个人多签账户。 / The institutional account or the individual multi-signed account that actually transferred the funds.
    pub funding_account_id: AccountId,
    /// 收款地址 / Receiving address
    pub beneficiary_account_id: AccountId,
    /// 转账金额 / Transfer amount
    pub amount: Balance,
    /// 备注 / Remarks
    pub remark: BoundedVec<u8, MaxRemarkLen>,
    /// 发起管理员 / Initiate the administrator
    pub proposer_account_id: AccountId,
}

/// 安全基金转账动作：从国家储委会安全基金账户向指定收款地址转账。 / Safety fund transfer action: transfer money from the safety fund account of the National Reserve Board to the designated collection address.
#[derive(Clone, Debug, PartialEq, Eq, Encode, Decode, TypeInfo, MaxEncodedLen)]
#[scale_info(skip_type_params(MaxRemarkLen))]
pub struct SafetyFundAction<AccountId, Balance, MaxRemarkLen: Get<u32>> {
    /// 国家储委会唯一 CID。 / The only CID of the National Reserve Committee.
    pub actor_cid_number: CidNumber,
    /// 国家储委会安全基金账户。 / National Reserve Committee safety fund account.
    pub institution_account_id: AccountId,
    /// 收款地址 / Receiving address
    pub beneficiary_account_id: AccountId,
    /// 转账金额 / Transfer amount
    pub amount: Balance,
    /// 备注 / Remarks
    pub remark: BoundedVec<u8, MaxRemarkLen>,
    /// 发起管理员 / Initiate the administrator
    pub proposer_account_id: AccountId,
}

/// 手续费划转动作：从机构手续费账户向机构主账户划转。 / Handling fee transfer action: transfer from the institutional handling fee account to the institution's main account.
///
/// `proposer_account_id` 字段与 transfer / safety_fund 两类动作对齐,便于 Executor 在 / The `proposer_account_id` field is aligned with the transfer / safety_fund two types of actions, which is convenient for the Executor in
/// 投票通过 / 否决回调时统一识别提案发起人。 / When the vote is passed/rejected, the proposer is uniformly identified.
#[derive(Clone, Debug, PartialEq, Eq, Encode, Decode, TypeInfo, MaxEncodedLen)]
pub struct SweepAction<AccountId, Balance> {
    /// 发起机构唯一 CID。 / The only CID of the initiating institution.
    pub actor_cid_number: CidNumber,
    /// 实际转出的机构费用账户。 / The actual transfer of the institution fee account.
    pub institution_account_id: AccountId,
    /// 划转金额 / Transfer amount
    pub amount: Balance,
    /// 发起管理员(Tx 1 中锁定) / Initiate the administrator (pinned in Tx 1)
    pub proposer_account_id: AccountId,
}

/// 单次划转上限：可用余额的 80%。 / Single transfer limit: 80% of the available balance.
const FEE_SWEEP_MAX_PERCENT: u128 = 80;

fn decode_raw_account<T: frame_system::Config>(raw: &[u8; 32]) -> Option<T::AccountId> {
    T::AccountId::decode(&mut &raw[..]).ok()
}

fn nrc_cid() -> CidNumber {
    COUNTRY_CB[0]
        .cid_number
        .as_bytes()
        .to_vec()
        .try_into()
        .expect("NRC CID must fit protocol bound")
}

#[frame_support::pallet]
pub mod pallet {
    use super::*;
    use crate::weights::WeightInfo;
    use entitybase::ProtectedSourceChecker;
    use frame_support::traits::ExistenceRequirement;
    use primitives::institution_asset::{InstitutionAsset, InstitutionAssetAction};
    use engingcore::InternalVoteProvider;
    use engingcore::InternalVoteEngine;

    #[pallet::config]
    pub trait Config: frame_system::Config + engingcore::Config {
        #[allow(deprecated)]
        type RuntimeEvent: From<Event<Self>> + IsType<<Self as frame_system::Config>::RuntimeEvent>;

        /// 链上基础货币。 / The base currency on the chain.
        type Currency: Currency<Self::AccountId>;

        /// 内部投票引擎。 / Internal voting engine.
        type InternalVoteEngine: engingcore::InternalVoteEngine<Self::AccountId>;

        /// 机构岗位业务授权真源；个人多签不经过该接口。 / The business authorization of institutional positions is the real source; personal multi-signing does not go through this interface.
        type InstitutionRoleAuthorization: entitybase::InstitutionRoleAuthorizationQuery<
            Self::AccountId,
        >;

        /// 机构有效人员快照，只读复用现有提供器，不解释模块业务权限。 / The snapshot of the effective personnel of the institution is read-only and reused by the existing provider, and does not explain the business permissions of the module.
        type InstitutionRoleProvider: engingcore::InstitutionRoleProvider<Self::AccountId>;

        /// 资金白名单检查器。 / Fund whitelist checker.
        type InstitutionAsset: primitives::institution_asset::InstitutionAsset<Self::AccountId>;

        /// 资金源保护检查器。 / Fund source protection checker.
        type ProtectedSourceChecker: ProtectedSourceChecker<Self::AccountId>;

        /// 备注最大长度 / Note the maximum length
        #[pallet::constant]
        type MaxRemarkLen: Get<u32>;

        /// 投票通过后的链上交易费统一执行器。 / The on-chain transaction fee unified actuator after the vote is passed.
        type OnchainFeeCharger: primitives::fee_policy::OnchainFeeCharger<
            Self::AccountId,
            BalanceOf<Self>,
        >;

        /// 个人多签账户状态与管理员配置查询,由 personal 直接提供。 / Personal multi-sign account status and administrator configuration query are directly provided by personal.
        type PersonalQuery: personal::traits::PersonalMultisigQuery<Self::AccountId>;

        /// 注册机构账户状态与管理员配置查询,由 runtime 聚合 public/private 生命周期模块提供。 / The account status of the registered institution and the administrator configuration query are provided by the runtime aggregation public/private lifecycle module.
        type InstitutionQuery: entitybase::InstitutionMultisigQuery<Self::AccountId>;

        /// Weight 配置 / Weight configuration
        type WeightInfo: crate::weights::WeightInfo;
    }

    #[pallet::pallet]
    pub struct Pallet<T>(_);

    #[pallet::extra_constants]
    impl<T: Config> Pallet<T> {
        /// 公开现有划转比例，客户端不再复制私有常量。
        #[pallet::constant_name(FeeSweepMaxPercent)]
        fn fee_sweep_max_percent() -> u128 { FEE_SWEEP_MAX_PERCENT }
    }

    // 活跃提案数限制已移至 engingcore::active_proposal_limit 全局管控。 / The limit of the number of active proposals has been moved to engingcore::active_proposal_limit global control.
    // 提案业务数据和元数据已统一存储到 engingcore（ProposalData / ProposalMeta）。 / Proposal business data and metadata have been stored in engingcore (ProposalData / ProposalMeta).

    /// 安全基金转账提案动作存储。 / Safety fund transfer proposal action storage.
    #[pallet::storage]
    #[pallet::getter(fn funds_safety_action)]
    pub type SafetyFundProposalActions<T: Config> = StorageMap<
        _,
        Blake2_128Concat,
        u128,
        SafetyFundAction<T::AccountId, BalanceOf<T>, T::MaxRemarkLen>,
        OptionQuery,
    >;

    /// 所有机构共用手续费划转动作存储。
    #[pallet::storage]
    #[pallet::getter(fn funds_sweep_action)]
    pub type SweepProposalActions<T: Config> =
        StorageMap<_, Blake2_128Concat, u128, SweepAction<T::AccountId, BalanceOf<T>>, OptionQuery>;

    #[pallet::event]
    #[pallet::generate_deposit(pub(super) fn deposit_event)]
    pub enum Event<T: Config> {
        /// 转账提案已创建。citizenapp 可扫描此事件展示投票详情。 / The transfer proposal has been created. Citizenapp can scan this event to display the voting details.
        TransferProposed {
            proposal_id: u128,
            institution_code: InstitutionCode,
            actor_cid_number: Option<CidNumber>,
            proposer_account_id: T::AccountId,
            funding_account_id: T::AccountId,
            beneficiary_account_id: T::AccountId,
            amount: BalanceOf<T>,
            /// 原文 remark,供管理员投票前核对。 / The original remark is for the administrator to check before voting.
            remark: BoundedVec<u8, T::MaxRemarkLen>,
            /// 投票引擎分配的超时区块,供 citizenapp 倒计时 / The timeout block assigned by the voting engine is for citizenapp to count down
            expires_at: BlockNumberFor<T>,
        },
        /// 投票通过但执行失败（投票已记录，提案数据保留，可通过 VotingEngine 统一入口手动重试） / The vote was passed but the execution failed (the vote has been recorded, the proposal data is retained, and you can try again manually through the unified entrance of VotingEngine)
        TransferExecutionFailed {
            proposal_id: u128,
            funding_account_id: T::AccountId,
        },
        /// 转账已执行（投票通过后自动触发，含手续费分账） / The transfer has been executed (automatically triggered after the vote is passed, including the handling fee)
        TransferExecuted {
            proposal_id: u128,
            funding_account_id: T::AccountId,
            fee_payer: T::AccountId,
            beneficiary_account_id: T::AccountId,
            amount: BalanceOf<T>,
            fee: BalanceOf<T>,
        },
        /// 安全基金转账提案已创建。 / The safety fund transfer proposal has been created.
        SafetyFundTransferProposed {
            proposal_id: u128,
            actor_cid_number: CidNumber,
            proposer_account_id: T::AccountId,
            institution_account_id: T::AccountId,
            beneficiary_account_id: T::AccountId,
            amount: BalanceOf<T>,
            /// 原文 remark,供管理员投票前核对。 / The original remark is for the administrator to check before voting.
            remark: BoundedVec<u8, T::MaxRemarkLen>,
            expires_at: BlockNumberFor<T>,
        },
        /// 安全基金转账已执行 / Safety fund transfer has been executed
        SafetyFundTransferExecuted {
            proposal_id: u128,
            fee_payer: T::AccountId,
            beneficiary_account_id: T::AccountId,
            amount: BalanceOf<T>,
            fee: BalanceOf<T>,
        },
        /// 安全基金投票通过但执行失败 / Safety fund voted through but failed to execute
        SafetyFundExecutionFailed { proposal_id: u128 },
        /// 手续费划转提案已创建。 / The handling fee transfer proposal has been created.
        SweepToMainProposed {
            proposal_id: u128,
            actor_cid_number: CidNumber,
            proposer_account_id: T::AccountId,
            institution_account_id: T::AccountId,
            main_account: T::AccountId,
            amount: BalanceOf<T>,
            expires_at: BlockNumberFor<T>,
        },
        /// 手续费划转已执行 / The transfer of handling fee has been executed.
        SweepToMainExecuted {
            proposal_id: u128,
            actor_cid_number: CidNumber,
            institution_account_id: T::AccountId,
            amount: BalanceOf<T>,
            fee: BalanceOf<T>,
            reserve_left: BalanceOf<T>,
        },
        /// 手续费划转投票通过但执行失败 / The handling fee was transferred and voted, but the execution failed.
        SweepExecutionFailed { proposal_id: u128 },
    }

    #[pallet::error]
    pub enum Error<T> {
        /// 资金账户不属于有效机构或个人多签账户。 / The fund account is not a valid institution or individual multi-signing account.
        InvalidInstitution,
        /// 调用者声明的机构码与资金账户实际分类不一致。 / The institutional code declared by the caller is inconsistent with the actual classification of the fund account.
        InstitutionCodeMismatch,
        /// 调用者不是该多签资金账户的管理员。 / The caller is not the administrator of the multi-sign fund account.
        UnauthorizedAdmin,
        /// 资金账户保护检查未通过（如冻结期间禁止支出）。 / The fund account protection check failed (such as prohibiting spending during the freeze period).
        InstitutionSpendNotAllowed,
        /// 转账金额不能为零。 / The transfer amount cannot be zero.
        ZeroAmount,
        /// 转账金额低于 ED（存在性保证金），收款地址可能无法创建。 / If the transfer amount is lower than ED (existence margin), the receiving address may not be created.
        AmountBelowExistentialDeposit,
        /// 不允许转账给转出资金账户自身。 / It is not allowed to transfer money to the transferred funds account itself.
        SelfTransferNotAllowed,
        /// 收款地址是受保护地址（如质押地址），不允许作为收款方。 / The collection address is a protected address (such as a pledge address) and is not allowed to be used as a payee.
        BeneficiaryIsProtectedAddress,
        /// 提案动作数据未找到或解码失败。 / The proposal action data was not found or decoding failed.
        ProposalActionNotFound,
        /// 机构账户地址解码失败。 / The decoding of the institutional account address failed.
        InstitutionAccountDecodeFailed,
        /// 资金账户余额不足（需 amount + fee + ED）。 / The balance of the fund account is insufficient (amount + fee + ED is required).
        InsufficientBalance,
        /// 提案未达到通过状态，不可执行。 / The proposal has not reached the status of approval and cannot be implemented.
        ProposalNotPassed,
        /// 链上转账操作失败。 / The on-chain transfer operation failed.
        TransferFailed,
        /// 安全基金提案未找到。 / The safety fund proposal has not been found.
        SafetyFundProposalNotFound,
        /// 安全基金余额不足。 / The balance of the safety fund is insufficient.
        SafetyFundInsufficientBalance,
        /// 安全基金提案未通过。 / The safety fund proposal was not approved.
        SafetyFundProposalNotPassed,
        /// 手续费划转提案未找到。 / The handling fee transfer proposal has not been found.
        SweepProposalNotFound,
        /// 手续费划转金额无效。 / The transfer amount of the handling fee is invalid.
        InvalidSweepAmount,
        /// 手续费账户余额不足（需保留最低余额）。 / The balance of the handling fee account is insufficient (the minimum balance needs to be kept).
        InsufficientFeeReserve,
        /// 手续费划转金额超过上限（可用余额的 80%）。 / The transfer amount of handling fee exceeds the upper limit (80% of the available balance).
        SweepAmountExceedsCap,
        /// 手续费划转提案未通过。 / The transfer proposal of the handling fee was not approved.
        SweepProposalNotPassed,
        /// 无法从 actor CID 唯一解析费用账户。 / Unable to parse the fee account from the actor CID.
        FeeAccountMissing,
        /// 费用账户无法支付金额手续费并保留 ED。 / Fee account can't pay the amount of handling fee and keep ED.
        InsufficientFeeBalance,
    }

    #[pallet::call]
    impl<T: Config> Pallet<T> {
        /// 发起多签资金账户转账提案。 / Launch a multi-sign fund account transfer proposal.
        #[pallet::call_index(0)]
        #[pallet::weight(Pallet::<T>::transfer_weight(&actor_cid_number))]
        pub fn propose_transfer(
            origin: OriginFor<T>,
            actor_cid_number: Option<CidNumber>,
            proposer_role_code: Option<RoleCode>,
            funding_account_id: T::AccountId,
            beneficiary_account_id: T::AccountId,
            amount: BalanceOf<T>,
            remark: BoundedVec<u8, T::MaxRemarkLen>,
        ) -> DispatchResult {
            let who = ensure_signed(origin)?;

            ensure!(amount > Zero::zero(), Error::<T>::ZeroAmount);
            let (institution_code, subject_cid_numbers) =
                Self::resolve_funding_authority(actor_cid_number.as_ref(), &funding_account_id)?;
            if actor_cid_number.is_none() {
                ensure!(proposer_role_code.is_none(), Error::<T>::UnauthorizedAdmin);
                ensure!(
                    <T as engingcore::Config>::InternalVoteProvider::is_personal_admin(
                        funding_account_id.clone(),
                        &who,
                    ),
                    Error::<T>::UnauthorizedAdmin
                );
            }
            ensure!(
                <T as Config>::InstitutionAsset::can_spend(
                    &funding_account_id,
                    InstitutionAssetAction::MultisigTransferExecute,
                ),
                Error::<T>::InstitutionSpendNotAllowed
            );

            // 转账金额必须 >= ED，防止收款地址不存在时创建失败 / The transfer amount must be >= ED to prevent the failure of creation when the receiving address does not exist.
            let ed = <T as Config>::Currency::minimum_balance();
            ensure!(amount >= ed, Error::<T>::AmountBelowExistentialDeposit);

            // 不允许自转账 / Self-transfer is not allowed.
            ensure!(
                beneficiary_account_id != funding_account_id,
                Error::<T>::SelfTransferNotAllowed
            );

            // 不允许转到受保护地址（质押地址） / It is not allowed to transfer to a protected address (pledge address)
            ensure!(
                !<T as Config>::ProtectedSourceChecker::is_protected(&beneficiary_account_id,),
                Error::<T>::BeneficiaryIsProtectedAddress
            );

            // 活跃提案数由 engingcore 在 create_internal_proposal 中统一检查 / The number of active proposals is checked by engingcore in create_internal_proposal.

            // 预检与执行一致：机构本金账户只承担本金，金额手续费由同 CID 费用账户承担； / The pre-inspection is consistent with the execution: the principal account of the institution only bears the principal, and the amount of handling fee is borne by the same CID fee account;
            // 个人多签没有机构费用账户，继续由个人资金账户承担本金和执行手续费。 / If there is no institutional fee account for individuals to sign more, the personal fund account will continue to bear the principal and execution handling fee.
            let amount_u128: u128 = amount.saturated_into();
            let mut fee_u128 = primitives::fee_policy::calculate_onchain_fee(amount_u128);
            if !remark.is_empty() {
                fee_u128 = fee_u128.saturating_add(primitives::fee_policy::FLAT_FEE);
            }
            let fee: BalanceOf<T> = fee_u128.saturated_into();
            let free = <T as Config>::Currency::free_balance(&funding_account_id);
            let principal_required = amount
                .checked_add(&ed)
                .ok_or(Error::<T>::InsufficientBalance)?;
            if let Some(cid_number) = actor_cid_number.as_ref() {
                ensure!(free >= principal_required, Error::<T>::InsufficientBalance);
                let fee_account = Self::resolve_fee_account(cid_number)?;
                let fee_required = fee
                    .checked_add(&ed)
                    .ok_or(Error::<T>::InsufficientFeeBalance)?;
                ensure!(
                    <T as Config>::Currency::free_balance(&fee_account) >= fee_required,
                    Error::<T>::InsufficientFeeBalance
                );
            } else {
                let required = principal_required
                    .checked_add(&fee)
                    .ok_or(Error::<T>::InsufficientBalance)?;
                ensure!(free >= required, Error::<T>::InsufficientBalance);
            }

            let action = TransferAction {
                actor_cid_number: actor_cid_number.clone(),
                funding_account_id: funding_account_id.clone(),
                beneficiary_account_id: beneficiary_account_id.clone(),
                amount,
                remark: remark.clone(),
                proposer_account_id: who.clone(),
            };
            let mut encoded = sp_runtime::Vec::from(crate::MODULE_TAG);
            encoded.extend_from_slice(&action.encode());
            // 创建提案时同步写入 owner/data/meta，禁止后续跨模块覆写业务数据。 / When creating a proposal, write owner/data/meta synchronously, and prohibit subsequent cross-module overwriting of business data.
            let proposal_id = if let Some(cid_number) = actor_cid_number.as_ref() {
                let role_code = proposer_role_code
                    .as_ref()
                    .ok_or(Error::<T>::UnauthorizedAdmin)?;
                let vote_plan = Self::build_institution_vote_plan(
                    &who,
                    cid_number.as_slice(),
                    role_code.as_slice(),
                    entitybase::business_action::ACTION_MULTISIG_TRANSFER,
                    &encoded,
                )?;
                <T as Config>::InternalVoteEngine::create_institution_proposal_with_data(
                    who.clone(),
                    institution_code,
                    cid_number.to_vec(),
                    Some(funding_account_id.clone()),
                    subject_cid_numbers,
                    vote_plan,
                    encoded,
                )?
            } else {
                <T as Config>::InternalVoteEngine::create_personal_proposal_with_data(
                    who.clone(),
                    funding_account_id.clone(),
                    crate::MODULE_TAG,
                    encoded,
                )?
            };

            // 从投票引擎回读 proposal.end 作为 expires_at,供 citizenapp 倒计时。 / Read proposal.end back from the voting engine as expires_at for citizenapp countdown.
            let expires_at = engingcore::Pallet::<T>::proposals(proposal_id)
                .map(|p| p.end)
                .ok_or(Error::<T>::ProposalActionNotFound)?;

            Self::deposit_event(Event::<T>::TransferProposed {
                proposal_id,
                institution_code,
                actor_cid_number,
                proposer_account_id: who,
                funding_account_id,
                beneficiary_account_id,
                amount,
                remark,
                expires_at,
            });
            Ok(())
        }

        /// 发起国家储委会安全基金转账提案（内部投票）。 / Launch the National Reserve Commission safety fund transfer proposal (internal voting).
        ///
        /// 从安全基金账户（`SAFETY_FUND_ACCOUNT`）向指定收款地址转账。 / Transfer money from the safety fund account (`SAFETY_FUND_ACCOUNT`) to the designated collection address.
        /// 仅国家储委会委员岗位有效任职人可发起。 / Only those who are active in the position of members of the National Reserve Committee can initiate it.
        #[pallet::call_index(1)]
        #[pallet::weight(<T as Config>::WeightInfo::propose_safety_fund_transfer())]
        pub fn propose_safety_fund_transfer(
            origin: OriginFor<T>,
            actor_cid_number: CidNumber,
            proposer_role_code: RoleCode,
            institution_account_id: T::AccountId,
            beneficiary_account_id: T::AccountId,
            amount: BalanceOf<T>,
            remark: BoundedVec<u8, T::MaxRemarkLen>,
        ) -> DispatchResult {
            let who = ensure_signed(origin)?;
            ensure!(amount > Zero::zero(), Error::<T>::ZeroAmount);

            // 安全基金业务永久绑定国家储委会及其委员岗位权限。 / The safety fund business is permanently bound to the authority of the National Reserve Committee and its members.
            ensure!(
                actor_cid_number == nrc_cid(),
                Error::<T>::InvalidInstitution
            );
            let expected_safety_fund = Self::decode_institution_account(&SAFETY_FUND_ACCOUNT)?;
            ensure!(
                institution_account_id == expected_safety_fund,
                Error::<T>::InvalidInstitution
            );
            // 验证安全基金账户余额 / Verify the safety fund account balance
            ensure!(
                <T as Config>::InstitutionAsset::can_spend(
                    &institution_account_id,
                    InstitutionAssetAction::NrcSafetyFundTransfer,
                ),
                Error::<T>::InstitutionSpendNotAllowed
            );

            // 安全基金只承担本金，NRC费用账户承担金额费及非空备注费。 / The safety fund only bears the principal, and the NRC fee account bears the amount fee and non-empty note fee.
            let amount_u128: u128 = amount.saturated_into();
            let mut fee_u128 = primitives::fee_policy::calculate_onchain_fee(amount_u128);
            if !remark.is_empty() {
                fee_u128 = fee_u128.saturating_add(primitives::fee_policy::FLAT_FEE);
            }
            let fee: BalanceOf<T> = fee_u128.saturated_into();
            let ed: BalanceOf<T> = <T as Config>::Currency::minimum_balance();
            let free = <T as Config>::Currency::free_balance(&institution_account_id);
            let required = amount
                .checked_add(&ed)
                .ok_or(Error::<T>::SafetyFundInsufficientBalance)?;
            ensure!(free >= required, Error::<T>::SafetyFundInsufficientBalance);
            let fee_account = Self::resolve_fee_account(&actor_cid_number)?;
            let fee_required = fee
                .checked_add(&ed)
                .ok_or(Error::<T>::InsufficientFeeBalance)?;
            ensure!(
                <T as Config>::Currency::free_balance(&fee_account) >= fee_required,
                Error::<T>::InsufficientFeeBalance
            );

            let proposal_data = sp_runtime::Vec::from(SAFETY_FUND_OWNER_DATA);
            let vote_plan = Self::build_institution_vote_plan(
                &who,
                actor_cid_number.as_slice(),
                proposer_role_code.as_slice(),
                entitybase::business_action::ACTION_SAFETY_FUND_TRANSFER,
                &proposal_data,
            )?;
            let proposal_id =
                <T as Config>::InternalVoteEngine::create_institution_proposal_with_data(
                    who.clone(),
                    NRC,
                    actor_cid_number.to_vec(),
                    Some(institution_account_id.clone()),
                    vec![actor_cid_number.to_vec()],
                    vote_plan,
                    proposal_data,
                )?;

            SafetyFundProposalActions::<T>::insert(
                proposal_id,
                SafetyFundAction {
                    actor_cid_number: actor_cid_number.clone(),
                    institution_account_id: institution_account_id.clone(),
                    beneficiary_account_id: beneficiary_account_id.clone(),
                    amount,
                    remark: remark.clone(),
                    proposer_account_id: who.clone(),
                },
            );

            // 从投票引擎回读 proposal.end 作为 expires_at。 / Read proposal.end from the voting engine as expires_at.
            let expires_at = engingcore::Pallet::<T>::proposals(proposal_id)
                .map(|p| p.end)
                .ok_or(Error::<T>::SafetyFundProposalNotFound)?;

            Self::deposit_event(Event::SafetyFundTransferProposed {
                proposal_id,
                actor_cid_number,
                proposer_account_id: who,
                institution_account_id,
                beneficiary_account_id,
                amount,
                remark,
                expires_at,
            });
            Ok(())
        }

        #[pallet::call_index(2)]
        #[pallet::weight(Pallet::<T>::sweep_weight(&actor_cid_number))]
        pub fn propose_sweep_to_main(
            origin: OriginFor<T>,
            actor_cid_number: CidNumber,
            proposer_role_code: RoleCode,
            institution_account_id: T::AccountId,
            amount: BalanceOf<T>,
        ) -> DispatchResult {
            let who = ensure_signed(origin)?;
            let amount_u128: u128 = amount.saturated_into();
            ensure!(amount_u128 > 0, Error::<T>::InvalidSweepAmount);

            // 动态判断治理机构码类型。 / Dynamically judge the type of governance agency code.
            let institution_code = Self::resolve_sweep_org(&actor_cid_number)?;
            let fee_account = Self::resolve_fee_account(&actor_cid_number)?;
            ensure!(
                institution_account_id == fee_account,
                Error::<T>::InvalidInstitution
            );
            let proposal_data = sp_runtime::Vec::from(SWEEP_OWNER_DATA);
            let vote_plan = Self::build_institution_vote_plan(
                &who,
                actor_cid_number.as_slice(),
                proposer_role_code.as_slice(),
                entitybase::business_action::ACTION_FEE_SWEEP_TO_MAIN,
                &proposal_data,
            )?;
            let proposal_id =
                <T as Config>::InternalVoteEngine::create_institution_proposal_with_data(
                    who.clone(),
                    institution_code,
                    actor_cid_number.to_vec(),
                    Some(institution_account_id.clone()),
                    vec![actor_cid_number.to_vec()],
                    vote_plan,
                    proposal_data,
                )?;

            SweepProposalActions::<T>::insert(
                proposal_id,
                SweepAction {
                    actor_cid_number: actor_cid_number.clone(),
                    institution_account_id: institution_account_id.clone(),
                    amount,
                    proposer_account_id: who.clone(),
                },
            );

            let main_account = Self::resolve_main_account(&actor_cid_number)?;
            let expires_at = engingcore::Pallet::<T>::proposals(proposal_id)
                .map(|p| p.end)
                .ok_or(Error::<T>::SweepProposalNotFound)?;

            Self::deposit_event(Event::SweepToMainProposed {
                proposal_id,
                actor_cid_number,
                proposer_account_id: who,
                institution_account_id,
                main_account,
                amount,
                expires_at,
            });
            Ok(())
        }

        // call_index 3/4/5 永久保留空位,不复用。 / call_index 3/4/5 Permanently leave blank and do not reuse.
    }

    impl<T: Config> Pallet<T> {
        /// 机构资金提案按实际冻结岗位和人员计入读取预算，不按机构类别遗漏快照成本。
        pub fn transfer_weight(cid: &Option<CidNumber>) -> frame_support::weights::Weight {
            let base = <T as Config>::WeightInfo::propose_transfer();
            cid.as_ref().map_or(base, |cid| Self::funds_weight(cid, entitybase::business_action::ACTION_MULTISIG_TRANSFER, base))
        }

        pub fn sweep_weight(cid: &CidNumber) -> frame_support::weights::Weight {
            Self::funds_weight(cid, entitybase::business_action::ACTION_FEE_SWEEP_TO_MAIN,
                <T as Config>::WeightInfo::propose_sweep_to_main())
        }

        fn funds_weight(cid: &CidNumber, action_code: u32, base: frame_support::weights::Weight) -> frame_support::weights::Weight {
            use engingcore::InstitutionRoleProvider as _;
            use entitybase::InstitutionRoleAuthorizationQuery as _;
            let action = entitybase::BusinessActionId { module_tag: crate::MODULE_TAG.to_vec(), action_code };
            let roles = T::InstitutionRoleAuthorization::role_subjects_with_permission(
                cid, &action, entitybase::RolePermissionOperation::Vote);
            let persons = roles.iter().fold(0u32, |n, role| n.saturating_add(
                T::InstitutionRoleProvider::active_persons_for_role(cid, &role.role_code).len() as u32));
            base.saturating_add(<T as Config>::WeightInfo::institution_snapshot(roles.len() as u32, persons))
        }

        fn decode_institution_account(raw: &[u8; 32]) -> Result<T::AccountId, Error<T>> {
            decode_raw_account::<T>(raw).ok_or(Error::<T>::InstitutionAccountDecodeFailed)
        }

        fn resolve_funding_authority(
            actor_cid_number: Option<&CidNumber>,
            funding_account_id: &T::AccountId,
        ) -> Result<(InstitutionCode, Vec<Vec<u8>>), Error<T>> {
            use entitybase::InstitutionMultisigQuery;
            use personal::traits::PersonalMultisigQuery;

            let Some(cid_number) = actor_cid_number else {
                ensure!(
                    <T as Config>::PersonalQuery::is_active(funding_account_id),
                    Error::<T>::InvalidInstitution
                );
                return Ok((PMUL, Vec::new()));
            };

            ensure!(
                <T as Config>::InstitutionQuery::account_exists(funding_account_id),
                Error::<T>::InvalidInstitution
            );
            let stored_cid = <T as Config>::InstitutionQuery::lookup_cid(funding_account_id)
                .ok_or(Error::<T>::InvalidInstitution)?;
            ensure!(
                stored_cid.as_slice() == cid_number.as_slice(),
                Error::<T>::InvalidInstitution
            );
            let cid_text = core::str::from_utf8(cid_number.as_slice())
                .map_err(|_| Error::<T>::InvalidInstitution)?;
            let institution_code =
                institution_code_from_cid_number(cid_text).ok_or(Error::<T>::InvalidInstitution)?;
            let stored_code = <T as Config>::InstitutionQuery::lookup_org(funding_account_id)
                .ok_or(Error::<T>::InvalidInstitution)?;
            ensure!(
                stored_code == institution_code,
                Error::<T>::InstitutionCodeMismatch
            );
            Ok((institution_code, vec![cid_number.to_vec()]))
        }

        fn build_institution_vote_plan(
            who: &T::AccountId,
            cid_number: &[u8],
            proposer_role_code: &[u8],
            action_code: u32,
            proposal_data: &[u8],
        ) -> Result<VotePlanOf<T::AccountId>, sp_runtime::DispatchError> {
            use entitybase::{InstitutionRoleAuthorizationQuery, RolePermissionOperation};

            let action_id = BusinessActionId {
                module_tag: crate::MODULE_TAG.to_vec(),
                action_code,
            };
            let proposer_account_id = entitybase::RoleSubject {
                cid_number: cid_number.to_vec(),
                role_code: proposer_role_code.to_vec(),
            };
            ensure!(
                T::InstitutionRoleAuthorization::is_authorized(
                    who,
                    &proposer_account_id,
                    &action_id,
                    RolePermissionOperation::Propose,
                ),
                Error::<T>::UnauthorizedAdmin
            );
            let ordinary = primitives::cid::number::parse_cid_number_parts_bytes(cid_number)
                .is_ok_and(|parts| {
                    entitybase::business_action::is_ordinary_institution(
                        parts.institution,
                        cid_number,
                    )
                });
            let voter_subjects = T::InstitutionRoleAuthorization::role_subjects_with_permission(
                cid_number,
                &action_id,
                RolePermissionOperation::Vote,
            )
            .into_iter()
            .filter(|role| {
                use engingcore::InstitutionRoleProvider as _;
                !ordinary
                    || !T::InstitutionRoleProvider::active_persons_for_role(
                        cid_number,
                        &role.role_code,
                    )
                    .is_empty()
            })
            .map(|role| {
                Ok(AuthorizationSubject::Institution(RoleSubject {
                    cid_number: CidNumber::try_from(role.cid_number)
                        .map_err(|_| engingcore::Error::<T>::InvalidVotePlan)?,
                    role_code: RoleCode::try_from(role.role_code)
                        .map_err(|_| engingcore::Error::<T>::InvalidVotePlan)?,
                }))
            })
            .collect::<Result<Vec<_>, sp_runtime::DispatchError>>()?;
            let owner: frame_support::BoundedVec<
                u8,
                frame_support::traits::ConstU32<{ entitybase::BUSINESS_MODULE_TAG_MAX_BYTES }>,
            > = crate::MODULE_TAG
                .to_vec()
                .try_into()
                .map_err(|_| engingcore::Error::<T>::InvalidVotePlan)?;
            VotePlanOf::<T::AccountId>::try_new(
                BusinessActionId {
                    module_tag: owner.clone(),
                    action_code,
                },
                owner,
                AuthorizationSubject::Institution(RoleSubject {
                    cid_number: CidNumber::try_from(cid_number.to_vec())
                        .map_err(|_| engingcore::Error::<T>::InvalidVotePlan)?,
                    role_code: RoleCode::try_from(proposer_role_code.to_vec())
                        .map_err(|_| engingcore::Error::<T>::InvalidVotePlan)?,
                }),
                voter_subjects,
                VotingEngineKind::Internal,
                sp_io::hashing::blake2_256(proposal_data),
            )
            .map_err(|_| engingcore::Error::<T>::InvalidVotePlan.into())
        }

        /// 复核内部投票提案与具体资金业务的完整绑定。 / Review the complete binding of the internal voting proposal with the specific capital business.
        ///
        /// 投票引擎只证明内部投票已经通过；资金模块仍须证明通过的是当前机构、 / The voting engine only proves that the internal vote has been passed; the fund module still needs to prove that the current institution has been passed,
        /// 当前账户和当前 CID 的本模块提案。自动执行与统一重试共用本校验。 / This module proposal of the current account and the current CID. Automatic execution and unified retry share the main test.
        fn ensure_internal_business_proposal(
            proposal_id: u128,
            institution_code: InstitutionCode,
            actor_cid_number: Option<&CidNumber>,
            funding_account_id: &T::AccountId,
            subject_cid_numbers: &[Vec<u8>],
        ) -> DispatchResult {
            let proposal = engingcore::Pallet::<T>::proposals(proposal_id)
                .ok_or(Error::<T>::ProposalActionNotFound)?;
            ensure!(
                engingcore::Pallet::<T>::is_callback_execution_scope(proposal_id)
                    && engingcore::Pallet::<T>::is_proposal_owner(proposal_id, crate::MODULE_TAG,)
                    && proposal.kind == PROPOSAL_KIND_INTERNAL
                    && proposal.stage == STAGE_INTERNAL
                    && proposal.status == STATUS_PASSED
                    && proposal.internal_code == Some(institution_code)
                    && proposal.actor_cid_number.as_ref() == actor_cid_number
                    && proposal.execution_account_id.as_ref() == Some(funding_account_id)
                    && proposal.subject_cid_numbers.len() == subject_cid_numbers.len()
                    && subject_cid_numbers.iter().all(|expected| {
                        proposal
                            .subject_cid_numbers
                            .iter()
                            .any(|actual| actual.as_slice() == expected.as_slice())
                    }),
                Error::<T>::ProposalNotPassed
            );
            Ok(())
        }

        /// 判断治理机构码类型用于 sweep 提案。 / Judging the code type of the governance agency is used for the sweep proposal.
        ///
        /// 所有真实登记机构均可将本机构费用划回主账户；不以机构码白名单代替账户归属。
        fn resolve_sweep_org(cid_number: &CidNumber) -> Result<InstitutionCode, Error<T>> {
            use entitybase::InstitutionMultisigQuery;
            let text = core::str::from_utf8(cid_number.as_slice())
                .map_err(|_| Error::<T>::InvalidInstitution)?;
            let code =
                institution_code_from_cid_number(text).ok_or(Error::<T>::InvalidInstitution)?;
            let fee = Self::resolve_fee_account(cid_number).map_err(|_| Error::<T>::FeeAccountMissing)?;
            let main = Self::resolve_main_account(cid_number).map_err(|_| Error::<T>::InvalidInstitution)?;
            ensure!(fee != main
                && <T as Config>::InstitutionQuery::account_belongs_to(cid_number, &fee)
                && <T as Config>::InstitutionQuery::account_belongs_to(cid_number, &main), Error::<T>::InvalidInstitution);
            Ok(code)
        }

        /// 解析治理机构手续费账户。 / Analyze the handling fee account of the governance institution.
        fn resolve_fee_account(cid_number: &CidNumber) -> Result<T::AccountId, DispatchError> {
            use entitybase::InstitutionMultisigQuery;
            T::InstitutionQuery::lookup_institution_account(
                cid_number.as_slice(),
                RESERVED_NAME_FEE,
            )
            .ok_or(Error::<T>::FeeAccountMissing.into())
        }

        /// 解析治理机构主账户。 / Analyze the main account of the governance institution.
        fn resolve_main_account(cid_number: &CidNumber) -> Result<T::AccountId, DispatchError> {
            use entitybase::InstitutionMultisigQuery;
            T::InstitutionQuery::lookup_institution_account(
                cid_number.as_slice(),
                RESERVED_NAME_MAIN,
            )
            .ok_or(Error::<T>::InvalidInstitution.into())
        }

        pub(crate) fn try_execute_sweep_from_callback(proposal_id: u128) -> DispatchResult {
            let action = SweepProposalActions::<T>::get(proposal_id)
                .ok_or(Error::<T>::SweepProposalNotFound)?;

            let institution_code = Self::resolve_sweep_org(&action.actor_cid_number)?;
            Self::ensure_internal_business_proposal(
                proposal_id,
                institution_code,
                Some(&action.actor_cid_number),
                &action.institution_account_id,
                &[action.actor_cid_number.to_vec()],
            )
            .map_err(|_| Error::<T>::SweepProposalNotPassed)?;

            let fee_account = Self::resolve_fee_account(&action.actor_cid_number)?;
            ensure!(
                fee_account == action.institution_account_id,
                Error::<T>::InvalidInstitution
            );
            let main_account = Self::resolve_main_account(&action.actor_cid_number)?;

            ensure!(
                <T as Config>::InstitutionAsset::can_spend(
                    &fee_account,
                    InstitutionAssetAction::OffchainFeeSweepExecute,
                ),
                Error::<T>::InstitutionSpendNotAllowed
            );

            // ── 计算手续费 ── / ── Calculate the handling fee ──
            let amount_u128: u128 = action.amount.saturated_into();
            let tx_fee_u128 = primitives::fee_policy::calculate_onchain_fee(amount_u128);
            let tx_fee: BalanceOf<T> = tx_fee_u128.saturated_into();

            let fee_balance_u128: u128 =
                <T as Config>::Currency::free_balance(&fee_account).saturated_into();
            // 费用账户只需在支出后保留链上 ED，不设置账户级预存金额。 / The fee account only needs to keep the ED on the chain after spending, and does not set the account-level pre-deposit amount.
            let reserve_u128: u128 = <T as Config>::Currency::minimum_balance().saturated_into();

            // ── 余额检查：amount + tx_fee + reserve ── / ── Balance check: amount + tx_fee + reserve ──
            let total_deduct_u128 = amount_u128.saturating_add(tx_fee_u128);
            ensure!(
                fee_balance_u128 >= total_deduct_u128
                    && fee_balance_u128.saturating_sub(total_deduct_u128) >= reserve_u128,
                Error::<T>::InsufficientFeeReserve
            );
            // ── cap 检查：划转金额不超过可用余额的 80%（可用 = 余额 - reserve） ── / ── cap check: the transfer amount does not exceed 80% of the available balance (available = balance - reserve) ──
            let available_u128 = fee_balance_u128.saturating_sub(reserve_u128);
            let cap_u128 = available_u128
                .saturating_mul(FEE_SWEEP_MAX_PERCENT)
                .saturating_div(100);
            ensure!(amount_u128 <= cap_u128, Error::<T>::SweepAmountExceedsCap);

            // 费用账户同时承担归集本金和金额手续费，两项必须在同一事务中完成。 / Fee account bears the collection of principal and amount handling fee at the same time, and both must be completed in the same transaction.
            let execution: Result<(), DispatchError> =
                frame_support::storage::with_transaction(|| {
                    if <T as Config>::OnchainFeeCharger::charge(&fee_account, action.amount, false)
                        .is_err()
                    {
                        return frame_support::storage::TransactionOutcome::Rollback(Err(
                            Error::<T>::InsufficientFeeReserve.into(),
                        ));
                    }
                    match <T as Config>::Currency::transfer(
                        &fee_account,
                        &main_account,
                        action.amount,
                        frame_support::traits::ExistenceRequirement::KeepAlive,
                    ) {
                        Ok(()) => frame_support::storage::TransactionOutcome::Commit(Ok(())),
                        Err(error) => {
                            frame_support::storage::TransactionOutcome::Rollback(Err(error))
                        }
                    }
                });
            execution?;

            let reserve_left = <T as Config>::Currency::free_balance(&fee_account);

            Self::deposit_event(Event::SweepToMainExecuted {
                proposal_id,
                actor_cid_number: action.actor_cid_number,
                institution_account_id: action.institution_account_id,
                amount: action.amount,
                fee: tx_fee,
                reserve_left,
            });
            Ok(())
        }

        pub(crate) fn try_execute_safety_fund_from_callback(proposal_id: u128) -> DispatchResult {
            let action = SafetyFundProposalActions::<T>::get(proposal_id)
                .ok_or(Error::<T>::SafetyFundProposalNotFound)?;

            Self::ensure_internal_business_proposal(
                proposal_id,
                NRC,
                Some(&action.actor_cid_number),
                &action.institution_account_id,
                &[action.actor_cid_number.to_vec()],
            )
            .map_err(|_| Error::<T>::SafetyFundProposalNotPassed)?;

            let safety_fund_account = T::AccountId::decode(&mut &SAFETY_FUND_ACCOUNT[..])
                .map_err(|_| Error::<T>::InstitutionAccountDecodeFailed)?;
            ensure!(
                action.actor_cid_number == nrc_cid()
                    && action.institution_account_id == safety_fund_account,
                Error::<T>::InvalidInstitution
            );

            ensure!(
                <T as Config>::InstitutionAsset::can_spend(
                    &safety_fund_account,
                    InstitutionAssetAction::NrcSafetyFundTransfer,
                ),
                Error::<T>::InstitutionSpendNotAllowed
            );

            // ── 计算手续费 ── / ── Calculate the handling fee ──
            let amount_u128: u128 = action.amount.saturated_into();
            let mut fee_u128 = primitives::fee_policy::calculate_onchain_fee(amount_u128);
            if !action.remark.is_empty() {
                fee_u128 = fee_u128.saturating_add(primitives::fee_policy::FLAT_FEE);
            }
            let fee: BalanceOf<T> = fee_u128.saturated_into();
            // ── 分账户余额检查：安全基金 amount + ED，费用账户 fee + ED ── / ── Sub-account balance check: safety fund amount + ED, fee account fee + ED ──
            let free = <T as Config>::Currency::free_balance(&safety_fund_account);
            let ed = <T as Config>::Currency::minimum_balance();
            let required = action
                .amount
                .checked_add(&ed)
                .ok_or(Error::<T>::SafetyFundInsufficientBalance)?;
            ensure!(free >= required, Error::<T>::SafetyFundInsufficientBalance);
            let fee_account = Self::resolve_fee_account(&action.actor_cid_number)?;
            let fee_required = fee
                .checked_add(&ed)
                .ok_or(Error::<T>::InsufficientFeeBalance)?;
            ensure!(
                <T as Config>::Currency::free_balance(&fee_account) >= fee_required,
                Error::<T>::InsufficientFeeBalance
            );

            let execution: Result<(), DispatchError> =
                frame_support::storage::with_transaction(|| {
                    if <T as Config>::OnchainFeeCharger::charge(&fee_account, action.amount, !action.remark.is_empty())
                        .is_err()
                    {
                        return frame_support::storage::TransactionOutcome::Rollback(Err(
                            Error::<T>::InsufficientFeeBalance.into(),
                        ));
                    }
                    match <T as Config>::Currency::transfer(
                        &safety_fund_account,
                        &action.beneficiary_account_id,
                        action.amount,
                        frame_support::traits::ExistenceRequirement::KeepAlive,
                    ) {
                        Ok(()) => frame_support::storage::TransactionOutcome::Commit(Ok(())),
                        Err(_) => frame_support::storage::TransactionOutcome::Rollback(Err(
                            Error::<T>::SafetyFundInsufficientBalance.into(),
                        )),
                    }
                });
            execution?;

            Self::deposit_event(Event::SafetyFundTransferExecuted {
                proposal_id,
                fee_payer: fee_account,
                beneficiary_account_id: action.beneficiary_account_id,
                amount: action.amount,
                fee,
            });

            Ok(())
        }

        pub(crate) fn try_execute_transfer_from_callback(proposal_id: u128) -> DispatchResult {
            let raw = engingcore::Pallet::<T>::get_proposal_data(proposal_id)
                .ok_or(Error::<T>::ProposalActionNotFound)?;
            let tag = crate::MODULE_TAG;
            ensure!(
                raw.len() >= tag.len() && &raw[..tag.len()] == tag,
                Error::<T>::ProposalActionNotFound
            );
            let action = TransferAction::<T::AccountId, BalanceOf<T>, T::MaxRemarkLen>::decode(
                &mut &raw[tag.len()..],
            )
            .map_err(|_| Error::<T>::ProposalActionNotFound)?;
            let (institution_code, subject_cid_numbers) = Self::resolve_funding_authority(
                action.actor_cid_number.as_ref(),
                &action.funding_account_id,
            )?;
            Self::ensure_internal_business_proposal(
                proposal_id,
                institution_code,
                action.actor_cid_number.as_ref(),
                &action.funding_account_id,
                &subject_cid_numbers,
            )?;
            ensure!(
                <T as Config>::InstitutionAsset::can_spend(
                    &action.funding_account_id,
                    InstitutionAssetAction::MultisigTransferExecute,
                ),
                Error::<T>::InstitutionSpendNotAllowed
            );
            ensure!(action.amount > Zero::zero(), Error::<T>::ZeroAmount);
            let ed = <T as Config>::Currency::minimum_balance();
            ensure!(
                action.amount >= ed,
                Error::<T>::AmountBelowExistentialDeposit
            );
            ensure!(
                action.beneficiary_account_id != action.funding_account_id,
                Error::<T>::SelfTransferNotAllowed
            );
            ensure!(
                !<T as Config>::ProtectedSourceChecker::is_protected(
                    &action.beneficiary_account_id
                ),
                Error::<T>::BeneficiaryIsProtectedAddress
            );

            // 基础费复用唯一公式，非空备注另加FLAT_FEE，预检与实际收费一致。 / The basic fee reuses the only formula, and FLAT_FEE is added to the non-empty notes. The pre-inspection is consistent with the actual charge.
            let amount_u128: u128 = action.amount.saturated_into();
            let mut fee_u128 = primitives::fee_policy::calculate_onchain_fee(amount_u128);
            if !action.remark.is_empty() {
                fee_u128 = fee_u128.saturating_add(primitives::fee_policy::FLAT_FEE);
            }
            let fee: BalanceOf<T> = fee_u128.saturated_into();
            let free = <T as Config>::Currency::free_balance(&action.funding_account_id);
            let principal_required = action
                .amount
                .checked_add(&ed)
                .ok_or(Error::<T>::InsufficientBalance)?;
            let fee_payer = if let Some(cid_number) = action.actor_cid_number.as_ref() {
                ensure!(free >= principal_required, Error::<T>::InsufficientBalance);
                let fee_account = Self::resolve_fee_account(cid_number)?;
                let fee_required = fee
                    .checked_add(&ed)
                    .ok_or(Error::<T>::InsufficientFeeBalance)?;
                ensure!(
                    <T as Config>::Currency::free_balance(&fee_account) >= fee_required,
                    Error::<T>::InsufficientFeeBalance
                );
                fee_account
            } else {
                let required = principal_required
                    .checked_add(&fee)
                    .ok_or(Error::<T>::InsufficientBalance)?;
                ensure!(free >= required, Error::<T>::InsufficientBalance);
                action.funding_account_id.clone()
            };

            // 机构路径从费用账户扣费、从 funding_account_id 转本金；个人路径两者相同。 / The institutional path deducts fees from the fee account and transfers the principal from funding_account_id; the personal path is the same.
            // 任一失败时手续费事件、分账和本金转账全部回滚。 / In the event of any failure, the handling fee event, split account and principal transfer will all be rolled back.
            let exec_result = frame_support::storage::with_transaction(|| {
                if <T as Config>::OnchainFeeCharger::charge(&fee_payer, action.amount, !action.remark.is_empty()).is_err() {
                    return frame_support::storage::TransactionOutcome::Rollback(Err(
                        Error::<T>::InsufficientFeeBalance.into(),
                    ));
                }
                match <T as Config>::Currency::transfer(
                    &action.funding_account_id,
                    &action.beneficiary_account_id,
                    action.amount,
                    ExistenceRequirement::KeepAlive,
                ) {
                    Ok(()) => frame_support::storage::TransactionOutcome::Commit(Ok(())),
                    Err(e) => frame_support::storage::TransactionOutcome::Rollback(Err(e)),
                }
            });
            exec_result?;

            Self::deposit_event(Event::<T>::TransferExecuted {
                proposal_id,
                funding_account_id: action.funding_account_id,
                fee_payer,
                beneficiary_account_id: action.beneficiary_account_id,
                amount: action.amount,
                fee,
            });
            Ok(())
        }
    }
}

// ──── 投票终态回调:把已通过的 3 组业务提案(转账/安全基金/手续费划转)落地到链上 ──── / ──── Voting final callback: land 3 groups of approved business proposals (transfer/safety fund/handling fee transfer) to the chain ────
//
// 统一状态机整改后业务模块不再持有独立 vote/finalize call,提案通过(或否决) / After the unified status machine is rectified, the business module will no longer hold an independent vote/finalize call, and the proposal will be approved (or vetoed)
// 由投票引擎通过 [`engingcore::InternalVoteResultCallback`] 广播回来。 / Broadcast back by the voting engine through [`engingcore::InternalVoteResultCallback`].
// 本 Executor 按 `MODULE_TAG` 前缀 + 独立存储键认领对应业务: / This Executor claims the corresponding business by pressing the prefix `MODULE_TAG` + independent storage key:
// - `MODULE_TAG` 前缀 `multisig` → transfer / - `MODULE_TAG` prefix `multisig` → transfer
// - `SafetyFundProposalActions[id]` 存在 → safety_fund / - `SafetyFundProposalActions[id]` existence → safety_fund
// - `SweepProposalActions[id]` 存在 → sweep / - `SweepProposalActions[id]` exists → sweep
//
// 失败语义:执行失败发 ExecutionFailed 事件,提案保留 PASSED 状态,快照管理员 / Failure semantics: ExecutionFailed event is issued when the execution fails, the proposal keeps the PASSED status, snapshot administrator
// 可通过 VotingEngine::retry_passed_proposal 手动重试,实际权限由 engingcore 统一校验。 / You can manually retry through VotingEngine::retry_passed_proposal, and the actual permission is verified by engingcore.
pub struct InternalVoteExecutor<T>(core::marker::PhantomData<T>);

impl<T: pallet::Config> InternalVoteResultCallback for InternalVoteExecutor<T> {
    fn on_internal_vote_finalized(
        proposal_id: u128,
        approved: bool,
    ) -> Result<ProposalExecutionOutcome, sp_runtime::DispatchError> {
        let is_safety_fund = SafetyFundProposalActions::<T>::contains_key(proposal_id);
        let is_sweep = SweepProposalActions::<T>::contains_key(proposal_id);
        let is_transfer = !is_safety_fund
            && !is_sweep
            && engingcore::Pallet::<T>::get_proposal_data(proposal_id)
                .map(|raw| raw.starts_with(crate::MODULE_TAG))
                .unwrap_or(false);

        if !is_transfer && !is_safety_fund && !is_sweep {
            return Ok(ProposalExecutionOutcome::Ignored); // 非本模块提案 / Proposals not for this module
        }

        if approved {
            let exec_result = if is_transfer {
                pallet::Pallet::<T>::try_execute_transfer_from_callback(proposal_id)
            } else if is_safety_fund {
                pallet::Pallet::<T>::try_execute_safety_fund_from_callback(proposal_id)
            } else {
                pallet::Pallet::<T>::try_execute_sweep_from_callback(proposal_id)
            };
            if let Err(_e) = exec_result {
                // 执行失败:发事件,提案保留 PASSED,供 VotingEngine 统一重试入口处理。 / Execution failure: the event is issued, and the proposal is kept PASSED for VotingEngine to retry the entrance to process.
                if is_transfer {
                    if let Some(raw) = engingcore::Pallet::<T>::get_proposal_data(proposal_id) {
                        if raw.len() >= crate::MODULE_TAG.len()
                            && raw.starts_with(crate::MODULE_TAG)
                        {
                            if let Ok(action) = TransferAction::<
                                T::AccountId,
                                BalanceOf<T>,
                                T::MaxRemarkLen,
                            >::decode(
                                &mut &raw[crate::MODULE_TAG.len()..]
                            ) {
                                pallet::Pallet::<T>::deposit_event(
                                    pallet::Event::<T>::TransferExecutionFailed {
                                        proposal_id,
                                        funding_account_id: action.funding_account_id,
                                    },
                                );
                            }
                        }
                    }
                } else if is_safety_fund {
                    pallet::Pallet::<T>::deposit_event(
                        pallet::Event::<T>::SafetyFundExecutionFailed { proposal_id },
                    );
                } else if is_sweep {
                    pallet::Pallet::<T>::deposit_event(pallet::Event::<T>::SweepExecutionFailed {
                        proposal_id,
                    });
                }
                return Ok(ProposalExecutionOutcome::RetryableFailed);
            }
            return Ok(ProposalExecutionOutcome::Executed);
        } else {
            // 否决:清理独立存储,避免僵尸数据。 / Veto: Clean up independent storage and avoid zombie data.
            SafetyFundProposalActions::<T>::remove(proposal_id);
            SweepProposalActions::<T>::remove(proposal_id);
        }
        Ok(ProposalExecutionOutcome::Executed)
    }

    fn execution_weight() -> frame_support::weights::Weight {
        use crate::weights::WeightInfo;
        <T as crate::pallet::Config>::WeightInfo::propose_transfer()
            .max(<T as crate::pallet::Config>::WeightInfo::propose_safety_fund_transfer())
            .max(<T as crate::pallet::Config>::WeightInfo::propose_sweep_to_main())
    }

    fn terminal_weight() -> frame_support::weights::Weight {
        use crate::weights::WeightInfo;
        <T as crate::pallet::Config>::WeightInfo::terminal_callback()
    }

    fn on_execution_failed_terminal(proposal_id: u128) -> DispatchResult {
        // 普通转账仅依赖 ProposalData；安全基金和 sweep 还有独立动作存储，需要终态清理。 / Ordinary transfers only rely on ProposalData; safety fund and sweep and independent action storage, which requires final state cleaning.
        SafetyFundProposalActions::<T>::remove(proposal_id);
        SweepProposalActions::<T>::remove(proposal_id);
        Ok(())
    }
}

#[cfg(test)]
#[path = "../tests/mod.rs"]
mod tests;
