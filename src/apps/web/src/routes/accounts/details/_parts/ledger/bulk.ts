import { BULK_TRANSACTION_LIMIT } from "@web/routes/accounts/details/_parts/ledger/helpers";
import type { LedgerFormState } from "@web/routes/accounts/details/_parts/ledger/TransactionFormFields";
import type {
  TransactionApi,
  UpdateTransactionBody,
} from "@web/utils/api/routes/transactions/types";
import { DEFAULT_LIST_PAGE_SIZE } from "@web/utils/constants";
import { formatIntegerAsRupee, parseRupeeToInteger } from "@web/utils/money";

export const BULK_EDIT_LIMIT = BULK_TRANSACTION_LIMIT;
const MAX_TAGS_PER_TRANSACTION = 20;
export const NO_CHANGE = "__no_change";

export type BulkDraft = {
  id: string;
  original: LedgerFormState;
  form: LedgerFormState;
};

function transactionToForm(row: TransactionApi): LedgerFormState {
  return {
    date: row.date,
    amount: formatIntegerAsRupee(row.amount),
    description: row.description,
    ref: row.refNo ?? "",
    sourceAccountId: row.source.id,
    destinationAccountId: row.destination.id,
    categoryId: row.category?.id ?? "",
    subcategoryId: row.subcategory?.id ?? "",
    tagIds: row.tags.map((tag) => tag.id),
  };
}

function formToPayload(form: LedgerFormState): UpdateTransactionBody | null {
  const trimmedDescription = form.description.trim();
  if (!trimmedDescription || !form.sourceAccountId || !form.destinationAccountId) {
    return null;
  }
  let amount: number;
  try {
    amount = parseRupeeToInteger(form.amount);
  } catch {
    return null;
  }
  if (amount <= 0) {
    return null;
  }
  return {
    date: form.date,
    amount,
    sourceAccountId: form.sourceAccountId,
    destinationAccountId: form.destinationAccountId,
    description: trimmedDescription,
    refNo: form.ref.trim() ? form.ref.trim() : null,
    categoryId: form.categoryId || null,
    subcategoryId: form.subcategoryId || null,
    tagIds: form.tagIds,
  };
}

function samePayload(left: LedgerFormState, right: LedgerFormState): boolean {
  const a = formToPayload(left);
  const b = formToPayload(right);
  if (!a || !b) {
    return JSON.stringify(left) === JSON.stringify(right);
  }
  return (
    a.date === b.date &&
    a.amount === b.amount &&
    a.sourceAccountId === b.sourceAccountId &&
    a.destinationAccountId === b.destinationAccountId &&
    a.description === b.description &&
    a.refNo === b.refNo &&
    a.categoryId === b.categoryId &&
    a.subcategoryId === b.subcategoryId &&
    [...(a.tagIds ?? [])].sort().join(",") === [...(b.tagIds ?? [])].sort().join(",")
  );
}

function rowErrors(form: LedgerFormState): string[] {
  const messages: string[] = [];
  if (!form.description.trim()) {
    messages.push("Description is required.");
  }
  try {
    if (parseRupeeToInteger(form.amount) <= 0) {
      messages.push("Enter a valid amount.");
    }
  } catch {
    messages.push("Enter a valid amount.");
  }
  if (!form.sourceAccountId || !form.destinationAccountId) {
    messages.push("Source and destination accounts are required.");
  } else if (form.sourceAccountId === form.destinationAccountId) {
    messages.push("Source and destination must be different accounts.");
  }
  if (form.tagIds.length > MAX_TAGS_PER_TRANSACTION) {
    messages.push(`A transaction can have at most ${MAX_TAGS_PER_TRANSACTION} tags.`);
  }
  return messages;
}

export function rowsToDrafts(rows: TransactionApi[]): BulkDraft[] {
  return rows.map((row) => {
    const form = transactionToForm(row);
    return { id: row.id, original: form, form };
  });
}

export function parentCategory(applyCategory: string, drafts: BulkDraft[]): string | null {
  if (applyCategory !== NO_CHANGE) {
    return applyCategory;
  }
  const ids = new Set(drafts.map((draft) => draft.form.categoryId));
  if (ids.size === 1) {
    return [...ids][0] ?? "";
  }
  return null;
}

type SavePlan =
  | { kind: "no_changes" }
  | {
      kind: "validation_failed";
      messages: string[];
      rowErrorIds: string[];
      page: number;
    }
  | { kind: "ready"; items: Array<{ id: string } & UpdateTransactionBody> };

export function planSave(drafts: BulkDraft[]): SavePlan {
  const changed = drafts.filter((draft) => !samePayload(draft.original, draft.form));
  if (changed.length === 0) {
    return { kind: "no_changes" };
  }
  const invalid = changed.filter((draft) => rowErrors(draft.form).length > 0);
  if (invalid.length > 0) {
    const firstIndex = drafts.findIndex((draft) => draft.id === invalid[0]?.id);
    return {
      kind: "validation_failed",
      messages: invalid
        .slice(0, 3)
        .flatMap((draft) => rowErrors(draft.form).map((message) => message)),
      rowErrorIds: invalid.map((draft) => draft.id),
      page: firstIndex >= 0 ? Math.floor(firstIndex / DEFAULT_LIST_PAGE_SIZE) : 0,
    };
  }
  const items = changed.flatMap((draft) => {
    const body = formToPayload(draft.form);
    return body ? [{ id: draft.id, ...body }] : [];
  });
  return { kind: "ready", items };
}

export type StampInput = {
  noChangeValue: string;
  applySource: string;
  applyDestination: string;
  applyDate: string;
  applyAmount: string;
  applyDescription: string;
  applyRef: string;
  applyCategory: string;
  applySubcategory: string;
};

export function stampPatch(
  input: StampInput
): { patch: Partial<LedgerFormState> } | { error: string } | null {
  const patch: Partial<LedgerFormState> = {};
  const noChange = input.noChangeValue;

  if (input.applySource !== noChange) {
    patch.sourceAccountId = input.applySource;
  }
  if (input.applyDestination !== noChange) {
    patch.destinationAccountId = input.applyDestination;
  }
  if (input.applyDate.trim()) {
    patch.date = input.applyDate.trim();
  }
  if (input.applyAmount.trim()) {
    try {
      const amount = parseRupeeToInteger(input.applyAmount.trim());
      if (amount <= 0) {
        return { error: "Enter a valid amount." };
      }
      patch.amount = formatIntegerAsRupee(amount);
    } catch {
      return { error: "Enter a valid amount." };
    }
  }
  if (input.applyDescription.trim()) {
    patch.description = input.applyDescription.trim();
  }
  if (input.applyRef.trim()) {
    patch.ref = input.applyRef.trim();
  }
  if (input.applyCategory !== noChange) {
    patch.categoryId = input.applyCategory;
    patch.subcategoryId = "";
  }
  if (input.applySubcategory !== noChange) {
    patch.subcategoryId = input.applySubcategory;
  }

  if (Object.keys(patch).length === 0) {
    return null;
  }
  return { patch };
}
