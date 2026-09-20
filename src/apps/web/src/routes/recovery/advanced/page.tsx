import type { AdvancedRecoveryContextApi } from "@ndb/platform";
import { LoginCard } from "@web/components/Auth/LoginCard";
import { PrimaryButton } from "@web/components/Button";
import { FormErrorSummary } from "@web/components/Fields/FormErrorSummary";
import { FormRow } from "@web/components/Fields/FormRow";
import { PasswordInput } from "@web/components/Fields/PasswordInput";
import { PageTitle } from "@web/components/Layout/PageTitle";
import { path } from "@web/router/routes";
import {
  clearRecoveryToken,
  collectRecoveryPasskey,
  completeAdvancedRecovery,
  readAdvancedRecoveryContext,
  readRecoveryToken,
} from "@web/utils/api/routes/auth/recovery";
import { phraseVerifier } from "@web/utils/crypto/vault";
import { errorMessage } from "@web/utils/errors";
import { type SubmitEvent, useEffect, useMemo, useState } from "react";
import { Link, useNavigate } from "react-router-dom";

function InvalidRecoveryLinkView() {
  return (
    <div className="mx-auto w-full max-w-3xl space-y-4">
      <PageTitle page="Advanced Recovery" />
      <LoginCard size="content">
        <div className="flex min-h-0 flex-1 flex-col justify-center gap-4">
          <h1 className="text-base font-semibold text-slate-900">Invalid recovery link</h1>
          <p className="text-sm text-slate-600">
            This advanced recovery link is missing or invalid. Request a new recovery email to
            continue.
          </p>
          <Link
            to={path.recovery.request}
            className="text-sm font-medium text-[#1a5fb4] hover:text-[#1557a0]"
          >
            Request recovery email
          </Link>
        </div>
      </LoginCard>
    </div>
  );
}

function RecoveryAdvancedLoadingView() {
  return (
    <div className="mx-auto w-full max-w-3xl space-y-4">
      <PageTitle page="Advanced Recovery" />
      <LoginCard size="content">
        <div className="flex min-h-0 flex-1 flex-col items-center justify-center">
          <p className="text-slate-600">Loading recovery details…</p>
        </div>
      </LoginCard>
    </div>
  );
}

type Method = "recovery_phrase" | "webauthn_prf";

function RecoveryCompletedView({
  method,
  onGoToLogin,
}: {
  method: Method;
  onGoToLogin: () => void;
}) {
  return (
    <div className="flex min-h-0 flex-1 flex-col justify-center gap-4">
      <h1 className="text-base font-semibold text-slate-900">Account recovered</h1>
      <p className="text-sm text-slate-600">
        {method === "webauthn_prf"
          ? "Your password was reset. The passkey you just used still works for sign-in and for your vault; every other sign-in factor was removed."
          : "Your password was reset and multi-factor sign-in was cleared. Sign in with your new password; your vault passphrase and recovery phrase are unchanged."}
      </p>
      <PrimaryButton type="button" onClick={onGoToLogin}>
        Go to login
      </PrimaryButton>
    </div>
  );
}

function NoRecoveryMethodView() {
  return (
    <div className="flex min-h-0 flex-1 flex-col justify-center gap-4">
      <h1 className="text-base font-semibold text-slate-900">Recovery is not available</h1>
      <p className="text-sm text-slate-600">
        This account has no recovery phrase and no passkey linked to its vault, so there is nothing
        to confirm your identity with.
      </p>
      <Link
        to={path.recovery.request}
        className="text-sm font-medium text-[#1a5fb4] hover:text-[#1557a0]"
      >
        Request another recovery email
      </Link>
    </div>
  );
}

type RecoveryFormProps = {
  method: Method;
  /** Set when the account offers the other method too. */
  onSwitchMethod?: () => void;
  recoveryPhrase: string;
  setRecoveryPhrase: (value: string) => void;
  newPassword: string;
  setNewPassword: (value: string) => void;
  confirmPassword: string;
  setConfirmPassword: (value: string) => void;
  submitting: boolean;
  onSubmit: (event: SubmitEvent<HTMLFormElement>) => void;
};

function RecoveryAdvancedForm({
  method,
  onSwitchMethod,
  recoveryPhrase,
  setRecoveryPhrase,
  newPassword,
  setNewPassword,
  confirmPassword,
  setConfirmPassword,
  submitting,
  onSubmit,
}: RecoveryFormProps) {
  return (
    <form className="flex min-h-0 flex-1 flex-col gap-5" onSubmit={onSubmit} noValidate>
      <div>
        <h1 className="text-base font-semibold text-slate-900">Advanced account recovery</h1>
        <p className="mt-1 text-sm text-slate-600">
          {method === "webauthn_prf"
            ? "Choose a new login password. When you continue, your browser asks for a passkey linked to your vault to confirm it is you."
            : "Confirm it is you with a recovery phrase, then choose a new login password. The phrase itself never leaves this browser."}
        </p>
        {onSwitchMethod ? (
          <button
            type="button"
            className="mt-2 text-sm font-medium text-[#1a5fb4] hover:text-[#1557a0]"
            onClick={onSwitchMethod}
            disabled={submitting}
          >
            {method === "webauthn_prf" ? "Use a recovery phrase instead" : "Use a passkey instead"}
          </button>
        ) : null}
      </div>

      {method === "recovery_phrase" ? (
        <FormRow
          label="Recovery Phrase"
          htmlFor="advanced-recovery-phrase"
          required
          info="Enter the 12-word recovery phrase you saved when you created this vault key."
          infoAriaLabel="Recovery phrase help"
        >
          <textarea
            id="advanced-recovery-phrase"
            name="recovery-phrase"
            rows={3}
            value={recoveryPhrase}
            onChange={(event) => setRecoveryPhrase(event.target.value)}
            disabled={submitting}
            className="form-input min-h-24 resize-y"
            autoComplete="off"
            spellCheck={false}
          />
        </FormRow>
      ) : null}

      <FormRow label="New Password" htmlFor="advanced-new-password" required>
        <PasswordInput
          id="advanced-new-password"
          name="new-password"
          autoComplete="new-password"
          value={newPassword}
          onChange={(event) => setNewPassword(event.target.value)}
          disabled={submitting}
        />
      </FormRow>

      <FormRow label="Confirm Password" htmlFor="advanced-confirm-password" required>
        <PasswordInput
          id="advanced-confirm-password"
          name="confirm-password"
          autoComplete="new-password"
          value={confirmPassword}
          onChange={(event) => setConfirmPassword(event.target.value)}
          disabled={submitting}
        />
      </FormRow>

      <div className="mt-auto flex justify-end pt-1">
        <PrimaryButton type="submit" disabled={submitting} aria-busy={submitting}>
          {submitting ? "Recovering…" : "Complete Recovery"}
        </PrimaryButton>
      </div>
    </form>
  );
}

function validateRecoverySubmit(input: {
  method: Method;
  newPassword: string;
  confirmPassword: string;
  recoveryPhrase: string;
}): string[] {
  if (!input.newPassword) {
    return ["New password is required."];
  }
  if (input.newPassword !== input.confirmPassword) {
    return ["Passwords do not match."];
  }
  if (input.method === "recovery_phrase" && !input.recoveryPhrase.trim()) {
    return ["Recovery phrase is required."];
  }
  return [];
}

async function submitAdvancedRecovery(input: {
  method: Method;
  token: string;
  context: AdvancedRecoveryContextApi;
  newPassword: string;
  recoveryPhrase: string;
}): Promise<void> {
  if (input.method === "webauthn_prf") {
    await completeAdvancedRecovery({
      token: input.token,
      newPassword: input.newPassword,
      ...(await collectRecoveryPasskey(input.token)),
    });
    return;
  }

  const verifier = await phraseVerifier(input.context.vaultSlots, input.recoveryPhrase.trim());
  if (!verifier) {
    throw new Error("That recovery phrase does not match this account.");
  }

  await completeAdvancedRecovery({
    token: input.token,
    newPassword: input.newPassword,
    phraseVerifier: verifier,
  });
}

export default function RecoveryAdvancedPage() {
  const navigate = useNavigate();
  const token = useMemo(() => readRecoveryToken(), []);
  // Undefined while loading; null when the link was already used or has expired.
  const [context, setContext] = useState<AdvancedRecoveryContextApi | null | undefined>(undefined);
  const [recoveryPhrase, setRecoveryPhrase] = useState("");
  const [newPassword, setNewPassword] = useState("");
  const [confirmPassword, setConfirmPassword] = useState("");
  const [submitting, setSubmitting] = useState(false);
  const [errorMessages, setErrorMessages] = useState<string[]>([]);
  const [completed, setCompleted] = useState(false);
  const [preferPasskey, setPreferPasskey] = useState(false);

  useEffect(() => {
    if (!token) {
      return;
    }

    let cancelled = false;
    void readAdvancedRecoveryContext(token)
      .catch(() => null)
      .then((loaded) => {
        if (!cancelled) {
          setContext(loaded);
        }
      });

    return () => {
      cancelled = true;
    };
  }, [token]);

  if (!token || context === null) {
    return <InvalidRecoveryLinkView />;
  }
  if (context === undefined) {
    return <RecoveryAdvancedLoadingView />;
  }

  const recoveryToken = token;
  const recoveryContext = context;

  const offered = context.vaultRecoveryMethods;
  const hasPhrase = offered.includes("recovery_phrase");
  const hasPasskey = offered.includes("webauthn_prf");
  const method: Method =
    hasPasskey && (preferPasskey || !hasPhrase) ? "webauthn_prf" : "recovery_phrase";

  async function handleSubmit(event: SubmitEvent<HTMLFormElement>) {
    event.preventDefault();
    setErrorMessages([]);

    const validationErrors = validateRecoverySubmit({
      method,
      newPassword,
      confirmPassword,
      recoveryPhrase,
    });
    if (validationErrors.length > 0) {
      setErrorMessages(validationErrors);
      return;
    }

    setSubmitting(true);
    try {
      await submitAdvancedRecovery({
        method,
        token: recoveryToken,
        context: recoveryContext,
        newPassword,
        recoveryPhrase,
      });
      clearRecoveryToken();
      setCompleted(true);
    } catch (error) {
      const cancelled = error instanceof Error && error.name === "NotAllowedError";
      setErrorMessages([
        cancelled
          ? "The passkey prompt was cancelled."
          : errorMessage(error, "Could not complete advanced recovery. Please try again."),
      ]);
    } finally {
      setSubmitting(false);
    }
  }

  return (
    <div className="mx-auto w-full max-w-3xl space-y-4">
      <PageTitle page="Advanced Recovery" />

      {errorMessages.length > 0 ? <FormErrorSummary title="" messages={errorMessages} /> : null}

      <LoginCard size="content">
        {completed ? (
          <RecoveryCompletedView
            method={method}
            onGoToLogin={() => {
              navigate(path.login, { replace: true });
            }}
          />
        ) : !hasPhrase && !hasPasskey ? (
          <NoRecoveryMethodView />
        ) : (
          <RecoveryAdvancedForm
            method={method}
            onSwitchMethod={
              hasPhrase && hasPasskey ? () => setPreferPasskey((current) => !current) : undefined
            }
            recoveryPhrase={recoveryPhrase}
            setRecoveryPhrase={setRecoveryPhrase}
            newPassword={newPassword}
            setNewPassword={setNewPassword}
            confirmPassword={confirmPassword}
            setConfirmPassword={setConfirmPassword}
            submitting={submitting}
            onSubmit={handleSubmit}
          />
        )}
      </LoginCard>
    </div>
  );
}
