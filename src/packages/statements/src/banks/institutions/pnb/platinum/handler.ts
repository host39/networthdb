import { createBankHandler } from "@statements/banks/handlers/base";
import { pnbHandlerConfig } from "@statements/banks/institutions/pnb/shared/config";

export const PnbPlatinumHandler = createBankHandler({
  ...pnbHandlerConfig,
  mailSubjects: () => [
    "Your PNB RUPAY PLATINUM Credit Card Statement for the month",
    "Your PNB Credit Card Statement for the month",
  ],
});
