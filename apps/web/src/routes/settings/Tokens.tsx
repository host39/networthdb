import type { AccessTokenScope } from "@rsauth/contracts";
import { useQuery } from "@tanstack/react-query";
import { createToken, deleteToken } from "@web/api/auth";
import { ApiError, describe } from "@web/api/client";
import { tokensQuery, useWrite } from "@web/api/queries";
import { ConfirmDialog } from "@web/components/Ui/ConfirmDialog";
import { Segmented, SelectField, TextField } from "@web/components/Ui/Controls";
import { CopyField } from "@web/components/Ui/CopyField";
import { Dialog } from "@web/components/Ui/Dialog";
import { Failure } from "@web/components/Ui/Failure";
import { Loaded } from "@web/components/Ui/Page";
import { ago, dayOf, longDate } from "@web/utils/dates";
import { useState } from "react";
import { LuPlus } from "react-icons/lu";

const DAYS = [30, 90, 180, 365];

/** Tokens for programs such as the MCP server, which lets an AI client read the books. */
export function Tokens() {
  const tokens = useQuery(tokensQuery);
  const [adding, setAdding] = useState(false);
  const [removing, setRemoving] = useState<{ id: string; name: string } | null>(null);
  const remove = useWrite(deleteToken, { quiet: true, done: "Token deleted" });
  // The routes are only there while the server has access tokens on.
  const off = tokens.error instanceof ApiError && tokens.error.status === 404;
  return (
    <section className="card card-body">
      <header className="mb-2.5 flex items-center justify-between gap-3">
        <h2 className="card-heading">Access Tokens</h2>
        {!off && (
          <button
            type="button"
            className="btn btn-primary btn-small"
            onClick={() => setAdding(true)}
          >
            <LuPlus size={13} aria-hidden />
            New Token
          </button>
        )}
      </header>
      <p className="mb-3 text-muted">
        A token lets a program use your books without your password, such as the MCP server for an
        AI client. It cannot change your sign-in, mail sources or backups.
      </p>
      {off ? (
        <p>Access tokens are off on this server. AUTH_ACCESS_TOKENS=true turns them on.</p>
      ) : (
        <Loaded queries={[tokens]}>
          {() => (
            <ul>
              {tokens.data?.items.length === 0 && (
                <li className="data-row text-muted">No Tokens Yet</li>
              )}
              {tokens.data?.items.map((token) => (
                <li key={token.id} className="data-row">
                  <div className="min-w-0">
                    <p className="truncate font-medium">{token.name}</p>
                    <p className="text-xs text-muted">
                      {token.lastUsedAt ? `Used ${ago(token.lastUsedAt)}` : "Never Used"} · Ends{" "}
                      {longDate(dayOf(token.expiresAt))}
                    </p>
                  </div>
                  <span className="flex items-center gap-2">
                    <span className="pill">
                      {token.scopes.includes("write") ? "Read and Change" : "Read Only"}
                    </span>
                    <button
                      type="button"
                      className="btn btn-danger btn-small"
                      onClick={() => setRemoving(token)}
                    >
                      Delete
                    </button>
                  </span>
                </li>
              ))}
            </ul>
          )}
        </Loaded>
      )}
      {adding && <TokenDialog onClose={() => setAdding(false)} />}
      {removing && (
        <ConfirmDialog
          title={`Delete ${removing.name}?`}
          action="Delete Token"
          onConfirm={() => remove.mutateAsync(removing.id)}
          onClose={() => setRemoving(null)}
        >
          Programs that use it stop working right away.
        </ConfirmDialog>
      )}
    </section>
  );
}

function TokenDialog({ onClose }: { onClose: () => void }) {
  const [name, setName] = useState("");
  const [access, setAccess] = useState<AccessTokenScope>("read");
  const [days, setDays] = useState("90");
  const add = useWrite(createToken, { quiet: true });
  if (add.data) {
    return (
      <Dialog
        title="Token Created"
        onClose={onClose}
        foot={
          <button type="button" className="btn btn-primary" onClick={onClose}>
            Done
          </button>
        }
      >
        <p className="mb-3">Copy it now. It is not shown again.</p>
        <CopyField label="Access Token" value={add.data.token} />
      </Dialog>
    );
  }
  return (
    <Dialog
      title="New Access Token"
      width="small"
      onClose={onClose}
      onSubmit={() =>
        add.mutate({
          name: name.trim(),
          scopes: access === "write" ? ["read", "write"] : ["read"],
          expiresInDays: Number(days),
        })
      }
      foot={
        <>
          <button type="button" className="btn" onClick={onClose}>
            Cancel
          </button>
          <button
            type="submit"
            className="btn btn-primary"
            disabled={!name.trim() || add.isPending}
          >
            Create Token
          </button>
        </>
      }
    >
      <div className="flex flex-col gap-3.5">
        <TextField
          label="Name"
          hint="What uses it, such as the name of your AI client"
          value={name}
          onChange={setName}
          maxLength={80}
          data-autofocus
        />
        <div>
          <span className="field-label">May</span>
          <Segmented
            label="May"
            value={access}
            options={[
              { value: "read", label: "Read Only" },
              { value: "write", label: "Read and Change" },
            ]}
            onChange={setAccess}
          />
        </div>
        <SelectField
          label="Ends After"
          value={days}
          options={DAYS.map((number) => ({ value: String(number), label: `${number} Days` }))}
          onChange={setDays}
        />
      </div>
      <Failure text={add.error ? describe(add.error) : undefined} />
    </Dialog>
  );
}
