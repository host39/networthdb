import type { JobStatus } from "@web/utils/api/routes/jobs/types";

export const STATUS_LABELS: Record<JobStatus, string> = {
  queued: "Queued",
  running: "Running",
  completed: "Completed",
  failed: "Failed",
  cancelled: "Cancelled",
};

const TYPE_LABELS: Record<string, string> = {
  sync: "Sync",
  upload: "Upload",
  backup_export: "Backup export",
  backup_import: "Backup import",
  rules_apply: "Apply rules",
};

export function jobTypeLabel(stage: string): string {
  return TYPE_LABELS[stage] ?? stage;
}
