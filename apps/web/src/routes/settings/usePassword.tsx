import { useMutation } from "@tanstack/react-query";
import { confirmPassword } from "@web/api/auth";
import { describe } from "@web/api/client";
import { TextField } from "@web/components/Ui/Controls";
import { Dialog } from "@web/components/Ui/Dialog";
import { Failure } from "@web/components/Ui/Failure";
import { NotProven } from "@web/routes/settings/useProof";
import { useCallback, useState } from "react";

type Question = { answer: () => void; refuse: (error: Error) => void };

/** Asks for the password before the account gets its first second factor. */
export function usePassword() {
  const [question, setQuestion] = useState<Question | null>(null);
  const confirm = useCallback(
    () => new Promise<void>((answer, refuse) => setQuestion({ answer, refuse })),
    []
  );
  const dialog = question && (
    <PasswordQuestion
      onDone={() => {
        setQuestion(null);
        question.answer();
      }}
      onClose={() => {
        setQuestion(null);
        question.refuse(new NotProven());
      }}
    />
  );
  return { confirm, dialog };
}

function PasswordQuestion({ onDone, onClose }: { onDone: () => void; onClose: () => void }) {
  const [password, setPassword] = useState("");
  const check = useMutation({
    meta: { quiet: true },
    mutationFn: () => confirmPassword(password),
    onSuccess: onDone,
  });
  return (
    <Dialog
      title="Confirm Your Password"
      width="small"
      onClose={onClose}
      onSubmit={() => check.mutate()}
      foot={
        <>
          <button type="button" className="btn" onClick={onClose}>
            Cancel
          </button>
          <button type="submit" className="btn btn-primary" disabled={check.isPending || !password}>
            Confirm
          </button>
        </>
      }
    >
      <TextField
        label="Password"
        type="password"
        autoComplete="current-password"
        value={password}
        onChange={setPassword}
        data-autofocus
      />
      <Failure text={check.error ? describe(check.error) : undefined} />
    </Dialog>
  );
}
