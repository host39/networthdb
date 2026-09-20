import type { Account, EmailSource } from "@ndb/core";
import { openVaultStore, type StatementsEngineConfig } from "@statements/config/runtime";
import { raiseIfCancelled, StageError } from "@statements/engine/errors";
import { ParsedEmail } from "@statements/ingest/email/attachments";
import { buildImapSearchCriteria } from "@statements/ingest/email/imap-search";
import { withImapSessionLock } from "@statements/ingest/email/lock";
import { effectiveMailForAccount } from "@statements/ingest/email/matching";
import { sanitizeFilename } from "@statements/ingest/email/message";
import {
  IMAP_FETCH_MAX_ATTEMPTS,
  ReadOnlyImapClient,
} from "@statements/ingest/email/readonly-imap";
import {
  imapSearchEndDate,
  resolveAccountSearchDates,
  utcToday,
} from "@statements/period/account-dates";
import type { ExtractAccountResult } from "@statements/pipeline/stages/extract/types";
import {
  readLastFetchDate,
  writeLastFetchDate,
} from "@statements/pipeline/stages/metadata/last-fetch";
import { readStoredMetadata } from "@statements/storage/read/metadata";
import { accountWorkspace, ensureDir } from "@statements/storage/vault/workspace";

const IMAP_SEARCH_TIMEOUT_MS = 120_000;
const IMAP_FETCH_TIMEOUT_MS = 120_000;

function isStageTimeout(error: unknown): boolean {
  return error instanceof StageError && error.message.includes("timed out");
}

async function uidFetchWithRetry(
  client: ReadOnlyImapClient,
  uid: string,
  trace?: (event: string, fields: Record<string, unknown>) => void
): Promise<{ raw: Buffer | null; skipped: boolean }> {
  let attempts = 0;
  while (attempts < IMAP_FETCH_MAX_ATTEMPTS) {
    attempts += 1;
    try {
      const raw = await withTimeout(
        client.uidFetchBodyPeek(uid),
        IMAP_FETCH_TIMEOUT_MS,
        "IMAP fetch"
      );
      return { raw, skipped: false };
    } catch (error) {
      const retryable = ReadOnlyImapClient.isConnectionLost(error) || isStageTimeout(error);
      if (retryable && attempts < IMAP_FETCH_MAX_ATTEMPTS) {
        trace?.("imap fetch retry", { uid, attempt: attempts });
        await client.reconnect();
        continue;
      }
      if (isStageTimeout(error)) {
        trace?.("imap fetch skipped", { uid });
        return { raw: null, skipped: true };
      }
      throw error;
    }
  }
  return { raw: null, skipped: true };
}

function withTimeout<T>(promise: Promise<T>, ms: number, label: string): Promise<T> {
  return new Promise((resolve, reject) => {
    const timer = setTimeout(() => {
      reject(new StageError(`${label} timed out after ${ms}ms`));
    }, ms);
    promise.then(
      (value) => {
        clearTimeout(timer);
        resolve(value);
      },
      (error: unknown) => {
        clearTimeout(timer);
        reject(error);
      }
    );
  });
}

async function imapSearchWithRetry(
  client: ReadOnlyImapClient,
  searchPlan: ReturnType<typeof buildImapSearchCriteria>
): Promise<string[]> {
  let attempts = 0;
  while (attempts < IMAP_FETCH_MAX_ATTEMPTS) {
    attempts += 1;
    try {
      return await withTimeout(client.search(searchPlan), IMAP_SEARCH_TIMEOUT_MS, "IMAP search");
    } catch (error) {
      if (ReadOnlyImapClient.isConnectionLost(error) && attempts < IMAP_FETCH_MAX_ATTEMPTS) {
        await client.reconnect();
        continue;
      }
      throw error;
    }
  }
  return [];
}

type ImapUidResult = {
  matched: boolean;
  attachments: number;
  parseFailed: boolean;
  skipped: boolean;
  rejectReason: string | null;
};

type ImapUidCounters = {
  messagesMatched: number;
  attachmentsSaved: number;
  postFilterRejected: number;
  parseFailed: number;
  fetchSkipped: number;
  rejectReasonCounts: Record<string, number>;
};

function applyImapUidResult(counters: ImapUidCounters, result: ImapUidResult): void {
  if (result.skipped) {
    counters.fetchSkipped += 1;
  }
  if (result.parseFailed) {
    counters.parseFailed += 1;
  }
  if (result.rejectReason) {
    counters.postFilterRejected += 1;
    counters.rejectReasonCounts[result.rejectReason] =
      (counters.rejectReasonCounts[result.rejectReason] ?? 0) + 1;
  }
  if (result.matched) {
    counters.messagesMatched += 1;
    counters.attachmentsSaved += result.attachments;
  }
}

async function processImapUid(
  client: ReadOnlyImapClient,
  uid: string,
  account: Account,
  downloadDir: string,
  folderLabel: string,
  effectiveStart: Date | null,
  searchEnd: Date | null,
  trace?: (event: string, fields: Record<string, unknown>) => void
): Promise<ImapUidResult> {
  const fetched = await uidFetchWithRetry(client, uid, trace);
  if (!fetched.raw) {
    return {
      matched: false,
      attachments: 0,
      parseFailed: false,
      skipped: fetched.skipped,
      rejectReason: null,
    };
  }
  const parsed = await ParsedEmail.parse(fetched.raw);
  if (!parsed) {
    return {
      matched: false,
      attachments: 0,
      parseFailed: true,
      skipped: fetched.skipped,
      rejectReason: null,
    };
  }
  const rejectReason = parsed.rejectReason(account, effectiveStart, searchEnd);
  if (rejectReason) {
    return {
      matched: false,
      attachments: 0,
      parseFailed: false,
      skipped: fetched.skipped,
      rejectReason,
    };
  }
  const attachments = await parsed.saveAttachments(downloadDir, folderLabel, account);
  return {
    matched: true,
    attachments,
    parseFailed: false,
    skipped: fetched.skipped,
    rejectReason: null,
  };
}

async function extractAccount(
  client: ReadOnlyImapClient,
  config: StatementsEngineConfig,
  account: Account,
  source: EmailSource,
  folderLabel: string,
  dataKey: Buffer | null,
  shouldCancel?: () => boolean,
  trace?: (event: string, fields: Record<string, unknown>) => void
): Promise<ExtractAccountResult> {
  raiseIfCancelled(shouldCancel);

  const downloadDir = accountWorkspace(account.userId, account.accountType, account.id);
  ensureDir(downloadDir);

  const lastFetch = await readLastFetchDate(config, account.userId, dataKey, account);
  const { start: effectiveStart, end: searchEnd } = resolveAccountSearchDates(
    account.openingDate,
    account.closingDate,
    lastFetch
  );
  const metadataPresent =
    readStoredMetadata(openVaultStore(config, account.userId, dataKey), account) !== null;
  const queryEnd = imapSearchEndDate(searchEnd, metadataPresent);

  const mail = effectiveMailForAccount(account);
  const searchPlan = buildImapSearchCriteria(
    mail.subjects,
    effectiveStart,
    source.host,
    queryEnd,
    mail.bodyContains
  );

  trace?.("imap search filters", {
    accountId: account.id,
    host: source.host,
    folder: source.folder || "INBOX",
    subjects: mail.subjects,
    searchCriteria: searchPlan.criteria,
  });

  const uids = await imapSearchWithRetry(client, searchPlan);
  await client.noop();

  const counters: ImapUidCounters = {
    messagesMatched: 0,
    attachmentsSaved: 0,
    postFilterRejected: 0,
    parseFailed: 0,
    fetchSkipped: 0,
    rejectReasonCounts: {},
  };

  for (const [index, uid] of uids.entries()) {
    raiseIfCancelled(shouldCancel);
    if (index === 0 || (index + 1) % 25 === 0) {
      trace?.("imap fetch progress", {
        accountId: account.id,
        fetched: index + 1,
        searchUidCount: uids.length,
        messagesMatched: counters.messagesMatched,
        attachmentsSaved: counters.attachmentsSaved,
      });
    }
    applyImapUidResult(
      counters,
      await processImapUid(
        client,
        uid,
        account,
        downloadDir,
        folderLabel,
        effectiveStart,
        searchEnd,
        trace
      )
    );
    if ((index + 1) % 10 === 0) {
      await client.noop();
    }
  }

  trace?.("imap search results", {
    accountId: account.id,
    searchUidCount: uids.length,
    messagesMatched: counters.messagesMatched,
    postFilterRejected: counters.postFilterRejected,
    postFilterRejectReasons: counters.rejectReasonCounts,
    parseFailed: counters.parseFailed,
    attachmentsSaved: counters.attachmentsSaved,
    fetchSkipped: counters.fetchSkipped,
  });

  if (
    counters.fetchSkipped === 0 &&
    (counters.messagesMatched > 0 || counters.attachmentsSaved > 0)
  ) {
    writeLastFetchDate(config, account.userId, dataKey, account, utcToday());
  }

  return {
    bank: account.bank,
    downloadDir,
    messagesMatched: counters.messagesMatched,
    attachmentsSaved: counters.attachmentsSaved,
  };
}

export async function runImapExtract(input: {
  config: StatementsEngineConfig;
  accounts: Account[];
  source: EmailSource;
  dataKey?: Buffer | null;
  shouldCancel?: () => boolean;
  trace?: (event: string, fields: Record<string, unknown>) => void;
}): Promise<ExtractAccountResult[]> {
  const { config, accounts, source, shouldCancel, trace } = input;
  if (!source.host?.trim()) {
    throw new StageError("email source missing host");
  }
  if (!source.username?.trim()) {
    throw new StageError("email source missing username");
  }

  const folder = source.folder?.trim() || "INBOX";
  const folderLabel = sanitizeFilename(folder);

  return withImapSessionLock(source.host, source.username, async () => {
    const client = await ReadOnlyImapClient.connect(
      source.host,
      source.port ?? 993,
      source.username,
      source.password ?? "",
      source.useSsl,
      folder
    );

    try {
      await client.examine(folder);
      const results: ExtractAccountResult[] = [];

      for (const account of accounts) {
        raiseIfCancelled(shouldCancel);
        results.push(
          await extractAccount(
            client,
            config,
            account,
            source,
            folderLabel,
            input.dataKey ?? null,
            shouldCancel,
            trace
          )
        );
      }

      await client.close();
      return results;
    } finally {
      // Always release the connection: mail providers cap how many one login may hold open.
      await client.logout().catch(() => undefined);
    }
  });
}
