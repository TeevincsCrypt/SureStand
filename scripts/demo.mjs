// Runs all five StandSure cases, plus a cancelled loan, on Stellar testnet: npm run demo
import assert from "node:assert/strict";
import { Asset, Networks, Operation } from "@stellar/stellar-sdk";
import { money, printBalances, printLoan, units } from "./format.mjs";
import {
  NOT_AUTHORIZED,
  NOT_OVERDUE,
  addr,
  contractUrl,
  getAccount,
  getContractId,
  i128,
  invoke,
  ledgerTime,
  readBalance,
  readLoan,
  requireTestnet,
  submitClassic,
  submitContractOp,
  submitRefusedGuaranteeCall,
  txUrl,
  u64,
} from "./lib.mjs";

const LOAN = units(1000);
const CAP = units(600);
const DUE_SECONDS = Number(process.env.DEMO_DUE_SECONDS || 120);
if (!Number.isInteger(DUE_SECONDS) || DUE_SECONDS < 60) {
  throw new Error("DEMO_DUE_SECONDS must be a whole number of at least 60.");
}

const summary = {};
const title = (text) => console.log(`\n=== ${text} ===`);
const step = (text, hash) => console.log(`  ${text}\n    ${txUrl(hash)}`);

console.log("StandSure demo on Stellar testnet");
console.log("A guarantor locks a capped bond. The lender can take only the unpaid balance, up to the bond.");

await requireTestnet();
const contract = await getContractId();
console.log(`\nContract  ${contract}\n          ${contractUrl(contract)}`);

title("Setup: accounts and test token");
const [lender, borrower, guarantor, outsider, issuer] = await Promise.all(
  ["LENDER_SECRET", "BORROWER_SECRET", "GUARANTOR_SECRET", "OUTSIDER_SECRET", "ISSUER_SECRET"].map(
    getAccount,
  ),
);
const parties = { lender, borrower, guarantor };
for (const [name, keypair] of Object.entries({ ...parties, outsider, issuer })) {
  console.log(`  ${name.padEnd(10)} ${keypair.publicKey()}`);
}

// TNGN is a worthless test asset that stands in for a naira stablecoin.
const asset = new Asset("TNGN", issuer.publicKey());
const token = asset.contractId(Networks.TESTNET);
const issue = await submitClassic(
  issuer,
  Object.values(parties).flatMap((party) => [
    Operation.changeTrust({ asset, source: party.publicKey() }),
    Operation.payment({ asset, amount: "5000", destination: party.publicKey() }),
  ]),
  Object.values(parties),
);
step("5,000 TNGN each to lender, borrower and guarantor", issue.hash);
if (!(await tokenExists())) {
  const sac = await submitContractOp(issuer, Operation.createStellarAssetContract({ asset }));
  step("Stellar Asset Contract created for TNGN", sac.hash);
}
console.log(`  Token      ${token}`);

async function tokenExists() {
  return readBalance(token, contract).then(() => true, () => false);
}

async function balances() {
  const holders = {
    Lender: lender.publicKey(),
    Borrower: borrower.publicKey(),
    Guarantor: guarantor.publicKey(),
    Contract: contract,
  };
  const amounts = await Promise.all(Object.values(holders).map((who) => readBalance(token, who)));
  return Object.fromEntries(Object.keys(holders).map((name, i) => [name, amounts[i]]));
}

/** Creates, funds and bonds a loan, ready for the borrower to accept. */
async function offerLoan(dueInSeconds) {
  const dueDate = (await ledgerTime()) + dueInSeconds;
  const created = await invoke(
    lender,
    contract,
    "create_loan",
    addr(lender.publicKey()),
    addr(borrower.publicKey()),
    addr(guarantor.publicKey()),
    addr(token),
    i128(LOAN),
    i128(CAP),
    u64(dueDate),
  );
  const id = created.value;
  step(`Lender created loan ${id}: ${money(LOAN)} TNGN, bond cap ${money(CAP)}, due in ${dueInSeconds}s`, created.hash);
  step(`Lender funded ${money(LOAN)}`, (await invoke(lender, contract, "fund_loan", u64(id))).hash);
  const bond = await invoke(guarantor, contract, "lock_bond", u64(id), i128(CAP));
  step(`Guarantor locked a bond of ${money(CAP)}`, bond.hash);
  return { id, dueDate };
}

/** Takes a loan from creation to Active: the first four steps of the flow. */
async function openLoan(dueInSeconds) {
  const { id, dueDate } = await offerLoan(dueInSeconds);
  const accepted = await invoke(borrower, contract, "accept_loan", u64(id));
  step(`Borrower accepted and received ${money(LOAN)}`, accepted.hash);
  return { id, dueDate };
}

async function repay(id, amount) {
  const { hash } = await invoke(borrower, contract, "repay", u64(id), i128(amount));
  step(`Borrower repaid ${money(amount)} to the lender`, hash);
  return hash;
}

async function waitUntilOverdue(dueDate) {
  let now = await ledgerTime();
  if (now <= dueDate) console.log(`  Waiting about ${dueDate - now + 5}s for the due date to pass...`);
  while (now <= dueDate) {
    await new Promise((resolve) => setTimeout(resolve, 2000));
    now = await ledgerTime();
  }
  console.log(`  Ledger time ${now} is after due date ${dueDate}: the loan is overdue`);
}

/** Runs one closing step and checks what each party gained or lost. */
async function settle(caseNumber, id, action, expected) {
  const before = await balances();
  const hash = await action();
  const after = await balances();
  printBalances(before, after);
  printLoan(await readLoan(contract, id));
  for (const [who, change] of Object.entries(expected)) {
    assert.equal(after[who] - before[who], change, `${who} balance change in case ${caseNumber}`);
  }
  Object.assign(summary[caseNumber], { id, hash });
}

async function callGuarantee(id) {
  const { hash, value } = await invoke(lender, contract, "call_guarantee", u64(id));
  step(`Lender called the guarantee and received ${money(value)} from the bond`, hash);
  return hash;
}

async function expectRefused(caseNumber, caller, id, expected, label) {
  const recordBefore = await readLoan(contract, id);
  const balancesBefore = await balances();
  const { hash, reason } = await submitRefusedGuaranteeCall(caller, contract, id);
  assert.deepEqual(reason, expected, `wrong refusal reason in ${txUrl(hash)}`);
  step(`Refused: ${label}. The failed transaction is on-chain:`, hash);
  const balancesAfter = await balances();
  assert.deepEqual(balancesAfter, balancesBefore);
  assert.deepEqual(await readLoan(contract, id), recordBefore);
  printBalances(balancesBefore, balancesAfter);
  printLoan(recordBefore);
  Object.assign(summary[caseNumber], { id, hash });
}

summary[1] = { text: "Repaid in full: whole bond back to the guarantor" };
summary[2] = { text: "Default, 300 unpaid: lender gets 300, guarantor gets 300 back" };
summary[3] = { text: "Default, 900 unpaid: lender gets only the 600 bond" };
summary[4] = { text: "Refused: called before the due date" };
summary[5] = { text: "Refused: caller is not the lender" };
summary[6] = { text: "Extra: cancelled before acceptance, everyone refunded" };

title("Case 1: repaid in full");
const loan1 = await openLoan(3600);
await repay(loan1.id, units(400));
await settle(1, loan1.id, () => repay(loan1.id, units(600)), {
  Lender: units(600),
  Borrower: -units(600),
  Guarantor: CAP,
  Contract: -CAP,
});

title("Opening the loan for cases 4 and 2");
const loan2 = await openLoan(DUE_SECONDS);

title(`Case 4: the lender calls the guarantee on loan ${loan2.id} before the due date`);
if (loan2.dueDate - (await ledgerTime()) < 20) {
  throw new Error("Testnet is slow and the due date is too close. Raise DEMO_DUE_SECONDS and rerun.");
}
await expectRefused(4, lender, loan2.id, NOT_OVERDUE, "contract error 8, NotOverdue");

title("Opening the loan for cases 5 and 3");
const loan3 = await openLoan(DUE_SECONDS);

title(`Case 2: loan ${loan2.id} defaults after a partial repayment`);
await repay(loan2.id, units(700));
await waitUntilOverdue(loan2.dueDate);
await settle(2, loan2.id, () => callGuarantee(loan2.id), {
  Lender: units(300),
  Borrower: 0n,
  Guarantor: units(300),
  Contract: -CAP,
});

title(`Case 5: an outsider calls the guarantee on loan ${loan3.id}`);
await repay(loan3.id, units(100));
await waitUntilOverdue(loan3.dueDate);
await expectRefused(5, outsider, loan3.id, NOT_AUTHORIZED, "the lender did not authorize this call");

title(`Case 3: loan ${loan3.id} defaults with more unpaid than the bond`);
await settle(3, loan3.id, () => callGuarantee(loan3.id), {
  Lender: CAP,
  Borrower: 0n,
  Guarantor: 0n,
  Contract: -CAP,
});

title("Extra case 6: the guarantor cancels before the borrower accepts");
const loan4 = await offerLoan(3600);
await settle(
  6,
  loan4.id,
  async () => {
    const guarantorAddress = addr(guarantor.publicKey());
    const { hash } = await invoke(guarantor, contract, "cancel_loan", guarantorAddress, u64(loan4.id));
    step("Guarantor cancelled. The loan money and the bond go back to their owners", hash);
    return hash;
  },
  { Lender: LOAN, Borrower: 0n, Guarantor: CAP, Contract: -LOAN - CAP },
);

title("Result: all five cases, and the cancel case, behaved as expected");
for (const [number, { text, id, hash }] of Object.entries(summary)) {
  console.log(`  ${number}. ${text} (loan ${id})\n     ${txUrl(hash)}`);
}
assert.equal((await balances()).Contract, 0n);
console.log("  The contract holds 0 of this run's TNGN: every token that went in came out.");
