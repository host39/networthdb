import { API, dashboardSnapshotSchema } from "@ndb/platform";
import { authedRequest } from "@web/utils/api/routes/auth";
import type { DashboardSnapshotApi } from "@web/utils/api/routes/dashboard/types";

export async function fetchDashboard(from?: string, to?: string): Promise<DashboardSnapshotApi> {
  const response = await authedRequest(API.dashboard.get, {
    params: { from, to },
    schema: dashboardSnapshotSchema,
  });
  return response.data;
}
