import { parseAmountString, parseDateString } from "@statements/banks/helpers/index";
import {
  makeTransaction,
  type StatementParser,
  type Transaction,
} from "@statements/banks/parsers/common";

const TXT_LINE = /^(\d{1,2}\/\d{1,2}\/\d{4})\s+(\d+)\s+(.+?)\s+([\d,]+\.\d{2})\s*(CR|DR)?\s*$/i;
const DATE_IN_LINE = /\d{1,2}\/\d{1,2}\/\d{4}/;
const POINTS_AMOUNT = /^(-?\d+)\s+([\d,]+\.\d{2})\s*(CR|DR)?$/i;
const SHORT_DESCRIPTION_TAIL = /^[A-Z][A-Z .]{0,24}$/;
const REWARD_SUFFIX = /\s+-?\d+\s*$/;
const TXN_HEADER = "Transaction Details:";
const MESSAGE_HEADER = "MESSAGE Details:";

type IciciCsvRow = {
  date: Date;
  description: string;
  amount: string;
  refNo: string | null;
};

function parseAmount(raw: string): string | null {
  const cleaned = raw.trim().replace(/[",]/g, "");
  if (!cleaned) {
    return null;
  }
  return parseAmountString(cleaned);
}

function parseCsvLine(line: string): string[] {
  const fields: string[] = [];
  let current = "";
  let inQuotes = false;
  for (const ch of line) {
    if (ch === '"') {
      inQuotes = !inQuotes;
      continue;
    }
    if (ch === "," && !inQuotes) {
      fields.push(current);
      current = "";
      continue;
    }
    current += ch;
  }
  fields.push(current);
  return fields;
}

function findCsvSectionBounds(lines: string[]): { startIdx: number; endIdx: number } | null {
  let startIdx: number | null = null;
  let endIdx = lines.length;

  for (let index = 0; index < lines.length; index += 1) {
    const stripped = (lines[index] ?? "").trim().replace(/^"|"$/g, "");
    if (stripped.startsWith(TXN_HEADER)) {
      startIdx = index + 1;
    }
    if (stripped.startsWith(MESSAGE_HEADER)) {
      endIdx = index;
      break;
    }
  }

  if (startIdx == null) {
    return null;
  }
  return { startIdx, endIdx };
}

function iciciCsvAmountField(fields: string[]): string {
  if (fields.length > 6 && (fields[6]?.trim() ?? "").length > 0) {
    return fields[6] ?? "";
  }
  if (fields.length > 5) {
    return fields[5] ?? "";
  }
  return "";
}

function iciciCsvRefNo(fields: string[]): string | null {
  if (fields.length <= 1) {
    return null;
  }
  const candidate = fields[1]?.trim() ?? "";
  if (!candidate) {
    return null;
  }
  const allDigits = candidate.split("").every((c) => c >= "0" && c <= "9");
  if (allDigits && candidate.length <= 3) {
    return null;
  }
  return candidate;
}

function parseIciciCsvFields(fields: string[]): IciciCsvRow | null {
  const txnDate = parseDateString(fields[0] ?? "");
  if (!txnDate) {
    return null;
  }

  const description = fields.length > 2 ? (fields[2]?.trim() ?? "") : "";
  const amount = parseAmount(iciciCsvAmountField(fields));
  if (!amount) {
    return null;
  }

  return {
    date: txnDate,
    description,
    amount,
    refNo: iciciCsvRefNo(fields),
  };
}

function parseIciciCsvDataLines(lines: string[], startIdx: number, endIdx: number): IciciCsvRow[] {
  const rows: IciciCsvRow[] = [];
  let headerSeen = false;

  for (const line of lines.slice(startIdx, endIdx)) {
    const fields = parseCsvLine(line);
    if (fields.length === 0 || !fields.some((field) => field.trim().length > 0)) {
      continue;
    }
    if (!headerSeen) {
      if (fields[0]?.trim().toLowerCase() === "date") {
        headerSeen = true;
      }
      continue;
    }

    const row = parseIciciCsvFields(fields);
    if (row) {
      rows.push(row);
    }
  }

  return rows;
}

function parseIciciCsvRows(csvText: string): IciciCsvRow[] {
  const lines = csvText.split("\n");
  const bounds = findCsvSectionBounds(lines);
  if (!bounds) {
    return [];
  }
  return parseIciciCsvDataLines(lines, bounds.startIdx, bounds.endIdx);
}

function toTransactions(rows: IciciCsvRow[], sourceFile: string): Transaction[] {
  return rows.map((row) => {
    const amountNum = Number.parseFloat(row.amount);
    const [credited, debited] =
      amountNum < 0 ? [Math.abs(amountNum).toFixed(2), "0.00"] : ["0.00", row.amount];
    return {
      date: row.date,
      description: row.description,
      credited,
      debited,
      sourceFile,
      refNo: row.refNo,
    };
  });
}

function transactionDateLine(line: string): string {
  const trimmed = line.trim();
  const match = DATE_IN_LINE.exec(trimmed);
  if (!match || match.index == null || match.index === 0) {
    return trimmed;
  }
  return trimmed.slice(match.index).trim();
}

/** pdf.js splits ICICI rows: a spends-overview prefix, then the amount on the next line. */
function joinIciciTransactionLines(text: string): string {
  const lines = text
    .split("\n")
    .map((line) => transactionDateLine(line))
    .filter((line) => line.length > 0);
  const joined: string[] = [];
  let index = 0;
  while (index < lines.length) {
    const line = lines[index] ?? "";
    const next = lines[index + 1] ?? "";
    const after = lines[index + 2] ?? "";
    if (DATE_IN_LINE.test(line) && !TXT_LINE.test(line) && POINTS_AMOUNT.test(next)) {
      let description = line;
      let consumed = 2;
      if (SHORT_DESCRIPTION_TAIL.test(after) && !DATE_IN_LINE.test(after)) {
        description = `${line} ${after.trim()}`;
        consumed = 3;
      }
      joined.push(`${description} ${next.trim()}`);
      index += consumed;
      continue;
    }
    joined.push(line);
    index += 1;
  }
  return joined.join("\n");
}

function parseIciciTxt(text: string, sourceFile: string): Transaction[] {
  const rows: Transaction[] = [];
  for (const raw of joinIciciTransactionLines(text).split("\n")) {
    const caps = TXT_LINE.exec(raw.trim());
    if (!caps) {
      continue;
    }
    const txnDate = parseDateString(caps[1] ?? "");
    if (!txnDate) {
      continue;
    }
    const refNo = (caps[2] ?? "").trim();
    const description = (caps[3] ?? "").trim().replace(REWARD_SUFFIX, "").trim();
    if (!description) {
      continue;
    }
    const amount = parseAmountString(caps[4] ?? "0") ?? "0.00";
    const direction = caps[5]?.toUpperCase() === "CR" ? "CR" : "DR";
    rows.push(makeTransaction(txnDate, description, amount, direction, sourceFile, refNo));
  }
  return rows;
}

export const IciciStatementParser: StatementParser = {
  parse(text, sourceFile) {
    if (text.includes(TXN_HEADER)) {
      return toTransactions(parseIciciCsvRows(text), sourceFile);
    }
    return parseIciciTxt(text, sourceFile);
  },
};
