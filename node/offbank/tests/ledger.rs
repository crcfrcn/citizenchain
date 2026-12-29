//! 只允许使用本轮启动的 PostgreSQL 及合成账户。
use super::*;
use onpsql::{db::embedded, Cluster, Store};
use std::{net::TcpListener, path::PathBuf};

struct Scratch(PathBuf);
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

pub(crate) fn head(n: u32) -> Head {
    Head {
        height: n,
        hash: H256::from_low_u64_be(n as u64),
    }
}
pub(crate) fn user() -> AccountId32 {
    AccountId32::new([5; 32])
}
pub(crate) fn offbank(city: &[u8]) -> InstitutionCidNumber {
    genesis::cid::official_derive::city_registry_cid(city)
        .unwrap()
        .into_bytes()
        .try_into()
        .unwrap()
}
pub(crate) fn isolated(test: impl FnOnce(&Store, &OffbankLedger)) {
    let base = std::env::temp_dir().canonicalize().unwrap().join(format!(
        "offbank-{}-{}",
        std::process::id(),
        rand::random::<u64>()
    ));
    std::fs::create_dir(&base).unwrap();
    let root = Scratch(base);
    let port = TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let cluster = Cluster::start(embedded::Config {
        bin: std::env::var_os("ONPSQL_TEST_PG_BIN").unwrap().into(),
        data: root.0.join("pgdata"),
        archive: None,
        port,
    })
    .unwrap();
    let store = Store::open(&cluster.maintenance_url()).unwrap();
    let ledger = open(&store, signed_terms().offbank_cid.try_into().unwrap());
    test(&store, &ledger);
}
pub(crate) fn open(store: &Store, id: InstitutionCidNumber) -> OffbankLedger {
    let pool = store.offbank(std::str::from_utf8(&id).unwrap()).unwrap();
    OffbankLedger::open(pool, id, H256::repeat_byte(11), head(0), 0, true).unwrap()
}
pub(crate) fn deposit(l: &OffbankLedger, n: u128) {
    let offbank_cid = l.offbank.clone();
    let mut events = vec![Event::Opened {
        user: user(),
        offbank_cid: offbank_cid.clone(),
    }];
    if n > 0 {
        events.push(Event::Deposited {
            user: user(),
            offbank_cid,
            amount: n,
            deposit_id: 1,
        });
    }
    l.finalize(head(1), head(0).hash, &events).unwrap();
}

#[test]
#[ignore = "塔塔隔离 PostgreSQL 19"]
fn deregistration_clears_local_book_and_is_idempotent() {
    isolated(|store, l| {
        let other = open(store, offbank(b"GZ018"));
        deposit(&other, 200);
        deposit(l, 100);
        l.reserve_item(head(1), &user(), H256::repeat_byte(7), item(25))
            .unwrap();
        l.prepare_batch(head(1), 1, offbank::solvency::MIN_CAPITAL)
            .unwrap()
            .unwrap();
        assert!(l.deregister(head(0), head(3), 7).is_err());
        assert!(l.has_pending().unwrap());
        let previous = l.retirement_head().unwrap();
        l.deregister(previous, head(3), 7).unwrap();
        l.deregister(previous, head(3), 7).unwrap();
        l.reconcile(head(3), 0, 7, 0).unwrap();
        l.pool
            .with_client(|conn| {
                let row = conn
                    .query_one(
                        "SELECT
                EXISTS(SELECT FROM funds) OR EXISTS(SELECT FROM entries)
                OR EXISTS(SELECT FROM holds) OR EXISTS(SELECT FROM settlements)
                OR EXISTS(SELECT FROM requests) OR EXISTS(SELECT FROM challenges)
                OR EXISTS(SELECT FROM mandates)",
                        &[],
                    )
                    .map_err(sql)?;
                assert!(!row.get::<_, bool>(0));
                Ok(())
            })
            .unwrap();
        assert_eq!(other.total(head(1)).unwrap(), 200);
    });
}

// 真实 SCALE 交易和合成最终事件共用生产核验入口。只使用本轮隔离测试密钥。
pub(crate) struct FinalBlock {
    pub body: Vec<sp_runtime::OpaqueExtrinsic>,
    pub records: Vec<crate::Record>,
}
impl FinalBlock {
    pub fn signed(l: &OffbankLedger, b: &Batch) -> Self {
        use sp_core::{Pair, sr25519};
        let offbank = l.offbank.clone();
        let pair = sr25519::Pair::generate().0;
        let signer = AccountId32::from(pair.public());
        let role = b"OFFBANK_OPERATOR".to_vec().try_into().unwrap();
        let main = AccountId32::new([9; 32]);
        let digest = offbank::batch_item::batch_signing_hash::<runtime::Runtime>(
            l.genesis, &offbank, &role, &main, b.seq, &b.hash, &b.items, offbank::batch_item::debit_hash(&b.debits),
        );
        let tx = runtime::Transaction::build_signed_extrinsic_local(
            runtime::RuntimeCall::Offbank(offbank::Call::settle {
                actor_cid_number: offbank,
                actor_role_code: role,
                institution_account_id: main,
                batch_seq: b.seq,
                batch_hash: b.hash,
                batch: b.items.clone().try_into().unwrap(),
                debits: b.debits.clone(),
                proofs: b.proofs.clone().try_into().unwrap(),
                batch_signature: pair.sign(&digest).0.to_vec().try_into().unwrap(),
            }),
            l.genesis,
            0,
            &pair,
        );
        Self::from_tx(l, b, tx, signer)
    }
    pub fn from_tx(
        l: &OffbankLedger,
        b: &Batch,
        tx: runtime::UncheckedExtrinsic,
        signer: AccountId32,
    ) -> Self {
        use runtime::{RuntimeEvent as E, configs::AccountEvent};
        let source = reserve_account(&l.offbank);
        let mut events = Vec::new();
        for i in &b.items {
            if i.amount > 0 {
                events.push(E::Balances(AccountEvent::Transfer {
                    from: source.clone(),
                    to: i.recipient_account_id.clone(),
                    amount: i.amount,
                }));
            }
        }
        let fee = offbank::solvency::settlement_fee(b.items.iter().map(|i| i.fee).sum());
        if fee > 0 {
            events.push(E::Balances(AccountEvent::Withdraw {
                who: source,
                amount: fee,
            }));
        }
        events.push(E::Offbank(Event::OffbankBatchSettled {
            offbank_cid: l.offbank.clone(),
            batch_seq: b.seq,
            batch_hash: b.hash,
            submitter: signer,
            item_count: b.items.len() as u32,
            total_debit: b.items.iter().map(|i| i.amount + i.fee).sum(),
        }));
        events.push(E::System(frame_system::Event::ExtrinsicSuccess {
            dispatch_info: Default::default(),
        }));
        let records = events
            .into_iter()
            .map(|event| crate::Record {
                phase: frame_system::Phase::ApplyExtrinsic(0),
                event,
                topics: vec![],
            })
            .collect();
        Self {
            body: vec![tx.into()],
            records,
        }
    }
    pub fn hash(&self) -> H256 {
        sp_io::hashing::blake2_256(&self.body[0].encode()).into()
    }
    pub fn apply(&self, l: &OffbankLedger, height: u32, chain: crate::ChainState) -> Result<()> {
        let mut proofs = crate::block_executions(l.genesis, &self.records, &self.body)?;
        let events = self
            .records
            .iter()
            .filter_map(|r| match &r.event {
                runtime::RuntimeEvent::Offbank(e) => Some(e.clone()),
                _ => None,
            })
            .collect::<Vec<_>>();
        l.finalize_checked(
            head(height),
            head(height - 1).hash,
            &events,
            &mut proofs,
            Some(chain),
        )
    }
}

pub(crate) fn totals(count: u64, seq: u64, liability: u128) -> crate::ChainState {
    crate::ChainState {
        count,
        seq,
        liability,
        balance: liability + offbank::solvency::MIN_CAPITAL,
    }
}

pub(crate) fn proof(fee: u128, withdraw_id: u64) -> offbank::Approval<u32> {
    offbank::Approval {
        deposit_id: 1,
        withdraw_id,
        max_fee: fee,
        expires_at: 5,
        signer: AccountId32::new([4; 32]),
        actor_role_code: b"SETTLE".to_vec().try_into().unwrap(),
        debits: Default::default(),
        signature: vec![0; 64].try_into().unwrap(),
    }
}
pub(crate) fn item(amount: u128) -> Item {
    Item {
        recipient_subject: offbank::Recipient::Institution(offbank(b"GZ001")),
        recipient_account_id: AccountId32::new([7; 32]),
        amount,
        fee: 2,
    }
}
#[test]
#[ignore = "塔塔隔离 PostgreSQL 19"]
fn exit_reads_only_the_existing_finalized_ledger() {
    isolated(|store, l| {
        let name = std::str::from_utf8(&l.offbank).unwrap();
        let reader = store.offbank_reader(name).unwrap();
        let verify = |h: Head| OffbankLedger::check_exit(&reader, &l.offbank, l.genesis, h.hash, 0);
        assert!(verify(head(0)).is_ok());
        assert!(verify(head(1)).is_err());
        assert!(
            reader
                .with_client(|c| c
                    .execute("DELETE FROM accounts WHERE FALSE", &[])
                    .map_err(sql))
                .is_err()
        );
        deposit(l, 0);
        assert!(verify(head(1)).is_err());
        assert!(
            store
                .offbank_reader(std::str::from_utf8(&offbank(b"GZ002")).unwrap())
                .is_err()
        );
    });
}

#[test]
#[ignore = "塔塔隔离 PostgreSQL 19"]
fn separate_offbanks_and_persistent_withdrawal() {
    isolated(|store, l| {
        let other = open(store, offbank(b"GZ001"));
        deposit(l, 100);
        deposit(&other, 20);
        assert!(l
            .freeze(head(1), &user(), Some(99), &proof(5, 1), &[1; 32])
            .is_err());
        l.freeze(head(1), &user(), Some(60), &proof(5, 1), &[2; 32])
            .unwrap();
        let restarted = open(store, l.offbank.clone());
        let mut expected = proof(5,1);
        expected.debits = vec![offbank::Debit { source: user(), amount: 60, fee: 5 }].try_into().unwrap();
        assert_eq!(restarted.pending_proof(head(1),&user(),Some(60)).unwrap(),Some((0,expected.encode())));
        assert!(restarted.pending_proof(head(1),&user(),None).is_err());
        assert_eq!(restarted.balance(head(1), &user()).unwrap().available, 35);
        assert!(restarted
            .freeze(head(1), &user(), Some(5), &proof(5, 1), &[3; 32])
            .is_err());
        assert_eq!(other.balance(head(1), &user()).unwrap().available, 20);
        let event = Event::Withdrawn {
            offbank_cid: l.offbank.clone(),
            user: user(),
            amount: 60,
            fee: 3,
            withdraw_id: 1,
        };
        restarted.finalize(head(2), head(1).hash, &[event]).unwrap();
        assert_eq!(restarted.balance(head(2), &user()).unwrap().available, 37);
        assert_eq!(restarted.total(head(2)).unwrap(), 37);
        assert!(restarted
            .freeze(head(2), &user(), None, &proof(0, 1), &[4; 32])
            .is_err());
    })
}
#[test]
#[ignore = "塔塔隔离 PostgreSQL 19"]
fn competing_debit_and_withdraw_only_one_can_consume_funds() {
    isolated(|_, l| {
        deposit(l, 100);
        std::thread::scope(|s| {
            let withdraw = s.spawn(|| l.freeze(head(1), &user(), Some(70), &proof(5, 1), &[1; 32]));
            let debit =
                s.spawn(|| l.reserve_item(head(1), &user(), H256::repeat_byte(1), item(70)));
            assert_ne!(
                withdraw.join().unwrap().is_ok(),
                debit.join().unwrap().is_ok()
            );
        });
        assert_eq!(l.total(head(1)).unwrap(), 100);
    })
}
#[test]
#[ignore = "塔塔隔离 PostgreSQL 19"]
fn close_cascades_only_this_offbank_and_reopen_cannot_restore() {
    isolated(|store, l| {
        let other = open(store, offbank(b"GZ001"));
        deposit(l, 100);
        deposit(&other, 20);
        l.freeze(head(1), &user(), Some(98), &proof(2, 1), &[1; 32])
            .unwrap();
        l.finalize(
            head(2),
            head(1).hash,
            &[Event::Withdrawn {
                offbank_cid: l.offbank.clone(),
                user: user(),
                amount: 98,
                fee: 2,
                withdraw_id: 1,
            }],
        )
        .unwrap();
        let now = 1_800_000_000_000;
        let old = l.challenge(head(2), &user(), 33, now).unwrap();
        l.challenge(head(2), &user(), 35, now).unwrap();
        l.freeze(head(2), &user(), None, &proof(0, 1), &[3; 32])
            .unwrap();
        assert!(l.challenge(head(2), &user(), 33, now).is_err());
        l.finalize(
            head(3),
            head(2).hash,
            &[Event::Closed {
                offbank_cid: l.offbank.clone(),
                user: user(),
            }],
        )
        .unwrap();
        l.pool
            .with_client(|db| {
                for table in ["accounts", "entries", "holds", "requests", "mandates", "challenges"] {
                    assert!(db
                        .query(&format!("SELECT FROM {table}"), &[])
                        .unwrap()
                        .is_empty());
                }
                Ok(())
            })
            .unwrap();
        let restarted = open(store, l.offbank.clone());
        assert!(restarted.finalize(head(1), head(0).hash, &[]).is_err());
        restarted
            .finalize(
                head(4),
                head(3).hash,
                &[Event::Opened {
                    offbank_cid: l.offbank.clone(),
                    user: user(),
                }],
            )
            .unwrap();
        assert_eq!(
            restarted.balance(head(4), &user()).unwrap(),
            Balance {
                available: 0,
                frozen: 0,
                deposit: 0,
                withdrawal: 0
            }
        );
        let mut a = signed_terms();
        a.offbank_cid = restarted.offbank.to_vec();
        a.authorization_id = old;
        a.valid_until_ms = now + 600000;
        assert!(!restarted.challenged(head(4), &a, now).unwrap());
        assert_eq!(other.total(head(1)).unwrap(), 20);
    })
}

pub(crate) fn signed_terms() -> Authorization {
    let gold: serde_json::Value =
        serde_json::from_str(include_str!("../../../runtime/genesis/gold/domain.json")).unwrap();
    let raw = gold["vectors"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["op_tag"] == "0x27")
        .unwrap();
    let mut a =
        Authorization::parse(&hex::decode(raw["scale_payload_hex"].as_str().unwrap()).unwrap())
            .unwrap();
    a.genesis_hash = [11; 32];
    a.payer_account_id = user().into();
    a
}
fn sign(l: &OffbankLedger, a: &mut Authorization, at: Head, now: u64) {
    a.authorization_id = l.challenge(at, &user(), 33, now).unwrap();
    a.valid_until_ms = now + 600000;
}
#[test]
#[ignore = "塔塔隔离 PostgreSQL 19"]
fn payment_replay_revocation_and_restart(){
    isolated(|store,_|{
        let mut a=signed_terms();
        let l=open(store,a.offbank_cid.clone().try_into().unwrap());
        deposit(&l,2000);
        let now=1_800_000_000_000;
        sign(&l,&mut a,head(1),now);
        a.immediate=true;
        let paid=l.apply(head(1),&a,Some(&[1]),&"a".repeat(64),1,now).unwrap().unwrap();
        assert_eq!(l.apply(head(1),&a,Some(&[1]),&"a".repeat(64),1,now).unwrap(),Some(paid.clone()));
        assert!(l.apply(head(1),&a,Some(&[1]),&"b".repeat(64),1,now).is_err());
        let b=l.apply(head(1),&a,None,&"b".repeat(64),1,now).unwrap().unwrap();
        assert_ne!(paid.receipt_id,b.receipt_id);
        let before=l.balance(head(1),&user()).unwrap().available;
        assert_eq!(l.apply(head(1),&a,None,&"b".repeat(64),1,now).unwrap(),Some(b));
        assert_eq!(l.balance(head(1),&user()).unwrap().available,before);
        l.observe_revocation(head(1),a.payer_account_id,a.authorization_id).unwrap();
        drop(l);
        let l=open(store,a.offbank_cid.clone().try_into().unwrap());
        assert!(l.apply(head(1),&a,None,&"c".repeat(64),1,now).is_err());
        assert_eq!(l.lookup(&a,&"a".repeat(64)).unwrap(),Some(paid));
    });
}
#[test]
#[ignore = "塔塔隔离 PostgreSQL 19"]
fn insufficient_funds_do_not_revoke_authority(){
    isolated(|store,_|{
        let mut a=signed_terms();
        let l=open(store,a.offbank_cid.clone().try_into().unwrap());
        deposit(&l,100);
        let now=1_800_000_000_000;
        sign(&l,&mut a,head(1),now);
        a.immediate=false;
        assert!(l.apply(head(1),&a,Some(&[1]),&"a".repeat(64),1,a.valid_until_ms).is_err());
        assert_eq!(l.apply(head(1),&a,Some(&[1]),&"a".repeat(64),1,now).unwrap(),None);
        for _ in 0..3 {
            assert_eq!(l.apply(head(1),&a,None,&"b".repeat(64),1,now).unwrap_err(),"余额不足");
        }
        l.finalize(head(2),head(1).hash,&[Event::Deposited{offbank_cid:l.offbank.clone(),user:user(),amount:1000,deposit_id:2}]).unwrap();
        assert_eq!(l.apply(head(2),&a,None,&"b".repeat(64),1,now+600001).unwrap_err(),"余额不足");
        assert_eq!(l.read(head(2),&Reader::Wallet(a.payer_account_id),Query::Payment{request_id:"b".repeat(64)}).unwrap_err(),"余额不足");
        // 新充值只可用于新的资金请求。
        assert!(l.apply(head(2),&a,None,&"c".repeat(64),1,now+600001).unwrap().is_some());
    });
}

impl OffbankLedger {
    pub(crate) fn reserve_item(
        &self,
        at: Head,
        user: &AccountId32,
        request: H256,
        item: Item,
    ) -> Result<()> {
        self.transaction(false, |tx, head| {
            if head != at || item.amount == 0 {
                return Err("无效请求".into());
            }
            // 用规范授权与同一请求键构造已通过验签的商户流水，禁止以汇总项冒充单次付款。
            let mut a=signed_terms();
            a.offbank_cid=self.offbank.to_vec();
            a.amount=item.amount;
            a.max_fee=item.fee;
            a.payer_account_id=user.clone().into();
            a.recipient_account_id=item.recipient_account_id.clone().into();
            a.recipient_subject=match &item.recipient_subject {
                Recipient::Institution(cid)=>(0,cid.to_vec()),
                Recipient::Person(cid)=>(1,cid.to_vec()),
                _=>return Err("夹具仅用于商户付款".into())
            };
            a.authorization_id=sp_io::hashing::blake2_256(request.as_bytes());
            a.immediate=true;
            assert!(a.valid());
            let id=hex::encode(a.authorization_id);
            let hash=payment_key(&a,&id);
            Self::debit(tx,user,hash,item)?;
            tx.execute("INSERT INTO mandates(authorization_id,account_id,authorization_data,signed_proof,request_id,created_at)
                VALUES($1,$2,$3,$4,$5,1) ON CONFLICT (authorization_id) DO NOTHING",
                &[&&a.authorization_id[..],&&a.payer_account_id[..],&a.encode(),&&[7u8;64][..],&id]).map_err(sql)?;
            tx.execute("UPDATE requests SET authorization_id=$1,request_id=$2,paid_at=1 WHERE request_hash=$3",
                &[&&a.authorization_id[..],&id,&hash.as_bytes()]).map_err(sql)?;
            Ok(())
        })
    }
}

#[test]
fn request_id_is_canonical_and_offbank_scoped() {
    let id = "ab".repeat(32);
    assert!(valid_request(&id));
    for bad in ["0".repeat(64), "A".repeat(64), "a".repeat(63), format!("0x{id}")] {
        assert!(!valid_request(&bad));
    }
    let a = signed_terms();
    let mut b = a.clone();
    b.recipient_subject.1[0] ^= 1;
    b.payer_account_id[0] ^= 1;
    assert_eq!(payment_key(&a, &id), payment_key(&b, &id));
    b.genesis_hash[0] ^= 1;
    assert_ne!(payment_key(&a, &id), payment_key(&b, &id));
}

#[test]
#[ignore = "塔塔隔离 PostgreSQL 19"]
fn concurrent_retries_and_deferred_authorization_are_durable() {
    isolated(|store, _| {
        let mut a = signed_terms();
        let l = open(store, a.offbank_cid.clone().try_into().unwrap());
        deposit(&l, 5000);
        let now = 1_800_000_000_000;
        let id = "ab".repeat(32);
        let later = "cd".repeat(32);
        a.immediate = false;
        a.valid_until_ms = now + 600000;
        assert!(l.challenge(head(1), &user(), 34, now).is_err());
        a.authorization_id = l.challenge(head(1), &user(), 35, now).unwrap();
        assert!(!l.challenged(head(1), &a, now).unwrap());
        assert!(l.apply(head(1), &a, Some(&[1]), &id, 1, now).is_err());
        sign(&l, &mut a, head(1), now);
        assert_eq!(l.apply(head(1), &a, Some(&[1]), &id, 1, now).unwrap(), None);
        let status=||Query::Authorization{authorization_id:hex::encode(a.authorization_id)};
        let reader=Reader::Wallet(a.payer_account_id);
        let result=l.read(head(1),&reader,status()).unwrap();
        assert_eq!(result["state"],"active");
        assert!(result["receipt"].is_null());
        assert_eq!(l.read(head(1),&Reader::Merchant(a.recipient_subject.1.clone()),status()).unwrap(),result);
        assert!(l.read(head(1),&Reader::Merchant(b"wrong".to_vec()),status()).unwrap().is_null());
        let list=l.read(head(1),&reader,Query::Authorizations{state:"active".into(),cursor:serde_json::Value::Null,limit:10}).unwrap();
        assert_eq!(list["items"][0]["authorizationId"],result["authorizationId"]);
        drop(l);
        let l = open(store, a.offbank_cid.clone().try_into().unwrap());
        assert_eq!(l.apply(head(1), &a, Some(&[1]), &id, 1, now).unwrap(), None);
        assert!(l.apply(head(1), &a, None, &id, 1, now).is_err());
        let pay = || l.apply(head(1), &a, None, &later, 1, now).unwrap().unwrap();
        let first = std::thread::scope(|scope| {
            let worker = scope.spawn(pay);
            let result = pay();
            assert_eq!(result, worker.join().unwrap());
            result
        });
        assert_eq!(l.balance(head(1), &user()).unwrap().available,
            5000 - a.amount - first.fee.parse::<u128>().unwrap());
        let mut changed = a.clone();
        changed.amount += 1;
        assert!(l.apply(head(1), &changed, None, &later, 1, now).is_err());
        changed.recipient_subject.1[0] = b'A';
        sign(&l, &mut changed, head(1), now);
        assert!(l.apply(head(1), &changed, Some(&[1]), &later, 1, now).is_err());
        assert!(l.challenged(head(1), &changed, now).unwrap());
        assert_eq!(l.lookup(&a, &later).unwrap(), Some(first));
        l.reconcile(head(1), 1, 0, 5000).unwrap();
        assert!(l.reconcile(head(1), 2, 0, 5000).is_err());
        assert!(l.reconcile(head(1), 1, 1, 5000).is_err());
        assert!(l.reconcile(head(1), 1, 0, 5001).is_err());
    });
}

#[test]
#[ignore = "塔塔隔离 PostgreSQL 19"]
fn partial_database_is_not_reinitialized() {
    isolated(|store, l| {
        deposit(l, 123);
        let pool = || store.offbank(std::str::from_utf8(&l.offbank).unwrap()).unwrap();
        assert!(OffbankLedger::open(pool(), l.offbank.clone(), H256::zero(), head(0), 0, true).is_err());
        l.pool.with_client(|db| {
            db.batch_execute("ALTER TABLE entries RENAME TO missing").map_err(sql)
        }).unwrap();
        assert!(OffbankLedger::open(pool(), l.offbank.clone(), l.genesis, head(0), 0, true).is_err());
        l.pool.with_client(|db| {
            assert!(db.query_one("SELECT to_regclass('entries') IS NULL", &[]).unwrap().get::<_,bool>(0));
            db.batch_execute("ALTER TABLE missing RENAME TO entries").map_err(sql)
        }).unwrap();
        assert_eq!(open(store, l.offbank.clone()).total(head(1)).unwrap(), 123);
    });
}

#[test]
#[ignore = "塔塔隔离 PostgreSQL 19"]
fn different_wallets_compete_for_one_offbank_request() {
    isolated(|store, _| {
        let mut a = signed_terms();
        let mut b = a.clone();
        b.payer_account_id = [9; 32];
        b.recipient_subject.1[0] = b'A';
        let l = open(store, a.offbank_cid.clone().try_into().unwrap());
        deposit(&l, 2000);
        let other = AccountId32::new(b.payer_account_id);
        let offbank = l.offbank.clone();
        l.finalize(head(2), head(1).hash, &[
            Event::Opened { offbank_cid: offbank.clone(), user: other.clone() },
            Event::Deposited { offbank_cid: offbank, user: other.clone(), amount: 2000, deposit_id: 1 },
        ]).unwrap();
        let now = 1_800_000_000_000;
        sign(&l, &mut a, head(2), now);
        b.authorization_id = l.challenge(head(2), &other, 33, now).unwrap();
        b.valid_until_ms = a.valid_until_ms;
        a.immediate = true;
        b.immediate = true;
        let id = "de".repeat(32);
        let pay = |auth: &Authorization| l.apply(head(2), auth, Some(&[1]), &id, 1, now);
        std::thread::scope(|scope| {
            let worker = scope.spawn(|| pay(&a));
            let second = pay(&b);
            let first = worker.join().unwrap();
            assert_ne!(first.is_ok(), second.is_ok());
            assert_eq!(first.and(second).unwrap_err(), "付款请求号冲突");
        });
        let cost = a.amount + fee(a.amount, 1).unwrap();
        assert_eq!(l.balance(head(2), &user()).unwrap().available +
            l.balance(head(2), &other).unwrap().available, 4000 - cost);
        l.reconcile(head(2), 2, 0, 4000).unwrap();
    });
}

#[test]
#[ignore = "塔塔隔离 PostgreSQL 19"]
fn final_credit_overflow_rolls_back_whole_block() {
    isolated(|_, l| {
        deposit(l, u128::MAX - 1);
        let credit = |deposit_id| Event::Deposited {
            offbank_cid: l.offbank.clone(), user: user(), amount: 1, deposit_id,
        };
        assert!(l.finalize(head(2), head(1).hash, &[credit(2), credit(3)]).is_err());
        assert_eq!(l.head().unwrap(), head(1));
        assert_eq!(l.balance(head(1), &user()).unwrap().deposit, 1);
        l.finalize(head(2), head(1).hash, &[credit(2)]).unwrap();
        assert_eq!(l.total(head(2)).unwrap(), u128::MAX);
    });
}

#[test]
#[ignore = "塔塔隔离 PostgreSQL 19"]
fn close_requires_revocation_and_restored_snapshot_replays_deletion() {
    isolated(|store, _| {
        let mut a = signed_terms();
        a.immediate = false;
        let l = open(store, a.offbank_cid.clone().try_into().unwrap());
        deposit(&l, 0);
        let now = 1_800_000_000_000;
        sign(&l, &mut a, head(1), now);
        let id = "ef".repeat(32);
        l.apply(head(1), &a, Some(&[1]), &id, 1, now).unwrap();
        let mut close = proof(0, 0);
        close.deposit_id = 0;
        assert!(l.freeze(head(1), &user(), None, &close, &[3;32]).is_err());
        l.observe_revocation(head(1),a.payer_account_id,a.authorization_id).unwrap();
        l.observe_revocation(head(1),a.payer_account_id,a.authorization_id).unwrap();
        l.freeze(head(1), &user(), None, &close, &[3;32]).unwrap();
        // 仅在隔离库模拟恢复至销户事件前的逻辑快照，不接触运行节点的备份。
        let tables = ["checkpoints", "accounts", "entries", "holds", "mandates"];
        l.pool.with_client(|db| {
            for table in tables {
                db.batch_execute(&format!("CREATE TABLE copy{table} AS TABLE {table}")).map_err(sql)?;
            }
            Ok(())
        }).unwrap();
        let closed = || Event::Closed { offbank_cid:l.offbank.clone(), user:user() };
        l.finalize(head(2), head(1).hash, &[closed()]).unwrap();
        assert!(l.terms(&a.authorization_id).is_err());
        l.pool.with_client(|db| {
            db.batch_execute("DELETE FROM checkpoints").map_err(sql)?;
            for table in tables {
                db.batch_execute(&format!("INSERT INTO {table} OVERRIDING SYSTEM VALUE SELECT * FROM copy{table}; DROP TABLE copy{table}")).map_err(sql)?;
            }
            Ok(())
        }).unwrap();
        let restored = open(store, l.offbank.clone());
        assert!(restored.reconcile(head(2), 0, 0, 0).is_err());
        restored.finalize(head(2), head(1).hash, &[closed()]).unwrap();
        restored.reconcile(head(2), 0, 0, 0).unwrap();
        assert!(restored.terms(&a.authorization_id).is_err());
        restored.finalize(head(3), head(2).hash,
            &[Event::Opened { offbank_cid:l.offbank.clone(), user:user() }]).unwrap();
        assert!(restored.apply(head(3), &a, Some(&[1]), &id, 1, now+2).is_err());
        assert!(restored.apply(head(3), &a, None, &"ab".repeat(32), 1, now+2).is_err());
    });
}

#[test]
#[ignore = "塔塔隔离 PostgreSQL 19"]
fn lost_payment_proof_blocks_new_and_recovered_batch() {
    isolated(|_,l|{
        deposit(l,100);
        l.reserve_item(head(1),&user(),H256::repeat_byte(7),item(10)).unwrap();
        let update=|proof:Option<Vec<u8>>| l.transaction(false,|tx,_|{
            tx.execute("UPDATE mandates SET signed_proof=$1",&[&proof.unwrap_or_default()]).map_err(sql)?;
            Ok(())
        }).unwrap();
        update(None);
        assert_eq!(l.prepare_batch(head(1),10, offbank::solvency::MIN_CAPITAL).err().unwrap(),"缺少原付款签名依据");
        update(Some(vec![7;64]));
        assert!(l.prepare_batch(head(1),10, offbank::solvency::MIN_CAPITAL).unwrap().is_some());
        update(None);
        assert!(l.prepare_batch(head(1),10, offbank::solvency::MIN_CAPITAL).is_err());
    });
}

#[test]
#[ignore = "塔塔隔离 PostgreSQL 19"]
fn single_payment_is_atomic_and_scope_checked() {
    use qr_protocol::sign::mandate::OffbankPay;
    use serde_json::{json,Value};
    isolated(|store,_|{
        let a=signed_terms();
        let l=open(store,a.offbank_cid.clone().try_into().unwrap());
        deposit(&l,2000);
        let other=AccountId32::new([8;32]);
        l.finalize(head(2),head(1).hash,&[Event::Opened{user:other.clone(),offbank_cid:l.offbank.clone()}]).unwrap();
        let now=1800000000000;
        let mut p=OffbankPay{genesis_hash:l.genesis.0,offbank_cid:l.offbank.to_vec(),payer_account_id:user().into(),
            recipient_offbank_cid:l.offbank.to_vec(),recipient_account_id:other.clone().into(),amount:500,max_fee:100,
            request_id:l.challenge(head(2),&user(),33,now).unwrap(),valid_until_ms:now+600000,registration_id:[0x55;32],expires_at_ms:now+86400000};
        assert!(l.pay(head(2),&p,1,now).is_err());
        p.request_id=l.challenge(head(2),&user(),35,now).unwrap();
        let mut wrong=p.clone();
        wrong.recipient_offbank_cid[0]=b'X';
        assert_eq!(l.pay(head(2),&wrong,1,now).unwrap_err(),"跨行暂不可用");
        assert!(l.transfer(head(2),&p,&[],1,now,None).is_err());
        let charge=l.pay(head(2),&p,1,now).unwrap();
        let restarted=open(store,l.offbank.clone());
        restarted.transaction(false,|tx,_|{
            let row=tx.query_one("SELECT signed_proof,payment_data FROM requests WHERE request_id=$1",&[&hex::encode(p.request_id)]).map_err(sql)?;
            assert_eq!(row.get::<_,Vec<u8>>(0),vec![7;64]);
            assert_eq!(row.get::<_,Vec<u8>>(1),p.encode());
            Ok(())
        }).unwrap();
        assert_eq!(restarted.pay(head(2),&p,1,now+600001).unwrap(),charge);
        p.amount+=1;
        assert!(l.pay(head(2),&p,1,now).is_err());
        assert_eq!(l.balance(head(2),&other).unwrap().available,500);
        assert_eq!(l.balance(head(2),&user()).unwrap().available,1500-fee(500,1).unwrap());
        l.reconcile(head(2),2,0,2000).unwrap();
        let mut denied=p.clone();
        denied.request_id=l.challenge(head(2),&user(),35,now).unwrap();
        denied.amount=5000;
        assert_eq!(l.pay(head(2),&denied,1,now).unwrap_err(),"余额不足");
        let denied_id=hex::encode(denied.request_id);
        assert_eq!(l.read(head(2),&Reader::Wallet(p.payer_account_id),Query::Payment{request_id:denied_id}).unwrap_err(),"余额不足");
        assert_eq!(l.pay(head(2),&denied,1,now+1).unwrap_err(),"余额不足");
        l.reconcile(head(2),2,0,2000).unwrap();
        let query=||Query::Payment{request_id:charge.request_id.clone()};
        for w in [p.payer_account_id,p.recipient_account_id] {
            assert_eq!(l.read(head(2),&Reader::Wallet(w),query()).unwrap(),json!(charge));
        }
        assert_eq!(l.read(head(2),&Reader::Wallet([1;32]),query()).unwrap(),Value::Null);
        let reader=Reader::Wallet(p.payer_account_id);
        let page=|cursor|Query::Entries{r#type:Value::Null,cursor,limit:1};
        let first=l.read(head(2),&reader,page(Value::Null)).unwrap();
        let cursor=first["nextCursor"].clone();
        assert_eq!(first["items"][0]["type"],"debit");
        assert_eq!(l.read(head(2),&reader,page(cursor.clone())).unwrap()["items"][0]["type"],"deposit");
        assert!(l.read(head(2),&Reader::Wallet(p.recipient_account_id),page(cursor)).is_err());
        assert!(l.read(head(2),&reader,page(json!("1.wrong"))).is_err());
        assert!(l.read(head(2),&reader,Query::Entries{r#type:Value::Null,cursor:Value::Null,limit:101}).is_err());
    });
}

#[test]
#[ignore = "塔塔隔离 PostgreSQL 19"]
fn internal_principal_never_leaves_offbank_and_fee_settles_once(){
    isolated(|store,_|{
        let a=signed_terms();
        let l=open(store,a.offbank_cid.clone().try_into().unwrap());
        deposit(&l,2000);
        let other=AccountId32::new([8;32]);
        l.finalize(head(2),head(1).hash,&[Event::Opened{user:other.clone(),offbank_cid:l.offbank.clone()}]).unwrap();
        let now=1800000000000;
        let mut original=None;
        for _ in 0..3 {
            let p=qr_protocol::sign::mandate::OffbankPay{genesis_hash:l.genesis.0,offbank_cid:l.offbank.to_vec(),payer_account_id:user().into(),
                recipient_offbank_cid:l.offbank.to_vec(),recipient_account_id:other.clone().into(),amount:500,max_fee:100,
                request_id:l.challenge(head(2),&user(),35,now).unwrap(),valid_until_ms:now+600000,registration_id:[0x55;32],expires_at_ms:now+86400000};
            let receipt=l.pay(head(2),&p,1,now).unwrap();
            original=Some((p,receipt));
        }
        let fee=fee(500,1).unwrap()*3;
        let batch=l.prepare_batch(head(2),1, offbank::solvency::MIN_CAPITAL).unwrap().unwrap();
        assert_eq!(batch.items.len(),1);
        assert_eq!(batch.items[0].amount,0);
        assert_eq!(batch.items[0].fee,fee);
        assert_eq!(batch.debits.as_slice(),&[offbank::Debit { source: user(), amount: 0, fee }]);
        assert_eq!(batch.items[0].recipient_account_id, reserve_account(&l.offbank));
        assert_eq!(batch.items[0].recipient_subject,Recipient::Institution(l.offbank.clone()));
        assert!(batch.groups.is_empty());
        l.reconcile(head(2),2,0,2000).unwrap();
        let block=FinalBlock::signed(&l,&batch);
        l.submitted(head(2),batch.seq,batch.hash,block.hash()).unwrap();
        block.apply(&l,3,totals(2,1,2000-fee)).unwrap();
        let restarted=open(store,l.offbank.clone());
        restarted.reconcile(head(3),2,1,2000-fee).unwrap();
        assert_eq!(restarted.balance(head(3),&other).unwrap().available,1500);
        let debits = restarted.withdrawal_debits(head(3),&other,500,10).unwrap();
        assert_eq!(debits.as_slice(),&[offbank::Debit { source: user(), amount: 500, fee: 10 }]);
        assert!(!restarted.has_pending().unwrap());
        let (p,receipt)=original.unwrap();
        assert_eq!(restarted.pay(head(3),&p,1,now).unwrap(),receipt);
    })
}

#[test]
#[ignore = "塔塔隔离 PostgreSQL 19"]
fn locked_requests_must_still_match_authorized_destinations() {
    isolated(|_, l| {
        deposit(l, 200);
        for i in 1..=2 {
            l.reserve_item(head(1), &user(), H256::repeat_byte(i), item(40))
                .unwrap();
        }
        let batch = l.prepare_batch(head(1), 10, 10).unwrap().unwrap();
        let change = |target: u8| {
            l.transaction(true,|tx,_|{
            let mut altered=item(40);
            altered.recipient_account_id=AccountId32::new([target;32]);
            tx.execute("UPDATE requests SET item_data=$1 WHERE request_hash=(SELECT request_hash FROM requests ORDER BY request_hash LIMIT 1)",
                &[&altered.encode()]).map_err(sql)?;
            Ok(())
        }).unwrap()
        };
        change(8);
        assert!(l.prepare_batch(head(1), 10, 10).is_err());
        assert!(
            l.submitted(head(1), 1, batch.hash, H256::repeat_byte(6))
                .is_err()
        );
        assert_eq!(l.pending_hash().unwrap(), None);
        change(7);
        let block = FinalBlock::signed(l, &batch);
        l.submitted(head(1), 1, batch.hash, block.hash()).unwrap();
        change(8);
        assert!(block.apply(l, 2, totals(1, 1, 116)).is_err());
        assert_eq!(l.head().unwrap(), head(1));
        assert_eq!(l.total(head(1)).unwrap(), 200);
        change(7);
        block.apply(l, 2, totals(1, 1, 116)).unwrap();
        assert_eq!(l.total(head(2)).unwrap(), 116);
    });
}

#[test]
#[ignore = "塔塔隔离 PostgreSQL 19"]
fn revoked_authorization_keeps_the_original_charge_without_settling_it() {
    isolated(|store, _| {
        let mut a = signed_terms();
        let l = open(store, a.offbank_cid.clone().try_into().unwrap());
        deposit(&l, 2000);
        let now = 1_800_000_000_000;
        sign(&l, &mut a, head(1), now);
        a.immediate = true;
        let id = "d1".repeat(32);
        let original = l
            .apply(head(1), &a, Some(&[1]), &id, 1, now)
            .unwrap()
            .unwrap();
        l.observe_revocation(head(1),a.payer_account_id,a.authorization_id).unwrap();
        assert!(
            l.apply(head(1), &a, None, &"d2".repeat(32), 1, now + 2)
                .is_err()
        );
        assert!(l.prepare_ready_batch(head(1), 10, 100, false, |_| super::BatchCheck::Reject)
            .unwrap().is_none());
        assert!(l.prepare_batch(head(1), 10, 100).unwrap().is_none());
        assert_eq!(
            open(store, l.offbank.clone()).lookup(&a, &id).unwrap(),
            Some(original)
        );
    });
}

#[test]
#[ignore = "塔塔隔离 PostgreSQL 19"]
fn failed_or_unknown_hash_never_releases_original_requests() {
    use runtime::RuntimeEvent as E;
    isolated(|store, l| {
        deposit(l, 100);
        l.reserve_item(head(1), &user(), H256::repeat_byte(17), item(20))
            .unwrap();
        let batch = l.prepare_batch(head(1), 10, 100).unwrap().unwrap();
        let block = FinalBlock::signed(l, &batch);
        let hash = block.hash();
        l.submitted(head(1), batch.seq, batch.hash, hash).unwrap();
        let failed = crate::Record {
            phase: frame_system::Phase::ApplyExtrinsic(0),
            event: E::System(frame_system::Event::ExtrinsicFailed {
                dispatch_error: sp_runtime::DispatchError::BadOrigin,
                dispatch_info: Default::default(),
            }),
            topics: vec![],
        };
        let mut empty = crate::Executions::new();
        assert!(!crate::check_pending(hash, &[], &[], &empty).unwrap());
        assert!(crate::check_pending(hash, &block.body, &[failed], &empty).unwrap());
        l.record_failure(head(2), hash).unwrap();
        assert!(l.failed_batch(head(1)).unwrap().is_none());
        l.finalize_checked(
            head(2),
            head(1).hash,
            &[],
            &mut empty,
            Some(totals(1, 0, 100)),
        )
        .unwrap();
        let recovered = open(store, l.offbank.clone());
        assert_eq!(recovered.pending_hash().unwrap(), Some(hash));
        assert_eq!(recovered.total(head(2)).unwrap(), 100);
        assert_eq!(recovered.balance(head(2), &user()).unwrap().available, 78);
        assert!(recovered.has_pending().unwrap());
        assert!(recovered.prepare_batch(head(2), 10, 100).unwrap().is_none());
        assert!(
            recovered
                .submitted(head(2), batch.seq, batch.hash, H256::zero())
                .is_err()
        );
        let failure = recovered.failed_batch(head(2)).unwrap().unwrap();
        assert_eq!(failure.transaction, hash);
        recovered.requeue_failed(&failure).unwrap();
        assert_eq!(recovered.pending_hash().unwrap(), None);
        assert_eq!(recovered.total(head(2)).unwrap(), 100);
        assert_eq!(recovered.prepare_batch(head(2), 10, 100).unwrap().unwrap().hash, batch.hash);
    });
}


#[test]
#[ignore = "塔塔隔离 PostgreSQL 19"]
fn pq_hold_preserves_exact_approval_on_reopen() {
    use crate::keystore::SigningKey;
    let key = SigningKey::from_child(2, zeroize::Zeroizing::new([43;32])).unwrap();
    let signer = key.account();
    let slot = std::sync::RwLock::new(Some(key));
    isolated(|store,l| {
        deposit(l,100);
        let mut a = proof(5,1);
        a.signer = signer;
        a.debits = l.withdrawal_debits(head(1),&user(),60,5).unwrap();
        let digest = offbank::batch_item::approval_hash::<runtime::Runtime>(
            l.genesis,1,&l.offbank,&user(),Some(60),&a);
        a.signature = SigningKey::sign_batch(&slot,&digest).unwrap().try_into().unwrap();
        l.freeze(head(1),&user(),Some(60),&a,&digest).unwrap();
        let restarted = open(store,l.offbank.clone());
        assert_eq!(restarted.pending_proof(head(1),&user(),Some(60)).unwrap(),Some((0,a.encode())));
    });
}
