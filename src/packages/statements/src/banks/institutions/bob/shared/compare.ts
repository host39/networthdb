import type { Account } from "@ndb/core";
import { getHandler } from "@statements/banks/handlers/index";
import { BobStatementParser } from "@statements/banks/institutions/bob/shared/parser";
import { bobExcelTextIsAnnual } from "@statements/banks/institutions/bob/shared/xlsx";
import type { Transaction } from "@statements/banks/parsers/common";
import { parseMonthPeriod } from "@statements/period/statement-period";
import { format } from "date-fns";

const DIFF_LIMIT = 5;

type ExtractedStatement = {
  periodStart: string | null;
  periodEnd: string | null;
  opening: string | null;
  closing: string | null;
  transactions: string[];
};

function day(date: Date | null): string | null {
  return date ? format(date, "yyyy-MM-dd") : null;
}

function transactionKey(txn: Transaction): string {
  const credit = Number.parseFloat(txn.credited);
  const direction = credit > 0 ? "CR" : "DR";
  const amount = credit > 0 ? txn.credited : txn.debited;
  const description = txn.description.replace(/\s+/g, " ").trim();
  return [format(txn.date, "yyyy-MM-dd"), txn.refNo ?? "", description, amount, direction].join(
    "|"
  );
}

function extractStatement(
  text: string,
  sourceFile: string,
  account: Pick<Account, "bank" | "variant">
): ExtractedStatement {
  const handler = getHandler(account.bank, account.variant ?? undefined);
  const [start, end] = handler.getStatementPeriod(text);
  const rows = BobStatementParser.parse(text, sourceFile);
  return {
    periodStart: day(start),
    periodEnd: day(end),
    opening: handler.getOpeningBalance(text),
    closing: handler.getClosingBalance(text),
    transactions: rows.map(transactionKey).sort(),
  };
}

function onlyIn(left: string[], right: string[]): string[] {
  const counts = new Map<string, number>();
  for (const item of right) {
    counts.set(item, (counts.get(item) ?? 0) + 1);
  }
  const missing: string[] = [];
  for (const item of left) {
    const remaining = counts.get(item) ?? 0;
    if (remaining > 0) {
      counts.set(item, remaining - 1);
      continue;
    }
    missing.push(item);
  }
  return missing;
}

function describeTransactions(label: string, keys: string[]): string | null {
  if (keys.length === 0) {
    return null;
  }
  const shown = keys.slice(0, DIFF_LIMIT).map((key) => key.replaceAll("|", " "));
  const extra = keys.length - shown.length;
  const suffix = extra > 0 ? ` and ${extra} more` : "";
  return `${label}: ${shown.join("; ")}${suffix}`;
}

export function isMonthlyBobExcel(period: string, text: string): boolean {
  return parseMonthPeriod(period) !== null && !bobExcelTextIsAnnual(text);
}

export function describeBobSourceMismatch(
  period: string,
  pdfText: string,
  excelText: string,
  account: Pick<Account, "bank" | "variant">
): string | null {
  const pdf = extractStatement(pdfText, `${period}.pdf`, account);
  const excel = extractStatement(excelText, `${period}.csv`, account);
  const differences: string[] = [];
  if (pdf.opening !== excel.opening) {
    differences.push(
      `opening balance PDF ${pdf.opening ?? "none"} Excel ${excel.opening ?? "none"}`
    );
  }
  if (pdf.closing !== excel.closing) {
    differences.push(
      `closing balance PDF ${pdf.closing ?? "none"} Excel ${excel.closing ?? "none"}`
    );
  }
  if (
    pdf.periodStart &&
    pdf.periodEnd &&
    excel.periodStart &&
    excel.periodEnd &&
    (pdf.periodStart !== excel.periodStart || pdf.periodEnd !== excel.periodEnd)
  ) {
    differences.push(
      `statement period PDF ${pdf.periodStart} to ${pdf.periodEnd} ` +
        `Excel ${excel.periodStart} to ${excel.periodEnd}`
    );
  }
  const pdfOnly = describeTransactions("only in PDF", onlyIn(pdf.transactions, excel.transactions));
  const excelOnly = describeTransactions(
    "only in Excel",
    onlyIn(excel.transactions, pdf.transactions)
  );
  if (pdfOnly) {
    differences.push(pdfOnly);
  }
  if (excelOnly) {
    differences.push(excelOnly);
  }
  if (differences.length === 0) {
    return null;
  }
  return `${period} PDF and Excel extracts differ: ${differences.join("; ")}`;
}
