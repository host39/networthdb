import { describe } from "@web/api/client";
import { TextField } from "@web/components/Ui/Controls";
import { Dialog } from "@web/components/Ui/Dialog";
import { Failure } from "@web/components/Ui/Failure";
import { type ReactNode, useState } from "react";

/** Asks for one name, to add something or to rename it. */
export function NameDialog({
  title,
  label = "Name",
  value = "",
  onSave,
  onClose,
  children,
}: {
  title: string;
  label?: string;
  value?: string;
  onSave: (name: string) => Promise<unknown>;
  onClose: () => void;
  /** At the start of the bottom bar. */
  children?: ReactNode;
}) {
  const [name, setName] = useState(value);
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState<string>();
  const submit = async () => {
    if (!name.trim()) return setProblem("Enter a name.");
    setBusy(true);
    setProblem(undefined);
    try {
      await onSave(name.trim());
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
      onSubmit={submit}
      foot={
        <>
          {children}
          <button type="button" className="btn" onClick={onClose}>
            Cancel
          </button>
          <button type="submit" className="btn btn-primary" disabled={busy}>
            Save
          </button>
        </>
      }
    >
      <TextField label={label} value={name} onChange={setName} data-autofocus />
      <Failure text={problem} />
    </Dialog>
  );
}
