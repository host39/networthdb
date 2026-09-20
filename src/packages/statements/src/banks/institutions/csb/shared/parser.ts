import type { StatementParser } from "@statements/banks/parsers/common";
import { parseDdMonRsDrCrText } from "@statements/banks/parsers/common";

export const CsbStatementParser: StatementParser = {
  parse(text, sourceFile) {
    return parseDdMonRsDrCrText(text, sourceFile, "End of Transactions");
  },
};
