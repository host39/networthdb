import type { DeviceEncryption, UnlockWayKind } from "@networthdb/contracts";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { confirmPassword, signOut, stepped, takeExportKeys } from "@web/api/auth";
import { describe, hasCode } from "@web/api/client";
import {
  addWay,
  believeOff,
  RELEASES,
  reloadBooks,
  stayOn,
  takeOver,
  turnOff,
  unlock,
} from "@web/api/encryption";
import { encryptionQuery, meQuery } from "@web/api/queries";
import { PageTitle } from "@web/components/Layout/PageTitle";
import { SignedOut } from "@web/components/Layout/SignedOut";
import { AppLoading } from "@web/components/Suspense/AppLoading";
import { ConfirmDialog } from "@web/components/Ui/ConfirmDialog";
import { Segmented, TextField } from "@web/components/Ui/Controls";
import { Failure } from "@web/components/Ui/Failure";
import { isNative } from "@web/native";
import { NotProven, useProof } from "@web/routes/settings/useProof";
import { type ReactNode, useEffect, useRef, useState } from "react";

/** Shows the books only while they can be read here. */
export function EncryptionGate({ children }: { children: ReactNode }) {
  const encryption = useQuery(encryptionQuery);
  const { data } = encryption;
  const [confirmReload, setConfirmReload] = useState(false);
  const isDamaged = isNative() && hasCode(encryption.error, "LOCAL_STORE_DAMAGED");
  if (!data || isDamaged) {
    if (!encryption.error) return <AppLoading />;
    return (
      <SignedOut title="Your Account Did Not Open">
        <Failure text={describe(encryption.error)} />
        {isDamaged && (
          <button type="button" className="btn" onClick={() => setConfirmReload(true)}>
            Reload Books
          </button>
        )}
        {confirmReload && (
          <ConfirmDialog
            title="Reload the Books on This Device?"
            action="Reload Books"
            onClose={() => setConfirmReload(false)}
            onConfirm={async () => {
              await reloadBooks();
              await encryption.refetch();
            }}
          >
            <p>
              Changes this device did not send will be lost. The local books cannot be read, so the
              number of unsent changes is unknown.
            </p>
          </ConfirmDialog>
        )}
        <button type="button" className="btn" onClick={() => encryption.refetch()}>
          Try Again
        </button>
        <SignOut />
      </SignedOut>
    );
  }
  if (["on", "off"].includes(data.state)) return children;
  if (!isNative()) return <InTheApps />;
  if (data.state === "locked") return <Locked encryption={data} />;
  if (data.state === "unproven") return <Unproven />;
  return <Moving encryption={data} />;
}

function SignOut() {
  const client = useQueryClient();
  const [confirm, setConfirm] = useState(false);
  const leave = useMutation({
    meta: { quiet: true },
    mutationFn: signOut,
    onSuccess: () => client.clear(),
    onError: (error) => {
      if (hasCode(error, "LOCAL_CHANGES_UNSENT")) setConfirm(true);
    },
  });
  return (
    <>
      <button
        type="button"
        className="btn"
        onClick={() => leave.mutate(false)}
        disabled={leave.isPending}
      >
        Sign Out
      </button>
      {confirm ? (
        <ConfirmDialog
          title="Sign Out Now?"
          action="Sign Out"
          onConfirm={() => leave.mutateAsync(true)}
          onClose={() => {
            setConfirm(false);
            leave.reset();
          }}
        >
          This device may have unsent changes. Signing out deletes them with its local books.
        </ConfirmDialog>
      ) : (
        <Failure text={leave.error ? describe(leave.error) : undefined} />
      )}
    </>
  );
}

function useChange<T>(change: (input: T) => Promise<unknown>) {
  const client = useQueryClient();
  return useMutation({
    meta: { quiet: true },
    mutationFn: change,
    onSuccess: () => client.resetQueries(),
    onError: (error) => {
      if (hasCode(error, "LOCAL_STORE_DAMAGED")) return client.resetQueries();
    },
  });
}

/** The web app has no key, and must not get one: whoever runs the server also serves this page. */
function InTheApps() {
  return (
    <SignedOut title="Your Account Is Encrypted">
      <PageTitle page="Encrypted Account" />
      <p>
        Only your own devices can read it, so it does not open on the web. Use NetworthDB for Linux
        or Android, connect it to this server and sign in there.
      </p>
      <a className="btn btn-primary h-9" href={RELEASES} target="_blank" rel="noreferrer">
        Get the Apps
      </a>
      <SignOut />
    </SignedOut>
  );
}

const WAYS: Record<UnlockWayKind, string> = {
  password: "Password",
  passphrase: "Passphrase",
  recovery_key: "Recovery Key",
};

function Locked({ encryption }: { encryption: DeviceEncryption }) {
  const kinds = encryption.ways.filter(({ isStale }) => !isStale).map(({ kind }) => kind);
  const [chosen, setChosen] = useState<UnlockWayKind>();
  const [secret, setSecret] = useState("");
  const kind = chosen ?? kinds[0] ?? "recovery_key";
  type Credential = { kind: UnlockWayKind; secret: string; next?: string };
  const [approval, setApproval] = useState<Credential>();
  const verify = async (credential: Credential, approveKey = false) => {
    try {
      await unlock(credential.kind, credential.secret, approveKey);
    } catch (error) {
      if (hasCode(error, "ENCRYPTION_KEY_CHANGED")) setApproval(credential);
      throw error;
    }
    if (credential.next) await addWay("password", credential.next);
  };
  const approve = useChange((credential: Credential) => verify(credential, true));
  const open = useChange(async (entered: string) => {
    await verify({ kind, secret: kind === "password" ? await confirmPassword(entered) : entered });
  });
  // The password that signed in just now may be all it takes.
  const signedIn = useChange(async (keys: NonNullable<ReturnType<typeof takeExportKeys>>) => {
    await verify({ kind: "password", secret: keys.current, next: keys.next ?? undefined });
  });
  const tried = useRef(false);
  const { mutate } = signedIn;
  const byPassword = encryption.ways.some((way) => way.kind === "password");
  useEffect(() => {
    if (tried.current) return;
    tried.current = true;
    const keys = takeExportKeys();
    if (keys && byPassword) mutate(keys);
  }, [mutate, byPassword]);
  if (signedIn.isPending) return <AppLoading />;
  return (
    <SignedOut title="Unlock Your Account" onSubmit={() => open.mutate(secret)}>
      <PageTitle page="Unlock" />
      <p>Your account is encrypted. This device needs the key once.</p>
      {kinds.length > 1 && (
        <Segmented
          label="Unlock With"
          value={kind}
          options={kinds.map((value) => ({ value, label: WAYS[value] }))}
          onChange={(next) => {
            setChosen(next);
            setSecret("");
            open.reset();
          }}
        />
      )}
      <TextField
        key={kind}
        label={WAYS[kind]}
        type={kind === "recovery_key" ? "text" : "password"}
        autoComplete={kind === "password" ? "current-password" : "off"}
        autoCapitalize="none"
        spellCheck={false}
        value={secret}
        onChange={setSecret}
        autoFocus
      />
      <button
        type="submit"
        className="btn btn-primary h-9"
        disabled={open.isPending || !secret.trim()}
      >
        {open.isPending ? "Unlocking" : "Unlock"}
      </button>
      <Failure text={open.error && !approval ? describe(open.error) : undefined} />
      {approval && (
        <ConfirmDialog
          title="Use a Different Encryption Key?"
          action="Use This Key"
          onClose={() => {
            setApproval(undefined);
            open.reset();
          }}
          onConfirm={() => approve.mutateAsync(approval)}
        >
          <p>
            This key differs from the one this device remembers. Continue if you replaced the key
            yourself or turned encryption off and back on from another device.
          </p>
        </ConfirmDialog>
      )}
      <SignOut />
    </SignedOut>
  );
}

function Unproven() {
  const accept = useChange(() => believeOff());
  return (
    <SignedOut title="Encryption Seems to Be Off">
      <PageTitle page="Encryption" />
      <p>
        This account was encrypted. The server now says that it is not, and this device cannot tell
        whether that is true. Go on only if you turned encryption off yourself: from then on the
        server can read what you enter, and changes that this device has not sent are lost.
      </p>
      <button
        type="button"
        className="btn btn-danger"
        disabled={accept.isPending}
        onClick={() => accept.mutate(undefined)}
      >
        I Turned It Off
      </button>
      <Failure text={accept.error ? describe(accept.error) : undefined} />
      <SignOut />
    </SignedOut>
  );
}

const MOVING = {
  loading: ["Loading Your Account", "This device fetches your records once and decrypts them."],
  turning_on: [
    "Encrypting Your Account",
    "This device encrypts every record. You can close the app: it goes on at the next start.",
  ],
  turning_off: [
    "Turning Encryption Off",
    "This device gives the server your records back. You can close the app: it goes on at the next start.",
  ],
} as const;

function Moving({ encryption }: { encryption: DeviceEncryption }) {
  const state = encryption.state as keyof typeof MOVING;
  const [title, text] = MOVING[state];
  const user = useQuery(meQuery);
  const { ask, dialog } = useProof(user.data?.mfa?.factors ?? []);
  const change = useChange((run: () => Promise<unknown>) => stepped(ask, run));
  const isStuck = state === "turning_off" && !encryption.isElsewhere && encryption.problem;
  const refused = change.error instanceof NotProven ? null : change.error;
  return (
    <>
      <SignedOut title={title}>
        <PageTitle page={title} />
        {encryption.isElsewhere ? (
          <p>
            {state === "turning_off"
              ? "The server says that another device is doing this. Go on from here only if you turned encryption off yourself and that device is gone: the server can then read your records."
              : "Another device is doing this. If that device is gone, go on from here. Nothing is lost."}
          </p>
        ) : (
          <p>{text}</p>
        )}
        {encryption.unsent > 0 && (
          <p className="text-muted">{encryption.unsent.toLocaleString()} changes left to send</p>
        )}
        {encryption.isElsewhere && (
          <button
            type="button"
            className="btn btn-primary"
            disabled={change.isPending}
            onClick={() => change.mutate(takeOver)}
          >
            Go On From Here
          </button>
        )}
        {isStuck && (
          <button
            type="button"
            className="btn btn-primary"
            disabled={change.isPending}
            onClick={() => change.mutate(turnOff)}
          >
            Try Again
          </button>
        )}
        {state !== "loading" && (
          <button
            type="button"
            className="btn"
            disabled={change.isPending}
            onClick={() => change.mutate(state === "turning_on" ? turnOff : stayOn)}
          >
            {state === "turning_on" ? "Cancel" : "Stay Encrypted"}
          </button>
        )}
        <Failure text={refused ? describe(refused) : (encryption.problem ?? undefined)} />
        {state === "loading" && <SignOut />}
      </SignedOut>
      {dialog}
    </>
  );
}
