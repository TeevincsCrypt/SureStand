# StandSure

**StandSure lets a guarantor back a loan with a capped bond. They get it all back if the borrower repays, and if the borrower defaults, the lender can take only the unpaid balance, up to the bond.**

It is one Soroban contract, running on Stellar testnet. See all five cases run live with one command (needs Node.js 22.12 or later):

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
    Repaid --> [*]
    Defaulted --> [*]
```

| Function | Who signs | What moves |
| --- | --- | --- |
| `create_loan(lender, borrower, guarantor, token, amount, bond_cap, due_date)` | Lender | Nothing. Returns the loan ID |
| `fund_loan(loan_id)` | Lender | Loan amount: lender → contract |
| `lock_bond(loan_id, amount)` | Guarantor | Bond, up to the cap: guarantor → contract |
| `accept_loan(loan_id)` | Borrower | Loan amount: contract → borrower |
| `repay(loan_id, amount)` | Borrower | Repayment: borrower → lender. The last one also returns the whole bond to the guarantor |
| `call_guarantee(loan_id)` | Lender, after the due date | `min(unpaid, bond)`: contract → lender. The rest: contract → guarantor |
| `get_loan(loan_id)` | Nobody | Nothing. Returns the public record |

Rules worth knowing:

- Any action in the wrong state fails with `WrongState`.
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
| 5 | `WrongState` | | |

A call signed by the wrong party is stopped by the Soroban host itself, with `Error(Auth, InvalidAction)`.

## On-chain references

Everything below is on **Stellar testnet**.

- **Contract ID:** [`CDQBLCRLD4JT2VIWKPYL6SA6GQPPM3NTWQ7I56JMGRSXO6ULKXK3AZGC`](https://stellar.expert/explorer/testnet/contract/CDQBLCRLD4JT2VIWKPYL6SA6GQPPM3NTWQ7I56JMGRSXO6ULKXK3AZGC)
- **Deployed in:** [`95f0e649…434a9e40`](https://stellar.expert/explorer/testnet/tx/95f0e649e966de0f355f8571da1a0cc5efbe2369c5ac3e8236cb5d44434a9e40)
- **Wasm hash:** `9b433da07329ee8b781f201290a2698479e8a0fca7bd802c9df711934b31087b` (`npm run build` prints the same hash with the pinned Rust version and Stellar CLI 30.1.0, so you can match this source to the deployed contract)

| Case | Loan | What happened | Transaction | Status |
| --- | --- | --- | --- | --- |
| 1. Repaid in full | 4 | The final repayment also returns the whole 600 bond to the guarantor | [`efec3c7c…ae3b38ab`](https://stellar.expert/explorer/testnet/tx/efec3c7c2741858c7e504e779866ed053dc344d20cac235d3457d4edae3b38ab) | Succeeded |
| 2. Default after partial repayment | 5 | 700 of 1,000 repaid. The lender gets the unpaid 300, and the guarantor gets the other 300 back | [`8303b64a…596dbb1d`](https://stellar.expert/explorer/testnet/tx/8303b64abcba4224c4096768efe40b30471a880f4e698925ffb7c9db596dbb1d) | Succeeded |
| 3. Default with more unpaid than the bond | 6 | 100 of 1,000 repaid. 900 is unpaid, but the lender gets only the 600 bond | [`293559df…61c3ee0f`](https://stellar.expert/explorer/testnet/tx/293559df7247c14d633acefe905606379d2877b098d849c021f4e10861c3ee0f) | Succeeded |
| 4. Rejected: before the due date | 5 | The lender calls too early. Contract error 8, `NotOverdue` | [`6eef4abf…861fe97e`](https://stellar.expert/explorer/testnet/tx/6eef4abf1acfbd439120e94b526d9b7fcddfae299eaff5c7b583fe45861fe97e) | Failed, as intended |
| 5. Rejected: not the lender | 6 | An outsider calls after the due date. `Error(Auth, InvalidAction)` | [`94281dc2…fe736026`](https://stellar.expert/explorer/testnet/tx/94281dc281e415a81dde3f0e88bab825997215403260287a1b20893afe736026) | Failed, as intended |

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

That is the only step. It installs the one dependency (the Stellar JavaScript SDK), makes throwaway testnet accounts, funds them with friendbot, issues a test token, and runs all five cases against the contract above. It takes about four minutes and needs no keys. For every case it prints the loan record, the balances before and after, and a link to each transaction. It stops with an error if any balance is not what it should be.

To look up any loan's public record later:

```sh
npm run loan -- 5
```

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

20 tests cover the repaid path, both default paths, 21 combinations of bond and repayment with a check that every token is accounted for, the due date to the second, the bond cap, the wrong signer for every function, every action in every wrong state, and the event for each step.

## What's mocked or unfinished

- **The money is a test token.** TNGN is a worthless asset the demo issues to stand in for a naira stablecoin.
- **The demo plays every party.** One script holds all the keys. In real use each party would sign with their own wallet. There is no web page.
- **No way to cancel before acceptance.** If the guarantor never locks a bond, or the borrower never accepts, the money already paid in stays in the contract. The loan can still move forward, even after the due date, but nobody can withdraw. This needs fixing before real use, with a cancel step or an expiry.
- **Refunds need a working account.** The contract sends refunds itself. If the guarantor removes their trustline for the token, the step that returns their money fails until they add it back. That can block the final repayment or a guarantee call. A separate claim step would fix this.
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
deployments/testnet.json           contract ID and wasm hash
docs/demo-output.txt               full output of the run referenced above
```

## License

MIT
