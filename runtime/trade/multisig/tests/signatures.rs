use super::*;
use entitybase::payment::{InstitutionPaymentKind, PaymentRemark};
use frame_support::{assert_noop, assert_ok, derive_impl};
use sp_runtime::{BuildStorage, DispatchError, DispatchResult};

type Block = frame_system::mocking::MockBlock<Test>;

frame_support::construct_runtime!(
    pub enum Test {
        System: frame_system,
        Balances: pallet_balances,
        Payments: crate,
    }
);

#[derive_impl(frame_system::config_preludes::TestDefaultConfig)]
impl frame_system::Config for Test {
    type Block = Block;
    type AccountData = pallet_balances::AccountData<u128>;
}

#[derive_impl(pallet_balances::config_preludes::TestDefaultConfig)]
impl pallet_balances::Config for Test {
    type Balance = u128;
    type ExistentialDeposit = frame_support::traits::ConstU128<1>;
    type AccountStore = System;
}

std::thread_local! {
    static MEMBERS: std::cell::RefCell<alloc::vec::Vec<(u8, u8)>> = std::cell::RefCell::new(alloc::vec![]);
}

pub struct Policy;

fn person(number: u8) -> CidNumber {
    CidNumber::truncate_from(alloc::vec![number])
}

impl InstitutionPaymentPolicy<u64> for Policy {
    fn person(who: &u64) -> Option<CidNumber> {
        match who {
            1..=4 => Some(person(*who as u8)),
            11 => Some(person(1)),
            _ => None,
        }
    }

    fn roster(institution: &CidNumber) -> alloc::vec::Vec<(CidNumber, [u8; 32])> {
        if institution != &person(90) {
            return alloc::vec![];
        }
        MEMBERS.with(|members| {
            members
                .borrow()
                .iter()
                .map(|(id, rev)| (person(*id), [*rev; 32]))
                .collect()
        })
    }

    fn source_revision(_: &InstitutionPayment<u64>) -> Option<[u8; 32]> { Some([1; 32]) }

    fn check(payment: &InstitutionPayment<u64>) -> DispatchResult {
        ensure!(
            payment.source == 90 && payment.institution == person(90),
            DispatchError::Other("different institution")
        );
        Ok(())
    }

    fn execute(_: u128, payment: &InstitutionPayment<u64>) -> Result<(u64, u128), DispatchError> {
        <Balances as Currency<u64>>::transfer(
            &payment.source,
            &payment.recipient,
            payment.amount,
            frame_support::traits::ExistenceRequirement::KeepAlive,
        )?;
        Ok((payment.source, 0))
    }
}

impl Config for Test {
    type RuntimeEvent = RuntimeEvent;
    type Currency = Balances;
    type PaymentPolicy = Policy;
    #[cfg(feature = "runtime-benchmarks")]
    type BenchmarkSetup = Policy;
}

#[cfg(feature = "runtime-benchmarks")]
impl BenchmarkSetup<u64> for Policy {
    fn payment() -> (alloc::vec::Vec<u64>, InstitutionPayment<u64>) {
        MEMBERS.with(|members| *members.borrow_mut() = alloc::vec![(1, 1), (2, 1), (3, 1)]);
        System::set_block_number(1);
        let _ = Balances::deposit_creating(&90, 100);
        (alloc::vec![1, 2, 3], payment())
    }
}

fn with_members(count: u8, run: impl FnOnce()) {
    MEMBERS.with(|members| *members.borrow_mut() = (1..=count).map(|id| (id, 1)).collect());
    let mut ext: sp_io::TestExternalities = frame_system::GenesisConfig::<Test>::default()
        .build_storage()
        .unwrap()
        .into();
    ext.execute_with(|| {
        System::set_block_number(1);
        let _ = Balances::deposit_creating(&90, 100);
        run();
    });
}

fn payment() -> InstitutionPayment<u64> {
    InstitutionPayment {
        kind: InstitutionPaymentKind::Native,
        institution: person(90),
        source: 90,
        recipient: 91,
        amount: 50,
        remark: PaymentRemark::default(),
    }
}

#[test]
fn four_members_require_three_distinct_persons_and_exact_payment() {
    with_members(4, || {
        assert_ok!(Payments::start_payment(RuntimeOrigin::signed(1), payment()));
        assert_noop!(
            Payments::sign_payment(RuntimeOrigin::signed(11), FIRST_PAYMENT_ID, payment()),
            Error::<Test>::AlreadySigned
        );
        assert_noop!(
            Payments::sign_payment(
                RuntimeOrigin::signed(2),
                FIRST_PAYMENT_ID,
                InstitutionPayment {
                    recipient: 92,
                    ..payment()
                }
            ),
            Error::<Test>::PaymentMismatch
        );
        assert_ok!(Payments::sign_payment(
            RuntimeOrigin::signed(2),
            FIRST_PAYMENT_ID,
            payment()
        ));
        assert_eq!(Balances::free_balance(91), 0);
        assert_ok!(Payments::sign_payment(
            RuntimeOrigin::signed(3),
            FIRST_PAYMENT_ID,
            payment()
        ));
        assert_eq!(Balances::free_balance(91), 50);
        assert_noop!(
            Payments::sign_payment(RuntimeOrigin::signed(4), FIRST_PAYMENT_ID, payment()),
            Error::<Test>::AlreadyExecuted
        );
    });
}

#[test]
fn vacancies_and_reappointments_cannot_lower_or_reuse_quorum() {
    with_members(2, || {
        assert_noop!(
            Payments::start_payment(RuntimeOrigin::signed(1), payment()),
            Error::<Test>::TooFewAccountAdministrators
        );
        MEMBERS.with(|members| members.borrow_mut().push((3, 1)));
        assert_ok!(Payments::start_payment(RuntimeOrigin::signed(1), payment()));
        MEMBERS.with(|members| members.borrow_mut()[0] = (1, 2));
        assert_noop!(
            Payments::sign_payment(RuntimeOrigin::signed(2), FIRST_PAYMENT_ID, payment()),
            Error::<Test>::RosterChanged
        );
        System::set_block_number(1 + u64::from(DEFAULT_LIFETIME));
        assert_noop!(
            Payments::sign_payment(RuntimeOrigin::signed(2), FIRST_PAYMENT_ID, payment()),
            Error::<Test>::InvalidExpiry
        );
        assert_eq!(Balances::free_balance(91), 0);
    });
}

#[test]
fn failed_settlement_does_not_consume_the_last_signature() {
    with_members(3, || {
        let intent = InstitutionPayment {
            amount: 120,
            ..payment()
        };
        assert_ok!(Payments::start_payment(
            RuntimeOrigin::signed(1),
            intent.clone()
        ));
        assert!(
            Payments::sign_payment(RuntimeOrigin::signed(2), FIRST_PAYMENT_ID, intent.clone())
                .is_err()
        );
        assert_eq!(
            TransferRequests::<Test>::get(person(90), FIRST_PAYMENT_ID)
                .unwrap()
                .signers
                .len(),
            1
        );
        let _ = Balances::deposit_creating(&90, 50);
        assert_ok!(Payments::sign_payment(
            RuntimeOrigin::signed(2),
            FIRST_PAYMENT_ID,
            intent
        ));
        assert_eq!(Balances::free_balance(91), 120);
    });
}


#[test]
fn clearing_payment_requires_the_same_registration_and_distinct_people() {
    with_members(3, || {
        let mut p = payment();
        p.kind = entitybase::payment::InstitutionPaymentKind::OffbankWithdrawal {
            registration_id: [1; 32],
        };
        assert_ok!(Payments::start_payment(RuntimeOrigin::signed(1), p.clone()));
        assert_noop!(
            Payments::sign_payment(RuntimeOrigin::signed(11), FIRST_PAYMENT_ID, p.clone()),
            Error::<Test>::AlreadySigned
        );
        let mut changed = p.clone();
        changed.kind = entitybase::payment::InstitutionPaymentKind::OffbankWithdrawal {
            registration_id: [2; 32],
        };
        assert_noop!(
            Payments::sign_payment(RuntimeOrigin::signed(2), FIRST_PAYMENT_ID, changed),
            Error::<Test>::PaymentMismatch
        );
        assert_ok!(Payments::sign_payment(
            RuntimeOrigin::signed(2),
            FIRST_PAYMENT_ID,
            p.clone()
        ));
        assert_noop!(
            Payments::sign_payment(RuntimeOrigin::signed(3), FIRST_PAYMENT_ID, p),
            Error::<Test>::AlreadyExecuted
        );
    });
}
