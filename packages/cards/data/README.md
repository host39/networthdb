# Credit Card Benefit Catalogs

What each credit card offers, taken from its issuer. The API serves these files ([ADR-010](../../../docs/adr/010-card-benefit-catalogs.md)); reading statements does not use them.

## Layout

| Path | What it is |
| --- | --- |
| `<bank>/<variant>/catalog.json` | The benefits. Bank and variant are those of the statement reader (`packages/statements/src/banks`) |
| `<bank>/<variant>/research.md` | The sources and notes the catalog was taken from |
| `template.json` | The start of a new catalog |

A new catalog also needs its line in `packages/cards/src/lib.rs`.

## Rules

- The issuer's most important terms and conditions (MITC) win over marketing pages. When two sources disagree, use the confidence `conflict` and describe it in `conflicts`.
- `display_name` is a short title that people picked. It becomes the label of new accounts. Do not change it while refreshing facts.
- Write complete sentences without asides in brackets.
- Set `updated_at` on every change, and `researched_at` when the sources were read again.

### Status

| Status | When |
| --- | --- |
| `yes` | The card has the benefit |
| `conditional` | It has it under conditions, such as a yearly spend |
| `depends` | It differs between the cards that the catalog stands for |
| `unknown` | The sources could not be read, or they disagree on whether it exists |
| `NA` | The sources were read and the card does not have it. The summary is `NA` too, and `notes` names what was read |

### Kinds

| `default_kind` | Which cards |
| --- | --- |
| `named` | One card |
| `sole_product` | The only card of the bank |
| `parser_fallback` | Every card of the bank without a catalog of its own. Do not copy benefits of one card to it, and do not promise lounge access |

The overview of the lounge group holds conditions that apply to every kind of lounge. Priority Pass is a way into lounges, not a kind of its own.

## Refreshing a Catalog

1. Read the sources in `research.md` again and write down what changed, with links and dates.
2. Change `catalog.json`.
3. Run `cargo test -p networthdb-cards`.

A new benefit goes into `SLOTS` in `packages/core/src/domains/cards/entities.rs` and into every catalog.
