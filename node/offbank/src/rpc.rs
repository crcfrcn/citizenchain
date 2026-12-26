//! 清算查询按本行及最终块定位。付款条款按原始签名和预置商户 HTTPS 回执核对。
use crate::ledger::{subject, Charge, valid_request, Query, Reader};
use serde_json::{json,Value};
use crate::{
    Operator,
    ledger::{Head, OffbankLedger},
};

use frame_system_rpc_runtime_api::AccountNonceApi;
use jsonrpsee::{core::RpcResult, proc_macros::rpc, types::ErrorObjectOwned};
use qr_protocol::sign::mandate::{Authorization, Cancellation};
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
    fn pay(&self, payload: String, signature: String) -> RpcResult<Charge>;
    #[method(name = "authorize", blocking)]
    fn authorize(&self, offbank: String, request: Signed, request_id: String) -> RpcResult<Value>;
    #[method(name = "cancel", blocking)]
    fn cancel(&self, offbank: String, request: Signed) -> RpcResult<bool>;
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
        ensure_offbank(&self.ledger.offbank, offbank)?;
        let head = self.operator.head();
        self.operator.authorize(head)?;
        crate::check_reserve(&self.operator, &self.ledger, head)?;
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
        let mut proof = offbank::Approval {
            deposit_id: current.deposit_id,
            withdraw_id: current
                .withdraw_id
                .checked_add(u64::from(amount.is_some()))
                .ok_or("提现序号越界")?,
            max_fee: amount.map_or(0, |n| genesis::core_const::calculate_transfer_fee(n, false)),
            expires_at,
            actor_role_code: self.operator.role.clone(),
            signer: self.operator.signer.clone(),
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
    fn pay(&self,payload:String,signature:String)->RpcResult<Charge>{
        let p=qr_protocol::sign::mandate::OffbankPay::parse(&unhex(&payload,512)?).map_err(|_|invalid())?;
        let offbank=std::str::from_utf8(&p.offbank_cid).map_err(|_|invalid())?;
        let head=self.verified(offbank).map_err(unavailable)?;
        let proof = unhex(&signature,8192)?;
        self.wallet(head,p.payer_account_id,p.digest(),&proof)?;
        let rate=self.query_fee_rate(offbank.into())?.rate_bp;
        if self.operator.head()!=head{return Err(unavailable("最终块变化"));}
        let target=if p.offbank_cid==p.recipient_offbank_cid {None} else {
            let target:offbank::InstitutionCidNumber=p.recipient_offbank_cid.clone().try_into().map_err(|_|invalid())?;
            // 缺少独立的客户端身份或方向指纹时，在预留前拒绝本次跨行付款。
            if !self.operator.tls.can_deliver() {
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
        self.ledger.transfer(head,&p,&proof,rate,now_ms().map_err(unavailable)?,target).map_err(rejected)
    }
    fn authorize(&self, offbank: String, request: Signed, request_id: String) -> RpcResult<Value> {
        if !matches!(self.reader,Some(Reader::Merchant(_))) {return Err(rejected("未验权".into()));}
        let bytes = unhex(&request.payload, 512)?;
        let a = Authorization::parse(&bytes).map_err(|_|invalid())?;
        let proof = unhex(&request.signature, 8192)?;
        let head = self.verified(&offbank).map_err(unavailable)?;
        self.wallet(head, a.payer_account_id, a.digest(), &proof)?;
        self.execute(&offbank, &a, &request_id, Some(&proof))?;
        self.receipt(offbank,Query::Authorization{authorization_id:hex::encode(a.authorization_id)})
    }
    fn cancel(&self, offbank: String, request: Signed) -> RpcResult<bool> {
        let c = Cancellation::parse(&unhex(&request.payload, 160)?).map_err(|_|invalid())?;
        let head = self.verified(&offbank).map_err(unavailable)?;
        self.wallet(
            head,
            c.payer_account_id,
            c.digest(),
            &unhex(&request.signature, 8192)?,
        )?;
        self.ledger
            .cancel(head, &c, now_ms().map_err(unavailable)?)
            .map_err(rejected)?;
        Ok(true)
    }
    fn charge(&self, offbank: String, id: String, request_id: String) -> RpcResult<Charge> {
        if !matches!(self.reader,Some(Reader::Merchant(_))) {return Err(rejected("未验权".into()));}
        let a = self.stored(&offbank, &id)?;
        self.execute(&offbank, &a, &request_id, None)?
            .ok_or_else(|| unavailable("未记账"))
    }
    fn receipt(&self, offbank:String, query:Query)->RpcResult<Value>{
        let reader=self.reader.as_ref().ok_or_else(||rejected("未验权".into()))?;
        let head=self.verified(&offbank).map_err(unavailable)?;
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

fn now_ms() -> Result<u64, String> {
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
        _ => -32020,
    };
    ErrorObjectOwned::owned(code, reason, None::<()>)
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
        let merchant = std::str::from_utf8(&a.recipient_subject.1).map_err(unavailable)?;
        if !matches!(self.reader.as_ref(),Some(reader @ Reader::Merchant(_)) if reader.permits(a)) {
            return Err(rejected("商户身份不匹配".into()));
        }
        let operation = if proof.is_some() {
            "authorize"
        } else {
            "charge"
        };
        let query = serde_json::json!({"operation":operation,"offbank":offbank,"merchant":merchant,
            "authorizationId":hex::encode(a.authorization_id),"digest":hex::encode(a.digest()),
            "requestId":request_id,"genesisHash":format!("0x{}",hex::encode(a.genesis_hash))});
        let tls = self.operator.tls.merchant().map_err(unavailable)?;
        let remote = verify_remote(merchant,&query,tls).map_err(unavailable)?;
        let head = self.verified(offbank).map_err(unavailable)?;
        let wallet: AccountId32 = a.payer_account_id.into();
        let current = self
            .account(head, &wallet)
            .map_err(unavailable)?
            .ok_or_else(|| unavailable("未开户"))?;
        let local = self.ledger.balance(head, &wallet).map_err(unavailable)?;
        if (current.deposit_id, current.withdraw_id) != (local.deposit, local.withdrawal)
            || !self
                .operator
                .client
                .runtime_api()
                .offbank_parties(
                    head.hash,
                    wallet,
                    a.payer_cid.clone(),
                    a.recipient_account_id.into(),
                    subject(a).map_err(rejected)?,
                )
                .map_err(unavailable)?
        {
            return Err(rejected("付款人绑定或收款主体无效".into()));
        }
        let rate = self.query_fee_rate(offbank.to_string())?.rate_bp;
        let now = now_ms().map_err(unavailable)?;
        if self.operator.head() != head || now >= remote.valid_until_ms {
            return Err(unavailable("重新核验资金请求"));
        }
        self.ledger
            .apply(head, a, proof, request_id, rate, now)
            .map_err(rejected)
    }
}

/// 只存挑战和凭据的进程内状态，重启后必须重新验身。
#[derive(Default)]
pub(crate) struct Sessions {
    pending:std::collections::HashMap<String,Login>,
    active:std::collections::HashMap<[u8;32],Access>,
}
struct Login {
    wallet:[u8;32], system:String, expires:u64, flow:[u8;32],
}
#[derive(Clone)]
struct Access { wallet:[u8;32], expires:u64, end:u64 }
fn secret()->String { hex::encode(rand::random::<[u8;32]>()) }
fn key(value:&str)->[u8;32]{sp_io::hashing::blake2_256(value.as_bytes())}

impl Sessions {
    fn purge(&mut self,now:u64) {
        self.pending.retain(|_,v|v.expires>now);
        self.active.retain(|_,v|v.expires>now && v.end>now);
    }
    pub(crate) fn revoke(&mut self,id:&AccountId32){
        let bytes:&[u8]=id.as_ref();
        self.pending.retain(|_,v|v.wallet!=bytes);
        self.active.retain(|_,v|v.wallet!=bytes);
    }
    fn start(&mut self,system:String,wallet:[u8;32],now:u64)->Result<(String,String,u64),String>{
        self.purge(now);
        if self.pending.len()>=4096 || qr_protocol::sign::offbank_login_parts(&system).is_none(){return Err("登录对象不可用".into());}
        let expires=(now+600000)/1000*1000;
        let (id,flow)=(secret(),secret());
        self.pending.insert(id.clone(),Login{wallet,system,expires,flow:key(&flow)});
        Ok((id,flow,expires))
    }
    fn issue(&mut self,wallet:[u8;32],now:u64,end:u64)->Value{
        let expires=(now+900000).min(end);
        let token=secret();
        self.active.insert(key(&token),Access{wallet,expires,end});
        json!({"token":token,"expiresAtMs":expires})
    }
    fn finish(&mut self,id:&str,flow:&str,wallet:[u8;32],expires:u64,proof:&[u8],now:u64)->Option<Value>{
        use sp_core::{sr25519,Pair};
        self.purge(now);
        let row=self.pending.get(id)?;
        if row.flow!=key(flow) || row.wallet!=wallet || row.expires!=expires || self.active.len()>=16384 {return None;}
        let raw=qr_protocol::sign::offbank_login_message(id,&row.system,expires,&format!("0x{}",hex::encode(wallet)))?;
        let valid=if proof.len()==64 {
            sr25519::Pair::verify(&sr25519::Signature::from_raw(proof.try_into().ok()?),&raw,&sr25519::Public::from_raw(wallet))
        } else {
            let (pk,sig)=runtime::mldsa::decode_pq_signature(proof).ok()?;
            runtime::mldsa::verify_account_signature(&wallet,&pk,&raw,&sig)
        };
        if !valid{return None;}
        self.pending.remove(id)?;
        Some(self.issue(wallet,now,now+86400000))
    }
    fn rotate(&mut self,token:&str,now:u64)->Option<Value>{
        self.purge(now);
        let old=self.active.remove(&key(token))?;
        Some(self.issue(old.wallet,now,old.end))
    }
}

impl OffbankRpcImpl {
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
        let head=self.verified(self.local_offbank()?)?;
        let id=wallet.into();
        if self.account(head,&id)?.is_none(){return Err("未开户".into());}
        self.ledger.balance(head,&id)?;
        Ok(head)
    }
    /// 由 HTTPS 适配层组装动作 1 的 QR_V1，私有流程凭据只通过 Secure Cookie 传递。
    pub fn begin_login(&self,offbank:&str,wallet:&str)->Result<(String,String,String,u64),String>{
        ensure_offbank(&self.ledger.offbank,offbank)?;
        let id=wallet_id(wallet).map_err(|_|"账户无效")?;
        let mut state=self.sessions.lock().map_err(|_|"会话不可用")?;
        self.live(id)?;
        let system=format!("offbank/0x{}/{}",hex::encode(self.ledger.genesis),offbank);
        let (login,flow,expires)=state.start(system.clone(),id,now_ms()?)?;
        Ok((login,flow,system,expires))
    }
    /// 只接受从完整回签信封解析出的账户、原截止时间和签名字节。
    pub fn finish_login(&self,id:&str,flow:&str,wallet:&str,expiry:u64,signature:&str)->Option<Value>{
        let wallet=wallet_id(wallet).ok()?;
        let proof=unhex(signature,8192).ok()?;
        let mut state=self.sessions.lock().ok()?;
        self.live(wallet).ok()?;
        state.finish(id,flow,wallet,expiry,&proof,now_ms().ok()?)
    }
    /// 调用端不得使用请求参数提供的身份。
    pub fn with_token(&self,token:&str)->Option<Self>{
        let mut state=self.sessions.lock().ok()?;
        state.purge(now_ms().ok()?);
        let wallet=state.active.get(&key(token))?.wallet;
        self.live(wallet).ok()?;
        let mut rpc=self.clone();
        rpc.reader=Some(Reader::Wallet(wallet));
        rpc.access_key=Some(key(token));
        Some(rpc)
    }
    pub fn refresh(&self,token:&str)->Option<Value>{
        self.with_token(token)?;
        self.sessions.lock().ok()?.rotate(token,now_ms().ok()?)
    }
    pub fn logout(&self,token:&str)->bool{
        self.sessions.lock().is_ok_and(|mut s|s.active.remove(&key(token)).is_some())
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
use offbank::InstitutionCidNumber as OffbankId;
use sp_core::H256;

#[derive(Serialize,Deserialize)]
#[serde(rename_all="camelCase",deny_unknown_fields)]
struct Lookup {
    genesis_hash:String,payer_offbank:String,recipient_offbank:String,batch_seq:String,batch_hash:String,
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
        let (origin,pins)=self.peer_key(self.head(),other)?;
        std::thread::scope(|s|s.spawn(move||{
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
        if path!="/offbank/batch"{return Err("路径无效".into());}
        let d:Delivery=serde_json::from_value(request).map_err(|_|"交付字段错误")?;
        let v=d.verify(self.ledger.genesis,&self.ledger.offbank)?;
        let node=self.operator.peer(head,&v.payer)?;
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
            self.ledger.genesis,&v.payer,&v.role,&v.main,v.seq,&v.hash,&v.items);
        if !self.operator.client.runtime_api().offbank_signature(head.hash,v.signer.clone(),digest,v.signature.clone())
            .map_err(|_|"岗位算法核验失败")? {return Err("当前链阶段拒绝岗位证明".into());}
        self.verified(self.local_offbank()?)?;
        for (_,wallet,_) in &v.rows {
            if self.account(head,wallet)?.is_none(){return Err("收款钱包未开户".into());}
        }
        let state=self.ledger.stage(head,&d)?;
        Ok(json!({"batchSeq":d.batch_seq,"batchHash":d.batch_hash,"state":state}))
    }
}
