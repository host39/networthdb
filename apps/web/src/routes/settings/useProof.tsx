import type { MfaFactor } from "@rsauth/contracts";
import { type Ask, keyProof, keysSupported, type Proof } from "@web/api/auth";
import { describe } from "@web/api/client";
import { TextField } from "@web/components/Ui/Controls";
import { Dialog } from "@web/components/Ui/Dialog";
import { Failure } from "@web/components/Ui/Failure";
import { useCallback, useState } from "react";
import { LuKeyRound } from "react-icons/lu";

/** Thrown when the person closes the question. Nothing is shown for it. */
export class NotProven extends Error {}

type Question = {
  again: boolean;
  answer: (proof: Proof) => void;
  refuse: (error: Error) => void;
};

/** Asks for a second factor before a change to the account's security. */
export function useProof(factors: MfaFactor[]) {
  const [question, setQuestion] = useState<Question | null>(null);
  const ask: Ask = useCallback(
    (again) =>
      new Promise((answer, refuse) => {
        setQuestion({ again, answer, refuse });
      }),
    []
  );
  const dialog = question && (
    <ProofDialog
      key={String(question.again)}
      again={question.again}
      factors={factors}
      onProof={(proof) => {
        setQuestion(null);
        question.answer(proof);
      }}
      onClose={() => {
        setQuestion(null);
        question.refuse(new NotProven());
      }}
    />
  );
  return { ask, dialog };
}

function ProofDialog({
  again,
  factors,
  onProof,
  onClose,
}: {
  again: boolean;
  factors: MfaFactor[];
  onProof: (proof: Proof) => void;
  onClose: () => void;
}) {
  const [code, setCode] = useState("");
  const [problem, setProblem] = useState<string>();
  const byKey = factors.includes("webauthn") && keysSupported();
  const askKey = () => {
    setProblem(undefined);
    keyProof().then(onProof, (error) => setProblem(describe(error)));
  };
  return (
    <Dialog
      title="Confirm It's You"
      width="small"
      onClose={onClose}
      onSubmit={() => {
        if (code.trim()) onProof({ code: code.trim() });
      }}
      foot={
        <>
          <button type="button" className="btn" onClick={onClose}>
            Cancel
          </button>
          <button type="submit" className="btn btn-primary" disabled={!code.trim()}>
            Confirm
          </button>
        </>
      }
    >
      {again && <p className="mb-3">Every code works once. Enter the next one.</p>}
      {byKey && (
        <button type="button" className="btn mb-3 w-full" onClick={askKey}>
          <LuKeyRound size={15} aria-hidden />
          Use Security Key
        </button>
      )}
      <TextField
        label="Authenticator or Recovery Code"
        value={code}
        onChange={setCode}
        autoComplete="one-time-code"
        data-autofocus
      />
      <Failure text={problem} />
    </Dialog>
  );
}
