import { createCipheriv, createDecipheriv, createHash } from "node:crypto";
import { redactPassword } from "@statements/ingest/pdf/decrypt";
import { passwordCandidates } from "@statements/ingest/zip/index";

export const CFB_SIGNATURE = Buffer.from([0xd0, 0xcf, 0x11, 0xe0, 0xa1, 0xb1, 0x1a, 0xe1]);
export const ENDOFCHAIN = 0xfffffffe;
export const FREESECT = 0xffffffff;
export const FATSECT = 0xfffffffd;
export const NOSTREAM = 0xffffffff;
export const HEADER_SIZE = 512;
export const SECTOR_SIZE = 512;
export const DIR_ENTRY_SIZE = 128;

export const VERIFIER_INPUT_BLOCK = Buffer.from("fea7d2763b4b9e79", "hex");
export const VERIFIER_VALUE_BLOCK = Buffer.from("d7aa0f6d3061344e", "hex");
export const KEY_BLOCK = Buffer.from("146e0be7abacd0d6", "hex");

type OfficeStreams = {
  encryptionInfo: Buffer;
  encryptedPackage: Buffer;
};

export function sha512(data: Buffer): Buffer {
  return createHash("sha512").update(data).digest();
}

// Office writes 100,000. The count comes from the file, so an unbounded value is a CPU bomb.
const MAX_SPIN_COUNT = 10_000_000;

/** The slow, password-dependent part of key derivation. Run once and reuse for every block key. */
export function spinPassword(password: string, salt: Buffer, spinCount: number): Buffer {
  if (!Number.isInteger(spinCount) || spinCount < 0 || spinCount > MAX_SPIN_COUNT) {
    throw new Error("spreadsheet spin count is out of range");
  }

  let hash = sha512(Buffer.concat([salt, Buffer.from(password, "utf16le")]));
  for (let index = 0; index < spinCount; index += 1) {
    const counter = Buffer.alloc(4);
    counter.writeUInt32LE(index);
    hash = sha512(Buffer.concat([counter, hash]));
  }
  return hash;
}

export function deriveKey(spun: Buffer, blockKey: Buffer, keyBytes: number): Buffer {
  return sha512(Buffer.concat([spun, blockKey])).subarray(0, keyBytes);
}

export function aesCbc(key: Buffer, iv: Buffer, data: Buffer, encrypt: boolean): Buffer {
  const algorithm = key.length === 16 ? "aes-128-cbc" : "aes-256-cbc";
  const cipher = encrypt
    ? createCipheriv(algorithm, key, iv)
    : createDecipheriv(algorithm, key, iv);
  cipher.setAutoPadding(false);
  return Buffer.concat([cipher.update(data), cipher.final()]);
}

function attr(source: string, name: string): string {
  const match = new RegExp(`\\b${name}="([^"]*)"`).exec(source);
  const value = match?.[1];
  if (!value) {
    throw new Error(`spreadsheet encryption is missing ${name}`);
  }
  return value;
}

function tagSource(xml: string, tag: string): string {
  const match = new RegExp(`<[^>]*\\b${tag}\\b([^>]*)/?>`).exec(xml);
  const value = match?.[1];
  if (!value) {
    throw new Error(`spreadsheet encryption is missing ${tag}`);
  }
  return value;
}

function isSpecialSector(sector: number): boolean {
  return sector >= 0xfffffffa;
}

function readSector(data: Buffer, sector: number, sectorSize: number): Buffer {
  const offset = (sector + 1) * sectorSize;
  return data.subarray(offset, offset + sectorSize);
}

function readChain(
  data: Buffer,
  start: number,
  fat: Uint32Array,
  sectorSize: number,
  byteLength: number,
  headerSectors: number
): Buffer {
  if (start === ENDOFCHAIN || byteLength === 0) {
    return Buffer.alloc(0);
  }
  const parts: Buffer[] = [];
  let sector = start;
  const seen = new Set<number>();
  while (!isSpecialSector(sector)) {
    if (seen.has(sector) || seen.size > fat.length + 1) {
      throw new Error("spreadsheet sector chain is invalid");
    }
    seen.add(sector);
    const offset = (sector + headerSectors) * sectorSize;
    parts.push(data.subarray(offset, offset + sectorSize));
    const next = fat[sector];
    if (next === undefined) {
      break;
    }
    sector = next;
  }
  return Buffer.concat(parts).subarray(0, byteLength);
}

function readFat(data: Buffer, sectorSize: number): Uint32Array {
  const fatSectorIds: number[] = [];
  for (let index = 0; index < 109; index += 1) {
    const sector = data.readUInt32LE(0x4c + index * 4);
    if (sector !== FREESECT) {
      fatSectorIds.push(sector);
    }
  }

  let difatSector = data.readUInt32LE(0x44);
  const difatCount = data.readUInt32LE(0x48);
  let walked = 0;
  while (!isSpecialSector(difatSector) && walked < difatCount) {
    const sector = readSector(data, difatSector, sectorSize);
    const entries = sectorSize / 4 - 1;
    for (let index = 0; index < entries; index += 1) {
      const value = sector.readUInt32LE(index * 4);
      if (value !== FREESECT) {
        fatSectorIds.push(value);
      }
    }
    difatSector = sector.readUInt32LE(entries * 4);
    walked += 1;
  }

  const values: number[] = [];
  for (const sectorId of fatSectorIds) {
    const sector = readSector(data, sectorId, sectorSize);
    for (let offset = 0; offset < sector.length; offset += 4) {
      values.push(sector.readUInt32LE(offset));
    }
  }
  return Uint32Array.from(values);
}

type DirectoryEntry = {
  name: string;
  type: number;
  start: number;
  size: number;
};

function readDirectory(data: Buffer, fat: Uint32Array, sectorSize: number): DirectoryEntry[] {
  const firstDir = data.readUInt32LE(0x30);
  const bytes = readChain(data, firstDir, fat, sectorSize, sectorSize * 64, 1);
  const entries: DirectoryEntry[] = [];
  for (let offset = 0; offset + DIR_ENTRY_SIZE <= bytes.length; offset += DIR_ENTRY_SIZE) {
    const entry = bytes.subarray(offset, offset + DIR_ENTRY_SIZE);
    const nameLength = entry.readUInt16LE(64);
    const type = entry[66] ?? 0;
    if (type === 0 || nameLength < 2) {
      continue;
    }
    const name = entry.subarray(0, nameLength - 2).toString("utf16le");
    entries.push({
      name,
      type,
      start: entry.readUInt32LE(116),
      size: entry.readUInt32LE(120),
    });
  }
  return entries;
}

function readStream(
  data: Buffer,
  entry: DirectoryEntry,
  fat: Uint32Array,
  miniFat: Uint32Array,
  miniStream: Buffer,
  sectorSize: number,
  miniSectorSize: number,
  cutoff: number
): Buffer {
  if (entry.type !== 5 && entry.size < cutoff) {
    return readChain(miniStream, entry.start, miniFat, miniSectorSize, entry.size, 0);
  }
  return readChain(data, entry.start, fat, sectorSize, entry.size, 1);
}

function readOfficeStreams(data: Buffer): OfficeStreams {
  if (!data.subarray(0, 8).equals(CFB_SIGNATURE)) {
    throw new Error("spreadsheet is not an encrypted workbook");
  }
  const sectorShift = data.readUInt16LE(0x1e);
  const miniShift = data.readUInt16LE(0x20);
  const sectorSize = 2 ** sectorShift;
  const miniSectorSize = 2 ** miniShift;
  const cutoff = data.readUInt32LE(0x38);
  const fat = readFat(data, sectorSize);
  const entries = readDirectory(data, fat, sectorSize);
  const root = entries.find((entry) => entry.type === 5);
  if (!root) {
    throw new Error("spreadsheet is missing its root storage");
  }

  const miniFat = readChain(
    data,
    data.readUInt32LE(0x3c),
    fat,
    sectorSize,
    data.readUInt32LE(0x40) * sectorSize,
    1
  );
  const miniFatValues = new Uint32Array(miniFat.length / 4);
  for (let index = 0; index < miniFatValues.length; index += 1) {
    miniFatValues[index] = miniFat.readUInt32LE(index * 4);
  }
  const miniStream = readChain(data, root.start, fat, sectorSize, root.size, 1);

  const find = (name: string): DirectoryEntry => {
    const entry = entries.find((item) => item.name.toLowerCase() === name.toLowerCase());
    if (!entry) {
      throw new Error(`spreadsheet is missing ${name}`);
    }
    return entry;
  };

  return {
    encryptionInfo: readStream(
      data,
      find("EncryptionInfo"),
      fat,
      miniFatValues,
      miniStream,
      sectorSize,
      miniSectorSize,
      cutoff
    ),
    encryptedPackage: readStream(
      data,
      find("EncryptedPackage"),
      fat,
      miniFatValues,
      miniStream,
      sectorSize,
      miniSectorSize,
      cutoff
    ),
  };
}

function encryptionXml(info: Buffer): string {
  const xml = info.subarray(8).toString("utf8");
  const end = xml.indexOf("</encryption>");
  if (end === -1) {
    throw new Error("spreadsheet encryption description is invalid");
  }
  return xml.slice(0, end + "</encryption>".length);
}

function decryptPackage(
  secret: Buffer,
  keyDataSalt: Buffer,
  blockSize: number,
  pkg: Buffer
): Buffer {
  if (pkg.length < 8) {
    throw new Error("spreadsheet encrypted package is truncated");
  }
  const size = Number(pkg.readBigUInt64LE(0));
  const encrypted = pkg.subarray(8);
  if (encrypted.length % 16 !== 0) {
    throw new Error("spreadsheet encrypted package is not block-aligned");
  }
  const out = Buffer.alloc(encrypted.length);
  const segmentSize = 4096;
  for (let offset = 0; offset < encrypted.length; offset += segmentSize) {
    const index = offset / segmentSize;
    const counter = Buffer.alloc(4);
    counter.writeUInt32LE(index);
    const iv = sha512(Buffer.concat([keyDataSalt, counter])).subarray(0, blockSize);
    const chunk = encrypted.subarray(offset, offset + segmentSize);
    aesCbc(secret, iv, chunk, false).copy(out, offset);
  }
  return out.subarray(0, size);
}

function decryptAgileBuffer(data: Buffer, password: string): Buffer {
  const streams = readOfficeStreams(data);
  const xml = encryptionXml(streams.encryptionInfo);
  const keyData = tagSource(xml, "keyData");
  const encryptedKey = tagSource(xml, "encryptedKey");
  const blockSize = Number(attr(encryptedKey, "blockSize"));
  const keyBytes = Number(attr(encryptedKey, "keyBits")) / 8;
  const hashSize = Number(attr(encryptedKey, "hashSize"));
  const spinCount = Number(attr(encryptedKey, "spinCount"));
  const salt = Buffer.from(attr(encryptedKey, "saltValue"), "base64");
  const keyDataSalt = Buffer.from(attr(keyData, "saltValue"), "base64");

  const spun = spinPassword(password, salt, spinCount);
  const verifierInput = aesCbc(
    deriveKey(spun, VERIFIER_INPUT_BLOCK, keyBytes),
    salt.subarray(0, blockSize),
    Buffer.from(attr(encryptedKey, "encryptedVerifierHashInput"), "base64"),
    false
  );
  const verifierHash = aesCbc(
    deriveKey(spun, VERIFIER_VALUE_BLOCK, keyBytes),
    salt.subarray(0, blockSize),
    Buffer.from(attr(encryptedKey, "encryptedVerifierHashValue"), "base64"),
    false
  );
  if (!sha512(verifierInput).subarray(0, hashSize).equals(verifierHash.subarray(0, hashSize))) {
    throw new Error("incorrect spreadsheet password");
  }

  const secret = aesCbc(
    deriveKey(spun, KEY_BLOCK, keyBytes),
    salt.subarray(0, blockSize),
    Buffer.from(attr(encryptedKey, "encryptedKeyValue"), "base64"),
    false
  ).subarray(0, keyBytes);
  return decryptPackage(secret, keyDataSalt, blockSize, streams.encryptedPackage);
}

function spreadsheetIsEncrypted(data: Buffer): boolean {
  return data.length >= 8 && data.subarray(0, 8).equals(CFB_SIGNATURE);
}

export async function decryptSpreadsheet(data: Buffer, passwords: string[]): Promise<Buffer> {
  if (!spreadsheetIsEncrypted(data)) {
    if (data.subarray(0, 2).toString("utf8") === "PK") {
      return data;
    }
    throw new Error("spreadsheet is not an Excel workbook");
  }

  const candidates = passwordCandidates(passwords).filter((password) => password.length > 0);
  let lastError = "no password configured";
  for (const password of candidates) {
    try {
      return decryptAgileBuffer(data, password);
    } catch (error) {
      const message = error instanceof Error ? error.message : String(error);
      lastError = redactPassword(message, password);
    }
  }
  throw new Error(`could not decrypt spreadsheet: ${lastError}`);
}
