import type { Transaction, TransactionInput } from "@networthdb/contracts";
import { createTransaction, deleteTransactions, updateTransaction } from "@web/api/books";
import { describe } from "@web/api/client";
import { useFetchWrite } from "@web/api/fetch-hooks";
import { CategoryFields } from "@web/components/Forms/CategoryFields";
import { type Choices, useChoices } from "@web/components/Forms/choices";
import { ConfirmDialog } from "@web/components/Ui/ConfirmDialog";
import { PickField, SelectField, TextField } from "@web/components/Ui/Controls";
import { Dialog } from "@web/components/Ui/Dialog";
import { Failure } from "@web/components/Ui/Failure";
import { toast } from "@web/components/Ui/toasts";
import { isOwn } from "@web/utils/accounts";
import { today } from "@web/utils/dates";
import { money, moneyField, parseMoney } from "@web/utils/money";
import { useState } from "react";
import { LuFileText, LuTrash2 } from "react-icons/lu";

type Form = {
  date: string;
  amount: string;
  description: string;
  sourceAccountId: string;
  destinationAccountId: string;
  categoryId: string;
  subcategoryId: string;
  tagIds: string[];
  refNo: string;
};

function initial(accountId: string, transaction?: Transaction): Form {
  if (!transaction) {
    return {
      date: today(),
      amount: "",
      description: "",
      sourceAccountId: accountId,
      destinationAccountId: "",
      categoryId: "",
      subcategoryId: "",
      tagIds: [],
      refNo: "",
    };
  }
  return {
    date: transaction.date,
    amount: moneyField(transaction.amount),
    description: transaction.description,
    sourceAccountId: transaction.source.id,
    destinationAccountId: transaction.destination.id,
    categoryId: transaction.category?.id ?? "",
    subcategoryId: transaction.subcategory?.id ?? "",
    tagIds: transaction.tags.map((tag) => tag.id),
    refNo: transaction.refNo ?? "",
  };
}

/** The request, or what is still wrong with the form. */
function read(form: Form): TransactionInput | string {
  const amount = parseMoney(form.amount);
  if (!form.date) return "Enter a date.";
  if (amount === undefined || amount <= 0) return "Enter an amount above zero.";
  if (!form.description.trim()) return "Enter a description.";
  if (form.sourceAccountId === form.destinationAccountId) return "Choose two different accounts.";
  return {
    date: form.date,
    amount,
    description: form.description.trim(),
    sourceAccountId: form.sourceAccountId,
    destinationAccountId: form.destinationAccountId,
    categoryId: form.categoryId || undefined,
    subcategoryId: form.subcategoryId || undefined,
    tagIds: form.tagIds,
    refNo: form.refNo.trim() || undefined,
  };
}

/** Adds a transaction to `accountId`, or changes one. */
export function TransactionDialog(props: {
  accountId: string;
  transaction?: Transaction;
  onClose: () => void;
}) {
  const choices = useChoices();
  // The outside accounts are the usual other side, so the form waits for them.
  if (choices.system.length === 0) return null;
  return <TransactionForm {...props} choices={choices} />;
}

function TransactionForm({
  accountId,
  transaction,
  choices,
  onClose,
}: {
  accountId: string;
  transaction?: Transaction;
  choices: Choices;
  onClose: () => void;
}) {
  const [form, setForm] = useState<Form>(() => {
    const start = initial(accountId, transaction);
    return start.destinationAccountId
      ? start
      : { ...start, destinationAccountId: choices.systemId("expense") };
  });
  const [problem, setProblem] = useState<string>();
  const [deleting, setDeleting] = useState(false);
  const set = (patch: Partial<Form>) => setForm({ ...form, ...patch });

  const save = useFetchWrite(
    (input: TransactionInput) =>
      transaction
        ? updateTransaction(accountId, { ...input, id: transaction.id })
        : createTransaction(accountId, input),
    {
      quiet: true,
      after: (saved) => {
        if (saved) toast(transaction ? "Transaction saved" : "Transaction added");
        else toast("One of your rules deleted this transaction");
        onClose();
      },
    }
  );
  const drop = useFetchWrite(
    () => deleteTransactions(accountId, transaction ? [transaction] : []),
    {
      quiet: true,
      done: "Transaction deleted",
    }
  );
  const submit = () => {
    const input = read(form);
    if (typeof input === "string") return setProblem(input);
    setProblem(undefined);
    save.mutate(input);
  };
  const ownEnds = [form.sourceAccountId, form.destinationAccountId].some((id) =>
    choices.accounts.some((account) => account.id === id && isOwn(account.accountType))
  );

  return (
    <Dialog
      title={transaction ? "Edit Transaction" : "Add Transaction"}
      onClose={onClose}
      onSubmit={submit}
      foot={
        <>
          {transaction && (
            <button
              type="button"
              className="btn btn-danger mr-auto"
              onClick={() => setDeleting(true)}
            >
              <LuTrash2 size={14} aria-hidden />
              Delete
            </button>
          )}
          <button type="button" className="btn" onClick={onClose}>
            Cancel
          </button>
          <button type="submit" className="btn btn-primary" disabled={save.isPending || !ownEnds}>
            Save Transaction
          </button>
        </>
      }
    >
      <div className="form-grid">
        <TextField
          label="Date"
          type="date"
          value={form.date}
          onChange={(date) => set({ date })}
          required
        />
        <TextField
          label="Amount (₹)"
          inputMode="decimal"
          value={form.amount}
          onChange={(amount) => set({ amount })}
          data-autofocus
          required
        />
        <TextField
          className="sm:col-span-2"
          label="Description"
          value={form.description}
          onChange={(description) => set({ description })}
          required
        />
        <SelectField
          label="From"
          value={form.sourceAccountId}
          options={choices.sources}
          onChange={(sourceAccountId) =>
            set({
              sourceAccountId,
              // Money that comes in goes to the account at hand.
              destinationAccountId:
                form.sourceAccountId === accountId && !transaction
                  ? accountId
                  : form.destinationAccountId,
            })
          }
        />
        <SelectField
          label="To"
          value={form.destinationAccountId}
          options={choices.destinations}
          onChange={(destinationAccountId) => set({ destinationAccountId })}
        />
        <CategoryFields choices={choices} value={form} onChange={set} />
        <div className="sm:col-span-2">
          <PickField
            label="Tags"
            values={form.tagIds}
            options={choices.tagOptions}
            onChange={(tagIds) => set({ tagIds })}
          />
        </div>
        <TextField
          className="sm:col-span-2"
          label="Reference"
          value={form.refNo}
          onChange={(refNo) => set({ refNo })}
        />
      </div>
      {transaction?.importId && (
        <p className="mt-3 flex items-center gap-1.5 text-xs text-muted">
          <LuFileText size={13} aria-hidden />
          Imported from a statement
        </p>
      )}
      <Failure text={problem ?? (save.error ? describe(save.error) : undefined)} />
      {deleting && transaction && (
        <ConfirmDialog
          title="Delete Transaction?"
          action="Delete Transaction"
          onConfirm={() => drop.mutateAsync().then(onClose)}
          onClose={() => setDeleting(false)}
        >
          {transaction.description}, {money(transaction.amount)}. Balances change with it.
        </ConfirmDialog>
      )}
    </Dialog>
  );
}
