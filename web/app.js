// The public page: a bond calculator and a read-only viewer for loan records.
// It never asks for a key and never submits a transaction.
{
  const RPC_URL = "https://soroban-testnet.stellar.org";
  const EXPLORER = "https://stellar.expert/explorer/testnet";
  const STATES = ["Created", "Funded", "Bonded", "Active", "Repaid", "Defaulted", "Cancelled"];
  const UNIT = 10_000_000n;
  const $ = (id) => document.getElementById(id);

  // ---------- calculator ----------
  const updateSplit = () => {
    const repaid = Number($("repaid").value);
    const bond = Number($("bond").value);
    const unpaid = 1000 - repaid;
    const payout = Math.min(unpaid, bond);
    const show = (id, value) => ($(id).textContent = value.toLocaleString("en-US"));
    show("repaid-out", repaid);
    show("bond-out", bond);
    show("to-lender", payout);
    show("to-guarantor", bond - payout);
    show("uncovered", unpaid - payout);
    $("bar-lender").style.width = `${payout / 10}%`;
    $("bar-guarantor").style.width = `${(bond - payout) / 10}%`;
  };
  $("repaid").addEventListener("input", updateSplit);
  $("bond").addEventListener("input", updateSplit);
  updateSplit();

  // ---------- loan records ----------
  const money = (amount) => {
    const fraction = (amount % UNIT).toString().padStart(7, "0").replace(/0+$/, "");
    return (amount / UNIT).toLocaleString("en-US") + (fraction && `.${fraction}`);
  };

  async function readLoan(contractId, id) {
    const S = StellarSdk;
    const source = new S.Account(S.Keypair.random().publicKey(), "0");
    const tx = new S.TransactionBuilder(source, { fee: S.BASE_FEE, networkPassphrase: S.Networks.TESTNET })
      .setTimeout(30)
      .addOperation(new S.Contract(contractId).call("get_loan", S.nativeToScVal(id, { type: "u64" })))
      .build();
    const sim = await new S.rpc.Server(RPC_URL).simulateTransaction(tx);
    if (S.rpc.Api.isSimulationError(sim)) {
      // Contract error 1 is Error::LoanNotFound.
      if (sim.error.includes("Error(Contract, #1)")) throw new Error(`There is no loan ${id}. Try a lower number.`);
      throw new Error("The contract could not be read. Testnet may have been reset.");
    }
    return S.scValToNative(sim.result.retval);
  }

  function renderLoan(loan) {
    const rows = {
      State: STATES[loan.state] ?? "Unknown",
      "Guarantee called": loan.guarantee_called ? "Yes" : "No",
      "Loan amount": money(loan.amount),
      Repaid: money(loan.repaid),
      "Bond locked": `${money(loan.bond)} (cap ${money(loan.bond_cap)})`,
      "Paid to the lender from the bond": money(loan.guarantee_paid),
      "Due date": new Date(Number(loan.due_date) * 1000).toLocaleString(),
      Lender: loan.lender,
      Borrower: loan.borrower,
      Guarantor: loan.guarantor,
      Token: loan.token,
    };
    $("record").replaceChildren(
      ...Object.entries(rows).map(([name, value]) => {
        const row = document.createElement("div");
        const term = document.createElement("dt");
        const detail = document.createElement("dd");
        term.textContent = name;
        detail.textContent = value;
        row.append(term, detail);
        return row;
      }),
    );
  }

  let latestLookup = 0;
  async function lookUp(contractId, text) {
    const lookup = ++latestLookup;
    $("loan-id").value = text;
    $("status").textContent = `Reading loan ${text} from testnet...`;
    let loan;
    let message;
    try {
      loan = await readLoan(contractId, BigInt(text));
      message = `Loan ${text}, read from testnet at ${new Date().toLocaleTimeString()}.`;
    } catch (error) {
      message = error instanceof TypeError || error.name === "NetworkError"
        ? "Testnet did not answer. Check your connection and try again."
        : error.message;
    }
    if (lookup !== latestLookup) return; // A newer lookup has started.
    $("status").textContent = message;
    if (loan) renderLoan(loan);
    else $("record").replaceChildren();
  }

  // ---------- recorded cases ----------
  function link(url, text) {
    const a = document.createElement("a");
    a.href = url;
    a.textContent = text;
    return a;
  }

  function renderCase({ text, loanId, hash }, contractId) {
    const item = document.createElement("li");
    const label = document.createElement("span");
    const button = document.createElement("button");
    label.textContent = text;
    button.type = "button";
    button.textContent = `Loan ${loanId} record`;
    button.addEventListener("click", () => {
      lookUp(contractId, loanId);
      $("record-title").scrollIntoView();
    });
    item.append(label, button, link(`${EXPLORER}/tx/${hash}`, "Transaction"));
    return item;
  }

  async function start() {
    const { contractId, cases } = await (await fetch("data.json")).json();
    $("contract").href = `${EXPLORER}/contract/${contractId}`;
    $("contract").textContent = contractId;
    $("cases").replaceChildren(...cases.map((item) => renderCase(item, contractId)));
    $("lookup").addEventListener("submit", (event) => {
      event.preventDefault();
      lookUp(contractId, $("loan-id").value);
    });
    await lookUp(contractId, cases[1].loanId);
  }
  start().catch(() => ($("status").textContent = "The page data did not load. Refresh to try again."));
}
