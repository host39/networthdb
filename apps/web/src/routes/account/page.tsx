import type { AccountListItem } from "@networthdb/contracts";
import { getSummary } from "@web/api/books";
import { useRead } from "@web/api/fetch-hooks";
import { useSync } from "@web/components/Accounts/jobs";
import { PeriodPicker } from "@web/components/Forms/PeriodPicker";
import { ApplyDialog } from "@web/components/Rules/ApplyDialog";
import { useShortcut } from "@web/components/Shell/shell";
import { Ledger } from "@web/components/Transactions/Ledger";
import { TransactionDialog } from "@web/components/Transactions/TransactionDialog";
import { Loading } from "@web/components/Ui/Page";
import { AccountPage } from "@web/routes/account/AccountPage";
import { usePeriod } from "@web/settings";
import { hasStatements, spacedNumber } from "@web/utils/accounts";
import { longDate, shortDate } from "@web/utils/dates";
import { money, signedMoney } from "@web/utils/money";
import type { Range } from "@web/utils/period";
import { type ReactNode, useCallback, useState } from "react";
import { LuListChecks, LuPlus, LuRefreshCw } from "react-icons/lu";

export default function LedgerPage() {
  const { range, ready } = usePeriod();
  const [opened, setOpened] = useState<"add" | "rules" | null>(null);
  const sync = useSync();
  const add = useCallback(() => setOpened("add"), []);
  const close = () => setOpened(null);
  useShortcut("n", add);
  return (
    <AccountPage
      tab="ledger"
      actions={(account) => (
        <>
          <PeriodPicker />
          {hasStatements(account.accountType) && (
            <button
              type="button"
              className="btn hidden md:inline-flex"
              disabled={sync.isPending}
              onClick={() => sync.mutate([account.id])}
            >
              <LuRefreshCw size={14} aria-hidden />
              Sync
            </button>
          )}
          <button
            type="button"
            className="btn hidden md:inline-flex"
            onClick={() => setOpened("rules")}
          >
            <LuListChecks size={14} aria-hidden />
            Apply Rules
          </button>
          <button type="button" className="btn btn-primary hidden md:inline-flex" onClick={add}>
            <LuPlus size={14} aria-hidden />
            Add Transaction
          </button>
        </>
      )}
      above={(account) => ready && <Summary account={account} range={range} />}
    >
      {(account) => (
        <>
          {ready ? (
            // Another account starts with nothing selected.
            <Ledger key={account.id} accountId={account.id} range={range} />
          ) : (
            <Loading />
          )}
          <button type="button" className="floating-action" onClick={add}>
            <LuPlus size={16} aria-hidden />
            Transaction
          </button>
          {opened === "add" && <TransactionDialog accountId={account.id} onClose={close} />}
          {opened === "rules" && (
            <ApplyDialog
              title="Apply Rules"
              start={{ accountId: account.id, ...range }}
              onClose={close}
            />
          )}
        </>
      )}
    </AccountPage>
  );
}

function Summary({ account, range }: { account: AccountListItem; range: Range }) {
  const { data: summary } = useRead({
    key: `transactions:summary:${JSON.stringify([account.id, range])}`,
    load: (signal) => getSummary(account.id, range, signal),
  });
  return (
    <section
      aria-label="Summary"
      className="card card-body grid grid-cols-2 items-end gap-x-6 gap-y-3 lg:grid-cols-[minmax(270px,1.2fr)_repeat(4,1fr)]"
    >
      <div className="col-span-2 lg:col-span-1">
        <p className="section-label">Balance Today</p>
        <p className="figure mt-1 text-[32px] leading-tight">{money(account.currentBalance)}</p>
        <p className="mt-1 text-xs text-muted">
          {account.accountNumber && (
            <>
              <span className="mono text-ink">{spacedNumber(account.accountNumber)}</span>
              {" · "}
            </>
          )}
          Since {longDate(account.openingDate)}
        </p>
      </div>
      {summary && (
        <>
          <Figure label={`Opening on ${shortDate(summary.from)}`}>{money(summary.opening)}</Figure>
          <Figure label="Money In" className="text-money-in">
            {signedMoney(summary.amountCredit)}
          </Figure>
          <Figure label="Money Out">{signedMoney(-summary.amountDebit)}</Figure>
          <Figure label={`Closing on ${shortDate(summary.to)}`}>{money(summary.closing)}</Figure>
        </>
      )}
    </section>
  );
}

function Figure({
  label,
  className = "",
  children,
}: {
  label: string;
  className?: string;
  children: ReactNode;
}) {
  return (
    <div>
      <p className="text-xs text-muted">{label}</p>
      <p className={`figure text-base ${className}`}>{children}</p>
    </div>
  );
}
