import { describe, expect, test } from "bun:test";
import { buildGmailRawQuery, buildImapSearchCriteria } from "@statements/ingest/email/imap-search";

describe("imap search criteria", () => {
  test("gmail raw query keeps the attachment and subject filters", () => {
    const query = buildGmailRawQuery(["Statement"]);
    expect(query).toContain("has:attachment");
    expect(query).toContain('subject:"Statement"');
    expect(query).not.toContain("after:");
    expect(query).not.toContain("before:");
  });

  test("gmail raw query searches resent duplicate statements without has:attachment", () => {
    const query = buildGmailRawQuery([
      "E-statement for your BOB EASY credit card ending in",
      "Duplicate Statement from BOB Card",
    ]);
    expect(query).toBe(
      'has:attachment (subject:"E-statement for your BOB EASY credit card ending in") OR subject:"Duplicate Statement from BOB Card"'
    );
  });

  test("gmail imap search puts the window inside the raw query", () => {
    const start = new Date(2022, 7, 21);
    const end = new Date(2023, 9, 21);
    const subjects = ["Your HDFC Bank - Regalia MasterCard Credit Card Statement"];
    const plan = buildImapSearchCriteria(subjects, start, "imap.gmail.com", end);
    const raw = plan.gmailRaw ?? "";
    expect(raw).toContain("has:attachment");
    expect(raw).toContain('subject:"Your HDFC Bank - Regalia MasterCard Credit Card Statement"');
    expect(raw).toContain("after:2022/08/21");
    expect(raw).toContain("before:2023/10/21");
    expect(plan.since).toBeUndefined();
    expect(plan.before).toBeUndefined();
  });

  test("signet gmail search requires the body term before download", () => {
    const start = new Date(2026, 2, 22);
    const plan = buildImapSearchCriteria(
      ["Credit Card Statement", "Federal Bank Credit Card Statement"],
      start,
      "imap.gmail.com",
      null,
      ["Signet"]
    );
    expect(plan.gmailRaw).toBe(
      'Signet has:attachment (subject:"Credit Card Statement" OR subject:"Federal Bank Credit Card Statement") after:2026/03/22'
    );
  });

  test("non gmail imap search keeps date filters and body text", () => {
    const start = new Date(2022, 7, 21);
    const end = new Date(2023, 9, 21);
    const plan = buildImapSearchCriteria(["Statement"], start, "imap.example.com", end, ["Signet"]);
    expect(plan.criteria).toContain("SINCE");
    expect(plan.criteria).toContain("21-Aug-2022");
    expect(plan.criteria).toContain("BEFORE");
    expect(plan.criteria).toContain("21-Oct-2023");
    expect(plan.criteria).toContain("TEXT");
    expect(plan.criteria).toContain("Signet");
  });
});
