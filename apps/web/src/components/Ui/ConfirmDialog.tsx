import { describe } from "@web/api/client";
import { Dialog } from "@web/components/Ui/Dialog";
import { Failure } from "@web/components/Ui/Failure";
import { type ReactNode, useState } from "react";

type ConfirmDialogProps = {
  title: string;
  /** The button's words, such as "Delete Rule". */
  action: string;
  onConfirm: () => Promise<unknown>;
  onClose: () => void;
  children: ReactNode;
};

/** Asks before something that cannot be taken back. Focus starts on Cancel. */
export function ConfirmDialog({ title, action, onConfirm, onClose, children }: ConfirmDialogProps) {
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState<string>();
  const confirm = async () => {
    setBusy(true);
    setProblem(undefined);
    try {
      await onConfirm();
      onClose();
    } catch (error) {
      setProblem(describe(error));
      setBusy(false);
    }
  };
  return (
    <Dialog
      title={title}
      width="small"
      onClose={onClose}
      foot={
        <>
          <button type="button" className="btn" onClick={onClose} data-autofocus>
            Cancel
          </button>
          <button type="button" className="btn btn-danger" disabled={busy} onClick={confirm}>
            {action}
          </button>
        </>
      }
    >
      {children}
      <Failure text={problem} />
    </Dialog>
  );
}
