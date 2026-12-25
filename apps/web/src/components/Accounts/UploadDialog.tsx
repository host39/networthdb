import type { UploadOutcome } from "@networthdb/contracts";
import { useQuery } from "@tanstack/react-query";
import { uploadStatement } from "@web/api/books";
import { describe } from "@web/api/client";
import { accountsQuery, useWrite } from "@web/api/queries";
import { ConfirmAnnualReplacement } from "@web/components/Accounts/ConfirmAnnualReplacement";
import { FileDrop } from "@web/components/Forms/FileDrop";
import { SelectField, TextField } from "@web/components/Ui/Controls";
import { Dialog } from "@web/components/Ui/Dialog";
import { Failure } from "@web/components/Ui/Failure";
import { accountName, hasStatements } from "@web/utils/accounts";
import { count } from "@web/utils/count";
import { parseMoney } from "@web/utils/money";
import { emptyMonths, periodName } from "@web/utils/statements";
import { useState } from "react";

const FORMATS = ".pdf,.csv,.xlsx,.xls,.zip";

/** Uploads one file to an account. A ZIP archive can hold several statements. */
export function UploadDialog({
  accountId: given = "",
  period: givenPeriod = "",
  onClose,
}: {
  accountId?: string;
  period?: string;
  onClose: () => void;
}) {
  const { data: accounts = [] } = useQuery(accountsQuery);
  const [accountId, setAccountId] = useState(given);
  const [file, setFile] = useState<File | null>(null);
  const [period, setPeriod] = useState(givenPeriod);
  const [opening, setOpening] = useState("");
  const [closing, setClosing] = useState("");
  const [outcomes, setOutcomes] = useState<UploadOutcome[] | null>(null);
  const [problem, setProblem] = useState<string>();
  const [confirmMonths, setConfirmMonths] = useState<string[]>();
  const upload = useWrite(uploadFor(accountId), { quiet: true, after: setOutcomes });

  const submit = () => {
    if (!accountId) return setProblem("Choose an account.");
    if (!file) return setProblem("Choose a file.");
    const [openingBalance, closingBalance] = [opening, closing].map(parseMoney);
    if ((opening && openingBalance === undefined) || (closing && closingBalance === undefined)) {
      return setProblem("Enter balances as numbers.");
    }
    setProblem(undefined);
    void upload
      .mutateAsync({ file, period: period.trim() || undefined, openingBalance, closingBalance })
      .catch((error: unknown) => setConfirmMonths(emptyMonths(error)));
  };

  if (outcomes) return <Outcomes outcomes={outcomes} onClose={onClose} />;
  if (confirmMonths && upload.variables) {
    const input = upload.variables;
    return (
      <ConfirmAnnualReplacement
        key={confirmMonths.join(",")}
        months={confirmMonths}
        onConfirm={() =>
          upload
            .mutateAsync({ ...input, replaceEmptyMonths: confirmMonths })
            .catch((error: unknown) => {
              const months = emptyMonths(error);
              if (months) setConfirmMonths(months);
              throw error;
            })
        }
        onClose={() => {
          setConfirmMonths(undefined);
          upload.reset();
        }}
      />
    );
  }
  return (
    <Dialog
      title="Upload Statement"
      onClose={onClose}
      onSubmit={submit}
      foot={
        <>
          <button type="button" className="btn" onClick={onClose}>
            Cancel
          </button>
          <button type="submit" className="btn btn-primary" disabled={upload.isPending}>
            {upload.isPending ? "Reading the File" : "Upload"}
          </button>
        </>
      }
    >
      <div className="flex flex-col gap-3.5">
        <SelectField
          label="Account"
          value={accountId}
          disabled={given !== ""}
          options={[
            { value: "", label: "Choose an Account" },
            ...accounts
              .filter((account) => hasStatements(account.accountType))
              .map((account) => ({ value: account.id, label: accountName(account) })),
          ]}
          onChange={setAccountId}
        />
        <FileDrop
          title="Drop a Statement"
          note="PDF, CSV, Excel, or a ZIP archive of them, up to 20 MB"
          accept={FORMATS}
          file={file}
          onFile={setFile}
        />
        <details>
          <summary className="cursor-pointer font-medium">
            When the File Does Not Say Its Month or Balances
          </summary>
          <div className="mt-3 grid gap-3 sm:grid-cols-3">
            <TextField
              label="Period"
              hint="2026-06, 2026 or FY25-2026"
              value={period}
              onChange={setPeriod}
            />
            <TextField
              label="Opening Balance (₹)"
              inputMode="decimal"
              value={opening}
              onChange={setOpening}
            />
            <TextField
              label="Closing Balance (₹)"
              inputMode="decimal"
              value={closing}
              onChange={setClosing}
            />
          </div>
        </details>
      </div>
      <Failure text={problem ?? (upload.error ? describe(upload.error) : undefined)} />
    </Dialog>
  );
}

function uploadFor(accountId: string) {
  return (input: Parameters<typeof uploadStatement>[1]) => uploadStatement(accountId, input);
}

function Outcomes({ outcomes, onClose }: { outcomes: UploadOutcome[]; onClose: () => void }) {
  return (
    <Dialog
      title="Statement Uploaded"
      width="small"
      onClose={onClose}
      foot={
        <button type="button" className="btn btn-primary" onClick={onClose} data-autofocus>
          Done
        </button>
      }
    >
      <ul>
        {outcomes.map(({ statement, transactions }) => (
          <li key={statement.id} className="data-row first:border-t-0">
            <b className="font-semibold">{periodName(statement.period)}</b>
            <span className="text-muted">
              {transactions === null
                ? "Stored, no new transactions"
                : `${count(transactions, "Transaction")} added`}
            </span>
          </li>
        ))}
      </ul>
    </Dialog>
  );
}
