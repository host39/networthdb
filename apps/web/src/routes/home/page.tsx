import type { AccountListItem, Dashboard } from "@networthdb/contracts";
import { useQuery } from "@tanstack/react-query";
import { accountsQuery, dashboardQuery } from "@web/api/queries";
import { PeriodPicker } from "@web/components/Forms/PeriodPicker";
import { Empty, Loaded, Page } from "@web/components/Ui/Page";
import { BalanceSheet } from "@web/routes/home/BalanceSheet";
import { Cashflow } from "@web/routes/home/Cashflow";
import { NetWorthHero } from "@web/routes/home/NetWorthHero";
import { Review } from "@web/routes/home/Review";
import { Earnings, SpendByAccount, Spending } from "@web/routes/home/Spending";
import path, { settingsPath } from "@web/routes/path";
import { type HomeSection, usePeriod, useSettings } from "@web/settings";
import type { ReactNode } from "react";
import { LuSettings2 } from "react-icons/lu";
import { Link } from "react-router-dom";

export default function HomePage() {
  const { range, ready } = usePeriod();
  const { settings } = useSettings();
  const dashboard = useQuery({
    ...dashboardQuery(range),
    enabled: ready,
    placeholderData: (previous) => previous,
  });
  const accounts = useQuery(accountsQuery);

  return (
    <Page
      title="Home"
      tab={null}
      actions={
        <>
          <PeriodPicker />
          <Link to={settingsPath("appearance")} className="btn hidden md:inline-flex">
            <LuSettings2 size={15} aria-hidden />
            Customize Home
          </Link>
        </>
      }
    >
      <Loaded queries={[dashboard, accounts]}>
        {() => {
          if (!dashboard.data || !accounts.data) return null;
          if (accounts.data.length === 0) return <Welcome />;
          const shown = settings.home.filter((section) => section.shown);
          return (
            <div className="grid gap-x-12 gap-y-5 md:grid-cols-2 md:gap-y-7">
              {shown.map(({ id }) => (
                <div key={id} className={`min-w-0 ${HALF.includes(id) ? "" : "md:col-span-2"}`}>
                  {section(id, dashboard.data, accounts.data)}
                </div>
              ))}
            </div>
          );
        }}
      </Loaded>
    </Page>
  );
}

const HALF: HomeSection[] = ["spend_by_account", "earnings"];

function section(id: HomeSection, dashboard: Dashboard, accounts: AccountListItem[]): ReactNode {
  switch (id) {
    case "net_worth":
      return <NetWorthHero dashboard={dashboard} />;
    case "needs_review":
      return <Review cashflow={dashboard.cashflow} />;
    case "balance_sheet":
      return <BalanceSheet netWorth={dashboard.netWorth} accounts={accounts} />;
    case "cashflow":
      return <Cashflow dashboard={dashboard} />;
    case "spending":
      return <Spending dashboard={dashboard} />;
    case "spend_by_account":
      return <SpendByAccount dashboard={dashboard} />;
    case "earnings":
      return <Earnings dashboard={dashboard} />;
  }
}

function Welcome() {
  return (
    <Empty title="Add Your First Account">
      <p className="mb-4">
        Net worth, spending and earnings appear here once an account has transactions. You can also
        restore a backup.
      </p>
      <div className="flex flex-wrap justify-center gap-2">
        <Link to={`${path.accounts}?add=true`} className="btn btn-primary">
          Add Account
        </Link>
        <Link to={settingsPath("backup")} className="btn">
          Restore a Backup
        </Link>
      </div>
    </Empty>
  );
}
