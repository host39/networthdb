import { randomBytes } from "node:crypto";
import {
  aesCbc,
  CFB_SIGNATURE,
  DIR_ENTRY_SIZE,
  deriveKey,
  ENDOFCHAIN,
  FATSECT,
  FREESECT,
  HEADER_SIZE,
  KEY_BLOCK,
  NOSTREAM,
  SECTOR_SIZE,
  sha512,
  spinPassword,
  VERIFIER_INPUT_BLOCK,
  VERIFIER_VALUE_BLOCK,
} from "@statements/ingest/xlsx/office-crypto";

function padBlock(data: Buffer): Buffer {
  if (data.length % 16 === 0) {
    return data;
  }
  const padded = Buffer.alloc(data.length + (16 - (data.length % 16)));
  data.copy(padded);
  return padded;
}

function encryptPackage(secret: Buffer, keyDataSalt: Buffer, plain: Buffer): Buffer {
  const parts: Buffer[] = [];
  const segmentSize = 4096;
  for (let offset = 0; offset < plain.length; offset += segmentSize) {
    const index = offset / segmentSize;
    const counter = Buffer.alloc(4);
    counter.writeUInt32LE(index);
    const iv = sha512(Buffer.concat([keyDataSalt, counter])).subarray(0, 16);
    parts.push(aesCbc(secret, iv, padBlock(plain.subarray(offset, offset + segmentSize)), true));
  }
  const encrypted = Buffer.concat(parts);
  const out = Buffer.alloc(8 + encrypted.length);
  out.writeBigUInt64LE(BigInt(plain.length));
  encrypted.copy(out, 8);
  return out;
}

function encryptionInfoXml(input: {
  keyDataSalt: Buffer;
  salt: Buffer;
  spinCount: number;
  verifierInput: Buffer;
  verifierHash: Buffer;
  secret: Buffer;
  password: string;
}): Buffer {
  const keyBytes = 32;
  const iv = input.salt;
  const spun = spinPassword(input.password, input.salt, input.spinCount);
  const encryptedVerifierInput = aesCbc(
    deriveKey(spun, VERIFIER_INPUT_BLOCK, keyBytes),
    iv,
    input.verifierInput,
    true
  );
  const encryptedVerifierHash = aesCbc(
    deriveKey(spun, VERIFIER_VALUE_BLOCK, keyBytes),
    iv,
    input.verifierHash,
    true
  );
  const encryptedKey = aesCbc(deriveKey(spun, KEY_BLOCK, keyBytes), iv, input.secret, true);
  const xml =
    `<?xml version="1.0" encoding="UTF-8" standalone="yes"?>` +
    `<encryption xmlns="http://schemas.microsoft.com/office/2006/encryption" ` +
    `xmlns:p="http://schemas.microsoft.com/office/2006/keyEncryptor/password">` +
    `<keyData saltSize="16" blockSize="16" keyBits="256" hashSize="64" cipherAlgorithm="AES" ` +
    `cipherChaining="ChainingModeCBC" hashAlgorithm="SHA512" ` +
    `saltValue="${input.keyDataSalt.toString("base64")}"/>` +
    `<keyEncryptors>` +
    `<keyEncryptor uri="http://schemas.microsoft.com/office/2006/keyEncryptor/password">` +
    `<p:encryptedKey spinCount="${input.spinCount}" saltSize="16" blockSize="16" ` +
    `keyBits="256" hashSize="64" ` +
    `cipherAlgorithm="AES" cipherChaining="ChainingModeCBC" hashAlgorithm="SHA512" ` +
    `saltValue="${input.salt.toString("base64")}" ` +
    `encryptedVerifierHashInput="${encryptedVerifierInput.toString("base64")}" ` +
    `encryptedVerifierHashValue="${encryptedVerifierHash.toString("base64")}" ` +
    `encryptedKeyValue="${encryptedKey.toString("base64")}"/>` +
    `</keyEncryptor></keyEncryptors></encryption>`;
  const body = Buffer.from(xml, "utf8");
  const padded = Buffer.alloc(4096);
  const header = Buffer.alloc(8);
  header.writeUInt16LE(4, 0);
  header.writeUInt16LE(4, 2);
  header.writeUInt32LE(0x40, 4);
  Buffer.concat([header, body]).copy(padded);
  return padded;
}

function writeDirectoryName(entry: Buffer, name: string): void {
  const encoded = Buffer.from(`${name}\u0000`, "utf16le");
  encoded.copy(entry, 0, 0, Math.min(64, encoded.length));
  entry.writeUInt16LE(encoded.length, 64);
}

function directoryEntry(input: {
  name: string;
  type: number;
  color: number;
  left?: number;
  right?: number;
  child?: number;
  start: number;
  size: number;
}): Buffer {
  const entry = Buffer.alloc(DIR_ENTRY_SIZE);
  writeDirectoryName(entry, input.name);
  entry[66] = input.type;
  entry[67] = input.color;
  entry.writeUInt32LE(input.left ?? NOSTREAM, 68);
  entry.writeUInt32LE(input.right ?? NOSTREAM, 72);
  entry.writeUInt32LE(input.child ?? NOSTREAM, 76);
  entry.writeUInt32LE(input.start, 116);
  entry.writeUInt32LE(input.size, 120);
  return entry;
}

function chainSectors(fat: number[], start: number, count: number): void {
  for (let index = 0; index < count; index += 1) {
    const sector = start + index;
    fat[sector] = index === count - 1 ? ENDOFCHAIN : sector + 1;
  }
}

function writeCompoundFile(encryptionInfo: Buffer, encryptedPackage: Buffer): Buffer {
  const infoSectors = encryptionInfo.length / SECTOR_SIZE;
  const packageSectors = Math.ceil(encryptedPackage.length / SECTOR_SIZE);
  const packageStart = 2 + infoSectors;
  const fat = Array.from({ length: 128 }, () => FREESECT);
  fat[0] = FATSECT;
  fat[1] = ENDOFCHAIN;
  chainSectors(fat, 2, infoSectors);
  chainSectors(fat, packageStart, packageSectors);

  const header = Buffer.alloc(HEADER_SIZE);
  CFB_SIGNATURE.copy(header, 0);
  header.writeUInt16LE(0x003e, 0x18);
  header.writeUInt16LE(0x0003, 0x1a);
  header.writeUInt16LE(0xfffe, 0x1c);
  header.writeUInt16LE(9, 0x1e);
  header.writeUInt16LE(6, 0x20);
  header.writeUInt32LE(1, 0x2c);
  header.writeUInt32LE(1, 0x30);
  // Keep every stream on the regular FAT. A non-zero cutoff would send the
  // small EncryptedPackage into an empty mini-stream and break round-trips.
  header.writeUInt32LE(0, 0x38);
  header.writeUInt32LE(ENDOFCHAIN, 0x3c);
  header.writeUInt32LE(0, 0x40);
  header.writeUInt32LE(ENDOFCHAIN, 0x44);
  header.writeUInt32LE(0, 0x48);
  for (let index = 0; index < 109; index += 1) {
    header.writeUInt32LE(FREESECT, 0x4c + index * 4);
  }
  header.writeUInt32LE(0, 0x4c);

  const fatSector = Buffer.alloc(SECTOR_SIZE);
  for (let index = 0; index < fat.length; index += 1) {
    fatSector.writeUInt32LE(fat[index] ?? FREESECT, index * 4);
  }

  const directory = Buffer.alloc(SECTOR_SIZE);
  directoryEntry({
    name: "Root Entry",
    type: 5,
    color: 1,
    child: 1,
    start: ENDOFCHAIN,
    size: 0,
  }).copy(directory, 0);
  directoryEntry({
    name: "EncryptionInfo",
    type: 2,
    color: 1,
    right: 2,
    start: 2,
    size: encryptionInfo.length,
  }).copy(directory, DIR_ENTRY_SIZE);
  directoryEntry({
    name: "EncryptedPackage",
    type: 2,
    color: 0,
    start: packageStart,
    size: encryptedPackage.length,
  }).copy(directory, DIR_ENTRY_SIZE * 2);

  const packagePadded = Buffer.alloc(packageSectors * SECTOR_SIZE);
  encryptedPackage.copy(packagePadded);
  return Buffer.concat([header, fatSector, directory, encryptionInfo, packagePadded]);
}

/** Test helper. Production files are decrypted, not created. */
export function encryptSpreadsheet(data: Buffer, password: string, spinCount = 100_000): Buffer {
  const salt = randomBytes(16);
  const keyDataSalt = randomBytes(16);
  const secret = randomBytes(32);
  const verifierInput = randomBytes(16);
  const info = encryptionInfoXml({
    keyDataSalt,
    salt,
    spinCount,
    verifierInput,
    verifierHash: sha512(verifierInput),
    secret,
    password,
  });
  const encryptedPackage = encryptPackage(secret, keyDataSalt, data);
  return writeCompoundFile(info, encryptedPackage);
}
