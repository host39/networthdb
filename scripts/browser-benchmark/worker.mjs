import { benchmark } from "./benchmark.mjs";

self.onmessage = async ({ data: { rows, samples } }) => {
  try {
    self.postMessage({ result: await benchmark(rows, samples, true) });
  } catch (error) {
    self.postMessage({ error: String(error) });
  }
};
