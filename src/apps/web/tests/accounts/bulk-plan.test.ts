import { describe, expect, test } from "bun:test";
import {
  type BulkDraft,
  NO_CHANGE,
  parentCategory,
  planSave,
  stampPatch,
} from "@web/routes/accounts/details/_parts/ledger/bulk";
import type { LedgerFormState } from "@web/routes/accounts/details/_parts/ledger/TransactionFormFields";

const form: LedgerFormState = {
  date: "2026-01-15",
  amount: "100.00",
  description: "Groceries",
  ref: "",
  sourceAccountId: "bank",
  destinationAccountId: "expense",
  categoryId: "food",
  subcategoryId: "",
  tagIds: ["a", "b"],
};

function draft(id: string, change: Partial<LedgerFormState> = {}): BulkDraft {
  return { id, original: form, form: { ...form, ...change } };
}

const untouched = {
  noChangeValue: NO_CHANGE,
  applySource: NO_CHANGE,
  applyDestination: NO_CHANGE,
  applyDate: "",
  applyAmount: "",
  applyDescription: "",
  applyRef: "",
  applyCategory: NO_CHANGE,
  applySubcategory: NO_CHANGE,
};

describe("bulk edit plan", () => {
  test("rows that only differ in tag order or whitespace are not changes", () => {
    const plan = planSave([draft("1", { tagIds: ["b", "a"], description: " Groceries " })]);
    expect(plan).toEqual({ kind: "no_changes" });
  });

  test("only changed rows are sent", () => {
    const plan = planSave([draft("1"), draft("2", { description: "Rent" })]);
    if (plan.kind !== "ready") {
      throw new Error(`unexpected plan ${plan.kind}`);
    }
    expect(plan.items.map((item) => item.id)).toEqual(["2"]);
    expect(plan.items[0]?.description).toBe("Rent");
  });

  test("an invalid changed row blocks the save and is reported", () => {
    const plan = planSave([draft("1"), draft("2", { destinationAccountId: "bank" })]);
    if (plan.kind !== "validation_failed") {
      throw new Error(`unexpected plan ${plan.kind}`);
    }
    expect(plan.rowErrorIds).toEqual(["2"]);
    expect(plan.messages).toEqual(["Source and destination must be different accounts."]);
  });

  test("stamping nothing yields no patch and a bad amount yields an error", () => {
    expect(stampPatch(untouched)).toBeNull();
    expect(stampPatch({ ...untouched, applyAmount: "-5" })).toEqual({
      error: "Enter a valid amount.",
    });
  });

  test("stamping a category clears the subcategory", () => {
    expect(stampPatch({ ...untouched, applyCategory: "travel" })).toEqual({
      patch: { categoryId: "travel", subcategoryId: "" },
    });
  });

  test("the subcategory picker follows the stamped or the one shared category", () => {
    expect(parentCategory("travel", [draft("1")])).toBe("travel");
    expect(parentCategory(NO_CHANGE, [draft("1"), draft("2")])).toBe("food");
    expect(parentCategory(NO_CHANGE, [draft("1"), draft("2", { categoryId: "rent" })])).toBeNull();
  });
});
