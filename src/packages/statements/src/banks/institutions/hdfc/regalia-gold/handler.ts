import { createBankHandler } from "@statements/banks/handlers/base";
import { HdfcDefaultHandler } from "@statements/banks/institutions/hdfc/default/handler";
import {
  hdfcNamedVariantShared,
  withHdfcYearEndSubject,
} from "@statements/banks/institutions/hdfc/shared/config";

export const HdfcRegaliaGoldHandler = createBankHandler({
  mailSubjects: () =>
    withHdfcYearEndSubject(["Your HDFC Bank - HDFC Bank Regalia Gold Credit Card Statement"]),
  ...hdfcNamedVariantShared(HdfcDefaultHandler),
});
