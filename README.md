# StandSure

**StandSure lets a guarantor back a loan with a capped bond. They get it all back if the borrower repays, and if the borrower defaults, the lender can take only the unpaid balance, up to the bond.**

It is one Soroban contract, running on Stellar testnet. [Open the live page](https://standsure.vercel.app) to look up any loan, or run every case yourself with one command (needs Node.js 22.12 or later):

```sh
git clone https://github.com/TeevincsCrypt/SureStand.git && cd SureStand
npm run demo
```

## What it does

In Nigeria, co-operatives, employers and lenders often ask for a guarantor before they give a loan. If the borrower defaults, the guarantor can be held liable, sometimes for more than they expected, and there is rarely a clear record of what was promised.

StandSure puts that guarantee on-chain:

- The lender proposes the most the guarantor can bond, and the guarantor chooses how much to lock, up to that cap. They can never lose more than they locked.
- If the borrower repays, the whole bond goes back to the guarantor.
- If the loan goes overdue, the lender receives `min(unpaid balance, bond)`, and the rest of the bond goes back to the guarantor.
- Every loan keeps a public record of who guaranteed what, how much was repaid and whether the guarantee was called.

## Why this isn't escrow

Escrow holds one party's money until the other party delivers. StandSure does something else:

| | Escrow | StandSure |
| --- | --- | --- |
| Whose money is locked? | One of the two sides of the deal | A **third party's**: the guarantor is neither lender nor borrower |
| What happens when things go well? | The locked money is paid to the other side | The bond is **never touched** and goes back to its owner |
| When is it used? | On delivery, the normal outcome | **Only if the borrower defaults** |
| How much is paid? | Usually the full amount | Only the **unpaid balance**, never more than the bond |
| What about the rest? | Usually nothing is left | It goes **back to the guarantor** |

The contract also holds the loan amount for a short time, between the lender funding it and the borrower accepting it. The bond is separate from that money and stays locked for the life of the loan.

## Who it's for

- **Lenders**, especially co-operatives, employers and small lenders that rely on personal guarantees. They get a guarantee that is already funded.
- **Guarantors** who want a fixed limit on what they can lose, and proof of what they agreed to.
- **Borrowers** who need a guarantor to get a loan, and can ask for a limited commitment.

## How it works

```mermaid
stateDiagram-v2
    [*] --> Created: create_loan (lender)
    Created --> Funded: fund_loan (lender)
    Funded --> Bonded: lock_bond (guarantor)
    Bonded --> Active: accept_loan (borrower)
    Active --> Active: repay part (borrower)
    Active --> Repaid: repay the rest (borrower)
    Active --> Defaulted: call_guarantee (lender, after the due date)
    Created --> Cancelled: cancel_loan (any party)
    Funded --> Cancelled: cancel_loan (any party)
    Bonded --> Cancelled: cancel_loan (any party)
    Repaid --> [*]
    Defaulted --> [*]
    Cancelled --> [*]
```

| Function | Who signs | What moves |
| --- | --- | --- |
| `create_loan(lender, borrower, guarantor, token, amount, bond_cap, due_date)` | Lender | Nothing. Returns the loan ID |
| `fund_loan(loan_id)` | Lender | Loan amount: lender → contract |
| `lock_bond(loan_id, amount)` | Guarantor | Bond, up to the cap: guarantor → contract |
| `accept_loan(loan_id)` | Borrower | Loan amount: contract → borrower |
| `cancel_loan(caller, loan_id)` | Lender, borrower or guarantor, before acceptance | Loan amount: contract → lender. Bond: contract → guarantor |
| `repay(loan_id, amount)` | Borrower | Repayment: borrower → lender. The last one also returns the whole bond to the guarantor |
| `call_guarantee(loan_id)` | Lender, after the due date | `min(unpaid, bond)`: contract → lender. The rest: contract → guarantor |
| `get_loan(loan_id)` | Nobody | Nothing. Returns the public record |

Rules worth knowing:

- Any action in the wrong state fails with `WrongState`.
- Until the borrower accepts, any of the three parties can cancel, and everyone gets their own money back. Nobody's money can be trapped by someone who stops responding. After acceptance, nobody can cancel.
- A repayment larger than the unpaid balance is rejected, not partly accepted.
- "Overdue" means the ledger timestamp is strictly later than the due date.
- A borrower can still repay after the due date, until the lender calls the guarantee.
- If the bond doesn't cover the unpaid balance, the lender carries the difference. The contract doesn't pursue the borrower for it.

**Where Stellar is used:** the Soroban contract enforces the rules, the [Stellar Asset Contract](https://developers.stellar.org/docs/tokens/stellar-asset-contract) moves the money, `require_auth` makes each party sign their own actions, contract events record every step, and the ledger timestamp decides what is overdue.

### Contract errors

| Code | Name | Code | Name |
| --- | --- | --- | --- |
| 1 | `LoanNotFound` | 6 | `BondAboveCap` |
| 2 | `InvalidAmount` | 7 | `RepaymentAboveUnpaid` |
| 3 | `DueDateNotInFuture` | 8 | `NotOverdue` |
| 4 | `PartiesNotDistinct` | 9 | `Overflow` |
| 5 | `WrongState` | 10 | `NotAParty` |

A call signed by the wrong party is stopped by the Soroban host itself, with `Error(Auth, InvalidAction)`.

## On-chain references

Everything below is on **Stellar testnet**.

- **Contract ID:** [`CBEQQQHJ53DDVVSXDGKLUXEVCDY35ANYPWXU7Y3B4DVOZA4GDXVMUEC4`](https://stellar.expert/explorer/testnet/contract/CBEQQQHJ53DDVVSXDGKLUXEVCDY35ANYPWXU7Y3B4DVOZA4GDXVMUEC4)
- **Deployed in:** [`16a6c1b5…68887d62`](https://stellar.expert/explorer/testnet/tx/16a6c1b5e2295e7e517e0c616f4f0bad4c0926d3b48babbfe9530b2768887d62)
- **Wasm hash:** `1d94a05f2759a77357b9b37f09dd48fcf8d086c78f808fb9615d18bad61d79d3` (`npm run build` prints the same hash with the pinned Rust version and Stellar CLI 30.1.0, so you can match this source to the deployed contract)

| Case | Loan | What happened | Transaction | Status |
| --- | --- | --- | --- | --- |
| 1. Repaid in full | 1 | The final repayment also returns the whole 600 bond to the guarantor | [`c193ac74…1a8c04c2`](https://stellar.expert/explorer/testnet/tx/c193ac7414b7039208c0b2678e9be8ad1a84e9ed60a41b52faf6dfd01a8c04c2) | Succeeded |
| 2. Default after partial repayment | 2 | 700 of 1,000 repaid. The lender gets the unpaid 300, and the guarantor gets the other 300 back | [`855cad75…3a43202b`](https://stellar.expert/explorer/testnet/tx/855cad755817200efa83f91f6a1fc757a3417ab971d294afb93668fc3a43202b) | Succeeded |
| 3. Default with more unpaid than the bond | 3 | 100 of 1,000 repaid. 900 is unpaid, but the lender gets only the 600 bond | [`a5046e46…f2fce039`](https://stellar.expert/explorer/testnet/tx/a5046e46cdb29925e68ecda579a2aa4bd52d0ae17a38ee0eb7ac28e7f2fce039) | Succeeded |
| 4. Rejected: before the due date | 2 | The lender calls too early. Contract error 8, `NotOverdue` | [`995b4327…caedc5be`](https://stellar.expert/explorer/testnet/tx/995b4327ba543f609813d60cd977474fe2c8f294a50db6d6eb0d3e01caedc5be) | Failed, as intended |
| 5. Rejected: not the lender | 3 | An outsider calls after the due date. `Error(Auth, InvalidAction)` | [`b895fcd2…1118d2d2`](https://stellar.expert/explorer/testnet/tx/b895fcd2b417ababfac982868c6feb4ba45a32341a6e2af167d5097d1118d2d2) | Failed, as intended |
| Extra: cancelled before acceptance | 4 | The guarantor cancels. The lender gets the 1,000 back and the guarantor gets the 600 bond back | [`771190da…9cc9487f`](https://stellar.expert/explorer/testnet/tx/771190da4ae1c88a5c3fada16b63aea63574dd130d809f41df7006bc9cc9487f) | Succeeded |

Loans are for 1,000 TNGN with a bond of 600. The [full output of this run](docs/demo-output.txt) has every other transaction, all balances and each loan record. TNGN is a test token (see [What's mocked](#whats-mocked-or-unfinished)).

## How to run

### Prerequisites

| To do this | You need |
| --- | --- |
| Run the demo | [Node.js](https://nodejs.org) 22.12 or later |
| Run the tests | [Rust](https://rustup.rs) through `rustup`, which installs the pinned version by itself, and a C compiler/linker |
| Build and deploy your own copy | Both of the above, and the [Stellar CLI](https://developers.stellar.org/docs/build/smart-contracts/getting-started/setup#install-the-stellar-cli) 30 or later |

### Run the demo

```sh
npm run demo
```

That is the only step. It installs the one dependency (the Stellar JavaScript SDK), makes throwaway testnet accounts, funds them with friendbot, issues a test token, and runs all five cases, plus a cancelled loan, against the contract above. It takes about four minutes and needs no keys. For every case it prints the loan record, the balances before and after, and a link to each transaction. It stops with an error if any balance is not what it should be.

To look up any loan's public record later:

```sh
npm run loan -- 2
```

### The web page

[https://standsure.vercel.app](https://standsure.vercel.app) shows how the bond is split and reads loan records straight from testnet. It is read-only and never asks for a key. To build it yourself, run `npm ci && npm run build:web` and serve the `dist` folder.

### How the overdue case is shown

Nothing is faked: there is no test-only function in the contract and no way to change its clock. The demo creates the two overdue loans with a due date 120 seconds ahead. It then waits until the ledger's own time has passed that date, and only then calls the guarantee. If testnet is slow, set `DEMO_DUE_SECONDS` to a larger number.

### How the rejected cases get a transaction hash

Wallets and SDKs simulate a call first, and stop if it would fail, so a rejected call normally never reaches the ledger. To leave something you can check, the demo confirms that the simulation is refused, then submits the call anyway. The network runs it, the contract refuses it, and the transaction is recorded as **failed**. In case 4 the same lender succeeds on the same loan once it is overdue. In case 5 the lender succeeds on the same loan right after the outsider is refused.

### Environment variables

All are optional. To use them, copy `.env.example` to `.env`, which git ignores.

| Name | Purpose |
| --- | --- |
| `LENDER_SECRET`, `BORROWER_SECRET`, `GUARANTOR_SECRET`, `OUTSIDER_SECRET`, `ISSUER_SECRET` | Use your own testnet accounts in the demo |
| `DEPLOYER_SECRET` | Account that pays for `npm run deploy` |
| `STANDSURE_CONTRACT_ID` | Use a contract other than the one in `deployments/testnet.json` |
| `STELLAR_RPC_URL` | Use another testnet RPC server |
| `DEMO_DUE_SECONDS` | Seconds until the due date in the overdue cases (default 120, minimum 60) |

### Deploy your own copy

```sh
npm ci
npm run deploy
npm run demo
```

`npm run deploy` builds the contract, deploys it to testnet and writes the new ID to `deployments/testnet.json`, which the demo reads. Testnet is reset from time to time. If the contract above is gone, this brings it back.

## Tests

```sh
cargo test
```

23 tests cover the repaid path, both default paths, cancelling at every stage by every party, 21 combinations of bond and repayment with a check that every token is accounted for, the due date to the second, the bond cap, the wrong signer for every function, every action in every wrong state, and the event for each step.

## What's mocked or unfinished

- **The money is a test token.** TNGN is a worthless asset the demo issues to stand in for a naira stablecoin.
- **The demo plays every party.** One script holds all the keys. In real use each party would sign with their own wallet. The web page only reads records.
- **Offers don't expire by themselves.** A borrower can still accept after the due date, and the lender could then call the guarantee at once. A guarantor who no longer wants to back a loan should cancel it before it is accepted.
- **Refunds need a working account.** The contract sends refunds itself. If the guarantor removes their trustline for the token, the step that returns their money fails until they add it back. That can block the final repayment, a guarantee call or a cancellation. The same goes for the lender's account. A separate claim step would fix this.
- **The token is the lender's choice.** The contract doesn't check it, so the other parties should check the token before they sign. An issuer with clawback or freeze powers keeps them over money held here.
- **No interest, fees or instalments.** The loan amount is the total to repay.
- **Old records get archived.** Each change keeps a record live for about 120 days. After that Stellar archives it, and it must be restored before it can be read.
- **Not audited, and not legal advice.** The contract doesn't replace a written guarantee.

## Project layout

```
contracts/standsure/src/lib.rs     the contract
contracts/standsure/src/types.rs   loan record, states and errors
contracts/standsure/src/events.rs  events
contracts/standsure/src/test.rs    tests
scripts/demo.mjs                   the five-case demo
scripts/deploy.mjs                 build output to testnet
scripts/loan.mjs                   prints a loan's public record
scripts/build-web.mjs              builds the web page into dist/
web/                               the web page
deployments/testnet.json           contract ID and wasm hash
docs/demo-output.txt               full output of the run referenced above
```

## License

MIT
