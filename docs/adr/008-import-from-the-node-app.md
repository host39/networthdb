# ADR-008: Import From the Node App

## Status

Accepted

## Context

The data of the Node app has to arrive complete, and nobody can check thousands of transactions by hand. The move will be tried more than once before the switch, while the Node app keeps running.

## Decision

- A separate command (`apps/import`) copies the data. The server knows nothing about the old formats, and the command is deleted after the switch.
- It reads the old database in one read-only transaction, so it sees a single state and cannot change it.
- It writes through the repositories of the server and keeps the ids of the old rows. Then it reads everything back the way the server does and compares it with the source, including the monthly balances the Node app had stored.
- It can be repeated. A person who already has data is refused unless `--replace` is given, which deletes that data and imports again.
- People are matched by username. RSAuth creates the missing ones, each with a one-time enrollment token.
- What cannot be carried over is reported, not guessed.

## Consequences

### Positive

- A difference shows up in the report instead of months later in a balance.
- A failed attempt costs nothing: fix the cause and run it again.

### Negative

- `--replace` also deletes what was entered in the new app since. Use it only before the switch.
- Each person has to set a new password.

## Alternatives Considered

| Alternative | Why rejected |
| --- | --- |
| SQL migrations over the old schema | The old values are sealed with other keys and partly live in files; the schemas would stay tied together |
| Merge into existing data | Needs rules for every conflict, for a situation that `--replace` avoids |

## References

- [How to run the import](../import.md)
- [Workflow inventory and parity](../parity.md)
