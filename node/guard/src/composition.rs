//! 核对受保护机构实体、岗位容量和人员CID任职结构。 / Check the entity, job capacity and personnel CID service structure of the protected institution.

use codec::Decode;
use codec::Encode;
#[cfg(test)]
use entitybase::InstitutionAssignment;
use entitybase::InstitutionAssignmentStatus;
#[cfg(test)]
use entitybase::InstitutionRole;
use entitybase::InstitutionRoleStatus;
use primitives::institution_constraints::member_composition_specs;
use primitives::institution_constraints::MemberCompositionSpec;
use std::collections::BTreeMap;
use std::collections::BTreeSet;

const INTERNAL_VOTE_PALLET: &[u8] = b"InternalVote";

const VOTING_ENGINE_PALLET: &[u8] = b"VotingEngine";

type DecodedInstitution = entitybase::InstitutionInfo<u32, Vec<u8>, Vec<u8>>;

#[cfg(test)]
type DecodedRole = InstitutionRole<Vec<u8>, Vec<u8>, Vec<u8>>;

#[cfg(test)]
type DecodedAssignment = InstitutionAssignment<Vec<u8>, Vec<u8>, Vec<u8>>;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum CompositionState {
    Unconstituted,
    Constituted,
}

#[derive(Debug, Eq, PartialEq)]
pub(crate) enum GuardError {
    PartialUnconstitutedState([u8; 4]),
    InstitutionDecodeFailed([u8; 4]),
    InstitutionIdentityChanged([u8; 4]),
    PersonCidInvalid([u8; 4]),
    MemberRoleDecodeFailed([u8; 4]),
    MemberRoleChanged([u8; 4]),
    AssignmentsDecodeFailed([u8; 4]),
    PermissionsChanged([u8; 4]),
    MemberCountOutOfRange {
        code: [u8; 4],
        min: u32,
        max: u32,
        found: u32,
    },
    AssignmentChanged([u8; 4]),
    DuplicateMember([u8; 4]),
    ConstitutedBodyRemoved([u8; 4]),
    ThresholdKeyMalformed,
    ProposalKeyMalformed,
    ThresholdDecodeFailed,
    ProposalDecodeFailed,
    FixedThresholdMissing([u8; 4]),
    FixedThresholdChanged {
        code: [u8; 4],
        expected: u32,
        found: u32,
    },
    RuntimeUpgradeVoteKeysMissing,
    MigrationTransitionInvalid([u8; 4]),
}

fn decode_exact<T: Decode>(raw: &[u8]) -> Result<T, ()> {
    let mut input = raw;
    let value = T::decode(&mut input).map_err(|_| ())?;
    if !input.is_empty() {
        return Err(());
    }
    Ok(value)
}

/// 只读取投票引擎提案稳定分类前缀，不解码业务字段，避免把普通提案完整布局冻结进 NodeGuard。 / Read only the voting-engine proposal's stable classification prefix, without decoding business fields, so NodeGuard does not freeze the complete layout of ordinary proposals.
fn proposal_internal_code(raw: &[u8]) -> Result<Option<[u8; 4]>, GuardError> {
    let mut input = raw;
    u8::decode(&mut input)
        .map_err(|_| crate::guard::national_body_composition::GuardError::ProposalDecodeFailed)?;
    u8::decode(&mut input)
        .map_err(|_| crate::guard::national_body_composition::GuardError::ProposalDecodeFailed)?;
    u8::decode(&mut input)
        .map_err(|_| crate::guard::national_body_composition::GuardError::ProposalDecodeFailed)?;
    Option::<[u8; 4]>::decode(&mut input)
        .map_err(|_| crate::guard::national_body_composition::GuardError::ProposalDecodeFailed)
}

#[cfg(test)]
fn composition_state<F>(
    spec: &MemberCompositionSpec,
    read: &F,
) -> Result<CompositionState, GuardError>
where
    F: Fn(&[u8]) -> Option<Vec<u8>>,
{
    composition_state_with_layout(spec, read, &|_| false)
}

fn composition_state_with_layout<F, L>(
    spec: &MemberCompositionSpec,
    read: &F,
    legacy: &L,
) -> Result<CompositionState, GuardError>
where
    F: Fn(&[u8]) -> Option<Vec<u8>>,
    L: Fn(&[u8]) -> bool,
{
    let [institution_key, role_key, assignments_key, permission_key] =
        storage_key::composition_keys(spec);
    let institution = read(&institution_key);
    let role = read(&role_key);
    let rows = read(&assignments_key);
    let permissions = read(&permission_key);
    if institution.is_none() && role.is_none() && rows.is_none() && permissions.is_none() {
        return Ok(CompositionState::Unconstituted);
    }
    let Some(institution) = institution else {
        return Err(GuardError::PartialUnconstitutedState(spec.institution.code));
    };
    let institution: DecodedInstitution = decode_exact(&institution)
        .map_err(|_| GuardError::InstitutionDecodeFailed(spec.institution.code))?;
    if institution.institution_code != spec.institution.code {
        return Err(GuardError::InstitutionIdentityChanged(
            spec.institution.code,
        ));
    }
    // 创世先登记机构与法代岗位；成员岗位尚未建立时仍是合法的未组成状态。 / The establishment of the first registration agency and the legal position; the member position is still legal and uncomposed when it has not been established.
    // 任职或权限已经存在却没有对应岗位，仍按孤立数据拒绝。 / If the position or authority already exists but there is no corresponding position, it is still rejected according to isolated data.
    if role.is_none() && rows.is_none() && permissions.is_none() {
        return Ok(CompositionState::Unconstituted);
    }
    let Some(role) = role else {
        return Err(GuardError::PartialUnconstitutedState(spec.institution.code));
    };
    let role = runtime::guard_role(&role, legacy(&role_key))
        .map_err(|_| GuardError::MemberRoleDecodeFailed(spec.institution.code))?;
    if role.cid_number != spec.institution.cid_number.as_bytes()
        || role.role_code != spec.role_code
        || role.role_name != spec.role_name
        || role.role_status != InstitutionRoleStatus::Active
        || role.seats != spec.max_members
    {
        return Err(GuardError::MemberRoleChanged(spec.institution.code));
    }
    let permissions: Vec<entitybase::RoleBusinessPermission<Vec<u8>, Vec<u8>, Vec<u8>>> =
        permissions
            .map(|raw| decode_exact(&raw))
            .transpose()
            .map_err(|_| GuardError::PermissionsChanged(spec.institution.code))?
            .unwrap_or_default();
    let mut permission_keys = BTreeSet::new();
    if permissions.iter().any(|p| {
        p.role_subject.cid_number != role.cid_number
            || p.role_subject.role_code != role.role_code
            || !permission_keys.insert(p.encode())
    }) {
        return Err(GuardError::PermissionsChanged(spec.institution.code));
    }
    // 各业务的具体发起和表决权限仍由所属Runtime入口按同一RoleSubject裁决。 / The specific initiation and voting authority of each business is still decided by the Runtime entrance according to the same RoleSubject.
    // ValueQuery的缺失任职键就是空任职；机构资料和规则岗位必须真实存在。 / The missing position key of ValueQuery is empty position; institutional information and rule positions must be real.
    let assignments = rows
        .map(|raw| runtime::guard_assignments(&raw, legacy(&assignments_key)))
        .transpose()
        .map_err(|_| GuardError::AssignmentsDecodeFailed(spec.institution.code))?
        .unwrap_or_default();
    if assignments.is_empty() {
        return Ok(CompositionState::Unconstituted);
    }
    let found = assignments.len() as u32;
    if found < spec.min_members || found > spec.max_members {
        return Err(GuardError::MemberCountOutOfRange {
            code: spec.institution.code,
            min: spec.min_members,
            max: spec.max_members,
            found,
        });
    }
    let mut members = BTreeSet::new();
    for a in assignments {
        if a.cid_number != spec.institution.cid_number.as_bytes()
            || a.role_code != spec.role_code
            || a.status != InstitutionAssignmentStatus::Active
            || (if role.term_required {
                a.term_start == 0 || a.term_end < a.term_start
            } else {
                a.term_start != 0 || a.term_end != 0
            })
        {
            return Err(GuardError::AssignmentChanged(spec.institution.code));
        }
        if let runtime::MigrationPerson::Cid(cid) = &a.person {
            if !std::str::from_utf8(cid).is_ok_and(|s| s.trim() == s)
                || !primitives::cid::number::parse_cid_number_parts_bytes(cid)
                    .is_ok_and(|p| p.institution == *b"CTZN")
            {
                return Err(GuardError::PersonCidInvalid(spec.institution.code));
            }
        }
        if !members.insert(a.person) {
            return Err(GuardError::DuplicateMember(spec.institution.code));
        }
    }
    Ok(crate::guard::national_body_composition::CompositionState::Constituted)
}

fn check_threshold<F>(key: &[u8], read: &F) -> Result<(), GuardError>
where
    F: Fn(&[u8]) -> Option<Vec<u8>>,
{
    let proposal_key = storage_key::proposal_for_threshold(key)?;
    let Some(raw_proposal) = read(&proposal_key) else {
        // 没有提案就无法归类为固定治理事项；普通投票的清理由 runtime 负责。 / Without a proposal, it cannot be classified as a fixed governance matter; runtime is responsible for clearing the reason for ordinary voting.
        return Ok(());
    };
    let Some(code) = proposal_internal_code(&raw_proposal)? else {
        return Ok(());
    };
    let Some(expected) = primitives::cid::code::fixed_governance_pass_threshold(&code) else {
        return Ok(());
    };
    let raw_threshold = read(key)
        .ok_or(crate::guard::national_body_composition::GuardError::FixedThresholdMissing(code))?;
    let threshold: u32 = decode_exact(&raw_threshold)
        .map_err(|_| crate::guard::national_body_composition::GuardError::ThresholdDecodeFailed)?;
    // 五类固定治理码不能在创世后新建同码机构，FRG 又以省岗位组账户作为投票上下文； / Five types of fixed governance codes cannot create new institutions with the same code after the creation of the world, and FRG uses the provincial post group account as the voting context;
    // 因此阈值守卫按固定治理码覆盖全部合法上下文，不错误限定为 FRG 主账户。 / Therefore, the threshold guard covers all legal contexts according to the fixed governance code, and is not mistakenly qualified as FRG main account.
    if threshold != expected {
        return Err(
            crate::guard::national_body_composition::GuardError::FixedThresholdChanged {
                code,
                expected,
                found: threshold,
            },
        );
    }
    Ok(())
}

/// 固定治理提案必须继续使用规范内部阈值快照；普通机构和六个国家单例不施加固定值。 / Fixed governance proposals must continue to use snapshots of standard internal thresholds; ordinary institutions and six countries do not impose fixed values in single cases.
fn check_proposal<F>(key: &[u8], read: &F) -> Result<(), GuardError>
where
    F: Fn(&[u8]) -> Option<Vec<u8>>,
{
    let threshold_key = storage_key::threshold_for_proposal(key)?;
    let Some(raw_proposal) = read(key) else {
        // 删除后的提案不再属于可分类的固定治理事项；终态清理由 runtime 负责。 / The deleted proposal is no longer a classifiable fixed governance matter; runtime is responsible for the final state clearing.
        return Ok(());
    };
    if proposal_internal_code(&raw_proposal)?
        .and_then(|code| primitives::cid::code::fixed_governance_pass_threshold(&code))
        .is_some()
    {
        check_threshold(&threshold_key, read)?;
    }
    Ok(())
}

/// 启动允许三个机构尚未组成，但不允许半组成或非法组成。 / The start-up allows three institutions that have not yet been formed, but semi-composed or illegal formation is not allowed.
#[cfg(test)]
pub(crate) fn check_full_state<F>(read: F) -> Result<(), GuardError>
where
    F: Fn(&[u8]) -> Option<Vec<u8>>,
{
    check_full_state_with_layout(read, |_| false)
}

/// 历史或迁移中状态逐条按实际布局验证，钱包事实不转换为人员授权。 / The status of history or migration is verified according to the actual layout, and the facts of the wallet are not converted into personnel authorization.
pub(crate) fn check_full_state_with_layout<F, L>(read: F, legacy: L) -> Result<(), GuardError>
where
    F: Fn(&[u8]) -> Option<Vec<u8>>,
    L: Fn(&[u8]) -> bool,
{
    for spec in member_composition_specs() {
        composition_state_with_layout(&spec, &read, &legacy)?;
    }
    Ok(())
}

/// 普通区块按 delta 检查组成状态单向性，并双向复核提案与固定阈值快照。 / Ordinary blocks check the one-way nature of the composition state according to delta, and review the proposal and fixed threshold snapshots in both directions.
#[cfg(test)]
pub(crate) fn check_transition<FParent, FPost>(
    delta: &BTreeMap<Vec<u8>, Option<Vec<u8>>>,
    parent: FParent,
    post: FPost,
    runtime_upgrade_vote_keys: Option<&[Vec<u8>]>,
) -> Result<(), GuardError>
where
    FParent: Fn(&[u8]) -> Option<Vec<u8>>,
    FPost: Fn(&[u8]) -> Option<Vec<u8>>,
{
    check_transition_with_layout(
        delta,
        parent,
        post,
        |_| false,
        |_| false,
        false,
        runtime_upgrade_vote_keys,
    )
}

/// 跨布局只允许迁移所有者核验的准确任职转换；普通块仍保持组成不可撤销规则。 / The cross-layout only allows the accurate job conversion verified by the migration owner; ordinary blocks still maintain irrevocable rules.
pub(crate) fn check_transition_with_layout<FParent, FPost, LParent, LPost>(
    delta: &BTreeMap<Vec<u8>, Option<Vec<u8>>>,
    parent: FParent,
    post: FPost,
    parent_legacy: LParent,
    post_legacy: LPost,
    migrating: bool,
    runtime_upgrade_vote_keys: Option<&[Vec<u8>]>,
) -> Result<(), GuardError>
where
    FParent: Fn(&[u8]) -> Option<Vec<u8>>,
    FPost: Fn(&[u8]) -> Option<Vec<u8>>,
    LParent: Fn(&[u8]) -> bool,
    LPost: Fn(&[u8]) -> bool,
{
    let code_changed = delta.contains_key(sp_storage::well_known_keys::CODE);
    for spec in member_composition_specs() {
        let affected =
            crate::guard::national_body_composition::storage_key::composition_keys(&spec)
                .iter()
                .any(|key| delta.contains_key(key));
        if affected || code_changed {
            let before = composition_state_with_layout(&spec, &parent, &parent_legacy)?;
            let after = composition_state_with_layout(&spec, &post, &post_legacy)?;
            let rows_key = storage_key::composition_keys(&spec)[2].clone();
            let converted = migrating && parent_legacy(&rows_key) && !post_legacy(&rows_key);
            if converted {
                let source = parent(&rows_key).ok_or(GuardError::MigrationTransitionInvalid(
                    spec.institution.code,
                ))?;
                let expected = runtime::guard_member_conversion(&source, |key| Ok(parent(key)))
                    .map_err(|_| GuardError::MigrationTransitionInvalid(spec.institution.code))?;
                if post(&rows_key).unwrap_or_else(|| vec![0]) != expected {
                    return Err(GuardError::MigrationTransitionInvalid(
                        spec.institution.code,
                    ));
                }
            }
            if before == crate::guard::national_body_composition::CompositionState::Constituted
                && after == crate::guard::national_body_composition::CompositionState::Unconstituted
                && !converted
            {
                return Err(
                    crate::guard::national_body_composition::GuardError::ConstitutedBodyRemoved(
                        spec.institution.code,
                    ),
                );
            }
        }
    }
    for key in delta.keys().filter(|key| {
        key.starts_with(&crate::guard::national_body_composition::storage_key::threshold_prefix())
    }) {
        check_threshold(key, &post)?;
    }
    for key in delta.keys().filter(|key| {
        key.starts_with(&crate::guard::national_body_composition::storage_key::proposal_prefix())
    }) {
        check_proposal(key, &post)?;
    }
    if code_changed {
        let keys = runtime_upgrade_vote_keys.ok_or(
            crate::guard::national_body_composition::GuardError::RuntimeUpgradeVoteKeysMissing,
        )?;
        check_vote_state_keys(keys, &post)?;
    }
    Ok(())
}

/// 启动和 runtime 升级时同时复核提案与快照，防止只移除一侧绕过。 / Review the proposal and snapshot at the same time when starting and upgrading to prevent removing only one side of the bypass.
pub(crate) fn check_vote_state_keys<I, K, F>(keys: I, read: F) -> Result<(), GuardError>
where
    I: IntoIterator<Item = K>,
    K: AsRef<[u8]>,
    F: Fn(&[u8]) -> Option<Vec<u8>>,
{
    for key in keys {
        let key = key.as_ref();
        if key
            .starts_with(&crate::guard::national_body_composition::storage_key::threshold_prefix())
        {
            check_threshold(key, &read)?;
        } else if key
            .starts_with(&crate::guard::national_body_composition::storage_key::proposal_prefix())
        {
            check_proposal(key, &read)?;
        }
    }
    Ok(())
}

pub mod storage_key {
    use super::*;
    use crate::guard::national_body_composition::GuardError;
    use crate::guard::national_body_composition::INTERNAL_VOTE_PALLET;
    use crate::guard::national_body_composition::VOTING_ENGINE_PALLET;
    use primitives::institution_constraints::MemberCompositionSpec;
    use sp_crypto_hashing::blake2_128;

    fn prefix(pallet: &[u8], storage: &[u8]) -> Vec<u8> {
        nodedesktop::storage::prefix(pallet, storage)
    }

    fn map_proposal(pallet: &[u8], storage: &[u8], id: u128) -> Vec<u8> {
        nodedesktop::storage::blake2_map(pallet, storage, &id.encode())
    }

    pub fn threshold_prefix() -> Vec<u8> {
        prefix(INTERNAL_VOTE_PALLET, b"InternalThresholdSnapshot")
    }

    pub fn proposal_prefix() -> Vec<u8> {
        prefix(VOTING_ENGINE_PALLET, b"Proposals")
    }

    pub fn proposal(id: u128) -> Vec<u8> {
        map_proposal(VOTING_ENGINE_PALLET, b"Proposals", id)
    }

    pub fn threshold(id: u128) -> Vec<u8> {
        map_proposal(INTERNAL_VOTE_PALLET, b"InternalThresholdSnapshot", id)
    }

    pub fn institution(cid: &[u8]) -> Vec<u8> {
        nodedesktop::storage::blake2_map(b"PublicEntity", b"Institutions", &cid.to_vec().encode())
    }
    pub fn institution_role(cid: &[u8], role: &[u8]) -> Vec<u8> {
        role_key(b"InstitutionRoles", cid, role)
    }
    pub fn institution_role_assignments(cid: &[u8], role: &[u8]) -> Vec<u8> {
        role_key(b"InstitutionRoleAssignments", cid, role)
    }
    fn role_key(table: &[u8], cid: &[u8], role: &[u8]) -> Vec<u8> {
        let mut key = nodedesktop::storage::prefix(b"PublicEntity", table);
        for value in [cid, role] {
            key.extend(nodedesktop::storage::blake2_128_concat(
                &value.to_vec().encode(),
            ));
        }
        key
    }

    pub fn composition_keys(spec: &MemberCompositionSpec) -> [Vec<u8>; 4] {
        let institution = spec.institution;
        [
            crate::guard::national_body_composition::storage_key::institution(
                institution.cid_number.as_bytes(),
            ),
            crate::guard::national_body_composition::storage_key::institution_role(
                institution.cid_number.as_bytes(),
                spec.role_code,
            ),
            crate::guard::national_body_composition::storage_key::institution_role_assignments(
                institution.cid_number.as_bytes(),
                spec.role_code,
            ),
            role_key(
                b"InstitutionRolePermissions",
                institution.cid_number.as_bytes(),
                spec.role_code,
            ),
        ]
    }

    // 只关联相同哈希后缀，不解析或冻结 runtime 的业务编号字段类型。 / Only associate the same hash suffix, and do not parse or freeze the business number field type of runtime.
    fn paired_key(key: &[u8], from: &[u8], to: Vec<u8>) -> Result<Vec<u8>, ()> {
        let suffix = key.strip_prefix(from).ok_or(())?;
        if suffix.len() <= 16 || blake2_128(&suffix[16..]) != suffix[..16] {
            return Err(());
        }
        Ok([to, suffix.to_vec()].concat())
    }
    pub(super) fn proposal_for_threshold(key: &[u8]) -> Result<Vec<u8>, GuardError> {
        paired_key(key, &threshold_prefix(), proposal_prefix())
            .map_err(|_| GuardError::ThresholdKeyMalformed)
    }
    pub(super) fn threshold_for_proposal(key: &[u8]) -> Result<Vec<u8>, GuardError> {
        paired_key(key, &proposal_prefix(), threshold_prefix())
            .map_err(|_| GuardError::ProposalKeyMalformed)
    }
}
#[cfg(test)]
#[path = "../tests/composition.rs"]
mod tests;
