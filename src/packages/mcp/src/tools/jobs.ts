import type { SessionStore } from "@mcp/auth/session-store";
import type { McpToolDefinition } from "@mcp/helpers";
import { appendQuery, bindMethod } from "@mcp/tools/helpers";
import { emptyArgsSchema } from "@mcp/tools/schema";
import { catalogEntry } from "@mcp/tools/schema/inventory";
import { isActiveJobStatus } from "@ndb/core";
import { API, apiPath } from "@ndb/platform";
import { z } from "zod";

const DEFAULT_POLL_MS = 1000;
const DEFAULT_TIMEOUT_MS = 10 * 60 * 1000;

const jobsIdSchema = z.object({
  id: z.string().uuid(),
});

const jobsCancelSchema = z.object({
  id: z.string().uuid().optional(),
});

const jobsWaitSchema = z.object({
  id: z.string().uuid(),
  timeout_ms: z.number().int().positive().optional(),
});

type JobRecord = {
  status: string;
};

function sleep(ms: number): Promise<void> {
  return new Promise((resolve) => {
    setTimeout(resolve, ms);
  });
}

export function createJobTools(session: SessionStore): McpToolDefinition[] {
  return [
    bindMethod({
      session,
      catalog: catalogEntry("jobs_list"),
      schema: emptyArgsSchema,
      invoke: async () => {
        return session.getJson(API.jobs.list);
      },
    }),
    bindMethod({
      session,
      catalog: catalogEntry("jobs_get"),
      schema: jobsIdSchema,
      invoke: async (input) => {
        return session.getJson(apiPath(API.jobs.get, { jobId: input.id }));
      },
    }),
    bindMethod({
      session,
      catalog: catalogEntry("jobs_cancel"),
      schema: jobsCancelSchema,
      invoke: async (input) => {
        const path = appendQuery(API.jobs.cancel, {
          jobId: input.id,
        });
        return session.requestJson("POST", path);
      },
    }),
    bindMethod({
      session,
      catalog: catalogEntry("jobs_wait"),
      schema: jobsWaitSchema,
      invoke: async (input) => {
        const timeoutMs = input.timeout_ms ?? DEFAULT_TIMEOUT_MS;
        const deadline = Date.now() + timeoutMs;
        const path = apiPath(API.jobs.get, { jobId: input.id });

        while (Date.now() < deadline) {
          const job = await session.getJson<JobRecord>(path);
          if (!isActiveJobStatus(job.status)) {
            return job;
          }
          await sleep(DEFAULT_POLL_MS);
        }

        throw new Error("mcp.jobs.wait.timeout");
      },
    }),
  ];
}
