// Amounts travel in paise. Rupees are grouped the Indian way (12,34,567) and show paise only when
// there are any.

const whole = new Intl.NumberFormat("en-IN", { maximumFractionDigits: 0 });
const exact = new Intl.NumberFormat("en-IN", {
  minimumFractionDigits: 2,
  maximumFractionDigits: 2,
});

const MINUS = "\u2212";

function digits(minor: number): string {
  const amount = Math.abs(minor) / 100;
  return (minor % 100 === 0 ? whole : exact).format(amount);
}

/** `₹1,200`, `−₹1,200.50`. */
export function money(minor: number): string {
  return `${minor < 0 ? MINUS : ""}₹${digits(minor)}`;
}

/** Like {@link money}, with a plus in front of money coming in. */
export function signedMoney(minor: number): string {
  return `${minor > 0 ? "+" : ""}${money(minor)}`;
}

/** The value an amount field starts with: `1200.50`. */
export function moneyField(minor: number): string {
  return minor % 100 === 0 ? String(minor / 100) : (minor / 100).toFixed(2);
}

/** Reads `1,200.50` or `₹1200`; `undefined` when it is not an amount. */
export function parseMoney(text: string): number | undefined {
  const plain = text
    .replace(/[₹,\s]/g, "")
    .replace(MINUS, "-")
    .trim();
  if (!/^-?\d{1,13}(\.\d{1,2})?$/.test(plain)) return undefined;
  return Math.round(Number(plain) * 100);
}
