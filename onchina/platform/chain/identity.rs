//! 在同一最终块严格读取CID登记、账户绑定及投票和参选身份。 / Strictly read the CID registration, account binding, voting and candidate identity in the same final block.

use codec::Decode;
use subxt::backend::legacy::LegacyRpcMethods;
use subxt::dynamic;
use subxt::{OnlineClient, PolkadotConfig};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FinalizedCidStatus {
    Missing,
    Active,
    Revoked,
}

impl FinalizedCidStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Missing => "MISSING",
            Self::Active => "ACTIVE",
            Self::Revoked => "REVOKED",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FinalizedVotingIdentity {
    pub passport_valid_from: u32,
    pub passport_valid_until: u32,
    pub citizen_status: u8,
    pub residence_province_code: Vec<u8>,
    pub residence_city_code: Vec<u8>,
    pub residence_town_code: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FinalizedCandidateIdentity {
    pub birth_province_code: Vec<u8>,
    pub birth_city_code: Vec<u8>,
    pub birth_town_code: Vec<u8>,
    pub family_name: Vec<u8>,
    pub given_name: Vec<u8>,
    pub citizen_sex: u8,
    pub birth_date: u32,
}

/// 同一个 finalized 区块中的完整 CID 公开身份快照。 / A snapshot of the complete CID public identity in the same finalized block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FinalizedCitizenIdentity {
    pub genesis_hash: [u8; 32],
    pub finalized_block_hash: [u8; 32],
    pub finalized_block_number: u32,
    pub chain_now_seconds: u64,
    pub cid_status: FinalizedCidStatus,
    pub registrar_cid_number: Option<Vec<u8>>,
    pub commitment: Option<[u8; 32]>,
    pub residence_province_code: Vec<u8>,
    pub residence_city_code: Vec<u8>,
    pub account_id: Option<[u8; 32]>,
    pub backups: Option<[[u8; 32]; 2]>,
    pub binding_revision: Option<u64>,
    /// 该 CID 当前身份版本；每次身份写入单调 +1，尚无身份时为 0。 / The current identity version of the CID; each time the identity is written monotonous +1, it is 0 when there is no identity.
    pub identity_version: u64,
    pub voting: Option<FinalizedVotingIdentity>,
    pub candidate: Option<FinalizedCandidateIdentity>,
}

impl FinalizedCitizenIdentity {
    pub fn account_at_slot(&self, slot: u8) -> Option<[u8; 32]> {
        match slot {
            0 => self.account_id,
            1 | 2 => self.backups.map(|accounts| accounts[usize::from(slot - 1)]),
            _ => None,
        }
    }

    pub fn is_unoccupied(&self) -> bool {
        self.cid_status == FinalizedCidStatus::Missing
    }

    pub fn active_binding(&self) -> Option<([u8; 32], u64)> {
        match (self.cid_status, self.account_id, self.binding_revision) {
            (FinalizedCidStatus::Active, Some(account_id), Some(revision)) if revision > 0 => {
                Some((account_id, revision))
            }
            _ => None,
        }
    }

}

#[derive(Decode)]
struct RawCidRecord {
    registrar_cid_number: Vec<u8>,
    commitment: [u8; 32],
    residence_province_code: Vec<u8>,
    residence_city_code: Vec<u8>,
    status: u8,
    _registered_at: u32,
    _revoked_at: Option<u32>,
}

#[derive(Decode)]
struct RawVotingIdentity {
    passport_valid_from: u32,
    passport_valid_until: u32,
    citizen_status: u8,
    residence_province_code: Vec<u8>,
    residence_city_code: Vec<u8>,
    residence_town_code: Vec<u8>,
    _updated_at: u32,
}

#[derive(Decode)]
struct RawCandidateIdentity {
    birth_province_code: Vec<u8>,
    birth_city_code: Vec<u8>,
    birth_town_code: Vec<u8>,
    family_name: Vec<u8>,
    given_name: Vec<u8>,
    citizen_sex: u8,
    birth_date: u32,
    _updated_at: u32,
}

fn decode_all<T: Decode>(encoded: &[u8], field: &str) -> Result<T, String> {
    let mut input = encoded;
    let value = T::decode(&mut input).map_err(|e| format!("decode {field} failed: {e}"))?;
    if !input.is_empty() {
        return Err(format!(
            "decode {field} left {} trailing bytes",
            input.len()
        ));
    }
    Ok(value)
}

/// 在调用方已经固定的 finalized storage 上解析 CID 当前绑定账户。 / Parse the current binding account of CID on the finalized storage that has been fixed by the caller.
///
/// 本入口只服务管理员签名授权，不另建身份真源：登记状态、正向绑定、绑定版本与 / This entrance only serves the administrator's signature authorization, and does not build a separate identity source: registration status, positive binding, binding version and
/// `CidByAccountId` 反向闭环仍全部读取该区块真实元数据定位的身份模块。返回 `None` 表示 CID 不存在、 / `CidByAccountId` reverse closed loop still reads all the identity modules of the real metadata positioning of the block. Returning `None` means that CID does not exist,
/// 已撤销或没有有效当前绑定；闭环损坏则返回错误并拒绝授权。 / Revoked or no valid current binding; closed-loop damage returns an error and refuses authorization.
pub(crate) async fn read_active_cid_account_id_at(
    storage: &crate::chain_runtime::ChainStorage,
    cid_number: &str,
) -> Result<Option<[u8; 32]>, String> {
    let cid_key = || vec![dynamic::Value::from_bytes(cid_number.as_bytes())];
    let cid_record = storage
        .fetch(&dynamic::storage(storage.pallet_name(10)?, "CidRegistry", cid_key()))
        .await
        .map_err(|e| format!("fetch CidRegistry {cid_number} failed: {e}"))?
        .map(|value| {
            decode_all::<RawCidRecord>(value.encoded(), &format!("CidRegistry {cid_number}"))
        })
        .transpose()?;
    let account_id = storage
        .fetch(&dynamic::storage(storage.pallet_name(10)?, "AccountIdByCid", cid_key()))
        .await
        .map_err(|e| format!("fetch AccountIdByCid {cid_number} failed: {e}"))?
        .map(|value| {
            decode_all::<[u8; 32]>(value.encoded(), &format!("AccountIdByCid {cid_number}"))
        })
        .transpose()?;
    let binding_revision = storage
        .fetch(&dynamic::storage(
            storage.pallet_name(10)?,
            "BindingRevisionByCid",
            cid_key(),
        ))
        .await
        .map_err(|e| format!("fetch BindingRevisionByCid {cid_number} failed: {e}"))?
        .map(|value| {
            decode_all::<u64>(
                value.encoded(),
                &format!("BindingRevisionByCid {cid_number}"),
            )
        })
        .transpose()?;
    let cid_status = match cid_record {
        None => FinalizedCidStatus::Missing,
        Some(record) => match record.status {
            0 => FinalizedCidStatus::Active,
            1 => FinalizedCidStatus::Revoked,
            other => {
                return Err(format!(
                    "CidRegistry {cid_number} has unknown status {other}"
                ));
            }
        },
    };
    validate_binding_closure(
        storage,
        cid_number,
        cid_status,
        account_id,
        binding_revision,
        false,
        false,
    )
    .await?;
    Ok(match (cid_status, account_id, binding_revision) {
        (FinalizedCidStatus::Active, Some(account_id), Some(revision)) if revision > 0 => {
            Some(account_id)
        }
        _ => None,
    })
}

/// 由当前签名账户读取其唯一有效 CID，并复核 CID → AccountId 正向绑定闭环。 / The current signature account reads its unique valid CID and reviews CID → AccountId positive binding closed loop.
pub(crate) async fn read_active_cid_number_by_account_id_at(
    storage: &crate::chain_runtime::ChainStorage,
    account_id: [u8; 32],
) -> Result<Option<Vec<u8>>, String> {
    let Some(value) = storage
        .fetch(&dynamic::storage(
            storage.pallet_name(10)?,
            "CidByAccountId",
            vec![dynamic::Value::from_bytes(account_id)],
        ))
        .await
        .map_err(|e| format!("fetch CidByAccountId failed: {e}"))?
    else {
        return Ok(None);
    };
    let cid_number = decode_all::<Vec<u8>>(value.encoded(), "CidByAccountId")?;
    let cid_number_text = std::str::from_utf8(cid_number.as_slice())
        .map_err(|_| "CidByAccountId is not UTF-8".to_string())?;
    let current_account_id = read_active_cid_account_id_at(storage, cid_number_text)
        .await?
        .ok_or_else(|| "CidByAccountId points to a CID without active binding".to_string())?;
    if current_account_id != account_id {
        let cid_key = vec![dynamic::Value::from_bytes(&cid_number)];
        let backups = storage.fetch(&dynamic::storage(
            storage.pallet_name(10)?, "BackupAccountsByCid", cid_key,
        )).await.map_err(|error| error.to_string())?
            .ok_or_else(|| "CID has no backup bindings".to_string())?;
        let backups = decode_all::<[[u8; 32]; 2]>(backups.encoded(), "BackupAccountsByCid")?;
        if backups[0] == backups[1] || backups.contains(&current_account_id) || !backups.contains(&account_id) {
            return Err("CID backup account binding mismatch".to_string());
        }
    }
    Ok(Some(cid_number))
}

/// 读取最新 finalized CID 身份快照。 / Read the latest finalized CID identity snapshot.
async fn read_cid_record(
    storage: &crate::chain_runtime::ChainStorage,
    cid_number: &str,
) -> Result<Option<RawCidRecord>, String> {
    Ok(match storage
        .fetch(&dynamic::storage(storage.pallet_name(10)?, "CidRegistry", vec![dynamic::Value::from_bytes(cid_number.as_bytes())]))
        .await
        .map_err(|e| format!("fetch CidRegistry {cid_number} failed: {e}"))?
    {
        Some(value) => Some(decode_all::<RawCidRecord>(
            value.encoded(),
            &format!("CidRegistry {cid_number}"),
        )?),
        None => None,
    })
}

pub async fn read_finalized_cid_registrars(
    cid_numbers: &[&str],
) -> Result<std::collections::HashMap<String, Option<String>>, String> {
    let view = crate::chain_runtime::FinalizedChainView::connect().await?;
    let storage = view.storage();
    let mut names = std::collections::HashMap::new();
    let mut registrars = std::collections::HashMap::new();
    for cid in cid_numbers {
        let record = read_cid_record(&storage, cid).await?;
        let registrar = match record {
            Some(record) if !record.registrar_cid_number.is_empty()
                && record.registrar_cid_number != b"SELF" =>
            {
                let registrar = String::from_utf8(record.registrar_cid_number)
                    .map_err(|e| format!("invalid registrar CID: {e}"))?;
                let name = if let Some(name) = names.get(&registrar) {
                    String::clone(name)
                } else {
                    let name = match finalized_registrar_name(&registrar, view.block_hash.0).await {
                        Ok(name) => name,
                        Err(error) => {
                            tracing::warn!(%error, "resolve citizen registrar name failed");
                            registrar.clone()
                        }
                    };
                    names.insert(registrar, name.clone());
                    name
                };
                Some(name)
            }
            _ => None,
        };
        registrars.insert((*cid).to_owned(), registrar);
    }
    Ok(registrars)
}

pub async fn finalized_registrar_name(cid: &str, block_hash: [u8; 32]) -> Result<String, String> {
    let Some(inst) = crate::chain_runtime::institution_lookup_at(cid, Some(block_hash)).await? else {
        return Ok(cid.to_owned());
    };
    if crate::chain_runtime::is_tier1_registry(
        std::str::from_utf8(&inst.institution_code).unwrap_or_default(),
    ) {
        return Ok("联邦注册局".to_owned());
    }
    for name in [inst.full_name_zh, inst.full_name] {
        if let Ok(name) = String::from_utf8(name) {
            if !name.is_empty() {
                return Ok(name);
            }
        }
    }
    Ok(cid.to_owned())
}

pub async fn read_finalized_citizen_identity(
    cid_number: &str,
) -> Result<FinalizedCitizenIdentity, String> {
    read_citizen_identity_at(cid_number, None).await
}

/// 在指定 finalized 区块读取 CID 身份快照；`None` 时先解析最新 finalized head。 / Read the CID identity snapshot in the specified finalized block; parse the latest finalized head first when `None`.
pub async fn read_citizen_identity_at(
    cid_number: &str,
    block_hash: Option<[u8; 32]>,
) -> Result<FinalizedCitizenIdentity, String> {
    let ws_url = super::chain_url::chain_ws_url()?;
    let rpc_client = super::chain_url::rpc_client(ws_url.as_str())
        .await
        .map_err(|e| format!("connect chain rpc for CID identity failed: {e}"))?;
    let rpc = LegacyRpcMethods::<PolkadotConfig>::new(rpc_client.clone());
    let client = OnlineClient::<PolkadotConfig>::from_rpc_client(rpc_client)
        .await
        .map_err(|e| format!("connect chain client for CID identity failed: {e}"))?;
    let finalized_hash = match block_hash {
        Some(hash) => subxt::utils::H256(hash),
        None => rpc
            .chain_get_finalized_head()
            .await
            .map_err(|e| format!("fetch finalized head for CID identity failed: {e}"))?,
    };
    let finalized_header = rpc
        .chain_get_header(Some(finalized_hash))
        .await
        .map_err(|e| format!("fetch finalized CID identity header failed: {e}"))?
        .ok_or_else(|| "finalized CID identity header missing".to_string())?;
    crate::chain_runtime::pin_state_metadata(&client, &rpc, finalized_hash).await?;
    let storage = crate::chain_runtime::ChainStorage::new(&client, finalized_hash);
    let cid_key = || vec![dynamic::Value::from_bytes(cid_number.as_bytes())];

    let chain_now_millis = storage
        .fetch(&dynamic::storage("Timestamp", "Now", Vec::new()))
        .await
        .map_err(|e| format!("fetch finalized Timestamp.Now failed: {e}"))?
        .map(|value| decode_all::<u64>(value.encoded(), "finalized Timestamp.Now"))
        .transpose()?;
    // 创世块没有 timestamp inherent，Timestamp.Now 缺失是 Substrate 的正常状态； / The creation block has no timestamp inherent, and the absence of Timestamp.Now is the normal state of Substrate;
    // 非创世 finalized 区块必须存在时间戳，否则授权有效期无法安全判定。 / The non-Genesis finalized block must have a timestamp, otherwise the validity of the authorization cannot be safely determined.
    let chain_now_millis = finalized_chain_now_millis(finalized_header.number, chain_now_millis)?;

    let cid_record = read_cid_record(&storage, cid_number).await?;
    let account_id = match storage
        .fetch(&dynamic::storage(storage.pallet_name(10)?, "AccountIdByCid", cid_key()))
        .await
        .map_err(|e| format!("fetch AccountIdByCid {cid_number} failed: {e}"))?
    {
        Some(value) => Some(decode_all::<[u8; 32]>(
            value.encoded(),
            &format!("AccountIdByCid {cid_number}"),
        )?),
        None => None,
    };
    let backups = storage
        .fetch(&dynamic::storage(storage.pallet_name(10)?, "BackupAccountsByCid", cid_key()))
        .await
        .map_err(|error| format!("fetch BackupAccountsByCid {cid_number} failed: {error}"))?
        .map(|value| decode_all::<[[u8; 32]; 2]>(value.encoded(), "BackupAccountsByCid"))
        .transpose()?;
    if let Some([first, second]) = backups {
        let main = account_id.ok_or_else(|| "backup binding has no main account".to_string())?;
        if main == first || main == second || first == second {
            return Err("duplicate CID wallet account".to_string());
        }
        for backup in [first, second] {
            let reverse = storage.fetch(&dynamic::storage(
                storage.pallet_name(10)?, "CidByAccountId", vec![dynamic::Value::from_bytes(backup)],
            )).await.map_err(|error| error.to_string())?
                .ok_or_else(|| "backup reverse binding missing".to_string())?;
            if decode_all::<Vec<u8>>(reverse.encoded(), "CidByAccountId")? != cid_number.as_bytes() {
                return Err("backup reverse binding mismatch".to_string());
            }
        }
    }
    let binding_revision = match storage
        .fetch(&dynamic::storage(
            storage.pallet_name(10)?,
            "BindingRevisionByCid",
            cid_key(),
        ))
        .await
        .map_err(|e| format!("fetch BindingRevisionByCid {cid_number} failed: {e}"))?
    {
        Some(value) => Some(decode_all::<u64>(
            value.encoded(),
            &format!("BindingRevisionByCid {cid_number}"),
        )?),
        None => None,
    };
    // 身份版本：ValueQuery，键不存在即 0（尚未建立任何身份）。 / Identity version: ValueQuery, the key does not exist, that is, 0 (no identity has been established).
    let identity_version = match storage
        .fetch(&dynamic::storage(
            storage.pallet_name(10)?,
            "VotingEligibilityVersionCount",
            cid_key(),
        ))
        .await
        .map_err(|e| format!("fetch VotingEligibilityVersionCount {cid_number} failed: {e}"))?
    {
        Some(value) => decode_all::<u64>(
            value.encoded(),
            &format!("VotingEligibilityVersionCount {cid_number}"),
        )?,
        None => 0,
    };
    let voting = read_voting_identity_at(&storage, cid_number).await?;
    let candidate = match storage
        .fetch(&dynamic::storage(
            storage.pallet_name(10)?,
            "CandidateIdentityByCid",
            cid_key(),
        ))
        .await
        .map_err(|e| format!("fetch CandidateIdentityByCid {cid_number} failed: {e}"))?
    {
        Some(value) => {
            let raw: RawCandidateIdentity = decode_all(
                value.encoded(),
                &format!("CandidateIdentityByCid {cid_number}"),
            )?;
            Some(FinalizedCandidateIdentity {
                birth_province_code: raw.birth_province_code,
                birth_city_code: raw.birth_city_code,
                birth_town_code: raw.birth_town_code,
                family_name: raw.family_name,
                given_name: raw.given_name,
                citizen_sex: raw.citizen_sex,
                birth_date: raw.birth_date,
            })
        }
        None => None,
    };

    let (cid_status, registrar_cid_number, commitment, province, city) = match cid_record {
        None => (
            FinalizedCidStatus::Missing,
            None,
            None,
            Vec::new(),
            Vec::new(),
        ),
        Some(record) => {
            let status = match record.status {
                0 => FinalizedCidStatus::Active,
                1 => FinalizedCidStatus::Revoked,
                other => {
                    return Err(format!(
                        "CidRegistry {cid_number} has unknown status {other}"
                    ));
                }
            };
            (
                status,
                Some(record.registrar_cid_number),
                Some(record.commitment),
                record.residence_province_code,
                record.residence_city_code,
            )
        }
    };

    validate_binding_closure(
        &storage,
        cid_number,
        cid_status,
        account_id,
        binding_revision,
        voting.is_some(),
        candidate.is_some(),
    )
    .await?;

    Ok(FinalizedCitizenIdentity {
        genesis_hash: client.genesis_hash().0,
        finalized_block_hash: finalized_hash.0,
        finalized_block_number: finalized_header.number,
        chain_now_seconds: chain_now_millis / 1000,
        cid_status,
        registrar_cid_number,
        commitment,
        identity_version,
        residence_province_code: province,
        residence_city_code: city,
        account_id,
        backups,
        binding_revision,
        voting,
        candidate,
    })
}

fn finalized_chain_now_millis(
    finalized_block_number: u32,
    chain_now_millis: Option<u64>,
) -> Result<u64, String> {
    match (finalized_block_number, chain_now_millis) {
        (_, Some(value)) => Ok(value),
        (0, None) => Ok(0),
        (_, None) => Err("finalized Timestamp.Now missing outside genesis".to_string()),
    }
}

/// 在调用方已经固定的 storage 视图读取投票身份，供全量地域枚举与完整快照共用。 / Read the voting identity in the storage view that has been fixed by the caller, so that the full geographical enumeration can be shared with the complete snapshot.
pub(crate) async fn read_voting_identity_at(
    storage: &crate::chain_runtime::ChainStorage,
    cid_number: &str,
) -> Result<Option<FinalizedVotingIdentity>, String> {
    let voting = match storage
        .fetch(&dynamic::storage(
            storage.pallet_name(10)?,
            "VotingIdentityByCid",
            vec![dynamic::Value::from_bytes(cid_number.as_bytes())],
        ))
        .await
        .map_err(|e| format!("fetch VotingIdentityByCid {cid_number} failed: {e}"))?
    {
        Some(value) => {
            let raw: RawVotingIdentity = decode_all(
                value.encoded(),
                &format!("VotingIdentityByCid {cid_number}"),
            )?;
            Some(FinalizedVotingIdentity {
                passport_valid_from: raw.passport_valid_from,
                passport_valid_until: raw.passport_valid_until,
                citizen_status: raw.citizen_status,
                residence_province_code: raw.residence_province_code,
                residence_city_code: raw.residence_city_code,
                residence_town_code: raw.residence_town_code,
            })
        }
        None => None,
    };
    Ok(voting)
}

async fn validate_binding_closure(
    storage: &crate::chain_runtime::ChainStorage,
    cid_number: &str,
    cid_status: FinalizedCidStatus,
    account_id: Option<[u8; 32]>,
    binding_revision: Option<u64>,
    has_voting: bool,
    has_candidate: bool,
) -> Result<(), String> {
    if cid_status == FinalizedCidStatus::Missing {
        if account_id.is_some() || binding_revision.is_some() || has_voting || has_candidate {
            return Err(format!(
                "CID {cid_number} missing registry record but identity storage still exists"
            ));
        }
        return Ok(());
    }
    let revision = binding_revision
        .filter(|revision| *revision > 0)
        .ok_or_else(|| format!("CID {cid_number} binding revision missing or zero"))?;
    let _ = revision;
    let account_id =
        account_id.ok_or_else(|| format!("CID {cid_number} account binding missing"))?;
    let reverse = storage
        .fetch(&dynamic::storage(
            storage.pallet_name(10)?,
            "CidByAccountId",
            vec![dynamic::Value::from_bytes(account_id)],
        ))
        .await
        .map_err(|e| format!("fetch CidByAccountId for {cid_number} failed: {e}"))?
        .ok_or_else(|| format!("CID {cid_number} reverse account binding missing"))
        .and_then(|value| {
            decode_all::<Vec<u8>>(value.encoded(), &format!("CidByAccountId for {cid_number}"))
        })?;
    if reverse.as_slice() != cid_number.as_bytes() {
        return Err(format!("CID {cid_number} reverse account binding mismatch"));
    }
    if has_candidate && !has_voting {
        return Err(format!(
            "CID {cid_number} candidate identity exists without voting identity"
        ));
    }
    Ok(())
}

#[cfg(test)]
#[path = "../tests/chain_identity.rs"]
mod tests;
