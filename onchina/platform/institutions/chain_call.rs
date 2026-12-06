//! 编码机构治理和注册局岗位登记的SCALE调用数据。 / SCALE call data of coding agency governance and post registration of the registry.

use codec::{Compact, Encode};

/// PublicEntity pallet 索引。 / PublicEntity pallet index.
pub const PUBLIC_MANAGE_PALLET_INDEX: u8 = 30;
/// PrivateEntity pallet 索引。 / PrivateEntity pallet index.
pub const PRIVATE_MANAGE_PALLET_INDEX: u8 = 31;
/// 机构内部治理提案 call index。 / Call index of institutional internal governance proposal.
pub const PROPOSE_INSTITUTION_GOVERNANCE_CALL_INDEX: u8 = 8;
/// 普通机构原生权限及共同阈值政策 call index。 / The native authority of ordinary institutions and the common threshold policy call index.
pub const PROPOSE_INSTITUTION_POLICY_CALL_INDEX: u8 = 11;
/// 注册局登记机构岗位和人员任职 call index。 / The registration bureau registers the position and personnel of the call index.
pub const REGISTER_INSTITUTION_ROLES_CALL_INDEX: u8 = 9;
/// 发起「新增机构自定义账户」提案 call index(公私权同为 7)。 / Launch the proposal of "New Institutional Custom Account" call index (public and private rights are 7).
pub const PROPOSE_ADD_INSTITUTION_ACCOUNT_CALL_INDEX: u8 = 7;
/// 发起「关闭机构自定义账户」提案 call index(公私权同为 1)。 / Launch the proposal of "closing institutional custom accounts" call index (public and private rights are 1).
pub const PROPOSE_CLOSE_INSTITUTION_CALL_INDEX: u8 = 1;

/// `propose_institution_governance` 完整参数。 / `propose_institution_governance` complete parameter.
///
/// 机构操作 = 发起管理员使用签名钱包直接冷签一笔普通 extrinsic;call 不嵌独立凭证 / Institutional operation = initiate the administrator to use the signature wallet to directly sign an ordinary extrinsic; call without embedding independent credentials
/// 签名/公钥/nonce/作用域,授权由 runtime 在 origin 处以 人员CID有效任职 + 岗位码校验。 / Signature/public key/nonce/scope, authorized by runtime at origin with personnel CID effective service + job code verification.
#[derive(Debug, Clone)]
pub struct ProposeInstitutionGovernanceArgs {
    pub is_private: bool,
    pub cid_number: Vec<u8>,
    /// `entitybase::InstitutionGovernanceAction` 的 SCALE 字节。 / SCALE byte of `entitybase::InstitutionGovernanceAction`.
    pub governance_action: Vec<u8>,
    pub institution_code: [u8; 4],
    pub actor_cid_number: Vec<u8>,
    /// 发起人当前任职的机构岗位码；runtime 据此校验业务提案权限。 / The position code of the promoter's current institution; runtime checks the business proposal authority accordingly.
    pub proposer_role_code: Vec<u8>,
}

/// 政策载荷复用Runtime共用类型；状态指纹绑定用户审阅的原机构状态。 / Policy load reuse Runtime shared type; status fingerprint binds the original institutional state reviewed by the user.
pub struct ProposeInstitutionPolicyArgs {
    pub is_private: bool,
    pub cid_number: Vec<u8>,
    pub action: entitybase::InstitutionPolicyAction,
    pub proposer_role_code: Vec<u8>,
    pub expected_state_hash: [u8; 32],
}

/// call11字段顺序必须与实际Runtime一致，不夹带其他机构或独立管理员名单。 / The order of call11 fields must be consistent with the actual Runtime, and the list of other institutions or independent administrators must not be included.
pub fn encode_propose_institution_policy(args: &ProposeInstitutionPolicyArgs) -> ChainCall {
    let pallet = if args.is_private {
        PRIVATE_MANAGE_PALLET_INDEX
    } else {
        PUBLIC_MANAGE_PALLET_INDEX
    };
    let mut call_data = vec![pallet, PROPOSE_INSTITUTION_POLICY_CALL_INDEX];
    call_data.extend(
        (
            &args.cid_number,
            &args.action,
            &args.proposer_role_code,
            args.expected_state_hash,
        )
            .encode(),
    );
    ChainCall {
        action: chain_action_code(pallet, PROPOSE_INSTITUTION_POLICY_CALL_INDEX),
        call_data,
    }
}

/// `register_institution_roles` 完整参数。 / `register_institution_roles` complete parameters.
///
/// 授权由 runtime 在 origin 处以 `can_register_institution_origin` 校验(签名者是注册局 / Authorization is verified by runtime at the origin with `can_register_institution_origin` (the signer is the registry
/// 有效任职人员 + 对目标机构有登记权),call 不嵌独立凭证签名/公钥/nonce/作用域。 / Effective employees + have the right to register with the target institution), call does not embed independent certificate signature/public key /nonce/scope.
#[derive(Debug, Clone)]
pub struct RegisterInstitutionRolesArgs {
    /// 由目标机构实际命名空间确定，UNIN不能仅按机构码选择公权pallet。 / Determined by the actual namespace of the target institution, UNIN cannot only select the public power pallet according to the institution code.
    pub is_private: bool,
    pub cid_number: Vec<u8>,
    pub action: entitybase::InstitutionRoleRegistration,
    pub institution_code: [u8; 4],
    pub actor_cid_number: Vec<u8>,
    /// 当前注册局操作人的任职岗位；由现有链端权限规则最终核验。 / The current position of the operator of the registry; finally verified by the existing chain authority rules.
    pub actor_role_code: Vec<u8>,
    pub expected_state_hash: [u8; 32],
    pub initial_threshold: Option<u32>,
}

/// `propose_add_institution_account` 完整参数(runtime call index 7)。 / `propose_add_institution_account` complete parameter (runtime call index 7).
///
/// 机构本机构任职人发起「新增自定义命名账户」内部投票提案。授权由 runtime 在 origin 处以 / The incumbents of the institution launched the internal voting proposal of "new custom named accounts". Authorization by runtime at origin
/// 人员CID有效任职(本机构管理员)+ `proposer_role_code` 岗位码校验;call 不嵌独立 / Personnel CID valid position (administrator of this institution) + `proposer_role_code` job code verification; call does not embed independent
/// 凭证/签名/公钥/nonce。真实命名空间决定pallet(公30/私31)，不按UNIN机构码猜测。 / Credential/signature/public key/nonce. The real namespace decides the pallet (public 30/private 31), not according to the UNIN institution code.
#[derive(Debug, Clone)]
pub struct ProposeAddInstitutionAccountArgs {
    pub is_private: bool,
    pub cid_number: Vec<u8>,
    /// 待新增账户名列表;字节与链端 `BoundedVec<AccountNameOf, MaxInstitutionAccounts>` 对齐。 / List of account names to be added; bytes are aligned with the chain `BoundedVec<AccountNameOf, MaxInstitutionAccounts>`.
    pub account_names: Vec<Vec<u8>>,
    pub proposer_role_code: Vec<u8>,
}

/// `propose_close_*_institution` 完整参数(runtime call index 1)。 / `propose_close_*_institution` complete parameter (runtime call index 1).
///
/// 机构本机构任职人发起「关闭自定义命名账户」内部投票提案。关闭执行时余额扫入 / The person in office of the institution launched an internal voting proposal to "close the custom name account". Turn off the execution and sweep in the balance
/// `beneficiary_account_id`(本端固定填本机构主账户),费用从费用账户扣。授权同上由 runtime / `beneficiary_account_id` (this terminal is fixed to fill in the main account of this institution), the fee is deducted from the fee account. Authorization is the same as above by runtime
/// 在 origin 处以 人员CID有效任职 + `proposer_role_code` 岗位码校验。 / At origin, the personnel CID is valid + `proposer_role_code` job code verification.
#[derive(Debug, Clone)]
pub struct ProposeCloseInstitutionArgs {
    pub is_private: bool,
    pub actor_cid_number: Vec<u8>,
    pub proposer_role_code: Vec<u8>,
    /// 待关闭账户的链上多签地址(32 字节 AccountId)。 / The multi-signing address (32-byte AccountId) of the account to be closed.
    pub institution_account_id: [u8; 32],
    /// 关闭后余额受益账户(32 字节 AccountId,本端固定为本机构主账户)。 / After closing the balance beneficiary account (32 bytes AccountId, this terminal is fixed as the main account of this institution).
    pub beneficiary_account_id: [u8; 32],
}

fn encode_bytes(out: &mut Vec<u8>, value: &[u8]) {
    out.extend(Compact(value.len() as u32).encode());
    out.extend_from_slice(value);
}

/// QR 链动作码：`(pallet_index << 8) | call_index`。 / QR chain action code: `(pallet_index << 8) | call_index`.
pub const fn chain_action_code(pallet_index: u8, call_index: u8) -> u16 {
    ((pallet_index as u16) << 8) | call_index as u16
}

/// 一条待冷签链调用。 / A pending cold signature chain call.
pub struct ChainCall {
    pub action: u16,
    pub call_data: Vec<u8>,
}

/// 复用Multisig原调用及原内部投票ABI，不新增钱包签名动作。
pub fn encode_funds_transfer(cid: &[u8], role: &[u8], source: [u8; 32], target: [u8; 32], amount: u128, remark: &[u8], safety: bool) -> ChainCall {
    let index = u8::from(safety);
    let mut call_data = vec![17, index];
    if safety { call_data.extend(cid.to_vec().encode()); call_data.extend(role.to_vec().encode()); }
    else { call_data.extend(Some(cid.to_vec()).encode()); call_data.extend(Some(role.to_vec()).encode()); }
    call_data.extend((source, target, amount, remark.to_vec()).encode());
    ChainCall { action: chain_action_code(17, index), call_data }
}

pub fn encode_funds_sweep(cid: &[u8], role: &[u8], source: [u8; 32], amount: u128) -> ChainCall {
    let mut call_data = vec![17, 2];
    call_data.extend((cid.to_vec(), role.to_vec(), source, amount).encode());
    ChainCall { action: chain_action_code(17, 2), call_data }
}

pub fn encode_funds_vote(proposal_id: u128, role: &[u8], approve: bool) -> ChainCall {
    let mut call_data = vec![20, 0];
    call_data.extend(proposal_id.encode());
    // InternalVoteTicketClaim::InstitutionRole，Personal分支编号0。
    call_data.push(1);
    call_data.extend((role.to_vec(), approve).encode());
    ChainCall { action: chain_action_code(20, 0), call_data }
}

/// 编码机构内部治理提案调用。字段顺序与 runtime call index 8 完全一致。 / Call for the internal governance proposal of the coding agency. The order of fields is exactly the same as that of runtime call index 8.
pub fn encode_propose_institution_governance(args: &ProposeInstitutionGovernanceArgs) -> ChainCall {
    let pallet_index = if args.is_private {
        PRIVATE_MANAGE_PALLET_INDEX
    } else {
        PUBLIC_MANAGE_PALLET_INDEX
    };
    let mut out = vec![pallet_index, PROPOSE_INSTITUTION_GOVERNANCE_CALL_INDEX];

    encode_bytes(&mut out, &args.cid_number);
    out.extend_from_slice(&args.governance_action);
    encode_bytes(&mut out, &args.actor_cid_number);
    encode_bytes(&mut out, &args.proposer_role_code);

    ChainCall {
        action: chain_action_code(pallet_index, PROPOSE_INSTITUTION_GOVERNANCE_CALL_INDEX),
        call_data: out,
    }
}

/// 复用统一治理action；call 9顺序为CID、action、办理机构、岗位、状态指纹、初始阈值。 / Reuse unified governance action; the order of call 9 is CID, action, processing agency, position, status fingerprint, initial threshold.
/// 状态冲突必须刷新后重新审阅签名，不能自动重建已签名载荷。 / The status conflict must be refreshed and re-reviewed, and the signed load cannot be automatically rebuilt.
pub fn encode_register_institution_roles(args: &RegisterInstitutionRolesArgs) -> ChainCall {
    let pallet_index = if args.is_private {
        PRIVATE_MANAGE_PALLET_INDEX
    } else {
        PUBLIC_MANAGE_PALLET_INDEX
    };
    let mut out = vec![pallet_index, REGISTER_INSTITUTION_ROLES_CALL_INDEX];

    encode_bytes(&mut out, &args.cid_number);
    out.extend(args.action.encode());
    encode_bytes(&mut out, &args.actor_cid_number);
    encode_bytes(&mut out, &args.actor_role_code);
    out.extend(args.expected_state_hash.encode());
    out.extend(args.initial_threshold.encode());

    ChainCall {
        action: chain_action_code(pallet_index, REGISTER_INSTITUTION_ROLES_CALL_INDEX),
        call_data: out,
    }
}

/// 编码「新增机构自定义账户」提案调用。字段顺序与 runtime call index 7 完全一致: / Coding "New Institution Custom Account" proposal call. The field order is exactly the same as runtime call index 7:
/// `cid_number` → `account_names: Vec<Vec<u8>>` → `proposer_role_code`。
pub fn encode_propose_add_institution_account(
    args: &ProposeAddInstitutionAccountArgs,
) -> ChainCall {
    let pallet_index = if args.is_private {
        PRIVATE_MANAGE_PALLET_INDEX
    } else {
        PUBLIC_MANAGE_PALLET_INDEX
    };
    let mut out = vec![pallet_index, PROPOSE_ADD_INSTITUTION_ACCOUNT_CALL_INDEX];

    encode_bytes(&mut out, &args.cid_number);
    // BoundedVec<AccountNameOf, _> 与 Vec<Vec<u8>> 的 SCALE 一致:Compact(个数) ++ 逐个 (Compact(长度) ++ 字节)。 / BoundedVec<AccountNameOf, _> is consistent with the SCALE of Vec<Vec<u8>>: Compact (number) ++ one by one (Compact (length) ++ bytes).
    out.extend(Compact(args.account_names.len() as u32).encode());
    for name in &args.account_names {
        encode_bytes(&mut out, name);
    }
    encode_bytes(&mut out, &args.proposer_role_code);

    ChainCall {
        action: chain_action_code(pallet_index, PROPOSE_ADD_INSTITUTION_ACCOUNT_CALL_INDEX),
        call_data: out,
    }
}

/// 编码「关闭机构自定义账户」提案调用。字段顺序与 runtime call index 1 完全一致: / Code "Close the institutional custom account" proposal call. The order of fields is exactly the same as runtime call index 1:
/// `actor_cid_number` → `proposer_role_code` → `institution_account_id` → `beneficiary_account_id`。
/// 两个 AccountId 均为 32 字节定长数组(SCALE 无长度前缀)。 / Both AccountIds are 32-byte fixed-length arrays (SCALE without length prefix).
pub fn encode_propose_close_institution(args: &ProposeCloseInstitutionArgs) -> ChainCall {
    let pallet_index = if args.is_private {
        PRIVATE_MANAGE_PALLET_INDEX
    } else {
        PUBLIC_MANAGE_PALLET_INDEX
    };
    let mut out = vec![pallet_index, PROPOSE_CLOSE_INSTITUTION_CALL_INDEX];

    encode_bytes(&mut out, &args.actor_cid_number);
    encode_bytes(&mut out, &args.proposer_role_code);
    out.extend_from_slice(&args.institution_account_id);
    out.extend_from_slice(&args.beneficiary_account_id);

    ChainCall {
        action: chain_action_code(pallet_index, PROPOSE_CLOSE_INSTITUTION_CALL_INDEX),
        call_data: out,
    }
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
#[path = "../tests/institutions_chain_call.rs"]
mod tests;
