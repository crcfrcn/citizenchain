//! 费率上限及批次载荷基准。十个调用的本机实测使用相同的签名和账本夹具。
use crate::{
    Call, Config, Item, MaxL2FeeRateBp, Pallet, Recipient, batch_item::batch_signing_hash,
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
            ));
        }
        assert_ne!(
            output,
            batch_signing_hash::<T>(T::Hash::default(), &offbank, &role, &who, 2, &hash, &items)
        );
    }
    impl_benchmark_test_suite!(Pallet, crate::tests::new_test_ext(), crate::tests::Test);
}
