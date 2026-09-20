import { createBankHandler } from "@statements/banks/handlers/base";
import { HdfcDefaultHandler } from "@statements/banks/institutions/hdfc/default/handler";
import {
  HDFC_DROP_SECTIONS,
  TATA_NEU_EXTRA_DROP,
  withHdfcYearEndSubject,
} from "@statements/banks/institutions/hdfc/shared/config";
import {
  detectAnnualStatement,
  parseAnnualPeriod,
} from "@statements/banks/institutions/hdfc/shared/period";

export const HdfcTataNeuInfinityHandler = createBankHandler({
  mailSubjects: () =>
    withHdfcYearEndSubject(["Your HDFC Bank - Tata Neu Infinity HDFC Bank Credit Card Statement"]),
  trimEnd: () => ["Bonus NeuCoins Summary"],
  dropSections: () => [...HDFC_DROP_SECTIONS, ...TATA_NEU_EXTRA_DROP],
  balanceGapTolerance: () => HdfcDefaultHandler.balanceGapTolerance(),
  yearDisplay: () => HdfcDefaultHandler.yearDisplay(),
  isAnnualStatement: detectAnnualStatement,
  getAnnualPeriod: parseAnnualPeriod,
  getStatementDate: (text: string) => HdfcDefaultHandler.getStatementDate(text),
  getStatementPeriod: (text: string) => HdfcDefaultHandler.getStatementPeriod(text),
  getOpeningBalance: (text: string) => HdfcDefaultHandler.getOpeningBalance(text),
  getClosingBalance: (text: string) => HdfcDefaultHandler.getClosingBalance(text),
});
