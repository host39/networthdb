import type { AccountDetails } from "@networthdb/contracts";
import { deleteAccount, getAccount, listTransactions, updateAccount } from "@web/api/books";
import { describe } from "@web/api/client";
import { useFetchWrite, useRead } from "@web/api/fetch-hooks";
import { AccountForm, accountRequest, accountValues } from "@web/components/Accounts/AccountForm";
import { ConfirmDialog } from "@web/components/Ui/ConfirmDialog";
import { Failure } from "@web/components/Ui/Failure";
import { Loaded } from "@web/components/Ui/Page";
import { AccountPage } from "@web/routes/account/AccountPage";
import path from "@web/routes/path";
import { accountName } from "@web/utils/accounts";
import { countAll } from "@web/utils/count";
import { useState } from "react";
import { useNavigate } from "react-router-dom";

export default function AccountDetailsPage() {
  return (
    <AccountPage tab="details">
      {(account) => <Details key={account.id} id={account.id} />}
    </AccountPage>
  );
}

function Details({ id }: { id: string }) {
  const account = useRead({ key: `accounts:${id}`, load: (signal) => getAccount(id, signal) });
  return (
    <Loaded queries={[account]}>
      {() => account.data && <DetailsForm account={account.data} />}
    </Loaded>
  );
}

function DetailsForm({ account }: { account: AccountDetails }) {
  const [values, setValues] = useState(() => accountValues(account));
  const [problem, setProblem] = useState<string>();
  const [deleting, setDeleting] = useState(false);
  const save = useFetchWrite(
    (body: Parameters<typeof updateAccount>[1]) => updateAccount(account.id, body),
    { quiet: true, done: "Account saved" }
  );
  const submit = () => {
    const request = accountRequest(values);
    if (typeof request === "string") return setProblem(request);
    setProblem(undefined);
    // What the form leaves empty is cleared.
    const { variant = null, closingDate = null, mail = null, statement = null, ...rest } = request;
    save.mutate({ ...rest, variant, closingDate, mail, statement });
  };
  return (
    <div className="grid max-w-3xl gap-3 md:gap-5">
      <form
        className="card"
        noValidate
        onSubmit={(event) => {
          event.preventDefault();
          submit();
        }}
      >
        <div className="card-body">
          <AccountForm values={values} onChange={setValues} />
          <Failure text={problem ?? (save.error ? describe(save.error) : undefined)} />
        </div>
        <div className="dialog-foot">
          <button type="button" className="btn" onClick={() => setValues(accountValues(account))}>
            Discard Changes
          </button>
          <button type="submit" className="btn btn-primary" disabled={save.isPending}>
            Save Account
          </button>
        </div>
      </form>
      <section className="card card-body flex flex-wrap items-center justify-between gap-3">
        <div>
          <h2 className="card-heading">Delete Account</h2>
          <p className="text-muted">
            For an account opened by mistake. Give one you closed a closing date.
          </p>
        </div>
        <button type="button" className="btn btn-danger" onClick={() => setDeleting(true)}>
          Delete Account
        </button>
      </section>
      {deleting && <DeleteDialog account={account} onClose={() => setDeleting(false)} />}
    </div>
  );
}

function DeleteDialog({ account, onClose }: { account: AccountDetails; onClose: () => void }) {
  const navigate = useNavigate();
  const page = { limit: 1 };
  const { data } = useRead({
    key: `transactions:${JSON.stringify([account.id, EVERYTHING, page])}`,
    load: (signal) => listTransactions(account.id, EVERYTHING, page, signal),
  });
  const drop = useFetchWrite(() => deleteAccount(account.id), {
    quiet: true,
    done: "Account deleted",
  });
  return (
    <ConfirmDialog
      title={`Delete ${accountName(account)}?`}
      action="Delete Account"
      onConfirm={() => drop.mutateAsync().then(() => navigate(path.accounts))}
      onClose={onClose}
    >
      Its statements and files go too
      {data && data.total > 0 && `, and ${countAll(data.total, "transaction").toLowerCase()}`}. This
      cannot be undone.
    </ConfirmDialog>
  );
}

const EVERYTHING = { from: "1900-01-01", to: "2999-12-31" };
