// Builds the static page into dist/. Its contract ID and transaction hashes come
// from deployments/testnet.json and docs/demo-output.txt, so they can't drift.
import { cpSync, mkdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";

const root = new URL("../", import.meta.url);
const at = (path) => new URL(path, root);

const { contractId } = JSON.parse(readFileSync(at("deployments/testnet.json"), "utf8"));
const output = readFileSync(at("docs/demo-output.txt"), "utf8");
if (!output.includes(contractId)) {
  throw new Error("docs/demo-output.txt is from another contract. Rerun the demo and save its output.");
}
const summary = output.slice(output.indexOf("=== Result"));
const cases = [...summary.matchAll(/^ {2}\d\. (.+) \(loan (\d+)\)\n.*\/tx\/([0-9a-f]{64})$/gm)].map(
  ([, text, loanId, hash]) => ({ text, loanId, hash }),
);
if (cases.length !== 6) throw new Error(`Expected 6 recorded cases, found ${cases.length}.`);

rmSync(at("dist"), { recursive: true, force: true });
mkdirSync(at("dist"));
cpSync(at("web"), at("dist"), { recursive: true });
cpSync(
  at("node_modules/@stellar/stellar-sdk/dist/stellar-sdk.min.js"),
  at("dist/stellar-sdk.min.js"),
);
writeFileSync(at("dist/data.json"), JSON.stringify({ contractId, cases }, null, 2));
console.log(`Built dist/ for ${contractId} with ${cases.length} cases.`);
