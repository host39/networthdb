// Zod schemas for the API contracts. The Rust structs in `packages/contracts/src/` are the source
// of truth: `make contracts` regenerates the types in `ts/generated/`, and each schema below must
// satisfy its generated type, so drift fails `pnpm type-check`.

import type { Account } from "@contracts/generated/Account";
import type { AccountAmount } from "@contracts/generated/AccountAmount";
import type { AccountDetails } from "@contracts/generated/AccountDetails";
import type { AccountListItem } from "@contracts/generated/AccountListItem";
import type { AccountType } from "@contracts/generated/AccountType";
import type { ApplyReport } from "@contracts/generated/ApplyReport";
import type { Balance } from "@contracts/generated/Balance";
import type { BalanceGap } from "@contracts/generated/BalanceGap";
import type { BalanceStatus } from "@contracts/generated/BalanceStatus";
import type { BenefitCondition } from "@contracts/generated/BenefitCondition";
import type { BenefitConfidence } from "@contracts/generated/BenefitConfidence";
import type { BenefitStatus } from "@contracts/generated/BenefitStatus";
import type { Bucket } from "@contracts/generated/Bucket";
import type { CalendarYear } from "@contracts/generated/CalendarYear";
import type { CardBenefit } from "@contracts/generated/CardBenefit";
import type { CardCatalog } from "@contracts/generated/CardCatalog";
import type { CardSource } from "@contracts/generated/CardSource";
import type { CardSummary } from "@contracts/generated/CardSummary";
import type { Cashflow } from "@contracts/generated/Cashflow";
import type { CatalogKind } from "@contracts/generated/CatalogKind";
import type { Category } from "@contracts/generated/Category";
import type { ComparedBenefit } from "@contracts/generated/ComparedBenefit";
import type { ConditionKind } from "@contracts/generated/ConditionKind";
import type { CoverageGap } from "@contracts/generated/CoverageGap";
import type { CoverageSegment } from "@contracts/generated/CoverageSegment";
import type { Dashboard } from "@contracts/generated/Dashboard";
import type { DeletedTransactions } from "@contracts/generated/DeletedTransactions";
import type { DeviceEncryption } from "@contracts/generated/DeviceEncryption";
import type { DeviceProgram } from "@contracts/generated/DeviceProgram";
import type { DeviceStatus } from "@contracts/generated/DeviceStatus";
import type { EncryptionStatus } from "@contracts/generated/EncryptionStatus";
import type { ErrorResponse } from "@contracts/generated/ErrorResponse";
import type { HealthResponse } from "@contracts/generated/HealthResponse";
import type { JobStatus } from "@contracts/generated/JobStatus";
import type { MailedStatement } from "@contracts/generated/MailedStatement";
import type { MailRules } from "@contracts/generated/MailRules";
import type { MailSource } from "@contracts/generated/MailSource";
import type { MailSourceSettings } from "@contracts/generated/MailSourceSettings";
import type { NamedAmount } from "@contracts/generated/NamedAmount";
import type { NetWorth } from "@contracts/generated/NetWorth";
import type { RangeSummary } from "@contracts/generated/RangeSummary";
import type { ReadyResponse } from "@contracts/generated/ReadyResponse";
import type { RecoveryKeyResponse } from "@contracts/generated/RecoveryKeyResponse";
import type { RestoredBackup } from "@contracts/generated/RestoredBackup";
import type { RewardKind } from "@contracts/generated/RewardKind";
import type { RootResponse } from "@contracts/generated/RootResponse";
import type { Rule } from "@contracts/generated/Rule";
import type { RuleGroup } from "@contracts/generated/RuleGroup";
import type { RuleTest } from "@contracts/generated/RuleTest";
import type { SeriesPoint } from "@contracts/generated/SeriesPoint";
import type { Statement } from "@contracts/generated/Statement";
import type { StatementFile } from "@contracts/generated/StatementFile";
import type { StatementOverview } from "@contracts/generated/StatementOverview";
import type { SupportedBank } from "@contracts/generated/SupportedBank";
import type { SyncJob } from "@contracts/generated/SyncJob";
import type { SyncReport } from "@contracts/generated/SyncReport";
import type { SystemAccount } from "@contracts/generated/SystemAccount";
import type { Tag } from "@contracts/generated/Tag";
import type { TaxonomyRef } from "@contracts/generated/TaxonomyRef";
import type { TextRules } from "@contracts/generated/TextRules";
import type { Transaction } from "@contracts/generated/Transaction";
import type { TransactionImport } from "@contracts/generated/TransactionImport";
import type { TransactionParty } from "@contracts/generated/TransactionParty";
import type { TypeAmount } from "@contracts/generated/TypeAmount";
import type { UpdatedTransactions } from "@contracts/generated/UpdatedTransactions";
import type { UploadOutcome } from "@contracts/generated/UploadOutcome";
import type { YearLayout } from "@contracts/generated/YearLayout";
import { z } from "zod";

export type { Account } from "@contracts/generated/Account";
export type { AccountAmount } from "@contracts/generated/AccountAmount";
export type { AccountDetails } from "@contracts/generated/AccountDetails";
export type { AccountListItem } from "@contracts/generated/AccountListItem";
export type { AccountType } from "@contracts/generated/AccountType";
export type { ApplyReport } from "@contracts/generated/ApplyReport";
export type { ApplyRulesRequest } from "@contracts/generated/ApplyRulesRequest";
export type { Balance } from "@contracts/generated/Balance";
export type { BalanceGap } from "@contracts/generated/BalanceGap";
export type { BalanceStatus } from "@contracts/generated/BalanceStatus";
export type { BatchTransactionsRequest } from "@contracts/generated/BatchTransactionsRequest";
export type { BenefitCondition } from "@contracts/generated/BenefitCondition";
export type { BenefitConfidence } from "@contracts/generated/BenefitConfidence";
export type { BenefitStatus } from "@contracts/generated/BenefitStatus";
export type { Bucket } from "@contracts/generated/Bucket";
export type { CalendarYear } from "@contracts/generated/CalendarYear";
export type { CardBenefit } from "@contracts/generated/CardBenefit";
export type { CardCatalog } from "@contracts/generated/CardCatalog";
export type { CardSource } from "@contracts/generated/CardSource";
export type { CardSummary } from "@contracts/generated/CardSummary";
export type { Cashflow } from "@contracts/generated/Cashflow";
export type { CatalogKind } from "@contracts/generated/CatalogKind";
export type { Category } from "@contracts/generated/Category";
export type { ComparedBenefit } from "@contracts/generated/ComparedBenefit";
export type { ConditionKind } from "@contracts/generated/ConditionKind";
export type { ConnectRequest } from "@contracts/generated/ConnectRequest";
export type { CoverageGap } from "@contracts/generated/CoverageGap";
export type { CoverageSegment } from "@contracts/generated/CoverageSegment";
export type { CreateAccountRequest } from "@contracts/generated/CreateAccountRequest";
export type { CreateCategoryRequest } from "@contracts/generated/CreateCategoryRequest";
export type { CreateRuleGroupRequest } from "@contracts/generated/CreateRuleGroupRequest";
export type { CreateRuleRequest } from "@contracts/generated/CreateRuleRequest";
export type { CreateTagRequest } from "@contracts/generated/CreateTagRequest";
export type { Dashboard } from "@contracts/generated/Dashboard";
export type { DeletedTransactions } from "@contracts/generated/DeletedTransactions";
export type { DeleteTransactionsRequest } from "@contracts/generated/DeleteTransactionsRequest";
export type { DetailsResponse } from "@contracts/generated/DetailsResponse";
export type { DeviceEncryption } from "@contracts/generated/DeviceEncryption";
export type { DeviceEncryptionState } from "@contracts/generated/DeviceEncryptionState";
export type { DeviceProgram } from "@contracts/generated/DeviceProgram";
export type { DeviceStatus } from "@contracts/generated/DeviceStatus";
export type { EncryptionStatus } from "@contracts/generated/EncryptionStatus";
export type { ErrorResponse } from "@contracts/generated/ErrorResponse";
export type { ExportBackupRequest } from "@contracts/generated/ExportBackupRequest";
export type { HealthResponse } from "@contracts/generated/HealthResponse";
export type { JobStatus } from "@contracts/generated/JobStatus";
export type { ListResponse } from "@contracts/generated/ListResponse";
export type { MailedStatement } from "@contracts/generated/MailedStatement";
export type { MailRules } from "@contracts/generated/MailRules";
export type { MailSource } from "@contracts/generated/MailSource";
export type { MailSourceInput } from "@contracts/generated/MailSourceInput";
export type { MailSourceSettings } from "@contracts/generated/MailSourceSettings";
export type { NamedAmount } from "@contracts/generated/NamedAmount";
export type { NetWorth } from "@contracts/generated/NetWorth";
export type { NewKeyRequest } from "@contracts/generated/NewKeyRequest";
export type { ProgramAccess } from "@contracts/generated/ProgramAccess";
export type { RangeSummary } from "@contracts/generated/RangeSummary";
export type { ReadyResponse } from "@contracts/generated/ReadyResponse";
export type { RenameRequest } from "@contracts/generated/RenameRequest";
export type { RestoredBackup } from "@contracts/generated/RestoredBackup";
export type { RewardKind } from "@contracts/generated/RewardKind";
export type { RootResponse } from "@contracts/generated/RootResponse";
export type { Rule } from "@contracts/generated/Rule";
export type { RuleGroup } from "@contracts/generated/RuleGroup";
export type { RuleTest } from "@contracts/generated/RuleTest";
export type { SaveMailSourceRequest } from "@contracts/generated/SaveMailSourceRequest";
export type { SeriesPoint } from "@contracts/generated/SeriesPoint";
export type { SetProgramRequest } from "@contracts/generated/SetProgramRequest";
export type { Statement } from "@contracts/generated/Statement";
export type { StatementFile } from "@contracts/generated/StatementFile";
export type { StatementOverview } from "@contracts/generated/StatementOverview";
export type { SupportedBank } from "@contracts/generated/SupportedBank";
export type { SyncJob } from "@contracts/generated/SyncJob";
export type { SyncReport } from "@contracts/generated/SyncReport";
export type { SystemAccount } from "@contracts/generated/SystemAccount";
export type { Tag } from "@contracts/generated/Tag";
export type { TaxonomyRef } from "@contracts/generated/TaxonomyRef";
export type { TestRuleRequest } from "@contracts/generated/TestRuleRequest";
export type { TextRules } from "@contracts/generated/TextRules";
export type { Transaction } from "@contracts/generated/Transaction";
export type { TransactionImport } from "@contracts/generated/TransactionImport";
export type { TransactionInput } from "@contracts/generated/TransactionInput";
export type { TransactionParty } from "@contracts/generated/TransactionParty";
export type { TransactionUpdate } from "@contracts/generated/TransactionUpdate";
export type { TypeAmount } from "@contracts/generated/TypeAmount";
export type { UnlockRequest } from "@contracts/generated/UnlockRequest";
export type { UnlockWay } from "@contracts/generated/UnlockWay";
export type { UnlockWayKind } from "@contracts/generated/UnlockWayKind";
export type { UpdateAccountRequest } from "@contracts/generated/UpdateAccountRequest";
export type { UpdatedTransactions } from "@contracts/generated/UpdatedTransactions";
export type { UpdateRuleGroupRequest } from "@contracts/generated/UpdateRuleGroupRequest";
export type { UpdateRuleRequest } from "@contracts/generated/UpdateRuleRequest";
export type { UpdateTransactionsRequest } from "@contracts/generated/UpdateTransactionsRequest";
export type { UploadOutcome } from "@contracts/generated/UploadOutcome";
export type { YearLayout } from "@contracts/generated/YearLayout";

export const REQUEST_ID_HEADER = "X-Request-Id";

export const rootResponseSchema = z.object({
  status: z.string(),
}) satisfies z.ZodType<RootResponse>;

export const healthResponseSchema = z.object({
  status: z.string(),
}) satisfies z.ZodType<HealthResponse>;

export const readyResponseSchema = z.object({
  status: z.string(),
  database: z.string(),
}) satisfies z.ZodType<ReadyResponse>;

export const errorResponseSchema = z.object({
  error: z.string(),
  code: z.string().optional(),
  field: z.string().optional(),
  details: z.record(z.string(), z.json()).optional(),
  requestId: z.string().optional(),
}) satisfies z.ZodType<ErrorResponse>;

export const accountTypeSchema = z.enum([
  "bank",
  "credit_card",
  "loan",
  "stocks",
  "bonds",
  "mutual_funds",
  "unknown",
  "revenue",
  "expense",
  "tumbler",
]) satisfies z.ZodType<AccountType>;

export const accountSchema = z.object({
  id: z.string(),
  label: z.string(),
  accountType: accountTypeSchema,
  bank: z.string(),
  variant: z.string().nullable(),
  openingDate: z.string(),
  closingDate: z.string().nullable(),
  accountNumber: z.string(),
  hasPasswords: z.boolean(),
  hasMailSettings: z.boolean(),
  hasStatementRules: z.boolean(),
}) satisfies z.ZodType<Account>;

export const accountAmountSchema = z.object({
  accountId: z.string(),
  label: z.string(),
  accountType: accountTypeSchema,
  amount: z.number().int(),
  transactionCount: z.number().int(),
}) satisfies z.ZodType<AccountAmount>;

export const mailRulesSchema = z.object({
  subjects: z.array(z.string()),
  bodyContains: z.array(z.string()),
  fromAddresses: z.array(z.string()),
}) satisfies z.ZodType<MailRules>;

export const textRulesSchema = z.object({
  textContains: z.array(z.string()),
  textNotContains: z.array(z.string()),
}) satisfies z.ZodType<TextRules>;

export const accountDetailsSchema = accountSchema.extend({
  passwords: z.array(z.string()).optional(),
  mail: mailRulesSchema.nullable(),
  statement: textRulesSchema.nullable(),
  id: z.string(),
}) satisfies z.ZodType<AccountDetails>;

export const accountListItemSchema = accountSchema.extend({
  currentBalance: z.number().int(),
  id: z.string(),
}) satisfies z.ZodType<AccountListItem>;

export const applyReportSchema = z.object({
  matched: z.number().int(),
  mutated: z.number().int(),
  deleted: z.number().int(),
  skipped: z.number().int(),
  accountIds: z.array(z.string()),
  earliestDate: z.string().nullable(),
  warnings: z.array(z.string()),
  dryRun: z.boolean(),
}) satisfies z.ZodType<ApplyReport>;

export const balanceSchema = z.object({
  on: z.string(),
  balance: z.number().int(),
}) satisfies z.ZodType<Balance>;

export const balanceStatusSchema = z.enum([
  "matched",
  "mismatched",
  "discontinuity",
]) satisfies z.ZodType<BalanceStatus>;

export const balanceGapSchema = z.object({
  month: z.string(),
  status: balanceStatusSchema,
}) satisfies z.ZodType<BalanceGap>;

export const bucketSchema = z.enum(["day", "week", "month"]) satisfies z.ZodType<Bucket>;

export const calendarYearSchema = z.object({
  year: z.string(),
  months: z.array(z.string()),
}) satisfies z.ZodType<CalendarYear>;

export const cardSummarySchema = z.object({
  bank: z.string(),
  variant: z.string(),
  displayName: z.string(),
  kind: z.enum(["named", "sole_product", "parser_fallback"]) satisfies z.ZodType<CatalogKind>,
  rewardKind: z.enum([
    "points",
    "cashback",
    "partner_wallet",
    "mixed",
    "unknown",
  ]) satisfies z.ZodType<RewardKind>,
  tags: z.array(z.string()),
  officialProductUrl: z.string().nullable(),
  mitcUrl: z.string().nullable(),
}) satisfies z.ZodType<CardSummary>;

export const benefitConditionSchema = z.object({
  kind: z.enum([
    "spend",
    "cap",
    "channel",
    "merchant",
    "network",
    "txn_range",
    "other",
  ]) satisfies z.ZodType<ConditionKind>,
  summary: z.string(),
}) satisfies z.ZodType<BenefitCondition>;

export const cardBenefitSchema = z.object({
  slot: z.string(),
  group: z.string(),
  label: z.string(),
  status: z.enum([
    "yes",
    "conditional",
    "depends",
    "unknown",
    "not_offered",
  ]) satisfies z.ZodType<BenefitStatus>,
  summary: z.string(),
  confidence: z.enum([
    "verified_mitc",
    "verified_product_page",
    "conflict",
    "unknown",
  ]) satisfies z.ZodType<BenefitConfidence>,
  conditions: z.array(benefitConditionSchema),
  notes: z.string().nullable(),
}) satisfies z.ZodType<CardBenefit>;

export const cardSourceSchema = z.object({
  url: z.string(),
  retrievedAt: z.string(),
  label: z.string(),
}) satisfies z.ZodType<CardSource>;

export const cardCatalogSchema = cardSummarySchema.extend({
  cobrand: z.string().nullable(),
  networks: z.array(z.string()),
  researchedAt: z.string(),
  updatedAt: z.string(),
  sources: z.array(cardSourceSchema),
  conflicts: z.array(z.string()),
  disclaimer: z.string(),
  benefits: z.array(cardBenefitSchema),
}) satisfies z.ZodType<CardCatalog>;

export const comparedBenefitSchema = z.object({
  card: cardSummarySchema,
  benefit: cardBenefitSchema,
}) satisfies z.ZodType<ComparedBenefit>;

export const cashflowSchema = z.object({
  income: z.number().int(),
  spend: z.number().int(),
  net: z.number().int(),
  transfer: z.number().int(),
  incomeCount: z.number().int(),
  spendCount: z.number().int(),
  transferCount: z.number().int(),
  uncategorizedSpend: z.number().int(),
  uncategorizedSpendCount: z.number().int(),
  unknownCounterpart: z.number().int(),
  unknownCounterpartCount: z.number().int(),
}) satisfies z.ZodType<Cashflow>;

export const categorySchema = z.object({
  id: z.string(),
  parentId: z.string().nullable(),
  name: z.string(),
  createdAt: z.string(),
  updatedAt: z.string(),
}) satisfies z.ZodType<Category>;

export const coverageGapSchema = z.object({
  from: z.string(),
  to: z.string(),
  balancesMatch: z.boolean().nullable(),
}) satisfies z.ZodType<CoverageGap>;

export const coverageSegmentSchema = z.object({
  from: z.string(),
  to: z.string(),
  approximate: z.boolean(),
}) satisfies z.ZodType<CoverageSegment>;

export const namedAmountSchema = z.object({
  id: z.string().nullable(),
  name: z.string(),
  parentId: z.string().nullable(),
  amount: z.number().int(),
  transactionCount: z.number().int(),
}) satisfies z.ZodType<NamedAmount>;

export const typeAmountSchema = z.object({
  accountType: accountTypeSchema,
  amount: z.number().int(),
}) satisfies z.ZodType<TypeAmount>;

export const netWorthSchema = z.object({
  opening: z.number().int(),
  closing: z.number().int(),
  change: z.number().int(),
  byType: z.array(typeAmountSchema),
}) satisfies z.ZodType<NetWorth>;

export const seriesPointSchema = z.object({
  bucketStart: z.string(),
  income: z.number().int(),
  spend: z.number().int(),
}) satisfies z.ZodType<SeriesPoint>;

export const dashboardSchema = z.object({
  from: z.string(),
  to: z.string(),
  bucket: bucketSchema,
  cashflow: cashflowSchema,
  spendByCategory: z.array(namedAmountSchema),
  spendBySubcategory: z.array(namedAmountSchema),
  spendByAccount: z.array(accountAmountSchema),
  incomeByCategory: z.array(namedAmountSchema),
  series: z.array(seriesPointSchema),
  netWorth: netWorthSchema,
}) satisfies z.ZodType<Dashboard>;

export const deletedTransactionsSchema = z.object({
  deleted: z.number().int(),
}) satisfies z.ZodType<DeletedTransactions>;

export const rangeSummarySchema = z.object({
  from: z.string(),
  to: z.string(),
  opening: z.number().int(),
  closing: z.number().int(),
  amountCredit: z.number().int(),
  amountDebit: z.number().int(),
  transactionCount: z.number().int(),
}) satisfies z.ZodType<RangeSummary>;

export const ruleSchema = z.object({
  id: z.string(),
  groupId: z.string(),
  sortOrder: z.number().int(),
  active: z.boolean(),
  stopProcessing: z.boolean(),
  runOnCreate: z.boolean(),
  title: z.string(),
  description: z.string().nullable(),
  when: z.json(),
  actions: z.array(z.json()),
  createdAt: z.string(),
  updatedAt: z.string(),
}) satisfies z.ZodType<Rule>;

export const ruleGroupSchema = z.object({
  id: z.string(),
  sortOrder: z.number().int(),
  active: z.boolean(),
  title: z.string(),
  description: z.string().nullable(),
  createdAt: z.string(),
  updatedAt: z.string(),
}) satisfies z.ZodType<RuleGroup>;

export const ruleTestSchema = z.object({
  matched: z.boolean(),
  actions: z.array(z.json()),
  warnings: z.array(z.string()),
}) satisfies z.ZodType<RuleTest>;

export const statementFileSchema = z.object({
  format: z.string(),
  size: z.number().int(),
}) satisfies z.ZodType<StatementFile>;

export const supportedBankSchema = z.object({
  bank: z.string(),
  variants: z.array(z.string()),
}) satisfies z.ZodType<SupportedBank>;

export const mailedStatementSchema = z.object({
  id: z.string(),
  name: z.string(),
  sender: z.string(),
  sent: z.string().nullable(),
}) satisfies z.ZodType<MailedStatement>;

export const statementSchema = z.object({
  id: z.string(),
  period: z.string(),
  from: z.string(),
  to: z.string(),
  approximate: z.boolean(),
  annualMonths: z.array(z.string()).optional(),
  openingBalance: z.number().int().nullable(),
  closingBalance: z.number().int().nullable(),
  transactionsSynced: z.boolean(),
  importId: z.string().nullable(),
  files: z.array(statementFileSchema),
}) satisfies z.ZodType<Statement>;

export const yearLayoutSchema = z.enum(["calendar", "fiscal"]) satisfies z.ZodType<YearLayout>;

export const statementOverviewSchema = z.object({
  from: z.string(),
  to: z.string(),
  layout: yearLayoutSchema,
  years: z.array(calendarYearSchema),
  statements: z.array(statementSchema),
  segments: z.array(coverageSegmentSchema),
  gaps: z.array(coverageGapSchema),
  coveredMonths: z.array(z.string()),
  balanceGaps: z.array(balanceGapSchema),
}) satisfies z.ZodType<StatementOverview>;

export const systemAccountSchema = z.object({
  id: z.string(),
  label: z.string(),
  accountType: accountTypeSchema,
}) satisfies z.ZodType<SystemAccount>;

export const tagSchema = z.object({
  id: z.string(),
  name: z.string(),
  createdAt: z.string(),
  updatedAt: z.string(),
}) satisfies z.ZodType<Tag>;

export const taxonomyRefSchema = z.object({
  id: z.string(),
  name: z.string(),
}) satisfies z.ZodType<TaxonomyRef>;

export const transactionPartySchema = z.object({
  id: z.string(),
  label: z.string(),
  accountType: accountTypeSchema,
}) satisfies z.ZodType<TransactionParty>;

export const transactionSchema = z.object({
  id: z.string(),
  date: z.string(),
  amount: z.number().int(),
  source: transactionPartySchema,
  destination: transactionPartySchema,
  description: z.string(),
  refNo: z.string().nullable(),
  importId: z.string().nullable(),
  category: taxonomyRefSchema.nullable(),
  subcategory: taxonomyRefSchema.nullable(),
  tags: z.array(taxonomyRefSchema),
  createdAt: z.string(),
  updatedAt: z.string(),
}) satisfies z.ZodType<Transaction>;

export const transactionImportSchema = z.object({
  id: z.string(),
  accountId: z.string(),
  createdAt: z.string(),
}) satisfies z.ZodType<TransactionImport>;

export const updatedTransactionsSchema = z.object({
  updated: z.number().int(),
}) satisfies z.ZodType<UpdatedTransactions>;

export const uploadOutcomeSchema = z.object({
  statement: statementSchema,
  transactions: z.number().int().nullable(),
}) satisfies z.ZodType<UploadOutcome>;

export const mailSourceSettingsSchema = z.discriminatedUnion("kind", [
  z.object({
    kind: z.literal("imap"),
    host: z.string(),
    port: z.number().int(),
    username: z.string(),
    folder: z.string(),
  }),
  z.object({ kind: z.literal("thunderbird"), profile: z.string() }),
]) satisfies z.ZodType<MailSourceSettings>;

export const mailSourceSchema = z.object({
  id: z.string(),
  label: z.string(),
  settings: mailSourceSettingsSchema,
  createdAt: z.string(),
  updatedAt: z.string(),
}) satisfies z.ZodType<MailSource>;

export const jobStatusSchema = z.enum([
  "queued",
  "running",
  "completed",
  "failed",
  "cancelled",
]) satisfies z.ZodType<JobStatus>;

export const syncReportSchema = z.object({
  found: z.number().int(),
  read: z.number().int(),
  matched: z.number().int(),
  stored: z.number().int(),
  pending: z.number().int().default(0),
  known: z.number().int(),
  other: z.number().int(),
  skipped: z.number().int(),
  warnings: z.array(z.string()),
}) satisfies z.ZodType<SyncReport>;

export const syncJobSchema = z.object({
  id: z.string(),
  accountId: z.string(),
  status: jobStatusSchema,
  report: syncReportSchema,
  error: z.string().nullable(),
  createdAt: z.string(),
  finishedAt: z.string().nullable(),
}) satisfies z.ZodType<SyncJob>;

export const restoredBackupSchema = z.object({
  accounts: z.number().int(),
  transactions: z.number().int(),
  statements: z.number().int(),
  files: z.number().int(),
}) satisfies z.ZodType<RestoredBackup>;

/** Only the apps answer this, never the server. */
export const deviceStatusSchema = z.object({
  server: z.string().nullable(),
}) satisfies z.ZodType<DeviceStatus>;

export const deviceEncryptionSchema = z.object({
  state: z.enum(["off", "locked", "unproven", "loading", "turning_on", "turning_off", "on"]),
  isElsewhere: z.boolean(),
  problem: z.string().nullable(),
  unsent: z.number().int(),
  isRemembered: z.boolean(),
  ways: z.array(
    z.object({
      id: z.string(),
      kind: z.enum(["password", "passphrase", "recovery_key"]),
      label: z.string(),
      isStale: z.boolean(),
    })
  ),
}) satisfies z.ZodType<DeviceEncryption>;

export const deviceProgramSchema = z.object({
  access: z.enum(["read", "write"]),
  url: z.string(),
  token: z.string(),
}) satisfies z.ZodType<DeviceProgram>;

export const recoveryKeySchema = z.object({
  recoveryKey: z.string(),
}) satisfies z.ZodType<RecoveryKeyResponse>;

/** What the server knows about the encryption of an account. */
export const encryptionStatusSchema = z.object({
  kid: z.string().nullable(),
  phase: z.enum(["sealing", "sealed", "opening", "opened"]).nullable(),
  version: z.number().int(),
}) satisfies z.ZodType<EncryptionStatus>;

/** `{ items, total }` list envelope around `item`. */
export function listResponseSchema<T extends z.ZodType>(item: T) {
  return z.object({
    items: z.array(item),
    total: z.number().int().nonnegative(),
  });
}

/** `{ data }` details envelope around `data`. Pass `schema.nullable()` when absence is valid. */
export function detailsResponseSchema<T extends z.ZodType>(data: T) {
  return z.object({ data });
}
