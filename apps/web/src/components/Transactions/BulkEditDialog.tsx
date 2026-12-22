import type { Transaction } from "@networthdb/contracts";
import { describe } from "@web/api/client";
import {
  CategoryFields,
  type CategoryValue,
  NO_CATEGORY,
} from "@web/components/Forms/CategoryFields";
import { type Choices, useChoices } from "@web/components/Forms/choices";
import { Options, PickField, Segmented } from "@web/components/Ui/Controls";
import { Dialog } from "@web/components/Ui/Dialog";
import { Failure } from "@web/components/Ui/Failure";
import { accountName } from "@web/utils/accounts";
import { count, countAll } from "@web/utils/count";
import { type BulkEdit, effect, ownParty } from "@web/utils/ledger";
import { type ReactNode, useState } from "react";

type Scope = "selected" | "all";

type BulkEditDialogProps = {
  accountId?: string;
  selected: Transaction[];
  matching: number;
  onApply: (edit: BulkEdit, scope: Scope) => Promise<unknown>;
  onClose: () => void;
};

const KEEP = { value: "keep", label: "No Change" } as const;
type CategoryKind = "keep" | "set" | "clear";
type TextKind = BulkEdit["description"]["kind"];

export function BulkEditDialog({
  accountId,
  selected,
  matching,
  onApply,
  onClose,
}: BulkEditDialogProps) {
  const choices = useChoices();
  const [scope, setScope] = useState<Scope>(selected.length > 0 ? "selected" : "all");
  const [categoryKind, setCategoryKind] = useState<CategoryKind>("keep");
  const [category, setCategory] = useState<CategoryValue>(NO_CATEGORY);
  const [tagKind, setTagKind] = useState<BulkEdit["tags"]["kind"]>("keep");
  const [tagIds, setTagIds] = useState<string[]>([]);
  const [textKind, setTextKind] = useState<TextKind>("keep");
  const [find, setFind] = useState("");
  const [text, setText] = useState("");
  const [referenceKind, setReferenceKind] = useState<CategoryKind>("keep");
  const [reference, setReference] = useState("");
  const [counterpartId, setCounterpartId] = useState("");
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState<string>();

  const changes = [categoryKind, tagKind, textKind, referenceKind].some((kind) => kind !== "keep");
  const number = scope === "selected" ? selected.length : matching;

  const missing = (): string | undefined => {
    const adds = tagKind === "add" || tagKind === "replace";
    const writes = textKind === "set" || textKind === "prepend" || textKind === "append";
    const gaps: [boolean, string][] = [
      [categoryKind === "set" && !category.categoryId, "Choose a category."],
      [adds && tagIds.length === 0, "Choose a tag."],
      [textKind === "replace" && !find, "Enter the text to look for."],
      [writes && !text.trim(), "Enter the text."],
      [referenceKind === "set" && !reference.trim(), "Enter the reference."],
    ];
    return gaps.find(([lacking]) => lacking)?.[1];
  };
  const read = (): BulkEdit => ({
    category: {
      keep: undefined,
      clear: null,
      set: { id: category.categoryId, subcategoryId: category.subcategoryId || undefined },
    }[categoryKind],
    tags:
      tagKind === "add" || tagKind === "replace"
        ? { kind: tagKind, ids: tagIds }
        : { kind: tagKind },
    description:
      textKind === "replace"
        ? { kind: textKind, find, value: text }
        : textKind === "keep"
          ? { kind: textKind }
          : { kind: textKind, value: text.trim() },
    reference: { keep: undefined, clear: null, set: reference.trim() }[referenceKind],
    counterpartId: counterpartId || undefined,
  });

  const submit = async () => {
    const lacking = missing();
    if (lacking) return setProblem(lacking);
    setBusy(true);
    setProblem(undefined);
    try {
      await onApply(read(), scope);
      onClose();
    } catch (error) {
      setProblem(describe(error));
      setBusy(false);
    }
  };

  return (
    <Dialog
      title="Bulk Edit"
      width="large"
      onClose={onClose}
      onSubmit={submit}
      foot={
        <>
          <button type="button" className="btn" onClick={onClose}>
            Cancel
          </button>
          <button
            type="submit"
            className="btn btn-primary"
            disabled={busy || number === 0 || !(changes || counterpartId)}
          >
            Apply to {countAll(number, "Transaction")}
          </button>
        </>
      }
    >
      <Segmented
        label="Rows"
        value={scope}
        options={[
          {
            value: "selected",
            label: count(selected.length, "Selected Row"),
            disabled: selected.length === 0,
          },
          { value: "all", label: countAll(matching, "Matching Row") },
        ]}
        onChange={setScope}
      />
      <Line name="Category">
        <Segmented
          label="Category"
          value={categoryKind}
          options={[KEEP, { value: "set", label: "Set" }, { value: "clear", label: "Clear" }]}
          onChange={setCategoryKind}
        />
        {categoryKind === "set" && (
          <div className="grid gap-3 sm:grid-cols-2">
            <CategoryFields choices={choices} value={category} onChange={setCategory} />
          </div>
        )}
      </Line>
      <Line name="Tags">
        <Segmented
          label="Tags"
          value={tagKind}
          options={[
            KEEP,
            { value: "add", label: "Add" },
            { value: "replace", label: "Replace" },
            { value: "clear", label: "Clear" },
          ]}
          onChange={setTagKind}
        />
        {(tagKind === "add" || tagKind === "replace") && (
          <PickField
            label="Tags"
            values={tagIds}
            options={choices.tagOptions}
            onChange={setTagIds}
          />
        )}
      </Line>
      <Line name="Description">
        <Segmented
          label="Description"
          value={textKind}
          options={[
            KEEP,
            { value: "set", label: "Set" },
            { value: "prepend", label: "Prepend" },
            { value: "append", label: "Append" },
            { value: "replace", label: "Replace" },
          ]}
          onChange={setTextKind}
        />
        {textKind !== "keep" && (
          <div className="flex gap-3">
            {textKind === "replace" && (
              <input
                className="input"
                aria-label="Find"
                placeholder="Find"
                value={find}
                onChange={(event) => setFind(event.target.value)}
              />
            )}
            <input
              className="input"
              aria-label={textKind === "replace" ? "Replace with" : "Description text"}
              placeholder={textKind === "replace" ? "Replace With" : "Text"}
              value={text}
              onChange={(event) => setText(event.target.value)}
            />
          </div>
        )}
      </Line>
      <Line name="Reference">
        <Segmented
          label="Reference"
          value={referenceKind}
          options={[KEEP, { value: "set", label: "Set" }, { value: "clear", label: "Clear" }]}
          onChange={setReferenceKind}
        />
        {referenceKind === "set" && (
          <input
            className="input"
            aria-label="Reference text"
            value={reference}
            onChange={(event) => setReference(event.target.value)}
          />
        )}
      </Line>
      <Line name="Counterpart">
        <CounterpartSelect
          choices={choices}
          accountId={accountId}
          rows={scope === "selected" ? selected : undefined}
          value={counterpartId}
          onChange={setCounterpartId}
        />
      </Line>
      <Failure text={problem} />
    </Dialog>
  );
}

function Line({ name, children }: { name: string; children: ReactNode }) {
  return (
    <div className="mt-4 grid gap-x-4 gap-y-1.5 sm:grid-cols-[110px_1fr]">
      <span className="text-xs font-semibold sm:pt-2">{name}</span>
      <div className="flex min-w-0 flex-col items-start gap-2 [&>*:not(.segmented)]:w-full">
        {children}
      </div>
    </div>
  );
}

/** Revenue only takes the place of where money came from, Expense of where it went. */
function CounterpartSelect({
  choices,
  accountId,
  rows,
  value,
  onChange,
}: {
  choices: Choices;
  accountId?: string;
  rows?: Transaction[];
  value: string;
  onChange: (id: string) => void;
}) {
  const directions = rows?.map((row) => effect(row, accountId ?? ownParty(row).id) > 0);
  const allows = (into: boolean) => !directions || directions.every((entry) => entry === into);
  // No transaction goes from an account to itself.
  const taken = new Set(accountId ? [accountId] : rows?.map((row) => ownParty(row).id));
  const system = choices.system.filter(
    (account) =>
      (account.accountType !== "revenue" || allows(true)) &&
      (account.accountType !== "expense" || allows(false))
  );
  const own = choices.own
    .map((group) => ({
      ...group,
      options: group.options.filter((option) => !taken.has(option.value)),
    }))
    .filter((group) => group.options.length > 0);
  return (
    <select
      className="input"
      aria-label="Counterpart"
      value={value}
      onChange={(event) => onChange(event.target.value)}
    >
      <Options
        options={[
          { value: "", label: KEEP.label },
          {
            label: "Outside Your Accounts",
            options: system.map((account) => ({ value: account.id, label: accountName(account) })),
          },
          ...own,
        ]}
      />
    </select>
  );
}
