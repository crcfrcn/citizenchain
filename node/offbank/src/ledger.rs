//! 单个清算行的持久账本。钱包即账号，所有金额均为整数分。
//! 最终块、资金、流水及凭据在同一事务提交。锁顺序始终为进度行、账户、请求。
use codec::{DecodeAll, Encode};
use offbank::{InstitutionCidNumber, Item, Recipient, batch_item::{Allocation, AllocationIndex, allocation_hash, settlement_hash}};
use std::collections::BTreeMap;
use onpsql::Pool;
use postgres::Transaction;
use qr_protocol::sign::mandate::{Authorization, Cancellation};
use sp_core::H256;
use sp_runtime::AccountId32;

type Result<T> = std::result::Result<T, String>;
pub(crate) type Event = offbank::Event<runtime::Runtime>;

fn sql(e: postgres::Error) -> String {
    format!(
        "清算账本操作失败({})",
        e.code().map_or("database", |c| c.code())
    )
}

pub(crate) struct OffbankLedger {
    pool: Pool,
    pub offbank: InstitutionCidNumber,
    pub genesis: H256,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Head {
    pub height: u32,
    pub hash: H256,
}

#[derive(Debug, PartialEq)]
pub(crate) struct Balance {
    pub available: u128,
    pub frozen: u128,
    pub deposit: u64,
    pub withdrawal: u64,
}

pub(crate) type Groups = BTreeMap<InstitutionCidNumber, Vec<Allocation>>;

use onapp_offbank::operations::settlement::{reserve_account, wire};

pub(crate) struct Batch {
    pub seq: u64,
    pub hash: H256,
    pub items: Vec<Item>,
    pub groups: Groups,
    pub index: Vec<AllocationIndex>,
}

impl Batch {
    fn build(genesis:H256, offbank:&InstitutionCidNumber, seq:u64, items:Vec<Item>, mut groups:Groups)->Self {
        let index=groups.iter_mut().map(|(target,rows)|{
            rows.sort_by(|x,y|(&x.1,x.0).cmp(&(&y.1,y.0)));
            (target.clone(),allocation_hash(genesis,offbank,seq,target,rows))
        }).collect::<Vec<_>>();
        let hash=settlement_hash(&items,&index);
        Self{seq,hash,items,groups,index}
    }
}

fn account(tx: &mut Transaction, user: &AccountId32) -> Result<Balance> {
    let row = tx
        .query_one(
            "SELECT available_fen::text,frozen_fen::text,deposit_id::text,withdraw_id::text
        FROM accounts WHERE account_id=$1 FOR UPDATE",
            &[&<AccountId32 as AsRef<[u8]>>::as_ref(user)],
        )
        .map_err(sql)?;
    Ok(Balance {
        available: row.get::<_, String>(0).parse().map_err(|_| "可用额无效")?,
        frozen: row.get::<_, String>(1).parse().map_err(|_| "冻结额无效")?,
        deposit: row
            .get::<_, String>(2)
            .parse()
            .map_err(|_| "充值序号无效")?,
        withdrawal: row
            .get::<_, String>(3)
            .parse()
            .map_err(|_| "提现序号无效")?,
    })
}

impl OffbankLedger {
    /// 新库只能从无存量负债的已核验最终块起步。恢复旧库必须核对创世和归属。
    pub fn open(
        pool: Pool,
        offbank: InstitutionCidNumber,
        genesis: H256,
        head: Head,
        seq: u64,
        empty: bool,
    ) -> Result<Self> {
        pool.with_client(|db| {
            let mut tx = db.transaction().map_err(sql)?;
            tx.query_one("SELECT pg_advisory_xact_lock(hashtextextended(current_database(),0))",&[]).map_err(sql)?;
            // 首次建库与损坏恢复必须分开，禁止在残缺账本上补建空表。
            let layout = tx.query_one("SELECT count(*), count(*) FILTER (WHERE tablename IN
                ('checkpoints','accounts','entries','holds','settlements','requests','challenges','mandates'))
                FROM pg_tables WHERE schemaname=current_schema()", &[]).map_err(sql)?;
            let present: i64 = layout.get(0);
            if present != 0 && (present != 8 || layout.get::<_,i64>(1) != 8) { return Err("清算账本缺表，必须恢复完整账本".into()); }
            tx.batch_execute("
            CREATE TABLE IF NOT EXISTS checkpoints (
              chain_hash bytea PRIMARY KEY, offbank_cid bytea NOT NULL, block_height bigint NOT NULL,
              block_hash bytea NOT NULL, batch_seq numeric(20) NOT NULL);
            CREATE TABLE IF NOT EXISTS accounts (
              account_id bytea PRIMARY KEY CHECK(octet_length(account_id)=32),
              available_fen numeric(39) NOT NULL DEFAULT 0 CHECK(available_fen>=0),
              frozen_fen numeric(39) NOT NULL DEFAULT 0 CHECK(frozen_fen>=0),
              deposit_id numeric(20) NOT NULL DEFAULT 0, withdraw_id numeric(20) NOT NULL DEFAULT 0);
            CREATE TABLE IF NOT EXISTS entries (
              block_height bigint NOT NULL, event_index bigint NOT NULL,
              account_id bytea NOT NULL REFERENCES accounts ON DELETE CASCADE,
              amount_fen numeric(39) NOT NULL, PRIMARY KEY(block_height,event_index));
            CREATE TABLE IF NOT EXISTS holds (
              account_id bytea PRIMARY KEY REFERENCES accounts ON DELETE CASCADE,
              proof_hash bytea NOT NULL, valid_until bigint NOT NULL, amount_fen numeric(39),
              fee_limit numeric(39) NOT NULL, withdraw_id numeric(20) NOT NULL);
            CREATE TABLE IF NOT EXISTS settlements (
              batch_seq numeric(20) PRIMARY KEY, batch_hash bytea UNIQUE NOT NULL,
              batch_data bytea NOT NULL, transaction_hash bytea, total_debit numeric(39) NOT NULL);
            CREATE TABLE IF NOT EXISTS requests (
              request_hash bytea PRIMARY KEY, account_id bytea NOT NULL REFERENCES accounts ON DELETE CASCADE,
              item_data bytea NOT NULL, total_debit numeric(39) NOT NULL CHECK(total_debit>0),
              batch_seq numeric(20) REFERENCES settlements, request_state text NOT NULL,
              authorization_id bytea, request_id text, paid_at bigint, signed_proof bytea);
            CREATE INDEX IF NOT EXISTS byaccount ON requests(account_id, request_state);
            CREATE INDEX IF NOT EXISTS bypending ON requests(request_hash) WHERE request_state='pending';
            CREATE INDEX IF NOT EXISTS byentry ON entries(account_id);
            CREATE TABLE IF NOT EXISTS challenges(
              authorization_id bytea PRIMARY KEY, account_id bytea NOT NULL REFERENCES accounts ON DELETE CASCADE,
              valid_until bigint NOT NULL);
            CREATE INDEX IF NOT EXISTS byexpiration ON challenges(valid_until);
            CREATE TABLE IF NOT EXISTS mandates(
              authorization_id bytea PRIMARY KEY, account_id bytea NOT NULL REFERENCES accounts ON DELETE CASCADE,
              authorization_data bytea NOT NULL, signed_proof bytea NOT NULL, closed_at bigint);
            CREATE INDEX IF NOT EXISTS bywallet ON mandates(account_id) WHERE closed_at IS NULL;").map_err(sql)?;
            // 旧挑战只有授权用途。已有回执保留原哈希，跨主体同号的旧记录须人工对账。
            tx.batch_execute("
                ALTER TABLE settlements ADD COLUMN IF NOT EXISTS batch_rows bytea NOT NULL DEFAULT decode('00','hex');
                ALTER TABLE settlements ADD COLUMN IF NOT EXISTS signed_data bytea;
                ALTER TABLE settlements ADD COLUMN IF NOT EXISTS final_height bigint;
                ALTER TABLE requests ADD COLUMN IF NOT EXISTS source_offbank bytea;
                ALTER TABLE requests ADD COLUMN IF NOT EXISTS source_seq numeric(20);
                ALTER TABLE requests ADD COLUMN IF NOT EXISTS source_hash bytea;
                CREATE INDEX IF NOT EXISTS byincoming ON requests(source_offbank,source_seq);
                ALTER TABLE entries ADD COLUMN IF NOT EXISTS other_offbank text;
                ALTER TABLE holds ADD COLUMN IF NOT EXISTS proof_data bytea;
                ALTER TABLE holds ADD COLUMN IF NOT EXISTS outer_nonce bigint;
                ALTER TABLE requests ADD COLUMN IF NOT EXISTS payment_data bytea;
                ALTER TABLE requests ADD COLUMN IF NOT EXISTS fee_due numeric(39) NOT NULL DEFAULT 0;
                ALTER TABLE entries ADD COLUMN IF NOT EXISTS entry_id bigint GENERATED ALWAYS AS IDENTITY;
                ALTER TABLE entries ADD COLUMN IF NOT EXISTS entry_type text;
                ALTER TABLE entries ADD COLUMN IF NOT EXISTS posted_at bigint;
                ALTER TABLE entries ADD COLUMN IF NOT EXISTS fee_fen numeric(39) NOT NULL DEFAULT 0;
                ALTER TABLE entries ADD COLUMN IF NOT EXISTS request_id text;
                ALTER TABLE entries ADD COLUMN IF NOT EXISTS receipt_id text;
                ALTER TABLE entries ADD COLUMN IF NOT EXISTS other_account bytea;
                CREATE INDEX IF NOT EXISTS byhistory ON entries(account_id,posted_at DESC,entry_id DESC);
                ALTER TABLE challenges ADD COLUMN IF NOT EXISTS action_code smallint NOT NULL DEFAULT 33;
                ALTER TABLE challenges ALTER COLUMN action_code DROP DEFAULT;
                ALTER TABLE mandates ADD COLUMN IF NOT EXISTS request_id text;
                ALTER TABLE mandates ADD COLUMN IF NOT EXISTS created_at bigint;
                CREATE UNIQUE INDEX IF NOT EXISTS byrequest ON requests(request_id);
                CREATE UNIQUE INDEX IF NOT EXISTS byauthorization ON mandates(request_id);
                DROP INDEX IF EXISTS bytransfer;
                CREATE INDEX IF NOT EXISTS bychallenge ON challenges(account_id);
            ").map_err(sql)?;
            tx.prepare("SELECT block_height,block_hash,batch_seq FROM checkpoints LIMIT 0").map_err(sql)?;
            tx.prepare("SELECT account_id,available_fen,frozen_fen,deposit_id,withdraw_id FROM accounts LIMIT 0").map_err(sql)?;
            tx.prepare("SELECT account_id,amount_fen,block_height,event_index FROM entries LIMIT 0").map_err(sql)?;
            tx.prepare("SELECT account_id,proof_hash,valid_until,amount_fen,fee_limit,withdraw_id FROM holds LIMIT 0").map_err(sql)?;
            tx.prepare("SELECT batch_seq,batch_hash,batch_data,transaction_hash,total_debit FROM settlements LIMIT 0").map_err(sql)?;
            tx.prepare("SELECT request_hash,account_id,item_data,total_debit,batch_seq,request_state,authorization_id,request_id,paid_at,signed_proof FROM requests LIMIT 0").map_err(sql)?;
            tx.prepare("SELECT authorization_id,account_id,valid_until,action_code FROM challenges LIMIT 0").map_err(sql)?;
            // 结构不匹配时拒绝启动，禁止静默覆盖或丢弃既有资金记录。
            tx.prepare("SELECT authorization_id,account_id,authorization_data,signed_proof,closed_at,request_id,created_at FROM mandates LIMIT 0").map_err(sql)?;
            // 销户依赖这些外键原子清理。缺失时不能仅凭表名正确放行。
            let cascade_count: i64 = tx.query_one("SELECT count(DISTINCT conrelid) FROM pg_constraint
                WHERE contype='f' AND confdeltype='c' AND confrelid='accounts'::regclass
                  AND conrelid IN ('entries'::regclass,'holds'::regclass,'requests'::regclass,
                                   'challenges'::regclass,'mandates'::regclass)
                  AND convalidated AND conkey=ARRAY[(SELECT attnum FROM pg_attribute
                      WHERE attrelid=conrelid AND attname='account_id')]", &[]).map_err(sql)?.get(0);
            if cascade_count != 5 { return Err("销户关联约束不完整".into()); }
            if tx.query_one("SELECT EXISTS(SELECT FROM requests WHERE request_state NOT IN ('pending','settled','internal','reserved','staged','credited','insufficient','initial','overfee')
                    OR (request_state='settled' AND batch_seq IS NOT NULL))
                OR EXISTS(SELECT FROM accounts a LEFT JOIN holds h USING(account_id)
                    WHERE a.frozen_fen <> COALESCE(h.amount_fen,0)+COALESCE(h.fee_limit,0))",
                &[]).map_err(sql)?.get::<_,bool>(0) {
                return Err("冻结金额或请求状态损坏".into());
            }
            let rows = tx.query("SELECT chain_hash,offbank_cid FROM checkpoints",&[]).map_err(sql)?;
            if rows.is_empty() {
                if present != 0 || !empty || tx.query_one("SELECT EXISTS(SELECT FROM accounts) OR EXISTS(SELECT FROM settlements)", &[]).map_err(sql)?.get::<_,bool>(0) {
                    return Err("已有资金或账户，必须先恢复并核验本行账本".into());
                }
                tx.execute("INSERT INTO checkpoints VALUES($1,$2,$3,$4,$5::text::numeric)",
                    &[&genesis.as_bytes(),&offbank.as_slice(),&i64::from(head.height),&head.hash.as_bytes(),&seq.to_string()]).map_err(sql)?;
            } else if rows.len()!=1 || rows[0].get::<_,Vec<u8>>(0)!=genesis.as_bytes()
                || rows[0].get::<_,Vec<u8>>(1)!=offbank.as_slice() {
                return Err("账本所属链或银行不符".into());
            }
            tx.commit().map_err(sql)
        })?;
        Ok(Self {
            pool,
            offbank,
            genesis,
        })
    }

    fn transaction<R: Send>(
        &self,
        write: bool,
        f: impl FnOnce(&mut Transaction, Head) -> Result<R> + Send,
    ) -> Result<R> {
        self.pool.with_client(|db| {
            let mut tx=db.transaction().map_err(sql)?;
            let query = if write { "SELECT block_height,block_hash FROM checkpoints WHERE chain_hash=$1 AND offbank_cid=$2 FOR UPDATE" }
                else { "SELECT block_height,block_hash FROM checkpoints WHERE chain_hash=$1 AND offbank_cid=$2 FOR SHARE" };
            let row=tx.query_one(query,&[&self.genesis.as_bytes(),&self.offbank.as_slice()]).map_err(sql)?;
            let hash: [u8;32]=row.get::<_,Vec<u8>>(1).try_into().map_err(|_|"最终块哈希损坏")?;
            let head=Head { height:row.get::<_,i64>(0).try_into().map_err(|_|"最终高度损坏")?, hash:H256::from(hash) };
            let value=f(&mut tx,head)?;
            tx.commit().map_err(sql)?;
            Ok(value)
        })
    }

    /// 在同一只读快照核对本行最终块、历史批次、户数和所有未决项目。
    pub(crate) fn check_exit(
        pool: &Pool,
        offbank: &[u8],
        genesis: H256,
        hash: H256,
        seq: u64,
    ) -> Result<()> {
        pool.with_client(|db| {
            let row=db.query_one("SELECT chain_hash,offbank_cid,block_hash,batch_seq::text,
                EXISTS(SELECT FROM accounts) OR EXISTS(SELECT FROM entries) OR EXISTS(SELECT FROM holds) OR EXISTS(SELECT FROM challenges)
                OR EXISTS(SELECT FROM mandates WHERE closed_at IS NULL)
                OR EXISTS(SELECT FROM requests WHERE request_state IN ('pending','reserved','staged') OR fee_due>0)
                OR EXISTS(SELECT FROM settlements WHERE final_height IS NULL)
                FROM checkpoints",&[]).map_err(sql)?;
            if row.get::<_,Vec<u8>>(0)!=genesis.as_bytes() || row.get::<_,Vec<u8>>(1)!=offbank ||
               row.get::<_,Vec<u8>>(2)!=hash.as_bytes() || row.get::<_,String>(3)!=seq.to_string() {
                return Err("注销账本与最终块不一致".into());
            }
            if row.get::<_,bool>(4){return Err("仍有开户、冻结、授权或未结算资金".into());}
            Ok(())
        })
    }

    pub fn head(&self) -> Result<Head> {
        self.transaction(false, |_, head| Ok(head))
    }

    pub fn balance(&self, at: Head, user: &AccountId32) -> Result<Balance> {
        self.transaction(false, |tx, head| {
            if at != head {
                return Err("最终块尚未对齐".into());
            }
            let mut balance=account(tx,user)?;
            let held=tx.query_one("SELECT COALESCE(SUM(total_debit),0)::text FROM requests WHERE account_id=$1 AND request_state='reserved'",
                &[&<AccountId32 as AsRef<[u8]>>::as_ref(user)]).map_err(sql)?.get::<_,String>(0).parse::<u128>().map_err(|_|"预留金额损坏")?;
            balance.frozen=balance.frozen.checked_add(held).ok_or("冻结金额越界")?;
            Ok(balance)
        })
    }

    /// 在同一进度锁内同时核对户数、已结算序号与总负债，零余额账户也不能遗漏。
    pub(crate) fn reconcile(&self, at: Head, accounts: u64, seq: u64, liability: u128) -> Result<()> {
        self.transaction(true, |tx, head| {
            if at != head {
                return Err("最终块尚未对齐".into());
            }
            Self::audit(tx, accounts, seq, liability)
        })
    }

    fn audit(tx: &mut Transaction, accounts: u64, seq: u64, liability: u128) -> Result<()> {
        let row = tx
            .query_one(
                "SELECT (SELECT count(*) FROM accounts),batch_seq::text FROM checkpoints",
                &[],
            )
            .map_err(sql)?;
        if u64::try_from(row.get::<_, i64>(0)).ok() != Some(accounts)
            || row.get::<_, String>(1) != seq.to_string()
            || onpsql::institution::offbank_liability(tx)? != liability
        {
            return Err("清算行户数、批次或负债与最终块不符".into());
        }
        Ok(())
    }

    #[cfg(test)]
    pub fn total(&self, at: Head) -> Result<u128> {
        self.transaction(true,|tx,head| {
            if at!=head { return Err("账本进度已变更".into()); }
            onpsql::institution::offbank_liability(tx)
        })
    }


    pub(crate) fn pending_proof(&self, at: Head, user: &AccountId32, amount: Option<u128>) -> Result<Option<(u32,Vec<u8>)>> {
        self.transaction(false, |tx, head| {
            if at != head {return Err("最终块尚未对齐".into());}
            let id: &[u8] = user.as_ref();
            let Some(row) = tx.query_opt("SELECT outer_nonce,proof_data,amount_fen::text FROM holds WHERE account_id=$1",
                &[&id]).map_err(sql)? else {return Ok(None)};
            if row.get::<_,Option<String>>(2) != amount.map(|n|n.to_string()) {return Err("本行已有未决确认".into());}
            let nonce = row.get::<_,Option<i64>>(0).and_then(|v|u32::try_from(v).ok()).ok_or("原确认待核对")?;
            let raw=row.get::<_,Option<Vec<u8>>>(1).ok_or("原确认待核对")?;
            let approval=offbank::Approval::<u32>::decode_all(&mut raw.as_slice()).map_err(|_|"原确认待核对")?;
            if approval.encode()!=raw || runtime::extrinsic::signature_parts(&approval.signature).is_err() {
                return Err("原确认待核对".into());
            }
            Ok(Some((nonce,raw)))
        })
    }

    #[cfg(test)]
    pub fn freeze(&self, at:Head,user:&AccountId32,amount:Option<u128>,proof:&offbank::Approval<u32>,digest:&[u8;32])->Result<()> {
        self.reserve(at,user,amount,proof,digest,0)
    }

    pub(crate) fn reserve(
        &self,
        at: Head,
        user: &AccountId32,
        amount: Option<u128>,
        proof: &offbank::Approval<u32>,
        digest: &[u8; 32],
        nonce: u32,
    ) -> Result<()> {
        let id: &[u8] = user.as_ref();
        self.transaction(false,|tx,head| {
            if head!=at || proof.expires_at<=head.height {return Err("确认高度已失效".into());}
            let balance=account(tx,user)?;
            if let Some(row)=tx.query_opt("SELECT proof_hash FROM holds WHERE account_id=$1",&[&id]).map_err(sql)? {
                return if row.get::<_,Vec<u8>>(0)==digest {Ok(())} else {Err("本行已有未决确认".into())};
            }
            if balance.deposit!=proof.deposit_id || balance.withdrawal.checked_add(u64::from(amount.is_some()))!=Some(proof.withdraw_id) {
                return Err("本行账户序号不符".into());
            }
            let debit=amount.unwrap_or_default().checked_add(proof.max_fee).ok_or("金额溢出")?;
            if let Some(value)=amount {
                if value==0 || debit>balance.available { return Err("提现金额无效或可用额不足".into()); }
            } else if debit!=0 || balance.available!=0 || balance.frozen!=0 ||
                tx.query_one("SELECT EXISTS(SELECT FROM requests WHERE account_id=$1 AND (request_state IN ('pending','reserved','staged') OR (request_state='internal' AND fee_due>0)))
                    OR EXISTS(SELECT FROM mandates WHERE account_id=$1 AND closed_at IS NULL)", &[&id]).map_err(sql)?.get::<_,bool>(0) {
                return Err("余额、授权或在途资金未结清".into());
            }
            if amount.is_none() {
                // 锁定销户后撤除所有尚未使用的挑战，失败或重开均须重新取得。
                tx.execute("DELETE FROM challenges WHERE account_id=$1", &[&id]).map_err(sql)?;
            }
            tx.execute("UPDATE accounts SET available_fen=available_fen-$2::text::numeric,frozen_fen=$2::text::numeric WHERE account_id=$1",
                &[&id,&debit.to_string()]).map_err(sql)?;
            tx.execute("INSERT INTO holds(account_id,proof_hash,valid_until,amount_fen,fee_limit,withdraw_id,proof_data,outer_nonce) VALUES($1,$2,$3,$4::text::numeric,$5::text::numeric,$6::text::numeric,$7,$8)",
                &[&id,&&digest[..],&i64::from(proof.expires_at),&amount.map(|a|a.to_string()),&proof.max_fee.to_string(),&proof.withdraw_id.to_string(),&proof.encode(),&i64::from(nonce)]).map_err(sql)?;
            if amount.is_some() { movement(tx,head,user,"freeze",debit,0,None,None,None)?; }
            Ok(())
        })
    }

    // 扣款和提现共用账户行锁，资金回执与待结算流水在调用事务中一并提交。
    fn debit(tx: &mut Transaction, user: &AccountId32, request: H256, item: Item) -> Result<()> {
        let id: &[u8] = user.as_ref();
        let balance = account(tx, user)?;
        let debit = item.amount.checked_add(item.fee).ok_or("金额溢出")?;
        if let Some(row) = tx
            .query_opt(
                "SELECT account_id,item_data FROM requests WHERE request_hash=$1",
                &[&request.as_bytes()],
            )
            .map_err(sql)?
        {
            return if row.get::<_, Vec<u8>>(0) == id && row.get::<_, Vec<u8>>(1) == item.encode() {
                Ok(())
            } else {
                Err("请求号冲突".into())
            };
        }
        if debit > balance.available
            || tx
                .query_opt(
                    "SELECT 1 FROM holds WHERE account_id=$1 AND amount_fen IS NULL",
                    &[&id],
                )
                .map_err(sql)?
                .is_some()
        {
            return Err("可用额不足或正在销户".into());
        }
        tx.execute(
            "INSERT INTO requests(request_hash,account_id,item_data,total_debit,batch_seq,request_state) VALUES($1,$2,$3,$4::text::numeric,NULL,'pending')",
            &[&request.as_bytes(), &id, &item.encode(), &debit.to_string()],
        )
        .map_err(sql)?;
        tx.execute(
            "UPDATE accounts SET available_fen=available_fen-$2::text::numeric WHERE account_id=$1",
            &[&id, &debit.to_string()],
        )
        .map_err(sql)?;
        Ok(())
    }

    pub fn has_pending(&self) -> Result<bool> {
        self.transaction(false, |tx, _| {
            Ok(tx
                .query_one(
                    "SELECT EXISTS(SELECT FROM requests WHERE request_state IN ('pending','reserved') OR (request_state='internal' AND fee_due>0))",
                    &[],
                )
                .map_err(sql)?
                .get(0))
        })
    }

    /// 原请求按哈希加锁。首次打包、恢复和最终核销只用这一套逐笔校验与归并规则。
    /// 锁定后最多 128 条，多出一条也说明批次损坏，禁止按合计相等直接核销。
    fn collect(
        &self,
        tx: &mut Transaction,
        seq: u64,
        locked: bool,
        max: usize,
        submitted: bool,
    ) -> Result<Option<(Batch, u128, Vec<Vec<u8>>)>> {
        let filter = if locked {
            "r.batch_seq=$1::text::numeric ORDER BY r.request_hash LIMIT 129 FOR UPDATE OF r"
        } else {
            "r.batch_seq IS NULL AND (r.request_state IN ('pending','reserved') OR
             (r.request_state='internal' AND r.fee_due>0)) ORDER BY r.request_hash LIMIT 128 FOR UPDATE OF r"
        };
        let statement=format!("SELECT r.request_hash,r.item_data,r.total_debit::text,r.request_state,
            r.fee_due::text,r.payment_data,r.account_id,r.request_id,r.authorization_id,m.authorization_data,
            CASE WHEN r.authorization_id IS NULL THEN octet_length(r.signed_proof)
                 ELSE octet_length(m.signed_proof) END
            FROM requests r LEFT JOIN mandates m ON m.authorization_id=r.authorization_id
              AND m.account_id=r.account_id WHERE {filter}");
        let rows = if locked {
            tx.query(&statement, &[&seq.to_string()])
        } else {
            tx.query(&statement, &[])
        }
        .map_err(sql)?;
        if rows.is_empty() && !locked {
            return Ok(None);
        }
        if rows.is_empty() || rows.len() > 128 {
            return Err("批次请求数量不符".into());
        }
        let mut items = BTreeMap::new();
        let mut groups = Groups::new();
        let mut keys = Vec::new();
        let mut total = 0u128;
        let source = reserve_account(&self.offbank);
        let delivery_limit = crate::submitter::delivery_limit();
        for row in rows {
            if !locked && keys.len() >= delivery_limit { break; }
            if !matches!(row.get::<_, Option<i32>>(10), Some(1..=8192)) {
                return Err("缺少原付款签名依据".into());
            }
            let key: Vec<u8> = row.get(0);
            let encoded: Vec<u8> = row.get(1);
            let charged: u128 = row
                .get::<_, String>(2)
                .parse()
                .map_err(|_| "扣款金额越界")?;
            let state: String = row.get(3);
            let due: u128 = row
                .get::<_, String>(4)
                .parse()
                .map_err(|_| "待结费用越界")?;
            let payer: Vec<u8> = row.get(6);
            let id = row
                .get::<_, Option<String>>(7)
                .filter(|s| valid_request(s))
                .ok_or("原请求号无效")?;
            let auth: Option<Vec<u8>> = row.get(8);
            let item = if let Some(auth) = auth {
                let bytes = row.get::<_, Option<Vec<u8>>>(9).ok_or("缺少原授权")?;
                let a = Authorization::parse(&bytes).map_err(|_| "原授权损坏")?;
                let item = Item::decode_all(&mut encoded.as_slice()).map_err(|_| "商户应付损坏")?;
                // 撤销只阻止新扣款，已入账的原请求按受理时的条款结算。
                if state != "pending"
                    || due != 0
                    || auth != a.authorization_id
                    || payer != a.payer_account_id
                    || self.genesis.0 != a.genesis_hash
                    || self.offbank.as_slice() != a.offbank_cid
                    || key != payment_key(&a, &id).as_bytes()
                    || item.recipient_subject != subject(&a)?
                    || item.recipient_account_id != AccountId32::new(a.recipient_account_id)
                    || item.amount != a.amount
                    || item.fee > a.max_fee
                    || item.amount.checked_add(item.fee) != Some(charged)
                {
                    return Err("商户应付与原授权不符".into());
                }
                item
            } else {
                let raw = row.get::<_, Option<Vec<u8>>>(5).ok_or("缺少付款原文")?;
                let pay =
                    qr_protocol::sign::mandate::OffbankPay::parse(&raw).map_err(|_| "付款原文损坏")?;
                let fee = charged.checked_sub(pay.amount).ok_or("扣款少于付款本金")?;
                if pay.genesis_hash != self.genesis.0
                    || pay.offbank_cid != self.offbank.as_slice()
                    || payer != pay.payer_account_id
                    || id != hex::encode(pay.request_id)
                    || fee > pay.max_fee
                    || key
                        != sp_io::hashing::blake2_256(&(pay.genesis_hash, &pay.offbank_cid, &id).encode())
                {
                    return Err("付款流水与原请求不符".into());
                }
                if pay.recipient_offbank_cid == pay.offbank_cid {
                    if state != "internal" || due == 0 || due != fee || raw != encoded {
                        return Err("同行待结费用不符".into());
                    }
                    Item {
                        recipient_subject: Recipient::Institution(self.offbank.clone()),
                        recipient_account_id: source.clone(),
                        amount: 0,
                        fee,
                    }
                } else {
                    let item = Item::decode_all(&mut encoded.as_slice()).map_err(|_| "跨行应付损坏")?;
                    let Recipient::Offbank(target) = &item.recipient_subject else {
                        return Err("缺少收款行".into());
                    };
                    if state != if submitted { "pending" } else { "reserved" }
                        || due != 0
                        || target.as_slice() != pay.recipient_offbank_cid
                        || item.amount != pay.amount
                        || item.fee != fee
                        || item.recipient_account_id != reserve_account(target)
                    {
                        return Err("跨行明细不匹配".into());
                    }
                    if !items.contains_key(&item.recipient_account_id) && items.len() >= max {
                        break;
                    }
                    groups.entry(target.clone()).or_default().push((
                        pay.request_id,
                        pay.recipient_account_id.into(),
                        pay.amount,
                    ));
                    item
                }
            };
            if !items.contains_key(&item.recipient_account_id) && items.len() >= max {
                break;
            }
            if !offbank::settlement::valid_item(&self.offbank, &source, &item) {
                return Err("结算项目与清算账户不符".into());
            }
            total = total
                .checked_add(item.amount)
                .and_then(|n| n.checked_add(item.fee))
                .ok_or("批次金额溢出")?;
            let entry = items
                .entry(item.recipient_account_id.clone())
                .or_insert_with(|| Item {
                    amount: 0,
                    fee: 0,
                    ..item.clone()
                });
            if entry.recipient_subject != item.recipient_subject {
                return Err("同一地址收款主体不一致".into());
            }
            entry.amount = entry
                .amount
                .checked_add(item.amount)
                .ok_or("本金汇总越界")?;
            entry.fee = entry.fee.checked_add(item.fee).ok_or("费用汇总越界")?;
            keys.push(key);
        }
        Ok(Some((
            Batch::build(
                self.genesis,
                &self.offbank,
                seq,
                items.into_values().collect(),
                groups,
            ),
            total,
            keys,
        )))
    }

    /// 逐项重建存档，核对每个收款人、费用、跨行分配和摘要。金额相等不能代替内容相等。
    fn locked_batch(&self, tx: &mut Transaction, seq: u64, submitted: bool) -> Result<(Batch, usize)> {
        let row=tx.query_one("SELECT batch_hash,batch_data,batch_rows,total_debit::text FROM settlements
            WHERE batch_seq=$1::text::numeric AND final_height IS NULL AND (transaction_hash IS NOT NULL)=$2 FOR UPDATE",
            &[&seq.to_string(),&submitted]).map_err(sql)?;
        let (batch, total, keys) = self
            .collect(tx, seq, true, 128, submitted)?
            .ok_or("缺少原始资金请求")?;
        if row.get::<_, Vec<u8>>(0) != batch.hash.as_bytes()
            || row.get::<_, Vec<u8>>(1) != batch.items.encode()
            || row.get::<_, Vec<u8>>(2) != batch.groups.encode()
            || row.get::<_, String>(3) != total.to_string()
        {
            return Err("原始资金请求与锁定批次不一致".into());
        }
        Ok((batch, keys.len()))
    }

    pub fn prepare_batch(&self, at: Head, max: usize, capital: u128) -> Result<Option<Batch>> {
        self.transaction(true,|tx,head|{
            if at!=head {return Err("待同步".into());}
            if max==0 {return Err("批次上限为零".into());}
            let seq=tx.query_one("SELECT (batch_seq+1)::text FROM checkpoints",&[]).map_err(sql)?
                .get::<_,String>(0).parse::<u64>().map_err(|_|"批次序号越界")?;
            let result=if let Some(row)=tx.query_opt("SELECT batch_seq::text,transaction_hash IS NOT NULL
                FROM settlements WHERE final_height IS NULL FOR UPDATE",&[]).map_err(sql)?{
                if row.get::<_,String>(0)!=seq.to_string(){return Err("批次序号断档".into());}
                if row.get::<_,bool>(1){return Ok(None);}
                let (batch,_)=self.locked_batch(tx,seq,false)?;
                if batch.items.len()>max {return Err("原批次超出预算".into());}
                batch
            }else{
                let Some((batch,total,keys))=self.collect(tx,seq,false,max.min(128),false)? else{return Ok(None)};
                tx.execute("INSERT INTO settlements(batch_seq,batch_hash,batch_data,total_debit,batch_rows)
                    VALUES($1::text::numeric,$2,$3,$4::text::numeric,$5)",
                    &[&seq.to_string(),&batch.hash.as_bytes(),&batch.items.encode(),&total.to_string(),&batch.groups.encode()]).map_err(sql)?;
                for key in keys {
                    if tx.execute("UPDATE requests SET batch_seq=$1::text::numeric WHERE request_hash=$2 AND batch_seq IS NULL",
                        &[&seq.to_string(),&key]).map_err(sql)?!=1{return Err("资金请求锁定失败".into());}
                }
                batch
            };
            let income=result.items.iter().try_fold(0u128,|n,i|n.checked_add(i.fee)).ok_or("清算收入越界")?;
            if !offbank::solvency::can_settle(capital,income){return Err("自有资金不足以支付链上费".into());}
            Ok(Some(result))
        })
    }

    /// 把已签摘要与锁定流水再次比对，防止签署及网络交付期间批次或最终块发生变化。
    pub fn submitted(&self, at: Head, seq: u64, digest: H256, hash: H256) -> Result<()> {
        self.transaction(true,|tx,head|{
            if head!=at {return Err("提交前账本进度已变化".into());}
            let (batch,_)=self.locked_batch(tx,seq,false)?;
            if batch.hash!=digest {return Err("提交摘要与锁定批次不符".into());}
            if tx.execute("UPDATE settlements SET transaction_hash=$1 WHERE batch_seq=$2::text::numeric AND transaction_hash IS NULL",
                &[&hash.as_bytes(),&seq.to_string()]).map_err(sql)?!=1 {return Err("批次已提交或不存在".into());}
            // 全部目标行确认预留后，冻结转在途扣款，与原哈希一次提交。
            for row in tx.query("UPDATE requests SET request_state='pending',paid_at=(extract(epoch from clock_timestamp())*1000)::bigint
                WHERE batch_seq=$1::text::numeric AND request_state='reserved'
                RETURNING payment_data,request_hash,total_debit::text",&[&seq.to_string()]).map_err(sql)? {
                let pay=qr_protocol::sign::mandate::OffbankPay::parse(&row.get::<_,Vec<u8>>(0)).map_err(|_|"跨行明细损坏")?;
                let receipt=hex::encode(row.get::<_,Vec<u8>>(1));
                let debit=row.get::<_,String>(2).parse::<u128>().map_err(|_|"预留金额损坏")?;
                let fee=debit.checked_sub(pay.amount).ok_or("跨行费用损坏")?;
                let payer=AccountId32::from(pay.payer_account_id);
                movement(tx,head,&payer,"debit",pay.amount,fee,Some(&hex::encode(pay.request_id)),Some(&receipt),Some(&pay.recipient_account_id))?;
                tx.execute("UPDATE entries SET other_offbank=$1 WHERE receipt_id=$2 AND entry_type='debit'",
                    &[&std::str::from_utf8(&pay.recipient_offbank_cid).map_err(|_|"银行无效")?,&receipt]).map_err(sql)?;
            }
            Ok(())
        })
    }

    pub(crate) fn pending_hash(&self) -> Result<Option<H256>> {
        self.transaction(false,|tx,_|{
            let row=tx.query_opt("SELECT transaction_hash FROM settlements WHERE final_height IS NULL AND transaction_hash IS NOT NULL",&[]).map_err(sql)?;
            row.map(|r|H256::decode_all(&mut r.get::<_,Vec<u8>>(0).as_slice()).map_err(|_|"原交易哈希损坏".into())).transpose()
        })
    }

    // 非结算用例不提供交易证据，裸结算事件仍会被拒绝。
    #[cfg(test)]
    pub fn finalize(&self, next: Head, parent: H256, events: &[Event]) -> Result<()> {
        self.finalize_checked(next, parent, events, &mut crate::Executions::new(), None)
    }

    /// 逐目标交付证明、原哈希、收付两端流水、负债和游标须在同一事务匹配。
    pub(super) fn finalize_checked(
        &self,
        next: Head,
        parent: H256,
        events: &[Event],
        proofs: &mut crate::Executions,
        audit: Option<crate::ChainState>,
    ) -> Result<()> {
        self.transaction(true,|tx,head|{
            if next==head {return Ok(());}
            if head.height.checked_add(1)!=Some(next.height) || parent!=head.hash {return Err("最终块不连续".into());}
            let height=i64::from(next.height);
            for (index, event) in events.iter().enumerate() {
                let (user, delta)=match event {
                    Event::Opened{offbank_cid,user} if offbank_cid==&self.offbank=>{
                        let id:&[u8]=user.as_ref();
                        tx.execute("INSERT INTO accounts(account_id) VALUES($1)",&[&id]).map_err(sql)?;
                        (user,String::from("0"))
                    },
                    Event::Deposited{offbank_cid,user,amount,deposit_id} if offbank_cid==&self.offbank=>{
                        let id:&[u8]=user.as_ref();
                        let balance = account(tx, user)?;
                        balance.available.checked_add(balance.frozen).and_then(|v| v.checked_add(*amount)).ok_or("充值余额越界")?;
                        if balance.deposit.checked_add(1)!=Some(*deposit_id){return Err("充值序号断档".into());}
                        tx.execute("UPDATE accounts SET available_fen=available_fen+$2::text::numeric+frozen_fen,frozen_fen=0,deposit_id=deposit_id+1 WHERE account_id=$1",
                            &[&id,&amount.to_string()]).map_err(sql)?;
                        if balance.frozen>0 {
                            movement(tx,next,user,"release",balance.frozen,0,None,None,None)?;
                        }
                        // 最终充值使上一充值序号的凭据失效。
                        tx.execute("DELETE FROM holds WHERE account_id=$1",&[&id]).map_err(sql)?;
                        (user,amount.to_string())
                    },
                    Event::Withdrawn{offbank_cid,user,amount,fee,withdraw_id} if offbank_cid==&self.offbank=>{
                        let id:&[u8]=user.as_ref();
                        let debit=amount.checked_add(*fee).ok_or("提现金额溢出")?;
                        let removed=tx.execute("DELETE FROM holds WHERE account_id=$1 AND amount_fen=$2::text::numeric AND fee_limit>=$3::text::numeric AND withdraw_id=$4::text::numeric AND valid_until>$5",
                            &[&id,&amount.to_string(),&fee.to_string(),&withdraw_id.to_string(),&height]).map_err(sql)?;
                        let frozen=account(tx,user)?;
                        if frozen.frozen<debit || removed!=1 || frozen.withdrawal.checked_add(1)!=Some(*withdraw_id) {return Err("提现冻结与最终回执不符".into());}
                        tx.execute("UPDATE accounts SET available_fen=available_fen+frozen_fen-$2::text::numeric,frozen_fen=0,withdraw_id=withdraw_id+1 WHERE account_id=$1",
                            &[&id,&debit.to_string()]).map_err(sql)?;
                        if frozen.frozen>debit {
                            movement(tx,next,user,"release",frozen.frozen-debit,0,None,None,None)?;
                        }
                        (user,format!("-{debit}"))
                    },
                    Event::Closed{offbank_cid,user} if offbank_cid==&self.offbank=>{
                        let id:&[u8]=user.as_ref();
                        if tx.execute("DELETE FROM accounts WHERE account_id=$1 AND available_fen=0 AND frozen_fen=0
                            AND EXISTS(SELECT FROM holds WHERE account_id=$1 AND amount_fen IS NULL AND valid_until>$2)
                            AND NOT EXISTS(SELECT FROM requests WHERE account_id=$1 AND (request_state IN ('pending','reserved','staged') OR (request_state='internal' AND fee_due>0)))
                            AND NOT EXISTS(SELECT FROM mandates WHERE account_id=$1 AND closed_at IS NULL)",&[&id,&height]).map_err(sql)?!=1 {
                            return Err("销户确认与本行账本不符".into());
                        }
                        continue;
                    },
                    Event::OffbankBatchSettled{offbank_cid,batch_hash,batch_seq,total_debit,item_count,submitter}=>{
                        let proof=proofs.remove(&(offbank_cid.clone(),*batch_seq)).ok_or("缺少逐目标本金交付证明")?;
                        if proof.hash!=*batch_hash || proof.signer!=*submitter || proof.total!=*total_debit || proof.items.len()!=*item_count as usize {
                            return Err("结算事件与交付证明不一致".into());
                        }
                        if offbank_cid!=&self.offbank {
                            if proof.items.iter().any(|item|matches!(&item.recipient_subject,Recipient::Offbank(id) if id==&self.offbank)) {
                                self.credit(tx,next,offbank_cid,*batch_seq,*batch_hash)?;
                            }
                            continue;
                        }
                        let seq=batch_seq.to_string();
                        let (batch,expected_rows)=self.locked_batch(tx,*batch_seq,true)?;
                        if batch.hash!=*batch_hash || batch.items!=proof.items {return Err("最终批次与原清单不符".into());}
                        if tx.query_opt("SELECT 1 FROM settlements WHERE final_height IS NULL AND batch_seq=$1::text::numeric
                            AND transaction_hash=$2 AND total_debit=$3::text::numeric",
                            &[&seq,&proof.transaction.as_bytes(),&total_debit.to_string()]).map_err(sql)?.is_none(){
                            return Err("原交易哈希或负债核销金额不一致".into());
                        }
                        let changed=tx.execute("UPDATE requests SET batch_seq=NULL,fee_due=0,
                            request_state=CASE WHEN request_state='internal' THEN 'internal' ELSE 'settled' END WHERE batch_seq=$1::text::numeric",&[&seq]).map_err(sql)?;
                        if changed as usize!=expected_rows {return Err("核销请求数量不符".into());}
                        if batch.groups.is_empty() {
                            tx.execute("DELETE FROM settlements WHERE batch_seq=$1::text::numeric",&[&seq]).map_err(sql)?;
                        }else{
                            tx.execute("UPDATE settlements SET final_height=$2 WHERE batch_seq=$1::text::numeric",&[&seq,&height]).map_err(sql)?;
                        }
                        if tx.execute("UPDATE checkpoints SET batch_seq=batch_seq+1 WHERE batch_seq+1=$1::text::numeric",&[&seq]).map_err(sql)?!=1 {return Err("批次序号断档".into());}
                        continue;
                    },
                    _=>continue,
                };
                let id:&[u8]=user.as_ref();
                let (kind,fee) = match event {
                    Event::Deposited{..} => ("deposit",0),
                    Event::Withdrawn{fee,..} => ("withdraw",*fee),
                    _ => continue,
                };
                tx.execute("INSERT INTO entries(block_height,event_index,account_id,amount_fen,entry_type,fee_fen,posted_at)
                    VALUES($1,$2,$3,$4::text::numeric,$5,$6::text::numeric,(extract(epoch from clock_timestamp())*1000)::bigint)",
                    &[&height,&(index as i64),&id,&delta,&kind,&fee.to_string()]).map_err(sql)?;
            }
            tx.execute("INSERT INTO entries(block_height,event_index,account_id,amount_fen,entry_type,posted_at)
                SELECT $1,-nextval(pg_get_serial_sequence('entries','entry_id')),a.account_id,a.frozen_fen,'release',
                (extract(epoch from clock_timestamp())*1000)::bigint FROM accounts a JOIN holds h USING(account_id)
                WHERE h.valid_until<=$1 AND a.frozen_fen>0",&[&height]).map_err(sql)?;
            tx.execute("WITH expired AS (DELETE FROM holds WHERE valid_until<=$1 RETURNING account_id)
                UPDATE accounts SET available_fen=available_fen+frozen_fen,frozen_fen=0 WHERE account_id IN (SELECT account_id FROM expired)",&[&height]).map_err(sql)?;
            if !proofs.is_empty(){return Err("存在未匹配的最终结算交易".into());}
            if let Some(state)=audit {
                Self::audit(tx,state.count,state.seq,state.liability)?;
                if !offbank::solvency::solvent(state.balance,state.liability){return Err("清算账户未覆盖用户负债".into());}
            }
            tx.execute("UPDATE checkpoints SET block_height=$1,block_hash=$2",&[&height,&next.hash.as_bytes()]).map_err(sql)?;
            Ok(())
        })
    }


}

#[cfg(test)]
#[path = "../tests/performance.rs"]
mod performance_tests;
#[cfg(test)]
#[path = "../tests/ledger.rs"]
pub(crate) mod tests;

/// 资金回执仅关联原始支付请求和结算状态。
#[derive(Clone,Debug,serde::Serialize,PartialEq)]
#[serde(rename_all="camelCase")]
pub struct Charge {
 pub receipt_id:String,
 pub request_id:String,
 pub amount:String,
 pub fee:String,
 pub paid_at_ms:u64,
 pub settlement:String,
}

pub(crate) fn subject(a: &Authorization) -> Result<offbank::Recipient> {
    let cid = a
        .recipient_subject
        .1
        .clone()
        .try_into()
        .map_err(|_| "收款 CID 过长")?;
    match a.recipient_subject.0 {
        0 => Ok(offbank::Recipient::Institution(cid)),
        1 => Ok(offbank::Recipient::Person(cid)),
        _ => Err("收款主体无效".into()),
    }
}

pub(crate) fn fee(amount: u128, rate: u32) -> Result<u128> {
    if rate == 0 || rate > offbank::fee_config::L2_FEE_RATE_BP_MAX {
        return Err("本行费率尚未核准".into());
    }
    let rate = u128::from(rate);
    Ok(
        ((amount / 10000) * rate + ((amount % 10000) * rate + 5000) / 10000)
            .max(genesis::core_const::OFFBANK_MIN_FEE),
    )
}

// 账本已绑定创世哈希和银行，跨钱包、跨收款主体共用同一个请求号空间。
fn payment_key(a: &Authorization, request: &str) -> H256 {
    H256::from(sp_io::hashing::blake2_256(&(a.genesis_hash, &a.offbank_cid, request).encode()))
}

impl OffbankLedger {
    pub(crate) fn challenge(&self, at: Head, user: &AccountId32, action: u16, now: u64) -> Result<[u8; 32]> {
        use qr_protocol::sign::{QR_ACTION_CITIZENPAY_AUTHORIZE, QR_ACTION_OFFBANK_PAY};
        if !matches!(action, QR_ACTION_CITIZENPAY_AUTHORIZE | QR_ACTION_OFFBANK_PAY)
            || !(1..=253_402_300_199_999).contains(&now) {
            return Err("挑战用途或时间无效".into());
        }
        self.transaction(false, |tx, head| {
            if head != at {
                return Err("最终块已变更".into());
            }
            account(tx, user)?;
            let wallet: &[u8] = user.as_ref();
            if tx.query_opt("SELECT 1 FROM holds WHERE account_id=$1 AND amount_fen IS NULL",
                &[&wallet]).map_err(sql)?.is_some() { return Err("正在销户".into()); }
            tx.execute("DELETE FROM challenges WHERE valid_until<=$1", &[&(now as i64)]).map_err(sql)?;
            if tx.query_one("SELECT count(*) FROM challenges WHERE account_id=$1 AND action_code=$2",
                &[&wallet,&(action as i16)]).map_err(sql)?.get::<_,i64>(0)>=64 {
                return Err("挑战请求过多".into());
            }
            let id: [u8; 32] = rand::random();
            if id == [0;32] { return Err("无效挑战号".into()); }
            tx.execute(
                "INSERT INTO challenges(authorization_id,account_id,valid_until,action_code) VALUES($1,$2,$3,$4)",
                &[&&id[..], &wallet, &((now + 600000) as i64), &(action as i16)],
            ).map_err(sql)?;
            Ok(id)
        })
    }

    #[cfg(test)]
    pub(crate) fn challenged(&self, at: Head, a: &Authorization, now: u64) -> Result<bool> {
        if !a.valid() || now == 0 || a.genesis_hash != self.genesis.0
            || a.offbank_cid != self.offbank.as_slice()
            || a.valid_until_ms <= now
            || a.valid_until_ms > now.saturating_add(600000)
        {
            return Ok(false);
        }
        self.transaction(false,|tx,head|{
            if head!=at {return Ok(false);}
            Ok(tx.query_opt("SELECT 1 FROM challenges WHERE authorization_id=$1 AND account_id=$2 AND action_code=33 AND valid_until>=$3",
                &[&&a.authorization_id[..],&&a.payer_account_id[..],&(a.valid_until_ms as i64)]).map_err(sql)?.is_some())
        })
    }

    pub(crate) fn terms(&self, id: &[u8; 32]) -> Result<Authorization> {
        self.transaction(false,|tx,_|{
            let row=tx.query_one("SELECT authorization_data FROM mandates WHERE authorization_id=$1",&[&&id[..]]).map_err(sql)?;
            Authorization::parse(&row.get::<_,Vec<u8>>(0)).map_err(|_|"授权原文无效".into())
        })
    }

    pub(crate) fn cancel(&self, at: Head, c: &Cancellation, now: u64) -> Result<()> {
        if !c.valid() || now == 0 || c.genesis_hash != self.genesis.0
            || c.offbank_cid != self.offbank.as_slice()
            || c.valid_until_ms <= now
            || c.valid_until_ms > now.saturating_add(600000)
        {
            return Err("取消请求不属于本行或已失效".into());
        }
        self.transaction(false,|tx,head|{
            if at!=head {return Err("最终块已变更".into());}
            account(tx,&c.payer_account_id.into())?;
            if tx.execute("UPDATE mandates SET closed_at=COALESCE(closed_at,$1) WHERE authorization_id=$2 AND account_id=$3",
                &[&(now as i64),&&c.authorization_id[..],&&c.payer_account_id[..]]).map_err(sql)?!=1 {
                return Err("授权归属不符".into());
            }
            Ok(())
        })
    }

    // 已明确拒绝的资金请求保留原决定，既不计入负债，也不能在充值后自动变成成功。
    fn decision(state:&str)->Result<()> {
        match state {
            "initial"=>Err("首笔余额不足".into()),
            "insufficient"=>Err("余额不足".into()),
            "overfee"=>Err("费用超过授权".into()),
            "pending"|"settled"|"internal"=>Ok(()),
            _=>Err("原请求待核对".into()),
        }
    }

    fn receipt(tx:&mut Transaction,a:&Authorization,request:&str)->Result<Option<Charge>>{
        if !valid_request(request) { return Err("无效付款请求号".into()); }
        let Some(row)=tx.query_opt("SELECT r.authorization_id,r.account_id,r.item_data,r.request_state,r.paid_at,r.request_hash,COALESCE(m.authorization_data,r.payment_data)
            FROM requests r LEFT JOIN mandates m ON m.authorization_id=r.authorization_id WHERE r.request_id=$1",
            &[&request]).map_err(sql)? else{return Ok(None)};
        if row.get::<_,Option<Vec<u8>>>(0).as_deref()!=Some(a.authorization_id.as_slice()) || row.get::<_,Vec<u8>>(1)!=a.payer_account_id || row.get::<_,Option<Vec<u8>>>(6)!=Some(a.encode()){
            return Err("付款请求号冲突".into());
        }
        Self::decision(&row.get::<_,String>(3))?;
        let item=Item::decode_all(&mut row.get::<_,Vec<u8>>(2).as_slice()).map_err(|_|"流水损坏")?;
        Ok(Some(Charge{receipt_id:hex::encode(row.get::<_,Vec<u8>>(5)),request_id:request.into(),amount:item.amount.to_string(),
            fee:item.fee.to_string(),paid_at_ms:row.get::<_,i64>(4) as u64, settlement:row.get(3)}))
    }

    #[cfg(test)]
    pub(crate) fn lookup(&self,a:&Authorization,request:&str)->Result<Option<Charge>>{
        self.transaction(false,|tx,_| Self::receipt(tx,a,request))
    }

    /// 按原签名限定的收款账户、金额和费用办理。只对同一资金请求防重。
    pub(crate) fn apply(&self,at:Head,a:&Authorization,proof:Option<&[u8]>,request:&str,rate:u32,now:u64)->Result<Option<Charge>>{
        if !(1..=253_402_300_799_999).contains(&now) || !a.valid() || a.genesis_hash!=self.genesis.0 || a.offbank_cid!=self.offbank.as_slice() ||
            !valid_request(request) {return Err("付款范围无效".into());}
        let id=&a.authorization_id[..];
        let wallet=&a.payer_account_id[..];
        let user=AccountId32::from(a.payer_account_id);
        let mut failure=None;
        let result=self.transaction(false,|tx,head|{
            if at!=head{return Err("最终块已变更".into());}
            let balance=account(tx,&user)?;
            // 串行化跨钱包同号竞争。延期授权无扣款回执，仍须永久绑定首次请求号。
            tx.query_one("SELECT pg_advisory_xact_lock(hashtextextended($1,1))", &[&request]).map_err(sql)?;
            let original = tx.query_opt("SELECT authorization_data FROM mandates WHERE request_id=$1", &[&request]).map_err(sql)?;
            if let Some(row) = original {
                if proof.is_none_or(|p| p.is_empty()) || row.get::<_,Vec<u8>>(0) != a.encode() {
                    return Err("付款请求号冲突".into());
                }
                let receipt = Self::receipt(tx,a,request)?;
                if receipt.is_some() != a.immediate { return Err("授权回执不完整".into()); }
                return Ok(receipt);
            }
            if let Some(receipt)=Self::receipt(tx,a,request)? {
                if proof.is_some() { return Err("付款请求号冲突".into()); }
                return Ok(Some(receipt));
            }
            if tx.query_opt("SELECT 1 FROM holds WHERE account_id=$1 AND amount_fen IS NULL",&[&wallet]).map_err(sql)?.is_some(){return Err("正在销户".into());}
            if let Some(proof)=proof {
                if proof.is_empty() || now>=a.valid_until_ms || a.valid_until_ms>now.saturating_add(600000) {return Err("授权失效".into());}
                if tx.execute("DELETE FROM challenges WHERE authorization_id=$1 AND account_id=$2 AND action_code=33 AND valid_until>=$3",
                    &[&id,&wallet,&(a.valid_until_ms as i64)]).map_err(sql)?!=1{return Err("挑战失效或已使用".into());}
                tx.execute("INSERT INTO mandates(authorization_id,account_id,authorization_data,signed_proof,request_id,created_at) VALUES($1,$2,$3,$4,$5,$6)",&[&id,&wallet,&a.encode(),&proof,&request,&(now as i64)]).map_err(sql)?;
                if !a.immediate{return Ok(None);}
            }else{
                let row=tx.query_opt("SELECT authorization_data FROM mandates WHERE authorization_id=$1 AND account_id=$2 AND closed_at IS NULL FOR UPDATE",
                    &[&id,&wallet]).map_err(sql)?.ok_or("授权无效或已撤销")?;
                if row.get::<_,Vec<u8>>(0)!=a.encode(){return Err("授权不符".into());}
            }
            let fee=fee(a.amount,rate)?;
            let hash=payment_key(a,request);
            let state=if fee>a.max_fee {Some("overfee")}
                else if a.amount.checked_add(fee).ok_or("金额越界")?>balance.available {
                    Some(if proof.is_some(){"initial"}else{"insufficient"})
                } else {None};
            if let Some(reason)=state {
                if proof.is_some(){
                    tx.execute("DELETE FROM mandates WHERE authorization_id=$1 AND request_id=$2",&[&id,&request]).map_err(sql)?;
                }
                tx.execute("INSERT INTO requests(request_hash,account_id,item_data,total_debit,request_state,request_id,authorization_id,payment_data)
                    VALUES($1,$2,$3,$4::text::numeric,$5,$6,$7,$3)",
                    &[&hash.as_bytes(),&wallet,&a.encode(),&a.amount.to_string(),&reason,&request,&id]).map_err(sql)?;
                failure=Some(reason);
                return Ok(None);
            }
            if tx.query_opt("SELECT 1 FROM requests WHERE request_hash=$1", &[&hash.as_bytes()]).map_err(sql)?.is_some() {
                return Err("付款请求号冲突".into());
            }
            Self::debit(tx,&user,hash,Item{recipient_subject:subject(a)?,recipient_account_id:a.recipient_account_id.into(),amount:a.amount,fee})?;
            tx.execute("UPDATE requests SET authorization_id=$2,request_id=$3,paid_at=$4 WHERE request_hash=$1",
                &[&hash.as_bytes(),&id,&request,&(now as i64)]).map_err(sql)?;
            movement(tx,head,&user,"debit",a.amount,fee,Some(request),Some(&hex::encode(hash)),Some(&a.recipient_account_id))?;
            Self::receipt(tx,a,request)
        })?;
        if let Some(reason)=failure { Self::decision(reason)?; }
        Ok(result)
    }
}

pub(crate) fn valid_request(id:&str)->bool{
    id.len() == 64 && id.bytes().any(|b| b != b'0')
        && id.bytes().all(|b| b.is_ascii_digit() || matches!(b, b'a'..=b'f'))
}

// 最终事件使用非负索引，本地资金变动使用负序号，两者共用一张流水表。
fn movement(tx:&mut Transaction, head:Head, user:&AccountId32, kind:&str, amount:u128, fee:u128,
    request:Option<&str>, receipt:Option<&str>, other:Option<&[u8;32]>) -> Result<()> {
    let id:&[u8]=user.as_ref();
    tx.execute("INSERT INTO entries(block_height,event_index,account_id,entry_type,amount_fen,fee_fen,request_id,receipt_id,other_account,posted_at)
        VALUES($1,-nextval(pg_get_serial_sequence('entries','entry_id')),$2,$3,$4::text::numeric,$5::text::numeric,$6,$7,$8,
        (extract(epoch from clock_timestamp())*1000)::bigint)",
        &[&i64::from(head.height),&id,&kind,&amount.to_string(),&fee.to_string(),&request,&receipt,&other.map(|v|v.as_slice())]).map_err(sql)?;
    Ok(())
}

impl OffbankLedger {
    /// 同行只移动本行负债，未上链的手续费单独列作应付。跨行须先有对方预留。
    #[cfg(test)]
    pub(crate) fn pay(&self, at:Head, p:&qr_protocol::sign::mandate::OffbankPay, rate:u32, now:u64)->Result<Charge>{
        self.transfer(at,p,&[7;64],rate,now,None)
    }
    pub(crate) fn transfer(&self, at:Head, p:&qr_protocol::sign::mandate::OffbankPay, proof:&[u8], rate:u32, now:u64, target:Option<InstitutionCidNumber>)->Result<Charge>{
        if proof.is_empty() || proof.len()>8192 {return Err("付款签名无效".into());}
        if !p.valid() || p.genesis_hash!=self.genesis.0 || p.offbank_cid!=self.offbank.as_slice()
            || p.payer_account_id==p.recipient_account_id && p.offbank_cid==p.recipient_offbank_cid {return Err("付款范围无效".into());}
        let cross=p.recipient_offbank_cid!=p.offbank_cid;
        if cross && target.as_deref().map(|v|v.as_slice())!=Some(p.recipient_offbank_cid.as_slice()) {return Err("跨行暂不可用".into());}
        let id=hex::encode(p.request_id);
        let payer=AccountId32::from(p.payer_account_id);
        let recipient=AccountId32::from(p.recipient_account_id);
        let from=p.payer_account_id.as_slice();
        let to=p.recipient_account_id.as_slice();
        self.transaction(false,|tx,head|{
            if head!=at{return Err("最终块尚未对齐".into());}
            if cross {account(tx,&payer)?;} else {
                for user in if from<to {[&payer,&recipient]} else {[&recipient,&payer]} {account(tx,user)?;}
            }
            tx.query_one("SELECT pg_advisory_xact_lock(hashtextextended($1,1))",&[&id]).map_err(sql)?;
            if tx.query_opt("SELECT 1 FROM mandates WHERE request_id=$1",&[&id]).map_err(sql)?.is_some(){return Err("付款请求号冲突".into());}
            let hash=sp_io::hashing::blake2_256(&(p.genesis_hash,&p.offbank_cid,&id).encode());
            let receipt=hex::encode(hash);
            if let Some(row)=tx.query_opt("SELECT payment_data,(total_debit-$2::text::numeric)::text,paid_at,request_state FROM requests WHERE request_id=$1",&[&id,&p.amount.to_string()]).map_err(sql)? {
                if row.get::<_,Option<Vec<u8>>>(0)!=Some(p.encode()){return Err("付款请求号冲突".into());}
                Self::decision(&row.get::<_,String>(3))?;
                return Ok(Ok(Charge{request_id:id,receipt_id:receipt,amount:p.amount.to_string(),fee:row.get(1),paid_at_ms:row.get::<_,i64>(2) as u64,settlement:row.get(3)}));
            }
            if now>=p.valid_until_ms || p.valid_until_ms>now.saturating_add(600000)
                || tx.execute("DELETE FROM challenges WHERE authorization_id=$1 AND action_code=35 AND account_id=$2 AND valid_until>=$3",
                    &[&&p.request_id[..],&from,&(p.valid_until_ms as i64)]).map_err(sql)?!=1 {return Err("挑战失效或已使用".into());}
            if tx.query_opt("SELECT 1 FROM holds WHERE account_id IN ($1,$2) AND amount_fen IS NULL LIMIT 1",&[&from,&if cross {from}else{to}]).map_err(sql)?.is_some(){
                return Err("正在销户".into());
            }
            let fee=fee(p.amount,rate)?;
            if fee>p.max_fee || account(tx,&payer)?.available<p.amount.checked_add(fee).ok_or("金额越界")? {
                let reason=if fee>p.max_fee {"overfee"}else{"insufficient"};
                tx.execute("INSERT INTO requests(request_hash,account_id,item_data,total_debit,request_state,request_id,payment_data)
                    VALUES($1,$2,$3,$4::text::numeric,$5,$6,$3)",
                    &[&&hash[..],&from,&p.encode(),&p.amount.to_string(),&reason,&id]).map_err(sql)?;
                return Ok(Err(if fee>p.max_fee {"费用超过授权"}else{"余额不足"}.to_owned()));
            }
            let debit=p.amount.checked_add(fee).ok_or("金额越界")?;
            if cross {
                let offbank=target.ok_or("跨行暂不可用")?;
                Self::debit(tx,&payer,H256::from(hash),Item{recipient_account_id:reserve_account(&offbank),
                    recipient_subject:Recipient::Offbank(offbank.clone()),amount:p.amount,fee})?;
                tx.execute("UPDATE requests SET request_id=$1,payment_data=$2,signed_proof=$4,request_state='reserved' WHERE request_hash=$3",
                    &[&id,&p.encode(),&&hash[..],&proof]).map_err(sql)?;
                movement(tx,head,&payer,"freeze",debit,0,Some(&id),None,Some(&p.recipient_account_id))?;
                tx.execute("UPDATE entries SET other_offbank=$1 WHERE request_id=$2 AND account_id=$3",
                    &[&std::str::from_utf8(&offbank).map_err(|_|"银行无效")?,&id,&from]).map_err(sql)?;
                return Ok(Err("原请求待核对".into()));
            }
            let dest=account(tx,&recipient)?;
            dest.available.checked_add(dest.frozen).and_then(|n|n.checked_add(p.amount)).ok_or("金额越界")?;
            tx.execute("UPDATE accounts SET available_fen=available_fen-$2::text::numeric WHERE account_id=$1",&[&from,&debit.to_string()]).map_err(sql)?;
            tx.execute("UPDATE accounts SET available_fen=available_fen+$2::text::numeric WHERE account_id=$1",&[&to,&p.amount.to_string()]).map_err(sql)?;
            tx.execute("INSERT INTO requests(request_hash,account_id,item_data,total_debit,request_state,request_id,paid_at,payment_data,fee_due,signed_proof)
                VALUES($1,$2,$3,$4::text::numeric,'internal',$5,$6,$3,$7::text::numeric,$8)",
                &[&&hash[..],&from,&p.encode(),&debit.to_string(),&id,&(now as i64),&fee.to_string(),&proof]).map_err(sql)?;
            movement(tx,head,&payer,"debit",p.amount,fee,Some(&id),Some(&receipt),Some(&p.recipient_account_id))?;
            movement(tx,head,&recipient,"credit",p.amount,0,Some(&id),Some(&receipt),Some(&p.payer_account_id))?;
            Ok(Ok(Charge{request_id:id,receipt_id:receipt,amount:p.amount.to_string(),fee:fee.to_string(),paid_at_ms:now,settlement:"internal".into()}))
        })?
    }
}

/// 只接受由传输层核验的身份。请求参数本身不能赋予读取权限。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Reader {
    Wallet([u8; 32]),
    Merchant(Vec<u8>),
}
impl Reader {
    pub(crate) fn permits(&self, a:&Authorization) -> bool {
        match self {
            Self::Wallet(id)=>*id==a.payer_account_id,
            Self::Merchant(cid)=>*cid==a.recipient_subject.1,
        }
    }
}

#[derive(serde::Deserialize)]
#[serde(tag="kind",rename_all="camelCase",rename_all_fields="camelCase",deny_unknown_fields)]
pub enum Query {
    Payment { request_id:String },
    Authorization { authorization_id:String },
    Authorizations { state:String, cursor:serde_json::Value, limit:u8 },
    Entries { r#type:serde_json::Value, cursor:serde_json::Value, limit:u8 },
}

impl OffbankLedger {
    pub(crate) fn read(&self, at: Head, reader:&Reader, query:Query) -> Result<serde_json::Value> {
        use serde_json::{json,Value};
        self.transaction(false,|tx,head|{
            if at!=head {return Err("最终块尚未对齐".into());}
            let (entries,filter,cursor,limit)=match query {
                Query::Payment{request_id:id}=>{
                    if !valid_request(&id){return Err("参数无效".into());}
                    if !tx.query_one("SELECT pg_try_advisory_xact_lock(hashtextextended($1,1))",&[&id]).map_err(sql)?.get::<_,bool>(0) {
                        return Err("原请求待核对".into());
                    }
                    let Some(row)=tx.query_opt("SELECT COALESCE(m.authorization_data,CASE WHEN r.authorization_id IS NOT NULL THEN r.payment_data END),r.payment_data,r.paid_at,r.fee_due::text,r.request_hash,r.request_state,r.total_debit::text
                        FROM requests r LEFT JOIN mandates m USING(authorization_id) WHERE r.request_id=$1",&[&id]).map_err(sql)?
                        else{return Ok(Value::Null)};
                    if let Some(raw)=row.get::<_,Option<Vec<u8>>>(0) {
                        let a=Authorization::parse(&raw).map_err(|_|"原授权损坏")?;
                        if !reader.permits(&a){return Ok(Value::Null);}
                        return Ok(json!(Self::receipt(tx,&a,&id)?));
                    }
                    let raw=row.get::<_,Option<Vec<u8>>>(1).ok_or("原请求损坏")?;
                    let pay=qr_protocol::sign::mandate::OffbankPay::parse(&raw).map_err(|_|"付款损坏")?;
                    if !matches!(reader,Reader::Wallet(w) if w==&pay.payer_account_id || (pay.offbank_cid==pay.recipient_offbank_cid && w==&pay.recipient_account_id)){return Ok(Value::Null);}
                    Self::decision(&row.get::<_,String>(5))?;
                    return Ok(json!(Charge{request_id:id,receipt_id:hex::encode(row.get::<_,Vec<u8>>(4)),amount:pay.amount.to_string(),
                        fee:row.get::<_,String>(6).parse::<u128>().ok().and_then(|n|n.checked_sub(pay.amount)).ok_or("流水损坏")?.to_string(),paid_at_ms:row.get::<_,i64>(2) as u64,settlement:row.get(5)}));
                }
                Query::Authorization{authorization_id:id}=>{
                    if !valid_request(&id){return Err("参数无效".into());}
                    let Some(row)=tx.query_opt("SELECT authorization_data,closed_at IS NULL,request_id FROM mandates
                        WHERE authorization_id=$1",&[&hex::decode(&id).map_err(|_|"参数无效")?]).map_err(sql)? else{return Ok(Value::Null)};
                    let a=Authorization::parse(&row.get::<_,Vec<u8>>(0)).map_err(|_|"原授权损坏")?;
                    if !reader.permits(&a){return Ok(Value::Null);}
                    let first=row.get::<_,Option<String>>(2).ok_or("原授权待核对")?;
                    let receipt=Self::receipt(tx,&a,&first)?;
                    if a.immediate!=receipt.is_some(){return Err("原授权待核对".into());}
                    return Ok(json!({"authorizationId":id,"state":if row.get::<_,bool>(1){"active"}else{"revoked"},"receipt":receipt}));
                }
                Query::Authorizations{state,cursor,limit} if matches!(state.as_str(),"active"|"revoked"|"all")=>(false,state,cursor,limit),
                Query::Entries{r#type,cursor,limit}=>{
                    let kind=if r#type.is_null(){"all"}else{
                        r#type.as_str().filter(|k|matches!(*k,"deposit"|"withdraw"|"debit"|"credit"|"freeze"|"release"|"refund")).ok_or("参数无效")?
                    };
                    (true,kind.into(),cursor,limit)
                }
                _=>return Err("参数无效".into())
            };
            let Reader::Wallet(wallet)=reader else{return Err("无权查阅".into())};
            if !(1..=100).contains(&limit){return Err("参数无效".into());}
            // 以同一钱包行锁冻结本次读取。任何新增流水或授权变化均使上次游标失效。
            account(tx,&(*wallet).into())?;
            let who=&wallet[..];
            let version:String=tx.query_one("SELECT concat_ws(':',
                (SELECT max(entry_id) FROM entries WHERE account_id=$1),
                (SELECT count(*) FROM mandates WHERE account_id=$1),
                (SELECT count(closed_at) FROM mandates WHERE account_id=$1))",&[&who]).map_err(sql)?.get(0);
            static KEY:std::sync::OnceLock<[u8;32]>=std::sync::OnceLock::new();
            let token=|offset:i64|{
                let bytes=(self.genesis,&self.offbank,wallet,entries,&filter,head.hash,&version,offset).encode();
                let tag=blake2b_simd::Params::new().key(KEY.get_or_init(rand::random)).hash_length(32).hash(&bytes);
                format!("{offset}.{}",hex::encode(tag.as_bytes()))
            };
            let offset=if cursor.is_null(){0}else{
                let key=cursor.as_str().ok_or("参数无效")?;
                let n=key.split('.').next().and_then(|s|s.parse::<i64>().ok()).ok_or("参数无效")?;
                if n<=0 || key!=token(n){return Err("参数无效".into());}
                n
            };
            let sql_text=if entries {
                "SELECT entry_id,entry_type,abs(amount_fen)::text,fee_fen::text,posted_at,other_account,request_id,receipt_id,other_offbank
                 FROM entries WHERE account_id=$1 AND entry_type IS NOT NULL AND ($2='all' OR entry_type=$2)
                 ORDER BY posted_at DESC,entry_id DESC LIMIT $3 OFFSET $4"
            }else{
                "SELECT authorization_id,authorization_data,created_at,closed_at FROM mandates
                 WHERE account_id=$1 AND ($2='all' OR ($2='active')=(closed_at IS NULL))
                 ORDER BY created_at DESC,authorization_id DESC LIMIT $3 OFFSET $4"
            };
            let rows=tx.query(sql_text,&[&who,&filter,&(i64::from(limit)+1),&offset]).map_err(sql)?;
            let mut items=Vec::new();
            for row in rows.iter().take(usize::from(limit)){
                if entries {
                    let kind:String=row.get(1);
                    let fee:String=row.get(3);
                    let mut amount:u128=row.get::<_,String>(2).parse().map_err(|_|"流水损坏")?;
                    if kind=="withdraw"{amount=amount.checked_sub(fee.parse().map_err(|_|"流水损坏")?).ok_or("流水损坏")?;}
                    items.push(json!({"entryId":row.get::<_,i64>(0).to_string(),"type":kind,"amount":amount.to_string(),"fee":fee,
                        "postedAtMs":row.get::<_,i64>(4),"counterpartyAccountId":row.get::<_,Option<Vec<u8>>>(5).map(|v|format!("0x{}",hex::encode(v))),
                        "counterpartyOffbankCid":row.get::<_,Option<String>>(8).or_else(||(kind=="credit").then(||String::from_utf8_lossy(&self.offbank).into_owned())),
                        "requestId":row.get::<_,Option<String>>(6),"receiptId":row.get::<_,Option<String>>(7),"originalReceiptId":null}));
                }else{
                    let closed:Option<i64>=row.get(3);
                    items.push(json!({"authorizationId":hex::encode(row.get::<_,Vec<u8>>(0)),"state":if closed.is_some(){"revoked"}else{"active"},
                        "payload":format!("0x{}",hex::encode(row.get::<_,Vec<u8>>(1))),
                        "createdAtMs":row.get::<_,Option<i64>>(2).ok_or("原授权待核对")?,"revokedAtMs":closed}));
                }
            }
            Ok(json!({"items":items,"nextCursor":(rows.len()>usize::from(limit)).then(||token(offset+i64::from(limit)))}))
        })
    }
}

/// 只存本行的分配明细。付款行签名的公共索引将各行明细绑定到同一批次。
#[derive(Clone,Debug,PartialEq,Eq,serde::Serialize,serde::Deserialize)]
#[serde(rename_all="camelCase",deny_unknown_fields)]
pub(crate) struct Delivery {
    pub genesis_hash:String, pub payer_offbank:String, pub recipient_offbank:String,
    pub batch_seq:String, pub batch_hash:String, pub items:String, pub index:String,
    pub rows:String, pub role:String, pub main:String, pub signer:String, pub signature:String,
}

fn decode_field<T:DecodeAll+Encode>(value:&str)->Result<T>{
    let raw=hex::decode(value.strip_prefix("0x").ok_or("缺少十六进制前缀")?).map_err(|_|"交付字段无效")?;
    if raw.len()>32768 || wire(&raw)!=value {return Err("交付编码不规范".into());}
    let decoded=T::decode_all(&mut raw.as_slice()).map_err(|_|"交付 SCALE 无效")?;
    if decoded.encode()!=raw {return Err("交付编码不唯一".into());}
    Ok(decoded)
}

impl Batch {
    pub(crate) fn delivery(&self, ledger:&OffbankLedger,target:&InstitutionCidNumber,
        role:&offbank::ActorRoleCode,main:&AccountId32,signer:&AccountId32,signature:&[u8])->Result<Delivery>{
        let delivery=Delivery{genesis_hash:wire(ledger.genesis),payer_offbank:offbank_text(&ledger.offbank)?,
            recipient_offbank:offbank_text(target)?,batch_seq:self.seq.to_string(),batch_hash:wire(self.hash),
            items:wire(self.items.encode()), index:wire(self.index.encode()),
            rows:wire(self.groups.get(target).ok_or("没有该收款行明细")?.encode()),
            role:wire(role.as_slice()),main:wire(main.encode()),signer:wire(signer.encode()),signature:wire(signature)};
        if serde_json::to_vec(&delivery).map_err(|_|"交付编码无效")?.len()>crate::submitter::DELIVERY_BYTES {
            return Err("跨行交付超出请求上限".into());
        }
        Ok(delivery)
    }
}
pub(crate) fn offbank_text(offbank:&InstitutionCidNumber)->Result<String>{
    String::from_utf8(offbank.to_vec()).map_err(|_|"银行编码错误".into())
}
pub(crate) struct Verified {
    pub payer:InstitutionCidNumber, pub seq:u64, pub hash:H256, pub rows:Vec<Allocation>,
    pub signature:Vec<u8>,
    pub role:offbank::ActorRoleCode, pub main:AccountId32, pub signer:AccountId32, pub items:Vec<Item>,
}
impl Delivery {
    pub(crate) fn verify(&self,genesis:H256,target:&InstitutionCidNumber)->Result<Verified>{
        let payer:InstitutionCidNumber=self.payer_offbank.as_bytes().to_vec().try_into().map_err(|_|"银行越界")?;
        let seq=self.batch_seq.parse::<u64>().map_err(|_|"序号无效")?;
        if payer.is_empty() || &payer==target || offbank_text(target)?!=self.recipient_offbank ||
            self.genesis_hash!=wire(genesis) || seq==0 || self.batch_seq!=seq.to_string(){return Err("交付归属不符".into());}
        let items:Vec<Item>=decode_field(&self.items)?;
        let index:Vec<AllocationIndex>=decode_field(&self.index)?;
        let rows:Vec<Allocation>=decode_field(&self.rows)?;
        let hash:H256=decode_field(&self.batch_hash)?;
        let main=decode_field::<AccountId32>(&self.main)?;
        let signer=decode_field::<AccountId32>(&self.signer)?;
        let role:offbank::ActorRoleCode=hex::decode(self.role.strip_prefix("0x").ok_or("岗位无效")?)
            .map_err(|_|"岗位编码无效")?.try_into().map_err(|_|"岗位越界")?;
        if role.is_empty() || wire(role.as_slice())!=self.role || items.len()>128 || rows.is_empty() || rows.len()>128
            || index.windows(2).any(|v|v[0].0>=v[1].0)
            || rows.windows(2).any(|v|(&v[0].1,v[0].0)>=(&v[1].1,v[1].0))
            || items.windows(2).any(|v|v[0].recipient_account_id>=v[1].recipient_account_id)
            || settlement_hash(&items,&index)!=hash {return Err("批次排序或摘要不符".into());}
        let mut seen=std::collections::BTreeSet::new();
        let mut amount=0u128;
        for (id,_,value) in &rows {
            if *id==[0;32] || *value==0 || !seen.insert(*id){return Err("明细重复或金额无效".into());}
            amount=amount.checked_add(*value).ok_or("明细总额越界")?;
        }
        let mut offbanks=BTreeMap::new();
        let source=reserve_account(&payer);
        for item in &items {
            if !offbank::settlement::valid_item(&payer,&source,item) {
                return Err("交付项目与付款行清算账户不符".into());
            }
            if let Recipient::Offbank(cid)=&item.recipient_subject {
                if cid==&payer || item.amount==0 || reserve_account(cid)!=item.recipient_account_id || offbanks.insert(cid.clone(),item.amount).is_some(){
                    return Err("跨行汇总项错误".into());
                }
            }
        }
        if !offbanks.keys().eq(index.iter().map(|v|&v.0)) || offbanks.get(target)!=Some(&amount)
            || !index.contains(&(target.clone(),allocation_hash(genesis,&payer,seq,target,&rows))) {
            return Err("分配清单与目标汇总不一致".into());
        }
        let digest=offbank::batch_item::batch_signing_hash::<runtime::Runtime>(genesis,&payer,&role,&main,seq,&hash,&items);
        let raw = self.signature.strip_prefix("0x").ok_or("缺少岗位签名前缀")?;
        if raw.len()>runtime::mldsa::SIGNATURE_ENVELOPE_BYTES*2 {return Err("岗位签名过长".into());}
        let signature=hex::decode(raw).map_err(|_|"岗位签名编码错误")?;
        if wire(&signature)!=self.signature || !onapp_offbank::operations::settlement::verify(&signer,&digest,&signature) {
            return Err("付款行签名不符".into());
        }
        Ok(Verified{payer,seq,hash,rows,role,main,signer,items,signature})
    }
}

fn incoming_key(genesis: H256, payer: &InstitutionCidNumber, id: &[u8; 32]) -> [u8; 32] {
    sp_io::hashing::blake2_256(&(genesis, payer, hex::encode(id)).encode())
}

impl OffbankLedger {
    /// 先固化签名再发送，重启重用原清单；只向已认证目标行返回本行片段。
    pub(crate) fn save_delivery(&self, seq: u64, hash: H256, bytes: &[u8]) -> Result<Vec<u8>> {
        self.transaction(true,|tx,_|{
            let row=tx.query_one("UPDATE settlements SET signed_data=COALESCE(signed_data,$3)
                WHERE batch_seq=$1::text::numeric AND batch_hash=$2 AND transaction_hash IS NULL RETURNING signed_data",
                &[&seq.to_string(),&hash.as_bytes(),&bytes]).map_err(sql)?;
            Ok(row.get(0))
        })
    }
    pub(crate) fn original_delivery(&self, seq: u64, hash: H256) -> Result<Option<Vec<u8>>> {
        self.transaction(false,|tx,_|{
            let row=tx.query_one("SELECT signed_data FROM settlements WHERE batch_seq=$1::text::numeric AND batch_hash=$2",
                &[&seq.to_string(),&hash.as_bytes()]).map_err(sql)?;
            Ok(row.get(0))
        })
    }
    pub(crate) fn lookup_delivery(&self, seq: u64, hash: H256, target: &str) -> Result<Delivery> {
        self.transaction(false,|tx,_|{
            let row=tx.query_one("SELECT signed_data FROM settlements WHERE batch_seq=$1::text::numeric AND batch_hash=$2",
                &[&seq.to_string(),&hash.as_bytes()]).map_err(sql)?;
            let bytes=row.get::<_,Option<Vec<u8>>>(0).ok_or("尚无可恢复明细")?;
            let records:Vec<Delivery>=serde_json::from_slice(&bytes).map_err(|_|"交付记录损坏")?;
            records.into_iter().find(|d|d.recipient_offbank==target).ok_or("目标行不符".into())
        })
    }
    pub(crate) fn delivered(&self, v: &Verified) -> Result<bool> {
        self.transaction(false,|tx,_|{
            let count:i64=tx.query_one("SELECT count(*) FROM requests WHERE source_offbank=$1 AND source_seq=$2::text::numeric
                AND source_hash=$3 AND request_state='credited'", &[&v.payer.as_slice(),&v.seq.to_string(),&v.hash.as_bytes()]).map_err(sql)?.get(0);
            Ok(count as usize==v.rows.len())
        })
    }

    pub(crate) fn staged(
        &self,
        payer: &InstitutionCidNumber,
        seq: u64,
        hash: H256,
    ) -> Result<Option<Delivery>> {
        self.transaction(false, |tx, _| {
            let row = tx
                .query_opt(
                    "SELECT payment_data,source_hash FROM requests WHERE source_offbank=$1
                AND source_seq=$2::text::numeric AND payment_data IS NOT NULL LIMIT 1",
                    &[&payer.as_slice(), &seq.to_string()],
                )
                .map_err(sql)?;
            let Some(row) = row else { return Ok(None) };
            if row.get::<_, Vec<u8>>(1) != hash.as_bytes() {
                return Err("同序号异摘要".into());
            }
            serde_json::from_slice(&row.get::<_, Vec<u8>>(0))
                .map(Some)
                .map_err(|_| "交付数据损坏".into())
        })
    }
    pub(crate) fn stage(&self, at: Head, delivery: &Delivery) -> Result<&'static str> {
        let v = delivery.verify(self.genesis, &self.offbank)?;
        let payer = v.payer.as_slice();
        let seq = v.seq.to_string();
        let raw = serde_json::to_vec(delivery).map_err(|_| "交付编码失败")?;
        self.transaction(true,|tx,head|{
            if at!=head{return Err("接收进度变化".into());}
            let existing=tx.query("SELECT source_hash,request_state,item_data,account_id,total_debit::text,request_hash FROM requests
                WHERE source_offbank=$1 AND source_seq=$2::text::numeric ORDER BY account_id, item_data",
                &[&payer,&seq]).map_err(sql)?;
            if !existing.is_empty(){
                let state=existing[0].get::<_,String>(1);
                if !matches!(state.as_str(),"credited"|"staged") || existing.len()!=v.rows.len()
                    || existing.iter().zip(&v.rows).any(|(old,row)|
                        old.get::<_,Vec<u8>>(0)!=v.hash.as_bytes() || old.get::<_,String>(1)!=state
                        || old.get::<_,Vec<u8>>(2)!=row.encode() || old.get::<_,Vec<u8>>(3)!=row.1.encode()
                        || old.get::<_,String>(4)!=row.2.to_string() ||
                        old.get::<_,Vec<u8>>(5)!=incoming_key(self.genesis,&v.payer,&row.0)){
                    return Err("同序号交付冲突".into());
                }
                return Ok(if state=="credited"{"credited"}else{"staged"});
            }
            for (i,row) in v.rows.iter().enumerate(){
                let (id,user,value)=row;
                let wallet:&[u8]=user.as_ref();
                account(tx,user)?;
                if tx.query_opt("SELECT 1 FROM holds WHERE account_id=$1 AND amount_fen IS NULL",&[&wallet]).map_err(sql)?.is_some(){
                    return Err("目标钱包正在销户".into());
                }
                let request=incoming_key(self.genesis,&v.payer,id);
                tx.execute("INSERT INTO requests(request_hash,account_id,item_data,total_debit,request_state,source_offbank,source_seq,source_hash,payment_data)
                    VALUES($1,$2,$3,$4::text::numeric,'staged',$5,$6::text::numeric,$7,$8)",
                    &[&&request[..],&wallet,&row.encode(),&value.to_string(),&payer,&seq,&v.hash.as_bytes(),&(i==0).then_some(&raw)]).map_err(sql)?;
            }
            Ok("staged")
        })
    }

    // 只在对应付款行的最终事件事务内分配，进度、余额与去重状态一起提交。
    fn credit(
        &self,
        tx: &mut Transaction,
        head: Head,
        payer: &InstitutionCidNumber,
        seq: u64,
        hash: H256,
    ) -> Result<()> {
        let rows=tx.query("SELECT request_hash,item_data,payment_data,source_hash,account_id,total_debit::text FROM requests WHERE source_offbank=$1
            AND source_seq=$2::text::numeric AND request_state='staged' ORDER BY account_id,item_data FOR UPDATE",
            &[&payer.as_slice(),&seq.to_string()]).map_err(sql)?;
        if rows.is_empty() {
            return Err("缺少最终收款明细".into());
        }
        let raw = rows[0]
            .get::<_, Option<Vec<u8>>>(2)
            .ok_or("缺少收款行分配证明")?;
        let delivery: Delivery = serde_json::from_slice(&raw).map_err(|_| "分配证明损坏")?;
        let verified = delivery.verify(self.genesis, &self.offbank)?;
        if verified.hash != hash
            || verified.seq != seq
            || verified.payer != *payer
            || verified.rows.len() != rows.len()
        {
            return Err("待分配明细不完整".into());
        }
        for (row, detail) in rows.iter().zip(&verified.rows) {
            if row.get::<_, Vec<u8>>(1) != detail.encode()
                || row.get::<_, Vec<u8>>(3) != hash.as_bytes()
            {
                return Err("分配摘要不符".into());
            }
            let (id, user, amount) = detail;
            let wallet: &[u8] = user.as_ref();
            let key = row.get::<_, Vec<u8>>(0);
            if row.get::<_, Vec<u8>>(4) != wallet
                || row.get::<_, String>(5) != amount.to_string()
                || key != incoming_key(self.genesis, payer, id)
            {
                return Err("收款钱包、金额或请求号与原明细不符".into());
            }
            let balance = account(tx, user)?;
            balance
                .available
                .checked_add(balance.frozen)
                .and_then(|v| v.checked_add(*amount))
                .ok_or("入账溢出")?;
            tx.execute("UPDATE accounts SET available_fen=available_fen+$2::text::numeric WHERE account_id=$1",&[&wallet,&amount.to_string()]).map_err(sql)?;
            tx.execute("UPDATE requests SET request_state='credited',payment_data=NULL WHERE request_hash=$1",&[&key]).map_err(sql)?;
            movement(
                tx,
                head,
                user,
                "credit",
                *amount,
                0,
                Some(&hex::encode(id)),
                Some(&hex::encode(&key)),
                None,
            )?;
            tx.execute(
                "UPDATE entries SET other_offbank=$1 WHERE receipt_id=$2 AND entry_type='credit'",
                &[&offbank_text(payer)?, &hex::encode(key)],
            )
            .map_err(sql)?;
        }
        Ok(())
    }
}
