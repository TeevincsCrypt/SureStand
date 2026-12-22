// Console formatting shared by the demo and the loan viewer.
const UNIT = 10_000_000n; // Stellar assets have 7 decimals.
const STATES = ["Created", "Funded", "Bonded", "Active", "Repaid", "Defaulted", "Cancelled"];

export const units = (whole) => BigInt(whole) * UNIT;

export function money(amount) {
  const sign = amount < 0n ? "-" : "";
  const abs = amount < 0n ? -amount : amount;
  const fraction = (abs % UNIT).toString().padStart(7, "0").replace(/0+$/, "");
  return sign + (abs / UNIT).toLocaleString("en-US") + (fraction && `.${fraction}`);
}

export function printLoan(loan) {
  const rows = {
    "Loan ID": loan.id,
    State: STATES[loan.state],
    Lender: loan.lender,
    Borrower: loan.borrower,
    Guarantor: loan.guarantor,
    Token: loan.token,
    "Loan amount": money(loan.amount),
    Repaid: money(loan.repaid),
    Unpaid: money(loan.amount - loan.repaid),
    "Bond cap": money(loan.bond_cap),
    "Bond locked": money(loan.bond),
    "Due date": new Date(Number(loan.due_date) * 1000).toISOString(),
    "Guarantee called": loan.guarantee_called ? "yes" : "no",
    "Paid from bond": money(loan.guarantee_paid),
  };
  console.log("  Public loan record");
  for (const [name, value] of Object.entries(rows)) console.log(`    ${name.padEnd(17)} ${value}`);
}

export function printBalances(before, after) {
  const cell = (text) => text.padStart(10);
  console.log(`  ${"Balances".padEnd(19)}${cell("before")}${cell("after")}${cell("change")}`);
  for (const who of Object.keys(before)) {
    const change = after[who] - before[who];
    const signed = change > 0n ? `+${money(change)}` : money(change);
    console.log(`    ${who.padEnd(17)}${cell(money(before[who]))}${cell(money(after[who]))}${cell(signed)}`);
  }
}
