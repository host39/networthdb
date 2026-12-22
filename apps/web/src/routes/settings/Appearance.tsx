import { Segmented, Switch } from "@web/components/Ui/Controls";
import { useReorder } from "@web/components/Ui/reorder";
import {
  ACCENTS,
  DENSITIES,
  HOME_SECTIONS,
  type Look,
  type Settings,
  THEMES,
  useSettings,
} from "@web/settings";
import { LuGripVertical } from "react-icons/lu";

const SWATCHES: Record<Look["accent"], string> = {
  blue: "#1f5bc1",
  green: "#12704a",
  teal: "#0e6f7c",
  violet: "#5b3fb8",
  orange: "#a64b10",
  ink: "var(--ink)",
};

const title = (word: string) => word.charAt(0).toUpperCase() + word.slice(1);
const options = <T extends string>(values: readonly T[]) =>
  values.map((value) => ({ value, label: title(value) }));

export function Appearance() {
  const { settings, change } = useSettings();
  const { look, home } = settings;
  const set = (patch: Partial<Look>) => change({ look: { ...look, ...patch } });
  return (
    <>
      <section className="card card-body">
        <h2 className="card-heading mb-3">Appearance</h2>
        <span className="field-label">Accent Color</span>
        <fieldset aria-label="Accent Color" className="mb-3.5 flex flex-wrap gap-2.5">
          {ACCENTS.map((accent) => (
            <button
              key={accent}
              type="button"
              aria-label={title(accent)}
              title={title(accent)}
              aria-pressed={look.accent === accent}
              className="size-[34px] rounded-full border-3 border-surface outline-2 outline-transparent aria-pressed:outline-accent"
              style={{ background: SWATCHES[accent] }}
              onClick={() => set({ accent })}
            />
          ))}
        </fieldset>
        <div className="form-grid">
          <div>
            <span className="field-label">Theme</span>
            <Segmented
              label="Theme"
              value={look.theme}
              options={options(THEMES)}
              onChange={(theme) => set({ theme })}
            />
          </div>
          <div>
            <span className="field-label">Density</span>
            <Segmented
              label="Density"
              value={look.density}
              options={options(DENSITIES)}
              onChange={(density) => set({ density })}
            />
          </div>
        </div>
      </section>
      <HomeSections home={home} onChange={(next) => change({ home: next })} />
    </>
  );
}

function HomeSections({
  home,
  onChange,
}: {
  home: Settings["home"];
  onChange: (home: Settings["home"]) => void;
}) {
  const reorder = useReorder(
    home.map(({ id }) => id),
    (ids) => onChange(ids.flatMap((id) => home.find((section) => section.id === id) ?? []))
  );
  return (
    <section className="card card-body">
      <h2 className="card-heading mb-2.5">Home Sections</h2>
      <ul>
        {home.map(({ id, shown }) => {
          const label = HOME_SECTIONS.find((section) => section.id === id)?.label ?? id;
          return (
            <li key={id} className="data-row min-h-12" {...reorder.row(id)}>
              <button {...reorder.handle(id, label)}>
                <LuGripVertical size={14} aria-hidden />
              </button>
              <span className="flex-1">{label}</span>
              <Switch
                label={`Show ${label}`}
                checked={shown}
                onChange={(next) =>
                  onChange(
                    home.map((section) =>
                      section.id === id ? { ...section, shown: next } : section
                    )
                  )
                }
              />
            </li>
          );
        })}
      </ul>
    </section>
  );
}
