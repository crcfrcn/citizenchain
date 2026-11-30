//! 定义稳定业务动作和受保护机构岗位的固定权限目录。 / Define the fixed permission directory for stable business actions and positions in protected institutions.

extern crate alloc;

use alloc::{vec, vec::Vec};

use primitives::{
    cid::{
        country::citizenchain::{
            is_citizenchain_foundation_identity, ROLE_CODE_GENESIS_PRODUCT_MANAGER,
            ROLE_CODE_GENESIS_PROGRAMMER,
        },
        code::{InstitutionCode, FRG, FSC, NJD, NRC, PRB, PRC, PROVINCE_CODE_INFOS},
    },
    governance_skeleton::{
        fixed_institution_by_identity, fixed_role_seats_by_identity,
        province_commissioner_role_code, ROLE_CODE_CHIEF_JUSTICE, ROLE_CODE_COMMITTEE_MEMBER,
        ROLE_CODE_CONSTITUTION_GUARD, ROLE_CODE_DEPUTY_CHIEF_JUSTICE, ROLE_CODE_DIRECTOR,
        ROLE_CODE_JUSTICE,
    },
    institution_constraints::ROLE_CODE_LEGAL_REPRESENTATIVE,
};

use crate::RolePermissionOperation;

pub const MODULE_PUBLIC_MANAGE: &[u8] = b"pub-mgmt";
pub const MODULE_PRIVATE_MANAGE: &[u8] = b"pri-mgmt";
pub const MODULE_RUNTIME_UPGRADE: &[u8] = b"rt-upg";
pub const MODULE_RESOLUTION_ISSUANCE: &[u8] = b"res-iss";
pub const MODULE_RESOLUTION_DESTROY: &[u8] = b"res-dst";
pub const MODULE_GRANDPA_KEY_CHANGE: &[u8] = b"gra-key";
pub const MODULE_MULTISIG: &[u8] = b"multisig";
pub const MODULE_ONCHAIN_ISSUANCE: &[u8] = b"onc-iss";
pub const MODULE_OFFCHAIN: &[u8] = b"offchain";
pub const MODULE_LEGISLATION_YUAN: &[u8] = b"leg-yuan";
pub const MODULE_SQUARE_SUBSCRIPTION: &[u8] = b"sqr-sub";
/// 第 7 步接入投票前先冻结公民身份业务标签，禁止复用为其它业务。 / Freeze the citizen-identity business tag before voting integration in step 7; do not reuse it for other business operations.
pub const MODULE_CITIZEN_IDENTITY: &[u8] = b"cit-id";
/// 第 7 步接入投票前先冻结地址登记业务标签，禁止复用为其它业务。 / Freeze the address-registration business tag before voting integration in step 7; do not reuse it for other business operations.
pub const MODULE_ADDRESS_REGISTRY: &[u8] = b"addr-reg";
/// 第 6 步原子机构登记模块的预留稳定标签。 / The reserved stable tag for the atomic institution-registration module in step 6.
pub const MODULE_INSTITUTION_REGISTRATION: &[u8] = b"ins-reg";

/// 普通机构关闭；受保护创世机构仍由业务模块固定拒绝。 / Ordinary institution closure; the business module continues to reject closure of protected genesis institutions.
pub const ACTION_INSTITUTION_CLOSE: u32 = 2;
pub const ACTION_INSTITUTION_GOVERNANCE: u32 = 3;
pub const ACTION_RUNTIME_UPGRADE: u32 = 0;
pub const ACTION_RESOLUTION_ISSUANCE: u32 = 0;
pub const ACTION_RESOLUTION_DESTROY: u32 = 0;
/// GRANDPA 验证密钥丢失后的机构内部投票恢复。 / The internal voting of the institution is restored after the GRANDPA verification key is lost.
pub const ACTION_GRANDPA_KEY_EMERGENCY_RECOVERY: u32 = 0;
/// GRANDPA 验证密钥仍可用时，由本机构单个委员直接发起的双密钥签名更换。 / A dual-key-signed key replacement initiated directly by one of the institution's members while the GRANDPA verification key remains usable.
pub const ACTION_GRANDPA_KEY_ROTATION: u32 = 1;
pub const ACTION_MULTISIG_TRANSFER: u32 = 0;
pub const ACTION_SAFETY_FUND_TRANSFER: u32 = 1;
pub const ACTION_FEE_SWEEP_TO_MAIN: u32 = 2;
pub const ACTION_ONCHAIN_ASSET_ISSUE: u32 = 0;
pub const ACTION_ONCHAIN_ASSET_MINT: u32 = 1;
pub const ACTION_ONCHAIN_ASSET_BURN: u32 = 2;
pub const ACTION_ONCHAIN_ASSET_CLOSE: u32 = 3;
pub const ACTION_ONCHAIN_ASSET_TRANSFER: u32 = 4;
pub const ACTION_MONITOR_FREEZE: u32 = 10;
pub const ACTION_MONITOR_UNFREEZE: u32 = 11;
pub const ACTION_MONITOR_CONFISCATE: u32 = 12;
pub const ACTION_MONITOR_FORCE_TRANSFER: u32 = 13;
pub const ACTION_MONITOR_FORCE_CLOSE: u32 = 14;
pub const ACTION_OFFCHAIN_SUBMIT_BATCH: u32 = 34;
pub const ACTION_OFFCHAIN_PROPOSE_FEE_RATE: u32 = 40;
pub const ACTION_OFFCHAIN_REGISTER_BANK: u32 = 50;
pub const ACTION_OFFCHAIN_UPDATE_BANK_ENDPOINT: u32 = 51;
pub const ACTION_OFFCHAIN_UNREGISTER_BANK: u32 = 52;
pub const ACTION_ENACT_LAW: u32 = 0;
pub const ACTION_AMEND_LAW: u32 = 1;
pub const ACTION_REPEAL_LAW: u32 = 2;
pub const ACTION_PLATFORM_PRICE: u32 = 5;
pub const ACTION_REGISTER_VOTING_IDENTITY: u32 = 0;
pub const ACTION_UPGRADE_CANDIDATE_IDENTITY: u32 = 1;
pub const ACTION_UPDATE_VOTING_IDENTITY: u32 = 2;
pub const ACTION_UPDATE_CANDIDATE_IDENTITY: u32 = 3;
pub const ACTION_REVOKE_IDENTITY: u32 = 4;
pub const ACTION_OCCUPY_CID: u32 = 6;
pub const ACTION_REGISTRAR_REBIND_CID: u32 = 7;
pub const ACTION_REVOKE_CID: u32 = 8;
pub const ACTION_SET_ADDRESS_CATALOG: u32 = 0;
pub const ACTION_SET_ADDRESS_NAME: u32 = 1;
pub const ACTION_REMOVE_ADDRESS_NAME: u32 = 2;
pub const ACTION_SET_ADDRESS: u32 = 3;
pub const ACTION_REMOVE_ADDRESS: u32 = 4;
pub const ACTION_REGISTER_INSTITUTION: u32 = 0;

/// 普通机构自治边界：真实法人CID，排除既有固定治理、国家单例、FSC和基金会。 / Boundary of autonomy of ordinary institutions: CID, a real legal person, excluding existing fixed governance, national single cases, FSC and foundations.
/// 固定岗位、阈值及FRG分组继续使用原制度，不随普通政策调整。 / Fixed positions, thresholds and FRG groups continue to use the original system and will not be adjusted according to the general policy.
pub fn is_ordinary_institution(institution_code: InstitutionCode, cid_number: &[u8]) -> bool {
    let Ok(parts) = primitives::cid::number::parse_cid_number_parts_bytes(cid_number) else {
        return false;
    };
    parts.institution == institution_code
        && (primitives::cid::code::is_public_legal_code(&institution_code)
            || primitives::cid::code::is_private_legal_code(&institution_code))
        && institution_code != FSC
        && fixed_institution_by_identity(institution_code, cid_number).is_none()
        && primitives::institution_constraints::singleton_by_identity(institution_code, cid_number)
            .is_none()
        && !is_citizenchain_foundation_identity(institution_code, cid_number)
}

/// 不带机构主体的固定权限模板；创世写入时由 entity 补齐准确 CID 和岗位码。 / There is no fixed permission template for the main body of the institution; when the creation is written, the entity completes the accurate CID and job code.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FixedRolePermissionSpec {
    pub module_tag: &'static [u8],
    pub action_code: u32,
    pub operation: RolePermissionOperation,
}

fn push_permission(
    out: &mut Vec<FixedRolePermissionSpec>,
    module_tag: &'static [u8],
    action_code: u32,
    operation: RolePermissionOperation,
) {
    out.push(FixedRolePermissionSpec {
        module_tag,
        action_code,
        operation,
    });
}

fn push_both(out: &mut Vec<FixedRolePermissionSpec>, module_tag: &'static [u8], action_code: u32) {
    push_permission(
        out,
        module_tag,
        action_code,
        RolePermissionOperation::Propose,
    );
    push_permission(out, module_tag, action_code, RolePermissionOperation::Vote);
}

fn push_actions_both(
    out: &mut Vec<FixedRolePermissionSpec>,
    module_tag: &'static [u8],
    action_codes: &[u32],
) {
    for action_code in action_codes {
        push_both(out, module_tag, *action_code);
    }
}

/// 返回准确创世机构固定岗位的永久权限。 / Return the permanent authority of the fixed position of the accurate creation agency.
///
/// 返回空数组有两种合法含义：该岗位固定为空权限，或输入不是受保护创世固定岗位。 / Returning an empty array has two legal meanings: the position is fixed as an empty authority, or the input is not a protected Genesis fixed position.
/// 调用方必须先用共享固定岗位规格确认岗位身份，不能把空数组当作一般岗位判断依据。 / Callers must first establish role identity using the shared fixed-role specification; an empty array is not evidence that a role is ordinary.
pub fn fixed_role_permission_specs(
    institution_code: InstitutionCode,
    cid_number: &[u8],
    role_code: &[u8],
) -> Vec<FixedRolePermissionSpec> {
    // 联邦安全局(FSC):唯一持有「联邦公民安全基金」的机构。给该局的法定代表人与 / Federal Security Agency (FSC): The only institution holding the "Federal Citizens' Safety Fund". To the legal representative of the bureau and
    // 局长两岗授「多签转账」Propose+Vote,使其经内部投票从该基金转出(选民=两岗、 / The Director'S Two Posts Granted "Multi-Sign Transfer" Proposal + Vote, So That It Can Be Transferred Out Of The Fund Through Internal Voting (Voters = Two Posts,
    // 票据 2,严格过半阈值 2)。机构码严格限定为 FSC,不外溢到其它机构的同名岗位。 / Bill 2, strictly more than half the threshold 2). The institution code is strictly limited to FSC, and does not spill over to the positions of the same name in other institutions.
    if institution_code == FSC
        && (role_code == ROLE_CODE_LEGAL_REPRESENTATIVE || role_code == ROLE_CODE_DIRECTOR)
    {
        let mut out = Vec::new();
        push_both(&mut out, MODULE_MULTISIG, ACTION_MULTISIG_TRANSFER);
        return out;
    }

    // 法律行政签署和三人会签都属于原法律动作的 Vote 权限。LR 是所有机构 / Legal administrative signing and three-person signing both belong to the Vote authority of the original legal action. LR is all institutions.
    // 唯一固定岗位；这里只给承担法定签署职责的机构码配置权限，不把权限扩大到 / The only fixed position; here, only the agency code allocation authority that undertakes the statutory signing responsibilities is given, and the authority is not expanded to
    // 其它机构的 LR，也不预建尚未依法组成的议员、参议员或委员岗位。 / LRs of other institutions do not pre-est up posts of parliamentarians, senators or members who have not been formed according to law.
    if role_code == ROLE_CODE_LEGAL_REPRESENTATIVE
        && legislation_legal_representative_code(institution_code)
    {
        let mut out = Vec::new();
        for action_code in [ACTION_ENACT_LAW, ACTION_AMEND_LAW, ACTION_REPEAL_LAW] {
            push_permission(
                &mut out,
                MODULE_LEGISLATION_YUAN,
                action_code,
                RolePermissionOperation::Vote,
            );
        }
        return out;
    }

    let is_public_fixed = fixed_institution_by_identity(institution_code, cid_number).is_some();
    let is_technology = is_citizenchain_foundation_identity(institution_code, cid_number);
    if !is_public_fixed && !is_technology {
        return Vec::new();
    }

    // 普通受保护公权机构的 LR 永久为空权限；基金会 LR 是准确 CID 的独立规格。 / The LR of the general protected public authority is permanently empty; the foundation LR is an independent specification of accurate CID.
    if role_code == ROLE_CODE_LEGAL_REPRESENTATIVE && !is_technology {
        return Vec::new();
    }

    let mut out = Vec::new();
    match institution_code {
        NRC if role_code == ROLE_CODE_COMMITTEE_MEMBER => {
            push_both(
                &mut out,
                MODULE_PUBLIC_MANAGE,
                ACTION_INSTITUTION_GOVERNANCE,
            );
            push_both(&mut out, MODULE_RUNTIME_UPGRADE, ACTION_RUNTIME_UPGRADE);
            push_both(
                &mut out,
                MODULE_RESOLUTION_ISSUANCE,
                ACTION_RESOLUTION_ISSUANCE,
            );
            push_both(
                &mut out,
                MODULE_RESOLUTION_DESTROY,
                ACTION_RESOLUTION_DESTROY,
            );
            push_both(
                &mut out,
                MODULE_GRANDPA_KEY_CHANGE,
                ACTION_GRANDPA_KEY_EMERGENCY_RECOVERY,
            );
            push_permission(
                &mut out,
                MODULE_GRANDPA_KEY_CHANGE,
                ACTION_GRANDPA_KEY_ROTATION,
                RolePermissionOperation::Propose,
            );
            push_actions_both(
                &mut out,
                MODULE_MULTISIG,
                &[
                    ACTION_MULTISIG_TRANSFER,
                    ACTION_SAFETY_FUND_TRANSFER,
                    ACTION_FEE_SWEEP_TO_MAIN,
                ],
            );
            push_actions_both(
                &mut out,
                MODULE_ONCHAIN_ISSUANCE,
                &[
                    ACTION_MONITOR_FREEZE,
                    ACTION_MONITOR_UNFREEZE,
                    ACTION_MONITOR_CONFISCATE,
                    ACTION_MONITOR_FORCE_TRANSFER,
                    ACTION_MONITOR_FORCE_CLOSE,
                ],
            );
        }
        PRC if role_code == ROLE_CODE_COMMITTEE_MEMBER => {
            push_both(
                &mut out,
                MODULE_PUBLIC_MANAGE,
                ACTION_INSTITUTION_GOVERNANCE,
            );
            // 协议升级与决议发行相同，由 NRC + 43 个 PRC 委员岗位共同拥有。 / The upgrade of the agreement is the same as the issuance of the resolution, which is jointly owned by NRC + 43 PRC members.
            push_both(&mut out, MODULE_RUNTIME_UPGRADE, ACTION_RUNTIME_UPGRADE);
            push_both(
                &mut out,
                MODULE_RESOLUTION_ISSUANCE,
                ACTION_RESOLUTION_ISSUANCE,
            );
            push_both(
                &mut out,
                MODULE_RESOLUTION_DESTROY,
                ACTION_RESOLUTION_DESTROY,
            );
            push_both(
                &mut out,
                MODULE_GRANDPA_KEY_CHANGE,
                ACTION_GRANDPA_KEY_EMERGENCY_RECOVERY,
            );
            push_permission(
                &mut out,
                MODULE_GRANDPA_KEY_CHANGE,
                ACTION_GRANDPA_KEY_ROTATION,
                RolePermissionOperation::Propose,
            );
            push_actions_both(
                &mut out,
                MODULE_MULTISIG,
                &[ACTION_MULTISIG_TRANSFER, ACTION_FEE_SWEEP_TO_MAIN],
            );
        }
        PRB if role_code == ROLE_CODE_DIRECTOR => {
            push_both(
                &mut out,
                MODULE_PUBLIC_MANAGE,
                ACTION_INSTITUTION_GOVERNANCE,
            );
            // 协议升级与决议发行使用同一联合投票主体：PRB 董事仅参与投票，不能发起。 / Protocol upgrades and resolution issuance share the same joint-voting participants: PRB directors may vote but cannot initiate proposals.
            push_permission(
                &mut out,
                MODULE_RUNTIME_UPGRADE,
                ACTION_RUNTIME_UPGRADE,
                RolePermissionOperation::Vote,
            );
            push_permission(
                &mut out,
                MODULE_RESOLUTION_ISSUANCE,
                ACTION_RESOLUTION_ISSUANCE,
                RolePermissionOperation::Vote,
            );
            push_both(
                &mut out,
                MODULE_RESOLUTION_DESTROY,
                ACTION_RESOLUTION_DESTROY,
            );
            push_actions_both(
                &mut out,
                MODULE_MULTISIG,
                &[ACTION_MULTISIG_TRANSFER, ACTION_FEE_SWEEP_TO_MAIN],
            );
        }
        NJD if role_code == ROLE_CODE_CHIEF_JUSTICE => {
            push_both(
                &mut out,
                MODULE_PUBLIC_MANAGE,
                ACTION_INSTITUTION_GOVERNANCE,
            );
        }
        NJD if role_code == ROLE_CODE_DEPUTY_CHIEF_JUSTICE || role_code == ROLE_CODE_JUSTICE => {
            push_permission(
                &mut out,
                MODULE_PUBLIC_MANAGE,
                ACTION_INSTITUTION_GOVERNANCE,
                RolePermissionOperation::Vote,
            );
        }
        NJD if role_code == ROLE_CODE_CONSTITUTION_GUARD => {
            push_permission(
                &mut out,
                MODULE_PUBLIC_MANAGE,
                ACTION_INSTITUTION_GOVERNANCE,
                RolePermissionOperation::Vote,
            );
            push_permission(
                &mut out,
                MODULE_LEGISLATION_YUAN,
                ACTION_AMEND_LAW,
                RolePermissionOperation::Vote,
            );
        }
        FRG if fixed_role_seats_by_identity(institution_code, cid_number, role_code).is_some() => {
            push_both(
                &mut out,
                MODULE_PUBLIC_MANAGE,
                ACTION_INSTITUTION_GOVERNANCE,
            );
            push_both(
                &mut out,
                MODULE_INSTITUTION_REGISTRATION,
                ACTION_REGISTER_INSTITUTION,
            );
            push_actions_both(
                &mut out,
                MODULE_CITIZEN_IDENTITY,
                &[
                    ACTION_REGISTER_VOTING_IDENTITY,
                    ACTION_UPGRADE_CANDIDATE_IDENTITY,
                    ACTION_UPDATE_VOTING_IDENTITY,
                    ACTION_UPDATE_CANDIDATE_IDENTITY,
                    ACTION_REVOKE_IDENTITY,
                    ACTION_OCCUPY_CID,
                    ACTION_REGISTRAR_REBIND_CID,
                    ACTION_REVOKE_CID,
                ],
            );
            push_actions_both(
                &mut out,
                MODULE_ADDRESS_REGISTRY,
                &[
                    ACTION_SET_ADDRESS_CATALOG,
                    ACTION_SET_ADDRESS_NAME,
                    ACTION_REMOVE_ADDRESS_NAME,
                    ACTION_SET_ADDRESS,
                    ACTION_REMOVE_ADDRESS,
                ],
            );
        }
        _ if is_technology && role_code == ROLE_CODE_LEGAL_REPRESENTATIVE => {
            push_both(
                &mut out,
                MODULE_PRIVATE_MANAGE,
                ACTION_INSTITUTION_GOVERNANCE,
            );
            push_permission(
                &mut out,
                MODULE_SQUARE_SUBSCRIPTION,
                ACTION_PLATFORM_PRICE,
                RolePermissionOperation::Vote,
            );
        }
        _ if is_technology && role_code == ROLE_CODE_GENESIS_PRODUCT_MANAGER => {
            push_both(
                &mut out,
                MODULE_PRIVATE_MANAGE,
                ACTION_INSTITUTION_GOVERNANCE,
            );
            push_both(&mut out, MODULE_SQUARE_SUBSCRIPTION, ACTION_PLATFORM_PRICE);
        }
        _ if is_technology && role_code == ROLE_CODE_GENESIS_PROGRAMMER => {
            push_both(
                &mut out,
                MODULE_PRIVATE_MANAGE,
                ACTION_INSTITUTION_GOVERNANCE,
            );
            push_permission(
                &mut out,
                MODULE_SQUARE_SUBSCRIPTION,
                ACTION_PLATFORM_PRICE,
                RolePermissionOperation::Vote,
            );
        }
        _ => {}
    }
    out
}

/// 需要承担法律行政签署或国家/省级三人会签的机构码。 / It is necessary to undertake the legal administrative signature or the institutional code signed by the national/provincial three-person meeting.
fn legislation_legal_representative_code(institution_code: InstitutionCode) -> bool {
    matches!(
        institution_code,
        code if code == *b"PRS\0"
            || code == *b"NLG\0"
            || code == *b"NRP\0"
            || code == *b"NSN\0"
            || code == *b"NED\0"
            || code == *b"PGV\0"
            || code == *b"PLG\0"
            || code == *b"PRP\0"
            || code == *b"PSN\0"
            || code == *b"CGOV"
    )
}

/// 立法机构 CID 顶层能力白名单。 / Legislative body CID top-level capability white list.
///
/// 岗位码仍由各机构依法创建并写入权限；这里只回答该机构类型能否拥有权限，不能 / The job code is still created by each institution according to law and written into the authority; here only the answer is whether the type of institution can have the authority, not
/// 代替 `InstitutionRolePermissions`，也不能让普通 admins 自动取得任何能力。 / This must not replace InstitutionRolePermissions or automatically grant any capability to ordinary admins.
pub fn legislation_institution_capability_allows(
    institution_code: InstitutionCode,
    module_tag: &[u8],
    action_code: u32,
    operation: RolePermissionOperation,
) -> bool {
    if module_tag != MODULE_LEGISLATION_YUAN
        || !matches!(
            action_code,
            ACTION_ENACT_LAW | ACTION_AMEND_LAW | ACTION_REPEAL_LAW
        )
    {
        return false;
    }
    match operation {
        RolePermissionOperation::Propose => matches!(
            institution_code,
            code if code == *b"NRP\0"
                || code == *b"NED\0"
                || code == *b"PRP\0"
                || code == *b"CSLF"
                || code == *b"CEDU"
                || code == *b"CLEG"
        ),
        RolePermissionOperation::Vote => {
            legislation_legal_representative_code(institution_code)
                || matches!(
                    institution_code,
                    code if code == *b"CLEG"
                        || (code == NJD && action_code == ACTION_AMEND_LAW)
                )
        }
    }
}

/// 普通市注册局可配置的登记业务能力；不创建岗位、权限或任职。 / The registration business capacity that can be configured by the ordinary municipal registration bureau; do not create positions, permissions or positions.
///
/// 这里只开放直接办理动作的 Propose 能力。FRG 继续使用固定机构目录； / Only the Propose ability to directly handle the action is open here. FRG continues to use the directory of fixed institutions;
/// 实际业务仍须校验机构存在性、具体岗位权限、有效任职与办理辖区。 / The actual business still needs to verify the existence of the institution, the specific position authority, the effective position and the jurisdiction.
pub fn registry_institution_capability_allows(
    institution_code: InstitutionCode,
    cid_number: &[u8],
    module_tag: &[u8],
    action_code: u32,
    operation: RolePermissionOperation,
) -> bool {
    if institution_code != *b"CREG" || operation != RolePermissionOperation::Propose {
        return false;
    }
    let Ok(parts) = primitives::cid::number::parse_cid_number_parts_bytes(cid_number) else {
        return false;
    };
    if parts.institution != institution_code {
        return false;
    }
    let Ok((_, city)) = primitives::cid::number::cid_scope_codes(cid_number) else {
        return false;
    };
    if city == *b"000" {
        return false;
    }
    match module_tag {
        MODULE_CITIZEN_IDENTITY => matches!(
            action_code,
            ACTION_REGISTER_VOTING_IDENTITY
                | ACTION_UPGRADE_CANDIDATE_IDENTITY
                | ACTION_UPDATE_VOTING_IDENTITY
                | ACTION_UPDATE_CANDIDATE_IDENTITY
                | ACTION_REVOKE_IDENTITY
                | ACTION_OCCUPY_CID
                | ACTION_REGISTRAR_REBIND_CID
                | ACTION_REVOKE_CID
        ),
        MODULE_ADDRESS_REGISTRY => matches!(
            action_code,
            ACTION_SET_ADDRESS_NAME
                | ACTION_REMOVE_ADDRESS_NAME
                | ACTION_SET_ADDRESS
                | ACTION_REMOVE_ADDRESS
        ),
        MODULE_INSTITUTION_REGISTRATION => action_code == ACTION_REGISTER_INSTITUTION,
        _ => false,
    }
}

/// 固定创世机构 CID 顶层能力白名单。 / Fixed creation institution CID top-level capability white list.
///
/// 固定岗位权限必须是本白名单的子集。动态岗位后续需要新增业务时，应先由对应业务步骤 / The fixed position authority must be a subset of this white list. When the dynamic position needs to add new business in the future, the corresponding business steps should be followed first.
/// 明确扩展 CID 顶层能力，再创建新岗位；不得借此函数给固定岗位追加权限。 / Explicitly extend the CID's top-level capabilities before creating a new role; do not use this function to add permissions to fixed roles.
pub fn fixed_institution_capability_allows(
    institution_code: InstitutionCode,
    cid_number: &[u8],
    module_tag: &[u8],
    action_code: u32,
    operation: RolePermissionOperation,
) -> bool {
    let role_codes: Vec<Vec<u8>> = match institution_code {
        NRC | PRC => vec![ROLE_CODE_COMMITTEE_MEMBER.to_vec()],
        PRB => vec![ROLE_CODE_DIRECTOR.to_vec()],
        NJD => vec![
            ROLE_CODE_CONSTITUTION_GUARD.to_vec(),
            ROLE_CODE_CHIEF_JUSTICE.to_vec(),
            ROLE_CODE_DEPUTY_CHIEF_JUSTICE.to_vec(),
            ROLE_CODE_JUSTICE.to_vec(),
        ],
        FRG => PROVINCE_CODE_INFOS
            .iter()
            .map(|province| province_commissioner_role_code(province.province_code))
            .collect(),
        _ if legislation_legal_representative_code(institution_code) => {
            vec![ROLE_CODE_LEGAL_REPRESENTATIVE.to_vec()]
        }
        _ if is_citizenchain_foundation_identity(institution_code, cid_number) => vec![
            ROLE_CODE_LEGAL_REPRESENTATIVE.to_vec(),
            ROLE_CODE_GENESIS_PRODUCT_MANAGER.to_vec(),
            ROLE_CODE_GENESIS_PROGRAMMER.to_vec(),
        ],
        // 联邦安全局:LR + 局长两岗持有多签转账能力,用于经内部投票从联邦公民安全基金转出。 / Federal Security Agency: LR + Director Lianggang has the ability to transfer multiple signatures, which is used to transfer from the federal citizen safety fund through internal voting.
        FSC => vec![
            ROLE_CODE_LEGAL_REPRESENTATIVE.to_vec(),
            ROLE_CODE_DIRECTOR.to_vec(),
        ],
        _ => Vec::new(),
    };
    role_codes.into_iter().any(|role_code| {
        fixed_role_permission_specs(institution_code, cid_number, &role_code)
            .into_iter()
            .any(|permission| {
                permission.module_tag == module_tag
                    && permission.action_code == action_code
                    && permission.operation == operation
            })
    })
}
