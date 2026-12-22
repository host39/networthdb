import type { RestoredBackup } from "@networthdb/contracts";
import { useMutation } from "@tanstack/react-query";
import { exportBackup, restoreBackup } from "@web/api/books";
import { describe, saveFile } from "@web/api/client";
import { useWrite } from "@web/api/queries";
import { FileDrop } from "@web/components/Forms/FileDrop";
import { ConfirmDialog } from "@web/components/Ui/ConfirmDialog";
import { SwitchField, TextField } from "@web/components/Ui/Controls";
import { Failure } from "@web/components/Ui/Failure";
import { toast } from "@web/components/Ui/toasts";
import { count } from "@web/utils/count";
import { today } from "@web/utils/dates";
import { useState } from "react";

export function Backup() {
  return (
    <>
      <Export />
      <Restore />
    </>
  );
}

const SHORTEST = 12;

function Export() {
  const [password, setPassword] = useState("");
  const run = useMutation({
    meta: { quiet: true },
    mutationFn: async () =>
      saveFile(await exportBackup(password), `networthdb-backup-${today()}.zip`),
    onSuccess: (saved) => {
      if (!saved) return;
      setPassword("");
      toast("Backup saved");
    },
  });
  return (
    <form
      className="card card-body"
      onSubmit={(event) => {
        event.preventDefault();
        run.mutate();
      }}
    >
      <h2 className="card-heading mb-1.5">Export</h2>
      <p className="mb-3 text-muted">
        One encrypted ZIP with your accounts, transactions, rules, statements and their files. Mail
        sources and access tokens are not in it.
      </p>
      <div className="flex flex-wrap items-start gap-2.5">
        <TextField
          className="min-w-60 flex-1"
          label="ZIP Password"
          hint={`At least ${SHORTEST} characters. Without it nobody can open the backup, you included`}
          type="password"
          autoComplete="new-password"
          value={password}
          onChange={setPassword}
        />
        <button
          type="submit"
          className="btn btn-primary mt-[22px] h-[34px]"
          disabled={password.length < SHORTEST || run.isPending}
        >
          {run.isPending ? "Creating" : "Create Export"}
        </button>
      </div>
      <Failure text={run.error ? describe(run.error) : undefined} />
    </form>
  );
}

function Restore() {
  const [file, setFile] = useState<File | null>(null);
  const [password, setPassword] = useState("");
  const [replace, setReplace] = useState(false);
  const [asking, setAsking] = useState(false);
  const run = useWrite(restoreBackup, {
    quiet: true,
    after: () => {
      setFile(null);
      setPassword("");
      setReplace(false);
    },
  });
  const input = file && { file, password, replace };
  return (
    <form
      className="card card-body"
      onSubmit={(event) => {
        event.preventDefault();
        if (!input) return;
        if (replace) setAsking(true);
        else run.mutate(input);
      }}
    >
      <h2 className="card-heading mb-3">Restore</h2>
      <FileDrop
        title="Drop a Backup ZIP"
        note="A file from Export here"
        accept=".zip"
        file={file}
        onFile={setFile}
      />
      {file && (
        <div className="mt-3.5 flex flex-col items-start gap-3">
          <TextField
            className="w-full max-w-sm"
            label="ZIP Password"
            type="password"
            autoComplete="off"
            value={password}
            onChange={setPassword}
          />
          <SwitchField
            label="Replace Everything I Have Now"
            checked={replace}
            onChange={setReplace}
          />
          <button
            type="submit"
            className={`btn ${replace ? "btn-danger" : "btn-primary"}`}
            disabled={!password || run.isPending}
          >
            {run.isPending ? "Restoring" : "Restore Backup"}
          </button>
        </div>
      )}
      {run.data && <Restored result={run.data} />}
      <Failure text={!asking && run.error ? describe(run.error) : undefined} />
      {asking && input && (
        <ConfirmDialog
          title="Replace Everything?"
          action="Replace Everything"
          onConfirm={() => run.mutateAsync(input)}
          onClose={() => setAsking(false)}
        >
          Your accounts, transactions, rules and statements of today are deleted and the backup
          takes their place. This cannot be undone.
        </ConfirmDialog>
      )}
    </form>
  );
}

function Restored({ result }: { result: RestoredBackup }) {
  return (
    <p role="status" className="mt-3 rounded-[3px] bg-good-soft px-3 py-2 text-good">
      Restored {count(result.accounts, "account")}, {count(result.transactions, "transaction")},{" "}
      {count(result.statements, "statement")} and {count(result.files, "file")}.
    </p>
  );
}
