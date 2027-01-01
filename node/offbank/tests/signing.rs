//! 验证清算登记、注销和更新调用布局及输入边界。

use crate::commands::build_register_call_data;
use crate::commands::build_unregister_call_data;
use crate::commands::build_update_endpoint_call_data;
use crate::commands::parse_signer_public_key;
use codec::{DecodeAll, Encode};

fn registration() -> super::VerifiedRegistration {
    super::VerifiedRegistration {
        registration_id: None,
        amount: offbank::solvency::MIN_CAPITAL,
        expected: [7; 32],
        expires_at: 600,
        approvals: vec![],
    }
}

#[test]
fn register_call_data_starts_with_pallet_and_call() {
    let cd = build_register_call_data(
        "AH001-SCB0V-123456789-2026",
        "ROLE_A",
        "12D3KooWAbcDef0123456789012345678901234567890123456",
        "rpc.example.com",
        9944,
        &registration(),
    )
    .unwrap();
    assert_eq!(cd[0], 19);
    assert_eq!(cd[1], 7);
    assert!(matches!(
        runtime::RuntimeCall::decode_all(&mut cd.as_slice()).unwrap(),
        runtime::RuntimeCall::Offbank(offbank::Call::register_offbank {
            rpc_port: 9944,
            amount: 100_000_000,
            ..
        })
    ));
}

#[test]
fn register_call_rejects_empty_cid() {
    let err = build_register_call_data(
        "",
        "ROLE_A",
        "12D3KooWaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
        "x.com",
        9944,
        &registration(),
    )
    .unwrap_err();
    assert!(err.contains("actor_cid_number"));
}

#[test]
fn offbank_port_boundaries_apply_to_registration_and_updates() {
    let cid = "AH001-SCB0V-123456789-2026";
    for port in [0, 80, 442, 443, 444, 1023, 1024, 8443, u16::MAX] {
        let allowed = matches!(port, 443 | 1024..=65535);
        let registered = build_register_call_data(
            cid, "ROLE_A", "12D3KooWaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
            "offbank.example", port, &registration(),
        );
        let updated = build_update_endpoint_call_data(cid, "ROLE_A", "offbank.example", port, &registration());
        assert_eq!(registered.is_ok(), allowed, "register {port}");
        assert_eq!(updated.is_ok(), allowed, "update {port}");
    }
}

#[test]
fn register_call_rejects_low_port() {
    let err = build_register_call_data(
        "S",
        "ROLE_A",
        "12D3KooWaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
        "x.com",
        80,
        &registration(),
    )
    .unwrap_err();
    assert!(err.contains("rpc_port"));
}

#[test]
fn all_offbank_calls_decode_as_actual_runtime_calls_with_the_selected_role() {
    let cid = "AH001-SCB0V-123456789-2026";
    for role in ["ROLE_A", "ROLE_B"] {
        let register = build_register_call_data(
            cid,
            role,
            "12D3KooWAbcDef0123456789012345678901234567890123456",
            "rpc.example.com",
            9944,
            &registration(),
        )
        .unwrap();
        let expected = runtime::RuntimeCall::Offbank(offbank::pallet::Call::register_offbank {
            actor_cid_number: cid.as_bytes().to_vec().try_into().unwrap(),
            actor_role_code: role.as_bytes().to_vec().try_into().unwrap(),
            peer_id: b"12D3KooWAbcDef0123456789012345678901234567890123456"
                .to_vec()
                .try_into()
                .unwrap(),
            rpc_domain: b"rpc.example.com".to_vec().try_into().unwrap(),
            rpc_port: 9944,
            amount: offbank::solvency::MIN_CAPITAL,
            expected: [7; 32],
            expires_at: 600,
            approvals: vec![],
        });
        assert_eq!(register, expected.encode());
        assert!(
            matches!(runtime::RuntimeCall::decode_all(&mut register.as_slice()).unwrap(),runtime::RuntimeCall::Offbank(offbank::pallet::Call::register_offbank{actor_role_code,..}) if actor_role_code.as_slice()==role.as_bytes())
        );
        let update = build_update_endpoint_call_data(cid, role, "new.example.com", 9443, &registration()).unwrap();
        assert_eq!(&update[..2], &[19, 8]);
        assert!(
            matches!(runtime::RuntimeCall::decode_all(&mut update.as_slice()).unwrap(),runtime::RuntimeCall::Offbank(offbank::pallet::Call::update_offbank{actor_cid_number,actor_role_code,new_domain,new_port,expected,expires_at,approvals}) if actor_cid_number.as_slice()==cid.as_bytes()&&actor_role_code.as_slice()==role.as_bytes()&&new_domain.as_slice()==b"new.example.com"&&new_port==9443&&expected==[7;32]&&expires_at==600&&approvals.is_empty())
        );
        let old_update = ([19u8,8], cid.as_bytes(), role.as_bytes(), b"new.example.com".as_slice(), 9443u16).encode();
        assert!(runtime::RuntimeCall::decode_all(&mut old_update.as_slice()).is_err());
        let unregister = build_unregister_call_data(cid, role, &registration()).unwrap();
        assert_eq!(&unregister[..2], &[19, 9]);
        // 两参数旧注销缺少资金与联署，不能被当前 Runtime 受理。
        let old = ([19u8, 9], cid.as_bytes(), role.as_bytes()).encode();
        assert!(runtime::RuntimeCall::decode_all(&mut old.as_slice()).is_err());
        assert!(
            matches!(runtime::RuntimeCall::decode_all(&mut unregister.as_slice()).unwrap(),runtime::RuntimeCall::Offbank(offbank::pallet::Call::unregister_offbank{actor_cid_number,actor_role_code,amount:100_000_000,expected:_,expires_at:600,approvals:_}) if actor_cid_number.as_slice()==cid.as_bytes()&&actor_role_code.as_slice()==role.as_bytes())
        );
    }
}

#[test]
fn offbank_calls_reject_missing_noncanonical_and_overlong_role_instead_of_defaulting() {
    let cid = "AH001-SCB0V-123456789-2026";
    for role in [
        "".to_string(),
        " ROLE_A".into(),
        "ROLE_A ".into(),
        "A".repeat(1024),
    ] {
        assert!(
            build_register_call_data(cid, &role, "peer", "rpc.example.com", 9944, &registration())
                .unwrap_err()
                .contains("actor_role_code")
        );
        assert!(
            build_update_endpoint_call_data(cid, &role, "rpc.example.com", 9944, &registration())
                .unwrap_err()
                .contains("actor_role_code")
        );
        assert!(
            build_unregister_call_data(cid, &role, &registration())
                .unwrap_err()
                .contains("actor_role_code")
        );
    }
}

#[test]
fn signer_public_key_uses_prefixed_lowercase_hex() {
    let public_key = "0xaabbccddeeff00112233445566778899aabbccddeeff00112233445566778899";
    let (clean, bytes) = parse_signer_public_key(public_key).unwrap();
    assert_eq!(clean.len(), 66);
    assert_eq!(clean, public_key);
    assert_eq!(bytes.len(), 32);
    assert!(
        parse_signer_public_key(
            "0xAABBCCDDEEFF00112233445566778899AABBCCDDEEFF00112233445566778899"
        )
        .is_err()
    );
}

#[test]
fn signer_public_key_rejects_bad_length() {
    assert!(parse_signer_public_key("0x").is_err());
    assert!(parse_signer_public_key("xyz").is_err());
}

#[test]
#[ignore = "本轮独立 PostgreSQL 19 账本"]
fn workbench_report_reads_existing_database_only(){
    crate::ledger::tests::isolated(|store,ledger|{
        crate::ledger::tests::deposit(ledger,125);
        let cid=std::str::from_utf8(&ledger.offbank).unwrap();
        let head=crate::ledger::tests::head(1);
        let page=|view,expected| onpsql::institution::offbank_report(store,cid,[11;32],head.hash.as_bytes(),0,1,expected,100000125,view,None);
        assert_eq!(page("accounts",125).unwrap()["rows"][0][1],"125");
        assert_eq!(page("entries",125).unwrap()["rows"][0][3],"充值");
        assert_eq!(page("audit",125).unwrap()["matched"],true);
        assert_eq!(page("audit",126).unwrap()["matched"],false);
        assert_eq!(page("settlements",125).unwrap()["rows"],serde_json::json!([]));
        assert!(page("keys",125).is_err());
        assert!(onpsql::institution::offbank_report(store,cid,[12;32],head.hash.as_bytes(),0,1,125,100000125,"accounts",None).is_err());
        assert_eq!(ledger.total(head).unwrap(),125);
    });
}

#[test]
fn offbank_registration_quote_reuses_chain_fee_in_fen() {
    assert_eq!(super::quote_offbank_registration("100000000".into()).unwrap(), "100000");
    assert_eq!(super::quote_offbank_registration("100000500".into()).unwrap(), "100001");
    assert_eq!(super::quote_offbank_registration("1".into()).unwrap(), "10");
    assert!(super::quote_offbank_registration("1.50".into()).is_err());
    assert!(super::quote_offbank_registration("-1".into()).is_err());
}

#[test]
fn offbank_registration_uses_local_chain_index_and_current_seats() {
    use super::{PrivateCid, registration_candidates, registration_seat_wallet};
    use identity::{CidNumberBound, CidRecord, CidRecordStatus};
    use serde_json::json;
    use sp_runtime::AccountId32;
    use std::collections::BTreeMap;
    type Runtime = runtime::Runtime;
    fn key(bytes: impl AsRef<[u8]>) -> String { format!("0x{}",hex::encode(bytes)) }
    fn put<E: Encode>(data: &mut BTreeMap<String,String>, storage_key: impl AsRef<[u8]>, value:E) {
        data.insert(key(storage_key),key(value.encode()));
    }

    let cid: PrivateCid = b"GD001-SFGF9-204717965-2026".to_vec().try_into().unwrap();
    assert_eq!(genesis::cid::number::parse_cid_number_parts_bytes(&cid).unwrap().institution,genesis::cid::code::SFGF);
    let cid_text = std::str::from_utf8(cid.as_slice()).unwrap();
    let person: CidNumberBound = b"CN220-CTZN2-198805200-2026".to_vec().try_into().unwrap();
    let office: PrivateCid = b"ZS001-FRG07-249474503-2026".to_vec().try_into().unwrap();
    let wallet=AccountId32::new([31;32]);
    let role=entitybase::roles::ROLE_CODE_LEGAL_REPRESENTATIVE;
    let index_role=privateentity::roles::RoleCodeOf::try_from(role.to_vec()).unwrap();
    let reference=privateentity::PersonAssignments::<Runtime>::hashed_key_for(&person,&(cid.clone(),index_role));
    let person_prefix=nodeclient::query::map_key("PrivateEntity","PersonAssignments",&person.encode());
    assert!(key(&reference).starts_with(&person_prefix));

    let roster=offbank::ConfigurationState {hash:[1;32],signers:vec![
        offbank::ConfigurationSigner {role:role.to_vec(),person:person.to_vec()}
    ]};
    let mut storage=BTreeMap::new();
    put(&mut storage, identity::CidByAccountId::<Runtime>::hashed_key_for(&wallet),&person);
    put(&mut storage, identity::AccountIdByCid::<Runtime>::hashed_key_for(&person),&wallet);
    put(&mut storage, identity::CidRegistry::<Runtime>::hashed_key_for(&person), CidRecord::<runtime::BlockNumber>{
        registrar_cid_number:office.clone(),commitment:[0;32],residence_province_code:Default::default(),
        residence_city_code:Default::default(),status:CidRecordStatus::Active,registered_at:1,revoked_at:None,
    });
    let ready_key=privateentity::AssignmentIndexReady::<Runtime>::hashed_key();
    put(&mut storage,&ready_key,true);
    put(&mut storage,&reference,());
    put(&mut storage,privateentity::InstitutionRegistrarByCid::<Runtime>::hashed_key_for(&cid),&office);
    put(&mut storage,privateentity::Institutions::<Runtime>::hashed_key_for(&cid),
        privateentity::InstitutionInfoOf::<Runtime>{
            full_name:b"Test Company".to_vec().try_into().unwrap(),short_name:Default::default(),
            full_name_zh:"测试股份公司".as_bytes().to_vec().try_into().unwrap(),short_name_zh:Default::default(),
            full_name_en:Default::default(),short_name_en:Default::default(),town_code:Default::default(),
            legal_representative:None,institution_code:genesis::cid::code::SFGF,created_at:1,
        });
    let mut reserve_reverse=Vec::new();
    for (index,name) in [offbank::offbank_check::ACCOUNT_NAME_MAIN, offbank::offbank_check::ACCOUNT_NAME_CLEARING].into_iter().enumerate(){
        let account=AccountId32::new([40+index as u8;32]);
        let name=privateentity::AccountNameOf::<Runtime>::try_from(name.to_vec()).unwrap();
        let reverse=privateentity::AccountRegisteredCid::<Runtime>::hashed_key_for(&account);
        if index==1 {reserve_reverse=reverse.clone();}
        put(&mut storage,privateentity::InstitutionAccounts::<Runtime>::hashed_key_for(&cid,&name),
            privateentity::InstitutionAccountInfoOf::<Runtime>{account_id:account,initial_balance:0,created_at:1});
        put(&mut storage,reverse,entitybase::RegisteredInstitution{cid_number:cid.clone(),account_name:name});
    }
    let query = |data: &BTreeMap<String,String>, current_roster: &offbank::ConfigurationState| {
        registration_candidates(&wallet,None,&|key|Ok(data.get(key).cloned()),
            &|prefix,start|{
                assert_eq!(prefix,person_prefix);
                Ok(data.keys().filter(|k|k.starts_with(prefix)&&start.is_none_or(|old|k.as_str()>old)).cloned().collect())
            },
            &|candidate|{assert_eq!(candidate,cid_text);Ok(Some(current_roster.clone()))})
    };
    assert_eq!(query(&storage,&roster).unwrap(),vec![json!({
        "cidNumber":cid_text,"fullName":"测试股份公司","walletKey":key(wallet.encode()),
        "seats":[{"role":"LR","person":"CN220-CTZN2-198805200-2026","mine":true,"bound":true,"representative":true}]
    })]);

    // 主副账户均可发起同一机构登记，只有同一人员的当前绑定账户可获得联署挑战。
    let backup = AccountId32::new([32; 32]);
    let other_backup = AccountId32::new([33; 32]);
    let mut with_backups = storage.clone();
    let backup_index = identity::BackupAccountsByCid::<Runtime>::hashed_key_for(&person);
    put(&mut with_backups, &backup_index, [backup.clone(), other_backup.clone()]);
    for account in [&backup, &other_backup] {
        put(&mut with_backups, identity::CidByAccountId::<Runtime>::hashed_key_for(account), &person);
    }
    let resolve = |data: &BTreeMap<String, String>, cid: &[u8], account: &AccountId32| {
        registration_seat_wallet(&|storage_key| Ok(data.get(storage_key).cloned()), cid, &key(account.encode()))
    };
    for account in [&wallet, &backup, &other_backup] {
        assert_eq!(&resolve(&with_backups, &person, account).unwrap(), account);
    }
    assert!(resolve(&with_backups, b"unrelated", &backup).is_err());
    let from_backup = registration_candidates(
        &backup,
        None,
        &|storage_key| Ok(with_backups.get(storage_key).cloned()),
        &|prefix, start| Ok(with_backups.keys()
            .filter(|k| k.starts_with(prefix) && start.is_none_or(|old| k.as_str() > old)).cloned().collect()),
        &|_| Ok(Some(roster.clone())),
    ).unwrap();
    assert_eq!(from_backup[0]["walletKey"], key(backup.encode()));
    assert_eq!(from_backup[0]["seats"][0]["mine"], true);
    with_backups.remove(&key(backup_index));
    assert!(resolve(&with_backups, &person, &backup).is_err());

    // 同一最终块内的直属分支采用真实 CID 规则以及同一类型账户记录。
    let branch=genesis::cid::generator::generate_cid_number(genesis::cid::generator::GenerateCidNumberInput{
        public_key:"offbank-local-branch-fixture",p1:"1",province_code:"GD",province_name:"广东省",
        city_code:"001",city_name:"荔湾市",year:2026,institution:"UNIN",
    }).unwrap();
    let branch: PrivateCid=branch.into_bytes().try_into().unwrap();
    let mut branch_data=storage.clone();
    let company_key=privateentity::Institutions::<Runtime>::hashed_key_for(&cid);
    let raw=hex::decode(branch_data[&key(company_key)].trim_start_matches("0x")).unwrap();
    let mut branch_info=privateentity::InstitutionInfoOf::<Runtime>::decode_all(&mut raw.as_slice()).unwrap();
    branch_info.institution_code=genesis::cid::code::UNIN;
    put(&mut branch_data,privateentity::Institutions::<Runtime>::hashed_key_for(&branch),branch_info);
    put(&mut branch_data,privateentity::InstitutionRegistrarByCid::<Runtime>::hashed_key_for(&branch),&office);
    for (index,name) in [offbank::offbank_check::ACCOUNT_NAME_MAIN,offbank::offbank_check::ACCOUNT_NAME_CLEARING].into_iter().enumerate(){
        let account=AccountId32::new([50+index as u8;32]);
        let name=privateentity::AccountNameOf::<Runtime>::try_from(name.to_vec()).unwrap();
        put(&mut branch_data,privateentity::InstitutionAccounts::<Runtime>::hashed_key_for(&branch,&name),
            privateentity::InstitutionAccountInfoOf::<Runtime>{account_id:account.clone(),initial_balance:0,created_at:1});
        put(&mut branch_data,privateentity::AccountRegisteredCid::<Runtime>::hashed_key_for(account),
            entitybase::RegisteredInstitution{cid_number:branch.clone(),account_name:name});
    }
    let qualification = |data: &BTreeMap<String,String>| super::registration_institution(&|key|Ok(data.get(key).cloned()),&branch);
    assert!(qualification(&branch_data).unwrap().is_none());
    let parent=privateentity::RegisteredParent::<Runtime>::hashed_key_for(&branch);
    put(&mut branch_data,&parent,&branch);
    assert!(qualification(&branch_data).unwrap().is_none());
    put(&mut branch_data,&parent,&cid);
    assert!(qualification(&branch_data).unwrap().is_some());

    let mut data=storage.clone();
    data.remove(&key(&reserve_reverse));
    assert!(query(&data,&roster).unwrap().is_empty());
    let mut data=storage.clone();
    put(&mut data,privateentity::SelfRegistrations::<Runtime>::hashed_key_for(&cid),None::<PrivateCid>);
    assert!(query(&data,&roster).unwrap().is_empty());
    let mut data=storage.clone();
    data.insert(nodeclient::query::map_key("Offbank","OffbankNodes",&cid.encode()),"0x00".into());
    assert!(query(&data,&roster).unwrap().is_empty());
    let update = |account: &AccountId32| registration_candidates(account,Some(&cid),
        &|key| Ok(data.get(key).cloned()), &|_,_| panic!("指定清算行无需查目录"),
        &|candidate| { assert_eq!(candidate,cid_text); Ok(Some(roster.clone())) });
    assert_eq!(update(&wallet).unwrap()[0]["walletKey"], key(wallet.encode()));
    assert!(update(&backup).unwrap().is_empty());
    let vacant=offbank::ConfigurationState{hash:roster.hash,signers:vec![]};
    assert!(query(&storage,&vacant).unwrap().is_empty());
    let mut data=storage.clone();
    put(&mut data,&ready_key,false);
    assert_eq!(query(&data,&roster).unwrap_err(),"链上人员任职索引尚未就绪");
    assert!(registration_candidates(&wallet,None,&|_|Err("节点读取失败".into()),
        &|_,_|panic!("读取失败不得继续"),&|_|panic!("读取失败不得继续")).is_err());
}

#[test]
fn offbank_registration_index_rejects_tampered_storage_keys() {
    let person: identity::CidNumberBound=b"CN220-CTZN2-198805200-2026".to_vec().try_into().unwrap();
    let cid: super::PrivateCid=b"GD001-SFGF9-204717965-2026".to_vec().try_into().unwrap();
    let role=privateentity::roles::RoleCodeOf::try_from(b"LR".to_vec()).unwrap();
    let prefix=nodeclient::query::map_key("PrivateEntity","PersonAssignments",&person.encode());
    let encoded=privateentity::PersonAssignments::<runtime::Runtime>::hashed_key_for(&person,&(cid.clone(),role.clone()));
    let key=format!("0x{}",hex::encode(&encoded));
    assert_eq!(super::registration_assignment(&key,&prefix,&person).unwrap(),(cid,role));
    assert!(super::registration_assignment(&format!("{key}00"),&prefix,&person).is_err());
    let mut corrupt=encoded;
    corrupt[hex::decode(prefix.trim_start_matches("0x")).unwrap().len()]^=1;
    assert!(super::registration_assignment(&format!("0x{}",hex::encode(corrupt)),&prefix,&person).is_err());
}

#[test]
fn offbank_key_change_uses_other_wallet_and_exact_one_time_message() {
    use super::{KeyContext,key_challenge,key_change_bytes,verify_key_change_response};
    use sp_core::{sr25519,Pair};
    let context=KeyContext{at:"fixture".into(),cid:"GD001-SFGF9-204717965-2026".into(),
        peer:"fixture-peer".into(),chain:[1;32],registration:[2;32],base:Default::default()};
    let old=[3;32];
    let pair=sr25519::Pair::from_seed(&[5;32]);
    let author=sp_runtime::AccountId32::new(pair.public().0);
    let next=sp_runtime::AccountId32::new([4;32]);
    let make=|next|key_challenge(&context,old,&author,next,"one-time".into(),100);
    assert!(key_challenge(&context,old,&sp_runtime::AccountId32::new(old),next.clone(),"forbidden".into(),100).is_err());
    assert!(make(sp_runtime::AccountId32::new(old)).is_err());
    let valid=make(next).unwrap();
    let digest=sp_io::hashing::blake2_256(&[qr_protocol::sign::OFFBANK_KEY_CHANGE_DOMAIN,&key_change_bytes(&valid).unwrap()].concat());
    let response=nodeclient::signing::QrSignResponse{
        proto:nodeclient::signing::QR_V1.into(),kind:nodeclient::signing::QR_KIND_SIGN_RESPONSE,
        id:valid.id.clone(),expires_at:valid.expires,body:nodeclient::signing::SignResponseBody{
            signer_public_key:valid.author.clone(),signature:format!("0x{}",hex::encode(pair.sign(&digest).0)),pq_public_key:None,
        }};
    assert!(verify_key_change_response(&valid,&response,99).is_ok());
    assert!(verify_key_change_response(&valid,&response,100).is_err());
    let old_domain=sp_io::hashing::blake2_256(&[b"offbank/node-key-change/v1".as_slice(),&key_change_bytes(&valid).unwrap()].concat());
    let mut stale=response;
    assert!(verify_key_change_response(&make(sp_runtime::AccountId32::new([6;32])).unwrap(),&stale,99).is_err());
    stale.body.signature=format!("0x{}",hex::encode(pair.sign(&old_domain).0));
    assert!(verify_key_change_response(&valid,&stale,99).is_err());
}


#[test]
fn offbank_registration_failure_names_fee_and_peer_conflicts() {
    use frame_support::traits::PalletInfo;
    use sp_runtime::{DispatchError, ModuleError, TokenError};
    let index = <runtime::Runtime as frame_system::Config>::PalletInfo::index::<runtime::Offbank>()
        .expect("清算行模块索引存在") as u8;
    let encoded = offbank::Error::<runtime::Runtime>::PeerIdAlreadyRegistered.encode();
    let mut bytes = [0; 4];
    bytes[..encoded.len()].copy_from_slice(&encoded);
    let conflict = DispatchError::Module(ModuleError { index, error: bytes, message: None });
    assert_eq!(super::offbank_dispatch_message(conflict), "本机已登记清算行");
    assert_eq!(
        super::offbank_dispatch_message(DispatchError::Token(TokenError::FundsUnavailable)),
        "发起人余额不足，无法完成注册注资并保留账户",
    );
}


#[test]
fn endpoint_recovery_requires_the_exact_finalized_event() {
    let cid = "AH001-SCB0V-123456789-2026";
    let update = super::FinalEvent {
        phase:frame_system::Phase::ApplyExtrinsic(2),
        event:runtime::RuntimeEvent::Offbank(offbank::Event::OffbankEndpointUpdated {
            cid_number:cid.as_bytes().to_vec().try_into().unwrap(),
            new_domain:b"funds.example".to_vec().try_into().unwrap(),new_port:9443,
            updated_by:sp_runtime::AccountId32::new([1;32]),
        }),
        topics:vec![],
    };
    let records = [update];
    let matches = |index,cid,domain,port| super::matches_endpoint_event(&records,index,cid,domain,port);
    assert!(matches(2,cid,"funds.example",9443));
    assert!(!matches(1,cid,"funds.example",9443));
    assert!(!matches(2,"other","funds.example",9443));
    assert!(!matches(2,cid,"other.example",9443));
    assert!(!matches(2,cid,"funds.example",443));
}
