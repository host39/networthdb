import type { StatementOverview, SyncJob } from "@networthdb/contracts";
import { getStatements } from "@web/api/books";
import { useRead } from "@web/api/fetch-hooks";
import { isActive } from "@web/components/Accounts/jobs";
import { count } from "@web/utils/count";
import { ago, longMonth, monthYear } from "@web/utils/dates";
import { lastMonths, type MonthStatus } from "@web/utils/statements";
import { LuCheck, LuRefreshCw } from "react-icons/lu";

const FILL: Record<MonthStatus, string> = {
  present: "bg-bar-in",
  annual: "bg-bar-move",
  mismatch: "bg-bar-out",
  missing: "bg-bar-out",
  quiet: "bg-bar-in opacity-50",
  not_due: "bg-line",
  outside: "bg-line",
};

export function useStatementOverview(accountId: string, enabled = true) {
  return useRead({
    key: `statements:${accountId}`,
    load: (signal) => getStatements(accountId, signal),
    enabled,
  });
}

/** How up to date the statements of an account are. */
export function StatusPill({ overview, job }: { overview?: StatementOverview; job?: SyncJob }) {
  if (job && isActive(job)) {
    return (
      <span className="pill pill-accent">
        <LuRefreshCw size={11} aria-hidden className="spin" />
        Syncing Now
      </span>
    );
  }
  if (job?.status === "failed") return <span className="pill pill-alert">Sync Failed</span>;
  if (!overview) return null;
  const months = lastMonths(overview);
  const missing = months.filter((state) => state.status === "missing").length;
  if (missing > 0 && overview.statements.length > 0) {
    return <span className="pill pill-alert">{count(missing, "Missing Month")}</span>;
  }
  if (months.some((state) => state.status === "mismatch")) {
    return <span className="pill pill-caution">Balances Don't Match</span>;
  }
  if (job?.status === "completed" && job.finishedAt) {
    return (
      <span className="pill pill-good">
        <LuCheck size={12} aria-hidden />
        Synced {ago(job.finishedAt)}
      </span>
    );
  }
  if (overview.statements.length === 0) return <span className="pill">No Statements Yet</span>;
  return (
    <span className="pill pill-good">
      <LuCheck size={12} aria-hidden />
      Up to Date
    </span>
  );
}

/** A bar for each of the last twelve months. */
export function StatementStrip({ overview }: { overview?: StatementOverview }) {
  if (!overview) return null;
  const months = lastMonths(overview);
  const last = months.findLast((state) => state.statement);
  if (!last) return <span className="text-muted">None Yet</span>;
  return (
    <>
      <span aria-hidden className="flex gap-0.5">
        {months.map((state) => (
          <span
            key={state.month}
            title={longMonth(state.month)}
            className={`h-4 w-[7px] ${FILL[state.status]}`}
          />
        ))}
      </span>
      <span className="text-xs text-muted">Statements to {monthYear(last.month)}</span>
    </>
  );
}
