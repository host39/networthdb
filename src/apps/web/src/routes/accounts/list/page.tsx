import { PrimaryButton } from "@web/components/Button";
import { PageBoundary } from "@web/components/Layout/PageBoundary";
import { PageHeading } from "@web/components/Layout/PageHeading";
import { PageTitle } from "@web/components/Layout/PageTitle";
import { Search } from "@web/components/List/Search";
import { Sort } from "@web/components/List/Sort";
import { Toolbar } from "@web/components/List/Toolbar";
import { useListQuery } from "@web/hooks/query";
import { Modal } from "@web/routes/accounts/_parts/form/Modal";
import { SyncButton } from "@web/routes/accounts/_parts/SyncButton";
import { Bank } from "@web/routes/accounts/_parts/tiles/Bank";
import { Card } from "@web/routes/accounts/_parts/tiles/Card";
import { Content } from "@web/routes/accounts/list/_parts/Content";
import {
  accountsListConfig,
  accountsListDefaultSort,
  filterAccountsByClientSearch,
  toAccountListQuery,
} from "@web/routes/accounts/list/query";
import { AccountsListSkeleton } from "@web/routes/accounts/list/suspense";
import { invalidateAllAccountCaches, useAccounts } from "@web/utils/api/routes/accounts";
import type { Account, AccountListQuery } from "@web/utils/api/routes/accounts/types";
import {
  ACCOUNT_TYPE_LABELS,
  INSTRUMENT_ACCOUNT_TYPE_OPTIONS,
} from "@web/utils/api/routes/accounts/types";
import { readDEK } from "@web/utils/crypto/session";
import { useEffect, useMemo, useState } from "react";

const SORT_OPTIONS = [
  { field: "label" as const, label: "Name" },
  { field: "accountType" as const, label: "Type" },
  { field: "currentBalance" as const, label: "Balance" },
];

function AccountListTile({ account }: { account: Account }) {
  return account.accountType === "credit_card" ? (
    <Card account={account} linkToDetail showBalance={false} />
  ) : (
    <Bank account={account} linkToDetail showBalance={false} />
  );
}

type AccountsListResultsProps = {
  apiQuery: AccountListQuery;
  search: string;
  omitServerSearch: boolean;
  emptyTitle: string;
  emptyMessage: string;
};

function AccountsListResults({
  apiQuery,
  search,
  omitServerSearch,
  emptyTitle,
  emptyMessage,
}: AccountsListResultsProps) {
  const { accounts: fetchedAccounts } = useAccounts(apiQuery);

  const accounts = useMemo(() => {
    if (!omitServerSearch) {
      return fetchedAccounts;
    }
    return filterAccountsByClientSearch(fetchedAccounts, search);
  }, [fetchedAccounts, search, omitServerSearch]);

  return (
    <Content
      accounts={accounts}
      emptyTitle={emptyTitle}
      emptyMessage={emptyMessage}
      gridClassName="account-tile-grid sm:grid-cols-2 lg:grid-cols-3"
      listWrapperClassName="w-full"
      Tile={({ account }) => <AccountListTile account={account} />}
    />
  );
}

export default function AccountsListPage() {
  const listQuery = useListQuery(accountsListConfig);
  const [dek, setDek] = useState<CryptoKey | null>(null);
  const [showCreateForm, setShowCreateForm] = useState(false);

  useEffect(() => {
    void readDEK().then(setDek);
  }, []);

  const omitServerSearch = Boolean(dek && listQuery.search.trim());
  const sort = listQuery.sort ?? accountsListDefaultSort;

  const apiQuery = useMemo(
    () =>
      toAccountListQuery(listQuery.search, listQuery.filters, sort, {
        omitServerSearch,
      }),
    [listQuery.search, listQuery.filters, sort, omitServerSearch]
  );

  const status = listQuery.filters.status || "open";
  const filtersActive = listQuery.hasActiveFilters;
  const emptyTitle = filtersActive ? "No accounts match" : "No accounts configured";
  const emptyMessage =
    status === "closed"
      ? "No closed accounts."
      : filtersActive
        ? "Try a different search or filter."
        : "Add a bank, card, or other account to get started.";

  return (
    <div className="mx-auto w-full max-w-6xl">
      <PageTitle page="Accounts" />

      <Toolbar
        search={
          <Search
            value={listQuery.searchInput}
            placeholder="Search Accounts"
            onChange={listQuery.setSearchInput}
          />
        }
        filters={
          <>
            <label className="flex items-center gap-2 text-sm text-slate-600">
              <span className="sr-only">Account Type</span>
              <select
                className="form-input w-auto min-w-[9rem]"
                value={listQuery.filters.accountType}
                onChange={(event) => listQuery.setFilter("accountType", event.target.value)}
              >
                <option value="">All Types</option>
                {INSTRUMENT_ACCOUNT_TYPE_OPTIONS.map((type) => (
                  <option key={type} value={type}>
                    {ACCOUNT_TYPE_LABELS[type]}
                  </option>
                ))}
              </select>
            </label>
            <label className="flex items-center gap-2 text-sm text-slate-600">
              <span className="sr-only">Open or Closed</span>
              <select
                className="form-input w-auto min-w-[9rem]"
                value={status}
                onChange={(event) => listQuery.setFilter("status", event.target.value)}
              >
                <option value="open">Open Accounts</option>
                <option value="closed">Closed Accounts</option>
                <option value="all">All Accounts</option>
              </select>
            </label>
          </>
        }
        sort={
          <Sort
            options={SORT_OPTIONS}
            sort={sort}
            onSortFieldChange={listQuery.setSortField}
            onSortDirectionChange={listQuery.setSortDirection}
          />
        }
      />

      <PageHeading
        title="Accounts"
        action={
          <div className="flex flex-wrap items-center gap-2">
            <PrimaryButton onClick={() => setShowCreateForm(true)}>Add Account</PrimaryButton>
            <SyncButton scope="all_accounts" />
          </div>
        }
      />

      <PageBoundary
        errorTitle="Could not load accounts"
        onRetry={() => invalidateAllAccountCaches()}
        loadingFallback={<AccountsListSkeleton />}
      >
        <AccountsListResults
          apiQuery={apiQuery}
          search={listQuery.search}
          omitServerSearch={omitServerSearch}
          emptyTitle={emptyTitle}
          emptyMessage={emptyMessage}
        />
      </PageBoundary>

      {showCreateForm ? (
        <Modal
          accountType="bank"
          mode="create"
          pickAccountType
          onClose={() => setShowCreateForm(false)}
          onSaved={() => {
            setShowCreateForm(false);
          }}
        />
      ) : null}
    </div>
  );
}
