import {
  lineHasDrCrMarker,
  makeTransaction,
  parseDatedAmountLine,
  type StatementParser,
} from "@statements/banks/parsers/common";

const TRAILING_REWARD_POINTS = /\s+\d{1,7}$/;
const DATED_LINE = /^\d{1,2}\/\d{1,2}\/\d{4}\b/;
const DR_CR_TOKEN = /\b(DR|CR|Dr|Cr)\b/g;

function joinIndusindWrappedLines(text: string): string {
  const lines = text.split("\n");
  const joined: string[] = [];
  for (let index = 0; index < lines.length; index += 1) {
    const line = lines[index] ?? "";
    const next = lines[index + 1] ?? "";
    if (
      DATED_LINE.test(line.trim()) &&
      !lineHasDrCrMarker(line) &&
      lineHasDrCrMarker(next) &&
      !DATED_LINE.test(next.trim())
    ) {
      joined.push(`${line.trim()} ${next.trim()}`);
      index += 1;
      continue;
    }
    joined.push(line);
  }
  return joined.join("\n");
}

/** Drop Total Outstanding (and similar) amounts that sit after the first DR/CR on a purchase line. */
function keepFirstDrCrAmount(line: string): string {
  const matches = [...line.matchAll(DR_CR_TOKEN)];
  if (matches.length <= 1) {
    return line;
  }
  const first = matches[0];
  if (!first || first.index == null) {
    return line;
  }
  return line.slice(0, first.index + first[0].length);
}

export const IndusindStatementParser: StatementParser = {
  parse(text, sourceFile) {
    const rows = [];
    for (const line of joinIndusindWrappedLines(text).split("\n")) {
      const stripped = line.trim();
      if (stripped.toUpperCase().startsWith("TOTAL")) {
        continue;
      }
      if (stripped.includes(" To ")) {
        continue;
      }
      if (!lineHasDrCrMarker(line)) {
        continue;
      }
      const parsed = parseDatedAmountLine(keepFirstDrCrAmount(line));
      if (!parsed) {
        continue;
      }
      const [txnDate, rawDescription, amount, direction] = parsed;
      const description = rawDescription.replace(TRAILING_REWARD_POINTS, "").trim();
      if (!description) {
        continue;
      }
      rows.push(makeTransaction(txnDate, description, amount, direction, sourceFile, null));
    }
    return rows;
  },
};
