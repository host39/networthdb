import type {
  Transaction,
  TransactionInput,
  TransactionParty,
  TransactionUpdate,
} from "@networthdb/contracts";
import { isOwn } from "@web/utils/accounts";

/** What a transaction did to the balance of `accountId`. */
export function effect(transaction: Transaction, accountId: string): number {
  return transaction.destination.id === accountId ? transaction.amount : -transaction.amount;
}

export function counterpart(transaction: Transaction, accountId: string): TransactionParty {
  return transaction.source.id === accountId ? transaction.destination : transaction.source;
}

/** The account a transaction belongs to when no ledger is open: one of the person's own. */
export function ownParty(transaction: Transaction): TransactionParty {
  return isOwn(transaction.source.accountType) ? transaction.source : transaction.destination;
}

/** Between two of the person's own accounts. */
export function isTransfer(transaction: Transaction): boolean {
  return isOwn(transaction.source.accountType) && isOwn(transaction.destination.accountType);
}

/**
 * The balance after each row, newest first, from the balance after the first one. Only right when
 * no filter hides rows in between.
 */
export function runningBalances(
  rows: Transaction[],
  accountId: string,
  afterFirst: number
): Map<string, number> {
  const balances = new Map<string, number>();
  let balance = afterFirst;
  for (const row of rows) {
    balances.set(row.id, balance);
    balance -= effect(row, accountId);
  }
  return balances;
}

export type TextEdit =
  | { kind: "keep" }
  | { kind: "set"; value: string }
  | { kind: "prepend"; value: string }
  | { kind: "append"; value: string }
  | { kind: "replace"; find: string; value: string };

export type BulkEdit = {
  /** `null` clears both; `undefined` keeps them. */
  category?: { id: string; subcategoryId?: string } | null;
  tags: { kind: "keep" } | { kind: "clear" } | { kind: "add" | "replace"; ids: string[] };
  description: TextEdit;
  /** `null` clears it; `undefined` keeps it. */
  reference?: string | null;
  /** The account on the other side. */
  counterpartId?: string;
};

export const NO_EDIT: BulkEdit = { tags: { kind: "keep" }, description: { kind: "keep" } };

export function transactionUpdate(transaction: Transaction): TransactionUpdate {
  return {
    id: transaction.id,
    date: transaction.date,
    amount: transaction.amount,
    sourceAccountId: transaction.source.id,
    destinationAccountId: transaction.destination.id,
    description: transaction.description,
    refNo: transaction.refNo ?? undefined,
    categoryId: transaction.category?.id,
    subcategoryId: transaction.subcategory?.id,
    tagIds: transaction.tags.map((tag) => tag.id),
  };
}

function editText(text: string, edit: TextEdit): string {
  switch (edit.kind) {
    case "keep":
      return text;
    case "set":
      return edit.value;
    case "prepend":
      return `${edit.value} ${text}`;
    case "append":
      return `${text} ${edit.value}`;
    case "replace":
      return edit.find ? text.split(edit.find).join(edit.value).trim() : text;
  }
}

function editTags(ids: string[], edit: BulkEdit["tags"]): string[] {
  if (edit.kind === "keep") return ids;
  if (edit.kind === "clear") return [];
  return edit.kind === "replace" ? edit.ids : [...new Set([...ids, ...edit.ids])];
}

/** The transaction with a bulk edit applied, seen from `accountId`. */
export function applyEdit(
  transaction: Transaction,
  accountId: string,
  edit: BulkEdit
): TransactionUpdate {
  const update = transactionUpdate(transaction);
  update.updatedAt = transaction.updatedAt;
  update.tagIds = editTags(update.tagIds, edit.tags);
  update.description = editText(update.description, edit.description);
  if (edit.category !== undefined) {
    update.categoryId = edit.category?.id;
    update.subcategoryId = edit.category?.subcategoryId;
  }
  if (edit.reference !== undefined) update.refNo = edit.reference ?? undefined;
  if (edit.counterpartId) {
    if (transaction.source.id === accountId) update.destinationAccountId = edit.counterpartId;
    else update.sourceAccountId = edit.counterpartId;
  }
  return update;
}

export function withoutId({ id: _, ...input }: TransactionUpdate): TransactionInput {
  return input;
}
