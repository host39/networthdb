import type { Statement, StatementFile, StatementOverview } from "@networthdb/contracts";
import {
  deleteStatement,
  deleteStatementFile,
  reimportStatement,
  statementFile,
} from "@web/api/books";
import { describe, saveFile } from "@web/api/client";
import { useFetchWrite } from "@web/api/fetch-hooks";
import { ConfirmAnnualReplacement } from "@web/components/Accounts/ConfirmAnnualReplacement";
import { ConfirmDialog } from "@web/components/Ui/ConfirmDialog";
import { Failure } from "@web/components/Ui/Failure";
import { toast } from "@web/components/Ui/toasts";
import { isNative } from "@web/native";
import { longDate, longMonth, monthEnd, monthStart } from "@web/utils/dates";
import { money } from "@web/utils/money";
import {
  emptyMonths,
  isAnnual,
  type MonthState,
  periodName,
  statementOf,
} from "@web/utils/statements";
import { type ReactNode, useState } from "react";
import { LuCheck, LuDownload, LuEye, LuTrash2, LuUpload } from "react-icons/lu";

/** The neighbour that a mismatched month disagrees with, and by how much. */
function mismatch(overview: StatementOverview, state: MonthState) {
  const own = state.statement;
  if (!own || state.status !== "mismatch") return undefined;
  const [before, after] = [-1, 1].map((step) =>
    statementOf(overview, monthStart(state.month, step))
  );
  const ends = [
    {
      with: monthStart(state.month, 1),
      closing: own.closingBalance,
      opening: after?.openingBalance,
    },
    {
      with: monthStart(state.month, -1),
      closing: before?.closingBalance,
      opening: own.openingBalance,
    },
  ];
  for (const { with: month, closing, opening } of ends) {
    if (closing == null || opening == null || closing === opening) continue;
    return { month, closing, opening, difference: closing - opening };
  }
  return undefined;
}

export function StatementPanel({
  accountId,
  overview,
  state,
  onUpload,
}: {
  accountId: string;
  overview: StatementOverview;
  state: MonthState;
  onUpload: (period: string) => void;
}) {
  const { statement, month, status } = state;
  const wrong = mismatch(overview, state);
  const title = statement && isAnnual(statement) ? periodName(statement.period) : longMonth(month);
  return (
    <section aria-label="Statement" className="card card-body">
      <h2 className="card-heading mb-2">{title}</h2>
      {wrong && (
        <p className="mb-2">
          <span className="pill pill-caution">Balances Don't Match {longMonth(wrong.month)}</span>
        </p>
      )}
      {!statement && (
        <p className="text-muted">
          {status === "missing" && "No statement covers this month."}
          {status === "quiet" &&
            "No statement, and the balances around this month match, so nothing is missing."}
          {status === "not_due" && `The statement can be there after ${longDate(monthEnd(month))}.`}
        </p>
      )}
      {statement && (
        <Facts accountId={accountId} statement={statement} wrong={wrong} month={month} />
      )}
      <div className="mt-3 flex flex-wrap gap-2">
        {(statement || status !== "not_due") && (
          <button
            type="button"
            className="btn btn-small"
            onClick={() => onUpload(statement?.period ?? month.slice(0, 7))}
          >
            <LuUpload size={13} aria-hidden />
            {statement ? "Add File" : "Upload Statement"}
          </button>
        )}
        {statement && <StatementActions accountId={accountId} statement={statement} />}
      </div>
    </section>
  );
}

function StatementActions({ accountId, statement }: { accountId: string; statement: Statement }) {
  const [confirmMonths, setConfirmMonths] = useState<string[]>();
  const [remove, setRemove] = useState<Statement>();
  const again = useFetchWrite(
    (months?: string[]) => reimportStatement(accountId, statement.id, months),
    { done: "Ledger imported again from the statement", quiet: true }
  );
  const drop = useFetchWrite((id: string) => deleteStatement(accountId, id), {
    done: "Statement deleted",
    quiet: true,
  });
  return (
    <>
      <button
        type="button"
        className="btn btn-small"
        disabled={again.isPending}
        onClick={() => {
          void again
            .mutateAsync(undefined)
            .catch((error: unknown) => setConfirmMonths(emptyMonths(error)));
        }}
      >
        Re-Import Ledger
      </button>
      <button type="button" className="btn btn-small" onClick={() => setRemove(statement)}>
        Delete Statement
      </button>
      <Failure text={again.error && !confirmMonths ? describe(again.error) : undefined} />
      {confirmMonths && (
        <ConfirmAnnualReplacement
          key={confirmMonths.join(",")}
          months={confirmMonths}
          onConfirm={() =>
            again.mutateAsync(confirmMonths).catch((error: unknown) => {
              const months = emptyMonths(error);
              if (months) setConfirmMonths(months);
              throw error;
            })
          }
          onClose={() => {
            setConfirmMonths(undefined);
            again.reset();
          }}
        />
      )}
      {remove && (
        <ConfirmDialog
          title={`Delete ${periodName(remove.period)} Statement?`}
          action="Delete Statement"
          onConfirm={() => drop.mutateAsync(remove.id)}
          onClose={() => setRemove(undefined)}
        >
          <p>
            All files and ledger rows from this statement will be removed.
            {isAnnual(remove) && " The ledger will restore rows from the monthly files."}
          </p>
        </ConfirmDialog>
      )}
    </>
  );
}

function Facts({
  accountId,
  statement,
  wrong,
  month,
}: {
  accountId: string;
  statement: Statement;
  wrong: ReturnType<typeof mismatch>;
  month: string;
}) {
  const after = wrong && wrong.month > month;
  return (
    <>
      <Row name="Covers">
        {longDate(statement.from)} to {longDate(statement.to)}
      </Row>
      {statement.openingBalance !== null && (
        <Row name="Opening Balance">{money(statement.openingBalance)}</Row>
      )}
      {statement.closingBalance !== null && (
        <Row name="Closing Balance">{money(statement.closingBalance)}</Row>
      )}
      {wrong && (
        <>
          <Row name={`${longMonth(wrong.month)} ${after ? "Opening" : "Closing"}`}>
            {money(after ? wrong.opening : wrong.closing)}
          </Row>
          <Row name="Difference">
            <span className="text-money-out">{money(Math.abs(wrong.difference))}</span>
          </Row>
        </>
      )}
      <Row name="Files">
        <span className="flex flex-wrap justify-end gap-1.5">
          {statement.files.map((file) => (
            <FileButton
              key={file.format}
              accountId={accountId}
              statementId={statement.id}
              period={statement.period}
              file={file}
            />
          ))}
        </span>
      </Row>
      <Row name="Ledger">
        {statement.transactionsSynced ? (
          <span className="pill pill-good">
            <LuCheck size={12} aria-hidden />
            In the Ledger
          </span>
        ) : (
          <span className="pill">Not in the Ledger</span>
        )}
      </Row>
    </>
  );
}

function Row({ name, children }: { name: string; children: ReactNode }) {
  return (
    <div className="data-row">
      <span className="flex-none text-muted">{name}</span>
      <span className="num text-right font-semibold">{children}</span>
    </div>
  );
}

const FORMATS: Record<string, string> = {
  xlsx: "Excel",
  xls: "Excel (XLS)",
  txt: "Text",
  transactions: "Transactions",
};

const EXTENSIONS: Record<string, string> = { transactions: "csv" };

function FileButton({
  accountId,
  statementId,
  period,
  file: { format },
}: {
  accountId: string;
  statementId: string;
  period: string;
  file: StatementFile;
}) {
  // The apps have one window and no reader in it.
  const readable = format === "pdf" && !isNative();
  const open = async () => {
    // Opened with the press itself, or the browser takes it for a pop-up.
    const tab = readable ? window.open("", "_blank") : null;
    try {
      const blob = await statementFile(accountId, statementId, format);
      if (tab) {
        // Never as a page, whatever the file claims to be.
        tab.location.href = URL.createObjectURL(new Blob([blob], { type: "application/pdf" }));
      } else {
        const name = format === "transactions" ? `${period}-transactions` : period;
        await saveFile(blob, `${name}.${EXTENSIONS[format] ?? format}`);
      }
    } catch (error) {
      tab?.close();
      toast(describe(error), "bad");
    }
  };
  const label = FORMATS[format] ?? format.toUpperCase();
  return (
    <span className="inline-flex gap-1">
      <button type="button" className="btn btn-small" onClick={open}>
        {readable ? <LuEye size={13} aria-hidden /> : <LuDownload size={13} aria-hidden />}
        {label}
      </button>
      <RemoveFile accountId={accountId} statementId={statementId} format={format} label={label} />
    </span>
  );
}

function RemoveFile({
  accountId,
  statementId,
  format,
  label,
}: {
  accountId: string;
  statementId: string;
  format: string;
  label: string;
}) {
  const [ask, setAsk] = useState(false);
  const [months, setMonths] = useState<string[]>();
  const drop = useFetchWrite(
    (confirmed?: string[]) => deleteStatementFile(accountId, statementId, format, confirmed),
    { done: "Statement file deleted", quiet: true }
  );
  const close = () => {
    setAsk(false);
    setMonths(undefined);
  };
  const remove = (confirmed?: string[]) =>
    drop.mutateAsync(confirmed).catch((error: unknown) => {
      const affected = emptyMonths(error);
      if (affected) setMonths(affected);
      throw error;
    });
  return (
    <>
      <button
        type="button"
        className="btn btn-small"
        aria-label={`Delete ${label} File`}
        onClick={() => setAsk(true)}
      >
        <LuTrash2 size={13} aria-hidden />
      </button>
      {months ? (
        <ConfirmAnnualReplacement
          key={months.join(",")}
          months={months}
          onConfirm={() => remove(months)}
          onClose={close}
        />
      ) : (
        ask && (
          <ConfirmDialog
            title={`Delete ${label} File?`}
            action="Delete File"
            onConfirm={() => remove()}
            onClose={close}
          >
            <p>
              Deleting this file removes its ledger rows. Any remaining file can provide replacement
              rows.
            </p>
          </ConfirmDialog>
        )
      )}
    </>
  );
}
