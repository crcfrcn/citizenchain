//! 只按最终块授权本机登记的清算行，提款签名和资金约束复用节点公开接口。
use nodeon::{chain_url::local_rpc as rpc, institutions::InstitutionAssignmentView};
use serde::Deserialize;
use serde_json::{json, Value};
use tokio::runtime::Handle;

pub struct Snapshot {
    pub genesis: String,
    chain: [u8; 32],
    cid: String,
    pub registration: String,
    pub head: String,
}
pub struct Actor {
    cid: String,
    wallet: String,
    person: String,
    pub(crate) can_pay: bool,
}

/// 请求入口已在受限阻塞线程。钱包、岗位和登记必须绑定同一个最终块。
pub fn current(cid: &str) -> Result<Snapshot, String> {
    static CONNECTION: std::sync::OnceLock<Result<(), String>> = std::sync::OnceLock::new();
    CONNECTION
        .get_or_init(|| {
            let endpoint = std::env::var("ONCHAIN_WS_URL").map_err(|_| "缺少回环地址")?;
            let cert = hex::decode(
                std::env::var("ONCHAIN_LOCAL_RPC_CERTIFICATE").map_err(|_| "缺少节点证书")?,
            )
            .map_err(|_| "节点证书无效")?;
            nodeon::chain_url::bind_local(&endpoint, &cert)
        })
        .clone()?;
    let chain = nodeon::chain_submit::parse_hex32(
        rpc("chain_getBlockHash", json!([0]))?
            .as_str()
            .ok_or("缺少创世块")?,
    )
    .ok_or("创世块无效")?;
    let head = settlement::finalized(rpc)?;
    let registration = settlement::registration(rpc, cid, &head)?;
    Ok(Snapshot {
        genesis: settlement::wire(chain),
        chain,
        head,
        registration,
        cid: cid.into(),
    })
}

impl Snapshot {
    pub fn actor(&self, cid: &str, wallet: &str) -> Result<Actor, String> {
        if cid != self.cid {
            return Err("本行主体不符".into());
        }
        let rows = Handle::current()
            .block_on(settlement::assignments(cid, wallet, &self.head, self.chain))?;
        actor(&rows, cid, wallet)
    }
}

/// 输入只包含公共层已核实的在任岗位，工作台自行确定经营权限。
pub(crate) fn actor(
    rows: &[InstitutionAssignmentView],
    cid: &str,
    wallet: &str,
) -> Result<Actor, String> {
    let mut person = None;
    let mut can_pay = false;
    for row in rows {
        if row.account_id != wallet
            || row.person_cid.is_empty()
            || person.is_some_and(|v| v != row.person_cid.as_str())
        {
            return Err("任职身份不一致".into());
        }
        match row.role_code.as_str() {
            "ACCOUNT_ADMINISTRATOR" => can_pay = true,
            "LR" | "SYSTEM_ADINISTRATOR" => {}
            _ => continue,
        }
        person = Some(row.person_cid.as_str());
    }
    Ok(Actor {
        cid: cid.into(),
        wallet: wallet.into(),
        person: person.ok_or("无本行经营权限")?.to_owned(),
        can_pay,
    })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Page {
    cursor: Option<String>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Payment {
    input: settlement::PaymentInput,
    signed: Option<settlement::SignedCall>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ResultRequest {
    tx_hash: String,
    cursor: u32,
}

pub fn run(
    workspace: &super::Workspace,
    snapshot: &Snapshot,
    actor: &Actor,
    owner: &str,
    path: &str,
    input: Value,
) -> Result<Value, String> {
    let invalid = |_: serde_json::Error| "请求字段无效".to_string();
    let cid = &actor.cid;
    let wallet = &actor.wallet;
    match path {
        "/api/onapp/offbank/overview" => {
            let page: Page = serde_json::from_value(input).map_err(invalid)?;
            let funds = settlement::funds(rpc, &snapshot.head, cid, wallet, page.cursor)?;
            Ok(json!({"cid":cid,"person":actor.person,"canPay":actor.can_pay,"funds":funds}))
        }
        "/api/onapp/offbank/quote" | "/api/onapp/offbank/prepare" | "/api/onapp/offbank/submit" if actor.can_pay => {
            let p: Payment = serde_json::from_value(input).map_err(invalid)?;
            if p.signed.is_some() != path.ends_with("/submit") {
                return Err("签署阶段错误".into());
            }
            // 交易按最终任职和本次登记校验，禁止把其他机构或钱包作为请求参数送入。
            if settlement::finalized(rpc)? != snapshot.head {
                return Err("最终块变化，请重新核对".into());
            }
            let payment = settlement::payment(rpc, &snapshot.head, cid, wallet, p.input)?;
            if path.ends_with("/quote") {
                return Ok(payment.quote);
            }
            let now = super::now_secs()?;
            if let Some(signed) = p.signed {
                // 领取原请求后即消费，验签、广播均不持锁。跨会话请求不得消耗他人的授权。
                let pending = {
                    let mut entries = workspace.pending.lock().map_err(|_| "请求锁异常")?;
                    if !entries
                        .get(&signed.request_id)
                        .is_some_and(|p| p.owner == owner)
                    {
                        return Err("请求不属于本次会话".into());
                    }
                    entries.remove(&signed.request_id).ok_or("请求已使用")?
                };
                let bytes = Handle::current().block_on(pending.assemble(payment, signed, owner))?;
                let cursor = settlement::block_height(rpc, &snapshot.head)?;
                if settlement::finalized(rpc)? != snapshot.head {
                    return Err("最终块变化，请重新核对".into());
                }
                let hash = settlement::transaction_hash(&bytes);
                {
                    let mut receipts = workspace.receipts.lock().map_err(|_| "会话锁异常")?;
                    receipts.retain(|_, (_, until)| *until > now);
                    if receipts.contains_key(&hash) {
                        return Err("交易已提交，请查原单".into());
                    }
                    receipts.insert(hash.clone(), (owner.into(), now + 900));
                }
                // 广播应答中断也交回本地原哈希；只允许按原交易查最终结果。
                let accepted = rpc("author_submitExtrinsic", json!([settlement::wire(bytes)]))
                    .is_ok_and(|v| v.as_str() == Some(hash.as_str()));
                Ok(json!({"txHash":hash,"cursor":cursor,"accepted":accepted}))
            } else {
                let (request, pending) = Handle::current().block_on(payment.prepare(owner))?;
                let mut entries = workspace.pending.lock().map_err(|_| "请求锁异常")?;
                entries.retain(|_, p| p.expires > now as i64 && p.owner != owner);
                if entries.len() >= 256 {
                    return Err("待签请求过多".into());
                }
                entries.insert(super::text(&request, "requestId")?.to_owned(), pending);
                Ok(request)
            }
        }
        "/api/onapp/offbank/result" if actor.can_pay => {
            let q: ResultRequest = serde_json::from_value(input).map_err(invalid)?;
            settlement::result(rpc, Some(q.tx_hash), q.cursor)
        }
        "/api/onapp/offbank/accounts"
        | "/api/onapp/offbank/entries"
        | "/api/onapp/offbank/settlements"
        | "/api/onapp/offbank/audit" => {
            let page: Page = serde_json::from_value(input).map_err(invalid)?;
            let view = path.rsplit('/').next().ok_or("报表路径无效")?;
            let head = nodeon::chain_submit::parse_hex32(&snapshot.head).ok_or("最终块无效")?;
            let bank = settlement::Snapshot::read(rpc, &snapshot.head, cid)?;
            let mut report = onpsql::institution::offbank_report(
                &workspace.store,
                cid,
                snapshot.chain,
                &head,
                bank.seq,
                bank.count,
                bank.liability,
                bank.free,
                view,
                page.cursor.clone(),
            )?;
            if view == "settlements" {
                settlement::final_batches(
                    rpc,
                    &mut report,
                    &bank,
                    snapshot.chain,
                    settlement::block_height(rpc, &snapshot.head)?,
                    page.cursor,
                )?;
            }
            Ok(report)
        }
        _ => Err("无权执行该操作".into()),
    }
}

#[cfg(test)]
offbank_operation_tests!(records);

pub mod settlement {
    //! 清算行共用的最终块读取、出款规则和结算证明。桌面交互和资金私钥不进入本模块。
    use ::offbank::{ActorRoleCode, InstitutionCidNumber};
    use codec::{DecodeAll, Encode};
    use serde::Deserialize;
    use serde_json::{json, Value};
    use sp_core::{sr25519, Pair, H256};
    use sp_runtime::AccountId32;
    type Event = ::offbank::Event<runtime::Runtime>;
    type Record = frame_system::EventRecord<runtime::RuntimeEvent, H256>;
    pub const FUNDING_HOST: &str = "offbanks.crcfrcn.com";

    fn decode_hex(value: &str) -> Result<Vec<u8>, String> {
        hex::decode(value.strip_prefix("0x").ok_or("缺少十六进制前缀")?)
            .map_err(|_| "交易或事件编码错误".into())
    }
    fn events_key() -> String {
        wire(
            [
                sp_crypto_hashing::twox_128(b"System"),
                sp_crypto_hashing::twox_128(b"Events"),
            ]
            .concat(),
        )
    }
    pub fn finalized(rpc: Rpc) -> Result<String, String> {
        let value = rpc("chain_getFinalizedHead", json!([]))?;
        let hash = value.as_str().ok_or("缺少最终块")?;
        hash.parse::<H256>().map_err(|_| "最终块格式错误")?;
        Ok(hash.to_owned())
    }
    pub fn reserve_account(cid: &[u8]) -> AccountId32 {
        genesis::accounts::AccountKind::InstitutionClearing { cid_number: cid }
            .derive(genesis::core_const::CC58_FORMAT)
            .into()
    }
    pub fn wire(bytes: impl AsRef<[u8]>) -> String {
        format!("0x{}", hex::encode(bytes))
    }
    /// 历史交付和最终块回放只验证该笔签名事实，现任资格另由最终块核对。
    pub fn verify(account: &AccountId32, message: &[u8], proof: &[u8]) -> bool {
        match runtime::extrinsic::signature_parts(proof) {
            Ok((None, raw)) => sr25519::Signature::try_from(raw).is_ok_and(|sig| {
                sr25519::Pair::verify(
                    &sig,
                    message,
                    &sr25519::Public::from_raw(account.clone().into()),
                )
            }),
            Ok((Some(_), _)) => runtime::mldsa::decode_pq_signature(proof).is_ok_and(|(pk, sig)| {
                runtime::mldsa::verify_account_signature(account.as_ref(), &pk, message, &sig)
            }),
            Err(_) => false,
        }
    }
    /// 核销只接受同一最终交易的执行结果、逐目标本金和清算账户实扣费。
    /// 批次内容由原交易和签名约束，收款账户相同的多笔流水已在打包时归并。
    pub struct Execution {
        pub transaction: H256,
        pub offbank: InstitutionCidNumber,
        pub seq: u64,
        pub hash: H256,
        pub items: Vec<offbank::Item>,
        pub debits: offbank::Debits,
        pub proofs: Vec<offbank::PaymentProof>,
        pub role: ActorRoleCode,
        pub main: AccountId32,
        pub signer: AccountId32,
        pub signature: Vec<u8>,
        pub total: u128,
    }

    impl Execution {
        pub fn verify(
            genesis: H256,
            raw: &[u8],
            events: &[&runtime::RuntimeEvent],
        ) -> Result<Self, String> {
            use runtime::{configs::AccountEvent, RuntimeEvent as E};
            let xt = runtime::UncheckedExtrinsic::decode_all(&mut &raw[..])
                .map_err(|_| "最终交易无法解码")?;
            let runtime::RuntimeCall::Offbank(offbank::Call::settle {
                actor_cid_number: offbank,
                actor_role_code: role,
                institution_account_id: main,
                batch_seq: seq,
                batch_hash: hash,
                batch,
                debits,
                proofs,
                batch_signature: signature,
            }) = xt.0.function
            else {
                return Err("最终交易不是清算行结算".into());
            };
            let source = reserve_account(&offbank);
            let mut due = std::collections::BTreeMap::new();
            let mut total = 0u128;
            let mut income = 0u128;
            for item in &batch {
                if !offbank::settlement::valid_item(&offbank, &source, item)
                    || due
                        .insert(item.recipient_account_id.clone(), item.amount)
                        .is_some()
                {
                    return Err("结算目标重复或不合法".into());
                }
                income = income.checked_add(item.fee).ok_or("清算收入溢出")?;
                total = total
                    .checked_add(item.amount)
                    .and_then(|n| n.checked_add(item.fee))
                    .ok_or("结算总额溢出")?;
            }
            // 零本金项只核销同行手续费，不能产生划转。
            due.remove(&source);
            let expected_fee = offbank::solvency::settlement_fee(income);
            if offbank::batch_item::debit_totals(&debits) != total.checked_sub(income).map(|amount| (amount,income)) {
                return Err("最终结算的入金来源金额不符".into());
            }
            let mut fee = None;
            let mut signer = None;
            let mut success = false;
            for &event in events {
                if success {
                    return Err("最终成功事件后仍有执行事件".into());
                }
                match event {
                    E::Balances(AccountEvent::Transfer { from, to, amount }) => {
                        if signer.is_some() || from != &source || due.remove(to) != Some(*amount) {
                            return Err("结算本金来源、目标或实付金额不符".into());
                        }
                    }
                    // 统一收费器从清算账户实际提取资金，手续费分账不计入本金。
                    E::Balances(AccountEvent::Withdraw { who, amount }) => {
                        if signer.is_some() || who != &source || fee.replace(*amount).is_some() {
                            return Err("清算经营费付款人错误或重复扣费".into());
                        }
                    }
                    E::Offbank(Event::OffbankBatchSettled {
                        offbank_cid,
                        batch_hash,
                        batch_seq,
                        submitter,
                        item_count,
                        total_debit,
                    }) => {
                        if signer.is_some()
                            || batch.is_empty()
                            || offbank_cid != &offbank
                            || *batch_hash != hash
                            || *batch_seq != seq
                            || *item_count as usize != batch.len()
                            || *total_debit != total
                            || !due.is_empty()
                            || fee != (expected_fee > 0).then_some(expected_fee)
                        {
                            return Err("最终结算事件、应付本金或实扣费用不符".into());
                        }
                        signer = Some(submitter.clone());
                    }
                    E::System(frame_system::Event::ExtrinsicSuccess { .. }) => success = true,
                    E::System(frame_system::Event::ExtrinsicFailed { .. }) => {
                        return Err("结算交易最终执行失败".into());
                    }
                    _ => {}
                }
            }
            let signer = signer.filter(|_| success).ok_or("缺少最终成功和结算事件")?;
            let message = offbank::batch_item::batch_signing_hash::<runtime::Runtime>(
                genesis, &offbank, &role, &main, seq, &hash, &batch, offbank::batch_item::debit_hash(&debits),
            );
            if !verify(&signer, &message, signature.as_slice()) {
                return Err("批次提交人与银行签名不符".into());
            }
            Ok(Self {
                transaction: sp_crypto_hashing::blake2_256(raw).into(),
                offbank,
                seq,
                hash,
                items: batch.into_inner(),
                debits,
                proofs: proofs.into_inner(),
                role,
                main,
                signer,
                signature: signature.into_inner(),
                total,
            })
        }
    }
    type OffbankInfo = offbank::OffbankNodeInfo<AccountId32, u32>;
    type Info = frame_system::AccountInfo<
        runtime::Nonce,
        <runtime::Runtime as frame_system::Config>::AccountData,
    >;
    type Offbank = offbank::InstitutionCidNumber;
    use runtime::configs::{
        InstitutionPayment, InstitutionPaymentKind, PaymentCall, TransferByNumber, TransferCount,
        TransferRequests,
    };
    pub type Rpc = fn(&str, Value) -> Result<Value, String>;
    fn stored<V: DecodeAll>(rpc: Rpc, at: &str, key: Vec<u8>) -> Result<Option<V>, String> {
        let raw = rpc("state_getStorage", json!([wire(key), at]))?;
        if raw.is_null() {
            return Ok(None);
        }
        let hex = raw.as_str().ok_or("存储响应非十六进制")?;
        let bytes = hex::decode(hex.trim_start_matches("0x")).map_err(|_| "存储数据无效")?;
        V::decode_all(&mut bytes.as_slice())
            .map(Some)
            .map_err(|_| "最终块存储结构不符".into())
    }
    pub fn block_height(rpc: Rpc, at: &str) -> Result<u32, String> {
        let h = rpc("chain_getHeader", json!([at]))?;
        u32::from_str_radix(
            h["number"]
                .as_str()
                .ok_or("区块不存在")?
                .trim_start_matches("0x"),
            16,
        )
        .map_err(|_| "区块高度无效".into())
    }
    fn offbank_id(cid: &str) -> Result<Offbank, String> {
        genesis::cid::number::validate_cid_number_format(cid).map_err(|_| "机构 CID 无效")?;
        cid.as_bytes()
            .to_vec()
            .try_into()
            .map_err(|_| "机构 CID 超长".into())
    }
    pub fn balance(rpc: Rpc, at: &str, address: &AccountId32) -> Result<Info, String> {
        Ok(stored(
            rpc,
            at,
            frame_system::Account::<runtime::Runtime>::hashed_key_for(address),
        )?
        .unwrap_or_default())
    }
    pub struct Snapshot {
        pub offbank: Offbank,
        pub info: OffbankInfo,
        pub registration_id: [u8; 32],
        pub reserve: AccountId32,
        pub main: AccountId32,
        pub free: u128,
        pub liability: u128,
        pub count: u64,
        pub seq: u64,
    }
    impl Snapshot {
        pub fn read(rpc: Rpc, at: &str, cid: &str) -> Result<Self, String> {
            let offbank = offbank_id(cid)?;
            let info = stored(
                rpc,
                at,
                offbank::OffbankNodes::<runtime::Runtime>::hashed_key_for(&offbank),
            )?
            .ok_or("清算行未登记")?;
            let registration_id = stored(
                rpc,
                at,
                offbank::RegistrationId::<runtime::Runtime>::hashed_key_for(&offbank),
            )?
            .ok_or("缺少本次登记标识")?;
            let reserve = reserve_account(&offbank);
            let main = AccountId32::new(
                genesis::accounts::AccountKind::InstitutionMain {
                    cid_number: &offbank,
                }
                .derive(genesis::core_const::CC58_FORMAT),
            );
            let free = balance(rpc, at, &reserve)?.data.free;
            let liability = stored(
                rpc,
                at,
                offbank::OffbankTotalDeposits::<runtime::Runtime>::hashed_key_for(&offbank),
            )?
            .unwrap_or_default();
            let count = stored(
                rpc,
                at,
                offbank::OffbankAccountCount::<runtime::Runtime>::hashed_key_for(&offbank),
            )?
            .unwrap_or_default();
            let seq = stored(
                rpc,
                at,
                offbank::LastOffbankBatchSeq::<runtime::Runtime>::hashed_key_for(&offbank),
            )?
            .unwrap_or_default();
            Ok(Self {
                offbank,
                info,
                registration_id,
                reserve,
                main,
                free,
                liability,
                count,
                seq,
            })
        }
    }
    fn request_at(
        rpc: Rpc,
        at: &str,
        offbank: &Offbank,
        id: u128,
    ) -> Result<runtime::InstitutionPaymentRequest<AccountId32, u32>, String> {
        let row: runtime::InstitutionPaymentRequest<AccountId32, u32> = stored(
            rpc,
            at,
            TransferRequests::<runtime::Runtime>::hashed_key_for(offbank, id),
        )?
        .ok_or("机构付款不存在")?;
        if row.payment.institution != *offbank {
            return Err("机构不符".into());
        }
        Ok(row)
    }

    fn may_sign(
        rpc: Rpc,
        at: &str,
        offbank: &Offbank,
        id: u128,
        wallet: &AccountId32,
    ) -> Result<bool, String> {
        let raw = rpc(
            "state_call",
            json!([
                "InstitutionApi_can_sign_payment",
                format!("0x{}", hex::encode((offbank, id, wallet).encode())),
                at
            ]),
        )?;
        let bytes = hex::decode(raw.as_str().ok_or("签署资格无效")?.trim_start_matches("0x"))
            .map_err(|_| "资格编码无效")?;
        bool::decode_all(&mut bytes.as_slice()).map_err(|_| "资格响应无效".into())
    }

    /// 经营工作台只读取当前节点实际登记的本行。返回登记标识，用于隔离注销前的会话。
    pub fn registration(rpc: Rpc, cid: &str, at: &str) -> Result<String, String> {
        let snap = Snapshot::read(rpc, at, cid)?;
        let peer = rpc("system_localPeerId", json!([]))?;
        if peer.as_str().map(str::as_bytes) != Some(snap.info.peer_id.as_slice())
            || snap.info.rpc_domain.as_slice() != FUNDING_HOST.as_bytes()
            || snap.info.rpc_port != 443
        {
            return Err("本行登记节点或资金端点与当前节点不一致".into());
        }
        Ok(hex::encode(snap.registration_id))
    }
    /// 认证后按同一最终块列出待签请求。桌面注销预核只读取余额、开户数及负债。
    pub fn funds(
        rpc: Rpc,
        at: &str,
        cid: &str,
        wallet: &str,
        cursor: Option<String>,
    ) -> Result<Value, String> {
        let height = block_height(rpc, at)?;
        let snap = Snapshot::read(rpc, at, cid)?;
        let owner = account(wallet)?;
        let capital = snap
            .free
            .checked_sub(snap.liability)
            .ok_or("清算余额不足以覆盖负债")?;
        let total: u64 = stored(
            rpc,
            at,
            TransferCount::<runtime::Runtime>::hashed_key_for(&snap.offbank),
        )?
        .unwrap_or_default();
        let start = match cursor {
            None => total,
            Some(s) => s
                .parse::<u64>()
                .ok()
                .filter(|n| *n <= total)
                .ok_or("付款游标无效")?,
        };
        let end = start.saturating_sub(20);
        let mut rows = Vec::new();
        for pos in (end..start).rev() {
            let id = stored(
                rpc,
                at,
                TransferByNumber::<runtime::Runtime>::hashed_key_for(&snap.offbank, pos + 1),
            )?
            .ok_or("付款索引缺失")?;
            let row = request_at(rpc, at, &snap.offbank, id)?;
            if !matches!(row.payment.kind,InstitutionPaymentKind::OffbankWithdrawal{registration_id} if registration_id==snap.registration_id)
                || row.payment.source != snap.reserve
                || row.executed_at.is_some()
                || row.expires_at <= height
            {
                continue;
            }
            let allow = may_sign(rpc, at, &snap.offbank, id, &owner)?;
            rows.push(json!({"id":id.to_string(),"recipient":wire(row.payment.recipient.encode()),
                    "amount":row.payment.amount.to_string(),"signed":row.signers.len(),"required":row.required,"canSign":allow,
                    "remark":String::from_utf8_lossy(&row.payment.remark),"fee":genesis::core_const::calculate_transfer_fee(row.payment.amount,!row.payment.remark.is_empty()).to_string()}));
        }
        Ok(
            json!({"balance":snap.free.to_string(),"liability":snap.liability.to_string(),"capital":capital.to_string(),
                "available":capital.saturating_sub(offbank::solvency::MIN_CAPITAL).to_string(),"count":snap.count.to_string(),
                "source":wire(snap.reserve.encode()),"main":wire(snap.main.encode()),
                "exitFee":genesis::core_const::calculate_onchain_fee(snap.free).to_string(),
                "operationFee":genesis::core_const::calculate_onchain_fee(0).to_string(),
                "cursor":(end>0).then(||end.to_string()),"rows":rows}),
        )
    }
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase", deny_unknown_fields)]
    pub struct PaymentInput {
        id: Option<String>,
        amount: String,
        recipient: String,
        remark: String,
    }
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase", deny_unknown_fields)]
    pub struct SignedCall {
        pub request_id: String,
        expected_payload_hash: String,
        sign_nonce: u32,
        sign_block_number: u64,
        response_json: String,
    }

    fn account(wallet: &str) -> Result<AccountId32, String> {
        nodeon::parse_account_id_bytes(wallet)
            .map(AccountId32::new)
            .ok_or_else(|| "无效签署钱包".into())
    }

    fn recipient(value: &str) -> Result<[u8; 32], String> {
        use sp_core::crypto::{Cc58AddressFormat, Cc58Codec};
        let (who, prefix) =
            AccountId32::from_cc58check_with_version(value).map_err(|_| "收款地址无效")?;
        if prefix != Cc58AddressFormat::custom(genesis::core_const::CC58_FORMAT)
            || who.to_cc58check_with_version(prefix) != value
        {
            return Err("收款地址前缀或格式错误".into());
        }
        Ok(who.into())
    }

    /// 只用本行登记快照和链上原请求重建调用，不接受浏览器传入的调用字节。
    pub fn payment(
        rpc: Rpc,
        at: &str,
        cid: &str,
        wallet: &str,
        input: PaymentInput,
    ) -> Result<Payment, String> {
        let s = Snapshot::read(rpc, at, cid)?;
        let signer = account(wallet)?;
        let (payment, id) = if let Some(raw) = input.id {
            let id = raw.parse::<u128>().map_err(|_| "付款编号无效")?;
            if id.to_string() != raw {
                return Err("付款编号不规范".into());
            }
            let req = request_at(rpc, at, &s.offbank, id)?;
            if req.executed_at.is_some()
                || req.expires_at <= block_height(rpc, at)?
                || !may_sign(rpc, at, &s.offbank, id, &signer)?
                || req.payment.source != s.reserve
                || !matches!(req.payment.kind,InstitutionPaymentKind::OffbankWithdrawal{registration_id} if registration_id==s.registration_id)
            {
                return Err("无法续签该笔清算提款".into());
            }
            (req.payment, Some(id))
        } else {
            let amount = input.amount.parse::<u128>().map_err(|_| "金额无效")?;
            if amount == 0 || amount.to_string() != input.amount {
                return Err("请填写正整数分".into());
            }
            let recipient = AccountId32::new(recipient(&input.recipient)?);
            if recipient == s.reserve {
                return Err("不能向清算账户自身提款".into());
            }
            (
                InstitutionPayment {
                    kind: InstitutionPaymentKind::OffbankWithdrawal {
                        registration_id: s.registration_id,
                    },
                    institution: s.offbank,
                    source: s.reserve,
                    recipient,
                    amount,
                    remark: input
                        .remark
                        .into_bytes()
                        .try_into()
                        .map_err(|_| "备注超过256字节")?,
                },
                None,
            )
        };
        if payment.amount < genesis::core_const::ACCOUNT_EXISTENTIAL_DEPOSIT {
            return Err("提款低于链上最低转账金额".into());
        }
        let fee =
            genesis::core_const::calculate_transfer_fee(payment.amount, !payment.remark.is_empty());
        let debit = payment.amount.checked_add(fee).ok_or("金额越界")?;
        if !offbank::solvency::can_withdraw(s.free, s.liability, debit) {
            return Err("提款后须保留全部用户负债和一百万元".into());
        }
        let quote = json!({"fee":fee.to_string(),"after":(s.free-debit).to_string(),"capital":(s.free-debit-s.liability).to_string()});
        let call = runtime::RuntimeCall::Multisig(match id {
            Some(payment_id) => PaymentCall::sign_payment {
                payment_id,
                payment,
            },
            None => PaymentCall::start_payment { payment },
        })
        .encode();
        Ok(Payment {
            quote,
            call,
            account: wallet.to_owned(),
            registration: s.registration_id,
        })
    }
    /// 按交易哈希和执行索引读取最终事件。只报告已核验结果，不自动重发。
    pub fn result(rpc: Rpc, tx_hash: Option<String>, cursor: u32) -> Result<Value, String> {
        let tip = block_height(rpc, &finalized(rpc)?)?;
        let Some(tx_hash) = tx_hash else {
            return Ok(json!({"cursor":tip}));
        };
        let wanted: sp_core::H256 = tx_hash.parse().map_err(|_| "交易哈希无效")?;
        if cursor > tip {
            return Err("查单游标超过最终块".into());
        }
        let last = tip.min(cursor.saturating_add(8));
        for h in cursor.saturating_add(1)..=last {
            let hash = rpc("chain_getBlockHash", json!([h]))?;
            let at = hash.as_str().ok_or("缺少最终块")?;
            let block = rpc("chain_getBlock", json!([at]))?;
            for (index, xt) in block["block"]["extrinsics"]
                .as_array()
                .ok_or("最终块体缺失")?
                .iter()
                .enumerate()
            {
                let raw = hex::decode(xt.as_str().ok_or("交易编码错误")?.trim_start_matches("0x"))
                    .map_err(|_| "交易编码错误")?;
                if sp_crypto_hashing::blake2_256(&raw) != wanted.0 {
                    continue;
                }
                let value = rpc("state_getStorage", json!([events_key(), at]))?;
                let bytes = hex::decode(
                    value
                        .as_str()
                        .ok_or("最终事件缺失")?
                        .trim_start_matches("0x"),
                )
                .map_err(|_| "事件编码错误")?;
                type Record = frame_system::EventRecord<runtime::RuntimeEvent, sp_core::H256>;
                let events =
                    Vec::<Record>::decode_all(&mut bytes.as_slice()).map_err(|_| "无法解码最终事件")?;
                let mut transfers = Vec::new();
                let mut ok = false;
                let mut action = None;
                let mut id = None;
                for rec in events {
                    if rec.phase != frame_system::Phase::ApplyExtrinsic(index as u32) {
                        continue;
                    }
                    use runtime::RuntimeEvent as E;
                    match rec.event {
                        E::System(frame_system::Event::ExtrinsicFailed { .. }) => {
                            return Ok(json!({"cursor":h,"state":"failed"}));
                        }
                        E::System(frame_system::Event::ExtrinsicSuccess { .. }) => ok = true,
                        E::Balances(runtime::configs::AccountEvent::Transfer { from, to, amount }) => {
                            transfers.push((from, to, amount))
                        }
                        E::Offbank(offbank::Event::OffbankRegistered {
                            cid_number,
                            registrar_account_id,
                            amount,
                            ..
                        }) => {
                            if !transfers.contains(&(
                                registrar_account_id,
                                reserve_account(&cid_number),
                                amount,
                            )) {
                                return Err("登记事件缺少对应注资".into());
                            }
                            action = Some("registered");
                        }
                        E::Offbank(offbank::Event::OffbankEndpointUpdated { .. }) => {
                            action = Some("updated")
                        }
                        E::Offbank(offbank::Event::OffbankUnregistered {
                            cid_number,
                            source,
                            recipient,
                            amount,
                            ..
                        }) => {
                            let main = AccountId32::new(
                                genesis::accounts::AccountKind::InstitutionMain {
                                    cid_number: &cid_number,
                                }
                                .derive(genesis::core_const::CC58_FORMAT),
                            );
                            if source != reserve_account(&cid_number)
                                || recipient != main
                                || (amount > 0 && !transfers.contains(&(source, recipient, amount)))
                            {
                                return Err("注销事件与全额转出不符".into());
                            }
                            action = Some("closed");
                        }
                        E::Multisig(runtime::configs::PaymentEvent::PaymentRequested {
                            payment_id,
                            ..
                        }) => {
                            action = Some("requested");
                            id = Some(payment_id.to_string());
                        }
                        E::Multisig(runtime::configs::PaymentEvent::PaymentSigned {
                            payment_id,
                            ..
                        }) => {
                            action = Some("signed");
                            id = Some(payment_id.to_string());
                        }
                        E::Multisig(runtime::configs::PaymentEvent::TransferExecuted {
                            proposal_id,
                            funding_account_id,
                            beneficiary_account_id,
                            amount,
                            ..
                        }) => {
                            if !transfers.contains(&(
                                funding_account_id,
                                beneficiary_account_id,
                                amount,
                            )) {
                                return Err("提款事件缺少对应划转".into());
                            }
                            action = Some("paid");
                            id = Some(proposal_id.to_string());
                        }
                        _ => {}
                    }
                }
                if !ok || action.is_none() {
                    return Err("缺少最终执行结果".into());
                }
                return Ok(json!({"cursor":h,"state":action,"id":id}));
            }
        }
        Ok(json!({"cursor":last.max(cursor),"state":"pending"}))
    }
    // 已核销的同行和商户批次不一定保存在本地，按页回查最终事件，复用资金服务的逐笔核验。
    pub fn final_batches(
        rpc: Rpc,
        page: &mut Value,
        snapshot: &Snapshot,
        genesis: [u8; 32],
        tip: u32,
        cursor: Option<String>,
    ) -> Result<(), String> {
        let start = match cursor {
            Some(value) => value
                .parse::<u32>()
                .ok()
                .filter(|h| *h <= tip)
                .ok_or("区块游标无效")?,
            None => tip,
        };
        let end = start.saturating_sub(8);
        for h in (end + 1..=start).rev() {
            let at = rpc("chain_getBlockHash", json!([h]))?;
            let hash = at.as_str().ok_or("最终块缺失")?;
            let raw = rpc("state_getStorage", json!([events_key(), hash]))?;
            if raw.is_null() {
                continue;
            }
            let bytes = decode_hex(raw.as_str().ok_or("事件缺失")?)?;
            let events = Vec::<Record>::decode_all(&mut bytes.as_slice()).map_err(|_| "事件无效")?;
            let mut block = None;
            for record in &events {
                let runtime::RuntimeEvent::Offbank(offbank::Event::OffbankBatchSettled {
                    offbank_cid,
                    batch_seq,
                    ..
                }) = &record.event
                else {
                    continue;
                };
                if offbank_cid != &snapshot.offbank {
                    continue;
                }
                let frame_system::Phase::ApplyExtrinsic(i) = record.phase else {
                    return Err("结算索引缺失".into());
                };
                if block.is_none() {
                    block = Some(rpc("chain_getBlock", json!([hash]))?);
                }
                let value = block.as_ref().ok_or("最终块体缺失")?;
                let tx = decode_hex(
                    value["block"]["extrinsics"][i as usize]
                        .as_str()
                        .ok_or("结算交易缺失")?,
                )?;
                let selected = events
                    .iter()
                    .filter(|e| e.phase == record.phase)
                    .map(|e| &e.event)
                    .collect::<Vec<_>>();
                let proof = Execution::verify(genesis.into(), &tx, &selected)?;
                let fees = proof
                    .items
                    .iter()
                    .try_fold(0u128, |n, item| n.checked_add(item.fee))
                    .ok_or("清算收入越界")?;
                let cost = offbank::solvency::settlement_fee(fees);
                let state = if page["height"]
                    .as_str()
                    .and_then(|v| v.parse::<u32>().ok())
                    .is_some_and(|v| v >= h)
                    && page["matched"] == true
                {
                    "已核销"
                } else {
                    "已最终确认，待核对"
                };
                page["rows"]
                    .as_array_mut()
                    .ok_or("行格式错误")?
                    .push(json!([
                        batch_seq.to_string(),
                        state,
                        proof.total.to_string(),
                        wire(proof.hash),
                        wire(proof.transaction),
                        h.to_string(),
                        fees.to_string(),
                        cost.to_string()
                    ]));
            }
        }
        page["cursor"] = if end == 0 {
            Value::Null
        } else {
            json!(end.to_string())
        };
        Ok(())
    }

    /// 只返回同一最终块上仍在任、仍绑定当前扫码主钱包的岗位。
    pub async fn assignments(
        cid: &str,
        wallet: &str,
        head: &str,
        genesis: [u8; 32],
    ) -> Result<Vec<nodeon::institutions::InstitutionAssignmentView>, String> {
        let at = nodeon::chain_submit::parse_hex32(head).ok_or("最终块无效")?;
        let view = nodeon::chain_runtime::FinalizedChainView::connect_at(Some(at)).await?;
        if view.genesis() != genesis || view.hash() != at {
            return Err("链或最终块不符".into());
        }
        let parts = genesis::cid::number::parse_cid_number_parts(cid).map_err(|_| "清算行 CID 无效")?;
        let identity =
            nodeon::chain_runtime::identity_from_binding_parts(&parts.institution_code_text, Some(cid))?;
        let mut assignments =
            nodeon::institutions::fetch_active_assignments_at(&identity, &view, Some(wallet)).await?;
        assignments.retain(|row| row.account_id == wallet);
        Ok(assignments)
    }

    pub struct Payment {
        pub quote: Value,
        call: Vec<u8>,
        account: String,
        registration: [u8; 32],
    }

    /// 服务端保存的批准范围不经浏览器回填。请求绑定登录会话、钱包、登记代次和完整调用。
    pub struct Pending {
        pub expires: i64,
        pub owner: String,
        id: String,
        payment: Payment,
        nonce: u32,
        payload_hash: String,
        signing_hash: String,
    }

    impl Payment {
        pub async fn prepare(self, owner: &str) -> Result<(Value, Pending), String> {
            let material = nodeon::chain_submit::prepare_signing(&self.call, &self.account).await?;
            let now = chrono::Utc::now().timestamp();
            let expires = now + genesis::sign::QR_SIGN_REQUEST_LIFETIME_SECS as i64;
            let id = uuid::Uuid::new_v4().to_string();
            let action = nodeon::institutions::chain_action_code(self.call[0], self.call[1]);
            let qr = nodeon::qr::build_sign_request_bytes(
                &id,
                now,
                expires,
                &self.account,
                &material.payload,
                action,
            )
            .map_err(|_| "生成出款签名请求失败")?;
            let payload_hash = wire(sp_crypto_hashing::sha2_256(&material.payload));
            let request = json!({"requestId":id,"requestJson":qr,"expectedPayloadHash":payload_hash,
                "signNonce":material.nonce,"signBlockNumber":0});
            Ok((
                request,
                Pending {
                    expires,
                    owner: owner.into(),
                    id,
                    payment: self,
                    nonce: material.nonce,
                    payload_hash,
                    signing_hash: material.signing_hash_hex,
                },
            ))
        }
    }

    impl Pending {
        fn matches(&self, payment: &Payment, signed: &SignedCall, owner: &str, now: i64) -> bool {
            self.owner == owner
                && self.expires > now
                && self.id == signed.request_id
                && self.payment.call == payment.call
                && self.payment.account == payment.account
                && self.payment.registration == payment.registration
                && self.nonce == signed.sign_nonce
                && self.payload_hash == signed.expected_payload_hash
                && signed.sign_block_number == 0
        }

        /// 先核对已消费的一次性请求，签名原文由链上调用重新构造。只返回已验签交易。
        pub async fn assemble(
            self,
            payment: Payment,
            signed: SignedCall,
            owner: &str,
        ) -> Result<Vec<u8>, String> {
            if !self.matches(&payment, &signed, owner, chrono::Utc::now().timestamp()) {
                return Err("原出款请求已失效或内容不符".into());
            }
            let response =
                nodeon::qr::parse_sign_response(&signed.response_json).map_err(|_| "签名回执无效")?;
            if response.id.as_deref() != Some(&self.id)
                || response.expires_at != Some(self.expires)
                || response.body.account_id != payment.account
                || response.body.current_account_id.is_some()
            {
                return Err("回执不属于原出款请求".into());
            }
            nodeon::chain_submit::assemble_approved_call(
                &payment.call,
                &payment.account,
                &response.body.signature,
                self.nonce,
                &self.signing_hash,
            )
            .await
            .map_err(|_| "签名或链上交易条件已变更".into())
        }
    }

    pub fn transaction_hash(bytes: &[u8]) -> String {
        wire(sp_crypto_hashing::blake2_256(bytes))
    }

    #[cfg(test)]
    mod tests {
        offbank_settlement_tests!();
    }
}
