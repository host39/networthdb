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

## Rust Ledger in the Browser

The read-only Wasm prototype takes a snapshot of the same transaction records as the Rust
core. It shares summary bounds and result construction with the ledger service. Its
snapshot supports paged reads, literal search, filters, summaries, and dated balances.
Balances and monetary totals cross into JavaScript as decimal strings.

The benchmark supplies only synthetic data. The prototype runs in memory and has no
account loading, synchronization, encryption, or persistent browser storage. Its loading
time includes parsing the production-shaped records and building the in-memory search
data, after the fixture has downloaded and the Wasm module has loaded. The totals
measurement runs the full account summary for each of the ten banks. The original
JavaScript baseline instead parses compact tuple rows and adds bank totals in one pass.

All 18 trials passed the fixture checks. Each row gives the median from three
fresh Chromium launches on the host described above. Search and summaries use
the second sample from each trial. Times are milliseconds and sizes are MiB.

| Transactions | CPU rate | Fixture | Opening | Common search | Combined search | Ten summaries | Peak renderer |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 10,000 | 1× | 4.1 | 129 | 4.2 | 1.4 | 14 | 97 |
| 10,000 | 4× | 4.1 | 499 | 20.4 | 1.6 | 21 | 95 |
| 100,000 | 1× | 40.9 | 938 | 35.4 | 4.8 | 60 | 229 |
| 100,000 | 4× | 40.9 | 3,099 | 49.3 | 13.6 | 115 | 227 |
| 500,000 | 1× | 204.6 | 3,145 | 84.4 | 14.8 | 260 | 798 |
| 500,000 | 4× | 204.6 | 25,363 | 318.8 | 163.2 | 4,128 | 797 |

Keep 100,000 rows as the provisional development ceiling. Opening at that size
took about 3.1 seconds with throttling, and renderer RSS peaked near 227 MiB.
At 500,000 rows, opening took about 25 seconds with throttling and the renderer
peaked near 800 MiB. Check the production data format and lower-memory devices
before choosing a release limit.

To try this engine, use Rust's `wasm32-unknown-unknown` target and
`wasm-bindgen-cli` matching the version in [Cargo.toml](../Cargo.toml).
From the repository root, run:

```bash
output="$(mktemp -d)"
cp scripts/browser-benchmark/index.html scripts/browser-benchmark/*.mjs "$output"
node scripts/browser-benchmark/snapshot.mjs "$output" 10000 100000
CARGO_TARGET_DIR="$output/target" CARGO_PROFILE_RELEASE_STRIP=false \
  cargo build --locked --release --target wasm32-unknown-unknown -p networthdb-browser-ledger
wasm-bindgen --target web --out-dir "$output" \
  "$output/target/wasm32-unknown-unknown/release/networthdb_browser_ledger.wasm"
python3 -m http.server 47263 --bind 127.0.0.1 --directory "$output"
```

Open `http://127.0.0.1:47263/?engine=wasm&rows=10000` and
`http://127.0.0.1:47263/?engine=wasm&rows=100000`. The trials check every result against
the independent fixture expectations. Generated modules and data stay in the local
output directory.

To capture renderer memory and compare CPU rates, use the same Playwright configuration
as the baseline and pass the fixture sizes as arguments:

```bash
PLAYWRIGHT_MODULE=/path/to/playwright/index.js \
  node scripts/browser-benchmark/run.mjs \
  'http://127.0.0.1:47263/?engine=wasm&samples=2' 10000 100000 > wasm-results.jsonl
```

### Dedicated Worker

Use `?engine=worker&samples=2` to run the same Wasm benchmark in a dedicated
worker at any of the three fixture sizes. The worker fetches the synthetic
snapshot, opens it, and runs the same independent result checks before sending
back the timings. The page terminates the worker after completion or failure.

Compare `maxFrameGapMs` and `frames` between the Wasm modes to see the effect
on the page's animation frames during the whole run, including fixture loading.
The operation timings still measure work in the context that owns the ledger.
The driver applies CPU throttling to the page target. Use unthrottled trials
when comparing the execution speed of the page and worker contexts.

In a single 100,000-row Chromium comparison with 4× page throttling and two
samples per operation, the longest frame gap was about 4,478 ms in the page and
74 ms with the worker. This is a responsiveness sample for the synthetic workload.

## Reproduce

From the repository root, generate the fixtures and serve the benchmark locally.

```bash
output="$(mktemp -d)"
export OUTPUT="$output"
cp scripts/browser-benchmark/index.html scripts/browser-benchmark/*.mjs "$output"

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
