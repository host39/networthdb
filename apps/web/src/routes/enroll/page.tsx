import { enroll, signIn } from "@web/api/auth";
import { describe } from "@web/api/client";
import { PageTitle } from "@web/components/Layout/PageTitle";
import { SignedOut } from "@web/components/Layout/SignedOut";
import { TextField } from "@web/components/Ui/Controls";
import { Failure } from "@web/components/Ui/Failure";
import { forgetEnrollment, useEnrollment } from "@web/routes/enroll/landing";
import path from "@web/routes/path";
import { setSession } from "@web/session";
import { useState } from "react";
import { Link, useNavigate } from "react-router-dom";

/** Where an administrator's enrollment link leads. */
export default function EnrollPage() {
  const token = useEnrollment();
  const [password, setPassword] = useState("");
  const [again, setAgain] = useState("");
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState<string>();
  const navigate = useNavigate();

  const submit = async () => {
    if (password !== again) {
      setProblem("The two passwords are different.");
      return;
    }
    setBusy(true);
    setProblem(undefined);
    try {
      const username = await enroll(token, password);
      // Whoever was signed in here is not the person of this link.
      setSession(null);
      // An account with a second step asks for it on the sign-in page.
      await signIn(username, password).catch(() => undefined);
      forgetEnrollment();
      navigate(path.home, { replace: true });
    } catch (error) {
      setProblem(describe(error));
      setBusy(false);
    }
  };

  if (!token) {
    return (
      <SignedOut title="This Link Is Incomplete">
        <PageTitle page="Set Password" />
        <p>Open the whole link your administrator gave you.</p>
        <Link to={path.home}>Go to Sign In</Link>
      </SignedOut>
    );
  }
  return (
    <SignedOut title="Set Your Password" onSubmit={submit}>
      <PageTitle page="Set Password" />
      <TextField
        label="New Password"
        hint="At least 12 characters"
        type="password"
        autoComplete="new-password"
        autoFocus
        value={password}
        onChange={setPassword}
      />
      <TextField
        label="New Password Again"
        type="password"
        autoComplete="new-password"
        value={again}
        onChange={setAgain}
      />
      <button type="submit" className="btn btn-primary h-9" disabled={busy || !password || !again}>
        Save and Sign In
      </button>
      <Failure text={problem} />
    </SignedOut>
  );
}
