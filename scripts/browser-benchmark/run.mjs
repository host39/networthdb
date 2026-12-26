// Optional Linux runner. Supply an installed Playwright module without adding a project dependency.
import { readFileSync } from "node:fs";
import { createRequire } from "node:module";

const require = createRequire(import.meta.url);
const { chromium } = require(process.env.PLAYWRIGHT_MODULE ?? "playwright");
const base = new URL(process.argv[2] ?? "http://127.0.0.1:47263/");
const sizes = process.argv.length > 3 ? process.argv.slice(3).map(Number) : [10000, 100000, 500000];

for (const rate of [1, 4]) {
  for (const rows of sizes) {
    for (let trial = 1; trial <= 3; trial += 1) {
      const browser = await chromium.launch({
        executablePath: process.env.CHROMIUM ?? "/usr/bin/chromium",
        args: ["--disable-dev-shm-usage"],
      });
      try {
        const page = await browser.newPage();
        const cdp = await page.context().newCDPSession(page);
        await cdp.send("Emulation.setCPUThrottlingRate", { rate });
        await cdp.send("Performance.enable");
        const controlMs = await page.evaluate(() => {
          function work() {
            let sum = 0;
            const start = performance.now();
            for (let i = 1; i <= 3_000_000; i += 1) sum += Math.log(i);
            return [performance.now() - start, sum];
          }
          work();
          return work()[0];
        });
        base.searchParams.set("rows", rows);
        await page.goto(base.href);
        const result = page.locator("#result[data-state]");
        await result.waitFor({ timeout: 180_000 });
        const text = await result.textContent();
        if ((await result.getAttribute("data-state")) !== "done") throw new Error(text);

        const metrics = await cdp.send("Performance.getMetrics");
        const system = await browser.newBrowserCDPSession();
        const { processInfo } = await system.send("SystemInfo.getProcessInfo");
        const memory = processInfo.flatMap(({ id, type }) => {
          try {
            const status = readFileSync(`/proc/${id}/status`, "utf8");
            const peak = status.match(/^VmHWM:\s+(\d+)/m)?.[1];
            return peak === undefined ? [] : [{ type, peakKiB: Number(peak) }];
          } catch {
            // Chromium can exit a helper process between listing it and reading its status.
            return [];
          }
        });
        const usedHeap = metrics.metrics.find((metric) => metric.name === "JSHeapUsedSize").value;
        console.log(
          JSON.stringify({ rate, trial, controlMs, ...JSON.parse(text), memory, usedHeap })
        );
      } finally {
        await browser.close();
      }
    }
  }
}
