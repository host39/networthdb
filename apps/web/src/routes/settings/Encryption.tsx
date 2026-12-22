import type { DeviceEncryption, UnlockWay } from "@networthdb/contracts";
import { useQuery } from "@tanstack/react-query";
import { exportKey, stepped } from "@web/api/auth";
import { describe } from "@web/api/client";
import {
  addWay,
  knowsKey,
  newRecoveryKey,
  RELEASES,
  removeWay,
  replaceKey,
  turnOff,
  turnOn,
} from "@web/api/encryption";
import { encryptionQuery, meQuery, useWrite } from "@web/api/queries";
import { ConfirmDialog } from "@web/components/Ui/ConfirmDialog";
import { SwitchField, TextField } from "@web/components/Ui/Controls";
import { CopyField } from "@web/components/Ui/CopyField";
import { Dialog } from "@web/components/Ui/Dialog";
import { Failure } from "@web/components/Ui/Failure";
import { Loaded } from "@web/components/Ui/Page";
import { isNative } from "@web/native";
import { NotProven, useProof } from "@web/routes/settings/useProof";
import { getSession } from "@web/session";
import { useState } from "react";
import { LuKeyRound } from "react-icons/lu";

type Opened = "on" | "off" | "replace" | "password" | "passphrase" | "recovery" | UnlockWay | null;

export function Encryption() {
  const encryption = useQuery(encryptionQuery);
  const user = useQuery(meQuery);
  const { ask, dialog } = useProof(user.data?.mfa?.factors ?? []);
  const [opened, setOpened] = useState<Opened>(null);
  const run = <T,>(change: () => Promise<T>) => stepped(ask, change);
  const close = () => setOpened(null);
  return (
    <section className="card card-body">
      <h2 className="card-heading mb-2.5">End-to-End Encryption</h2>
      <Loaded queries={[encryption]}>
        {() => encryption.data && <Content encryption={encryption.data} open={setOpened} />}
      </Loaded>
      {opened === "on" && <KeyDialog title="Turn On Encryption" run={run} onClose={close} />}
      {opened === "replace" && (
        <KeyDialog title="Replace the Key" isReplacing run={run} onClose={close} />
      )}
      {opened === "recovery" && <RecoveryDialog run={run} onClose={close} />}
      {(opened === "password" || opened === "passphrase") && (
        <SecretDialog kind={opened} run={run} onClose={close} />
      )}
      {opened === "off" && (
        <ConfirmDialog
          title="Turn Off Encryption?"
          action="Turn Off"
          onConfirm={turnOff}
          onClose={close}
        >
          <p>
            Whoever runs the server can then read your records again, and the account opens on the
            web. Changes that another device has not sent yet are lost, so open your other devices
            first.
          </p>
        </ConfirmDialog>
      )}
      {opened && typeof opened === "object" && (
        <ConfirmDialog
          title={`Remove ${opened.label}?`}
          action="Remove"
          onConfirm={() => run(() => removeWay(opened.id))}
          onClose={close}
        >
          It no longer unlocks your account on a new device.
        </ConfirmDialog>
      )}
      {dialog}
    </section>
  );
}

function Content({
  encryption,
  open,
}: {
  encryption: DeviceEncryption;
  open: (opened: Opened) => void;
}) {
  if (encryption.state !== "on") {
    return (
      <>
        <p className="mb-3">
          Your devices encrypt everything before it leaves them: accounts, transactions, categories,
          tags, rules, statements with their files, and mail settings. Whoever runs the server, or
          steals its database, only sees how many records you have and when they change.
        </p>
        <Costs />
        {isNative() ? (
          <button type="button" className="btn btn-primary" onClick={() => open("on")}>
            Turn On Encryption
          </button>
        ) : (
          <p>
            You turn it on in{" "}
            <a className="text-link underline" href={RELEASES} target="_blank" rel="noreferrer">
              NetworthDB for Linux or Android
            </a>
            , which hold the key.
          </p>
        )}
      </>
    );
  }
  const has = (kind: UnlockWay["kind"]) => encryption.ways.some((way) => way.kind === kind);
  return (
    <>
      <p className="mb-3">
        Your account is encrypted. Only your devices can read it.{" "}
        {encryption.isRemembered
          ? "This device keeps the key in the secret store of the system."
          : "This device has no secret store, so you unlock the account at every start."}
      </p>
      <Failure text={encryption.problem ?? undefined} />
      <h3 className="section-label mb-1.5">Ways to Unlock</h3>
      <ul>
        {encryption.ways.map((way) => (
          <li key={way.id} className="data-row">
            <LuKeyRound size={15} aria-hidden />
            <span className="min-w-0 flex-1 truncate">{way.label}</span>
            {way.isStale && <span className="pill pill-alert">Out of Date</span>}
            {way.kind === "recovery_key" ? (
              <button type="button" className="btn btn-small" onClick={() => open("recovery")}>
                Make New One
              </button>
            ) : (
              <button type="button" className="btn btn-danger btn-small" onClick={() => open(way)}>
                Remove
              </button>
            )}
          </li>
        ))}
      </ul>
      <div className="mt-1.5 mb-4 flex flex-wrap gap-2">
        <button type="button" className="btn btn-small" onClick={() => open("password")}>
          {has("password") ? "Renew Sign-In Password" : "Add Sign-In Password"}
        </button>
        <button type="button" className="btn btn-small" onClick={() => open("passphrase")}>
          {has("passphrase") ? "Change Passphrase" : "Add Passphrase"}
        </button>
      </div>
      <div className="flex flex-wrap gap-2">
        <button type="button" className="btn" onClick={() => open("replace")}>
          Replace the Key
        </button>
        <button type="button" className="btn btn-danger" onClick={() => open("off")}>
          Turn Off Encryption
        </button>
      </div>
    </>
  );
}

function Costs() {
  return (
    <ul className="mb-3 list-disc pl-5">
      <li>The account no longer opens on the web, only in the apps for Linux and Android.</li>
      <li>Access tokens no longer reach your books on the server.</li>
      <li>The server no longer reads your mails for statements. The app does so while it runs.</li>
      <li>
        <strong>
          If you lose every way to unlock the account, your records are gone. Nobody can bring them
          back.
        </strong>
      </li>
    </ul>
  );
}

type Run = <T>(change: () => Promise<T>) => Promise<T>;

function problemOf(error: unknown): string | undefined {
  return error && !(error instanceof NotProven) ? describe(error) : undefined;
}

/** A new recovery key, which only counts once the person has it somewhere else. */
function useRecoveryKey() {
  const made = useQuery({
    queryKey: ["new-recovery-key"],
    queryFn: newRecoveryKey,
    staleTime: Number.POSITIVE_INFINITY,
    gcTime: 0,
  });
  const [end, setEnd] = useState("");
  const key = made.data;
  const fields = (
    <>
      <p>
        Write this key down and keep it away from your devices. It unlocks the account when nothing
        else does, and it is not shown again.
      </p>
      {key && <CopyField label="Recovery Key" value={key} />}
      <TextField
        label="Last 4 Characters of the Key"
        hint="From what you wrote down"
        autoComplete="off"
        autoCapitalize="characters"
        spellCheck={false}
        value={end}
        onChange={setEnd}
      />
      <Failure text={made.error ? describe(made.error) : undefined} />
    </>
  );
  return { key, isKnown: key !== undefined && knowsKey(key, end), fields };
}

const username = () => getSession()?.user.username ?? "";

function KeyDialog({
  title,
  isReplacing = false,
  run,
  onClose,
}: {
  title: string;
  isReplacing?: boolean;
  run: Run;
  onClose: () => void;
}) {
  const recovery = useRecoveryKey();
  const [password, setPassword] = useState("");
  const [passphrase, setPassphrase] = useState("");
  const [accepted, setAccepted] = useState(false);
  const save = useWrite(
    async () => {
      const body = {
        recoveryKey: recovery.key ?? "",
        ...(password ? { exportKey: await exportKey(username(), password) } : {}),
        ...(passphrase ? { passphrase } : {}),
      };
      await run(() => (isReplacing ? replaceKey(body) : turnOn(body)));
    },
    { quiet: true, after: onClose }
  );
  return (
    <Dialog
      title={title}
      onClose={onClose}
      onSubmit={() => save.mutate()}
      foot={
        <>
          <button type="button" className="btn" onClick={onClose}>
            Cancel
          </button>
          <button
            type="submit"
            className="btn btn-primary"
            disabled={save.isPending || !recovery.isKnown || !accepted}
          >
            {title}
          </button>
        </>
      }
    >
      <div className="flex flex-col gap-3.5">
        {isReplacing ? (
          <p>
            This device encrypts everything again with a new key. Do this when somebody may have the
            old one. Your other devices ask for a way to unlock again, and the old recovery key and
            passphrase stop working.
          </p>
        ) : (
          <Costs />
        )}
        {recovery.fields}
        <TextField
          label="Sign-In Password"
          hint="Optional. Signing in then unlocks the account too"
          type="password"
          autoComplete="current-password"
          value={password}
          onChange={setPassword}
        />
        <TextField
          label="Passphrase"
          hint="Optional. Another secret, only for unlocking"
          type="password"
          autoComplete="new-password"
          value={passphrase}
          onChange={setPassphrase}
        />
        <SwitchField
          label="I know that my records are gone if I lose every way to unlock them"
          checked={accepted}
          onChange={setAccepted}
        />
      </div>
      <Failure text={problemOf(save.error)} />
    </Dialog>
  );
}

function RecoveryDialog({ run, onClose }: { run: Run; onClose: () => void }) {
  const recovery = useRecoveryKey();
  const save = useWrite(() => run(() => addWay("recovery_key", recovery.key ?? "")), {
    quiet: true,
    done: "Recovery key replaced",
    after: onClose,
  });
  return (
    <Dialog
      title="New Recovery Key"
      width="small"
      onClose={onClose}
      onSubmit={() => save.mutate()}
      foot={
        <button
          type="submit"
          className="btn btn-primary"
          disabled={save.isPending || !recovery.isKnown}
        >
          Use This Key
        </button>
      }
    >
      <div className="flex flex-col gap-3.5">
        {recovery.fields}
        <p className="text-muted">The old recovery key stops working.</p>
      </div>
      <Failure text={problemOf(save.error)} />
    </Dialog>
  );
}

function SecretDialog({
  kind,
  run,
  onClose,
}: {
  kind: "password" | "passphrase";
  run: Run;
  onClose: () => void;
}) {
  const [secret, setSecret] = useState("");
  const isPassword = kind === "password";
  const save = useWrite(
    async () => {
      const value = isPassword ? await exportKey(username(), secret) : secret;
      await run(() => addWay(kind, value));
    },
    { quiet: true, done: "Way to unlock saved", after: onClose }
  );
  return (
    <Dialog
      title={isPassword ? "Unlock With Password" : "Unlock With Passphrase"}
      width="small"
      onClose={onClose}
      onSubmit={() => save.mutate()}
      foot={
        <>
          <button type="button" className="btn" onClick={onClose}>
            Cancel
          </button>
          <button type="submit" className="btn btn-primary" disabled={save.isPending || !secret}>
            Save
          </button>
        </>
      }
    >
      <TextField
        label={isPassword ? "Sign-In Password" : "New Passphrase"}
        type="password"
        autoComplete={isPassword ? "current-password" : "new-password"}
        value={secret}
        onChange={setSecret}
        data-autofocus
      />
      <Failure text={problemOf(save.error)} />
    </Dialog>
  );
}
