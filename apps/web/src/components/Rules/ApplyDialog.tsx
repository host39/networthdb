import type { ApplyReport } from "@networthdb/contracts";
import { useQuery } from "@tanstack/react-query";
import { applyRules, type RuleScope } from "@web/api/books";
import { describe } from "@web/api/client";
import { rulesQuery, useWrite } from "@web/api/queries";
import { CategoryFields } from "@web/components/Forms/CategoryFields";
import { useChoices } from "@web/components/Forms/choices";
import { SelectField, SwitchField, TextField } from "@web/components/Ui/Controls";
import { Dialog } from "@web/components/Ui/Dialog";
import { Failure } from "@web/components/Ui/Failure";
import { count } from "@web/utils/count";
import { useState } from "react";

const ALL = "all";

type Filter = Record<
  "accountId" | "from" | "to" | "word" | "tagId" | "categoryId" | "subcategoryId",
  string
>;

/** One after the other, as the groups' order means. */
async function runAll(scopes: RuleScope[], filter: Filter, dryRun: boolean) {
  const { subcategoryId, categoryId, ...rest } = filter;
  const narrowed = subcategoryId ? { subcategoryId } : { categoryId };
  const filled = Object.entries({ ...rest, ...narrowed }).filter(([, value]) => value.trim());
  const reports: ApplyReport[] = [];
  for (const scope of scopes) {
    reports.push(await applyRules(scope, { ...Object.fromEntries(filled), dryRun }));
  }
  return reports;
}

/**
 * Runs rules on transactions that are already there. Without a `scope` the person picks a group,
 * or runs every active one in order.
 */
export function ApplyDialog({
  scope,
  title,
  start,
  onClose,
}: {
  scope?: RuleScope;
  title: string;
  start?: { accountId?: string; from?: string; to?: string };
  onClose: () => void;
}) {
  const choices = useChoices();
  const { data: groups = [] } = useQuery({ ...rulesQuery, enabled: !scope });
  const active = groups.filter(({ group }) => group.active);
  const [groupId, setGroupId] = useState(ALL);
  const [filter, setFilter] = useState<Filter>({
    accountId: start?.accountId ?? "",
    from: start?.from ?? "",
    to: start?.to ?? "",
    word: "",
    tagId: "",
    categoryId: "",
    subcategoryId: "",
  });
  const [dryRun, setDryRun] = useState(true);
  const set = (patch: Partial<Filter>) => setFilter({ ...filter, ...patch });

  const run = useWrite(
    async () => {
      const picked = groupId === ALL ? active.map(({ group }) => group.id) : [groupId];
      const scopes: RuleScope[] = scope ? [scope] : picked.map((id) => ({ kind: "group", id }));
      return runAll(scopes, filter, dryRun);
    },
    { quiet: true }
  );
  const nothing = !scope && active.length === 0;
  return (
    <Dialog
      title={title}
      onClose={onClose}
      onSubmit={() => run.mutate()}
      foot={
        <>
          <button type="button" className="btn" onClick={onClose}>
            {run.data && !run.data[0]?.dryRun ? "Done" : "Cancel"}
          </button>
          <button type="submit" className="btn btn-primary" disabled={run.isPending || nothing}>
            {run.isPending ? "Running" : dryRun ? "Try It" : "Apply Rules"}
          </button>
        </>
      }
    >
      <div className="form-grid">
        {!scope && (
          <SelectField
            className="sm:col-span-2"
            label="Rules"
            hint={nothing ? "There is no active rule group" : undefined}
            value={groupId}
            options={[
              { value: ALL, label: "All Active Groups" },
              ...groups.map(({ group }) => ({ value: group.id, label: group.title })),
            ]}
            onChange={setGroupId}
          />
        )}
        <SelectField
          label="Account"
          value={filter.accountId}
          options={[{ value: "", label: "All Accounts" }, ...choices.own]}
          onChange={(accountId) => set({ accountId })}
        />
        <TextField
          label="Description Contains"
          value={filter.word}
          onChange={(word) => set({ word })}
        />
        <TextField
          label="From Date"
          type="date"
          value={filter.from}
          onChange={(from) => set({ from })}
        />
        <TextField label="To Date" type="date" value={filter.to} onChange={(to) => set({ to })} />
        <CategoryFields choices={choices} value={filter} empty="Any" onChange={set} />
        <SelectField
          label="Tag"
          value={filter.tagId}
          options={[{ value: "", label: "Any" }, ...choices.tagOptions]}
          onChange={(tagId) => set({ tagId })}
        />
        <div className="sm:col-span-2">
          <SwitchField
            label="Dry Run, Only Count What Would Change"
            checked={dryRun}
            onChange={setDryRun}
          />
        </div>
      </div>
      {run.data && <Report reports={run.data} />}
      <Failure text={run.error ? describe(run.error) : undefined} />
    </Dialog>
  );
}

function Report({ reports }: { reports: ApplyReport[] }) {
  const sum = (name: "matched" | "mutated" | "deleted") =>
    reports.reduce((total, report) => total + report[name], 0);
  const dry = reports[0]?.dryRun;
  const warnings = [...new Set(reports.flatMap((report) => report.warnings))];
  return (
    <div role="status" className="mt-4 rounded-[2px] border border-line bg-surface-2 px-3.5 py-2.5">
      <p>
        <b className="font-semibold">{count(sum("matched"), "Transaction")} matched.</b>{" "}
        {dry ? "Would change" : "Changed"} {sum("mutated")} and {dry ? "delete" : "deleted"}{" "}
        {sum("deleted")}.
      </p>
      {warnings.map((warning) => (
        <p key={warning} className="mt-1 text-caution">
          {warning}
        </p>
      ))}
    </div>
  );
}
