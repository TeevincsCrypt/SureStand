// Uploads the built wasm and creates a new StandSure contract on testnet.
import { randomBytes } from "node:crypto";
import { readFileSync, writeFileSync } from "node:fs";
import { Address, Operation, hash } from "@stellar/stellar-sdk";
import {
  DEPLOYMENT_FILE,
  contractUrl,
  getAccount,
  requireTestnet,
  submitContractOp,
  txUrl,
} from "./lib.mjs";

await requireTestnet();
const wasm = readFileSync(
  new URL("../target/wasm32v1-none/release/standsure.wasm", import.meta.url),
);
const wasmHash = hash(wasm);
const deployer = await getAccount("DEPLOYER_SECRET");

const upload = await submitContractOp(deployer, Operation.uploadContractWasm({ wasm }));
const create = await submitContractOp(
  deployer,
  Operation.createCustomContract({
    address: Address.fromString(deployer.publicKey()),
    wasmHash,
    salt: randomBytes(32),
  }),
);

const deployment = {
  network: "testnet",
  contractId: create.value,
  wasmHash: Buffer.from(wasmHash).toString("hex"),
  uploadTx: upload.hash,
  createTx: create.hash,
};
writeFileSync(DEPLOYMENT_FILE, JSON.stringify(deployment, null, 2) + "\n");
console.log(`Contract ${create.value} (${wasm.length} byte wasm)`);
console.log(contractUrl(create.value));
console.log(`Upload tx  ${txUrl(upload.hash)}`);
console.log(`Create tx  ${txUrl(create.hash)}`);
console.log("Saved to deployments/testnet.json, which the demo reads.");
