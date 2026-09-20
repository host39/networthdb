# Naming

Applies to new code and to code you touch. Do not mass-rename existing code unless asked. Never rename contract-bound names: API/JSON fields, DB columns, env vars, route params, serialized or snapshot keys.

This mirrors the developer's user-level naming rules so the convention holds for every contributor.

## No "From" or "Of" in Function Names

Do not use `From` or `Of` as a connector in function or method names. Let the parameter types carry that meaning, or pick a verb that already implies it.

```typescript
// BAD
function accountFromRow(row: AccountRow): Account {}
function getTotalOfTransactions(items: Transaction[]): number {}
function parseDateFromString(value: string): Date {}

// GOOD
function toAccount(row: AccountRow): Account {}
function sumTransactions(items: Transaction[]): number {}
function parseDate(value: string): Date {}
```

## Keep Names Short

- Aim for 1–3 words. Four only when genuinely needed; more than four is always too long.
- Rely on the surrounding module, class, and types for context instead of repeating it in the name.

```typescript
// BAD
const filteredActiveCreditCardAccountsForCurrentUser = ...;
function calculateMonthlyNetWorthChangeForAllAccounts() {}

// GOOD (inside an accounts module)
const activeCards = ...;
function monthlyChange() {}
```

- Drop words that the file, class, or type already makes clear (`AccountService.getAccount` → `AccountService.get`).
- No type suffixes the type already says (`usersArray`, `configObject`).
- Prefer a precise verb over a verb plus qualifiers (`sum`, `parse`, `toX`).
- Short does not mean cryptic: use whole words, no invented abbreviations, no single letters except loop indexes and very short lambdas.
