# ADR-006: Ledger Without Summary Tables

## Status

Accepted

## Context

The Node app kept a monthly summary per account next to the transactions. Every write had to rebuild the summaries from the oldest changed date on, under a lock per account, and a failure between the two left balances that did not match the transactions. A person has tens of thousands of transactions at most.

## Decision

- A transaction moves an amount in minor units from a source account to a destination account. Four system accounts per person (Unknown, Revenue, Expense, Tumbler) stand for the outside world, so income and spending are transactions like any other.
- Balances, summaries, series and net worth are sums over the transactions, computed by Postgres from covering indexes. Nothing derived is stored.
- Composite foreign keys on the owner and the id keep a row of one person from referring to a row of another, whatever the code does.
- Rules are evaluated in the core before rows are written. A change, its rows and its tags are one database transaction.

## Consequences

### Positive

- A balance cannot be stale, and the import can compare its result with the summaries of the Node app.
- No locks, no rebuild jobs, no repair command.

### Negative

- A net worth over many years reads every transaction of the person. That is an index scan of a few megabytes at the expected size.

## Alternatives Considered

| Alternative | Why rejected |
| --- | --- |
| Keep the monthly summaries | They exist for speed that this size does not need, and they can go stale |
| Materialized views | Refreshed for everyone at once, and stale between refreshes |
| Double-entry lines (two rows per transaction) | Twice the rows for the same information, since every transaction has exactly two sides |

## References

- [Workflow inventory and parity](../parity.md)
