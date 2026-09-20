import { afterAll, beforeAll, describe, expect, test } from "bun:test";
import { createDbClient } from "@database/client";
import { parseDbEnv } from "@database/env";
import { DrizzleTransactionRepository } from "@database/repositories/account/drizzle-transaction-repository";
import { DrizzleUserRepository } from "@database/repositories/users/drizzle-user-repository";
import { accounts } from "@database/schema/accounts";
import { users } from "@database/schema/users/index";
import type { DbClientHandle } from "@database/types";
import { Transaction, User, Username } from "@ndb/core";
import { eq } from "drizzle-orm";

describe("DrizzleTransactionRepository", () => {
  let db: DbClientHandle | undefined;
  const userId = crypto.randomUUID();
  const bank = crypto.randomUUID();
  const other = crypto.randomUUID();

  beforeAll(async () => {
    db = createDbClient({ config: parseDbEnv() });
    await new DrizzleUserRepository(db.client).create(
      new User(
        userId,
        Username.parse(`u${userId.replaceAll("-", "").slice(0, 16)}`),
        "$argon2id$v=19$m=65536,t=2,p=4$aaaaaaaaaaaaaaaaaaaaaa$bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb",
        "user",
        false,
        new Date()
      )
    );
    const now = new Date();
    await db.client.insert(accounts).values(
      [bank, other].map((id, index) => ({
        id,
        userId,
        createdAt: now,
        updatedAt: now,
        openingDate: "2020-01-01",
        accountType: index === 0 ? ("bank" as const) : ("unknown" as const),
        bank: "Test",
        label: "Test",
        accountNumber: `acc-${index}`,
      }))
    );
  });

  afterAll(async () => {
    // Accounts and transactions cascade from the user.
    await db?.client.delete(users).where(eq(users.id, userId));
    await db?.close();
  });

  test("sumAmountsByMonth totals credits and debits per month, oldest first", async () => {
    if (!db) {
      throw new Error("database client was not created");
    }
    const repo = new DrizzleTransactionRepository(db.client);
    const txn = (date: string, amount: number, into: boolean) =>
      Transaction.create({
        userId,
        date,
        amount,
        sourceAccountId: into ? other : bank,
        destinationAccountId: into ? bank : other,
        description: "test",
      });
    await repo.createMany([
      txn("2024-01-05", 1000, true),
      txn("2024-01-20", 300, false),
      txn("2024-03-02", 50, false),
      txn("2023-12-31", 999, true),
    ]);

    expect(await repo.sumAmountsByMonth(userId, bank, "2024-01-01")).toEqual([
      { year: 2024, month: 1, amountCredit: 1000, amountDebit: 300, txnCount: 2 },
      { year: 2024, month: 3, amountCredit: 0, amountDebit: 50, txnCount: 1 },
    ]);
    expect(await repo.sumAmountsByMonth(userId, other, "2024-03-01")).toEqual([
      { year: 2024, month: 3, amountCredit: 50, amountDebit: 0, txnCount: 1 },
    ]);
  });
});
