import { describe } from "@web/api/client";
import { connect } from "@web/api/device";
import { useFetchScope, useFetchWrite } from "@web/api/fetch-hooks";
import { PageTitle } from "@web/components/Layout/PageTitle";
import { SignedOut } from "@web/components/Layout/SignedOut";
import { SwitchField, TextField } from "@web/components/Ui/Controls";
import { Failure } from "@web/components/Ui/Failure";
import { isExposed } from "@web/utils/server";
import { useState } from "react";

/** The first page of the Linux and Android apps. */
export default function ConnectPage() {
  const [server, setServer] = useState("");
  const [accepted, setAccepted] = useState(false);
  const scope = useFetchScope();
  const run = useFetchWrite(() => connect(server), {
    quiet: true,
    refresh: false,
    after: () => scope.reset(),
  });
  const exposed = isExposed(server);
  return (
    <SignedOut title="Connect to Server" onSubmit={() => run.mutate()}>
      <PageTitle page="Connect to Server" />
      <TextField
        label="Server Address"
        hint="As you open it in a browser, such as https://networthdb.example.com"
        type="url"
        inputMode="url"
        value={server}
        onChange={setServer}
        autoCapitalize="none"
        autoComplete="url"
        autoFocus
        required
      />
      {exposed && (
        <div className="flex flex-col gap-2 rounded-[3px] bg-alert-soft px-3 py-2 text-alert">
          <p>
            This address is not encrypted. Others on the way can read what you send and take over
            your session.
          </p>
          <SwitchField label="Connect Anyway" checked={accepted} onChange={setAccepted} />
        </div>
      )}
      <button
        type="submit"
        className="btn btn-primary h-9"
        disabled={run.isPending || !server.trim() || (exposed && !accepted)}
      >
        {run.isPending ? "Connecting" : "Connect"}
      </button>
      <Failure text={run.error ? describe(run.error) : undefined} />
    </SignedOut>
  );
}
