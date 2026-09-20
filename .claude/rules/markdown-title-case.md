---
paths:
  - "**/*.md"
---
# Markdown Title Case

Use **title case** for all Markdown headings (`#` through `######`). Does not apply to browser tab titles — see the `document-titles` rule.

## Rules

- Capitalize major words (nouns, verbs, adjectives, adverbs).
- Lowercase short articles, conjunctions, and prepositions (`a`, `an`, `the`, `and`, `but`, `or`, `for`, `in`, `of`, `on`, `to`, `with`, `vs`) unless they are the first or last word.
- Capitalize both parts of hyphenated compounds (`End-to-End`, `Non-Goals`).
- Keep acronyms and package names as written (`ADR`, `HTTP`, `@ndb/core`, `TypeScript`, `Bun`).

- **Counterexamples:** the BAD headings in the Examples section below are intentional — do not “fix” them when applying this rule.

## Examples

```markdown
<!-- ❌ BAD -->
## Parallel statement sync
### Auth vs vault
## Further reading

<!-- ✅ GOOD -->
## Parallel Statement Sync
### Auth vs Vault
## Further Reading
```
