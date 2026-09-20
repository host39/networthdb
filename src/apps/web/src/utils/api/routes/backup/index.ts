import { API, backupExportStatusSchema, jobCreatedSchema } from "@ndb/platform";
import { apiBlob } from "@web/utils/api/client";
import { authedRequest, withSessionToken } from "@web/utils/api/routes/auth";
import { invalidateJobs } from "@web/utils/api/routes/jobs";
import type { JobCreatedResponse } from "@web/utils/api/routes/jobs/types";
import type { z } from "zod";

export type BackupExportStatus = z.infer<typeof backupExportStatusSchema>["data"];

export async function startExport(password: string): Promise<JobCreatedResponse> {
  const result = await authedRequest(API.backup.export, {
    method: "POST",
    body: { password },
    schema: jobCreatedSchema,
  });
  invalidateJobs();
  return result.data;
}

export async function startImport(
  file: File,
  password: string,
  loginPassword: string
): Promise<JobCreatedResponse> {
  const formData = new FormData();
  formData.append("file", file, file.name);
  formData.append("password", password);
  formData.append("loginPassword", loginPassword);
  const result = await authedRequest(API.backup.import, {
    method: "POST",
    body: formData,
    schema: jobCreatedSchema,
  });
  invalidateJobs();
  return result.data;
}

export async function fetchExportStatus(): Promise<BackupExportStatus> {
  const response = await authedRequest(API.backup.get, { schema: backupExportStatusSchema });
  return response.data;
}

export async function downloadExportFile(): Promise<Blob> {
  return withSessionToken((sessionToken) => apiBlob(API.backup.file, { sessionToken }));
}
