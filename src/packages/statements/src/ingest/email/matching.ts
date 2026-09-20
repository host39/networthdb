import type { Account } from "@ndb/core";
import { getMailBodyContains, getMailSubjects } from "@statements/banks/handlers/index";
import {
  bodyMatches,
  fromMatches,
  messageInDateRange,
  subjectMatches,
} from "@statements/ingest/email/message";

type EffectiveMailConfig = {
  subjects: string[];
  bodyContains: string[];
  from: string[];
};

export type MailMatchInput = {
  subject: string;
  from: string;
  received: Date | null;
  statementDate?: Date | null;
  body: string;
  attachmentNames: string[];
  startDate: Date | null;
  endDate: Date | null;
};

export function effectiveMailForAccount(account: Account): EffectiveMailConfig {
  const defaultSubjects = getMailSubjects(account.bank, account.variant);
  const defaultBodyContains = getMailBodyContains(account.bank, account.variant);
  const overlay = account.mail;
  if (!overlay) {
    return { subjects: defaultSubjects, bodyContains: defaultBodyContains, from: [] };
  }

  return {
    subjects: overlay.subjects.length > 0 ? overlay.subjects : defaultSubjects,
    bodyContains: overlay.bodyContains.length > 0 ? overlay.bodyContains : defaultBodyContains,
    from: overlay.fromAddresses,
  };
}

export type MailMatchRejectReason = "subject" | "from" | "date" | "no_attachments" | "body";

export function effectiveMailRejectReason(
  input: MailMatchInput,
  account: Account
): MailMatchRejectReason | null {
  const mail = effectiveMailForAccount(account);
  if (!subjectMatches(input.subject, mail.subjects)) {
    return "subject";
  }
  if (!fromMatches(input.from, mail.from)) {
    return "from";
  }
  if (!messageInDateRange(input.received, input.startDate, input.endDate, input.statementDate)) {
    return "date";
  }
  if (input.attachmentNames.length === 0) {
    return "no_attachments";
  }
  if (!bodyMatches(input.body, input.attachmentNames, mail.bodyContains)) {
    return "body";
  }
  return null;
}

export function effectiveMailMatchesAccount(input: MailMatchInput, account: Account): boolean {
  return effectiveMailRejectReason(input, account) === null;
}
