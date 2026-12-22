# ADR-009: Reading Bank Statements

## Status

Accepted

## Context

Banks send statements as protected PDFs, a few as CSV files, Excel workbooks or ZIP archives. The Node app read those of ten banks with pdf.js, qpdf and one parser per card. Statements come from outside, so a file can be broken or made to exhaust the server.

## Decision

- `packages/statements` implements the `StatementReader` port of the core. It gets bytes and passwords and returns a period, the days covered, two balances and rows. It does no IO.
- Each bank is a module with a `Layout`: functions that clean the text and find its dates, balances and rows. Adding a card means adding a `Variant` to `VARIANTS`.
- PDFs are read with `hayro-interpret`, in Rust and without unsafe code of our own. Characters become lines by their position, the way pdf.js grouped them for the Node app, because the readers depend on it.
- Files are stored as uploaded. A protected PDF stays protected, and the text is read again when it is needed instead of being stored beside the file.
- A statement can have several files. Transactions come from the first one that has any: rows imported from the Node app, a workbook, the PDF, then a CSV file.
- The statement of a year replaces the rows of the months it covers, whichever was uploaded first.
- Archives have limits on the number and size of their files, PDFs on their pages, workbooks on the rounds of their password hash. Reading runs on the blocking pool, and a file that makes a reader panic counts as broken.

## Consequences

### Positive

- Uploading a file is enough: nobody enters its period or balances.
- The same made-up statements give the same rows, periods and balances as the Node app, which `cargo test -p networthdb-statements` compares.

### Negative

- A bank that changes its layout needs a new fixture and often a change to its module.
- Scanned statements have no text and need their period entered. Their transactions stay out of the ledger.

## Alternatives Considered

| Alternative | Why rejected |
| --- | --- |
| `pdfium` or `mupdf` bindings | Native libraries in the image, and unsafe code that reads files from outside |
| pdf.js in a Node sidecar | A second runtime for one task |
| One generic reader with settings per bank | The Node app started that way; the differences between banks are code, not values |

## References

- [Workflow inventory and parity](../parity.md)
- `packages/statements/src/banks`
