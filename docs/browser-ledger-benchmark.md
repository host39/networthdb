# Browser Ledger Baseline

This benchmark measures a synthetic in-memory ledger in a browser tab. [Issue #106](https://github.com/host39/networthdb/issues/106)

It loads the fixture text before starting the opening timer, then measures JSON parsing, description normalization, and sorting newest-first. Search scans the ledger for common, rare, absent, and combined word, bank, date, and amount queries. It counts all matches and checks the first result and a checksum of the first 50 result IDs. Totals sum credited and debited integer cents by bank. The fixture has ten banks, about 27 years of dates, and synthetic descriptions. Every query is compared with independently computed fixture expectations.

The prototype uses JavaScript arrays on the renderer's main thread. Its results exclude download time, UI rendering, persistence, synchronization, and encryption. Use the same workload to test the browser engine again before enforcing a production limit.

## Results

Chromium 156 headless on Debian 13, with an Intel Xeon Platinum 8573C, a four-CPU quota, and a 16 GiB environment memory cap. Each complete group includes three fresh browser launches. Opening shows the median and range. Other timings are medians after excluding each operation's first sample. Times are milliseconds. CPU throttling is a sensitivity test on this host. The synchronous CPU control took a median of 59 ms at 1× and 293 ms at 4× across the complete trials. Shared host scheduling made individual samples noisy.

| Transactions | CPU Rate | Opening | Common Search | Rare Search | Absent Search | Combined Search | Totals |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 10,000 | 1× | 57 (34–115) | 3.1 | 0.9 | 0.7 | 4.5 | 1.4 |
| 100,000 | 1× | 392 (302–604) | 59.7 | 18.6 | 13.5 | 32.6 | 11.7 |
| 500,000 | 1× | 2,861 (1,393–3,245) | 998 | 761 | 164 | 797 | 144 |
| 10,000 | 4× | 161 (146–176) | 30.3 | 26.3 | 14.7 | 20.8 | 4.9 |
| 100,000 | 4× | 1,517 (1,278–1,578) | 490 | 94 | 92 | 252 | 14.4 |
| 500,000, shortened | 4× | 8,814 | 4,605 | 3,168 | 2,429 | 4,413 | 121 |

The first 500,000-row trial at 4× exceeded the 75-second wait for the full operation suite. The shortened row reports one fresh opening and one warm sample per operation. All 15 complete trials and the shortened trial passed the result checks.

Memory is in MiB. The fixture size is the UTF-8 input to the opening measurement.

| Transactions | CPU Rate | Fixture | Renderer Peak | Main Browser Peak | Post-Run JS Heap |
| --- | --- | --- | --- | --- | --- |
| 10,000 | 1× | 0.8 | 85 | 133 | 7 |
| 100,000 | 1× | 8.3 | 144 | 134 | 27 |
| 500,000 | 1× | 41.8 | 278 | 133 | 90 |
| 10,000 | 4× | 0.8 | 92 | 134 | 5 |
| 100,000 | 4× | 8.3 | 144 | 134 | 16 |
| 500,000, shortened | 4× | 41.8 | 278 | 133 | 115 |

Start with a **provisional ceiling of 100,000 transactions** for browser-engine development. With throttling, opening took about 1.5 seconds and median warm searches stayed below half a second at that size. At 500,000, the unthrottled run needed about 2.9 seconds to open and the common search took about one second, with nearly twice the peak renderer RSS. Measure the shipped workload again before choosing the production limit.

The API integration test `ledger_reads_have_the_same_contract_on_server_and_device` in `apps/api/src/routes/tests_device.rs` checks the same ledger read behavior against both existing stores. Use its expectations for browser pagination, combined filters, literal search, and balance and summary calculations.

## Reproduce

From the repository root, generate the fixtures and serve the benchmark locally.

```bash
output="$(mktemp -d)"
export OUTPUT="$output"
cp scripts/browser-benchmark/index.html scripts/browser-benchmark/ledger.mjs "$output"

node --input-type=module <<'JS'
import { writeFileSync } from "node:fs";
import { expectations, transactions } from "./scripts/browser-benchmark/ledger.mjs";

for (const count of [10000, 100000, 500000]) {
  const rows = Array.from(transactions(count));
  writeFileSync(`${process.env.OUTPUT}/transactions-${count}.json`, JSON.stringify(rows));
  writeFileSync(`${process.env.OUTPUT}/expected-${count}.json`, JSON.stringify(expectations(rows)));
}
JS

python3 -m http.server 47263 --bind 127.0.0.1 --directory "$output"
```

Open `http://127.0.0.1:47263/?rows=10000` and repeat with `rows=100000` and `rows=500000`. Use a fresh browser for each opening measurement. For comparable Chromium runs, set the DevTools Protocol CPU throttling rate to 1 or 4 before navigation. The page reports six samples per operation, with the first sample in each series taken before any warm-up for that operation. Add `samples=2` to use the shortened run.

For the Linux memory measurements, run the optional driver against that server from a second shell. Set `PLAYWRIGHT_MODULE` to an existing Playwright installation outside the project. Set `CHROMIUM` if Chromium is installed somewhere other than `/usr/bin/chromium`.

```bash
PLAYWRIGHT_MODULE=/path/to/playwright/index.js \
  node scripts/browser-benchmark/run.mjs http://127.0.0.1:47263/ > browser-results.jsonl
```

The driver launches a fresh browser for each trial and records Linux `VmHWM` from `/proc/<pid>/status` for the process IDs Chromium reports over CDP. Renderer peak means the largest single renderer's resident high-water mark in the run. The browser peak is the main browser process alone and excludes renderer, GPU, and other child RSS. Evaluate device-wide memory separately. Per-process RSS can count shared pages more than once, and the processes can reach their peaks at different times. CDP `JSHeapUsedSize` reports JavaScript heap occupancy at the end of the run.
