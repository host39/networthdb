import { afterAll, describe, expect, test } from "bun:test";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { FsBackupArtifactStore } from "@bootstrap/adapters/fs-backup-artifact-store";
import { BlobWriter, TextReader, ZipWriter } from "@zip.js/zip.js";

const dir = mkdtempSync(join(tmpdir(), "ndb-backup-store-"));
const PASSWORD = "zip-password-1";

async function archive(files: Record<string, string>): Promise<string> {
  const blob = new BlobWriter("application/zip");
  const zip = new ZipWriter(blob);
  for (const [name, content] of Object.entries(files)) {
    await zip.add(name, new TextReader(content), { password: PASSWORD, encryptionStrength: 3 });
  }
  await zip.close();
  const path = join(dir, `${crypto.randomUUID()}.zip`);
  writeFileSync(path, Buffer.from(await (await blob.getData()).arrayBuffer()));
  return path;
}

describe("FsBackupArtifactStore.openZip", () => {
  const store = new FsBackupArtifactStore(dir);

  afterAll(() => {
    rmSync(dir, { recursive: true, force: true });
  });

  test("reads the text of every file in the archive", async () => {
    const files = await store.openZip(
      await archive({ "manifest.json": '{"format":1}', "rows.jsonl": '{"a":1}\n{"a":2}\n' }),
      PASSWORD
    );

    expect(await files.readText("manifest.json")).toBe('{"format":1}');
    const rows: unknown[] = [];
    for await (const row of files.readJsonl("rows.jsonl")) {
      rows.push(row);
    }
    expect(rows).toEqual([{ a: 1 }, { a: 2 }]);
  });

  test("rejects an archive with too many files", async () => {
    const many = Object.fromEntries(
      Array.from({ length: 65 }, (_, index) => [`file-${index}.json`, "{}"])
    );
    const path = await archive(many);

    const error = await store.openZip(path, PASSWORD).catch((caught: unknown) => caught);
    expect((error as Error).message).toBe("bootstrap.backup.import.invalid.archive-too-large");
  });
});
