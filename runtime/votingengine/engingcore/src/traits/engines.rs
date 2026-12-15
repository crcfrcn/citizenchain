//! 业务模块创建内部或联合投票提案的统一引擎入口。 / The business module creates a unified engine entrance for internal or joint voting proposals.

use sp_runtime::DispatchError;

use crate::types::{InstitutionCode, VotePlanOf};

pub trait JointVoteEngine<AccountId> {
    fn create_joint_proposal_with_data(
        who: AccountId,
        actor_cid_number: sp_std::vec::Vec<u8>,
        vote_plan: VotePlanOf<AccountId>,
        data: sp_std::vec::Vec<u8>,
    ) -> Result<u128, DispatchError>;

    fn create_joint_proposal_with_data_and_object(
        who: AccountId,
        actor_cid_number: sp_std::vec::Vec<u8>,
        vote_plan: VotePlanOf<AccountId>,
        data: sp_std::vec::Vec<u8>,
        object_kind: u8,
        object_data: sp_std::vec::Vec<u8>,
    ) -> Result<u128, DispatchError>;
}

impl<AccountId> JointVoteEngine<AccountId> for () {
    fn create_joint_proposal_with_data(
        _who: AccountId,
        _actor_cid_number: sp_std::vec::Vec<u8>,
        _vote_plan: VotePlanOf<AccountId>,
        _data: sp_std::vec::Vec<u8>,
    ) -> Result<u128, DispatchError> {
        Err(DispatchError::Other("JointVoteEngineNotConfigured"))
    }

    fn create_joint_proposal_with_data_and_object(
        _who: AccountId,
        _actor_cid_number: sp_std::vec::Vec<u8>,
        _vote_plan: VotePlanOf<AccountId>,
        _data: sp_std::vec::Vec<u8>,
        _object_kind: u8,
        _object_data: sp_std::vec::Vec<u8>,
    ) -> Result<u128, DispatchError> {
        Err(DispatchError::Other("JointVoteEngineNotConfigured"))
    }
}

/// 事项模块接入内部投票时,统一由投票引擎创建提案并返回真实提案 ID。 / When the matter module is connected to the internal voting, the voting engine creates a proposal and returns the real proposal ID.
///
/// 内部投票是所有机构共用的投票程序，不代表所有机构都能发起每一种业务。 / Internal voting is a voting procedure shared by all institutions, which does not mean that all institutions can initiate every business.
/// 投票引擎负责内部投票模式准入，转账、销毁、密钥变更等具体权限由对应业务模块 / The voting engine is responsible for the internal voting mode access, and the specific permissions such as transfer, destruction, key change, etc. are provided by the corresponding business module.
/// 校验；只有模式准入与业务权限同时通过，提案才可创建并执行。 / Verification; Only when the mode access and business authority are passed at the same time can the proposal be created and executed.
///
/// 业务模块只能选择“提案语义”，不能传入“本次投票通过阈值”。 / The business module can only select "proposal semantics" and cannot enter the "threshrest to pass this vote".
/// 阈值读取、快照、计票、自动赞成票与通过/否决判定全部归属投票引擎。 / Threshoreshm reading, snapshots, vote counting, automatic approval votes and approval/veto judgment all belong to the voting engine.
pub trait InternalVoteEngine<AccountId> {
    /// 创建机构内部提案。机构唯一主体是 CID；具体资产账户仅作为执行上下文。 / Create an internal proposal of the institution. The only subject of the institution is CID; the specific asset account is only used as the execution context.
    fn create_institution_proposal_with_data(
        who: AccountId,
        institution_code: InstitutionCode,
        actor_cid_number: sp_std::vec::Vec<u8>,
        execution_account_id: Option<AccountId>,
        subject_cid_numbers: sp_std::vec::Vec<sp_std::vec::Vec<u8>>,
        vote_plan: VotePlanOf<AccountId>,
        data: sp_std::vec::Vec<u8>,
    ) -> Result<u128, DispatchError>;

    ///
    /// `dynamic_threshold` 是注册后普通业务使用的动态阈值配置，不是本次注册投票阈值。 / `dynamic_threshold` is the dynamic threshold configuration used by ordinary business after registration, not the voting threshold of this registration.
    /// 本次注册投票阈值由投票引擎按 `admins.len()` 写全员通过快照。 / The voting threshold for this registration is written by the voting engine by pressing `admins.len()` to pass the snapshot of all people.
    ///
    /// 本次投票仍使用当前 active 阈值；`new_threshold` 只表示变更执行成功后 / This vote still uses the current active threshold; `new_threshold` only indicates that after the change is successfully executed
    /// 写入投票引擎的下一阶段动态阈值。 / Write the dynamic threshold of the next stage of the voting engine.
    /// 读取机构治理阈值。实现只能从 entity 真源读取，不得在投票引擎另建阈值状态。 / Read the threshold of institutional governance. The realization can only be read from the entity source, and the threshold state cannot be built in the voting engine.
    fn active_institution_threshold(
        _institution_code: InstitutionCode,
        _cid_number: &[u8],
    ) -> Option<u32> {
        None
    }

}

impl<AccountId> InternalVoteEngine<AccountId> for () {
    fn create_institution_proposal_with_data(
        _who: AccountId,
        _institution_code: InstitutionCode,
        _actor_cid_number: sp_std::vec::Vec<u8>,
        _execution_account: Option<AccountId>,
        _subject_cid_numbers: sp_std::vec::Vec<sp_std::vec::Vec<u8>>,
        _vote_plan: VotePlanOf<AccountId>,
        _data: sp_std::vec::Vec<u8>,
    ) -> Result<u128, DispatchError> {
        Err(DispatchError::Other("InternalVoteEngineNotConfigured"))
    }
}
