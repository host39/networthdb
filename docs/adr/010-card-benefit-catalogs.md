# ADR-010: Card Benefit Catalogs

## Status

Accepted

## Context

What a credit card offers is reference data that issuers change often. People and AI assistants update it, and the web app and the MCP server have to show the same facts.

## Decision

- Each card is a `catalog.json` in `packages/cards/data/<bank>/<variant>`, beside the research it was taken from. Changes are reviewed as file diffs.
- The files are built into the program. There is no data folder to deploy or to find at run time.
- The core reads and checks them. The server does not start with a catalog that is not valid, and a test compares the catalogs with the statement readers, so a card with a reader always has one.
- Clients get them only from the API. A benefit is one entry with its group and label, so a new one needs no new field in the contract.
- A new credit card account is labeled with the name in its catalog. The label is stored, so a later change of the catalog renames no account.

## Consequences

### Positive

- Every client shows the same facts and names.
- A mistake in a catalog fails the tests, not the page that shows it.

### Negative

- New facts need a new build.
- A new benefit means editing every catalog.

## Alternatives Considered

| Alternative | Why rejected |
| --- | --- |
| A database table | Changes would skip review, and every installation would need its own update |
| Files read at run time | The image holds one program and nothing else |

## References

- [How to change a catalog](../../packages/cards/data/README.md)
