import { LoginCard, LoginCardSkeleton } from "@web/components/Auth/LoginCard";
import { MfaEnrollFlow } from "@web/components/Auth/MfaEnrollFlow";
import { type MfaVerifyComplete, MfaVerifyFlow } from "@web/components/Auth/MfaVerifyFlow";
import { VaultSetupFlow } from "@web/components/Auth/VaultSetupFlow";
import { VaultUnlockFlow } from "@web/components/Auth/VaultUnlockFlow";
import { CalloutSummary } from "@web/components/Badge/CalloutSummary";
import { PrimaryButton } from "@web/components/Button";
import { FormErrorSummary } from "@web/components/Fields/FormErrorSummary";
import { FormRow } from "@web/components/Fields/FormRow";
import { PasswordInput } from "@web/components/Fields/PasswordInput";
import { PageTitle } from "@web/components/Layout/PageTitle";
import { useAuth } from "@web/contexts/Auth/Context";
import { type LoginNotice, takeLoginNotice } from "@web/contexts/Auth/storage";
import { useNotifications } from "@web/contexts/Notifications/Context";
import { path } from "@web/router/routes";
import type { TokenPair } from "@web/utils/api/routes/auth/types";
import { ApiError } from "@web/utils/api/types";
import { listUnlockMethods } from "@web/utils/crypto/vault";
import { errorMessage } from "@web/utils/errors";
import { type ReactNode, type SubmitEvent, useCallback, useEffect, useMemo, useState } from "react";
import { Link, type Location, useLocation, useNavigate } from "react-router-dom";

type LoginLocationState = {
  from?: { pathname?: string };
};

type LoginStep =
  | { kind: "credentials" }
  | { kind: "enroll"; multifactorToken: string; methods: string[] }
  | { kind: "verify"; multifactorToken: string; methods: string[] };

const MFA_ENROLLMENT_SUCCESS_MESSAGE =
  "Multi-factor authentication is enabled. Sign in again to continue.";

const NOTICES: Record<LoginNotice, string> = {
  mfa_changed: "Your multi-factor sign-in settings changed. Sign in again to continue.",
  recovery_codes: "Recovery codes were generated. Sign in again to continue.",
  session_ended: "Your session ended. Sign in again to continue.",
};

function getPostLoginPath(location: Location): string {
  return (location.state as LoginLocationState | null)?.from?.pathname ?? path.home;
}

type CredentialsLoginFormProps = {
  username: string;
  password: string;
  submitting: boolean;
  onUsernameChange: (value: string) => void;
  onPasswordChange: (value: string) => void;
  onSubmit: (event: SubmitEvent<HTMLFormElement>) => void;
};

function CredentialsLoginForm({
  username,
  password,
  submitting,
  onUsernameChange,
  onPasswordChange,
  onSubmit,
}: CredentialsLoginFormProps) {
  return (
    <div className="flex min-h-0 flex-1 flex-col justify-center">
      <form className="space-y-5" onSubmit={onSubmit} noValidate>
        <FormRow label="Username" htmlFor="login-username" required>
          <input
            id="login-username"
            type="text"
            name="username"
            autoComplete="username"
            value={username}
            onChange={(event) => onUsernameChange(event.target.value)}
            disabled={submitting}
            className="form-input"
          />
        </FormRow>

        <FormRow label="Password" htmlFor="login-password" required>
          <PasswordInput
            id="login-password"
            name="password"
            autoComplete="current-password"
            value={password}
            onChange={(event) => onPasswordChange(event.target.value)}
            disabled={submitting}
          />
        </FormRow>

        <p className="text-right text-sm">
          <Link
            to={path.recovery.request}
            className="font-medium text-[#1a5fb4] hover:text-[#1557a0]"
          >
            Forgot password?
          </Link>
        </p>

        <div className="pt-1 [&_button]:flex [&_button]:w-full [&_button]:justify-center">
          <PrimaryButton type="submit" disabled={submitting} aria-busy={submitting}>
            {submitting ? "Logging in…" : "Login"}
          </PrimaryButton>
        </div>
      </form>
    </div>
  );
}

export default function LoginPage() {
  const { status, vaultStatus, vaultSetupInProgress, me, login, logout, completeLogin } = useAuth();
  const { pushNotification } = useNotifications();
  const navigate = useNavigate();
  const location = useLocation();
  const [username, setUsername] = useState("");
  const [password, setPassword] = useState("");
  const [submitting, setSubmitting] = useState(false);
  const [errorMessages, setErrorMessages] = useState<string[]>([]);
  const [step, setStep] = useState<LoginStep>({ kind: "credentials" });

  // Why the user landed here. Kept on the card until they sign in, not as a toast: a toast is
  // easily gone by the time the reloaded page is looked at.
  const [notice, setNotice] = useState<LoginNotice | null>(null);
  useEffect(() => {
    const taken = takeLoginNotice();
    if (taken) {
      setNotice(taken);
    }
  }, []);

  useEffect(() => {
    if (status !== "authenticated" || vaultStatus !== "unlocked") {
      return;
    }
    navigate(getPostLoginPath(location), { replace: true });
  }, [location, navigate, status, vaultStatus]);

  const mfaBearerToken = useMemo(() => {
    if (step.kind === "enroll" || step.kind === "verify") {
      return step.multifactorToken;
    }
    return null;
  }, [step]);

  const getMfaBearerToken = useCallback(async () => {
    if (!mfaBearerToken) {
      throw new Error("MFA session expired.");
    }
    return mfaBearerToken;
  }, [mfaBearerToken]);

  const finishingSignIn = status === "authenticated" && vaultSetupInProgress;
  const showVaultUnlock =
    status === "authenticated" && vaultStatus === "locked" && !vaultSetupInProgress && me !== null;
  const showVaultSetup =
    status === "authenticated" && vaultStatus === "none" && !vaultSetupInProgress && me !== null;
  const cardSize =
    step.kind === "credentials" && !showVaultUnlock && !showVaultSetup ? "fixed" : "content";

  if (status === "loading") {
    return <LoginCardSkeleton />;
  }

  function resetToCredentials(options?: { clearPassword?: boolean }) {
    setStep({ kind: "credentials" });
    if (options?.clearPassword) {
      setPassword("");
    }
    setErrorMessages([]);
  }

  async function finishAuth(result: MfaVerifyComplete) {
    setSubmitting(true);
    try {
      await completeLogin(result.tokens, { webauthn: result.webauthn });
      // Signed in: the multifactor step is over, whatever the vault still needs.
      setStep({ kind: "credentials" });
      setErrorMessages([]);
    } catch (error) {
      setErrorMessages([errorMessage(error, "Could not complete sign-in. Please try again.")]);
    } finally {
      setSubmitting(false);
    }
  }

  async function handleEnrollmentComplete(tokens: TokenPair | null) {
    if (tokens) {
      await finishAuth({ tokens });
      pushNotification("Multi-factor authentication is enabled.", "success");
      return;
    }
    resetToCredentials({ clearPassword: true });
    pushNotification(MFA_ENROLLMENT_SUCCESS_MESSAGE, "success");
  }

  async function handleSubmit(event: SubmitEvent<HTMLFormElement>) {
    event.preventDefault();
    setErrorMessages([]);

    const trimmedUsername = username.trim();
    if (!trimmedUsername || !password) {
      setErrorMessages(["Username and password are required."]);
      return;
    }

    setSubmitting(true);
    try {
      const result = await login(trimmedUsername, password);
      if (result.kind === "multifactor_enrollment_required") {
        setErrorMessages([]);
        setStep({
          kind: "enroll",
          multifactorToken: result.multifactorToken,
          methods: result.methods,
        });
        return;
      }
      if (result.kind === "multifactor_required") {
        setErrorMessages([]);
        setStep({
          kind: "verify",
          multifactorToken: result.multifactorToken,
          methods: result.methods,
        });
        return;
      }
    } catch (error) {
      if (error instanceof ApiError && error.status === 401) {
        setErrorMessages(["Invalid username or password."]);
        return;
      }
      setErrorMessages([errorMessage(error, "Could not sign in. Please try again.")]);
    } finally {
      setSubmitting(false);
    }
  }

  function renderStep(): ReactNode {
    if (finishingSignIn) {
      return (
        <div className="flex min-h-0 flex-1 flex-col items-center justify-center">
          <p className="text-slate-600">Finishing sign-in…</p>
        </div>
      );
    }
    if (showVaultSetup) {
      return <VaultSetupFlow onComplete={() => setErrorMessages([])} />;
    }
    if (showVaultUnlock && me) {
      return (
        <VaultUnlockFlow
          methods={listUnlockMethods(me.vaultSlots)}
          me={me}
          onComplete={() => setErrorMessages([])}
        />
      );
    }
    if (step.kind === "enroll") {
      return (
        <div className="flex min-h-0 flex-1 flex-col">
          <MfaEnrollFlow
            methods={step.methods}
            getBearerToken={getMfaBearerToken}
            onComplete={(tokens) => void handleEnrollmentComplete(tokens)}
            onCancel={() => resetToCredentials()}
          />
        </div>
      );
    }
    if (step.kind === "verify") {
      return (
        <MfaVerifyFlow
          methods={step.methods}
          getBearerToken={getMfaBearerToken}
          onComplete={(result) => void finishAuth(result)}
          onCancel={() => resetToCredentials({ clearPassword: true })}
        />
      );
    }
    return (
      <CredentialsLoginForm
        username={username}
        password={password}
        submitting={submitting}
        onUsernameChange={setUsername}
        onPasswordChange={setPassword}
        onSubmit={handleSubmit}
      />
    );
  }

  return (
    <div className="space-y-4">
      <PageTitle page="Sign In" />
      {notice && status !== "authenticated" ? (
        <CalloutSummary variant="info">{NOTICES[notice]}</CalloutSummary>
      ) : null}
      {errorMessages.length > 0 ? <FormErrorSummary title="" messages={errorMessages} /> : null}

      <LoginCard size={cardSize}>
        {renderStep()}
        {showVaultUnlock || showVaultSetup ? (
          <button
            type="button"
            className="mt-4 self-start text-sm font-medium text-[#1a5fb4] hover:text-[#1557a0]"
            onClick={() => void logout()}
          >
            Sign out and use another account
          </button>
        ) : null}
      </LoginCard>
    </div>
  );
}
