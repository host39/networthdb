// The endpoints of the books: accounts, transactions, statements, rules and the rest.

import {
  type ApplyRulesRequest,
  accountDetailsSchema,
  accountListItemSchema,
  accountSchema,
  applyReportSchema,
  balanceSchema,
  type CreateAccountRequest,
  type CreateRuleGroupRequest,
  type CreateRuleRequest,
  cardCatalogSchema,
  categorySchema,
  dashboardSchema,
  deletedTransactionsSchema,
  detailsResponseSchema,
  listResponseSchema,
  mailedStatementSchema,
  mailSourceSchema,
  rangeSummarySchema,
  restoredBackupSchema,
  ruleGroupSchema,
  ruleSchema,
  ruleTestSchema,
  type SaveMailSourceRequest,
  statementOverviewSchema,
  supportedBankSchema,
  syncJobSchema,
  systemAccountSchema,
  type TestRuleRequest,
  type Transaction,
  type TransactionInput,
  type TransactionUpdate,
  tagSchema,
  transactionSchema,
  type UpdateAccountRequest,
  type UpdateRuleGroupRequest,
  type UpdateRuleRequest,
  updatedTransactionsSchema,
  uploadOutcomeSchema,
} from "@networthdb/contracts";
import { type Query, request, send } from "@web/api/client";
import { today } from "@web/utils/dates";
import type { Range } from "@web/utils/period";
import { z } from "zod";

const API = "/api/v1";

/** The most rows one request changes. */
const BATCH = 5000;
/** The most rows one request reads. */
const PAGE = 10_000;

async function details<T extends z.ZodType>(
  schema: T,
  path: string,
  options?: Parameters<typeof request>[2]
): Promise<z.output<T>> {
  const answer = await request(detailsResponseSchema(schema), `${API}${path}`, options);
  // TypeScript cannot see through the envelope of a schema it does not know yet.
  return (answer as { data: z.output<T> }).data;
}

function list<T extends z.ZodType>(schema: T, path: string, query?: Query, signal?: AbortSignal) {
  return request(listResponseSchema(schema), `${API}${path}`, { query, signal });
}

async function items<T extends z.ZodType>(
  schema: T,
  path: string,
  query?: Query,
  signal?: AbortSignal
) {
  return (await list(schema, path, query, signal)).items;
}

const remove = (path: string) => send(`${API}${path}`, { method: "DELETE" });

export const listAccounts = (signal?: AbortSignal) =>
  items(accountListItemSchema, "/accounts", { status: "all", today: today() }, signal);
export const listSystemAccounts = (signal?: AbortSignal) =>
  items(systemAccountSchema, "/accounts/system", undefined, signal);
export const listBanks = (signal?: AbortSignal) =>
  items(supportedBankSchema, "/accounts/banks", undefined, signal);
export const getAccount = (id: string, signal?: AbortSignal) =>
  details(accountDetailsSchema, `/accounts/${id}`, { signal });
export const createAccount = (body: CreateAccountRequest) =>
  details(accountSchema, "/accounts", { method: "POST", body });
export const updateAccount = (id: string, body: UpdateAccountRequest) =>
  details(accountSchema, `/accounts/${id}`, { method: "PATCH", body });
export const deleteAccount = (id: string) => remove(`/accounts/${id}`);

export type TransactionQuery = Range & {
  word?: string;
  categoryId?: string;
  subcategoryId?: string;
  tagId?: string;
  counterpartAccountId?: string;
  uncategorizedSpend?: boolean;
  amountMin?: number;
  amountMax?: number;
};

const ledger = (accountId?: string) =>
  accountId ? `/accounts/${accountId}/transactions` : "/transactions";

/** Of one account, or of all without one. */
export const listTransactions = (
  accountId: string | undefined,
  query: TransactionQuery,
  page: { limit: number; offset?: number },
  signal?: AbortSignal
) => list(transactionSchema, ledger(accountId), { ...query, ...page }, signal);

export async function allTransactions(accountId: string | undefined, query: TransactionQuery) {
  const rows: Transaction[] = [];
  // The total can be cut (`countAll`), so only a page that is not full is the last one.
  for (;;) {
    const page = { limit: PAGE, offset: rows.length };
    const { items } = await listTransactions(accountId, query, page);
    rows.push(...items);
    if (items.length < PAGE) return rows;
  }
}

/** `null` when a rule deleted it right away. */
export const createTransaction = (accountId: string, body: TransactionInput) =>
  details(transactionSchema.nullable(), ledger(accountId), { method: "POST", body });
export const updateTransaction = (accountId: string, { id, ...body }: TransactionUpdate) =>
  details(transactionSchema, `${ledger(accountId)}/${id}`, { method: "PUT", body });

export async function updateTransactions(accountId: string, updates: TransactionUpdate[]) {
  let updated = 0;
  for (let start = 0; start < updates.length; start += BATCH) {
    const body = { items: updates.slice(start, start + BATCH) };
    const path = `${ledger(accountId)}/batch`;
    const answer = await details(updatedTransactionsSchema, path, { method: "PUT", body });
    updated += answer.updated;
  }
  return updated;
}

export async function deleteTransactions(
  accountId: string,
  targets: { id: string; updatedAt: string }[]
) {
  let deleted = 0;
  for (let start = 0; start < targets.length; start += BATCH) {
    const batch = targets.slice(start, start + BATCH);
    const body = {
      ids: batch.map(({ id }) => id),
      versions: Object.fromEntries(batch.map(({ id, updatedAt }) => [id, updatedAt])),
    };
    const path = `${ledger(accountId)}/batch/delete`;
    const answer = await details(deletedTransactionsSchema, path, { method: "POST", body });
    deleted += answer.deleted;
  }
  return deleted;
}

export const getSummary = (accountId: string, range: Range, signal?: AbortSignal) =>
  details(rangeSummarySchema, `${ledger(accountId)}/summary`, {
    query: { ...range, today: today() },
    signal,
  });
export const getBalance = async (accountId: string, on: string, signal?: AbortSignal) =>
  (await details(balanceSchema, `${ledger(accountId)}/balance`, { query: { on }, signal })).balance;

export const getStatements = (accountId: string, signal?: AbortSignal) =>
  details(statementOverviewSchema, `/accounts/${accountId}/statements`, { signal });

export async function uploadStatement(
  accountId: string,
  input: {
    file: File;
    period?: string;
    openingBalance?: number;
    closingBalance?: number;
    replaceEmptyMonths?: string[];
  }
) {
  const form = new FormData();
  if (input.period) form.set("period", input.period);
  if (input.openingBalance !== undefined) form.set("openingBalance", String(input.openingBalance));
  if (input.closingBalance !== undefined) form.set("closingBalance", String(input.closingBalance));
  if (input.replaceEmptyMonths?.length) {
    form.set("replaceEmptyMonths", input.replaceEmptyMonths.join(","));
  }
  form.set("file", input.file);
  const path = `${API}/accounts/${accountId}/statements`;
  const answer = await request(listResponseSchema(uploadOutcomeSchema), path, {
    method: "POST",
    form,
  });
  return answer.items;
}

export async function statementFile(accountId: string, statementId: string, format: string) {
  const path = `${API}/accounts/${accountId}/statements/${statementId}/files/${format}`;
  return (await send(path)).blob();
}
export const reimportStatement = (
  accountId: string,
  statementId: string,
  replaceEmptyMonths?: string[]
) =>
  send(`${API}/accounts/${accountId}/statements/${statementId}/sync`, {
    method: "POST",
    query: { replaceEmptyMonths: replaceEmptyMonths?.join(",") },
  });

export const deleteStatement = (accountId: string, statementId: string) =>
  send(`${API}/accounts/${accountId}/statements/${statementId}`, { method: "DELETE" });

export const deleteStatementFile = (
  accountId: string,
  statementId: string,
  format: string,
  months?: string[]
) =>
  send(`${API}/accounts/${accountId}/statements/${statementId}/files/${format}`, {
    method: "DELETE",
    query: { replaceEmptyMonths: months?.join(",") },
  });

export const pendingStatements = (accountId: string, signal?: AbortSignal) =>
  items(mailedStatementSchema, `/accounts/${accountId}/statements/mail`, undefined, signal);

export async function approveMailedStatement(accountId: string, id: string, months?: string[]) {
  const answer = await request(
    listResponseSchema(uploadOutcomeSchema),
    `${API}/accounts/${accountId}/statements/mail/${id}`,
    { method: "POST", query: { replaceEmptyMonths: months?.join(",") } }
  );
  return answer.items;
}

export const discardMailedStatement = (accountId: string, id: string) =>
  remove(`/accounts/${accountId}/statements/mail/${id}`);

export const syncAccount = (accountId: string) =>
  details(syncJobSchema, `/accounts/${accountId}/statements/sync`, { method: "POST" });
export const listJobs = (signal?: AbortSignal) => items(syncJobSchema, "/jobs", undefined, signal);
export const cancelJob = (id: string) => send(`${API}/jobs/${id}/cancel`, { method: "POST" });

export const getDashboard = (range: Range, signal?: AbortSignal) =>
  details(dashboardSchema, "/dashboard", { query: { ...range, today: today() }, signal });

export const listCategories = (signal?: AbortSignal) =>
  items(categorySchema, "/categories", undefined, signal);
export const createCategory = (name: string, parentId?: string) =>
  details(categorySchema, "/categories", { method: "POST", body: { name, parentId } });
export const renameCategory = (id: string, name: string) =>
  details(categorySchema, `/categories/${id}`, { method: "PATCH", body: { name } });
export const deleteCategory = (id: string) => remove(`/categories/${id}`);

export const listTags = (signal?: AbortSignal) => items(tagSchema, "/tags", undefined, signal);
export const createTag = (name: string) =>
  details(tagSchema, "/tags", { method: "POST", body: { name } });
export const renameTag = (id: string, name: string) =>
  details(tagSchema, `/tags/${id}`, { method: "PATCH", body: { name } });
export const deleteTag = (id: string) => remove(`/tags/${id}`);

export const listRuleGroups = (signal?: AbortSignal) =>
  items(ruleGroupSchema, "/rule-groups", undefined, signal);
export const createRuleGroup = (body: CreateRuleGroupRequest) =>
  details(ruleGroupSchema, "/rule-groups", { method: "POST", body });
export const updateRuleGroup = (id: string, body: UpdateRuleGroupRequest) =>
  details(ruleGroupSchema, `/rule-groups/${id}`, { method: "PATCH", body });
export const deleteRuleGroup = (id: string) => remove(`/rule-groups/${id}`);
export async function listRules(signal?: AbortSignal) {
  const groups = await listRuleGroups(signal);
  const rules = await Promise.all(
    groups.map((group) => items(ruleSchema, "/rules", { groupId: group.id }, signal))
  );
  return groups.map((group, index) => ({ group, rules: rules[index] ?? [] }));
}
export const createRule = (body: CreateRuleRequest) =>
  details(ruleSchema, "/rules", { method: "POST", body });
export const updateRule = (id: string, body: UpdateRuleRequest) =>
  details(ruleSchema, `/rules/${id}`, { method: "PATCH", body });
export const deleteRule = (id: string) => remove(`/rules/${id}`);
export const testRule = (body: TestRuleRequest) =>
  details(ruleTestSchema, "/rules/test", { method: "POST", body });
/** What to run. */
export type RuleScope = { kind: "group" | "rule"; id: string };
export const applyRules = (scope: RuleScope, body: ApplyRulesRequest) => {
  const path = scope.kind === "group" ? "rule-groups" : "rules";
  return details(applyReportSchema, `/${path}/${scope.id}/apply`, { method: "POST", body });
};

export const listCards = (signal?: AbortSignal) =>
  items(cardCatalogSchema, "/credit-cards/catalog/bulk", undefined, signal);

export const getSettings = (signal?: AbortSignal) =>
  details(z.record(z.string(), z.unknown()), "/settings", { signal });
export const putSettings = (body: unknown) =>
  details(z.record(z.string(), z.unknown()), "/settings", { method: "PUT", body });

export const listSources = (signal?: AbortSignal) =>
  items(mailSourceSchema, "/sources", undefined, signal);
export const createSource = (body: SaveMailSourceRequest) =>
  details(mailSourceSchema, "/sources", { method: "POST", body });
export const updateSource = (id: string, body: SaveMailSourceRequest) =>
  details(mailSourceSchema, `/sources/${id}`, { method: "PUT", body });
export const deleteSource = (id: string) => remove(`/sources/${id}`);

export const exportBackup = async (password: string) =>
  (await send(`${API}/backup/export`, { method: "POST", body: { password } })).blob();
export function restoreBackup(input: { file: File; password: string; replace: boolean }) {
  const form = new FormData();
  form.set("password", input.password);
  form.set("replace", String(input.replace));
  form.set("file", input.file);
  return details(restoredBackupSchema, "/backup/restore", { method: "POST", form });
}
