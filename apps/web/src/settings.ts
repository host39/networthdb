// What a person chose for the app. The server keeps it for all their devices; the look is also
// kept in this browser, so the page starts with it.

import { putSettings } from "@web/api/books";
import { useFetchWrite } from "@web/api/fetch-hooks";
import { useSettingsRead } from "@web/api/reads";
import { DEFAULT_PERIOD, type Period, periodRange, periodSchema } from "@web/utils/period";
import { useEffect } from "react";
import { z } from "zod";

export const ACCENTS = ["blue", "green", "teal", "violet", "orange", "ink"] as const;
export const THEMES = ["light", "dark", "system"] as const;
export const DENSITIES = ["comfortable", "compact"] as const;

export const HOME_SECTIONS = [
  { id: "net_worth", label: "Net Worth" },
  { id: "needs_review", label: "Needs Review" },
  { id: "balance_sheet", label: "Assets and Liabilities" },
  { id: "cashflow", label: "Money In, Money Out" },
  { id: "spending", label: "Where the Money Went" },
  { id: "spend_by_account", label: "Spend by Account" },
  { id: "earnings", label: "Earnings by Category" },
] as const;

export type HomeSection = (typeof HOME_SECTIONS)[number]["id"];

const sectionIds = HOME_SECTIONS.map((section) => section.id);
const allSections = () => sectionIds.map((id) => ({ id, shown: true }));

const lookSchema = z.object({
  accent: z.enum(ACCENTS).catch("blue"),
  theme: z.enum(THEMES).catch("system"),
  density: z.enum(DENSITIES).catch("compact"),
});

const settingsSchema = z.object({
  period: periodSchema.catch(DEFAULT_PERIOD),
  look: lookSchema.catch({ accent: "blue", theme: "system", density: "compact" }),
  home: z.array(z.object({ id: z.enum(sectionIds), shown: z.boolean() })).catch(allSections),
});

export type Settings = z.output<typeof settingsSchema>;
export type Look = Settings["look"];

/** Unknown or missing values become the defaults, and every Home section is listed once. */
export function readSettings(stored: unknown): Settings {
  const settings = settingsSchema.parse(stored ?? {});
  const listed = settings.home.filter(
    (section, index, all) => all.findIndex((other) => other.id === section.id) === index
  );
  const missing = allSections().filter(({ id }) => !listed.some((section) => section.id === id));
  return { ...settings, home: [...listed, ...missing] };
}

const LOOK_KEY = "networthdb.look";

export function storedLook(): Look {
  try {
    return lookSchema.parse(JSON.parse(localStorage.getItem(LOOK_KEY) ?? "{}"));
  } catch {
    return lookSchema.parse({});
  }
}

const darkSystem = () => window.matchMedia("(prefers-color-scheme: dark)");

export function applyLook(look: Look): void {
  const { dataset } = document.documentElement;
  dataset.accent = look.accent;
  dataset.density = look.density;
  dataset.theme = look.theme === "system" ? (darkSystem().matches ? "dark" : "light") : look.theme;
}

export function useSettings() {
  const { data, isPending, setData, refetch } = useSettingsRead();
  const save = useFetchWrite(putSettings, { refresh: false, onError: () => refetch() });
  const settings = readSettings(data);

  const change = (patch: Partial<Settings>) => {
    const changed = { ...data, ...settings, ...patch };
    setData(changed);
    save.mutate(changed);
  };
  return { settings, change, isPending };
}

/** Keeps the page's look in step with the settings and the system's theme. */
export function useLook(): void {
  const { settings, isPending } = useSettings();
  const { accent, theme, density } = settings.look;
  useEffect(() => {
    if (isPending) return;
    const look = { accent, theme, density };
    applyLook(look);
    localStorage.setItem(LOOK_KEY, JSON.stringify(look));
    const query = darkSystem();
    const follow = () => applyLook(look);
    query.addEventListener("change", follow);
    return () => query.removeEventListener("change", follow);
  }, [isPending, accent, theme, density]);
}

export function usePeriod() {
  const { settings, change, isPending } = useSettings();
  const range = periodRange(settings.period);
  return {
    period: settings.period,
    range,
    /** Until the server answered, the range would be a guess. */
    ready: !isPending,
    setPeriod: (period: Period) => change({ period }),
  };
}
