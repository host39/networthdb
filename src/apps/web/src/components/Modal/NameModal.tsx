import { PrimaryButton, SecondaryButton } from "@web/components/Button";
import { FormErrorSummary } from "@web/components/Fields/FormErrorSummary";
import { FormRow } from "@web/components/Fields/FormRow";
import { StackedModalShell } from "@web/contexts/Settings/components/StackedModalShell";
import { errorMessage } from "@web/utils/errors";
import { type SubmitEvent, useEffect, useState } from "react";

type NameModalProps = {
  isOpen: boolean;
  title: string;
  initialName?: string;
  /** Shown when saving fails without a message from the server. */
  failure: string;
  save: (name: string) => Promise<unknown>;
  onClose: () => void;
  onSaved: () => void;
};

/** A dialog that creates or renames something that has only a name. */
export function NameModal({
  isOpen,
  title,
  initialName = "",
  failure,
  save,
  onClose,
  onSaved,
}: NameModalProps) {
  const [name, setName] = useState(initialName);
  const [submitting, setSubmitting] = useState(false);
  const [errorMessages, setErrorMessages] = useState<string[]>([]);

  useEffect(() => {
    if (isOpen) {
      setName(initialName);
      setErrorMessages([]);
      setSubmitting(false);
    }
  }, [isOpen, initialName]);

  async function handleSubmit(event: SubmitEvent<HTMLFormElement>) {
    event.preventDefault();
    const trimmed = name.trim();
    if (!trimmed) {
      setErrorMessages(["Name is required."]);
      return;
    }
    setSubmitting(true);
    setErrorMessages([]);
    try {
      await save(trimmed);
      onSaved();
      onClose();
    } catch (error) {
      setErrorMessages([errorMessage(error, failure)]);
    } finally {
      setSubmitting(false);
    }
  }

  return (
    <StackedModalShell isOpen={isOpen} title={title} onClose={onClose}>
      <form onSubmit={handleSubmit} className="space-y-4">
        <FormErrorSummary messages={errorMessages} />
        <FormRow label="Name">
          <input
            type="text"
            className="form-input w-full"
            value={name}
            onChange={(event) => setName(event.target.value)}
            maxLength={64}
          />
        </FormRow>
        <div className="flex justify-end gap-2">
          <SecondaryButton type="button" onClick={onClose} disabled={submitting}>
            Cancel
          </SecondaryButton>
          <PrimaryButton type="submit" disabled={submitting}>
            Save
          </PrimaryButton>
        </div>
      </form>
    </StackedModalShell>
  );
}
