import { createBankHandler } from "@statements/banks/handlers/base";
import { HdfcDefaultHandler } from "@statements/banks/institutions/hdfc/default/handler";
import {
  hdfcNamedVariantShared,
  withHdfcYearEndSubject,
} from "@statements/banks/institutions/hdfc/shared/config";

export const HdfcDinersHandler = createBankHandler({
  mailSubjects: () =>
    withHdfcYearEndSubject([
      "Your HDFC Bank - Diners Club International Credit Card Statement",
      "Your HDFC Bank - Diners Privilege Credit Card Statement",
    ]),
  ...hdfcNamedVariantShared(HdfcDefaultHandler),
});
