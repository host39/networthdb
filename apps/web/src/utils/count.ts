const numbers = new Intl.NumberFormat("en-IN");

/** `1 Transaction`, `1,204 Transactions`. */
export function count(value: number, one: string, many = `${one}s`): string {
  return `${numbers.format(value)} ${value === 1 ? one : many}`;
}
