//! 创世、链参数与区块装配回归。 / Genesis, chain parameters, and blocks.

use super::*;

#[test]
fn account_seat_backfill_updates_metadata_without_changing_the_roster() {
    use frame_support::{traits::Hooks, weights::Weight};
    use genesis::cid::country::country_zf::COUNTRY_ZF;
    let info = COUNTRY_ZF.iter().find(|entry|entry.cid_number.contains("-MFA")).unwrap();
    let public = test_cid_number(info.cid_number.as_bytes());
    let private = test_cid_number(genesis::genesis::CITIZENCHAIN_FOUNDATION.cid_number.as_bytes());
    let (public_info, private_info) = new_test_ext().execute_with(|| (
        publicentity::Institutions::<Runtime>::get(&public).unwrap(),
        privateentity::Institutions::<Runtime>::get(&private).unwrap(),
    ));
    sp_io::TestExternalities::default().execute_with(|| {
        publicentity::Institutions::<Runtime>::insert(&public,public_info);
        privateentity::Institutions::<Runtime>::insert(&private,private_info);
        let code = publicentity::RoleCodeOf::truncate_from(b"ACCOUNT_ADMINISTRATOR".to_vec());
        let record = |cid| entitybase::InstitutionRole {
            cid_number:cid,role_code:code.clone(),
            role_name:"账户管理员".as_bytes().to_vec().try_into().unwrap(),
            term_required:false,role_status:entitybase::InstitutionRoleStatus::Active,seats:1989,
        };
        publicentity::InstitutionRoles::<Runtime>::insert(&public,&code,record(public.clone()));
        privateentity::InstitutionRoles::<Runtime>::insert(&private,&code,record(private.clone()));
        let assignments = |cid: &publicentity::CidNumberOf<Runtime>, count| {
            (0..count).map(|index| entitybase::InstitutionAssignment {
                cid_number: cid.clone(),
                person_cid: test_cid_number(&real_cid_number(&format!("seat-roster-{index}"), "CTZN", "1")),
                role_code: code.clone(),
                term_start: 0,
                term_end: 0,
                assignment_source: entitybase::InstitutionAssignmentSource::Registry,
                assignment_source_ref: b"seat-roster".to_vec().try_into().unwrap(),
                assignment_status: entitybase::InstitutionAssignmentStatus::Active,
            }).collect::<Vec<_>>()
        };
        let public_roster: publicentity::roles::RoleAssignmentsOf<Runtime> =
            assignments(&public, 3).try_into().unwrap();
        let private_roster: privateentity::roles::RoleAssignmentsOf<Runtime> =
            assignments(&private, 99).try_into().unwrap();
        publicentity::InstitutionRoleAssignments::<Runtime>::insert(&public, &code, public_roster);
        privateentity::InstitutionRoleAssignments::<Runtime>::insert(&private, &code, private_roster);
        let legacy = test_cid_number(&real_cid_number("seat-roster-over-limit", "SFLP", "1"));
        let over_limit: privateentity::roles::RoleAssignmentsOf<Runtime> =
            assignments(&legacy, 100).try_into().unwrap();
        privateentity::Institutions::<Runtime>::insert(&legacy, privateentity::Institutions::<Runtime>::get(&private).unwrap());
        privateentity::InstitutionRoles::<Runtime>::insert(&legacy, &code, record(legacy.clone()));
        privateentity::InstitutionRoleAssignments::<Runtime>::insert(&legacy, &code, &over_limit);

        let before_public = publicentity::InstitutionRoleAssignments::<Runtime>::get(&public,&code);
        let before_private = privateentity::InstitutionRoleAssignments::<Runtime>::get(&private,&code);
        for _ in 0..32 {
            <PublicEntity as Hooks<BlockNumber>>::on_idle(1,Weight::MAX);
            <PrivateEntity as Hooks<BlockNumber>>::on_idle(1,Weight::MAX);
            if publicentity::AccountSeatBackfill::<Runtime>::get().0 &&
                privateentity::AccountSeatBackfill::<Runtime>::get().0 { break; }
        }
        assert_eq!(publicentity::InstitutionRoles::<Runtime>::get(&public,&code).unwrap().seats,99);
        assert_eq!(privateentity::InstitutionRoles::<Runtime>::get(&private,&code).unwrap().seats,99);
        assert_eq!(publicentity::InstitutionRoleAssignments::<Runtime>::get(&public,&code),before_public);
        assert_eq!(privateentity::InstitutionRoleAssignments::<Runtime>::get(&private,&code),before_private);
        assert_eq!(privateentity::InstitutionRoles::<Runtime>::get(&legacy, &code).unwrap().seats, 1989);
        assert_eq!(privateentity::InstitutionRoleAssignments::<Runtime>::get(&legacy, &code), over_limit);
    });
}

#[test]
fn seat_catalog_follows_registered_residents_and_reports_missing_towns() {
    use codec::{DecodeAll, Encode};
    use genesis::cid::{
        country::{area::for_city_towns, country_zf::COUNTRY_ZF},
        generator::{generate_cid_number, GenerateCidNumberInput},
    };
    use identity::ResidentArea;
    new_test_ext().execute_with(|| {
        let cid = generate_cid_number(GenerateCidNumberInput {
            public_key:"seat-catalog",p1:"0",province_code:"GD",province_name:"广东省",
            city_code:"001",city_name:"荔湾市",year:2026,institution:"CLEG",
        }).unwrap();
        let cid = test_cid_number(cid.as_bytes());
        let template = COUNTRY_ZF.iter().find(|entry|entry.cid_number.contains("-MFA")).unwrap();
        let mut institution = publicentity::Institutions::<Runtime>::get(
            test_cid_number(template.cid_number.as_bytes())).unwrap();
        institution.institution_code = *b"CLEG";
        publicentity::Institutions::<Runtime>::insert(&cid,institution);
        let read = || {
            let data = crate::apis::api::dispatch("InstitutionApi_fixed_role_catalog",&cid.encode()).unwrap();
            Option::<Vec<(Vec<u8>,Vec<u8>,u32,u32)>>::decode_all(&mut data.as_slice()).unwrap().unwrap()
                .into_iter().find(|role|role.0==b"COMMITTEE_MEMBER").map(|role|role.3)
        };
        let mut towns = Vec::new();
        assert!(for_city_towns(b"GD001",|town|towns.push(town)));
        assert!(!towns.is_empty());
        let base = (towns.len() as u32)*3;
        assert_eq!(read(),None);
        identity::SeatResidenceIndexed::<Runtime>::put(true);
        assert_eq!(read(),Some(base));
        identity::SeatPopulation::<Runtime>::insert(ResidentArea::City(*b"GD",*b"001"),200_000);
        identity::SeatPopulation::<Runtime>::insert(ResidentArea::Town(*b"GD",*b"001",towns[0]),200_000);
        assert_eq!(read(),Some(base + 1));
        identity::SeatPopulation::<Runtime>::insert(ResidentArea::CityWithoutTown(*b"GD",*b"001"),1);
        assert_eq!(read(),None);
    });
}

#[test]
fn fixed_role_catalog_api_exposes_vacancies_without_registering_assignments() {
    use codec::{DecodeAll, Encode};
    use genesis::cid::country::country_zf::COUNTRY_ZF;

    new_test_ext().execute_with(|| {
        let foreign_affairs = COUNTRY_ZF
            .iter()
            .find(|entry| entry.cid_number.contains("-MFA"))
            .unwrap();
        let cid = test_cid_number(foreign_affairs.cid_number.as_bytes());
        let secretary = publicentity::RoleCodeOf::truncate_from(b"SECRETARY".to_vec());
        assert!(!publicentity::InstitutionRoles::<Runtime>::contains_key(
            &cid, &secretary
        ));
        let read = |cid: &[u8]| {
            let bytes =
                crate::apis::api::dispatch("InstitutionApi_fixed_role_catalog", &cid.encode())
                    .unwrap();
            Option::<Vec<(Vec<u8>, Vec<u8>, u32, u32)>>::decode_all(&mut bytes.as_slice()).unwrap()
        };
        let roles = read(&cid).unwrap();
        assert!(roles.contains(&(
            b"SYSTEM_ADINISTRATOR".to_vec(),
            "系统管理员".as_bytes().to_vec(),
            2,
            20,
        )));
        assert!(roles.contains(&(b"SECRETARY".to_vec(), "部长".as_bytes().to_vec(), 1, 1)));
        assert!(roles.contains(&(
            b"DEPUTY_SECRETARY".to_vec(),
            "副部长".as_bytes().to_vec(),
            0,
            3
        )));
        assert!(read(b"unregistered").is_none());
        assert!(!publicentity::InstitutionRoles::<Runtime>::contains_key(
            &cid, &secretary
        ));
        assert!(
            !publicentity::InstitutionRoleAssignments::<Runtime>::contains_key(&cid, &secretary)
        );
    });
}

#[test]
fn presets_match_builder_and_runtime_api() {
    use codec::{DecodeAll, Encode};
    use sp_genesis_builder::{PresetId, LOCAL_TESTNET_RUNTIME_PRESET};

    let local = PresetId::from(LOCAL_TESTNET_RUNTIME_PRESET);
    let expected = serde_json::to_vec(&::genesis::chain::genesis_config::<RuntimeGenesisConfig>())
        .expect("完整创世配置可序列化");
    if let Some(output) = std::env::var_os("CITIZENCHAIN_GENESIS_OUTPUT") {
        std::fs::write(output, &expected).expect("export owned genesis fixture");
    }
    assert_eq!(::genesis::chain::preset_names(), vec![local.clone()]);
    assert_eq!(
        ::genesis::chain::get_preset::<RuntimeGenesisConfig>(&local),
        Some(expected.clone()),
    );
    let encoded =
        crate::apis::api::dispatch("GenesisBuilder_get_preset", &Some(local.clone()).encode())
            .expect("实际Runtime API已注册");
    let actual =
        Option::<Vec<u8>>::decode_all(&mut &encoded[..]).expect("实际Runtime API返回规范SCALE");
    assert_eq!(actual, Some(expected));

    // None按FRAME合同返回实际汇总类型默认配置；未知和空预设均明确拒绝。 / None returns the default configuration of the actual summary type according to the FRAME contract; both unknown and empty presets are explicitly rejected.
    let encoded = crate::apis::api::dispatch(
        "GenesisBuilder_get_preset",
        &Option::<PresetId>::None.encode(),
    )
    .expect("默认配置入口已注册");
    let actual = Option::<Vec<u8>>::decode_all(&mut &encoded[..]).expect("默认配置返回规范SCALE");
    assert_eq!(
        actual,
        Some(serde_json::to_vec(&RuntimeGenesisConfig::default()).expect("实际默认配置可序列化"))
    );
    for id in [PresetId::from(""), PresetId::from("unknown")] {
        assert!(::genesis::chain::get_preset::<RuntimeGenesisConfig>(&id).is_none());
        let encoded = crate::apis::api::dispatch("GenesisBuilder_get_preset", &Some(id).encode())
            .expect("拒绝路径API仍已注册");
        assert_eq!(
            Option::<Vec<u8>>::decode_all(&mut &encoded[..]).expect("拒绝结果返回规范SCALE"),
            None
        );
    }
    let encoded =
        crate::apis::api::dispatch("GenesisBuilder_preset_names", &[]).expect("预设清单API已注册");
    assert_eq!(
        Vec::<PresetId>::decode_all(&mut &encoded[..]).expect("预设清单返回规范SCALE"),
        vec![local]
    );
}

use crate::AccountId;
use crate::RuntimeGenesisConfig;
use codec::Decode;
use ed25519_dalek::VerifyingKey;
use genesis::cid::country::country_cb::COUNTRY_CB;
use genesis::{
    cid::code::{institution_code_from_cid_number, FRG},
    cid::country::country_ch::COUNTRY_CH,
    cid::country::country_zf::COUNTRY_ZF,
    core_const::CC58_FORMAT,
    genesis::{GENESIS_ISSUANCE, HE_FUND_ISSUANCE, LEGAL_REPRESENTATIVE_CITIZEN_CID_NUMBER},
};
use serde_json::{json, Value};
use sp_core::crypto::{Cc58AddressFormat, Cc58Codec};
use std::collections::BTreeSet;

fn frozen_patch() -> Value {
    let data: Value = serde_json::from_slice(::genesis::chain::frozen_chain_spec()).unwrap();
    data.pointer("/genesis/runtimeGenesis/patch")
        .unwrap()
        .clone()
}

fn foundation_genesis_wallet() -> AccountId {
    let patch = frozen_patch();
    let wallet = patch["citizenIdentity"]["initialCidBindings"][0][1]
        .as_str()
        .unwrap();
    AccountId::from_cc58check(wallet).unwrap()
}

fn account_to_genesis_cc58(account: &AccountId) -> String {
    account.to_cc58check_with_version(Cc58AddressFormat::custom(CC58_FORMAT))
}

fn json_amount_to_u128(v: &Value) -> Option<u128> {
    if let Some(value) = v.as_u64() {
        return Some(value as u128);
    }
    v.as_str().and_then(|s| s.parse::<u128>().ok())
}

#[test]
fn genesis_contains_nrc_and_all_provincialbank_balances() {
    let patch = ::genesis::chain::genesis_config::<RuntimeGenesisConfig>();
    let balances = patch["balances"]["balances"]
        .as_array()
        .expect("balances.balances should be an array");

    // 创世包含 1 个国家储委会多签账户 + 19 个历史拨付账户 + 43 个省储行 stake 质押地址 / Genesis includes 1 national reserve committee multi-signed account + 19 historical allocation accounts + 43 Provincial Reserve Bank stake pledge addresses
    // + 1 个国家储委会两和基金账户 + 6 笔创世分账账户。 / + 1 National Reserve Committee Reconciliation Fund account and 6 genesis allocation accounts.
    let nrc_initial_grants = entitybase::roles::NRC_COMMITTEE_SEATS as usize;
    assert_eq!(
        balances.len(),
        1 + nrc_initial_grants + COUNTRY_CH.len() + 1 + 6
    );

    assert_eq!(patch["balances"], frozen_patch()["balances"]);
    assert_eq!(
        balances
            .iter()
            .filter(|row| json_amount_to_u128(&row[1]) == Some(1_000_000_000))
            .count(),
        nrc_initial_grants
    );

    // 每家省储行的创立发行必须逐户精确进入无私钥 stake_account，不能改发主账户或汇总账户。 / The establishment and issuance of each Provincial Reserve Bank must accurately enter the private key stake_account one by one, and cannot be changed to the main account or summary account.
    for bank in COUNTRY_CH {
        let stake_cc58 = account_to_genesis_cc58(&AccountId::new(bank.stake_account));
        let amount = balances
            .iter()
            .find_map(|entry| {
                let fields = entry.as_array()?;
                (fields.first()?.as_str()? == stake_cc58)
                    .then(|| fields.get(1).and_then(json_amount_to_u128))
                    .flatten()
            })
            .expect("每家省储行 stake_account 都必须有创立发行余额");
        assert_eq!(amount, bank.stake_amount);
    }
}

#[test]
fn genesis_issuance_splits_nrc_main_and_six_allocations() {
    let patch = ::genesis::chain::genesis_config::<RuntimeGenesisConfig>();
    let balances = patch["balances"]["balances"]
        .as_array()
        .expect("balances.balances should be an array");

    let nrc_account = COUNTRY_CB
        .first()
        .and_then(|n| AccountId::decode(&mut &n.main_account[..]).ok())
        .expect("NRC main_account must decode to AccountId");
    let nrc_cc58 = account_to_genesis_cc58(&nrc_account);

    let nrc_amount = balances
        .iter()
        .find_map(|entry| {
            let arr = entry.as_array()?;
            let account = arr.first()?.as_str()?;
            if account == nrc_cc58 {
                arr.get(1).and_then(json_amount_to_u128)
            } else {
                None
            }
        })
        .expect("NRC balance entry should exist");

    // 创世发行分配到国家储委会多签账户 = 总发行量 - 19 笔国储会历史拨付 - 六账户分账总额(700 亿元)。 / Genesis issuance allocated to the National Reserve Committee multisig account equals total issuance minus 19 historical NRC grants minus the aggregate allocation to six accounts, totaling 70 billion yuan.
    let grant_each: u128 = 1_000_000_000;
    let nrc_grants = u128::from(entitybase::roles::NRC_COMMITTEE_SEATS);
    let allocated_total: u128 = 7_000_000_000_000; // 700 亿元 = 6 笔创世分账合计 / 70 billion yuan is the total of the 6 genesis allocations.
    let expected_nrc = GENESIS_ISSUANCE - grant_each * nrc_grants - allocated_total;
    assert_eq!(nrc_amount, expected_nrc);

    let total_in_patch: u128 = balances
        .iter()
        .map(|entry| {
            entry
                .as_array()
                .and_then(|arr| arr.get(1))
                .and_then(json_amount_to_u128)
                .expect("each balance amount must be u64 number or u128 string")
        })
        .sum();
    let total_provincialbank_stake: u128 = COUNTRY_CH.iter().map(|n| n.stake_amount).sum();

    // 创世总注入 = 创世发行 + 省储行创立发行 + 两和基金发行。 / Total genesis allocation = genesis issuance + Provincial Reserve Bank founding issuance + Reconciliation Fund issuance.
    // 六账户分账从 NRC 主账户份额切出,创世发行总量不变,故此等式保持成立。 / The six-account division is cut out of the NRC main account share, and the total amount of Genesis issuance remains unchanged, so this equation remains valid.
    assert_eq!(
        total_in_patch,
        GENESIS_ISSUANCE + total_provincialbank_stake + HE_FUND_ISSUANCE
    );
}

#[test]
fn genesis_six_allocations_have_exact_amounts() {
    use genesis::accounts::AccountKind;
    use genesis::cid::code::{institution_code_from_cid_number, FRG, FSC};
    use genesis::genesis::CITIZENCHAIN_FOUNDATION;
    use genesis::cid::country::country_cb::SAFETY_FUND_ACCOUNT;
    use genesis::cid::country::country_sf::COUNTRY_SF;
    use genesis::cid::country::country_zf::COUNTRY_ZF;
    use genesis::core_const::CC58_FORMAT;

    let patch = ::genesis::chain::genesis_config::<RuntimeGenesisConfig>();
    let balances = patch["balances"]["balances"]
        .as_array()
        .expect("balances.balances should be an array");

    // 按 CC58 地址在创世 balances 中查该账户金额;不存在即断言失败。 / Check the amount of the account in Genesis balances according to the CC58 address; if it does not exist, the assertions will fail.
    let amount_of = |account: &AccountId| -> u128 {
        let cc58 = account_to_genesis_cc58(account);
        balances
            .iter()
            .find_map(|entry| {
                let arr = entry.as_array()?;
                (arr.first()?.as_str()? == cc58)
                    .then(|| arr.get(1).and_then(json_amount_to_u128))
                    .flatten()
            })
            .unwrap_or_else(|| panic!("创世 balances 缺少账户 {cc58}"))
    };

    // 联邦公民安全基金:派生地址必须与 genesis::chain / seeder 完全一致。 / Federal citizen safety fund: The derived address must be exactly the same as genesis::chain / seeder.
    let fsc_cid = COUNTRY_ZF
        .iter()
        .find(|i| institution_code_from_cid_number(i.cid_number) == Some(FSC))
        .expect("COUNTRY_ZF must contain FSC")
        .cid_number;
    let fcsf = AccountId::new(
        AccountKind::InstitutionFederalCitizenSecurityFund {
            cid_number: fsc_cid.as_bytes(),
        }
        .derive(CC58_FORMAT),
    );
    let frg_main = COUNTRY_ZF
        .iter()
        .find(|i| institution_code_from_cid_number(i.cid_number) == Some(FRG))
        .expect("COUNTRY_ZF must contain FRG")
        .main_account;
    let njd_main = COUNTRY_SF
        .first()
        .expect("COUNTRY_SF must contain National Judicial Yuan")
        .main_account;

    // 六账户金额逐一精确核对(单位:分)。 / The amount of the six accounts is accurately checked one by one (unit: points).
    assert_eq!(amount_of(&fcsf), 1_000_000_000_000); // 联邦公民安全基金 100 亿元 / Federal citizen safety fund 10 billion yuan
    assert_eq!(amount_of(&foundation_genesis_wallet()), 2_000_000_000_000); // 公民程伟钱包 200 亿元 / Citizen Chengwei wallet 20 billion yuan
    assert_eq!(
        amount_of(&AccountId::new(CITIZENCHAIN_FOUNDATION.main_account)),
        1_000_000_000_000
    ); // 技术发展基金会主账户 100 亿元 / Technology Development Foundation main account 10 billion yuan
    assert_eq!(amount_of(&AccountId::new(frg_main)), 1_000_000_000_000); // 联邦注册局主账户 100 亿元 / Federal Registry main account 10 billion yuan
    assert_eq!(amount_of(&AccountId::new(njd_main)), 1_000_000_000_000); // 国家司法院主账户 100 亿元 / National Judicial Yuan main account: 10 billion yuan.
    assert_eq!(
        amount_of(&AccountId::new(SAFETY_FUND_ACCOUNT)),
        1_000_000_000_000
    ); // 国储会安全基金 100 亿元 / National Reserve Committee safety fund 10 billion yuan
}

#[test]
fn genesis_omits_national_institutional_registry_without_runtime_pallet() {
    let patch = ::genesis::chain::genesis_config::<RuntimeGenesisConfig>();
    assert!(
            patch.get("nationalInstitutionalRegistry").is_none(),
            "nationalInstitutionalRegistry should be absent until the runtime pallet is wired into genesis"
        );
}

#[test]
fn frozen_grandpa_registrations_match_cids_and_valid_keys() {
    let patch = ::genesis::chain::genesis_config::<RuntimeGenesisConfig>();
    assert_eq!(patch["grandpa"], frozen_patch()["grandpa"]);
    assert_eq!(patch["grandpa"]["authorities"].as_array().unwrap().len(), 1);
    let registered: Vec<(Vec<u8>, [u8; 32])> =
        serde_json::from_value(patch["manage"]["registeredKeys"].clone()).unwrap();
    let mut unique = BTreeSet::new();
    assert_eq!(registered.len(), 44);
    for ((cid, key), institution) in registered.iter().zip(COUNTRY_CB) {
        assert_eq!(cid.as_slice(), institution.cid_number.as_bytes());
        assert!(!VerifyingKey::from_bytes(key).unwrap().is_weak());
        assert!(unique.insert(*key));
    }
}

#[test]
fn fixed_institution_seats_match_declared_positions() {
    use entitybase::roles::ROLE_CODE_LEGAL_REPRESENTATIVE;
    use entitybase::roles::{
        fixed_role_specs, NJD_JUDICIAL_SEATS, NRC_COMMITTEE_SEATS, PRB_DIRECTOR_SEATS,
        PRC_COMMITTEE_SEATS,
    };
    use genesis::cid::code::{FRG, NJD, NRC, PRB, PRC};

    for (code, count) in [
        (NRC, NRC_COMMITTEE_SEATS),
        (PRC, PRC_COMMITTEE_SEATS),
        (PRB, PRB_DIRECTOR_SEATS),
        (NJD, NJD_JUDICIAL_SEATS),
    ] {
        let roles = fixed_role_specs(code);
        let (representative, ordinary): (Vec<_>, Vec<_>) = roles
            .into_iter()
            .partition(|role| role.role_code == ROLE_CODE_LEGAL_REPRESENTATIVE);
        assert_eq!(representative.len(), 1);
        assert_eq!(representative[0].seats, 1);
        assert_eq!(ordinary.iter().map(|role| role.seats).sum::<u32>(), count);
    }
    assert_eq!(
        entitybase::roles::FEDERAL_REGISTRY_COMMISSIONER.seats.min,
        0
    );
    assert_eq!(fixed_role_specs(FRG).len(), 0);
}

#[test]
fn genesis_json_deserializes_into_runtime_genesis_config() {
    let patch = ::genesis::chain::genesis_config::<RuntimeGenesisConfig>();
    let parsed: Result<RuntimeGenesisConfig, _> = serde_json::from_value(patch);
    assert!(
        parsed.is_ok(),
        "runtime genesis json should deserialize: {:?}",
        parsed.err()
    );
}

#[test]
fn genesis_account_strings_deserialize_individually() {
    let patch = ::genesis::chain::genesis_config::<RuntimeGenesisConfig>();

    for entry in patch["balances"]["balances"]
        .as_array()
        .expect("balances should be an array")
    {
        let account = entry[0].clone();
        let parsed: Result<AccountId, _> = serde_json::from_value(account.clone());
        assert!(
            parsed.is_ok(),
            "balance account should deserialize: value={account:?} err={:?}",
            parsed.err()
        );
    }

    for account in patch["resolutionIssue"]["allowedRecipients"]
        .as_array()
        .expect("allowedRecipients should be an array")
    {
        let parsed: Result<AccountId, _> = serde_json::from_value(account.clone());
        assert!(
            parsed.is_ok(),
            "allowed recipient_account_id should deserialize: value={account:?} err={:?}",
            parsed.err()
        );
    }

    let binding = patch["identity"]["initialCidBindings"][0]
        .as_array()
        .expect("citizen identity binding should be a three-field tuple");
    let parsed: Result<AccountId, _> = serde_json::from_value(binding[1].clone());
    assert!(
        parsed.is_ok(),
        "citizen identity account_id should deserialize: value={:?} err={:?}",
        binding[1],
        parsed.err()
    );
}

#[test]
fn genesis_top_level_sections_deserialize_individually() {
    let patch = ::genesis::chain::genesis_config::<RuntimeGenesisConfig>();

    let balances: Result<pallet_balances::GenesisConfig<crate::Runtime>, _> =
        serde_json::from_value(patch["balances"].clone());
    assert!(
        balances.is_ok(),
        "balances should deserialize: {:?}",
        balances.err()
    );

    let grandpa: Result<pallet_grandpa::GenesisConfig<crate::Runtime>, _> =
        serde_json::from_value(patch["grandpa"].clone());
    assert!(
        grandpa.is_ok(),
        "grandpa should deserialize: {:?}",
        grandpa.err()
    );

    let resolutionissue: Result<resolutionissue::GenesisConfig<crate::Runtime>, _> =
        serde_json::from_value(patch["resolutionIssue"].clone());
    assert!(
        resolutionissue.is_ok(),
        "resolutionIssuance should deserialize: {:?}",
        resolutionissue.err()
    );

    let identity: Result<identity::GenesisConfig<crate::Runtime>, _> =
        serde_json::from_value(patch["identity"].clone());
    assert!(
        identity.is_ok(),
        "citizenIdentity should deserialize: {:?}",
        identity.err()
    );
}

#[test]
fn genesis_contains_frozen_citizen_identity_binding() {
    let patch = ::genesis::chain::genesis_config::<RuntimeGenesisConfig>();
    let bindings = patch["identity"]["initialCidBindings"]
        .as_array()
        .expect("citizen identity bindings should be an array");
    assert_eq!(bindings.len(), 1, "冻结预设含原有公民绑定");

    let binding = bindings[0]
        .as_array()
        .expect("citizen identity binding should be a tuple");
    assert_eq!(binding.len(), 3);
    assert_eq!(
        binding[0],
        json!(LEGAL_REPRESENTATIVE_CITIZEN_CID_NUMBER.as_bytes())
    );
    assert_eq!(
        binding[1],
        json!(account_to_genesis_cc58(&foundation_genesis_wallet()))
    );
    let frg_cid_number = COUNTRY_ZF
        .iter()
        .find(|institution| institution_code_from_cid_number(institution.cid_number) == Some(FRG))
        .expect("COUNTRY_ZF must contain FRG")
        .cid_number;
    assert_eq!(binding[2], json!(frg_cid_number.as_bytes()));
}

fn frozen_document() -> serde_json::Value {
    serde_json::from_slice(::genesis::chain::frozen_chain_spec()).unwrap()
}

fn frozen_code(document: &serde_json::Value) -> Vec<u8> {
    let encoded = document["genesis"]["runtimeGenesis"]["code"]
        .as_str()
        .unwrap()
        .strip_prefix("0x")
        .unwrap();
    encoded
        .as_bytes()
        .chunks_exact(2)
        .map(|pair| u8::from_str_radix(core::str::from_utf8(pair).unwrap(), 16).unwrap())
        .collect()
}

fn frozen_document_storage(document: &serde_json::Value) -> sp_core::storage::Storage {
    use sc_chain_spec::ChainSpec;
    sc_chain_spec::GenericChainSpec::<sc_chain_spec::NoExtension>::from_json_bytes(
        serde_json::to_vec(document).unwrap(),
    )
    .unwrap()
    .as_storage_builder()
    .build_storage()
    .unwrap()
}

#[test]
fn frozen_genesis_storage_matches_state_root_and_hash() {
    use codec::DecodeAll;
    use sp_runtime::traits::Header as _;
    let current = frozen_document();
    let code = frozen_code(&current);
    let storage = frozen_document_storage(&current);
    let executor = sc_executor::WasmExecutor::<sp_io::SubstrateHostFunctions>::builder().build();
    let state_version = sc_chain_spec::resolve_state_version_from_wasm::<
        _,
        sp_runtime::traits::BlakeTwo256,
    >(&storage, &executor)
    .unwrap();
    let root = sp_io::TestExternalities::new_with_code_and_state(&code, storage, state_version)
        .execute_with(|| sp_io::storage::root(state_version));
    assert_eq!(root, genesis::genesis::GENESIS_STATE_ROOT);
    let encoded = current["lightSyncState"]["finalizedBlockHeader"]
        .as_str()
        .unwrap()
        .trim_start_matches("0x");
    let header_bytes: Vec<u8> = encoded
        .as_bytes()
        .chunks_exact(2)
        .map(|pair| u8::from_str_radix(core::str::from_utf8(pair).unwrap(), 16).unwrap())
        .collect();
    let header = sp_runtime::generic::Header::<u32, sp_runtime::traits::BlakeTwo256>::decode_all(
        &mut &header_bytes[..],
    )
    .unwrap();
    assert_eq!(*header.number(), 0);
    assert_eq!(header.state_root().as_bytes(), root.as_slice());
    assert_eq!(header.hash().as_bytes(), &genesis::genesis::GENESIS_HASH);
    assert_eq!(
        current["properties"]["genesisHash"],
        format!("{:?}", header.hash())
    );
}

/// 创世直铸当前国家/省/市骨架:常量 296 + 模板派生 49,297 = 49,593,零交易; / Genesis directly casts the current national/provincial/city skeleton: constant 296 + template derivative 49,297 = 49,593, zero transaction;
/// 镇行政区公权机构不进创世,运行期由注册局按 town_code 注册上链。 / The public authority of the township administrative region shall not enter the creation, and the operation period shall be registered on the chain by the registration bureau according to the town_code.
/// 并抽查派生首条与链上登记逐字节一致、新补国家机构入链、NJD 创世管理员在位。 / And randomly check that the first derived article is consistent with the byte-by-byte registration on the chain, the new supplementary state institution enters the chain, and the NJD creation administrator is in office.
#[test]
fn genesis_public_institutions_full_mint_counts() {
    new_test_ext().execute_with(|| {
        let builtin_count = genesis::cid::country::country_cb::COUNTRY_CB.len()
            + genesis::cid::country::country_ch::COUNTRY_CH.len()
            + genesis::cid::country::country_zf::COUNTRY_ZF.len()
            + genesis::cid::country::country_jc::COUNTRY_JC.len()
            + genesis::cid::country::country_sf::COUNTRY_SF.len()
            + genesis::cid::country::country_lf::COUNTRY_LF.len()
            + genesis::cid::country::country_jy::COUNTRY_JY.len();
        let total = publicentity::Institutions::<Runtime>::iter().count();
        assert_eq!(
            total,
            builtin_count + genesis::cid::official_derive::public_institution_derived_count()
        );
        assert_eq!(builtin_count, 296);
        assert_eq!(total, EXPECTED_PUBLIC_INSTITUTIONS);

        // 49,593 / 99,232 是公权口径：每个机构都有主、费账户，NRC 另有安全基金与和账户， / 49,593 / 99,232 is the public authority caliber: each institution has a master and Citizen Pay account, and NRC also has a safety fund and and account,
        // 43 家 PRB 各有质押账户，FSC 另有联邦公民安全基金账户。 / Each of the 43 PRBs has a pledge account, and the FSC also has a federal citizen safety fund account.
        let public_account_count =
            publicentity::InstitutionAccounts::<Runtime>::iter().count();
        assert_eq!(public_account_count, 99_232);

        // 私权创世公民链基金会另占一个机构及主、费两个协议账户；全创世合计为 / The CitizenChain Foundation accounts for another institution and two agreement accounts; the total of the whole creation is
        // 49,594 个机构、99,234 个机构协议账户，管理员个人钱包不计入机构协议账户。 / 49,594 institutions, 99,234 institution agreement accounts, the administrator's personal wallet is not included in the institution agreement account.
        let private_institution_count = privateentity::Institutions::<Runtime>::iter().count();
        let private_account_count =
            privateentity::InstitutionAccounts::<Runtime>::iter().count();
        assert_eq!(private_institution_count, 1);
        assert_eq!(private_account_count, 2);
        assert_eq!(total + private_institution_count, 49_594);
        assert_eq!(public_account_count + private_account_count, 99_234);

        // 抽查:派生枚举首条必须与链上登记逐字节一致。 / Random check: The first derived enumeration must be consistent with the byte-by-byte registration on the chain.
        let mut first: Option<(Vec<u8>, Vec<u8>, Vec<u8>)> = None;
        genesis::cid::official_derive::for_each_public_institution(|item| {
            let (cid, full, short) = (item.cid_number, item.full_name, item.short_name);
            if first.is_none() {
                first = Some((
                    cid.as_bytes().to_vec(),
                    full.as_bytes().to_vec(),
                    short.as_bytes().to_vec(),
                ));
            }
        });
        let (cid, full, short) = first.expect("derived set non-empty");
        let bounded: frame_support::BoundedVec<u8, _> = cid.try_into().expect("cid fits");
        let info = publicentity::Institutions::<Runtime>::get(&bounded).expect("derived minted");
        assert_eq!(info.full_name.to_vec(), full);
        assert_eq!(info.short_name.to_vec(), short);

        // 抽查:本任务新增的国家创世机构必须逐个入链,且机构码与 CID 段一致。 / Random inspection: The national creation institutions added to this task must be chained one by one, and the institution code must be consistent with the CID segment.
        let mut new_national_count = 0usize;
        for node in genesis::cid::country::country_zf::COUNTRY_ZF.iter().filter(|node| {
            matches!(
                genesis::cid::code::institution_code_from_cid_number(node.cid_number),
                Some(code)
                    if matches!(
                        genesis::cid::code::institution_code_text(&code),
                        Some("ARM" | "NAV" | "AIR" | "SPF" | "JOS" | "ARC" | "NVC" | "AFC" | "SFC" | "NGB" | "NGC" | "FDA")
                    )
            )
        }) {
            new_national_count += 1;
            let bounded: frame_support::BoundedVec<u8, _> = node
                .cid_number
                .as_bytes()
                .to_vec()
                .try_into()
                .expect("new genesis cid fits");
            let info =
                publicentity::Institutions::<Runtime>::get(&bounded).expect("new genesis minted");
            assert_eq!(info.full_name.to_vec(), node.full_name.as_bytes());
            assert_eq!(info.short_name.to_vec(), node.short_name.as_bytes());
            assert_eq!(
                info.institution_code,
                genesis::cid::code::institution_code_from_cid_number(node.cid_number)
                    .expect("new genesis cid code")
            );
            assert!(
                RuntimeReservedAccountGuard::is_reserved(&AccountId::new(node.main_account)),
                "{} 主账户必须进入制度保留地址表",
                node.short_name
            );
            assert!(
                RuntimeReservedAccountGuard::is_reserved(&AccountId::new(node.pay_account)),
                "{} 公民付账户必须进入制度保留地址表",
                node.short_name
            );
        }
        assert_eq!(new_national_count, 12);

    });
}

/// 公民链基金会按非营利私权法人写入创世，一名人员可以同时任三个固定岗位。 / The CitizenChain Foundation is written into the creation as a non-profit private legal person, and one person can hold three fixed positions at the same time.
#[test]
fn genesis_citizenchain_foundation_is_complete_and_protected() {
    new_test_ext().execute_with(|| {
        let foundation = genesis::genesis::CITIZENCHAIN_FOUNDATION;
        assert_eq!(foundation.full_name, "公民链技术发展基金会");
        assert_eq!(foundation.short_name, "公民链基金会");
        assert_eq!(
            foundation.full_name_en,
            "CitizenChain Technology Development Foundation"
        );
        assert_eq!(
            foundation.short_name_en,
            "CitizenChain Technology Foundation"
        );
        let cid: privateentity::pallet::CidNumberOf<Runtime> = foundation
            .cid_number
            .as_bytes()
            .to_vec()
            .try_into()
            .expect("foundation CID fits");
        let info = privateentity::Institutions::<Runtime>::get(&cid)
            .expect("citizenchain foundation genesis institution exists");
        assert_eq!(info.full_name.as_slice(), foundation.full_name.as_bytes());
        assert_eq!(info.short_name.as_slice(), foundation.short_name.as_bytes());
        // 默认测试播种未提供已核验人员，岗位仍必须完整，不能按历史钱包填补。 / The default test seeding does not provide verified personnel, and the position must still be complete and cannot be filled according to the historical wallet.
        assert!(info.legal_representative.is_none());
        for fixed_role in entitybase::roles::CITIZENCHAIN_FIXED_ROLES {
            let role_code: privateentity::RoleCodeOf =
                fixed_role.role_code.to_vec().try_into().unwrap();
            let role = privateentity::InstitutionRoles::<Runtime>::get(&cid, &role_code)
                .expect("基金会固定岗位");
            assert_eq!(role.role_name.as_slice(), fixed_role.role_name);
            assert_eq!(role.seats, fixed_role.seats);
            assert_eq!(role.role_status, entitybase::InstitutionRoleStatus::Active);
            assert!(
                privateentity::InstitutionRoleAssignments::<Runtime>::get(&cid, &role_code)
                    .is_empty()
            );
            let permissions =
                privateentity::InstitutionRolePermissions::<Runtime>::get(&cid, &role_code);
            let expected = entitybase::fixed_role_permission_specs(
                *b"SFGY",
                cid.as_slice(),
                fixed_role.role_code,
            );
            assert_eq!(permissions.len(), expected.len());
            assert!(permissions.iter().zip(expected).all(|(actual, expected)| {
                actual.role_subject.cid_number == cid
                    && actual.role_subject.role_code == role_code
                    && actual.business_action_id.module_tag.as_slice() == expected.module_tag
                    && actual.business_action_id.action_code == expected.action_code
                    && actual.operation == expected.operation
            }));
        }
        assert_eq!(
            privateentity::InstitutionGovernanceThresholds::<Runtime>::get(&cid),
            Some(2)
        );
        assert!(RuntimeReservedAccountGuard::is_reserved(&AccountId::new(
            foundation.main_account
        )));
        assert!(RuntimeReservedAccountGuard::is_reserved(&AccountId::new(
            foundation.pay_account
        )));
        assert!(!RuntimeInstitutionAsset::can_spend(
            &AccountId::new(foundation.pay_account),
            InstitutionAssetAction::MultisigTransferExecute
        ));
        assert_eq!(privateentity::Institutions::<Runtime>::iter().count(), 1);
    });
}

/// 六个国家级单例在 block#0 精确占用约定身份；三个成员机构保持完整的“尚未组成”状态。 / Six national single cases accurately occupy the agreed identity in block#0; the three member institutions maintain a complete "not yet formed" state.
#[test]
fn genesis_national_singletons_exist_and_member_bodies_are_unconstituted() {
    new_test_ext().execute_with(|| {
        for singleton in entitybase::institution::singleton_institutions() {
            let cid: publicentity::pallet::CidNumberOf<Runtime> = singleton
                .cid_number
                .as_bytes()
                .to_vec()
                .try_into()
                .expect("singleton CID fits");
            let info = publicentity::Institutions::<Runtime>::get(&cid)
                .expect("national singleton exists at block zero");
            assert_eq!(info.institution_code, singleton.code);
            let main_name: publicentity::pallet::AccountNameOf<Runtime> =
                genesis::accounts::RESERVED_NAME_MAIN
                    .to_vec()
                    .try_into()
                    .expect("main name fits");
            assert_eq!(
                publicentity::InstitutionAccounts::<Runtime>::get(&cid, main_name)
                    .map(|info| info.account_id),
                Some(AccountId::new(singleton.main_account))
            );
            assert!(publicentity::InstitutionGovernanceThresholds::<Runtime>::get(&cid).is_none());
        }

        for spec in entitybase::roles::member_composition_specs() {
            let cid: publicentity::pallet::CidNumberOf<Runtime> = spec
                .institution
                .cid_number
                .as_bytes()
                .to_vec()
                .try_into()
                .expect("member body CID fits");
            let role_code: publicentity::RoleCodeOf = spec
                .role_code
                .to_vec()
                .try_into()
                .expect("member role code fits");
            assert!(publicentity::InstitutionRoles::<Runtime>::get(&cid, &role_code).is_none());
            assert!(
                publicentity::InstitutionRoleAssignments::<Runtime>::get(&cid, &role_code)
                    .is_empty()
            );
        }
    });
}

/// 创世规格保存固定岗位定义、法定人数和空缺；未登记的历史钱包不生成任职。 / The Genesis specification preserves fixed job definitions, quorum and vacancies; unregistered historical wallets do not generate positions.
#[test]
fn genesis_fixed_institution_roles_and_assignments_are_complete() {
    use entitybase::{institution::fixed_institutions, roles::*};
    use genesis::cid::code::FRG;
    new_test_ext().execute_with(|| {
        let institutions = fixed_institutions();
        assert_eq!(institutions.len(), 89);
        for institution in institutions {
            let cid = test_cid_number(institution.cid_number.as_bytes());
            let lr = publicentity::RoleCodeOf::try_from(b"LR".to_vec()).unwrap();
            assert_eq!(
                publicentity::InstitutionRoles::<Runtime>::get(&cid, lr)
                    .unwrap()
                    .seats,
                1
            );
            assert_eq!(
                publicentity::InstitutionGovernanceThresholds::<Runtime>::get(&cid),
                genesis::cid::code::fixed_governance_pass_threshold(&institution.code),
            );
            let expected = if institution.code == FRG {
                let spec = entitybase::roles::FEDERAL_REGISTRY_COMMISSIONER;
                assert!(entitybase::roles::valid_assignment_count(spec.seats, 0));
                vec![(
                    spec.role_code.as_bytes().to_vec(),
                    entitybase::roles::capacity(
                        &spec,
                        <Runtime as publicentity::Config>::MaxRoleEntries::get(),
                    ),
                )]
            } else {
                fixed_role_specs(institution.code)
                    .into_iter()
                    .map(|role| (role.role_code.to_vec(), role.seats))
                    .collect()
            };
            for (code, seats) in expected {
                let role_code = publicentity::RoleCodeOf::try_from(code).unwrap();
                assert_eq!(
                    publicentity::InstitutionRoles::<Runtime>::get(&cid, &role_code)
                        .unwrap()
                        .seats,
                    seats
                );
                assert!(
                    publicentity::InstitutionRoleAssignments::<Runtime>::get(&cid, &role_code)
                        .is_empty()
                );
            }
        }
    });
}

/// 固定权限由创世写入，协议升级和决议发行仍由省储行仅投票。
#[test]
fn genesis_fixed_role_permissions_match_the_shared_catalog() {
    use entitybase::{
        business_action::{
            ACTION_RESOLUTION_ISSUANCE, ACTION_RUNTIME_UPGRADE, MODULE_RESOLUTION_ISSUANCE,
            MODULE_RUNTIME_UPGRADE,
        },
        RolePermissionOperation,
    };

    new_test_ext().execute_with(|| {
        let role_code = |raw: &[u8]| -> publicentity::RoleCodeOf {
            raw.to_vec().try_into().expect("fixed role code fits")
        };
        let cid = |raw: &str| -> publicentity::pallet::CidNumberOf<Runtime> {
            raw.as_bytes().to_vec().try_into().expect("fixed cid fits")
        };
        let has = |permissions: &publicentity::RolePermissionsOf<Runtime>,
                   module_tag: &[u8],
                   action_code: u32,
                   operation: RolePermissionOperation| {
            permissions.iter().any(|permission| {
                permission.business_action_id.module_tag.as_slice() == module_tag
                    && permission.business_action_id.action_code == action_code
                    && permission.operation == operation
            })
        };

        for node in genesis::cid::country::country_cb::COUNTRY_CB.iter() {
            let cid_number = cid(node.cid_number);
            let code = role_code(entitybase::roles::ROLE_CODE_COMMITTEE_MEMBER);
            let permissions =
                publicentity::InstitutionRolePermissions::<Runtime>::get(&cid_number, &code);
            assert!(has(
                &permissions,
                MODULE_RUNTIME_UPGRADE,
                ACTION_RUNTIME_UPGRADE,
                RolePermissionOperation::Propose,
            ));
            assert!(has(
                &permissions,
                MODULE_RUNTIME_UPGRADE,
                ACTION_RUNTIME_UPGRADE,
                RolePermissionOperation::Vote,
            ));
        }

        let prb = &genesis::cid::country::country_ch::COUNTRY_CH[0];
        let prb_cid = cid(prb.cid_number);
        let director = role_code(entitybase::roles::ROLE_CODE_DIRECTOR);
        let permissions =
            publicentity::InstitutionRolePermissions::<Runtime>::get(&prb_cid, &director);
        assert!(has(
            &permissions,
            MODULE_RUNTIME_UPGRADE,
            ACTION_RUNTIME_UPGRADE,
            RolePermissionOperation::Vote,
        ));
        assert!(!has(
            &permissions,
            MODULE_RUNTIME_UPGRADE,
            ACTION_RUNTIME_UPGRADE,
            RolePermissionOperation::Propose,
        ));
        assert!(has(
            &permissions,
            MODULE_RESOLUTION_ISSUANCE,
            ACTION_RESOLUTION_ISSUANCE,
            RolePermissionOperation::Vote,
        ));
        assert!(!has(
            &permissions,
            MODULE_RESOLUTION_ISSUANCE,
            ACTION_RESOLUTION_ISSUANCE,
            RolePermissionOperation::Propose,
        ));

        let nrc = &genesis::cid::country::country_cb::COUNTRY_CB[0];
        let nrc_cid = cid(nrc.cid_number);
        let lr = role_code(entitybase::roles::ROLE_CODE_LEGAL_REPRESENTATIVE);
        assert!(publicentity::InstitutionRolePermissions::<Runtime>::contains_key(&nrc_cid, &lr));
        assert!(publicentity::InstitutionRolePermissions::<Runtime>::get(&nrc_cid, lr).is_empty());
    });
}

// 通过官方 Runtime API 分发入口验收，不复制创世身份校验实现。 / Through the official Runtime API distribution entrance acceptance, do not copy the Genesis identity verification implementation.
fn chain_identity_api_genesis_hash() -> [u8; 32] {
    use codec::Decode;

    let encoded = crate::apis::api::dispatch("ChainIdentityApi_genesis_hash", &[])
        .expect("已注册链身份 Runtime API");
    assert_eq!(encoded.len(), 32, "API 保持既有 32 字节返回编码");
    <[u8; 32]>::decode(&mut &encoded[..]).expect("创世哈希 SCALE 编码有效")
}

#[test]
fn chain_identity_api_returns_actual_hash_without_writing_storage() {
    new_test_ext().execute_with(|| {
        frame_system::BlockHash::<Runtime>::insert(
            0u32,
            sp_core::H256::from(genesis::genesis::GENESIS_HASH),
        );
        let before = sp_io::storage::root(VERSION.state_version());
        // 当前状态根与冻结的创世根不同，合法的历史创世身份仍应通过。 / The current state root is different from the frozen creation root, and the legitimate historical creation identity should still be passed.
        assert_ne!(before, genesis::genesis::GENESIS_STATE_ROOT.to_vec());
        assert_eq!(
            chain_identity_api_genesis_hash(),
            genesis::genesis::GENESIS_HASH
        );
        assert_eq!(
            chain_identity_api_genesis_hash(),
            genesis::genesis::GENESIS_HASH
        );
        assert_eq!(sp_io::storage::root(VERSION.state_version()), before);
    });
}

#[test]
#[should_panic(expected = "创世区块哈希缺失")]
fn chain_identity_api_rejects_missing_genesis_hash() {
    new_test_ext().execute_with(|| {
        frame_system::BlockHash::<Runtime>::remove(0u32);
        chain_identity_api_genesis_hash();
    });
}

#[test]
#[should_panic(expected = "创世区块哈希不得为零")]
fn chain_identity_api_rejects_zero_genesis_hash() {
    new_test_ext().execute_with(|| {
        frame_system::BlockHash::<Runtime>::insert(0u32, sp_core::H256::zero());
        chain_identity_api_genesis_hash();
    });
}

#[test]
#[should_panic(expected = "创世区块哈希与冻结身份不一致")]
fn chain_identity_api_rejects_wrong_genesis_hash() {
    new_test_ext().execute_with(|| {
        frame_system::BlockHash::<Runtime>::insert(0u32, sp_core::H256::repeat_byte(0x42));
        chain_identity_api_genesis_hash();
    });
}

#[test]
#[should_panic(expected = "创世区块哈希与冻结身份不一致")]
fn chain_identity_api_rechecks_storage_on_every_query() {
    new_test_ext().execute_with(|| {
        frame_system::BlockHash::<Runtime>::insert(
            0u32,
            sp_core::H256::from(genesis::genesis::GENESIS_HASH),
        );
        assert_eq!(
            chain_identity_api_genesis_hash(),
            genesis::genesis::GENESIS_HASH
        );
        // 成功查询后改成错误身份，后续查询必须失败，不能复用常量或缓存结果。 / After the successful query, it will be changed to the wrong identity. The subsequent query must fail, and the constant or cache results cannot be reused.
        frame_system::BlockHash::<Runtime>::insert(0u32, sp_core::H256::repeat_byte(0x42));
        chain_identity_api_genesis_hash();
    });
}

#[test]
fn chain_identity_api_keeps_genesis_after_actual_block_hash_pruning() {
    new_test_ext().execute_with(|| {
        frame_system::BlockHash::<Runtime>::insert(
            0u32,
            sp_core::H256::from(genesis::genesis::GENESIS_HASH),
        );
        frame_system::BlockHash::<Runtime>::insert(1u32, sp_core::H256::repeat_byte(0x42));

        // 实际调用 System::finalize：窗口边界保留块 0，下一高度裁剪块 1。 / Actual call System::finalize: window boundary keeps block 0, and the next height crop block 1.
        System::set_block_number(BLOCK_HASH_COUNT + 1);
        let _ = System::finalize();
        assert!(frame_system::BlockHash::<Runtime>::contains_key(0u32));
        assert!(frame_system::BlockHash::<Runtime>::contains_key(1u32));
        assert_eq!(
            chain_identity_api_genesis_hash(),
            genesis::genesis::GENESIS_HASH
        );

        System::set_block_number(BLOCK_HASH_COUNT + 2);
        let _ = System::finalize();
        assert!(!frame_system::BlockHash::<Runtime>::contains_key(1u32));
        assert!(frame_system::BlockHash::<Runtime>::contains_key(0u32));
        assert_eq!(
            chain_identity_api_genesis_hash(),
            genesis::genesis::GENESIS_HASH
        );
    });
}

mod system {
    // 系统参数与区块 / System parameters and blocks

    use super::*;

    #[test]
    fn time_and_currency_constants_are_consistent() {
        use frame_support::traits::Get;

        assert_eq!(YUAN, 100 * FEN);
        assert_eq!(UNIT, YUAN);
        assert_eq!(genesis::pow_const::POW_TARGET_BLOCK_TIME_MS, 360_000);
        let minimum_period: u64 = <Runtime as pallet_timestamp::Config>::MinimumPeriod::get();
        assert_eq!(minimum_period, 1);
    }

    #[test]
    fn governance_module_tags_are_globally_unique() {
        use std::collections::HashSet;
        let tags: [(&str, &[u8]); 7] = [
            ("destroy", destroy::MODULE_TAG),
            ("resolutionissue", resolutionissue::MODULE_TAG),
            ("upgrade", upgrade::MODULE_TAG),
            ("publicentity", publicentity::MODULE_TAG),
            ("privateentity", privateentity::MODULE_TAG),
            ("multisig", multisig::MODULE_TAG),
            ("legislation", legislation::MODULE_TAG),
        ];
        let unique: HashSet<&[u8]> = tags.iter().map(|(_, t)| *t).collect();
        assert_eq!(
            unique.len(),
            tags.len(),
            "MODULE_TAG must be globally unique across governance pallets; got: {:?}",
            tags,
        );
    }

    #[test]
    fn runtime_version_and_block_types_are_sane() {
        assert_eq!(VERSION.spec_name.as_ref(), "citizenchain");
        assert_eq!(VERSION.impl_name.as_ref(), "citizenchain");
        assert_eq!(VERSION.authoring_version, 0);
        assert_eq!(VERSION.spec_version, 0);
        assert_eq!(VERSION.impl_version, 0);
        assert_eq!(VERSION.transaction_version, 0);
        assert_eq!(VERSION.system_version, 0);

        let _opaque_block_id: opaque::BlockId = generic::BlockId::Number(0);
        let _runtime_block_id: BlockId = generic::BlockId::Number(0);
    }

    #[test]
    fn pow_digest_author_finds_pow_engine_author() {
        // pre_digest 现在存储 sr25519 公钥，PowDigestAuthor 解码后派生 AccountId。 / pre_digest now stores sr25519 public key, and PowDigestAuthor decodes and derives AccountId.
        let public = sp_core::sr25519::Public::from_raw([21u8; 32]);
        let expected_account: AccountId = sp_runtime::MultiSigner::from(public).into_account();
        let encoded = public.encode();
        let digests: Vec<(sp_runtime::ConsensusEngineId, &[u8])> = vec![
            (*b"TEST", b"ignored".as_ref()),
            (sp_consensus_pow::POW_ENGINE_ID, encoded.as_slice()),
        ];
        let found = PowDigestAuthor::find_author(digests);
        assert_eq!(found, Some(expected_account));
    }

    #[test]
    fn maintenance_allocations_leave_space_for_other_hooks() {
        use frame_support::traits::Get;
        let max = <Runtime as frame_system::Config>::BlockWeights::get().max_block;
        let vote = <Runtime as voteengine::Config>::MaxExecutionWeightPerBlock::get();
        let legal = <Runtime as legislation::Config>::ActivationWeightBudget::get();
        let population = crate::CitizenVote::population_budget();
        let square =
            frame_support::weights::Weight::from_parts(max.ref_time() / 32, max.proof_size() / 32);
        assert!(!vote
            .saturating_add(legal)
            .saturating_add(population)
            .saturating_add(square)
            .any_gt(max));
    }
}
