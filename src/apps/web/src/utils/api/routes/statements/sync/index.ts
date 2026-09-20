import { API, jobCreatedSchema } from "@ndb/platform";
import { fetchAccounts } from "@web/utils/api/routes/accounts";
import { authedRequest } from "@web/utils/api/routes/auth";
import type { JobCreatedResponse } from "@web/utils/api/routes/jobs/types";
import { ApiError } from "@web/utils/api/types";

type StatementSyncRequest = {
  accountId: string;
  financialYear?: string;
  force?: boolean;
};

type EnqueueResult = {
  started: true;
  jobId: string;
};

type StartedSyncJob = {
  accountId: string;
  jobId: string;
};

type EnqueueAllResult = {
  started: number;
  conflicts: number;
  jobs: StartedSyncJob[];
};

async function startStatementSync(body: StatementSyncRequest): Promise<JobCreatedResponse> {
  const response = await authedRequest(API.accounts.statements.sync, {
    method: "POST",
    body,
    schema: jobCreatedSchema,
  });
  return response.data;
}

export async function enqueueStatementSync(request: StatementSyncRequest): Promise<EnqueueResult> {
  try {
    const created = await startStatementSync(request);
    return { started: true, jobId: created.jobId };
  } catch (error) {
    if (error instanceof ApiError && error.status === 409) {
      throw new ApiError(409, "A sync job is already running.");
    }
    throw error;
  }
}

export async function enqueueAllAccountsSyncs(): Promise<EnqueueAllResult> {
  const { accounts } = await fetchAccounts({ status: "all" });
  const targets = accounts.filter(
    (account) => account.accountType === "bank" || account.accountType === "credit_card"
  );

  const results = await Promise.all(
    targets.map(async (account) => {
      try {
        const enqueued = await enqueueStatementSync({ accountId: account.id });
        return { kind: "started" as const, accountId: account.id, jobId: enqueued.jobId };
      } catch (error) {
        if (error instanceof ApiError && error.status === 409) {
          return { kind: "conflict" as const };
        }
        throw error;
      }
    })
  );

  const jobs = results
    .filter((result) => result.kind === "started")
    .map((result) => ({ accountId: result.accountId, jobId: result.jobId }));

  return {
    started: jobs.length,
    conflicts: results.filter((result) => result.kind === "conflict").length,
    jobs,
  };
}
