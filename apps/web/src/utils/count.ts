import { isNative } from "@web/native";

const numbers = new Intl.NumberFormat("en-IN");

/** The apps stop counting the transactions of an encrypted account here. */
const COUNTED = 50_000;

/** Like `count`, for a total that may be cut. */
export function countAll(total: number, one: string, many = `${one}s`): string {
  if (!isNative() || total <= COUNTED) return count(total, one, many);
  return `More Than ${count(COUNTED, one, many)}`;
}

/** `1 Transaction`, `1,204 Transactions`. */
export function count(value: number, one: string, many = `${one}s`): string {
  return `${numbers.format(value)} ${value === 1 ? one : many}`;
}
