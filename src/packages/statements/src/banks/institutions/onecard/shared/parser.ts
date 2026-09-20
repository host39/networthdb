import { parseAmountString, parseDateString } from "@statements/banks/helpers/index";
import { makeTransaction, type StatementParser } from "@statements/banks/parsers/common";
import { addDays, isAfter } from "date-fns";

const STOP_MARKER = "IMPORTANT INFORMATION";
const HISTORY_MARKER = /TRANSACTION HISTORY/i;
const AMOUNT_ONLY = /^-?[\d,]+\.\d{2}$/;
const AMOUNT_HEADER = /^Amount\s*\(Rs\.\)/i;
const TXN_WITH_AMOUNT = /^([\d,]+\.\d{2})\s+(\d{1,2}\s+[A-Za-z]{3})\s+(.+)$/;
const TXN_DATE_DESC = /^(\d{1,2}\s+[A-Za-z]{3})\s+(.+)$/;
const TRAILING_AMOUNTS = /(?:\s+(-?[\d,]+\.\d{2}))+$/;
const DAY_MONTH_ONLY = /^\d{1,2}\s+[A-Za-z]{3}$/;
const YEAR_ONLY_DESC = /^\d{4}$/;
const CREDIT_DESC = /\b(?:repayments?|refunds?|paid\s+(?:with|via)(?:\s+\w+)*\s+points?)\b/i;
const STATEMENT_PERIOD =
  /One(?:Card| Credit Card) Statement\s*\((\d{1,2}\s+[A-Za-z]{3}\s+\d{4})\s*-\s*(\d{1,2}\s+[A-Za-z]{3}\s+\d{4})\s*\)/i;

function parseDecimal(value: string): string {
  return parseAmountString(value) ?? "0.00";
}

function isAmountOnly(line: string): boolean {
  return AMOUNT_ONLY.test(line.trim());
}

function isAmountHeader(line: string): boolean {
  return AMOUNT_HEADER.test(line.trim());
}

function isTxnLine(line: string): boolean {
  const stripped = line.trim();
  if (!stripped) {
    return false;
  }
  return TXN_WITH_AMOUNT.test(stripped) || TXN_DATE_DESC.test(stripped);
}

function txnHasPrefixedAmount(line: string): boolean {
  return TXN_WITH_AMOUNT.test(line.trim());
}

function statementPeriodEnd(text: string): Date | null {
  const head = text.slice(0, Math.min(text.length, 2000));
  const match = STATEMENT_PERIOD.exec(head);
  if (!match?.[2]) {
    return null;
  }
  return parseDateString(match[2]);
}

function inferTxnYear(dayMonth: string, periodEnd: Date | null): number | null {
  if (!periodEnd) {
    return null;
  }
  const parsed = parseDateString(`${dayMonth} ${periodEnd.getFullYear()}`) ?? periodEnd;
  if (isAfter(parsed, addDays(periodEnd, 21))) {
    return periodEnd.getFullYear() - 1;
  }
  return periodEnd.getFullYear();
}

function isCredit(amount: string, description: string): boolean {
  const num = Number.parseFloat(amount);
  if (num < 0) {
    return true;
  }
  return CREDIT_DESC.test(description);
}

function buildTxn(
  dayMonth: string,
  description: string,
  amount: string,
  periodEnd: Date | null
): [Date, string, string, string] | null {
  const cleanedDescription = description.trim();
  if (!cleanedDescription || YEAR_ONLY_DESC.test(cleanedDescription)) {
    return null;
  }
  const year = inferTxnYear(dayMonth, periodEnd);
  if (year == null) {
    return null;
  }
  const txnDate = parseDateString(`${dayMonth} ${year}`);
  if (!txnDate) {
    return null;
  }
  const direction = isCredit(amount, cleanedDescription) ? "CR" : "DR";
  return [txnDate, cleanedDescription, Math.abs(Number.parseFloat(amount)).toFixed(2), direction];
}

function historyStartIndex(lines: string[]): number {
  for (let index = 0; index < lines.length; index += 1) {
    if (HISTORY_MARKER.test(lines[index] ?? "")) {
      return index + 1;
    }
  }
  return 0;
}

function trailingAmounts(line: string): string[] {
  const match = TRAILING_AMOUNTS.exec(line.trim());
  if (!match) {
    return [];
  }
  return [...match[0].matchAll(/-?[\d,]+\.\d{2}/g)].map((item) => parseDecimal(item[0] ?? "0"));
}

function descriptionWithoutTrailingAmounts(line: string): string {
  const stripped = line.trim().replace(TRAILING_AMOUNTS, "").trim();
  const bare = TXN_DATE_DESC.exec(stripped);
  return (bare?.[2] ?? stripped).trim();
}

function nextNonEmptyIndex(lines: string[], start: number): number {
  let index = start;
  while (index < lines.length && (lines[index] ?? "").trim().length === 0) {
    index += 1;
  }
  return index;
}

function takeFollowingAmountOnly(
  lines: string[],
  afterIndex: number
): { amount: string; nextIndex: number } | null {
  const index = nextNonEmptyIndex(lines, afterIndex);
  if (index >= lines.length) {
    return null;
  }
  const candidate = (lines[index] ?? "").trim();
  if (!isAmountOnly(candidate)) {
    return null;
  }
  return { amount: parseDecimal(candidate), nextIndex: index + 1 };
}

function resolveTxnAmount(input: {
  line: string;
  lines: string[];
  index: number;
  pendingAmounts: string[];
}): { amount: string; description: string; nextIndex: number } | null {
  const { line, lines, index, pendingAmounts } = input;
  const amounts = trailingAmounts(line);
  const description = descriptionWithoutTrailingAmounts(line);

  if (amounts.length >= 2) {
    return {
      amount: amounts.at(-1) ?? "0.00",
      description,
      nextIndex: index + 1,
    };
  }

  const following = takeFollowingAmountOnly(lines, index + 1);
  if (following) {
    return {
      amount: following.amount,
      description,
      nextIndex: following.nextIndex,
    };
  }

  if (pendingAmounts.length > 0) {
    return {
      amount: pendingAmounts.shift() ?? "0.00",
      description,
      nextIndex: index + 1,
    };
  }

  if (amounts.length === 1) {
    return {
      amount: amounts[0] ?? "0.00",
      description,
      nextIndex: index + 1,
    };
  }

  return null;
}

function parsePrefixedTxnLine(
  line: string,
  periodEnd: Date | null
): [Date, string, string, string] | null {
  const prefixed = TXN_WITH_AMOUNT.exec(line.trim());
  if (!prefixed) {
    return null;
  }
  const amount = parseDecimal(prefixed[1] ?? "0");
  const dayMonth = prefixed[2] ?? "";
  if (!DAY_MONTH_ONLY.test(dayMonth)) {
    return null;
  }
  const description = (prefixed[3] ?? "").trim().replace(TRAILING_AMOUNTS, "").trim();
  return buildTxn(dayMonth, description, amount, periodEnd);
}

function parseDatedTxnLine(input: {
  line: string;
  lines: string[];
  index: number;
  periodEnd: Date | null;
  pendingAmounts: string[];
}): { row: [Date, string, string, string]; nextIndex: number } | null {
  const { line, lines, index, periodEnd, pendingAmounts } = input;
  const bare = TXN_DATE_DESC.exec(line.trim());
  if (!bare) {
    return null;
  }
  const dayMonth = bare[1] ?? "";
  if (!DAY_MONTH_ONLY.test(dayMonth)) {
    return null;
  }

  const resolved = resolveTxnAmount({ line, lines, index, pendingAmounts });
  if (!resolved) {
    return null;
  }
  const built = buildTxn(dayMonth, resolved.description, resolved.amount, periodEnd);
  if (!built) {
    return null;
  }
  return { row: built, nextIndex: resolved.nextIndex };
}

function collectAmountCluster(lines: string[], start: number): [string[], number] {
  const amounts: string[] = [];
  let index = start;
  while (index < lines.length && isAmountOnly(lines[index] ?? "")) {
    amounts.push(parseDecimal((lines[index] ?? "").trim()));
    index += 1;
  }
  return [amounts, index];
}

function clusterApplies(lines: string[], index: number): boolean {
  const nextIndex = nextNonEmptyIndex(lines, index);
  if (nextIndex >= lines.length) {
    return false;
  }
  const nextLine = (lines[nextIndex] ?? "").trim();
  if (isAmountHeader(nextLine)) {
    return true;
  }
  return isTxnLine(nextLine) && !txnHasPrefixedAmount(nextLine);
}

function processOnecardLine(input: {
  lines: string[];
  index: number;
  periodEnd: Date | null;
  pendingAmounts: string[];
  sourceFile: string;
}): { rows: ReturnType<typeof makeTransaction>[]; nextIndex: number } {
  const { lines, index, periodEnd, pendingAmounts, sourceFile } = input;
  const line = lines[index] ?? "";
  if (line.includes(STOP_MARKER)) {
    return { rows: [], nextIndex: lines.length };
  }

  const stripped = line.trim();
  if (!stripped) {
    return { rows: [], nextIndex: index + 1 };
  }

  if (isAmountOnly(stripped)) {
    const [cluster, nextIndex] = collectAmountCluster(lines, index);
    if (clusterApplies(lines, nextIndex)) {
      pendingAmounts.push(...cluster);
    }
    return { rows: [], nextIndex };
  }

  if (isAmountHeader(stripped)) {
    return { rows: [], nextIndex: index + 1 };
  }

  if (!isTxnLine(stripped)) {
    return { rows: [], nextIndex: index + 1 };
  }

  const prefixed = parsePrefixedTxnLine(stripped, periodEnd);
  if (prefixed) {
    const [txnDate, description, amount, direction] = prefixed;
    return {
      rows: [makeTransaction(txnDate, description, amount, direction, sourceFile, null)],
      nextIndex: index + 1,
    };
  }

  const dated = parseDatedTxnLine({
    line: stripped,
    lines,
    index,
    periodEnd,
    pendingAmounts,
  });
  if (!dated) {
    return { rows: [], nextIndex: index + 1 };
  }
  const [txnDate, description, amount, direction] = dated.row;
  return {
    rows: [makeTransaction(txnDate, description, amount, direction, sourceFile, null)],
    nextIndex: dated.nextIndex,
  };
}

export const OnecardStatementParser: StatementParser = {
  parse(text, sourceFile) {
    const periodEnd = statementPeriodEnd(text);
    const lines = text.split("\n");
    const rows = [];
    const pendingAmounts: string[] = [];
    let index = historyStartIndex(lines);

    while (index < lines.length) {
      const { rows: parsedRows, nextIndex } = processOnecardLine({
        lines,
        index,
        periodEnd,
        pendingAmounts,
        sourceFile,
      });
      rows.push(...parsedRows);
      index = nextIndex;
    }

    return rows;
  },
};
