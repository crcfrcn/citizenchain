//! 只按最终块授权本机登记的清算行，提款签名和资金约束复用节点公开接口。
use nodeon::{chain_url::local_rpc as rpc, institutions::InstitutionAssignmentView, offbank};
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
    let head = offbank::finalized(rpc)?;
    let registration = offbank::registration(rpc, cid, &head)?;
    Ok(Snapshot {
        genesis: offbank::wire(chain),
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
            .block_on(offbank::assignments(cid, wallet, &self.head, self.chain))?;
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
    input: offbank::PaymentInput,
    signed: Option<offbank::SignedCall>,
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
        "/api/offbank/overview" => {
            let page: Page = serde_json::from_value(input).map_err(invalid)?;
            let funds = offbank::funds(rpc, &snapshot.head, cid, wallet, page.cursor)?;
            Ok(json!({"cid":cid,"person":actor.person,"canPay":actor.can_pay,"funds":funds}))
        }
        "/api/offbank/quote" | "/api/offbank/prepare" | "/api/offbank/submit" if actor.can_pay => {
            let p: Payment = serde_json::from_value(input).map_err(invalid)?;
            if p.signed.is_some() != path.ends_with("/submit") {
                return Err("签署阶段错误".into());
            }
            // 交易按最终任职和本次登记校验，禁止把其他机构或钱包作为请求参数送入。
            if offbank::finalized(rpc)? != snapshot.head {
                return Err("最终块变化，请重新核对".into());
            }
            let payment = offbank::payment(rpc, &snapshot.head, cid, wallet, p.input)?;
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
                let cursor = offbank::block_height(rpc, &snapshot.head)?;
                if offbank::finalized(rpc)? != snapshot.head {
                    return Err("最终块变化，请重新核对".into());
                }
                let hash = offbank::transaction_hash(&bytes);
                {
                    let mut receipts = workspace.receipts.lock().map_err(|_| "会话锁异常")?;
                    receipts.retain(|_, (_, until)| *until > now);
                    if receipts.contains_key(&hash) {
                        return Err("交易已提交，请查原单".into());
                    }
                    receipts.insert(hash.clone(), (owner.into(), now + 900));
                }
                // 广播应答中断也交回本地原哈希；只允许按原交易查最终结果。
                let accepted = rpc("author_submitExtrinsic", json!([offbank::wire(bytes)]))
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
        "/api/offbank/result" if actor.can_pay => {
            let q: ResultRequest = serde_json::from_value(input).map_err(invalid)?;
            offbank::result(rpc, Some(q.tx_hash), q.cursor)
        }
        "/api/offbank/accounts"
        | "/api/offbank/entries"
        | "/api/offbank/settlements"
        | "/api/offbank/audit" => {
            let page: Page = serde_json::from_value(input).map_err(invalid)?;
            let view = path.rsplit('/').next().ok_or("报表路径无效")?;
            let head = nodeon::chain_submit::parse_hex32(&snapshot.head).ok_or("最终块无效")?;
            let bank = offbank::Snapshot::read(rpc, &snapshot.head, cid)?;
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
                offbank::final_batches(
                    rpc,
                    &mut report,
                    &bank,
                    snapshot.chain,
                    offbank::block_height(rpc, &snapshot.head)?,
                    page.cursor,
                )?;
            }
            Ok(report)
        }
        _ => Err("无权执行该操作".into()),
    }
}

#[cfg(test)]
#[test]
fn foreign_institution_is_rejected_before_query() {
    let snapshot = Snapshot {
        genesis: offbank::wire([1; 32]),
        chain: [1; 32],
        cid: "bank".into(),
        registration: offbank::wire([2; 32]),
        head: offbank::wire([3; 32]),
    };
    assert!(snapshot.actor("foreign", "wallet").is_err());
}
