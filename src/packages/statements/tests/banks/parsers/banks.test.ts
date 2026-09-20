import { describe, expect, test } from "bun:test";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { getHandler } from "@statements/banks/handlers/index";
import { FederalEdgeParser, FederalSignetParser } from "@statements/banks/institutions/federal";
import { HdfcStatementParser } from "@statements/banks/institutions/hdfc";
import { IciciStatementParser } from "@statements/banks/institutions/icici";
import { getParser } from "@statements/banks/parsers/index";

const FIXTURES_ROOT = join(import.meta.dir, "..", "..", "fixtures");

function fixturePath(...parts: string[]): string {
  return join(FIXTURES_ROOT, ...parts);
}

function readFixture(...parts: string[]): string {
  return readFileSync(fixturePath(...parts), "utf8");
}

describe("bank parsers", () => {
  test("federal signet parses format1", () => {
    const text = readFixture("federal", "signet", "format1.txt");
    const rows = FederalSignetParser.parse(text, "2021-04.pdf");
    expect(rows).toHaveLength(2);
    expect(rows[0]?.debited).toBe("10.00");
    expect(rows[1]?.credited).toBe("10.00");
  });

  test("federal edge parses repayment credit", () => {
    const text = readFixture("federal", "edge", "format1.txt");
    const rows = FederalEdgeParser.parse(text, "2021-01.pdf");
    expect(rows).toHaveLength(4);
    const repayment = rows.find((row) => row.description.includes("Repayment"));
    expect(repayment?.credited).toBe("830.00");
  });

  test("federal edge parses multi-line pdf extract", () => {
    const text = readFixture("federal", "edge", "format2.txt");
    const rows = FederalEdgeParser.parse(text, "2024-06.pdf");
    expect(rows).toHaveLength(2);
    expect(rows[0]?.debited).toBe("1234.56");
    expect(rows[1]?.credited).toBe("500.00");
  });

  test("federal edge treats excess credit reversal as debit", () => {
    const text = readFixture("federal", "edge", "format3.txt");
    const rows = FederalEdgeParser.parse(text, "2026-01.pdf");
    expect(rows).toHaveLength(1);
    expect(rows[0]?.description).toBe("Excess Credit Reversal");
    expect(rows[0]?.debited).toBe("6908.88");
    expect(rows[0]?.credited).toBe("0.00");
  });

  test("icici parses amazon format1", () => {
    const text = readFixture("icici", "amazon", "format1.txt");
    const rows = IciciStatementParser.parse(text, "2021-10.pdf");
    expect(rows).toHaveLength(3);
    expect(rows[0]?.debited).toBe("275.50");
    expect(rows[1]?.credited).toBe("1380.00");
    expect(rows[1]?.refNo).toBe("88472910562");
  });

  test("icici parses annual csv", () => {
    const text = readFixture("icici", "csv", "annual-sample.csv");
    const rows = IciciStatementParser.parse(text, "yearly-sample.csv");
    expect(rows).toHaveLength(9);
  });

  test("hdfc tata neu pipe lines treat C as rupees and plus as credit", () => {
    const text = `${readFixture("hdfc", "tata-neu-infinity", "format1.txt")}
08/10/2021| 11:00 PAYMENT RECEIVED + C 50.00 l
`;
    const rows = HdfcStatementParser.parse(text, "2021-11.pdf");
    expect(rows.map((row) => row.description)).toEqual([
      "GOVT FACILITY CHARGE",
      "INSURANCE PREMIUM",
      "PAYMENT RECEIVED",
    ]);
    expect(rows[0]?.debited).toBe("10.00");
    expect(rows[1]?.debited).toBe("321.99");
    expect(rows[2]?.credited).toBe("50.00");
    expect(rows[2]?.debited).toBe("0.00");
  });

  test("hdfc diners club miles drops the dues line and reward points", () => {
    const text = readFixture("hdfc", "diners-privilege", "format2.txt");
    const rows = HdfcStatementParser.parse(text, "2024-01.pdf");
    expect(rows.map((row) => row.description)).toEqual([
      "AMAZON GIFT CARD MUMBAI",
      "IMPS PMT 778812345678 3847 (Ref# 00000000008822123456789)",
    ]);
    expect(rows[0]?.debited).toBe("1250.00");
    expect(rows[1]?.credited).toBe("1300.00");
  });

  test("hdfc regalia parses international rows with leading null and FX amounts", () => {
    const text = readFixture("hdfc", "regalia", "format2.txt");
    const rows = HdfcStatementParser.parse(text, "2023-03.pdf");
    expect(rows).toHaveLength(4);

    const framework = rows.find((row) => row.description.includes("FRAMEWORK"));
    expect(framework?.description).toBe("FRAMEWORK* R436995842 BURLINGAME");
    expect(framework?.debited).toBe("77603.45");
    expect(framework?.credited).toBe("0.00");

    const gog = rows.find((row) => row.description.includes("GOG.com"));
    expect(gog?.description).toBe("GOG.com Warsaw");
    expect(gog?.debited).toBe("204.56");
    expect(gog?.credited).toBe("0.00");

    expect(rows.every((row) => !/\bnull\b/i.test(row.description))).toBe(true);
    expect(rows.every((row) => !/\b(?:CAD|USD)\s+[\d,]+\.\d{2}\b/.test(row.description))).toBe(
      true
    );
  });

  test("hdfc regalia gold parses null-prefixed international Amazon FX rows", () => {
    const text = readFixture("hdfc", "regalia-gold", "format2.txt");
    const rows = HdfcStatementParser.parse(text, "2024-01.pdf");
    expect(rows).toHaveLength(3);

    const amznLarge = rows.find((row) => row.description.includes("TK5L92TK0"));
    expect(amznLarge?.description).toBe("AMZN Mktp US*TK5L92TK0 Amzn.com/bil");
    expect(amznLarge?.debited).toBe("20654.47");
    expect(amznLarge?.credited).toBe("0.00");

    const amznNull = rows.find((row) => row.description.includes("RT8HT2C10"));
    expect(amznNull?.description).toBe("AMZN MKTP US*RT8HT2C10 SEATTLE");
    expect(amznNull?.debited).toBe("909.64");
    expect(amznNull?.credited).toBe("0.00");

    expect(rows.every((row) => !/\bnull\b/i.test(row.description))).toBe(true);
    expect(rows.every((row) => !/\b(?:CAD|USD)\s+[\d,]+\.\d{2}\b/.test(row.description))).toBe(
      true
    );
  });

  test("hdfc diners privilege keeps Account Summary balances on older layouts", () => {
    const handler = getHandler("hdfc", "diners-privilege");
    const text = readFixture("hdfc", "diners-privilege", "format2.txt");
    expect(handler.getOpeningBalance(text)).toBe("0.00");
    expect(handler.getClosingBalance(text)).toBe("-2500.00");
  });

  test("hdfc diners privilege reads 2026 previous-dues equation balances", () => {
    const handler = getHandler("hdfc", "diners-privilege");
    const august = readFixture("hdfc", "diners-privilege", "format4.txt");
    expect(handler.getOpeningBalance(august)).toBe("-99.99");
    expect(handler.getClosingBalance(august)).toBe("5618.00");
    const september = readFixture("hdfc", "diners-privilege", "format5.txt");
    expect(handler.getOpeningBalance(september)).toBe("5618.28");
    expect(handler.getClosingBalance(september)).toBe("0.00");
  });

  test("hdfc diners privilege joins column-split BPPY payment description", () => {
    const text = readFixture("hdfc", "diners-privilege", "format5.txt");
    const rows = HdfcStatementParser.parse(text, "2026-09.pdf");
    expect(rows).toHaveLength(1);
    expect(rows[0]?.description).toBe(
      "BPPY CC PAYMENT DP000000000000000000 (Ref# 000000000000000000)"
    );
    expect(rows[0]?.credited).toBe("5618.00");
    expect(rows[0]?.debited).toBe("0.00");
  });

  test("hdfc diners privilege joins Ref# wrap BPPY payment description", () => {
    const text = `Domestic Transactions
DATE & TIME TRANSACTION DESCRIPTION REWARDS AMOUNT PI
22/08/2026| 12:57 BPPY CC PAYMENT DP000000000000000000 (Ref#
ST000000000000000000) + C 5,618.00 l
`;
    const rows = HdfcStatementParser.parse(text, "2026-09.pdf");
    expect(rows).toHaveLength(1);
    expect(rows[0]?.description).toBe(
      "BPPY CC PAYMENT DP000000000000000000 (Ref# ST000000000000000000)"
    );
    expect(rows[0]?.credited).toBe("5618.00");
  });

  test("hdfc tata neu infinity prefers total amount due over equation purchases", () => {
    const handler = getHandler("hdfc", "tata-neu-infinity");
    const november = readFixture("hdfc", "tata-neu-infinity", "format2.txt");
    expect(handler.getOpeningBalance(november)).toBe("0.00");
    expect(handler.getClosingBalance(november)).toBe("6479.00");
    const december = readFixture("hdfc", "tata-neu-infinity", "format3.txt");
    expect(handler.getOpeningBalance(december)).toBe("6479.19");
    expect(handler.getClosingBalance(december)).toBe("0.00");
  });

  test("hdfc year-end statement parses debit and same-day credits", () => {
    const text = readFixture("hdfc", "diners-privilege", "format3.txt");
    const rows = HdfcStatementParser.parse(text, "FY25-2026.pdf");
    expect(rows).toHaveLength(3);
    expect(rows[0]?.description).toBe("AMAZON SELLER SERVICES MUMBAI");
    expect(rows[0]?.debited).toBe("12345.67");
    expect(rows[1]?.credited).toBe("10000.00");
    expect(rows[2]?.credited).toBe("2345.67");
  });

  test("hdfc annual parser keeps a repeated same-direction charge", () => {
    const text = [
      "30-May-2024   SWIGGY            www.swiggy.i                                          158.00    DR",
      "30-May-2024   SWIGGY            www.swiggy.i                                          154.00    DR",
      "30-May-2024   SWIGGY            www.swiggy.i                                          158.00    DR",
      "30-May-2024   SWIGGY            www.swiggy.i                                          158.00    CR",
    ].join("\n");
    const rows = HdfcStatementParser.parse(text, "FY24-2025.pdf");
    expect(rows.filter((row) => row.debited === "158.00")).toHaveLength(2);
    expect(rows.filter((row) => row.credited === "158.00")).toHaveLength(1);
    expect(rows.filter((row) => row.debited === "154.00")).toHaveLength(1);
  });

  test("icici joins wrapped pdf lines and a spends prefix", () => {
    const text = [
      "37% 14/03/2026 13039049078 BBPS Payment received 0 5,058.50 CR",
      "14/03/2026 13048541798 AMAZON PAY IN E COMMERC BANGALORE",
      "161 3,236.00",
      "IN",
      "100% 21/04/2026 13279532700 AMAZON PAY IN GROCERY BANGALORE IN",
      "82 1,650.00",
      "04/04/2026 13172542606 UPI-646012976085-MANALI S HOPPING",
      "35 1,760.00",
      "MART IN",
    ].join("\n");
    const rows = IciciStatementParser.parse(text, "2026-05.pdf");
    expect(rows.map((row) => row.debited)).toEqual(["0.00", "3236.00", "1650.00", "1760.00"]);
    expect(rows[0]?.credited).toBe("5058.50");
    expect(rows[3]?.description).toContain("MANALI S HOPPING");
  });

  test("icici joins refund rows with negative reward points", () => {
    const text = [
      "18/06/2026 13628847862 AMAZON PAY IN E COMMERC BANGALORE",
      "110 2,204.00",
      "IN",
      "28/06/2026 13687495133 AMAZON PAY IN E COMMERC BANGALORE",
      "-109 2,199.00 CR",
      "IN",
      "09/10/2026 14327450409 AMAZON PAY IN E COMMERC BANGALORE",
      "167 3,354.00",
      "IN",
      "09/10/2026 14327457604 AMAZON PAY IN E COMMERC BANGALORE",
      "-167 3,354.00 CR",
      "IN",
    ].join("\n");
    const rows = IciciStatementParser.parse(text, "2026-10.pdf");
    expect(rows).toHaveLength(4);
    expect(rows.map((row) => `${row.debited}/${row.credited}`)).toEqual([
      "2204.00/0.00",
      "0.00/2199.00",
      "3354.00/0.00",
      "0.00/3354.00",
    ]);
    expect(rows.every((row) => !/-?\d+$/.test(row.description.trim()))).toBe(true);
  });

  test("indusind keeps a leading-dot gst amount and a wrapped purchase", () => {
    const parser = getParser("indusind", "auraedge");
    const gst = parser.parse(
      "28/02/2026 GST @ 18% 0 .36 DR\n16/06/2024 GST @ 18% 0.36 DR",
      "gst.pdf"
    );
    expect(gst.map((row) => row.debited)).toEqual(["0.36", "0.36"]);
    expect(gst[0]?.description).toBe("GST @ 18%");

    const purchases = parser.parse(
      [
        "31/01/2026 PAYU*SWIGGY LIMITED 356",
        "GROCERY 0 562.00 DR",
        "13/10/2026 RAZORPAY*THE WHOLE TRUTH 356 GROCERY 0 7,060.00 DR",
        "10/10/2026 PAYU*SWIGGY LIMITED 0 50.00 CR",
        "10/10/2026 PAYU*SWIGGY LIMITED 0 570.00 DR 7,570.00 DR",
      ].join("\n"),
      "epay.pdf"
    );
    expect(purchases.map((row) => `${row.debited}/${row.credited}`)).toEqual([
      "562.00/0.00",
      "7060.00/0.00",
      "0.00/50.00",
      "570.00/0.00",
    ]);
  });

  test("indusind closing balance uses total outstanding not the purchases total", () => {
    const handler = getHandler("indusind", "amex-epay");
    const text = [
      "Total Outstanding",
      "(including Loans)",
      "10/10/2026 PAYU*SWIGGY LIMITED 570.00 DR 7,570.00 DR",
      "Total 7,630.00",
    ].join("\n");
    expect(handler.getClosingBalance(text)).toBe("7570.00");
  });

  test("yes ace carries a description onto the next dated fee line", () => {
    const parser = getParser("yes", "ace");
    const text = [
      "UPI Fuel Surcharge -638325356535-011726 - Ref No: Service Stations ( with or",
      "17/01/2026 2.36 Dr",
      "17/01/2026 PAYMENT RECEIVED BBPS - Ref No: 09999999980117001011900 2,128.00 Cr",
    ].join("\n");
    const rows = parser.parse(text, "2026-02.pdf");
    expect(rows).toHaveLength(2);
    expect(rows[0]?.debited).toBe("2.36");
    expect(rows[0]?.description).toContain("UPI Fuel Surcharge");
    expect(rows[1]?.credited).toBe("2128.00");
  });

  test("onecard uses the trailing amount and the statement balances", () => {
    const parser = getParser("onecard", "default");
    const handler = getHandler("onecard", "default");
    const text = [
      "OneCard Statement (01 Aug 2022 - 31 Aug 2022)",
      "Opening Balance (as on 01 Aug 2022)",
      "-7,994.26",
      "Total Amount Due -4,064.58",
      "TRANSACTION HISTORY",
      "780.00",
      "30 Jul Chungs Chinese Corner Food & Dining POS Bangalore 9.04 452.00",
      "31 Jul Zomato Food & Dining ECOM 5.63 281.25",
    ].join("\n");
    expect(handler.getOpeningBalance(text)).toBe("-7994.26");
    expect(handler.getClosingBalance(text)).toBe("-4064.58");
    const rows = parser.parse(text, "2022-09.pdf");
    expect(rows.map((row) => row.debited)).toEqual(["452.00", "281.25"]);
    expect(rows[0]?.description).toContain("Chungs");
  });

  test("onecard July 2022 keeps rupee amounts and nets to the printed due", () => {
    const parser = getParser("onecard", "default");
    const handler = getHandler("onecard", "default");
    const text = readFixture("onecard", "default", "format3.txt");
    expect(handler.getOpeningBalance(text)).toBe("0.00");
    expect(handler.getClosingBalance(text)).toBe("-7994.26");

    const rows = parser.parse(text, "2022-08.pdf");
    expect(rows).toHaveLength(16);
    const zomato = rows.find((row) => row.description.includes("Zomato"));
    expect(zomato?.debited).toBe("232.50");
    const simplSplit = rows.find(
      (row) => row.description.includes("Simpl") && row.debited === "411.50"
    );
    expect(simplSplit).toBeTruthy();

    const credited = rows.reduce((sum, row) => sum + Number.parseFloat(row.credited), 0);
    const debited = rows.reduce((sum, row) => sum + Number.parseFloat(row.debited), 0);
    expect(credited.toFixed(2)).toBe("12680.35");
    expect(debited.toFixed(2)).toBe("4686.09");
    expect((0 + debited - credited).toFixed(2)).toBe("-7994.26");
  });

  test("onecard reads Feb 2023 closing and Oct 2024 opening from the summary", () => {
    const handler = getHandler("onecard", "default");
    const feb = readFixture("onecard", "default", "format4.txt");
    const oct = readFixture("onecard", "default", "format5.txt");
    expect(handler.getOpeningBalance(feb)).toBe("-7643.33");
    expect(handler.getClosingBalance(feb)).toBe("-4916.33");
    expect(handler.getOpeningBalance(oct)).toBe("-368.45");
    expect(handler.getClosingBalance(oct)).toBe("-368.45");
  });

  test("onecard never treats the as-on year as the opening balance", () => {
    const handler = getHandler("onecard", "default");
    const yearOnly = [
      "OneCard Statement (17 Jul 2022 - 31 Jul 2022)",
      "Opening Balance (as on 17 Jul 2022)",
      "Spends (in Jul)",
      "TRANSACTION HISTORY",
    ].join("\n");
    expect(handler.getOpeningBalance(yearOnly)).toBeNull();

    const yearThenAmount = [
      "OneCard Statement (01 Aug 2022 - 31 Aug 2022)",
      "Opening Balance (as on 01 Aug 2022)",
      "-7,994.26",
      "Spends (in Aug)",
      "TRANSACTION HISTORY",
    ].join("\n");
    expect(handler.getOpeningBalance(yearThenAmount)).toBe("-7994.26");
    expect(handler.getOpeningBalance(yearThenAmount)).not.toBe("2022.00");
  });

  test("onecard Jul closing matches Aug opening so adjacent months are continuous", () => {
    const handler = getHandler("onecard", "default");
    const jul = readFixture("onecard", "default", "format3.txt");
    const aug = readFixture("onecard", "default", "format6.txt");
    expect(handler.getClosingBalance(jul)).toBe("-7994.26");
    expect(handler.getOpeningBalance(aug)).toBe("-7994.26");
    expect(handler.getClosingBalance(aug)).toBe("-4064.58");
  });

  test("onecard two-column live layout reads balances and skips summary junk txns", () => {
    const handler = getHandler("onecard", "default");
    const parser = getParser("onecard", "default");
    const feb = readFixture("onecard", "default", "format7.txt");
    const oct = readFixture("onecard", "default", "format8.txt");
    const jul = readFixture("onecard", "default", "format9.txt");

    expect(handler.getOpeningBalance(feb)).toBe("-7643.33");
    expect(handler.getClosingBalance(feb)).toBe("-4916.33");
    expect(handler.getOpeningBalance(oct)).toBe("-368.45");
    expect(handler.getClosingBalance(oct)).toBe("-368.45");
    expect(handler.getOpeningBalance(jul)).toBe("0.00");
    expect(handler.getClosingBalance(jul)).toBe("-7994.26");

    const julRows = parser.parse(jul, "2022-08.pdf");
    expect(julRows.every((row) => !/^\d{4}$/.test(row.description))).toBe(true);
    expect(julRows.some((row) => row.debited === "12680.35")).toBe(false);
    expect(julRows.find((row) => row.description.includes("Zomato"))?.debited).toBe("232.50");
    expect(julRows).toHaveLength(16);

    const febRows = parser.parse(feb, "2023-03.pdf");
    expect(febRows).toHaveLength(3);
    expect(febRows.find((row) => row.description.includes("Tata Aig"))?.debited).toBe("1348.00");
  });

  test("idfc wow reads an untagged classic opening balance", () => {
    const handler = getHandler("idfc", "wow");
    const text = [
      "STATEMENT SUMMARY",
      "Opening Balance Purchases Other Debits Payments Other Credits Total Amount Due",
      "r0.00 r11,618.59 r833.31 r0.00 r0.00 r0.00 r10,785.28",
    ].join("\n");
    expect(handler.getOpeningBalance(text)).toBe("-11618.59");
  });

  test("pnb platinum parses format1", () => {
    const text = readFixture("pnb", "platinum", "format1.txt");
    const parser = getParser("pnb", "platinum");
    const rows = parser.parse(text, "2021-05.pdf");
    expect(rows.length).toBeGreaterThan(0);
  });

  test("bob easy parses format6 Nov 2025 statement", () => {
    const parser = getParser("bob", "easy");
    const text = readFixture("bob", "easy", "format6.txt");
    const rows = parser.parse(text, "2025-11.pdf");
    expect(rows).toHaveLength(3);
    const amazon = rows.filter((row) => row.description === "AMAZON");
    expect(amazon).toHaveLength(2);
    expect(amazon[0]?.credited).toBe("215.10");
    expect(amazon[1]?.credited).toBe("943.20");
    const bbps = rows.find((row) => row.description === "BBPS-PAYMENT");
    expect(bbps?.credited).toBe("2179.48");
  });

  test("bob easy parses format7 Dec 2025 statement", () => {
    const parser = getParser("bob", "easy");
    const text = readFixture("bob", "easy", "format7.txt");
    const rows = parser.parse(text, "2025-12.pdf");
    expect(rows).toHaveLength(1);
    expect(rows[0]?.description).toBe("SWIGGY");
    expect(rows[0]?.debited).toBe("794.00");
    expect(rows[0]?.refNo).toBe("R00976");
  });

  test("bob easy parses BBPS-PAYMENT lines", () => {
    const parser = getParser("bob", "easy");
    const text = readFixture("bob", "easy", "format5.txt");
    const rows = parser.parse(text, "2024-10.pdf");
    const bbps = rows.filter((row) => row.description === "BBPS-PAYMENT");
    expect(bbps).toHaveLength(2);
    expect(bbps[0]?.credited).toBe("1004.00");
    expect(bbps[1]?.credited).toBe("12231.00");
  });

  test("bob easy parses format fixtures", () => {
    const parser = getParser("bob", "easy");
    const cases: Array<{ file: string; minRows: number }> = [
      { file: "format1.txt", minRows: 3 },
      { file: "format2.txt", minRows: 2 },
      { file: "format3.txt", minRows: 2 },
      { file: "format4.txt", minRows: 5 },
      { file: "format5.txt", minRows: 2 },
      { file: "format6.txt", minRows: 3 },
      { file: "format7.txt", minRows: 1 },
    ];
    for (const { file, minRows } of cases) {
      const text = readFixture("bob", "easy", file);
      const rows = parser.parse(text, "statement.pdf");
      expect(rows.length).toBeGreaterThanOrEqual(minRows);
    }
  });

  const format1Smoke: Array<{ bank: string; variant?: string; minRows?: number }> = [
    { bank: "onecard", variant: "default", minRows: 1 },
    { bank: "yes", variant: "ace", minRows: 0 },
    { bank: "csb", variant: "edge", minRows: 1 },
    { bank: "hdfc", variant: "regalia", minRows: 1 },
    { bank: "hdfc", variant: "diners-privilege", minRows: 1 },
    { bank: "hdfc", variant: "swiggy", minRows: 1 },
    { bank: "icici", variant: "coral", minRows: 1 },
    { bank: "icici", variant: "platinum", minRows: 1 },
    { bank: "indusind", variant: "auraedge", minRows: 1 },
    { bank: "indusind", variant: "amex-epay", minRows: 1 },
  ];

  for (const { bank, variant, minRows = 1 } of format1Smoke) {
    test(`${bank}/${variant ?? "default"} parses format1`, () => {
      const parser = getParser(bank, variant);
      const parts = variant ? [bank, variant, "format1.txt"] : [bank, "default", "format1.txt"];
      const text = readFixture(...parts);
      const rows = parser.parse(text, "statement.pdf");
      expect(rows.length).toBeGreaterThanOrEqual(minRows);
    });
  }

  test("idfc wow parses classic and stacked pdf.js layouts", () => {
    const parser = getParser("idfc", "wow");
    const handler = getHandler("idfc", "wow");
    const cases: Array<{
      file: string;
      opening: string;
      closing: string;
      rows: number;
      description: string | null;
    }> = [
      {
        file: "format1.txt",
        opening: "-2145.01",
        closing: "-8824.11",
        rows: 8,
        description: "1984 Hosting",
      },
      {
        file: "format2.txt",
        opening: "-6254.74",
        closing: "-6254.74",
        rows: 0,
        description: null,
      },
      {
        file: "format3.txt",
        opening: "-4832.35",
        closing: "-4328.93",
        rows: 1,
        description: "YouTube",
      },
      {
        file: "format4.txt",
        opening: "0.00",
        closing: "-1.00",
        rows: 3,
        description: "LIBERAPAY",
      },
      {
        file: "format5.txt",
        opening: "-5345.13",
        closing: "-5345.13",
        rows: 0,
        description: null,
      },
    ];
    for (const item of cases) {
      const cleaned = handler.cleanText(readFixture("idfc", "wow", item.file));
      expect(handler.getOpeningBalance(cleaned)).toBe(item.opening);
      expect(handler.getClosingBalance(cleaned)).toBe(item.closing);
      const rows = parser.parse(cleaned, item.file);
      expect(rows).toHaveLength(item.rows);
      for (const row of rows) {
        expect(row.description).not.toContain("Credit Limit");
        expect(row.description).not.toContain("PAY NOW");
      }
      if (item.description) {
        expect(rows.some((row) => row.description.includes(item.description ?? ""))).toBe(true);
      }
    }
  });
});
