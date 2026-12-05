//! 验证创世预设、Runtime API及机构和账户初始状态。 / Verify the initial status of Genesis presets, Runtime API, institutions and accounts.

#[test]
fn presets_match_builder_and_runtime_api() {
    use codec::{DecodeAll, Encode};
    use sp_genesis_builder::{PresetId, LOCAL_TESTNET_RUNTIME_PRESET};

    let local = PresetId::from(LOCAL_TESTNET_RUNTIME_PRESET);
    let expected = serde_json::to_vec(&::genesis::config::genesis_config::<RuntimeGenesisConfig>())
        .expect("完整创世配置可序列化");
    if let Some(output) = std::env::var_os("CITIZENCHAIN_GENESIS_OUTPUT") {
        std::fs::write(output, &expected).expect("export owned genesis fixture");
    }
    assert_eq!(::genesis::config::preset_names(), vec![local.clone()]);
    assert_eq!(
        ::genesis::config::get_preset::<RuntimeGenesisConfig>(&local),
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
        assert!(::genesis::config::get_preset::<RuntimeGenesisConfig>(&id).is_none());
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
use primitives::cid::country::country_cb::COUNTRY_CB;
use primitives::{
    cid::code::{institution_code_from_cid_number, FRG},
    cid::country::citizenchain::LEGAL_REPRESENTATIVE_CITIZEN_CID_NUMBER,
    cid::country::country_ch::COUNTRY_CH,
    cid::country::country_zf::COUNTRY_ZF,
    core_const::CC58_FORMAT,
    genesis::{GENESIS_ISSUANCE, HE_FUND_ISSUANCE},
};
use serde_json::{json, Value};
use sp_core::crypto::{Cc58AddressFormat, Cc58Codec};
use std::collections::BTreeSet;

fn frozen_patch() -> Value {
    let data: Value = serde_json::from_slice(::genesis::config::frozen_chain_spec()).unwrap();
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
    let patch = ::genesis::config::genesis_config::<RuntimeGenesisConfig>();
    let balances = patch["balances"]["balances"]
        .as_array()
        .expect("balances.balances should be an array");

    // 创世包含 1 个国家储委会多签账户 + 19 个历史拨付账户 + 43 个省储行 stake 质押地址 / Genesis includes 1 national reserve committee multi-signed account + 19 historical allocation accounts + 43 Provincial Reserve Bank stake pledge addresses
    // + 1 个国家储委会两和基金账户 + 6 笔创世分账账户。 / + 1 National Reserve Committee Reconciliation Fund account and 6 genesis allocation accounts.
    let nrc_initial_grants = primitives::count_const::NRC_COMMITTEE_SEATS as usize;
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
    let patch = ::genesis::config::genesis_config::<RuntimeGenesisConfig>();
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
    let nrc_grants = u128::from(primitives::count_const::NRC_COMMITTEE_SEATS);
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
    use primitives::account_derive::AccountKind;
    use primitives::cid::code::{institution_code_from_cid_number, FRG, FSC};
    use primitives::cid::country::citizenchain::CITIZENCHAIN_FOUNDATION;
    use primitives::cid::country::country_cb::SAFETY_FUND_ACCOUNT;
    use primitives::cid::country::country_sf::COUNTRY_SF;
    use primitives::cid::country::country_zf::COUNTRY_ZF;
    use primitives::core_const::CC58_FORMAT;

    let patch = ::genesis::config::genesis_config::<RuntimeGenesisConfig>();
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

    // 联邦公民安全基金:派生地址必须与 genesis::config / seeder 完全一致。 / Federal citizen safety fund: The derived address must be exactly the same as genesis::config / seeder.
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
    let patch = ::genesis::config::genesis_config::<RuntimeGenesisConfig>();
    assert!(
            patch.get("nationalInstitutionalRegistry").is_none(),
            "nationalInstitutionalRegistry should be absent until the runtime pallet is wired into genesis"
        );
}

#[test]
fn frozen_grandpa_registrations_match_cids_and_valid_keys() {
    let patch = ::genesis::config::genesis_config::<RuntimeGenesisConfig>();
    assert_eq!(patch["grandpa"], frozen_patch()["grandpa"]);
    assert_eq!(patch["grandpa"]["authorities"].as_array().unwrap().len(), 1);
    let registered: Vec<(Vec<u8>, [u8; 32])> =
        serde_json::from_value(patch["grandpaKey"]["registeredKeys"].clone()).unwrap();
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
    use primitives::cid::code::{FRG, NJD, NRC, PRB, PRC};
    use primitives::count_const::*;
    use primitives::governance_skeleton::{fixed_role_specs, frg_province_groups};
    use primitives::institution_constraints::ROLE_CODE_LEGAL_REPRESENTATIVE;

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
    let groups = frg_province_groups();
    assert_eq!(
        groups.len(),
        primitives::cid::code::PROVINCE_CODE_INFOS.len()
    );
    assert!(groups
        .iter()
        .all(|(_, seats)| *seats == FRG_COMMISSIONER_SEATS));
    assert_eq!(fixed_role_specs(FRG).len(), 0);
}

#[test]
fn genesis_json_deserializes_into_runtime_genesis_config() {
    let patch = ::genesis::config::genesis_config::<RuntimeGenesisConfig>();
    let parsed: Result<RuntimeGenesisConfig, _> = serde_json::from_value(patch);
    assert!(
        parsed.is_ok(),
        "runtime genesis json should deserialize: {:?}",
        parsed.err()
    );
}

#[test]
fn genesis_account_strings_deserialize_individually() {
    let patch = ::genesis::config::genesis_config::<RuntimeGenesisConfig>();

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
    let patch = ::genesis::config::genesis_config::<RuntimeGenesisConfig>();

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
    let patch = ::genesis::config::genesis_config::<RuntimeGenesisConfig>();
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
    serde_json::from_slice(::genesis::config::frozen_chain_spec()).unwrap()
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
fn removing_redundant_user_token_patch_preserves_actual_frozen_genesis_root_and_hash() {
    use codec::DecodeAll;
    use sp_runtime::traits::Header as _;
    let current = frozen_document();
    assert!(current["genesis"]["runtimeGenesis"]["patch"]
        .get("onchainIssuance")
        .is_none());
    let code = frozen_code(&current);
    let defaults = sc_chain_spec::GenesisConfigBuilderRuntimeCaller::<()>::new(&code)
        .get_default_config()
        .unwrap();
    let mut explicit = current.clone();
    explicit["genesis"]["runtimeGenesis"]["patch"]["onchainIssuance"] =
        defaults["onchainIssuance"].clone();
    let new_storage = frozen_document_storage(&current);
    let old_storage = frozen_document_storage(&explicit);
    assert_eq!(new_storage.top, old_storage.top);
    let executor = sc_executor::WasmExecutor::<sp_io::SubstrateHostFunctions>::builder().build();
    let state_version = sc_chain_spec::resolve_state_version_from_wasm::<
        _,
        sp_runtime::traits::BlakeTwo256,
    >(&new_storage, &executor)
    .unwrap();
    let root = sp_io::TestExternalities::new_with_code_and_state(&code, new_storage, state_version)
        .execute_with(|| sp_io::storage::root(state_version));
    assert_eq!(root, primitives::genesis::GENESIS_STATE_ROOT);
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
    assert_eq!(header.hash().as_bytes(), &primitives::genesis::GENESIS_HASH);
    assert_eq!(
        current["properties"]["genesisHash"],
        format!("{:?}", header.hash())
    );
}

#[test]
fn user_token_retirement_accepts_real_frozen_storage_without_touching_currency_ledgers() {
    use crate::migrations::RetireUserTokenIssuance;
    let document = frozen_document();
    let code = frozen_code(&document);
    let storage = frozen_document_storage(&document);
    let ledger_keys: Vec<_> = storage
        .top
        .iter()
        .filter(|(key, _)| {
            [
                b"Balances".as_slice(),
                b"Assets".as_slice(),
                b"PoolAssets".as_slice(),
                b"CrossChain".as_slice(),
            ]
            .iter()
            .any(|pallet| key.starts_with(&sp_io::hashing::twox_128(pallet)))
        })
        .map(|(key, value)| (key.clone(), value.clone()))
        .collect();
    sp_io::TestExternalities::new_with_code(&code, storage).execute_with(|| {
        let weight = RetireUserTokenIssuance::migrate().unwrap();
        assert!(!weight.any_gt(crate::configs::RuntimeBlockWeights::get().max_block));
        for (key, value) in &ledger_keys {
            assert_eq!(sp_io::storage::get(key).unwrap().as_ref(), value.as_slice());
        }
    });
}
