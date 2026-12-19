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

#[test]
fn a_personal_receipt_must_match_the_cid_and_credited_address() {
    let cid = "CN220-NATP5-198805200-2026";
    let address = crate::access::personal_pay_account(cid.as_bytes()).unwrap();
    let mut payment = Payment {
        payer_account_id: [1; 32],
        recipient_account_id: address,
        recipient_subject: RecipientSubject::Person(cid.as_bytes().to_vec().try_into().unwrap()),
        credited_account_id: Some(address),
        amount: 500,
        attempts: 1,
        block_number: 13,
        status: PaymentStatus::Paid { fee: 10 },
    };
    assert_eq!(super::personal_owner(&payment).unwrap(), Some(cid));
    let receipt = super::receipt([3; 32], 0, payment.clone()).unwrap();
    assert_eq!(receipt.recipient, crate::chain::hex_id(&address));
    assert_eq!(receipt.status, "paid");

    payment.credited_account_id = Some([2; 32]);
    assert!(super::receipt([3; 32], 0, payment.clone()).is_err());
    payment.recipient_account_id = [2; 32];
    assert!(super::personal_owner(&payment).is_err());
    payment.recipient_account_id = address;
    payment.credited_account_id = None;
    payment.status = PaymentStatus::Failed { reason: Failure::InsufficientFunds };
    assert_eq!(super::receipt([3; 32], 0, payment.clone()).unwrap().status, "failed");
    payment.recipient_subject = RecipientSubject::Person(b"CN220-CTZN2-198805200-2026".to_vec().try_into().unwrap());
    assert!(super::personal_owner(&payment).is_err());
}

#[test]
fn old_receipt_cursor_restarts_and_current_cursor_resumes() {
    assert_eq!(super::next_height(None).unwrap(), 0);
    assert_eq!(super::next_height(Some((10, 1))).unwrap(), 0);
    assert_eq!(super::next_height(Some((10, super::INDEX_VERSION))).unwrap(), 11);
    assert!(super::next_height(Some((10, super::INDEX_VERSION + 1))).is_err());
}

#[test]
fn runtime_exposes_the_personal_receipt_storage_and_event() {
    use codec::{Decode, Encode};
    let raw = runtime::Runtime::metadata().encode();
    let metadata = subxt::Metadata::decode(&mut raw.as_slice()).unwrap();
    assert!(super::chain::receipts_available(&metadata));
}
