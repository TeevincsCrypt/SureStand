//! StandSure: a capped guarantor bond for loans.
//!
//! A guarantor, who is neither the lender nor the borrower, locks a bond up to
//! a cap. The bond is untouched while the borrower repays. If the loan goes
//! overdue the lender can take `min(unpaid, bond)`, and the rest goes back to
//! the guarantor.
#![no_std]

mod events;
mod types;

#[cfg(test)]
mod test;

use events::{
    BondLocked, BondReleased, GuaranteeCalled, LoanAccepted, LoanCancelled, LoanCreated,
    LoanFunded, RepaymentMade,
};
use soroban_sdk::{contract, contractimpl, token::TokenClient, Address, Env};
pub use types::{DataKey, Error, Loan, LoanState};

/// Ledgers close about every 5 seconds.
const DAY_IN_LEDGERS: u32 = 17_280;
/// Every write keeps the record live for about 120 days. After that it is
/// archived, not deleted, and can be restored.
const TTL_THRESHOLD: u32 = 60 * DAY_IN_LEDGERS;
const TTL_EXTEND_TO: u32 = 120 * DAY_IN_LEDGERS;

#[contract]
pub struct StandSure;

#[contractimpl]
impl StandSure {
    /// Lender records the terms. Moves no money. Returns the loan ID.
    #[allow(clippy::too_many_arguments)]
    pub fn create_loan(
        env: Env,
        lender: Address,
        borrower: Address,
        guarantor: Address,
        token: Address,
        amount: i128,
        bond_cap: i128,
        due_date: u64,
    ) -> Result<u64, Error> {
        lender.require_auth();
        if amount <= 0 || bond_cap <= 0 {
            return Err(Error::InvalidAmount);
        }
        if due_date <= env.ledger().timestamp() {
            return Err(Error::DueDateNotInFuture);
        }
        if lender == borrower || lender == guarantor || borrower == guarantor {
            return Err(Error::PartiesNotDistinct);
        }

        let id = next_id(&env)?;
        let loan = Loan {
            id,
            lender,
            borrower,
            guarantor,
            token,
            amount,
            bond_cap,
            bond: 0,
            repaid: 0,
            due_date,
            state: LoanState::Created,
            guarantee_called: false,
            guarantee_paid: 0,
        };
        save(&env, &loan);
        LoanCreated {
            loan_id: id,
            lender: loan.lender,
            borrower: loan.borrower,
            guarantor: loan.guarantor,
            token: loan.token,
            amount,
            bond_cap,
            due_date,
        }
        .publish(&env);
        Ok(id)
    }

    /// Lender moves the loan amount into the contract.
    pub fn fund_loan(env: Env, loan_id: u64) -> Result<(), Error> {
        let mut loan = load(&env, loan_id)?;
        loan.lender.require_auth();
        expect_state(&loan, LoanState::Created)?;

        loan.state = LoanState::Funded;
        save(&env, &loan);
        pull(&env, &loan, &loan.lender, loan.amount);
        LoanFunded {
            loan_id,
            lender: loan.lender,
            amount: loan.amount,
        }
        .publish(&env);
        Ok(())
    }

    /// Guarantor locks a bond of their own money, no larger than the cap.
    pub fn lock_bond(env: Env, loan_id: u64, amount: i128) -> Result<(), Error> {
        let mut loan = load(&env, loan_id)?;
        loan.guarantor.require_auth();
        expect_state(&loan, LoanState::Funded)?;
        if amount <= 0 {
            return Err(Error::InvalidAmount);
        }
        if amount > loan.bond_cap {
            return Err(Error::BondAboveCap);
        }

        loan.bond = amount;
        loan.state = LoanState::Bonded;
        save(&env, &loan);
        pull(&env, &loan, &loan.guarantor, amount);
        BondLocked {
            loan_id,
            guarantor: loan.guarantor,
            bond: amount,
            bond_cap: loan.bond_cap,
        }
        .publish(&env);
        Ok(())
    }

    /// Borrower accepts and receives the loan amount.
    pub fn accept_loan(env: Env, loan_id: u64) -> Result<(), Error> {
        let mut loan = load(&env, loan_id)?;
        loan.borrower.require_auth();
        expect_state(&loan, LoanState::Bonded)?;

        loan.state = LoanState::Active;
        save(&env, &loan);
        pay_out(&env, &loan, &loan.borrower, loan.amount);
        LoanAccepted {
            loan_id,
            borrower: loan.borrower,
            amount: loan.amount,
        }
        .publish(&env);
        Ok(())
    }

    /// Any of the three parties ends the loan before the borrower accepts it.
    /// The loan amount goes back to the lender and the bond to the guarantor,
    /// so nobody's money can be trapped by a party who stops responding.
    pub fn cancel_loan(env: Env, caller: Address, loan_id: u64) -> Result<(), Error> {
        caller.require_auth();
        let mut loan = load(&env, loan_id)?;
        if caller != loan.lender && caller != loan.borrower && caller != loan.guarantor {
            return Err(Error::NotAParty);
        }
        let (to_lender, to_guarantor) = match loan.state {
            LoanState::Created => (0, 0),
            LoanState::Funded => (loan.amount, 0),
            LoanState::Bonded => (loan.amount, loan.bond),
            _ => return Err(Error::WrongState),
        };

        loan.state = LoanState::Cancelled;
        save(&env, &loan);
        if to_lender > 0 {
            pay_out(&env, &loan, &loan.lender, to_lender);
        }
        if to_guarantor > 0 {
            pay_out(&env, &loan, &loan.guarantor, to_guarantor);
        }
        LoanCancelled {
            loan_id,
            cancelled_by: caller,
            returned_to_lender: to_lender,
            returned_to_guarantor: to_guarantor,
        }
        .publish(&env);
        Ok(())
    }

    /// Borrower repays the lender directly. Overpayment is rejected. The final
    /// repayment sends the whole bond back to the guarantor. A late repayment
    /// is accepted until the lender calls the guarantee.
    pub fn repay(env: Env, loan_id: u64, amount: i128) -> Result<(), Error> {
        let mut loan = load(&env, loan_id)?;
        loan.borrower.require_auth();
        expect_state(&loan, LoanState::Active)?;
        if amount <= 0 {
            return Err(Error::InvalidAmount);
        }
        let unpaid_before = unpaid(&loan)?;
        if amount > unpaid_before {
            return Err(Error::RepaymentAboveUnpaid);
        }

        loan.repaid = loan.repaid.checked_add(amount).ok_or(Error::Overflow)?;
        let unpaid_after = unpaid(&loan)?;
        if unpaid_after == 0 {
            loan.state = LoanState::Repaid;
        }
        save(&env, &loan);

        TokenClient::new(&env, &loan.token).transfer(&loan.borrower, &loan.lender, &amount);
        RepaymentMade {
            loan_id,
            borrower: loan.borrower.clone(),
            amount,
            total_repaid: loan.repaid,
            unpaid: unpaid_after,
        }
        .publish(&env);

        if unpaid_after == 0 {
            pay_out(&env, &loan, &loan.guarantor, loan.bond);
            BondReleased {
                loan_id,
                guarantor: loan.guarantor,
                amount: loan.bond,
            }
            .publish(&env);
        }
        Ok(())
    }

    /// Lender calls the guarantee on an overdue loan. Pays the lender
    /// `min(unpaid, bond)` and returns the rest to the guarantor. Returns the
    /// amount paid to the lender.
    pub fn call_guarantee(env: Env, loan_id: u64) -> Result<i128, Error> {
        let mut loan = load(&env, loan_id)?;
        loan.lender.require_auth();
        expect_state(&loan, LoanState::Active)?;
        if env.ledger().timestamp() <= loan.due_date {
            return Err(Error::NotOverdue);
        }

        let unpaid = unpaid(&loan)?;
        let payout = unpaid.min(loan.bond);
        let returned = loan.bond.checked_sub(payout).ok_or(Error::Overflow)?;

        loan.state = LoanState::Defaulted;
        loan.guarantee_called = true;
        loan.guarantee_paid = payout;
        save(&env, &loan);

        pay_out(&env, &loan, &loan.lender, payout);
        if returned > 0 {
            pay_out(&env, &loan, &loan.guarantor, returned);
        }
        GuaranteeCalled {
            loan_id,
            lender: loan.lender,
            guarantor: loan.guarantor,
            unpaid,
            paid_to_lender: payout,
            returned_to_guarantor: returned,
        }
        .publish(&env);
        Ok(payout)
    }

    /// Read-only: the full public record of a loan.
    pub fn get_loan(env: Env, loan_id: u64) -> Result<Loan, Error> {
        load(&env, loan_id)
    }
}

fn next_id(env: &Env) -> Result<u64, Error> {
    let storage = env.storage().instance();
    let id: u64 = storage.get(&DataKey::NextId).unwrap_or(1);
    let next = id.checked_add(1).ok_or(Error::Overflow)?;
    storage.set(&DataKey::NextId, &next);
    Ok(id)
}

fn load(env: &Env, loan_id: u64) -> Result<Loan, Error> {
    env.storage()
        .persistent()
        .get(&DataKey::Loan(loan_id))
        .ok_or(Error::LoanNotFound)
}

fn save(env: &Env, loan: &Loan) {
    let key = DataKey::Loan(loan.id);
    let storage = env.storage();
    storage.persistent().set(&key, loan);
    storage
        .persistent()
        .extend_ttl(&key, TTL_THRESHOLD, TTL_EXTEND_TO);
    storage.instance().extend_ttl(TTL_THRESHOLD, TTL_EXTEND_TO);
}

fn expect_state(loan: &Loan, state: LoanState) -> Result<(), Error> {
    if loan.state != state {
        return Err(Error::WrongState);
    }
    Ok(())
}

fn unpaid(loan: &Loan) -> Result<i128, Error> {
    loan.amount.checked_sub(loan.repaid).ok_or(Error::Overflow)
}

/// Moves tokens from a party, who has authorized this call, into the contract.
fn pull(env: &Env, loan: &Loan, from: &Address, amount: i128) {
    TokenClient::new(env, &loan.token).transfer(from, env.current_contract_address(), &amount);
}

/// Moves tokens held by the contract to a party.
fn pay_out(env: &Env, loan: &Loan, to: &Address, amount: i128) {
    TokenClient::new(env, &loan.token).transfer(&env.current_contract_address(), to, &amount);
}
