//! 费率上限及批次载荷基准。十个调用的本机实测使用相同的签名和账本夹具。
use crate::{
    Call, Config, Debit, Item, MaxL2FeeRateBp, Pallet, Recipient,
    batch_item::{batch_signing_hash, debit_hash},
};
use frame_benchmarking::v2::*;
use frame_system::RawOrigin;

#[benchmarks]
mod benchmarks {
    use super::*;
    #[benchmark]
    fn max_fee() {
        #[extrinsic_call]
        _(RawOrigin::Root, 10);
        assert_eq!(MaxL2FeeRateBp::<T>::get(), 10);
    }
    // 名册和钱包验证使用机构共用实现，此处测量登记专用原文逐席位编码与摘要。
    #[benchmark]
    fn registration_payload(n: Linear<2, 256>) {
        let wallet = account("initiator", 0, 0);
        let payload = crate::batch_item::registration_payload(
            T::Hash::default(),
            b"GD001-SCB05-000000001-2026",
            b"LR",
            &wallet,
            b"12D3KooW12345678901234567890123456789012345678",
            b"offbank.example",
            9944,
            crate::solvency::MIN_CAPITAL,
            [1; 32],
            600,
            1u32,
        );
        let mut last = [0; 32];
        #[block]
        {
            for i in 0..n {
                let seat = crate::ConfigurationSigner {
                    role: entitybase::roles::ROLE_CODE_SYSTEM_ADMINISTRATOR.to_vec(),
                    person: i.to_le_bytes().to_vec(),
                };
                let message = crate::batch_item::approval_message(&payload, &seat);
                last = core::hint::black_box(crate::batch_item::management_digest(&message));
            }
        }
        assert_ne!(last, [0; 32]);
    }

    #[benchmark]
    fn exit_approval(n: Linear<2, 256>) {
        let wallet: sp_runtime::AccountId32 = account("initiator", 0, 0);
        let node = crate::OffbankNodeInfo {
            peer_id: b"12D3KooW12345678901234567890123456789012345678"
                .to_vec()
                .try_into()
                .unwrap(),
            rpc_domain: b"offbank.example".to_vec().try_into().unwrap(),
            rpc_port: 9944,
            registered_at: 1u32,
            registrar_account_id: wallet.clone(),
        };
        let payload = crate::batch_item::exit_payload(
            T::Hash::default(),
            b"GD001-SFGF0-123456789-2026",
            b"LR",
            &wallet,
            &node,
            [3; 32],
            &account("source", 0, 0),
            &account("main", 0, 0),
            crate::solvency::MIN_CAPITAL,
            [1; 32],
            600,
            1u32,
        );
        let mut last = [0; 32];
        #[block]
        {
            for i in 0..n {
                let seat = crate::ConfigurationSigner {
                    role: entitybase::roles::ROLE_CODE_SYSTEM_ADMINISTRATOR.to_vec(),
                    person: i.to_le_bytes().to_vec(),
                };
                last = core::hint::black_box(crate::batch_item::management_digest(
                    &crate::batch_item::approval_message(&payload, &seat),
                ));
            }
        }
        assert_ne!(last, [0; 32]);
    }

    // 正式 Runtime 提供完整 ML-DSA-65 证明，密钥派生和夹具签署不计入验签成本。
    #[benchmark]
    fn operator_signature() {
        use crate::OperatorVerifier;
        let digest = [0x42u8; 32];
        let (account, proof) = T::OperatorVerifier::benchmark_proof(&digest);
        let valid;
        #[block]
        {
            valid = core::hint::black_box(T::OperatorVerifier::verify(&account, &digest, &proof));
        }
        assert!(valid);
    }

    #[benchmark]
    fn payment_authorization(n: Linear<1, 128>) {
        use crate::OperatorVerifier;
        use codec::Encode;
        use frame_support::traits::Time;
        use qr_protocol::sign::mandate::OffbankPay;
        let bank: crate::InstitutionCidNumber = b"GD001-SFGF3-665544817-2026".to_vec().try_into().unwrap();
        let source: sp_runtime::AccountId32 = account("reserve", 0, 0);
        let (payer, _) = T::OperatorVerifier::benchmark_proof(&[0; 32]);
        let recipient: sp_runtime::AccountId32 = account("recipient", 0, 0);
        let genesis: [u8;32] = frame_system::Pallet::<T>::block_hash(
            frame_system::pallet_prelude::BlockNumberFor::<T>::default()).as_ref().try_into().unwrap();
        let expires = T::Clock::now().saturating_add(60_000);
        let registration_id = [7;32];
        crate::RegistrationId::<T>::insert(&bank, registration_id);
        crate::Accounts::<T>::insert(&bank, &payer, crate::Account::default());
        crate::Accounts::<T>::insert(&bank, &recipient, crate::Account::default());
        let proofs: sp_std::vec::Vec<_> = (1..=n).map(|index| {
            let original = account("deposit", index, 0);
            crate::deposit::credit_wallet::<T>(&bank, &payer, &original, 101).unwrap();
            let mut request_id = [0;32];
            request_id[..4].copy_from_slice(&index.to_le_bytes());
            let payment = OffbankPay {
                genesis_hash: genesis, offbank_cid: bank.to_vec(), payer_account_id: payer.clone().into(),
                recipient_offbank_cid: bank.to_vec(), recipient_account_id: recipient.clone().into(),
                amount: 100, max_fee: 1, request_id, valid_until_ms: expires, registration_id, expires_at_ms: expires,
            };
            let (_, signature) = T::OperatorVerifier::benchmark_proof(&payment.digest());
            crate::PaymentProof { request_id, mandate: false, payload: payment.encode().try_into().unwrap(),
                signature, debits: sp_std::vec![Debit { source: original, amount:100, fee:1 }].try_into().unwrap() }
        }).collect();
        let result;
        #[block]
        {
            result = crate::settlement::authorized::<T>(&bank, &source, &proofs, 1);
        }
        assert_eq!(result.unwrap().1.len(), n as usize);
    }

    #[benchmark]
    fn batch_signature_payload(n: Linear<1, 256>) {
        let offbank: crate::InstitutionCidNumber =
            b"GD001-SCB05-000000001-2026".to_vec().try_into().unwrap();
        let role = b"OFFBANK_OPERATOR".to_vec().try_into().unwrap();
        let who = account("offbank", 0, 0);
        let items = (0..n)
            .map(|i| Item {
                recipient_subject: Recipient::Institution(offbank.clone()),
                recipient_account_id: account("pay", i, 0),
                amount: 1000,
                fee: 1,
            })
            .collect::<sp_std::vec::Vec<_>>();
        let hash = T::Hash::default();
        let mut debits = (0..n.min(crate::batch_item::MAX_DEBITS)).map(|i| Debit {
            source: account("deposit", i, 0),
            amount: 1000,
            fee: 1,
        }).collect::<sp_std::vec::Vec<_>>();
        debits.sort_by(|a,b| a.source.cmp(&b.source));
        let output;
        #[block]
        {
            output = core::hint::black_box(batch_signing_hash::<T>(
                T::Hash::default(),
                &offbank,
                &role,
                &who,
                1,
                &hash,
                &items,
                debit_hash(&debits),
            ));
        }
        assert_ne!(
            output,
            batch_signing_hash::<T>(T::Hash::default(), &offbank, &role, &who, 2, &hash, &items, debit_hash(&debits))
        );
    }
    impl_benchmark_test_suite!(Pallet, crate::tests::new_test_ext(), crate::tests::Test);
}
