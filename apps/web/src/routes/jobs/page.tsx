import type { JobStatus, SyncJob } from "@networthdb/contracts";
import { useQuery } from "@tanstack/react-query";
import { cancelJob } from "@web/api/books";
import { jobsQuery, useWrite } from "@web/api/queries";
import { isActive } from "@web/components/Accounts/jobs";
import { useChoices } from "@web/components/Forms/choices";
import { FilterChip } from "@web/components/Ui/FilterChip";
import { Empty, Loaded, Page } from "@web/components/Ui/Page";
import { accountPath } from "@web/routes/path";
import { dateTime, duration } from "@web/utils/dates";
import { useState } from "react";
import { Link } from "react-router-dom";

const STATUS: Record<JobStatus, { label: string; className: string }> = {
  queued: { label: "Waiting", className: "" },
  running: { label: "Running", className: "pill-accent" },
  completed: { label: "Completed", className: "pill-good" },
  failed: { label: "Failed", className: "pill-alert" },
  cancelled: { label: "Cancelled", className: "" },
};

const FILTER = [
  { value: "" as const, label: "All" },
  ...(Object.keys(STATUS) as JobStatus[]).map((status) => ({
    value: status,
    label: STATUS[status].label,
  })),
];

function Status({ status }: { status: JobStatus }) {
  return <span className={`pill ${STATUS[status].className}`}>{STATUS[status].label}</span>;
}

/** What each number of a report counts, in the order the work happens. */
const REPORT = [
  ["found", "Emails Found"],
  ["matched", "Emails Matched"],
  ["pending", "Ready for Review"],
  ["stored", "Statements Added"],
  ["known", "Already There"],
  ["other", "For Other Accounts"],
  ["skipped", "Skipped"],
] as const;

export default function JobsPage() {
  const jobs = useQuery(jobsQuery);
  const { name } = useChoices();
  const [status, setStatus] = useState<JobStatus | "">("");
  const [picked, setPicked] = useState<string>();
  const cancel = useWrite(
    async (ids: string[]) => {
      for (const id of ids) await cancelJob(id);
    },
    { done: "Cancelled" }
  );
  const all = jobs.data ?? [];
  const active = all.filter(isActive);
  const shown = all.filter((job) => !status || job.status === status);
  const chosen = shown.find((job) => job.id === picked) ?? shown[0];
  return (
    <Page title="Jobs">
      <search className="flex items-center gap-1.5">
        <FilterChip name="Status" neutral="" value={status} choices={FILTER} onChange={setStatus} />
        {active.length > 1 && (
          <button
            type="button"
            className="btn btn-small ml-auto"
            onClick={() => cancel.mutate(active.map((job) => job.id))}
          >
            Stop All
          </button>
        )}
      </search>
      <Loaded queries={[jobs]}>
        {() =>
          !chosen ? (
            <Empty title={all.length === 0 ? "No Jobs Yet" : "No Job Matches"}>
              {all.length === 0 && "Syncing an account from your mail runs as a job here."}
            </Empty>
          ) : (
            <div className="grid items-start gap-3 md:gap-3.5 lg:grid-cols-[1.2fr_1fr]">
              <section className="card overflow-x-auto" aria-label="Jobs">
                <table className="data-table">
                  <thead>
                    <tr>
                      <th>Account</th>
                      <th>Status</th>
                      <th>Started</th>
                      <th className="hidden sm:table-cell">Duration</th>
                    </tr>
                  </thead>
                  <tbody>
                    {shown.map((job) => (
                      <tr key={job.id} aria-selected={job.id === chosen.id}>
                        <td>
                          <button
                            type="button"
                            className="text-left font-semibold hover:underline"
                            onClick={() => setPicked(job.id)}
                          >
                            {name(job.accountId)}
                          </button>
                        </td>
                        <td>
                          <Status status={job.status} />
                        </td>
                        <td className="whitespace-nowrap">{dateTime(job.createdAt)}</td>
                        <td className="hidden whitespace-nowrap sm:table-cell">
                          {duration(job.createdAt, job.finishedAt)}
                        </td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </section>
              <Job
                job={chosen}
                name={name(chosen.accountId)}
                busy={cancel.isPending}
                onCancel={() => cancel.mutate([chosen.id])}
              />
            </div>
          )
        }
      </Loaded>
    </Page>
  );
}

function Job({
  job,
  name,
  busy,
  onCancel,
}: {
  job: SyncJob;
  name: string;
  busy: boolean;
  onCancel: () => void;
}) {
  return (
    <section className="card card-body" aria-label="Job">
      <header className="mb-3 flex items-center justify-between gap-3">
        <h2 className="card-heading">
          Sync ·{" "}
          <Link to={accountPath(job.accountId)} className="text-ink">
            {name}
          </Link>
        </h2>
        <Status status={job.status} />
      </header>
      <div className="grid grid-cols-2 gap-2.5 sm:grid-cols-3">
        {REPORT.filter(([field]) => field !== "stored" || job.report.stored > 0).map(
          ([field, label]) => (
            <div key={field} className="rounded-[2px] border border-line px-2.5 py-2">
              <p className="text-xs text-muted">{label}</p>
              <p className="figure text-lg">{job.report[field]}</p>
            </div>
          )
        )}
      </div>
      {job.error && (
        <p role="alert" className="mt-3 rounded-[3px] bg-alert-soft px-3 py-2 text-alert">
          {job.error}
        </p>
      )}
      {job.report.warnings.length > 0 && (
        <>
          <h3 className="section-label mt-4 mb-1 font-sans">Warnings</h3>
          <ul className="list-disc pl-4">
            {job.report.warnings.map((warning) => (
              <li key={warning} className="break-words">
                {warning}
              </li>
            ))}
          </ul>
        </>
      )}
      {isActive(job) && (
        <button type="button" className="btn btn-danger mt-4" disabled={busy} onClick={onCancel}>
          Cancel Job
        </button>
      )}
    </section>
  );
}
