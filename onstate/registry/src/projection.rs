//! 本局公民和机构投影。从最终块读取快照，按原辖区更新本地数据和同步游标。

use self::finalized::{
    OnChainCitizenDetail, for_each_chain_citizen_cid_in_scope, for_each_chain_citizen_cid_in_scope_at,
    for_each_chain_private_institution_cid, for_each_chain_private_institution_cid_at,
    read_chain_citizen_detail, read_chain_citizen_detail_at,
};

use onpsql::db::SqlConnection;
use onpsql::institution::registry_projection::{self, EntityKind};
#[cfg(test)]
#[macro_use]
#[path = "../tests/projection.rs"]
mod test_sources;

use crate::citizens::admin_entry::CitizenWrites;
use crate::citizens::chain_identity::IdentityOperations;
use chrono::{DateTime, Utc};
use nodeon::institutions::{
    apply_institution_projection_conn, chain_institution_from_lookup, chain_or_local_str,
    r5_province_city, ChainInstitution, NodeScope,
};

use crate::citizens::model::{CitizenRecord, CitizenStatus};
use nodeon::chain_runtime::{
    institution_lookup, institution_lookup_at, is_tier1_registry,
};
#[cfg(test)]
use nodeon::cid::InstitutionCategory;
use nodeon::Db;
#[cfg(test)]
use nodeon::institutions::LegalRepresentative;

/// 链上公民数据(从最终块的 CID、投票身份、账户绑定和竞选身份读出)。 / On-chain citizen data (read from CidRegistry/VotingIdentity/AccountId/Candidate at the finalized block).
///
/// `family_name` 等竞选专属字段只有竞选身份存在时才是 `Some`;投票身份公民链上无姓名,为 `None`, / Campaign-specific fields such as `family_name` are `Some` only when the campaign identity exists; there is no name on the voting identity CitizenChain, which is `None`,
/// 此时保留本地正本姓名(如注册局补录)。 / At this time, keep the local original name (such as the registry supplement).
#[derive(Debug, Clone)]
pub(crate) struct ChainCitizen {
    pub(crate) cid_number: String,
    /// 居住省码(链上 residence),= 归属省。 / Residence province code (on-chain residence), = belongs to the province.
    pub(crate) province_code: String,
    /// 居住市码(链上 residence),= 归属市。 / Residence city code (on-chain residence), = belongs to the city.
    pub(crate) city_code: String,
    pub(crate) town_code: String,
    pub(crate) account_id: Option<String>,

    pub(crate) binding_block_number: i64,
    pub(crate) binding_block_hash: String,
    /// citizen_status == Normal。
    pub(crate) status_normal: bool,
    pub(crate) passport_valid_from: Option<String>,
    pub(crate) passport_valid_until: Option<String>,
    // 竞选身份专属(投票身份为 None): / Exclusive to campaign status (voting status is None):
    pub(crate) family_name: Option<String>,
    pub(crate) given_name: Option<String>,
    pub(crate) citizen_sex: Option<String>,
    pub(crate) birth_date: Option<String>,
    pub(crate) birth_province_code: Option<String>,
    pub(crate) birth_city_code: Option<String>,
    pub(crate) birth_town_code: Option<String>,
}

impl ChainCitizen {
    /// 是否具投票资格:状态正常 + 护照有效期两端都在链上(窗口存在)。 / Whether you are eligible to vote: the status is normal + both ends of the passport validity are on the chain (the window exists).
    /// 具体"今日是否落在窗口内"由投票引擎按链上时间判定;此处只表达"链上身份可投"。 / The specific "whether it falls in the window today" is determined by the voting engine according to the time on the chain; here it only expresses "the identity of the chain can be voted".
    fn voting_eligible(&self) -> bool {
        self.status_normal
            && self.passport_valid_from.is_some()
            && self.passport_valid_until.is_some()
    }
}

/// 新公民仅接收本范围；已有公民迁出时仍更新链上地域，使旧范围查询立即排除。 / New citizens only accept this scope; when existing citizens move out, the geographical area on the chain is still updated, so that the old scope query is immediately excluded.
///
/// - **作用域**:新行按当前 residence 归属；已有行迁出仍保留正本并刷新地域，不复制或删除附件。 / - **Scope**: The new line belongs to the current residence; if the line has been moved out, the original is still retained and the region is refreshed, and the attachment is not copied or deleted.
/// - **链上来源列**(投影权威):居住省/市/镇、账户、状态、护照有效期、投票资格;竞选存在时姓名/性别/ / - **Source column on the chain** (projection authority): province/city/town of residence, account, status, passport validity period, voting qualification; name/gender/
///   出生日期/出生地。 / Date of birth/place of birth.
/// - **链下正本列**(绝不覆盖,从 existing 原样带回):passport_no、archive_hash、 / - **Original column under the chain** (never cover, bring back from existing as it is): passport_no, archive_hash,
///   onchain_* 展示、创建人;以及投票身份公民链上无姓名时的姓名/性别/出生日期(保留本地补录)。 / Onchain_* Display, creator; and voting identity Name/gender/date of birth when there is no name on CitizenChain (keep the local supplement).
pub(crate) fn merge_citizen_record(
    chain: &ChainCitizen,
    existing: Option<&CitizenRecord>,
    scope: &NodeScope,
    now: DateTime<Utc>,
) -> Option<CitizenRecord> {
    if existing.is_none()
        && (chain.province_code != scope.province_code || chain.city_code != scope.city_code)
    {
        return None;
    }

    let citizen_status = if chain.status_normal {
        CitizenStatus::Normal
    } else {
        CitizenStatus::Revoked
    };

    Some(CitizenRecord {
        id: existing.map(|e| e.id).unwrap_or(0),
        cid_number: chain.cid_number.clone(),
        // ── 链下正本:保留 existing,新建则空 ── / ── Under-chain original: keep existing, newly created is empty ──
        passport_no: existing.map(|e| e.passport_no.clone()).unwrap_or_default(),
        // 姓名/性别/出生日期:竞选身份链上有 → 用链上;投票身份链上无 → 保留本地正本。 / Name/gender/date of birth: on the campaign identity chain → on the chain; none on the voting identity chain → keep the local original.
        family_name: chain_or_local_str(
            &chain.family_name,
            existing.map(|e| e.family_name.as_str()),
        ),
        given_name: chain_or_local_str(&chain.given_name, existing.map(|e| e.given_name.as_str())),
        citizen_sex: chain_or_local_str(
            &chain.citizen_sex,
            existing.map(|e| e.citizen_sex.as_str()),
        ),
        citizen_birth_date: chain_or_local_str(
            &chain.birth_date,
            existing.map(|e| e.citizen_birth_date.as_str()),
        ),
        // ── 链上来源列:投影权威 ── / ── Source column on the chain: Projection authority ──
        // 当前账户完全以 finalized 链快照为准；链上无有效账户时禁止回退本地旧账户。 / The current account is completely subject to the finalized chain snapshot; if there is no valid account on the chain, it is forbidden to return to the local old account.
        account_id: chain.account_id.clone(),

        binding_block_number: Some(chain.binding_block_number),
        binding_block_hash: Some(chain.binding_block_hash.clone()),
        citizen_status,
        voting_eligible: chain.voting_eligible(),
        passport_valid_from: chain_or_local_str(
            &chain.passport_valid_from,
            existing.map(|e| e.passport_valid_from.as_str()),
        ),
        passport_valid_until: chain_or_local_str(
            &chain.passport_valid_until,
            existing.map(|e| e.passport_valid_until.as_str()),
        ),
        status_updated_at: Some(now.timestamp()),
        province_code: chain.province_code.clone(),
        city_code: chain.city_code.clone(),
        town_code: chain.town_code.clone(),
        birth_province_code: chain_or_local_str(
            &chain.birth_province_code,
            existing.map(|e| e.birth_province_code.as_str()),
        ),
        birth_city_code: chain_or_local_str(
            &chain.birth_city_code,
            existing.map(|e| e.birth_city_code.as_str()),
        ),
        birth_town_code: chain_or_local_str(
            &chain.birth_town_code,
            existing.map(|e| e.birth_town_code.as_str()),
        ),
        // ── 链下正本 / 展示:保留 existing ── / ── Under-chain original / Display: keep existing ──
        archive_hash: existing.and_then(|e| e.archive_hash.clone()),
        onchain_tx_hash: existing.and_then(|e| e.onchain_tx_hash.clone()),
        onchain_block_number: existing.and_then(|e| e.onchain_block_number),
        onchain_at: existing.and_then(|e| e.onchain_at),
        creator_account_id: existing
            .map(|e| e.creator_account_id.clone())
            .or_else(|| chain.account_id.clone())
            .unwrap_or_default(),
        created_at: existing.map(|e| e.created_at).unwrap_or(now),
        updater_account_id: existing.and_then(|e| e.updater_account_id.clone()),
        updated_at: now,
    })
}

// ───────────────────────── 链读映射 + writer(接线层) ───────────────────────── / ───────────────────────── Chain reading mapping + writer (junction layer) ────────────────────────

/// 链日期只接受真实日历日；None 仍表示该身份尚无该日期。 / The chain date only accepts the real calendar day; None still means that the identity has no date.
pub(crate) fn chain_date(value: Option<u32>) -> Result<Option<String>, String> {
    value
        .map(|value| {
            chrono::NaiveDate::from_ymd_opt((value / 10_000) as i32, value / 100 % 100, value % 100)
                .map(|date| date.format("%Y-%m-%d").to_string())
                .ok_or_else(|| "invalid chain calendar date".to_string())
        })
        .transpose()
}

fn chain_citizen_from_detail(d: OnChainCitizenDetail) -> Result<ChainCitizen, String> {
    let (family_name, given_name, citizen_sex, birth_date, bp, bc, bt) = match d.candidate {
        Some(c) => (
            Some(String::from_utf8_lossy(&c.family_name).into_owned()),
            Some(String::from_utf8_lossy(&c.given_name).into_owned()),
            Some(if c.citizen_sex == 0 { "MALE" } else { "FEMALE" }.to_string()),
            chain_date(Some(c.birth_date))?,
            Some(c.birth_province_code),
            Some(c.birth_city_code),
            Some(c.birth_town_code),
        ),
        None => (None, None, None, None, None, None, None),
    };
    Ok(ChainCitizen {
        cid_number: d.cid_number,
        province_code: d.residence_province_code,
        city_code: d.residence_city_code,
        town_code: d.residence_town_code,
        account_id: d.account_id.map(|a| format!("0x{}", hex::encode(a))),

        binding_block_number: i64::from(d.binding_block_number),
        binding_block_hash: format!("0x{}", hex::encode(d.binding_block_hash)),
        status_normal: d.status_normal,
        passport_valid_from: chain_date(d.passport_valid_from)?,
        passport_valid_until: chain_date(d.passport_valid_until)?,
        family_name,
        given_name,
        citizen_sex,
        birth_date,
        birth_province_code: bp,
        birth_city_code: bc,
        birth_town_code: bt,
    })
}

/// Indexer 必须投影事件所在 finalized 块，不能在追块时偷读更晚 head。 / Indexer must project the finalized block where the event is located, and cannot steal the later head when chasing the block.
pub(crate) async fn project_citizen_by_cid_at(
    db: &Db,
    cid_number: &str,
    scope: &NodeScope,
    block_hash: Option<[u8; 32]>,
) -> Result<bool, String> {
    let detail = match block_hash {
        Some(hash) => read_chain_citizen_detail_at(cid_number, Some(hash)).await?,
        None => read_chain_citizen_detail(cid_number).await?,
    };
    let Some(detail) = detail else {
        return Ok(false);
    };
    let chain = chain_citizen_from_detail(detail)?;
    db.with_client(move |conn| {
        let mut tx = conn
            .begin()
            .map_err(|e| format!("begin citizen projection failed: {e}"))?;
        nodeon::authentication::repo::lock_node_binding_conn(&mut tx)?;
        let changed = apply_citizen_projection_conn(&mut tx, &chain, scope)?;
        tx.commit()
            .map_err(|e| format!("commit citizen projection failed: {e}"))?;
        Ok(changed)
    })
}

/// 防止过期或冲突的最终块覆盖本地投影。
fn ensure_binding_projection_monotonic(
    chain: &ChainCitizen,
    existing: Option<&CitizenRecord>,
) -> Result<(), String> {
    if let Some(existing) = existing {
        super::citizens::admin_entry::check_binding_observation(
            existing, Some(chain.binding_block_number), Some(chain.binding_block_hash.as_str()),
            chain.account_id.as_deref(),
        )?;
    }
    Ok(())
}

/// 按 CID 投影单个私权机构进本地库。公权机构走 gov 投影,此处只收私权。 / Project a single private institution into the local library according to CID. Public authorities go to the gov projection, and only private rights are collected here.
/// `false` = 链上无此机构 / 非私权 / 不在本作用域(跳过)。 / `false` = no such institution on the chain / non-private rights / not in this scope (skip).
pub(crate) async fn project_private_institution_by_cid(
    db: &Db,
    cid_number: &str,
    scope: &NodeScope,
) -> Result<bool, String> {
    let registrar = nodeon::chain_runtime::institution_registrar_at(cid_number, None).await?;
    let Some(registrar) = registrar else { return Ok(false); };
    let Some(oci) = institution_lookup(cid_number).await? else {
        return Ok(false);
    };
    let chain = chain_institution_from_lookup(cid_number, oci)?;
    if !chain.is_private {
        return Ok(false); // 公权机构由 gov 投影负责 / Public authorities are responsible for gov projection.
    }
    db.with_client(move |conn| {
        let mut tx = conn
            .begin()
            .map_err(|e| format!("begin institution projection failed: {e}"))?;
        nodeon::authentication::repo::lock_node_binding_conn(&mut tx)?;
        let binding = nodeon::authentication::repo::get_active_node_binding_conn(&mut tx)?;
        if !binding.is_some_and(|binding| binding.institution_cid_number == registrar) {
            return Ok(false);
        }
        let changed = apply_institution_projection_conn(&mut tx, &chain, scope)?;
        tx.commit()
            .map_err(|e| format!("commit institution projection failed: {e}"))?;
        Ok(changed)
    })
}

/// 网络读取与数据库写入分离；所有实体都读取同一个 finalized 区块。 / Network reading is separated from database writing; all entities read the same finalized block.
pub(crate) struct ProjectionBatch {
    citizens: Vec<ChainCitizen>,
    institutions: Vec<(ChainInstitution, String)>,
    deregistered: Vec<(EntityKind, String)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ProjectionBinding {
    pub(crate) binding_id: String,
    pub(crate) institution_cid_number: String,
    pub(crate) scope: NodeScope,
}

impl ProjectionBinding {
    pub(crate) fn key(&self, genesis_hash: &str) -> String {
        format!(
            "registry-entities:{genesis_hash}:{}:{}:{}",
            self.institution_cid_number, self.scope.province_code, self.scope.city_code
        )
    }

    fn matches(&self, binding: &nodeon::authentication::login::NodeInstitutionBinding) -> bool {
        binding.binding_id == self.binding_id
            && binding.institution_cid_number == self.institution_cid_number
            && nodeon::chain_runtime::is_subordinate_registry(&binding.institution_code)
    }
}

/// 只有下级注册局使用常驻实体投影；联邦按市查看仍走既有 drill-in。 / Only the lower registry uses the resident entity projection; the federal government still uses the existing drill-in to view by city.
pub(crate) fn projection_binding(db: &Db) -> Result<Option<ProjectionBinding>, String> {
    let Some(binding) = nodeon::authentication::repo::active_node_binding(db)? else {
        return Ok(None);
    };
    if !nodeon::chain_runtime::is_subordinate_registry(&binding.institution_code) {
        return Ok(None);
    }
    let (province_code, city_code) = r5_province_city(&binding.institution_cid_number)?;
    Ok(Some(ProjectionBinding {
        binding_id: binding.binding_id,
        institution_cid_number: binding.institution_cid_number,
        scope: NodeScope {
            province_code,
            city_code,
        },
    }))
}

pub(crate) fn projection_cursor(
    db: &Db,
    key: &str,
    genesis: &str,
) -> Result<Option<(i64, String)>, String> {
    db.with_client(|conn| read_projection_cursor_conn(conn, key, genesis))
}

fn read_projection_cursor_conn(
    conn: &mut impl postgres::GenericClient,
    key: &str,
    genesis: &str,
) -> Result<Option<(i64, String)>, String> {
    let row = conn.read_optional(nodeon::sql::projection::READ_PROJECTION_CURSOR_CONN_SELECT, &[&key, &genesis])
        .map_err(|e| format!("read registry projection cursor failed: {e}"))?;
    row.map(|row| {
        let number = row
            .get::<_, Option<i64>>(0)
            .filter(|number| *number >= 0)
            .ok_or_else(|| "invalid entity projection cursor number".to_string())?;
        let hash: String = row.get(1);
        if nodeon::chain_submit::parse_hex32(&hash).is_none() {
            return Err("invalid entity projection cursor hash".to_string());
        }
        Ok((number, hash))
    })
    .transpose()
}

pub(crate) async fn prepare_projection_batch(
    citizen_cids: &[String],
    institution_cids: &[String],
    block_hash: [u8; 32],
) -> Result<ProjectionBatch, String> {
    let mut batch = ProjectionBatch {
        citizens: Vec::new(),
        institutions: Vec::new(),
        deregistered: Vec::new(),
    };
    for cid in citizen_cids {
        if let Some(detail) = read_chain_citizen_detail_at(cid, Some(block_hash)).await? {
            batch.citizens.push(chain_citizen_from_detail(detail)?);
        }
    }
    for cid in institution_cids {
        if let Some(detail) = institution_lookup_at(cid, Some(block_hash)).await? {
            let institution = chain_institution_from_lookup(cid, detail)?;
            if institution.is_private {
                if let Some(registrar) = nodeon::chain_runtime::institution_registrar_at(cid, Some(block_hash)).await? {
                    batch.institutions.push((institution, registrar));
                }
            }
        }
    }
    Ok(batch)
}

pub(crate) async fn prepare_projection_snapshot(
    db: &Db,
    scope: &NodeScope,
    block_hash: [u8; 32],
) -> Result<ProjectionBatch, String> {
    let mut citizens = Vec::new();
    for_each_chain_citizen_cid_in_scope_at(
        &scope.province_code,
        &scope.city_code,
        Some(block_hash),
        |cid| citizens.push(cid),
    )
    .await?;
    let local = db.with_client(|conn| {
        conn.read_rows(
            nodeon::sql::projection::PREPARE_PROJECTION_SNAPSHOT_SELECT,
            &[&scope.province_code, &scope.city_code],
        )
        .map(|rows| {
            rows.iter()
                .map(|row| row.get::<_, String>(0))
                .collect::<Vec<_>>()
        })
        .map_err(|e| e.to_string())
    })?;
    citizens.extend(local);
    citizens.sort();
    citizens.dedup();
    let mut all_institutions = Vec::new();
    for_each_chain_private_institution_cid_at(Some(block_hash), |cid| all_institutions.push(cid))
        .await?;
    let mut institutions = Vec::new();
    for cid in all_institutions {
        let (province, city) = r5_province_city(&cid)?;
        if province == scope.province_code && city == scope.city_code {
            institutions.push(cid);
        }
    }
    prepare_projection_batch(&citizens, &institutions, block_hash).await
}

fn apply_citizen_projection_conn(
    conn: &mut impl postgres::GenericClient,
    chain: &ChainCitizen,
    scope: &NodeScope,
) -> Result<bool, String> {
    Db::lock_citizen_conn(conn, &chain.cid_number)?;
    let existing = Db::find_citizen_by_cid_conn(conn, &chain.cid_number)?;
    // 用户刚完成的较新链交易已经落库时，历史追块不能把它退回旧块。 / When the new chain transaction that the user has just completed has been dropped, the historical block cannot be returned to the old block.
    if existing
        .as_ref()
        .and_then(|row| row.binding_block_number)
        .is_some_and(|number| number > chain.binding_block_number)
    {
        return Ok(false);
    }
    ensure_binding_projection_monotonic(chain, existing.as_ref())?;
    let Some(row) = merge_citizen_record(chain, existing.as_ref(), scope, Utc::now()) else {
        return Ok(false);
    };
    Db::upsert_target_citizen_rows(conn, &row)?;
    Ok(true)
}

/// 数据与进度原子提交。旧绑定、重复批次或任一实体失败均不能推进游标。 / Data and progress atoms are submitted. Old bindings, duplicate batches or any entity failure cannot advance the cursor.
pub(crate) fn commit_projection_batch(
    db: &Db,
    binding: &ProjectionBinding,
    genesis: &str,
    previous: Option<i64>,
    block_number: i64,
    block_hash: &str,
    batch: &ProjectionBatch,
) -> Result<bool, String> {
    let key = binding.key(genesis);
    db.with_client(|conn| {
        let mut tx = conn.begin().map_err(|e| format!("begin entity projection failed: {e}"))?;
        nodeon::authentication::repo::lock_node_binding_conn(&mut tx)?;
        let active = nodeon::authentication::repo::get_active_node_binding_conn(&mut tx)?;
        if !active.as_ref().is_some_and(|active| binding.matches(active)) { return Ok(false); }
        let current = read_projection_cursor_conn(&mut tx, &key, genesis)?.map(|(number, _)| number);
        if current != previous || !valid_projection_advance(previous, block_number) { return Err("entity projection cursor changed or noncontiguous".to_string()); }
        for (kind, cid) in &batch.deregistered {
            // 上传与注销使用同一把 CID 锁。旧事件不得删除较新的公民投影。
            Db::lock_citizen_conn(&mut tx, cid)?;
            if *kind == EntityKind::Citizen && Db::find_citizen_by_cid_conn(&mut tx, cid)?
                .and_then(|row| row.binding_block_number)
                .is_some_and(|block| block > block_number)
            {
                continue;
            }
            registry_projection::deregister(&mut tx, cid, *kind)?;
        }
        for citizen in &batch.citizens { apply_citizen_projection_conn(&mut tx, citizen, &binding.scope)?; }
        for (institution, registrar) in &batch.institutions {
            if active.as_ref().is_some_and(|active| active.institution_cid_number == *registrar) {
                let scope = NodeScope { province_code: institution.province_code.clone(), city_code: institution.city_code.clone() };
                apply_institution_projection_conn(&mut tx, institution, &scope)?;
            }
        }
        tx.write_rows(nodeon::sql::projection::COMMIT_PROJECTION_BATCH_INSERT,
            &[&key, &genesis, &block_hash, &block_number, &i64::try_from(batch.citizens.len()+batch.institutions.len()).map_err(|_| "entity count exceeds i64")?])
            .map_err(|e| format!("save entity projection cursor failed: {e}"))?;
        tx.commit().map_err(|e| format!("commit entity projection failed: {e}"))?;
        Ok(true)
    })
}

fn valid_projection_advance(previous: Option<i64>, next: i64) -> bool {
    next >= 0 && previous.map_or(true, |previous| previous.checked_add(1) == Some(next))
}

/// 投影目标市中归属联邦注册局的公民和私权机构。
/// 返回 (投影公民数, 投影私权机构数)。公权机构由 gov 投影负责,不在此。 / Return (project the number of citizens, project the number of private rights institutions). The public authority is the responsibility of the gov projection, not here.
/// 每条内部按作用域 + 保正本 merge;单条失败向上抛(由调用方决定是否整体失败)。 / Each internal merge by scope + protect the original; a single failure is thrown up (it is up to the caller to decide whether the whole fails).
pub(crate) async fn drill_in_project_scope(
    db: &Db,
    scope: &NodeScope,
) -> Result<(usize, usize), String> {
    // 公民:按链上 residence 枚举本市 CID。 / Citizens: Enumerate the CID of the city according to the residence on the chain.
    let mut citizen_cids: Vec<String> = Vec::new();
    for_each_chain_citizen_cid_in_scope(
        scope.province_code.as_str(),
        scope.city_code.as_str(),
        |cid| citizen_cids.push(cid),
    )
    .await?;
    let mut citizens = 0usize;
    for cid in citizen_cids {
        let snapshot = nodeon::chain_identity::read_finalized_citizen_identity(&cid).await?;
        if snapshot.registrar_cid_number.as_deref()
            == Some(::genesis::cid::country::country_zf::FEDERAL_REGISTRY_CID.as_bytes())
            && project_citizen_by_cid_at(db, &cid, scope, Some(snapshot.finalized_block_hash)).await?
        {
            citizens += 1;
        }
    }

    // 私权机构:走私权专用投影(联邦按市查看私权机构列表时也复用它)。 / Private rights institutions: special projection for smuggling rights (the federal government also reuses it when viewing the list of private rights institutions by city).
    let institutions = drill_in_project_private_scope(db, scope).await?;
    Ok((citizens, institutions))
}

/// 投影目标市中归属本节点注册局的私权机构。
pub(crate) async fn drill_in_project_private_scope(
    db: &Db,
    scope: &NodeScope,
) -> Result<usize, String> {
    let mut inst_cids: Vec<String> = Vec::new();
    for_each_chain_private_institution_cid(|cid| inst_cids.push(cid))
        .await?;
    let mut institutions = 0usize;
    for cid in inst_cids {
        let Ok((province, city)) = r5_province_city(cid.as_str()) else {
            continue;
        };
        if province == scope.province_code
            && city == scope.city_code
            && project_private_institution_by_cid(db, cid.as_str(), scope).await?
        {
            institutions += 1;
        }
    }
    Ok(institutions)
}

/// 联邦 drill-in 投影请求:目标省市名(前端选市时提交)。 / Federal drill-in projection request: the name of the target province and city (submitted when selecting the city at the front end).
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
#[serde(rename_all = "camelCase")]
pub(crate) struct DrillInProjectQuery {
    pub(crate) province_name: String,
    pub(crate) city_name: String,
}

/// 联邦专员可以进入全国各市，投影本局登记的档案。
pub(crate) async fn drill_in_project_city(
    axum::extract::State(state): axum::extract::State<nodeon::AppState>,
    headers: axum::http::HeaderMap,
    axum::extract::Query(query): axum::extract::Query<DrillInProjectQuery>,
) -> axum::response::Response {
    use axum::http::StatusCode;
    use axum::response::IntoResponse;

    let ctx = match nodeon::require_admin_any(&state, &headers) {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    if !is_tier1_registry(ctx.institution_code.as_str()) {
        return nodeon::api_error(StatusCode::FORBIDDEN, 1003, "只有联邦注册局可以按市投影");
    }
    if let Err(response) = crate::ensure_registry_admin(&ctx) {
        return response;
    }
    let Some(province_code) =
        nodeon::cid::china::province_code_by_name(query.province_name.as_str())
    else {
        return nodeon::api_error(StatusCode::BAD_REQUEST, 1001, "未知省名");
    };
    let Some(city_code) = nodeon::cid::china::city_code_by_name(
        query.province_name.as_str(),
        query.city_name.as_str(),
    ) else {
        return nodeon::api_error(StatusCode::BAD_REQUEST, 1001, "未知市名");
    };
    let scope = NodeScope {
        province_code: province_code.to_string(),
        city_code: city_code.to_string(),
    };
    match drill_in_project_scope(&state.db, &scope).await {
        Ok((citizens, institutions)) => axum::Json(nodeon::response::ApiResponse {
            code: 0,
            message: "ok".to_string(),
            data: serde_json::json!({
                "citizensProjected": citizens,
                "institutionsProjected": institutions,
            }),
        })
        .into_response(),
        Err(err) => {
            tracing::warn!(error = %err, "drill-in projection failed");
            nodeon::api_error(StatusCode::BAD_GATEWAY, 5002, "链读投影失败(链不可达)")
        }
    }
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
mod tests {
    registry_projection_tests!(projection);
}

/// 注册局既有创世档案投影，保留原有调用时机与幂等行为。 / Project the registrar's existing genesis records, retaining the original invocation timing and idempotent behavior.
pub(crate) mod genesis {
    //! 将链上创世公民及机构资料投影到所属注册局本地库。 / Project the information of Genesis citizens and institutions on the chain to the local library of the registry.

    use onpsql::db::SqlConnection;
    use crate::citizens::admin_entry::CitizenWrites;
    use chrono::Utc;

    use crate::citizens::model::{CitizenRecord, CitizenStatus};
    use nodeon::authentication::repo::active_node_binding;
    use nodeon::chain_identity::{read_finalized_citizen_identity, FinalizedCidStatus};
    use nodeon::chain_runtime::{institution_lookup, is_tier1_registry};
    use nodeon::cid::InstitutionCategory;
    use nodeon::Db;
    use nodeon::institutions::Institution;
    use nodeon::institutions::LegalRepresentative;

    use genesis::genesis::{
        CITIZENCHAIN_FOUNDATION, LEGAL_REPRESENTATIVE_CITIZEN_CID_NUMBER,
        LEGAL_REPRESENTATIVE_FAMILY_NAME, LEGAL_REPRESENTATIVE_GIVEN_NAME,
    };
    use genesis::cid::number::{cid_scope_codes, parse_cid_number_parts};

    /// 从机构 CID 唯一解析 (province_code, city_code)。复用 genesis 的 CID 规则 / Unique analysis from the agency CID (province_code, city_code). Reuse genesis CID single source
    /// `cid_scope_codes`:机构 CID 的 R5 = 省2 + 市3;人主体 CID 去地域化、R5 不载省市, / `cid_scope_codes`: R5 of institutional CID = province 2 + city 3; human body CID de-regionalization, R5 does not contain provinces and cities,
    /// 传入即 fail-closed 返回 Err(杜绝把号段误读成区划码,不自建第二真源)。 / Incoming is fail-closed to return Err (end to misread the number segment as a zoning code, and do not build the second real source by yourself).
    fn split_province_city(cid_number: &str) -> Result<(String, String), String> {
        let (province, city) = cid_scope_codes(cid_number.as_bytes())
            .map_err(|e| format!("genesis cid {cid_number} scope invalid: {e}"))?;
        Ok((
            String::from_utf8_lossy(&province).into_owned(),
            String::from_utf8_lossy(&city).into_owned(),
        ))
    }

    fn citizen_exists(db: &Db, province_code: &str, cid_number: &str) -> Result<bool, String> {
        let province_code = province_code.to_string();
        let cid_number = cid_number.to_string();
        db.with_client(move |conn| {
            let row = conn
                .read_optional(
                    nodeon::sql::projection::CITIZEN_EXISTS_SELECT,
                    &[&province_code, &cid_number],
                )
                .map_err(|e| format!("query genesis citizen existence failed: {e}"))?;
            Ok(row.is_some())
        })
    }

    /// 联邦注册局启动时播种创世公民程伟;非联邦节点或已存在则跳过(幂等)。 / Seed the genesis citizen Cheng Wei when the Federal Registry starts; skip nonfederal nodes or an existing record idempotently.
    ///
    /// 返回 `true` 表示本次真正写入了一条;`false` 表示按规则跳过。 / Returning `true` means that one is really written this time; `false` means skipping according to the rules.
    pub(crate) fn seed_genesis_citizen_blocking(db: &Db) -> Result<bool, String> {
        let Some(binding) = active_node_binding(db)? else {
            return Ok(false); // 节点未绑定机构,不播种 / The node is not bound to the institution and does not sow seeds.
        };
        if !is_tier1_registry(binding.institution_code.as_str()) {
            return Ok(false); // 仅联邦注册局(Tier1)持有创世公民 / Only the Federal Registry (Tier1) holds Genesis citizens
        }

        let cid_number = LEGAL_REPRESENTATIVE_CITIZEN_CID_NUMBER.to_string();
        // 程伟为人主体 CN 号,去地域化、R5 不载省市;其居住地按创世设定 = 基金会同省市 / Cheng Wei is the main body CN number, de-regionalization, R5 does not contain provinces and cities; his residence is set according to the creation of the world = the foundation and the province and city
        // (贵州 GZ / 绥阳 018),故省市均取自基金会机构 CID,让程伟落在联邦库的"贵州/绥阳市"下。 / (Guizhou GZ / Suiyang 018), the provinces and cities are taken from the foundation institution CID, so that Cheng Wei falls under the "Guizhou/Suiyang City" of the federal treasury.
        let (province_code, city_code) = split_province_city(CITIZENCHAIN_FOUNDATION.cid_number)?;

        if citizen_exists(db, province_code.as_str(), cid_number.as_str())? {
            return Ok(false);
        }

        let rt = tokio::runtime::Runtime::new()
            .map_err(|e| format!("create genesis citizen chain runtime failed: {e}"))?;
        let snapshot = rt.block_on(read_finalized_citizen_identity(cid_number.as_str()))?;
        if snapshot.cid_status == FinalizedCidStatus::Missing {
            return Err("genesis citizen CID is missing from finalized chain".to_string());
        }
        let audit_account_id = snapshot
            .account_id
            .ok_or_else(|| "genesis citizen account binding missing".to_string())?;
        let current_account_id = (snapshot.cid_status == FinalizedCidStatus::Active)
            .then(|| format!("0x{}", hex::encode(audit_account_id)));
        let creator_account_id = format!("0x{}", hex::encode(audit_account_id));
        let finalized_block_hash = format!("0x{}", hex::encode(snapshot.finalized_block_hash));
        let voting_eligible =
            snapshot.cid_status == FinalizedCidStatus::Active && snapshot.voting.is_some();
        let passport_valid_from = snapshot
            .voting
            .as_ref()
            .map(|identity| identity.passport_valid_from);
        let passport_valid_from = super::chain_date(passport_valid_from)?.unwrap_or_default();
        let passport_valid_until = snapshot
            .voting
            .as_ref()
            .map(|identity| identity.passport_valid_until);
        let passport_valid_until = super::chain_date(passport_valid_until)?.unwrap_or_default();
        let now = Utc::now();
        let record = CitizenRecord {
            id: 0, // 与普通投影共用数据库原子 ID 分配。 / Shared database atomic ID allocation with ordinary projection.
            cid_number: cid_number.clone(),
            // 链下正本(护照号/证件/居住地/护照有效期)留空,注册局后续补充,投影/播种不伪造。 / The original under the chain (passport number/certificate/place of residence/passport validity period) should be left blank, and the registry will supplement it later. The projection/sowing will not be forged.
            passport_no: String::new(),
            family_name: LEGAL_REPRESENTATIVE_FAMILY_NAME.to_string(),
            given_name: LEGAL_REPRESENTATIVE_GIVEN_NAME.to_string(),
            citizen_sex: String::new(),
            citizen_birth_date: String::new(),
            account_id: current_account_id,
            binding_block_number: Some(i64::from(snapshot.finalized_block_number)),
            binding_block_hash: Some(finalized_block_hash),
            citizen_status: if snapshot.cid_status == FinalizedCidStatus::Active {
                CitizenStatus::Normal
            } else {
                CitizenStatus::Revoked
            },
            voting_eligible,
            passport_valid_from,
            passport_valid_until,
            status_updated_at: Some(now.timestamp()),
            province_code,
            city_code,
            town_code: String::new(),
            birth_province_code: String::new(),
            birth_city_code: String::new(),
            birth_town_code: String::new(),
            archive_hash: None,
            onchain_tx_hash: None,
            onchain_block_number: None,
            onchain_at: None,
            // 创建来源只是链下审计字段；即使 CID 后续换绑，也不把它解释为当前控制账户。 / The creation source is only an off-chain audit field; even if the CID is subsequently changed, it is not interpreted as the current control account.
            creator_account_id,
            created_at: now,
            updater_account_id: None,
            updated_at: now,
        };
        db.upsert_citizen_row(&record)?;
        Ok(true)
    }

    fn institution_exists(db: &Db, cid_number: &str) -> Result<bool, String> {
        let cid_number = cid_number.to_string();
        db.with_client(move |conn| {
            let row = conn
                .read_optional(
                    nodeon::sql::projection::INSTITUTION_EXISTS_SELECT,
                    &[&cid_number],
                )
                .map_err(|e| format!("query genesis institution existence failed: {e}"))?;
            Ok(row.is_some())
        })
    }

    /// 市/省注册局启动时回填其作用域内的创世私权机构(基金会)。 / When the municipal/provincial registration bureau is launched, it is re-filled in the private rights institution (foundation) in its scope.
    ///
    /// 仅当本节点作用域(其自身机构 CID 的省市)== 基金会所在省市(绥阳)时回填;联邦节点不做 / Only when the scope of this node (the province and city of its own institution CID) == the province and city where the foundation is located (Suiyang) is filled in; the federal node does not do
    /// (它按 M3 drill-in 投影);本地已存在则跳过(幂等)。需读链(`institution_lookup` 已查 / (it uses the M3 drill-in projection); skip existing local records idempotently. A chain read is required; institution_lookup has already queried
    /// PrivateEntity);链不可达则返回 Err,由调用方告警跳过,不阻断启动。 / PrivateEntity); If the chain cannot be reached, it will return Err, which will be skipped by the caller's alarm and will not block the start.
    ///
    /// 返回 `true` 表示本次真正写入;`false` 表示按规则跳过。 / Returning `true` means that this is really written; `false` means skipping according to the rule.
    pub(crate) fn backfill_genesis_private_blocking(db: &Db) -> Result<bool, String> {
        let Some(binding) = active_node_binding(db)? else {
            return Ok(false);
        };
        if is_tier1_registry(binding.institution_code.as_str()) {
            return Ok(false); // 联邦节点走 M3,不做市级私权回填 / Federal node goes M3, do not fill in municipal private rights
        }
        let foundation_cid = CITIZENCHAIN_FOUNDATION.cid_number.to_string();
        let (found_province, found_city) = split_province_city(foundation_cid.as_str())?;
        let (node_province, node_city) = split_province_city(binding.institution_cid_number.as_str())?;
        if node_province != found_province || node_city != found_city {
            return Ok(false); // 基金会不在本注册局作用域 / The foundation is not in the scope of this registry.
        }
        if institution_exists(db, foundation_cid.as_str())? {
            return Ok(false);
        }

        // 读链权威:基金会私权机构信息(institution_lookup 依次查公权/私权,私权命中)。 / Read chain authority: information of the foundation's private rights institutions (institution_lookup check public rights/private rights in turn, private rights hit).
        let rt = tokio::runtime::Runtime::new()
            .map_err(|e| format!("build genesis private backfill runtime failed: {e}"))?;
        let chain_inst = rt
            .block_on(institution_lookup(foundation_cid.as_str()))?
            .ok_or_else(|| format!("genesis foundation {foundation_cid} not found on chain"))?;

        let parts = parse_cid_number_parts(foundation_cid.as_str())
            .map_err(|e| format!("genesis foundation cid invalid: {e}"))?;
        // 中文注释：法定代表人姓名与账户均以链上创世记录为权威，不从本地补造或覆盖。 / Chinese annotation: The name and account of the legal representative are based on the creation record on the chain, and are not made up or covered locally.
        let legal_representative = chain_inst
            .legal_representative
            .map(|lr| LegalRepresentative {
                family_name: String::from_utf8_lossy(&lr.family_name).into_owned(),
                given_name: String::from_utf8_lossy(&lr.given_name).into_owned(),
                cid_number: String::from_utf8_lossy(&lr.cid_number).into_owned(),
                account_id: lr
                    .account_id
                    .map(|account| format!("0x{}", hex::encode(account))),
            });
        let now = Utc::now();
        // 私权列表 SQL 要求 private_type 非空;链上无此字段,按机构码确定性派生(基金会 SFGY → WELFARE)。 / Private rights list SQL requires private_type to be non-empty; there is no such field on the chain, derived according to institutional code certainty (foundation SFGY → WELFARE).
        let derived_private_type = nodeon::institutions::private_type_code_from_institution_code(
            &parts.institution_code_text,
        )
        .map(str::to_string);
        let inst = Institution {
            status: "ACTIVE".to_string(),
            chain_status: Some("ACTIVE_ON_CHAIN".to_string()),
            subject_property: Institution::subject_property_for_code(&parts.institution_code_text)?,
            cid_number: foundation_cid.clone(),
            full_name: Some(String::from_utf8_lossy(&chain_inst.full_name).into_owned()),
            short_name: Some(String::from_utf8_lossy(&chain_inst.short_name).into_owned()),
            full_name_zh: Some(String::from_utf8_lossy(&chain_inst.full_name_zh).into_owned()),
            short_name_zh: Some(String::from_utf8_lossy(&chain_inst.short_name_zh).into_owned()),
            full_name_en: Some(String::from_utf8_lossy(&chain_inst.full_name_en).into_owned()),
            short_name_en: Some(String::from_utf8_lossy(&chain_inst.short_name_en).into_owned()),
            category: InstitutionCategory::PrivateInstitution,
            p1: if parts.profit { "1" } else { "0" }.to_string(),
            // 行政区名字不入库(china.sqlite 单源,读时派生),只存代码。 / The name of the administrative district is not included in the library (china.sqlite single source, derived when reading), only the code is stored.
            province_name: String::new(),
            city_name: String::new(),
            town_name: String::new(),
            province_code: found_province,
            city_code: found_city,
            town_code: String::from_utf8_lossy(&chain_inst.town_code).into_owned(),
            institution_code: parts.institution_code_text,
            education_type: None,
            private_type: derived_private_type,
            partnership_kind: None,
            has_legal_personality: Some(true), // 私权法人 / Private legal person
            parent_cid_number: None,
            legal_representative,
            photo_path: None,
            photo_name: None,
            photo_mime: None,
            photo_size: None,
            creator_account_id: None, // 链上创世投影无独立创建人 / There is no independent creator in the chain creation projection.
            created_at: now,
        };
        db.upsert_institution_row(&inst)?;
        Ok(true)
    }

    #[cfg(test)]
    mod tests {
        registry_projection_tests!(projection_genesis);
    }
}

/// 待送回执与注册局最终确认同事务提交，失败后只重送回执。
pub(crate) fn queue_real_name(
    tx: &mut postgres::Transaction<'_>,
    cid: &str,
    snapshot: &nodeon::chain_identity::FinalizedCitizenIdentity,
) -> Result<(), String> {
    let genesis_hash = format!("0x{}", hex::encode(snapshot.genesis_hash));
    let block_number = i64::from(snapshot.finalized_block_number);
    let block_hash = format!("0x{}", hex::encode(snapshot.finalized_block_hash));
    tx.write_rows(
        nodeon::sql::projection::QUEUE_REAL_NAME_INSERT,
        &[&genesis_hash, &cid, &block_number, &block_hash],
    )
    .map(|_| ())
    .map_err(|error| error.to_string())
}

pub(crate) async fn real_name_worker(db: Db) {
    let Ok(key) = std::env::var("REAL_NAME_SYNC_KEY") else {
        tracing::warn!("实名回执密钥未配置，保留待送记录");
        return;
    };
    if key.len() != 64 || !key.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) {
        tracing::warn!("实名回执密钥格式无效，保留待送记录");
        return;
    }
    let Ok(client) = reqwest::Client::builder()
        .no_proxy()
        .https_only(true)
        .redirect(reqwest::redirect::Policy::none())
        .timeout(std::time::Duration::from_secs(8))
        .build() else {
        tracing::warn!("实名回执 HTTPS 客户端不可用，保留待送记录");
        return;
    };
    loop {
        if let Err(error) = send_real_name(&db, &client, &key).await {
            tracing::warn!(error = %error, "实名回执待重试");
        }
        tokio::time::sleep(std::time::Duration::from_secs(5)).await;
    }
}

async fn send_real_name(db: &Db, client: &reqwest::Client, key: &str) -> Result<(), String> {
    let rows = db.with_client(|conn| {
        conn.read_rows(
            nodeon::sql::projection::SEND_REAL_NAME_WITH,
            &[],
        )
        .map_err(|error| error.to_string())
    })?;
    let Some(row) = rows.first() else { return Ok(()) };
    let genesis: String = row.get(0);
    let cid: String = row.get(1);
    let block_number: i64 = row.get(2);
    let block_hash: String = row.get(3);
    let spec = chains::by_genesis(&genesis)?;
    let chain_id = spec["id"].as_str().ok_or("实名回执缺少链 ID")?;
    let origin = spec["properties"]["apiUrl"].as_str().ok_or("实名回执缺少服务地址")?;
    let endpoint = format!("{}/user/identity/real-name", origin.trim_end_matches('/'));
    let body = serde_json::json!({
        "user": {"cid_number":cid,"chain_id":chain_id,"genesis_hash":genesis},
        "block_number":block_number,
        "block_hash":block_hash
    });
    let reply = client.post(endpoint).bearer_auth(key).json(&body).send().await
        .map_err(|_| "实名回执 HTTPS 请求失败")?;
    if reply.status() != reqwest::StatusCode::OK {
        return Err(format!("实名回执 HTTP {}", reply.status().as_u16()));
    }
    let ack = reply.json::<serde_json::Value>().await.map_err(|_| "实名回执响应无效")?;
    if ack != serde_json::json!({"is_ok":true}) {
        return Err("实名回执响应无效".into());
    }
    db.with_client(|conn| {
        conn.write_rows(
            nodeon::sql::projection::SEND_REAL_NAME_DELETE,
            &[&genesis, &cid, &block_number, &block_hash],
        )
        .map(|_| ())
        .map_err(|error| error.to_string())
    })
}

/// 目录快照跟随最终块，按完整链身份和块哈希判断能否继续增量读取。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct DirectoryHead {
    pub(crate) genesis: [u8; 32],
    pub(crate) hash: [u8; 32],
    pub(crate) height: u32,
}

impl DirectoryHead {
    pub(crate) fn at(view: &nodeon::chain_runtime::FinalizedChainView) -> Self {
        Self { genesis: view.genesis(), hash: view.hash(), height: view.block_height() }
    }

    pub(crate) fn check_after(self, previous: Self) -> Result<(), String> {
        if self.genesis == previous.genesis &&
            (self.height < previous.height || (self.height == previous.height && self.hash != previous.hash))
        {
            return Err("登记目录最终块版本冲突".into());
        }
        Ok(())
    }
}

/// 复用投影事件。快照未建或相隔过远时，调用方按目标块重读链上目录。
pub(crate) async fn directory_changes(
    previous: DirectoryHead, target: DirectoryHead,
) -> Result<Option<(std::collections::BTreeSet<String>, std::collections::BTreeSet<String>)>, String> {
    use onstate::client::indexer::event_parser::collect_entity_projection_cids;
    if previous.genesis != target.genesis || target.height.saturating_sub(previous.height) > 64 {
        return Ok(None);
    }
    let ws = nodeon::chain_url::chain_ws_url()?;
    let rpc_client = nodeon::chain_url::rpc_client(&ws).await?;
    let rpc = subxt::backend::legacy::LegacyRpcMethods::<subxt::PolkadotConfig>::new(rpc_client.clone());
    let client = subxt::OnlineClient::<subxt::PolkadotConfig>::from_rpc_client(rpc_client)
        .await.map_err(|error| error.to_string())?;
    if client.genesis_hash().0 != target.genesis {
        return Err("登记目录所属链已变化".into());
    }
    let mut parent = previous.hash;
    let mut people = std::collections::BTreeSet::new();
    let mut institutions = std::collections::BTreeSet::new();
    for height in previous.height.saturating_add(1)..=target.height {
        let Some(hash) = rpc.chain_get_block_hash(Some(height.into())).await.map_err(|error| error.to_string())? else {
            return Ok(None);
        };
        let block = client.blocks().at(hash).await.map_err(|error| error.to_string())?;
        if block.header().parent_hash.0 != parent {
            return Err("登记目录最终块不连续".into());
        }
        let events = block.events().await.map_err(|error| error.to_string())?;
        let changes = collect_entity_projection_cids(&events)?;
        people.extend(changes.citizens);
        institutions.extend(changes.institutions);
        institutions.extend(changes.deregistered.into_iter().filter_map(|(kind, cid)| {
            (kind == EntityKind::Public || kind == EntityKind::Private).then_some(cid)
        }));
        parent = hash.0;
    }
    if parent != target.hash {
        return Err("登记目录最终块锚点不符".into());
    }
    Ok(Some((people, institutions)))
}

pub(crate) async fn entity_projection_worker(db_pool: Db) {
    loop {
        if let Err(error) = project_entities_once(&db_pool).await {
            tracing::warn!(error = %error, "registry entity projection paused; cursor retained for retry");
        }
        tokio::time::sleep(std::time::Duration::from_secs(5)).await;
    }
}
async fn project_entities_once(db_pool: &Db) -> Result<(), String> {
    use crate::projection;
    let Some(binding) = projection::projection_binding(db_pool)? else {
        return Ok(());
    };
    let ws_url = nodeon::chain_url::chain_ws_url()?;
    let rpc_client = nodeon::chain_url::rpc_client(&ws_url).await?;
    let rpc =
        subxt::backend::legacy::LegacyRpcMethods::<subxt::PolkadotConfig>::new(rpc_client.clone());
    let client = subxt::OnlineClient::<subxt::PolkadotConfig>::from_rpc_client(rpc_client)
        .await
        .map_err(|e| format!("connect entity projection failed: {e}"))?;
    let genesis = format!("{:#x}", client.genesis_hash());
    let head_hash = rpc
        .chain_get_finalized_head()
        .await
        .map_err(|e| format!("read entity finalized head failed: {e}"))?;
    let head = rpc
        .chain_get_header(Some(head_hash))
        .await
        .map_err(|e| format!("read entity finalized header failed: {e}"))?
        .ok_or("entity finalized header missing")?;
    let latest = i64::from(head.number);
    let mut cursor = match projection::projection_cursor(db_pool, &binding.key(&genesis), &genesis)?
    {
        Some(cursor) => cursor,
        None => {
            // 初始化/补漏只读固定 finalized 快照，不重写交易流水，也不清除链下正本。 / Initialization and gap filling read only a fixed finalized snapshot; they neither rewrite the transaction history nor clear the authoritative off-chain records.
            let batch =
                projection::prepare_projection_snapshot(db_pool, &binding.scope, head_hash.0)
                    .await?;
            projection::commit_projection_batch(
                db_pool,
                &binding,
                &genesis,
                None,
                latest,
                &format!("{head_hash:#x}"),
                &batch,
            )?;
            return Ok(());
        }
    };
    if cursor.0 > latest {
        return Err("entity projection cursor is ahead of finalized chain".into());
    }
    // 每轮最多 64 块，绑定改变时尽快交回下一轮；每块都在事务内重核绑定。 / Each round has a maximum of 64 blocks, and it should be returned to the next round as soon as possible when the binding is changed; each block is re-bound in the transaction.
    let end = latest.min(cursor.0.saturating_add(64));
    while cursor.0 < end {
        let number = cursor.0 + 1;
        let hash = rpc
            .chain_get_block_hash(Some(
                (u32::try_from(number).map_err(|_| "entity block exceeds u32")?).into(),
            ))
            .await
            .map_err(|e| format!("read entity block hash failed: {e}"))?
            .ok_or("entity block hash missing")?;
        let block = client
            .blocks()
            .at(hash)
            .await
            .map_err(|e| format!("read entity block failed: {e}"))?;
        if format!("{:#x}", block.header().parent_hash) != cursor.1 {
            return Err("entity projection parent hash mismatch".into());
        }
        let events = block
            .events()
            .await
            .map_err(|e| format!("read entity events failed: {e}"))?;
        let changes = onstate::client::indexer::event_parser::collect_entity_projection_cids(&events)?;
        let mut batch = projection::prepare_projection_batch(&changes.citizens, &changes.institutions, hash.0).await?;
        for (kind, cid) in changes.deregistered {
            // 同块重新登记时以块末状态为准；登记机关暂不可读也不能据此清理档案。
            let present = match kind {
                EntityKind::Citizen => batch.citizens.iter().any(|citizen| citizen.cid_number == cid),
                EntityKind::Private | EntityKind::Public => institution_lookup_at(&cid, Some(hash.0)).await?.is_some(),
            };
            if !present {
                batch.deregistered.push((kind, cid));
            }
        }
        let hash_text = format!("{hash:#x}");
        if !projection::commit_projection_batch(
            db_pool,
            &binding,
            &genesis,
            Some(cursor.0),
            number,
            &hash_text,
            &batch,
        )? {
            return Ok(());
        }
        cursor = (number, hash_text);
    }
    Ok(())
}

#[cfg(test)]
use nodeon::institutions::merge_institution_record;

mod finalized {
    //! 只读最终块扫描，供本局投影、补录和按市同步。

    use codec::Decode;
    use nodeon::chain_runtime::FinalizedChainView;
    use subxt::dynamic;

    /// 链上公民竞选身份专属公开档案(投票身份为 None)。 / Exclusive public file of on-chain citizen election status (voting identity is None).
    pub(super) struct OnChainCandidate {
        pub family_name: Vec<u8>,
        pub given_name: Vec<u8>,
        pub citizen_sex: u8,
        pub birth_date: u32,
        pub birth_province_code: String,
        pub birth_city_code: String,
        pub birth_town_code: String,
    }

    /// 链上单个公民的完整投影数据(供 registry::projection 映射为 ChainCitizen)。 / The complete projection data of a single citizen on the chain (for registry::projection mapping to ChainCitizen).
    pub(super) struct OnChainCitizenDetail {
        pub cid_number: String,
        /// 居住省/市/镇码(= 归属地);优先取 VotingIdentity,回落 CidRegistry(镇为空)。 / Residence province/city/town code (= place of residence); priority is given to VotingIdentity, and back to CidRegistry (town is empty).
        pub residence_province_code: String,
        pub residence_city_code: String,
        pub residence_town_code: String,
        /// 绑定链账户的 raw 32 字节(未绑定为 None)。 / The raw 32 bytes of the binding chain account (not bound as None).
        pub account_id: Option<[u8; 32]>,
        pub binding_block_number: u32,
        pub binding_block_hash: [u8; 32],
        /// citizen_status == Normal / CidRecord.status == Active。
        pub status_normal: bool,
        pub passport_valid_from: Option<u32>,
        pub passport_valid_until: Option<u32>,
        pub candidate: Option<OnChainCandidate>,
    }

    fn on_chain_bytes_to_string(bytes: Vec<u8>) -> String {
        String::from_utf8_lossy(&bytes).into_owned()
    }

    /// 读链上单个公民完整身份；底层统一走同一 finalized 区块的六读闭环快照。 / Read the complete identity of a single citizen on the chain; the bottom of the six-read closed-loop snapshot of the same finalized block.
    /// `None` = 该 CID 未占号；residence/status 优先取 VotingIdentity，回落 CidRegistry。 / `None` = The CID is not occupied; residence/status takes VotingIdentity first and goes back to CidRegistry.
    pub(super) async fn read_chain_citizen_detail(
        cid_number: &str,
    ) -> Result<Option<OnChainCitizenDetail>, String> {
        read_chain_citizen_detail_at(cid_number, None).await
    }

    /// 在指定 finalized 区块读取单个公民；indexer 用事件所在块，普通查询用最新 finalized。 / Read a single citizen in the specified finalized block; indexer uses the block where the event is located, and general queries use the latest finalized.
    pub(super) async fn read_chain_citizen_detail_at(
        cid_number: &str,
        block_hash: Option<[u8; 32]>,
    ) -> Result<Option<OnChainCitizenDetail>, String> {
        use nodeon::chain_identity::{read_citizen_identity_at, FinalizedCidStatus};

        let snapshot = read_citizen_identity_at(cid_number, block_hash).await?;
        if snapshot.cid_status == FinalizedCidStatus::Missing {
            return Ok(None);
        }
        let candidate = snapshot.candidate.map(|candidate| OnChainCandidate {
            family_name: candidate.family_name,
            given_name: candidate.given_name,
            citizen_sex: candidate.citizen_sex,
            birth_date: candidate.birth_date,
            birth_province_code: on_chain_bytes_to_string(candidate.birth_province_code),
            birth_city_code: on_chain_bytes_to_string(candidate.birth_city_code),
            birth_town_code: on_chain_bytes_to_string(candidate.birth_town_code),
        });

        // residence + status:优先 VotingIdentity,回落 CidRegistry(status: 0=Normal/Active)。 / Residence + status: priority VotingIdentity, back to CidRegistry(status: 0=Normal/Active).
        let (province, city, town, status_normal, valid_from, valid_until) = match &snapshot.voting {
            Some(v) => (
                v.residence_province_code.clone(),
                v.residence_city_code.clone(),
                v.residence_town_code.clone(),
                snapshot.cid_status == FinalizedCidStatus::Active && v.citizen_status == 0,
                Some(v.passport_valid_from),
                Some(v.passport_valid_until),
            ),
            None => (
                snapshot.residence_province_code.clone(),
                snapshot.residence_city_code.clone(),
                Vec::new(),
                snapshot.cid_status == FinalizedCidStatus::Active,
                None,
                None,
            ),
        };

        Ok(Some(OnChainCitizenDetail {
            cid_number: cid_number.to_string(),
            residence_province_code: on_chain_bytes_to_string(province),
            residence_city_code: on_chain_bytes_to_string(city),
            residence_town_code: on_chain_bytes_to_string(town),
            // Revoked 记录可能仍保留链上映射供审计，但本地不得把它展示成有效当前账户。 / The Revoked record may still retain the mapping on the chain for audit, but it may not be displayed locally as a valid current account.
            account_id: (snapshot.cid_status == FinalizedCidStatus::Active)
                .then_some(snapshot.account_id)
                .flatten(),
            binding_block_number: snapshot.finalized_block_number,
            binding_block_hash: snapshot.finalized_block_hash,
            status_normal,
            passport_valid_from: valid_from,
            passport_valid_until: valid_until,
            candidate,
        }))
    }

    /// 前缀扫描链上 `Identity::CidRegistry`,回调 residence 落在指定 (省,市) 的公民 CID。 / Scan the prefix `Identity::CidRegistry` on the chain, and call back residence to the citizen CID of the designated (provincial, city).
    /// 供联邦 drill-in 按市枚举本市公民(链上无按市索引,故过滤全表 residence)。 / For federal drill-in to list the citizens of the city by city (there is no city index on the chain, so the full list residence is filtered).
    pub(super) async fn for_each_chain_citizen_cid_in_scope(
        province_code: &str,
        city_code: &str,
        f: impl FnMut(String),
    ) -> Result<usize, String> {
        for_each_chain_citizen_cid_in_scope_at(province_code, city_code, None, f).await
    }

    pub(super) async fn for_each_chain_citizen_cid_in_scope_at(
        province_code: &str,
        city_code: &str,
        block_hash: Option<[u8; 32]>,
        mut f: impl FnMut(String),
    ) -> Result<usize, String> {
        #[derive(Decode)]
        struct RawCidRecord {
            _registrar_cid_number: Vec<u8>,
            _commitment: [u8; 32],
            province: Vec<u8>,
            city: Vec<u8>,
            _status: u8,
            _registered_at: u32,
            _revoked_at: Option<u32>,
        }
        let finalized = FinalizedChainView::connect_at(block_hash).await?;
        let storage = finalized.storage();
        let query = dynamic::storage(storage.pallet_name(10)?, "CidRegistry", Vec::<dynamic::Value>::new());
        let mut iter = storage
            .iter(query)
            .await
            .map_err(|e| format!("iterate CidRegistry failed: {e}"))?;
        let mut count = 0usize;
        while let Some(item) = iter.next().await {
            let kv = item.map_err(|e| format!("read CidRegistry entry failed: {e}"))?;
            // 键 = 32 前缀 + 16 blake2_128 + SCALE(cid);取尾段解出号字节。 / Key = 32 prefix + 16 blake2_128 + SCALE(cid); take the last paragraph to solve the number byte.
            let mut cursor = kv
                .key_bytes
                .get(48..)
                .ok_or("entity storage key too short")?;
            let cid: Vec<u8> = codec::Decode::decode(&mut cursor)
                .map_err(|e| format!("decode CidRegistry key failed: {e}"))?;
            let mut raw = kv.value.encoded();
            let record = RawCidRecord::decode(&mut raw)
                .map_err(|e| format!("decode CidRegistry record failed: {e}"))?;
            let cid_str = String::from_utf8(cid).map_err(|_| "citizen CID is not UTF-8")?;
            let voting = nodeon::chain_identity::read_voting_identity_at(&storage, &cid_str).await?;
            let (province, city) = match voting {
                Some(voting) => (voting.residence_province_code, voting.residence_city_code),
                None => (record.province, record.city),
            };
            if on_chain_bytes_to_string(province) == province_code
                && on_chain_bytes_to_string(city) == city_code
            {
                f(cid_str);
                count += 1;
            }
        }
        Ok(count)
    }

    /// 前缀扫描链上 `PrivateEntity::Institutions`,回调每个私权机构 CID 字符串。 / The prefix scans `PrivateEntity::Institutions` on the chain and calls back the CID string of each private authority.
    /// 归属市由 CID 市码决定,过滤在调用方(或投影层按作用域再判)。 / The belonging city is determined by the CID city code, and the filtering is on the caller (or the projection layer is judged according to the scope).
    pub(super) async fn for_each_chain_private_institution_cid(
        f: impl FnMut(String),
    ) -> Result<usize, String> {
        for_each_chain_private_institution_cid_at(None, f).await
    }

    pub(super) async fn for_each_chain_private_institution_cid_at(
        block_hash: Option<[u8; 32]>,
        mut f: impl FnMut(String),
    ) -> Result<usize, String> {
        let finalized = FinalizedChainView::connect_at(block_hash).await?;
        let storage = finalized.storage();
        let query = dynamic::storage(
            storage.pallet_name(31)?,
            "Institutions",
            Vec::<dynamic::Value>::new(),
        );
        let mut iter = storage
            .iter(query)
            .await
            .map_err(|e| format!("iterate private institutions failed: {e}"))?;
        let mut count = 0usize;
        while let Some(item) = iter.next().await {
            let kv = item.map_err(|e| format!("read private institution entry failed: {e}"))?;
            let mut cursor = kv
                .key_bytes
                .get(48..)
                .ok_or("entity storage key too short")?;
            let cid: Vec<u8> = codec::Decode::decode(&mut cursor)
                .map_err(|e| format!("decode private institution key failed: {e}"))?;
            let cid_str = String::from_utf8(cid).map_err(|_| "institution CID is not UTF-8")?;
            f(cid_str);
            count += 1;
        }
        Ok(count)
    }
}
