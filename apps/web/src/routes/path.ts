const path = {
  home: "/",
  accounts: "/accounts",
  closedAccounts: "/accounts/closed",
  account: "/accounts/:accountId",
  statements: "/accounts/:accountId/statements",
  accountDetails: "/accounts/:accountId/details",
  transactions: "/transactions",
  cards: "/cards",
  rules: "/rules",
  taxonomy: "/categories",
  jobs: "/jobs",
  settings: "/settings",
  settingsSection: "/settings/:section",
  enroll: "/enroll",
  recovery: "/recover-password",
  notFound: "*",
};

export default path;

export const accountPath = (id: string) => `/accounts/${id}`;
export const statementsPath = (id: string) => `/accounts/${id}/statements`;
export const accountDetailsPath = (id: string) => `/accounts/${id}/details`;
export const settingsPath = (section: string) => `/settings/${section}`;
