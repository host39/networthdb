import type { MailedStatement, SyncJob } from "@networthdb/contracts";
import { approveMailedStatement, discardMailedStatement, pendingStatements } from "@web/api/books";
import { describe } from "@web/api/client";
import { useFetchWrite, useRead } from "@web/api/fetch-hooks";
import { ConfirmAnnualReplacement } from "@web/components/Accounts/ConfirmAnnualReplacement";
import { Failure } from "@web/components/Ui/Failure";
import { longDate } from "@web/utils/dates";
import { emptyMonths } from "@web/utils/statements";
import { useEffect, useState } from "react";

export function PendingMail({ accountId, job }: { accountId: string; job?: SyncJob }) {
  const pending = useRead({
    key: `statements:${accountId}:mail`,
    load: (signal) => pendingStatements(accountId, signal),
  });
  const refetch = pending.refetch;
  const progress = job?.report.pending ? `${job.id}/${job.report.pending}` : undefined;
  useEffect(() => {
    if (progress) void refetch();
  }, [progress, refetch]);
  if (pending.error) return <Failure text={describe(pending.error)} />;
  if (!pending.data?.length) return null;
  return (
    <section className="card card-body" aria-label="Statements From Mail">
      <h2 className="card-heading">Statements From Mail</h2>
      <ul className="mt-2">
        {pending.data.map((mail) => (
          <MailRow key={mail.id} accountId={accountId} mail={mail} />
        ))}
      </ul>
    </section>
  );
}

function MailRow({ accountId, mail }: { accountId: string; mail: MailedStatement }) {
  const [confirmMonths, setConfirmMonths] = useState<string[]>();
  const approve = useFetchWrite(
    (months?: string[]) => approveMailedStatement(accountId, mail.id, months),
    {
      done: (results) =>
        results.length ? "Statement accepted" : "Statement file already on this account",
      quiet: true,
    }
  );
  const discard = useFetchWrite(() => discardMailedStatement(accountId, mail.id), { quiet: true });
  const busy = approve.isPending || discard.isPending;
  const failure = discard.error ?? approve.error;
  return (
    <li className="border-t border-line py-2">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div className="min-w-0 break-words">
          <p className="font-semibold">{mail.name}</p>
          <p className="text-sm text-muted">
            {mail.sender}
            {mail.sent && ` · ${longDate(mail.sent)}`}
          </p>
        </div>
        <div className="flex gap-2">
          <button
            type="button"
            className="btn btn-small"
            onClick={() => discard.mutate()}
            disabled={busy}
          >
            Discard
          </button>
          <button
            type="button"
            className="btn btn-primary btn-small"
            onClick={() => {
              void approve
                .mutateAsync(undefined)
                .catch((error: unknown) => setConfirmMonths(emptyMonths(error)));
            }}
            disabled={busy}
          >
            Accept Statement
          </button>
        </div>
      </div>
      <Failure text={failure && !confirmMonths ? describe(failure) : undefined} />
      {confirmMonths && (
        <ConfirmAnnualReplacement
          key={confirmMonths.join(",")}
          months={confirmMonths}
          onConfirm={() =>
            approve.mutateAsync(confirmMonths).catch((error: unknown) => {
              const months = emptyMonths(error);
              if (months) setConfirmMonths(months);
              throw error;
            })
          }
          onClose={() => {
            setConfirmMonths(undefined);
            approve.reset();
          }}
        />
      )}
    </li>
  );
}
