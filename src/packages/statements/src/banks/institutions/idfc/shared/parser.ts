import { parseAmountString, parseDateString } from "@statements/banks/helpers/index";
import {
  makeTransaction,
  type StatementParser,
  type Transaction,
} from "@statements/banks/parsers/common";

const DATE_PREFIX =
  /^(\d{1,2}\/(?:\d{1,2}|[A-Za-z]{3})\/\d{2,4}|\d{1,2}\s+[A-Za-z]{3}\s+\d{2})(?:\s+|$)/;
const DR_CR_SUFFIX = /\s+(DR|CR)\s*$/i;
const CR_SUFFIX = /\s+CR\s*$/i;
const FX_TAIL = /\s+USD\s+[\d,]+\.\d{2}\s*$/i;
const DECIMAL_AMOUNT = /[\d,]+\.\d{2}/g;
const AMOUNT_ONLY_LINE = /^([\d,]+\.\d{2})\s*(DR|CR)\s*$/i;
const TABLE_CHROME = /^(Transaction|Date|Details|EMI|Eligibility|FX|Amount|Card Number|Purchases)/i;

const TXN_SECTION_END = [
  "IMPORTANT INFORMATION",
  "Refer this Credit Card",
  "Refer a Credit Card",
  "Enjoy the Convenience",
  "SPECIAL BENEFITS ON YOUR CARD",
  "OFFER OF THE MONTH",
  "Payment Modes",
  "PAYMENT MODES",
  "PAY NOW",
  "YOUR CARD INFORMATION",
  "Your Card Information",
] as const;

const MARKETING_LINE =
  /^(?:PAY NOW|PAYMENT MODES|AUTHORISED|REWARDS|Credit Limit|Refer a Credit Card|Refer this Credit Card|IMPORTANT INFORMATION)\b/i;

function transactionsSection(text: string): string | null {
  const start = text.search(/YOUR TRANSACTIONS/i);
  if (start === -1) {
    return null;
  }
  let end = text.length;
  for (const marker of TXN_SECTION_END) {
    const index = text.indexOf(marker, start + 1);
    if (index !== -1) {
      end = Math.min(end, index);
    }
  }
  return text.slice(start, end);
}

function directionAndRest(rest: string): { direction: string; rest: string } {
  const drCrMatch = DR_CR_SUFFIX.exec(rest);
  if (drCrMatch && drCrMatch.index != null) {
    return {
      direction: (drCrMatch[1] ?? "DR").toUpperCase(),
      rest: rest.slice(0, drCrMatch.index).trim(),
    };
  }
  if (CR_SUFFIX.test(rest)) {
    return { direction: "CR", rest: rest.replace(CR_SUFFIX, "").trim() };
  }
  return { direction: "DR", rest };
}

function parseTransactionLine(line: string): [Date, string, string, string] | null {
  const stripped = line.trim();
  if (!stripped) {
    return null;
  }
  const caps = DATE_PREFIX.exec(stripped);
  if (!caps) {
    return null;
  }
  const txnDate = parseDateString(caps[1] ?? "");
  if (!txnDate) {
    return null;
  }

  let rest = stripped.slice(caps[0]?.length ?? 0).trim();
  if (!rest) {
    return null;
  }
  const directed = directionAndRest(rest);
  rest = directed.rest;

  const amountMatches = [...rest.matchAll(DECIMAL_AMOUNT)];
  if (amountMatches.length === 0) {
    return null;
  }
  const last = amountMatches.at(-1);
  if (!last || last.index == null) {
    return null;
  }

  const amount = parseAmountString(last[0] ?? "0") ?? "0.00";
  const description = rest.slice(0, last.index).trim().replace(FX_TAIL, "").trim();
  if (!description) {
    return null;
  }

  return [txnDate, description, amount, directed.direction];
}

type PendingTxn = {
  dateLabel: string;
  parts: string[];
};

function flushPending(
  pending: PendingTxn | null,
  sourceFile: string
): ReturnType<typeof makeTransaction> | null {
  if (!pending || pending.parts.length === 0) {
    return null;
  }
  const joined = `${pending.dateLabel} ${pending.parts.join(" ")}`.trim();
  const parsed = parseTransactionLine(joined);
  if (!parsed) {
    return null;
  }
  const [txnDate, description, amount, direction] = parsed;
  return makeTransaction(txnDate, description, amount, direction, sourceFile, null);
}

function flushInto(
  rows: Transaction[],
  pending: PendingTxn | null,
  sourceFile: string
): PendingTxn | null {
  const flushed = flushPending(pending, sourceFile);
  if (flushed) {
    rows.push(flushed);
  }
  return null;
}

function startPending(line: string): PendingTxn | null {
  const caps = DATE_PREFIX.exec(line);
  if (!caps) {
    return null;
  }
  const label = caps[1] ?? "";
  if (!parseDateString(label)) {
    return null;
  }
  const rest = line.slice(caps[0].length).trim();
  return { dateLabel: label, parts: rest ? [rest] : [] };
}

function continuePending(
  stripped: string,
  pending: PendingTxn,
  sourceFile: string,
  rows: Transaction[]
): PendingTxn | null {
  if (AMOUNT_ONLY_LINE.test(stripped)) {
    pending.parts.push(stripped);
    return flushInto(rows, pending, sourceFile);
  }
  // Skip table chrome inside the transactions block.
  if (TABLE_CHROME.test(stripped)) {
    return pending;
  }
  pending.parts.push(stripped);
  return pending;
}

function handleIdfcLine(
  stripped: string,
  pending: PendingTxn | null,
  sourceFile: string,
  rows: Transaction[]
): { pending: PendingTxn | null; stop?: boolean } {
  if (MARKETING_LINE.test(stripped)) {
    return { pending: flushInto(rows, pending, sourceFile), stop: true };
  }

  const single = parseTransactionLine(stripped);
  if (single) {
    flushInto(rows, pending, sourceFile);
    const [txnDate, description, amount, direction] = single;
    rows.push(makeTransaction(txnDate, description, amount, direction, sourceFile, null));
    return { pending: null };
  }

  const started = startPending(stripped);
  if (started) {
    flushInto(rows, pending, sourceFile);
    return { pending: started };
  }

  if (!pending) {
    return { pending: null };
  }

  return { pending: continuePending(stripped, pending, sourceFile, rows) };
}

export const IdfcWowStatementParser: StatementParser = {
  parse(text, sourceFile) {
    const rows: Transaction[] = [];
    let pending: PendingTxn | null = null;
    const section = transactionsSection(text);
    if (!section) {
      return rows;
    }

    for (const line of section.split("\n")) {
      const stripped = line.trim();
      if (!stripped) {
        continue;
      }
      const result = handleIdfcLine(stripped, pending, sourceFile, rows);
      pending = result.pending;
      if (result.stop) {
        break;
      }
    }

    flushInto(rows, pending, sourceFile);
    return rows;
  },
};
