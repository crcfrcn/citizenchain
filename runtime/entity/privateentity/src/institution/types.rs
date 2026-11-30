//! 导出实体共用类型并定义私权机构新增账户动作。 / Export entity common types and define new account actions of private rights institutions.

extern crate alloc;

use alloc::vec::Vec;
use codec::{Decode, Encode};
use scale_info::TypeInfo;

pub use entitybase::{
    CloseInstitutionAction, CreateInstitutionAccount, InstitutionAccountInfo, InstitutionInfo,
    InstitutionInitialAccount, RegisteredInstitution,
};

/// 新增机构自定义命名账户提案的业务数据(公权/私权镜像,存入投票引擎 ProposalData)。 / New business data of the institution's custom named account proposal (public/private mirroring, deposited in the voting engine ProposalData).
///
/// 与 `CloseInstitutionAction` 完全对称:`do_propose_add_institution_account` 在发起时 / Fully symmetrical with `CloseInstitutionAction`: `do_propose_add_institution_account` at the time of initiation
/// 完成派生与逐项校验,把已派生好的 `(账户名, 账户地址)` 冻结进本载荷;投票通过后由 / Complete the derivation and item-by-item verification, and freeze the derived `(account name, account address)` into this load; after the vote is passed,
/// `execute_institution_add_account_with_finalizer` 重校验并落库。 / `execute_institution_add_account_with_finalizer` re-check and drop into storage.
/// 载荷携带 `Vec`,只作 ProposalData 明细,不进任何 storage 值,故不派生 `MaxEncodedLen`。 / The load carries `Vec`, which is only a proposalData detail and does not enter any storage value, so it does not derive `MaxEncodedLen`.
#[derive(Clone, Debug, PartialEq, Eq, Encode, Decode, TypeInfo)]
pub struct AddInstitutionAccountAction<AccountId, CidNumber, AccountName> {
    /// 目标机构 CID:授权主体与账户归属都是本机构自身(actor == target)。 / Target institution CID: The authorized subject and the account belong to the institution itself (actor == target).
    pub actor_cid_number: CidNumber,
    /// 发起时已派生并逐项校验通过的 (账户名, 账户地址) 列表。 / A list of (account name, account address) that has been derived and verified item by item at the time of initiation.
    pub derived: Vec<(AccountName, AccountId)>,
    /// 提案发起人账户(与 `CloseInstitutionAction.proposer_account_id` 对称,供落库事件署名)。 / Proposal promoter account (symmetrical with `CloseInstitutionAction.proposer_account_id`, for the signature of the lost event).
    pub proposer_account_id: AccountId,
}
