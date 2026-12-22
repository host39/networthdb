import { useShortcut } from "@web/components/Shell/shell";
import { TextField } from "@web/components/Ui/Controls";
import { Popover } from "@web/components/Ui/Popover";
import { usePeriod } from "@web/settings";
import { rangeLabel, today } from "@web/utils/dates";
import { PRESETS, periodLabel, type Range } from "@web/utils/period";
import { useCallback, useState } from "react";
import { LuCalendar, LuCheck, LuChevronDown } from "react-icons/lu";

/** The active period, shared by Home and every ledger. */
export function PeriodPicker() {
  const { period, range, setPeriod } = usePeriod();
  useShortcut(
    "p",
    useCallback(() => document.querySelector<HTMLElement>("[data-period]")?.click(), [])
  );
  return (
    <Popover
      kind="dialog"
      name="Active Period"
      className="btn w-full justify-start sm:w-auto"
      panelClassName="w-[min(440px,calc(100vw-24px))]"
      button={{ "data-period": true }}
      label={
        <>
          <LuCalendar size={15} aria-hidden />
          <span className="font-semibold">{periodLabel(period)}</span>
          {range.from && range.to && (
            <span className="truncate font-normal text-muted">
              {rangeLabel(range.from, range.to)}
            </span>
          )}
          <LuChevronDown size={14} aria-hidden className="ml-auto sm:ml-0" />
        </>
      }
    >
      {(close) => (
        <div className="grid sm:grid-cols-[180px_1fr]">
          <div>
            {PRESETS.map((preset) => (
              <button
                key={preset.id}
                type="button"
                className="menu-item justify-between"
                aria-current={preset.id === period.preset ? "page" : undefined}
                onClick={() => {
                  setPeriod({ preset: preset.id });
                  close();
                }}
              >
                {preset.label}
                {preset.id === period.preset && <LuCheck size={14} aria-hidden />}
              </button>
            ))}
          </div>
          <CustomRange
            range={range}
            onCancel={close}
            onApply={(from, to) => {
              setPeriod({ preset: "custom", from, to });
              close();
            }}
          />
        </div>
      )}
    </Popover>
  );
}

function CustomRange({
  range,
  onCancel,
  onApply,
}: {
  range: Range;
  onCancel: () => void;
  onApply: (from: string, to: string) => void;
}) {
  const [from, setFrom] = useState(range.from ?? "");
  const [to, setTo] = useState(range.to ?? today());
  return (
    <form
      className="flex flex-col gap-3 border-line-soft p-2.5 max-sm:mt-1.5 max-sm:border-t sm:ml-1.5 sm:border-l"
      onSubmit={(event) => {
        event.preventDefault();
        onApply(from, to);
      }}
    >
      <h2 className="section-label font-sans">Custom Range</h2>
      <TextField label="From" type="date" value={from} max={to} onChange={setFrom} />
      <TextField label="To" type="date" value={to} min={from} onChange={setTo} />
      <div className="mt-auto flex justify-end gap-2">
        <button type="button" className="btn btn-small" onClick={onCancel}>
          Cancel
        </button>
        <button
          type="submit"
          className="btn btn-primary btn-small"
          disabled={!from || !to || from > to}
        >
          Apply Range
        </button>
      </div>
    </form>
  );
}
