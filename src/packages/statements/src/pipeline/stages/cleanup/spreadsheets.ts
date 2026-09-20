import { existsSync, readdirSync, readFileSync, rmSync, statSync, writeFileSync } from "node:fs";
import { basename, extname, join } from "node:path";
import type { Account } from "@ndb/core";
import { bobXlsxToStatementText } from "@statements/banks/institutions/bob/shared/xlsx";
import { decryptSpreadsheet } from "@statements/ingest/xlsx/office-crypto";
import { type AlertService, emitPdfOpenAlert } from "@statements/pipeline/jobs/alerts";

export async function convertBobSpreadsheetsInPlace(
  stagingDir: string,
  account: Account,
  alerts: AlertService
): Promise<number> {
  if (account.bank !== "bob" || !existsSync(stagingDir) || !statSync(stagingDir).isDirectory()) {
    return 0;
  }

  let converted = 0;
  for (const entry of readdirSync(stagingDir, { withFileTypes: true })) {
    if (!entry.isFile() || extname(entry.name).toLowerCase() !== ".xlsx") {
      continue;
    }
    const path = join(stagingDir, entry.name);
    try {
      const decrypted = await decryptSpreadsheet(readFileSync(path), account.passwords);
      const text = await bobXlsxToStatementText(decrypted, entry.name);
      const csvName = `${basename(entry.name, extname(entry.name))}.csv`;
      writeFileSync(join(stagingDir, csvName), text, "utf8");
      rmSync(path);
      converted += 1;
    } catch (error) {
      emitPdfOpenAlert(alerts, account, path, {
        message: error instanceof Error ? error.message : String(error),
      });
    }
  }
  return converted;
}
