import { PrimaryButton, SecondaryButton } from "@web/components/Button";
import { FormErrorSummary } from "@web/components/Fields/FormErrorSummary";
import { FormRow } from "@web/components/Fields/FormRow";
import { PasswordInput } from "@web/components/Fields/PasswordInput";
import { StackedModalShell } from "@web/contexts/Settings/components/StackedModalShell";
import { type SubmitEvent, useEffect, useState } from "react";

type SecurityConfirmModalProps = {
  isOpen: boolean;
  title: string;
  description?: string;
  confirmLabel?: string;
  submitting: boolean;
  errorMessages: string[];
  onClose: () => void;
  onConfirm: (password: string) => void;
};

// Asks for the login password only. An account with multifactor already proved it at sign-in,
// and the server checks that on the session itself.
export function Confirm({
  isOpen,
  title,
  description,
  confirmLabel,
  submitting,
  errorMessages,
  onClose,
  onConfirm,
}: SecurityConfirmModalProps) {
  const [password, setPassword] = useState("");
  const [missing, setMissing] = useState(false);

  useEffect(() => {
    if (isOpen) {
      setPassword("");
      setMissing(false);
    }
  }, [isOpen]);

  const messages = missing ? ["Current password is required."] : errorMessages;

  function handleSubmit(event: SubmitEvent<HTMLFormElement>) {
    event.preventDefault();
    setMissing(!password);
    if (password) {
      onConfirm(password);
    }
  }

  return (
    <StackedModalShell
      isOpen={isOpen}
      title={title}
      description={description}
      busy={submitting}
      onClose={onClose}
      panelClassName="relative w-full max-w-md rounded-sm bg-white p-6 shadow-xl"
    >
      <form className="space-y-4" onSubmit={handleSubmit} noValidate>
        <FormErrorSummary messages={messages} />

        <FormRow label="Current Password" htmlFor="security-password">
          <PasswordInput
            id="security-password"
            value={password}
            onChange={(event) => setPassword(event.target.value)}
            disabled={submitting}
            autoComplete="current-password"
          />
        </FormRow>

        <div className="flex justify-end gap-2">
          <SecondaryButton type="button" onClick={onClose} disabled={submitting}>
            Cancel
          </SecondaryButton>
          <PrimaryButton type="submit" disabled={submitting} aria-busy={submitting}>
            {submitting ? "Saving…" : (confirmLabel ?? "Confirm")}
          </PrimaryButton>
        </div>
      </form>
    </StackedModalShell>
  );
}
