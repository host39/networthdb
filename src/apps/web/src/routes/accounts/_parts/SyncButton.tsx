import { PrimaryButton, SecondaryButton } from "@web/components/Button";
import { ConfirmDialog } from "@web/components/Modal/ConfirmDialog";
import { type NotificationVariant, useNotifications } from "@web/contexts/Notifications/Context";
import { useSubmit } from "@web/hooks/submit";
import { runEnqueueJob } from "@web/utils/api/helpers";
import { invalidateJobs } from "@web/utils/api/routes/jobs";
import {
  enqueueAllAccountsSyncs,
  enqueueStatementSync,
} from "@web/utils/api/routes/statements/sync";
import { ApiError } from "@web/utils/api/types";
import { errorMessage } from "@web/utils/errors";
import {
  completeStatementJob,
  completeStatementJobInBackground,
  extractEnqueuedJobId,
} from "@web/utils/transactions";
import { useState } from "react";
import { FaSync } from "react-icons/fa";

type PushNotification = (message: string, variant?: NotificationVariant) => void;

const FORCE_SYNC_CONFIRM =
  "This removes local statement files and metadata for this account, then searches mail from the account opening date.";

function notifyBulkSyncOutcome(options: {
  started: number;
  conflicts: number;
  jobs: Array<{ jobId: string }>;
  emptyLabel: string;
  pushNotification: PushNotification;
}): void {
  const { started, conflicts, jobs, emptyLabel, pushNotification } = options;
  if (started > 0) {
    pushNotification("Your sync job is in progress.");
    invalidateJobs();
    for (const job of jobs) {
      completeStatementJobInBackground(job.jobId);
    }
    return;
  }
  if (conflicts > 0) {
    pushNotification("A sync job is already running.", "warning");
    return;
  }
  pushNotification(`No ${emptyLabel} to sync.`, "warning");
}

function notifyBulkSyncError(error: unknown, pushNotification: PushNotification): void {
  if (error instanceof ApiError && error.status === 409) {
    pushNotification("A sync job is already running.", "warning");
    return;
  }
  pushNotification(errorMessage(error, "Sync failed"), "error");
}

type SyncButtonProps =
  | { scope: "all_accounts" }
  | {
      scope: "account";
      accountId: string;
      onSyncSettled?: () => void;
      variant?: "normal" | "forced";
    };

export function SyncButton(props: SyncButtonProps) {
  const [confirming, setConfirming] = useState(false);
  const { pushNotification } = useNotifications();
  const { isSubmitting, run } = useSubmit();
  const forced = props.scope === "account" && props.variant === "forced";

  async function handleSyncAllAccounts(): Promise<void> {
    try {
      const { started, conflicts, jobs } = await enqueueAllAccountsSyncs();
      notifyBulkSyncOutcome({
        started,
        conflicts,
        jobs,
        emptyLabel: "accounts",
        pushNotification,
      });
    } catch (error) {
      notifyBulkSyncError(error, pushNotification);
    }
  }

  async function handleAccountSync(accountId: string, onSyncSettled?: () => void): Promise<void> {
    const enqueued = await runEnqueueJob({
      action: () => enqueueStatementSync({ accountId, force: forced || undefined }),
      pushNotification,
      successMessage: forced
        ? "Your forced sync job is in progress."
        : "Your sync job is in progress.",
      conflictMessage: "A sync job is already running.",
      failureFallback: forced ? "Forced sync failed" : "Sync failed",
    });
    const jobId = extractEnqueuedJobId(enqueued);
    if (!jobId) {
      return;
    }
    try {
      await completeStatementJob(jobId, onSyncSettled);
    } catch (error) {
      pushNotification(
        errorMessage(error, "Sync finished but the job did not complete."),
        "warning"
      );
      onSyncSettled?.();
    }
  }

  const onClick = () => {
    if (props.scope === "all_accounts") {
      void run(() => handleSyncAllAccounts());
      return;
    }
    if (forced) {
      setConfirming(true);
      return;
    }
    void run(() => handleAccountSync(props.accountId, props.onSyncSettled));
  };

  if (forced) {
    return (
      <>
        <SecondaryButton onClick={onClick} aria-busy={isSubmitting} disabled={isSubmitting}>
          <FaSync aria-hidden />
          Sync (Forced)
        </SecondaryButton>
        <ConfirmDialog
          open={confirming}
          title="Force Sync"
          message={FORCE_SYNC_CONFIRM}
          confirmLabel="Sync"
          tone="danger"
          onConfirm={() => {
            setConfirming(false);
            void run(() => handleAccountSync(props.accountId, props.onSyncSettled));
          }}
          onCancel={() => setConfirming(false)}
        />
      </>
    );
  }

  return (
    <PrimaryButton onClick={onClick} aria-busy={isSubmitting}>
      <FaSync aria-hidden />
      Sync
    </PrimaryButton>
  );
}
