import { describe, expect, test } from "bun:test";
import { mkdtempSync, readdirSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { Account } from "@core/domains/account/entities/account";
import { getMailSubjects } from "@statements/banks/handlers/index";
import { ParsedEmail } from "@statements/ingest/email/attachments";
import { buildImapSearchCriteria } from "@statements/ingest/email/imap-search";
import {
  effectiveMailMatchesAccount,
  effectiveMailRejectReason,
} from "@statements/ingest/email/matching";
import {
  exclusiveSearchEndDate,
  parseAccountDateStr,
  utcToday,
} from "@statements/period/account-dates";

const REGALIA_GOLD_ACCOUNT = Account.create({
  userId: "user-1",
  accountType: "credit_card",
  bank: "hdfc",
  variant: "regalia-gold",
  openingDate: "2023-11-20",
  closingDate: "2024-11-21",
  accountNumber: "acc-gold",
  passwords: [],
});

const REGALIA_ACCOUNT = Account.create({
  userId: "user-1",
  accountType: "credit_card",
  bank: "hdfc",
  variant: "regalia",
  openingDate: "2022-08-21",
  closingDate: "2023-10-20",
  accountNumber: "acc-1",
  passwords: [],
});

const DINERS_PRIVILEGE_ACCOUNT = Account.create({
  userId: "user-1",
  accountType: "credit_card",
  bank: "hdfc",
  variant: "diners-privilege",
  openingDate: "2023-12-21",
  accountNumber: "acc-diners",
  passwords: [],
});

const SIGNET_ACCOUNT = Account.create({
  userId: "user-1",
  accountType: "credit_card",
  bank: "federal",
  variant: "signet",
  openingDate: "2024-01-01",
  accountNumber: "acc-signet",
  passwords: [],
  statement: {
    textContains: ["468798XXXXXX3840"],
    textNotContains: [],
  },
});

const PNB_PLATINUM_ACCOUNT = Account.create({
  userId: "user-1",
  accountType: "credit_card",
  bank: "pnb",
  variant: "platinum",
  openingDate: "2023-03-17",
  accountNumber: "acc-pnb-platinum",
  passwords: [],
});

describe("email matching", () => {
  test("matches forwarded regalia statement by MIME date and subject", async () => {
    const raw = [
      "From: statements@hdfcbank.net",
      "To: user@example.com",
      "Subject: Your HDFC Bank - Regalia MasterCard Credit Card Statement",
      "Date: Sat, 16 Sep 2023 10:15:00 +0530",
      "MIME-Version: 1.0",
      'Content-Type: multipart/mixed; boundary="boundary"',
      "",
      "--boundary",
      'Content-Type: application/pdf; name="statement.pdf"',
      "Content-Disposition: attachment; filename=statement.pdf",
      "",
      "%PDF-1.4 sample",
      "--boundary--",
      "",
    ].join("\r\n");

    const parsed = await ParsedEmail.parse(Buffer.from(raw));
    expect(parsed).not.toBeNull();
    if (!parsed) {
      throw new Error("expected parsed email");
    }
    const start = parseAccountDateStr(REGALIA_ACCOUNT.openingDate);
    const closingDate = REGALIA_ACCOUNT.closingDate;
    const end = closingDate
      ? exclusiveSearchEndDate(parseAccountDateStr(closingDate) ?? utcToday())
      : null;

    expect(
      effectiveMailMatchesAccount(
        {
          subject: parsed.subject,
          from: parsed.from,
          received: parsed.received,
          body: parsed.body,
          attachmentNames: parsed.attachmentNames,
          startDate: start,
          endDate: end,
        },
        REGALIA_ACCOUNT
      )
    ).toBe(true);
  });

  test("keeps a closed-card statement whose Date is inside the open window", async () => {
    const raw = [
      "From: statements@hdfcbank.net",
      "To: user@example.com",
      "Subject: Your HDFC Bank - HDFC Bank Regalia Gold Credit Card Statement - November-2024",
      "Date: Thu, 21 Nov 2024 07:26:03 -0800",
      "Resent-Date: Sun, 23 Aug 2026 17:57:08 +0530",
      "MIME-Version: 1.0",
      'Content-Type: multipart/mixed; boundary="boundary"',
      "",
      "--boundary",
      'Content-Type: application/pdf; name="5522XXXXXXXXXX54_20-11-2024.PDF"',
      "Content-Disposition: attachment; filename=5522XXXXXXXXXX54_20-11-2024.PDF",
      "",
      "%PDF-1.4 sample",
      "--boundary--",
      "",
    ].join("\r\n");

    const parsed = await ParsedEmail.parse(Buffer.from(raw));
    expect(parsed).not.toBeNull();
    if (!parsed) {
      throw new Error("expected parsed email");
    }
    const start = parseAccountDateStr(REGALIA_GOLD_ACCOUNT.openingDate);
    const closingDate = REGALIA_GOLD_ACCOUNT.closingDate;
    const end = closingDate
      ? exclusiveSearchEndDate(parseAccountDateStr(closingDate) ?? utcToday())
      : null;

    expect(parsed.matchesAccount(REGALIA_GOLD_ACCOUNT, start, end)).toBe(true);
  });

  test("matches Diners Privilege subject with month suffix", async () => {
    const raw = [
      "From: HDFC Bank Cards <Emailstatements.cards@hdfcbank.bank.in>",
      "To: user@example.com",
      "Subject: Your HDFC Bank - Diners Privilege Credit Card Statement - September-2026",
      "Date: Mon, 21 Sep 2026 17:59:08 +0000",
      "MIME-Version: 1.0",
      'Content-Type: multipart/mixed; boundary="boundary"',
      "",
      "--boundary",
      'Content-Type: application/pdf; name="0036XXXXXXXXXX29_20-09-2026_882.pdf"',
      "Content-Disposition: attachment; filename=0036XXXXXXXXXX29_20-09-2026_882.pdf",
      "",
      "%PDF-1.4 sample",
      "--boundary--",
      "",
    ].join("\r\n");

    const parsed = await ParsedEmail.parse(Buffer.from(raw));
    expect(parsed).not.toBeNull();
    if (!parsed) {
      throw new Error("expected parsed email");
    }
    const start = parseAccountDateStr(DINERS_PRIVILEGE_ACCOUNT.openingDate);

    expect(parsed.matchesAccount(DINERS_PRIVILEGE_ACCOUNT, start, null)).toBe(true);
  });

  test("matches legacy Diners Club International subject", async () => {
    const raw = [
      "From: statements@hdfcbank.net",
      "To: user@example.com",
      "Subject: Your HDFC Bank - Diners Club International Credit Card Statement",
      "Date: Sat, 20 Jan 2024 10:15:00 +0530",
      "MIME-Version: 1.0",
      'Content-Type: multipart/mixed; boundary="boundary"',
      "",
      "--boundary",
      'Content-Type: application/pdf; name="statement.pdf"',
      "Content-Disposition: attachment; filename=statement.pdf",
      "",
      "%PDF-1.4 sample",
      "--boundary--",
      "",
    ].join("\r\n");

    const parsed = await ParsedEmail.parse(Buffer.from(raw));
    expect(parsed).not.toBeNull();
    if (!parsed) {
      throw new Error("expected parsed email");
    }
    const start = parseAccountDateStr(DINERS_PRIVILEGE_ACCOUNT.openingDate);

    expect(
      effectiveMailMatchesAccount(
        {
          subject: parsed.subject,
          from: parsed.from,
          received: parsed.received,
          body: parsed.body,
          attachmentNames: parsed.attachmentNames,
          startDate: start,
          endDate: null,
        },
        DINERS_PRIVILEGE_ACCOUNT
      )
    ).toBe(true);
  });

  test("matches the HDFC year-end subject for Diners Privilege, Swiggy, and Tata Neu", async () => {
    const raw = [
      "From: HDFC Bank Credit Cards <emailstatements.cards@hdfcbank.bank.in>",
      "To: user@example.com",
      "Subject: HDFC BANK Credit Card Year End Statement Summary",
      "Date: Tue, 14 Jul 2026 09:52:06 -0700",
      "MIME-Version: 1.0",
      'Content-Type: multipart/mixed; boundary="boundary"',
      "",
      "--boundary",
      "Content-Type: application/octet-stream; name=3610XXXXXXXX29_",
      "Content-Disposition: attachment; filename=3610XXXXXXXX29_",
      "Content-Transfer-Encoding: base64",
      "",
      Buffer.from("%PDF-1.4 year-end").toString("base64"),
      "--boundary--",
      "",
    ].join("\r\n");

    const parsed = await ParsedEmail.parse(Buffer.from(raw));
    expect(parsed).not.toBeNull();
    if (!parsed) {
      throw new Error("expected parsed email");
    }

    const start = parseAccountDateStr(DINERS_PRIVILEGE_ACCOUNT.openingDate);
    expect(parsed.matchesAccount(DINERS_PRIVILEGE_ACCOUNT, start, null)).toBe(true);

    const swiggy = Account.create({
      userId: "user-1",
      accountType: "credit_card",
      bank: "hdfc",
      variant: "swiggy",
      openingDate: "2024-04-21",
      accountNumber: "acc-swiggy",
      passwords: [],
    });
    expect(parsed.matchesAccount(swiggy, parseAccountDateStr(swiggy.openingDate), null)).toBe(true);

    const tataNeu = Account.create({
      userId: "user-1",
      accountType: "credit_card",
      bank: "hdfc",
      variant: "tata-neu-infinity",
      openingDate: "2025-10-01",
      accountNumber: "acc-tata",
      passwords: [],
    });
    expect(parsed.matchesAccount(tataNeu, parseAccountDateStr(tataNeu.openingDate), null)).toBe(
      true
    );

    const downloadDir = mkdtempSync(join(tmpdir(), "ndb-hdfc-year-end-"));
    try {
      expect(await parsed.saveAttachments(downloadDir, "", DINERS_PRIVILEGE_ACCOUNT)).toBe(1);
      const saved = readdirSync(downloadDir);
      expect(saved).toEqual(["2026-07-14.pdf"]);
    } finally {
      rmSync(downloadDir, { recursive: true, force: true });
    }
  });

  test("matches a resent Federal Signet statement by short subject and Signet body", async () => {
    const raw = [
      "From: Federal Bank <fedmail@federal.bank.in>",
      "To: user@example.com",
      "Subject: Credit Card Statement April 2026",
      "Date: Wed, 22 Apr 2026 11:27:36 -0000",
      "Resent-Date: Sun, 23 Aug 2026 17:49:59 +0530",
      "MIME-Version: 1.0",
      'Content-Type: multipart/mixed; boundary="boundary"',
      "",
      "--boundary",
      'Content-Type: text/html; charset="utf-8"',
      "",
      "<html><head><title>Signet</title></head><body>",
      "<p>We hope you enjoyed using your Signet Card last month.</p>",
      "</body></html>",
      "--boundary",
      'Content-Type: application/pdf; name="CreditCard_Statement_2026042200000000_21-04-2026.pdf"',
      'Content-Disposition: attachment; filename="CreditCard_Statement_2026042200000000_21-04-2026.pdf"',
      "",
      "%PDF-1.4 sample",
      "--boundary--",
      "",
    ].join("\r\n");

    const parsed = await ParsedEmail.parse(Buffer.from(raw));
    expect(parsed).not.toBeNull();
    if (!parsed) {
      throw new Error("expected parsed email");
    }

    const start = parseAccountDateStr(SIGNET_ACCOUNT.openingDate);
    expect(parsed.matchesAccount(SIGNET_ACCOUNT, start, null)).toBe(true);
    const search = buildImapSearchCriteria(
      getMailSubjects("federal", "signet"),
      start,
      "imap.gmail.com",
      null,
      ["Signet"]
    );
    expect(search.gmailRaw).toContain("Signet");
    expect(search.gmailRaw).toContain('subject:"Credit Card Statement"');
    expect(search.gmailRaw).toContain('subject:"Federal Bank Credit Card Statement"');
    expect(search.gmailRaw?.startsWith("Signet ")).toBe(true);
  });

  test("matches PNB RuPay Platinum first-month subject and shorter later subjects", async () => {
    const raw = [
      "From: pnbcreditcard@pnb.co.in",
      "To: user@example.com",
      "Subject: Your PNB RUPAY PLATINUM Credit Card Statement for the month of APR-2023",
      "Date: Mon, 24 Apr 2023 17:28:18 +0530",
      "MIME-Version: 1.0",
      'Content-Type: multipart/mixed; boundary="boundary"',
      "",
      "--boundary",
      'Content-Type: text/html; charset="us-ascii"',
      "",
      "<html><body><p>Please find attached your Monthly Statement for PNB Credit Card Account.</p></body></html>",
      "--boundary",
      'Content-Type: application/octet-stream; name="2308336102.pdf"',
      'Content-Disposition: attachment; filename="2308336102.pdf"',
      "",
      "%PDF-1.4 sample",
      "--boundary--",
      "",
    ].join("\r\n");

    const parsed = await ParsedEmail.parse(Buffer.from(raw));
    expect(parsed).not.toBeNull();
    if (!parsed) {
      throw new Error("expected parsed email");
    }

    const start = parseAccountDateStr(PNB_PLATINUM_ACCOUNT.openingDate);
    expect(parsed.matchesAccount(PNB_PLATINUM_ACCOUNT, start, null)).toBe(true);

    const subjects = getMailSubjects("pnb", "platinum");
    expect(subjects).toContain("Your PNB RUPAY PLATINUM Credit Card Statement for the month");
    expect(subjects).toContain("Your PNB Credit Card Statement for the month");

    const search = buildImapSearchCriteria(subjects, start, "imap.gmail.com", null);
    expect(search.gmailRaw).toContain(
      'subject:"Your PNB RUPAY PLATINUM Credit Card Statement for the month"'
    );
    expect(search.gmailRaw).toContain('subject:"Your PNB Credit Card Statement for the month"');

    expect(
      effectiveMailMatchesAccount(
        {
          subject: "Your PNB Credit Card Statement for the month of MAY-2023",
          from: "pnbcreditcard@pnb.co.in",
          received: new Date(2023, 4, 20),
          body: "Please find attached your Monthly Statement for PNB Credit Card Account.",
          attachmentNames: ["statement.pdf"],
          startDate: start,
          endDate: null,
        },
        PNB_PLATINUM_ACCOUNT
      )
    ).toBe(true);
  });

  test("rejects Credit Card Statement mail without Signet body for Federal Signet", async () => {
    const raw = [
      "From: statements@example.com",
      "To: user@example.com",
      "Subject: Credit Card Statement April 2026",
      "Date: Wed, 22 Apr 2026 11:27:36 -0000",
      "MIME-Version: 1.0",
      'Content-Type: multipart/mixed; boundary="boundary"',
      "",
      "--boundary",
      'Content-Type: text/html; charset="utf-8"',
      "",
      "<html><body><p>Generic credit card statement email.</p></body></html>",
      "--boundary",
      'Content-Type: application/pdf; name="statement.pdf"',
      'Content-Disposition: attachment; filename="statement.pdf"',
      "",
      "%PDF-1.4 sample",
      "--boundary--",
      "",
    ].join("\r\n");

    const parsed = await ParsedEmail.parse(Buffer.from(raw));
    expect(parsed).not.toBeNull();
    if (!parsed) {
      throw new Error("expected parsed email");
    }

    const start = parseAccountDateStr(SIGNET_ACCOUNT.openingDate);
    expect(parsed.rejectReason(SIGNET_ACCOUNT, start, null)).toBe("body");
    expect(
      effectiveMailRejectReason(
        {
          subject: parsed.subject,
          from: parsed.from,
          received: parsed.received,
          body: parsed.body,
          attachmentNames: parsed.attachmentNames,
          startDate: start,
          endDate: null,
        },
        SIGNET_ACCOUNT
      )
    ).toBe("body");
  });

  test("matches a resent BOB duplicate by arrival date and keeps its workbook", async () => {
    const raw = [
      "From: donotreply@bobfin.co.in",
      "To: user@example.com",
      "Subject: Duplicate Statement from BOB Card",
      "Date: Sun, 5 Jul 2026 10:00:00 +0530",
      "Resent-Date: Sat, 7 Nov 2026 19:10:38 +0530",
      "MIME-Version: 1.0",
      'Content-Type: multipart/mixed; boundary="boundary"',
      "",
      "--boundary",
      'Content-Type: application/pdf; name="statement.pdf"',
      "Content-Disposition: attachment; filename=statement.pdf",
      "",
      "%PDF-1.4 sample",
      "--boundary",
      "Content-Type: application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
      'Content-Disposition: attachment; filename="CC_STMT.XLSX"',
      "Content-Transfer-Encoding: base64",
      "",
      Buffer.from("workbook").toString("base64"),
      "--boundary--",
      "",
    ].join("\r\n");
    const parsed = await ParsedEmail.parse(Buffer.from(raw));
    expect(parsed).not.toBeNull();
    if (!parsed) {
      throw new Error("expected parsed email");
    }

    const sent = new Date("Sun, 5 Jul 2026 10:00:00 +0530");
    const arrived = new Date("Sat, 7 Nov 2026 19:10:38 +0530");
    const sentStem = [
      sent.getFullYear(),
      String(sent.getMonth() + 1).padStart(2, "0"),
      String(sent.getDate()).padStart(2, "0"),
    ].join("-");
    const account = Account.create({
      userId: "user-1",
      accountType: "credit_card",
      bank: "bob",
      variant: "default",
      openingDate: "2026-11-01",
      accountNumber: "fixture",
      passwords: [],
    });
    const start = parseAccountDateStr(account.openingDate);
    expect(parsed.received?.getFullYear()).toBe(arrived.getFullYear());
    expect(parsed.received?.getMonth()).toBe(arrived.getMonth());
    expect(parsed.received?.getDate()).toBe(arrived.getDate());
    expect(parsed.matchesAccount(account, start, null)).toBe(true);

    const downloadDir = mkdtempSync(join(tmpdir(), "ndb-bob-mail-"));
    try {
      expect(await parsed.saveAttachments(downloadDir, "", account)).toBe(2);
      const saved = readdirSync(downloadDir).sort();
      expect(saved).toEqual([`${sentStem}.pdf`, `${sentStem}.xlsx`]);
      expect(await parsed.saveAttachments(downloadDir, "", REGALIA_ACCOUNT)).toBe(1);
      expect(readdirSync(downloadDir).filter((name) => name.endsWith(".xlsx"))).toEqual([
        `${sentStem}.xlsx`,
      ]);
    } finally {
      rmSync(downloadDir, { recursive: true, force: true });
    }
  });
});
