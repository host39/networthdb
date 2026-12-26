import { account, day } from "./snapshot-format.mjs";

export async function prepare() {
  const { default: init, BrowserLedger } = await import("./networthdb_browser_ledger.js");
  await init();
  return (json) => {
    const ledger = new BrowserLedger(json);
    return {
      count: () => JSON.parse(ledger.list("{}", 1, 0)).total,
      search: ({ word, bank, start, end, minimum }) => {
        const filter = {
          word,
          accountId: bank === undefined ? undefined : account(bank),
          range: start === undefined ? undefined : { from: day(start), to: day(end - 1) },
          amountMin: minimum,
        };
        const { items, total } = JSON.parse(ledger.list(JSON.stringify(filter), 50, 0));
        const numbers = items.map(({ id }) => Number.parseInt(id.slice(-12), 16));
        return {
          count: total,
          first: numbers[0] ?? null,
          page: numbers.reduce((sum, number) => sum + number, 0),
        };
      },
      totals: () =>
        Array.from({ length: 10 }, (_, bank) => {
          const { amountCredit, amountDebit } = JSON.parse(
            ledger.summary(account(bank), "{}", "2030-01-01")
          );
          return [Number(amountCredit), Number(amountDebit)];
        }),
      close: () => ledger.free(),
    };
  };
}
