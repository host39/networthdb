import type { AccountListItem, StatementOverview } from "@networthdb/contracts";
import { useQuery } from "@tanstack/react-query";
import { statementsQuery } from "@web/api/queries";
import { useAccountJobs, useSync } from "@web/components/Accounts/jobs";
import { PendingMail } from "@web/components/Accounts/PendingMail";
import { StatusPill } from "@web/components/Accounts/StatementStatus";
import { UploadDialog } from "@web/components/Accounts/UploadDialog";
import { Loaded } from "@web/components/Ui/Page";
import { AccountPage } from "@web/routes/account/AccountPage";
import { StatementPanel } from "@web/routes/account/StatementPanel";
import { count } from "@web/utils/count";
import { longMonth, monthName, monthYear } from "@web/utils/dates";
import {
  calendarMonths,
  isAnnual,
  type MonthState,
  type MonthStatus,
  periodName,
  yearLabel,
} from "@web/utils/statements";
import { useState } from "react";
import { LuCheck, LuChevronLeft, LuChevronRight, LuRefreshCw, LuUpload } from "react-icons/lu";

/** Years on screen before "Show Earlier Years". */
const RECENT = 4;

const LOOK: Record<MonthStatus, { cell: string; bar: string; word: string; legend?: string }> = {
  present: {
    cell: "bg-good-soft text-good",
    bar: "bg-good opacity-55",
    word: "Present",
    legend: "Statement Present",
  },
  annual: {
    cell: "bg-accent-soft text-accent",
    bar: "bg-accent opacity-45",
    word: "Annual",
    legend: "Covered by Annual Statement",
  },
  mismatch: {
    cell: "bg-caution-soft text-caution",
    bar: "bg-bar-out",
    word: "Mismatch",
    legend: "Balances Don't Match",
  },
  missing: {
    cell: "bg-alert-soft text-alert",
    bar: "bg-money-out opacity-70",
    word: "Missing",
    legend: "Missing Statement",
  },
  quiet: {
    cell: "bg-surface-2 text-muted",
    bar: "bg-good opacity-25",
    word: "Nothing Moved",
    legend: "Nothing Moved",
  },
  not_due: { cell: "pill-empty", bar: "bg-bar-track", word: "Not Due", legend: "Not Due Yet" },
  outside: { cell: "text-muted opacity-60", bar: "", word: "Before Opening" },
};

const LEGEND = Object.values(LOOK).filter((look) => look.legend);

export default function StatementsPage() {
  const [upload, setUpload] = useState<{ period?: string } | null>(null);
  const sync = useSync();
  return (
    <AccountPage
      tab="statements"
      actions={(account) => (
        <>
          <button
            type="button"
            className="btn"
            disabled={sync.isPending}
            onClick={() => sync.mutate([account.id])}
          >
            <LuRefreshCw size={14} aria-hidden />
            Sync
          </button>
          <button type="button" className="btn btn-primary" onClick={() => setUpload({})}>
            <LuUpload size={14} aria-hidden />
            Upload Statement
          </button>
        </>
      )}
    >
      {(account) => (
        <>
          <Statements
            key={account.id}
            account={account}
            onUpload={(period) => setUpload({ period })}
          />
          {upload && (
            <UploadDialog
              accountId={account.id}
              period={upload.period}
              onClose={() => setUpload(null)}
            />
          )}
        </>
      )}
    </AccountPage>
  );
}

function Statements({
  account,
  onUpload,
}: {
  account: AccountListItem;
  onUpload: (period: string) => void;
}) {
  const overview = useQuery(statementsQuery(account.id));
  const job = useAccountJobs().get(account.id);
  const [picked, setPicked] = useState<string>();
  return (
    <Loaded queries={[overview]}>
      {() => {
        if (!overview.data) return null;
        const months = calendarMonths(overview.data);
        const inside = months.filter((state) => state.status !== "outside");
        const annualStatements = overview.data.statements.filter(isAnnual);
        const annual = annualStatements.find((statement) => statement.id === picked);
        // What needs a look first, else the newest statement.
        const start =
          inside.findLast((state) => state.status === "mismatch" || state.status === "missing") ??
          inside.findLast((state) => state.statement) ??
          inside[0];
        const chosen: MonthState | undefined = annual
          ? { month: annual.from, status: "annual", statement: annual }
          : (months.find((state) => state.month === picked) ?? start);
        return (
          <>
            <Coverage overview={overview.data} months={inside}>
              <StatusPill accountId={account.id} job={job} />
            </Coverage>
            <PendingMail accountId={account.id} job={job} />
            <div className="grid items-start gap-3 md:gap-3.5 lg:grid-cols-[1fr_270px]">
              <div className="grid gap-3">
                <Calendar
                  overview={overview.data}
                  months={new Map(months.map((state) => [state.month, state]))}
                  chosen={annual ? undefined : chosen?.month}
                  onChoose={setPicked}
                />
                {annualStatements.length > 0 && (
                  <section className="card card-body" aria-label="Annual Statements">
                    <h2 className="card-heading mb-2">Annual Statements</h2>
                    <div className="flex flex-wrap gap-2">
                      {annualStatements.map((statement) => (
                        <button
                          key={statement.id}
                          type="button"
                          className="btn btn-small"
                          aria-pressed={statement.id === picked}
                          onClick={() => setPicked(statement.id)}
                        >
                          {periodName(statement.period)}
                        </button>
                      ))}
                    </div>
                  </section>
                )}
              </div>
              {chosen && (
                <StatementPanel
                  key={chosen.statement?.id ?? chosen.month}
                  accountId={account.id}
                  overview={overview.data}
                  state={chosen}
                  onUpload={onUpload}
                />
              )}
            </div>
          </>
        );
      }}
    </Loaded>
  );
}

function Coverage({
  overview,
  months,
  children,
}: {
  overview: StatementOverview;
  months: MonthState[];
  children: React.ReactNode;
}) {
  const shown = months.filter((state) => state.month <= overview.to);
  const [first, last] = [shown[0], shown.at(-1)];
  if (!first || !last) return null;
  const number = (status: MonthStatus) => shown.filter((state) => state.status === status).length;
  const facts = [
    count(overview.statements.length, "Statement"),
    `${monthYear(first.month)} to ${monthYear(last.month)}`,
    ...(number("missing") > 0 ? [count(number("missing"), "Missing Month")] : []),
  ];
  return (
    <section className="card card-body hidden md:block">
      <div className="flex flex-wrap items-center gap-3">
        <h2 className="card-heading">Statement Coverage</h2>
        {children}
        <span className="ml-auto text-xs text-muted">{facts.join(" · ")}</span>
      </div>
      <div aria-hidden className="mt-3 flex h-[18px] overflow-hidden rounded-[3px] bg-bar-track">
        {shown.map((state) => (
          <span
            key={state.month}
            title={`${longMonth(state.month)}, ${LOOK[state.status].word}`}
            className={`flex-1 ${LOOK[state.status].bar}`}
          />
        ))}
      </div>
      <div className="mt-1.5 flex justify-between text-xs text-muted">
        <span>{monthYear(first.month)}</span>
        {shown.length > 24 && (
          <span>{monthYear(shown[Math.floor(shown.length / 2)]?.month ?? first.month)}</span>
        )}
        <span>{monthYear(last.month)}</span>
      </div>
    </section>
  );
}

function Calendar({
  overview,
  months,
  chosen,
  onChoose,
}: {
  overview: StatementOverview;
  months: Map<string, MonthState>;
  chosen?: string;
  onChoose: (month: string) => void;
}) {
  const [all, setAll] = useState(false);
  const years = [...overview.years]
    .map((year) => ({ year: year.year, months: [...year.months].sort() }))
    .sort((a, b) => (a.months[0] ?? "").localeCompare(b.months[0] ?? "") * -1);
  const [at, setAt] = useState(0);
  const year = years[Math.min(at, years.length - 1)];
  const cells = (list: string[]) =>
    list.map((month) => {
      const state = months.get(month);
      return (
        state && (
          <Cell
            key={month}
            state={state}
            chosen={month === chosen}
            onChoose={() => onChoose(month)}
          />
        )
      );
    });
  return (
    <section aria-label="Statements by Month">
      <div className="card card-body hidden md:block">
        <div className="mb-3 flex flex-wrap items-center gap-x-3 gap-y-1.5">
          <h2 className="card-heading mr-auto">Monthly Statements</h2>
          {LEGEND.map((look) => (
            <span key={look.legend} className="flex items-center gap-1.5 text-xs">
              <span aria-hidden className={`size-3.5 rounded-[3px] ${look.cell}`} />
              {look.legend}
            </span>
          ))}
        </div>
        <div className="flex flex-col gap-2.5">
          {years.slice(0, all ? undefined : RECENT).map((entry) => (
            <div
              key={entry.year}
              className="grid grid-cols-[86px_repeat(12,minmax(0,1fr))] items-center gap-[5px]"
            >
              <h3 className="font-sans text-xs">{yearLabel(entry.year)}</h3>
              {cells(entry.months)}
            </div>
          ))}
        </div>
        {!all && years.length > RECENT && (
          <button type="button" className="btn mt-2.5" onClick={() => setAll(true)}>
            Show Earlier Years
          </button>
        )}
      </div>
      {year && (
        <div className="md:hidden">
          <div className="mb-2.5 flex items-center justify-between">
            <button
              type="button"
              className="btn btn-icon"
              aria-label="Earlier year"
              disabled={at >= years.length - 1}
              onClick={() => setAt(at + 1)}
            >
              <LuChevronLeft size={16} aria-hidden />
            </button>
            <h2 className="font-sans text-sm">{yearLabel(year.year)}</h2>
            <button
              type="button"
              className="btn btn-icon"
              aria-label="Later year"
              disabled={at === 0}
              onClick={() => setAt(at - 1)}
            >
              <LuChevronRight size={16} aria-hidden />
            </button>
          </div>
          <div className="grid grid-cols-4 gap-1.5">{cells(year.months)}</div>
        </div>
      )}
    </section>
  );
}

function Cell({
  state,
  chosen,
  onChoose,
}: {
  state: MonthState;
  chosen: boolean;
  onChoose: () => void;
}) {
  const look = LOOK[state.status];
  return (
    <button
      type="button"
      className={`month-cell ${look.cell}`}
      aria-pressed={chosen}
      aria-label={`${longMonth(state.month)}, ${look.word}`}
      disabled={state.status === "outside"}
      onClick={onChoose}
    >
      <span className="flex w-full items-center justify-between text-[13px] font-semibold">
        {monthName(state.month)}
        {state.status === "present" && <LuCheck size={13} aria-hidden />}
      </span>
      <span className="max-w-full truncate text-[11px]">{look.word}</span>
    </button>
  );
}
