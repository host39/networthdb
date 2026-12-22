---
name: update-credit-card-benefits
description: Refresh or add the credit card benefit catalogs in packages/cards/data from issuer sources. Use when updating research.md or catalog.json, or when adding a statement reader for a new card.
argument-hint: "<bank/variant> | --all"
---

# Update Credit Card Benefits

Follow the rules in [packages/cards/data/README.md](../../../packages/cards/data/README.md).

1. Read `research.md` and `catalog.json` of the card. Without an argument, ask which card to refresh.
2. Read the issuer's terms (MITC) and product page, starting with the links in `research.md`.
3. Update `research.md` first, with every link and the date you read it, then `catalog.json`.
4. Run `cargo test -p networthdb-cards` and fix what it reports.
5. Report the sources you read, the benefits that changed, and what stays `unknown`, `depends` or in conflict.

Never invent a fact, and never copy one from another card. With `--all`, open one reviewable pull request per bank.
