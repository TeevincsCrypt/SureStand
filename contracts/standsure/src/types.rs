use soroban_sdk::{contracterror, contracttype, Address};

/// `Created -> Funded -> Bonded -> Active -> Repaid | Defaulted`.
/// Any state before `Active` can also move to `Cancelled`.
/// No other transition exists.
#[contracttype]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u32)]
pub enum LoanState {
    Created = 0,
    Funded = 1,
    Bonded = 2,
    Active = 3,
    Repaid = 4,
    Defaulted = 5,
    Cancelled = 6,
}

/// The public record of one loan. It is kept after the loan closes.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Loan {
    pub id: u64,
    pub lender: Address,
    pub borrower: Address,
    pub guarantor: Address,
    /// Stellar Asset Contract of the token used for the loan and the bond.
    pub token: Address,
    pub amount: i128,
    /// The most the guarantor may lock.
    pub bond_cap: i128,
    /// What the guarantor locked. Kept as history after the bond is paid out.
    pub bond: i128,
    /// What the borrower repaid. Guarantee payouts are not counted here.
    pub repaid: i128,
    /// Unix seconds. The guarantee is callable only when ledger time is later.
    pub due_date: u64,
    pub state: LoanState,
    pub guarantee_called: bool,
    /// What the lender received from the bond.
    pub guarantee_paid: i128,
}

#[contracttype]
#[derive(Clone)]
pub enum DataKey {
    NextId,
    Loan(u64),
}

#[contracterror]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u32)]
pub enum Error {
    LoanNotFound = 1,
    /// Zero or negative loan amount, bond cap, bond or repayment.
    InvalidAmount = 2,
    DueDateNotInFuture = 3,
    PartiesNotDistinct = 4,
    /// The loan is not in the state this action needs.
    WrongState = 5,
    BondAboveCap = 6,
    RepaymentAboveUnpaid = 7,
    /// The guarantee was called on or before the due date.
    NotOverdue = 8,
    Overflow = 9,
    /// Only the lender, borrower or guarantor can cancel.
    NotAParty = 10,
}
