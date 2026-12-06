//! 验证账户读取归属、岗位辖区、账户状态、真实余额及缺失展示数据。 / Verify account-read ownership, role jurisdiction, account status, real balances and missing display data.

fn account_reader() -> super::AdminAuthContext {
    super::AdminAuthContext {
        binding_revision: "1".into(),
        person_cid: crate::testing::person_cid(),
        role_code: "PROVINCE_COMMISSIONER_GZ".into(),
        account_id: format!("0x{}", "11".repeat(32)),
        institution_cid_number: "fixture-federal-registry".into(),
        institution_code: "FRG".into(),
        admin_level: Some("NATIONAL".into()),
        family_name: "测试".into(),
        given_name: "人员".into(),
        scope_province_name: Some("贵州省".into()),
        scope_city_name: None,
        scope_town_name: None,
        short_name: None,
    }
}

fn account_institution(cid: &str, province: &str, city: &str) -> crate::institutions::Institution {
    serde_json::from_value(serde_json::json!({
        "status":"ACTIVE", "subjectProperty":"G", "cidNumber":cid,
        "category":"GOV_INSTITUTION", "p1":"0",
        "provinceName":province, "cityName":city, "provinceCode":"ZS",
        "cityCode":"001", "institutionCode":"FRG", "createdAt":"2026-01-01T00:00:00Z"
    })).expect("synthetic institution must decode")
}

#[test]
fn selected_federal_registry_accounts_are_readable_without_national_jurisdiction() {
    let ctx = account_reader();
    let own = account_institution(&ctx.institution_cid_number, "中枢特区", "中枢市");
    assert!(super::can_read_accounts(&ctx, &own));
    let scope = super::get_visible_scope(&ctx);
    assert!(!scope.nationwide);
    assert!(scope.includes_province("贵州省"));
    assert!(!scope.includes_province("中枢特区"));
    assert!(!scope.includes_province("安徽省"));
}

#[test]
fn other_institutions_keep_the_selected_roles_geographic_limits() {
    let ctx = account_reader();
    let local = account_institution("fixture-local-institution", "贵州省", "贵阳市");
    let outside = account_institution("fixture-other-federal-registry", "安徽省", "合肥市");
    assert!(super::can_read_accounts(&ctx, &local));
    assert!(!super::can_read_accounts(&ctx, &outside));
    // 相同机构码不等于本次所选准确机构，不能获得本机构读取例外。 / The same institution code is not the same selected institution.
    assert_eq!(outside.institution_code, ctx.institution_code);
    assert_ne!(outside.cid_number, ctx.institution_cid_number);
}

#[test]
fn changing_selected_institution_does_not_merge_the_same_persons_appointments() {
    let previous = account_reader();
    let old_institution = account_institution(&previous.institution_cid_number, "中枢特区", "中枢市");
    let mut current = previous.clone();
    current.institution_cid_number = "fixture-city-registry".into();
    current.institution_code = "CREG".into();
    current.role_code = "REGISTRAR".into();
    current.admin_level = Some("CITY".into());
    current.scope_province_name = Some("安徽省".into());
    current.scope_city_name = Some("合肥市".into());
    let mut own = account_institution(&current.institution_cid_number, "安徽省", "合肥市");
    own.institution_code = "CREG".into();
    let mut other_city = account_institution("fixture-other-city-registry", "安徽省", "芜湖市");
    other_city.institution_code = "CREG".into();
    assert_eq!(previous.person_cid, current.person_cid);
    assert!(super::can_read_accounts(&previous, &old_institution));
    assert!(super::can_read_accounts(&current, &own));
    assert!(!super::can_read_accounts(&current, &old_institution));
    assert!(!super::can_read_accounts(&current, &other_city));
}

#[test]
fn empty_or_partial_institution_cids_do_not_grant_own_account_reads() {
    let mut ctx = account_reader();
    let own = account_institution(&ctx.institution_cid_number, "中枢特区", "中枢市");
    ctx.institution_cid_number = "fixture-federal".into();
    assert!(!super::can_read_accounts(&ctx, &own));
    ctx.institution_cid_number.clear();
    assert!(!super::can_read_accounts(&ctx, &own));
    assert!(!super::can_read_accounts(&ctx, &account_institution("", "中枢特区", "中枢市")));
}

#[test]
fn actual_chain_account_dto_exposes_status_without_changing_account_name() {
    let account = crate::chain_runtime::OnChainInstitutionAccount {
        cid_number: b"GZ018-SFGYR-201206100-2026".to_vec(),
        account_name: "业务专户A".as_bytes().to_vec(),
        account_id: [0x11; 32],
    };
    let value = serde_json::to_value(super::chain_account_row(&account))
        .expect("account DTO must serialize");
    assert_eq!(value["chainStatus"], "ACTIVE_ON_CHAIN");
    assert_eq!(value["accountName"], "业务专户A");
    assert_eq!(value["accountId"], format!("0x{}", "11".repeat(32)));
    assert_eq!(value["canClose"], true);
    assert!(value["createdAt"].is_null());
    // 对照前端 DTO 的全部真实协议账户分类，独立基金账户不得被漏成普通账户。 / Compared with the classification of all real agreement accounts of the front-end DTO, independent fund accounts shall not be leaked into ordinary accounts.
    let source = include_str!("../../platformweb/institutions/api.ts");
    assert!(source.contains("'federal_citizen_security_fund'"));
}


#[test]
fn account_balances_match_real_addresses_preserve_zero_and_large_values() {
    use std::collections::BTreeMap;
    let accounts = [0x11, 0x22, 0x33].map(|byte| {
        super::chain_account_row(&crate::chain_runtime::OnChainInstitutionAccount {
            cid_number: b"GZ018-SFGYR-201206100-2026".to_vec(),
            account_name: format!("账户{byte}").into_bytes(),
            account_id: [byte; 32],
        })
    });
    let mut rows = accounts;
    let huge = u128::MAX.to_string();
    let balances = BTreeMap::from([
        (format!("0x{}", "22".repeat(32)), Some(huge.clone())),
        (format!("0x{}", "11".repeat(32)), Some("0".to_string())),
        (format!("0x{}", "44".repeat(32)), Some("12345".to_string())),
    ]);
    super::attach_account_balances(&mut rows, &balances);
    assert_eq!(rows[0].balance_fen.as_deref(), Some("0"));
    assert_eq!(rows[1].balance_fen.as_deref(), Some(huge.as_str()));
    assert_eq!(rows[2].balance_fen, None);
    let value = serde_json::to_value(&rows).unwrap();
    assert_eq!(value[0]["balanceFen"], "0");
    assert_eq!(value[1]["balanceFen"], huge);
    assert!(value[2]["balanceFen"].is_null());
    assert_eq!(value[0]["chainStatus"], "ACTIVE_ON_CHAIN");
    assert_eq!(value[0]["accountId"], format!("0x{}", "11".repeat(32)));
}

#[test]
fn missing_display_balances_do_not_fabricate_zero_or_change_account_status() {
    let mut rows = vec![super::chain_account_row(
        &crate::chain_runtime::OnChainInstitutionAccount {
            cid_number: b"GZ018-SFGYR-201206100-2026".to_vec(),
            account_name: b"main".to_vec(),
            account_id: [0x11; 32],
        },
    )];
    super::attach_account_balances(&mut rows, &std::collections::BTreeMap::new());
    assert!(rows[0].balance_fen.is_none());
    assert_eq!(rows[0].chain_status, "ACTIVE_ON_CHAIN");
}

#[test]
fn account_lists_put_main_and_fee_first_independent_of_storage_order() {
    let mut accounts = ["业务B", "费用账户", "业务A", "主账户"]
        .into_iter()
        .enumerate()
        .map(|(index, name)| crate::chain_runtime::OnChainInstitutionAccount {
            cid_number: b"GZ018-SFGYR-201206100-2026".to_vec(),
            account_name: name.as_bytes().to_vec(),
            account_id: [index as u8; 32],
        })
        .collect::<Vec<_>>();
    let expected = ["主账户", "费用账户", "业务A", "业务B"];
    let mut rows = super::sorted_account_rows(&accounts);
    assert_eq!(
        rows.iter().map(|row| row.account_name.as_str()).collect::<Vec<_>>(),
        expected,
    );
    // 排序只改变展示，账户地址、余额、关闭权限及原链读集合保持关联。 / Sorting preserves each account's address, balance and permissions without changing chain input.
    let balances = accounts.iter().enumerate().map(|(index, account)| {
        (format!("0x{}", hex::encode(account.account_id)), Some(index.to_string()))
    }).collect();
    super::attach_account_balances(&mut rows, &balances);
    for row in &rows {
        let index = accounts.iter()
            .position(|account| account.account_name == row.account_name.as_bytes())
            .expect("sorted row must retain its original account");
        let address = format!("0x{}", hex::encode(accounts[index].account_id));
        let balance = index.to_string();
        assert_eq!(row.account_id.as_deref(), Some(address.as_str()));
        assert_eq!(row.balance_fen.as_deref(), Some(balance.as_str()));
        assert_eq!(row.can_close, row.account_name.starts_with("业务"));
        assert_eq!(row.chain_status, "ACTIVE_ON_CHAIN");
    }
    assert_eq!(accounts[0].account_name, "业务B".as_bytes());
    accounts.reverse();
    assert_eq!(
        super::sorted_account_rows(&accounts).iter()
            .map(|row| row.account_name.as_str()).collect::<Vec<_>>(),
        expected,
    );
}

#[test]
fn account_order_keeps_protocol_accounts_before_named_and_does_not_invent_missing_accounts() {
    let accounts = ["业务B", "清算账户", "费用账户", "业务A"].map(|name| {
        crate::chain_runtime::OnChainInstitutionAccount {
            cid_number: b"GZ018-SFGF-201206100-2026".to_vec(),
            account_name: name.as_bytes().to_vec(),
            account_id: [0x11; 32],
        }
    });
    let rows = super::sorted_account_rows(&accounts);
    assert_eq!(
        rows.iter().map(|row| row.account_name.as_str()).collect::<Vec<_>>(),
        ["费用账户", "清算账户", "业务A", "业务B"],
    );
    assert!(rows.iter().all(|row| row.balance_fen.is_none()));
    assert!(super::sorted_account_rows(&[]).is_empty());
}

#[test]
fn funds_operations_never_treat_fee_fund_stake_or_clearing_as_ordinary_sources() {
    for kind in ["main","named"] {assert_eq!(super::funds_action("transfer",kind),Some(0));}
    for kind in ["fee","stake","clearing","safety_fund","he","federal_citizen_security_fund","unknown"] {assert_eq!(super::funds_action("transfer",kind),None, "{kind}");}
    assert_eq!(super::funds_action("sweep","fee"),Some(2));
    assert_eq!(super::funds_action("fund","safety_fund"),Some(1));
    assert_eq!(super::funds_action("fund","he"),Some(0));
    assert_eq!(super::funds_action("fund","federal_citizen_security_fund"),Some(0));
    for kind in ["main","named","stake","clearing"] {assert_eq!(super::funds_action("sweep",kind),None);assert_eq!(super::funds_action("fund",kind),None);}
}
#[test]
fn funds_decimal_identifiers_preserve_u128_and_reject_noncanonical_values() {
    assert_eq!(super::funds_id(&u128::MAX.to_string()).unwrap(),u128::MAX);
    for invalid in ["","01","+1","-1"," 1","1.0","340282366920938463463374607431768211456"] {assert!(super::funds_id(invalid).is_err(),"{invalid}");}
    assert_eq!(super::funds_account(&format!("0x{}","ab".repeat(32))).unwrap(),[0xab;32]);
    assert!(super::funds_account("bad-address").is_err());
}
