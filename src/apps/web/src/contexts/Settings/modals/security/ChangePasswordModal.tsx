import { PrimaryButton, SecondaryButton } from "@web/components/Button";
import { FormErrorSummary } from "@web/components/Fields/FormErrorSummary";
import { FormRow } from "@web/components/Fields/FormRow";
import { PasswordInput } from "@web/components/Fields/PasswordInput";
import { useAuth } from "@web/contexts/Auth/Context";
import { useNotifications } from "@web/contexts/Notifications/Context";
import { StackedModalShell } from "@web/contexts/Settings/components/StackedModalShell";
import { patchMeWithToken, withSessionToken } from "@web/utils/api/routes/auth";
import { ApiError } from "@web/utils/api/types";
import { errorMessage } from "@web/utils/errors";
import { type SubmitEvent, useEffect, useState } from "react";

type ChangePasswordModalProps = {
  isOpen: boolean;
  onClose: () => void;
};

function validateChangePasswordForm(
  password: string,
  newPassword: string,
  confirmNewPassword: string
): string | null {
  if (!password) {
    return "Current password is required.";
  }
  if (!newPassword) {
    return "New password is required.";
  }
  if (newPassword !== confirmNewPassword) {
    return "New passwords do not match.";
  }
  return null;
}

export function ChangePasswordModal({ isOpen, onClose }: ChangePasswordModalProps) {
  const { completeLogin } = useAuth();
  const { pushNotification } = useNotifications();

  const [password, setPassword] = useState("");
  const [newPassword, setNewPassword] = useState("");
  const [confirmNewPassword, setConfirmNewPassword] = useState("");
  const [submitting, setSubmitting] = useState(false);
  const [errorMessages, setErrorMessages] = useState<string[]>([]);

  useEffect(() => {
    if (isOpen) {
      setPassword("");
      setNewPassword("");
      setConfirmNewPassword("");
      setErrorMessages([]);
      setSubmitting(false);
    }
  }, [isOpen]);

  async function handleSubmit(event: SubmitEvent<HTMLFormElement>) {
    event.preventDefault();
    setErrorMessages([]);

    const validationError = validateChangePasswordForm(password, newPassword, confirmNewPassword);
    if (validationError) {
      setErrorMessages([validationError]);
      return;
    }

    setSubmitting(true);
    try {
      // The vault is keyed by its own passphrase, so a password change leaves it untouched.
      const tokens = await withSessionToken((sessionToken) =>
        patchMeWithToken(sessionToken, { currentPassword: password, newPassword })
      );
      if (!tokens) {
        throw new Error("Password change did not return a session.");
      }
      await completeLogin(tokens);
      pushNotification("Password Updated", "success");
      onClose();
    } catch (error) {
      if (error instanceof ApiError && error.status === 401) {
        setErrorMessages(["Current password is incorrect"]);
        return;
      }
      setErrorMessages([errorMessage(error, "Could not change your password. Please try again.")]);
    } finally {
      setSubmitting(false);
    }
  }

  return (
    <StackedModalShell
      isOpen={isOpen}
      title="Change Password"
      busy={submitting}
      onClose={onClose}
      subtitle="Enter your current password and choose a new one."
      panelClassName="relative w-full max-w-md rounded-sm bg-white p-6 shadow-xl"
    >
      <form className="space-y-4" onSubmit={handleSubmit} noValidate>
        <FormErrorSummary messages={errorMessages} />

        <FormRow label="Current Password" htmlFor="change-password-current" required>
          <PasswordInput
            id="change-password-current"
            value={password}
            onChange={(event) => setPassword(event.target.value)}
            disabled={submitting}
            autoComplete="current-password"
          />
        </FormRow>
        <FormRow label="New Password" htmlFor="change-password-new" required>
          <PasswordInput
            encryptionKind="server_hashed"
            id="change-password-new"
            value={newPassword}
            onChange={(event) => setNewPassword(event.target.value)}
            disabled={submitting}
            autoComplete="new-password"
            revealLabel="new password"
          />
        </FormRow>
        <FormRow label="Confirm Password" htmlFor="change-password-confirm" required>
          <PasswordInput
            id="change-password-confirm"
            value={confirmNewPassword}
            onChange={(event) => setConfirmNewPassword(event.target.value)}
            disabled={submitting}
            autoComplete="new-password"
            revealLabel="confirmed password"
          />
        </FormRow>

        <div className="flex justify-end gap-2">
          <SecondaryButton type="button" onClick={onClose} disabled={submitting}>
            Cancel
          </SecondaryButton>
          <PrimaryButton type="submit" disabled={submitting} aria-busy={submitting}>
            {submitting ? "Saving…" : "Change Password"}
          </PrimaryButton>
        </div>
      </form>
    </StackedModalShell>
  );
}
