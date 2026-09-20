import { fail } from "@web/routes/rules/_parts/text/types";

export type Word = { kind: "word"; value: string; line: number };

type StrTok = { kind: "string"; value: string; line: number };

type NumTok = { kind: "number"; value: string; line: number };

type OpTok = { kind: "op"; value: ">" | "<" | ">=" | "<="; line: number };

export type Tok =
  | Word
  | StrTok
  | NumTok
  | OpTok
  | { kind: "lparen" | "rparen" | "eof"; line: number };

type Scan = { text: string; i: number; line: number; tokens: Tok[] };

function skipWhitespace(scan: Scan): boolean {
  const ch = scan.text[scan.i] ?? "";
  if (ch === "\n") {
    scan.line += 1;
    scan.i += 1;
    return true;
  }
  if (ch === " " || ch === "\t" || ch === "\r") {
    scan.i += 1;
    return true;
  }
  return false;
}

function scanParen(scan: Scan): boolean {
  const ch = scan.text[scan.i] ?? "";
  if (ch !== "(" && ch !== ")") {
    return false;
  }
  scan.tokens.push({ kind: ch === "(" ? "lparen" : "rparen", line: scan.line });
  scan.i += 1;
  return true;
}

function scanCompare(scan: Scan): boolean {
  const ch = scan.text[scan.i] ?? "";
  if (ch !== ">" && ch !== "<") {
    return false;
  }
  if (scan.text[scan.i + 1] === "=") {
    scan.tokens.push({ kind: "op", value: `${ch}=` as ">=" | "<=", line: scan.line });
    scan.i += 2;
    return true;
  }
  scan.tokens.push({ kind: "op", value: ch, line: scan.line });
  scan.i += 1;
  return true;
}

function appendEscape(scan: Scan, value: string): string {
  const escaped = scan.text[scan.i + 1];
  if (escaped === "\\" || escaped === '"') {
    scan.i += 2;
    return value + escaped;
  }
  fail(scan.line, "Invalid escape in string.");
}

function scanString(scan: Scan): boolean {
  if ((scan.text[scan.i] ?? "") !== '"') {
    return false;
  }
  scan.i += 1;
  let value = "";
  const start = scan.line;
  while (scan.i < scan.text.length) {
    const c = scan.text[scan.i] ?? "";
    if (c === "\n") {
      scan.line += 1;
    }
    if (c === "\\") {
      value = appendEscape(scan, value);
      continue;
    }
    if (c === '"') {
      scan.i += 1;
      scan.tokens.push({ kind: "string", value, line: start });
      return true;
    }
    value += c;
    scan.i += 1;
  }
  fail(start, "Unclosed string.");
}

function scanDecimal(scan: Scan, value: string): string {
  if (scan.text[scan.i] !== "." || !/[0-9]/.test(scan.text[scan.i + 1] ?? "")) {
    return value;
  }
  let next = `${value}.`;
  scan.i += 1;
  while (scan.i < scan.text.length && /[0-9]/.test(scan.text[scan.i] ?? "")) {
    next += scan.text[scan.i];
    scan.i += 1;
  }
  return next;
}

function scanNumber(scan: Scan): boolean {
  const ch = scan.text[scan.i] ?? "";
  if (!/[0-9]/.test(ch)) {
    return false;
  }
  const dateMatch = /^\d{4}-\d{2}-\d{2}/.exec(scan.text.slice(scan.i));
  if (dateMatch) {
    scan.tokens.push({ kind: "word", value: dateMatch[0], line: scan.line });
    scan.i += dateMatch[0].length;
    return true;
  }
  let value = ch;
  scan.i += 1;
  while (scan.i < scan.text.length && /[0-9]/.test(scan.text[scan.i] ?? "")) {
    value += scan.text[scan.i];
    scan.i += 1;
  }
  value = scanDecimal(scan, value);
  scan.tokens.push({ kind: "number", value, line: scan.line });
  return true;
}

function scanWord(scan: Scan): boolean {
  const ch = scan.text[scan.i] ?? "";
  if (!/[A-Za-z_]/.test(ch)) {
    return false;
  }
  let value = ch;
  scan.i += 1;
  while (scan.i < scan.text.length && /[A-Za-z0-9_-]/.test(scan.text[scan.i] ?? "")) {
    value += scan.text[scan.i];
    scan.i += 1;
  }
  scan.tokens.push({ kind: "word", value, line: scan.line });
  return true;
}

export function tokenize(text: string): Tok[] {
  const scan: Scan = { text, i: 0, line: 1, tokens: [] };
  while (scan.i < text.length) {
    if (skipWhitespace(scan) || scanParen(scan) || scanCompare(scan)) {
      continue;
    }
    if (scanString(scan) || scanNumber(scan) || scanWord(scan)) {
      continue;
    }
    fail(scan.line, `Unexpected character ${scan.text[scan.i] ?? ""}.`);
  }
  scan.tokens.push({ kind: "eof", line: scan.line });
  return scan.tokens;
}
