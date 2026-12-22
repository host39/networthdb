import type { Transaction, TransactionParty } from "@networthdb/contracts";
import { accountName, isOwn } from "@web/utils/accounts";
import { shortDate } from "@web/utils/dates";
import { counterpart, effect, isTransfer, ownParty } from "@web/utils/ledger";
import { money, signedMoney } from "@web/utils/money";
import { useEffect, useRef } from "react";
import { LuArrowLeftRight } from "react-icons/lu";

export type RowsProps = {
  rows: Transaction[];
  /** Without one, the rows are of every account. */
  accountId?: string;
  /** Left out when filters hide rows in between. */
  balances?: Map<string, number>;
  selected: Set<string>;
  onSelect: (ids: string[], on: boolean) => void;
  onOpen: (transaction: Transaction) => void;
};

function categoryLabel(transaction: Transaction): string {
  const { category, subcategory } = transaction;
  if (!category) return isTransfer(transaction) ? "Transfer" : "Uncategorized";
  return subcategory ? `${category.name} · ${subcategory.name}` : category.name;
}

function Counterpart({ party }: { party: TransactionParty }) {
  if (party.accountType === "unknown") return <span className="pill pill-alert">Unknown</span>;
  if (!isOwn(party.accountType)) return accountName(party);
  return (
    <span className="pill pill-accent">
      <LuArrowLeftRight size={12} aria-hidden />
      {accountName(party)}
    </span>
  );
}

function Amount({ value }: { value: number }) {
  return (
    <span className={`num font-semibold whitespace-nowrap ${value > 0 ? "text-money-in" : ""}`}>
      {signedMoney(value)}
    </span>
  );
}

export function LedgerTable(props: RowsProps) {
  const { rows, accountId, balances, selected, onSelect, onOpen } = props;
  const all = useRef<HTMLInputElement>(null);
  const chosen = rows.filter((row) => selected.has(row.id)).length;
  useEffect(() => {
    if (all.current) all.current.indeterminate = chosen > 0 && chosen < rows.length;
  }, [chosen, rows.length]);

  return (
    <div className="hidden overflow-x-auto md:block">
      <table className="data-table">
        <thead>
          <tr>
            <th className="w-10 pl-3.5!">
              <input
                ref={all}
                type="checkbox"
                aria-label="Select all rows"
                checked={rows.length > 0 && chosen === rows.length}
                onChange={(event) =>
                  onSelect(
                    rows.map((row) => row.id),
                    event.target.checked
                  )
                }
              />
            </th>
            <th>Date</th>
            <th>Description</th>
            {!accountId && <th>Account</th>}
            <th>Counterpart</th>
            <th>Category</th>
            <th>Tags</th>
            <th className="right">Amount</th>
            {balances && <th className="right">Balance</th>}
          </tr>
        </thead>
        <tbody>
          {rows.map((row) => {
            const account = accountId ?? ownParty(row).id;
            const isSelected = selected.has(row.id);
            return (
              <tr key={row.id} data-row={row.id} aria-selected={isSelected}>
                <td className="pl-3.5!">
                  <input
                    type="checkbox"
                    aria-label={`Select ${row.description}`}
                    checked={isSelected}
                    onChange={(event) => onSelect([row.id], event.target.checked)}
                  />
                </td>
                <td className="whitespace-nowrap">{shortDate(row.date)}</td>
                <td className="w-[30%] min-w-52">
                  <button
                    type="button"
                    className="block text-left break-words hover:underline"
                    onClick={() => onOpen(row)}
                  >
                    {row.description}
                  </button>
                  {row.refNo && (
                    <span className="block font-mono text-[11px] break-all text-muted">
                      {row.refNo}
                    </span>
                  )}
                </td>
                {!accountId && <td className="whitespace-nowrap">{accountName(ownParty(row))}</td>}
                <td className="whitespace-nowrap">
                  <Counterpart party={counterpart(row, account)} />
                </td>
                <td className={row.category ? "" : "text-muted"}>{categoryLabel(row)}</td>
                <td>
                  <span className="flex flex-wrap gap-1">
                    {row.tags.map((tag) => (
                      <span key={tag.id} className="pill">
                        {tag.name}
                      </span>
                    ))}
                  </span>
                </td>
                <td className="right">
                  <Amount value={effect(row, account)} />
                </td>
                {balances && (
                  <td className="right num whitespace-nowrap text-muted">
                    {balances.has(row.id) && money(balances.get(row.id) ?? 0)}
                  </td>
                )}
              </tr>
            );
          })}
        </tbody>
      </table>
    </div>
  );
}

export function LedgerCards({ rows, accountId, onOpen }: RowsProps) {
  return (
    <ul className="md:hidden">
      {rows.map((row) => {
        const account = accountId ?? ownParty(row).id;
        const other = counterpart(row, account);
        return (
          <li key={row.id} className="border-b border-line-soft last:border-b-0">
            <button
              type="button"
              className="flex w-full items-start justify-between gap-3 px-3 py-2.5 text-left"
              onClick={() => onOpen(row)}
            >
              <span className="min-w-0">
                <span className="block truncate font-medium">{row.description}</span>
                <span className="mt-0.5 flex flex-wrap items-center gap-1.5 text-xs text-muted">
                  {!accountId && <span>{accountName(ownParty(row))}</span>}
                  {other.accountType === "unknown" && (
                    <span className="pill pill-alert">Unknown</span>
                  )}
                  {(row.category || other.accountType !== "unknown") && (
                    <span>{categoryLabel(row)}</span>
                  )}
                </span>
              </span>
              <span className="flex-none text-right">
                <Amount value={effect(row, account)} />
                <span className="block text-xs text-muted">{shortDate(row.date)}</span>
              </span>
            </button>
          </li>
        );
      })}
    </ul>
  );
}
