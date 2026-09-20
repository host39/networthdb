import { parseAmountString, parseDateString } from "@statements/banks/helpers/index";
import { makeTransaction, type StatementParser } from "@statements/banks/parsers/common";

const ANNUAL_LINE = /^(\d{1,2}-[A-Za-z]{3}-\d{4})\s+(.+?)\s+([\d,]+\.\d{2})\s+(DR|CR)\b/i;
const MONTHLY_LINE =
  /^\s*(\d{1,2}\/\d{1,2}\/\d{4})(?:\s+\d{1,2}:\d{2}:\d{2})?\s+(.+?)\s+([\d,]+\.\d{2})\s*(Cr|CR|Dr|DR)?\s*$/i;
// Tata Neu extracts the rupee glyph as "C". A "+" before that glyph is a credit.
const TATA_NEU_PIPE_LINE =
  /^\s*(\d{1,2}\/\d{1,2}\/\d{4})\|\s*\d{1,2}:\d{2}\s+(.+?)\s+(\+)?\s*C\s+([\d,]+\.\d{2})(?:\s+\S+)?\s*$/i;
const AMOUNT_ONLY_DESCRIPTION = /^-?[\d,]+\.\d{2}$/;
const FEATURE_REWARD_COLUMN = /Feature\s+Reward[\s\S]{0,160}?Points/i;
const TRAILING_REWARD_POINTS = /\s+\d{1,7}$/;
/** International PDF rows often start with a literal "null" before the date. */
const LEADING_NULL_BEFORE_DATE = /^\s*null\s+(?=\d{1,2}\/\d{1,2}\/\d{4})/i;
/** Foreign-currency amount left in the description after the INR amount is taken. */
const TRAILING_FX_AMOUNT = /\s+[A-Z]{3}\s+[\d,]+\.\d{2}\s*$/;

const PIPE_TXN_START = /^\s*(\d{1,2}\/\d{1,2}\/\d{4})\|\s*\d{1,2}:\d{2}\b/;
const PIPE_AMOUNT_TAIL = /(\+)?\s*C\s+([\d,]+\.\d{2})(?:\s+\S+)?\s*$/i;
const PIPE_DATE_TIME = /^(\s*\d{1,2}\/\d{1,2}\/\d{4}\|\s*\d{1,2}:\d{2})\b/;
const SKIP_ORPHAN =
  /^(?:Domestic Transactions|DATE\s*&\s*TIME|IMPORTANT INFORMATION|Reward Points|Benefits on your card)\b/i;
const CKYC_BANNER = /\[CKYC ID\s*:/i;

function suffixDirection(raw?: string | null): string {
  if (raw?.toUpperCase().startsWith("C")) {
    return "CR";
  }
  return "DR";
}

type ParsedTxn = {
  txnDate: Date;
  description: string;
  amount: string;
  direction: string;
};

function parseAnnualMatch(caps: RegExpMatchArray): ParsedTxn | null {
  const txnDate = parseDateString(caps[1] ?? "");
  if (!txnDate) {
    return null;
  }
  const description = (caps[2] ?? "").trim();
  const amount = parseAmountString(caps[3] ?? "0") ?? "0.00";
  const direction = (caps[4] ?? "DR").toUpperCase();
  return { txnDate, description, amount, direction };
}

function monthlyDescription(raw: string, stripPoints: boolean): string | null {
  let description = raw.trim();
  if (stripPoints) {
    description = description.replace(TRAILING_REWARD_POINTS, "").trim();
    description = description.replace(TRAILING_FX_AMOUNT, "").trim();
  }
  if (!description || AMOUNT_ONLY_DESCRIPTION.test(description)) {
    return null;
  }
  return description;
}

function stripLeadingNullBeforeDate(text: string): string {
  return text
    .split("\n")
    .map((line) => line.replace(LEADING_NULL_BEFORE_DATE, ""))
    .join("\n");
}

function parseMonthlyMatch(caps: RegExpMatchArray, stripPoints: boolean): ParsedTxn | null {
  const txnDate = parseDateString(caps[1] ?? "");
  if (!txnDate) {
    return null;
  }
  const description = monthlyDescription(caps[2] ?? "", stripPoints);
  if (!description) {
    return null;
  }
  const amount = parseAmountString(caps[3] ?? "0") ?? "0.00";
  const direction = suffixDirection(caps[4]);
  return { txnDate, description, amount, direction };
}

function parseAnnualMatches(text: string): ParsedTxn[] {
  const rows: ParsedTxn[] = [];
  for (const caps of text.matchAll(new RegExp(ANNUAL_LINE.source, "gim"))) {
    const parsed = parseAnnualMatch(caps);
    if (parsed) {
      rows.push(parsed);
    }
  }
  return rows;
}

function parseMonthlyMatches(text: string, stripPoints: boolean): ParsedTxn[] {
  const rows: ParsedTxn[] = [];
  for (const caps of text.matchAll(new RegExp(MONTHLY_LINE.source, "gim"))) {
    const parsed = parseMonthlyMatch(caps, stripPoints);
    if (parsed) {
      rows.push(parsed);
    }
  }
  return rows;
}

function pipeBodyAfterDateTime(line: string): string {
  return line.replace(PIPE_DATE_TIME, "").trim();
}

function isCompletePipeLine(line: string): boolean {
  return TATA_NEU_PIPE_LINE.test(line);
}

function isAmountOnlyPipeLine(line: string): boolean {
  if (!PIPE_TXN_START.test(line) || !PIPE_AMOUNT_TAIL.test(line)) {
    return false;
  }
  const body = pipeBodyAfterDateTime(line).replace(PIPE_AMOUNT_TAIL, "").trim();
  return body === "" || body === "+";
}

function isPipeContinuation(line: string): boolean {
  const trimmed = line.trim();
  if (!trimmed || PIPE_TXN_START.test(trimmed) || SKIP_ORPHAN.test(trimmed)) {
    return false;
  }
  return PIPE_AMOUNT_TAIL.test(trimmed);
}

function isOrphanDescription(line: string): boolean {
  const trimmed = line.trim();
  if (!trimmed || PIPE_TXN_START.test(trimmed) || SKIP_ORPHAN.test(trimmed)) {
    return false;
  }
  if (CKYC_BANNER.test(trimmed)) {
    return false;
  }
  if (PIPE_AMOUNT_TAIL.test(trimmed)) {
    return false;
  }
  return /[A-Za-z]/.test(trimmed);
}

function pipeContinuationSuffix(line: string): string {
  // Diners extracts put a lone "l" in the PI column on wrap lines.
  return line
    .replace(PIPE_DATE_TIME, "")
    .replace(/\s+l\s*$/i, "")
    .trim();
}

function joinRefWrap(line: string, next: string): string | null {
  if (!PIPE_TXN_START.test(line) || isCompletePipeLine(line) || !isPipeContinuation(next)) {
    return null;
  }
  return `${line.trimEnd()} ${next.trim()}`;
}

function joinOrphanAmount(
  line: string,
  next: string,
  after: string
): { line: string; consumed: number } | null {
  if (!isOrphanDescription(line) || !isAmountOnlyPipeLine(next)) {
    return null;
  }
  const dateTime = (next.match(PIPE_DATE_TIME)?.[1] ?? next).trim();
  const amountTail = (next.match(PIPE_AMOUNT_TAIL)?.[0] ?? "").trim();
  let description = line.trim();
  let consumed = 2;
  if (
    PIPE_TXN_START.test(after) &&
    !PIPE_AMOUNT_TAIL.test(after) &&
    pipeContinuationSuffix(after)
  ) {
    description = `${description} ${pipeContinuationSuffix(after)}`.replace(/\s+/g, " ").trim();
    consumed = 3;
  }
  return { line: `${dateTime} ${description} ${amountTail}`, consumed };
}

/**
 * PDF extracts often split Diners / Tata Neu pipe rows across lines:
 * - Ref# wrap: date+partial desc, then continuation ending in "+ C amount"
 * - Column split: orphan desc above an amount-only date line, optional ref suffix below
 */
function joinPipeLines(text: string): string {
  const lines = text.split("\n");
  const out: string[] = [];
  let index = 0;
  while (index < lines.length) {
    const line = lines[index] ?? "";
    const next = lines[index + 1] ?? "";
    const after = lines[index + 2] ?? "";

    const refWrap = joinRefWrap(line, next);
    if (refWrap) {
      out.push(refWrap);
      index += 2;
      continue;
    }

    const orphan = joinOrphanAmount(line, next, after);
    if (orphan) {
      out.push(orphan.line);
      index += orphan.consumed;
      continue;
    }

    out.push(line);
    index += 1;
  }
  return out.join("\n");
}

function parseTataNeuPipeMatch(caps: RegExpMatchArray): ParsedTxn | null {
  const txnDate = parseDateString(caps[1] ?? "");
  if (!txnDate) {
    return null;
  }
  const description = (caps[2] ?? "").trim();
  if (!description || description === "+" || AMOUNT_ONLY_DESCRIPTION.test(description)) {
    return null;
  }
  const amount = parseAmountString(caps[4] ?? "0") ?? "0.00";
  const direction = caps[3] ? "CR" : "DR";
  return { txnDate, description, amount, direction };
}

function parseTataNeuPipeMatches(text: string): ParsedTxn[] {
  const rows: ParsedTxn[] = [];
  for (const caps of text.matchAll(new RegExp(TATA_NEU_PIPE_LINE.source, "gim"))) {
    const parsed = parseTataNeuPipeMatch(caps);
    if (parsed) {
      rows.push(parsed);
    }
  }
  return rows;
}

export const HdfcStatementParser: StatementParser = {
  parse(text, sourceFile) {
    const normalized = stripLeadingNullBeforeDate(joinPipeLines(text));
    const stripPoints = FEATURE_REWARD_COLUMN.test(normalized);
    const parsed = [
      ...parseAnnualMatches(normalized),
      ...parseMonthlyMatches(normalized, stripPoints),
      ...parseTataNeuPipeMatches(normalized),
    ];
    return parsed.map(({ txnDate, description, amount, direction }) =>
      makeTransaction(txnDate, description, amount, direction, sourceFile, null)
    );
  },
};
