import { measure } from "./ledger.mjs";

export async function benchmark(rows, samples, wasm) {
  const [response, expected, adapter] = await Promise.all([
    fetch(`./${wasm ? "snapshot" : "transactions"}-${rows}.json`),
    fetch(`./expected-${rows}.json`).then((file) => file.json()),
    wasm ? import("./wasm.mjs").then((module) => module.prepare()) : undefined,
  ]);
  if (!response.ok) throw new Error(`Fixture request returned ${response.status}.`);
  return measure(await response.text(), rows, expected, samples, adapter);
}
