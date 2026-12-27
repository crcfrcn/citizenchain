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
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Draft {
    pub trade_name: String,
    pub trade_area: String,
    pub institution: String,
    pub profitable: Option<bool>,
    pub province: String,
    pub city: String,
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
    fn registry_pay_account(
        &self, scope: &Scope, at: Hash, cid: &str,
    ) -> impl Future<Output = Answer<Account>> + Send;
    fn protected_trade_name(
        &self, scope: &Scope, name: &str, registration: Option<(Hash, entitybase::institution_name::TradeArea)>,
    ) -> impl Future<Output = Answer<Option<String>>> + Send;
    fn institution_at(
        &self,
        scope: &Scope,
        at: Hash,
        cid: &str,
    ) -> impl Future<Output = Answer<Option<Institution>>> + Send;
    fn person_cid_at(
        &self, scope: &Scope, at: Hash, wallet: Account,
    ) -> impl Future<Output = Answer<Option<String>>> + Send;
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
    privateentity::self_registration::allowed_kind(kind)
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

    #[cfg(test)]
    pub async fn city_registry(&self, province: &str, city: &str) -> Answer<Institution> {
        let at = self.ports.finalized_head(self.scope).await?.hash;
        self.city_registry_at(at, format!("{province}{city}").as_bytes())
            .await
    }

    pub async fn city_registration_quote(&self, province: &str, city: &str) -> Answer<serde_json::Value> {
        let anchor = self.ports.finalized_head(self.scope).await?;
        let area = city_area(format!("{province}{city}").as_bytes()).ok_or("请选择有效的省市")?;
        let registry = self.city_registry_at(anchor.hash, format!("{}{}", area.province_code, area.city_code).as_bytes()).await?;
        let recipient = self.ports.registry_pay_account(self.scope, anchor.hash, &registry.cid).await?;
        let (principal, fee) = genesis::core_const::institution_registration_quote(true);
        Ok(serde_json::json!({
            "cid": registry.cid, "fullName": registry.full_name,
            "recipient": self.ports.encode_wallet(&recipient)?, "principal": principal, "fee": fee,
        }))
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

    pub async fn check_trade_name(&self, name: &str) -> Answer<Option<String>> {
        let name = entitybase::institution_name::normalize_trade_name(name.as_bytes())?;
        self.ports.protected_trade_name(self.scope, &name, None).await
    }

    pub async fn registration_person(&self, wallet: &str, representative: bool) -> Answer<PersonChoice> {
        let anchor = self.ports.finalized_head(self.scope).await?;
        let wallet = self.ports.decode_wallet(wallet.trim())?;
        let cid = self.ports.person_cid_at(self.scope, anchor.hash, wallet)
            .await?.ok_or("钱包未绑定有效公民或居民身份")?;
        let (person, name) = if representative {
            let (person, name) = self.representative_at(&anchor, &cid).await?;
            (person, Some(name))
        } else {
            let (_, person) = self.person_at(anchor.hash, &cid).await?;
            let name = person.candidate_name.clone().filter(|name| {
                valid_name(name.family_name.as_bytes()) && valid_name(name.given_name.as_bytes())
            });
            (person, name)
        };
        if !person.wallets.contains(&wallet) {
            return Err("钱包绑定已失效".into());
        }
        let wallets = person.wallets.iter().map(|account| self.ports.encode_wallet(account)).collect::<Answer<Vec<_>>>()?;
        Ok(PersonChoice { cid, name, wallets })
    }

    async fn candidate(&self, draft: Draft, expires_at: u64) -> Answer<Candidate> {
        let now = self.ports.utc_seconds()?;
        if expires_at <= now || expires_at > now.saturating_add(genesis::sign::QR_SIGN_REQUEST_LIFETIME_SECS) {
            return Err("登记签名已过期，请重新生成签名请求".into());
        }
        if draft.administrators.len() < entitybase::roles::MIN_CONFIGURATION_ADMINISTRATORS {
            return Err(format!("请填写至少{}名系统管理员", entitybase::roles::MIN_CONFIGURATION_ADMINISTRATORS));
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
        let profitable = match code::profit_policy(&kind) {
            Some(ProfitPolicy::InheritParent) => return Err("请选择私权机构类型".into()),
            Some(ProfitPolicy::Variable) => draft.profitable.ok_or("请选择机构盈利属性")?,
            Some(policy) => policy == ProfitPolicy::Profit,
            None => return Err("机构类型无效".into()),
        };
        use entitybase::institution_name::{TradeArea, TradeName, trade_full_name_at};
        let trade = TradeName {
            area: TradeArea::parse(&draft.trade_area)?,
            name: draft.trade_name.trim().as_bytes().to_vec().try_into().map_err(|_| "商号过长")?,
            proof: None,
        };
        let normalized = entitybase::institution_name::normalize_trade_name(&trade.name)?;
        if self.ports.protected_trade_name(self.scope, &normalized, Some((anchor.hash, trade.area)))
            .await?.is_some()
        {
            return Err("该商号受注册商号保护，请由注册局按注册商号办理".into());
        }
        let full = trade_full_name_at(r5.as_bytes(), &kind, &trade)?.into_bytes();
        let names: [Vec<u8>; 6] = core::array::from_fn(|index| if index % 2 == 0 { full.clone() } else { trade.name.to_vec() });
        if names.iter().any(|name| !valid_name(name)) { return Err("机构名称无效或过长".into()); }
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
        let mut seen = HashSet::from([representative_cid.clone()]);
        for admin in draft.administrators {
            let cid = validate_cid_number_format(&admin.cid).map_err(|_| "管理员 CID 格式无效")?;
            if !seen.insert(cid.clone()) {
                return Err("该人员已占用本次登记的其他席位".into());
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
        let recipient = self.ports.registry_pay_account(self.scope, anchor.hash, &registry.cid).await?;
        Ok(Candidate {
            anchor, cid, registry, representative: representative_cid, signer,
            registration: Registration {
                names, parent_cid: None, representative, expires_at, administrators, recipient, trade_name: Some(trade),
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
                    parent_cid: None,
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
        let kind = parse_cid_number_parts(&session.institution_cid)
            .map_err(|_| "机构 CID 无效")?.institution;
        if !private_kind(&kind) {
            return Err("该机构类型须由注册局办理".into());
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
    registration_tests!(registration);
}
