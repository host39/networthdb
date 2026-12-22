# Workflow Inventory and Migration Parity

What the Node app did, what the Rust service does with it, and which records prove that the move kept them. The Node app is kept whole on the [`v1` branch](https://github.com/host39/networthdb/tree/v1); paths marked `v1` below are on it.

## Product Requirements

| Requirement ([requirements.md](product/requirements.md)) | Covered by |
| --- | --- |
| Inventory the workflows of the Node app and use them as the baseline | This document ([#3](https://github.com/host39/networthdb/issues/3)) |
| Existing financial information stays available and recognizable | [Import](./import.md) and its reconciliation report |
| Accounts, statements, calculations and summaries match the current app | Parity tests with the figures of the Node app's own tests; a check against the real data before the switch ([#6](https://github.com/host39/networthdb/issues/6)) |
| Intentional behavior changes are product decisions | [Intentional Differences](#intentional-differences) |
| RSAuth protects the app, and signing in reaches the owner's information | Service and web app |
| Financial information stays private during the check | The import only reads its source and prints counts and differences; tests use made-up data |
| No temporary compatibility layer | None is built; the Rust service replaces the Node app |
| No new budget, reporting or bank integration roadmap | Out of scope; new ideas need their own issue |
| A returning user signs in and sees the same figures | [#6](https://github.com/host39/networthdb/issues/6), because it needs the real data |

## Workflows

| Workflow | `v1` source | In Rust |
| --- | --- | --- |
| Accounts of six kinds (bank, credit card, loan, stocks, bonds, mutual funds), open or closed, with search, sort and current balance | `core/src/domains/account` | Done |
| System accounts (Unknown, Revenue, Expense, Tumbler), one of each per person | `core/src/domains/account/helpers.ts` | Done |
| Account secrets: file passwords, mail rules, text rules | `core/src/domains/account/entities` | Done |
| Transactions between two accounts, filters, single, batch and bulk changes | `core/src/domains/account/transactions` | Done |
| Balance on a date and summary of a range | same | Done |
| Categories (two levels) and tags | `core/src/domains/account/taxonomy` | Done |
| Transaction rules, on new rows and on demand, with a dry run and a test | `core/src/domains/account/rules` | Done |
| Dashboard: cash flow, spending, income, series, net worth | `core/src/domains/account/dashboard` | Done |
| Statement files: upload, download, months covered, gaps and balance mismatches | `statements/src/storage`, `statements/src/pipeline/stages/metadata` | Done |
| Statement transactions CSV into the ledger, replacing the earlier import of that statement | `core/.../ledger-ingest-service.ts` | Done |
| Per-person app settings, such as the active period | `users.client_settings` | Done |
| Sign-in, sessions, second factors, recovery, user administration | `core/src/domains/auth`, `user` | Done, by RSAuth |
| Reading the PDF, CSV, Excel and ZIP statements of ten banks | `statements/src/banks` | Done |
| Statements from mail, background jobs | `core/src/domains/sources`, `jobs` | Done |
| Backup archive | `core/src/domains/account/backup` | Done |
| MCP server | `mcp/src` | Done ([tools](./mcp.md)) |
| Credit card benefit catalogs | `platform/data/credit-cards`, `platform/src/cards` | Done |
| Web app: home, accounts, ledgers, statements, rules, categories and tags, card benefits, jobs, search and settings | `apps/web` | Done; the check against the real data is left ([#6](https://github.com/host39/networthdb/issues/6)) |

## Representative Records

The import and the parity tests use made-up records with these shapes. A check of real data covers the same list.

| Record | What to compare |
| --- | --- |
| Open bank account with statements for several months | Label, number, dates, balance today, balance at each month end |
| Credit card with a variant | Label, statement months, gaps |
| Closed account | Hidden from the open list, shown with `status=closed` |
| Loan or investment account | No statements, balance from transfers |
| Transfer between two instrument accounts | Leaves one balance, enters the other, counts as neither income nor spending |
| Spending to Unknown | Counts as uncategorized and as unknown counterpart |
| Categorized and tagged transaction | Category, subcategory and tags kept |
| Statement with a monthly gap and one with a wrong opening balance | Gap months, `mismatched` and `discontinuity` |
| Annual statement by financial year (`FY24-2025`) and by calendar year (`2024`) | Months covered |
| Rule group with nested conditions | Same matches, same changes, same warnings |

## Intentional Differences

| Difference | Why |
| --- | --- |
| Passwords are not carried over: every imported person gets a one-time enrollment token and sets a new password | RSAuth never sees a password (OPAQUE), so an old password hash has no use there |
| Account numbers, file passwords and statement files are sealed with a server key, not with a key in the browser | One key to back up instead of a second secret per person; statement reading and matching need the plain values on the server anyway |
| Statement files live in Postgres instead of a folder | One place to back up, and a statement and its rows change in one transaction |
| Balances are computed from the transactions; there is no monthly summary table | The same figures with nothing that can go stale |
| Rules run before new rows are written | A row that a rule deletes is never stored, and a failure leaves nothing half done |
| Applying a rule on demand answers with the result instead of starting a job | It takes seconds at most |
| Dates of statement coverage are `YYYY-MM-DD` like every other date, not `DD-MM-YYYY` | One date format on the wire |
| Rule patterns have no look-around or back-references | They run in linear time, so no pattern can stall the server. The import lists rules it could not take over |
| Monthly statements are named after the month they cover, not the month they arrive in | One meaning of a month in the whole app. The import renames them |
| A statement is synced again with `POST .../statements/{id}/sync`; the general `transactions-sync` endpoint is gone | It only makes sense for one statement |
| An uploaded file is read at once, not by a job, and an upload answers with a list | Reading takes less than a second, and an archive can hold several statements |
| Mail sources are created, changed and deleted one by one. Their host, user name and password are sealed together | The old route replaced the whole list, passwords included |
| Mail is read over TLS with a certificate from a public authority; the switch for it is gone | A password never travels in the clear |
| Thunderbird profiles come from one folder that the operator names (`THUNDERBIRD_DIR`) | The old app took any path on the server |
| A sync has no options. It reads what is new since the last complete one, and everything again after the account or a mail source changed | The options worked around mails that an earlier rule had missed |
| A sync that a restart cuts off runs again by itself | It was marked as failed |
| A backup is one download, and a restore answers when it is done. No finished archive waits on the server | Nothing private is kept, and there is nothing to expire |
| A restore replaces all records instead of merging them, and asks first when there are any | What is in the backup is what you get, balances included |
| Backups hold the statement files, but neither the mail sources nor their passwords | Banks do not keep statements for ever, and a mail password must not leave the server |
| A protected PDF is stored as it came, and its text is not stored | Fewer copies of private data; the passwords are sealed beside it |
| An Excel workbook is stored as a workbook, not as text named `.csv` | The download is the file the bank sent |
| Card catalogs answer with a list of benefits instead of nested groups, and their fields are camelCase | One shape for every benefit, and the same names as the rest of the API |
| A credit card changes its label only when its bank, variant or type changes | Labels of imported accounts stay |
| No warning when the PDF and the workbook of a month differ | The workbook wins, as before; the alerts of the Node app are gone |
| The MCP server signs in with an access token of limited scope, not with a password in the chat | A password never reaches a model, and a token can be revoked |
| The MCP server has no tools for backups, mail sources, the profile, users or files on the device | Too much to lose when a model is misled |
| The MCP server has no SQL tool; `dashboard_get` answers what its prompts used SQL for | It would need the database on the user's device |
| `mutated` counts only transactions that a rule really changed | The old count included rules that matched and changed nothing |
| Replacing a transaction is a `PUT` with every field | The old `PATCH` needed every field too |
| Categories, tags and rules are returned whole, without paging | A person has a few dozen |
| The web app has no encryption or unlock screens | The server seals the secrets, so there is nothing to unlock |
| A forgotten password is replaced with a link that an administrator makes | The server sends no mail |
| The web app has no assistant of its own | The MCP server brings your books to the assistant you use |
| Period, look and home sections are stored with the person, not in the browser | They are the same on every device |
| Dragging a rule or a home section also works with the arrow keys | Not everyone uses a pointer |
| A name that is taken answers `422`, not `409` | One status for every business rule |
