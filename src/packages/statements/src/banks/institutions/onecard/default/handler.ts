import { CreditCardHandler, createBankHandler } from "@statements/banks/handlers/base";
import {
  dateAfterLabel,
  parseAmountString,
  parseDateString,
  topRangePeriod,
} from "@statements/banks/helpers/index";

const STATEMENT_PERIOD =
  /One(?:Card| Credit Card) Statement\s*\((\d{1,2}\s+[A-Za-z]{3}\s+\d{4})\s*-\s*(\d{1,2}\s+[A-Za-z]{3}\s+\d{4})\s*\)/i;
/** Capture optional currency amount only after the closing paren — never the year inside as-on. */
const OPENING_BALANCE_AS_ON =
  /Opening Balance\s*\(as on\s+\d{1,2}\s+[A-Za-z]{3}\s+\d{4}\)(?:\s*(-?[\d,]+\.\d{2}))?/i;
const AMOUNT_ONLY_LINE = /^-?[\d,]+\.\d{2}$/;
/** Label may sit mid-line on two-column extracts (`0.00 Total Amount Due -4,916.33`). */
const TOTAL_DUE_INLINE = /Total Amount Due\b(.*)$/i;
const NEXT_SUMMARY_LABEL =
  /^(Spends|Interest|Fees|Repayments|New EMI|Paid via|Total Amount|Minimum|If the Total|TRANSACTION)/i;

function summaryWindow(text: string): string {
  const cut = text.search(
    /TRANSACTION HISTORY|IMPORTANT INFORMATION|Sample Illustration of Interest/i
  );
  return cut === -1 ? text : text.slice(0, cut);
}

function parseCurrencyAmount(value: string): string | null {
  return parseAmountString(value);
}

function isAmountOnlyLine(line: string): boolean {
  return AMOUNT_ONLY_LINE.test(line.trim());
}

function parseRemainderAmount(remainder: string): string | null {
  const trimmed = remainder.trim();
  if (!trimmed) {
    return null;
  }
  if (isAmountOnlyLine(trimmed)) {
    return parseCurrencyAmount(trimmed);
  }
  const withEquals = /^=\s*(-?[\d,]+\.\d{2})$/.exec(trimmed);
  if (withEquals?.[1]) {
    return parseCurrencyAmount(withEquals[1]);
  }
  // "0.00 Total Amount Due -4,916.33" remainder is "-4,916.33" already handled above;
  // also allow trailing amount after junk: "... = -4,916.33"
  const trailing = /(-?[\d,]+\.\d{2})\s*$/.exec(trimmed);
  if (trailing?.[1] && !/Paid via points/i.test(trimmed)) {
    return parseCurrencyAmount(trailing[1]);
  }
  return null;
}

function amountOnlyBefore(lines: string[], matchLineIndex: number): string | null {
  const start = Math.max(0, matchLineIndex - 3);
  for (let index = matchLineIndex - 1; index >= start; index -= 1) {
    const trimmed = (lines[index] ?? "").trim();
    if (!trimmed) {
      continue;
    }
    if (isAmountOnlyLine(trimmed)) {
      return parseCurrencyAmount(trimmed);
    }
    break;
  }
  return null;
}

function amountOnlyAfter(lines: string[], start: number): string | null {
  for (const following of lines.slice(start, start + 8)) {
    const trimmed = following.trim();
    if (!trimmed || trimmed === "=" || trimmed === "-" || trimmed === "+") {
      continue;
    }
    if (/Paid via points/i.test(trimmed)) {
      continue;
    }
    if (NEXT_SUMMARY_LABEL.test(trimmed)) {
      break;
    }
    if (isAmountOnlyLine(trimmed)) {
      return parseCurrencyAmount(trimmed);
    }
  }
  return null;
}

function asOnRowOpening(text: string): string | null {
  const window = summaryWindow(text);
  const match = OPENING_BALANCE_AS_ON.exec(window);
  if (!match) {
    return null;
  }
  if (match[1]) {
    return parseCurrencyAmount(match[1]);
  }

  const beforeMatch = window.slice(0, match.index ?? 0);
  const matchLineIndex = beforeMatch.split("\n").length - 1;
  const lines = window.split("\n");
  const above = amountOnlyBefore(lines, matchLineIndex);
  if (above != null) {
    return above;
  }

  const after = window.slice((match.index ?? 0) + match[0].length);
  for (const line of after.split("\n").slice(0, 6)) {
    const trimmed = line.trim();
    if (!trimmed) {
      continue;
    }
    if (NEXT_SUMMARY_LABEL.test(trimmed)) {
      break;
    }
    if (isAmountOnlyLine(trimmed)) {
      return parseCurrencyAmount(trimmed);
    }
    break;
  }
  return null;
}

function parseDueCandidate(lines: string[], index: number): string | null {
  const line = lines[index] ?? "";
  const label = TOTAL_DUE_INLINE.exec(line);
  if (!label) {
    return null;
  }
  if (/Paid via points/i.test(line)) {
    return amountOnlyAfter(lines, index + 1);
  }
  const inline = parseRemainderAmount(label[1] ?? "");
  if (inline != null) {
    return inline;
  }
  return amountOnlyAfter(lines, index + 1);
}

function summaryTotalDue(text: string): string | null {
  const window = summaryWindow(text);
  const lines = window.split("\n");
  let last: string | null = null;

  for (let index = 0; index < lines.length; index += 1) {
    const candidate = parseDueCandidate(lines, index);
    if (candidate != null) {
      last = candidate;
    }
  }

  return last;
}

export const OnecardDefaultHandler = createBankHandler({
  mailSubjects: () => ["OneCard Statement", "One Credit Card Statement"],
  trimEnd: () => ["IMPORTANT INFORMATION"],
  getStatementDate: (text) => dateAfterLabel(text, "Statement Date"),
  getStatementPeriod(text) {
    const head = text.slice(0, Math.min(text.length, 2000));
    const match = STATEMENT_PERIOD.exec(head);
    if (match) {
      const periodStart = parseDateString(match[1] ?? "");
      const periodEnd = parseDateString(match[2] ?? "");
      if (periodStart && periodEnd) {
        return [periodStart, periodEnd];
      }
    }

    const [start, end] = topRangePeriod(text, " - ");
    if (start && end) {
      return [start, end];
    }

    const statementDate = this.getStatementDate(text);
    return CreditCardHandler.defaultStatementPeriod(text, statementDate);
  },
  getOpeningBalance(text) {
    return asOnRowOpening(text);
  },
  getClosingBalance(text) {
    return summaryTotalDue(text);
  },
});
