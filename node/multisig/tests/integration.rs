//! 验证工作台付款复用正确地址预检和机构账源。

use crate::signing::governance_transfer;
use genesis::cid::country::country_cb::COUNTRY_CB;

#[test]
fn governance_transfer_validates_ethereum_before_accessing_rpc() {
    let cid = COUNTRY_CB[0].cid_number;
    for kind in ["transfer", "safety_fund", "reconciliation_fund"] {
        for (address, expected) in [
            ("0x1234", "十六进制账户地址须为 64 位原生账户或 0x 加 40 位以太坊地址"),
            ("0x5AAeb6053F3E94C9b9A09f33669435E7Ef1BeAed", "以太坊地址大小写校验和无效"),
        ] {
            assert_eq!(
                governance_transfer(cid, "ACCOUNT_ADMINISTRATOR", kind, address, 200, "")
                    .expect_err("无效地址须在 RPC 前拒绝"),
                expected
            );
        }
    }
}


#[test]
fn archived_native_payment_keeps_its_named_source_and_fund_stays_exact() {
    use crate::signing::reserve_confirmation_source;
    use entitybase::payment::{InstitutionPayment, InstitutionPaymentKind};
    use genesis::cid::{code::{NRC, PRC}, country::country_cb::SAFETY_FUND_ACCOUNT};
    let mut payment = InstitutionPayment {
        institution: COUNTRY_CB[0].cid_number.as_bytes().to_vec().try_into().unwrap(),
        kind: InstitutionPaymentKind::Native, source: [77; 32], recipient: [13; 32], amount: 123,
        remark: b"archive".to_vec().try_into().unwrap(),
    };
    assert!(reserve_confirmation_source(NRC, &payment));
    assert!(reserve_confirmation_source(PRC, &payment));
    payment.kind = InstitutionPaymentKind::SafetyFund;
    assert!(!reserve_confirmation_source(NRC, &payment));
    payment.source = SAFETY_FUND_ACCOUNT;
    assert!(reserve_confirmation_source(NRC, &payment));
    assert!(!reserve_confirmation_source(PRC, &payment));
}
