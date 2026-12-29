import type { MailSource, SaveMailSourceRequest } from "@networthdb/contracts";
import { createSource, deleteSource, listSources, updateSource } from "@web/api/books";
import { describe } from "@web/api/client";
import { useFetchWrite, useRead } from "@web/api/fetch-hooks";
import { ConfirmDialog } from "@web/components/Ui/ConfirmDialog";
import { Segmented, TextField } from "@web/components/Ui/Controls";
import { Dialog } from "@web/components/Ui/Dialog";
import { Failure } from "@web/components/Ui/Failure";
import { Empty, Loaded } from "@web/components/Ui/Page";
import { useState } from "react";
import { LuPlus } from "react-icons/lu";

/** Where statement mails are read from. */
export function Sources() {
  const sources = useRead({ key: "sources", load: listSources });
  const [editing, setEditing] = useState<MailSource | "new" | null>(null);
  const [removing, setRemoving] = useState<MailSource | null>(null);
  const remove = useFetchWrite(deleteSource, { quiet: true, done: "Source removed" });
  return (
    <>
      <Loaded queries={[sources]}>
        {() =>
          sources.data?.length === 0 ? (
            <Empty title="No Statement Sources">
              Add a mailbox and Sync collects the statements your banks send there.
            </Empty>
          ) : (
            sources.data?.map((source) => (
              <SourceCard
                key={source.id}
                source={source}
                onEdit={() => setEditing(source)}
                onRemove={() => setRemoving(source)}
              />
            ))
          )
        }
      </Loaded>
      <button type="button" className="btn self-start" onClick={() => setEditing("new")}>
        <LuPlus size={14} aria-hidden />
        Add Source
      </button>
      {editing && (
        <SourceDialog
          source={editing === "new" ? undefined : editing}
          onClose={() => setEditing(null)}
        />
      )}
      {removing && (
        <ConfirmDialog
          title={`Remove ${removing.label}?`}
          action="Remove Source"
          onConfirm={() => remove.mutateAsync(removing.id)}
          onClose={() => setRemoving(null)}
        >
          Statements already collected from it stay.
        </ConfirmDialog>
      )}
    </>
  );
}

function SourceCard({
  source: { label, settings },
  onEdit,
  onRemove,
}: {
  source: MailSource;
  onEdit: () => void;
  onRemove: () => void;
}) {
  const rows =
    settings.kind === "imap"
      ? [
          ["Server", `${settings.host}:${settings.port}`],
          ["Username", settings.username],
          ["Folder", settings.folder],
        ]
      : [["Profile", settings.profile]];
  return (
    <section className="card card-body" aria-label={label}>
      <header className="mb-2.5 flex flex-wrap items-center gap-2">
        <h2 className="card-heading">{label}</h2>
        <span className="pill mr-auto">
          {settings.kind === "imap" ? "Email Inbox" : "Thunderbird"}
        </span>
        <button type="button" className="btn btn-small" onClick={onEdit}>
          Edit
        </button>
        <button type="button" className="btn btn-danger btn-small" onClick={onRemove}>
          Remove
        </button>
      </header>
      {rows.map(([name, value]) => (
        <div key={name} className="data-row">
          <span className="text-muted">{name}</span>
          <span className="min-w-0 text-right break-all">{value}</span>
        </div>
      ))}
    </section>
  );
}

type Kind = MailSource["settings"]["kind"];

function initial(source?: MailSource) {
  const settings = source?.settings;
  const imap = settings?.kind === "imap" ? settings : undefined;
  return {
    label: source?.label ?? "",
    kind: settings?.kind ?? ("imap" as Kind),
    host: imap?.host ?? "",
    port: String(imap?.port ?? 993),
    username: imap?.username ?? "",
    password: "",
    folder: imap?.folder ?? "INBOX",
    profile: settings?.kind === "thunderbird" ? settings.profile : "",
  };
}

function read(form: ReturnType<typeof initial>): SaveMailSourceRequest {
  const label = form.label.trim();
  if (form.kind === "thunderbird") {
    return { label, settings: { kind: "thunderbird", profile: form.profile.trim() } };
  }
  return {
    label,
    settings: {
      kind: "imap",
      host: form.host.trim(),
      port: Number(form.port) || undefined,
      username: form.username.trim(),
      password: form.password || undefined,
      folder: form.folder.trim() || undefined,
    },
  };
}

function SourceDialog({ source, onClose }: { source?: MailSource; onClose: () => void }) {
  const [form, setForm] = useState(() => initial(source));
  const set = (patch: Partial<typeof form>) => setForm({ ...form, ...patch });
  const save = useFetchWrite(
    (body: SaveMailSourceRequest) => (source ? updateSource(source.id, body) : createSource(body)),
    { quiet: true, done: "Source saved", after: onClose }
  );
  return (
    <Dialog
      title={source ? "Edit Source" : "Add Source"}
      onClose={onClose}
      onSubmit={() => save.mutate(read(form))}
      foot={
        <>
          <button type="button" className="btn" onClick={onClose}>
            Cancel
          </button>
          <button
            type="submit"
            className="btn btn-primary"
            disabled={save.isPending || !form.label.trim()}
          >
            Save Source
          </button>
        </>
      }
    >
      <div className="form-grid">
        <div className="sm:col-span-2">
          <Segmented<Kind>
            label="Kind"
            value={form.kind}
            options={[
              { value: "imap", label: "Email Inbox" },
              { value: "thunderbird", label: "Thunderbird Profile" },
            ]}
            onChange={(kind) => set({ kind })}
          />
        </div>
        <TextField
          className="sm:col-span-2"
          label="Label"
          value={form.label}
          onChange={(label) => set({ label })}
          data-autofocus
        />
        {form.kind === "thunderbird" ? (
          <TextField
            className="sm:col-span-2"
            label="Profile Folder"
            hint="Its name inside the server's THUNDERBIRD_DIR"
            value={form.profile}
            onChange={(profile) => set({ profile })}
          />
        ) : (
          <>
            <TextField
              label="Host"
              placeholder="imap.example.com"
              value={form.host}
              onChange={(host) => set({ host })}
            />
            <TextField
              label="Port"
              hint="Always with TLS"
              inputMode="numeric"
              value={form.port}
              onChange={(port) => set({ port })}
            />
            <TextField
              label="Username"
              autoComplete="off"
              value={form.username}
              onChange={(username) => set({ username })}
            />
            <TextField
              label="Password"
              hint={source ? "Leave empty to keep the one saved" : "Gmail needs an app password"}
              type="password"
              autoComplete="new-password"
              value={form.password}
              onChange={(password) => set({ password })}
            />
            <TextField label="Folder" value={form.folder} onChange={(folder) => set({ folder })} />
          </>
        )}
      </div>
      <Failure text={save.error ? describe(save.error) : undefined} />
    </Dialog>
  );
}
