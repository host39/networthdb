// Tuple fields are fixture ID, bank, days since 2000, signed cents, and description.
export function* transactions(count) {
  let seed = 42;
  function random(below) {
    seed ^= seed << 13;
    seed ^= seed >>> 17;
    seed ^= seed << 5;
    return (seed >>> 0) % below;
  }

  for (let id = 0; id < count; id += 1) {
    const bank = random(10);
    const day = random(9800);
    const amount = 100 + random(5_000_000);
    const cents = random(5) === 0 ? amount : -amount;
    const merchant = id % 997 === 0 ? "SPECIAL MERCHANT" : `MERCHANT ${random(20000)}`;
    const description = `UPI-${random(2 ** 32).toString(16)}-${merchant}-${random(2 ** 32).toString(16)}@OKBANK-PAYMENT FOR ORDER`;
    yield [id, bank, day, cents, description];
  }
}

function search(rows, query) {
  let count = 0;
  let first = null;
  let page = 0;
  for (const [id, bank, day, cents, description] of rows) {
    if (
      description.includes(query.word) &&
      (query.bank === undefined || query.bank === bank) &&
      (query.start === undefined || (day >= query.start && day < query.end)) &&
      (query.minimum === undefined || Math.abs(cents) >= query.minimum)
    ) {
      if (count === 0) first = id;
      if (count < 50) page += id;
      count += 1;
    }
  }
  return { count, first, page };
}

function totals(rows) {
  const sums = Array.from({ length: 10 }, () => [0, 0]);
  for (const [, bank, , cents] of rows) {
    if (cents >= 0) sums[bank][0] += cents;
    else sums[bank][1] -= cents;
  }
  return sums;
}

function check(actual, expected) {
  if (JSON.stringify(actual) !== JSON.stringify(expected)) {
    throw new Error(`Expected ${JSON.stringify(expected)}, received ${JSON.stringify(actual)}.`);
  }
}

const cases = {
  common: { word: "payment for" },
  rare: { word: "special merchant" },
  absent: { word: "xyzzy" },
  combined: { word: "payment", bank: 3, start: 3650, end: 4382, minimum: 10_000 },
};

export function expectations(raw) {
  const expected = Object.fromEntries(
    Object.entries(cases).map(([name, query]) => {
      const matches = raw.filter(
        (row) =>
          row[4].toLowerCase().includes(query.word) &&
          (name !== "combined" ||
            (row[1] === 3 && row[2] >= 3650 && row[2] < 4382 && Math.abs(row[3]) >= 10_000))
      );
      matches.sort((a, b) => b[2] - a[2] || b[0] - a[0]);
      const page = matches.slice(0, 50).reduce((sum, row) => sum + row[0], 0);
      return [name, { count: matches.length, first: matches[0]?.[0] ?? null, page }];
    })
  );
  check(expected.common.count, raw.length);
  check(expected.rare.count, Math.ceil(raw.length / 997));
  check(expected.absent.count, 0);
  const expectedTotals = Array.from({ length: 10 }, (_, bank) =>
    raw.reduce(
      ([credit, debit], row) =>
        row[1] === bank
          ? [credit + Math.max(0, row[3]), debit + Math.max(0, -row[3])]
          : [credit, debit],
      [0, 0]
    )
  );
  return { search: expected, totals: expectedTotals };
}

function openArrays(json) {
  const rows = JSON.parse(json);
  for (const row of rows) row[4] = row[4].toLowerCase();
  rows.sort((a, b) => b[2] - a[2] || b[0] - a[0]);
  return {
    count: () => rows.length,
    search: (query) => search(rows, query),
    totals: () => totals(rows),
  };
}

export async function measure(json, count, expected, samples = 6, open = openArrays) {
  async function time(work) {
    // Let browser tasks and memory sampling run between measurements.
    await new Promise((resolve) => setTimeout(resolve, 0));
    const start = performance.now();
    const result = work();
    return { ms: performance.now() - start, result };
  }

  const opening = await time(() => open(json));
  const ledger = opening.result;
  try {
    check(ledger.count(), count);
    const results = { rows: count, fixtureBytes: json.length, openingMs: opening.ms };
    for (const [name, query] of Object.entries(cases)) {
      results[name] = [];
      for (let repeat = 0; repeat < samples; repeat += 1) {
        const answer = await time(() => ledger.search(query));
        check(answer.result, expected.search[name]);
        results[name].push(answer.ms);
      }
    }
    results.totals = [];
    for (let repeat = 0; repeat < samples; repeat += 1) {
      const answer = await time(() => ledger.totals());
      check(answer.result, expected.totals);
      results.totals.push(answer.ms);
    }
    return results;
  } finally {
    ledger.close?.();
  }
}
