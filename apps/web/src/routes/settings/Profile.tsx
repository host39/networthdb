import type { UserResponse } from "@rsauth/contracts";
import { useQuery } from "@tanstack/react-query";
import { saveDisplayName } from "@web/api/auth";
import { describe } from "@web/api/client";
import { meQuery, useWrite } from "@web/api/queries";
import { TextField } from "@web/components/Ui/Controls";
import { Failure } from "@web/components/Ui/Failure";
import { Loaded } from "@web/components/Ui/Page";
import { roleName } from "@web/utils/roles";
import { useState } from "react";

export function Profile() {
  const user = useQuery(meQuery);
  return <Loaded queries={[user]}>{() => user.data && <ProfileForm user={user.data} />}</Loaded>;
}

function ProfileForm({ user }: { user: UserResponse }) {
  const [name, setName] = useState(user.displayName);
  const save = useWrite(saveDisplayName, { quiet: true, done: "Name saved" });
  const changed = name.trim() !== "" && name.trim() !== user.displayName;
  return (
    <form
      className="card card-body"
      onSubmit={(event) => {
        event.preventDefault();
        save.mutate(name.trim());
      }}
    >
      <h2 className="card-heading mb-3">Profile</h2>
      <div className="form-grid">
        <TextField label="Name" value={name} onChange={setName} maxLength={80} />
        <TextField label="Username" value={user.username} readOnly />
        <TextField label="Role" value={roleName(user.role)} readOnly />
      </div>
      <Failure text={save.error ? describe(save.error) : undefined} />
      <button type="submit" className="btn btn-primary mt-4" disabled={!changed || save.isPending}>
        Save Name
      </button>
    </form>
  );
}
