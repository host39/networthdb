import type { Dashboard } from "@networthdb/contracts";
import path, { accountPath } from "@web/routes/path";
import { accountName } from "@web/utils/accounts";
import { money } from "@web/utils/money";
import { useState } from "react";
import { Link } from "react-router-dom";

type Entry = { key: string; name: string; amount: number; to?: string; plain?: boolean };

export function Spending({ dashboard }: { dashboard: Dashboard }) {
  const { spendByCategory, spendBySubcategory, cashflow } = dashboard;
  const [picked, setPicked] = useState<string | null>(null);
  const parts = (id: string | null) =>
    spendBySubcategory.filter((entry) => entry.parentId === id && id !== null);
  const chosen =
    spendByCategory.find((entry) => entry.id !== null && entry.id === picked) ??
    spendByCategory.find((entry) => parts(entry.id).length > 0);
  const most = Math.max(1, ...spendByCategory.map((entry) => entry.amount));
  const subcategories = chosen ? parts(chosen.id) : [];

  return (
    <section
      aria-label="Where the Money Went"
      className="grid gap-x-12 gap-y-5 md:grid-cols-[1.2fr_1fr]"
    >
      <div className="min-w-0">
        <h2 className="rule-heading">
          Where the Money Went
          <span className="figure">{money(cashflow.spend)}</span>
        </h2>
        {spendByCategory.length === 0 && <p className="py-2 text-muted">No Spending</p>}
        <ul>
          {spendByCategory.map((entry) => (
            <li key={entry.id ?? "none"} className="border-b border-line-soft">
              <button
                type="button"
                className="grid w-full grid-cols-[minmax(0,1.1fr)_minmax(0,2fr)_auto] items-center gap-x-3 py-1.5 text-left md:grid-cols-[130px_minmax(0,1fr)_110px_40px]"
                aria-pressed={entry.id !== null && entry.id === chosen?.id}
                disabled={entry.id === null}
                onClick={() => setPicked(entry.id)}
              >
                <span
                  className={`truncate ${entry.id !== null && entry.id === chosen?.id ? "font-semibold" : ""}`}
                >
                  {entry.name}
                </span>
                <Bar
                  share={entry.amount / most}
                  className={entry.id === null ? "bg-bar-none" : "bg-bar-out"}
                />
                <span className="num text-right font-semibold">{money(entry.amount)}</span>
                <span className="num hidden text-right text-xs text-muted md:block">
                  {Math.round((100 * entry.amount) / Math.max(1, cashflow.spend))}%
                </span>
              </button>
            </li>
          ))}
        </ul>
      </div>
      {chosen && (
        <Breakdown
          title={`${chosen.name} by Subcategory`}
          bar="bg-bar-out"
          empty="No Subcategories Used"
          entries={subcategories.map((entry) => ({
            key: entry.id ?? "none",
            name: entry.id === null ? "No Subcategory" : entry.name,
            amount: entry.amount,
            plain: entry.id === null,
            to: entry.id
              ? `${path.transactions}?category=${chosen.id}&subcategory=${entry.id}`
              : undefined,
          }))}
        />
      )}
    </section>
  );
}

export function SpendByAccount({ dashboard }: { dashboard: Dashboard }) {
  return (
    <Breakdown
      title="Spend by Account"
      bar="bg-bar-move"
      empty="No Spending"
      entries={dashboard.spendByAccount.map((entry) => ({
        key: entry.accountId,
        name: accountName(entry),
        amount: entry.amount,
        to: accountPath(entry.accountId),
      }))}
    />
  );
}

export function Earnings({ dashboard }: { dashboard: Dashboard }) {
  return (
    <Breakdown
      title="Earnings by Category"
      bar="bg-bar-in"
      empty="No Income"
      entries={dashboard.incomeByCategory.map((entry) => ({
        key: entry.id ?? "none",
        name: entry.name,
        amount: entry.amount,
        plain: entry.id === null,
        to: entry.id ? `${path.transactions}?category=${entry.id}` : undefined,
      }))}
    />
  );
}

function Breakdown({
  title,
  bar,
  empty,
  entries,
}: {
  title: string;
  bar: string;
  empty: string;
  entries: Entry[];
}) {
  const most = Math.max(1, ...entries.map((entry) => entry.amount));
  return (
    <section aria-label={title} className="min-w-0">
      <h2 className="mb-1 text-base">{title}</h2>
      {entries.length === 0 && <p className="text-muted">{empty}</p>}
      <ul>
        {entries.map((entry) => (
          <li
            key={entry.key}
            className="grid grid-cols-[minmax(0,1.1fr)_minmax(0,2fr)_auto] items-center gap-x-3 py-1 md:grid-cols-[138px_minmax(0,1fr)_88px]"
          >
            {entry.to ? (
              <Link to={entry.to} className="truncate text-inherit no-underline hover:underline">
                {entry.name}
              </Link>
            ) : (
              <span className="truncate">{entry.name}</span>
            )}
            <Bar share={entry.amount / most} className={entry.plain ? "bg-bar-none" : bar} />
            <span className="num text-right">{money(entry.amount)}</span>
          </li>
        ))}
      </ul>
    </section>
  );
}

function Bar({ share, className }: { share: number; className: string }) {
  return (
    <span aria-hidden className="h-2 bg-bar-track">
      <span
        className={`block h-2 ${className}`}
        style={{ width: `${Math.max(0, 100 * share)}%` }}
      />
    </span>
  );
}
