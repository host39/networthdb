import type { Account } from "@ndb/core";
import {
  describeBobSourceMismatch,
  isMonthlyBobExcel,
} from "@statements/banks/institutions/bob/shared/compare";
import { AlertKind, type AlertService } from "@statements/pipeline/jobs/alerts";
import {
  listMonthlyPdfRelatives,
  listMonthlyStatementCsvRelatives,
  statementCsvPeriodStem,
  statementTxtRelative,
  vaultStatementPeriod,
} from "@statements/storage/vault/path";
import type { VaultStore } from "@statements/storage/vault/store";

function bobPdfTextsByPeriod(
  store: VaultStore,
  account: Account,
  financialYear: string | null
): Map<string, string> {
  const pdfText = new Map<string, string>();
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
    const txt = store.readBytes(statementTxtRelative(account.accountType, account.id, period));
    if (txt) {
      pdfText.set(period, txt.toString("utf8"));
    }
  }
  return pdfText;
}

function mismatchMessageForCsv(
  store: VaultStore,
  account: Account,
  csvRelative: string,
  pdfText: Map<string, string>,
  warned: Set<string>
): { period: string; message: string } | null {
  const period = statementCsvPeriodStem(csvRelative);
  if (!period || warned.has(period)) {
    return null;
  }
  const csvBytes = store.readBytes(csvRelative);
  if (!csvBytes) {
    return null;
  }
  const excelText = csvBytes.toString("utf8");
  if (!isMonthlyBobExcel(period, excelText)) {
    return null;
  }
  const baseline = pdfText.get(period);
  if (baseline === undefined) {
    return null;
  }
  const message = describeBobSourceMismatch(period, baseline, excelText, account);
  if (!message) {
    return null;
  }
  return { period, message };
}

function warnBobCsvAgainstPdf(
  store: VaultStore,
  account: Account,
  financialYear: string | null,
  pdfText: Map<string, string>,
  alerts: AlertService
): void {
  const warned = new Set<string>();
  for (const csvRelative of listMonthlyStatementCsvRelatives(
    store,
    account.accountType,
    account.id,
    financialYear
  )) {
    const mismatch = mismatchMessageForCsv(store, account, csvRelative, pdfText, warned);
    if (!mismatch) {
      continue;
    }
    warned.add(mismatch.period);
    alerts.emit({
      kind: AlertKind.StatementSourceMismatch,
      message: mismatch.message,
      account: `${account.bank}/${account.id}`,
      sourceFile: csvRelative,
      textContains: [],
    });
  }
}

export function warnBobMonthlySourceMismatches(
  store: VaultStore,
  account: Account,
  financialYear: string | null,
  alerts: AlertService
): void {
  if (account.bank !== "bob") {
    return;
  }
  const pdfText = bobPdfTextsByPeriod(store, account, financialYear);
  warnBobCsvAgainstPdf(store, account, financialYear, pdfText, alerts);
}
