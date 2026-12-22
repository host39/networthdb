import { expect, test } from "@rstest/core";
import { moved } from "@web/components/Ui/reorder";
import { deviceName } from "@web/routes/settings/Security";
import { HOME_SECTIONS, readSettings } from "@web/settings";
import { accountName, maskedNumber } from "@web/utils/accounts";

test("unknown settings become the defaults", () => {
  const settings = readSettings({
    look: { accent: "pink", theme: "dark" },
    period: { preset: "x" },
  });
  expect(settings.look).toEqual({ accent: "blue", theme: "dark", density: "compact" });
  expect(settings.period).toEqual({ preset: "this_financial_year" });
  expect(readSettings(undefined).home).toHaveLength(HOME_SECTIONS.length);
});

test("a stored order keeps its place and new sections join at the end", () => {
  const { home } = readSettings({ home: [{ id: "spending", shown: false }] });
  expect(home[0]).toEqual({ id: "spending", shown: false });
  expect(home).toHaveLength(HOME_SECTIONS.length);
});

test("rows move up and down", () => {
  expect(moved(["a", "b", "c"], "a", 2)).toEqual(["b", "c", "a"]);
  expect(moved(["a", "b", "c"], "c", 0)).toEqual(["c", "a", "b"]);
});

test("accounts have the name people use", () => {
  const named = (label: string) => accountName({ label, accountType: "credit_card" });
  expect(named("hdfc (regalia-gold)")).toBe("HDFC Regalia Gold");
  expect(named("hdfc")).toBe("HDFC Credit Card");
  expect(named("Zerodha (Demat)")).toBe("Zerodha Demat");
  expect(accountName({ label: "Expense", accountType: "expense" })).toBe("Expense");
  expect(maskedNumber("50100023 4821")).toMatch(/4821$/);
});

test("devices are named by browser and system", () => {
  const chrome = "Mozilla/5.0 (Linux; Android 15) AppleWebKit/537.36 Chrome/140.0 Safari/537.36";
  expect(deviceName({ userAgent: chrome })).toBe("Chrome on Android");
  expect(deviceName({ userAgent: "curl/8.5" })).toBe("curl/8.5");
});
