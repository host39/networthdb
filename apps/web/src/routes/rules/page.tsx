import type { Rule, RuleGroup } from "@networthdb/contracts";
import {
  createRuleGroup,
  deleteRule,
  deleteRuleGroup,
  type listRules,
  type RuleScope,
  updateRule,
  updateRuleGroup,
} from "@web/api/books";
import { useFetchWrite } from "@web/api/fetch-hooks";
import { useRules } from "@web/api/reads";
import { type Choices, useChoices } from "@web/components/Forms/choices";
import { ApplyDialog } from "@web/components/Rules/ApplyDialog";
import { RuleDialog } from "@web/components/Rules/RuleDialog";
import { ConfirmDialog } from "@web/components/Ui/ConfirmDialog";
import { FilterSearch, Switch } from "@web/components/Ui/Controls";
import { FilterChip } from "@web/components/Ui/FilterChip";
import { NameDialog } from "@web/components/Ui/NameDialog";
import { Empty, Loaded, Page } from "@web/components/Ui/Page";
import { Popover } from "@web/components/Ui/Popover";
import { useReorder } from "@web/components/Ui/reorder";
import { count } from "@web/utils/count";
import { actionWords, conditionWords } from "@web/utils/rules";
import { type ButtonHTMLAttributes, type ReactNode, useState } from "react";
import { LuEllipsis, LuGripVertical, LuPlus } from "react-icons/lu";
import { useSearchParams } from "react-router-dom";

type Entry = Awaited<ReturnType<typeof listRules>>[number];

type Opened =
  | { kind: "rule"; groupId: string; rule?: Rule }
  | { kind: "group"; group?: RuleGroup }
  | { kind: "apply"; scope: RuleScope; title: string }
  | { kind: "delete"; scope: RuleScope; title: string };

type Status = "" | "active" | "off";
type Runs = "" | "new" | "manual";

function visible(entries: Entry[], choices: Choices, word: string, status: Status, runs: Runs) {
  const wanted = word.trim().toLowerCase();
  const shows = (group: RuleGroup, rule: Rule) => {
    const active = group.active && rule.active;
    const text = `${rule.title} ${conditionWords(rule.when, choices.name)} ${actionWords(rule.actions, choices.name)}`;
    return (
      (status === "" || active === (status === "active")) &&
      (runs === "" || rule.runOnCreate === (runs === "new")) &&
      (text.toLowerCase().includes(wanted) || group.title.toLowerCase().includes(wanted))
    );
  };
  const filtered = !!(wanted || status || runs);
  return entries
    .map(({ group, rules }) => ({ group, rules: rules.filter((rule) => shows(group, rule)) }))
    .filter(({ rules }) => !filtered || rules.length > 0);
}

export default function RulesPage() {
  const rules = useRules();
  const choices = useChoices();
  const [parameters, setParameters] = useSearchParams();
  const word = parameters.get("word") ?? "";
  const setWord = (next: string) => setParameters(next ? { word: next } : {}, { replace: true });
  const [status, setStatus] = useState<Status>("");
  const [runs, setRuns] = useState<Runs>("");
  const [opened, setOpened] = useState<Opened | null>(null);
  const groups = rules.data ?? [];
  const shown = visible(groups, choices, word, status, runs);
  const filtered = !!(word.trim() || status || runs);

  const orderGroups = useFetchWrite(async (ids: string[]) => {
    for (const [sortOrder, id] of ids.entries()) {
      if (groups.find(({ group }) => group.id === id)?.group.sortOrder !== sortOrder) {
        await updateRuleGroup(id, { sortOrder });
      }
    }
  });
  const reorder = useReorder(
    groups.map(({ group }) => group.id),
    orderGroups.mutate
  );
  const newRule = () => {
    const [first] = groups;
    // A rule lives in a group, so the first one comes before it.
    setOpened(first ? { kind: "rule", groupId: first.group.id } : { kind: "group" });
  };
  return (
    <Page
      title="Rules"
      actions={
        <>
          <button type="button" className="btn" onClick={() => setOpened({ kind: "group" })}>
            <LuPlus size={14} aria-hidden />
            Rule Group
          </button>
          <button type="button" className="btn btn-primary hidden md:inline-flex" onClick={newRule}>
            <LuPlus size={14} aria-hidden />
            New Rule
          </button>
        </>
      }
    >
      <search className="flex flex-wrap items-center gap-1.5">
        <FilterSearch label="Search Rules" value={word} onChange={setWord} />
        <FilterChip<Status>
          name="Status"
          neutral=""
          value={status}
          choices={[
            { value: "", label: "All" },
            { value: "active", label: "Active" },
            { value: "off", label: "Off" },
          ]}
          onChange={setStatus}
        />
        <FilterChip<Runs>
          name="Runs"
          neutral=""
          value={runs}
          choices={[
            { value: "", label: "Any" },
            { value: "new", label: "On New Transactions" },
            { value: "manual", label: "Manual Only" },
          ]}
          onChange={setRuns}
        />
      </search>
      <Loaded queries={[rules]}>
        {() =>
          shown.length === 0 ? (
            <Empty title={groups.length === 0 ? "No Rules Yet" : "No Rule Matches"}>
              {groups.length === 0 && "Rules name, tag and sort transactions as they arrive."}
            </Empty>
          ) : (
            shown.map((entry) => (
              <GroupCard
                key={entry.group.id}
                entry={entry}
                choices={choices}
                handle={filtered ? undefined : reorder.handle(entry.group.id, entry.group.title)}
                row={reorder.row(entry.group.id)}
                onOpen={setOpened}
              />
            ))
          )
        }
      </Loaded>
      <button type="button" className="floating-action" onClick={newRule}>
        <LuPlus size={16} aria-hidden />
        New Rule
      </button>
      {opened && (
        <OpenedDialog
          key={"scope" in opened ? opened.scope.id : opened.kind}
          opened={opened}
          groups={groups}
          onOpen={setOpened}
        />
      )}
    </Page>
  );
}

function OpenedDialog({
  opened,
  groups,
  onOpen,
}: {
  opened: Opened;
  groups: Entry[];
  onOpen: (opened: Opened | null) => void;
}) {
  const close = () => onOpen(null);
  const saveGroup = useFetchWrite(
    ({ title, id }: { title: string; id?: string }) =>
      id ? updateRuleGroup(id, { title }) : createRuleGroup({ title, sortOrder: groups.length }),
    { quiet: true, done: "Rule group saved" }
  );
  const drop = useFetchWrite(
    ({ kind, id }: RuleScope) => (kind === "group" ? deleteRuleGroup(id) : deleteRule(id)),
    {
      quiet: true,
      done: (_, { kind }) => (kind === "group" ? "Rule group deleted" : "Rule deleted"),
    }
  );
  switch (opened.kind) {
    case "rule":
      return (
        <RuleDialog
          rule={opened.rule}
          groupId={opened.groupId}
          groups={groups}
          onApply={(rule) =>
            onOpen({ kind: "apply", scope: { kind: "rule", id: rule.id }, title: rule.title })
          }
          onClose={close}
        />
      );
    case "group":
      return (
        <NameDialog
          title={opened.group ? "Rename Rule Group" : "New Rule Group"}
          label="Title"
          value={opened.group?.title}
          onSave={(title) => saveGroup.mutateAsync({ title, id: opened.group?.id })}
          onClose={close}
        />
      );
    case "apply":
      return <ApplyDialog title={`Apply ${opened.title}`} scope={opened.scope} onClose={close} />;
    case "delete":
      return (
        <ConfirmDialog
          title={`Delete ${opened.title}?`}
          action={opened.scope.kind === "group" ? "Delete Group" : "Delete Rule"}
          onConfirm={() => drop.mutateAsync(opened.scope)}
          onClose={close}
        >
          {opened.scope.kind === "group" && "Its rules go with it. "}
          Transactions keep what the rules already did.
        </ConfirmDialog>
      );
  }
}

type Handle = ButtonHTMLAttributes<HTMLButtonElement>;

function GroupCard({
  entry: { group, rules },
  choices,
  handle,
  row,
  onOpen,
}: {
  entry: Entry;
  choices: Choices;
  /** Left out while filters hide some rows. */
  handle?: Handle;
  row: ReturnType<ReturnType<typeof useReorder>["row"]>;
  onOpen: (opened: Opened) => void;
}) {
  const toggle = useFetchWrite((active: boolean) => updateRuleGroup(group.id, { active }));
  const order = useFetchWrite(async (ids: string[]) => {
    for (const [sortOrder, id] of ids.entries()) {
      if (rules.find((rule) => rule.id === id)?.sortOrder !== sortOrder) {
        await updateRule(id, { sortOrder });
      }
    }
  });
  const reorder = useReorder(
    rules.map((rule) => rule.id),
    order.mutate
  );
  const scope: RuleScope = { kind: "group", id: group.id };
  const faded = group.active ? "" : "opacity-60";
  return (
    <section className="card" aria-label={group.title} {...row}>
      <header className="flex min-h-[50px] flex-wrap items-center gap-2 bg-surface-2 px-3.5 py-2">
        {handle && <Grip handle={handle} />}
        <h2 className={`mr-auto text-base ${faded}`}>{group.title}</h2>
        <span className="hidden text-xs text-muted md:inline">{count(rules.length, "Rule")}</span>
        <span className="hidden md:inline">Active</span>
        <Switch
          label={`${group.title} is active`}
          checked={group.active}
          disabled={toggle.isPending}
          onChange={toggle.mutate}
        />
        <button
          type="button"
          className="btn btn-small hidden md:inline-flex"
          disabled={rules.length === 0}
          onClick={() => onOpen({ kind: "apply", scope, title: group.title })}
        >
          Apply Group
        </button>
        <button
          type="button"
          className="btn btn-small hidden md:inline-flex"
          onClick={() => onOpen({ kind: "rule", groupId: group.id })}
        >
          <LuPlus size={13} aria-hidden />
          Rule
        </button>
        <More name={group.title}>
          {(item) => (
            <>
              {item("Rename", () => onOpen({ kind: "group", group }))}
              {item("Add Rule", () => onOpen({ kind: "rule", groupId: group.id }))}
              {item("Apply Group", () => onOpen({ kind: "apply", scope, title: group.title }))}
              {item("Delete", () => onOpen({ kind: "delete", scope, title: group.title }))}
            </>
          )}
        </More>
      </header>
      {rules.length === 0 && <p className="px-4 py-4 text-muted">No Rules in This Group</p>}
      <ul className={faded}>
        {rules.map((rule) => (
          <RuleRow
            key={rule.id}
            rule={rule}
            choices={choices}
            handle={handle && reorder.handle(rule.id, rule.title)}
            row={reorder.row(rule.id)}
            onOpen={onOpen}
          />
        ))}
      </ul>
    </section>
  );
}

function Grip({ handle }: { handle: Handle }) {
  return (
    <span className="hidden md:inline">
      <button {...handle}>
        <LuGripVertical size={14} aria-hidden />
      </button>
    </span>
  );
}

function RuleRow({
  rule,
  choices,
  handle,
  row,
  onOpen,
}: {
  rule: Rule;
  choices: Choices;
  handle?: Handle;
  row: ReturnType<ReturnType<typeof useReorder>["row"]>;
  onOpen: (opened: Opened) => void;
}) {
  const toggle = useFetchWrite((active: boolean) => updateRule(rule.id, { active }), {
    done: (saved) => (saved.active ? "Rule turned on" : "Rule turned off"),
  });
  const edit = () => onOpen({ kind: "rule", groupId: rule.groupId, rule });
  const scope: RuleScope = { kind: "rule", id: rule.id };
  return (
    <li className="flex items-center gap-2.5 border-t border-line-soft px-3.5 py-2" {...row}>
      {handle && <Grip handle={handle} />}
      <div
        className={`grid min-w-0 flex-1 items-center gap-x-4 md:grid-cols-[minmax(0,1fr)_minmax(0,1.4fr)_150px] ${
          rule.active ? "" : "opacity-60"
        }`}
      >
        <div className="min-w-0">
          <p className="flex flex-wrap items-center gap-1.5">
            <button
              type="button"
              className="text-left font-semibold hover:underline"
              onClick={edit}
            >
              {rule.title}
            </button>
            {rule.stopProcessing && <span className="pill">Stops Here</span>}
            {!rule.active && <span className="pill">Off</span>}
          </p>
          <p className="text-xs break-words text-muted">
            {conditionWords(rule.when, choices.name)}
          </p>
        </div>
        <p className="hidden break-words md:block">{actionWords(rule.actions, choices.name)}</p>
        <span className="hidden md:block">
          {rule.runOnCreate ? (
            <span className="pill pill-accent">On New Transactions</span>
          ) : (
            <span className="pill">Manual Only</span>
          )}
        </span>
      </div>
      <button type="button" className="btn btn-small hidden md:inline-flex" onClick={edit}>
        Edit
      </button>
      <More name={rule.title}>
        {(item) => (
          <>
            {item("Apply to Existing", () => onOpen({ kind: "apply", scope, title: rule.title }))}
            {item(rule.active ? "Turn Off" : "Turn On", () => toggle.mutate(!rule.active))}
            {item("Delete", () => onOpen({ kind: "delete", scope, title: rule.title }))}
          </>
        )}
      </More>
    </li>
  );
}

function More({
  name,
  children,
}: {
  name: string;
  children: (item: (label: string, action: () => void) => ReactNode) => ReactNode;
}) {
  return (
    <Popover
      className="btn btn-icon btn-small"
      name={`More for ${name}`}
      button={{ "aria-label": `More for ${name}` }}
      label={<LuEllipsis size={14} aria-hidden />}
    >
      {(close) =>
        children((label, action) => (
          <button
            type="button"
            role="menuitem"
            className="menu-item"
            onClick={() => {
              close();
              action();
            }}
          >
            {label}
          </button>
        ))
      }
    </Popover>
  );
}
