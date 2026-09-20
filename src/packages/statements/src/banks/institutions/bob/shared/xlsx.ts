import { bobStatementPeriod } from "@statements/banks/shared/mixins";
import { BlobReader, Uint8ArrayWriter, ZipReader } from "@zip.js/zip.js";

const BOB_ANNUAL_EXCEL_MARKER = "Annual Statement : yes";

const HEADER_LABELS = ["date", "particulars", "amount", "txn type"] as const;
const AMOUNT_VALUE = /^-?(?:\d+(?:\.\d{1,2})?|\.\d{1,2})$/;
const DAY_MS = 86_400_000;

type CellGrid = Map<number, Map<number, string>>;

type CellRef = {
  row: number;
  col: number;
};

export function bobExcelTextIsAnnual(text: string): boolean {
  return /annual statement\s*:?\s*yes/i.test(text);
}

function decodeXml(value: string): string {
  return value
    .replaceAll("&lt;", "<")
    .replaceAll("&gt;", ">")
    .replaceAll("&quot;", '"')
    .replaceAll("&apos;", "'")
    .replaceAll("&amp;", "&");
}

function columnIndex(letters: string): number {
  let column = 0;
  for (const char of letters) {
    column = column * 26 + (char.charCodeAt(0) - 64);
  }
  return column;
}

function parseCellRef(ref: string): CellRef | null {
  const match = /^([A-Z]+)(\d+)$/.exec(ref);
  if (!match?.[1] || !match[2]) {
    return null;
  }
  return { col: columnIndex(match[1]), row: Number(match[2]) };
}

function sharedStrings(xml: string): string[] {
  const strings: string[] = [];
  for (const item of xml.matchAll(/<(?:[\w-]+:)?si\b[^>]*>([\s\S]*?)<\/(?:[\w-]+:)?si>/g)) {
    const parts = [
      ...(item[1] ?? "").matchAll(/<(?:[\w-]+:)?t\b[^>]*>([\s\S]*?)<\/(?:[\w-]+:)?t>/g),
    ].map((match) => decodeXml(match[1] ?? ""));
    strings.push(parts.join(""));
  }
  return strings;
}

function cellValue(attrs: string, inner: string, strings: string[]): string {
  const inline = /<(?:[\w-]+:)?t\b[^>]*>([\s\S]*?)<\/(?:[\w-]+:)?t>/.exec(inner);
  if (/\bt="inlineStr"/.test(attrs) && inline?.[1]) {
    return decodeXml(inline[1]);
  }
  const raw = /<(?:[\w-]+:)?v>([\s\S]*?)<\/(?:[\w-]+:)?v>/.exec(inner)?.[1] ?? "";
  if (/\bt="s"/.test(attrs)) {
    return strings[Number(raw)] ?? "";
  }
  return decodeXml(raw);
}

function readGrid(sheetXml: string, strings: string[]): CellGrid {
  const grid: CellGrid = new Map();
  for (const match of sheetXml.matchAll(
    /<(?:[\w-]+:)?c\b([^>]*?)(?:\/>|>([\s\S]*?)<\/(?:[\w-]+:)?c>)/g
  )) {
    const attrs = match[1] ?? "";
    const ref = /\br="([A-Z]+\d+)"/.exec(attrs)?.[1];
    if (!ref) {
      continue;
    }
    const parsed = parseCellRef(ref);
    if (!parsed) {
      continue;
    }
    const value = cellValue(attrs, match[2] ?? "", strings).trim();
    if (!value) {
      continue;
    }
    const row = grid.get(parsed.row) ?? new Map<number, string>();
    row.set(parsed.col, value);
    grid.set(parsed.row, row);
  }
  return grid;
}

async function zipText(data: Buffer, name: string): Promise<string | null> {
  const reader = new ZipReader(new BlobReader(new Blob([new Uint8Array(data)])));
  try {
    const entries = await reader.getEntries();
    const entry = entries.find((item) => item.filename === name);
    if (!entry || entry.directory || !("getData" in entry)) {
      return null;
    }
    const bytes = await entry.getData(new Uint8ArrayWriter());
    return Buffer.from(bytes).toString("utf8");
  } finally {
    await reader.close();
  }
}

async function firstSheetXml(data: Buffer): Promise<string> {
  const reader = new ZipReader(new BlobReader(new Blob([new Uint8Array(data)])));
  try {
    const entries = await reader.getEntries();
    const sheet = entries
      .filter((entry) => /^xl\/worksheets\/sheet\d+\.xml$/i.test(entry.filename))
      .sort((left, right) => left.filename.localeCompare(right.filename))[0];
    if (!sheet || sheet.directory || !("getData" in sheet)) {
      throw new Error("spreadsheet has no worksheet");
    }
    const bytes = await sheet.getData(new Uint8ArrayWriter());
    return Buffer.from(bytes).toString("utf8");
  } finally {
    await reader.close();
  }
}

function sheetNames(workbookXml: string): string[] {
  return [...workbookXml.matchAll(/<sheet\b[^>]*\bname="([^"]+)"/g)]
    .map((match) => match[1] ?? "")
    .filter((name) => name.length > 0);
}

function cell(grid: CellGrid, row: number, col: number): string {
  return grid.get(row)?.get(col) ?? "";
}

function findLabel(grid: CellGrid, label: string): CellRef | null {
  const wanted = label.toLowerCase();
  const rows = [...grid.keys()].sort((left, right) => left - right);
  for (const row of rows) {
    const columns = [...(grid.get(row)?.entries() ?? [])].sort((left, right) => left[0] - right[0]);
    for (const [col, value] of columns) {
      if (value.trim().toLowerCase() === wanted) {
        return { row, col };
      }
    }
  }
  return null;
}

function looksLikeAmount(value: string): boolean {
  return AMOUNT_VALUE.test(value.trim().replace(/,/g, ""));
}

function valueFor(grid: CellGrid, label: string): string {
  const hit = findLabel(grid, label);
  if (!hit) {
    return "";
  }
  const below = cell(grid, hit.row + 1, hit.col).trim();
  if (looksLikeAmount(below)) {
    return below;
  }
  const columns = [...(grid.get(hit.row)?.entries() ?? [])]
    .filter(([col]) => col > hit.col)
    .sort((left, right) => left[0] - right[0]);
  for (const [, value] of columns) {
    const trimmed = value.trim();
    if (trimmed && trimmed.toLowerCase() !== label.toLowerCase()) {
      return trimmed;
    }
  }
  return below;
}

function headerRow(grid: CellGrid): number | null {
  for (const row of [...grid.keys()].sort((left, right) => left - right)) {
    const values = new Set(
      [...(grid.get(row)?.values() ?? [])].map((value) => value.toLowerCase())
    );
    if (HEADER_LABELS.every((label) => values.has(label))) {
      return row;
    }
  }
  return null;
}

function columnFor(grid: CellGrid, row: number, label: string): number | null {
  let best: number | null = null;
  for (const [col, value] of grid.get(row)?.entries() ?? []) {
    if (value.trim().toLowerCase() === label && (best === null || col < best)) {
      best = col;
    }
  }
  return best;
}

function excelSerialDate(raw: string): string | null {
  if (!/^\d+(\.\d+)?$/.test(raw)) {
    return null;
  }
  const serial = Number(raw);
  if (!Number.isFinite(serial) || serial < 20_000 || serial > 80_000) {
    return null;
  }
  const date = new Date(Date.UTC(1899, 11, 30) + serial * DAY_MS);
  const day = String(date.getUTCDate()).padStart(2, "0");
  const month = String(date.getUTCMonth() + 1).padStart(2, "0");
  return `${day}/${month}/${date.getUTCFullYear()}`;
}

function formatTxnAmount(raw: string): string {
  const cleaned = raw.trim().replace(/,/g, "");
  const amount = Number.parseFloat(cleaned.startsWith(".") ? `0${cleaned}` : cleaned);
  if (Number.isNaN(amount)) {
    return "";
  }
  return amount.toFixed(2);
}

function formatSummaryAmount(raw: string): string {
  return formatTxnAmount(raw) || "0.00";
}

function transactionLine(grid: CellGrid, row: number, columns: Map<string, number>): string | null {
  const at = (label: string): string => {
    const column = columns.get(label);
    return column === undefined ? "" : cell(grid, row, column).trim();
  };
  const date = excelSerialDate(at("date")) ?? at("date");
  if (!/^\d{1,2}\/\d{1,2}\/\d{4}$/.test(date)) {
    return null;
  }
  const particulars = at("particulars");
  const amount = formatTxnAmount(at("amount"));
  const direction = at("txn type").toUpperCase();
  if (!particulars || !amount || (direction !== "DR" && direction !== "CR")) {
    return null;
  }
  const sourceAmount = formatTxnAmount(at("source amt.")) || amount;
  const currency = at("source currency") || "INR";
  const ref = at("ref. no.");
  const reward = at("reward points");
  if (!ref) {
    return `${date} ${particulars} ${currency} ${sourceAmount} ${amount} ${direction}`;
  }
  const rewardText = reward ? ` ${reward}` : "";
  return [date, ref, `${particulars}${rewardText}`, currency, sourceAmount, amount, direction].join(
    " "
  );
}

function appendStatementHeader(lines: string[], grid: CellGrid): void {
  const cardType = valueFor(grid, "Card Type");
  const cardNumber = valueFor(grid, "Card Number");
  const statementDate = valueFor(grid, "Statement Date");
  const statementPeriod = valueFor(grid, "Statement Period").replace(/\s+to\s+/i, " to ");
  if (cardType) {
    lines.push(`Card Type : ${cardType}`);
  }
  if (cardNumber) {
    lines.push(`Card No: ${cardNumber}`);
  }
  if (statementDate) {
    lines.push(`Statement Date : ${excelSerialDate(statementDate) ?? statementDate}`);
  }
  if (statementPeriod) {
    lines.push(`Statement Period : ${statementPeriod}`);
  }
  lines.push("Transaction Details");
}

function appendBalanceSummary(lines: string[], grid: CellGrid): void {
  const opening = valueFor(grid, "Opening Balance");
  const credits = valueFor(grid, "Payment/Credits");
  const debits = valueFor(grid, "New Purchases/Debits");
  const closing = valueFor(grid, "Closing Balance");
  if (opening || credits || debits || closing) {
    lines.push(
      "Purchases/Debits",
      [
        formatSummaryAmount(opening),
        formatSummaryAmount(credits),
        formatSummaryAmount(debits),
        formatSummaryAmount(closing),
      ].join(" ")
    );
  }
}

function appendTransactionRows(lines: string[], grid: CellGrid, header: number): void {
  const columns = new Map<string, number>();
  for (const label of [
    "date",
    "ref. no.",
    "particulars",
    "reward points",
    "source currency",
    "source amt.",
    "amount",
    "txn type",
  ]) {
    const column = columnFor(grid, header, label);
    if (column !== null) {
      columns.set(label, column);
    }
  }
  for (const row of [...grid.keys()].filter((item) => item > header).sort((a, b) => a - b)) {
    const text = [...(grid.get(row)?.values() ?? [])].join(" ").toLowerCase();
    if (text.includes("reward summary")) {
      break;
    }
    const line = transactionLine(grid, row, columns);
    if (line) {
      lines.push(line);
    }
  }
}

function statementBody(grid: CellGrid): string {
  const header = headerRow(grid);
  const lines: string[] = [];
  appendStatementHeader(lines, grid);
  appendBalanceSummary(lines, grid);
  if (header !== null) {
    appendTransactionRows(lines, grid, header);
  }
  return lines.join("\n");
}

function sheetLooksAnnual(names: string[], text: string): boolean {
  if (names.some((name) => /annual/i.test(name) || /^fy\d/i.test(name))) {
    return true;
  }
  const [start, end] = bobStatementPeriod(text);
  if (!start || !end) {
    return false;
  }
  return Math.abs(end.getTime() - start.getTime()) > 300 * DAY_MS;
}

export async function bobXlsxToStatementText(data: Buffer, filename: string): Promise<string> {
  const workbookXml = (await zipText(data, "xl/workbook.xml")) ?? "";
  const stringsXml = (await zipText(data, "xl/sharedStrings.xml")) ?? "";
  const grid = readGrid(await firstSheetXml(data), sharedStrings(stringsXml));
  const body = statementBody(grid);
  const annual =
    filename.toLowerCase().includes("__annual") || sheetLooksAnnual(sheetNames(workbookXml), body);
  return annual ? `${BOB_ANNUAL_EXCEL_MARKER}\n${body}` : body;
}
