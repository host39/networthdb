import type { SetupStatusResponse } from "@rsauth/contracts";
import {
  beginTotp,
  confirmFirstTotp,
  keysSupported,
  register,
  type SecondStep,
  setupStatus,
  signIn,
  verifyCode,
  verifyKey,
} from "@web/api/auth";
import { describe, hasCode } from "@web/api/client";
import { disconnect } from "@web/api/device";
import { useFetchScope, useFetchWrite, useRead } from "@web/api/fetch-hooks";
import { useDevice } from "@web/api/reads";
import { TotpSecret } from "@web/components/Forms/TotpSecret";
import { PageTitle } from "@web/components/Layout/PageTitle";
import { SignedOut } from "@web/components/Layout/SignedOut";
import { ConfirmDialog } from "@web/components/Ui/ConfirmDialog";
import { TextField } from "@web/components/Ui/Controls";
import { Failure } from "@web/components/Ui/Failure";
import { isNative } from "@web/native";
import path from "@web/routes/path";
import { useState } from "react";
import { LuKeyRound } from "react-icons/lu";
import { Link } from "react-router-dom";

/** Runs one step of a sign-in at a time and keeps what went wrong. */
function useStep() {
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState<string>();
  const run = async (step: () => Promise<unknown>) => {
    setBusy(true);
    setProblem(undefined);
    try {
      // The password work holds the page for a moment: let it show the pressed button first.
      await new Promise((resolve) => setTimeout(resolve, 30));
      await step();
    } catch (error) {
      setProblem(describe(error));
    } finally {
      setBusy(false);
    }
  };
  return { busy, problem, run };
}

export default function SignInPage() {
  const setup = useRead({ key: "setup", load: setupStatus, staleTime: Infinity });
  const [step, setStep] = useState<SecondStep | null>(null);
  const [creating, setCreating] = useState(false);

  if (step?.status === "mfa_enrollment_required") return <FirstFactor step={step} />;
  if (step) return <Confirm step={step} onBack={() => setStep(null)} />;
  if (setup.data?.needsSetup || creating) {
    return <CreateAccount setup={setup.data} onBack={() => setCreating(false)} />;
  }
  return (
    <PasswordForm
      problem={setup.error ? describe(setup.error) : undefined}
      onStep={setStep}
      canRecover={setup.data?.passwordRecovery === true}
      canAskAdmin={setup.data?.administratorPasswordEnrollment === true}
      onCreate={
        setup.data && setup.data.registration !== "off" ? () => setCreating(true) : undefined
      }
    />
  );
}

function PasswordForm({
  problem,
  onStep,
  onCreate,
  canRecover,
  canAskAdmin,
}: {
  problem?: string;
  onStep: (step: SecondStep | null) => void;
  onCreate?: () => void;
  canRecover: boolean;
  canAskAdmin: boolean;
}) {
  const [username, setUsername] = useState("");
  const [password, setPassword] = useState("");
  const [helping, setHelping] = useState(false);
  const step = useStep();
  return (
    <SignedOut
      title="Sign In"
      onSubmit={() => step.run(async () => onStep(await signIn(username, password)))}
    >
      <PageTitle page="Sign In" />
      <TextField
        label="Username"
        value={username}
        onChange={setUsername}
        autoComplete="username webauthn"
        autoCapitalize="none"
        autoFocus
        required
      />
      <TextField
        label="Password"
        type="password"
        value={password}
        onChange={setPassword}
        autoComplete="current-password"
        required
      />
      <button
        type="submit"
        className="btn btn-primary h-9"
        disabled={step.busy || !username || !password}
      >
        {step.busy ? "Signing In" : "Continue"}
      </button>
      <Failure text={step.problem ?? problem} />
      <div className="flex justify-between gap-3">
        {canRecover ? (
          <Link className="text-accent underline" to={path.recovery}>
            Forgot Password?
          </Link>
        ) : canAskAdmin ? (
          <button type="button" className="text-accent underline" onClick={() => setHelping(true)}>
            Password Help
          </button>
        ) : null}
        {onCreate && (
          <button type="button" className="text-accent underline" onClick={onCreate}>
            Create Account
          </button>
        )}
      </div>
      {helping && (
        <p className="text-muted">
          Ask an administrator for a new password link. They make one in Settings, under Users.
        </p>
      )}
      {isNative() && <Server />}
    </SignedOut>
  );
}

/** The server the app is connected to. */
function Server() {
  const { data: device } = useDevice();
  const scope = useFetchScope();
  const [confirm, setConfirm] = useState(false);
  const change = useFetchWrite(disconnect, {
    quiet: true,
    refresh: false,
    after: () => scope.reset(),
    onError: (error) => {
      if (hasCode(error, "LOCAL_CHANGES_UNSENT")) setConfirm(true);
    },
  });
  return (
    <>
      <p className="border-line border-t pt-3 text-muted">
        <span className="break-all">{device?.server}</span>{" "}
        <button
          type="button"
          className="text-accent underline"
          disabled={change.isPending}
          onClick={() => change.mutate(false)}
        >
          Change Server
        </button>
      </p>
      {confirm ? (
        <ConfirmDialog
          title="Change Server?"
          action="Change Server"
          onConfirm={() => change.mutateAsync(true)}
          onClose={() => {
            setConfirm(false);
            change.reset();
          }}
        >
          This device may have unsent changes. Changing servers deletes them with all local books.
        </ConfirmDialog>
      ) : (
        <Failure text={change.error ? describe(change.error) : undefined} />
      )}
    </>
  );
}

function CreateAccount({ setup, onBack }: { setup?: SetupStatusResponse; onBack: () => void }) {
  const first = setup?.needsSetup === true;
  const [form, setForm] = useState({ displayName: "", username: "", password: "", setupToken: "" });
  const step = useStep();
  const set = (name: keyof typeof form) => (value: string) => setForm({ ...form, [name]: value });
  const missing = !form.displayName || !form.username || !form.password;
  return (
    <SignedOut
      title={first ? "Create the First Account" : "Create Account"}
      onSubmit={() => step.run(() => register(form))}
    >
      <PageTitle page="Create Account" />
      <TextField
        label="Name"
        value={form.displayName}
        onChange={set("displayName")}
        autoComplete="name"
        autoFocus
      />
      <TextField
        label="Username"
        hint="3 to 32 letters, digits or underscores"
        value={form.username}
        onChange={set("username")}
        autoComplete="username"
        autoCapitalize="none"
      />
      <TextField
        label="Password"
        hint={setup ? `At least ${setup.passwordMinLength} characters` : undefined}
        type="password"
        value={form.password}
        onChange={set("password")}
        autoComplete="new-password"
      />
      {first && (
        <TextField
          label="Setup Token"
          hint="From AUTH_SETUP_TOKEN, or the server's log at startup"
          value={form.setupToken}
          onChange={set("setupToken")}
          autoComplete="off"
        />
      )}
      <button
        type="submit"
        className="btn btn-primary h-9"
        disabled={step.busy || missing || (first && !form.setupToken)}
      >
        {step.busy ? "Creating Account" : "Create Account"}
      </button>
      <Failure text={step.problem} />
      {!first && (
        <button type="button" className="self-start text-accent underline" onClick={onBack}>
          Back to Sign In
        </button>
      )}
    </SignedOut>
  );
}

function Confirm({ step: challenge, onBack }: { step: SecondStep; onBack: () => void }) {
  const hasKey = challenge.factors.includes("webauthn") && keysSupported();
  const hasApp = challenge.factors.includes("totp");
  const [recovery, setRecovery] = useState(!hasApp && !hasKey);
  const [code, setCode] = useState("");
  const step = useStep();
  const byCode = recovery || hasApp;
  return (
    <SignedOut
      step="Step 2 of 2"
      title="Confirm It's You"
      onSubmit={() => step.run(() => verifyCode(challenge, code))}
    >
      <PageTitle page="Sign In" />
      {hasKey && (
        <button
          type="button"
          className="btn h-10 justify-start"
          disabled={step.busy}
          onClick={() => step.run(() => verifyKey(challenge))}
        >
          <LuKeyRound size={15} aria-hidden />
          Use Security Key
        </button>
      )}
      {byCode && (
        <>
          <TextField
            key={recovery ? "recovery" : "app"}
            label={recovery ? "Recovery Code" : "Authenticator Code"}
            value={code}
            onChange={setCode}
            inputMode={recovery ? "text" : "numeric"}
            autoComplete="one-time-code"
            autoFocus
          />
          <button
            type="submit"
            className="btn btn-primary h-9"
            disabled={step.busy || !code.trim()}
          >
            Verify
          </button>
        </>
      )}
      <Failure text={step.problem} />
      <div className="flex justify-between gap-3">
        {!recovery && challenge.factors.includes("recovery_code") && (
          <button
            type="button"
            className="text-accent underline"
            onClick={() => {
              setRecovery(true);
              setCode("");
            }}
          >
            Use a Recovery Code
          </button>
        )}
        <button type="button" className="text-accent underline" onClick={onBack}>
          Start Over
        </button>
      </div>
    </SignedOut>
  );
}

/** The person's role needs a second factor and the account has none yet. */
function FirstFactor({ step: challenge }: { step: SecondStep }) {
  const [code, setCode] = useState("");
  const secret = useRead({
    key: `first-factor:${challenge.challenge}`,
    load: () => beginTotp(challenge.challenge),
    refreshOnWrite: false,
    staleTime: Number.POSITIVE_INFINITY,
    retry: false,
  });
  const step = useStep();
  return (
    <SignedOut
      step="Step 2 of 2"
      title="Add an Authenticator App"
      onSubmit={() => step.run(() => confirmFirstTotp(challenge, code))}
    >
      <PageTitle page="Sign In" />
      <p>Your account needs a second step. Scan this code with an authenticator app.</p>
      {secret.data && <TotpSecret secret={secret.data} />}
      <TextField
        label="Authenticator Code"
        value={code}
        onChange={setCode}
        inputMode="numeric"
        autoComplete="one-time-code"
      />
      <button type="submit" className="btn btn-primary h-9" disabled={step.busy || !code.trim()}>
        Turn On and Continue
      </button>
      <Failure text={step.problem ?? (secret.error ? describe(secret.error) : undefined)} />
    </SignedOut>
  );
}
