//! 清算查询按本行及最终块定位。付款条款按原始签名和预置商户 HTTPS 回执核对。
use crate::ledger::{subject, Charge, PaymentNotice, valid_request, Query, Reader};
use serde_json::{json,Value};
use crate::{
    Operator,
    ledger::{Head, OffbankLedger},
};
use codec::{DecodeAll, Encode};

use frame_system_rpc_runtime_api::AccountNonceApi;
use jsonrpsee::{core::RpcResult, proc_macros::rpc, types::ErrorObjectOwned};
use qr_protocol::sign::mandate::Authorization;
use runtime::apis::OffbankApi;
use serde::{Deserialize, Serialize};
use sp_api::ProvideRuntimeApi;
use sp_blockchain::HeaderBackend;
use sp_runtime::AccountId32;
use std::sync::Arc;

#[derive(Serialize, Clone)]
pub struct FeeRateResp {
    pub rate_bp: u32,
    pub min_fee_fen: String,
}

#[rpc(server, namespace = "offbank")]
pub trait OffbankRpc {
    #[method(name = "queryBalance", blocking)]
    fn query_balance(&self, offbank: String, user: String) -> RpcResult<Value>;
    #[method(name = "queryFeeRate", blocking)]
    fn query_fee_rate(&self, offbank: String) -> RpcResult<FeeRateResp>;
    #[method(name = "queryAccount", blocking)]
    fn query_account(&self, offbank: String, user: String) -> RpcResult<Option<(String,String)>>;
    #[method(name = "challenge", blocking)]
    fn challenge(&self, offbank: String, wallet: String, action: u16) -> RpcResult<Challenge>;
    #[method(name = "prepareWithdraw", blocking)]
    fn prepare_withdraw(&self, offbank: String, amount: String) -> RpcResult<Value>;
    #[method(name = "prepareClose", blocking)]
    fn prepare_close(&self, offbank: String) -> RpcResult<Value>;
    #[method(name = "pay", blocking)]
    fn pay(&self, payload: String, signature: String) -> RpcResult<Value>;
    #[method(name = "authorize", blocking)]
    fn authorize(&self, offbank: String, request: Signed, request_id: String) -> RpcResult<Value>;
    #[method(name = "reauthorize", blocking)]
    fn reauthorize(&self, offbank: String, request: Signed) -> RpcResult<bool>;
    #[method(name = "charge", blocking)]
    fn charge(&self, offbank: String, id: String, request_id: String) -> RpcResult<Charge>;
    #[method(name = "receipt", blocking)]
    fn receipt(&self, offbank: String, query: Query) -> RpcResult<Value>;
}

#[derive(Clone)]
pub struct OffbankRpcImpl {
    pub(crate) sessions: Arc<std::sync::Mutex<Sessions>>,
    pub(crate) reader: Option<Reader>,
    pub(crate) access_key: Option<[u8;32]>,
    pub(crate) ledger: Arc<OffbankLedger>,
    pub(crate) operator: Arc<Operator>,
}
fn unavailable(_: impl std::fmt::Display) -> ErrorObjectOwned {
    ErrorObjectOwned::owned(-32034, "清算行身份或最终账本尚未核验", None::<()>)
}
fn ensure_offbank(offbank: &[u8], requested: &str) -> Result<(), String> {
    if offbank == requested.as_bytes() {
        Ok(())
    } else {
        Err("清算行不匹配".into())
    }
}

impl OffbankRpcImpl {
    fn verified(&self, offbank: &str) -> Result<Head, String> {
        let head = self.verified_read(offbank)?;
        if self.operator.closing(head, &self.ledger.offbank)?.is_some() {
            return Err("清算行已停办".into());
        }
        Ok(head)
    }

    fn verified_read(&self, offbank: &str) -> Result<Head, String> {
        ensure_offbank(&self.ledger.offbank, offbank)?;
        let head = self.operator.head();
        self.operator.authorize(head)?;
        if self.operator.value::<u32>(head, offbank::ClosingSeals::<runtime::Runtime>::hashed_key_for(&self.ledger.offbank))?.is_none() {
            crate::check_reserve(&self.operator, &self.ledger, head)?;
        }
        Ok(head)
    }
    fn account(&self, head: Head, user: &AccountId32) -> Result<Option<offbank::Account>, String> {
        self.operator.value(
            head,
            offbank::Accounts::<runtime::Runtime>::hashed_key_for(&self.ledger.offbank, user),
        )
    }

    fn owner(&self) -> RpcResult<[u8;32]> {
        match self.reader.as_ref() {
            Some(Reader::Wallet(w)) => {
                let mut state=self.sessions.lock().map_err(|_|unavailable("会话不可用"))?;
                state.purge(now_ms().map_err(unavailable)?);
                if self.access_key.and_then(|k|state.active.get(&k)).is_none_or(|v|v.wallet!=*w){
                    return Err(rejected("会话已失效".into()));
                }
                Ok(*w)
            },
            _ => Err(rejected("需要本人银行会话".into())),
        }
    }
    fn prepare(&self,offbank:&str,amount:Option<u128>) -> RpcResult<Value> {
        let user:AccountId32 = self.owner()?.into();
        let head = self.verified(offbank).map_err(unavailable)?;
        let (nonce,approval) = self.approval(offbank,user,amount,head).map_err(rejected)?;
        Ok(json!({"nonce":nonce,"approval":format!("0x{}",hex::encode(approval))}))
    }

    /// 仅供已验权的内部办理流程使用。外层钱包交易在 dispatch 前已经递增 nonce。
    pub(crate) fn approval(
        &self,
        offbank: &str,
        user: AccountId32,
        amount: Option<u128>,
        head: Head,
    ) -> Result<(u32,Vec<u8>), String> {
        ensure_offbank(&self.ledger.offbank,offbank)?;
        let expires_at = head.height.checked_add(5).ok_or("确认高度越界")?;
        let current = self.account(head, &user)?.ok_or("本行未开户")?;
        let nonce = self
            .operator
            .client
            .runtime_api()
            .account_nonce(head.hash, user.clone())
            .map_err(|_| "账户序号查询失败")?
            .checked_add(1)
            .ok_or("账户序号越界")?;
        if let Some((outer,bytes)) = self.ledger.pending_proof(head,&user,amount)? {
            if outer != nonce-1 {return Err("原确认待核对".into());}
            use codec::DecodeAll;
            let saved = offbank::Approval::<u32>::decode_all(&mut bytes.as_slice()).map_err(|_|"原确认待核对")?;
            let digest = offbank::batch_item::approval_hash::<runtime::Runtime>(
                self.ledger.genesis, nonce, &self.ledger.offbank, &user, amount, &saved);
            if saved.signer != self.operator.signer || saved.actor_role_code != self.operator.role ||
                !onapp_offbank::operations::settlement::verify(&saved.signer,&digest,&saved.signature) {
                return Err("原确认待核对".into());
            }
            return Ok((outer,bytes));
        }
        let max_fee = amount.map_or(0, |n| genesis::core_const::calculate_transfer_fee(n, false));
        // 逐来源取链上与本地的交集，跳过尚未最终结算的来款。
        let debits = self.ledger.confirmed_debits(head, &user, amount.unwrap_or_default(), max_fee, |source| {
            let key = offbank::WalletFunds::<runtime::Runtime>::hashed_key_for(
                (&self.ledger.offbank, &user, source),
            );
            self.operator.value::<u128>(head, key).map(Option::unwrap_or_default)
        })?;
        let mut proof = offbank::Approval {
            deposit_id: current.deposit_id,
            withdraw_id: current
                .withdraw_id
                .checked_add(u64::from(amount.is_some()))
                .ok_or("提现序号越界")?,
            max_fee,
            expires_at,
            actor_role_code: self.operator.role.clone(),
            signer: self.operator.signer.clone(),
            debits,
            signature: Default::default(),
        };
        let digest = offbank::batch_item::approval_hash::<runtime::Runtime>(
            self.ledger.genesis,
            nonce,
            &self.ledger.offbank,
            &user,
            amount,
            &proof,
        );
        proof.signature = crate::keystore::SigningKey::sign_batch(&self.operator.key, &digest)?
            .try_into().map_err(|_| "清算确认签名越界")?;
        self.ledger.reserve(head, &user, amount, &proof, &digest,nonce-1)?;
        if self.operator.head() != head {
            return Err("最终块已更新，重新核对冻结".into());
        }
        self.ledger.pending_proof(head,&user,amount)?.ok_or("原确认待核对".into())
    }
}

impl OffbankRpcServer for OffbankRpcImpl {
    fn query_balance(&self, offbank: String, user: String) -> RpcResult<Value> {
        let id=wallet_id(&user)?;
        if self.owner()? != id {return Err(rejected("账户不匹配".into()));}
        let user=AccountId32::from(id);
        let head = self.verified(&offbank).map_err(unavailable)?;
        let state = self
            .account(head, &user)
            .map_err(unavailable)?
            .ok_or_else(|| unavailable("未开户"))?;
        let balance = self.ledger.balance(head, &user).map_err(unavailable)?;
        if (state.deposit_id, state.withdraw_id) != (balance.deposit, balance.withdrawal) {
            return Err(unavailable("序号不符"));
        }
        Ok(json!({"available":balance.available.to_string(),"frozen":balance.frozen.to_string()}))
    }
    fn query_account(&self, offbank: String, user: String) -> RpcResult<Option<(String,String)>> {
        let user=AccountId32::from(wallet_id(&user)?);
        let head = self.verified(&offbank).map_err(unavailable)?;
        Ok(self
            .account(head, &user)
            .map_err(unavailable)?
            .map(|a| (a.deposit_id.to_string(), a.withdraw_id.to_string())))
    }
    fn query_fee_rate(&self, offbank: String) -> RpcResult<FeeRateResp> {
        let head = self.verified(&offbank).map_err(unavailable)?;
        let rate = self
            .operator
            .value::<u32>(
                head,
                offbank::L2FeeRateBp::<runtime::Runtime>::hashed_key_for(&self.ledger.offbank),
            )
            .map_err(unavailable)?
            .unwrap_or_default();
        let limit = self
            .operator
            .value::<u32>(
                head,
                offbank::MaxL2FeeRateBp::<runtime::Runtime>::hashed_key().to_vec(),
            )
            .map_err(unavailable)?
            .unwrap_or(offbank::fee_config::L2_FEE_RATE_BP_MAX);
        Ok(FeeRateResp {
            rate_bp: rate.min(limit),
            min_fee_fen: genesis::core_const::OFFBANK_MIN_FEE.to_string(),
        })
    }
    fn challenge(&self, offbank: String, wallet: String, action:u16) -> RpcResult<Challenge> {
        if !matches!(action,33|35){return Err(invalid());}
        let wallet=AccountId32::from(wallet_id(&wallet)?);
        let head = self.verified(&offbank).map_err(unavailable)?;
        if self.account(head, &wallet).map_err(unavailable)?.is_none() {
            return Err(unavailable("未开户"));
        }
        let now = now_ms().map_err(unavailable)?;
        let token = self
            .ledger
            .challenge(head, &wallet, action, now)
            .map_err(unavailable)?;
        Ok(Challenge {
            challenge_id: hex::encode(token),
            valid_until_ms: now + 600000,
        })
    }
    fn prepare_withdraw(&self,offbank:String,amount:String)->RpcResult<Value>{
        let n=amount.parse::<u128>().map_err(|_|invalid())?;
        if n==0 || n.to_string()!=amount{return Err(invalid());}
        self.prepare(&offbank,Some(n))
    }
    fn prepare_close(&self,offbank:String)->RpcResult<Value>{
        self.prepare(&offbank,None)
    }
    fn pay(&self,payload:String,signature:String)->RpcResult<Value>{
        let p=qr_protocol::sign::mandate::OffbankPay::parse(&unhex(&payload,512)?).map_err(|_|invalid())?;
        let offbank=std::str::from_utf8(&p.offbank_cid).map_err(|_|invalid())?;
        let head=self.verified(offbank).map_err(unavailable)?;
        let proof = unhex(&signature,8192)?;
        self.wallet(head,p.payer_account_id,p.digest(),&proof)?;
        if !self.registered_payment(head,&self.ledger.offbank,p.registration_id)? {
            return Err(rejected("付款行登记已变化".into()));
        }
        let rate=self.query_fee_rate(offbank.into())?.rate_bp;
        if self.operator.head()!=head{return Err(unavailable("最终块变化"));}
        let target=if p.offbank_cid==p.recipient_offbank_cid {None} else {
            let target:offbank::InstitutionCidNumber=p.recipient_offbank_cid.clone().try_into().map_err(|_|invalid())?;
            // 缺少独立的客户端身份或方向指纹时，在预留前拒绝本次跨行付款。
            if !self.operator.tls.can_deliver() {
                return Err(rejected("跨行暂不可用".into()));
            }
            if self.operator.closing(head,&target).map_err(unavailable)?.is_some()
                || !self.operator.paired(head,&self.ledger.offbank,&target).map_err(unavailable)? {
                return Err(rejected("跨行暂不可用".into()));
            }
            self.operator.peer_key(head,&target).map_err(|_|rejected("跨行暂不可用".into()))?;
            let wallet=AccountId32::from(p.recipient_account_id);
            if self.operator.value::<offbank::Account>(head,
                offbank::Accounts::<runtime::Runtime>::hashed_key_for(&target,wallet)).map_err(unavailable)?.is_none() {
                return Err(rejected("收款钱包未在目标行开户".into()));
            }
            Some(target)
        };
        let result = self.ledger.transfer(head,&p,&proof,rate,now_ms().map_err(unavailable)?,target.clone());
        let charge = match (target, result) {
            (Some(target), Err(error)) if error == "原请求待核对" => {
                let (_, notice) = self.ledger.payment_notice(Some(&hex::encode(p.request_id)),now_ms().map_err(unavailable)?)
                    .map_err(|_| rejected("原请求待核对".into()))?
                    .ok_or_else(|| rejected("原请求待核对".into()))?;
                self.operator.deliver_payment(&self.ledger,&target,&notice)
                    .map_err(payment_relay_error)
            }
            (_, result) => result.map_err(rejected),
        }?;
        Ok(json!(charge))
    }
    fn authorize(&self, offbank: String, request: Signed, request_id: String) -> RpcResult<Value> {
        let bytes = unhex(&request.payload, 512)?;
        let a = Authorization::parse(&bytes).map_err(|_|invalid())?;
        let proof = unhex(&request.signature, 8192)?;
        let head = self.verified(&offbank).map_err(unavailable)?;
        self.wallet(head, a.payer_account_id, a.digest(), &proof)?;
        self.execute(&offbank, &a, &request_id, Some(&proof))?;
        self.receipt(offbank,Query::Authorization{authorization_id:hex::encode(a.authorization_id)})
    }
    fn charge(&self, offbank: String, id: String, request_id: String) -> RpcResult<Charge> {
        let a = self.stored(&offbank, &id)?;
        self.execute(&offbank, &a, &request_id, None)?
            .ok_or_else(|| unavailable("未记账"))
    }
    fn reauthorize(&self, offbank: String, request: Signed) -> RpcResult<bool> {
        ensure_offbank(&self.ledger.offbank,&offbank).map_err(unavailable)?;
        let raw = unhex(&request.payload,512)?;
        let now = now_ms().map_err(unavailable)?;
        let head = self.operator.head();
        self.operator.authorize(head).map_err(unavailable)?;
        let owner = self.owner()?;
        let proof = unhex(&request.signature,8192)?;
        let verify = |payer, deadline, registration, digest| -> RpcResult<()> {
            if payer != owner || deadline <= now || deadline > now.saturating_add(600000)
                || !self.registered_payment(head,&self.ledger.offbank,registration)? {
                return Err(invalid());
            }
            self.wallet(head,payer,digest,&proof)
        };
        if let Ok(pay) = qr_protocol::sign::mandate::OffbankPay::parse(&raw) {
            verify(pay.payer_account_id, pay.valid_until_ms, pay.registration_id, pay.digest())?;
            self.ledger.reauthorize(head,&pay,&proof).map_err(rejected)?;
        } else {
            let grant = Authorization::parse(&raw).map_err(|_|invalid())?;
            verify(grant.payer_account_id, grant.valid_until_ms, grant.registration_id, grant.digest())?;
            self.ledger.reauthorize_merchant(head,&grant,&proof).map_err(rejected)?;
        }
        Ok(true)
    }
    fn receipt(&self, offbank:String, query:Query)->RpcResult<Value>{
        let reader=self.reader.as_ref().ok_or_else(||rejected("未验权".into()))?;
        let head=self.verified_read(&offbank).map_err(unavailable)?;
        if matches!(reader,Reader::Wallet(_)){self.owner()?;}
        self.ledger.read(head,reader,query).map_err(rejected)
    }

}

#[cfg(test)]
#[path = "../tests/rpc.rs"]
mod tests;

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Challenge {
    challenge_id: String,
    valid_until_ms: u64,
}
#[derive(Deserialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct Signed {
    payload: String,
    signature: String,
}

pub(crate) fn now_ms() -> Result<u64, String> {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|_| "系统时间无效")?
        .as_millis()
        .try_into()
        .map_err(|_| "系统时间越界".into())
}
fn invalid()->ErrorObjectOwned { ErrorObjectOwned::owned(-32602,"参数无效",None::<()>) }
fn wallet_id(value:&str)->RpcResult<[u8;32]>{
    unhex(value,32)?.try_into().map_err(|_|invalid())
}
fn unhex(value: &str, max: usize) -> RpcResult<Vec<u8>> {
    let text = value.strip_prefix("0x").ok_or_else(invalid)?;
    if text.is_empty() || text.len() > max * 2 || text.bytes().any(|b|b.is_ascii_uppercase()) {
        return Err(invalid());
    }
    hex::decode(text).map_err(|_|invalid())
}
fn rejected(reason: String) -> ErrorObjectOwned {
    let code = match reason.as_str() {
        "余额不足"|"提现金额无效或可用额不足" => -32021,
        "首笔余额不足" => -32022,
        "参数无效"=>-32602,
        "付款请求号冲突"|"请求号冲突"=>-32028,
        "本行已有未决确认"=>-32029,
        "余额、授权或在途资金未结清"|"正在销户"=>-32030,
        "费用超过授权"=>-32033,
        "原请求待核对"|"原确认待核对"|"原授权待核对"=>-32035,
        "跨行暂不可用"=>-32036,
        "跨行未入账，款项已解冻"=>-32037,
        _ => -32020,
    };
    ErrorObjectOwned::owned(code, reason, None::<()>)
}

fn payment_relay_error(error: String) -> ErrorObjectOwned {
    if error == "跨行未入账，款项已解冻" {
        rejected(error)
    } else {
        rejected("原请求待核对".into())
    }
}

/// 收款方仅确认资金请求的来源和范围，拒绝额外字段。
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Confirmation {
    request: serde_json::Value,
    accepted: bool,
    valid_until_ms: u64,
}

fn verify_remote(
    merchant: &str, query: &serde_json::Value, tls: rustls::ClientConfig,
) -> Result<Confirmation, String> {
    let sources: std::collections::BTreeMap<String, String> = serde_json::from_str(
        &std::env::var("CITIZENCHAIN_OFFBANK_MERCHANTS").map_err(|_| "商户未登记")?,
    )
    .map_err(|_| "商户配置无效")?;
    let url = sources.get(merchant).ok_or("收款方未登记")?;
    if url.contains(['{','}']) {return Err("收款方入口必须固定".into());}
    std::thread::scope(|s| {
        s.spawn(move || remote(
            url, query, reqwest::blocking::Client::builder().tls_backend_preconfigured(tls),
        ))
            .join()
            .map_err(|_| "资金请求核验中断")?
    })
}

fn remote(
    endpoint: &str,
    query: &serde_json::Value,
    builder: reqwest::blocking::ClientBuilder,
) -> Result<Confirmation, String> {
    use std::io::Read;
    let url = reqwest::Url::parse(endpoint).map_err(|_| "商户入口无效")?;
    if url.scheme() != "https"
        || url.host_str().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err("商户必须使用预置 HTTPS 入口".into());
    }
    let client = builder
        .https_only(true)
        .redirect(reqwest::redirect::Policy::none())
        .timeout(std::time::Duration::from_secs(5))
        .no_proxy()
        .build()
        .map_err(|_| "商户连接初始化失败")?;
    let response = client
        .post(url)
        .json(query)
        .send()
        .map_err(|_| "商户核验不可用")?;
    if response.status() != reqwest::StatusCode::OK {
        return Err("商户未确认资金请求".into());
    }
    let mut bytes = Vec::new();
    response
        .take(16385)
        .read_to_end(&mut bytes)
        .map_err(|_| "资金请求回复不完整")?;
    if bytes.len() > 16384 {
        return Err("资金请求回复越界".into());
    }
    let result: Confirmation = serde_json::from_slice(&bytes).map_err(|_| "商户回复格式无效")?;
    let now = now_ms()?;
    if result.request != *query
        || !result.accepted
        || result.valid_until_ms <= now
        || result.valid_until_ms > now + 60000
    {
        return Err("商户资金请求校验失败".into());
    }
    Ok(result)
}

impl OffbankRpcImpl {
    fn stored(&self, offbank: &str, id: &str) -> RpcResult<Authorization> {
        self.verified(offbank).map_err(unavailable)?;
        if !valid_request(id){return Err(invalid());}
        self.ledger
            .terms(
                &hex::decode(id).map_err(|_|invalid())?
                    .try_into()
                    .map_err(|_| unavailable("授权号无效"))?,
            )
            .map_err(unavailable)
    }

    fn wallet(
        &self,
        head: Head,
        account: [u8; 32],
        digest: [u8; 32],
        proof: &[u8],
    ) -> RpcResult<()> {
        if !self
            .operator
            .client
            .runtime_api()
            .offbank_signature(head.hash, account.into(), digest, proof.to_vec())
            .map_err(unavailable)?
        {
            return Err(rejected("付款钱包签名无效".into()));
        }
        Ok(())
    }

    fn registered_payment(&self, head: Head, bank: &OffbankId, expected: [u8;32]) -> RpcResult<bool> {
        self.operator.value::<[u8;32]>(head,offbank::RegistrationId::<runtime::Runtime>::hashed_key_for(bank))
            .map(|value| value==Some(expected)).map_err(unavailable)
    }

    fn execute(
        &self,
        offbank: &str,
        a: &Authorization,
        request_id: &str,
        proof: Option<&[u8]>,
    ) -> RpcResult<Option<Charge>> {
        ensure_offbank(&a.offbank_cid, offbank).map_err(unavailable)?;
        if self.ledger.genesis.0 != a.genesis_hash || !valid_request(request_id)
        {
            return Err(invalid());
        }
        let remote = match self.reader.as_ref().filter(|reader| reader.permits(a)) {
            Some(Reader::Wallet(_)) if !a.recipient_offbank_cid.is_empty() => {
                self.owner()?;
                None
            }
            Some(Reader::Merchant(_)) => {
                let merchant = std::str::from_utf8(&a.recipient_subject.1).map_err(unavailable)?;
                let operation = if proof.is_some() { "authorize" } else { "charge" };
                let query = serde_json::json!({"operation":operation,"offbank":offbank,"merchant":merchant,
                    "authorizationId":hex::encode(a.authorization_id),"digest":hex::encode(a.digest()),
                    "requestId":request_id,"genesisHash":format!("0x{}",hex::encode(a.genesis_hash))});
                let tls = self.operator.tls.merchant().map_err(unavailable)?;
                Some(verify_remote(merchant,&query,tls).map_err(unavailable)?)
            }
            _ => return Err(rejected("付款会话与授权不匹配".into())),
        };
        let head = self.verified(offbank).map_err(unavailable)?;
        let wallet: AccountId32 = a.payer_account_id.into();
        let current = self
            .account(head, &wallet)
            .map_err(unavailable)?
            .ok_or_else(|| unavailable("未开户"))?;
        let local = self.ledger.balance(head, &wallet).map_err(unavailable)?;
        let api = self.operator.client.runtime_api();
        let valid_recipient = if a.recipient_offbank_cid.is_empty() {
            api.offbank_parties(head.hash,wallet.clone(),a.payer_cid.clone(),
                a.recipient_account_id.into(),subject(a).map_err(rejected)?).map_err(unavailable)?
        } else {
            let other: OffbankId = a.recipient_offbank_cid.clone().try_into().map_err(|_|invalid())?;
            if self.operator.closing(head,&other).map_err(unavailable)?.is_some()
                || !self.operator.paired(head,&self.ledger.offbank,&other).map_err(unavailable)? {
                return Err(rejected("跨行暂不可用".into()));
            }
            self.operator.peer_key(head,&other).map_err(unavailable)?;
            let recipient=AccountId32::new(a.recipient_account_id);
            let key=offbank::Accounts::<runtime::Runtime>::hashed_key_for(&other,&recipient);
            a.recipient_subject.0 == qr_protocol::sign::mandate::PERSON
                && api.offbank_person(head.hash,wallet.clone(),a.payer_cid.clone()).map_err(unavailable)?
                && api.offbank_person(head.hash,recipient,a.recipient_subject.1.clone()).map_err(unavailable)?
                && self.operator.value::<offbank::Account>(head,key).map_err(unavailable)?.is_some()
        };
        let (_,revoked) = api.offbank_mandate(head.hash,self.ledger.offbank.clone(),wallet,a.authorization_id)
            .map_err(unavailable)?;
        if (current.deposit_id,current.withdraw_id)!=(local.deposit,local.withdrawal)
            || !valid_recipient || revoked
            || !self.registered_payment(head,&self.ledger.offbank,a.registration_id)?
        {
            return Err(rejected("账户绑定、银行登记或授权无效".into()));
        }
        let rate = self.query_fee_rate(offbank.to_string())?.rate_bp;
        let now = now_ms().map_err(unavailable)?;
        if self.operator.head() != head || remote.is_some_and(|receipt| now >= receipt.valid_until_ms) {
            return Err(unavailable("重新核验资金请求"));
        }
        let result=self.ledger.apply(head,a,proof,request_id,rate,now);
        let awaiting_credit = match &result {
            Ok(None) => a.immediate || proof.is_none(),
            Err(error) => error=="原请求待核对",
            _ => false,
        };
        if !a.recipient_offbank_cid.is_empty() && awaiting_credit {
            let (bank,notice)=self.ledger.payment_notice(Some(request_id),now)
                .map_err(|_|rejected("原请求待核对".into()))?
                .ok_or_else(||rejected("原请求待核对".into()))?;
            return self.operator.deliver_payment(&self.ledger,&bank,&notice)
                .map(Some).map_err(payment_relay_error);
        }
        result.map_err(rejected)
    }
}

/// 只存挑战和凭据的进程内状态，重启后必须重新验身。
#[derive(Default)]
pub(crate) struct Sessions {
    pending:std::collections::HashMap<String,Login>,
    active:std::collections::HashMap<[u8;32],Access>,
    prepared:std::collections::HashMap<([u8;32],[u8;65]),PreparedLogin>,
    used:std::collections::HashMap<[u8;32],u64>,
}
#[derive(Clone)]
struct Login {
    wallet:[u8;32], system:String, expires:u64, flow:[u8;32], device:[u8;65],
}
struct PreparedLogin { id:String, login:Login, signature:[u8;32], end:Option<u64> }
#[derive(Clone)]
struct Access { wallet:[u8;32], expires:u64, end:u64, device:[u8;65] }
fn secret()->String { hex::encode(rand::random::<[u8;32]>()) }
fn key(value:&str)->[u8;32]{sp_io::hashing::blake2_256(value.as_bytes())}
fn device_key(value:&str)->Option<[u8;65]>{
    if value.len()!=130 || value.bytes().any(|b|b.is_ascii_uppercase()) {return None;}
    let device:[u8;65]=hex::decode(value).ok()?.try_into().ok()?;
    (device[0]==4).then_some(device)
}


impl Sessions {
    fn purge(&mut self,now:u64) {
        self.pending.retain(|_,v|v.expires>now);
        self.active.retain(|_,v|v.expires>now && v.end>now);
        self.used.retain(|_,end|*end>now);
        self.prepared.retain(|_,v|v.login.expires>now);
    }
    pub(crate) fn revoke(&mut self,id:&AccountId32){
        let bytes:&[u8]=id.as_ref();
        self.pending.retain(|_,v|v.wallet!=bytes);
        self.active.retain(|_,v|v.wallet!=bytes);
        self.prepared.retain(|_,v|v.login.wallet!=bytes);
    }
    fn start(&mut self,system:String,wallet:[u8;32],now:u64,device:[u8;65])->Result<(String,String,u64,String),String>{
        self.purge(now);
        if self.pending.len()+self.prepared.len()>=4096 || qr_protocol::sign::offbank_login_parts(&system).is_none(){return Err("登录对象不可用".into());}
        let expires=(now+600000)/1000*1000;
        let (nonce,flow)=(secret(),secret());
        let binding=format!("offbank/device/v1\n{}\n{nonce}",hex::encode(device));
        let id=hex::encode(sp_io::hashing::sha2_256(binding.as_bytes()));
        self.pending.insert(id.clone(),Login{wallet,system,expires,flow:key(&flow),device});
        Ok((id,flow,expires,nonce))
    }
    fn issue(&mut self,wallet:[u8;32],now:u64,end:u64,device:[u8;65])->Value{
        let expires=(now+900000).min(end);
        let token=secret();
        self.active.insert(key(&token),Access{wallet,expires,end,device});
        json!({"token":token,"expiresAtMs":expires})
    }
    /// 先核验钱包回签和持钥证明，只暂存短期授权。此处不签发资金令牌。
    fn stage(&mut self,id:&str,flow:&str,wallet:[u8;32],expires:u64,proof:&[u8],now:u64,
        body:&[u8;32],device_proof:&str)->Option<()> {
        use sp_core::{sr25519,Pair};
        self.purge(now);
        let pending=self.pending.get(id).cloned();
        let existing=if pending.is_none() {
            self.prepared.values().find(|item|item.id==id)
        } else {None};
        let row=pending.as_ref().or_else(||existing.map(|item|&item.login))?.clone();
        if row.flow!=key(flow) || row.wallet!=wallet || row.expires!=expires {return None;}
        let digest=crate::relay::digest(proof);
        if existing.is_some_and(|item|item.signature!=digest) {return None;}
        let device=row.device;
        self.use_device(&device,id,"/session",body,device_proof,now)?;
        if pending.is_none() {return Some(());}
        let raw=qr_protocol::sign::offbank_login_message(id,&row.system,expires,&format!("0x{}",hex::encode(wallet)))?;
        let valid=if proof.len()==64 {
            sr25519::Pair::verify(&sr25519::Signature::from_raw(proof.try_into().ok()?),&raw,&sr25519::Public::from_raw(wallet))
        } else {
            let (pk,sig)=runtime::mldsa::decode_pq_signature(proof).ok()?;
            runtime::mldsa::verify_account_signature(&wallet,&pk,&raw,&sig)
        };
        if !valid{return None;}
        self.pending.remove(id)?;
        self.prepared.insert((wallet,device),PreparedLogin{id:id.into(),login:row,signature:digest,end:None});
        Some(())
    }

    /// 调用方必须先在最终块及账本核对开户。进程重启后的 App 以原设备密钥恢复。
    fn resume(&mut self,wallet:[u8;32],device:[u8;65],registration:[u8;32],now:u64,
        body:&[u8;32],proof:&str)->Option<Value> {
        self.purge(now);
        let item=self.prepared.get(&(wallet,device))?;
        let end=item.end.unwrap_or(now+86400000);
        let credential=format!("offbank/resume/v1/0x{}/{}",hex::encode(wallet),hex::encode(registration));
        self.use_device(&device,&credential,"/session",body,proof,now)?;
        self.active.retain(|_,access|access.wallet!=wallet || access.device!=device);
        if self.active.len()>=16384 {return None;}
        self.prepared.get_mut(&(wallet,device))?.end=Some(end);
        Some(self.issue(wallet,now,end,device))
    }

    // 设备证明绑定本次请求内容，旧证明即使在时钟窗口内也不能再次使用。
    fn use_device(&mut self,device:&[u8;65],credential:&str,path:&str,body:&[u8;32],proof:&str,now:u64)->Option<()> {
        use ring::signature::{ECDSA_P256_SHA256_ASN1,UnparsedPublicKey};
        let mut fields=proof.split('.');
        let stamp=fields.next()?;
        let nonce=fields.next()?;
        let signature=fields.next()?;
        let time=stamp.parse::<u64>().ok()?;
        if fields.next().is_some() || time.abs_diff(now)>30000 || nonce.len()!=32 ||
            !nonce.bytes().all(|b| b.is_ascii_digit() || matches!(b,b'a'..=b'f')) {
            return None;
        }
        let replay=key(&format!("{}:{nonce}",hex::encode(device)));
        if self.used.len()>=32768 || self.used.contains_key(&replay) {return None;}
        let msg=format!("offbank/request/v1\n{credential}\n{path}\n{}\n{stamp}\n{nonce}",hex::encode(body));
        if signature.len()>160 || signature.bytes().any(|b|b.is_ascii_uppercase()){return None;}
        UnparsedPublicKey::new(&ECDSA_P256_SHA256_ASN1,device)
            .verify(msg.as_bytes(),&hex::decode(signature).ok()?).ok()?;
        self.used.insert(replay,time.saturating_add(30001));
        Some(())
    }

    fn rotate(&mut self,token:&str,now:u64)->Option<Value>{
        self.purge(now);
        let old=self.active.remove(&key(token))?;
        Some(self.issue(old.wallet,now,old.end,old.device))
    }
}

impl OffbankRpcImpl {
    pub fn registration_id(&self)->[u8;32]{self.operator.registration}

    /// 返回最终块登记的银行来源。调用方须逐次匹配实际 HTTPS 主机及端口。
    pub fn origin(&self)->Result<String,String>{
        let at=self.operator.head();
        self.operator.authorize(at)?;
        let node=self.operator.value::<offbank::OffbankNodeInfo<AccountId32,u32>>(at,
            offbank::OffbankNodes::<runtime::Runtime>::hashed_key_for(&self.ledger.offbank))?.ok_or("银行未登记")?;
        Ok(format!("{}:{}",std::str::from_utf8(&node.rpc_domain).map_err(|_|"域名无效")?,node.rpc_port))
    }
    fn local_offbank(&self)->Result<&str,String>{std::str::from_utf8(&self.ledger.offbank).map_err(|_|"银行无效".into())}
    fn live(&self,wallet:[u8;32])->Result<Head,String>{
        let head=self.verified_read(self.local_offbank()?)?;
        let id=wallet.into();
        if self.account(head,&id)?.is_none(){return Err("未开户".into());}
        self.ledger.balance(head,&id)?;
        Ok(head)
    }
    /// 由 HTTPS 适配层组装动作 1 的 QR_V1，私有流程凭据只通过 Secure Cookie 传递。
    pub fn begin_login(&self,offbank:&str,wallet:&str,device:&str)->Result<(String,String,String,u64,String),String>{
        ensure_offbank(&self.ledger.offbank,offbank)?;
        let wallet=wallet_id(wallet).map_err(|_|"账户无效")?;
        let device=device_key(device).ok_or("设备公钥无效")?;
        // 开户前可准备挑战，只有最终块确认开户后才可兑换会话。
        self.verified_read(offbank)?;
        let system=format!("offbank/0x{}/{}",hex::encode(self.ledger.genesis),offbank);
        let (login,flow,expires,nonce)=self.sessions.lock().map_err(|_|"会话不可用")?
            .start(system.clone(),wallet,now_ms()?,device)?;
        Ok((login,flow,system,expires,nonce))
    }

    pub fn stage_login(&self,id:&str,flow:&str,wallet:&str,expiry:u64,signature:&str,
        body:&[u8;32],device_proof:&str)->Option<()>{
        let wallet=wallet_id(wallet).ok()?;
        let proof=unhex(signature,8192).ok()?;
        self.verified_read(self.local_offbank().ok()?).ok()?;
        self.sessions.lock().ok()?.stage(id,flow,wallet,expiry,&proof,now_ms().ok()?,body,device_proof)
    }

    pub fn resume_login(&self,wallet:&str,device:&str,body:&[u8;32],proof:&str)->Option<Value>{
        let wallet=wallet_id(wallet).ok()?;
        let device=device_key(device)?;
        self.live(wallet).ok()?;
        self.sessions.lock().ok()?.resume(wallet,device,self.registration_id(),now_ms().ok()?,body,proof)
    }

    /// 请求参数只承载业务数据，调用者身份来自已验证的会话与设备签名。
    pub fn with_token(&self,token:&str,path:&str,body:&[u8;32],proof:&str)->Option<Self>{
        let mut state=self.sessions.lock().ok()?;
        let now=now_ms().ok()?;
        state.purge(now);
        let access=state.active.get(&key(token))?.clone();
        state.use_device(&access.device,token,path,body,proof,now)?;
        self.live(access.wallet).ok()?;
        let mut rpc=self.clone();
        rpc.reader=Some(Reader::Wallet(access.wallet));
        rpc.access_key=Some(key(token));
        Some(rpc)
    }

    pub fn refresh(&self,token:&str,path:&str,body:&[u8;32],proof:&str)->Option<Value>{
        self.with_token(token,path,body,proof)?;
        self.sessions.lock().ok()?.rotate(token,now_ms().ok()?)
    }

    pub fn logout(&self,token:&str,path:&str,body:&[u8;32],proof:&str)->Option<()>{
        self.with_token(token,path,body,proof)?;
        self.sessions.lock().ok()?.active.remove(&key(token))?;
        Some(())
    }
    /// 仅由已验证的双向 TLS 对端证书选择预登记主体。
    pub fn with_certificate(&self,cert:&[u8])->Option<Self>{
        let fingerprint=hex::encode(sp_io::hashing::sha2_256(cert));
        let registry:std::collections::BTreeMap<String,String>=serde_json::from_str(
            &std::env::var("CITIZENCHAIN_OFFBANK_CLIENTS").ok()?).ok()?;
        let cid=registry.get(&format!("0x{}/{}",hex::encode(self.ledger.genesis),fingerprint))?;
        let mut rpc=self.clone();
        rpc.reader=Some(Reader::Merchant(cid.as_bytes().to_vec()));
        Some(rpc)
    }
}

use crate::ledger::{Delivery,offbank_text};
use onapp_offbank::operations::settlement::wire;
use offbank::{ClosingAgreement, ClosingSignature, InstitutionCidNumber as OffbankId};
use sp_core::H256;

#[derive(Serialize,Deserialize)]
#[serde(rename_all="camelCase",deny_unknown_fields)]
struct Lookup {
    genesis_hash:String,payer_offbank:String,recipient_offbank:String,batch_seq:String,batch_hash:String,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct BatchRelease {
    payer_offbank: String,
    seq: String,
    batch_hash: H256,
    transaction: H256,
    height: u32,
    block_hash: H256,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    original: Option<String>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ClosingRequest {
    payer_offbank: String,
    agreement: String,
    signature: String,
    delivery: Option<Delivery>,
}

/// 同一登记的两个方向独立绑定，拒绝缺项、旧单值和复用证书。
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PeerPins {
    server: String,
    client: String,
}

fn peer_pins(registry: &str, name: &str) -> Result<PeerPins, String> {
    let mut peers: std::collections::BTreeMap<String, PeerPins> =
        serde_json::from_str(registry).map_err(|_| "银行证书登记表无效")?;
    peers.remove(name).filter(|pins| valid_request(&pins.server) &&
        valid_request(&pins.client) && pins.server != pins.client)
        .ok_or_else(|| "缺少有效的银行双向证书绑定".into())
}

impl Operator {
    pub(crate) fn closing(&self, at: Head, bank: &OffbankId) -> Result<Option<u32>, String> {
        self.client.runtime_api().offbank_closing(at.hash, bank.clone())
            .map_err(|_|"清算行停办状态核验失败".into())
    }

    pub(crate) fn paired(&self, at: Head, bank: &OffbankId, peer: &OffbankId) -> Result<bool, String> {
        let key = offbank::ClearingPeers::<runtime::Runtime>::hashed_key_for(bank, peer);
        Ok(self.value::<()>(at, key)?.is_some())
    }

    pub(crate) fn next_unpaired(&self, at: Head) -> Result<Option<OffbankId>, String> {
        let Ok(raw) = std::env::var("CITIZENCHAIN_OFFBANK_PEERS") else { return Ok(None) };
        let pins: std::collections::BTreeMap<String, PeerPins> =
            serde_json::from_str(&raw).map_err(|_| "银行证书登记表无效")?;
        let genesis = wire(self.client.info().genesis_hash);
        let best = Head { hash: self.client.info().best_hash, height: self.client.info().best_number };
        for name in pins.keys() {
            let mut key = name.split('/');
            if key.next() != Some(genesis.as_str()) { continue; }
            let Some(cid) = key.next().and_then(|cid| OffbankId::try_from(cid.as_bytes().to_vec()).ok()) else { continue };
            if cid <= self.offbank || self.paired(best, &self.offbank, &cid)? { continue; }
            if self.peer_key(at, &cid).is_ok() && self.closing(at, &cid)?.is_none() {
                return Ok(Some(cid));
            }
        }
        Ok(None)
    }

    fn closing_agreement(&self, at: Head, bank: &OffbankId, peer: &OffbankId,
        batch_hash: Option<H256>,
    ) -> Result<ClosingAgreement, String> {
        let registration = |cid: &OffbankId| self.value::<[u8;32]>(
            at, offbank::RegistrationId::<runtime::Runtime>::hashed_key_for(cid),
        )?.ok_or_else(||"清算行登记不存在".to_owned());
        let sequence = |cid: &OffbankId| self.value::<u64>(
            at, offbank::LastOffbankBatchSeq::<runtime::Runtime>::hashed_key_for(cid),
        ).map(Option::unwrap_or_default);
        let cutoff = self.closing(at, bank)?.into_iter().chain(self.closing(at, peer)?).min().unwrap_or(0);
        Ok(ClosingAgreement {
            bank: bank.clone(), peer: peer.clone(), bank_registration: registration(bank)?,
            peer_registration: registration(peer)?, bank_seq: sequence(bank)?, peer_seq: sequence(peer)?,
            cutoff, batch_hash,
        })
    }

    fn sign_closing(&self, agreement: &ClosingAgreement) -> Result<ClosingSignature, String> {
        let digest = agreement.digest(self.client.info().genesis_hash);
        Ok(ClosingSignature {
            role: self.role.clone(), signer: self.signer.clone(),
            signature: crate::keystore::SigningKey::sign_batch(&self.key, &digest)?
                .try_into().map_err(|_|"联署证明过长")?,
        })
    }

    pub(crate) fn agree_closing(&self, at: Head, target: &OffbankId, delivery: Option<Delivery>)
        -> Result<runtime::RuntimeCall, String> {
        let hash = delivery.as_ref().map(|d|d.batch_hash.parse::<H256>()).transpose()
            .map_err(|_|"原批次摘要无效")?;
        let agreement = self.closing_agreement(at, &self.offbank, target, hash)?;
        let bank = self.sign_closing(&agreement)?;
        let request = ClosingRequest {
            payer_offbank: offbank_text(&self.offbank)?,
            agreement: wire(agreement.encode()), signature: wire(bank.encode()), delivery,
        };
        let response = self.exchange(target, "/offbank/closing", json!(request))?;
        let raw = response.as_str().ok_or("缺少对端结清联署")?;
        let peer = ClosingSignature::decode_all(&mut unhex(raw, 5500)
            .map_err(|_|"联署编码无效")?.as_slice()).map_err(|_|"联署编码无效")?;
        self.verify_closing_operator(at, target, &agreement, &peer)?;
        Ok(runtime::RuntimeCall::Offbank(offbank::Call::confirm_closing { agreement, bank, peer }))
    }

    fn verify_closing_operator(&self, at: Head, bank: &OffbankId, agreement: &ClosingAgreement,
        signature: &ClosingSignature,
    ) -> Result<(), String> {
        let node = self.peer(at, bank)?;
        let api = self.client.runtime_api();
        let position = api.offbank_operator(at.hash, bank.clone(), node.peer_id,
            signature.role.clone(), signature.signer.clone()).map_err(|_|"联署岗位核验失败")?;
        let digest = agreement.digest(self.client.info().genesis_hash);
        if position.is_none() || !api.offbank_signature(at.hash, signature.signer.clone(),
            digest, signature.signature.to_vec()).map_err(|_|"联署签名核验失败")? {
            return Err("对端联署人无权或签名无效".into());
        }
        Ok(())
    }
    // 只取链上登记来源，不接受请求方提供 URL。双向证书绑定已核验的 PeerId。
    fn peer(&self,at:Head,cid:&OffbankId)->Result<offbank::OffbankNodeInfo<AccountId32,u32>,String>{
        let node=self.value::<offbank::OffbankNodeInfo<AccountId32,u32>>(at,
            offbank::OffbankNodes::<runtime::Runtime>::hashed_key_for(cid))?.ok_or("未登记目标行")?;
        let reverse=self.value::<OffbankId>(at,offbank::NodePeerToInstitution::<runtime::Runtime>::hashed_key_for(&node.peer_id))?;
        if reverse.as_ref()!=Some(cid) || cid==&self.offbank || node.peer_id.is_empty() || node.rpc_domain.is_empty()
            || !node.rpc_domain.iter().all(|v|v.is_ascii_lowercase()||v.is_ascii_digit()||matches!(*v,b'.'|b'-')){
            return Err("清算行节点登记不符".into());
        }
        Ok(node)
    }
    fn peer_key(&self,at:Head,other:&OffbankId)->Result<(String,PeerPins),String>{
        let node=self.peer(at,other)?;
        let url=format!("https://{}:{}",std::str::from_utf8(&node.rpc_domain).map_err(|_|"域名错误")?,node.rpc_port);
        let peers = std::env::var("CITIZENCHAIN_OFFBANK_PEERS").map_err(|_| "未登记银行证书")?;
        let name=format!("{}/{}/{}",wire(self.client.info().genesis_hash),offbank_text(other)?,
            std::str::from_utf8(&node.peer_id).map_err(|_|"节点编号错误")?);
        Ok((url, peer_pins(&peers, &name)?))
    }
    fn exchange(&self,other:&OffbankId,path:&str,request:Value)->Result<Value,String>{
        let head=self.head();
        let (origin,pins)=self.peer_key(head,other)?;
        let node=self.peer(head,other)?;
        std::thread::scope(|s|s.spawn(move||{
            if crate::relay::is_default(std::str::from_utf8(&node.rpc_domain).map_err(|_|"银行域名无效")?,node.rpc_port) {
                let remote=crate::health::Identity::new(self.client.info().genesis_hash.0,
                    std::str::from_utf8(other).map_err(|_|"银行 CID 无效")?,
                    std::str::from_utf8(&node.peer_id).map_err(|_|"银行节点无效")?)?;
                let epoch=self.value::<[u8;32]>(head,offbank::RegistrationId::<runtime::Runtime>::hashed_key_for(other))?
                    .ok_or("对端清算行未登记")?;
                let (pipe,leaf)=crate::relay::connect(&remote,Some(epoch))?;
                let transport=self.tls.interbank_relay(leaf.clone())?;
                let mut tls=crate::relay::tls_connect(pipe,leaf,Some(transport))?;
                return crate::relay::post(&mut tls,crate::relay::HOST,path,&request);
            }
            let transport = self.tls.interbank(&pins.server)?;
            let client=reqwest::blocking::Client::builder().tls_backend_preconfigured(transport)
                .tls_info(true).https_only(true).no_proxy().redirect(reqwest::redirect::Policy::none())
                .timeout(std::time::Duration::from_secs(12)).build().map_err(|_|"银行客户端不可用")?;
            post_batch(&client,&format!("{origin}{path}"),&pins.server,&request)
        }).join().map_err(|_|"银行交付线程中断")?)
    }
    pub(crate) fn deliver(&self,target:&OffbankId,d:&Delivery)->Result<(),String>{
        let result=self.exchange(target,"/offbank/batch",json!(d))?;
        if result["batchSeq"]!=d.batch_seq || result["batchHash"]!=d.batch_hash ||
           !matches!(result["state"].as_str(),Some("staged"|"credited")){
            return Err("目标行未确认原批次".into());
        }
        Ok(())
    }

    pub(crate) fn release_failed(&self, target: &OffbankId, batch: &crate::ledger::FailedBatch, pinned: bool) -> Result<(), String> {
        use base64::{engine::general_purpose::STANDARD, Engine};
        let request = BatchRelease {
            payer_offbank: offbank_text(&self.offbank)?,
            seq: batch.seq.to_string(),
            batch_hash: batch.hash,
            transaction: batch.transaction,
            height: batch.block.height,
            block_hash: batch.block.hash,
            original: if pinned {
                Some(STANDARD.encode(batch.original.as_deref().ok_or("缺少已固定的原交易")?))
            } else {
                None
            },
        };
        let result = self.exchange(target, "/offbank/batch/release", json!(request))?;
        if result != json!({"released":batch.hash}) { return Err("收款行未确认解除批次绑定".into()); }
        Ok(())
    }

    pub(crate) fn deliver_payment(&self, ledger: &OffbankLedger, target: &OffbankId, notice: &PaymentNotice) -> Result<Charge,String> {
        let (pay,_) = notice.payment()?;
        if pay.recipient_offbank_cid != target.as_slice() {
            return Err("跨行付款目标不符".into());
        }
        let result = self.exchange(target,"/offbank/payment",json!(notice))?;
        if result["noticeHash"] != wire(notice.hash()) {
            return Err("收款行回执与原付款不符".into());
        }
        if result["state"] == "refused" {
            ledger.release_payment(notice, &pay)?;
            return Err("跨行未入账，款项已解冻".into());
        }
        if result["state"] != "received" {
            return Err("收款行未确认原付款入账".into());
        }
        ledger.acknowledge_payment(notice,&pay,now_ms()?)
    }
    pub(crate) fn recover(&self,ledger:&OffbankLedger,from:&OffbankId,seq:u64,hash:H256)->Result<Delivery,String>{
        let query=Lookup{genesis_hash:wire(ledger.genesis),payer_offbank:offbank_text(from)?,
            recipient_offbank:offbank_text(&ledger.offbank)?,batch_seq:seq.to_string(),batch_hash:wire(hash)};
        serde_json::from_value(self.exchange(from,"/offbank/batch/lookup",json!(query))?).map_err(|_|"缺少原交付清单".into())
    }
}

fn post_batch(client:&reqwest::blocking::Client,url:&str,pin:&str,request:&Value)->Result<Value,String>{
    use std::io::Read;
    let response=client.post(url).json(request).send().map_err(|_|"银行交付不可用")?;
    let cert=response.extensions().get::<reqwest::tls::TlsInfo>().and_then(|v|v.peer_certificate()).ok_or("缺少银行证书")?;
    if !response.status().is_success() || hex::encode(sp_io::hashing::sha2_256(cert))!=pin {
        return Err("银行身份或交付响应不符".into());
    }
    let mut raw=Vec::new();
    response.take(65537).read_to_end(&mut raw).map_err(|_|"交付回复中断")?;
    if raw.len()>65536{return Err("交付回复越界".into());}
    serde_json::from_slice(&raw).map_err(|_|"银行交付回复无效".into())
}

impl OffbankRpcImpl {
    /// 银行间专用 HTTPS，禁止使用钱包会话或商户凭据代办。
    pub fn interbank(&self,cert:&[u8],path:&str,request:Value)->Result<Value,String>{
        let head=self.operator.head();
        self.operator.authorize(head)?;
        let lookup=path=="/offbank/batch/lookup";
        let field=if lookup{"recipientOffbank"}else{"payerOffbank"};
        let peer:OffbankId=request[field].as_str().ok_or("缺少对端银行")?.as_bytes().to_vec().try_into().map_err(|_|"银行越界")?;
        let (_,pins)=self.operator.peer_key(head,&peer)?;
        if hex::encode(sp_io::hashing::sha2_256(cert))!=pins.client{return Err("银行证书不符".into());}
        if lookup {
            let q:Lookup=serde_json::from_value(request).map_err(|_|"查单字段错误")?;
            let seq=q.batch_seq.parse::<u64>().map_err(|_|"序号无效")?;
            let hash=q.batch_hash.parse::<H256>().map_err(|_|"摘要错误")?;
            if seq.to_string()!=q.batch_seq || wire(hash)!=q.batch_hash || q.genesis_hash!=wire(self.ledger.genesis)
                || q.payer_offbank!=self.local_offbank()? {return Err("查单范围错误".into());}
            return Ok(json!(self.ledger.lookup_delivery(seq,hash,&q.recipient_offbank)?));
        }
        if path == "/offbank/closing" {
            let input: ClosingRequest = serde_json::from_value(request).map_err(|_|"联署字段无效")?;
            let agreement = ClosingAgreement::decode_all(&mut unhex(&input.agreement,512)
                .map_err(|_|"联署原文无效")?.as_slice()).map_err(|_|"联署原文无效")?;
            if agreement != self.operator.closing_agreement(
                head, &peer, &self.ledger.offbank, agreement.batch_hash,
            )? {
                return Err("联署登记、停办区块或结算序号已变化".into());
            }
            let signature = ClosingSignature::decode_all(&mut unhex(&input.signature,5500)
                .map_err(|_|"联署编码无效")?.as_slice()).map_err(|_|"联署编码无效")?;
            self.operator.verify_closing_operator(head, &peer, &agreement, &signature)?;
            if let Some(hash) = agreement.batch_hash {
                let delivery = input.delivery.ok_or("缺少停办前的交付明细")?;
                let verified = delivery.verify(self.ledger.genesis, &self.ledger.offbank)?;
                if verified.payer != peer || verified.hash != hash
                    || agreement.bank_seq.checked_add(1) != Some(verified.seq) {
                    return Err("停办结算与原批次不符".into());
                }
                self.ledger.permits_closing_batch(head, &delivery, agreement.cutoff)?;
            } else if input.delivery.is_some()
                || (agreement.cutoff != 0 && self.ledger.open_peer(head, Some(&peer))?.is_some()) {
                return Err("双方仍有在途款".into());
            }
            return Ok(json!(wire(self.operator.sign_closing(&agreement)?.encode())));
        }
        if path == "/offbank/batch/release" {
            use base64::{engine::general_purpose::STANDARD, Engine};
            use sc_client_api::BlockBackend;
            let released: BatchRelease = serde_json::from_value(request).map_err(|_|"批次解除字段错误")?;
            let seq = released.seq.parse::<u64>().map_err(|_|"批次序号无效")?;
            if released.seq != seq.to_string() || released.height > head.height
                || self.operator.client.hash(released.height).map_err(|_|"无法核对批次失败区块")? != Some(released.block_hash)
            {
                return Err("批次解除依据尚未最终确认".into());
            }
            let body = self.operator.client.block_body(released.block_hash)
                .map_err(|_|"无法读取批次失败区块")?.ok_or("缺少失败批次区块体")?;
            let finalized = body.iter().map(Encode::encode)
                .find(|raw| H256::from(sp_io::hashing::blake2_256(raw)) == released.transaction);
            let raw = match &finalized {
                Some(raw) => raw.clone(),
                None => {
                    let original = released.original.as_deref().ok_or("缺少失效原交易")?;
                    if original.len() > crate::submitter::RELEASE_TRANSACTION_BYTES / 3 * 4 {
                        return Err("失效原交易超过证明长度".into());
                    }
                    STANDARD.decode(original).map_err(|_| "失效原交易格式无效")?
                }
            };
            if H256::from(sp_io::hashing::blake2_256(&raw)) != released.transaction {
                return Err("原批次交易哈希不符".into());
            }
            let batch = crate::pending_settlement(&raw)?;
            if batch.offbank != peer || batch.seq != seq || batch.hash != released.batch_hash {
                return Err("失败交易与原交付不符".into());
            }
            let at = Head { hash: released.block_hash, height: released.height };
            let staged = self.ledger.staged(&peer, seq, released.batch_hash)?;
            if staged.as_ref().and_then(|delivery| delivery.original.as_ref())
                .is_some_and(|original| original.hash != released.transaction)
            {
                return Err("解除依据与收款行固定的原交易不符".into());
            }
            if finalized.is_some() {
                let records = self.operator.value::<Vec<crate::Record>>(at,
                    frame_support::storage::storage_prefix(b"System", b"Events").to_vec(),
                )?.ok_or("缺少批次失败事件")?;
                if !crate::check_pending(released.transaction, &body, &records, &crate::Executions::new())? {
                    return Err("原批次未最终失败".into());
                }
            } else if let Some(delivery) = &staged {
                let verified = delivery.verify(self.ledger.genesis, &self.ledger.offbank)?;
                let original = delivery.original.as_ref().ok_or("收款行未固定原批次交易")?;
                if original.hash != released.transaction || batch.signer != verified.signer
                    || !crate::stale_settlement(&self.operator, at, &batch, original.registration)?
                    || !crate::stale_settlement(&self.operator, head, &batch, original.registration)?
                {
                    return Err("原批次仍可执行或已完成结算".into());
                }
            }
            self.ledger.release_stage(head, &peer, seq, released.batch_hash, released.transaction,
                (finalized.is_some() || staged.is_some()).then_some(at))?;
            return Ok(json!({"released":released.batch_hash}));
        }
        if path=="/offbank/payment" {
            let notice:PaymentNotice=serde_json::from_value(request).map_err(|_|"跨行通知字段错误")?;
            let (pay,digest)=notice.payment()?;
            if pay.genesis_hash!=self.ledger.genesis.0 || pay.offbank_cid!=peer.as_slice()
                || pay.recipient_offbank_cid!=self.ledger.offbank.as_slice() {
                return Err("跨行通知归属错误".into());
            }
            let receipt=||json!({"noticeHash":wire(notice.hash()),"state":"received"});
            if self.ledger.payment_received(&peer,&pay,&notice)? {return Ok(receipt());}
            let refuse = || -> Result<Value,String> {
                let refused = self.ledger.refuse_payment(&peer, &pay, &notice)?;
                Ok(if refused { json!({"noticeHash":wire(notice.hash()),"state":"refused"}) } else { receipt() })
            };
            let signature=unhex(&notice.signature,8192).map_err(|_|"付款钱包签名编码错误")?;
            if notice.signature!=wire(&signature) {return Err("付款签名编码不规范".into());}
            self.wallet(head,pay.payer_account_id,digest,&signature).map_err(|_|"付款钱包签名无效")?;
            if !self.registered_payment(head,&peer,pay.registration_id).map_err(|_|"付款行登记核验失败")? {
                return Err("付款行登记已变化".into());
            }
            let now = now_ms()?;
            if now >= pay.expires_at_ms || self.operator.closing(head, &peer)?.is_some()
                || self.operator.closing(head, &self.ledger.offbank)?.is_some()
            {
                return refuse();
            }
            self.verified(self.local_offbank()?).map_err(|_|"收款行账本尚未同步")?;
            if !self.operator.paired(head, &peer, &self.ledger.offbank)? {
                return Err("尚未完成双方清算登记".into());
            }
            let settled = if notice.mandate {
                let raw=unhex(&notice.payload,512).map_err(|_|"跨行授权编码错误")?;
                let a=Authorization::parse(&raw).map_err(|_|"跨行授权原文错误")?;
                let api=self.operator.client.runtime_api();
                let (used,revoked)=api.offbank_mandate(head.hash,peer.clone(),AccountId32::new(pay.payer_account_id),a.authorization_id)
                    .map_err(|_|"授权状态核验失败")?;
                if revoked { return refuse(); }
                if a.recipient_subject.0 != qr_protocol::sign::mandate::PERSON ||
                    !api.offbank_person(head.hash,AccountId32::new(pay.payer_account_id),a.payer_cid)
                        .map_err(|_|"付款人资格核验失败")? ||
                    !api.offbank_person(head.hash,AccountId32::new(pay.recipient_account_id),a.recipient_subject.1)
                        .map_err(|_|"收款人资格核验失败")?
                {
                    return Err("收款人或授权无效".into());
                }
                used
            } else { 0 };
            let source=offbank::Accounts::<runtime::Runtime>::hashed_key_for(&peer,AccountId32::new(pay.payer_account_id));
            if self.operator.value::<offbank::Account>(head,source)?.is_none()
                || self.account(head,&AccountId32::new(pay.recipient_account_id))?.is_none() {
                return refuse();
            }
            self.ledger.accept_payment(head,&peer,&pay,&notice,now,settled)?;
            return Ok(receipt());
        }
        if path!="/offbank/batch"{return Err("路径无效".into());}
        let d:Delivery=serde_json::from_value(request).map_err(|_|"交付字段错误")?;
        let v=d.verify(self.ledger.genesis,&self.ledger.offbank)?;
        let node=self.operator.peer(head,&v.payer)?;
        if let Some(original) = &d.original {
            let registration = self.operator.value::<[u8;32]>(head,
                offbank::RegistrationId::<runtime::Runtime>::hashed_key_for(&v.payer))?;
            if original.hash == H256::zero() || registration.map(H256::from) != Some(original.registration) {
                return Err("原批次与付款行登记不符".into());
            }
        }
        let main=self.operator.client.runtime_api().offbank_operator(head.hash,v.payer.clone(),node.peer_id,v.role.clone(),v.signer.clone())
            .map_err(|_|"岗位核验失败")?;
        if main.as_ref()!=Some(&v.main){return Err("非现任结算岗位".into());}
        let last=self.operator.value::<u64>(head,offbank::LastOffbankBatchSeq::<runtime::Runtime>::hashed_key_for(&v.payer))?.unwrap_or_default();
        if last>=v.seq && self.ledger.delivered(&v)? {
            return Ok(json!({"batchSeq":d.batch_seq,"batchHash":d.batch_hash,"state":"credited"}));
        }
        if last.checked_add(1)!=Some(v.seq){return Err("批次不连续".into());}
        // 新预留还需在同一最终块核对算法阶段。历史已入账回执只按原记录返回。
        let digest=offbank::batch_item::batch_signing_hash::<runtime::Runtime>(
            self.ledger.genesis,&v.payer,&v.role,&v.main,v.seq,&v.hash,&v.items,v.debits_hash);
        if !self.operator.client.runtime_api().offbank_signature(head.hash,v.signer.clone(),digest,v.signature.clone())
            .map_err(|_|"岗位算法核验失败")? {return Err("当前链阶段拒绝岗位证明".into());}
        crate::check_reserve(&self.operator, &self.ledger, head)?;
        for (_,wallet,_) in &v.rows {
            if self.account(head,wallet)?.is_none(){return Err("收款钱包未开户".into());}
        }
        let state=self.ledger.stage(head,&d)?;
        Ok(json!({"batchSeq":d.batch_seq,"batchHash":d.batch_hash,"state":state}))
    }
}
