import { useNotifications } from "@web/contexts/Notifications/Context";
import { log } from "@web/logging";
import { buildAccountIndex } from "@web/routes/jobs/display";
import { fetchAccounts } from "@web/utils/api/routes/accounts";
import type { Account } from "@web/utils/api/routes/accounts/types";
import { cancelJob } from "@web/utils/api/routes/jobs";
import type { JobApi } from "@web/utils/api/routes/jobs/types";
import { errorMessage } from "@web/utils/errors";
import { useEffect, useMemo, useState } from "react";

type UseCancelJobResult = {
  cancelJobById: (jobId: string, onSuccess?: (updated: JobApi) => void) => Promise<void>;
  stoppingJobId: string | null;
};

export function useJobAccountIndex(jobs: JobApi[]): Map<string, Account> {
  const [accountIndex, setAccountIndex] = useState<Map<string, Account>>(() => new Map());

  const accountIdKey = useMemo(() => {
    const ids: string[] = [];
    for (const job of jobs) {
      if (job.accountId) {
        ids.push(job.accountId);
      }
    }
    ids.sort();
    return ids.join("\n");
  }, [jobs]);

  useEffect(() => {
    if (accountIdKey === "") {
      setAccountIndex(new Map());
      return;
    }

    let cancelled = false;

    void (async () => {
      try {
        const { accounts } = await fetchAccounts({ status: "all" });

        if (!cancelled) {
          setAccountIndex(buildAccountIndex(accounts));
        }
      } catch (error: unknown) {
        const kind = error instanceof Error ? error.name : "Error";
        log("warn", "@ndb/web.jobs.accounts.failed", { kind });
      }
    })();

    return () => {
      cancelled = true;
    };
  }, [accountIdKey]);

  return accountIndex;
}

export function useCancelJob(): UseCancelJobResult {
  const { pushNotification } = useNotifications();
  const [stoppingJobId, setStoppingJobId] = useState<string | null>(null);

  const cancelJobById: UseCancelJobResult["cancelJobById"] = async (jobId, onSuccess) => {
    setStoppingJobId(jobId);
    try {
      const updated = await cancelJob(jobId);
      onSuccess?.(updated);
    } catch (error) {
      pushNotification(errorMessage(error, "Failed to stop job."), "error");
    } finally {
      setStoppingJobId(null);
    }
  };

  return { cancelJobById, stoppingJobId };
}
