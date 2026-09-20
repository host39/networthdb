import { execFileSync } from "node:child_process";
import { existsSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { PdfError } from "@statements/ingest/pdf/errors";
import { pdfBytesLookEncrypted } from "@statements/ingest/pdf/helpers";
import { passwordCandidates } from "@statements/ingest/zip/index";

const QPDF_WARNINGS_EXIT = 3;
// A crafted PDF must not be able to hang a worker or flood its memory through qpdf.
const QPDF_LIMITS = { stdio: "pipe", timeout: 30_000, maxBuffer: 1024 * 1024 } as const;

export function redactPassword(message: string, password?: string): string {
  let redacted = message.replace(/--password=\S+/g, "--password=[REDACTED]");
  if (password && password.length > 0) {
    redacted = redacted.split(password).join("[REDACTED]");
  }
  return redacted;
}

function qpdfStatus(error: unknown): number | null {
  if (!error || typeof error !== "object" || !("status" in error)) {
    return null;
  }
  const status = (error as { status?: unknown }).status;
  return typeof status === "number" ? status : null;
}

function runQpdfDecrypt(inputPath: string, outputPath: string, password: string | undefined): void {
  const args = ["--warning-exit-0", "--decrypt"];
  if (password !== undefined && password.length > 0) {
    const passwordPath = join(dirname(inputPath), "password");
    writeFileSync(passwordPath, password, { mode: 0o600 });
    args.push(`--password-file=${passwordPath}`);
  }
  args.push(inputPath, outputPath);

  try {
    execFileSync("qpdf", args, QPDF_LIMITS);
  } catch (error) {
    if (qpdfStatus(error) === QPDF_WARNINGS_EXIT && existsSync(outputPath)) {
      return;
    }
    const message = error instanceof Error ? error.message : String(error);
    throw new PdfError(`qpdf decrypt failed: ${redactPassword(message, password)}`);
  }
}

export async function decryptPdfToBytes(data: Buffer, passwords: string[]): Promise<Buffer> {
  if (!pdfBytesLookEncrypted(data)) {
    return data;
  }

  const workDir = mkdtempSync(join(tmpdir(), "ndb-qpdf-"));
  const inputPath = join(workDir, "in.pdf");
  const outputPath = join(workDir, "out.pdf");
  try {
    writeFileSync(inputPath, data);

    const candidates = passwordCandidates(passwords);
    let lastError: string | undefined;
    for (const password of candidates) {
      try {
        runQpdfDecrypt(inputPath, outputPath, password.length > 0 ? password : undefined);
        const decrypted = readFileSync(outputPath);
        if (pdfBytesLookEncrypted(decrypted)) {
          throw new PdfError("qpdf output is still encrypted");
        }
        return decrypted;
      } catch (error) {
        const message = error instanceof Error ? error.message : String(error);
        lastError = redactPassword(message, password);
      }
    }

    throw new PdfError(`could not decrypt pdf: ${lastError ?? "qpdf failed"}`);
  } finally {
    rmSync(workDir, { recursive: true, force: true });
  }
}

/** Rewrite PDF structure so pdf.js can read text on all pages (BOB multi-page statements). */
export function qpdfLinearizeBytes(data: Buffer): Buffer {
  const workDir = mkdtempSync(join(tmpdir(), "ndb-qpdf-linearize-"));
  const inputPath = join(workDir, "in.pdf");
  const outputPath = join(workDir, "out.pdf");
  try {
    writeFileSync(inputPath, data);
    execFileSync("qpdf", ["--linearize", inputPath, outputPath], QPDF_LIMITS);
    return readFileSync(outputPath);
  } catch {
    return data;
  } finally {
    rmSync(workDir, { recursive: true, force: true });
  }
}

export async function decryptPdfFileInPlace(path: string, passwords: string[]): Promise<boolean> {
  const data = readFileSync(path);
  if (!pdfBytesLookEncrypted(data)) {
    return false;
  }
  const decrypted = await decryptPdfToBytes(data, passwords);
  writeFileSync(path, decrypted);
  return true;
}
