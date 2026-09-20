import {
  lineHasDrCrMarker,
  makeTransaction,
  parseDatedAmountLine,
  type StatementParser,
  type Transaction,
} from "@statements/banks/parsers/common";

const DATE_PREFIX = /^(\d{1,2}\/\d{1,2}\/\d{4})\b/;
const DESCRIPTION_LINE = /[A-Za-z]/;

function clearsPendingDescription(stripped: string): boolean {
  if (stripped.toLowerCase().includes("nil transaction")) {
    return true;
  }
  if (stripped.toUpperCase().startsWith("TOTAL")) {
    return true;
  }
  return stripped.includes(" To ");
}

function nonTxnLinePending(stripped: string): string | null {
  if (stripped && DESCRIPTION_LINE.test(stripped) && !DATE_PREFIX.test(stripped)) {
    return stripped;
  }
  return null;
}

function parseYesTxnLine(
  line: string,
  pendingDescription: string | null
): ReturnType<typeof parseDatedAmountLine> {
  const parsed = parseDatedAmountLine(line);
  if (parsed || !pendingDescription) {
    return parsed;
  }
  const stripped = line.trim();
  const date = DATE_PREFIX.exec(stripped)?.[1];
  if (!date) {
    return null;
  }
  const amountTail = stripped.slice(date.length).trim();
  return parseDatedAmountLine(`${date} ${pendingDescription} ${amountTail}`);
}

export const YesStatementParser: StatementParser = {
  parse(text, sourceFile) {
    const rows: Transaction[] = [];
    let pendingDescription: string | null = null;
    for (const line of text.split("\n")) {
      const stripped = line.trim();
      if (clearsPendingDescription(stripped)) {
        pendingDescription = null;
        continue;
      }
      if (!lineHasDrCrMarker(line)) {
        const nextPending = nonTxnLinePending(stripped);
        if (nextPending) {
          pendingDescription = nextPending;
        }
        continue;
      }
      const parsed = parseYesTxnLine(line, pendingDescription);
      pendingDescription = null;
      if (!parsed) {
        continue;
      }
      const [txnDate, description, amount, direction] = parsed;
      rows.push(makeTransaction(txnDate, description, amount, direction, sourceFile, null));
    }
    return rows;
  },
};
