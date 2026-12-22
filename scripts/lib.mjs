// Shared testnet helpers for the deploy, demo and loan scripts.
import { readFileSync } from "node:fs";
import {
  Account,
  Address,
  BASE_FEE,
  Contract,
  Keypair,
  Networks,
  Operation,
  SorobanDataBuilder,
  TransactionBuilder,
  nativeToScVal,
  rpc,
  scValToNative,
  xdr,
} from "@stellar/stellar-sdk";

const RPC_URL = process.env.STELLAR_RPC_URL || "https://soroban-testnet.stellar.org";
const EXPLORER = "https://stellar.expert/explorer/testnet";
export const DEPLOYMENT_FILE = new URL("../deployments/testnet.json", import.meta.url);
export const server = new rpc.Server(RPC_URL);

export const txUrl = (hash) => `${EXPLORER}/tx/${hash}`;
export const contractUrl = (id) => `${EXPLORER}/contract/${id}`;

/** Refuses to run anywhere but testnet, whatever RPC URL was given. */
export async function requireTestnet() {
  const { passphrase } = await server.getNetwork();
  if (passphrase !== Networks.TESTNET) {
    throw new Error(`These scripts only run on Stellar testnet, but the RPC is on "${passphrase}".`);
  }
}

export async function getContractId() {
  const id =
    process.env.STANDSURE_CONTRACT_ID || JSON.parse(readFileSync(DEPLOYMENT_FILE, "utf8")).contractId;
  try {
    await server.getContractInstance(id);
  } catch (cause) {
    throw new Error(
      `Could not load contract ${id} from testnet. If testnet was reset, run "npm run deploy" and try again.`,
      { cause },
    );
  }
  return id;
}

/** Reads a key from the environment or makes a throwaway one, then funds it. */
export async function getAccount(envName) {
  const secret = process.env[envName];
  const keypair = secret ? Keypair.fromSecret(secret) : Keypair.random();
  const funded = secret && (await server.getAccount(keypair.publicKey()).then(() => true, () => false));
  if (!funded) await server.fundAddress(keypair.publicKey());
  return keypair;
}

// Contract arguments, typed to match the contract's interface.
export const addr = (a) => Address.fromString(a).toScVal();
export const i128 = (n) => nativeToScVal(n, { type: "i128" });
export const u64 = (n) => nativeToScVal(n, { type: "u64" });

async function buildTx(source, operations, sorobanData) {
  const account = await server.getAccount(source.publicKey());
  const builder = new TransactionBuilder(account, {
    fee: String(Number(BASE_FEE) * 100),
    networkPassphrase: Networks.TESTNET,
  }).setTimeout(120);
  for (const op of operations) builder.addOperation(op);
  if (sorobanData) builder.setSorobanData(sorobanData);
  return builder.build();
}

/** Sends a signed transaction and waits until it is in a ledger. */
async function sendAndWait(tx) {
  const sent = await server.sendTransaction(tx);
  if (sent.status !== "PENDING") {
    throw new Error(`Transaction ${sent.hash} was not accepted: ${sent.status} ${JSON.stringify(sent.errorResult ?? "")}`);
  }
  const result = await server.pollTransaction(sent.hash, {
    attempts: 60,
    sleepStrategy: () => 1000,
  });
  if (result.status === "NOT_FOUND") throw new Error(`Transaction ${sent.hash} did not confirm in time.`);
  return { hash: sent.hash, status: result.status, result };
}

function mustSucceed(sent) {
  if (sent.status !== "SUCCESS") throw new Error(`Transaction failed on-chain: ${txUrl(sent.hash)}`);
  const value = sent.result.returnValue;
  return { hash: sent.hash, value: value && scValToNative(value) };
}

/** Classic (non-contract) operations, signed by every account they act for. */
export async function submitClassic(source, operations, signers = []) {
  const tx = await buildTx(source, operations);
  tx.sign(source, ...signers);
  return mustSucceed(await sendAndWait(tx));
}

/** One contract operation: simulate, sign, send, wait. */
export async function submitContractOp(source, operation) {
  const tx = await server.prepareTransaction(await buildTx(source, [operation]));
  tx.sign(source);
  return mustSucceed(await sendAndWait(tx));
}

export const invoke = (source, contractId, method, ...args) =>
  submitContractOp(source, new Contract(contractId).call(method, ...args));

/** Read-only call: simulated by the RPC, never submitted, so any source works. */
async function read(contractId, method, ...args) {
  const source = new Account(Keypair.random().publicKey(), "0");
  const tx = new TransactionBuilder(source, { fee: BASE_FEE, networkPassphrase: Networks.TESTNET })
    .setTimeout(30)
    .addOperation(new Contract(contractId).call(method, ...args))
    .build();
  const sim = await server.simulateTransaction(tx);
  if (rpc.Api.isSimulationError(sim)) throw new Error(sim.error);
  return scValToNative(sim.result.retval);
}

export const readLoan = (contractId, id) => read(contractId, "get_loan", u64(id));
export const readBalance = (token, who) => read(token, "balance", addr(who));

/** Close time of the latest ledger: the clock the contract sees. */
export async function ledgerTime() {
  return Number((await server.getHealth()).latestLedgerCloseTime);
}

// The two refusals the demo expects, as the network reports them.
export const NOT_OVERDUE = xdr.ScVal.scvError(xdr.ScError.sceContract(8));
export const NOT_AUTHORIZED = xdr.ScVal.scvError(
  xdr.ScError.sceAuth(xdr.ScErrorCode.scecInvalidAction),
);

/** Why a transaction failed, from the diagnostics recorded when it ran. */
function onChainFailure({ diagnosticEventsXdr = [] }) {
  for (const { event } of diagnosticEventsXdr) {
    const [name, error] = event.body.v0.topics;
    if (name && scValToNative(name) === "host_fn_failed") return error;
  }
  throw new Error("The RPC server returned no failure reason. Use one with diagnostic events on.");
}

/**
 * Submits a `call_guarantee` that is expected to be refused.
 *
 * A normal client stops at simulation, which leaves nothing on-chain to check.
 * So this confirms that simulation refuses the call, then sends it anyway with
 * a hand-written footprint. The network runs it, the call is refused, and the
 * failed transaction has a hash. Returns that hash and the recorded reason.
 */
export async function submitRefusedGuaranteeCall(source, contractId, loanId) {
  const contract = new Contract(contractId);
  const contractAddress = Address.fromString(contractId);

  // The sender authorizes the call as themselves, exactly as a wallet would.
  const invocation = new xdr.InvokeContractArgs({
    contractAddress: contractAddress.toScAddress(),
    functionName: "call_guarantee",
    args: [u64(loanId)],
  });
  const operation = Operation.invokeHostFunction({
    func: xdr.HostFunction.hostFunctionTypeInvokeContract(invocation),
    auth: [
      new xdr.SorobanAuthorizationEntry({
        credentials: xdr.SorobanCredentials.sorobanCredentialsSourceAccount(),
        rootInvocation: new xdr.SorobanAuthorizedInvocation({
          function:
            xdr.SorobanAuthorizedFunction.sorobanAuthorizedFunctionTypeContractFn(invocation),
          subInvocations: [],
        }),
      }),
    ],
  });

  const sim = await server.simulateTransaction(await buildTx(source, [operation]));
  if (!rpc.Api.isSimulationError(sim)) {
    throw new Error("Expected the contract to refuse this call, but simulation accepted it.");
  }

  const instance = await server.getContractInstance(contractId);
  const footprint = [
    contract.getFootprint(),
    xdr.LedgerKey.contractCode(new xdr.LedgerKeyContractCode({ hash: instance.executable.wasmHash })),
    xdr.LedgerKey.contractData(
      new xdr.LedgerKeyContractData({
        contract: contractAddress.toScAddress(),
        key: xdr.ScVal.scvVec([xdr.ScVal.scvSymbol("Loan"), u64(loanId)]),
        durability: xdr.ContractDataDurability.persistent,
      }),
    ),
  ];
  const sorobanData = new SorobanDataBuilder()
    .setReadOnly(footprint)
    .setResources(5_000_000, 50_000, 0)
    .setResourceFee(5_000_000)
    .build();

  const tx = await buildTx(source, [operation], sorobanData);
  tx.sign(source);
  const sent = await sendAndWait(tx);
  if (sent.status !== "FAILED") {
    throw new Error(`Expected a refusal, but the call went through: ${txUrl(sent.hash)}`);
  }
  return { hash: sent.hash, reason: onChainFailure(sent.result) };
}
