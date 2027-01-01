# NetworthDB Features

## Scope and Shared Rules

NetworthDB is a self-hosted personal ledger, statement library and financial overview. People sign in to their own books; administrators manage accounts. A new user starts with empty books apart from system accounts. There is no import from the old Node deployment, while established calculations follow its parity examples. The browser and Linux and Android apps expose book workflows. At the reviewed revision, end-to-end encrypted books open in the native apps. A transaction moves a positive integer amount in a currency's minor units between two distinct accounts. All dates use `YYYY-MM-DD` on the wire. Security and ownership apply to records, linked IDs, downloads, and jobs.

## Feature Index

| ID | Outcome | Status | Applies to |
| --- | --- | --- | --- |
| [F-001](#f-001-set-up-an-installation-and-sign-in) | Set up an installation and sign in | Supported | Operators, administrators and account holders |
| [F-002](#f-002-create-and-manage-financial-accounts) | Create and manage financial accounts | Supported | Book owners |
| [F-003](#f-003-enter-correct-and-delete-transactions) | Enter, correct and delete transactions | Supported | Book owners and MCP write clients within scope |
| [F-004](#f-004-search-filter-and-inspect-a-ledger) | Search, filter and inspect a ledger | Supported | Browser and native accounts |
| [F-005](#f-005-classify-with-categories-and-tags) | Classify with categories and tags | Supported | Book owners |
| [F-006](#f-006-test-and-apply-transaction-rules) | Test and apply transaction rules | Supported | Book owners and MCP write clients |
| [F-007](#f-007-review-balances-and-financial-overview) | Review balances and financial overview | Supported | Book owners |
| [F-008](#f-008-upload-and-parse-bank-and-card-statements) | Upload and parse bank and card statements | Supported | Book owners with matching account and layout |
| [F-009](#f-009-manage-coverage-and-replace-earlier-imports) | Manage coverage and replace earlier imports | Supported | Book owners |
| [F-010](#f-010-import-and-remove-a-transaction-csv-batch) | Import and remove a transaction CSV batch | Supported | Book owners and scoped MCP clients |
| [F-011](#f-011-configure-mail-sources-and-run-statement-jobs) | Configure mail sources and run statement jobs | Supported | Book owners with configured mail access |
| [F-012](#f-012-review-mail-before-adding-it-to-the-ledger) | Review mail before adding it to the ledger | Supported | Book owners |
| [F-013](#f-013-browse-credit-card-benefits) | Browse credit card benefits | Supported | Book owners and permitted MCP readers |
| [F-014](#f-014-export-or-replace-books-with-a-backup) | Export or replace books with a backup | Supported | Book owners through the appropriate web or native book surface |
| [F-015](#f-015-enable-and-unlock-end-to-end-encrypted-books) | Enable and unlock end-to-end encrypted books | Supported | Linux and Android account owners |
| [F-016](#f-016-synchronize-rotate-and-recover-encrypted-books) | Synchronize, rotate and recover encrypted books | Supported | Authorized native devices |
| [F-017](#f-017-run-the-stdio-mcp-connector) | Run the stdio MCP connector | Supported | Operator-enabled servers, account owners and Linux native-device users |
| [F-018](#f-018-use-one-encrypted-record-format-for-every-account) | Use one encrypted record format for every account | Required | Browser and native account holders |
| [F-019](#f-019-adopt-shared-rsauth-recovery) | Adopt shared RSAuth recovery | Required | Account holders, administrators and native users returning to encrypted books |
| [F-020](#f-020-rotate-an-account-key-without-rewriting-statement-files) | Rotate an account key without rewriting statement files | Required | Users of encrypted accounts |

## Access and Books

### F-001 Set up an installation and sign in

**Supported** for Operators, administrators and account holders.

Complete first-run setup with a first administrator, then provision or enroll accounts using the configured sign-in flow. Users sign in at the configured public origin with RSAuth, pass their configured second factor, manage sessions and credentials, and can sign out. A forgotten password is replaced through an administrator-created enrollment or recovery link in the current flow. The enrollment link fragment is cleared before rendering. Settings → Users lets an administrator list and add accounts, approve pending registrations, edit another user’s name or role, disable or re-enable access, issue a single-use password link with a displayed expiry, and delete an account. Destructive deletion requires explicit confirmation and removes that account’s books. An administrator edits their own name through Profile. Account roles do not merge financial books. A signed-out or expired session cannot read or write a ledger, and expiry during a staged upload prevents the write.

**Acceptance.** Create two account holders. Sign in to each and confirm only its books are visible. End the first session during an upload and confirm no statement or transaction is created.

### F-002 Create and manage financial accounts

**Supported** for Book owners.

Manage bank, credit card, loan, stocks, bonds and mutual fund accounts. List, search and sort accounts, see current balances, and distinguish open from closed accounts. Patch fields without overwriting unspecified fields. A card label follows the catalog when its bank, variant or type changes; ordinary edits preserve an owner-chosen label. Account options can include account identifiers, statement file passwords, mail subject/sender rules and text rules. Program responses omit statement passwords. Four system accounts per person represent the outside of the books: Unknown, Revenue, Expense and Tumbler. They allow income and spending to use the same transfer model.

**Acceptance.** Add a bank and a card account, rename the card and patch an unrelated field. The label remains. Close the bank account and find it under closed accounts with its ledger intact.

### F-003 Enter, correct and delete transactions

**Supported** for Book owners and MCP write clients within scope.

A transaction stores date, positive amount, source and destination, required description, optional reference, category and subcategory, and up to 20 distinct tags. The ceiling is 1,000,000,000,000,000 minor units; description and reference limits are 16,384 and 4,096 as checked by the ledger. A subcategory requires its parent and account/tag/category references must belong to the same person. An entire replacement supplies all fields. The ledger supports single, batch and bulk changes and bulk deletion. A supplied expected update time must match the current transaction, or the operation returns STALE and asks for a reload. A stale item rejects the whole bulk write or delete. A deleted row no longer contributes to balances or reports. Rules run before new rows persist, with generated changes and tag assignments saved together.

**Acceptance.** Record 2,500 minor units from checking to Expense. Checking falls by 2,500. A transfer to the same account, zero amount or another owner's account is rejected without changing the balance.

### F-004 Search, filter and inspect a ledger

**Supported** for Browser and native accounts.

Open the all-books ledger or one account's transactions. Filter by period, account, name/description, amount and classification where available. Inspect current and earlier balance and a range summary from transactions. The search surface waits for at least two characters before looking up matching items and catalogs. On device, match counts stop at 50,000 and show More Than 50,000 when exceeded. Refresh after saves updates results for the current session. The installable browser app can open its shell offline, displays that it cannot reach the server and offers retry; account ledgers require the server in that surface.

**Acceptance.** Add an amount, reference and tag to a bank transaction, then filter by that account and period. A filter excluding the transaction's date omits the row and its amount from the range totals.

### F-005 Classify with categories and tags

**Supported** for Book owners.

Create, rename and delete categories, one level of child subcategories, and tags. A transaction can have a category, a compatible subcategory and multiple tags. Repeated tags in input collapse to one. A taken name gives a validation failure (HTTP 422). Deleting a classification clears the associated classification reference without changing the transaction's amount or two accounts.

**Acceptance.** Classify an expense as Food → Groceries with a tag. A different category cannot use Groceries. Delete the tag and see the same expense with its category and original amount.

### F-006 Test and apply transaction rules

**Supported** for Book owners and MCP write clients.

Create enabled or disabled groups and rules, arrange their order with pointer or keyboard, and specify conditions and ordered actions. Test rules and preview an on-demand dry run. Conditions can examine ledger fields, account type, categories, tags, imports and references; actions can classify, edit text, move a side of the transaction, stop processing or delete. Rules skip disabled groups or rules. Matching an action that cannot run yields a warning. Regex patterns reject look-around and backreferences. A deletion or stop prevents later rules. On-demand runs return their results directly; `mutated` counts only rows whose values changed. A newer transaction version detected when applying rule changes aborts the write, so the user can reload and review again.

**Acceptance.** Preview a rule that adds Groceries to a matching transaction and verify the ledger is unchanged. Apply it and see one mutation. Repeat without further changes and see zero mutations.

### F-007 Review balances and financial overview

**Supported** for Book owners.

See cash flow, spending, income, time series, balance sheet and net worth by selected period. Figures derive from transactions, using the caller's local day for reporting boundaries. A transfer between two owned accounts moves their balances without adding outside income or spending. The home view and active period update after edits; per-person period, appearance and Home section order follow the account across devices. Home section reordering supports arrow keys.

**Acceptance.** Start with income to checking, transfer part to savings and pay an expense from checking. The two-account total reduces only by the expense, and the internal transfer does not add a second income or expense.

## Collect and Review Statements

### F-008 Upload and parse bank and card statements

**Supported** for Book owners with matching account and layout.

Upload PDF with text, CSV, supported Excel or a ZIP containing supported files. Account readers expect date, description and money headings and use row balances when present as an arithmetic check. Reject a mismatched balance, scan or photo without text, unsupported layout, or several accounts under an undifferentiated table. Without row balances, classification uses the available columns and marks. General Indian bank headings support many accounts, with fixtures for layouts including SBI, HDFC, ICICI, Axis, Kotak, BOB, PNB and DBS. Card layouts have bank-specific readers for BOB, CSB, Federal, HDFC, ICICI, IDFC FIRST, IndusInd, OneCard, PNB, YES, Axis, SBI Card and Kotak. Cards generally lack row balances; compare against total due. Native uploads use the platform file picker. A protected PDF is stored in its original form and password handling stays within the owner's account.

**Acceptance.** Upload a supported account file with an inconsistent running balance. The upload is refused and leaves the ledger untouched. Correct the input and verify the uploaded original can be downloaded in its own file format.

### F-009 Manage coverage and replace earlier imports

**Supported** for Book owners.

Statement files and imported rows appear under the account with covered months, gaps and balance discrepancies. A short statement is assigned to the month containing most of its days; an annual statement goes to the relevant year. Other ranges require an entered period. Upload parses immediately and returns a list because an archive can contain more than one statement. A readable spreadsheet takes precedence over a PDF for the same period’s transaction rows. Differences between their rows do not generate a warning. Re-sync one specific statement to replace its previous ledger import. An annual statement supersedes only the months it actually covers. If it has no rows for some months with existing transactions in its range, it returns STATEMENT_EMPTY_MONTHS and lists the months; only an explicit confirmation allows those months to be replaced. When annual data is authoritative for a month, a later monthly contribution cannot duplicate the covered rows and conflicting attempts can be refused. Download and remove individual files or whole statements; file/metadata changes and their resulting ledger rows commit together.

**Acceptance.** Import a statement with three rows, then re-sync the same statement. It still contributes three rows. Confirm an annual replacement and see its replaced months accounted for once.

### F-010 Import and remove a transaction CSV batch

**Supported** for Book owners and scoped MCP clients.

Import a transaction CSV whose first five headings are Date, Description, Ref, Credited, Debited in order, ignoring case, surrounding whitespace, a UTF-8 BOM and extra columns. Ignore blank rows and validated rows with neither credit nor debit. Require a valid date and nonempty description, and accept an optional reference. Invalid quoting, amounts, missing columns, negative credits or debits, or both a positive credit and a positive debit reject the entire batch with the failing row number. Assign valid rows to one import batch. A batch can be replaced or deleted together, with a rule-filtered row handled before persistence. Application ledger CSV is rejected from the mail source review path, where bank statements are required.

**Acceptance.** Import a valid two-row batch and remove its import. Both rows disappear and manual transactions remain.

### F-011 Configure mail sources and run statement jobs

**Supported** for Book owners with configured mail access.

Create or change one read-only IMAP or Thunderbird source at a time. IMAP uses TLS with a public-authority certificate and does not mark messages read. A changed host or username requires reentering the password; API responses never return it. Thunderbird profiles can be picked only inside the operator's configured folder. Match account subjects and allowed From addresses or domains; owners can set an override for trusted forwarding. Subsequent jobs read new mail since the last complete run, or start over after account/source changes. Track progress and cancel a job. The server schedules up to four jobs overall and one per person. Restart-interrupted jobs can restart up to three times. A disabled owner loses job execution. Native encrypted accounts read mail while their app runs.

**Acceptance.** Change an existing source's host without a password and see it rejected. Run a valid source twice; the second run does not duplicate pending attachments.

### F-012 Review mail before adding it to the ledger

**Supported** for Book owners.

Matching attachments enter a pending queue with sender and filename. Review, approve or discard on the server or device that fetched them. Failed parsing displays an error with the pending file still available for review. Approval assigns a valid period and imports only then. A repeated fetch skips already staged files and keeps the first accepted file of its kind. A warning on one attachment does not stop remaining messages.

**Acceptance.** Fetch a permitted bank sender's attachment, check that no ledger row appears before approval, then approve it and see one statement import. Refetch the same mail and see no second import.

### F-013 Browse credit card benefits

**Supported** for Book owners and permitted MCP readers.

Browse banks, card variants and benefit catalogs and inspect an account's matching rewards, conditions or benefits. Benefits appear as flat entries. Some recognized card statement formats have no benefits catalog or default mail subject; the owner may still add mail subjects to the account.

**Acceptance.** Choose a variant with a catalog and see its listed benefits. A supported card without catalog coverage still opens its statement workflow.

## Backup, Sync and Encryption

### F-014 Export or replace books with a backup

**Supported** for Book owners through the appropriate web or native book surface.

Export an AES-256 ZIP with a password of at least 12 characters. It contains `manifest.json`, `books.json` and original statement files. It includes account secrets, ledger, taxonomy, rules, statements and client settings at one point in time. Mail sources and their passwords are excluded. There is no retained server download. Restore validates password, format, IDs and files before replacing all books atomically. Confirm replacement if data exists. A same-instance different-account restore can be rejected when the original IDs are still used. Restore is limited to one at a time and 512 MiB. An interrupted export fails as a broken download.

**Acceptance.** Back up a book with a statement, restore it on a compatible empty installation and compare the original file and resulting balances. Try a wrong password and verify the destination is untouched.

### F-015 Enable and unlock end-to-end encrypted books

**Supported** for Linux and Android account owners.

Start from Encryption settings in the app and save the recovery key before sealing the account. Encrypted books cannot open on the current web surface, server-held tokens cannot reach them, and statement mail is processed in the running native app. Unlock with recovery key, optional password slot or passphrase; repair the password slot after an administrative reset. A device that previously opened the vault uses system secret storage until sign-out. Sign-out removes local books and key even with an expired session. Changing the server warns about unsent changes and clears saved books and keys for accounts on the old server. Earlier installation backups retain their prior data. If the owner loses the password slot, passphrase and recovery key, neither the server nor an administrator can open the previous books. Encryption settings can turn off the mode; when the server refuses or a transition fails, Stay Encrypted resumes the protected account and reseals any affected local changes.

**Acceptance.** Enable encryption from Linux, then try the same account in the browser and see the native-app direction. Unlock on Android with an approved method and verify the same ledger. Sign out of Android and reopen; the cached books are unavailable.

### F-016 Synchronize, rotate and recover encrypted books

**Supported** for Authorized native devices.

Encrypted device sync applies to accounts, transactions, categories, tags, imports, rule groups and rules, statements, mail sources and settings. Read record pages after a version in order, up to 2,000 rows. A write names its previous version; conflict returns no accepted version for that record while other valid records can save. The device reconciles newer edits with deletions taking precedence, checks related records after a complete read, and when two statements claim a month keeps the first statement and both files. A file is uploaded before its record and fetched when opened. Reconcile after an older installation restore by pulling the restored account and resending local records and files the server lacks. Sealing and opening preserve a complete copy through an interrupted transition. Rotation keeps retired keys until resealing completes. An unfamiliar key or unexpected shift to readable mode requires owner review and blocks outgoing data.

**Acceptance.** Add local work, interrupt a sealing transition and restart. The account resumes without losing work. Restore an earlier installation snapshot, let the known device reconnect, and verify the omitted record and its file return.

## Connect an Assistant

### F-017 Run the stdio MCP connector

**Supported** for Operator-enabled servers, account owners and Linux native-device users.

Configure `networthdb-mcp` with the instance address and a scoped token. Server access tokens are shown once and can be revoked. A read scope exposes permitted read functions; write adds changes and rule test or dry run. Account, transaction and import, taxonomy, rule, dashboard, statement sync/jobs and card catalog operations are available subject to permissions. Exclude backups, mail source configuration, client settings and sign-in management. For encrypted books the running Linux app can listen on a private same-user Unix socket with an app-generated token. Choosing a new scope, turning access off or signing out invalidates the prior token. The assistant receives requested data and can send it to its model provider.

**Acceptance.** List balances using a read token and attempt a transaction creation. Creation is refused. Turn local app access off and verify the previous socket token no longer succeeds.

## Approved Follow-up Outcomes

### F-018 Use one encrypted record format for every account

**Required** for Browser and native account holders.

Store accounts, transactions, rules and statements encrypted for every user. Give each person the choice to let the server open authorized jobs or to restrict access to their devices. The browser must open its authorized account using the same book semantics. The device stores, searches and computes totals; server-fetched bank mail is readable to the server only when permitted. Approval supersedes the earlier plan to keep encrypted accounts out of the browser.

**Acceptance.** Create accounts under both key settings, run identical ledger and statement fixtures, and compare balances and records. The server cannot read the device-only fixture. Both accounts can open with an authorized browser.

### F-019 Adopt shared RSAuth recovery

**Required** for Account holders, administrators and native users returning to encrypted books.

Use the suite's shared recovery and enrollment steps, navigation, policy and error states with NetworthDB presentation. Keep second-factor, passkey and Security settings behavior consistent. Successful recovery restores login access; the encrypted book still must be opened with a valid unlock method where required. A partial branch and draft PR do not establish released support.

**Acceptance.** Recover a password through the shared flow and satisfy the configured second factor. The account signs in and its device-only ledger remains locked until a valid unlock method is provided.

### F-020 Rotate an account key without rewriting statement files

**Required** for Users of encrypted accounts.

Each encrypted file has its own key, and only its encrypted metadata carries that key. Replacing the account key rewrites affected small records without uploading the unchanged statement files again.

**Acceptance.** Rotate the account key with an existing statement file. Verify the file can still be downloaded, with no transfer of the unchanged file during rotation.

## Open Questions

- F-008 layout evidence is mainly synthetic. Which real bank outputs and card variants have been checked with authorized sample files?
- F-015 to F-018 need real Android throughput, secure storage after restart, and hardware security key verification. Which target scale and device classes are required?
- F-018 and F-019 need a completed browser/device migration and integrated account recovery check. How should earlier on-device data be handled as the supported format changes?
- Installation security review and a representative restore rehearsal remain pending. Which operating topologies and retention arrangements should the rebuilt product guarantee?
