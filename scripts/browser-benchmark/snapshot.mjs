import { writeFileSync } from "node:fs";
import { join } from "node:path";
import { expectations, transactions } from "./ledger.mjs";
import { account, day, id } from "./snapshot-format.mjs";

const output = process.argv[2];
if (!output) throw new Error("Provide an output directory.");

const counts = process.argv.slice(3).map(Number);
for (const count of counts.length ? counts : [10000, 100000, 500000]) {
  if (![10000, 100000, 500000].includes(count)) throw new Error("Unsupported fixture size.");
  const rows = Array.from(transactions(count));
  const accounts = Object.fromEntries(
    Array.from({ length: 10 }, (_, bank) => [account(bank), "bank"])
  );
  accounts[account(10)] = "revenue";
  accounts[account(11)] = "expense";
  const snapshot = {
    accounts,
    transactions: rows.map(([number, bank, date, cents, description]) => ({
      id: id(number),
      date: day(date),
      amount: Math.abs(cents),
      sourceAccountId: account(cents >= 0 ? 10 : bank),
      destinationAccountId: account(cents >= 0 ? bank : 11),
      description,
      refNo: null,
      categoryId: null,
      subcategoryId: null,
      tagIds: [],
      importId: null,
      createdAt: "2000-01-01T00:00:00Z",
      updatedAt: "2000-01-01T00:00:00Z",
    })),
  };
  writeFileSync(join(output, `snapshot-${count}.json`), JSON.stringify(snapshot));
  writeFileSync(join(output, `expected-${count}.json`), JSON.stringify(expectations(rows)));
}
