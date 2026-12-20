//! 链上应用的私权机构自主注册。宿主提供已核验的应用上下文和链连接。
//! Private institution self-registration. The host supplies the verified application context and chain connection.

use codec::Encode;
use entitybase::LegalRepresentative;
use genesis::cid::{
    code::{self, InstitutionCode, ProfitPolicy},
    country::area::{city_area, for_each_area, AreaItem},
    generator::{generate_cid_number, GenerateCidNumberInput},
    number::{parse_cid_number_parts, validate_cid_number_format},
    official::city_registry_cid,
};
use privateentity::self_registration::{approval_payload, Administrator, Registration};
use serde::{Deserialize, Serialize};
use std::{collections::HashSet, future::Future};

const ACTION: [u8; 2] = [31, 7];

pub type Hash = [u8; 32];
pub type Account = [u8; 32];
type Answer<T> = Result<T, String>;

/// 由宿主服务端建立，查选、准备、提交和恢复沿用同一上下文。
/// Set by the host on the server and shared by lookup, preparation, submission and recovery.
#[derive(Clone, PartialEq, Eq)]
pub struct Scope {
    pub module_id: String,
    pub flow_id: String,
    pub genesis_hash: Hash,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Choice {
    pub code: String,
    pub label: String,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Kind {
    #[serde(flatten)]
    pub choice: Choice,
    pub branch: bool,
    pub choose_profit: bool,
}

#[derive(Clone, Serialize, PartialEq, Eq, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Institution {
    pub cid: String,
    pub full_name: String,
}

#[derive(Clone, Serialize, PartialEq, Eq, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Name {
    pub family_name: String,
    pub given_name: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PersonChoice {
    pub cid: String,
    pub name: Option<Name>,
    pub wallets: Vec<String>,
}

#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Draft {
    pub names: [String; 6],
    pub institution: String,
    pub profitable: Option<bool>,
    pub province: String,
    pub city: String,
    pub parent_cid: Option<String>,
    pub representative_cid: String,
    pub signer: String,
    pub administrators: Vec<Admin>,
}

#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Admin {
    pub cid: String,
    pub wallet: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ApprovalRequest {
    pub draft: Draft,
    pub index: u32,
    pub expires_at: Option<u64>,
    pub response: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PrepareRequest {
    pub draft: Draft,
    pub expires_at: u64,
    pub approvals: Vec<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase", tag = "state", rename_all_fields = "camelCase")]
pub enum Approval {
    Ready { sign_request: String, expires_at: u64 },
    Signed,
}

type Register = Registration<Vec<u8>, Vec<u8>, Vec<Administrator<Account, Vec<u8>>>>;

struct Candidate {
    anchor: Anchor,
    cid: String,
    registry: Institution,
    parent: Option<String>,
    representative: String,
    signer: Account,
    registration: Register,
}

impl Candidate {
    fn approval(&self, genesis: &Hash) -> Vec<u8> {
        approval_payload(genesis, &self.cid.as_bytes().to_vec(), &self.signer, &self.registration)
    }
}

#[derive(Clone)]
pub struct Person {
    pub active: bool,
    pub wallets: Vec<Account>,
    pub candidate_name: Option<Name>,
}

#[derive(Clone)]
pub struct Anchor {
    pub hash: Hash,
    pub number: u64,
    pub timestamp_secs: u64,
}

#[derive(Clone, Serialize, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Prepared {
    pub request_id: String,
    pub sign_request: String,
}

#[derive(Clone, Serialize, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Receipt {
    pub institution_cid: String,
    pub tx_hash: String,
    pub finalized_block_hash: String,
}

#[derive(Clone, Serialize, Debug, PartialEq, Eq)]
#[serde(
    tag = "state",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum Status {
    Ready { prepared: Prepared },
    Pending { tx_hash: String },
    Failed { message: String },
    Finalized { receipt: Receipt },
}

#[derive(Clone)]
pub struct Session {
    pub prepared: Prepared,
    pub call: Vec<u8>,
    pub institution_cid: String,
    pub registrar_cid: String,
    pub parent_cid: Option<String>,
    pub representative_cid: String,
    pub signer: Account,
    pub submission: Option<Submission>,
}

#[derive(Clone)]
pub struct Submission {
    pub hash: Hash,
    pub from: Anchor,
    pub pool_rejection: Option<String>,
}

pub struct SignedTransaction {
    pub hash: Hash,
    pub bytes: Vec<u8>,
}

#[derive(Debug)]
pub enum Broadcast {
    Tracking,
    /// 仅用于明确的交易池拒绝。连接中断和超时继续按原哈希查。 / Explicit pool rejection only.
    Rejected(String),
}

#[derive(Clone, PartialEq, Eq)]
pub struct RegistrationState {
    pub institution_cid: String,
    pub registrar_cid: String,
    pub parent_cid: Option<String>,
}

pub struct RegistrationEvent {
    pub state: RegistrationState,
    pub submitter: Account,
}

pub enum ChainStatus {
    Pending,
    Failed(String),
    Finalized {
        block_hash: Hash,
        system_success: bool,
        event: Option<RegistrationEvent>,
    },
}

/// 宿主适配已有节点 RPC、签名和持久化能力。所有链读写由 scope 锁定到同一创世链。
/// Host adapters use existing node RPC, signing and durable storage on the chain fixed by scope.
pub trait Ports: Sync {
    fn utc_year(&self) -> u32;
    fn utc_seconds(&self) -> Answer<u64> {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|time| time.as_secs())
            .map_err(|_| "登记服务时钟无效".into())
    }
    fn decode_wallet(&self, address: &str) -> Answer<Account>;
    fn encode_wallet(&self, account: &Account) -> Answer<String>;
    fn finalized_head(&self, scope: &Scope) -> impl Future<Output = Answer<Anchor>> + Send;
    fn institution_at(
        &self,
        scope: &Scope,
        at: Hash,
        cid: &str,
    ) -> impl Future<Output = Answer<Option<Institution>>> + Send;
    fn person_at(
        &self,
        scope: &Scope,
        at: Hash,
        cid: &str,
    ) -> impl Future<Output = Answer<Option<Person>>> + Send;
    fn approval_request(
        &self, scope: &Scope, signer: Account, payload: &[u8], index: u32, expires: u64,
    ) -> Answer<String>;
    fn verify_approval(
        &self, scope: &Scope, signer: Account, payload: &[u8], index: u32, expires: u64, response: &str,
    ) -> Answer<Vec<u8>>;
    fn prepare_signing(
        &self,
        scope: &Scope,
        at: &Anchor,
        signer: Account,
        call: &[u8],
    ) -> impl Future<Output = Answer<Prepared>> + Send;
    fn create_session(
        &self,
        scope: &Scope,
        session: Session,
    ) -> impl Future<Output = Answer<()>> + Send;
    fn session(
        &self,
        scope: &Scope,
        id: &str,
    ) -> impl Future<Output = Answer<Option<Session>>> + Send;
    /// 验签并组装精确原生交易，返回从该交易字节计算的哈希。 / Verify and assemble the exact native extrinsic.
    fn verify_signed(
        &self,
        scope: &Scope,
        session: &Session,
        response: &str,
    ) -> impl Future<Output = Answer<SignedTransaction>> + Send;
    /// 按 scope 和请求 ID 原子登记第一笔原哈希。发生并发时返回 false。
    /// Atomically persist the first original hash for this scope and request.
    fn begin_submission(
        &self,
        scope: &Scope,
        id: &str,
        attempt: Submission,
    ) -> impl Future<Output = Answer<bool>> + Send;
    fn remember_rejection(
        &self,
        scope: &Scope,
        id: &str,
        hash: Hash,
        reason: &str,
    ) -> impl Future<Output = Answer<()>> + Send;
    fn broadcast(
        &self,
        scope: &Scope,
        tx: SignedTransaction,
    ) -> impl Future<Output = Answer<Broadcast>> + Send;
    /// 只返回规范最终块，事件必须取自该原哈希的 extrinsic 阶段。
    /// Report canonical finalized blocks only, with events scoped to the original extrinsic.
    fn chain_status(
        &self,
        scope: &Scope,
        attempt: &Submission,
    ) -> impl Future<Output = Answer<ChainStatus>> + Send;
    /// 仅当机构记录、归属索引和自主登记键同块存在时返回。 / Read all three records at the same block.
    fn registration_at(
        &self,
        scope: &Scope,
        block: Hash,
        cid: &str,
    ) -> impl Future<Output = Answer<Option<RegistrationState>>> + Send;
}

fn private_kind(kind: &InstitutionCode) -> bool {
    code::is_private_legal_code(kind) || code::is_unincorporated_code(kind)
}

pub fn kinds() -> Vec<Kind> {
    code::INSTITUTION_CODE_INFOS
        .iter()
        .filter(|entry| private_kind(&entry.institution_code))
        .map(|entry| Kind {
            choice: Choice {
                code: entry.institution_code_text.into(),
                label: entry.institution_code_label.into(),
            },
            branch: entry.institution_code == code::UNIN,
            choose_profit: code::profit_policy(&entry.institution_code)
                == Some(ProfitPolicy::Variable),
        })
        .collect()
}

pub fn provinces() -> Vec<Choice> {
    let mut entries = Vec::new();
    for_each_area(|area| {
        if let AreaItem::Province {
            province_code,
            province_name,
            ..
        } = area
        {
            entries.push(Choice {
                code: province_code.into(),
                label: province_name.into(),
            });
        }
    });
    entries
}

pub fn cities(province: &str) -> Vec<Choice> {
    let mut entries = Vec::new();
    for_each_area(|area| match area {
        AreaItem::City(city) if city.province_code == province => {
            entries.push(Choice {
                code: city.city_code.into(),
                label: city.city_name.into(),
            });
        }
        _ => {}
    });
    entries
}

pub struct SelfRegistration<'a, P> {
    pub ports: &'a P,
    pub scope: &'a Scope,
}

impl<P: Ports> SelfRegistration<'_, P> {
    async fn require_institution(&self, at: Hash, cid: &str) -> Answer<Institution> {
        self.ports
            .institution_at(self.scope, at, cid)
            .await?
            .filter(|row| row.cid == cid)
            .ok_or_else(|| "未找到机构".into())
    }

    async fn city_registry_at(&self, at: Hash, r5: &[u8]) -> Answer<Institution> {
        let cid = city_registry_cid(r5).ok_or("请选择有效的省市")?;
        self.require_institution(at, &cid)
            .await
            .map_err(|_| "无法核验属地市注册局".into())
    }

    pub async fn city_registry(&self, province: &str, city: &str) -> Answer<Institution> {
        let at = self.ports.finalized_head(self.scope).await?.hash;
        self.city_registry_at(at, format!("{province}{city}").as_bytes())
            .await
    }

    pub async fn parent(&self, cid: &str) -> Answer<Institution> {
        let at = self.ports.finalized_head(self.scope).await?.hash;
        self.parent_at(at, cid).await
    }

    async fn parent_at(&self, at: Hash, cid: &str) -> Answer<Institution> {
        let cid = validate_cid_number_format(cid).map_err(|_| "上级法人 CID 格式无效")?;
        let parts = parse_cid_number_parts(&cid)?;
        if !code::is_private_legal_code(&parts.institution) {
            return Err("上级机构须为已登记私权法人".into());
        }
        self.require_institution(at, &cid).await
    }

    async fn person_at(&self, at: Hash, cid: &str) -> Answer<(InstitutionCode, Person)> {
        let kind = parse_cid_number_parts(cid)
            .map_err(|_| "人员 CID 格式无效")?
            .institution;
        if !matches!(&kind, b"CTZN" | b"NATP") {
            return Err("请选择公民或居民 CID".into());
        }
        let person = self
            .ports
            .person_at(self.scope, at, cid)
            .await?
            .filter(|person| person.active && !person.wallets.is_empty())
            .ok_or("人员 CID 无有效绑定")?;
        Ok((kind, person))
    }

    async fn representative_at(&self, at: &Anchor, cid: &str) -> Answer<(Person, Name)> {
        let (_, person) = self.person_at(at.hash, cid).await?;
        let name = person.candidate_name.clone()
            .filter(|name| valid_name(name.family_name.as_bytes()) && valid_name(name.given_name.as_bytes()))
            .ok_or("该 CID 在链上没有有效姓名，不能担任法定代表人")?;
        Ok((person, name))
    }

    pub async fn representative(&self, cid: &str) -> Answer<PersonChoice> {
        let cid = validate_cid_number_format(cid).map_err(|_| "人员 CID 格式无效")?;
        let anchor = self.ports.finalized_head(self.scope).await?;
        let (person, name) = self.representative_at(&anchor, &cid).await?;
        let wallets = person
            .wallets
            .iter()
            .map(|account| self.ports.encode_wallet(account))
            .collect::<Answer<Vec<_>>>()?;
        Ok(PersonChoice {
            cid,
            name: Some(name),
            wallets,
        })
    }

    pub async fn administrator(&self, cid: &str) -> Answer<PersonChoice> {
        let cid = validate_cid_number_format(cid).map_err(|_| "人员 CID 格式无效")?;
        let at = self.ports.finalized_head(self.scope).await?.hash;
        let (_, person) = self.person_at(at, &cid).await?;
        let wallets = person.wallets.iter().map(|account| self.ports.encode_wallet(account))
            .collect::<Answer<Vec<_>>>()?;
        Ok(PersonChoice { cid, name: person.candidate_name, wallets })
    }

    async fn candidate(&self, draft: Draft, expires_at: u64) -> Answer<Candidate> {
        let now = self.ports.utc_seconds()?;
        if expires_at <= now || expires_at > now.saturating_add(genesis::sign::QR_SIGN_REQUEST_LIFETIME_SECS) {
            return Err("登记签名已过期，请重新生成签名请求".into());
        }
        if draft.administrators.len() < entitybase::roles::MIN_CONFIGURATION_ADMINISTRATORS {
            return Err(format!("请填写至少{}名系统管理员", entitybase::roles::MIN_CONFIGURATION_ADMINISTRATORS));
        }
        let names = draft.names.map(|name| name.trim().as_bytes().to_vec());
        if names.iter().any(|name| !valid_name(name)) {
            return Err("请填写完整、有效的机构名称".into());
        }
        let kind = code::institution_code_from_str(&draft.institution)
            .filter(private_kind)
            .ok_or("请选择私权机构类型")?;
        let anchor = self.ports.finalized_head(self.scope).await?;
        let r5 = format!("{}{}", draft.province, draft.city);
        let area = city_area(r5.as_bytes())
            .filter(|area| area.province_code == draft.province && area.city_code == draft.city)
            .ok_or("请选择有效的省市")?;
        let registry = self.city_registry_at(anchor.hash, r5.as_bytes()).await?;
        let parent = match (kind == code::UNIN, draft.parent_cid) {
            (true, Some(cid)) => Some(self.parent_at(anchor.hash, &cid).await?.cid),
            (true, None) => return Err("请输入上级法人 CID".into()),
            (false, Some(_)) => return Err("该机构类型不接受上级法人".into()),
            (false, None) => None,
        };
        let profitable = match code::profit_policy(&kind) {
            Some(ProfitPolicy::InheritParent) => {
                let cid = parent.as_deref().ok_or("请输入上级法人 CID")?;
                parse_cid_number_parts(cid)?.profit
            }
            Some(ProfitPolicy::Variable) => draft.profitable.ok_or("请选择机构盈利属性")?,
            Some(policy) => policy == ProfitPolicy::Profit,
            None => return Err("机构类型无效".into()),
        };
        let full_name = std::str::from_utf8(&names[0]).map_err(|_| "机构名称无效")?;
        let institution = code::institution_code_text(&kind).ok_or("机构类型无效")?;
        let seed = format!(
            "{}/{}/{institution}/{full_name}",
            area.province_name, area.city_name
        );
        let cid = generate_cid_number(GenerateCidNumberInput {
            public_key: &seed,
            p1: if profitable { "1" } else { "0" },
            province_code: area.province_code,
            province_name: area.province_name,
            city_code: area.city_code,
            city_name: area.city_name,
            year: self.ports.utc_year(),
            institution,
        })?;
        if parent.as_ref().is_some_and(|parent| {
            !entitybase::institution::institution_parent_covers(parent.as_bytes(), cid.as_bytes())
        }) {
            return Err("机构属地不符合上级法人范围".into());
        }
        if self
            .ports
            .institution_at(self.scope, anchor.hash, &cid)
            .await?
            .is_some()
        {
            return Err("该机构 CID 已登记".into());
        }

        let representative_cid = validate_cid_number_format(&draft.representative_cid)
            .map_err(|_| "人员 CID 格式无效")?;
        let (person, name) = self.representative_at(&anchor, &representative_cid).await?;
        let signer = self.ports.decode_wallet(&draft.signer)?;
        if !person.wallets.contains(&signer) {
            return Err("请选择法定代表人的当前绑定钱包".into());
        }

        let mut administrators = Vec::with_capacity(draft.administrators.len());
        let mut seen = HashSet::new();
        for admin in draft.administrators {
            let cid = validate_cid_number_format(&admin.cid).map_err(|_| "管理员 CID 格式无效")?;
            if !seen.insert(cid.clone()) {
                return Err("系统管理员 CID 重复".into());
            }
            let (_, person) = self.person_at(anchor.hash, &cid).await?;
            let wallet = self.ports.decode_wallet(&admin.wallet)?;
            if !person.wallets.contains(&wallet) {
                return Err("请选择系统管理员的当前绑定钱包".into());
            }
            administrators.push(Administrator { cid: cid.into_bytes(), wallet, signature: Default::default() });
        }
        let representative = LegalRepresentative {
            family_name: name.family_name.into_bytes(),
            given_name: name.given_name.into_bytes(),
            person_cid: representative_cid.as_bytes().to_vec(),
        };
        Ok(Candidate {
            anchor, cid, registry, parent: parent.clone(), representative: representative_cid, signer,
            registration: Registration {
                names, parent_cid: parent.map(String::into_bytes), representative, expires_at, administrators,
            },
        })
    }

    pub async fn approval(&self, input: ApprovalRequest) -> Answer<Approval> {
        let expires = match input.expires_at {
            Some(expires) => expires,
            None => self.ports.utc_seconds()?.saturating_add(genesis::sign::QR_SIGN_REQUEST_LIFETIME_SECS),
        };
        let candidate = self.candidate(input.draft, expires).await?;
        let administrator = candidate.registration.administrators.get(input.index as usize)
            .ok_or("系统管理员席位无效")?;
        let payload = candidate.approval(&self.scope.genesis_hash);
        if let Some(response) = input.response {
            self.ports.verify_approval(self.scope, administrator.wallet, &payload, input.index, expires, &response)?;
            Ok(Approval::Signed)
        } else {
            let sign_request = self.ports.approval_request(self.scope, administrator.wallet, &payload, input.index, expires)?;
            Ok(Approval::Ready { sign_request, expires_at: expires })
        }
    }

    pub async fn prepare(&self, input: PrepareRequest) -> Answer<Prepared> {
        let mut candidate = self.candidate(input.draft, input.expires_at).await?;
        if input.approvals.len() != candidate.registration.administrators.len() {
            return Err("请先完成系统管理员签名".into());
        }
        let payload = candidate.approval(&self.scope.genesis_hash);
        for (index, (administrator, response)) in candidate.registration.administrators.iter_mut()
            .zip(input.approvals).enumerate()
        {
            administrator.signature = self.ports.verify_approval(
                self.scope, administrator.wallet, &payload, index as u32, input.expires_at, &response,
            )?.try_into().map_err(|_| "系统管理员签名过长")?;
        }
        // 全部管理员回执随法定代表人签署的同一笔交易上链。
        let call = (ACTION, candidate.cid.as_bytes(), candidate.registration).encode();
        let prepared = self
            .ports
            .prepare_signing(self.scope, &candidate.anchor, candidate.signer, &call)
            .await?;
        self.ports
            .create_session(
                self.scope,
                Session {
                    prepared: prepared.clone(),
                    call,
                    institution_cid: candidate.cid,
                    registrar_cid: candidate.registry.cid,
                    parent_cid: candidate.parent,
                    representative_cid: candidate.representative,
                    signer: candidate.signer,
                    submission: None,
                },
            )
            .await?;
        Ok(prepared)
    }

    async fn load(&self, id: &str) -> Answer<Session> {
        self.ports
            .session(self.scope, id)
            .await?
            .ok_or_else(|| "未找到本次注册请求".into())
    }

    pub async fn submit(&self, id: &str, response: &str) -> Answer<Status> {
        let session = self.load(id).await?;
        if session.submission.is_some() {
            return self.status(id).await;
        }
        let anchor = self.ports.finalized_head(self.scope).await?;
        let (person, _) = self.representative_at(&anchor, &session.representative_cid).await?;
        if !person.wallets.contains(&session.signer) {
            return Err("法定代表人绑定钱包已变更".into());
        }
        let tx = self
            .ports
            .verify_signed(self.scope, &session, response)
            .await?;
        let hash = tx.hash;
        if !self
            .ports
            .begin_submission(
                self.scope,
                id,
                Submission {
                    hash,
                    from: anchor,
                    pool_rejection: None,
                },
            )
            .await?
        {
            return self.status(id).await;
        }
        // 哈希已落库，超时和连接中断都走同一请求的最终块查询。
        // Once persisted, a timeout or disconnect is recovered using the original hash.
        if let Ok(Broadcast::Rejected(reason)) = self.ports.broadcast(self.scope, tx).await {
            self.ports
                .remember_rejection(self.scope, id, hash, &reason)
                .await?;
            return Ok(Status::Failed { message: reason });
        }
        Ok(Status::Pending {
            tx_hash: hash_text(hash),
        })
    }

    pub async fn status(&self, id: &str) -> Answer<Status> {
        let session = self.load(id).await?;
        let Some(attempt) = &session.submission else {
            return Ok(Status::Ready {
                prepared: session.prepared,
            });
        };
        if let Some(reason) = &attempt.pool_rejection {
            return Ok(Status::Failed {
                message: reason.clone(),
            });
        }
        match self.ports.chain_status(self.scope, attempt).await? {
            ChainStatus::Pending => Ok(Status::Pending {
                tx_hash: hash_text(attempt.hash),
            }),
            ChainStatus::Failed(message) => Ok(Status::Failed { message }),
            ChainStatus::Finalized {
                block_hash,
                system_success,
                event,
            } => {
                let expected = RegistrationState {
                    institution_cid: session.institution_cid.clone(),
                    registrar_cid: session.registrar_cid,
                    parent_cid: session.parent_cid,
                };
                if !system_success
                    || !event.is_some_and(|event| {
                        event.submitter == session.signer && event.state == expected
                    })
                {
                    return Ok(Status::Failed {
                        message: "最终块登记事件不匹配".into(),
                    });
                }
                if self
                    .ports
                    .registration_at(self.scope, block_hash, &session.institution_cid)
                    .await?
                    .as_ref()
                    != Some(&expected)
                {
                    return Ok(Status::Failed {
                        message: "最终块登记记录不匹配".into(),
                    });
                }
                Ok(Status::Finalized {
                    receipt: Receipt {
                        institution_cid: session.institution_cid,
                        tx_hash: hash_text(attempt.hash),
                        finalized_block_hash: hash_text(block_hash),
                    },
                })
            }
        }
    }
}

fn valid_name(name: &[u8]) -> bool {
    name.len() <= entitybase::registration::INSTITUTION_NAME_MAX_BYTES as usize
        && entitybase::valid_legal_representative_name(name)
}

fn hash_text(hash: Hash) -> String {
    use std::fmt::Write;
    let mut text = String::from("0x");
    for byte in hash {
        write!(&mut text, "{byte:02x}").expect("writing to String is infallible");
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    use codec::DecodeAll;
    use std::{
        collections::HashMap,
        pin::pin,
        sync::Mutex,
        task::{Context, Poll, Waker},
    };

    const SIGNER: Account = [4; 32];
    const SECONDARY: Account = [5; 32];
    const TX_HASH: Hash = [7; 32];
    const BLOCK_HASH: Hash = [8; 32];

    #[derive(Default)]
    struct Fixture {
        store: Mutex<Store>,
    }

    #[derive(Default)]
    struct Store {
        institutions: HashMap<String, Institution>,
        people: HashMap<String, Person>,
        sessions: HashMap<String, (Scope, Session)>,
        outcome: Option<ChainStatus>,
        registration: Option<RegistrationState>,
        finalized_block: Option<Hash>,
        failure: Option<Broadcast>,
        broadcasts: usize,
    }

    impl Ports for Fixture {
        fn utc_seconds(&self) -> Answer<u64> {
            Ok(100)
        }
        fn utc_year(&self) -> u32 {
            2026
        }
        fn decode_wallet(&self, address: &str) -> Answer<Account> {
            match address {
                "primary" => Ok(SIGNER),
                "secondary" => Ok(SECONDARY),
                _ => Ok([0; 32]),
            }
        }
        fn encode_wallet(&self, account: &Account) -> Answer<String> {
            Ok(if account == &SIGNER {
                "primary"
            } else {
                "secondary"
            }
            .into())
        }
        async fn finalized_head(&self, _: &Scope) -> Answer<Anchor> {
            Ok(Anchor {
                hash: [1; 32],
                number: 10,
                timestamp_secs: 100,
            })
        }
        async fn institution_at(
            &self,
            _: &Scope,
            at: Hash,
            cid: &str,
        ) -> Answer<Option<Institution>> {
            assert_eq!(at, [1; 32]);
            Ok(self.store.lock().unwrap().institutions.get(cid).cloned())
        }
        async fn person_at(&self, _: &Scope, at: Hash, cid: &str) -> Answer<Option<Person>> {
            assert_eq!(at, [1; 32]);
            Ok(self.store.lock().unwrap().people.get(cid).cloned())
        }
        fn approval_request(&self, _: &Scope, _: Account, _: &[u8], index: u32, _: u64) -> Answer<String> {
            Ok(format!("isolated-approval-{index}"))
        }
        fn verify_approval(&self, _: &Scope, _: Account, _: &[u8], index: u32, _: u64, response: &str) -> Answer<Vec<u8>> {
            (response == format!("isolated-approval-{index}")).then(|| vec![1; 64])
                .ok_or_else(|| "管理员签名无效".into())
        }
        async fn prepare_signing(
            &self,
            _: &Scope,
            _: &Anchor,
            _: Account,
            call: &[u8],
        ) -> Answer<Prepared> {
            assert_eq!(call[..2], ACTION);
            Ok(Prepared {
                request_id: "request".into(),
                sign_request: "isolated-sign-request".into(),
            })
        }
        async fn create_session(&self, scope: &Scope, session: Session) -> Answer<()> {
            self.store.lock().unwrap().sessions.insert(
                session.prepared.request_id.clone(),
                (scope.clone(), session),
            );
            Ok(())
        }
        async fn session(&self, scope: &Scope, id: &str) -> Answer<Option<Session>> {
            Ok(self
                .store
                .lock()
                .unwrap()
                .sessions
                .get(id)
                .filter(|(stored_scope, _)| stored_scope == scope)
                .map(|(_, session)| session.clone()))
        }
        async fn verify_signed(
            &self,
            _: &Scope,
            session: &Session,
            response: &str,
        ) -> Answer<SignedTransaction> {
            if response != "isolated-valid-signature" {
                return Err("invalid signature".into());
            }
            Ok(SignedTransaction {
                hash: TX_HASH,
                bytes: session.call.clone(),
            })
        }
        async fn begin_submission(
            &self,
            scope: &Scope,
            id: &str,
            attempt: Submission,
        ) -> Answer<bool> {
            let mut store = self.store.lock().unwrap();
            let (stored_scope, session) = store.sessions.get_mut(id).unwrap();
            assert!(stored_scope == scope);
            if session.submission.is_some() {
                return Ok(false);
            }
            session.submission = Some(attempt);
            Ok(true)
        }
        async fn remember_rejection(
            &self,
            _: &Scope,
            id: &str,
            hash: Hash,
            reason: &str,
        ) -> Answer<()> {
            let mut store = self.store.lock().unwrap();
            let attempt = store
                .sessions
                .get_mut(id)
                .unwrap()
                .1
                .submission
                .as_mut()
                .unwrap();
            assert_eq!(attempt.hash, hash);
            attempt.pool_rejection = Some(reason.into());
            Ok(())
        }
        async fn broadcast(&self, _: &Scope, tx: SignedTransaction) -> Answer<Broadcast> {
            let mut store = self.store.lock().unwrap();
            let attempt = store.sessions["request"].1.submission.as_ref().unwrap();
            assert_eq!(attempt.hash, tx.hash);
            assert_eq!(attempt.from.number, 10);
            store.broadcasts += 1;
            store
                .failure
                .take()
                .ok_or_else(|| "connection dropped".into())
        }
        async fn chain_status(&self, _: &Scope, attempt: &Submission) -> Answer<ChainStatus> {
            let mut store = self.store.lock().unwrap();
            assert_eq!(
                attempt.hash,
                store.sessions["request"]
                    .1
                    .submission
                    .as_ref()
                    .unwrap()
                    .hash
            );
            Ok(store.outcome.take().unwrap_or(ChainStatus::Pending))
        }
        async fn registration_at(
            &self,
            _: &Scope,
            block: Hash,
            _: &str,
        ) -> Answer<Option<RegistrationState>> {
            let mut store = self.store.lock().unwrap();
            assert_eq!(block, store.finalized_block.unwrap_or(BLOCK_HASH));
            Ok(store.registration.take())
        }
    }

    fn execute<T>(future: impl Future<Output = T>) -> T {
        match pin!(future).poll(&mut Context::from_waker(Waker::noop())) {
            Poll::Ready(result) => result,
            Poll::Pending => panic!("fixture performs no external I/O"),
        }
    }

    fn scope() -> Scope {
        Scope {
            module_id: "isolated-module".into(),
            flow_id: "flow".into(),
            genesis_hash: [2; 32],
        }
    }

    fn cid(kind: &str, seed: &str, area: &genesis::cid::country::area::CityArea<'_>) -> String {
        generate_cid_number(GenerateCidNumberInput {
            public_key: seed,
            p1: "1",
            province_code: area.province_code,
            province_name: area.province_name,
            city_code: area.city_code,
            city_name: area.city_name,
            year: 2026,
            institution: kind,
        })
        .unwrap()
    }

    fn add_institution(store: &mut Store, cid: String, full_name: &str) {
        store.institutions.insert(
            cid.clone(),
            Institution {
                cid,
                full_name: full_name.into(),
            },
        );
    }

    fn fixture() -> (Fixture, Draft, String) {
        let ports = Fixture::default();
        let province = provinces()
            .into_iter()
            .find(|province| cities(&province.code).len() >= 2)
            .unwrap();
        let cities = cities(&province.code);
        let area = city_area(format!("{}{}", province.code, cities[0].code).as_bytes()).unwrap();
        let other = city_area(format!("{}{}", province.code, cities[1].code).as_bytes()).unwrap();
        let city_registry =
            city_registry_cid(format!("{}{}", area.province_code, area.city_code).as_bytes())
                .unwrap();
        let parent = cid("SFLP", "fixture-parent", &other);
        let citizen = cid("CTZN", "fixture-citizen", &area);
        let mut administrators = Vec::new();
        {
            let mut store = ports.store.lock().unwrap();
            add_institution(&mut store, city_registry, "属地市注册局");
            add_institution(&mut store, parent.clone(), "上级法人");
            store.people.insert(citizen.clone(), Person {
                active: true, wallets: vec![SIGNER, SECONDARY],
                candidate_name: Some(Name { family_name: "张".into(), given_name: "民".into() }),
            });
            for index in 0..3 {
                let cid = cid("NATP", &format!("fixture-resident-{index}"), &area);
                store.people.insert(cid.clone(), Person {
                    active: true, wallets: vec![SIGNER], candidate_name: None,
                });
                administrators.push(Admin { cid, wallet: "primary".into() });
            }
            administrators.push(Admin { cid: citizen.clone(), wallet: "secondary".into() });
        }
        let draft = Draft {
            names: [
                "测试机构",
                "机构",
                "测试机构",
                "机构",
                "Test Entity",
                "Entity",
            ]
            .map(str::to_owned),
            institution: "UNIN".into(),
            profitable: None,
            province: area.province_code.into(),
            city: area.city_code.into(),
            parent_cid: Some(parent.clone()),
            representative_cid: citizen,
            signer: "secondary".into(),
            administrators,
        };
        (ports, draft, parent)
    }

    #[test]
    fn cross_city_branch_uses_selected_registry_and_runtime_payload() {
        let (ports, draft, parent) = fixture();
        let scope = scope();
        let service = SelfRegistration {
            ports: &ports,
            scope: &scope,
        };
        let registry = execute(service.city_registry(&draft.province, &draft.city)).unwrap();
        assert_eq!(
            execute(service.parent(&parent)).unwrap().full_name,
            "上级法人"
        );
        assert!(execute(service.administrator(&draft.administrators[0].cid))
            .unwrap()
            .name
            .is_none());
        assert_eq!(
            execute(service.representative(&draft.representative_cid))
                .unwrap()
                .wallets
                .len(),
            2
        );
        let prepared = execute(service.prepare(request(draft))).unwrap();
        let stored = execute(service.load(&prepared.request_id)).unwrap();
        type Payload = Register;
        let (action, cid, payload) =
            <([u8; 2], Vec<u8>, Payload)>::decode_all(&mut stored.call.as_slice()).unwrap();
        assert_eq!(action, [31, 7]);
        assert_eq!(cid, stored.institution_cid.as_bytes());
        assert_eq!(payload.parent_cid.unwrap(), parent.as_bytes());
        assert_eq!(payload.representative.given_name, "民".as_bytes());
        assert_eq!(payload.expires_at, 200);
        assert_eq!(payload.administrators.len(), 4);
        assert!(payload.administrators.iter().any(|admin| admin.cid == payload.representative.person_cid));
        assert_eq!(stored.registrar_cid, registry.cid);
        assert_eq!(stored.signer, SECONDARY);
    }

    #[test]
    fn rejects_public_kind_wrong_city_unauthorized_wallet_and_duplicate_administrator() {
        let (ports, mut draft, _) = fixture();
        let scope = scope();
        let service = SelfRegistration {
            ports: &ports,
            scope: &scope,
        };
        assert!(!kinds().iter().any(|kind| kind.choice.code == "CREG"));
        assert!(execute(service.city_registry(&draft.province, "ZZZ")).is_err());
        draft.signer = "unbound".into();
        assert_eq!(
            execute(service.prepare(request(draft.clone()))).unwrap_err(),
            "请选择法定代表人的当前绑定钱包"
        );
        draft.signer = "primary".into();
        draft.administrators.push(draft.administrators[0].clone());
        assert_eq!(
            execute(service.prepare(request(draft))).unwrap_err(),
            "系统管理员 CID 重复"
        );
    }

    fn request(draft: Draft) -> PrepareRequest {
        let approvals = (0..draft.administrators.len())
            .map(|index| format!("isolated-approval-{index}")).collect();
        PrepareRequest { draft, expires_at: 200, approvals }
    }

    #[test]
    fn nameless_admins_can_sign_and_extra_admin_requires_its_own_approval() {
        let (ports, mut draft, _) = fixture();
        let scope = scope();
        let service = SelfRegistration { ports: &ports, scope: &scope };
        let resident = draft.administrators[0].cid.clone();
        let person = execute(service.administrator(&resident)).unwrap();
        assert!(person.name.is_none());
        assert_eq!(person.wallets, vec!["primary"]);
        assert!(execute(service.representative(&resident)).is_err());

        let less = request(Draft { administrators: draft.administrators[..1].to_vec(), ..draft.clone() });
        assert_eq!(execute(service.prepare(less)).unwrap_err(), "请填写至少2名系统管理员");
        draft.administrators.truncate(2);
        assert!(execute(service.prepare(request(draft.clone()))).is_ok());
        let area = city_area(format!("{}{}", draft.province, draft.city).as_bytes()).unwrap();
        let extra = cid("NATP", "additional-administrator", &area);
        ports.store.lock().unwrap().people.insert(extra.clone(), Person {
            active: true, wallets: vec![SIGNER], candidate_name: None,
        });
        draft.administrators.push(Admin { cid: extra, wallet: "primary".into() });
        let mut missing = request(draft.clone());
        missing.approvals.pop();
        assert_eq!(execute(service.prepare(missing)).unwrap_err(), "请先完成系统管理员签名");
        let mut swapped = request(draft.clone());
        swapped.approvals.swap(0, 1);
        assert_eq!(execute(service.prepare(swapped)).unwrap_err(), "管理员签名无效");
        let prepared = execute(service.prepare(request(draft))).unwrap();
        assert_eq!(prepared.request_id, "request");
    }

    #[test]
    fn verifies_before_broadcast_and_recovers_original_hash_after_disconnect() {
        let (ports, draft, _) = fixture();
        let scope = scope();
        let service = SelfRegistration {
            ports: &ports,
            scope: &scope,
        };
        let prepared = execute(service.prepare(request(draft))).unwrap();
        let id = &prepared.request_id;
        assert!(execute(service.submit(id, "invalid")).is_err());
        assert_eq!(ports.store.lock().unwrap().broadcasts, 0);
        assert_eq!(
            execute(service.submit(id, "isolated-valid-signature")).unwrap(),
            Status::Pending {
                tx_hash: hash_text(TX_HASH)
            }
        );
        let reopened = SelfRegistration {
            ports: &ports,
            scope: &scope,
        };
        assert!(matches!(
            execute(reopened.submit(id, "invalid")).unwrap(),
            Status::Pending { .. }
        ));
        let foreign = Scope {
            genesis_hash: [3; 32],
            ..scope.clone()
        };
        assert!(execute(
            SelfRegistration {
                ports: &ports,
                scope: &foreign
            }
            .status(id)
        )
        .is_err());
        let session = execute(reopened.load(id)).unwrap();
        let expected = RegistrationState {
            institution_cid: session.institution_cid.clone(),
            registrar_cid: session.registrar_cid.clone(),
            parent_cid: session.parent_cid.clone(),
        };
        {
            let mut store = ports.store.lock().unwrap();
            store.outcome = Some(ChainStatus::Finalized {
                block_hash: BLOCK_HASH,
                system_success: true,
                event: Some(RegistrationEvent {
                    state: expected,
                    submitter: SECONDARY,
                }),
            });
            store.registration = Some(RegistrationState {
                institution_cid: session.institution_cid.clone(),
                registrar_cid: session.registrar_cid,
                parent_cid: session.parent_cid,
            });
        }
        assert_eq!(
            execute(reopened.status(id)).unwrap(),
            Status::Finalized {
                receipt: Receipt {
                    institution_cid: session.institution_cid,
                    tx_hash: hash_text(TX_HASH),
                    finalized_block_hash: hash_text(BLOCK_HASH),
                }
            }
        );
        assert_eq!(ports.store.lock().unwrap().broadcasts, 1);
    }

    #[test]
    fn wallet_change_before_submit_prevents_broadcast() {
        let (ports, draft, _) = fixture();
        let scope = scope();
        let service = SelfRegistration {
            ports: &ports,
            scope: &scope,
        };
        let person = draft.representative_cid.clone();
        execute(service.prepare(request(draft))).unwrap();
        ports
            .store
            .lock()
            .unwrap()
            .people
            .get_mut(&person)
            .unwrap()
            .wallets = vec![SIGNER];
        assert_eq!(
            execute(service.submit("request", "isolated-valid-signature")).unwrap_err(),
            "法定代表人绑定钱包已变更"
        );
        assert_eq!(ports.store.lock().unwrap().broadcasts, 0);
    }

    #[test]
    fn pool_rejection_and_wrong_finalized_receipt_never_return_cid() {
        let (ports, draft, _) = fixture();
        let scope = scope();
        let service = SelfRegistration {
            ports: &ports,
            scope: &scope,
        };
        execute(service.prepare(request(draft.clone()))).unwrap();
        ports.store.lock().unwrap().failure = Some(Broadcast::Rejected("pool rejected".into()));
        let expected = Status::Failed {
            message: "pool rejected".into(),
        };
        assert_eq!(
            execute(service.submit("request", "isolated-valid-signature")).unwrap(),
            expected
        );
        assert_eq!(execute(service.status("request")).unwrap(), expected);

        execute(service.prepare(request(draft))).unwrap();
        execute(service.submit("request", "isolated-valid-signature")).unwrap();
        ports.store.lock().unwrap().outcome = Some(ChainStatus::Failed("ExtrinsicFailed".into()));
        assert_eq!(
            execute(service.status("request")).unwrap(),
            Status::Failed {
                message: "ExtrinsicFailed".into()
            }
        );
        ports.store.lock().unwrap().outcome = Some(ChainStatus::Finalized {
            block_hash: BLOCK_HASH,
            system_success: true,
            event: None,
        });
        assert_eq!(
            execute(service.status("request")).unwrap(),
            Status::Failed {
                message: "最终块登记事件不匹配".into()
            }
        );
        let session = execute(service.load("request")).unwrap();
        ports.store.lock().unwrap().outcome = Some(ChainStatus::Finalized {
            block_hash: BLOCK_HASH,
            system_success: true,
            event: Some(RegistrationEvent {
                state: RegistrationState {
                    institution_cid: session.institution_cid,
                    registrar_cid: session.registrar_cid,
                    parent_cid: session.parent_cid,
                },
                submitter: SECONDARY,
            }),
        });
        assert_eq!(
            execute(service.status("request")).unwrap(),
            Status::Failed {
                message: "最终块登记记录不匹配".into()
            }
        );
    }

    #[test]
    #[ignore = "使用 Runtime 隔离区块输出的三笔真实签名回执"]
    fn self_registration_recovers_runtime_signed_receipts_by_original_hash() {
        #[derive(Deserialize)]
        struct Block {
            block_hash: Hash,
            receipts: Vec<SignedReceipt>,
        }
        #[derive(Deserialize)]
        struct SignedReceipt {
            raw: String,
            hash: Hash,
            institution_cid: String,
            registrar_cid: String,
            parent_cid: Option<String>,
            signer: Account,
        }
        let path =
            std::env::var_os("CITIZEN_REGISTRATION_RECEIPTS").expect("Runtime receipts path");
        let block: Block = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        assert_eq!(block.receipts.len(), 3);
        for receipt in block.receipts {
            let raw = hex::decode(&receipt.raw).unwrap();
            assert_eq!(sp_crypto_hashing::blake2_256(&raw), receipt.hash);
            let scope = scope();
            let ports = Fixture::default();
            let state = RegistrationState {
                institution_cid: receipt.institution_cid.clone(),
                registrar_cid: receipt.registrar_cid.clone(),
                parent_cid: receipt.parent_cid.clone(),
            };
            ports.store.lock().unwrap().sessions.insert(
                "request".into(),
                (
                    scope.clone(),
                    Session {
                        prepared: Prepared {
                            request_id: "request".into(),
                            sign_request: String::new(),
                        },
                        call: Vec::new(),
                        representative_cid: String::new(),
                        signer: receipt.signer,
                        institution_cid: receipt.institution_cid.clone(),
                        registrar_cid: receipt.registrar_cid,
                        parent_cid: receipt.parent_cid,
                        submission: Some(Submission {
                            hash: receipt.hash,
                            from: Anchor {
                                hash: [1; 32],
                                number: 1,
                                timestamp_secs: 100,
                            },
                            pool_rejection: None,
                        }),
                    },
                ),
            );
            let service = SelfRegistration {
                ports: &ports,
                scope: &scope,
            };
            assert_eq!(
                execute(service.status("request")).unwrap(),
                Status::Pending {
                    tx_hash: hash_text(receipt.hash)
                }
            );
            {
                let mut store = ports.store.lock().unwrap();
                store.finalized_block = Some(block.block_hash);
                store.registration = Some(state.clone());
                store.outcome = Some(ChainStatus::Finalized {
                    block_hash: block.block_hash,
                    system_success: true,
                    event: Some(RegistrationEvent {
                        state,
                        submitter: receipt.signer,
                    }),
                });
            }
            let reopened = SelfRegistration {
                ports: &ports,
                scope: &scope,
            };
            assert_eq!(
                execute(reopened.submit("request", "ignored-after-broadcast")).unwrap(),
                Status::Finalized {
                    receipt: Receipt {
                        institution_cid: receipt.institution_cid,
                        tx_hash: hash_text(receipt.hash),
                        finalized_block_hash: hash_text(block.block_hash)
                    },
                }
            );
            assert_eq!(ports.store.lock().unwrap().broadcasts, 0);
        }
    }
}
