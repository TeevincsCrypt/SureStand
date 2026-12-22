//! One event per step. The loan ID is always a topic, so a loan's history can
//! be filtered on its own.
use soroban_sdk::{contractevent, Address};

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LoanCreated {
    #[topic]
    pub loan_id: u64,
    pub lender: Address,
    pub borrower: Address,
    pub guarantor: Address,
    pub token: Address,
    pub amount: i128,
    pub bond_cap: i128,
    pub due_date: u64,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LoanFunded {
    #[topic]
    pub loan_id: u64,
    pub lender: Address,
    pub amount: i128,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BondLocked {
    #[topic]
    pub loan_id: u64,
    pub guarantor: Address,
    pub bond: i128,
    pub bond_cap: i128,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LoanAccepted {
    #[topic]
    pub loan_id: u64,
    pub borrower: Address,
    pub amount: i128,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RepaymentMade {
    #[topic]
    pub loan_id: u64,
    pub borrower: Address,
    pub amount: i128,
    pub total_repaid: i128,
    pub unpaid: i128,
}

/// The loan ended before the borrower accepted, and everyone was refunded.
#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LoanCancelled {
    #[topic]
    pub loan_id: u64,
    pub cancelled_by: Address,
    pub returned_to_lender: i128,
    pub returned_to_guarantor: i128,
}

/// The loan was repaid in full and the whole bond went back.
#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BondReleased {
    #[topic]
    pub loan_id: u64,
    pub guarantor: Address,
    pub amount: i128,
}

/// The borrower defaulted. `paid_to_lender + returned_to_guarantor` is the bond.
#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct GuaranteeCalled {
    #[topic]
    pub loan_id: u64,
    pub lender: Address,
    pub guarantor: Address,
    pub unpaid: i128,
    pub paid_to_lender: i128,
    pub returned_to_guarantor: i128,
}
