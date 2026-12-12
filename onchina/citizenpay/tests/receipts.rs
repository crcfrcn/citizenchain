use citizenpay::{Failure, Payment, PaymentStatus, RecipientSubject};

#[test]
fn a_retry_does_not_claim_that_funds_arrived() {
    let payment = Payment {
        payer_account_id: [1; 32],
        recipient_account_id: [2; 32],
        recipient_subject: RecipientSubject::Institution(
            b"LN001-FRG0G-000000001-2026".to_vec().try_into().unwrap(),
        ),
        credited_account_id: None,
        amount: u128::MAX,
        attempts: 1,
        block_number: 13,
        status: PaymentStatus::Retrying {
            reason: Failure::InsufficientFunds,
            next_attempt_block: 15,
        },
    };
    let receipt = super::receipt([3; 32], 0, payment).unwrap();
    assert_eq!(receipt.status, "retrying");
    assert_eq!(receipt.next_attempt_block.as_deref(), Some("15"));
    assert_eq!(receipt.period, "0");
    assert_eq!(receipt.amount, u128::MAX.to_string());
    assert_eq!(receipt.fee, None);
}
