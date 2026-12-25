import { ConfirmDialog } from "@web/components/Ui/ConfirmDialog";
import { periodName } from "@web/utils/statements";

export function ConfirmAnnualReplacement({
  months,
  onConfirm,
  onClose,
}: {
  months: string[];
  onConfirm: () => Promise<unknown>;
  onClose: () => void;
}) {
  return (
    <ConfirmDialog
      title="Replace Monthly Ledger Rows?"
      action="Replace Rows"
      onConfirm={onConfirm}
      onClose={onClose}
    >
      <p>The annual statement has no transactions for these months:</p>
      <ul className="my-2 list-disc pl-5">
        {months.map((month) => (
          <li key={month}>{periodName(month)}</li>
        ))}
      </ul>
      <p>
        Continuing removes those months’ rows from the ledger. The monthly files stay available.
      </p>
    </ConfirmDialog>
  );
}
