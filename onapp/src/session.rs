//! 把主机钱包登录、自主登记适配及原交易查回接到节点。

use crate::self_registration::{
    Account, Anchor, Broadcast, ChainStatus, Hash, Institution, Name, Person, Ports, Prepared,
    RegistrationEvent, RegistrationState, Scope, Session, SignedTransaction, Submission,
};
use chrono::Datelike;
use codec::{DecodeAll, Encode};
use nodeon::chain_runtime::{self, FinalizedChainView};
use nodeon::qr;
use onpsql::Store;
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::sync::Arc;
use subxt_rpcs::client::rpc_params;
use uuid::Uuid;

const MAX_FINALIZED_WINDOW: u64 = 10_000;

#[derive(Clone)]
pub struct Auth {
    pub store: Store,
    pub genesis: Hash,
    pub module_id: Arc<str>,
    pub origin: Arc<str>,
}

#[derive(Clone)]
pub struct Access {
    pub digest: String,
    pub cid: String,
}

fn digest(value: &str) -> String {
    hex::encode(Sha256::digest(value.as_bytes()))
}

fn registration_target(call: &[u8], now: i64) -> Result<(String, i64), String> {
    let Ok(runtime::RuntimeCall::PrivateEntity(privateentity::Call::self_registration {
        registration,
        cid_number,
    })) = runtime::RuntimeCall::decode_all(&mut &call[..])
    else {
        return Err("自主登记签名调用无效".into());
    };
    let expires = i64::try_from(registration.expires_at).map_err(|_| "自主登记签名期限无效")?;
    let lifetime = genesis::sign::QR_SIGN_REQUEST_LIFETIME_SECS as i64;
    if !(now.saturating_add(1)..=now.saturating_add(lifetime)).contains(&expires) {
        return Err("自主登记签名已过期或期限无效".into());
    }
    let cid = std::str::from_utf8(&cid_number).map_err(|_| "无效登记主体")?;
    Ok((onpsql::institution::institution_cid(cid)?, expires))
}

/// 使用当前最终块元数据解码登记调用，旧 Runtime 不能生成新格式的交易请求。
fn check_registration_call(head: &FinalizedChainView, call: &[u8]) -> Result<(), String> {
    use subxt::ext::scale_value::{scale::decode_as_type, At};
    let invalid = || "当前链上 Runtime 尚未启用新版自主登记".to_owned();
    let metadata = head.metadata();
    let pallet = metadata.pallet_by_name("PrivateEntity").ok_or_else(invalid)?;
    let variant = pallet.call_variant_by_name("self_registration").ok_or_else(invalid)?;
    let [cid, registration] = variant.fields.as_slice() else { return Err(invalid()); };
    let mut payload = call.get(2..).ok_or_else(invalid)?;
    decode_as_type(&mut payload, cid.ty.id, metadata.types()).map_err(|_| invalid())?;
    let registration = decode_as_type(&mut payload, registration.ty.id, metadata.types())
        .map_err(|_| invalid())?;
    if !payload.is_empty() || registration.at("expires_at").is_none() || registration.at("trade_name").is_none() {
        return Err(invalid());
    }
    Ok(())
}

fn approval_id(scope: &Scope, payload: &[u8], index: u32) -> String {
    let digest = Sha256::digest((&scope.module_id, &scope.flow_id, payload, index).encode());
    Uuid::from_bytes(digest[..16].try_into().expect("16 bytes")).to_string()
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

// 路由前缀只定位已有数据库。签名仍使用原 UUID，会话摘要覆盖完整令牌。
fn routed_id(value: &str) -> Result<(&str, &str), String> {
    let (cid, id) = value.split_once('.').ok_or("缺少主体")?;
    onpsql::institution::institution_cid(cid)?;
    request_id(id)?;
    Ok((cid, id))
}

fn request_id(id: &str) -> Result<Uuid, String> {
    Uuid::parse_str(id).map_err(|_| "请求号无效".into())
}

impl Auth {
    pub(crate) async fn tuyuwork_manager(&self, token: &str) -> Result<Access, String> {
        routed_id(token)?;
        let digest = digest(token);
        let (cid, wallet) = self.persistence(token, false)?.session_actor(&digest, chrono::Utc::now().timestamp())?
            .ok_or("机构主机会话已失效")?;
        if !nodeon::institutions::application_manager(&cid, &wallet, &self.head().await?).await? {
            return Err("当前账户没有机构主机管理岗位".into());
        }
        Ok(Access { cid, digest })
    }

    pub(crate) async fn tuyuwork_wallet(&self, cid: &str, wallet: &str) -> Result<(), String> {
        let block = self.head().await?;
        let identity = nodeon::chain_identity::read_citizen_identity_at(cid, Some(block.hash())).await?;
        if identity.genesis_hash != self.genesis || identity.active_binding().is_none()
            || !identity.wallet_accounts().into_iter().flatten().any(|value| hex32(&value) == wallet) {
            return Err("钱包与该员工的当前链上身份不符".into());
        }
        Ok(())
    }

    fn persistence(&self, key: &str, create: bool) -> Result<onpsql::institution::ApplicationStore<'_>, String> {
        let (cid, _) = routed_id(key)?;
        self.store
            .application(cid, &self.module_id, hex32(&self.genesis), create)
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

    pub fn access(&self, token: &str) -> Result<Option<Access>, String> {
        if routed_id(token).is_err() {
            return Ok(None);
        }
        let digest = digest(token);
        Ok(self
            .persistence(token, false)?
            .session_cid(&digest, chrono::Utc::now().timestamp())?
            .map(|cid| Access { cid, digest }))
    }

    pub fn logout(&self, token: &str) -> Result<(), String> {
        self.persistence(token, false)?.remove_session(&digest(token))
    }

    async fn scoped(&self, scope: &Scope) -> Result<FinalizedChainView, String> {
        if scope.genesis_hash != self.genesis || scope.module_id != self.module_id.as_ref() {
            return Err("自主登记上下文已变化".into());
        }
        self.head().await
    }

    async fn rpc(&self) -> Result<subxt::backend::rpc::RpcClient, String> {
        nodeon::chain_url::rpc_client(&nodeon::chain_url::chain_ws_url()?).await
    }

}

fn saved(session: &Session) -> Value {
    json!({
        "requestId":session.prepared.request_id, "signRequest":session.prepared.sign_request,
        "call":session.call, "institutionCid":session.institution_cid, "registrarCid":session.registrar_cid,
        "parentCid":session.parent_cid, "representativeCid":session.representative_cid, "signer":session.signer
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
        use sp_core::crypto::{Cc58AddressFormat, Cc58Codec};
        let address = address.trim();
        if let Some(account) = nodeon::parse_account_id_bytes(address) {
            return Ok(account);
        }
        let (wallet, format) = sp_core::sr25519::Public::from_cc58check_with_version(address)
            .map_err(|_| "请输入有效的公民链钱包地址")?;
        if format != Cc58AddressFormat::custom(genesis::core_const::CC58_FORMAT) {
            return Err("钱包地址不是当前公民链格式".into());
        }
        Ok(wallet.0)
    }

    fn encode_wallet(&self, account: &Account) -> Result<String, String> {
        use sp_core::crypto::{Cc58AddressFormat, Cc58Codec};
        Ok(sp_core::sr25519::Public::from_raw(*account)
            .to_cc58check_with_version(Cc58AddressFormat::custom(genesis::core_const::CC58_FORMAT)))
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

    async fn registry_pay_account(&self, scope: &Scope, at: Hash, cid: &str) -> Result<Account, String> {
        let view = FinalizedChainView::connect_at(Some(at)).await?;
        if view.genesis() != scope.genesis_hash || scope.genesis_hash != self.genesis || scope.module_id != self.module_id.as_ref() {
            return Err("自主登记上下文已变化".into());
        }
        chain_runtime::institution_accounts_lookup_at(b"CREG", cid, &view).await?
            .into_iter().find(|account| account.account_name == genesis::accounts::RESERVED_NAME_PAY)
            .map(|account| account.account_id).ok_or_else(|| "市注册局公民付账户不可用".into())
    }

    async fn protected_trade_name(
        &self, scope: &Scope, name: &str, registration: Option<(Hash, entitybase::institution_name::TradeArea)>,
    ) -> Result<Option<String>, String> {
        let view = if let Some((at, area)) = registration {
            let view = FinalizedChainView::connect_at(Some(at)).await?;
            if view.genesis() != scope.genesis_hash || scope.genesis_hash != self.genesis
                || scope.module_id != self.module_id.as_ref()
            {
                return Err("自主登记上下文已变化".into());
            }
            if !chain_runtime::trade_area_supported(&view, area).await? {
                return Err(chain_runtime::TRADE_AREA_UNSUPPORTED.into());
            }
            view
        } else {
            self.scoped(scope).await?
        };
        chain_runtime::registered_trade_name(&view, name.as_bytes()).await?
            .map(|proof| String::from_utf8(proof.root.into_inner()).map_err(|error| error.to_string()))
            .transpose()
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

    async fn person_cid_at(&self, scope: &Scope, at: Hash, wallet: Account) -> Result<Option<String>, String> {
        let view = FinalizedChainView::connect_at(Some(at)).await?;
        if view.genesis() != scope.genesis_hash {
            return Err("钱包身份来自另一条链".into());
        }
        Ok(nodeon::chain_identity::read_personal_wallet_at(&view.storage(), wallet)
            .await?.map(|(cid, _)| cid))
    }

    async fn person_at(
        &self,
        scope: &Scope,
        at: Hash,
        cid: &str,
    ) -> Result<Option<Person>, String> {
        let identity = nodeon::chain_identity::read_citizen_identity_at(cid, Some(at)).await?;
        if identity.genesis_hash != scope.genesis_hash {
            return Err("身份记录来自另一条链".into());
        }
        if identity.active_binding().is_none() {
            return Ok(None);
        }
        let wallets = identity.wallet_accounts().into_iter().flatten().collect();
        let candidate_name = identity.candidate.and_then(|candidate| {
            Some(Name {
                family_name: String::from_utf8(candidate.family_name).ok()?,
                given_name: String::from_utf8(candidate.given_name).ok()?,
            })
        });
        Ok(Some(Person {
            active: true,
            wallets,
            candidate_name,
        }))
    }

    fn approval_request(
        &self, scope: &Scope, signer: Account, payload: &[u8], index: u32, expires: u64,
    ) -> Result<String, String> {
        let mut review = payload.to_vec();
        index.encode_to(&mut review);
        qr::build_sign_request_bytes(
            &approval_id(scope, payload, index), chrono::Utc::now().timestamp(),
            i64::try_from(expires).map_err(|_| "签名期限无效")?, &hex32(&signer), &review,
            genesis::sign::QR_ACTION_SELF_REGISTRATION_APPROVAL,
        ).map_err(|_| "无法生成系统管理员签名请求".into())
    }

    fn verify_approval(
        &self, scope: &Scope, signer: Account, payload: &[u8], index: u32, expires: u64, response: &str,
    ) -> Result<Vec<u8>, String> {
        use nodeon::authentication::login::verify_admin_signature_bytes;
        let response = qr::parse_sign_response(response).map_err(|error| error.to_string())?;
        let id = approval_id(scope, payload, index);
        let wallet = hex32(&signer);
        let message = privateentity::self_registration::approval_message(payload, index);
        if response.id.as_deref() != Some(id.as_str()) || response.body.account_id != wallet
            || response.expires_at != i64::try_from(expires).ok()
            || !verify_admin_signature_bytes(&wallet, &message, &response.body.signature)
        {
            return Err("系统管理员签名与本次登记请求不符".into());
        }
        hex::decode(response.body.signature.trim_start_matches("0x"))
            .map_err(|_| "系统管理员签名格式无效".into())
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
        if !chain_runtime::registration_payment_supported(&head) {
            return Err("当前链上版本尚未启用登记收费".into());
        }
        check_registration_call(&head, call)?;
        let id = Uuid::new_v4().to_string();
        let now = chrono::Utc::now().timestamp();
        let (cid, expires) = registration_target(call, now)?;
        let wallet = hex32(&signer);
        let material = nodeon::chain_submit::prepare_signing(call, &wallet).await?;
        let wire =
            qr::build_sign_request_bytes(&id, now, expires, &wallet, &material.payload, 0x1f07)
                .map_err(|_| "无法生成登记签名二维码")?;
        let id = format!("{cid}.{id}");
        self.persistence(&id, true)?.prepare_registration(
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
        self.persistence(&session.prepared.request_id, false)?.save_registration(
            &session.prepared.request_id,
            &scope.flow_id,
            &saved(&session),
        )
    }

    async fn session(&self, scope: &Scope, id: &str) -> Result<Option<Session>, String> {
        self.persistence(id, false)?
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
            .persistence(id, false)?
            .registration_signature(id, &scope.flow_id)?;
        if response.id.as_deref() != Some(routed_id(id)?.1)
            || response.body.account_id != wallet
            || response.expires_at != Some(expires)
            || expires <= chrono::Utc::now().timestamp()
        {
            return Err("自主登记签名与原请求不符或已过期".into());
        }
        let bytes = assemble_self_registration(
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
        self.persistence(id, false)?
            .begin_registration(id, &scope.flow_id, &value)
    }

    async fn remember_rejection(
        &self,
        scope: &Scope,
        id: &str,
        tx: Hash,
        reason: &str,
    ) -> Result<(), String> {
        self.persistence(id, false)?
            .reject_registration(id, &scope.flow_id, &json!(tx), reason)
    }

    async fn broadcast(&self, scope: &Scope, tx: SignedTransaction) -> Result<Broadcast, String> {
        self.scoped(scope).await?;
        let rpc = self.rpc().await?;
        let hash_result: String = match rpc
            .request("author_submitExtrinsic", rpc_params![hex32(&tx.bytes)])
            .await
        {
            Ok(value) => value,
            // 仅明确的无效交易拒绝为终态，断连和超时保留原哈希继续查回。
            Err(subxt_rpcs::Error::User(error)) if error.code == 1010 => {
                return Ok(Broadcast::Rejected("节点拒绝无效的登记交易（1010）".into()));
            }
            Err(error) => return Err(error.to_string()),
        };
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
                if event.pallet_name() == "System" && event.variant_name() == "ExtrinsicFailed" {
                    return Ok(ChainStatus::Failed("登记交易已在最终块执行失败".into()));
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
        if chain_runtime::institution_lookup_at(cid, Some(block)).await?.is_none() {
            return Ok(None);
        }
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
        // 历史回执按最终块中的登记记录确认。
        if parent.is_some() {
            return Ok(None);
        }
        Ok(Some(RegistrationState {
            institution_cid: cid.into(),
            registrar_cid: registrar,
            parent_cid: parent,
        }))
    }
}

/// 仅为链上应用自主登记验签并组装交易，发送前由宿主持久保存原交易哈希。
async fn assemble_self_registration(
    call: &[u8], wallet: &str, signature: &str, nonce: u32, expected: &str,
) -> Result<Vec<u8>, String> {
    use codec::DecodeAll;
    if !call.starts_with(&[31, 7]) || !matches!(runtime::RuntimeCall::decode_all(&mut &call[..]),
        Ok(runtime::RuntimeCall::PrivateEntity(_))) {
        return Err("该入口只接受私权机构自主登记".into());
    }
    nodeon::chain_submit::assemble_approved_call(call, wallet, signature, nonce, expected).await.map_err(|error| error.to_string())
}

/// 经营模块扫码登录与浏览器会话。
pub(crate) mod merchant {
    use axum::{
        Json, Router,
        extract::{Query, State},
        http::{HeaderMap, Method, StatusCode, header},
        response::{IntoResponse, Response},
        routing::{get, post},
    };
    use chrono::Utc;
    use nodeon::onauth::{
        AdminQrCompleteInput, AdminQrResultQuery, AdminQrSignRequestInput, LoginCandidate, LoginKind,
        login_routes, new_login_challenge, verify_login_signature,
    };
    use nodeon::{ApiResponse, api_error, chain_runtime::{ActiveMembership, EntityPallet}};
    use serde_json::json;
    use sha2::{Digest, Sha256};
    use std::{collections::BTreeMap, sync::Arc, time::{Duration, Instant}};
    use tokio::sync::{Mutex, oneshot};
    use uuid::Uuid;

    const MERCHANT_LOGIN_SECONDS: i64 = 120;
    const MERCHANT_SESSION_SECONDS: i64 = 900;
    /// 浏览器在指定模块的登录页领取的流程 Cookie。
    pub const FLOW_COOKIE: &str = "__Host-onapp-flow";
    /// 经营模块原有主机会话 Cookie。
    pub const SESSION_COOKIE: &str = "__Host-onapp-session";

    type Outcome = Result<Response, Response>;

    struct Pending {
        cid: String,
        flow: String,
        deadline: Instant,
        result: oneshot::Receiver<Outcome>,
    }

    /// 工作台地址、已登记域名和机构库范围由经营模块宿主交付。
    #[derive(Clone)]
    pub struct MerchantLogin {
        pub store: onpsql::Store,
        pub genesis: [u8; 32],
        pub module: Arc<str>,
        pub origin: Arc<str>,
        pub backend: Arc<dyn crate::modules::Backend>,
        pending: Arc<Mutex<BTreeMap<String, Pending>>>,
    }

    impl MerchantLogin {
        pub(crate) fn new(auth: &super::Auth, backend: Arc<dyn crate::modules::Backend>) -> Self {
            Self {
                store: auth.store.clone(), genesis: auth.genesis, module: auth.module_id.clone(),
                origin: auth.origin.clone(), backend, pending: Arc::default(),
            }
        }

        /// 挂载节点登录路由，其他请求由宿主自己的路由处理。
        pub fn routes<S: Clone + Send + Sync + 'static>(self) -> Router<S> {
            login_routes(
                post(merchant_start),
                post(merchant_complete),
                get(merchant_result),
            )
            .into_iter()
            .fold(Router::new(), |router, (path, _, handler)| {
                router.route(path, handler)
            })
            .with_state(self)
        }

        fn persistence(
            &self,
            cid: &str,
            create: bool,
        ) -> Result<onpsql::institution::ApplicationStore<'_>, Response> {
            self.store
                .application(
                    cid,
                    &self.module,
                    format!("0x{}", hex::encode(self.genesis)),
                    create,
                )
                .map_err(merchant_error)
        }

        fn flow(&self, headers: &HeaderMap, session: &str, method: Method) -> Result<String, Response> {
            let origin = headers
                .get(header::ORIGIN)
                .and_then(|value| value.to_str().ok());
            if (method == Method::POST || origin.is_some()) && origin != Some(self.origin.as_ref()) {
                return Err(api_error(
                    StatusCode::FORBIDDEN,
                    1003,
                    "请求来源不是当前模块",
                ));
            }
            let flow = headers
                .get_all(header::COOKIE)
                .iter()
                .filter_map(|value| value.to_str().ok())
                .flat_map(|line| line.split(';'))
                .filter_map(|part| part.trim().split_once('='))
                .find_map(|(name, value)| (name == FLOW_COOKIE).then_some(value));
            let flow = flow
                .and_then(|value| Uuid::parse_str(value).ok())
                .ok_or_else(|| api_error(StatusCode::FORBIDDEN, 1003, "请从当前模块登录页发起登录"))?;
            if session.is_empty()
                || session.len() > 80
                || !session
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-')
            {
                return Err(api_error(StatusCode::BAD_REQUEST, 1001, "登录会话标识无效"));
            }
            Ok(format!("{flow}:{session}"))
        }

        async fn require_manager(&self, cid: &str, wallet: &str) -> Result<String, Response> {
            let head = nodeon::chain_runtime::FinalizedChainView::connect()
                .await
                .map_err(merchant_error)?;
            if head.genesis() != self.genesis {
                return Err(merchant_error("节点创世链已改变"));
            }
            let code = genesis::cid::code::institution_code_from_cid_number(cid)
                .and_then(|code| genesis::cid::code::institution_code_text(&code))
                .ok_or_else(|| merchant_error("机构 CID 无效"))?;
            let mut identity = nodeon::chain_runtime::identity_from_binding_parts(code, Some(cid))
                .map_err(merchant_error)?;
            // 签发会话前从最终块复核私权实体归属和当前任职。
            identity.entity_pallets.retain(|scope| *scope == EntityPallet::Private);
            if identity.entity_pallets.is_empty() {
                return Err(manager_required());
            }
            let roles = nodeon::institutions::fetch_active_assignments_at(&identity, &head, Some(wallet))
                .await
                .map_err(merchant_error)?;
            roles.into_iter()
                .find(|role| is_merchant_manager(EntityPallet::Private, &role.role_code))
                .map(|role| role.person_cid)
                .ok_or_else(manager_required)
        }

        async fn actor(&self, cid: &str, wallet: &str) -> Result<(String, bool), Response> {
            match self.require_manager(cid, wallet).await {
                Ok(person) => Ok((person, false)),
                Err(error) if error.status() == StatusCode::FORBIDDEN && self.backend.tuyuwork_enabled() => {
                    let verified = nodeon::authentication::personal::verify_wallet(wallet).await?;
                    if verified.identity.genesis_hash != format!("0x{}", hex::encode(self.genesis)) {
                        return Err(merchant_error("节点创世链已改变"));
                    }
                    let person = verified.identity.cid;
                    if self.backend.staff_access(cid, &person).map_err(IntoResponse::into_response)?.is_empty() {
                        return Err(api_error(StatusCode::FORBIDDEN, 1003, "该人员没有当前模块岗位"));
                    }
                    Ok((person, true))
                }
                Err(error) => Err(error),
            }
        }

        pub(crate) async fn open_session(
            &self,
            cid: &str,
            person: &str,
            wallet: &str,
            challenge: &str,
            flow: &str,
            staff: bool,
        ) -> Result<Response, Response> {
            let now = Utc::now().timestamp();
            let token = format!("{cid}.{}", Uuid::new_v4().simple());
            let digest = hex::encode(Sha256::digest(token.as_bytes()));
            let store = self.persistence(cid, false)?;
            store.redeem_challenge(challenge, flow, &digest, now, now + MERCHANT_SESSION_SECONDS)
                .map_err(merchant_error)?;
            let started = Instant::now();
            let login = if staff {
                self.backend.staff_web(cid, person, &digest).await.map(|_| ())
            } else {
                self.backend.sign_in(cid, person, &digest).await
            };
            if let Err((status, body)) = login {
                store.remove_session(&digest).map_err(merchant_error)?;
                let message = body.0["message"].as_str().unwrap_or("管理页登录失败");
                return Err(api_error(status, 1001, message));
            }
            if self.backend.business_entry().is_some() {
                let current = self.actor(cid, wallet).await;
                if !current.as_ref().is_ok_and(|(current, kind)| current == person && *kind == staff) {
                    self.backend.logout(&digest).await;
                    store.remove_session(&digest).map_err(merchant_error)?;
                    return Err(manager_required());
                }
                eprintln!("途遇站点与会话就绪耗时 {}ms", started.elapsed().as_millis());
            }
            let max_age = now + MERCHANT_SESSION_SECONDS - Utc::now().timestamp();
            if max_age <= 0 {
                self.backend.logout(&digest).await;
                store.remove_session(&digest).map_err(merchant_error)?;
                return Err(merchant_error("登录准备已超时，请重新扫码"));
            }
            let cookie = format!(
                "{SESSION_COOKIE}={token}; Path=/; Secure; HttpOnly; SameSite=Strict; Max-Age={max_age}"
            );
            Ok((
                [(header::SET_COOKIE, cookie)],
                Json(ApiResponse {
                    code: 0,
                    message: "ok".into(),
                    data: json!({"status":"SUCCESS","path":self.backend.workbench()}),
                }),
            )
                .into_response())
        }
    }

    fn merchant_error(error: impl ToString) -> Response {
        api_error(StatusCode::BAD_REQUEST, 1001, &error.to_string())
    }

    fn manager_required() -> Response {
        api_error(StatusCode::FORBIDDEN, 1003, "该钱包没有符合条件的私权机构管理任职")
    }

    fn is_merchant_manager(owner: EntityPallet, role: &str) -> bool {
        owner == EntityPallet::Private && nodeon::institutions::is_application_manager_role(role)
    }

    fn merchant_candidates(memberships: Vec<ActiveMembership>) -> std::collections::BTreeMap<String, String> {
        // 归属已由最终块核验，按机构 CID 合并同一人的多个管理岗位。
        memberships.into_iter()
            .filter(|entry| is_merchant_manager(entry.owner, &entry.role_code))
            .map(|entry| (entry.cid_number, entry.short_name))
            .collect()
    }

    async fn merchant_start(
        State(auth): State<MerchantLogin>,
        headers: HeaderMap,
        Json(input): Json<AdminQrSignRequestInput>,
    ) -> Result<Response, Response> {
        let session = input
            .session_id
            .as_deref()
            .ok_or_else(|| merchant_error("缺少登录会话标识"))?;
        let flow = auth.flow(&headers, session, Method::POST)?;
        if input.origin.as_deref() != Some(auth.origin.as_ref()) {
            return Err(api_error(
                StatusCode::FORBIDDEN,
                1003,
                "请求来源不是当前模块",
            ));
        }
        let wallet = nodeon::qr::parse_account_id_code(&input.identity_qr).map_err(merchant_error)?;
        let verified = nodeon::authentication::personal::verify_wallet(&wallet).await?;
        if input.module.is_some() {
            return Err(merchant_error("经营入口不接受其他目标模块"));
        }
        if verified.identity.genesis_hash != format!("0x{}", hex::encode(auth.genesis)) {
            return Err(merchant_error("节点创世链已改变"));
        }
        let mut names = merchant_candidates(verified.chain_memberships().await.map_err(merchant_error)?);
        if auth.backend.tuyuwork_enabled() {
            let subjects = auth.store.subjects(onpsql::institution::Application::Private).unwrap_or_default();
            for cid in subjects {
                if !names.contains_key(&cid)
                    && auth.backend.staff_access(&cid, &verified.identity.cid).is_ok_and(|roles| !roles.is_empty())
                {
                    names.insert(cid.clone(), cid);
                }
            }
        }
        let institutions = names.keys().cloned().collect::<Vec<_>>();
        let candidates: Vec<_> = institutions
            .iter()
            .map(|cid| LoginCandidate {
                cid: cid.clone(),
                kind: LoginKind::Institution,
                name: names.get(cid).cloned(),
            })
            .collect();
        let cid = match select_merchant_institution(&institutions, input.candidate_cid.as_deref())? {
            Some(cid) => cid,
            None => {
                return Ok(Json(ApiResponse {
                    code: 0,
                    message: "ok".into(),
                    data: json!({ "candidates": candidates }),
                })
                .into_response());
            }
        };
        let now = Utc::now().timestamp();
        let expires = now + MERCHANT_LOGIN_SECONDS;
        let (id, wire) =
            new_login_challenge(&auth.origin, &wallet, now, expires).map_err(merchant_error)?;
        auth.persistence(cid, true)?
            .put_challenge(&id, &flow, cid, &wallet, now, expires)
            .map_err(merchant_error)?;
        Ok(Json(ApiResponse {
            code: 0,
            message: "ok".into(),
            data: json!({
                "candidates": [{"cid": cid, "kind": "institution", "name": names.get(cid)}],
                "challengeId": id, "sessionId": input.session_id,
                "loginQrPayload": wire, "expiresAt": expires,
            }),
        })
        .into_response())
    }

    fn select_merchant_institution<'a>(
        eligible: &'a [String],
        selected: Option<&str>,
    ) -> Result<Option<&'a str>, Response> {
        match (selected, eligible) {
            (None, []) => {}
            (None, [only]) => return Ok(Some(only)),
            (None, _) => return Ok(None),
            (Some(selected), _) => {
                if let Some(cid) = eligible.iter().find(|cid| cid.as_str() == selected) {
                    return Ok(Some(cid));
                }
            }
        }
        Err(manager_required())
    }

    async fn merchant_complete(
        State(auth): State<MerchantLogin>,
        headers: HeaderMap,
        Json(input): Json<AdminQrCompleteInput>,
    ) -> Result<Response, Response> {
        let flow = auth.flow(&headers, &input.session_id, Method::POST)?;
        Uuid::parse_str(&input.challenge_id).map_err(merchant_error)?;
        let (cid, wallet, expires) = auth
            .persistence(&input.candidate_cid, false)?
            .challenge(&input.challenge_id, &flow)
            .map_err(merchant_error)?;
        let raw = input
            .response
            .as_deref()
            .ok_or_else(|| merchant_error("缺少完整签名响应"))?;
        let response = nodeon::qr::parse_sign_response(raw).map_err(merchant_error)?;
        let now = Utc::now().timestamp();
        if input.module.is_some()
            || input.candidate_cid != cid
            || input.account_id != wallet
            || response.id.as_deref() != Some(input.challenge_id.as_str())
            || response.expires_at != Some(expires)
            || expires <= now
            || response.body.account_id != wallet
        {
            return Err(merchant_error("登录签名与请求不匹配或已过期"));
        }
        if !verify_login_signature(
            &wallet,
            &input.challenge_id,
            &auth.origin,
            expires,
            &response.body.signature,
        ) {
            return Err(api_error(
                StatusCode::UNPROCESSABLE_ENTITY,
                2004,
                "登录签名无效",
            ));
        }
        let (person, staff) = auth.actor(&cid, &wallet).await?;
        if auth.backend.business_entry().is_none() {
            return auth.open_session(&cid, &person, &wallet, &input.challenge_id, &flow, staff).await;
        }
        let challenge = input.challenge_id;
        let (send, result) = oneshot::channel();
        {
            let mut pending = auth.pending.lock().await;
            let now = Instant::now();
            pending.retain(|_, entry| entry.deadline > now);
            if pending.contains_key(&challenge) {
                return Err(merchant_error("登录请求正在处理"));
            }
            if pending.len() >= 128 {
                return Err(api_error(StatusCode::SERVICE_UNAVAILABLE, 1001, "站点启动队列已满，请稍后重试"));
            }
            pending.insert(challenge.clone(), Pending {
                cid: cid.clone(), flow: flow.clone(), deadline: now + Duration::from_secs(540), result,
            });
        }
        tokio::spawn(async move {
            let result = auth.open_session(&cid, &person, &wallet, &challenge, &flow, staff).await;
            let _ = send.send(result);
        });
        Ok(login_status("PENDING"))
    }

    async fn merchant_result(
        State(auth): State<MerchantLogin>,
        headers: HeaderMap,
        Query(query): Query<AdminQrResultQuery>,
    ) -> Result<Response, Response> {
        let flow = auth.flow(&headers, &query.session_id, Method::GET)?;
        Uuid::parse_str(&query.challenge_id).map_err(merchant_error)?;
        {
            let mut pending = auth.pending.lock().await;
            if let Some(entry) = pending.get_mut(&query.challenge_id) {
                if query.candidate_cid.as_deref() != Some(entry.cid.as_str()) || entry.flow != flow {
                    return Err(merchant_error("登录请求不存在"));
                }
                if entry.deadline <= Instant::now() {
                    pending.remove(&query.challenge_id);
                    return Ok(login_status("EXPIRED"));
                }
                match entry.result.try_recv() {
                    Ok(result) => {
                        pending.remove(&query.challenge_id);
                        return result;
                    }
                    Err(oneshot::error::TryRecvError::Empty) => return Ok(login_status("PENDING")),
                    Err(oneshot::error::TryRecvError::Closed) => {
                        pending.remove(&query.challenge_id);
                        return Err(merchant_error("站点登录任务已结束"));
                    }
                }
            }
        }
        let (_, _, expires) = auth
            .persistence(
                query
                    .candidate_cid
                    .as_deref()
                    .ok_or_else(|| merchant_error("缺少登录主体"))?,
                false,
            )?
            .challenge(&query.challenge_id, &flow)
            .map_err(|_| api_error(StatusCode::NOT_FOUND, 1004, "登录请求不存在"))?;
        let status = if expires <= Utc::now().timestamp() {
            "EXPIRED"
        } else {
            "PENDING"
        };
        Ok(login_status(status))
    }

    fn login_status(status: &str) -> Response {
        Json(ApiResponse {
            code: 0,
            message: "ok".into(),
            data: json!({"status":status}),
        })
        .into_response()
    }

    #[cfg(test)]
    mod tests {
        merchant_tests!(login);
    }
}
