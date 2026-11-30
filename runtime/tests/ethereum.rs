//! 在实际Runtime装配下验证以太坊账户表示、费用及交易行为。 / Verify the representation, fees and transaction behavior of the Ethereum account under the actual Runtime assembly.

use super::*;
use codec::Encode;
use frame_support::traits::fungible::Mutate;
use pallet_revive::{evm::fees::NativeFee, AddressMapper, H160, U256};
use sp_runtime::{
    traits::{Checkable, Dispatchable, Header as _},
    transaction_validity::InvalidTransaction,
};

const GAS: u64 = 100_000_000;
// 测试预算同时覆盖最低资源额度与金额对应费用，价格仍由真实 Runtime 报价。 / The test budget also covers the minimum resource amount and the corresponding cost of the amount, and the price is still quoted by the real Runtime.
fn fee_gas(amount: Balance) -> u64 {
    pallet_revive::evm::fees::native_fee_to_gas::<Runtime>(
        primitives::fee_policy::calculate_onchain_fee(amount),
    )
    .expect("测试金额的费用 gas 必须可准确表达")
}
fn signer() -> AccountId {
    pallet_revive::evm::Account::default().substrate_account()
}
fn fee_accounts() -> [AccountId; 3] {
    [
        AccountId::new([0x73; 32]),
        AccountId::new(primitives::cid::country::country_cb::COUNTRY_CB[0].fee_account),
        AccountId::new(primitives::cid::country::country_cb::SAFETY_FUND_ACCOUNT),
    ]
}
fn ext() -> sp_io::TestExternalities {
    let mut ext = new_test_ext();
    ext.execute_with(|| {
        let miner = sr25519::Pair::from_string("//Alice//pow", None).unwrap();
        let miner_account = MultiSigner::from(miner.public()).into_account();
        let mut digest = sp_runtime::Digest::default();
        digest.push(sp_runtime::DigestItem::PreRuntime(
            sp_consensus_pow::POW_ENGINE_ID,
            miner.public().encode(),
        ));
        // 共用夹具已处于第 1 块，Executive 按真实规则初始化下一块。 / The common fixtures are already in the first block, and Executive initializes the next block according to the real rules.
        let header = Header::new(
            2,
            Default::default(),
            Default::default(),
            Default::default(),
            digest,
        );
        Executive::initialize_block(&header);
        Timestamp::set_timestamp(1_782_950_400_000);
        Balances::set_balance(&signer(), 10_000_000);
        for account in fee_accounts() {
            Balances::set_balance(&account, 1_000);
        }
        fullnodeissue::RewardAccountIdByMiner::<Runtime>::insert(
            miner_account,
            fee_accounts()[0].clone(),
        );
    });
    ext
}
fn tx(to: Option<H160>, input: Vec<u8>, amount: Balance) -> pallet_revive::evm::GenericTransaction {
    pallet_revive::evm::GenericTransaction {
        from: Some(pallet_revive::evm::Account::default().address()),
        to,
        input: pallet_revive::evm::Bytes(input).into(),
        chain_id: Some(primitives::core_const::ETHEREUM_CHAIN_ID.into()),
        nonce: Some(System::account_nonce(signer()).into()),
        gas: Some(GAS.max(fee_gas(amount)).into()),
        gas_price: Some(Revive::evm_base_fee()),
        value: Some(U256::from(amount) * U256::from(primitives::core_const::NATIVE_TO_ETH_RATIO)),
        r#type: Some(pallet_revive::evm::TYPE_LEGACY.into()),
        ..Default::default()
    }
}
fn extrinsic(tx: pallet_revive::evm::GenericTransaction) -> UncheckedExtrinsic {
    let signed =
        pallet_revive::evm::Account::default().sign_transaction(tx.try_into_unsigned().unwrap());
    generic::UncheckedExtrinsic::new_bare(RuntimeCall::Revive(pallet_revive::Call::eth_transact {
        payload: signed.signed_payload(),
    }))
    .into()
}
/// 与BlockBuilder一致：无效交易丢弃执行覆盖层；合约REVERT/OOG返回外层Ok，保留原费用。 / Consistent with BlockBuilder: invalid transactions discard the execution overlay; contract REVERT/OOG returns to the outer layer Ok, retaining the original fee.
fn apply_checked(xt: UncheckedExtrinsic) -> sp_runtime::ApplyExtrinsicResult {
    frame_support::storage::with_transaction_unchecked(|| {
        let result = Executive::apply_extrinsic(xt);
        if result.is_ok() {
            sp_runtime::TransactionOutcome::Commit(result)
        } else {
            sp_runtime::TransactionOutcome::Rollback(result)
        }
    })
}
fn apply(tx: pallet_revive::evm::GenericTransaction) {
    let result = apply_checked(extrinsic(tx));
    assert!(matches!(result, Ok(Ok(_))), "{result:?}");
}
/// 以太坊签名也遵守共同余额入口，账户重新入金后沿用原 System nonce。 / The Ethereum signature also abides by the common balance entrance, and the original System nonce is used after the account is re-deposited.
#[test]
fn ethereum_signer_requires_balance_and_keeps_nonce_after_reap() {
    use sp_runtime::transaction_validity::TransactionValidityError;

    ext().execute_with(|| {
        let who = signer();
        let recipient = H160::repeat_byte(0x52);
        let original = extrinsic(tx(Some(recipient), Vec::new(), 200));
        assert!(matches!(apply_checked(original.clone()), Ok(Ok(_))));
        assert_eq!(System::account_nonce(&who), 1);
        Balances::set_balance(&who, 0);
        assert!(!frame_system::Account::<Runtime>::contains_key(&who));
        assert_eq!(
            apply_checked(original.clone()),
            Err(TransactionValidityError::Invalid(
                InvalidTransaction::Payment
            ))
        );
        Balances::set_balance(&who, 10_000);
        assert_eq!(System::account_nonce(&who), 1);
        assert_eq!(
            apply_checked(original),
            Err(TransactionValidityError::Invalid(InvalidTransaction::Stale))
        );
        apply(tx(Some(recipient), Vec::new(), 200));
        assert_eq!(System::account_nonce(&who), 2);
    });
}

fn initcode(runtime: &[u8]) -> Vec<u8> {
    assert!(runtime.len() < 256);
    let n = runtime.len() as u8;
    let mut code = vec![0x60, n, 0x60, 12, 0x60, 0, 0x39, 0x60, n, 0x60, 0, 0xf3];
    code.extend_from_slice(runtime);
    code
}
fn deploy(runtime: &[u8]) -> H160 {
    let address = pallet_revive::evm::Account::default().address();
    let nonce = System::account_nonce(signer());
    // CREATE 地址来自真实已恢复签名者及共享 System nonce。 / The CREATE address comes from the real restored signer and shared System nonce.
    let dest = pallet_revive::create1(&address, nonce.into());
    apply(tx(None, initcode(runtime), 200));
    assert_eq!(Revive::code(&dest), runtime);
    dest
}
fn paid_fees() -> Vec<(AccountId, u128)> {
    System::events()
        .into_iter()
        .filter_map(|event| match event.event {
            RuntimeEvent::Onchain(onchain::pallet::Event::FeePaid { account_id, fee }) => {
                Some((account_id, fee))
            }
            _ => None,
        })
        .collect()
}
#[test]
fn standard_precompiles_execute_with_native_fees_and_read_only_simulation() {
    ext().execute_with(|| {
            // 固定共识向量验证真实 Runtime 入口；预编译地址不另设收费或账户账本。 / Fixed consensus vector verification of the real Runtime entrance; the pre-compiled address does not set up a separate fee or account ledger.
            let mut modexp = vec![0u8; 96];
            modexp[31] = 1; modexp[63] = 1; modexp[95] = 1;
            modexp.extend_from_slice(&[3, 2, 5]);
            let blake = hex::decode("0000000c48c9bdf267e6096a3ba7ca8485ae67bb2bf894fe72f36e3cf1361d5f3af54fa5d182e6ad7f520e511f6c3e2b8c68059b6bbd41fbabd9831f79217e1319cde05b61626300000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000300000000000000000000000000000001").unwrap();
            let p256 = hex::decode("4cee90eb86eaa050036147a12d49004b6b9c72bd725d39d4785011fe190f0b4da73bd4903f0ce3b639bbbf6e8e80d16931ff4bcf5993d58468e8fb19086e8cac36dbcd03009df8c59286b162af3bd7fcc0450c9aa81be5d10d312af6c66b1d604aebd3099c618202fcfe16ae7770b0c49ab5eadf74b754204a3bb6060e44eff37618b065f9832de4ca6ca971a7a1adc826d0f7c00181a5fb2ddf79ae00b4e10e").unwrap();
            let ecrecover = hex::decode("18c547e4f7b0f325ad1e56f57e26c745b09a3e503d86e00e5255ff7f715d3d1c000000000000000000000000000000000000000000000000000000000000001c73b1693892219d736caba55bdb67216e485557ea6b6af75f37096c9aa6a5a75feeb940b1d03b21e36b0e47e79769f095fe2ab855bd91e3a38756b7d75a9c4549").unwrap();
            let mut one = vec![0; 32]; one[31] = 1;
            let vectors = [
                (1u64, ecrecover, hex::decode("000000000000000000000000a94f5374fce5edbc8e2a8697c15331677e6ebf0b").unwrap()),
                (2, b"abc".to_vec(), sp_io::hashing::sha2_256(b"abc").to_vec()),
                (3, b"abc".to_vec(), hex::decode("0000000000000000000000008eb208f7e05d987a9b044a8e98c6b087f15a0bfc").unwrap()),
                (4, b"abc".to_vec(), b"abc".to_vec()),
                (5, modexp, vec![4]),
                (6, vec![], vec![0; 64]),
                (7, vec![], vec![0; 64]),
                (8, vec![], one.clone()),
                (9, blake, hex::decode("ba80a53f981c4d0d6a2797b69f12f6e94c212f14685ac4b74b12bb6fdbffa2d17d87c5392aab792dc252d5de4533cc9518d38aa8dbf1925ab92386edd4009923").unwrap()),
                (0x100, p256, one),
            ];
            for (address, input, output) in vectors {
                let transaction = tx(Some(H160::from_low_u64_be(address)), input, 0);
                let root = sp_io::storage::root(sp_runtime::StateVersion::V1);
                let result = Revive::dry_run_eth_transact(transaction.clone(), Default::default()).unwrap();
                assert_eq!(result.data, output, "预编译地址 {address:#x}");
                assert_eq!(sp_io::storage::root(sp_runtime::StateVersion::V1), root);
                let before = Balances::free_balance(signer());
                System::reset_events();
                apply(transaction);
                let fee = primitives::fee_policy::calculate_onchain_fee(0);
                assert_eq!(Balances::free_balance(signer()), before - fee);
                assert_eq!(paid_fees(), vec![(signer(), fee)]);
            }
        });
}

#[test]
fn invalid_standard_precompile_input_and_unsupported_kzg_preserve_state_in_simulation() {
    ext().execute_with(|| {
        for (address, input) in [
            (6, vec![0xff; 128]),
            (8, vec![1]),
            (9, vec![1]),
            (0x0a, vec![0; 192]),
        ] {
            let root = sp_io::storage::root(sp_runtime::StateVersion::V1);
            assert!(Revive::dry_run_eth_transact(
                tx(Some(H160::from_low_u64_be(address)), input, 0),
                Default::default()
            )
            .is_err());
            assert_eq!(sp_io::storage::root(sp_runtime::StateVersion::V1), root);
        }
        // P256 无效签名按官方合同返回空值，不能误报验证成功。 / P256 invalid signature returns a null value according to the official contract, and cannot be falsely reported that the verification is successful.
        let result = Revive::dry_run_eth_transact(
            tx(Some(H160::from_low_u64_be(0x100)), vec![0; 160], 0),
            Default::default(),
        )
        .unwrap();
        assert!(result.data.is_empty());
    });
}

#[test]
fn signed_eoa_transfers_keep_existing_amount_fee_payer_and_distribution() {
    ext().execute_with(|| {
        let dest = H160::repeat_byte(0x49);
        let receiver = pallet_revive::AccountId32Mapper::<Runtime>::to_account_id(&dest);
        Balances::set_balance(&receiver, EXISTENTIAL_DEPOSIT);
        for kind in [
            pallet_revive::evm::TYPE_LEGACY,
            pallet_revive::evm::TYPE_EIP2930,
            pallet_revive::evm::TYPE_EIP1559,
        ] {
            System::reset_events();
            let amount = 20_000;
            let fee = primitives::fee_policy::calculate_onchain_fee(amount);
            let before = Balances::free_balance(signer());
            let receiver_before = Balances::free_balance(&receiver);
            let shares = fee_accounts().map(|account| Balances::free_balance(account));
            let mut transaction = tx(Some(dest), vec![], amount);
            transaction.r#type = Some(kind.into());
            transaction.max_fee_per_gas = Some(primitives::core_const::NATIVE_TO_ETH_RATIO.into());
            transaction.max_priority_fee_per_gas = Some(U256::zero());
            apply(transaction);
            assert_eq!(Balances::free_balance(signer()), before - amount - fee);
            assert_eq!(Balances::free_balance(&receiver), receiver_before + amount);
            assert_eq!(paid_fees(), vec![(signer(), fee)]);
            assert_eq!(
                fee_accounts().map(|account| Balances::free_balance(account)),
                [shares[0] + 16, shares[1] + 2, shares[2] + 2]
            );
        }
        assert_eq!(System::account_nonce(signer()), 3);
    });
}

#[test]
fn receive_address_vectors_match_the_sdk_golden_fixture() {
    let fixture: serde_json::Value =
        serde_json::from_str(include_str!("evm-account-mapping-v1.json")).unwrap();
    for row in fixture["vectors"].as_array().unwrap() {
        let bytes =
            hex::decode(row["account_id"].as_str().unwrap().trim_start_matches("0x")).unwrap();
        let account = AccountId::new(bytes.try_into().unwrap());
        assert_eq!(
            format!(
                "{:#x}",
                pallet_revive::AccountId32Mapper::<Runtime>::to_address(&account)
            ),
            row["ethereum_address"].as_str().unwrap()
        );
    }
}

#[test]
fn ethereum_receive_alias_preserves_the_original_native_account_after_reaping() {
    ext().execute_with(|| {
        let account = AccountId::new([0xa7; 32]);
        let address = pallet_revive::AccountId32Mapper::<Runtime>::to_address(&account);
        Balances::set_balance(&account, 1_000);
        assert_eq!(
            pallet_revive::AccountId32Mapper::<Runtime>::to_account_id(&address),
            account
        );
        apply(tx(Some(address), vec![], 200));
        assert_eq!(Balances::free_balance(&account), 1_200);
        Balances::set_balance(&account, 0);
        assert!(!System::account_exists(&account));
        assert_eq!(
            pallet_revive::AccountId32Mapper::<Runtime>::to_account_id(&address),
            account
        );
        apply(tx(Some(address), vec![], 500));
        assert_eq!(Balances::free_balance(&account), 500 + EXISTENTIAL_DEPOSIT);
        assert_eq!(
            Balances::free_balance(
                pallet_revive::AccountId32Mapper::<Runtime>::to_fallback_account_id(&address)
            ),
            0
        );
    });
}

#[test]
fn zero_balance_business_registration_and_backfill_use_one_index() {
    use frame_support::{
        migrations::MultiStepMigrator,
        traits::{OnNewAccount, OnRuntimeUpgrade},
    };
    ext().execute_with(|| {
        let cid: publicentity::pallet::CidNumberOf<Runtime> =
            b"evm-fixture".to_vec().try_into().unwrap();
        let account = AccountId::new([0xb7; 32]);
        publicentity::AccountRegisteredCid::<Runtime>::insert(
            &account,
            publicentity::RegisteredInstitution {
                cid_number: cid,
                account_name: b"fixture".to_vec().try_into().unwrap(),
            },
        );
        let legacy = AccountId::new([0xb6; 32]);
        Balances::set_balance(&legacy, 1_000);
        let legacy_address = pallet_revive::AccountId32Mapper::<Runtime>::to_address(&legacy);
        let mut legacy_key =
            frame_support::storage::storage_prefix(b"Revive", b"OriginalAccount").to_vec();
        legacy_key.extend_from_slice(legacy_address.as_bytes());
        sp_io::storage::clear(&legacy_key); // 升级前已存在的 System 账户。 / Existing pre-upgrade System account.
        let identity_account = AccountId::new([0xb5; 32]);
        let identity_cid: identity::CidNumberBound = b"evm-identity".to_vec().try_into().unwrap();
        identity::CidByAccountId::<Runtime>::insert(&identity_account, &identity_cid);
        identity::AccountIdByCid::<Runtime>::insert(&identity_cid, &identity_account);
        let address = pallet_revive::AccountId32Mapper::<Runtime>::to_address(&account);
        assert!(!System::account_exists(&account));
        assert_ne!(
            pallet_revive::AccountId32Mapper::<Runtime>::to_account_id(&address),
            account
        );
        let issuance = Balances::total_issuance();
        crate::evm_accounts::BackfillEvmAccounts::on_runtime_upgrade();
        let cursor_key = b":citizenchain:evm-account-mapping:progress:v1";
        let first_cursor =
            sp_io::storage::get(cursor_key).expect("large genesis needs continuation");
        // 重入时，例如重新打开并继续升级，必须推进已保存的游标，而不是从 System.Account 重新开始。
        // Re-entry (e.g. reopening and continuing an upgrade) must advance the
        // saved cursor instead of starting again at System.Account.
        crate::evm_accounts::BackfillEvmAccounts::on_runtime_upgrade();
        assert_ne!(
            sp_io::storage::get(cursor_key).as_deref(),
            Some(&first_cursor[..])
        );
        let header = Header::new(
            3,
            Default::default(),
            Default::default(),
            Default::default(),
            System::digest(),
        );
        assert_eq!(
            Executive::initialize_block(&header),
            sp_runtime::ExtrinsicInclusionMode::AllExtrinsics
        );
        use frame_support::traits::{Contains, PostInherents};
        assert!(!crate::configs::RuntimeCallFilter::contains(
            &RuntimeCall::Revive(pallet_revive::Call::eth_transact { payload: vec![] })
        ));
        assert!(crate::configs::RuntimeCallFilter::contains(
            &RuntimeCall::System(frame_system::Call::remark { remark: vec![] })
        ));
        <Runtime as frame_system::Config>::PostInherents::post_inherents();
        let mut steps = 0;
        while crate::evm_accounts::BackfillEvmAccounts::ongoing() {
            let weight = crate::evm_accounts::BackfillEvmAccounts::step();
            assert!(weight.all_lte(crate::configs::RuntimeBlockWeights::get().max_block));
            steps += 1;
            assert!(steps < 10_000, "cursor must make bounded forward progress");
        }
        assert!(
            steps > 0,
            "the actual genesis account set requires bounded continuation"
        );
        assert_eq!(
            pallet_revive::AccountId32Mapper::<Runtime>::to_account_id(&address),
            account
        );
        assert_eq!(Balances::free_balance(&account), 0);
        assert_eq!(Balances::total_issuance(), issuance);
        assert_eq!(
            pallet_revive::AccountId32Mapper::<Runtime>::to_account_id(&legacy_address),
            legacy
        );
        assert_eq!(Balances::free_balance(&legacy), 1_000);
        let identity_address =
            pallet_revive::AccountId32Mapper::<Runtime>::to_address(&identity_account);
        assert_eq!(
            pallet_revive::AccountId32Mapper::<Runtime>::to_account_id(&identity_address),
            identity_account
        );
        let root = sp_io::storage::root(sp_runtime::StateVersion::V1);
        crate::evm_accounts::BackfillEvmAccounts::on_runtime_upgrade();
        assert_eq!(sp_io::storage::root(sp_runtime::StateVersion::V1), root);

        let fresh = AccountId::new([0xb8; 32]);
        privateentity::AccountRegisteredCid::<Runtime>::insert(
            &fresh,
            privateentity::RegisteredInstitution {
                cid_number: b"evm-private".to_vec().try_into().unwrap(),
                account_name: b"fixture".to_vec().try_into().unwrap(),
            },
        );
        <Runtime as privateentity::Config>::OnAccountRegistered::on_new_account(&fresh);
        let fresh_address = pallet_revive::AccountId32Mapper::<Runtime>::to_address(&fresh);
        assert_eq!(
            pallet_revive::AccountId32Mapper::<Runtime>::to_account_id(&fresh_address),
            fresh
        );
        apply(tx(Some(fresh_address), vec![], 500));
        assert_eq!(Balances::free_balance(&fresh), 500 + EXISTENTIAL_DEPOSIT);
    });
}

#[test]
fn prefunded_fallback_does_not_block_new_accounts_or_historical_backfill() {
    use frame_support::{migrations::MultiStepMigrator, traits::OnRuntimeUpgrade};
    ext().execute_with(|| {
        let source = AccountId::new([0xc6; 32]);
        Balances::set_balance(&source, 10_000);
        let account = AccountId::new([0xc7; 32]);
        let address = pallet_revive::AccountId32Mapper::<Runtime>::to_address(&account);
        let fallback =
            pallet_revive::AccountId32Mapper::<Runtime>::to_fallback_account_id(&address);
        // 任何人都可向这个原生地址入金，无需持有 E 的密钥。 / Anyone can fund this native address without possessing E's key.
        assert_ok!(Onchain::transfer_with_remark(
            RuntimeOrigin::signed(source.clone()),
            fallback.clone(),
            1_000,
            vec![].try_into().unwrap(),
        ));
        let fallback_before = System::account(&fallback);
        assert_ok!(Onchain::transfer_with_remark(
            RuntimeOrigin::signed(source.clone()),
            account.clone(),
            500,
            vec![].try_into().unwrap(),
        ));
        assert_eq!(
            pallet_revive::AccountId32Mapper::<Runtime>::to_account_id(&address),
            account
        );
        assert_eq!(System::account(&fallback), fallback_before);

        // 即使有人已向其回退地址入金，未入金的历史机构账户也必须迁移。
        // An unfunded historical institution account must also migrate even
        // when someone has previously funded its fallback.
        let legacy = AccountId::new([0xc9; 32]);
        publicentity::AccountRegisteredCid::<Runtime>::insert(
            &legacy,
            publicentity::RegisteredInstitution {
                cid_number: b"evm-prefunded".to_vec().try_into().unwrap(),
                account_name: b"fixture".to_vec().try_into().unwrap(),
            },
        );
        let legacy_address = pallet_revive::AccountId32Mapper::<Runtime>::to_address(&legacy);
        let legacy_fallback =
            pallet_revive::AccountId32Mapper::<Runtime>::to_fallback_account_id(&legacy_address);
        assert_ok!(Onchain::transfer_with_remark(
            RuntimeOrigin::signed(source),
            legacy_fallback.clone(),
            1_000,
            vec![].try_into().unwrap(),
        ));
        let legacy_fallback_before = System::account(&legacy_fallback);
        let issuance = Balances::total_issuance();
        crate::evm_accounts::BackfillEvmAccounts::on_runtime_upgrade();
        let mut steps = 0;
        while crate::evm_accounts::BackfillEvmAccounts::ongoing() {
            crate::evm_accounts::BackfillEvmAccounts::step();
            steps += 1;
            assert!(steps < 10_000, "funding a fallback cannot block migration");
        }
        assert_eq!(
            pallet_revive::AccountId32Mapper::<Runtime>::to_account_id(&legacy_address),
            legacy
        );
        assert_eq!(System::account(&legacy_fallback), legacy_fallback_before);
        assert_eq!(Balances::free_balance(&legacy), 0);
        assert_eq!(Balances::total_issuance(), issuance);
        apply(tx(Some(address), vec![], 200));
        assert_eq!(Balances::free_balance(&account), 700);
        assert_eq!(System::account(&fallback), fallback_before);
    });
}

#[test]
fn genuine_mapping_conflicts_never_reassign_the_index_or_complete_backfill() {
    ext().execute_with(|| {
        let account = AccountId::new([0xc7; 32]);
        let address = pallet_revive::AccountId32Mapper::<Runtime>::to_address(&account);
        let mut key =
            frame_support::storage::storage_prefix(b"Revive", b"OriginalAccount").to_vec();
        key.extend_from_slice(address.as_bytes());
        let other = AccountId::new([0xc8; 32]);
        sp_io::storage::set(&key, &other.encode());
        assert!(crate::evm_accounts::ensure_mapping(&account).is_err());
        assert_eq!(
            pallet_revive::AccountId32Mapper::<Runtime>::to_account_id(&address),
            other
        );

        publicentity::AccountRegisteredCid::<Runtime>::insert(
            &account,
            publicentity::RegisteredInstitution {
                cid_number: b"evm-conflict".to_vec().try_into().unwrap(),
                account_name: b"fixture".to_vec().try_into().unwrap(),
            },
        );
        let mut before_key =
            publicentity::AccountRegisteredCid::<Runtime>::hashed_key_for(&account);
        before_key.pop();
        let cursor = (1u8, Some(before_key)).encode();
        let cursor_key = b":citizenchain:evm-account-mapping:progress:v1";
        sp_io::storage::set(cursor_key, &cursor);
        use frame_support::migrations::MultiStepMigrator;
        crate::evm_accounts::BackfillEvmAccounts::step();
        assert!(crate::evm_accounts::BackfillEvmAccounts::ongoing());
        assert_eq!(
            sp_io::storage::get(cursor_key).as_deref(),
            Some(&cursor[..])
        );
        assert_eq!(
            pallet_revive::AccountId32Mapper::<Runtime>::to_account_id(&address),
            other
        );
    });
}

#[test]
fn signed_deployment_storage_logs_and_internal_call_charge_outer_transaction_once() {
    ext().execute_with(|| {
        // SSTORE(0,42)，LOG1(topic7,data42)，CALL(calldata中的地址, value0)。 / SSTORE(0,42), LOG1(topic7,data42), CALL(address in calldata, value0).
        let code = vec![
            0x60, 42, 0x60, 0, 0x55, 0x60, 42, 0x60, 0, 0x52, 0x60, 7, 0x60, 32, 0x60, 0, 0xa1,
            0x60, 0, 0x60, 0, 0x60, 0, 0x60, 0, 0x60, 0, 0x60, 0, 0x35, 0x5a, 0xf1, 0x50, 0x00,
        ];
        let child = deploy(&code);
        let parent = deploy(&code);
        System::reset_events();
        let before = Balances::free_balance(signer());
        let mut input = vec![0; 12];
        input.extend_from_slice(child.as_bytes());
        apply(tx(Some(parent), input, 0));
        let mut value = vec![0; 32];
        value[31] = 42;
        assert_eq!(
            Revive::get_storage(parent, [0; 32]).unwrap(),
            Some(value.clone())
        );
        assert_eq!(Revive::get_storage(child, [0; 32]).unwrap(), Some(value));
        assert_eq!(
            Balances::free_balance(signer()),
            before - primitives::fee_policy::calculate_onchain_fee(0)
        );
        assert_eq!(
            paid_fees(),
            vec![(signer(), primitives::fee_policy::calculate_onchain_fee(0))]
        );
        // 父、子合约分别写真实日志。 / The parent and child contracts are logged separately.
        assert_eq!(
            System::events()
                .iter()
                .filter(|event| matches!(
                    event.event,
                    RuntimeEvent::Revive(pallet_revive::Event::ContractEmitted { .. })
                ))
                .count(),
            2
        );
    });
}
#[test]
fn simulation_and_quote_are_read_only_and_ignore_resource_price_for_actual_fee() {
    ext().execute_with(|| {
        let dest = H160::repeat_byte(0x49);
        for gas in [GAS, GAS * 2] {
            let mut transaction = tx(Some(dest), vec![], 0);
            transaction.gas = Some(gas.into());
            let root = sp_io::storage::root(sp_runtime::StateVersion::V1);
            let checked = extrinsic(transaction.clone())
                .check(&frame_system::ChainContext::<Runtime>::default())
                .unwrap();
            assert_eq!(
                RuntimeNativeFee::quote(&signer(), &checked.function),
                Ok(primitives::fee_policy::calculate_onchain_fee(0))
            );
            assert_eq!(sp_io::storage::root(sp_runtime::StateVersion::V1), root);
            let result = Revive::dry_run_eth_transact(
                transaction,
                pallet_revive::DryRunConfig {
                    perform_balance_checks: Some(true),
                    ..Default::default()
                },
            );
            assert!(result.is_ok(), "{result:?}");
            assert_eq!(sp_io::storage::root(sp_runtime::StateVersion::V1), root);
        }
    });
}

#[test]
fn wallet_quotes_and_signed_transfers_cover_minimum_rounding_and_percentage_fees() {
    for (amount, fee) in [(100, 10), (10_499, 10), (10_500, 11), (100_000, 100)] {
        // 四档金额覆盖 Legacy/访问列表价格缓冲及三种合法钱包优先费。 / The four-speed amount covers Legacy/access list price buffer and three legal wallet priority fees.
        for (kind, priority) in [
            (pallet_revive::evm::TYPE_LEGACY, None),
            (pallet_revive::evm::TYPE_EIP2930, None),
            (pallet_revive::evm::TYPE_EIP1559, Some(U256::zero())),
            (pallet_revive::evm::TYPE_EIP1559, Some(U256::one())),
            (
                pallet_revive::evm::TYPE_EIP1559,
                Some(U256::from(1_000_000u64)),
            ),
            (
                pallet_revive::evm::TYPE_EIP1559,
                Some(U256::from(2_000_000_000u64)),
            ),
        ] {
            ext().execute_with(|| {
                let price = Revive::evm_base_fee();
                assert_eq!(price, U256::from(1_000_000_000u64));
                let dest = H160::repeat_byte(0x49);
                let receiver = pallet_revive::AccountId32Mapper::<Runtime>::to_account_id(&dest);
                Balances::set_balance(&receiver, EXISTENTIAL_DEPOSIT);
                let before = Balances::free_balance(signer());
                let receiver_before = Balances::free_balance(&receiver);
                let mut transaction = tx(Some(dest), vec![], amount);
                transaction.r#type = Some(kind.into());
                if kind == pallet_revive::evm::TYPE_EIP1559 {
                    transaction.gas_price = None;
                    transaction.max_fee_per_gas = Some(price * U256::from(2));
                    transaction.max_priority_fee_per_gas = priority;
                } else {
                    transaction.gas_price = Some(price + U256::one());
                }
                // 钱包增加 gas 缓冲或费用上限不能改变业务费或产生第二次扣费。 / Adding gas buffer or cost ceiling to the wallet cannot change the business fee or generate a second deduction.
                transaction.gas = transaction.gas.map(|gas| gas * U256::from(2));
                let root = sp_io::storage::root(sp_runtime::StateVersion::V1);
                let quote =
                    Revive::dry_run_eth_transact(transaction.clone(), Default::default()).unwrap();
                assert!(
                    U256::from(quote.eth_gas) * price
                        >= U256::from(fee)
                            * U256::from(primitives::core_const::NATIVE_TO_ETH_RATIO)
                );
                assert_eq!(sp_io::storage::root(sp_runtime::StateVersion::V1), root);
                System::reset_events();
                apply(transaction);
                assert_eq!(Balances::free_balance(signer()), before - amount - fee);
                assert_eq!(Balances::free_balance(&receiver), receiver_before + amount);
                assert_eq!(paid_fees(), vec![(signer(), fee)]);
                assert_eq!(System::account_nonce(signer()), 1);
            });
        }
    }
}

#[test]
fn wallet_price_priority_and_signed_fee_limits_reject_before_charging() {
    ext().execute_with(|| {
        let price = Revive::evm_base_fee();
        for variant in 0..4 {
            let mut transaction = tx(Some(H160::repeat_byte(0x49)), vec![], 10_500);
            match variant {
                0 => transaction.gas_price = Some(price - U256::one()),
                1 | 2 => {
                    transaction.r#type = Some(pallet_revive::evm::TYPE_EIP1559.into());
                    transaction.gas_price = None;
                    transaction.max_fee_per_gas = Some(if variant == 1 {
                        price - U256::one()
                    } else {
                        price
                    });
                    transaction.max_priority_fee_per_gas = Some(if variant == 2 {
                        price + U256::one()
                    } else {
                        U256::zero()
                    });
                }
                _ => transaction.gas = Some((fee_gas(10_500) - 1).into()),
            }
            let root = sp_io::storage::root(sp_runtime::StateVersion::V1);
            assert!(
                apply_checked(extrinsic(transaction)).is_err(),
                "无效费用参数 {variant}"
            );
            assert_eq!(sp_io::storage::root(sp_runtime::StateVersion::V1), root);
            assert_eq!(System::account_nonce(signer()), 0);
            assert!(paid_fees().is_empty());
        }
    });
}

#[test]
fn revert_and_out_of_gas_roll_back_value_storage_and_keep_one_original_fee() {
    for (code, expected) in [
        (
            vec![0x60, 42, 0x60, 0, 0x55, 0x60, 0, 0x60, 0, 0xfd],
            pallet_revive::Error::<Runtime>::ContractReverted,
        ),
        (
            vec![0x5b, 0x60, 0, 0x56],
            pallet_revive::Error::<Runtime>::OutOfGas,
        ),
    ] {
        ext().execute_with(|| {
                let dest = deploy(&code);
                let before = Balances::free_balance(signer());
                let contract_before = Balances::free_balance(pallet_revive::AccountId32Mapper::<Runtime>::to_account_id(&dest));
                let storage_before = Revive::get_storage(dest,[0;32]).unwrap();
                let shares = fee_accounts().map(|account| Balances::free_balance(account));
                System::reset_events();
                let transaction = tx(Some(dest),vec![],20_000);
                apply(transaction);
                let fee = primitives::fee_policy::calculate_onchain_fee(20_000);
                assert_eq!(Balances::free_balance(signer()),before-fee);
                assert_eq!(Balances::free_balance(pallet_revive::AccountId32Mapper::<Runtime>::to_account_id(&dest)),contract_before);
                assert_eq!(Revive::get_storage(dest,[0;32]).unwrap(),storage_before);
                assert_eq!(paid_fees(),vec![(signer(),fee)]);
                assert_eq!(fee_accounts().map(|account| Balances::free_balance(account)),[shares[0]+16,shares[1]+2,shares[2]+2]);
                let expected: sp_runtime::DispatchError = expected.into();
                assert!(System::events().iter().any(|event| matches!(
                    event.event, RuntimeEvent::Revive(pallet_revive::Event::EthExtrinsicRevert { dispatch_error }) if dispatch_error == expected
                )));
            });
    }
}
#[test]
fn wrong_chain_fractional_amount_replay_forged_origin_and_payment_failure_are_rejected() {
    ext().execute_with(|| {
        let dest = H160::repeat_byte(0x49);
        for variant in 0..4 {
            let mut transaction = tx(Some(dest), vec![], 0);
            match variant {
                0 => transaction.chain_id = Some(1.into()),
                1 => transaction.value = Some(U256::one()),
                2 => {
                    transaction.to = Some(pallet_revive::RUNTIME_PALLETS_ADDR);
                    transaction.input = pallet_revive::evm::Bytes(
                        RuntimeCall::System(frame_system::Call::remark { remark: vec![] }).encode(),
                    )
                    .into();
                }
                _ => transaction.gas = Some(U256::MAX),
            }
            let root = sp_io::storage::root(sp_runtime::StateVersion::V1);
            assert!(apply_checked(extrinsic(transaction)).is_err());
            assert_eq!(sp_io::storage::root(sp_runtime::StateVersion::V1), root);
        }
        let transaction = tx(Some(dest), vec![], 0);
        let replay = extrinsic(transaction.clone());
        apply(transaction);
        let root = sp_io::storage::root(sp_runtime::StateVersion::V1);
        assert_eq!(apply_checked(replay), Err(InvalidTransaction::Stale.into()));
        assert_eq!(sp_io::storage::root(sp_runtime::StateVersion::V1), root);
        let checked = extrinsic(tx(Some(dest), vec![], 0))
            .check(&frame_system::ChainContext::<Runtime>::default())
            .unwrap();
        assert!(checked
            .function
            .clone()
            .dispatch(RuntimeOrigin::signed(signer()))
            .is_err());
        Balances::set_balance(&signer(), EXISTENTIAL_DEPOSIT);
        let root = sp_io::storage::root(sp_runtime::StateVersion::V1);
        assert!(apply_checked(extrinsic(tx(Some(dest), vec![], 0))).is_err());
        assert_eq!(sp_io::storage::root(sp_runtime::StateVersion::V1), root);
    });
}
#[test]
fn runtime_integrity_and_actual_space_meter_enforce_finite_limits() {
    use frame_support::traits::Hooks;
    ext().execute_with(|| {
        <Revive as Hooks<BlockNumber>>::integrity_test();
        // 循环发空日志：计算预算充足，真实空间预算仍必须终止执行并回滚日志。 / Circular empty log: The calculation budget is sufficient, and the real space budget must still terminate the execution and roll back the log.
        let dest = deploy(&[0x5b, 0x60, 0, 0x60, 0, 0xa0, 0x60, 0, 0x56]);
        let root = sp_io::storage::root(sp_runtime::StateVersion::V1);
        let result = Revive::bare_call(
            RuntimeOrigin::signed(signer()),
            dest,
            U256::zero(),
            pallet_revive::TransactionLimits::WeightAndDeposit {
                weight_limit: Weight::from_parts(
                    RuntimeBlockWeights::get().max_block.ref_time() / 2,
                    100_000,
                ),
                deposit_limit: 0,
            },
            vec![],
            &pallet_revive::ExecConfig::new_substrate_tx().with_dry_run(Default::default()),
        );
        assert_eq!(
            result.result,
            Err(pallet_revive::Error::<Runtime>::OutOfGas.into())
        );
        assert!(result.weight_consumed.proof_size() > 50_000);
        assert_eq!(sp_io::storage::root(sp_runtime::StateVersion::V1), root);
    });
}
