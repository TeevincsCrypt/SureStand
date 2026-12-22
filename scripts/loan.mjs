// Prints the public record of any loan: npm run loan -- <loan ID>
import { Keypair } from "@stellar/stellar-sdk";
import { printLoan } from "./format.mjs";
import { getContractId, readLoan, requireTestnet } from "./lib.mjs";

const id = process.argv[2];
if (!/^\d+$/.test(id ?? "")) {
  console.error("Usage: npm run loan -- <loan ID>");
  process.exit(1);
}
await requireTestnet();
printLoan(await readLoan(await getContractId(), BigInt(id)));
