import { posix } from "node:path";
import { StageError } from "@statements/engine/errors";
import { BlobReader, type FileEntry, Uint8ArrayWriter, ZipReader } from "@zip.js/zip.js";

export class ZipArchiveError extends StageError {
  constructor(message: string) {
    super(message);
    this.name = "ZipArchiveError";
  }
}

export class ZipPasswordError extends ZipArchiveError {
  constructor(cause?: unknown) {
    super("configured password(s) did not open zip archive (also tried empty password)");
    this.cause = cause;
    this.name = "ZipPasswordError";
  }
}

export class ZipNoCsvError extends ZipArchiveError {
  constructor() {
    super("zip archive contains no csv files");
    this.name = "ZipNoCsvError";
  }
}

export class ZipNoStatementFilesError extends ZipArchiveError {
  constructor() {
    super("zip archive contains no statement files");
    this.name = "ZipNoStatementFilesError";
  }
}

export class ZipTooLargeError extends ZipArchiveError {
  constructor(detail: string) {
    super(`zip archive exceeds limits: ${detail}`);
    this.name = "ZipTooLargeError";
  }
}

// Statement archives are a handful of small files; anything past these is a decompression bomb.
const MAX_MEMBERS = 100;
const MAX_MEMBER_BYTES = 50 * 1024 * 1024;
const MAX_TOTAL_BYTES = 200 * 1024 * 1024;

type ExtractedCsv = {
  innerName: string;
  content: Buffer;
};

export function sanitizeZipMemberName(name: string): string {
  const normalized = posix.normalize(name.replaceAll("\\", "/"));
  const parts = normalized.split("/").filter((part) => part.length > 0);
  if (parts.length === 0 || normalized === "." || normalized === "..") {
    return "attachment";
  }
  const leaf = parts[parts.length - 1] ?? "attachment";
  if (leaf === "" || leaf === "." || leaf === "..") {
    return "attachment";
  }
  return leaf;
}

function isSafeZipMember(name: string): boolean {
  const normalized = name.replaceAll("\\", "/");
  if (normalized.startsWith("../") || normalized.startsWith("/")) {
    return false;
  }
  const parts = normalized.split("/").filter((part) => part.length > 0);
  if (parts.includes("..")) {
    return false;
  }
  if (parts[0] === "__MACOSX") {
    return false;
  }
  return !parts.some((part) => part.startsWith("."));
}

function isCsvMember(name: string): boolean {
  return sanitizeZipMemberName(name).toLowerCase().endsWith(".csv");
}

function isPdfMember(name: string): boolean {
  return sanitizeZipMemberName(name).toLowerCase().endsWith(".pdf");
}

function isStatementMember(name: string): boolean {
  return isCsvMember(name) || isPdfMember(name);
}

export function passwordCandidates(passwords: string[]): string[] {
  const seen = new Set<string>();
  const out: string[] = [""];
  seen.add("");
  for (const password of passwords) {
    if (!seen.has(password)) {
      seen.add(password);
      out.push(password);
    }
  }
  return out;
}

const ZIP_ENTRY_READ_TIMEOUT_MS = 2_000;

function readTimedOut(password: string): ZipArchiveError {
  return new ZipArchiveError(password ? "bad password" : "encrypted zip member requires password");
}

// Counts inflated bytes as they arrive, because the size in a zip header is attacker-controlled.
// Past the cap it discards instead of throwing: an error raised inside the writer leaves the
// library's decompressor stuck, which stalls the next archive.
class CappedWriter extends Uint8ArrayWriter {
  private written = 0;

  get overflowed(): boolean {
    return this.written > MAX_MEMBER_BYTES;
  }

  override async writeUint8Array(chunk: Uint8Array): Promise<void> {
    this.written += chunk.length;
    if (!this.overflowed) {
      await super.writeUint8Array(chunk);
    }
  }
}

// The race is what settles: an aborted read may never resolve or reject on its own.
async function readZipEntryData(entry: FileEntry, password: string): Promise<Uint8Array> {
  const abort = new AbortController();
  let timer: ReturnType<typeof setTimeout> | undefined;
  const timeout = new Promise<never>((_, reject) => {
    timer = setTimeout(() => {
      // Stops the inflate so a stalled or oversize member cannot keep burning CPU. Only abort
      // here: aborting after a read has finished breaks later reads from the same archive.
      abort.abort();
      reject(readTimedOut(password));
    }, ZIP_ENTRY_READ_TIMEOUT_MS);
  });
  const writer = new CappedWriter();
  const read = entry.getData(writer, { password: password || undefined, signal: abort.signal });
  read.catch(() => undefined);
  try {
    const bytes = await Promise.race([read, timeout]);
    if (writer.overflowed) {
      throw new ZipTooLargeError(`member ${sanitizeZipMemberName(entry.filename)}`);
    }
    return bytes;
  } finally {
    clearTimeout(timer);
  }
}

async function extractZipEntry(
  entry: Awaited<ReturnType<ZipReader<BlobReader>["getEntries"]>>[number],
  password: string
): Promise<ExtractedCsv> {
  if (entry.directory || !("getData" in entry)) {
    throw new ZipArchiveError(`zip entry is not a file: ${entry.filename}`);
  }
  if (entry.uncompressedSize > MAX_MEMBER_BYTES) {
    throw new ZipTooLargeError(`member ${sanitizeZipMemberName(entry.filename)}`);
  }
  try {
    return {
      innerName: sanitizeZipMemberName(entry.filename),
      content: Buffer.from(await readZipEntryData(entry as FileEntry, password)),
    };
  } catch (error) {
    if (error instanceof ZipArchiveError) {
      throw error;
    }
    const message = error instanceof Error ? error.message : String(error);
    if (/password|encrypted|decrypt/i.test(message)) {
      throw new ZipArchiveError(
        password ? "bad password" : "encrypted zip member requires password"
      );
    }
    throw new ZipArchiveError(message);
  }
}

function rethrowExtractMembersError(error: unknown): never {
  if (error instanceof ZipArchiveError) {
    throw error;
  }
  const message = error instanceof Error ? error.message : String(error);
  if (/unsafe filename/i.test(message)) {
    throw new ZipArchiveError(message);
  }
  if (/invalid.*zip|not a zip|corrupt|not recognized|file format/i.test(message)) {
    throw new ZipArchiveError(`invalid zip archive: ${message}`);
  }
  throw new ZipArchiveError(message);
}

function isFatalZipError(error: ZipArchiveError): boolean {
  if (error instanceof ZipTooLargeError) {
    return true;
  }
  if (error.message.includes("invalid zip archive")) {
    return true;
  }
  if (/unsafe filename/i.test(error.message)) {
    return true;
  }
  return false;
}

async function extractMembers(
  data: Buffer,
  password: string,
  isTarget: (name: string) => boolean
): Promise<ExtractedCsv[]> {
  const reader = new ZipReader(new BlobReader(new Blob([data])));
  try {
    const entries = await reader.getEntries();
    const extracted: ExtractedCsv[] = [];
    let totalBytes = 0;

    for (const entry of entries) {
      if (entry.directory) {
        continue;
      }
      const name = entry.filename;
      if (!isSafeZipMember(name) || !isTarget(name)) {
        continue;
      }
      if (extracted.length >= MAX_MEMBERS) {
        throw new ZipTooLargeError(`more than ${MAX_MEMBERS} statement files`);
      }

      const member = await extractZipEntry(entry, password);
      totalBytes += member.content.length;
      if (totalBytes > MAX_TOTAL_BYTES) {
        throw new ZipTooLargeError("total uncompressed size");
      }
      extracted.push(member);
    }

    if (extracted.length === 0) {
      throw new ZipArchiveError("zip archive contains no statement files");
    }

    return extracted;
  } catch (error) {
    rethrowExtractMembersError(error);
  } finally {
    await reader.close();
  }
}

function handleZipPasswordAttempt(error: ZipArchiveError, noMembersError: ZipArchiveError): void {
  if (error.message.includes("no statement files") || error.message.includes("no csv")) {
    throw noMembersError;
  }
  if (isFatalZipError(error)) {
    throw error;
  }
}

async function extractWithPasswords(
  data: Buffer,
  passwords: string[],
  isTarget: (name: string) => boolean,
  noMembersError: ZipArchiveError
): Promise<ExtractedCsv[]> {
  const candidates = passwordCandidates(passwords);
  let lastError: ZipArchiveError | undefined;

  for (const password of candidates) {
    try {
      return await extractMembers(data, password, isTarget);
    } catch (error) {
      if (error instanceof ZipArchiveError) {
        handleZipPasswordAttempt(error, noMembersError);
        lastError = error;
        continue;
      }
      throw error;
    }
  }

  if (lastError) {
    throw new ZipPasswordError(lastError);
  }
  throw noMembersError;
}

export async function extractCsvs(data: Buffer, passwords: string[]): Promise<ExtractedCsv[]> {
  return extractWithPasswords(data, passwords, isCsvMember, new ZipNoCsvError());
}

export async function extractStatements(
  data: Buffer,
  passwords: string[]
): Promise<ExtractedCsv[]> {
  return extractWithPasswords(data, passwords, isStatementMember, new ZipNoStatementFilesError());
}
