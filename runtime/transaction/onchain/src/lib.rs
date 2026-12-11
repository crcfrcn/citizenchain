//! 执行带备注的原生转账，定义各调用费用的付款和分配路由。 / Perform native transfer with notes to define the payment and allocation routing of each call fee.

#![cfg_attr(not(feature = "std"), no_std)]

#[cfg(feature = "runtime-benchmarks")]
#[path = "../tests/benchmarks.rs"]
mod benchmarks;
pub mod weights;

use frame_support::traits::{
    fungible::Inspect,
    tokens::{
        fungible::{Balanced, Credit},
        Fortitude, Imbalance, Precision, Preservation,
    },
    Currency, FindAuthor, IsSubType, OnUnbalanced,
};
use frame_support::unsigned::TransactionValidityError;
use pallet_transaction_payment::{Config as TxPaymentConfig, OnChargeTransaction, TxCreditHold};
use sp_runtime::{
    traits::{DispatchInfoOf, PostDispatchInfoOf, SaturatedConversion, Zero},
    transaction_validity::InvalidTransaction,
};
use sp_std::{marker::PhantomData, prelude::*};

/// 链上资金交易 pallet：承载普通转账备注调用和统一手续费审计事件。 / On-chain fund transaction pallet: carries ordinary transfer note calls and unified handling fee audit events.
#[frame_support::pallet]
pub mod pallet {
    use crate::weights::WeightInfo;
    use codec::{Decode, DecodeWithMemTracking, Encode, MaxEncodedLen};
    use frame_support::{
        pallet_prelude::*,
        traits::{Currency, ExistenceRequirement, Get},
    };
    use frame_system::pallet_prelude::*;
    use scale_info::TypeInfo;
    use sp_runtime::{traits::Zero, Debug, Perbill};

    #[pallet::pallet]
    pub struct Pallet<T>(_);

    #[pallet::config]
    pub trait Config: frame_system::Config<RuntimeEvent: From<Event<Self>>> {
        /// 普通链上转账使用的余额系统。 / The balance system used for ordinary on-chain transfer.
        type Currency: Currency<Self::AccountId>;
        /// 本调用完整执行成本，由所属基准测量。 / The complete execution cost of this call is measured by the affiliated benchmark.
        type WeightInfo: crate::weights::WeightInfo;
        /// 与本金处于同一事务的既有执行期收费器。 / The existing execution period collector in the same transaction as the principal.
        type FeeCharger: primitives::fee_policy::OnchainFeeCharger<Self::AccountId, BalanceOf<Self>>;
        #[pallet::constant]
        type TransferFeeTiming: Get<primitives::fee_policy::FeeTiming>;

        /// 普通转账备注最大 UTF-8 字节数。 / The maximum number of UTF-8 bytes in ordinary transfer notes.
        #[pallet::constant]
        type MaxTransferRemarkLen: Get<u32>;

        // ── 以下三项把链上收费参数下发到 metadata,供客户端预估费用 ── / ── The following three items send the on-chain charging parameters to metadata for the client to estimate the cost ──
        //
        // 费率真源恒为 `primitives::fee_policy`,runtime 绑定时**只做转发**,本 pallet / The real source of the rate is always `primitives::fee_policy`, runtime binding **only forwarding**, this pallet
        // 与任何客户端都不得另立交易费常量(全仓交易费常量只有区块链常量库一处)。 / No transaction fee constant shall be established with any client (there is only one blockchain constant library for the whole warehouse transaction fee constant).
        // 客户端据此预估基础费，普通转账非空备注另加 FLAT_FEE，不再复刻数字。 / The client estimates the basic fee according to this, and FLAT_FEE is added to the non-empty notes of ordinary transfers, and the numbers will not be reproduced.
        /// 链上交易单笔最低费(分)。 / The minimum fee (points) for a single on-chain transaction.
        #[pallet::constant]
        type OnchainMinFee: Get<u128>;

        /// 链上交易费率,按交易金额计费。 / The on-chain transaction rate is charged according to the transaction amount.
        #[pallet::constant]
        type OnchainFeeRate: Get<Perbill>;

        /// 投票定额费及普通、多签转账非空备注附加费，单位为分。 / Voting quota fee and ordinary and multi-signature transfer non-empty note surcharge, the unit is points.
        #[pallet::constant]
        #[allow(non_camel_case_types)]
        type FLAT_FEE: Get<u128>;
    }

    /// 普通转账金额类型。 / Type of ordinary transfer amount.
    pub type BalanceOf<T> =
        <<T as Config>::Currency as Currency<<T as frame_system::Config>::AccountId>>::Balance;

    /// 普通转账备注，编码为 SCALE BoundedVec<u8>。 / Ordinary transfer notes, coded as SCALE BoundedVec<u8>.
    pub type TransferRemarkOf<T> = BoundedVec<u8, <T as Config>::MaxTransferRemarkLen>;

    /// 手续费份额销毁原因，供链上事件审计和运维聚合。 / The reason for the destruction of the handling fee share is for on-chain event audit and operation and maintenance aggregation.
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
    pub enum BurnReason {
        /// 当前区块作者无法从共识 digest 中识别。 / The author of the current block cannot be identified from the consensus digest.
        AuthorMissing,
        /// 区块作者尚未绑定全节点手续费奖励账户。 / The block author has not bound the full node fee reward account.
        RewardAccountUnbound,
        /// 全节点奖励账户入账失败，剩余 credit 被销毁。 / The full node reward account failed to be credited, and the remaining credit was destroyed.
        FullnodeResolveFailed,
        /// 国家储委会公民付账户未配置。 / The Citizen Pay account of the National Reserve Commission has not been configured.
        NrcMissing,
        /// 国家储委会公民付账户入账失败，剩余 credit 被销毁。 / The Citizen Pay account of the National Reserve Committee failed to enter the account, and the remaining credit was destroyed.
        NrcResolveFailed,
        /// 安全基金账户入账失败，剩余 credit 被销毁。 / The safety fund account failed to be credited, and the remaining credit was destroyed.
        SafetyFundResolveFailed,
    }

    #[pallet::event]
    #[pallet::generate_deposit(pub(crate) fn deposit_event)]
    pub enum Event<T: Config> {
        /// 交易手续费已收取。 / The transaction fee has been collected.
        /// `tip` 在协议层永久为零，因此 `fee` 就是本笔完整链上交易费或投票费。 / `tip` is permanently zero at the agreement layer, so `fee` is the transaction fee or voting fee on this complete chain.
        FeePaid { account_id: T::AccountId, fee: u128 },
        /// 手续费分账份额因无法安全入账而被销毁。 / The split share of the handling fee was destroyed because it could not be safely entered into the account.
        FeeShareBurnt { reason: BurnReason, amount: u128 },
        /// 普通链上转账已执行，备注随交易事件绑定。 / The ordinary on-chain transfer has been executed, and the note is bound with the transaction event.
        TransferWithRemark {
            from_account_id: T::AccountId,
            beneficiary_account_id: T::AccountId,
            amount: BalanceOf<T>,
            remark: TransferRemarkOf<T>,
        },
    }

    #[pallet::error]
    pub enum Error<T> {
        /// 转账金额不能为零。 / The transfer amount cannot be zero.
        ZeroAmount,
        /// 不能向自己转账。 / You can't transfer money to yourself.
        SelfTransferNotAllowed,
        /// 余额模块拒绝转账。 / The balance module refuses to transfer money.
        TransferFailed,
    }

    #[pallet::call]
    impl<T: Config> Pallet<T> {
        /// 普通转账并把备注绑定到同一笔链上交易事件。 / Ordinary transfer and bind the notes to the same chain transaction event.
        #[pallet::call_index(0)]
        #[pallet::weight(<T as Config>::WeightInfo::transfer_with_remark())]
        pub fn transfer_with_remark(
            origin: OriginFor<T>,
            beneficiary_account_id: T::AccountId,
            amount: BalanceOf<T>,
            remark: TransferRemarkOf<T>,
        ) -> DispatchResult {
            let from = ensure_signed(origin)?;
            ensure!(!amount.is_zero(), Error::<T>::ZeroAmount);
            ensure!(
                from != beneficiary_account_id,
                Error::<T>::SelfTransferNotAllowed
            );

            // FRAME自动事务层保证本金、手续费、分账和事件一起成功或回滚。 / The FRAME automatic transaction layer guarantees the success or rollback of principal, handling fee, split account and event together.
            <T::FeeCharger as primitives::fee_policy::OnchainFeeCharger<T::AccountId, BalanceOf<T>>>::charge(
                &from, amount, !remark.is_empty(),
            )?;

            T::Currency::transfer(
                &from,
                &beneficiary_account_id,
                amount,
                ExistenceRequirement::KeepAlive,
            )
            .map_err(|_| Error::<T>::TransferFailed)?;

            Self::deposit_event(Event::TransferWithRemark {
                from_account_id: from,
                beneficiary_account_id,
                amount,
                remark,
            });
            Ok(())
        }
    }
}

const EXPECTED_FEE_PERCENT_TOTAL: u32 = 100;

const _: () = {
    let total_percent = primitives::fee_policy::ONCHAIN_FEE_FULLNODE_PERCENT
        .saturating_add(primitives::fee_policy::ONCHAIN_FEE_NRC_PERCENT)
        .saturating_add(primitives::fee_policy::ONCHAIN_FEE_SAFETY_FUND_PERCENT);
    assert!(
        total_percent == EXPECTED_FEE_PERCENT_TOTAL,
        "fee distribution percents must sum to 100"
    );
    assert!(
        primitives::fee_policy::ONCHAIN_MIN_FEE > 0,
        "ONCHAIN_MIN_FEE must be positive"
    );
    assert!(
        primitives::fee_policy::ONCHAIN_FEE_RATE.deconstruct() > 0,
        "ONCHAIN_FEE_RATE must be non-zero"
    );
};

/// 链上交易手续费分配器（统一入口）： / On-chain transaction fee allocator (unified entrance):
/// - 全节点（绑定账户）分成：`ONCHAIN_FEE_FULLNODE_PERCENT`（80%） / - Full node (binding account) share: `ONCHAIN_FEE_FULLNODE_PERCENT` (80%)
/// - 国家储委会公民付账户分成：`ONCHAIN_FEE_NRC_PERCENT`（10%） / - The Citizen Pay account of the National Reserve Committee is divided into: `ONCHAIN_FEE_NRC_PERCENT` (10%)
/// - 安全基金账户分成：`ONCHAIN_FEE_SAFETY_FUND_PERCENT`（10%） / - safety fund account share: `ONCHAIN_FEE_SAFETY_FUND_PERCENT` (10%)
pub struct OnchainFeeRouter<T, Currency, AuthorFinder, NrcProvider, SafetyFundProvider>(
    PhantomData<(T, Currency, AuthorFinder, NrcProvider, SafetyFundProvider)>,
);

/// Runtime 唯一路由入口。 / Runtime is the only route entrance.
///
/// 五类协议及确切付款账户只使用 `primitives::fee_policy::FeeRoute`；本 trait / Five types of agreements and exact payment accounts only use `primitives::fee_policy::FeeRoute`; this trait
/// 只让具体 runtime 把 `RuntimeCall` 映射到该唯一类型，不再拆分分类器和付款提取器。 / Only let the specific runtime map `RuntimeCall` to the unique type, and no longer split the classifier and payment extractor.
pub trait CallFeeRoute<AccountId, Call, Balance> {
    fn fee_route(
        who: &AccountId,
        call: &Call,
    ) -> primitives::fee_policy::FeeRoute<AccountId, Balance>;
}

/// 统一抽象：由 Runtime 注入国家储委会收款账户来源。 / Unified abstraction: Runtime is injected into the source of the collection account of the National Reserve Board.
pub trait NrcAccountProvider<AccountId> {
    /// 提供国家储委会收款账户。 / Provide the collection account of the National Reserve Committee.
    /// 返回 None 时，NRC 份额按安全退化策略直接销毁。 / When Returning To None, The NRC Share Is Directly Destroyed According To The Security Degradation Strategy.
    fn nrc_account() -> Option<AccountId>;
}

impl<AccountId> NrcAccountProvider<AccountId> for () {
    fn nrc_account() -> Option<AccountId> {
        None
    }
}

/// 统一抽象：由 Runtime 注入安全基金收款账户来源。 / Unified abstraction: inject the source of the safety fund collection account by Runtime.
pub trait SafetyFundAccountProvider<AccountId> {
    /// 提供安全基金账户。 / Provide a safety fund account.
    /// 安全基金账户属于制度常量，使用 provider 可避免在分账热路径反复 decode。 / The safety fund account is a system constant, and using provider can avoid repeated decode in the split-account hot path.
    fn safety_fund_account() -> AccountId;
}

/// 统一手续费收取适配器： / Unified handling fee collection adapter:
/// - 实际投票固定收取 `FLAT_FEE`，普通链上转账非空备注额外收取一次同额费用 / - The actual vote is fixedly charged `FLAT_FEE`, and the non-empty note of ordinary on-chain transfer will be charged an additional fee of the same amount.
/// - 机构操作按 actor CID 的唯一公民付账户收取最低链上交易费 / - Institutional operation charges the minimum on-chain transaction fee according to the unique Citizen Pay account of actor CID
/// - 链上资金交易按 `ONCHAIN_FEE_RATE` 和 `ONCHAIN_MIN_FEE` 计算 / - ON-CHAIN FUND TRANSACTIONS ARE CALCULATED ACCORDING TO `ONCHAIN_FEE_RATE` AND `ONCHAIN_MIN_FEE`
/// - 链下清算手续费由清算模块执行，不重复进入链上手续费分账 / - The off-chain liquidation handling fee is executed by the clearing module, and the on-chain handling fee is not repeated.
/// - 免费调用不扣基础费 / - No basic fee will be deducted for free calls
pub struct OnchainChargeAdapter<Currency, Router, FeeRouteProvider>(
    PhantomData<(Currency, Router, FeeRouteProvider)>,
);

/// 业务回调执行期链上交易费收取器。 / Business callback on-chain transaction fee collector during the execution period.
///
/// 外层 extrinsic 继续由 `OnchainChargeAdapter` 消费 `FeeRoute`；投票通过后的 / The outer layer extrinsic continues to consume `FeeRoute` by `OnchainChargeAdapter`; after the vote is passed
/// 资金执行没有新的外层签名交易，因此由业务模块把已经核验的确切付款账户和 / There is no new external signature transaction for fund execution, so the business module will verify the exact payment account and
/// 金额及备注是否非空交给本执行器。多签转账非空备注加收一次 FLAT_FEE； / Whether the amount and notes are not empty and handed over to this actuator. Multi-sign transfer non-empty note will be charged FLAT_FEE once;
/// 与外层共用同一分账和同一 FeePaid 事件，执行失败由原业务事务回滚。 / Share the same sub-account and the same FeePaid event with the outer layer, and the execution failure will be rolled back from the original business transaction.
pub struct OnchainExecutionFeeCharger<T, C, Router>(PhantomData<(T, C, Router)>);

impl<T, C, Router>
    primitives::fee_policy::OnchainFeeCharger<T::AccountId, <C as Currency<T::AccountId>>::Balance>
    for OnchainExecutionFeeCharger<T, C, Router>
where
    T: pallet::Config,
    C: Currency<T::AccountId>,
    Router: OnUnbalanced<<C as Currency<T::AccountId>>::NegativeImbalance>,
    <C as Currency<T::AccountId>>::Balance: SaturatedConversion + Copy + Zero,
{
    fn charge(
        payer_account_id: &T::AccountId,
        transaction_amount: <C as Currency<T::AccountId>>::Balance,
        has_remark: bool,
    ) -> Result<<C as Currency<T::AccountId>>::Balance, sp_runtime::DispatchError> {
        let fee_u128 = primitives::fee_policy::calculate_transfer_fee(
            transaction_amount.saturated_into::<u128>(), has_remark,
        );
        let fee = fee_u128.saturated_into();
        Self::charge_exact(payer_account_id, fee)
    }
}

impl<T, C, Router> OnchainExecutionFeeCharger<T, C, Router>
where
    T: pallet::Config,
    C: Currency<T::AccountId>,
    Router: OnUnbalanced<<C as Currency<T::AccountId>>::NegativeImbalance>,
    <C as Currency<T::AccountId>>::Balance: SaturatedConversion + Copy + Zero,
{
    /// 执行已报价的本链费用，复用同一扣款、分账和 FeePaid 事件。 / Execute the quoted chain fee and reuse the same deduction, split account and FeePaid event.
    pub fn charge_exact(
        payer_account_id: &T::AccountId,
        fee: <C as Currency<T::AccountId>>::Balance,
    ) -> Result<<C as Currency<T::AccountId>>::Balance, sp_runtime::DispatchError> {
        let fee_u128 = fee.saturated_into::<u128>();
        let imbalance = C::withdraw(
            payer_account_id,
            fee,
            frame_support::traits::WithdrawReasons::FEE,
            frame_support::traits::ExistenceRequirement::KeepAlive,
        )?;
        Router::on_unbalanced(imbalance);
        pallet::Pallet::<T>::deposit_event(pallet::Event::FeePaid {
            account_id: payer_account_id.clone(),
            fee: fee_u128,
        });
        Ok(fee)
    }
}

impl<T, Currency, Router, FeeRouteProvider> OnChargeTransaction<T>
    for OnchainChargeAdapter<Currency, Router, FeeRouteProvider>
where
    T: TxPaymentConfig + fullnodeissue::Config + pallet::Config,
    Currency: Balanced<T::AccountId> + 'static,
    Router: OnUnbalanced<Credit<T::AccountId, Currency>>,
    FeeRouteProvider:
        CallFeeRoute<T::AccountId, T::RuntimeCall, <Currency as Inspect<T::AccountId>>::Balance>,
    T::AccountId: Clone,
    T::RuntimeCall: IsSubType<pallet::Call<T>>,
{
    type LiquidityInfo = Option<Credit<T::AccountId, Currency>>;
    type Balance = <Currency as Inspect<T::AccountId>>::Balance;

    fn withdraw_fee(
        who: &T::AccountId,
        call: &T::RuntimeCall,
        dispatch_info: &DispatchInfoOf<T::RuntimeCall>,
        _fee_with_tip: Self::Balance,
        tip: Self::Balance,
    ) -> Result<Self::LiquidityInfo, TransactionValidityError> {
        // 框架金额不参与制度收费，实际金额与付款账户只能来自唯一 FeeRoute。 / The frame amount does not participate in the system fee, and the actual amount and payment account can only come from the only FeeRoute.
        let Some((payer_account_id, fee, timing)) =
            settlement_details::<T, Currency, FeeRouteProvider>(who, call, dispatch_info, tip)?
        else {
            return Ok(None);
        };

        if timing == primitives::fee_policy::FeeTiming::Execution { return Ok(None); }

        // Exact + Preserve：要么从明确账户完整扣款并保留 ED，要么整笔交易失败。 / Exact + Preserve: Either deduct the money completely from the clear account and keep ED, or the whole transaction fails.
        let credit = Currency::withdraw(
            &payer_account_id,
            fee,
            Precision::Exact,
            Preservation::Preserve,
            Fortitude::Polite,
        )
        .map_err(|_| InvalidTransaction::Payment)?;

        // 发出链上手续费事件，供手机端 / 浏览器 / node 读取真实手续费。 / Send the on-chain handling fee event for the mobile phone terminal/browser/node to read the real handling fee.
        let paid_fee: u128 = fee.saturated_into();
        pallet::Pallet::<T>::deposit_event(pallet::Event::FeePaid {
            account_id: payer_account_id.clone(),
            fee: paid_fee,
        });

        Ok(Some(credit))
    }

    fn can_withdraw_fee(
        who: &T::AccountId,
        call: &T::RuntimeCall,
        dispatch_info: &DispatchInfoOf<T::RuntimeCall>,
        _fee_with_tip: Self::Balance,
        tip: Self::Balance,
    ) -> Result<(), TransactionValidityError> {
        let Some((payer_account_id, fee, timing)) =
            settlement_details::<T, Currency, FeeRouteProvider>(who, call, dispatch_info, tip)?
        else {
            return Ok(());
        };
        if timing == primitives::fee_policy::FeeTiming::Execution { return Ok(()); }
        match Currency::can_withdraw(&payer_account_id, fee) {
            frame_support::traits::tokens::WithdrawConsequence::Success => Ok(()),
            _ => Err(InvalidTransaction::Payment.into()),
        }
    }

    fn correct_and_deposit_fee(
        _who: &T::AccountId,
        _dispatch_info: &DispatchInfoOf<T::RuntimeCall>,
        _post_info: &PostDispatchInfoOf<T::RuntimeCall>,
        _corrected_fee_with_tip: Self::Balance,
        _tip: Self::Balance,
        liquidity_info: Self::LiquidityInfo,
    ) -> Result<(), TransactionValidityError> {
        // 协议规定：派发执行后不退款。 / PROTOCOL: no post-dispatch refund.
        // 外层预扣分支沿用原不退款规则；普通转账的执行期费用由业务事务原子回滚。 / The outer withholding branch follows the original non-refund rule; the execution period fee of ordinary transfer is rolled back by the business transaction atom.
        // `_corrected_fee_with_tip` 和 `_tip` 仅为框架接口参数；tip 已在预检阶段禁用。 / `_corrected_fee_with_tip` and `_tip` are only framework interface parameters; tip has been disabled in the pre-inspection stage.
        if let Some(fee_credit) = liquidity_info {
            Router::on_unbalanced(fee_credit);
        }
        Ok(())
    }

    #[cfg(feature = "runtime-benchmarks")]
    fn endow_account(who: &T::AccountId, amount: Self::Balance) {
        let _ = Currency::deposit(who, amount, Precision::BestEffort);
    }

    #[cfg(feature = "runtime-benchmarks")]
    fn minimum_balance() -> Self::Balance {
        Currency::minimum_balance()
    }
}

impl<T, Currency, Router, FeeRouteProvider> TxCreditHold<T>
    for OnchainChargeAdapter<Currency, Router, FeeRouteProvider>
where
    T: TxPaymentConfig,
    Currency: Balanced<T::AccountId> + 'static,
{
    type Credit = ();
}

impl<T, Currency, AuthorFinder, NrcProvider, SafetyFundProvider>
    OnUnbalanced<Credit<T::AccountId, Currency>>
    for OnchainFeeRouter<T, Currency, AuthorFinder, NrcProvider, SafetyFundProvider>
where
    T: frame_system::Config + fullnodeissue::Config + pallet::Config,
    Currency: Balanced<T::AccountId>,
    AuthorFinder: FindAuthor<T::AccountId>,
    NrcProvider: NrcAccountProvider<T::AccountId>,
    SafetyFundProvider: SafetyFundAccountProvider<T::AccountId>,
{
    fn on_nonzero_unbalanced(amount: Credit<T::AccountId, Currency>) {
        let fullnode_percent = primitives::fee_policy::ONCHAIN_FEE_FULLNODE_PERCENT;
        let nrc_percent = primitives::fee_policy::ONCHAIN_FEE_NRC_PERCENT;
        let safety_fund_percent = primitives::fee_policy::ONCHAIN_FEE_SAFETY_FUND_PERCENT;
        let total_percent = fullnode_percent
            .saturating_add(nrc_percent)
            .saturating_add(safety_fund_percent);
        debug_assert_eq!(
            total_percent, EXPECTED_FEE_PERCENT_TOTAL,
            "fee distribution constants must sum to 100"
        );

        // 制度常量异常时，直接全部销毁，避免错误分配。 / When the system constants are abnormal, all of them should be destroyed directly to avoid misallocation.
        if total_percent != EXPECTED_FEE_PERCENT_TOTAL {
            log::error!(
                target: "runtime::onchain",
                "fee distribution percents must sum to {}; got fullnode={}, nrc={}, safety_fund={}, total={}",
                EXPECTED_FEE_PERCENT_TOTAL,
                fullnode_percent,
                nrc_percent,
                safety_fund_percent,
                total_percent
            );
            return;
        }

        // 先切出全节点份额，再把剩余部分在 NRC 和安全基金之间二次切分， / Cut out the full node share first, and then cut the remaining part between NRC and safety fund for the second time.
        // 可以避免三项分账时因为整数除法带来更复杂的舍入误差。 / It can avoid the more complex rounding error caused by integer division when splitting three items.
        let (fullnode_credit, remainder) = amount.ration(
            fullnode_percent,
            total_percent.saturating_sub(fullnode_percent),
        );
        let (nrc_credit, safety_fund_credit) = remainder.ration(nrc_percent, safety_fund_percent);

        // 手续费全节点分成只发给当前区块作者绑定的奖励接收账户；未绑定则不分配（自动销毁）。 / The full node of the handling fee is only sent to the reward receiving account bound by the author of the current block; if it is not bound, it will not be allocated (automatic destruction).
        let digest = <frame_system::Pallet<T>>::digest();
        let pre_runtime_digests = digest.logs().iter().filter_map(|d| d.as_pre_runtime());
        match AuthorFinder::find_author(pre_runtime_digests) {
            Some(miner_account_id) => {
                if let Some(reward_account_id) =
                    fullnodeissue::RewardAccountIdByMiner::<T>::get(&miner_account_id)
                {
                    if let Err(remaining) = Currency::resolve(&reward_account_id, fullnode_credit) {
                        let burnt_amount = remaining.peek().saturated_into::<u128>();
                        log::warn!(
                            target: "runtime::onchain",
                            "burn fullnode fee share: failed to resolve reward account credit: {:?}",
                            remaining.peek()
                        );
                        emit_fee_share_burn::<T>(
                            pallet::BurnReason::FullnodeResolveFailed,
                            burnt_amount,
                        );
                    }
                } else {
                    let burnt_amount = fullnode_credit.peek().saturated_into::<u128>();
                    log::warn!(
                        target: "runtime::onchain",
                        "burn fullnode fee share: author found but reward account not bound"
                    );
                    emit_fee_share_burn::<T>(
                        pallet::BurnReason::RewardAccountUnbound,
                        burnt_amount,
                    );
                    drop(fullnode_credit);
                }
            }
            None => {
                let burnt_amount = fullnode_credit.peek().saturated_into::<u128>();
                log::warn!(
                    target: "runtime::onchain",
                    "burn fullnode fee share: block author not found"
                );
                emit_fee_share_burn::<T>(pallet::BurnReason::AuthorMissing, burnt_amount);
                drop(fullnode_credit);
            }
        }

        // 国家储委会公民付账户分成。 / The Citizen Pay account of the National Reserve Committee is divided.
        if let Some(nrc_pay_account) = NrcProvider::nrc_account() {
            if let Err(remaining) = Currency::resolve(&nrc_pay_account, nrc_credit) {
                let burnt_amount = remaining.peek().saturated_into::<u128>();
                log::warn!(
                    target: "runtime::onchain",
                    "nrc fee share: failed to resolve nrc Citizen Pay account credit: {:?}",
                    remaining.peek()
                );
                emit_fee_share_burn::<T>(pallet::BurnReason::NrcResolveFailed, burnt_amount);
            }
        } else {
            let burnt_amount = nrc_credit.peek().saturated_into::<u128>();
            log::warn!(
                target: "runtime::onchain",
                "nrc fee share: nrc Citizen Pay account not configured"
            );
            emit_fee_share_burn::<T>(pallet::BurnReason::NrcMissing, burnt_amount);
            drop(nrc_credit);
        }

        // 安全基金账户由 runtime provider 注入，避免每笔手续费分账重复 decode 常量地址。 / The safety fund account is injected by the runtime provider to avoid the duplicate decode constant address of each handling fee.
        let safety_fund_account = SafetyFundProvider::safety_fund_account();
        if let Err(remaining) = Currency::resolve(&safety_fund_account, safety_fund_credit) {
            let burnt_amount = remaining.peek().saturated_into::<u128>();
            log::warn!(
                target: "runtime::onchain",
                "safety fund fee share: failed to resolve credit: {:?}",
                remaining.peek()
            );
            emit_fee_share_burn::<T>(pallet::BurnReason::SafetyFundResolveFailed, burnt_amount);
        }
    }
}

fn emit_fee_share_burn<T: pallet::Config>(reason: pallet::BurnReason, amount: u128) {
    if amount == 0 {
        return;
    }
    pallet::Pallet::<T>::deposit_event(pallet::Event::FeeShareBurnt { reason, amount });
}

/// 现有外层收费明细：收费时携带确切付款账户及金额，免费或业务内清算时为 None。 / Existing external charge details: bring the exact payment account and amount when charging, and None when it is free or business settlement.
pub type ChargeDetails<AccountId, Balance> = Option<(AccountId, Balance)>;

/// 只读查询现有收费明细，供交易报价与实际扣款共同使用。 / Read-only query the existing charge details for the joint use of transaction quotation and actual deduction.
///
/// 本函数读取唯一路由的精确报价，不扣款、不分账、不发事件；执行期报价不代表已收费。 / This function reads the exact quotation of the unique route, and does not deduct money, does not divide accounts, and does not issue events; the quotation during the execution period does not mean that it has been charged.
/// 报价不代替付款余额检查；余额检查和实际扣款仍由 OnchainChargeAdapter 执行。 / The quotation does not replace the payment balance check; the balance check and actual deduction are still carried out by OnchainChargeAdapter.
/// 返回类型同时绑定 runtime 账户和 Currency 余额，保持两者的编译期一致性。 / The return type binds the runtime account and the Currency balance at the same time to maintain the consistency of the compilation period of the two.
#[allow(clippy::type_complexity)]
pub fn charge_details<T, Currency, FeeRouteProvider>(
    who: &T::AccountId,
    call: &T::RuntimeCall,
    _dispatch_info: &DispatchInfoOf<T::RuntimeCall>,
    tip: <Currency as Inspect<T::AccountId>>::Balance,
) -> Result<
    ChargeDetails<T::AccountId, <Currency as Inspect<T::AccountId>>::Balance>,
    TransactionValidityError,
>
where
    T: TxPaymentConfig + pallet::Config,
    Currency: Balanced<T::AccountId>,
    FeeRouteProvider:
        CallFeeRoute<T::AccountId, T::RuntimeCall, <Currency as Inspect<T::AccountId>>::Balance>,
    T::RuntimeCall: IsSubType<pallet::Call<T>>,
{
    settlement_details::<T, Currency, FeeRouteProvider>(who, call, _dispatch_info, tip)
        .map(|details| details.map(|(payer, fee, _)| (payer, fee)))
}

fn settlement_details<T, Currency, FeeRouteProvider>(
    who: &T::AccountId,
    call: &T::RuntimeCall,
    _dispatch_info: &DispatchInfoOf<T::RuntimeCall>,
    tip: <Currency as Inspect<T::AccountId>>::Balance,
) -> Result<
    Option<(T::AccountId, <Currency as Inspect<T::AccountId>>::Balance, primitives::fee_policy::FeeTiming)>,
    TransactionValidityError,
>
where
    T: TxPaymentConfig + pallet::Config,
    Currency: Balanced<T::AccountId>,
    FeeRouteProvider:
        CallFeeRoute<T::AccountId, T::RuntimeCall, <Currency as Inspect<T::AccountId>>::Balance>,
    T::RuntimeCall: IsSubType<pallet::Call<T>>,
{
    use primitives::fee_policy::{FeeRoute, FeeTiming};
    if !tip.is_zero() { return Err(InvalidTransaction::Payment.into()); }
    match FeeRouteProvider::fee_route(who, call) {
        FeeRoute::Onchain { fee_amount, payer_account_id, timing } => Ok(Some((payer_account_id, fee_amount, timing))),
        FeeRoute::Vote { payer_account_id } => Ok(Some((payer_account_id, primitives::fee_policy::FLAT_FEE.saturated_into(), FeeTiming::Outer))),
        FeeRoute::Offchain { .. } | FeeRoute::Free => Ok(None),
        FeeRoute::Reject => Err(InvalidTransaction::Call.into()),
    }
}

#[cfg(test)]
#[path = "../tests/mod.rs"]
mod tests;
