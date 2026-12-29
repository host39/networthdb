import type { EnrollmentResponse, UserResponse, UserRole } from "@rsauth/contracts";
import {
  approveUser,
  deleteUser,
  inviteUser,
  listUsers,
  rejectUser,
  resetPassword,
  stepped,
  unlockUser,
  updateUser,
} from "@web/api/auth";
import { describe } from "@web/api/client";
import { useFetchWrite, useRead } from "@web/api/fetch-hooks";
import { useMe } from "@web/api/reads";
import { ConfirmDialog } from "@web/components/Ui/ConfirmDialog";
import { SelectField, SwitchField, TextField } from "@web/components/Ui/Controls";
import { CopyField } from "@web/components/Ui/CopyField";
import { Dialog } from "@web/components/Ui/Dialog";
import { Failure } from "@web/components/Ui/Failure";
import { Loaded } from "@web/components/Ui/Page";
import path from "@web/routes/path";
import { NotProven, useProof } from "@web/routes/settings/useProof";
import { dateTime, dayOf, longDate } from "@web/utils/dates";
import { ROLES, roleName } from "@web/utils/roles";
import { useState } from "react";
import { LuPlus } from "react-icons/lu";

const roleOptions = ROLES.map((role) => ({ value: role, label: roleName(role) }));
const isLocked = (user: UserResponse) =>
  !!user.lockedUntil && Date.parse(user.lockedUntil) > Date.now();

function Status({ user }: { user: UserResponse }) {
  if (user.pending) return <span className="pill pill-caution">Waits for Approval</span>;
  if (user.disabled) return <span className="pill">Disabled</span>;
  if (isLocked(user)) return <span className="pill pill-alert">Locked</span>;
  return <span className="pill pill-good">Active</span>;
}

export function Users() {
  const users = useRead({ key: "users", load: listUsers });
  const [editing, setEditing] = useState<UserResponse | "new" | null>(null);
  const [enrollment, setEnrollment] = useState<EnrollmentResponse | null>(null);
  const showLink = (created: EnrollmentResponse) => {
    setEditing(null);
    setEnrollment(created);
  };
  return (
    <section className="card card-body">
      <header className="mb-2.5 flex items-center justify-between gap-3">
        <h2 className="card-heading">Users</h2>
        <button
          type="button"
          className="btn btn-primary btn-small"
          onClick={() => setEditing("new")}
        >
          <LuPlus size={13} aria-hidden />
          Create User
        </button>
      </header>
      <Loaded queries={[users]}>
        {() => (
          <div className="overflow-x-auto">
            <table className="data-table">
              <thead>
                <tr>
                  <th>User</th>
                  <th>Role</th>
                  <th>Status</th>
                  <th className="hidden sm:table-cell">Since</th>
                  <th aria-label="Actions" />
                </tr>
              </thead>
              <tbody>
                {users.data?.items.map((user) => (
                  <tr key={user.id}>
                    <td>
                      <b className="block font-semibold">{user.username}</b>
                      <span className="text-xs text-muted">{user.displayName}</span>
                    </td>
                    <td>{roleName(user.role)}</td>
                    <td>
                      <Status user={user} />
                    </td>
                    <td className="hidden sm:table-cell">{longDate(dayOf(user.createdAt))}</td>
                    <td className="right">
                      <button
                        type="button"
                        className="btn btn-small"
                        onClick={() => setEditing(user)}
                      >
                        {user.pending ? "Review" : "Edit"}
                      </button>
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        )}
      </Loaded>
      {editing === "new" && <CreateUser onCreated={showLink} onClose={() => setEditing(null)} />}
      {editing && editing !== "new" && (
        <EditUser user={editing} onLink={showLink} onClose={() => setEditing(null)} />
      )}
      {enrollment && <LinkDialog enrollment={enrollment} onClose={() => setEnrollment(null)} />}
    </section>
  );
}

/** Changes to accounts need a recent second factor while the server has them on. */
function useStepped() {
  const { data: me } = useMe();
  const { ask, dialog } = useProof(me?.mfa?.factors ?? []);
  return { step: <T,>(change: () => Promise<T>) => stepped(ask, change), dialog };
}

/** Closing the question is no failure to show. */
const reason = (error: unknown) =>
  error && !(error instanceof NotProven) ? describe(error) : undefined;

function CreateUser({
  onCreated,
  onClose,
}: {
  onCreated: (created: EnrollmentResponse) => void;
  onClose: () => void;
}) {
  const [form, setForm] = useState({ username: "", displayName: "", role: "user" as UserRole });
  const set = (patch: Partial<typeof form>) => setForm({ ...form, ...patch });
  const { step, dialog } = useStepped();
  const add = useFetchWrite(
    (input: Parameters<typeof inviteUser>[0]) => step(() => inviteUser(input)),
    {
      quiet: true,
      after: onCreated,
    }
  );
  return (
    <Dialog
      title="Create User"
      width="small"
      onClose={onClose}
      onSubmit={() =>
        add.mutate({
          ...form,
          username: form.username.trim(),
          displayName: form.displayName.trim(),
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
            disabled={add.isPending || !form.username.trim() || !form.displayName.trim()}
          >
            Create User
          </button>
        </>
      }
    >
      <div className="flex flex-col gap-3.5">
        <TextField
          label="Name"
          value={form.displayName}
          onChange={(displayName) => set({ displayName })}
          data-autofocus
        />
        <TextField
          label="Username"
          hint="3 to 32 letters, digits or underscores"
          autoCapitalize="none"
          autoComplete="off"
          value={form.username}
          onChange={(username) => set({ username })}
        />
        <SelectField
          label="Role"
          value={form.role}
          options={roleOptions}
          onChange={(role) => set({ role: role as UserRole })}
        />
      </div>
      <Failure text={reason(add.error)} />
      {dialog}
    </Dialog>
  );
}

function EditUser({
  user,
  onLink,
  onClose,
}: {
  user: UserResponse;
  onLink: (created: EnrollmentResponse) => void;
  onClose: () => void;
}) {
  const { data: me } = useMe();
  const self = me?.id === user.id;
  const [role, setRole] = useState<UserRole>(user.role);
  const [name, setName] = useState(user.displayName);
  const [disabled, setDisabled] = useState(user.disabled);
  const [deleting, setDeleting] = useState(false);
  const { step, dialog } = useStepped();
  const save = useFetchWrite(
    () => step(() => updateUser(user.id, { role, disabled, displayName: name.trim() })),
    { quiet: true, done: "User saved", after: onClose }
  );
  const act = useFetchWrite((run: () => Promise<unknown>) => step(run), {
    quiet: true,
    after: onClose,
  });
  const link = useFetchWrite(() => step(() => resetPassword(user.id)), {
    quiet: true,
    after: onLink,
  });
  const drop = useFetchWrite(() => step(() => deleteUser(user.id)), {
    quiet: true,
    done: "User deleted",
  });
  const problem = save.error ?? act.error ?? link.error;
  return (
    <Dialog
      title={user.username}
      subtitle={user.pending ? "Signed up and waits for approval" : undefined}
      width="small"
      onClose={onClose}
      onSubmit={() => save.mutate()}
      foot={
        user.pending ? (
          <>
            <button
              type="button"
              className="btn btn-danger mr-auto"
              onClick={() => act.mutate(() => rejectUser(user.id))}
            >
              Reject
            </button>
            <button
              type="button"
              className="btn btn-primary"
              onClick={() => act.mutate(() => approveUser(user.id))}
            >
              Approve
            </button>
          </>
        ) : (
          <>
            {!self && (
              <button
                type="button"
                className="btn btn-danger mr-auto"
                onClick={() => setDeleting(true)}
              >
                Delete
              </button>
            )}
            <button type="button" className="btn" onClick={onClose}>
              Cancel
            </button>
            <button type="submit" className="btn btn-primary" disabled={save.isPending || self}>
              Save User
            </button>
          </>
        )
      }
    >
      {user.pending ? (
        <p>
          {user.displayName} signed up on {longDate(dayOf(user.createdAt))}. Approve only someone
          you know.
        </p>
      ) : (
        <div className="flex flex-col items-start gap-3.5 [&>label]:w-full">
          {self && <p className="text-muted">This is you. Change your name under Profile.</p>}
          <TextField label="Name" value={name} onChange={setName} disabled={self} maxLength={80} />
          <SelectField
            label="Role"
            value={role}
            options={roleOptions}
            disabled={self}
            onChange={(next) => setRole(next as UserRole)}
          />
          {!self && (
            <>
              <SwitchField
                label="Can Sign In"
                checked={!disabled}
                onChange={(can) => setDisabled(!can)}
              />
              <p className="text-xs text-muted">Saving signs them out everywhere.</p>
            </>
          )}
          <div className="flex flex-wrap gap-2">
            {!self && (
              <button
                type="button"
                className="btn btn-small"
                disabled={link.isPending}
                onClick={() => link.mutate()}
              >
                New Password Link
              </button>
            )}
            {isLocked(user) && (
              <button
                type="button"
                className="btn btn-small"
                onClick={() => act.mutate(() => unlockUser(user.id))}
              >
                Unlock
              </button>
            )}
          </div>
        </div>
      )}
      <Failure text={reason(problem)} />
      {deleting && (
        <ConfirmDialog
          title={`Delete ${user.username}?`}
          action="Delete User"
          onConfirm={() => drop.mutateAsync().then(onClose)}
          onClose={() => setDeleting(false)}
        >
          All their accounts, transactions and statements are deleted too. This cannot be undone.
        </ConfirmDialog>
      )}
      {dialog}
    </Dialog>
  );
}

function LinkDialog({
  enrollment: { user, enrollment, expiresAt },
  onClose,
}: {
  enrollment: EnrollmentResponse;
  onClose: () => void;
}) {
  // In the fragment, so it reaches no server log.
  const url = `${window.location.origin}${path.enroll}#${encodeURIComponent(enrollment)}`;
  return (
    <Dialog
      title="Password Link"
      onClose={onClose}
      foot={
        <button type="button" className="btn btn-primary" onClick={onClose}>
          Done
        </button>
      }
    >
      <p className="mb-3">
        Give this link to {user.displayName} only. It sets the password of {user.username} once, and
        works until {dateTime(expiresAt)}. It is not shown again.
      </p>
      <CopyField label="Link" value={url} />
    </Dialog>
  );
}
