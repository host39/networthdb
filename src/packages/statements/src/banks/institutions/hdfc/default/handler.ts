import { createBankHandler } from "@statements/banks/handlers/base";
import {
  dateAfterLabel,
  firstNotNone,
  labelSingleDateEnd,
  summaryTableColumn,
  summaryTableRow,
} from "@statements/banks/helpers/index";
import {
  HDFC_DROP_SECTIONS,
  withHdfcYearEndSubject,
} from "@statements/banks/institutions/hdfc/shared/config";
import {
  accountSummaryOpening,
  accountSummaryTotalDues,
  paymentDueTotalDues,
  previousStatementDuesClosing,
  previousStatementDuesOpening,
} from "@statements/banks/institutions/hdfc/shared/layouts";
import {
  detectAnnualStatement,
  parseAnnualPeriod,
  resolveHdfcStatementPeriod,
} from "@statements/banks/institutions/hdfc/shared/period";
import { contextRangeStatementDate } from "@statements/banks/shared/mixins";

export const HdfcDefaultHandler = createBankHandler({
  mailSubjects: () => withHdfcYearEndSubject(["HDFC Bank Credit Card Statement"]),
  trimEnd: () => ["Reward Points Summary"],
  dropSections: () => HDFC_DROP_SECTIONS,
  balanceGapTolerance: () => 1,
  yearDisplay: () => "fiscal_year",
  isAnnualStatement: detectAnnualStatement,
  getAnnualPeriod: parseAnnualPeriod,
  getStatementDate(text) {
    if (detectAnnualStatement(text)) {
      const annual = parseAnnualPeriod(text);
      if (annual) {
        return annual[1];
      }
    }
    return firstNotNone([
      labelSingleDateEnd(text, "Statement Date"),
      dateAfterLabel(text, "Statement Date"),
      dateAfterLabel(text, "Address"),
      contextRangeStatementDate(text, "Billing Period", " - "),
    ]);
  },
  getStatementPeriod(text) {
    return resolveHdfcStatementPeriod(this, text);
  },
  getOpeningBalance(text) {
    if (detectAnnualStatement(text)) {
      return null;
    }
    return firstNotNone([
      accountSummaryOpening(text),
      summaryTableColumn(text, "Account Summary", "Opening Balance", 2000),
      summaryTableRow(text, "Account Summary", 1, "opening"),
      previousStatementDuesOpening(text),
    ]);
  },
  getClosingBalance(text) {
    if (detectAnnualStatement(text)) {
      return null;
    }
    return firstNotNone([
      accountSummaryTotalDues(text),
      paymentDueTotalDues(text),
      summaryTableColumn(text, "Account Summary", "Total Dues", 2000),
      summaryTableRow(text, "Account Summary", 1, "closing"),
      previousStatementDuesClosing(text),
    ]);
  },
});
