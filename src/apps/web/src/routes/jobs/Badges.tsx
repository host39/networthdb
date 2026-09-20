import { Status } from "@web/components/Badge/Status";
import { STATUS_LABELS } from "@web/utils/api/routes/jobs/labels";
import type { JobApi, JobStatus } from "@web/utils/api/routes/jobs/types";

const STATUS_BADGES: Record<JobStatus, string> = {
  queued: "bg-amber-50 text-amber-800 ring-amber-200",
  running: "bg-blue-50 text-blue-800 ring-blue-200",
  completed: "bg-green-50 text-green-800 ring-green-200",
  failed: "bg-red-50 text-red-800 ring-red-200",
  cancelled: "bg-slate-50 text-slate-700 ring-slate-200",
};

type JobStatusBadgesProps = {
  job: JobApi;
  typeLabel: string;
};

export function Badges({ job, typeLabel }: JobStatusBadgesProps) {
  return (
    <>
      <Status
        label={STATUS_LABELS[job.status]}
        className={STATUS_BADGES[job.status]}
        pulse={job.status === "running"}
      />
      <Status label={typeLabel} className="bg-slate-50 text-slate-700 ring-slate-200" />
    </>
  );
}
