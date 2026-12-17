//! 验证转账地址预检及多签详情的字段和属主保持。 / Verify the pre-checking of the transfer address and the field of the multi-sign details and the main maintenance.

use crate::signing::{build_propose_transfer_sign_request, build_safety_fund_call_data};

#[test]
fn institution_transfer_entry_points_validate_ethereum_before_accessing_rpc() {
    let signer = format!("0x{}", "11".repeat(32));
    let source = format!("0x{}", "22".repeat(32));
    let cid = "CHN-ORG-001";
    let role = "COMMITTEE_MEMBER";
    for (address, expected) in [
        ("0x1234", "十六进制账户地址须为 64 位原生账户或 0x 加 40 位以太坊地址"),
        (
            "0x5AAeb6053F3E94C9b9A09f33669435E7Ef1BeAed",
            "以太坊地址大小写校验和无效",
        ),
    ] {
        let transfer_error =
            build_propose_transfer_sign_request(&signer, cid, role, &source, address, 2.0, "")
                .err()
                .expect("普通机构转账应拒绝无效以太坊地址");
        assert_eq!(transfer_error, expected);
        let safety_error = build_safety_fund_call_data(cid, role, &source, address, 2.0, "")
            .expect_err("安全基金签名和提交应拒绝无效以太坊地址");
        assert_eq!(safety_error, expected);
    }
}
