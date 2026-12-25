---
name: networthdb-security-review
description: Review changes to NetworthDB statement ingestion, backups, native storage and sync, encryption, or local assistant access.
---

# NetworthDB Security Review

Start with the [DotMCP security review](https://github.com/atb00ker/dotmcp/blob/main/development/skills/security-check/SKILL.md). Follow the changed operation through the web or native entry point, the domain service, and the repository. Use made-up accounts, statements, and backups in regression tests.

## Trust and Recovery Checks

| Question | What to verify | Regression checks |
| --- | --- | --- |
| Who sent this statement? | Review the sender and the account before accepting mail attachments. Only a person's approval lets mail change the ledger. An unknown sender or an app-exported CSV must stay out. | `mail_only_changes_ledger_after_approval` in `packages/device/src/store/tests.rs` and `statement_mail_waits_sealed_for_its_owner` in `packages/database/src/repositories/tests.rs` |
| What does this file grow to? | Bound work where the reader expands workbook cells or follows PDF forms. Verify that Linux reaps the worker on deadline or cancellation and that the isolated Android service can run again after cancellation. | `refuses_pdf_past_its_operation_budget`, `refuses_workbook_past_its_cell_text_budget`, `refuses_legacy_workbook_past_its_expanded_text_budget`, `reaps_a_worker_after_timeout`, and `reaps_a_worker_when_the_caller_cancels` in `packages/statements`, `server_runs_the_statements_worker` in `apps/api/tests/statement_worker.rs`, and `StatementWorkerTest` in `apps/apk/gen/android/app/src/androidTest` |
| Is one complete copy of the books left at every step? | Check both stores when statement imports, restores, or encryption transitions stop halfway. The file, its transactions, and the replacement of older rows commit together. | `cancelled_statement_import_leaves_no_files_or_duplicate_rows` and `finish_seal_checks_the_records_after_a_takeover` in `packages/database/src/repositories/tests.rs`, `statement_changes_roll_back_with_their_files_and_rows` and `a_backup_replaces_everything_or_nothing` in `packages/device/src/store/tests.rs`, and `lost_requests_lose_nothing` and `lost_answers_lose_nothing` in `apps/api/src/routes/tests_device.rs` |
| Which key ID does the device remember? | Check the account ID and the server and sign-in name bindings. A different key needs agreement before sync. During rotation, make sure the device can still open its local books without the server. | `keeps_the_key_id_for_both_the_account_and_sign_in_name` and `rotation_reopens_existing_books_without_server_keys` in `packages/device/src/encryption/mod.rs` |
| Can the person take an import out again? | Check that removing an import also removes its rows, makes room for the correct statement, and restores eligible monthly rows. Require a decision before an annual import replaces months with no rows in that file. | `a_partial_year_only_replaces_rows_within_its_dates`, `a_year_requires_confirmation_for_missing_months_with_rows`, and `deleting_one_statement_file_restores_rows_from_the_remaining_file` in `packages/device/src/store/tests.rs`, and `a_removed_statement_file_does_not_return_from_another_device` in `packages/device/src/store/sync_tests.rs` |
| What happens to unsent changes? | An I/O error while opening the database must leave it available to retry. Confirm a deliberate discard when signing out, changing servers, or reloading a damaged database. | `keeps_books_when_open_fails`, `damaged_books_are_replaced_only_after_confirmation`, `signs_out_the_last_account_even_when_no_session_loaded`, and `changing_server_checks_each_saved_account_before_deleting` in `packages/device/src/encryption/mod.rs` |
| Which programs can open the books? | Verify the private Linux socket, same-user access, and read-only scope. A connection ends when its token is revoked or the person signs out. | `programs_read_an_encrypted_account_on_the_computer` in `apps/api/src/routes/tests_device.rs`, `closing_the_listener_cancels_active_requests` in `packages/device/src/encryption/programs.rs`, and `app_tokens_are_only_for_a_socket` in `apps/mcp/src/client.rs` |

## Repository Decisions

- [ADR-009](../../../docs/adr/009-reading-bank-statements.md) covers parsing and choosing which statements contribute rows.
- [ADR-012](../../../docs/adr/012-backup-archive.md) covers backup compatibility and restore.
- [ADR-015](../../../docs/adr/015-end-to-end-encryption.md), [Encryption](../../../docs/encryption.md), and [Sync](../../../docs/sync.md) cover the device, its keys, and the server's view of the records.
- [MCP](../../../docs/mcp.md) covers assistant access and the difference between server and native tokens.
