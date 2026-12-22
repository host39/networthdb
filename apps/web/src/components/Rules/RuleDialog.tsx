import type { Rule, RuleTest } from "@networthdb/contracts";
import { useMutation } from "@tanstack/react-query";
import { createRule, type listRules, testRule, updateRule } from "@web/api/books";
import { describe } from "@web/api/client";
import { useWrite } from "@web/api/queries";
import { type Choices, useChoices } from "@web/components/Forms/choices";
import { GroupEditor, RemoveButton } from "@web/components/Rules/ConditionEditor";
import { StepFields } from "@web/components/Rules/StepFields";
import { Options, SelectField, SwitchField, TextField } from "@web/components/Ui/Controls";
import { Dialog } from "@web/components/Ui/Dialog";
import { Failure } from "@web/components/Ui/Failure";
import { today } from "@web/utils/dates";
import { parseMoney } from "@web/utils/money";
import {
  ACTIONS,
  actionWords,
  newGroup,
  newStep,
  readCondition,
  readStep,
  type Step,
  writeCondition,
  writeStep,
} from "@web/utils/rules";
import { useState } from "react";
import { LuCheck, LuPlus } from "react-icons/lu";

type Form = {
  title: string;
  when: ReturnType<typeof readCondition>;
  actions: Step[];
  runOnCreate: boolean;
  stopProcessing: boolean;
};

function initial(rule?: Rule): Form {
  if (!rule) {
    return {
      title: "",
      when: newGroup("and", [newStep("description_contains")]),
      actions: [newStep("set_category")],
      runOnCreate: true,
      stopProcessing: false,
    };
  }
  return {
    title: rule.title,
    when: readCondition(rule.when),
    actions: rule.actions.map(readStep),
    runOnCreate: rule.runOnCreate,
    stopProcessing: rule.stopProcessing,
  };
}

/** The conditions and actions as the server takes them. Throws `IncompleteRule`. */
function written(form: Form) {
  return { when: writeCondition(form.when), actions: form.actions.map(writeStep) };
}

export function RuleDialog({
  rule,
  groupId,
  groups,
  onApply,
  onClose,
}: {
  rule?: Rule;
  groupId: string;
  groups: Awaited<ReturnType<typeof listRules>>;
  /** Runs the saved rule on what is there already. */
  onApply: (rule: Rule) => void;
  onClose: () => void;
}) {
  const choices = useChoices();
  const [form, setForm] = useState(() => initial(rule));
  const [group, setGroup] = useState(groupId);
  const [problem, setProblem] = useState<string>();
  const set = (patch: Partial<Form>) => setForm({ ...form, ...patch });

  const save = useWrite(
    ({
      apply: _,
      ...body
    }: { apply: boolean } & Omit<Form, "when" | "actions"> & ReturnType<typeof written>) =>
      rule
        ? updateRule(rule.id, body)
        : createRule({
            ...body,
            groupId: group,
            sortOrder: groups.find((entry) => entry.group.id === group)?.rules.length,
          }),
    {
      quiet: true,
      done: "Rule saved",
      after: (saved, { apply }) => {
        onClose();
        if (apply) onApply(saved);
      },
    }
  );
  const submit = (apply: boolean) => {
    if (!form.title.trim()) return setProblem("Enter a title.");
    if (form.actions.length === 0) return setProblem("Add an action.");
    try {
      const body = { ...form, title: form.title.trim(), ...written(form) };
      setProblem(undefined);
      save.mutate({ ...body, apply });
    } catch (error) {
      setProblem(describe(error));
    }
  };
  const setAction = (step: Step) =>
    set({ actions: form.actions.map((other) => (other.key === step.key ? step : other)) });

  return (
    <Dialog
      title={rule ? "Edit Rule" : "New Rule"}
      width="large"
      onClose={onClose}
      onSubmit={() => submit(false)}
      foot={
        <>
          <button
            type="button"
            className="btn mr-auto"
            disabled={save.isPending}
            onClick={() => submit(true)}
          >
            Save and Apply to Existing
          </button>
          <button type="button" className="btn" onClick={onClose}>
            Cancel
          </button>
          <button type="submit" className="btn btn-primary" disabled={save.isPending}>
            Save Rule
          </button>
        </>
      }
    >
      <div className="flex flex-col gap-3.5">
        <div className="grid gap-3 sm:grid-cols-[1fr_220px]">
          <TextField
            label="Title"
            value={form.title}
            onChange={(title) => set({ title })}
            data-autofocus
          />
          <SelectField
            label="Group"
            value={group}
            disabled={!!rule}
            options={groups.map((entry) => ({ value: entry.group.id, label: entry.group.title }))}
            onChange={setGroup}
          />
        </div>
        <section className="rounded-[2px] border border-line bg-surface-2 p-3">
          <GroupEditor group={form.when} choices={choices} onChange={(when) => set({ when })} />
        </section>
        <section className="flex flex-col gap-2 rounded-[2px] border border-line bg-surface-2 p-3">
          <b className="font-semibold">Then</b>
          {form.actions.map((step) => (
            <div key={step.key} className="flex flex-wrap items-start gap-2 sm:flex-nowrap">
              <select
                className="input sm:w-56"
                aria-label="What to do"
                value={step.type}
                onChange={(event) => setAction({ ...step, type: event.target.value })}
              >
                <Options options={ACTIONS.map(({ type, label }) => ({ value: type, label }))} />
              </select>
              <StepFields step={step} choices={choices} onChange={setAction} />
              <RemoveButton
                label="Remove action"
                onClick={() =>
                  set({ actions: form.actions.filter((other) => other.key !== step.key) })
                }
              />
            </div>
          ))}
          <button
            type="button"
            className="btn btn-small self-start"
            onClick={() => set({ actions: [...form.actions, newStep("add_tag")] })}
          >
            <LuPlus size={13} aria-hidden />
            Action
          </button>
        </section>
        <div className="flex flex-wrap gap-x-6 gap-y-2">
          <SwitchField
            label="Run on New Transactions"
            checked={form.runOnCreate}
            onChange={(runOnCreate) => set({ runOnCreate })}
          />
          <SwitchField
            label="Stop Processing After This Rule"
            checked={form.stopProcessing}
            onChange={(stopProcessing) => set({ stopProcessing })}
          />
        </div>
        <Sample form={form} choices={choices} />
      </div>
      <Failure text={problem ?? (save.error ? describe(save.error) : undefined)} />
    </Dialog>
  );
}

/** Tries the form on a made-up payment. Nothing is saved. */
function Sample({ form, choices }: { form: Form; choices: Choices }) {
  const own = choices.own.flatMap((group) => group.options);
  const [sample, setSample] = useState({ date: today(), description: "", amount: "" });
  const [account, setAccount] = useState("");
  const accountId = account || own[0]?.value || "";
  const set = (patch: Partial<typeof sample>) => setSample({ ...sample, ...patch });
  const run = useMutation({
    meta: { quiet: true },
    mutationFn: async () => {
      const amount = parseMoney(sample.amount);
      if (!amount || !sample.description.trim()) {
        throw new Error("Enter a description and an amount.");
      }
      return testRule({
        ...written(form),
        transaction: {
          date: sample.date,
          amount,
          description: sample.description.trim(),
          sourceAccountId: accountId,
          destinationAccountId: choices.systemId("unknown"),
          tagIds: [],
        },
      });
    },
  });
  if (own.length === 0) return null;
  return (
    <section className="rounded-[2px] border border-line p-3">
      <b className="font-semibold">Test Against a Sample Payment</b>
      <div className="mt-2 grid items-end gap-2 sm:grid-cols-[140px_1fr_110px_150px_auto]">
        <TextField
          label="Date"
          type="date"
          value={sample.date}
          onChange={(date) => set({ date })}
        />
        <TextField
          label="Description"
          value={sample.description}
          onChange={(description) => set({ description })}
        />
        <TextField
          label="Amount (₹)"
          inputMode="decimal"
          value={sample.amount}
          onChange={(amount) => set({ amount })}
        />
        <SelectField label="From" value={accountId} options={choices.own} onChange={setAccount} />
        <button
          type="button"
          className="btn h-[34px]"
          disabled={run.isPending}
          onClick={() => run.mutate()}
        >
          Run Test
        </button>
      </div>
      {run.data && <Outcome result={run.data} choices={choices} />}
      <Failure text={run.error ? describe(run.error) : undefined} />
    </section>
  );
}

function Outcome({ result, choices }: { result: RuleTest; choices: Choices }) {
  return (
    <div role="status" className="mt-2.5 flex flex-wrap items-center gap-2">
      {result.matched ? (
        <>
          <span className="pill pill-good">
            <LuCheck size={12} aria-hidden />
            Matches
          </span>
          <span>{actionWords(result.actions, choices.name)}</span>
        </>
      ) : (
        <span className="pill">Does Not Match</span>
      )}
      {result.warnings.map((warning) => (
        <span key={warning} className="w-full text-caution">
          {warning}
        </span>
      ))}
    </div>
  );
}
