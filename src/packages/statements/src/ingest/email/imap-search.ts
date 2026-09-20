import { format } from "date-fns";

function escapeGmailTerm(value: string): string {
  return value.replaceAll("\\", "\\\\").replaceAll('"', '\\"');
}

/** Resent copies keep this subject but Gmail often omits has:attachment. */
const DUPLICATE_STATEMENT_SUBJECT = "Duplicate Statement from BOB Card";

function gmailSubjectTerm(subject: string): string {
  return `subject:"${escapeGmailTerm(subject)}"`;
}

function gmailBareTerm(value: string): string {
  if (/[\s"]/.test(value)) {
    return `"${escapeGmailTerm(value)}"`;
  }
  return escapeGmailTerm(value);
}

type GmailRawQueryOptions = {
  bodyContains?: string[];
  after?: Date | null;
  before?: Date | null;
};

export function buildGmailRawQuery(subjects: string[], options?: GmailRawQueryOptions): string {
  const attachmentSubjects = subjects.filter((subject) => subject !== DUPLICATE_STATEMENT_SUBJECT);
  const looseSubjects = subjects.filter((subject) => subject === DUPLICATE_STATEMENT_SUBJECT);
  const parts: string[] = [];
  if (attachmentSubjects.length > 0) {
    const subjectTerms = attachmentSubjects.map(gmailSubjectTerm).join(" OR ");
    parts.push(`has:attachment (${subjectTerms})`);
  }
  for (const subject of looseSubjects) {
    parts.push(gmailSubjectTerm(subject));
  }

  const bodyTerms = (options?.bodyContains ?? [])
    .map((term) => term.trim())
    .filter((term) => term.length > 0)
    .map(gmailBareTerm);
  const dateTerms: string[] = [];
  if (options?.after) {
    dateTerms.push(`after:${format(options.after, "yyyy/MM/dd")}`);
  }
  if (options?.before) {
    dateTerms.push(`before:${format(options.before, "yyyy/MM/dd")}`);
  }
  return [...bodyTerms, parts.join(" OR "), ...dateTerms]
    .filter((part) => part.length > 0)
    .join(" ");
}

function imapSinceClause(startDate: Date | null): string {
  return startDate ? format(startDate, "dd-MMM-yyyy") : "";
}

function imapBeforeClause(endDate: Date | null): string {
  return endDate ? format(endDate, "dd-MMM-yyyy") : "";
}

export type ImapSearchPlan = {
  charset: "UTF-8" | null;
  criteria: string[];
  gmailRaw?: string;
  since?: Date;
  before?: Date;
};

export function buildImapSearchCriteria(
  subjects: string[],
  startDate: Date | null,
  host: string,
  endDate: Date | null,
  bodyContains: string[] = []
): ImapSearchPlan {
  const bodyTerms = bodyContains.map((term) => term.trim()).filter((term) => term.length > 0);
  if (host.trimEnd().replace(/\.$/, "").endsWith("gmail.com")) {
    const gmailRaw = buildGmailRawQuery(subjects, {
      bodyContains: bodyTerms,
      after: startDate,
      before: endDate,
    });
    return {
      charset: null,
      criteria: ["X-GM-RAW", gmailRaw],
      gmailRaw,
    };
  }

  const criteria: string[] = [];
  if (startDate) {
    criteria.push("SINCE", imapSinceClause(startDate));
  }
  if (endDate) {
    criteria.push("BEFORE", imapBeforeClause(endDate));
  }
  for (const term of bodyTerms) {
    criteria.push("TEXT", term);
  }

  if (subjects.length === 1) {
    criteria.push("SUBJECT", subjects[0] ?? "");
  } else if (subjects.length > 1) {
    let orParts: string[] = [];
    for (const subject of [...subjects].reverse()) {
      if (orParts.length === 0) {
        orParts = ["SUBJECT", subject];
      } else {
        orParts = ["OR", "SUBJECT", subject, ...orParts];
      }
    }
    criteria.push(...orParts);
  }

  return { charset: "UTF-8", criteria };
}
