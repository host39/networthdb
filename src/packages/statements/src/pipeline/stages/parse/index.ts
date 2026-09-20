import type { PipelineRun } from "@ndb/core";
import { getHandler } from "@statements/banks/handlers/index";
import { isMonthlyBobExcel } from "@statements/banks/institutions/bob/shared/compare";
import type { Transaction } from "@statements/banks/parsers/common";
import { getParser } from "@statements/banks/parsers/index";
import type { StatementsEngineConfig } from "@statements/config/runtime";
import { openVaultStore } from "@statements/config/runtime";
import { raiseIfCancelled } from "@statements/engine/errors";
import {
  isAnnualPeriod,
  isCalendarYearPeriod,
  isFyPeriod,
  periodForYearKey,
  type YearDisplay,
} from "@statements/period/statement-period";
import type {
  ParseAccountResult,
  PreparedStatement,
} from "@statements/pipeline/stages/cleanup/models";
import { markTransactionsUnsyncedForPeriods } from "@statements/pipeline/stages/metadata/transactions-sync";
import { writeTransactionsCsv } from "@statements/pipeline/stages/parse/write-csv";
import {
  listMonthlyPdfRelatives,
  listMonthlyStatementCsvRelatives,
  statementCsvPeriodStem,
  statementTxtRelative,
  transactionsCsvRelative,
  vaultStatementPeriod,
} from "@statements/storage/vault/path";
import type { VaultStore } from "@statements/storage/vault/store";
import { parseISO } from "date-fns";

type StatementParser = ReturnType<typeof getParser>;

type PeriodTexts = {
  pdf: string | null;
  csv: string | null;
};

type DateRange = {
  start: Date;
  end: Date;
};

function excelIsLedger(
  account: PipelineRun["account"],
  period: string,
  csvText: string | null
): csvText is string {
  return account.bank === "bob" && csvText !== null && isMonthlyBobExcel(period, csvText);
}

function coverageYearDisplay(period: string, handlerDisplay: string): YearDisplay {
  if (isFyPeriod(period)) {
    return "fiscal_year";
  }
  if (isCalendarYearPeriod(period) || handlerDisplay === "calendar_year") {
    return "calendar_year";
  }
  return "fiscal_year";
}

function annualCoverageRanges(
  texts: Map<string, PeriodTexts>,
  account: PipelineRun["account"]
): DateRange[] {
  const handlerDisplay = getHandler(account.bank, account.variant ?? undefined).yearDisplay();
  const ranges: DateRange[] = [];
  for (const period of texts.keys()) {
    if (!isAnnualPeriod(period)) {
      continue;
    }
    const bounds = periodForYearKey(period, coverageYearDisplay(period, handlerDisplay));
    ranges.push({ start: parseISO(bounds.start), end: parseISO(bounds.end) });
  }
  return ranges;
}

function transactionInRanges(row: Transaction, ranges: DateRange[]): boolean {
  const time = row.date.getTime();
  return ranges.some((range) => time >= range.start.getTime() && time <= range.end.getTime());
}

function selectTransactionRows(
  account: PipelineRun["account"],
  parser: StatementParser,
  period: string,
  pdfText: string | null,
  csvText: string | null,
  annualRanges: DateRange[]
): Transaction[] {
  let rows: Transaction[] = [];
  if (excelIsLedger(account, period, csvText)) {
    rows = parser.parse(csvText, `${period}.csv`);
  } else if (pdfText !== null) {
    const pdfRows = parser.parse(pdfText, `${period}.pdf`);
    if (pdfRows.length > 0) {
      rows = pdfRows;
    } else if (csvText !== null) {
      rows = parser.parse(csvText, `${period}.csv`);
    }
  } else if (csvText !== null) {
    rows = parser.parse(csvText, `${period}.csv`);
  }

  if (annualRanges.length > 0 && !isAnnualPeriod(period) && rows.length > 0) {
    return rows.filter((row) => !transactionInRanges(row, annualRanges));
  }
  return rows;
}

function writePeriodRows(
  store: VaultStore,
  account: PipelineRun["account"],
  period: string,
  rows: Transaction[],
  parsedPeriods: Set<string>,
  rowCountByPeriod: Map<string, number>
): number {
  const csvRelative = transactionsCsvRelative(account.accountType, account.id, period);
  writeTransactionsCsv(store, csvRelative, rows);
  parsedPeriods.add(period);
  rowCountByPeriod.set(period, rows.length);
  return rows.length;
}

function periodTexts(map: Map<string, PeriodTexts>, period: string): PeriodTexts {
  const current = map.get(period) ?? { pdf: null, csv: null };
  map.set(period, current);
  return current;
}

function seedPeriodTexts(prepared: PreparedStatement[]): {
  texts: Map<string, PeriodTexts>;
  preparedPeriods: Set<string>;
} {
  const texts = new Map<string, PeriodTexts>();
  const preparedPeriods = new Set<string>();
  for (const stmt of prepared) {
    preparedPeriods.add(stmt.period);
    const current = periodTexts(texts, stmt.period);
    if (stmt.pdfBytes) {
      current.pdf = stmt.cleanedText;
    }
    if (stmt.sourceCsv) {
      current.csv = stmt.cleanedText;
    }
  }
  return { texts, preparedPeriods };
}

function fillMissingPdfTexts(
  texts: Map<string, PeriodTexts>,
  preparedPeriods: Set<string>,
  store: VaultStore,
  account: PipelineRun["account"],
  financialYear: string | null
): void {
  for (const pdfRelative of listMonthlyPdfRelatives(
    store,
    account.accountType,
    account.id,
    financialYear
  )) {
    const period = vaultStatementPeriod(pdfRelative);
    if (!period) {
      continue;
    }
    const current = texts.get(period);
    if (current?.pdf || preparedPeriods.has(period)) {
      continue;
    }
    const txtRelative = statementTxtRelative(account.accountType, account.id, period);
    const bytes = store.readBytes(txtRelative);
    if (!bytes) {
      throw new Error(`missing txt: ${txtRelative}`);
    }
    periodTexts(texts, period).pdf = bytes.toString("utf8");
  }
}

function fillMissingCsvTexts(
  texts: Map<string, PeriodTexts>,
  store: VaultStore,
  account: PipelineRun["account"],
  financialYear: string | null
): void {
  for (const csvRelative of listMonthlyStatementCsvRelatives(
    store,
    account.accountType,
    account.id,
    financialYear
  )) {
    const period = statementCsvPeriodStem(csvRelative);
    if (!period || texts.get(period)?.csv) {
      continue;
    }
    const bytes = store.readBytes(csvRelative);
    if (!bytes) {
      continue;
    }
    periodTexts(texts, period).csv = bytes.toString("utf8");
  }
}

function collectPeriodTexts(
  prepared: PreparedStatement[],
  store: VaultStore,
  account: PipelineRun["account"],
  financialYear: string | null
): Map<string, PeriodTexts> {
  const { texts, preparedPeriods } = seedPeriodTexts(prepared);
  fillMissingPdfTexts(texts, preparedPeriods, store, account, financialYear);
  fillMissingCsvTexts(texts, store, account, financialYear);
  return texts;
}

export async function runParse(
  pipeline: PipelineRun,
  config: StatementsEngineConfig,
  prepared: PreparedStatement[],
  shouldCancel?: () => boolean
): Promise<ParseAccountResult> {
  raiseIfCancelled(shouldCancel);

  const store = openVaultStore(config, pipeline.userId, pipeline.dataKey);
  const account = pipeline.account;
  const parser = getParser(account.bank, account.variant ?? undefined);

  const parsedPeriods = new Set<string>();
  const rowCountByPeriod = new Map<string, number>();
  let rowCount = 0;
  const texts = collectPeriodTexts(prepared, store, account, pipeline.financialYear);
  const annualRanges = annualCoverageRanges(texts, account);
  for (const [period, source] of texts) {
    const rows = selectTransactionRows(
      account,
      parser,
      period,
      source.pdf,
      source.csv,
      annualRanges
    );
    rowCount += writePeriodRows(store, account, period, rows, parsedPeriods, rowCountByPeriod);
  }

  if (parsedPeriods.size > 0) {
    markTransactionsUnsyncedForPeriods(store, account, [...parsedPeriods]);
  }

  return {
    rowCount,
    parsedPeriods: [...parsedPeriods],
  };
}
