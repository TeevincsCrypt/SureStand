# AGENTS.md

StandSure is a Soroban contract for a capped third-party guarantor bond on a loan, plus Node scripts that run it on Stellar testnet. `README.md` has the design, on-chain references and known limits.

## Run

```sh
npm run demo          # all five cases and a cancelled loan on testnet; needs only Node 22.12+
npm run loan -- <id>  # print one loan's public record (run npm ci or the demo first)
cargo test            # contract tests; needs Rust through rustup
```

`npm run demo` installs its own dependency, makes and funds throwaway accounts, and needs no keys or `.env`. It takes about four minutes, because it waits for real due dates to pass. It exits non-zero if any case misbehaves.

Overdue loans use a due date 120 seconds ahead. If testnet is slow, set `DEMO_DUE_SECONDS=240`.

## Build and deploy

Needs the Stellar CLI 30 or later. `soroban-sdk` 30 refuses to build for Wasm with plain `cargo build`.

```sh
npm ci
npm run build         # stellar contract build
npm run deploy        # build, deploy to testnet, write deployments/testnet.json
```

## Web page

`web/` is a static, read-only page, live at https://standsure.vercel.app. `npm ci && npm run build:web` builds it into `dist/`, taking the contract ID and hashes from `deployments/testnet.json` and `docs/demo-output.txt`. Vercel deploys it from `main`.

## Environment variables

All optional, read from `.env` (see `.env.example`): `LENDER_SECRET`, `BORROWER_SECRET`, `GUARANTOR_SECRET`, `OUTSIDER_SECRET`, `ISSUER_SECRET`, `DEPLOYER_SECRET`, `STANDSURE_CONTRACT_ID`, `STELLAR_RPC_URL`, `DEMO_DUE_SECONDS`.

## Before you commit

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

## Rules

- Testnet only. Never commit `.env` or a secret key.
- The only path is `Created → Funded → Bonded → Active → Repaid | Defaulted`, and any state before `Active` can move to `Cancelled`.
- The guarantor never loses more than `min(unpaid, bond)`.
- When a loan reaches `Repaid`, `Defaulted` or `Cancelled`, the contract holds none of its tokens.
- After changing the contract, redeploy, rerun the demo, and update the README's on-chain references and `docs/demo-output.txt`.
