import { enroll, redeemRecovery, requestRecovery, setupStatus } from "@web/api/auth";
import { describe } from "@web/api/client";
import { useRead } from "@web/api/fetch-hooks";
import { PageTitle } from "@web/components/Layout/PageTitle";
import { SignedOut } from "@web/components/Layout/SignedOut";
import { TextField } from "@web/components/Ui/Controls";
import { Failure } from "@web/components/Ui/Failure";
import { forgetEnrollment, useRecoveryToken } from "@web/routes/enroll/landing";
import path from "@web/routes/path";
import { getSession, setSession } from "@web/session";
import { useState } from "react";
import { Link } from "react-router-dom";

type Step =
  | { kind: "email" }
  | { kind: "code"; email: string }
  | { kind: "password"; enrollment: string }
  | { kind: "done"; contentNeedsKey: boolean };

export default function RecoveryPage() {
  const token = useRecoveryToken();
  const setup = useRead({ key: "setup", load: setupStatus, staleTime: Infinity });
  const [step, setStep] = useState<Step>({ kind: "email" });
  const [email, setEmail] = useState("");
  const [code, setCode] = useState("");
  const [password, setPassword] = useState("");
  const [again, setAgain] = useState("");
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState<string>();

  const run = async (action: () => Promise<void>) => {
    if (busy) return;
    setBusy(true);
    setProblem(undefined);
    try {
      await action();
    } catch (error) {
      setProblem(describe(error));
    } finally {
      setBusy(false);
    }
  };

  const redeem = async (proof: { token: string } | { email: string; code: string }) => {
    const recovered = await redeemRecovery(proof);
    if (getSession()?.user.id === recovered.user.id) setSession(null);
    forgetEnrollment();
    setCode("");
    setStep({ kind: "password", enrollment: recovered.enrollment });
  };

  const back = (
    <Link to={path.home} onClick={forgetEnrollment}>
      Go to Sign In
    </Link>
  );
  if (step.kind === "done") {
    return (
      <SignedOut title="Your Password Was Reset">
        <PageTitle page="Recover Password" />
        <p>Sign in with your new password and complete any required second step.</p>
        {step.contentNeedsKey && (
          <p>
            Use your recovery key or another existing unlock method to open your encrypted data.
          </p>
        )}
        {back}
      </SignedOut>
    );
  }
  if (!setup.data?.passwordRecovery) {
    return (
      <SignedOut title="Recover Your Password">
        <PageTitle page="Recover Password" />
        {setup.error ? (
          <Failure text={describe(setup.error)} />
        ) : (
          <p>
            {setup.data
              ? "Email recovery is unavailable on this server."
              : "Checking recovery options…"}
          </p>
        )}
        {back}
      </SignedOut>
    );
  }

  const sendCode = async (address: string) => {
    await requestRecovery(address);
    setStep({ kind: "code", email: address });
  };

  if (step.kind === "password") {
    return (
      <SignedOut
        title="Choose a New Password"
        onSubmit={() =>
          run(async () => {
            if (password !== again) throw new Error("The two passwords are different.");
            const { contentNeedsKey } = await enroll(step.enrollment, password);
            setPassword("");
            setAgain("");
            setStep({ kind: "done", contentNeedsKey });
          })
        }
      >
        <PageTitle page="Recover Password" />
        <TextField
          label="New Password"
          type="password"
          autoComplete="new-password"
          value={password}
          hint={`At least ${setup.data.passwordMinLength} characters`}
          onChange={setPassword}
          required
        />
        <TextField
          label="New Password Again"
          type="password"
          autoComplete="new-password"
          value={again}
          onChange={setAgain}
          required
        />
        <button type="submit" className="btn btn-primary" disabled={busy}>
          Set Password
        </button>
        <Failure text={problem} />
        {back}
      </SignedOut>
    );
  }

  if (token) {
    return (
      <SignedOut title="Continue Password Recovery" onSubmit={() => run(() => redeem({ token }))}>
        <PageTitle page="Recover Password" />
        <p>Continue to redeem your recovery link and choose a new password.</p>
        <button type="submit" className="btn btn-primary" disabled={busy}>
          Continue
        </button>
        <button
          type="button"
          className="btn"
          disabled={busy}
          onClick={() => {
            forgetEnrollment();
            setProblem(undefined);
          }}
        >
          Request a New Email
        </button>
        <Failure text={problem} />
        {back}
      </SignedOut>
    );
  }

  if (step.kind === "code") {
    return (
      <SignedOut
        title="Check Your Email"
        onSubmit={() => run(() => redeem({ email: step.email, code }))}
      >
        <PageTitle page="Recover Password" />
        <p>
          If this address is eligible, we sent a recovery email. Open its link or enter the full
          code.
        </p>
        <TextField
          label="Recovery Code"
          autoComplete="one-time-code"
          value={code}
          onChange={setCode}
          required
        />
        <button type="submit" className="btn btn-primary" disabled={busy}>
          Verify Code
        </button>
        <button
          type="button"
          className="btn"
          disabled={busy}
          onClick={() => {
            setCode("");
            setProblem(undefined);
            setStep({ kind: "email" });
          }}
        >
          Request a New Email
        </button>
        <Failure text={problem} />
        {back}
      </SignedOut>
    );
  }

  return (
    <SignedOut title="Recover Your Password" onSubmit={() => run(() => sendCode(email.trim()))}>
      <PageTitle page="Recover Password" />
      <p>Enter your verified account email address.</p>
      <TextField
        label="Email Address"
        type="email"
        autoComplete="email"
        value={email}
        onChange={setEmail}
        required
      />
      <button type="submit" className="btn btn-primary" disabled={busy}>
        Send Recovery Email
      </button>
      <Failure text={problem} />
      {back}
    </SignedOut>
  );
}
