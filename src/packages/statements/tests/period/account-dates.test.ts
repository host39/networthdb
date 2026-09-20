import { describe, expect, test } from "bun:test";
import {
  exclusiveSearchEndDate,
  imapSearchEndDate,
  parseAccountDateStr,
} from "@statements/period/account-dates";

describe("imap search end", () => {
  const closingEnd = exclusiveSearchEndDate(parseAccountDateStr("2024-11-21") ?? new Date(0));

  test("missing metadata does not stop the mailbox search at the closing date", () => {
    expect(imapSearchEndDate(closingEnd, false)).toBeNull();
  });

  test("stored metadata keeps the closing date as the mailbox search end", () => {
    expect(imapSearchEndDate(closingEnd, true)).toEqual(closingEnd);
  });
});
