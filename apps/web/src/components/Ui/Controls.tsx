import {
  type ComponentProps,
  type KeyboardEvent,
  type ReactNode,
  useId,
  useRef,
  useState,
} from "react";
import { LuSearch, LuX } from "react-icons/lu";

export function Switch({
  label,
  checked,
  disabled,
  onChange,
}: {
  label: string;
  checked: boolean;
  disabled?: boolean;
  onChange: (checked: boolean) => void;
}) {
  return (
    <button
      type="button"
      role="switch"
      className="switch"
      aria-label={label}
      aria-checked={checked}
      disabled={disabled}
      onClick={() => onChange(!checked)}
    />
  );
}

/** A switch with its words beside it. */
export function SwitchField(props: ComponentProps<typeof Switch>) {
  return (
    // biome-ignore lint/a11y/noLabelWithoutControl: the switch inside is a button
    <label className="inline-flex items-center gap-2">
      <Switch {...props} />
      {props.label}
    </label>
  );
}

export function Segmented<T extends string>({
  label,
  value,
  options,
  onChange,
}: {
  label: string;
  value: T;
  options: { value: T; label: string; disabled?: boolean }[];
  onChange: (value: T) => void;
}) {
  return (
    <fieldset className="segmented" aria-label={label}>
      {options.map((option) => (
        <button
          key={option.value}
          type="button"
          aria-pressed={option.value === value}
          disabled={option.disabled}
          onClick={() => onChange(option.value)}
        >
          {option.label}
        </button>
      ))}
    </fieldset>
  );
}

export function Field({
  label,
  hint,
  className = "",
  children,
}: {
  label: string;
  hint?: string;
  className?: string;
  children: ReactNode;
}) {
  return (
    // biome-ignore lint/a11y/noLabelWithoutControl: the control is the child
    <label className={`block min-w-0 cursor-default ${className}`}>
      <span className="field-label">{label}</span>
      {children}
      {hint && <span className="mt-1 block text-xs text-muted">{hint}</span>}
    </label>
  );
}

export function TextField({
  label,
  hint,
  className,
  onChange,
  ...input
}: {
  label: string;
  hint?: string;
  onChange?: (value: string) => void;
} & Omit<ComponentProps<"input">, "onChange">) {
  return (
    <Field label={label} hint={hint} className={className}>
      <input className="input" onChange={(event) => onChange?.(event.target.value)} {...input} />
    </Field>
  );
}

export type Option = { value: string; label: string };
export type OptionGroup = { label: string; options: Option[] };

export function Options({ options }: { options: (Option | OptionGroup)[] }) {
  return options.map((option) =>
    "options" in option ? (
      <optgroup key={option.label} label={option.label}>
        <Options options={option.options} />
      </optgroup>
    ) : (
      <option key={option.value} value={option.value}>
        {option.label}
      </option>
    )
  );
}

export function SelectField({
  label,
  hint,
  className,
  options,
  onChange,
  ...select
}: {
  label: string;
  hint?: string;
  options: (Option | OptionGroup)[];
  onChange: (value: string) => void;
} & Omit<ComponentProps<"select">, "onChange">) {
  return (
    <Field label={label} hint={hint} className={className}>
      <select className="input" onChange={(event) => onChange(event.target.value)} {...select}>
        <Options options={options} />
      </select>
    </Field>
  );
}

/** Values as chips: Enter or a comma adds one, Backspace takes the last one away. */
export function ChipsField({
  label,
  values,
  placeholder,
  onChange,
}: {
  label: string;
  values: string[];
  placeholder?: string;
  onChange: (values: string[]) => void;
}) {
  const [text, setText] = useState("");
  const add = () => {
    const value = text.trim();
    if (value && !values.includes(value)) onChange([...values, value]);
    setText("");
  };
  const press = (event: KeyboardEvent) => {
    if (event.key === "Enter" || event.key === ",") {
      if (!text.trim()) return;
      event.preventDefault();
      add();
    } else if (event.key === "Backspace" && !text) {
      onChange(values.slice(0, -1));
    }
  };
  return (
    <ChipsBox label={label} chips={values} onRemove={(index) => onChange(without(values, index))}>
      {(id) => (
        <input
          id={id}
          className="h-6 min-w-16 flex-1 bg-transparent outline-none"
          value={text}
          placeholder={values.length === 0 ? placeholder : undefined}
          onChange={(event) => setText(event.target.value)}
          onKeyDown={press}
          onBlur={add}
        />
      )}
    </ChipsBox>
  );
}

function without<T>(values: T[], index: number): T[] {
  return values.filter((_, other) => other !== index);
}

/** Picks several of `options` by typing. */
export function PickField({
  label,
  values,
  options,
  onChange,
}: {
  label: string;
  values: string[];
  options: Option[];
  onChange: (values: string[]) => void;
}) {
  const [text, setText] = useState("");
  const [open, setOpen] = useState(false);
  const [at, setAt] = useState(0);
  const input = useRef<HTMLInputElement>(null);
  const listId = useId();
  const wanted = text.trim().toLowerCase();
  const left = options.filter(
    (option) => !values.includes(option.value) && option.label.toLowerCase().includes(wanted)
  );
  const pick = (option: Option | undefined) => {
    if (!option) return;
    onChange([...values, option.value]);
    setText("");
    setAt(0);
    input.current?.focus();
  };
  const press = (event: KeyboardEvent) => {
    if (event.key === "Backspace" && !text) onChange(values.slice(0, -1));
    else if (event.key === "Enter" && open && left.length > 0) {
      event.preventDefault();
      pick(left[at]);
    } else if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      event.preventDefault();
      setOpen(true);
      const step = event.key === "ArrowDown" ? 1 : -1;
      setAt((at + step + left.length) % Math.max(1, left.length));
    } else if (event.key === "Escape" && open) {
      event.preventDefault();
      event.stopPropagation();
      setOpen(false);
    }
  };
  const names = values.map(
    (value) => options.find((option) => option.value === value)?.label ?? "Deleted"
  );
  return (
    <div className="relative min-w-0">
      <ChipsBox label={label} chips={names} onRemove={(index) => onChange(without(values, index))}>
        {(id) => (
          <input
            id={id}
            ref={input}
            role="combobox"
            aria-expanded={open}
            aria-controls={listId}
            aria-autocomplete="list"
            aria-activedescendant={open && left[at] ? `${listId}-${left[at].value}` : undefined}
            autoComplete="off"
            className="h-6 min-w-16 flex-1 bg-transparent outline-none"
            value={text}
            onFocus={() => setOpen(true)}
            onClick={() => setOpen(true)}
            onBlur={() => setOpen(false)}
            onChange={(event) => {
              setText(event.target.value);
              setAt(0);
              setOpen(true);
            }}
            onKeyDown={press}
          />
        )}
      </ChipsBox>
      {open && left.length > 0 && (
        <PickList id={listId} label={label} left={left} at={at} onPick={pick} />
      )}
    </div>
  );
}

function PickList({
  id,
  label,
  left,
  at,
  onPick,
}: {
  id: string;
  label: string;
  left: Option[];
  at: number;
  onPick: (option: Option) => void;
}) {
  return (
    <div
      id={id}
      role="listbox"
      aria-label={label}
      className="menu absolute inset-x-0 top-full z-10 mt-1 max-h-48 overflow-y-auto"
    >
      {left.map((option, index) => (
        // biome-ignore lint/a11y/useKeyWithClickEvents: the field above handles the keys
        <div
          key={option.value}
          id={`${id}-${option.value}`}
          role="option"
          tabIndex={-1}
          aria-selected={index === at}
          className={`menu-item cursor-pointer ${index === at ? "bg-hover" : ""}`}
          // Keeps focus in the field.
          onMouseDown={(event) => event.preventDefault()}
          onClick={() => onPick(option)}
        >
          {option.label}
        </div>
      ))}
    </div>
  );
}

function ChipsBox({
  label,
  chips,
  onRemove,
  children,
}: {
  label: string;
  chips: string[];
  onRemove: (index: number) => void;
  children: (id: string) => ReactNode;
}) {
  const id = useId();
  return (
    <div className="min-w-0">
      <label htmlFor={id} className="field-label">
        {label}
      </label>
      <div className="input flex h-auto min-h-[34px] flex-wrap items-center gap-1 py-1 has-[input:focus-visible]:outline-2 has-[input:focus-visible]:outline-accent">
        {chips.map((chip, index) => (
          <span key={chip} className="pill max-w-full">
            <span className="truncate">{chip}</span>
            <button type="button" aria-label={`Remove ${chip}`} onClick={() => onRemove(index)}>
              <LuX size={12} aria-hidden />
            </button>
          </span>
        ))}
        {children(id)}
      </div>
    </div>
  );
}

/** The round search field beside the filter chips. `/` puts the cursor there. */
export function FilterSearch({
  label,
  value,
  onChange,
  className = "",
}: {
  label: string;
  value: string;
  onChange: (value: string) => void;
  className?: string;
}) {
  return (
    <span className={`chip w-52 pr-2.5 ${className}`}>
      <LuSearch size={14} aria-hidden className="flex-none text-muted" />
      <input
        type="search"
        data-filter-search
        aria-label={label}
        placeholder={label}
        className="w-full min-w-0 bg-transparent outline-none"
        value={value}
        onChange={(event) => onChange(event.target.value)}
      />
    </span>
  );
}
