import type { Transaction, TransactionParty } from "@networthdb/contracts";
import { expect, test } from "@rstest/core";
import { filterQuery, readFilters, withFilters } from "@web/components/Transactions/filters";
import {
  applyEdit,
  counterpart,
  effect,
  isTransfer,
  NO_EDIT,
  ownParty,
  runningBalances,
} from "@web/utils/ledger";
import { regroup } from "@web/utils/series";

const party = (id: string, accountType: TransactionParty["accountType"]): TransactionParty => ({
  id,
  label: id,
  accountType,
});
const bank = party("bank", "bank");
const card = party("card", "credit_card");
const shop = party("expense", "expense");
const income = party("revenue", "revenue");

function row(id: string, source: TransactionParty, destination: TransactionParty, amount: number) {
  return {
    id,
    date: "2026-12-10",
    amount,
    source,
    destination,
    description: "UPI SHOP ONE",
    refNo: "R1",
    importId: null,
    category: { id: "food", name: "Food" },
    subcategory: { id: "cafes", name: "Cafes" },
    tags: [{ id: "home", name: "Home" }],
    createdAt: "",
    updatedAt: "",
  } satisfies Transaction;
}

test("a transfer counts for both accounts, in opposite ways", () => {
  const payment = row("1", bank, card, 500);
  expect(effect(payment, "bank")).toBe(-500);
  expect(effect(payment, "card")).toBe(500);
  expect(counterpart(payment, "card")).toBe(bank);
  expect(isTransfer(payment)).toBe(true);
  expect(isTransfer(row("2", bank, shop, 1))).toBe(false);
  expect(ownParty(row("3", income, bank, 1))).toBe(bank);
});

test("balances run back from the newest row", () => {
  const rows = [row("3", bank, shop, 200), row("2", income, bank, 1000), row("1", bank, card, 50)];
  expect([...runningBalances(rows, "bank", 750)]).toEqual([
    ["3", 750],
    ["2", 950],
    ["1", -50],
  ]);
});

test("a bulk edit keeps what it does not name", () => {
  const before = row("1", bank, shop, 500);
  const same = applyEdit(before, "bank", NO_EDIT);
  expect(same).toMatchObject({ categoryId: "food", subcategoryId: "cafes", refNo: "R1" });
  const after = applyEdit(before, "bank", {
    category: { id: "travel" },
    tags: { kind: "add", ids: ["home", "trip"] },
    description: { kind: "replace", find: "SHOP", value: "STORE" },
    reference: null,
    counterpartId: "card",
  });
  expect(after).toMatchObject({
    sourceAccountId: "bank",
    destinationAccountId: "card",
    categoryId: "travel",
    tagIds: ["home", "trip"],
    description: "UPI STORE ONE",
  });
  expect(after.subcategoryId).toBeUndefined();
  expect(after.refNo).toBeUndefined();
});

test("the other side of money coming in is its source", () => {
  const edit = { ...NO_EDIT, counterpartId: "card" };
  expect(applyEdit(row("1", income, bank, 5), "bank", edit)).toMatchObject({
    sourceAccountId: "card",
    destinationAccountId: "bank",
  });
});

test("filters travel through the address", () => {
  const start = new URLSearchParams("page=3&word=swiggy");
  const next = withFilters(start, { category: "food/cafes", min: "500" });
  expect(next.toString()).toBe("word=swiggy&min=500&category=food&subcategory=cafes");
  const filters = readFilters(next);
  expect(filters.category).toBe("food/cafes");
  expect(filterQuery(filters, { from: "2026-04-01" })).toMatchObject({
    from: "2026-04-01",
    word: "swiggy",
    categoryId: undefined,
    subcategoryId: "cafes",
    amountMin: 500,
  });
  expect(withFilters(next, { category: "" }).toString()).toBe("word=swiggy&min=500");
});

test("days add up to weeks from Monday and to months", () => {
  const point = (bucketStart: string, spend: number) => ({ bucketStart, spend, income: 1 });
  const days = [point("2026-11-30", 1), point("2026-12-06", 2), point("2026-12-07", 4)];
  expect(regroup(days, "week")).toEqual([
    { bucketStart: "2026-11-30", spend: 3, income: 2 },
    { bucketStart: "2026-12-07", spend: 4, income: 1 },
  ]);
  expect(regroup(days, "month").map((each) => each.spend)).toEqual([1, 6]);
});
