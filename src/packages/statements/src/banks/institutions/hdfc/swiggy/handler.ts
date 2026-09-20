import { createBankHandler } from "@statements/banks/handlers/base";
import { HdfcDefaultHandler } from "@statements/banks/institutions/hdfc/default/handler";
import { withHdfcYearEndSubject } from "@statements/banks/institutions/hdfc/shared/config";
import {
  swiggyClosingBalance,
  swiggyOpeningBalance,
} from "@statements/banks/institutions/hdfc/shared/layouts";
import {
  detectAnnualStatement,
  parseAnnualPeriod,
  resolveHdfcStatementPeriod,
} from "@statements/banks/institutions/hdfc/shared/period";

export const HdfcSwiggyHandler = createBankHandler({
  mailSubjects: () => withHdfcYearEndSubject(["Swiggy HDFC Bank Credit Card Statement"]),
  trimEnd: () => HdfcDefaultHandler.trimEnd(),
  dropSections: () => HdfcDefaultHandler.dropSections(),
  balanceGapTolerance: () => HdfcDefaultHandler.balanceGapTolerance(),
  yearDisplay: () => HdfcDefaultHandler.yearDisplay(),
  isAnnualStatement: detectAnnualStatement,
  getAnnualPeriod: parseAnnualPeriod,
  getStatementDate: (text) => HdfcDefaultHandler.getStatementDate(text),
  getStatementPeriod: (text) => resolveHdfcStatementPeriod(HdfcDefaultHandler, text),
  getOpeningBalance(text) {
    if (detectAnnualStatement(text)) {
      return null;
    }
    return swiggyOpeningBalance(text);
  },
  getClosingBalance(text) {
    if (detectAnnualStatement(text)) {
      return null;
    }
    return swiggyClosingBalance(text);
  },
});
