import { afterEach, describe, expect, test } from "bun:test";
import { execFileSync } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { assertQpdfAvailable } from "@statements/ingest/pdf/helpers";
import {
  classifyPdfOpenDetail,
  decryptPdfToBytes,
  extractBytesText,
  extractPdfText,
  PdfError,
  pdfBytesLookEncrypted,
  toPdfOpenFailure,
} from "@statements/ingest/pdf/index";
import { PDFDocument, StandardFonts } from "pdf-lib";

async function buildSamplePdfBytes(text: string): Promise<Buffer> {
  const doc = await PDFDocument.create();
  const page = doc.addPage();
  const font = await doc.embedFont(StandardFonts.Courier);
  page.drawText(text, { x: 100, y: 600, size: 12, font });
  return Buffer.from(await doc.save());
}

describe("pdf extract", () => {
  let tempDir = "";

  afterEach(() => {
    if (tempDir) {
      rmSync(tempDir, { recursive: true, force: true });
      tempDir = "";
    }
  });

  test("extract unencrypted pdf text", async () => {
    tempDir = mkdtempSync(join(tmpdir(), "ndb-pdf-test-"));
    const path = join(tempDir, "plain.pdf");
    writeFileSync(path, await buildSamplePdfBytes("SAMPLE TEXT"));
    const text = await extractPdfText(path, []);
    expect(text).toContain("SAMPLE TEXT");
  });

  test("extract from bytes", async () => {
    const text = await extractBytesText(await buildSamplePdfBytes("OneCard Statement"), []);
    expect(text).toContain("OneCard Statement");
  });

  test("extract groups text items into lines by vertical position", async () => {
    const doc = await PDFDocument.create();
    const page = doc.addPage();
    const font = await doc.embedFont(StandardFonts.Courier);
    page.drawText("LINE_ONE", { x: 72, y: 700, size: 12, font });
    page.drawText("LINE_TWO", { x: 72, y: 500, size: 12, font });
    const text = await extractBytesText(Buffer.from(await doc.save()), []);
    expect(text).toContain("LINE_ONE");
    expect(text).toContain("LINE_TWO");
    expect(text.indexOf("LINE_ONE")).toBeLessThan(text.indexOf("LINE_TWO"));
    expect(text).toMatch(/LINE_ONE\nLINE_TWO/);
  });

  test("extract missing file fails", async () => {
    tempDir = mkdtempSync(join(tmpdir(), "ndb-pdf-test-"));
    const path = join(tempDir, "missing.pdf");
    await expect(extractPdfText(path, [])).rejects.toBeInstanceOf(PdfError);
  });

  test("classify incorrect password error", () => {
    expect(classifyPdfOpenDetail("the supplied password is incorrect")).toBe("incorrect-password");
  });

  test("classify unsupported encryption errors", () => {
    expect(classifyPdfOpenDetail("unsupported key length")).toBe("unsupported-encryption");
    expect(classifyPdfOpenDetail("invalid key length")).toBe("unsupported-encryption");
    expect(
      classifyPdfOpenDetail(
        "the document uses an encryption scheme that is not implemented in lopdf"
      )
    ).toBe("unsupported-encryption");
  });

  test("toPdfOpenFailure uses trailing detail", () => {
    const failure = toPdfOpenFailure(
      new PdfError("could not open /tmp/bad.pdf: the supplied password is incorrect")
    );
    expect(failure.kind).toBe("incorrect-password");
  });

  test("decrypt password protected pdf to unencrypted bytes", async () => {
    assertQpdfAvailable();
    tempDir = mkdtempSync(join(tmpdir(), "ndb-pdf-test-"));

    const password = "bob-test";
    const plainPath = join(tempDir, "plain.pdf");
    const encryptedPath = join(tempDir, "encrypted.pdf");
    writeFileSync(plainPath, await buildSamplePdfBytes("BOB protected"));
    execFileSync(
      "qpdf",
      ["--encrypt", password, password, "128", "--use-aes=y", "--", plainPath, encryptedPath],
      { stdio: "pipe" }
    );
    const encrypted = readFileSync(encryptedPath);
    expect(pdfBytesLookEncrypted(encrypted)).toBe(true);
    const decrypted = await decryptPdfToBytes(encrypted, [password]);
    expect(pdfBytesLookEncrypted(decrypted)).toBe(false);
    const text = await extractBytesText(decrypted, []);
    expect(text).toContain("BOB protected");
  });

  test("wrong password failure does not include the password", async () => {
    assertQpdfAvailable();
    tempDir = mkdtempSync(join(tmpdir(), "ndb-pdf-test-"));

    const password = "real-statement-secret";
    const wrongPassword = "wrong-statement-secret";
    const plainPath = join(tempDir, "plain.pdf");
    const encryptedPath = join(tempDir, "encrypted.pdf");
    writeFileSync(plainPath, await buildSamplePdfBytes("ICICI protected"));
    execFileSync(
      "qpdf",
      ["--encrypt", password, password, "128", "--use-aes=y", "--", plainPath, encryptedPath],
      { stdio: "pipe" }
    );

    const encrypted = readFileSync(encryptedPath);
    try {
      await decryptPdfToBytes(encrypted, [wrongPassword]);
      throw new Error("decrypt should have failed");
    } catch (error) {
      expect(error).toBeInstanceOf(PdfError);
      const message = error instanceof Error ? error.message : String(error);
      expect(message).toMatch(/could not decrypt pdf/);
      expect(message).not.toContain(wrongPassword);
      expect(message).not.toContain(password);
      expect(message).not.toContain("--password=");
    }
  });

  test("decrypts files qpdf only accepts with warnings", async () => {
    assertQpdfAvailable();
    tempDir = mkdtempSync(join(tmpdir(), "ndb-pdf-test-"));

    const password = "warn-secret";
    const plainPath = join(tempDir, "plain.pdf");
    const encryptedPath = join(tempDir, "encrypted.pdf");
    writeFileSync(plainPath, await buildSamplePdfBytes("WARNING SAMPLE"));
    execFileSync("qpdf", ["--encrypt", password, password, "256", "--", plainPath, encryptedPath], {
      stdio: "pipe",
    });
    const encrypted = readFileSync(encryptedPath);
    // qpdf 12+ treats /Size mismatches as hard errors (exit 2, no output). Keep
    // corruptions that still decrypt with warnings (exit 3) only.
    const cases = [
      { name: "endobj", bytes: breakEndobj(encrypted), warning: "expected endobj" },
      { name: "perms", bytes: flipPermsField(encrypted), warning: "/Perms field" },
    ];

    for (const sample of cases) {
      const inputPath = join(tempDir, `${sample.name}.pdf`);
      const rawPath = join(tempDir, `${sample.name}-raw.pdf`);
      writeFileSync(inputPath, sample.bytes);
      const checked = runQpdf(["--decrypt", `--password=${password}`, inputPath, rawPath]);
      expect(checked.status).toBe(3);
      expect(checked.stderr).toContain(sample.warning);

      const decrypted = await decryptPdfToBytes(sample.bytes, [password]);
      expect(pdfBytesLookEncrypted(decrypted)).toBe(false);
      const text = await extractBytesText(decrypted, []);
      expect(text).toContain("WARNING SAMPLE");
    }
  });
});

function runQpdf(args: string[]): { status: number; stderr: string } {
  try {
    execFileSync("qpdf", args, { stdio: "pipe" });
    return { status: 0, stderr: "" };
  } catch (error) {
    const failed = error as { status?: number; stderr?: Buffer };
    return {
      status: typeof failed.status === "number" ? failed.status : 1,
      stderr: Buffer.isBuffer(failed.stderr) ? failed.stderr.toString("utf8") : "",
    };
  }
}

function breakEndobj(data: Buffer): Buffer {
  const marker = Buffer.from("endobj");
  const xref = data.lastIndexOf("xref");
  const idx = data.lastIndexOf(marker, xref === -1 ? data.length : xref);
  if (idx < 0) {
    throw new Error("fixture missing endobj");
  }
  const copy = Buffer.from(data);
  copy[idx + 5] = "X".charCodeAt(0);
  return copy;
}

function flipPermsField(data: Buffer): Buffer {
  const marker = Buffer.from("/Perms <");
  const idx = data.indexOf(marker);
  if (idx < 0) {
    throw new Error("fixture missing /Perms");
  }
  const copy = Buffer.from(data);
  const at = idx + marker.length;
  const current = copy[at] ?? 0;
  copy[at] = current === 0x30 ? 0x31 : 0x30;
  return copy;
}
