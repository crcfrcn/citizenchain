//! 查询清算行登记、账户和岗位授权，判定清算业务主体是否合法。

use frame_support::ensure;
use sp_std::vec::Vec;

use crate::{Config, Error, InstitutionCidNumber};
// 常量 / Constant
/// 新版 CID 字符串 `R5-K3P1C1-N9-D4` 中 K1 的字节位置。 / The byte position of K1 in the new version of CID string `R5-K3P1C1-N9-D4`.
pub const CID_K1_INDEX: usize = 6;
/// 新版 CID 字符串第一段 R5 后的分隔符位置。 / The position of the separator after the first paragraph R5 of the new version of the CID string.
pub const CID_R5_SEPARATOR_INDEX: usize = 5;

/// 清算行"主账户"名称(字节形式,与身份注册局生成时逐字节一致)。
pub const ACCOUNT_NAME_MAIN: &[u8] = genesis::accounts::RESERVED_NAME_MAIN;
/// 清算行"清算账户"名称(承载 L2 存款准备金,充值/提现/结算/偿付的唯一资金池)。
pub const ACCOUNT_NAME_CLEARING: &[u8] = genesis::accounts::RESERVED_NAME_CLEARING;
// 机构登记表查询抽象 / Inquiry abstract of institutional registration form
/// 机构登记表查询抽象。 / The inquiry abstract of the institutional registration form.
///
/// 运行时由 `InstitutionAccounts` 正向真源、`AccountRegisteredCid` 反向索引与 / Runtime by `InstitutionAccounts` forward source, `AccountRegisteredCid` reverse index and
/// `OffbankNodes` 组合实现。测试可用 `()` 或 mock。 / `OffbankNodes` combination realization. The test can be `()` or mock.
pub trait CidAccountQuery<AccountId> {
    fn person_cid(_account: &AccountId) -> Option<InstitutionCidNumber> { None }
    /// 用当前系统岗位名册核验注册与注销联署，未接线时拒绝登记。
    fn management_approved(_cid: &[u8], _who: &AccountId, _role: &[u8], _expected: [u8;32],
        _expires_at: u64, _payload: &[u8], _approvals: &[crate::RoleApproval<AccountId>]) -> bool { false }
    fn administrators(_cid: &[u8]) -> u64 { 0 }
    /// 验证公民付账户，首次个人到账时同步写入保护索引。
    fn accept_pay_account(_subject: &crate::Recipient, _account: &AccountId) -> bool {
        false
    }
    /// 地址 → (cid_number 字节, account_name 字节)。未登记返回 None。 / Address → (cid_number byte, account_name byte). Unregistered return to None.
    fn account_info(addr: &AccountId) -> Option<(Vec<u8>, Vec<u8>)>;
    /// (cid_number, account_name) → 地址。未登记返回 None。 / (cid_number, account_name) → address. Unregistered return to None.
    fn find_account(cid_number: &[u8], account_name: &[u8]) -> Option<AccountId>;
    /// 该地址是否存在于机构账户正反索引中。 / Does the address exist in the positive and negative index of the institutional account.
    fn account_exists(addr: &AccountId) -> bool;
    /// CID、岗位码、签名账户是否同时拥有指定清算业务动作的发起权限。
    fn is_institution_role_authorized(
        cid_number: &[u8],
        role_code: &[u8],
        who: &AccountId,
        action_code: u32,
    ) -> bool;
    /// 仅限注册局登记的股份公司及其直属分支，同时核对登记来源和协议账户。
    fn is_offbank_eligible(addr: &AccountId) -> bool;
    /// 节点是否已声明为清算行节点。
    ///
    /// 链上 `OffbankNodes` storage 由 cid_number 索引;此方法接受主账户 / On-chain `OffbankNodes` storage is indexed by cid_number; this method accepts main account
    /// 地址参数,内部由实现层反查 cid_number 后判定。 / The address parameters are determined internally by the implementation layer after checking cid_number.
    fn is_registered_offbank_node(offbank: &AccountId) -> bool;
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
    fn is_offbank_eligible(_addr: &AccountId) -> bool {
        false
    }
    fn is_registered_offbank_node(_offbank: &AccountId) -> bool {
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
/// 严格校验:某地址可作为"清算行主账户"被 L3 绑定。
///
/// 新业务需要核验私权主体、清算行资格、有效节点及协议清算账户。
pub fn ensure_can_be_bound<T: Config>(cid_number: &[u8]) -> Result<(), Error<T>> {
    let cid = crate::InstitutionCidNumber::try_from(cid_number.to_vec()).map_err(|_| Error::<T>::NotRegisteredOffbank)?;
    ensure!(crate::Pallet::<T>::closing_cutoff(&cid).is_none(), Error::<T>::NotRegisteredOffbank);
    ensure_registered::<T>(cid_number)
}

pub fn ensure_registered<T: Config>(cid_number: &[u8]) -> Result<(), Error<T>> {
    // 1. K1 主体属性:私法人/非法人(S/F),直接对 CID 字节判定。 / 1. K1 subject attribute: private legal person/incorporated person (S/F), directly determine the CID byte.
    ensure!(
        subject_property_is_private_institution(cid_number),
        Error::<T>::NotPrivateInstitution
    );

    // 2. 由 CID 解析主账户,复用既有(按地址)的资格/节点校验。 / 2. The main account is parsed by CID, and the existing (by address) qualification/node verification is used.
    let main = T::CidAccountQuery::find_account(cid_number, ACCOUNT_NAME_MAIN)
        .ok_or(Error::<T>::NotRegisteredOffbank)?;

    ensure!(
        T::CidAccountQuery::account_exists(&main),
        Error::<T>::OffbankReserveMissing
    );

    // 3. 资格白名单(SFGF 股份公司 / 父级为 SFGF 的 UNIN 非法人分支); / 3. Qualified white list (SFGF joint stock company / UNIN non-legal branch with SFGF parent);
    ensure!(
        T::CidAccountQuery::is_offbank_eligible(&main),
        Error::<T>::NotEligibleForOffbank
    );

    // 4. 必须已声明清算行节点。
    ensure!(
        T::CidAccountQuery::is_registered_offbank_node(&main),
        Error::<T>::OffbankNotRegisteredAsNode
    );

    // 5. (S2-②)必须已派生清算账户 —— L2 资金落点。这是资格在资金层的硬约束:
    //    清算账户只对 SFGF 股份公司、以及父级为 SFGF 的 UNIN 非法人分支机构派生,
    //    在此拦下可避免用户绑定成功却在首次充值时才失败。 / Blocking here can avoid the user's successful binding but failure at the first recharge.
    let _offbank = offbank_account_of::<T>(cid_number)?;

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
    ensure!(!entitybase::institution::closing::stopped(actor_cid_number, frame_system::Pallet::<T>::block_number()), Error::<T>::NotRegisteredOffbank);
    ensure_account_binding::<T>(actor_cid_number, institution_account_id, required_account_name)
}

pub fn ensure_account_binding<T: Config>(
    actor_cid_number: &[u8],
    institution_account_id: &T::AccountId,
    required_account_name: &[u8],
) -> Result<(), Error<T>> {
    let (institution_cid_number, institution_account_name) =
        T::CidAccountQuery::account_info(institution_account_id)
            .ok_or(Error::<T>::NotRegisteredOffbank)?;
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
        Error::<T>::OffbankReserveMissing
    );
    Ok(())
}

/// 由本行 CID 查询已登记清算账户。主账户仅作身份锚，清算账户收取本金、保留手续费收入并支付经营费。
pub fn offbank_account_of<T: Config>(cid_number: &[u8]) -> Result<T::AccountId, Error<T>> {
    T::CidAccountQuery::find_account(cid_number, ACCOUNT_NAME_CLEARING)
        .ok_or(Error::<T>::OffbankAccountNotFound)
}

/// 判定某地址是"清算行的任一已登记账户"。
///
/// 供 `institution-asset` 的 `can_spend` / `is_protected` 实现时使用。 / It is used for the implementation of `can_spend` / `is_protected` of `institution-asset`.
pub fn is_offbank_account<T: Config>(addr: &T::AccountId) -> bool {
    match T::CidAccountQuery::account_info(addr) {
        Some((cid, _)) => {
            subject_property_is_private_institution(cid.as_slice())
                && T::CidAccountQuery::account_exists(addr)
        }
        None => false,
    }
}
// 单元测试 / Unit test
