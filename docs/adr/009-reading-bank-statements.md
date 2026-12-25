# ADR-009: Reading Bank Statements

## Status

Accepted

## Context

Banks send statements as protected PDFs, a few as CSV files, Excel workbooks or ZIP archives. The Node app read those of ten banks with pdf.js, qpdf and one parser per card. Statements come from outside, so a file can be broken or made to exhaust the server.

## Decision

- `packages/statements` implements the `StatementReader` port of the core. It gets bytes and passwords and returns a period, the days covered, two balances and rows. The Linux and Android workers exchange this data over anonymous pipes using the same frame protocol.
- The statements of bank accounts have one reader for all banks (`packages/statements/src/tables`). It finds the table by its headings, whose many names it knows, and uses the position of each word to tell the columns apart. PDFs, workbooks and CSV files go the same way.
- An account statement prints the balance after each transaction. The reader follows it from row to row, or from day to day where a bank shuffles the rows of a day, and refuses a file that does not add up. Nothing in it is guessed: a wrong row would be worse than none.
- A credit card is a `Variant` in `VARIANTS`. The older ones have a module with a `Layout`: functions that clean the text and find its dates, balances and rows. A card without a `Layout`, and every workbook but that of BOB, is read by the headings of its table. Cards print no running balance, so nothing proves their rows.
- PDFs are read with `hayro-interpret`, in Rust and without unsafe code of our own. Characters become lines by their position, the way pdf.js grouped them for the Node app, because the readers depend on it.
- Workbooks of the format before 2007 (`.xls`) are read with `calamine`. Some banks give that name to text with tabs, which is read as such.
- Files are stored as uploaded. A protected PDF stays protected, and the text is read again when it is needed instead of being stored beside the file.
- A statement can have several files. Transactions come from the first one that has any: a workbook (`.xlsx` before `.xls`), the PDF, then a CSV file.
- The statement of a year replaces rows within its printed range. When it lacks a printed range, the first and last transaction dates bound what it can replace. Replacing rows from an in-range month absent from the annual file requires confirmation naming that month. Deleting the year restores rows from the monthly files in one transaction.
- Archives have limits on the number and size of their files, PDFs on their pages, and workbooks on the rounds of their password hash.
- On Linux the server and desktop app parse statements and unpack archives in a subprocess. Each has a 512 MiB address-space limit, a five-second CPU limit and an eight-second wall-clock limit, with at most two concurrent workers. A crash or limit failure counts as a broken file, and canceled requests stop their workers.
- Android exchanges the same frames over anonymous pipes with an isolated service. The service runs one request per process, caps Rust allocations at 384 MiB and CPU time at five seconds, and terminates on an eight-second wall clock or when the app cancels. Service startup, transport and parser failures count as a broken file.
- Before interpreting a PDF page, the reader counts its operations and walks invoked forms, including forms that draw no text. It reads page content without annotation appearances.
- The reader bounds the cell count and the combined text of expanded Excel cells. It checks legacy shared-string references before handing the workbook to `calamine`.

## Consequences

### Positive

- Uploading a file is enough: nobody enters its period or balances.
- The same made-up statements give the same rows, periods and balances as the Node app, which `cargo test -p networthdb-statements` compares.

### Negative

- A card with a `Layout` needs a new fixture and often a change to its module when the bank changes the statement.
- An account statement with one unreadable row is refused as a whole.
- Scanned statements have no text and need their period entered. Their transactions stay out of the ledger.

## Alternatives Considered

| Alternative | Why rejected |
| --- | --- |
| `pdfium` or `mupdf` bindings | Native libraries in the image, and unsafe code that reads files from outside |
| pdf.js in a Node sidecar | A second runtime for one task |
| One generic reader for the text of all credit cards | The Node app started that way; without a running balance and with columns lost in the text, the differences between banks are code, not values |
| A module per bank for account statements | Banks have several layouts each and change them; the headings and the balance are what they share |

## References

- [Banks and how sure we are of each](../statements.md)
- [Workflow inventory and parity](../parity.md)
- `packages/statements/src/banks`
