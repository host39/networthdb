import { existsSync, readdirSync, readFileSync, rmSync, statSync, writeFileSync } from "node:fs";
import { basename, dirname } from "node:path";
import type { Account } from "@ndb/core";
import { getHandler } from "@statements/banks/handlers/index";
import { bobTextIncomplete } from "@statements/banks/institutions/bob/shared/helpers";
import {
  decryptPdfFileInPlace,
  decryptPdfToBytes,
  extractBytesText,
  extractPdfText,
  pdfBytesLookEncrypted,
} from "@statements/ingest/pdf/index";
import { AlertKind, type AlertService, emitPdfOpenAlert } from "@statements/pipeline/jobs/alerts";
import type { MonthGroups } from "@statements/pipeline/stages/cleanup/models";
import { statementShouldExclude } from "@statements/pipeline/stages/cleanup/prepare-common";
import { manualUploadPeriod } from "@statements/pipeline/stages/upload/index";
import {
  isCsvPath,
  isPdfPath,
  iterPdfs,
  listMonthlyPdfRelatives,
  statementTxtRelative,
  vaultStatementPeriod,
} from "@statements/storage/vault/path";
import type { VaultStore } from "@statements/storage/vault/store";

const METADATA_FILENAME = "metadata.json";

export function isStagingPdf(stagingDir: string, path: string): boolean {
  return (
    dirname(path) === stagingDir && existsSync(path) && statSync(path).isFile() && isPdfPath(path)
  );
}

export function isStagingCsv(stagingDir: string, path: string): boolean {
  return (
    dirname(path) === stagingDir && existsSync(path) && statSync(path).isFile() && isCsvPath(path)
  );
}

export function pruneUnsupportedStagingFiles(stagingDir: string): number {
  if (!existsSync(stagingDir) || !statSync(stagingDir).isDirectory()) {
    return 0;
  }

  let removed = 0;
  for (const entry of readdirSync(stagingDir, { withFileTypes: true })) {
    if (!entry.isFile()) {
      continue;
    }
    const ext = entry.name.split(".").pop()?.toLowerCase() ?? "";
    if (ext === "pdf" || ext === "csv" || ext === "xlsx" || entry.name === METADATA_FILENAME) {
      continue;
    }
    try {
      rmSync(`${stagingDir}/${entry.name}`);
      removed += 1;
    } catch {
      // ignore
    }
  }
  return removed;
}

export async function decryptPdfsInPlace(
  stagingDir: string,
  account: Account,
  alerts: AlertService
): Promise<number> {
  let decrypted = 0;
  for (const path of iterPdfs(stagingDir)) {
    try {
      await decryptPdfFileInPlace(path, account.passwords);
      const onDisk = readFileSync(path);
      if (pdfBytesLookEncrypted(onDisk)) {
        const decryptedBytes = await decryptPdfToBytes(onDisk, account.passwords);
        writeFileSync(path, Buffer.from(decryptedBytes));
      }
      await extractPdfText(path, account.passwords);
      if (pdfBytesLookEncrypted(readFileSync(path))) {
        throw new Error("staging pdf is still encrypted after qpdf decrypt");
      }
      decrypted += 1;
    } catch (error) {
      emitPdfOpenAlert(alerts, account, path, {
        message: error instanceof Error ? error.message : String(error),
      });
    }
  }
  return decrypted;
}

export async function repairEncryptedVaultPdfs(
  store: VaultStore,
  account: Account,
  financialYear: string | null,
  alerts: AlertService
): Promise<number> {
  let repaired = 0;
  for (const pdfRelative of listMonthlyPdfRelatives(
    store,
    account.accountType,
    account.id,
    financialYear
  )) {
    const bytes = store.readBytes(pdfRelative);
    if (!bytes || !pdfBytesLookEncrypted(bytes)) {
      continue;
    }
    try {
      const decrypted = await decryptPdfToBytes(bytes, account.passwords);
      store.writeBytes(pdfRelative, decrypted);
      repaired += 1;
    } catch (error) {
      emitPdfOpenAlert(alerts, account, pdfRelative, {
        message: error instanceof Error ? error.message : String(error),
      });
    }
  }
  return repaired;
}

async function writeStatementTxt(
  store: VaultStore,
  account: Account,
  pdfRelative: string,
  alerts: AlertService,
  overwrite: boolean
): Promise<boolean> {
  const period = vaultStatementPeriod(pdfRelative);
  if (!period) {
    return false;
  }
  const txtRelative = statementTxtRelative(account.accountType, account.id, period);
  if (!overwrite && store.exists(txtRelative)) {
    return false;
  }
  const pdfBytes = store.readBytes(pdfRelative);
  if (!pdfBytes || pdfBytesLookEncrypted(pdfBytes)) {
    return false;
  }
  try {
    const handler = getHandler(account.bank, account.variant ?? undefined);
    const raw = await extractBytesText(pdfBytes, account.passwords);
    const cleaned = handler.cleanText(raw);
    store.writeBytes(txtRelative, Buffer.from(cleaned, "utf8"));
    if (account.bank === "bob" && bobTextIncomplete(cleaned)) {
      alerts.emit({
        kind: AlertKind.TextContainsMissing,
        message:
          "multi-page statement PDF has no extractable transaction lines; ledger may be empty for this period",
        account: `${account.bank}/${account.id}`,
        sourceFile: pdfRelative,
        textContains: ["Transaction Details"],
      });
    }
    return true;
  } catch (error) {
    emitPdfOpenAlert(alerts, account, pdfRelative, {
      message: error instanceof Error ? error.message : String(error),
    });
    return false;
  }
}

type RefreshVaultTxtOptions = {
  /** When true, rewrite existing `.txt` so balance/parser fixes re-apply. */
  overwrite?: boolean;
};

/** Ensure vault `.txt` exists beside each monthly PDF (optionally overwrite). */
export async function refreshStatementTxt(
  store: VaultStore,
  account: Account,
  financialYear: string | null,
  alerts: AlertService,
  options?: RefreshVaultTxtOptions
): Promise<number> {
  const overwrite = options?.overwrite === true;
  let refreshed = 0;
  for (const pdfRelative of listMonthlyPdfRelatives(
    store,
    account.accountType,
    account.id,
    financialYear
  )) {
    if (await writeStatementTxt(store, account, pdfRelative, alerts, overwrite)) {
      refreshed += 1;
    }
  }
  return refreshed;
}

function pruneExcludedRaw(input: {
  stagingDir: string;
  account: Account;
  rawByPath: Map<string, string>;
  isStagingFile: (stagingDir: string, path: string) => boolean;
  sanitize: (raw: string) => string;
  compareSanitized: boolean;
}): number {
  let removed = 0;
  for (const [path, raw] of input.rawByPath) {
    if (!existsSync(path) || !input.isStagingFile(input.stagingDir, path)) {
      continue;
    }
    const filename = basename(path);
    if (manualUploadPeriod(filename)) {
      continue;
    }
    const sanitized = input.compareSanitized ? input.sanitize(raw) : raw;
    if (!statementShouldExclude(raw, sanitized, input.account, false)) {
      continue;
    }
    rmSync(path);
    removed += 1;
  }
  return removed;
}

export function pruneExcludedStaging(
  stagingDir: string,
  account: Account,
  collected: MonthGroups,
  csvCollected?: MonthGroups
): number {
  const handler = getHandler(account.bank, account.variant ?? undefined);
  let removed = pruneExcludedRaw({
    stagingDir,
    account,
    rawByPath: collected.rawByPath,
    isStagingFile: isStagingPdf,
    sanitize: (raw) => handler.cleanText(raw),
    compareSanitized: true,
  });

  if (csvCollected) {
    removed += pruneExcludedRaw({
      stagingDir,
      account,
      rawByPath: csvCollected.rawByPath,
      isStagingFile: isStagingCsv,
      sanitize: (raw) => raw,
      compareSanitized: false,
    });
  }

  return removed;
}
