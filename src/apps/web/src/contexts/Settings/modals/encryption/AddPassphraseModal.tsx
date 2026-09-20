import { PrimaryButton, SecondaryButton } from "@web/components/Button";
import { FormErrorSummary } from "@web/components/Fields/FormErrorSummary";
import { FormRow } from "@web/components/Fields/FormRow";
import { PasswordInput } from "@web/components/Fields/PasswordInput";
import { StackedModalShell } from "@web/contexts/Settings/components/StackedModalShell";
import { validatePassphrase } from "@web/utils/crypto/vault";
import { type SubmitEvent, useEffect, useState } from "react";

type AddPassphraseModalProps = {
  isOpen: boolean;
  submitting: boolean;
  errorMessages: string[];
  onClose: () => void;
  onConfirm: (passphrase: string, password: string) => void;
};

export function AddPassphraseModal({
  isOpen,
  submitting,
  errorMessages,
  onClose,
  onConfirm,
}: AddPassphraseModalProps) {
  const [passphrase, setPassphrase] = useState("");
  const [confirmation, setConfirmation] = useState("");
  const [password, setPassword] = useState("");
  const [localErrors, setLocalErrors] = useState<string[]>([]);

  useEffect(() => {
    if (isOpen) {
      setPassphrase("");
      setConfirmation("");
      setPassword("");
      setLocalErrors([]);
    }
  }, [isOpen]);

  function handleSubmit(event: SubmitEvent<HTMLFormElement>) {
    event.preventDefault();
    const invalid = validatePassphrase(passphrase, confirmation);
    if (invalid) {
      setLocalErrors([invalid]);
      return;
    }
    if (!password) {
      setLocalErrors(["Login password is required."]);
      return;
    }
    setLocalErrors([]);
    onConfirm(passphrase, password);
  }

  return (
    <StackedModalShell
      isOpen={isOpen}
      title="Vault Passphrase"
      subtitle="A passphrase that unlocks your encrypted data. It stays in your browser and is never sent to the server, so it cannot be reset for you."
      busy={submitting}
      onClose={onClose}
    >
      <form className="space-y-4" onSubmit={handleSubmit} noValidate>
        <FormErrorSummary messages={[...localErrors, ...errorMessages]} />

        <FormRow label="Vault Passphrase" htmlFor="add-passphrase" required>
          <PasswordInput
            id="add-passphrase"
            value={passphrase}
            onChange={(event) => setPassphrase(event.target.value)}
            disabled={submitting}
            autoComplete="new-password"
            revealLabel="vault passphrase"
          />
        </FormRow>
        <FormRow label="Confirm Passphrase" htmlFor="add-passphrase-confirm" required>
          <PasswordInput
            id="add-passphrase-confirm"
            value={confirmation}
            onChange={(event) => setConfirmation(event.target.value)}
            disabled={submitting}
            autoComplete="new-password"
            revealLabel="confirmed passphrase"
          />
        </FormRow>
        <FormRow label="Login Password" htmlFor="add-passphrase-password" required>
          <PasswordInput
            id="add-passphrase-password"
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
            {submitting ? "Adding…" : "Add key"}
          </PrimaryButton>
        </div>
      </form>
    </StackedModalShell>
  );
}
