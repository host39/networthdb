import type { Transaction } from "@networthdb/contracts";
import {
  allTransactions,
  deleteTransactions,
  getBalance,
  listTransactions,
  updateTransactions,
} from "@web/api/books";
import { useFetchWrite, useRead } from "@web/api/fetch-hooks";
import { useChoices } from "@web/components/Forms/choices";
import { useShortcut } from "@web/components/Shell/shell";
import { BulkEditDialog } from "@web/components/Transactions/BulkEditDialog";
import {
  filterQuery,
  isFiltered,
  PAGE_SIZE,
  useLedgerFilters,
} from "@web/components/Transactions/filters";
import { LedgerFilterBar } from "@web/components/Transactions/LedgerFilterBar";
import { LedgerCards, LedgerTable, type RowsProps } from "@web/components/Transactions/LedgerRows";
import { TransactionDialog } from "@web/components/Transactions/TransactionDialog";
import { ConfirmDialog } from "@web/components/Ui/ConfirmDialog";
import { Loaded } from "@web/components/Ui/Page";
import { count, countAll } from "@web/utils/count";
import { applyEdit, type BulkEdit, effect, ownParty, runningBalances } from "@web/utils/ledger";
import { signedMoney } from "@web/utils/money";
import type { Range } from "@web/utils/period";
import { useCallback, useEffect, useMemo, useState } from "react";
import { LuTrash2 } from "react-icons/lu";

/** Changes of rows are sent for the account they belong to. */
function byAccount<T>(
  rows: Transaction[],
  accountId: string | undefined,
  read: (row: Transaction, account: string) => T
): [string, T[]][] {
  const groups = new Map<string, T[]>();
  for (const row of rows) {
    const account = accountId ?? ownParty(row).id;
    const group = groups.get(account) ?? [];
    group.push(read(row, account));
    groups.set(account, group);
  }
  return [...groups];
}

/** The balance after each row of a page, without reading the pages before it. */
function useBalances(accountId: string | undefined, rows: Transaction[], filtered: boolean) {
  const first = rows[0];
  const enabled = !!accountId && !!first && !filtered;
  const [id, date] = [accountId ?? "", first?.date ?? ""];
  const dayEnd = useRead({
    key: `transactions:balance:${JSON.stringify([id, date])}`,
    load: (signal) => getBalance(id, date, signal),
    enabled,
  });
  // Rows of the same day that are on the page before.
  const query = { from: date, to: date };
  const size = { limit: 10_000 };
  const day = useRead({
    key: `transactions:${JSON.stringify([id, query, size])}`,
    load: (signal) => listTransactions(id, query, size, signal),
    enabled,
  });
  return useMemo(() => {
    if (!enabled || !first || dayEnd.data === undefined || !day.data) return undefined;
    const before = day.data.items.findIndex((row) => row.id === first.id);
    if (before < 0) return undefined;
    const moved = day.data.items.slice(0, before).reduce((sum, row) => sum + effect(row, id), 0);
    return runningBalances(rows, id, dayEnd.data - moved);
  }, [enabled, first, dayEnd.data, day.data, rows, id]);
}

/** The filters, rows and changes of one account's transactions, or of all of them. */
export function Ledger({ accountId, range }: { accountId?: string; range: Range }) {
  const choices = useChoices();
  const { filters, change, page, setPage } = useLedgerFilters();
  const query = useMemo(() => filterQuery(filters, range), [filters, range]);
  const filtered = isFiltered(filters);
  const pagination = { limit: PAGE_SIZE, offset: (page - 1) * PAGE_SIZE };
  const found = useRead({
    key: `transactions:${JSON.stringify([accountId, query, pagination])}`,
    load: (signal) => listTransactions(accountId, query, pagination, signal),
    placeholderGroup: `ledger:${JSON.stringify(accountId ?? null)}`,
  });
  const rows = found.data?.items ?? NO_ROWS;
  const total = found.data?.total ?? 0;
  const balances = useBalances(accountId, rows, filtered);

  const [selected, setSelected] = useState<Set<string>>(new Set());
  const [open, setOpen] = useState<Transaction | null>(null);
  const [dialog, setDialog] = useState<"edit" | "delete" | null>(null);
  // Only rows on screen can be selected.
  const chosen = rows.filter((row) => selected.has(row.id));

  const onSelect = useCallback((ids: string[], on: boolean) => {
    setSelected((current) => {
      const next = new Set(current);
      for (const id of ids) {
        if (on) next.add(id);
        else next.delete(id);
      }
      return next;
    });
  }, []);
  useShortcut(
    "x",
    useCallback(() => {
      const row = document.activeElement?.closest<HTMLElement>("[data-row]")?.dataset.row;
      if (row) setSelected((current) => toggled(current, row));
    }, [])
  );
  const editSelected = useCallback(() => setDialog("edit"), []);
  useShortcut("e", chosen.length > 0 ? editSelected : undefined);

  const edit = useFetchWrite(
    async ({ change: wanted, all }: { change: BulkEdit; all: boolean }) => {
      const targets = all ? await allTransactions(accountId, query) : chosen;
      const groups = byAccount(targets, accountId, (row, account) =>
        applyEdit(row, account, wanted)
      );
      let updated = 0;
      for (const [account, updates] of groups)
        updated += await updateTransactions(account, updates);
      return updated;
    },
    { quiet: true, done: (updated) => `${count(updated, "transaction")} changed` }
  );
  const drop = useFetchWrite(
    async () => {
      let deleted = 0;
      for (const [account, targets] of byAccount(chosen, accountId, (row) => row)) {
        deleted += await deleteTransactions(account, targets);
      }
      return deleted;
    },
    { quiet: true, done: (deleted) => `${count(deleted, "transaction")} deleted` }
  );

  const pages = Math.max(1, Math.ceil(total / PAGE_SIZE));
  useEffect(() => {
    // The last page can empty after a change.
    if (found.data && !found.isPlaceholderData && page > pages) setPage(pages);
  });

  const table: RowsProps = {
    rows,
    accountId,
    balances: accountId && !filtered ? (balances ?? new Map()) : undefined,
    selected,
    onSelect,
    onOpen: setOpen,
  };
  return (
    <>
      <LedgerFilterBar
        choices={choices}
        accountId={accountId}
        filters={filters}
        onChange={(patch) => {
          setSelected(new Set());
          change(patch);
        }}
      >
        {found.data && `${countAll(total, "Transaction")} in Period`}
        {total > 0 && filtered && (
          <button type="button" className="btn btn-small ml-2" onClick={() => setDialog("edit")}>
            Edit All
          </button>
        )}
      </LedgerFilterBar>
      {chosen.length > 0 && (
        <div className="sticky top-[60px] z-20 hidden flex-wrap items-center gap-2 rounded-[3px] bg-hero px-3 py-1.5 text-white md:flex">
          <b className="font-semibold">{chosen.length} Selected</b>
          <span className="num mr-auto text-[#aeb9c8]">
            {signedMoney(
              chosen.reduce((sum, row) => sum + effect(row, accountId ?? ownParty(row).id), 0)
            )}
          </span>
          <button type="button" className="btn btn-small" onClick={() => setSelected(new Set())}>
            Clear Selection
          </button>
          <button type="button" className="btn btn-small" onClick={() => setDialog("edit")}>
            Bulk Edit
          </button>
          <button
            type="button"
            className="btn btn-small btn-danger"
            onClick={() => setDialog("delete")}
          >
            <LuTrash2 size={13} aria-hidden />
            Delete
          </button>
        </div>
      )}
      <Loaded queries={[found]}>
        {() => (
          <div className={`card ${found.isPlaceholderData ? "opacity-60" : ""}`}>
            {rows.length === 0 ? (
              <p className="px-4 py-10 text-center text-muted">
                {filtered ? "No Transaction Matches" : "No Transactions in This Period"}
              </p>
            ) : (
              <>
                <LedgerTable {...table} />
                <LedgerCards {...table} />
              </>
            )}
            {total > PAGE_SIZE && (
              <Pages page={page} pages={pages} total={total} rows={rows.length} onPage={setPage} />
            )}
          </div>
        )}
      </Loaded>
      {open && (
        <TransactionDialog
          accountId={accountId ?? ownParty(open).id}
          transaction={open}
          onClose={() => setOpen(null)}
        />
      )}
      {dialog === "edit" && (
        <BulkEditDialog
          accountId={accountId}
          selected={chosen}
          matching={total}
          onApply={(wanted, scope) =>
            edit
              .mutateAsync({ change: wanted, all: scope === "all" })
              .then(() => setSelected(new Set()))
          }
          onClose={() => setDialog(null)}
        />
      )}
      {dialog === "delete" && (
        <ConfirmDialog
          title={`Delete ${count(chosen.length, "Transaction")}?`}
          action="Delete Transactions"
          onConfirm={() => drop.mutateAsync().then(() => setSelected(new Set()))}
          onClose={() => setDialog(null)}
        >
          Balances change with them. A statement can be imported again to bring its rows back.
        </ConfirmDialog>
      )}
    </>
  );
}

const NO_ROWS: Transaction[] = [];

function toggled(current: Set<string>, id: string): Set<string> {
  const next = new Set(current);
  if (!next.delete(id)) next.add(id);
  return next;
}

function Pages({
  page,
  pages,
  total,
  rows,
  onPage,
}: {
  page: number;
  pages: number;
  total: number;
  rows: number;
  onPage: (page: number) => void;
}) {
  const start = (page - 1) * PAGE_SIZE;
  const go = (next: number) => {
    onPage(next);
    window.scrollTo(0, 0);
  };
  return (
    <div className="flex items-center gap-2 border-t border-line-soft px-3.5 py-2.5 text-muted">
      <span className="num mr-auto">
        Showing {start + 1}–{start + rows} of {total}
      </span>
      <button
        type="button"
        className="btn btn-small"
        disabled={page <= 1}
        onClick={() => go(page - 1)}
      >
        Previous
      </button>
      <button
        type="button"
        className="btn btn-small"
        disabled={page >= pages}
        onClick={() => go(page + 1)}
      >
        Next
      </button>
    </div>
  );
}
