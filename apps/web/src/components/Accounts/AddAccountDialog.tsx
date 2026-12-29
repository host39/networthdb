import type { Account, CreateAccountRequest } from "@networthdb/contracts";
import { createAccount } from "@web/api/books";
import { describe } from "@web/api/client";
import { useFetchWrite } from "@web/api/fetch-hooks";
import { AccountForm, accountRequest, accountValues } from "@web/components/Accounts/AccountForm";
import { Dialog } from "@web/components/Ui/Dialog";
import { Failure } from "@web/components/Ui/Failure";
import { useState } from "react";

export function AddAccountDialog({
  onAdded,
  onClose,
}: {
  onAdded: (account: Account) => void;
  onClose: () => void;
}) {
  const [values, setValues] = useState(() => accountValues());
  const [problem, setProblem] = useState<string>();
  const add = useFetchWrite((input: CreateAccountRequest) => createAccount(input), {
    quiet: true,
    done: "Account added",
    after: onAdded,
  });
  const submit = () => {
    const input = accountRequest(values);
    if (typeof input === "string") return setProblem(input);
    setProblem(undefined);
    add.mutate(input);
  };
  return (
    <Dialog
      title="Add Account"
      width="large"
      onClose={onClose}
      onSubmit={submit}
      foot={
        <>
          <button type="button" className="btn" onClick={onClose}>
            Cancel
          </button>
          <button type="submit" className="btn btn-primary" disabled={add.isPending}>
            Add Account
          </button>
        </>
      }
    >
      <AccountForm values={values} onChange={setValues} />
      <Failure text={problem ?? (add.error ? describe(add.error) : undefined)} />
    </Dialog>
  );
}
