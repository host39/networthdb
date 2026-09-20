import {
  appendFile,
  mkdir,
  readdir,
  readFile,
  rename,
  rm,
  stat,
  writeFile,
} from "node:fs/promises";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import type {
  BackupArtifactRead,
  BackupArtifactStore,
  BackupExportFiles,
  BackupImportFiles,
} from "@ndb/core";
import {
  BlobReader,
  BlobWriter,
  configure,
  type FileEntry,
  Uint8ArrayWriter,
  ZipReader,
  ZipWriter,
} from "@zip.js/zip.js";

configure({ useWebWorkers: false });

class FsExportWorkspace implements BackupExportFiles {
  constructor(private readonly dir: string) {}

  async writeJson(name: string, value: unknown): Promise<void> {
    await writeFile(join(this.dir, name), `${JSON.stringify(value, null, 2)}\n`, "utf8");
  }

  async writeText(name: string, content: string): Promise<void> {
    await writeFile(join(this.dir, name), content, "utf8");
  }

  async appendJsonl(name: string, value: unknown): Promise<void> {
    await appendFile(join(this.dir, name), `${JSON.stringify(value)}\n`, "utf8");
  }

  async dispose(): Promise<void> {
    await rm(this.dir, { recursive: true, force: true });
  }

  async finalizeTo(destPath: string, password: string): Promise<number> {
    try {
      const blobWriter = new BlobWriter("application/zip");
      const zipWriter = new ZipWriter(blobWriter);
      const names = await readdir(this.dir);

      for (const filename of names) {
        const contents = await readFile(join(this.dir, filename));
        const copy = new Uint8Array(contents.byteLength);
        copy.set(contents);
        await zipWriter.add(filename, new BlobReader(new Blob([copy])), {
          password,
          encryptionStrength: 3,
        });
      }

      await zipWriter.close();
      const blob = await blobWriter.getData();
      const bytes = new Uint8Array(await blob.arrayBuffer());
      await mkdir(dirname(destPath), { recursive: true });
      await writeFile(destPath, bytes);
      return bytes.byteLength;
    } finally {
      await this.dispose();
    }
  }
}

// A backup is a dozen JSON files. These bounds stop a crafted archive from exhausting memory.
const MAX_IMPORT_FILES = 64;
const MAX_IMPORT_BYTES = 1024 * 1024 * 1024;

// Counts bytes as they inflate, because the sizes in a zip header are written by whoever made
// the archive. Past the budget it discards instead of throwing: an error raised inside a zip.js
// writer leaves the library's decompressor stuck.
class BudgetWriter extends Uint8ArrayWriter {
  constructor(private readonly budget: { left: number }) {
    super();
  }

  override async writeUint8Array(chunk: Uint8Array): Promise<void> {
    this.budget.left -= chunk.length;
    if (this.budget.left >= 0) {
      await super.writeUint8Array(chunk);
    }
  }
}

class FsImportFiles implements BackupImportFiles {
  constructor(private readonly entries: Map<string, string>) {}

  async readText(name: string): Promise<string | undefined> {
    return this.entries.get(name);
  }

  async *readJsonl(name: string): AsyncIterable<unknown> {
    const raw = this.entries.get(name);
    if (raw === undefined) {
      return;
    }
    for (const line of raw.split("\n")) {
      const trimmed = line.trim();
      if (!trimmed) {
        continue;
      }
      yield JSON.parse(trimmed) as unknown;
    }
  }
}

export class FsBackupArtifactStore implements BackupArtifactStore {
  constructor(private readonly filestorePath: string) {}

  artifactPath(userId: string, jobId: string): string {
    return join(this.filestorePath, userId, "backups", `${jobId}.zip`);
  }

  private stagingPath(userId: string, jobId: string): string {
    return `${this.artifactPath(userId, jobId)}.partial`;
  }

  async createExportWorkspace(): Promise<BackupExportFiles> {
    const dir = join(tmpdir(), `ndb-backup-export-${crypto.randomUUID()}`);
    await mkdir(dir, { recursive: true });
    return new FsExportWorkspace(dir);
  }

  async openZip(path: string, password: string): Promise<BackupImportFiles> {
    const fileBytes = await readFile(path);
    const copy = new Uint8Array(fileBytes.byteLength);
    copy.set(fileBytes);
    const zipReader = new ZipReader(new BlobReader(new Blob([copy])), {
      password,
    });

    try {
      const entries = await zipReader.getEntries();
      const files = new Map<string, string>();

      const members = entries.filter((entry) => !entry.directory);
      if (members.length > MAX_IMPORT_FILES) {
        throw new Error("bootstrap.backup.import.invalid.archive-too-large");
      }

      const budget = { left: MAX_IMPORT_BYTES };
      const decoder = new TextDecoder();
      for (const entry of members) {
        const bytes = await (entry as FileEntry).getData(new BudgetWriter(budget));
        if (budget.left < 0) {
          throw new Error("bootstrap.backup.import.invalid.archive-too-large");
        }
        files.set(entry.filename, decoder.decode(bytes));
      }

      return new FsImportFiles(files);
    } finally {
      await zipReader.close();
    }
  }

  async saveStagingPath(userId: string, jobId: string): Promise<string> {
    await mkdir(join(this.filestorePath, userId, "backups"), { recursive: true });
    return this.stagingPath(userId, jobId);
  }

  async promoteStaging(userId: string, jobId: string): Promise<number> {
    const staging = this.stagingPath(userId, jobId);
    const dest = this.artifactPath(userId, jobId);
    await rename(staging, dest);
    const info = await stat(dest);
    return info.size;
  }

  async readArtifact(userId: string, jobId: string): Promise<BackupArtifactRead> {
    return { path: this.artifactPath(userId, jobId) };
  }

  async deleteArtifact(userId: string, jobId: string): Promise<void> {
    await rm(this.artifactPath(userId, jobId), { force: true });
    await rm(this.stagingPath(userId, jobId), { force: true });
  }
}
