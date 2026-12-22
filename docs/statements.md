# Bank Statements

Which statements NetworthDB reads and how sure we are of each. [ADR-009](./adr/009-reading-bank-statements.md) has the design.

**No layout here was checked against a real statement of ours.** The tests use made-up files with the headings, dates and marks that the sources below describe. Compare the first statement of each account with what the ledger shows.

## Accounts

Statements of savings, current and overdraft accounts are read as PDF, `.xlsx`, `.xls` and CSV files, or in a ZIP archive. One reader serves all banks. It needs a table with headings for the date, the description, the money and usually the balance, in the words that Indian banks use for them.

The balance after each transaction proves the rows. When they do not add up, the upload is refused and nothing enters the ledger. A statement without balances is read by its columns and marks alone, so nothing proves it.

| Bank | Layouts | Evidence |
| --- | --- | --- |
| State Bank of India | Internet banking PDF and text saved as `.xls`, YONO PDFs, protected `.xlsx`, overdraft | Reader code, descriptions |
| HDFC Bank | PDF, `.xls`, delimited text | Reader code |
| ICICI Bank | PDF, `.xls` | Reader code |
| Axis Bank | PDF, `.xls` | Reader code. The PDF headings were also seen in one real statement, which was not kept |
| Kotak Mahindra Bank | PDFs with one or two money columns, sweep account, CSV | Reader code, descriptions |
| Bank of Baroda | `.xls`, PDF | Reader code, descriptions |
| Punjab National Bank | PDF with the narration last | Reader code, descriptions |
| DBS Bank | PDF | Reader code |
| Canara, Union, Indian, Karur Vysya, South Indian, Central, IDBI and Karnataka Bank | Headings, order and date formats | Descriptions |
| HSBC | Headings, no balance on each row | Descriptions |
| AU, Bandhan, CSB, Federal, IDFC FIRST, Indian Overseas, IndusInd, RBL, Standard Chartered, UCO and YES Bank | None of their own | General headings only |
| Any other bank | None of their own | General headings only |

### What Is Not Read

- Scans and photos, which have no text.
- Tables without headings, such as a branch report of Karnataka Bank.
- HDFC's delimited text when a narration has a comma, because the file does not quote it.
- Statements that list several accounts, when the second one follows under the same headings. They are refused.

### Periods

A statement of up to a month belongs to the month with most of its days, and one of a year to that year. For any other range, enter the period while uploading.

## Credit Cards

The rows of a card have no balance to prove them. Check the total due.

| Bank | Files | Evidence |
| --- | --- | --- |
| BOB, CSB, Federal, HDFC, ICICI, IDFC FIRST, IndusInd, OneCard, PNB and YES Bank | PDF, some CSV | The readers of the Node app, which give the same rows as before |
| Axis Bank | PDF, `.xlsx` | Reader code |
| SBI Card | PDF | Reader code |
| Kotak Mahindra Bank | PDF | Reader code |
| HDFC Bank | `.xls` and the CSV with `~\|~` between its cells | Reader code |
| ICICI Bank | `.xls` | Reader code |

SBI Card, Axis and Kotak cards have no known mail subjects and no list of benefits yet. Enter the subjects of their mails in the account's settings.

## Evidence

| Word | What it means |
| --- | --- |
| Reader code | An open source program reads this layout. Its authors say or imply that they used it on their own statements; their samples are not public |
| Descriptions | A company that converts statements describes the columns and their order |
| General headings only | Nothing about this bank was found. Its statement is read when it uses the usual headings |

## Sources

Layouts were learned from these and no code was copied.

| Source | For |
| --- | --- |
| [xfina](https://pypi.org/project/xfina/) | SBI, HDFC, ICICI, Axis and BOB accounts; HDFC, ICICI and Axis cards |
| [indian-bank-statement-parser](https://github.com/raptar231/indian-bank-statement-parser) | SBI, HDFC, ICICI, Axis, Kotak, PNB and DBS |
| [stmt-forge](https://github.com/madhav921/stmt-forge) | SBI, Axis and Kotak cards |
| [beancount-india](https://github.com/arpankapoor/beancount-india) | SBI and HDFC exports |
| [Kotak reader of firefly-auditor](https://beta.pkg.go.dev/github.com/smurfpandey/firefly-auditor/accounts/kotak) | Kotak CSV |
| [How 25 Indian banks print their statements](https://smartxtract.com/indian-bank-statement-formats/) | Names and order of the columns |
| [BankConv](https://bankconv.com/banks/india) | Descriptions per bank |

## Adding a Layout

1. Write a statement with made-up names, numbers and amounts in the layout of the bank. Never commit a real one, not even with parts removed.
2. Save it in `packages/statements/tests/fixtures/tables/accounts` or `cards`. In a `.txt` file, the position of a word is its place on the page.
3. Add what it should say to `expected.txt` there and run `cargo test -p networthdb-statements`.
