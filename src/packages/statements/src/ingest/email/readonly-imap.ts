import { StageError } from "@statements/engine/errors";
import {
  type ImapSearchPlan,
  prepareSearchCriteria,
} from "@statements/ingest/email/readonly-imap-search";
import { ImapFlow } from "imapflow";

const IMAP_CONNECT_TIMEOUT_MS = 30_000;
const IMAP_READ_TIMEOUT_MS = 120_000;
export const IMAP_FETCH_MAX_ATTEMPTS = 3;

// Statement emails are small; anything larger is not worth holding in memory.
const MAX_MESSAGE_BYTES = 25 * 1024 * 1024;

function normalizeMailboxName(mailbox: string): string {
  const trimmed = mailbox.trim();
  if (!trimmed || trimmed.toUpperCase() === "INBOX") {
    return "INBOX";
  }
  return trimmed;
}

type ReadonlyImapConnectionConfig = {
  host: string;
  port: number;
  username: string;
  password: string;
  useSsl: boolean;
  folder: string;
};

function openClient(connection: ReadonlyImapConnectionConfig): ImapFlow {
  return new ImapFlow({
    host: connection.host,
    port: connection.port,
    secure: connection.useSsl,
    auth: { user: connection.username, pass: connection.password },
    logger: false,
    connectionTimeout: IMAP_CONNECT_TIMEOUT_MS,
    greetingTimeout: IMAP_CONNECT_TIMEOUT_MS,
    socketTimeout: IMAP_READ_TIMEOUT_MS,
  });
}

/**
 * Exposes read operations only, and opens every mailbox with `readOnly`, so nothing here can
 * change the user's mail.
 */
export class ReadOnlyImapClient {
  private readonly connection: ReadonlyImapConnectionConfig;
  private folder: string;
  private client: ImapFlow;

  private constructor(client: ImapFlow, connection: ReadonlyImapConnectionConfig) {
    this.client = client;
    this.connection = connection;
    this.folder = connection.folder;
  }

  static async connect(
    host: string,
    port: number,
    username: string,
    password: string,
    useSsl: boolean,
    folder: string
  ): Promise<ReadOnlyImapClient> {
    if (!useSsl) {
      throw new StageError("non-SSL IMAP is not supported");
    }

    const connection: ReadonlyImapConnectionConfig = {
      host,
      port,
      username,
      password,
      useSsl,
      folder: normalizeMailboxName(folder),
    };

    const client = openClient(connection);

    await client.connect();
    return new ReadOnlyImapClient(client, connection);
  }

  static isConnectionLost(error: unknown): boolean {
    const message = error instanceof Error ? error.message : String(error);
    return (
      message.includes("Connection Lost") ||
      message.includes("Connection not available") ||
      message.includes("ECONNRESET") ||
      message.includes("ETIMEDOUT") ||
      message.includes("EPIPE")
    );
  }

  async reconnect(): Promise<void> {
    try {
      this.client.close();
    } catch {
      // ignore close errors on dead connections
    }
    this.client = openClient(this.connection);
    await this.client.connect();
    await this.examine(this.folder);
  }

  async examine(mailbox: string): Promise<void> {
    const normalized = normalizeMailboxName(mailbox);
    this.folder = normalized;
    try {
      await this.client.mailboxOpen(normalized, { readOnly: true });
    } catch (error) {
      const message = error instanceof Error ? error.message : String(error);
      throw new StageError(`could not open IMAP folder "${normalized}": ${message}`);
    }
  }

  async search(plan: ImapSearchPlan): Promise<string[]> {
    try {
      if (plan.gmailRaw) {
        const uids = await this.client.search(
          {
            gmailraw: plan.gmailRaw,
            ...(plan.since ? { since: plan.since } : {}),
            ...(plan.before ? { before: plan.before } : {}),
          },
          { uid: true }
        );
        if (!uids) {
          return [];
        }
        return uids.map(String);
      }

      const query = prepareSearchCriteria(plan.criteria);
      const uids = await this.client.search(query, { uid: true });
      if (!uids) {
        return [];
      }
      return uids.map(String);
    } catch (error) {
      const message = error instanceof Error ? error.message : String(error);
      throw new StageError(`IMAP search failed: ${message}`);
    }
  }

  async uidFetchBodyPeek(uid: string): Promise<Buffer | null> {
    const head = await this.client.fetchOne(uid, { size: true, uid: true }, { uid: true });
    // `false` means the UID is gone. A missing message means the mailbox is not selected.
    if (head === false) {
      return null;
    }
    if (!head) {
      throw new StageError("Connection not available");
    }
    if ((head.size ?? 0) > MAX_MESSAGE_BYTES) {
      return null;
    }

    const message = await this.client.fetchOne(uid, { source: true, uid: true }, { uid: true });
    if (message === false) {
      return null;
    }
    if (!message) {
      throw new StageError("Connection not available");
    }
    if (!message.source) {
      return null;
    }
    return Buffer.from(message.source);
  }

  async noop(): Promise<void> {
    await this.client.noop();
  }

  async close(): Promise<void> {
    if (this.client.mailbox) {
      await this.client.mailboxClose();
    }
  }

  async logout(): Promise<void> {
    await this.client.logout();
  }
}
