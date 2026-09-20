import { MfaVerifyActions } from "@web/components/Auth/MfaVerifyActions";
import { SecondaryButton } from "@web/components/Button";
import { FormErrorSummary } from "@web/components/Fields/FormErrorSummary";
import { FormRow } from "@web/components/Fields/FormRow";
import { PasswordInput } from "@web/components/Fields/PasswordInput";
import { useAuth } from "@web/contexts/Auth/Context";
import { generateRecoveryPhrase, validatePassphrase } from "@web/utils/crypto/vault";
import { errorMessage } from "@web/utils/errors";
import { type SubmitEvent, useState } from "react";

type VaultSetupFlowProps = {
  onComplete: () => void;
};

export function VaultSetupFlow({ onComplete }: VaultSetupFlowProps) {
  const { completeVaultSetup } = useAuth();
  const [step, setStep] = useState<"passphrase" | "phrase">("passphrase");
  const [passphrase, setPassphrase] = useState("");
  const [confirmation, setConfirmation] = useState("");
  // Generated once per setup, so going back and forth shows the same words.
  const [recoveryPhrase] = useState(generateRecoveryPhrase);
  const [saved, setSaved] = useState(false);
  const [submitting, setSubmitting] = useState(false);
  const [errorMessages, setErrorMessages] = useState<string[]>([]);

  function handlePassphrase(event: SubmitEvent<HTMLFormElement>) {
    event.preventDefault();
    const invalid = validatePassphrase(passphrase, confirmation);
    setErrorMessages(invalid ? [invalid] : []);
    if (!invalid) {
      setStep("phrase");
    }
  }

  async function handleCreate(event: SubmitEvent<HTMLFormElement>) {
    event.preventDefault();
    if (!saved) {
      setErrorMessages(["Confirm that you have saved the recovery phrase."]);
      return;
    }

    setSubmitting(true);
    setErrorMessages([]);
    try {
      await completeVaultSetup(passphrase, recoveryPhrase);
      onComplete();
    } catch (error) {
      setErrorMessages([errorMessage(error, "Could not set up your encryption vault. Try again.")]);
    } finally {
      setSubmitting(false);
    }
  }

  async function copyPhrase() {
    try {
      await navigator.clipboard.writeText(recoveryPhrase);
    } catch {
      setErrorMessages(["Could not copy to clipboard."]);
    }
  }

  if (step === "passphrase") {
    return (
      <div className="flex min-h-0 flex-1 flex-col gap-4">
        <div>
          <h2 className="text-base font-semibold text-slate-900">Set Up Encryption</h2>
          <p className="mt-1 text-sm text-slate-600">
            Choose a vault passphrase. It encrypts your sensitive fields in this browser and is
            never sent to the server, so nobody can reset it for you.
          </p>
        </div>

        {errorMessages.length > 0 ? <FormErrorSummary title="" messages={errorMessages} /> : null}

        <form className="flex min-h-0 flex-1 flex-col gap-4" onSubmit={handlePassphrase} noValidate>
          <FormRow label="Vault Passphrase" htmlFor="vault-setup-passphrase" required>
            <PasswordInput
              id="vault-setup-passphrase"
              name="vault-setup-passphrase"
              autoComplete="new-password"
              revealLabel="vault passphrase"
              value={passphrase}
              onChange={(event) => setPassphrase(event.target.value)}
            />
          </FormRow>
          <FormRow label="Confirm Passphrase" htmlFor="vault-setup-confirm" required>
            <PasswordInput
              id="vault-setup-confirm"
              name="vault-setup-confirm"
              autoComplete="new-password"
              revealLabel="confirmed passphrase"
              value={confirmation}
              onChange={(event) => setConfirmation(event.target.value)}
            />
          </FormRow>
          <MfaVerifyActions primary={{ label: "Continue" }} />
        </form>
      </div>
    );
  }

  return (
    <div className="flex min-h-0 flex-1 flex-col gap-4">
      <div>
        <h2 className="text-base font-semibold text-slate-900">Save Your Recovery Phrase</h2>
        <p className="mt-1 text-sm text-slate-600">
          These 12 words unlock your encrypted data if you forget your passphrase, and prove it is
          you if you ever need to recover your account. They are not stored anywhere else.
        </p>
      </div>

      {errorMessages.length > 0 ? <FormErrorSummary title="" messages={errorMessages} /> : null}

      <form className="flex min-h-0 flex-1 flex-col gap-4" onSubmit={handleCreate} noValidate>
        <p className="text-sm text-red-700" role="alert">
          This phrase will not be shown again.
        </p>
        <div className="rounded-sm border border-slate-200 bg-slate-50 p-3 font-mono text-sm leading-relaxed text-slate-900">
          {recoveryPhrase}
        </div>
        <div>
          <SecondaryButton type="button" onClick={() => void copyPhrase()}>
            Copy to clipboard
          </SecondaryButton>
        </div>
        <label className="flex items-start gap-2 text-sm text-slate-700">
          <input
            type="checkbox"
            checked={saved}
            onChange={(event) => setSaved(event.target.checked)}
            disabled={submitting}
            className="mt-0.5"
          />
          I have saved this recovery phrase in a safe place.
        </label>
        <MfaVerifyActions
          onBack={() => setStep("passphrase")}
          backDisabled={submitting}
          primary={{ label: "Create Vault", submittingLabel: "Setting up…", submitting }}
        />
      </form>
    </div>
  );
}
