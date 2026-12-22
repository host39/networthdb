import {
  type Choices,
  categoryFilter,
  counterpartFilter,
  tagFilter,
} from "@web/components/Forms/choices";
import type { LedgerFilters } from "@web/components/Transactions/filters";
import { FilterSearch, TextField } from "@web/components/Ui/Controls";
import { ChipPopover, FilterChip } from "@web/components/Ui/FilterChip";
import { money, moneyField, parseMoney } from "@web/utils/money";
import { type ReactNode, useEffect, useRef, useState } from "react";

export function LedgerFilterBar({
  choices,
  accountId,
  filters,
  onChange,
  children,
}: {
  choices: Choices;
  accountId?: string;
  filters: LedgerFilters;
  onChange: (patch: Partial<LedgerFilters>) => void;
  /** At the end of the row. */
  children?: ReactNode;
}) {
  return (
    <search className="flex flex-wrap items-center gap-1.5">
      <WordFilter value={filters.word} onChange={(word) => onChange({ word })} />
      <FilterChip
        name="Category"
        neutral=""
        value={filters.category}
        choices={categoryFilter(choices)}
        onChange={(category) => onChange({ category })}
      />
      <FilterChip
        name="Tag"
        neutral=""
        value={filters.tag}
        choices={tagFilter(choices)}
        onChange={(tag) => onChange({ tag })}
      />
      <FilterChip
        name="Counterpart"
        neutral=""
        value={filters.counterpart}
        choices={counterpartFilter(choices, accountId)}
        onChange={(counterpart) => onChange({ counterpart })}
      />
      <AmountFilter
        min={filters.min}
        max={filters.max}
        onChange={(min, max) => onChange({ min, max })}
      />
      <span className="ml-auto text-xs text-muted">{children}</span>
    </search>
  );
}

const TYPING_MS = 300;

/** Searches once typing pauses. */
function WordFilter({ value, onChange }: { value: string; onChange: (word: string) => void }) {
  const [text, setText] = useState(value);
  const applied = useRef(value);
  const change = useRef(onChange);
  change.current = onChange;
  useEffect(() => {
    // The address changed some other way, such as by going back.
    if (value === applied.current) return;
    applied.current = value;
    setText(value);
  }, [value]);
  useEffect(() => {
    if (text === applied.current) return;
    const timer = setTimeout(() => {
      applied.current = text;
      change.current(text);
    }, TYPING_MS);
    return () => clearTimeout(timer);
  }, [text]);
  return <FilterSearch label="Search Descriptions" value={text} onChange={setText} />;
}

function amountLabel(min: string, max: string): string {
  if (min && max) return `${money(Number(min))} – ${money(Number(max))}`;
  if (min) return `From ${money(Number(min))}`;
  return max ? `Up to ${money(Number(max))}` : "Any";
}

function AmountFilter({
  min,
  max,
  onChange,
}: {
  min: string;
  max: string;
  onChange: (min: string, max: string) => void;
}) {
  return (
    <ChipPopover name="Amount" kind="dialog" value={amountLabel(min, max)} on={!!(min || max)}>
      {(close) => (
        <AmountForm
          min={min}
          max={max}
          onApply={(from, to) => {
            onChange(from, to);
            close();
          }}
        />
      )}
    </ChipPopover>
  );
}

const field = (minor: string) => (minor ? moneyField(Number(minor)) : "");
const minor = (text: string) => String(parseMoney(text) ?? "");

function AmountForm({
  min,
  max,
  onApply,
}: {
  min: string;
  max: string;
  onApply: (min: string, max: string) => void;
}) {
  const [from, setFrom] = useState(field(min));
  const [to, setTo] = useState(field(max));
  return (
    <form
      className="flex w-56 flex-col gap-3 p-2"
      onSubmit={(event) => {
        event.preventDefault();
        onApply(minor(from), minor(to));
      }}
    >
      <TextField label="At Least (₹)" inputMode="decimal" value={from} onChange={setFrom} />
      <TextField label="At Most (₹)" inputMode="decimal" value={to} onChange={setTo} />
      <div className="flex justify-end gap-2">
        <button type="button" className="btn btn-small" onClick={() => onApply("", "")}>
          Clear
        </button>
        <button type="submit" className="btn btn-primary btn-small">
          Apply
        </button>
      </div>
    </form>
  );
}
