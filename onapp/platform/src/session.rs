//! 把主机钱包登录、自主登记适配及原交易查回接到节点。

use crate::self_registration::{
    Account, Anchor, Broadcast, ChainStatus, Hash, Institution, Name, Person, Ports, Prepared,
    Proof, RegistrationEvent, RegistrationState, Scope, Session, SignedTransaction, Submission,
};
use chrono::Datelike;
use codec::DecodeAll;
use onstate::chain_runtime::{self, FinalizedChainView};
use onstate::chain_submit::{self, SignedRegistrationName};
use onstate::qr;
use onpsql::Store;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::sync::Arc;
use subxt_rpcs::client::rpc_params;
use uuid::Uuid;

const LOGIN_SECONDS: i64 = 120;
const SESSION_SECONDS: i64 = 900;
const MAX_FINALIZED_WINDOW: u64 = 10_000;

#[derive(Clone)]
pub struct Auth {
    pub store: Store,
    pub genesis: Hash,
    pub module_id: Arc<str>,
    pub origin: Arc<str>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Login {
    pub institution_cid: String,
    pub wallet_code: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Challenge {
    pub request_id: String,
    pub sign_request: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Signature {
    pub request_id: String,
    pub response: String,
}

#[derive(Clone)]
pub struct Access {
    pub digest: String,
    pub cid: String,
}

fn digest(value: &str) -> String {
    hex::encode(Sha256::digest(value.as_bytes()))
}

fn registration_signing_deadline(call: &[u8], now: i64) -> Result<i64, String> {
    let Ok(runtime::RuntimeCall::PrivateEntity(privateentity::Call::self_registration {
        registration,
        ..
    })) = runtime::RuntimeCall::decode_all(&mut &call[..])
    else {
        return Err("自主登记签名调用无效".into());
    };
    let window = i64::try_from(genesis::sign::QR_SIGN_REQUEST_LIFETIME_SECS)
        .map_err(|_| "自主登记签名有效期无效")?;
    let expires = match registration.name_proof {
        Some(proof) => {
            (now + window).min(i64::try_from(proof.expires_at).map_err(|_| "姓名证明期限无效")?)
        }
        None => now + window,
    };
    if expires <= now {
        return Err("姓名证明已过期".into());
    }
    Ok(expires)
}

#[cfg(test)]
#[test]
fn registration_uses_protocol_lifetime_and_respects_proof_expiry() {
    use codec::Encode;
    let call = |expiry: Option<u64>| {
        runtime::RuntimeCall::PrivateEntity(privateentity::Call::self_registration {
            cid_number: Default::default(),
            registration: runtime::self_registration_contract::Registration {
                names: Default::default(),
                representative: entitybase::LegalRepresentative {
                    family_name: Default::default(),
                    given_name: Default::default(),
                    person_cid: Default::default(),
                },
                parent_cid: None,
                administrators: Default::default(),
                name_proof: expiry.map(|expires_at| {
                    runtime::self_registration_contract::NameProof {
                        registrar_cid: Default::default(),
                        role: Default::default(),
                        signer: [0; 32].into(),
                        expires_at,
                        signature: Default::default(),
                    }
                }),
            },
        })
        .encode()
    };
    assert_eq!(registration_signing_deadline(&call(None), 1_000), Ok(1_600));
    assert_eq!(
        registration_signing_deadline(&call(Some(1_030)), 1_000),
        Ok(1_030)
    );
    assert!(registration_signing_deadline(&call(Some(1_000)), 1_000).is_err());
    assert!(registration_signing_deadline(&[0, 0], 1_000).is_err());
}

fn hex32(value: &[u8]) -> String {
    format!("0x{}", hex::encode(value))
}

fn hash(value: &str) -> Result<Hash, String> {
    hex::decode(value.strip_prefix("0x").unwrap_or(value))
        .map_err(|_| "哈希格式无效")?
        .try_into()
        .map_err(|_| "哈希长度无效".into())
}

fn request_id(id: &str) -> Result<Uuid, String> {
    Uuid::parse_str(id).map_err(|_| "请求号无效".into())
}

impl Auth {
    pub(crate) async fn staff_manager(&self, token: &str) -> Result<Access, String> {
        request_id(token)?;
        let digest = digest(token);
        let (cid, wallet) = self.persistence().session_actor(&digest, chrono::Utc::now().timestamp())?
            .ok_or("机构主机会话已失效")?;
        if !onstate::institutions::application_manager(&cid, &wallet, &self.head().await?).await? {
            return Err("当前账户没有机构主机管理岗位".into());
        }
        Ok(Access { cid, digest })
    }

    pub(crate) async fn staff_wallet(&self, cid: &str, wallet: &str) -> Result<(), String> {
        let block = self.head().await?;
        let identity = onstate::chain_identity::read_citizen_identity_at(cid, Some(block.hash())).await?;
        if identity.genesis_hash != self.genesis || identity.active_binding().is_none()
            || !identity.wallet_accounts().into_iter().flatten().any(|value| hex32(&value) == wallet) {
            return Err("钱包与该员工的当前链上身份不符".into());
        }
        Ok(())
    }

    fn persistence(&self) -> onpsql::institution::ApplicationStore<'_> {
        self.store
            .application(&self.module_id, hex32(&self.genesis))
    }

    async fn head(&self) -> Result<FinalizedChainView, String> {
        let head = FinalizedChainView::connect().await?;
        if head.genesis() != self.genesis {
            return Err("节点创世链已改变".into());
        }
        Ok(head)
    }

    pub fn scope(&self, flow: &str) -> Result<Scope, String> {
        request_id(flow)?;
        Ok(Scope {
            module_id: self.module_id.to_string(),
            flow_id: flow.into(),
            genesis_hash: self.genesis,
        })
    }

    pub async fn challenge(&self, flow: &str, input: Login) -> Result<Challenge, String> {
        self.scope(flow)?;
        let wallet =
            qr::parse_account_id_code(&input.wallet_code).map_err(|error| error.to_string())?;
        let cid = genesis::cid::number::validate_cid_number_format(&input.institution_cid)
            .map_err(str::to_owned)?;
        if !onstate::institutions::application_manager(&cid, &wallet, &self.head().await?).await? {
            return Err("该钱包没有所选机构的现行主机管理岗位".into());
        }
        let id = Uuid::new_v4().to_string();
        let now = chrono::Utc::now().timestamp();
        let expiry = now + LOGIN_SECONDS;
        let system = self.origin.as_ref();
        let body = qr::login_request_body(system, &wallet).map_err(|error| error.to_string())?;
        let wire = qr::SignRequestEnvelope::new(id.clone(), now, expiry, body);
        self.persistence()
            .put_challenge(&id, flow, &cid, &wallet, now, expiry)?;
        Ok(Challenge {
            request_id: id,
            sign_request: serde_json::to_string(&wire).map_err(|e| e.to_string())?,
        })
    }

    pub async fn login(&self, flow: &str, input: Signature) -> Result<String, String> {
        self.scope(flow)?;
        request_id(&input.request_id)?;
        let response =
            qr::parse_sign_response(&input.response).map_err(|error| error.to_string())?;
        let (cid, wallet, expiry) = self.persistence().challenge(&input.request_id, flow)?;
        let now = chrono::Utc::now().timestamp();
        if response.id.as_deref() != Some(input.request_id.as_str())
            || response.expires_at != Some(expiry)
            || expiry <= now
            || response.body.account_id != wallet
        {
            return Err("登录签名与请求不匹配或已过期".into());
        }
        let preimage = qr::build_signature_message(
            qr::QrKind::SignResponse,
            &input.request_id,
            Some(&self.origin),
            Some(expiry),
            &wallet,
        );
        if !onstate::authentication::login::verify_admin_signature_bytes(
            &wallet,
            preimage.as_bytes(),
            &response.body.signature,
        ) || !onstate::institutions::application_manager(&cid, &wallet, &self.head().await?)
            .await?
        {
            return Err("签名或机构岗位无效".into());
        }
        let store = self.store.clone();
        let selected = cid.clone();
        tokio::task::spawn_blocking(move || store.institution(&selected))
            .await
            .map_err(|error| error.to_string())??;
        let token = Uuid::new_v4().simple().to_string();
        let key = digest(&token);
        self.persistence().redeem_challenge(
            &input.request_id,
            flow,
            &key,
            chrono::Utc::now().timestamp(),
            now + SESSION_SECONDS,
        )?;
        Ok(token)
    }

    pub fn access(&self, token: &str) -> Result<Option<Access>, String> {
        if request_id(token).is_err() {
            return Ok(None);
        }
        let digest = digest(token);
        Ok(self
            .persistence()
            .session_cid(&digest, chrono::Utc::now().timestamp())?
            .map(|cid| Access { cid, digest }))
    }

    pub fn logout(&self, token: &str) -> Result<(), String> {
        self.persistence().remove_session(&digest(token))
    }

    async fn scoped(&self, scope: &Scope) -> Result<FinalizedChainView, String> {
        if scope.genesis_hash != self.genesis || scope.module_id != self.module_id.as_ref() {
            return Err("自主登记上下文已变化".into());
        }
        self.head().await
    }

    async fn rpc(&self) -> Result<subxt::backend::rpc::RpcClient, String> {
        onstate::chain_url::rpc_client(&onstate::chain_url::chain_ws_url()?).await
    }

    /// 证明由登记档案归属注册局签发，只授权本浏览器流程读取该 CID。
    pub async fn accept_registration_name(
        &self,
        scope: &Scope,
        cid: &str,
        packet: SignedRegistrationName,
    ) -> Result<(), String> {
        let cid = genesis::cid::number::validate_cid_number_format(cid).map_err(str::to_owned)?;
        let head = self.scoped(scope).await?;
        let identity =
            onstate::chain_identity::read_citizen_identity_at(&cid, Some(head.hash())).await?;
        let now = chrono::Utc::now().timestamp();
        let (_, proof) = chain_submit::verify_self_registration_name(
            &identity,
            &cid,
            &packet,
            u64::try_from(now).map_err(|_| "本机 UTC 时间无效")?,
        )
        .await?;
        let expires = i64::try_from(proof.expires_at).map_err(|_| "姓名证明期限无效")?;
        let packet = serde_json::to_value(packet).map_err(|error| error.to_string())?;
        self.persistence()
            .put_name(&scope.flow_id, &cid, &packet, now, expires)
    }
}

fn saved(session: &Session) -> Value {
    json!({
        "requestId":session.prepared.request_id, "signRequest":session.prepared.sign_request,
        "call":session.call, "institutionCid":session.institution_cid, "registrarCid":session.registrar_cid,
        "parentCid":session.parent_cid, "representativeCid":session.representative_cid, "signer":session.signer,
        "proofExpiresAt":session.proof_expires_at
    })
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Saved {
    request_id: String,
    sign_request: String,
    call: Vec<u8>,
    institution_cid: String,
    registrar_cid: String,
    parent_cid: Option<String>,
    representative_cid: String,
    signer: Account,
    proof_expires_at: Option<u64>,
}

#[derive(Deserialize)]
struct Attempt {
    hash: Hash,
    from_hash: Hash,
    from_number: u64,
    timestamp_secs: u64,
    pool_rejection: Option<String>,
}

fn restore(value: Value, submitted: Option<Value>) -> Result<Session, String> {
    let saved: Saved = serde_json::from_value(value).map_err(|e| e.to_string())?;
    let submitted = submitted
        .map(serde_json::from_value::<Attempt>)
        .transpose()
        .map_err(|e| e.to_string())?;
    Ok(Session {
        prepared: Prepared {
            request_id: saved.request_id,
            sign_request: saved.sign_request,
        },
        call: saved.call,
        institution_cid: saved.institution_cid,
        registrar_cid: saved.registrar_cid,
        parent_cid: saved.parent_cid,
        representative_cid: saved.representative_cid,
        signer: saved.signer,
        proof_expires_at: saved.proof_expires_at,
        submission: submitted.map(|a| Submission {
            hash: a.hash,
            from: Anchor {
                hash: a.from_hash,
                number: a.from_number,
                timestamp_secs: a.timestamp_secs,
            },
            pool_rejection: a.pool_rejection,
        }),
    })
}

impl Ports for Auth {
    fn utc_year(&self) -> u32 {
        u32::try_from(chrono::Utc::now().year()).unwrap_or(0)
    }

    fn decode_wallet(&self, address: &str) -> Result<Account, String> {
        runtime::Transaction::parse_sr25519_public_key(address).map(|key| key.0)
    }

    fn encode_wallet(&self, account: &Account) -> Result<String, String> {
        use sp_core::crypto::{Cc58AddressFormat, Cc58Codec};
        Ok(sp_core::sr25519::Public::from_raw(*account)
            .to_cc58check_with_version(Cc58AddressFormat::custom(2027)))
    }

    async fn finalized_head(&self, scope: &Scope) -> Result<Anchor, String> {
        let view = self.scoped(scope).await?;
        let timestamp = view
            .storage()
            .fetch(&subxt::dynamic::storage("Timestamp", "Now", vec![]))
            .await
            .map_err(|e| e.to_string())?
            .ok_or("最终块时间不可用")?;
        let millis = u64::decode_all(&mut timestamp.encoded()).map_err(|e| e.to_string())?;
        Ok(Anchor {
            hash: view.hash(),
            number: u64::from(view.block_height()),
            timestamp_secs: millis / 1000,
        })
    }

    async fn institution_at(
        &self,
        scope: &Scope,
        at: Hash,
        cid: &str,
    ) -> Result<Option<Institution>, String> {
        self.scoped(scope).await?;
        chain_runtime::institution_lookup_at(cid, Some(at))
            .await?
            .map(|row| {
                Ok(Institution {
                    cid: cid.into(),
                    full_name: String::from_utf8(row.full_name).map_err(|e| e.to_string())?,
                })
            })
            .transpose()
    }

    async fn person_at(
        &self,
        scope: &Scope,
        at: Hash,
        cid: &str,
    ) -> Result<Option<Person>, String> {
        let identity = onstate::chain_identity::read_citizen_identity_at(cid, Some(at)).await?;
        if identity.genesis_hash != scope.genesis_hash {
            return Err("身份记录来自另一条链".into());
        }
        if identity.active_binding().is_none() {
            return Ok(None);
        }
        let date = chrono::DateTime::from_timestamp(
            i64::try_from(identity.chain_now_seconds).map_err(|_| "无效的链时间")?,
            0,
        )
        .ok_or("无效的链时间")?;
        let beijing = chrono::FixedOffset::east_opt(8 * 3600).ok_or("北京时间配置无效")?;
        let day = date
            .with_timezone(&beijing)
            .format("%Y%m%d")
            .to_string()
            .parse::<u32>()
            .map_err(|e| e.to_string())?;
        let valid_voting = identity.voting.as_ref().is_some_and(|v| {
            v.citizen_status == 0 && (v.passport_valid_from..=v.passport_valid_until).contains(&day)
        });
        let wallets = identity.wallet_accounts().into_iter().flatten().collect();
        let candidate_name = identity
            .candidate
            .map(|c| {
                Ok::<_, String>(Name {
                    family_name: String::from_utf8(c.family_name).map_err(|e| e.to_string())?,
                    given_name: String::from_utf8(c.given_name).map_err(|e| e.to_string())?,
                })
            })
            .transpose()?;
        Ok(Some(Person {
            active: true,
            wallets,
            registrar_cid: String::from_utf8(identity.registrar_cid_number.unwrap_or_default())
                .map_err(|e| e.to_string())?,
            real_name: identity.real_name.is_some(),
            valid_voting,
            candidate_name,
        }))
    }

    async fn archived_name(
        &self,
        scope: &Scope,
        at: Hash,
        cid: &str,
        proof_required: bool,
    ) -> Result<Option<(Name, Option<Proof>)>, String> {
        let packet =
            self.persistence()
                .name(&scope.flow_id, cid, chrono::Utc::now().timestamp())?;
        let Some(packet) = packet else {
            return Ok(None);
        };
        let identity = onstate::chain_identity::read_citizen_identity_at(cid, Some(at)).await?;
        if identity.genesis_hash != scope.genesis_hash {
            return Err("姓名档案来自另一条链".into());
        }
        let packet = serde_json::from_value(packet).map_err(|error| error.to_string())?;
        let now = u64::try_from(chrono::Utc::now().timestamp()).map_err(|_| "本机 UTC 时间无效")?;
        let (name, proof) =
            chain_submit::verify_self_registration_name(&identity, cid, &packet, now).await?;
        Ok(Some((
            Name {
                family_name: String::from_utf8(name.family_name)
                    .map_err(|error| error.to_string())?,
                given_name: String::from_utf8(name.given_name)
                    .map_err(|error| error.to_string())?,
            },
            proof_required.then_some(proof),
        )))
    }

    async fn prepare_signing(
        &self,
        scope: &Scope,
        at: &Anchor,
        signer: Account,
        call: &[u8],
    ) -> Result<Prepared, String> {
        let head = self.scoped(scope).await?;
        if head.hash() != at.hash {
            return Err("最终块已变化，请重新核验登记资料".into());
        }
        let id = Uuid::new_v4().to_string();
        let now = chrono::Utc::now().timestamp();
        let expires = registration_signing_deadline(call, now)?;
        let wallet = hex32(&signer);
        let material = onstate::chain_submit::prepare_signing(call, &wallet).await?;
        let wire =
            qr::build_sign_request_bytes(&id, now, expires, &wallet, &material.payload, 0x1f07)
                .map_err(|_| "无法生成登记签名二维码")?;
        self.persistence().prepare_registration(
            &id,
            &scope.flow_id,
            material.nonce,
            &material.signing_hash_hex,
            expires,
        )?;
        Ok(Prepared {
            request_id: id,
            sign_request: wire,
        })
    }

    async fn create_session(&self, scope: &Scope, session: Session) -> Result<(), String> {
        self.persistence().save_registration(
            &session.prepared.request_id,
            &scope.flow_id,
            &saved(&session),
        )
    }

    async fn session(&self, scope: &Scope, id: &str) -> Result<Option<Session>, String> {
        request_id(id)?;
        self.persistence()
            .registration(id, &scope.flow_id)?
            .map(|(state, attempt)| restore(state, attempt))
            .transpose()
    }

    async fn verify_signed(
        &self,
        scope: &Scope,
        session: &Session,
        response: &str,
    ) -> Result<SignedTransaction, String> {
        self.scoped(scope).await?;
        let response = qr::parse_sign_response(response).map_err(|e| e.to_string())?;
        let wallet = hex32(&session.signer);
        let id = &session.prepared.request_id;
        let (nonce, signing_hash, expires) = self
            .persistence()
            .registration_signature(id, &scope.flow_id)?;
        if response.id.as_deref() != Some(id.as_str())
            || response.body.account_id != wallet
            || response.expires_at != Some(expires)
            || expires <= chrono::Utc::now().timestamp()
        {
            return Err("自主登记签名与原请求不符或已过期".into());
        }
        let bytes = onstate::chain_submit::assemble_self_registration(
            &session.call,
            &wallet,
            &response.body.signature,
            u32::try_from(nonce).map_err(|_| "无效的链上 nonce")?,
            &signing_hash,
        )
        .await?;
        Ok(SignedTransaction {
            hash: sp_crypto_hashing::blake2_256(&bytes),
            bytes,
        })
    }

    async fn begin_submission(
        &self,
        scope: &Scope,
        id: &str,
        attempt: Submission,
    ) -> Result<bool, String> {
        let value = json!({"hash":attempt.hash,"from_hash":attempt.from.hash,"from_number":attempt.from.number,
            "timestamp_secs":attempt.from.timestamp_secs,"pool_rejection":attempt.pool_rejection});
        self.persistence()
            .begin_registration(id, &scope.flow_id, &value)
    }

    async fn remember_rejection(
        &self,
        scope: &Scope,
        id: &str,
        tx: Hash,
        reason: &str,
    ) -> Result<(), String> {
        self.persistence()
            .reject_registration(id, &scope.flow_id, &json!(tx), reason)
    }

    async fn broadcast(&self, scope: &Scope, tx: SignedTransaction) -> Result<Broadcast, String> {
        self.scoped(scope).await?;
        let hash_result: String = self
            .rpc()
            .await?
            .request("author_submitExtrinsic", rpc_params![hex32(&tx.bytes)])
            .await
            .map_err(|e| e.to_string())?;
        if hash(&hash_result)? != tx.hash {
            return Err("节点返回的交易哈希与原交易不符".into());
        }
        Ok(Broadcast::Tracking)
    }

    async fn chain_status(
        &self,
        scope: &Scope,
        attempt: &Submission,
    ) -> Result<ChainStatus, String> {
        let root = self.scoped(scope).await?;
        let first = u32::try_from(attempt.from.number).map_err(|_| "交易锚点超出链高度")?;
        if root.hash() != attempt.from.hash
            && root.at_height(first).await?.hash() != attempt.from.hash
        {
            return Err("原交易锚点与当前链不符".into());
        }
        if u64::from(root.block_height().saturating_sub(first)) > MAX_FINALIZED_WINDOW {
            return Err("原请求超出本机最终块查询范围，保留原交易哈希".into());
        }
        let rpc = self.rpc().await?;
        for height in first..=root.block_height() {
            let block_hash: String = rpc
                .request("chain_getBlockHash", rpc_params![height])
                .await
                .map_err(|e| e.to_string())?;
            let block: Value = rpc
                .request("chain_getBlock", rpc_params![&block_hash])
                .await
                .map_err(|e| e.to_string())?;
            let calls = block["block"]["extrinsics"]
                .as_array()
                .ok_or("最终块交易缺失")?;
            let Some(index) = calls.iter().position(|call| {
                call.as_str()
                    .and_then(|text| hex::decode(text.trim_start_matches("0x")).ok())
                    .is_some_and(|bytes| sp_crypto_hashing::blake2_256(&bytes) == attempt.hash)
            }) else {
                continue;
            };
            let view = root.at_height(height).await?;
            if view.hash() != hash(&block_hash)? {
                return Err("最终块哈希不一致".into());
            }
            let meta = view.metadata();
            let private = meta.pallet_by_index(31).ok_or("缺少私权机构元数据")?;
            let mut success = false;
            let mut registration = None;
            for event in view.events().await?.iter() {
                let event = event.map_err(|e| e.to_string())?;
                if event.phase() != subxt::events::Phase::ApplyExtrinsic(index as u32) {
                    continue;
                }
                if event.pallet_name() == "System" && event.variant_name() == "ExtrinsicSuccess" {
                    success = true;
                }
                if event.pallet_name() == private.name()
                    && event.variant_name() == "InstitutionSelfRegistered"
                {
                    let (cid, registry, parent, submitter) =
                        <(Vec<u8>, Vec<u8>, Option<Vec<u8>>, Account)>::decode_all(
                            &mut event.field_bytes(),
                        )
                        .map_err(|e| e.to_string())?;
                    registration = Some(RegistrationEvent {
                        state: RegistrationState {
                            institution_cid: String::from_utf8(cid).map_err(|e| e.to_string())?,
                            registrar_cid: String::from_utf8(registry)
                                .map_err(|e| e.to_string())?,
                            parent_cid: parent
                                .map(String::from_utf8)
                                .transpose()
                                .map_err(|e| e.to_string())?,
                        },
                        submitter,
                    });
                }
            }
            return Ok(ChainStatus::Finalized {
                block_hash: view.hash(),
                system_success: success,
                event: registration,
            });
        }
        Ok(ChainStatus::Pending)
    }

    async fn registration_at(
        &self,
        scope: &Scope,
        block: Hash,
        cid: &str,
    ) -> Result<Option<RegistrationState>, String> {
        let head = self.scoped(scope).await?;
        let rpc = self.rpc().await?;
        let raw: Value = rpc
            .request("chain_getHeader", rpc_params![hex32(&block)])
            .await
            .map_err(|e| e.to_string())?;
        let height = u32::from_str_radix(
            raw["number"]
                .as_str()
                .ok_or("最终块头缺失")?
                .trim_start_matches("0x"),
            16,
        )
        .map_err(|e| e.to_string())?;
        let view = head.at_height(height).await?;
        if view.hash() != block {
            return Err("登记块不在当前最终链上".into());
        }
        let Some(registrant) = chain_runtime::institution_lookup_at(cid, Some(block)).await? else {
            return Ok(None);
        };
        let Some(registrar) = chain_runtime::institution_registrar_at(cid, Some(block)).await?
        else {
            return Ok(None);
        };
        let meta = view.metadata();
        let pallet = meta.pallet_by_index(31).ok_or("缺少私权机构元数据")?;
        let Some(parent) = view
            .storage()
            .fetch(&subxt::dynamic::storage(
                pallet.name(),
                "SelfRegistrations",
                vec![subxt::dynamic::Value::from_bytes(cid.as_bytes())],
            ))
            .await
            .map_err(|error| error.to_string())?
        else {
            return Ok(None);
        };
        let parent = Option::<Vec<u8>>::decode_all(&mut parent.encoded())
            .map_err(|error| error.to_string())?
            .map(String::from_utf8)
            .transpose()
            .map_err(|error| error.to_string())?;
        if !genesis::cid::code::is_private_legal_code(&registrant.institution_code)
            && !genesis::cid::code::is_unincorporated_code(&registrant.institution_code)
        {
            return Ok(None);
        }
        Ok(Some(RegistrationState {
            institution_cid: cid.into(),
            registrar_cid: registrar,
            parent_cid: parent,
        }))
    }
}
