//! 查询清算行登记、账户和岗位授权，判定清算业务主体是否合法。 / Query the registration, account and post authorization of the clearing bank to determine whether the clearing business subject is legal.

use frame_support::ensure;
use sp_std::vec::Vec;

use crate::{Config, Error};
// 常量 / Constant
/// 新版 CID 字符串 `R5-K3P1C1-N9-D4` 中 K1 的字节位置。 / The byte position of K1 in the new version of CID string `R5-K3P1C1-N9-D4`.
pub const CID_K1_INDEX: usize = 6;
/// 新版 CID 字符串第一段 R5 后的分隔符位置。 / The position of the separator after the first paragraph R5 of the new version of the CID string.
pub const CID_R5_SEPARATOR_INDEX: usize = 5;

/// 清算行"主账户"名称(字节形式,与身份注册局生成时逐字节一致)。 / The name of the clearing line "main account" (in byte form, consistent with the byte-by-byte generation of the identity registry).
pub const ACCOUNT_NAME_MAIN: &[u8] = primitives::account_derive::RESERVED_NAME_MAIN;
/// 清算行"公民付账户"名称。 / The name of the clearing bank "Citizen Pay account".
pub const ACCOUNT_NAME_PAY: &[u8] = primitives::account_derive::RESERVED_NAME_PAY;
/// 清算行"清算账户"名称(承载 L2 存款准备金,充值/提现/结算/偿付的唯一资金池)。 / The name of the clearing bank's "clearing account" (the only fund pool that carries L2 deposit reserve, top-up/withdrawal/settlement/repayment).
pub const ACCOUNT_NAME_CLEARING: &[u8] = primitives::account_derive::RESERVED_NAME_CLEARING;
// 机构登记表查询抽象 / Inquiry abstract of institutional registration form
/// 机构登记表查询抽象。 / The inquiry abstract of the institutional registration form.
///
/// 运行时由 `InstitutionAccounts` 正向真源、`AccountRegisteredCid` 反向索引与 / Runtime by `InstitutionAccounts` forward source, `AccountRegisteredCid` reverse index and
/// `ClearingBankNodes` 组合实现。测试可用 `()` 或 mock。 / `ClearingBankNodes` combination realization. The test can be `()` or mock.
pub trait CidAccountQuery<AccountId> {
    /// 地址 → (cid_number 字节, account_name 字节)。未登记返回 None。 / Address → (cid_number byte, account_name byte). Unregistered return to None.
    fn account_info(addr: &AccountId) -> Option<(Vec<u8>, Vec<u8>)>;
    /// (cid_number, account_name) → 地址。未登记返回 None。 / (cid_number, account_name) → address. Unregistered return to None.
    fn find_account(cid_number: &[u8], account_name: &[u8]) -> Option<AccountId>;
    /// 该地址是否存在于机构账户正反索引中。 / Does the address exist in the positive and negative index of the institutional account.
    fn account_exists(addr: &AccountId) -> bool;
    /// CID、岗位码、签名账户是否同时拥有指定清算业务动作的发起权限。 / Whether CID, job code and signature account also have the authority to initiate designated liquidation business actions.
    fn is_institution_role_authorized(
        cid_number: &[u8],
        role_code: &[u8],
        who: &AccountId,
        action_code: u32,
    ) -> bool;
    /// 清算行资格白名单判定。 / Whitelist determination of the liquidation bank qualification.
    ///
    /// 资格唯二:`SFGF` 私法人股份公司本身,以及**父级机构码为 `SFGF` 的 `UNIN` / Only two qualifications: `SFGF` private legal joint stock company itself, and ** `UNIN` of the parent institution code `SFGF`
    /// 非法人组织**(股份公司的非法人分支机构)。其余机构一律无资格。 / Unincorporated organization** (an unincorporated branch of a joint stock company). The rest of the institutions are not qualified.
    ///
    /// 链上不保存机构类型和所属法人元数据,故本方法只确认地址属于已登记的 CID / The type of institution and the metadata of the affiliated legal person are not stored on the chain, so this method only confirms that the address belongs to the registered CID.
    /// 机构账户;**真正的硬约束是「清算账户已派生」**(见 `ensure_can_be_bound` 第 7 条) / Institutional account; ** The real hard constraint is that "the liquidation account has been derived"** (see `ensure_can_be_bound` Article 7)
    /// —— 清算账户只对上述唯二资格机构派生,单源 / —— The liquidation account is only derived from the above-mentioned only two qualified institutions, single source
    /// `primitives::institution_constraints::required_protocol_account_kinds`。
    fn is_clearing_bank_eligible(addr: &AccountId) -> bool;
    /// 节点是否已声明为清算行节点。 / Whether the node has been declared as a clearing line node.
    ///
    /// 链上 `ClearingBankNodes` storage 由 cid_number 索引;此方法接受主账户 / On-chain `ClearingBankNodes` storage is indexed by cid_number; this method accepts main account
    /// 地址参数,内部由实现层反查 cid_number 后判定。 / The address parameters are determined internally by the implementation layer after checking cid_number.
    fn is_registered_clearing_node(bank: &AccountId) -> bool;
}

/// 测试用 no-op 默认实现:一律返回未登记 / 未激活 / 无岗位权限 / 不合资格 / 未声明节点。 / Test no-op default implementation: all return unregistered / unactivated / no post permission / unqualified / undeclared node.
impl<AccountId> CidAccountQuery<AccountId> for () {
    fn account_info(_addr: &AccountId) -> Option<(Vec<u8>, Vec<u8>)> {
        None
    }
    fn find_account(_cid_number: &[u8], _account_name: &[u8]) -> Option<AccountId> {
        None
    }
    fn account_exists(_addr: &AccountId) -> bool {
        false
    }
    fn is_institution_role_authorized(
        _cid_number: &[u8],
        _role_code: &[u8],
        _who: &AccountId,
        _action_code: u32,
    ) -> bool {
        false
    }
    fn is_clearing_bank_eligible(_addr: &AccountId) -> bool {
        false
    }
    fn is_registered_clearing_node(_bank: &AccountId) -> bool {
        false
    }
}
// 内部辅助 / Internal assistance
/// 判定 CID 编码字符串的 K1 主体属性属于"私权机构"(S 或 F)。 / Determine that the main attribute of K1 of the CID encoded string belongs to the "private authority" (S or F).
///
/// 直接对目标态 `R5-K3P1C1-N9-D4` 做字节判定,不依赖公民身份模块或 CID 后端。 / Directly make byte judgment on the target state `R5-K3P1C1-N9-D4` without relying on the citizenship module or CID backend.
fn subject_property_is_private_institution(cid_bytes: &[u8]) -> bool {
    if cid_bytes.len() <= CID_K1_INDEX || cid_bytes.get(CID_R5_SEPARATOR_INDEX) != Some(&b'-') {
        return false;
    }
    matches!(cid_bytes[CID_K1_INDEX], b'S' | b'F')
}
// 对外 API / External API
/// 严格校验:某地址可作为"清算行主账户"被 L3 绑定。 / Strict verification: An address can be bound by L3 as the "main account of the clearing line".
///
/// 7 重校验,任一失败即拒绝: / 7 Re-check, any failure will be rejected:
/// 1. 在链上 `AccountRegisteredCid` 有机构登记 / 1. Institutional registration in `AccountRegisteredCid` on the chain
/// 2. `account_name` 段等于 "主账户" / 2. The `account_name` segment is equal to "main account"
/// 3. K1 ∈ {S, F}(字节级主体属性判定) / 3. K1 ∈ {S, F} (byte-level subject attribute judgment)
/// 4. 对应 `InstitutionAccounts.status == Active` / 4. Corresponding to `InstitutionAccounts.status == Active`
/// 5. **资格白名单**:由身份注册局在候选/注册信息接口筛选;链上通过 / 5. Eligibility allowlist: the Identity Registry filters candidates through its candidate and registration-information APIs; on-chain verification uses
///    `CidAccountQuery::is_clearing_bank_eligible` 只确认该 CID 机构账户已 Active / `CidAccountQuery::is_clearing_bank_eligible` only confirms that the CID institution account is Active
/// 6. **节点已声明**:`cid_number ∈ ClearingBankNodes`,确保该机构已加入清算网络 / 6. **Node has been declared**:`cid_number ∈ ClearingBankNodes` to ensure that the institution has joined the clearing network
///    (用户不能绑定到"机构合法但未声明清算行节点"的机构) / (Users cannot bind to the institution that "the institution is legal but has not declared the clearing line node")
/// 7. **清算账户已派生**(S2-②):L2 资金落点必须存在。这是资格的**硬约束点** —— / 7. The clearing account must already be derived (S2-2), providing the destination for L2 funds. This is a mandatory eligibility constraint:
///    清算账户只对 `SFGF` 股份公司、以及父级为 `SFGF` 的 `UNIN` 非法人分支机构派生 / The liquidation account is only derived from `SFGF' joint stock companies and `UNIN` non-legal branches with `SFGF` parent.
///    (单源 `primitives::institution_constraints::required_protocol_account_kinds`) / (Single source `primitives::institution_constraints::required_protocol_account_kinds`)
pub fn ensure_can_be_bound<T: Config>(cid_number: &[u8]) -> Result<(), Error<T>> {
    // 1. K1 主体属性:私法人/非法人(S/F),直接对 CID 字节判定。 / 1. K1 subject attribute: private legal person/incorporated person (S/F), directly determine the CID byte.
    ensure!(
        subject_property_is_private_institution(cid_number),
        Error::<T>::NotPrivateInstitution
    );

    // 2. 由 CID 解析主账户,复用既有(按地址)的资格/节点校验。 / 2. The main account is parsed by CID, and the existing (by address) qualification/node verification is used.
    let main = T::CidAccountQuery::find_account(cid_number, ACCOUNT_NAME_MAIN)
        .ok_or(Error::<T>::NotRegisteredClearingBank)?;

    ensure!(
        T::CidAccountQuery::account_exists(&main),
        Error::<T>::ClearingBankAccountNotFound
    );

    // 3. 资格白名单(SFGF 股份公司 / 父级为 SFGF 的 UNIN 非法人分支); / 3. Qualified white list (SFGF joint stock company / UNIN non-legal branch with SFGF parent);
    //    链上只确认机构账户已登记,资格的硬约束在第 5 步「清算账户已派生」。 / Only the chain confirms that the institutional account has been registered, and the hard constraint of qualification is in step 5 "Clearing account has been derived".
    ensure!(
        T::CidAccountQuery::is_clearing_bank_eligible(&main),
        Error::<T>::NotEligibleForClearingBank
    );

    // 4. 必须已声明清算行节点。 / 4. The clearing line node must be declared.
    ensure!(
        T::CidAccountQuery::is_registered_clearing_node(&main),
        Error::<T>::ClearingBankNotRegisteredAsNode
    );

    // 5. (S2-②)必须已派生清算账户 —— L2 资金落点。这是资格在资金层的硬约束: / 5. (S2-2) The clearing account must already be derived as the destination for L2 funds. This is a mandatory funding-layer eligibility constraint:
    //    清算账户只对 SFGF 股份公司、以及父级为 SFGF 的 UNIN 非法人分支机构派生, / The liquidation account is only derived from the SFGF joint stock company and the UNIN unincorporated branch with the parent SFGF.
    //    在此拦下可避免用户绑定成功却在首次充值时才失败。 / Blocking here can avoid the user's successful binding but failure at the first recharge.
    let _clearing = clearing_account_of::<T>(cid_number)?;

    Ok(())
}

/// 严格校验机构账户交易中的 `(actor_cid_number, institution_account_id)` 绑定关系。 / Strictly verify the binding relationship of `(actor_cid_number, institution_account_id)` in institutional account transactions.
///
/// 授权主体只能是 CID；账户只是该 CID 下被本次交易操作的具体账户。这里不接受 / The authorized subject can only be CID; the account is only the specific account operated by this transaction under the CID. It is not accepted here.
/// “由账户反推 CID 后继续执行”的回落路径，调用方传入的 CID、账户正向登记和 / The return path of "Continue execution after the account pushes back the CID", the CID transmitted by the caller, the positive registration of the account and
/// 账户反向登记必须完全一致。 / The reverse registration of the account must be completely consistent.
pub fn ensure_institution_account<T: Config>(
    actor_cid_number: &[u8],
    institution_account_id: &T::AccountId,
    required_account_name: &[u8],
) -> Result<(), Error<T>> {
    let (institution_cid_number, institution_account_name) =
        T::CidAccountQuery::account_info(institution_account_id)
            .ok_or(Error::<T>::NotRegisteredClearingBank)?;
    ensure!(
        institution_cid_number.as_slice() == actor_cid_number,
        Error::<T>::InstitutionMismatch
    );
    ensure!(
        institution_account_name.as_slice() == required_account_name,
        Error::<T>::NotMainAccount
    );
    ensure!(
        T::CidAccountQuery::account_exists(institution_account_id),
        Error::<T>::ClearingBankAccountNotFound
    );
    Ok(())
}

/// 由清算行 CID 反查其"公民付账户"地址(由 `settlement.rs` 使用)。 / The clearing bank CID checks its "Citizen Pay account" address (used by `settlement.rs`).
///
/// 用 `(cid_number, "公民付账户")` 直接查询;清算行注册时未同步创建公民付账户则返回 / Use `(cid_number, " Citizen Pay account ")` to query directly; if the Citizen Pay account is not created synchronously when the clearing bank is registered, it will be returned.
/// `PayAccountNotFound`。
pub fn pay_account_of<T: Config>(cid_number: &[u8]) -> Result<T::AccountId, Error<T>> {
    T::CidAccountQuery::find_account(cid_number, ACCOUNT_NAME_PAY)
        .ok_or(Error::<T>::PayAccountNotFound)
}

/// 由清算行 CID 反查其**清算账户**地址 —— L2 充值/提现/结算/偿付的唯一资金落点。 / The clearing bank CID reverses its **clearing account** address - the only fund landing point of L2 recharge/withdrawal/settlement/repayment.
///
/// 主账户(`ACCOUNT_NAME_MAIN`)是机构身份锚,只在 `ensure_can_be_bound` / / Main account (`ACCOUNT_NAME_MAIN`) is an institutional identity anchor, only in `ensure_can_be_bound` /
/// `ensure_institution_account` 内按名解析,不再作为资金落点,故无独立取址原语。 / In `ensure_institution_account`, it is analyzed by name and is no longer used as a point of funds, so there is no independent address.
///
/// 清算账户仅私法人股份公司(SFGF)注册时派生(约束表 `CORPORATION_PROTOCOL_ACCOUNT_KINDS`); / The liquidation account is only derived when registered by a private legal person joint stock company (SFGF) (constraint form `CORPORATION_PROTOCOL_ACCOUNT_KINDS`);
/// 未派生返回 `ClearingAccountNotFound`。 / Return `ClearingAccountNotFound` without derivation.
pub fn clearing_account_of<T: Config>(cid_number: &[u8]) -> Result<T::AccountId, Error<T>> {
    T::CidAccountQuery::find_account(cid_number, ACCOUNT_NAME_CLEARING)
        .ok_or(Error::<T>::ClearingAccountNotFound)
}

/// 判定某地址是"清算行的任一已登记账户"。 / Determine that an address is "any registered account of the clearing bank".
///
/// 供 `institution-asset` 的 `can_spend` / `is_protected` 实现时使用。 / It is used for the implementation of `can_spend` / `is_protected` of `institution-asset`.
pub fn is_clearing_bank_account<T: Config>(addr: &T::AccountId) -> bool {
    match T::CidAccountQuery::account_info(addr) {
        Some((cid, _)) => {
            subject_property_is_private_institution(cid.as_slice())
                && T::CidAccountQuery::account_exists(addr)
        }
        None => false,
    }
}
// 单元测试 / Unit test
