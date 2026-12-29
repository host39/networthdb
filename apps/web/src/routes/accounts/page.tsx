import type { AccountListItem, AccountType, SyncJob } from "@networthdb/contracts";
import { useAccounts } from "@web/api/reads";
import { AddAccountDialog } from "@web/components/Accounts/AddAccountDialog";
import { useAccountJobs, useSync } from "@web/components/Accounts/jobs";
import {
  StatementStrip,
  StatusPill,
  useStatementOverview,
} from "@web/components/Accounts/StatementStatus";
import { UploadDialog } from "@web/components/Accounts/UploadDialog";
import { TransactionDialog } from "@web/components/Transactions/TransactionDialog";
import { FilterSearch } from "@web/components/Ui/Controls";
import { FilterChip } from "@web/components/Ui/FilterChip";
import { Empty, Loaded, Page } from "@web/components/Ui/Page";
import path, { accountPath, statementsPath } from "@web/routes/path";
import {
  accountName,
  bankName,
  hasStatements,
  maskedNumber,
  OWN_TYPES,
  typeGroup,
} from "@web/utils/accounts";
import { count } from "@web/utils/count";
import { money } from "@web/utils/money";
import { type ReactNode, useState } from "react";
import { LuPlus, LuRefreshCw, LuUpload } from "react-icons/lu";
import { Link, useNavigate, useSearchParams } from "react-router-dom";

type Sort = "balance" | "name";

export const TYPE_CHOICES = [
  { value: "" as const, label: "All" },
  ...OWN_TYPES.map((type) => ({ value: type, label: typeGroup(type) })),
];

/** The accounts of a list page after its filters, by type. */
export function groupAccounts(
  accounts: AccountListItem[],
  { type, word, sort }: { type: AccountType | ""; word: string; sort: Sort }
) {
  const wanted = word.trim().toLowerCase();
  const text = (account: AccountListItem) =>
    `${accountName(account)} ${bankName(account.bank)} ${account.accountNumber}`.toLowerCase();
  return OWN_TYPES.filter((own) => !type || own === type)
    .map((own) => ({
      type: own,
      accounts: accounts
        .filter((account) => account.accountType === own && text(account).includes(wanted))
        .sort((a, b) =>
          sort === "name"
            ? accountName(a).localeCompare(accountName(b))
            : Math.abs(b.currentBalance) - Math.abs(a.currentBalance)
        ),
    }))
    .filter((group) => group.accounts.length > 0);
}

export function AccountFilters({
  status,
  type,
  word,
  sort,
  onType,
  onWord,
  onSort,
  children,
}: {
  status: "open" | "closed";
  type: AccountType | "";
  word: string;
  sort: Sort;
  onType: (type: AccountType | "") => void;
  onWord: (word: string) => void;
  onSort: (sort: Sort) => void;
  children?: ReactNode;
}) {
  const navigate = useNavigate();
  return (
    <search className="flex flex-wrap items-center gap-1.5">
      <FilterChip name="Type" neutral="" value={type} choices={TYPE_CHOICES} onChange={onType} />
      <FilterChip
        name="Status"
        neutral="open"
        value={status}
        choices={[
          { value: "open", label: "Open" },
          { value: "closed", label: "Closed" },
        ]}
        onChange={(next) => navigate(next === "open" ? path.accounts : path.closedAccounts)}
      />
      <FilterSearch label="Search Accounts" value={word} onChange={onWord} />
      <FilterChip
        name="Sort"
        neutral="balance"
        value={sort}
        choices={[
          { value: "balance", label: "Balance" },
          { value: "name", label: "Name" },
        ]}
        onChange={onSort}
      />
      <span className="ml-auto text-xs text-muted">{children}</span>
    </search>
  );
}

type Opened = { kind: "upload" } | { kind: "transaction"; accountId: string };

export default function AccountsPage() {
  const accounts = useAccounts();
  const [type, setType] = useState<AccountType | "">("");
  const [word, setWord] = useState("");
  const [sort, setSort] = useState<Sort>("balance");
  const [opened, setOpened] = useState<Opened | null>(null);
  const [parameters, setParameters] = useSearchParams();
  const navigate = useNavigate();
  const sync = useSync();
  const close = () => setOpened(null);
  const add = () => setParameters({ add: "true" });

  const open = (accounts.data ?? []).filter((account) => account.closingDate === null);
  const synced = open.filter((account) => hasStatements(account.accountType));
  const net = open.reduce((sum, account) => sum + account.currentBalance, 0);
  const groups = groupAccounts(open, { type, word, sort });

  return (
    <Page
      title="Accounts"
      subtitle={accounts.data && `${count(open.length, "Open Account")} · Net ${money(net)}`}
      actions={
        <>
          {synced.length > 0 && (
            <>
              <button
                type="button"
                className="btn"
                disabled={sync.isPending}
                onClick={() => sync.mutate(synced.map((account) => account.id))}
              >
                <LuRefreshCw size={14} aria-hidden />
                Sync All
              </button>
              <button type="button" className="btn" onClick={() => setOpened({ kind: "upload" })}>
                <LuUpload size={14} aria-hidden />
                Upload Statement
              </button>
            </>
          )}
          <button type="button" className="btn btn-primary hidden md:inline-flex" onClick={add}>
            <LuPlus size={14} aria-hidden />
            Add Account
          </button>
        </>
      }
    >
      <AccountFilters
        status="open"
        type={type}
        word={word}
        sort={sort}
        onType={setType}
        onWord={setWord}
        onSort={setSort}
      >
        <span className="hidden md:inline">Balances as of Today</span>
      </AccountFilters>
      <Loaded queries={[accounts]}>
        {() =>
          groups.length === 0 ? (
            <Empty title={open.length === 0 ? "No Open Accounts" : "No Account Matches"} />
          ) : (
            groups.map((group) => (
              <AccountGroup
                key={group.type}
                type={group.type}
                accounts={group.accounts}
                onSync={(id) => sync.mutate([id])}
                onTransaction={(accountId) => setOpened({ kind: "transaction", accountId })}
              />
            ))
          )
        }
      </Loaded>
      <button type="button" className="floating-action" onClick={add}>
        <LuPlus size={16} aria-hidden />
        Add Account
      </button>
      {parameters.has("add") && (
        <AddAccountDialog
          onAdded={(account) => navigate(accountPath(account.id), { replace: true })}
          onClose={() => setParameters({}, { replace: true })}
        />
      )}
      {opened?.kind === "upload" && <UploadDialog onClose={close} />}
      {opened?.kind === "transaction" && (
        <TransactionDialog accountId={opened.accountId} onClose={close} />
      )}
    </Page>
  );
}

function AccountGroup({
  type,
  accounts,
  onSync,
  onTransaction,
}: {
  type: AccountType;
  accounts: AccountListItem[];
  onSync: (accountId: string) => void;
  onTransaction: (accountId: string) => void;
}) {
  const jobs = useAccountJobs();
  const total = accounts.reduce((sum, account) => sum + account.currentBalance, 0);
  return (
    <section aria-label={typeGroup(type)} className="card">
      <h2 className="flex items-center justify-between gap-3 bg-surface-2 px-3.5 py-2.5 text-base md:bg-transparent md:pt-3.5 md:pb-1">
        {typeGroup(type)}
        <Balance amount={total} className="text-[13.5px]" />
      </h2>
      <table className="data-table hidden table-fixed md:table">
        <thead>
          <tr>
            <th className="w-[29%]">Account</th>
            <th className="w-[10%]">Number</th>
            <th className="w-[15%]">Statement Status</th>
            <th className="w-[15%]">Last 12 Statements</th>
            <th className="right w-[13%]">Balance</th>
            <th className="right w-[18%]">Actions</th>
          </tr>
        </thead>
        <tbody>
          {accounts.map((account) => (
            <tr key={account.id}>
              <td>
                <Link
                  to={accountPath(account.id)}
                  className="block truncate font-semibold text-ink no-underline hover:underline"
                >
                  {accountName(account)}
                </Link>
                <span className="text-xs text-muted">{bankName(account.bank)}</span>
              </td>
              <td className="mono">{maskedNumber(account.accountNumber)}</td>
              {hasStatements(type) ? (
                <StatementCells accountId={account.id} job={jobs.get(account.id)} />
              ) : (
                <>
                  <td>
                    <span className="pill">Manual Ledger</span>
                  </td>
                  <td className="text-muted">No Statements</td>
                </>
              )}
              <td className="right">
                <Balance amount={account.currentBalance} className="text-sm" />
              </td>
              <td className="right">
                <span className="inline-flex gap-1.5">
                  {hasStatements(type) ? (
                    <>
                      <button
                        type="button"
                        className="btn btn-small"
                        onClick={() => onSync(account.id)}
                      >
                        <LuRefreshCw size={13} aria-hidden />
                        Sync
                      </button>
                      <Link to={statementsPath(account.id)} className="btn btn-small">
                        Statements
                      </Link>
                    </>
                  ) : (
                    <button
                      type="button"
                      className="btn btn-small"
                      onClick={() => onTransaction(account.id)}
                    >
                      <LuPlus size={13} aria-hidden />
                      Transaction
                    </button>
                  )}
                </span>
              </td>
            </tr>
          ))}
        </tbody>
      </table>
      <ul className="md:hidden">
        {accounts.map((account) => (
          <li key={account.id} className="border-t border-line-soft">
            <Link
              to={accountPath(account.id)}
              className="flex items-center justify-between gap-3 px-3 py-2 text-ink no-underline"
            >
              <span className="min-w-0">
                <span className="block truncate font-semibold">{accountName(account)}</span>
                <span className="mono text-muted">{maskedNumber(account.accountNumber)}</span>
              </span>
              <Balance amount={account.currentBalance} />
            </Link>
          </li>
        ))}
      </ul>
    </section>
  );
}

function Balance({ amount, className = "" }: { amount: number; className?: string }) {
  return (
    <span
      className={`num font-sans font-semibold whitespace-nowrap ${amount < 0 ? "text-money-out" : ""} ${className}`}
    >
      {money(amount)}
    </span>
  );
}

function StatementCells({ accountId, job }: { accountId: string; job?: SyncJob }) {
  const { data: overview } = useStatementOverview(accountId);
  return (
    <>
      <td>
        <StatusPill overview={overview} job={job} />
      </td>
      <td>
        <StatementStrip overview={overview} />
      </td>
    </>
  );
}
