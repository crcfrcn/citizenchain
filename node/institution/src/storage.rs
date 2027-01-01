//! 固定同一最终块读取实体岗位、任职及identity当前绑定，全部SCALE使用所属共享类型。 / Fix the same final block to read the current binding of the entity position, position and identity, and all SCALEs use the shared type to which they belong.
use crate::roles::*;
use codec::{DecodeAll, Encode};
use entitybase::{
    InstitutionAssignment, InstitutionAssignmentSource, InstitutionAssignmentStatus,
    InstitutionRole, InstitutionRoleStatus, RoleBusinessPermission, RolePermissionOperation,
};
use std::collections::{BTreeMap, BTreeSet};
type RawRole = InstitutionRole<Vec<u8>, Vec<u8>, Vec<u8>>;
type RawAssignment = InstitutionAssignment<Vec<u8>, Vec<u8>, Vec<u8>>;
type RawPermission = RoleBusinessPermission<Vec<u8>, Vec<u8>, Vec<u8>>;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntityPallet {
    Public,
    Private,
}
impl EntityPallet {
    pub fn name(self) -> &'static str {
        match self {
            Self::Public => "PublicEntity",
            Self::Private => "PrivateEntity",
        }
    }
    pub fn kind(self) -> u8 {
        match self {
            Self::Public => 0,
            Self::Private => 1,
        }
    }
}
pub fn person_allowed(cid: &[u8], owner: EntityPallet) -> bool {
    if !std::str::from_utf8(cid).is_ok_and(|s| s.trim() == s) {
        return false;
    }
    genesis::cid::number::parse_cid_number_parts_bytes(cid).is_ok_and(|p| {
        p.institution == *b"CTZN" || owner == EntityPallet::Private && p.institution == *b"NATP"
    })
}
fn decode_exact<T: DecodeAll>(raw: &str, label: &str) -> Result<T, String> {
    let bytes = nodeclient::codec::decode_hex_storage(raw)?;
    T::decode_all(&mut bytes.as_slice()).map_err(|e| format!("{label} SCALE损坏:{e}"))
}
fn value<T: DecodeAll>(
    pallet: &str,
    item: &str,
    keys: &[Vec<u8>],
    at: &str,
) -> Result<Option<T>, String> {
    let key = storage_key(pallet, item, keys);
    nodeclient::query::fetch_storage_at(&key, at)?
        .map(|v| decode_exact(&v, item))
        .transpose()
}
fn storage_key(pallet: &str, item: &str, keys: &[Vec<u8>]) -> String {
    let mut bytes = nodedesktop::storage::prefix(pallet.as_bytes(), item.as_bytes());
    for key in keys {
        bytes.extend(nodedesktop::storage::blake2_128_concat(key));
    }
    nodedesktop::storage::to_hex(&bytes)
}
/// 允许调用方注入已固定块的只读入口；解码/闭环规则仍只有此处实现。 / Allow the caller to inject the read-only entrance of the fixed block; decoding/closed-loop rules are still only implemented here.
pub fn person_binding(
    person: &str,
    read: &mut impl FnMut(&str) -> Result<Option<String>, String>,
) -> Result<Option<String>, String> {
    if person.trim() != person {
        return Err("人员CID不是规范原值".into());
    }
    let parts = genesis::cid::number::parse_cid_number_parts_bytes(person.as_bytes())
        .map_err(|_| "人员CID无效")?;
    if parts.institution != *b"CTZN" && parts.institution != *b"NATP" {
        return Err("非人员CID不能解析签名绑定".into());
    }
    let mut get =
        |item: &str, key: Vec<u8>| read(&nodeclient::query::map_key("Identity", item, &key));
    let record = get("CidRegistry", person.as_bytes().to_vec().encode())?
        .map(|v| decode_exact::<identity::CidRecord<u32>>(&v, "CidRegistry"))
        .transpose()?;
    let Some(record) = record else {
        return Ok(None);
    };
    if record.status != identity::CidRecordStatus::Active {
        return Ok(None);
    }
    let Some(wallet) = get("AccountIdByCid", person.as_bytes().to_vec().encode())?
        .map(|v| decode_exact::<[u8; 32]>(&v, "AccountIdByCid"))
        .transpose()?
    else {
        return Ok(None);
    };
    let reverse = get("CidByAccountId", wallet.encode())?
        .map(|v| decode_exact::<Vec<u8>>(&v, "CidByAccountId"))
        .transpose()?;
    if reverse.as_deref() != Some(person.as_bytes()) {
        return Err("人员绑定双向索引不一致".into());
    }
    Ok(Some(format!("0x{}", hex::encode(wallet))))
}
pub fn person_binding_at(person: &str, at: &str) -> Result<Option<String>, String> {
    person_binding(person, &mut |key| {
        nodeclient::query::fetch_storage_at(key, at)
    })
}

/// 姓名优先读取人员档案；已有创世公民缺档时，仅使用同块链上法代公开资料。 / The name gives priority to reading personnel files; when there is a missing file for Genesis citizens, only use the legal representative on the same blockchain to disclose information.
fn person_name(
    person: &str,
    read: &mut impl FnMut(&str) -> Result<Option<String>, String>,
) -> Result<(String, String), String> {
    let key = nodeclient::query::map_key(
        "Identity",
        "CandidateIdentityByCid",
        &person.as_bytes().to_vec().encode(),
    );
    if let Some(raw) = read(&key)? {
        let profile: identity::CandidateIdentity<u32> =
            decode_exact(&raw, "CandidateIdentityByCid")?;
        return Ok((
            utf8(profile.family_name.to_vec())?,
            utf8(profile.given_name.to_vec())?,
        ));
    }
    use genesis::cid::country::country_zf::COUNTRY_ZF;
    use genesis::genesis::{CITIZENCHAIN_FOUNDATION, LEGAL_REPRESENTATIVE_CITIZEN_CID_NUMBER};
    if person != LEGAL_REPRESENTATIVE_CITIZEN_CID_NUMBER {
        return Ok((String::new(), String::new()));
    }
    let security = COUNTRY_ZF
        .iter()
        .find(|entry| {
            genesis::cid::code::institution_code_from_cid_number(entry.cid_number)
                == Some(genesis::cid::code::FSC)
        })
        .ok_or("联邦安全局身份缺失")?;
    let mut name = None;
    for (owner, cid) in [
        (
            EntityPallet::Private,
            CITIZENCHAIN_FOUNDATION.cid_number,
        ),
        (EntityPallet::Public, security.cid_number),
    ] {
        let key = storage_key(
            owner.name(),
            "Institutions",
            &[cid.as_bytes().to_vec().encode()],
        );
        let Some(raw) = read(&key)? else { continue };
        let info: entitybase::InstitutionInfo<u32, Vec<u8>, Vec<u8>> =
            decode_exact(&raw, "Institutions")?;
        if genesis::cid::code::institution_code_from_cid_number(cid)
            != Some(info.institution_code)
        {
            return Err("姓名来源机构码不一致".into());
        }
        let Some(representative) = info.legal_representative else {
            continue;
        };
        if representative.person_cid != person.as_bytes() {
            continue;
        }
        if representative.family_name.is_empty() || representative.given_name.is_empty() {
            return Err("法定代表人姓名不完整".into());
        }
        let current = (
            utf8(representative.family_name)?,
            utf8(representative.given_name)?,
        );
        if name.as_ref().is_some_and(|previous| previous != &current) {
            return Err("同一人员的法定代表人姓名不一致".into());
        }
        name = Some(current);
    }
    Ok(name.unwrap_or_default())
}
fn assignment_is_effective(role: &RawRole, a: &RawAssignment, day: u32) -> bool {
    role.role_status == InstitutionRoleStatus::Active
        && a.assignment_status == InstitutionAssignmentStatus::Active
        && if role.term_required {
            a.term_start > 0 && a.term_start <= day && day <= a.term_end
        } else {
            a.term_start == 0 && a.term_end == 0
        }
}
fn source_label(s: InstitutionAssignmentSource) -> &'static str {
    match s {
        InstitutionAssignmentSource::Genesis => "创世",
        InstitutionAssignmentSource::Registry => "注册局",
        InstitutionAssignmentSource::PopularElection => "普选",
        InstitutionAssignmentSource::MutualElection => "互选",
        InstitutionAssignmentSource::NominationAppointment => "提名任免",
        InstitutionAssignmentSource::InstitutionGovernance => "机构内部治理",
    }
}
fn permission_operation_label(s: RolePermissionOperation) -> &'static str {
    match s {
        RolePermissionOperation::Propose => "发起提案",
        RolePermissionOperation::Vote => "参与投票",
    }
}
fn display_source_ref(v: Vec<u8>) -> String {
    format!("0x{}", hex::encode(v))
}
fn utf8(v: Vec<u8>) -> Result<String, String> {
    String::from_utf8(v).map_err(|_| "链上文本非UTF-8".into())
}
fn keys_at(prefix: &str, at: &str) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    let mut start = None;
    loop {
        let page = nodeclient::query::fetch_keys_paged_at(prefix, 256, start.as_deref(), at)?;
        if page.is_empty() {
            break;
        }
        let last = page.last().cloned();
        if last == start {
            return Err("链上分页未前进".into());
        }
        let n = page.len();
        start = last;
        out.extend(page);
        if n < 256 {
            break;
        }
    }
    Ok(out)
}
pub fn entity_at(
    cid: &str,
    at: &str,
) -> Result<
    Option<(
        EntityPallet,
        entitybase::InstitutionInfo<u32, Vec<u8>, Vec<u8>>,
    )>,
    String,
> {
    if cid.trim() != cid {
        return Err("机构CID不是规范原值".into());
    }
    let parts = genesis::cid::number::parse_cid_number_parts_bytes(cid.as_bytes())
        .map_err(|_| "机构CID无效")?;
    let mut found = None;
    for owner in [EntityPallet::Public, EntityPallet::Private] {
        if let Some(info) = value::<entitybase::InstitutionInfo<u32, Vec<u8>, Vec<u8>>>(
            owner.name(),
            "Institutions",
            &[cid.as_bytes().to_vec().encode()],
            at,
        )? {
            if found.is_some() || info.institution_code != parts.institution {
                return Err("机构CID命名空间或机构码不唯一".into());
            }
            if !genesis::cid::code::is_unincorporated_code(&parts.institution)
                && (owner == EntityPallet::Private)
                    != genesis::cid::code::is_private_legal_code(&parts.institution)
            {
                return Err("机构所属实体不匹配".into());
            }
            found = Some((owner, info));
        }
    }
    Ok(found)
}
// 每家固定机构仅保留一个最终块。全局锁只保护目录，同一机构的并发查询共享一份读取。
type Cell<T> = std::sync::Arc<std::sync::Mutex<Option<(String, T)>>>;
pub(crate) type DisplayCache<T> = std::sync::Mutex<BTreeMap<String, Cell<T>>>;

pub(crate) fn read_snapshot<T: Clone>(
    cache: &DisplayCache<T>, cid: &str, at: &str, read: impl FnOnce() -> Result<T, String>,
) -> Result<T, String> {
    let entry = cache.lock().map_err(|_| "机构缓存不可用")?
        .entry(cid.to_owned()).or_default().clone();
    let mut cached = entry.lock().map_err(|_| "机构读取中断")?;
    if let Some((_, value)) = cached.as_ref().filter(|(hash, _)| hash == at) {
        return Ok(value.clone());
    }
    let value = read()?;
    *cached = Some((at.to_owned(), value.clone()));
    Ok(value)
}

/// 节点桌面和公开任职页共用展示快照，签名及权限校验继续走实时查询。
pub fn display_roles(cid: &str, at: &str) -> Result<Option<InstitutionRolesState>, String> {
    static CACHE: DisplayCache<Option<InstitutionRolesState>> = std::sync::Mutex::new(BTreeMap::new());
    if crate::registry::find_institution(cid).is_none() {
        return fetch_roles_at(cid, at);
    }
    read_snapshot(&CACHE, cid, at, || fetch_roles_at(cid, at))
}

pub fn fetch_roles(cid: &str) -> Result<Option<InstitutionRolesState>, String> {
    let at = nodeclient::query::fetch_finalized_head()?;
    fetch_roles_at(cid, &at)
}
pub fn fetch_roles_at(cid: &str, at: &str) -> Result<Option<InstitutionRolesState>, String> {
    let Some((owner, info)) = entity_at(cid, at)? else {
        return Ok(None);
    };
    let now = value::<u64>("Timestamp", "Now", &[], at)?.ok_or("最终块时间缺失")?;
    let day = u32::try_from(now / 86_400_000).map_err(|_| "链上日期超限")?;
    let prefix = storage_key(
        owner.name(),
        "InstitutionRoles",
        &[cid.as_bytes().to_vec().encode()],
    );
    let mut definitions = Vec::new();
    for key in keys_at(&prefix, at)? {
        let raw = nodeclient::query::fetch_storage_at(&key, at)?.ok_or("同块岗位值缺失")?;
        definitions.push(decode_exact::<RawRole>(&raw, "InstitutionRoles")?);
    }
    // 读取写入该状态的 Runtime，和链上中国使用同一个生效边界。 / Use the runtime that wrote the state, matching the OnState activation boundary.
    let header = nodeclient::signing::rpc_post("chain_getHeader", serde_json::json!([at]))?;
    let writer = if header["number"].as_str() == Some("0x0") {
        at
    } else {
        header["parentHash"].as_str().ok_or("链上区块父哈希缺失")?
    };
    let version = nodeclient::signing::rpc_post(
        "state_getRuntimeVersion", serde_json::json!([writer]),
    )?;
    let apis = version["apis"].as_array().ok_or("链上 Runtime API 列表无效")?;
    let api = format!("0x{}", hex::encode(sp_crypto_hashing::blake2_64(b"InstitutionApi")));
    let catalog_supported = apis.iter().any(|entry| entry[0].as_str()==Some(api.as_str())
        && entry[1].as_u64().is_some_and(|version|version>=7));
    let catalog = if catalog_supported {
        let raw = nodeclient::signing::rpc_post("state_call",serde_json::json!([
            "InstitutionApi_fixed_role_catalog",format!("0x{}",hex::encode(cid.as_bytes().encode())),at,
        ]))?;
        let rows: Option<Vec<(Vec<u8>,Vec<u8>,u32,u32)>> =
            decode_exact(raw.as_str().ok_or("固定岗位目录格式无效")?,"固定岗位目录")?;
        rows.ok_or("固定岗位目录缺失")?.into_iter()
            .map(|(role,_,_,maximum)|(role,maximum)).collect::<BTreeMap<_,_>>()
    } else {
        BTreeMap::new()
    };
    if apis.iter().any(|entry| entry[0].as_str() == Some(api.as_str())) {
        let fixed = nodeclient::signing::rpc_post("state_call", serde_json::json!([
            entitybase::roles::SYSTEM_ADMINISTRATOR_API,
            format!("0x{}", hex::encode(cid.as_bytes().encode())),
            at
        ]))?;
        let fixed = fixed.as_str().ok_or("系统管理员岗位读取格式无效")?;
        let fixed: Option<RawRole> = decode_exact(fixed, "系统管理员岗位")?;
        let fixed = fixed.ok_or("已登记机构的系统管理员岗位缺失")?;
        if fixed.role_code != entitybase::roles::ROLE_CODE_SYSTEM_ADMINISTRATOR {
            return Err("系统管理员岗位码无效".into());
        }
        definitions.push(fixed);
    }
    let mut roles = BTreeMap::new();
    let mut people = BTreeMap::new();
    for role in definitions {
        if role.cid_number != cid.as_bytes()
            || role.seats == 0
            || entitybase::roles::is_legal_representative_role(&role.role_code)
                && role.seats != 1
        {
            return Err("岗位主体或席位无效".into());
        }
        let role_key = role.role_code.clone();
        let encoded = [cid.as_bytes().to_vec().encode(), role_key.encode()];
        let perms =
            value::<Vec<RawPermission>>(owner.name(), "InstitutionRolePermissions", &encoded, at)?
                .unwrap_or_default();
        if perms.iter().any(|p| {
            p.role_subject.cid_number != cid.as_bytes() || p.role_subject.role_code != role_key
        }) {
            return Err("岗位权限主体不一致".into());
        }
        let rows =
            value::<Vec<RawAssignment>>(owner.name(), "InstitutionRoleAssignments", &encoded, at)?
                .unwrap_or_default();
        if rows.len() > role.seats as usize {
            return Err("任职超过岗位席位容量".into());
        }
        let mut seen = BTreeSet::new();
        let mut assignments = Vec::new();
        for a in rows {
            if a.cid_number != cid.as_bytes()
                || a.role_code != role_key
                || !person_allowed(&a.person_cid, owner)
                || !seen.insert(a.person_cid.clone())
            {
                return Err("岗位任职身份无效或重复".into());
            }
            let effective = assignment_is_effective(&role, &a, day);
            let person = utf8(a.person_cid)?;
            if !people.contains_key(&person) {
                people.insert(person.clone(), person_binding_at(&person, at)?);
            }
            let binding = people[&person].clone();
            let (family_name, given_name) = person_name(&person, &mut |key| {
                nodeclient::query::fetch_storage_at(key, at)
            })?;
            assignments.push(InstitutionAssignmentInfo {
                person_cid: person,
                account_id: binding,
                family_name,
                given_name,
                term_start: a.term_start,
                term_end: a.term_end,
                assignment_source: a.assignment_source as u8,
                assignment_source_label: source_label(a.assignment_source).into(),
                assignment_source_ref: display_source_ref(a.assignment_source_ref),
                active: a.assignment_status == InstitutionAssignmentStatus::Active,
                effective,
            });
        }
        let district = entitybase::seats::district_spec(cid.as_bytes())
            .is_some_and(|spec|spec.role_code.as_bytes()==role_key);
        let seat_pending = catalog_supported && district && !catalog.contains_key(&role_key);
        let seats = if seat_pending { 0 }
            else if district || role_key==entitybase::roles::ROLE_CODE_ACCOUNT_ADMINISTRATOR {
                catalog.get(&role_key).copied().unwrap_or(role.seats)
            } else { role.seats };
        let item = InstitutionRoleInfo {
            role_code: utf8(role_key.clone())?,
            role_name: utf8(role.role_name)?,
            term_required: role.term_required,
            seats,
            seat_pending,
            minimum_assignments: entitybase::roles::reserve_appointment_role(info.institution_code, cid.as_bytes())
                .filter(|spec| spec.role_code.as_bytes() == role_key.as_slice())
                .map(|spec| spec.seats.min),
            active: role.role_status == InstitutionRoleStatus::Active,
            permissions: perms
                .into_iter()
                .map(|p| {
                    Ok(InstitutionRolePermissionInfo {
                        module_tag: utf8(p.business_action_id.module_tag)?,
                        action_code: p.business_action_id.action_code,
                        operation: p.operation as u8,
                        operation_label: permission_operation_label(p.operation).into(),
                    })
                })
                .collect::<Result<_, String>>()?,
            assignments,
        };
        if roles.insert(role_key, item).is_some() {
            return Err("岗位码重复".into());
        }
    }
    Ok(Some(InstitutionRolesState {
        cid_number: cid.into(),
        institution_code: info.institution_code,
        kind: owner.kind(),
        block_hash: at.into(),
        roles: roles.into_values().collect(),
    }))
}
#[cfg(test)]
#[path = "../tests/storage.rs"]
mod tests;
