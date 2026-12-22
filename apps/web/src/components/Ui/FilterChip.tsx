import { Popover } from "@web/components/Ui/Popover";
import { type ReactNode, useState } from "react";
import { LuCheck, LuChevronDown } from "react-icons/lu";

export type Choice<T extends string> = {
  value: T;
  label: string;
  /** Under the one before it, such as a subcategory. */
  nested?: boolean;
};

type FilterChipProps<T extends string> = {
  name: string;
  value: T;
  choices: Choice<T>[];
  /** Not dark while this one is chosen. */
  neutral?: T;
  onChange: (value: T) => void;
};

/** Long lists get a search field. */
const SEARCHED = 10;

/** `Category Any ⌄`. */
export function FilterChip<T extends string>({
  name,
  value,
  choices,
  neutral,
  onChange,
}: FilterChipProps<T>) {
  const chosen = choices.find((choice) => choice.value === value);
  return (
    <ChipPopover name={name} value={chosen?.label ?? "Any"} on={value !== neutral}>
      {(close) => (
        <Choices
          name={name}
          value={value}
          choices={choices}
          onChange={(changed) => {
            onChange(changed);
            close();
          }}
        />
      )}
    </ChipPopover>
  );
}

function Choices<T extends string>({
  name,
  value,
  choices,
  onChange,
}: Omit<FilterChipProps<T>, "neutral">) {
  const [word, setWord] = useState("");
  const wanted = word.trim().toLowerCase();
  const shown = choices.filter((choice) => choice.label.toLowerCase().includes(wanted));
  return (
    <>
      {choices.length > SEARCHED && (
        <input
          className="input mb-1.5"
          type="search"
          aria-label={`Search ${name}`}
          placeholder="Search"
          value={word}
          onChange={(event) => setWord(event.target.value)}
        />
      )}
      {shown.map((choice) => (
        <button
          key={choice.value}
          type="button"
          role="menuitemradio"
          aria-checked={choice.value === value}
          className="menu-item justify-between"
          onClick={() => onChange(choice.value)}
        >
          <span className={choice.nested && !wanted ? "pl-3.5 font-normal" : ""}>
            {choice.label}
          </span>
          {choice.value === value && <LuCheck size={14} aria-hidden />}
        </button>
      ))}
      {shown.length === 0 && <p className="px-2.5 py-1.5 text-muted">Nothing Found</p>}
    </>
  );
}

/** A filter chip with a panel of its own. */
export function ChipPopover({
  name,
  value,
  on,
  kind = "menu",
  children,
}: {
  name: string;
  value: string;
  on: boolean;
  kind?: "menu" | "dialog";
  children: (close: () => void) => ReactNode;
}) {
  return (
    <Popover
      kind={kind}
      name={name}
      className="chip"
      button={{ "data-on": on }}
      label={
        <>
          {name} <b className="max-w-40 truncate font-semibold">{value}</b>
          <LuChevronDown size={14} aria-hidden />
        </>
      }
    >
      {children}
    </Popover>
  );
}
