import type { AccountListItem } from "@networthdb/contracts";
import { useQuery } from "@tanstack/react-query";
import { accountsQuery } from "@web/api/queries";
import { Empty, Loaded, Page } from "@web/components/Ui/Page";
import path, { accountDetailsPath, accountPath, statementsPath } from "@web/routes/path";
import { accountName, bankName, hasStatements, typeName } from "@web/utils/accounts";
import type { ReactNode } from "react";
import { Link, useParams } from "react-router-dom";

const back = { to: path.accounts, label: "Accounts" };

type Tab = "ledger" | "statements" | "details";

/** The heading and tabs around everything about one account. */
export function AccountPage({
  tab,
  actions,
  above,
  children,
}: {
  tab: Tab;
  actions?: (account: AccountListItem) => ReactNode;
  /** Between the heading and the tabs. */
  above?: (account: AccountListItem) => ReactNode;
  children: (account: AccountListItem) => ReactNode;
}) {
  const { accountId } = useParams();
  const accounts = useQuery(accountsQuery);
  const account = accounts.data?.find(({ id }) => id === accountId);
  if (!account) {
    return (
      <Page title="Account" back={back}>
        <Loaded queries={[accounts]}>
          {() => <Empty title="Account Not Found">It may have been deleted.</Empty>}
        </Loaded>
      </Page>
    );
  }
  const name = accountName(account);
  const tabs = [
    { id: "ledger", label: "Ledger", to: accountPath(account.id) },
    ...(hasStatements(account.accountType)
      ? [{ id: "statements", label: "Statements", to: statementsPath(account.id) }]
      : []),
    { id: "details", label: "Account Details", to: accountDetailsPath(account.id) },
  ];
  return (
    <Page
      title={name}
      subtitle={`${bankName(account.bank)} · ${typeName(account.accountType)}${
        account.closingDate ? " · Closed" : ""
      }`}
      back={back}
      actions={actions?.(account)}
    >
      {above?.(account)}
      <nav aria-label="Account" className="-mt-1 flex overflow-x-auto border-b border-line">
        {tabs.map(({ id, label, to }) => (
          <Link key={id} to={to} className="tab" aria-current={id === tab ? "page" : undefined}>
            {label}
          </Link>
        ))}
      </nav>
      {children(account)}
    </Page>
  );
}
