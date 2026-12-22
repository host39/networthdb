import { useQuery } from "@tanstack/react-query";
import { systemAccountsQuery } from "@web/api/queries";
import { PeriodPicker } from "@web/components/Forms/PeriodPicker";
import { useLedgerFilters } from "@web/components/Transactions/filters";
import { Ledger } from "@web/components/Transactions/Ledger";
import { Loading, Page } from "@web/components/Ui/Page";
import path from "@web/routes/path";
import { usePeriod } from "@web/settings";
import { useEffect } from "react";

/** Transactions of every account: what Home asks to review, and what search finds. */
export default function TransactionsPage() {
  const { range, ready } = usePeriod();
  const { filters, change } = useLedgerFilters();
  const { data: system } = useQuery(systemAccountsQuery);
  const unknown = system?.find((account) => account.accountType === "unknown")?.id;
  const reviewsUnknown = filters.show === "unknown";
  useEffect(() => {
    // An ordinary filter from here on, which the person can change.
    if (reviewsUnknown && unknown) change({ show: "", counterpart: unknown });
  }, [reviewsUnknown, unknown, change]);

  const uncategorized = filters.show === "uncategorized";
  return (
    <Page
      title={uncategorized ? "Uncategorized Spend" : "All Transactions"}
      back={{ to: path.home, label: "Home" }}
      actions={
        <>
          {uncategorized && (
            <button type="button" className="btn" onClick={() => change({ show: "" })}>
              Show All
            </button>
          )}
          <PeriodPicker />
        </>
      }
    >
      {ready && !reviewsUnknown ? <Ledger range={range} /> : <Loading />}
    </Page>
  );
}
