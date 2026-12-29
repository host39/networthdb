import type { MfaSummaryResponse, SessionResponse } from "@rsauth/contracts";
import {
  addKey,
  beginTotp,
  changePassword,
  confirmed,
  confirmTotp,
  endOtherSessions,
  endSession,
  keysSupported,
  listKeys,
  listSessions,
  newRecoveryCodes,
  proven,
  removeKey,
  removeTotp,
  stepped,
} from "@web/api/auth";
import { describe } from "@web/api/client";
import { addWay } from "@web/api/encryption";
import { useFetchWrite, useRead } from "@web/api/fetch-hooks";
import { useEncryption, useMe } from "@web/api/reads";
import { TotpSecret } from "@web/components/Forms/TotpSecret";
import { TextField } from "@web/components/Ui/Controls";
import { Dialog } from "@web/components/Ui/Dialog";
import { Failure } from "@web/components/Ui/Failure";
import { NameDialog } from "@web/components/Ui/NameDialog";
import { Loaded } from "@web/components/Ui/Page";
import { toast } from "@web/components/Ui/toasts";
import { usePassword } from "@web/routes/settings/usePassword";
import { NotProven, useProof } from "@web/routes/settings/useProof";
import { ago, dayOf, longDate } from "@web/utils/dates";
import { type ReactNode, useState } from "react";
import { LuKeyRound, LuPlus, LuSmartphone } from "react-icons/lu";

export function Security() {
  const user = useMe();
  return (
    <>
      <Password />
      {/* Only there while the server has two-factor authentication on. */}
      {user.data?.mfa && <SecondFactors mfa={user.data.mfa} />}
      <Sessions />
    </>
  );
}

function Panel({ title, children }: { title: string; children: ReactNode }) {
  return (
    <section className="card card-body">
      <h2 className="card-heading mb-2.5">{title}</h2>
      {children}
    </section>
  );
}

function Password() {
  const [open, setOpen] = useState(false);
  return (
    <Panel title="Sign-In Password">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <p className="text-muted">Changing it signs out your other devices.</p>
        <button type="button" className="btn" onClick={() => setOpen(true)}>
          Change Password
        </button>
      </div>
      {open && <PasswordDialog onClose={() => setOpen(false)} />}
    </Panel>
  );
}

function PasswordDialog({ onClose }: { onClose: () => void }) {
  const [form, setForm] = useState({ current: "", next: "", again: "" });
  const [problem, setProblem] = useState<string>();
  const set = (patch: Partial<typeof form>) => setForm({ ...form, ...patch });
  const { data: encryption } = useEncryption();
  const change = async () => {
    const key = await changePassword(form.current, form.next);
    // The old password unlocked the encrypted account too.
    if (encryption?.ways.some(({ kind }) => kind === "password")) await addWay("password", key);
  };
  const save = useFetchWrite(change, {
    quiet: true,
    done: "Password changed",
    after: onClose,
  });
  const submit = () => {
    const differs = form.next !== form.again;
    setProblem(differs ? "The two new passwords are different." : undefined);
    if (!differs) save.mutate();
  };
  return (
    <Dialog
      title="Change Password"
      width="small"
      onClose={onClose}
      onSubmit={submit}
      foot={
        <>
          <button type="button" className="btn" onClick={onClose}>
            Cancel
          </button>
          <button
            type="submit"
            className="btn btn-primary"
            disabled={save.isPending || !form.current || !form.next}
          >
            Change Password
          </button>
        </>
      }
    >
      <div className="flex flex-col gap-3.5">
        <TextField
          label="Current Password"
          type="password"
          autoComplete="current-password"
          value={form.current}
          onChange={(current) => set({ current })}
          data-autofocus
        />
        <TextField
          label="New Password"
          hint="At least 12 characters"
          type="password"
          autoComplete="new-password"
          value={form.next}
          onChange={(next) => set({ next })}
        />
        <TextField
          label="New Password Again"
          type="password"
          autoComplete="new-password"
          value={form.again}
          onChange={(again) => set({ again })}
        />
      </div>
      <Failure text={problem ?? (save.error ? describe(save.error) : undefined)} />
    </Dialog>
  );
}

function SecondFactors({ mfa }: { mfa: MfaSummaryResponse }) {
  const { ask, dialog } = useProof(mfa.factors);
  const password = usePassword();
  /** Asks for the password before the first factor, and for a factor before the others. */
  const sure = <T,>(add: () => Promise<T>) => stepped(ask, () => confirmed(password.confirm, add));
  const [opened, setOpened] = useState<"app" | "key" | null>(null);
  const [codes, setCodes] = useState<string[] | null>(null);
  const keys = useRead({ key: "keys", load: listKeys, enabled: mfa.factors.includes("webauthn") });
  const app = mfa.factors.includes("totp");

  const change = useFetchWrite(
    ({ work }: { work: () => Promise<unknown>; done?: string }) => work(),
    {
      quiet: true,
      after: (_, { done }) => {
        if (done) toast(done);
      },
      onError: (error, { done }) => {
        if (done && !(error instanceof NotProven)) toast(describe(error), "bad");
      },
    }
  );
  const run = (work: () => Promise<unknown>, done: string) => change.mutate({ work, done });
  const makeCodes = () =>
    run(
      async () => setCodes(await proven(ask, (proof) => newRecoveryCodes(proof))),
      "New recovery codes made"
    );
  return (
    <>
      <Panel title="Two-Factor Authentication">
        <ul>
          <li className="data-row">
            <LuSmartphone size={15} aria-hidden />
            <span className="flex-1">Authenticator App</span>
            {app ? (
              <>
                <span className="pill pill-good">On</span>
                <button
                  type="button"
                  className="btn btn-danger btn-small"
                  onClick={() => run(() => proven(ask, removeTotp), "Authenticator app removed")}
                >
                  Remove
                </button>
              </>
            ) : (
              <span className="pill">Off</span>
            )}
          </li>
          {keys.data?.items.map((key) => (
            <li key={key.id} className="data-row">
              <LuKeyRound size={15} aria-hidden />
              <span className="min-w-0 flex-1 truncate">{key.label}</span>
              <span className="text-xs text-muted">Added {longDate(dayOf(key.createdAt))}</span>
              <button
                type="button"
                className="btn btn-danger btn-small"
                onClick={() =>
                  run(() => proven(ask, (proof) => removeKey(key.id, proof)), "Key removed")
                }
              >
                Remove
              </button>
            </li>
          ))}
        </ul>
        <div className="mt-1.5 flex flex-wrap gap-2">
          {!app && (
            <button type="button" className="btn btn-small" onClick={() => setOpened("app")}>
              <LuPlus size={13} aria-hidden />
              Add Authenticator App
            </button>
          )}
          {keysSupported() && (
            <button type="button" className="btn btn-small" onClick={() => setOpened("key")}>
              <LuPlus size={13} aria-hidden />
              Add Security Key
            </button>
          )}
        </div>
      </Panel>
      {mfa.factors.length > 0 && (
        <Panel title="Recovery Codes">
          <div className="flex flex-wrap items-center justify-between gap-3">
            <p>
              {mfa.recoveryCodes > 0
                ? `${mfa.recoveryCodes} codes left`
                : "You have no codes for when your device is lost."}
            </p>
            <button type="button" className="btn" onClick={makeCodes}>
              Make New Codes
            </button>
          </div>
        </Panel>
      )}
      {opened === "app" && <AppDialog run={sure} onClose={() => setOpened(null)} />}
      {opened === "key" && (
        <NameDialog
          title="Add Security Key"
          label="Name of the Key"
          value="Security Key"
          onSave={async (label) => {
            await change.mutateAsync({ work: () => sure(() => addKey(label)) });
            toast("Security key added");
          }}
          onClose={() => setOpened(null)}
        />
      )}
      {codes && <CodesDialog codes={codes} onClose={() => setCodes(null)} />}
      {dialog}
      {password.dialog}
    </>
  );
}

function AppDialog({
  run,
  onClose,
}: {
  run: <T>(change: () => Promise<T>) => Promise<T>;
  onClose: () => void;
}) {
  const secret = useRead({
    key: "new-authenticator",
    load: () => run(() => beginTotp()),
    refreshOnWrite: false,
    staleTime: Number.POSITIVE_INFINITY,
    retry: false,
  });
  const [code, setCode] = useState("");
  const confirm = useFetchWrite(() => run(() => confirmTotp(code)), {
    quiet: true,
    done: "Authenticator app added",
    after: onClose,
  });
  const problem = confirm.error ?? secret.error;
  return (
    <Dialog
      title="Add Authenticator App"
      width="small"
      onClose={onClose}
      onSubmit={() => confirm.mutate()}
      foot={
        <>
          <button type="button" className="btn" onClick={onClose}>
            Cancel
          </button>
          <button
            type="submit"
            className="btn btn-primary"
            disabled={!secret.data || !code.trim() || confirm.isPending}
          >
            Turn On
          </button>
        </>
      }
    >
      <p className="mb-3">Scan this code with the app, then enter the number it shows.</p>
      {secret.data && <TotpSecret secret={secret.data} />}
      <TextField
        className="mt-3"
        label="Authenticator Code"
        inputMode="numeric"
        autoComplete="one-time-code"
        value={code}
        onChange={setCode}
      />
      <Failure text={problem && !(problem instanceof NotProven) ? describe(problem) : undefined} />
    </Dialog>
  );
}

function CodesDialog({ codes, onClose }: { codes: string[]; onClose: () => void }) {
  return (
    <Dialog
      title="Recovery Codes"
      width="small"
      onClose={onClose}
      foot={
        <>
          <button
            type="button"
            className="btn"
            onClick={() =>
              navigator.clipboard.writeText(codes.join("\n")).then(() => toast("Copied"))
            }
          >
            Copy
          </button>
          <button type="button" className="btn btn-primary" onClick={onClose}>
            I Saved Them
          </button>
        </>
      }
    >
      <p className="mb-3">
        Keep these somewhere safe. Each signs you in once without your device. They are not shown
        again, and earlier codes no longer work.
      </p>
      <ul className="mono grid grid-cols-2 gap-2 text-sm">
        {codes.map((code) => (
          <li key={code}>{code}</li>
        ))}
      </ul>
    </Dialog>
  );
}

function Sessions() {
  const sessions = useRead({ key: "sessions", load: listSessions });
  const end = useFetchWrite(endSession, { done: "Signed out there" });
  const endOthers = useFetchWrite(() => endOtherSessions(), { done: "Other devices signed out" });
  const items = sessions.data?.items ?? [];
  return (
    <Panel title="Signed-In Devices">
      <Loaded queries={[sessions]}>
        {() => (
          <>
            <ul>
              {items.map((session) => (
                <li key={session.id} className="data-row">
                  <div className="min-w-0">
                    <p className="truncate font-medium">{deviceName(session)}</p>
                    <p className="text-xs text-muted">
                      {session.ip && `${session.ip} · `}Used {ago(session.lastUsedAt)}
                    </p>
                  </div>
                  {session.current ? (
                    <span className="pill pill-good">This Device</span>
                  ) : (
                    <button
                      type="button"
                      className="btn btn-danger btn-small"
                      onClick={() => end.mutate(session.id)}
                    >
                      Sign Out
                    </button>
                  )}
                </li>
              ))}
            </ul>
            {items.length > 1 && (
              <button
                type="button"
                className="btn mt-2"
                disabled={endOthers.isPending}
                onClick={() => endOthers.mutate()}
              >
                Sign Out Everywhere Else
              </button>
            )}
          </>
        )}
      </Loaded>
    </Panel>
  );
}

const BROWSERS = [
  ["Edg/", "Edge"],
  ["OPR/", "Opera"],
  ["Firefox/", "Firefox"],
  ["Chrome/", "Chrome"],
  ["Safari/", "Safari"],
] as const;
const SYSTEMS = [
  ["Android", "Android"],
  ["iPhone", "iPhone"],
  ["iPad", "iPad"],
  ["Windows", "Windows"],
  ["Mac OS", "macOS"],
  ["Linux", "Linux"],
] as const;

/** `Firefox on Linux`, or whatever the device said when that is something else. */
export function deviceName({ userAgent }: Pick<SessionResponse, "userAgent">): string {
  const find = (list: readonly (readonly [string, string])[]) =>
    list.find(([mark]) => userAgent.includes(mark))?.[1];
  const [browser, system] = [find(BROWSERS), find(SYSTEMS)];
  if (browser && system) return `${browser} on ${system}`;
  return userAgent || "Unknown Device";
}
