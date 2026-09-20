import {
  amountsWithPositions,
  firstNotNone,
  labelRegex,
  parseAmountString,
} from "@statements/banks/helpers/index";

const DATE_OR_RANGE_LINE =
  /^\d{1,2}\/(?:\d{1,2}|[A-Za-z]{3})\/\d{2,4}(?:\s+-\s+\d{1,2}\/(?:\d{1,2}|[A-Za-z]{3})\/\d{2,4})?$/i;
const DATE_ONLY_LINE = /^\d{1,2}\/(?:\d{1,2}|[A-Za-z]{3})\/\d{2,4}$/i;
const AMOUNT_TOKEN =
  /(?:\(?\s*(?:Rs\.?|INR|₹|[rC])\s*)?(-?,?\d[\d,]*(?:\.\d+)?|\.\d+)\s*(?:Cr|Dr|CR|DR)?\s*\)?/gi;
const BONUS_BOUNDARY = /Bonus\/Reward|Transaction Date/i;
const SUMMARY_TABLE_HEADER = /Opening|Balance|Total|Previous/i;
/** Rupee amounts with paisa — excludes bare reward-point integers like `338`. */
const STATEMENT_RUPEE_AMOUNT = /(?:r|Rs\.?|INR|₹)\s*([\d,]+\.\d{2})\s*(CR|DR)?/gi;
const FAKE_EQUATION_LINE = /<=|>=/;

function signedCreditCardAmount(parsed: string): string {
  const dec = Number.parseFloat(parsed);
  if (Number.isNaN(dec)) {
    return "0.00";
  }
  if (dec > 0) {
    return (-dec).toFixed(2);
  }
  return parsed;
}

const SUMMARY_END_MARKERS = [
  "YOUR TRANSACTIONS",
  "YOUR CARD INFORMATION",
  "Your Card Information",
  "Payment Modes",
  "PAYMENT MODES",
  "IMPORTANT INFORMATION",
] as const;

function summarySectionEnd(text: string): number {
  let end = text.length;
  for (const marker of SUMMARY_END_MARKERS) {
    const index = text.indexOf(marker);
    if (index !== -1) {
      end = Math.min(end, index);
    }
  }
  return end;
}

function firstStatementRupeeAmount(line: string): string | null {
  STATEMENT_RUPEE_AMOUNT.lastIndex = 0;
  const match = STATEMENT_RUPEE_AMOUNT.exec(line);
  if (!match) {
    return null;
  }
  const raw = match[2] ? `${match[1]} ${match[2]}` : (match[1] ?? "0");
  return parseAmountString(raw);
}

function isSummaryDateLine(line: string): boolean {
  const stripped = line.trim();
  return DATE_ONLY_LINE.test(stripped) || DATE_OR_RANGE_LINE.test(stripped);
}

function summaryRowAmounts(line: string): [Array<{ amount: string; position: number }>, boolean] {
  const all = amountsWithPositions(line, false);
  if (all.length >= 3) {
    return [all, false];
  }
  const currency = amountsWithPositions(line, true);
  if (currency.length >= 3) {
    return [currency, true];
  }
  if (all.length >= 2) {
    return [all, false];
  }
  if (currency.length >= 2) {
    return [currency, true];
  }
  return [[], true];
}

function summaryTableHeaderSeen(headerLines: string[]): boolean {
  return headerLines.some((line) => SUMMARY_TABLE_HEADER.test(line));
}

function countRPrefixedAmounts(line: string): number {
  let count = 0;
  for (const match of line.matchAll(AMOUNT_TOKEN)) {
    if (match[0].trim().toLowerCase().startsWith("r")) {
      count++;
    }
  }
  return count;
}

function classicSummaryRowAmounts(
  line: string,
  headerLines: string[]
): Array<{ amount: string; position: number }> | null {
  const [, currencyOnly] = summaryRowAmounts(line);
  if (countRPrefixedAmounts(line) >= 4 && summaryTableHeaderSeen(headerLines)) {
    const amounts = amountsWithPositions(line, currencyOnly);
    if (amounts.length >= 4) {
      return amounts;
    }
  }
  return null;
}

type ClassicSummaryRow = {
  amounts: Array<{ amount: string; position: number }>;
  line: string;
};

function classicSummaryAmounts(text: string): ClassicSummaryRow | null {
  const ctxMatch = labelRegex("STATEMENT SUMMARY").exec(text);
  if (!ctxMatch) {
    return null;
  }

  const ctxStart = ctxMatch.index ?? 0;
  const headerLines: string[] = [];
  const window = text.slice(ctxStart, Math.min(text.length, ctxStart + 2000));
  for (const line of window.split("\n")) {
    const stripped = line.trim();
    if (!stripped) {
      continue;
    }
    if (BONUS_BOUNDARY.test(line)) {
      break;
    }
    if (isSummaryDateLine(stripped)) {
      continue;
    }
    const rowAmounts = classicSummaryRowAmounts(line, headerLines);
    if (rowAmounts) {
      return { amounts: rowAmounts, line };
    }
    const [amounts] = summaryRowAmounts(line);
    if (amounts.length < 3) {
      headerLines.push(line);
    }
  }
  return null;
}

/**
 * Opening column on a classic summary amount row.
 * Layout extracts often put Minimum Amount Due first (7 amounts); compact text
 * starts at Opening (6 amounts). Preferring a CR/DR token on the row would pick
 * Total Amount Due when Opening is an untagged `r0.00`.
 */
function classicOpening(text: string): string | null {
  const row = classicSummaryAmounts(text);
  if (!row) {
    return null;
  }
  const opening = row.amounts.length >= 7 ? row.amounts[1] : row.amounts[0];
  if (!opening) {
    return null;
  }
  return signedCreditCardAmount(opening.amount);
}

function classicClosing(text: string): string | null {
  const row = classicSummaryAmounts(text);
  if (!row) {
    return null;
  }
  const last = row.amounts.at(-1);
  if (!last) {
    return null;
  }
  return signedCreditCardAmount(last.amount);
}

function wowUsesStackedEquation(text: string): boolean {
  return (
    /Rewards Summary/i.test(text) ||
    (/EMI & Other Debits/i.test(text) && /Payments & Refunds/i.test(text))
  );
}

/** Prefer CR/DR-tagged rupee amounts so Purchases `r300.00` is not mistaken for opening. */
function firstCrDrRupeeAmount(line: string): string | null {
  STATEMENT_RUPEE_AMOUNT.lastIndex = 0;
  for (const match of line.matchAll(STATEMENT_RUPEE_AMOUNT)) {
    if (!match[2]) {
      continue;
    }
    const parsed = parseAmountString(`${match[1]} ${match[2]}`);
    if (parsed && parsed !== "0.00") {
      return parsed;
    }
  }
  return null;
}

function lineAt(text: string, index: number): string {
  const lineStart = text.lastIndexOf("\n", index - 1) + 1;
  const lineEndIdx = text.indexOf("\n", index);
  const lineEnd = lineEndIdx === -1 ? text.length : lineEndIdx;
  return text.slice(lineStart, lineEnd);
}

function previousLineAt(text: string, index: number): string | null {
  const lineStart = text.lastIndexOf("\n", index - 1) + 1;
  if (lineStart <= 0) {
    return null;
  }
  const prevBreak = text.lastIndexOf("\n", lineStart - 2);
  const prevLineStart = prevBreak === -1 ? 0 : prevBreak + 1;
  return text.slice(prevLineStart, Math.max(0, lineStart - 1));
}

function nonZeroRupeeAmount(primary: string | null, fallback: string | null = null): string | null {
  const amount = primary ?? fallback;
  return amount && amount !== "0.00" ? amount : null;
}

/**
 * Opening Balance for stacked layouts: CR/DR on the label line, or on the line
 * immediately above when the amount is stacked (e.g. Dec 2024 quiet statements).
 */
function wowEquationOpening(text: string): string | null {
  const section = text.slice(0, summarySectionEnd(text));
  const pattern = new RegExp(labelRegex("Opening Balance").source, "gi");
  for (const match of section.matchAll(pattern)) {
    const index = match.index ?? 0;
    const onLine = firstCrDrRupeeAmount(lineAt(section, index));
    if (onLine) {
      return onLine;
    }
    const prevLine = previousLineAt(section, index);
    const above = prevLine ? firstCrDrRupeeAmount(prevLine) : null;
    if (above) {
      return above;
    }
  }
  return null;
}

const CLOSING_SCAN_STOP =
  /detailed breakdown|Pay Now|Rewards Available|Utilized|Minimum Amount Due/i;

function amountOnEquationLine(line: string): string | null {
  if (!line.includes("=") || FAKE_EQUATION_LINE.test(line)) {
    return null;
  }
  return nonZeroRupeeAmount(firstStatementRupeeAmount(line), firstCrDrRupeeAmount(line));
}

function skipClosingScanLine(stripped: string): "skip" | "stop" | "keep" {
  if (!stripped || stripped === "=" || FAKE_EQUATION_LINE.test(stripped)) {
    return "skip";
  }
  if (CLOSING_SCAN_STOP.test(stripped)) {
    return "stop";
  }
  return "keep";
}

function firstEquationClosingAmount(window: string): string | null {
  for (const line of window.split("\n")) {
    const amount = amountOnEquationLine(line);
    if (amount) {
      return amount;
    }
  }
  return null;
}

function lastNearbyClosingAmount(window: string): string | null {
  const candidates: string[] = [];
  for (const line of window.split("\n")) {
    const decision = skipClosingScanLine(line.trim());
    if (decision === "skip") {
      continue;
    }
    if (decision === "stop") {
      break;
    }
    const amount = nonZeroRupeeAmount(firstCrDrRupeeAmount(line), firstStatementRupeeAmount(line));
    if (amount) {
      candidates.push(amount);
    }
  }
  return candidates.at(-1) ?? null;
}

function wowClosing(section: string, match: RegExpMatchArray): string | null {
  const start = (match.index ?? 0) + match[0].length;
  const window = section.slice(start, Math.min(section.length, start + 500));
  return firstEquationClosingAmount(window) ?? lastNearbyClosingAmount(window);
}

/**
 * Closing from the purchases equation `Total Amount Due` / `=` / `rX.XX CR`,
 * ignoring marketing lines like `(UPI spends <= r2,000 Txn)` that contain `=`.
 */
function wowEquationClosing(text: string): string | null {
  const section = text.slice(0, summarySectionEnd(text));
  const pattern = new RegExp(labelRegex("Total Amount Due").source, "gi");
  let best: string | null = null;
  for (const match of section.matchAll(pattern)) {
    const amount = wowClosing(section, match);
    if (amount) {
      best = amount;
    }
  }
  return best;
}

export function wowOpeningBalance(text: string): string | null {
  if (wowUsesStackedEquation(text)) {
    return wowEquationOpening(text);
  }
  return classicOpening(text);
}

export function wowClosingBalance(text: string): string | null {
  if (wowUsesStackedEquation(text)) {
    return firstNotNone([wowEquationClosing(text), classicClosing(text)]);
  }
  return classicClosing(text);
}
