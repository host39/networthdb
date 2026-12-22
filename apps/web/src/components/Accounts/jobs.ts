import type { SyncJob } from "@networthdb/contracts";
import { useQuery } from "@tanstack/react-query";
import { syncAccount } from "@web/api/books";
import { jobsQuery, useWrite } from "@web/api/queries";

export function isActive(job: SyncJob): boolean {
  return job.status === "queued" || job.status === "running";
}

/** The newest job of each account. The server lists the newest first. */
export function useAccountJobs(): Map<string, SyncJob> {
  const { data: jobs = [] } = useQuery(jobsQuery);
  const latest = new Map<string, SyncJob>();
  for (const job of jobs) {
    if (!latest.has(job.accountId)) latest.set(job.accountId, job);
  }
  return latest;
}

/** Reads the mail sources for the statements of these accounts, as one job for each. */
export function useSync() {
  return useWrite(
    async (accountIds: string[]) => {
      for (const id of accountIds) await syncAccount(id);
      return accountIds.length;
    },
    { done: (jobs) => (jobs === 1 ? "Sync started" : `${jobs} syncs started`) }
  );
}
