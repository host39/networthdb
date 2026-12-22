import { expect, test } from "@rstest/core";
import { money, moneyField, parseMoney, signedMoney } from "@web/utils/money";

test("groups rupees the Indian way and shows paise only when there are any", () => {
  expect(money(486241000)).toBe("₹48,62,410");
  expect(money(-120050)).toBe("−₹1,200.50");
  expect(money(5)).toBe("₹0.05");
  expect(signedMoney(100)).toBe("+₹1");
  expect(signedMoney(0)).toBe("₹0");
});

test("reads what people type", () => {
  expect(parseMoney("₹ 1,200.5")).toBe(120050);
  expect(parseMoney("−300")).toBe(-30000);
  // Would be 114.99999999999999 rupees times a hundred without rounding.
  expect(parseMoney("1.15")).toBe(115);
  for (const text of ["", "12a", "1.234", "."]) expect(parseMoney(text)).toBeUndefined();
});

test("a field starts with a value it can read back", () => {
  for (const minor of [0, 5, 120050, 30000]) expect(parseMoney(moneyField(minor))).toBe(minor);
});
