use super::*;
use events::*;
use soroban_sdk::{
    testutils::{Address as _, Events as _, Ledger, MockAuth, MockAuthInvoke},
    token::{StellarAssetClient, TokenClient},
    Event as _, IntoVal, Val, Vec,
};

const NOW: u64 = 1_800_000_000;
const DUE: u64 = NOW + 1_000;
const LOAN: i128 = 1_000;
const CAP: i128 = 600;
const START: i128 = 5_000;

struct Setup {
    env: Env,
    contract: Address,
    client: StandSureClient<'static>,
    token: TokenClient<'static>,
    lender: Address,
    borrower: Address,
    guarantor: Address,
}

/// Balances of (lender, borrower, guarantor, contract).
type Balances = (i128, i128, i128, i128);

impl Setup {
    fn new() -> Self {
        let env = Env::default();
        env.mock_all_auths();
        env.ledger().set_timestamp(NOW);
        let contract = env.register(StandSure, ());
        let sac = env.register_stellar_asset_contract_v2(Address::generate(&env));
        let s = Setup {
            client: StandSureClient::new(&env, &contract),
            token: TokenClient::new(&env, &sac.address()),
            lender: Address::generate(&env),
            borrower: Address::generate(&env),
            guarantor: Address::generate(&env),
            contract,
            env,
        };
        let mint = StellarAssetClient::new(&s.env, &sac.address());
        for who in [&s.lender, &s.borrower, &s.guarantor] {
            mint.mint(who, &START);
        }
        s
    }

    fn create(&self) -> u64 {
        self.client.create_loan(
            &self.lender,
            &self.borrower,
            &self.guarantor,
            &self.token.address,
            &LOAN,
            &CAP,
            &DUE,
        )
    }

    fn try_create(
        &self,
        borrower: &Address,
        guarantor: &Address,
        amount: i128,
        cap: i128,
        due: u64,
    ) -> Error {
        self.client
            .try_create_loan(
                &self.lender,
                borrower,
                guarantor,
                &self.token.address,
                &amount,
                &cap,
                &due,
            )
            .unwrap_err()
            .unwrap()
    }

    fn funded(&self) -> u64 {
        let id = self.create();
        self.client.fund_loan(&id);
        id
    }

    fn bonded(&self, bond: i128) -> u64 {
        let id = self.funded();
        self.client.lock_bond(&id, &bond);
        id
    }

    fn active(&self, bond: i128) -> u64 {
        let id = self.bonded(bond);
        self.client.accept_loan(&id);
        id
    }

    fn pass_due_date(&self) {
        self.env.ledger().set_timestamp(DUE + 1);
    }

    fn balances(&self) -> Balances {
        (
            self.token.balance(&self.lender),
            self.token.balance(&self.borrower),
            self.token.balance(&self.guarantor),
            self.token.balance(&self.contract),
        )
    }

    /// Nothing is left in the contract and no token was created or lost.
    fn assert_conserved(&self) {
        let (l, b, g, c) = self.balances();
        assert_eq!(c, 0);
        assert_eq!(l + b + g, 3 * START);
    }

    /// Replaces mocked auth with one real signer for one call, token
    /// transfer included, so `require_auth` decides the outcome.
    fn sign_only(&self, who: &Address, func: &'static str, args: Vec<Val>, pulls: Option<i128>) {
        let transfer = pulls.map(|amount| MockAuthInvoke {
            contract: &self.token.address,
            fn_name: "transfer",
            args: (who, &self.contract, amount).into_val(&self.env),
            sub_invokes: &[],
        });
        self.env.mock_auths(&[MockAuth {
            address: who,
            invoke: &MockAuthInvoke {
                contract: &self.contract,
                fn_name: func,
                args,
                sub_invokes: transfer.as_slice(),
            },
        }]);
    }
}

/// Asserts a call was refused by the host's auth check, not a contract error.
macro_rules! assert_unauthorized {
    ($call:expr) => {
        let error = $call.unwrap_err().unwrap_err();
        assert_eq!(error, soroban_sdk::InvokeError::Abort);
    };
}

macro_rules! assert_error {
    ($call:expr, $error:expr) => {
        assert_eq!($call.unwrap_err().unwrap(), $error)
    };
}

// ---------- outcomes ----------

#[test]
fn repaid_in_full_returns_whole_bond() {
    let s = Setup::new();
    let id = s.funded();
    assert_eq!(s.balances(), (START - LOAN, START, START, LOAN));
    s.client.lock_bond(&id, &CAP);
    assert_eq!(s.balances(), (START - LOAN, START, START - CAP, LOAN + CAP));
    s.client.accept_loan(&id);
    assert_eq!(s.balances(), (START - LOAN, START + LOAN, START - CAP, CAP));

    s.client.repay(&id, &400);
    // A repayment goes straight to the lender and leaves the bond alone.
    assert_eq!(s.balances(), (START - 600, START + 600, START - CAP, CAP));
    assert_eq!(s.client.get_loan(&id).state, LoanState::Active);

    s.client.repay(&id, &600);
    assert_eq!(s.balances(), (START, START, START, 0));
    let loan = s.client.get_loan(&id);
    assert_eq!(loan.state, LoanState::Repaid);
    assert_eq!((loan.repaid, loan.bond), (LOAN, CAP));
    assert!(!loan.guarantee_called);
    s.assert_conserved();
}

#[test]
fn default_after_partial_repayment_pays_only_unpaid() {
    let s = Setup::new();
    let id = s.active(CAP);
    s.client.repay(&id, &700);
    s.pass_due_date();

    assert_eq!(s.client.call_guarantee(&id), 300);

    // Lender is whole. Guarantor lost 300 of the 600 bond.
    assert_eq!(s.balances(), (START, START + 300, START - 300, 0));
    let loan = s.client.get_loan(&id);
    assert_eq!(loan.state, LoanState::Defaulted);
    assert!(loan.guarantee_called);
    assert_eq!((loan.repaid, loan.guarantee_paid), (700, 300));
    s.assert_conserved();
}

#[test]
fn default_with_unpaid_above_bond_pays_only_bond() {
    let s = Setup::new();
    let id = s.active(CAP);
    s.client.repay(&id, &100);
    s.pass_due_date();

    assert_eq!(s.client.call_guarantee(&id), CAP);

    // 900 was unpaid; the lender takes 600 and carries the other 300.
    assert_eq!(s.balances(), (START - 300, START + 900, START - CAP, 0));
    s.assert_conserved();
}

#[test]
fn default_with_unpaid_equal_to_bond_uses_exactly_the_bond() {
    let s = Setup::new();
    let id = s.active(CAP);
    s.client.repay(&id, &(LOAN - CAP));
    s.pass_due_date();
    assert_eq!(s.client.call_guarantee(&id), CAP);
    assert_eq!(s.balances(), (START, START + CAP, START - CAP, 0));
    s.assert_conserved();
}

#[test]
fn late_full_repayment_before_the_call_still_frees_the_bond() {
    let s = Setup::new();
    let id = s.active(CAP);
    s.pass_due_date();
    s.client.repay(&id, &LOAN);
    assert_eq!(s.balances(), (START, START, START, 0));
    assert_error!(s.client.try_call_guarantee(&id), Error::WrongState);
}

#[test]
fn payout_is_capped_and_tokens_conserved_for_many_amounts() {
    for bond in [1, 250, CAP] {
        for repaid in [0, 1, 399, 400, 401, 750, 999] {
            let s = Setup::new();
            let id = s.active(bond);
            if repaid > 0 {
                s.client.repay(&id, &repaid);
            }
            s.pass_due_date();
            let payout = s.client.call_guarantee(&id);

            assert_eq!(payout, (LOAN - repaid).min(bond));
            assert_eq!(s.token.balance(&s.guarantor), START - payout);
            assert_eq!(s.token.balance(&s.lender), START - LOAN + repaid + payout);
            s.assert_conserved();
        }
    }
}

#[test]
fn loans_do_not_share_money() {
    let s = Setup::new();
    let first = s.active(CAP);
    let second = s.active(200);
    assert_eq!((first, second), (1, 2));
    s.pass_due_date();
    s.client.call_guarantee(&second);
    // The first loan's bond is still held, whole.
    assert_eq!(s.token.balance(&s.contract), CAP);
    s.client.repay(&first, &LOAN);
    s.assert_conserved();
}

// ---------- cancelling ----------

#[test]
fn any_party_can_cancel_before_acceptance_and_everyone_is_refunded() {
    let start = (START, START, START, 0);
    for stage in 0..3 {
        for who in 0..3 {
            let s = Setup::new();
            let id = match stage {
                0 => s.create(),
                1 => s.funded(),
                _ => s.bonded(CAP),
            };
            let caller = [&s.lender, &s.borrower, &s.guarantor][who];
            // The caller's signature alone is enough.
            s.sign_only(caller, "cancel_loan", (caller, id).into_val(&s.env), None);
            s.client.cancel_loan(caller, &id);

            assert_eq!(s.balances(), start);
            let loan = s.client.get_loan(&id);
            assert_eq!(loan.state, LoanState::Cancelled);
            assert!(!loan.guarantee_called);
        }
    }
}

#[test]
fn cancelling_leaves_other_loans_alone() {
    let s = Setup::new();
    let kept = s.active(CAP);
    let cancelled = s.bonded(200);
    s.client.cancel_loan(&s.guarantor, &cancelled);
    assert_eq!(s.token.balance(&s.contract), CAP);
    s.client.repay(&kept, &LOAN);
    s.assert_conserved();
}

#[test]
fn outsiders_cannot_cancel() {
    let s = Setup::new();
    let id = s.bonded(CAP);
    let before = s.balances();
    let stranger = Address::generate(&s.env);
    assert_error!(s.client.try_cancel_loan(&stranger, &id), Error::NotAParty);

    // Naming a party without their signature does not work either.
    let args = (&s.lender, id).into_val(&s.env);
    s.sign_only(&stranger, "cancel_loan", args, None);
    assert_unauthorized!(s.client.try_cancel_loan(&s.lender, &id));
    assert_eq!(s.balances(), before);
}

// ---------- due date ----------

#[test]
fn guarantee_cannot_be_called_until_after_the_due_date() {
    let s = Setup::new();
    let id = s.active(CAP);
    let before = s.balances();
    assert_error!(s.client.try_call_guarantee(&id), Error::NotOverdue);
    s.env.ledger().set_timestamp(DUE);
    assert_error!(s.client.try_call_guarantee(&id), Error::NotOverdue);
    assert_eq!(s.balances(), before);
    s.pass_due_date();
    assert_eq!(s.client.call_guarantee(&id), CAP);
}

// ---------- amounts and terms ----------

#[test]
fn create_rejects_bad_terms() {
    let s = Setup::new();
    let (b, g) = (&s.borrower, &s.guarantor);
    assert_eq!(s.try_create(b, g, 0, CAP, DUE), Error::InvalidAmount);
    assert_eq!(s.try_create(b, g, -1, CAP, DUE), Error::InvalidAmount);
    assert_eq!(s.try_create(b, g, LOAN, 0, DUE), Error::InvalidAmount);
    assert_eq!(
        s.try_create(b, g, LOAN, CAP, NOW),
        Error::DueDateNotInFuture
    );
    let same = Error::PartiesNotDistinct;
    assert_eq!(s.try_create(b, b, LOAN, CAP, DUE), same);
    assert_eq!(s.try_create(&s.lender, g, LOAN, CAP, DUE), same);
    assert_eq!(s.try_create(b, &s.lender, LOAN, CAP, DUE), same);
}

#[test]
fn bond_must_be_positive_and_within_cap() {
    let s = Setup::new();
    let id = s.funded();
    assert_error!(s.client.try_lock_bond(&id, &0), Error::InvalidAmount);
    assert_error!(s.client.try_lock_bond(&id, &-5), Error::InvalidAmount);
    assert_error!(s.client.try_lock_bond(&id, &(CAP + 1)), Error::BondAboveCap);
    assert_eq!(s.token.balance(&s.guarantor), START);
    s.client.lock_bond(&id, &CAP);
}

#[test]
fn repayment_must_be_positive_and_within_unpaid() {
    let s = Setup::new();
    let id = s.active(CAP);
    assert_error!(s.client.try_repay(&id, &0), Error::InvalidAmount);
    assert_error!(s.client.try_repay(&id, &-5), Error::InvalidAmount);
    s.client.repay(&id, &400);
    assert_error!(s.client.try_repay(&id, &601), Error::RepaymentAboveUnpaid);
    assert_eq!(s.client.get_loan(&id).repaid, 400);
}

#[test]
fn unknown_loan_is_rejected() {
    let s = Setup::new();
    assert_error!(s.client.try_get_loan(&99), Error::LoanNotFound);
    assert_error!(s.client.try_fund_loan(&99), Error::LoanNotFound);
}

// ---------- authorization ----------
// Each test shows the wrong signer refused, then the right signer accepted
// with the same setup, so the refusal can only be about who signed.

#[test]
fn only_the_lender_can_create() {
    let s = Setup::new();
    let args = (
        &s.lender,
        &s.borrower,
        &s.guarantor,
        &s.token.address,
        LOAN,
        CAP,
        DUE,
    );
    let create = || {
        s.client.try_create_loan(
            &s.lender,
            &s.borrower,
            &s.guarantor,
            &s.token.address,
            &LOAN,
            &CAP,
            &DUE,
        )
    };
    s.sign_only(&s.borrower, "create_loan", args.into_val(&s.env), None);
    assert_unauthorized!(create());
    s.sign_only(&s.lender, "create_loan", args.into_val(&s.env), None);
    assert!(create().is_ok());
}

#[test]
fn only_the_lender_can_fund() {
    let s = Setup::new();
    let id = s.create();
    let args: Vec<Val> = (id,).into_val(&s.env);
    s.sign_only(&s.borrower, "fund_loan", args.clone(), Some(LOAN));
    assert_unauthorized!(s.client.try_fund_loan(&id));
    s.sign_only(&s.lender, "fund_loan", args, Some(LOAN));
    s.client.fund_loan(&id);
}

#[test]
fn only_the_guarantor_can_lock_the_bond() {
    let s = Setup::new();
    let id = s.funded();
    let args: Vec<Val> = (id, CAP).into_val(&s.env);
    for wrong in [&s.lender, &s.borrower] {
        s.sign_only(wrong, "lock_bond", args.clone(), Some(CAP));
        assert_unauthorized!(s.client.try_lock_bond(&id, &CAP));
    }
    s.sign_only(&s.guarantor, "lock_bond", args, Some(CAP));
    s.client.lock_bond(&id, &CAP);
}

#[test]
fn only_the_borrower_can_accept() {
    let s = Setup::new();
    let id = s.bonded(CAP);
    let args: Vec<Val> = (id,).into_val(&s.env);
    for wrong in [&s.lender, &s.guarantor] {
        s.sign_only(wrong, "accept_loan", args.clone(), None);
        assert_unauthorized!(s.client.try_accept_loan(&id));
    }
    s.sign_only(&s.borrower, "accept_loan", args, None);
    s.client.accept_loan(&id);
}

#[test]
fn only_the_borrower_can_repay() {
    let s = Setup::new();
    let id = s.active(CAP);
    let args: Vec<Val> = (id, 100i128).into_val(&s.env);
    for wrong in [&s.lender, &s.guarantor] {
        s.sign_only(wrong, "repay", args.clone(), None);
        assert_unauthorized!(s.client.try_repay(&id, &100));
    }
    s.env.mock_auths(&[MockAuth {
        address: &s.borrower,
        invoke: &MockAuthInvoke {
            contract: &s.contract,
            fn_name: "repay",
            args,
            sub_invokes: &[MockAuthInvoke {
                contract: &s.token.address,
                fn_name: "transfer",
                args: (&s.borrower, &s.lender, 100i128).into_val(&s.env),
                sub_invokes: &[],
            }],
        },
    }]);
    s.client.repay(&id, &100);
}

#[test]
fn only_the_lender_can_call_the_guarantee() {
    let s = Setup::new();
    let id = s.active(CAP);
    s.pass_due_date();
    let before = s.balances();
    let args: Vec<Val> = (id,).into_val(&s.env);
    let stranger = Address::generate(&s.env);
    for wrong in [&s.borrower, &s.guarantor, &stranger] {
        s.sign_only(wrong, "call_guarantee", args.clone(), None);
        assert_unauthorized!(s.client.try_call_guarantee(&id));
    }
    assert_eq!(s.balances(), before);
    s.sign_only(&s.lender, "call_guarantee", args, None);
    assert_eq!(s.client.call_guarantee(&id), CAP);
}

// ---------- states ----------

/// Tries every action except the allowed ones and expects `WrongState`.
fn assert_only_allowed(s: &Setup, id: u64, allowed: &[&str]) {
    let c = &s.client;
    let before = (c.get_loan(&id), s.balances());
    if !allowed.contains(&"fund") {
        assert_error!(c.try_fund_loan(&id), Error::WrongState);
    }
    if !allowed.contains(&"lock") {
        assert_error!(c.try_lock_bond(&id, &1), Error::WrongState);
    }
    if !allowed.contains(&"accept") {
        assert_error!(c.try_accept_loan(&id), Error::WrongState);
    }
    if !allowed.contains(&"repay") {
        assert_error!(c.try_repay(&id, &1), Error::WrongState);
    }
    if !allowed.contains(&"call") {
        assert_error!(c.try_call_guarantee(&id), Error::WrongState);
    }
    if !allowed.contains(&"cancel") {
        for party in [&s.lender, &s.borrower, &s.guarantor] {
            assert_error!(c.try_cancel_loan(party, &id), Error::WrongState);
        }
    }
    assert_eq!((c.get_loan(&id), s.balances()), before);
}

#[test]
fn each_state_allows_only_its_own_actions() {
    let s = Setup::new();
    let id = s.create();
    assert_only_allowed(&s, id, &["fund", "cancel"]);
    s.client.fund_loan(&id);
    assert_only_allowed(&s, id, &["lock", "cancel"]);
    s.client.lock_bond(&id, &CAP);
    assert_only_allowed(&s, id, &["accept", "cancel"]);
    s.client.accept_loan(&id);
    assert_only_allowed(&s, id, &["repay", "call"]);

    let defaulted = s.active(CAP);
    s.client.repay(&id, &LOAN);
    s.pass_due_date();
    assert_only_allowed(&s, id, &[]);
    s.client.call_guarantee(&defaulted);
    assert_only_allowed(&s, defaulted, &[]);

    s.env.ledger().set_timestamp(NOW);
    let cancelled = s.create();
    s.client.cancel_loan(&s.lender, &cancelled);
    assert_only_allowed(&s, cancelled, &[]);
}

// ---------- events ----------

#[test]
fn every_step_emits_its_event() {
    let s = Setup::new();
    // `all()` holds the events of the latest call only.
    let last = |expected: soroban_sdk::xdr::ContractEvent| {
        let events = s.env.events().all().filter_by_contract(&s.contract);
        assert_eq!(events, [expected]);
    };
    let id = s.create();
    let created = LoanCreated {
        loan_id: id,
        lender: s.lender.clone(),
        borrower: s.borrower.clone(),
        guarantor: s.guarantor.clone(),
        token: s.token.address.clone(),
        amount: LOAN,
        bond_cap: CAP,
        due_date: DUE,
    };
    last(created.to_xdr(&s.env, &s.contract));

    s.client.fund_loan(&id);
    let funded = LoanFunded {
        loan_id: id,
        lender: s.lender.clone(),
        amount: LOAN,
    };
    last(funded.to_xdr(&s.env, &s.contract));

    s.client.lock_bond(&id, &500);
    let locked = BondLocked {
        loan_id: id,
        guarantor: s.guarantor.clone(),
        bond: 500,
        bond_cap: CAP,
    };
    last(locked.to_xdr(&s.env, &s.contract));

    s.client.accept_loan(&id);
    let accepted = LoanAccepted {
        loan_id: id,
        borrower: s.borrower.clone(),
        amount: LOAN,
    };
    last(accepted.to_xdr(&s.env, &s.contract));

    s.client.repay(&id, &LOAN);
    let repaid = RepaymentMade {
        loan_id: id,
        borrower: s.borrower.clone(),
        amount: LOAN,
        total_repaid: LOAN,
        unpaid: 0,
    };
    let released = BondReleased {
        loan_id: id,
        guarantor: s.guarantor.clone(),
        amount: 500,
    };
    assert_eq!(
        s.env.events().all().filter_by_contract(&s.contract),
        [
            repaid.to_xdr(&s.env, &s.contract),
            released.to_xdr(&s.env, &s.contract)
        ]
    );

    let id = s.active(CAP);
    s.client.repay(&id, &700);
    s.pass_due_date();
    s.client.call_guarantee(&id);
    let called = GuaranteeCalled {
        loan_id: id,
        lender: s.lender.clone(),
        guarantor: s.guarantor.clone(),
        unpaid: 300,
        paid_to_lender: 300,
        returned_to_guarantor: 300,
    };
    last(called.to_xdr(&s.env, &s.contract));

    s.env.ledger().set_timestamp(NOW);
    let id = s.bonded(CAP);
    s.client.cancel_loan(&s.borrower, &id);
    let cancelled = LoanCancelled {
        loan_id: id,
        cancelled_by: s.borrower.clone(),
        returned_to_lender: LOAN,
        returned_to_guarantor: CAP,
    };
    last(cancelled.to_xdr(&s.env, &s.contract));
}
