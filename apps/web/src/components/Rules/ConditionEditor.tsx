import type { Choices } from "@web/components/Forms/choices";
import { StepFields } from "@web/components/Rules/StepFields";
import { Options, Segmented } from "@web/components/Ui/Controls";
import {
  type Group,
  isGroup,
  type Node,
  newGroup,
  newStep,
  type Step,
  SUBJECTS,
  subjectOf,
} from "@web/utils/rules";
import { LuPlus, LuX } from "react-icons/lu";

/** The server refuses deeper ones. */
const MAX_DEPTH = 4;
const FIRST = "description_contains";

const subjects = SUBJECTS.map(({ label }) => ({ value: label, label }));

/** "All Match" or "Any Matches" of conditions and of groups in it. */
export function GroupEditor({
  group,
  choices,
  depth = 1,
  onChange,
  onRemove,
}: {
  group: Group;
  choices: Choices;
  depth?: number;
  onChange: (group: Group) => void;
  onRemove?: () => void;
}) {
  const replace = (node: Node) =>
    onChange({
      ...group,
      items: group.items.map((item) => (item.key === node.key ? node : item)),
    });
  const remove = (node: Node) =>
    onChange({ ...group, items: group.items.filter((item) => item.key !== node.key) });
  const add = (node: Node) => onChange({ ...group, items: [...group.items, node] });
  return (
    <div
      className={
        depth === 1
          ? "flex flex-col gap-2"
          : "ml-2 flex flex-col gap-2 rounded-[2px] border border-line bg-surface p-2.5 sm:ml-6"
      }
    >
      <div className="flex items-center gap-2">
        <b className={depth === 1 ? "font-semibold" : "font-normal text-muted"}>
          {depth === 1 ? "When" : "Group"}
        </b>
        <Segmented
          label="How conditions combine"
          value={group.op}
          options={[
            { value: "and", label: "All Match" },
            { value: "or", label: "Any Matches" },
          ]}
          onChange={(op) => onChange({ ...group, op })}
        />
        {onRemove && <RemoveButton label="Remove group" onClick={onRemove} />}
      </div>
      {group.items.map((item) =>
        isGroup(item) ? (
          <GroupEditor
            key={item.key}
            group={item}
            choices={choices}
            depth={depth + 1}
            onChange={replace}
            onRemove={() => remove(item)}
          />
        ) : (
          <TriggerRow
            key={item.key}
            step={item}
            choices={choices}
            onChange={replace}
            onRemove={() => remove(item)}
          />
        )
      )}
      <div className="flex gap-2">
        <button type="button" className="btn btn-small" onClick={() => add(newStep(FIRST))}>
          <LuPlus size={13} aria-hidden />
          Condition
        </button>
        {depth < MAX_DEPTH && (
          <button
            type="button"
            className="btn btn-small"
            onClick={() => add(newGroup(group.op === "and" ? "or" : "and", [newStep(FIRST)]))}
          >
            <LuPlus size={13} aria-hidden />
            Group
          </button>
        )}
      </div>
    </div>
  );
}

function TriggerRow({
  step,
  choices,
  onChange,
  onRemove,
}: {
  step: Step;
  choices: Choices;
  onChange: (step: Step) => void;
  onRemove: () => void;
}) {
  const subject = subjectOf(step.type) ?? SUBJECTS[0];
  const tests = subject?.tests ?? [];
  return (
    <div className="flex flex-wrap items-start gap-2 sm:flex-nowrap">
      <select
        className="input sm:w-44"
        aria-label="What to look at"
        value={subject?.label}
        onChange={(event) => {
          const next = SUBJECTS.find(({ label }) => label === event.target.value)?.tests[0];
          if (next) onChange({ ...step, type: next.type });
        }}
      >
        <Options options={subjects} />
      </select>
      <select
        className="input sm:w-44"
        aria-label="How to compare"
        value={step.type}
        onChange={(event) => onChange({ ...step, type: event.target.value })}
      >
        <Options options={tests.map(({ type, label }) => ({ value: type, label }))} />
      </select>
      <StepFields step={step} choices={choices} onChange={onChange} />
      <RemoveButton label="Remove condition" onClick={onRemove} />
    </div>
  );
}

export function RemoveButton({ label, onClick }: { label: string; onClick: () => void }) {
  return (
    <button
      type="button"
      className="btn btn-bare btn-icon ml-auto"
      aria-label={label}
      onClick={onClick}
    >
      <LuX size={14} aria-hidden />
    </button>
  );
}
