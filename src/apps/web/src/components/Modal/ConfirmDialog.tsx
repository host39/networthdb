import { DangerButton, PrimaryButton, SecondaryButton } from "@web/components/Button";
import { Dialog } from "@web/components/Modal/Dialog";
import { useEffect, useRef } from "react";

type ConfirmDialogProps = {
  open: boolean;
  title: string;
  message: string;
  confirmLabel: string;
  /** "danger" for actions that delete or cannot be undone. */
  tone?: "danger" | "default";
  onConfirm: () => void;
  onCancel: () => void;
};

/**
 * Asks the user to confirm an action. Used instead of `window.confirm`, which cannot be styled,
 * is skipped by some embedded browsers, and blocks the whole page.
 */
export function ConfirmDialog({
  open,
  title,
  message,
  confirmLabel,
  tone = "default",
  onConfirm,
  onCancel,
}: ConfirmDialogProps) {
  const cancelRef = useRef<HTMLButtonElement>(null);
  const ConfirmButton = tone === "danger" ? DangerButton : PrimaryButton;

  // Focus starts on Cancel, so Enter right after opening does not confirm by accident.
  useEffect(() => {
    if (open) {
      cancelRef.current?.focus();
    }
  }, [open]);

  return (
    <Dialog
      open={open}
      onClose={onCancel}
      title={title}
      size="sm"
      stacked
      footer={
        <>
          <SecondaryButton ref={cancelRef} type="button" onClick={onCancel}>
            Cancel
          </SecondaryButton>
          <ConfirmButton type="button" onClick={onConfirm}>
            {confirmLabel}
          </ConfirmButton>
        </>
      }
    >
      <p className="text-sm text-slate-600">{message}</p>
    </Dialog>
  );
}
