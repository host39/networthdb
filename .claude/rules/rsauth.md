---
paths:
  - "packages/middleware/src/auth.rs"
  - "apps/api/src/helpers/bootstrap.rs"
  - "**/*auth*"
  - "**/*session*"
  - "**/*password*"
---

# RSAuth Integration

For account features, follow [the security checklist](../skills/security-check/SKILL.md) and the [RSAuth integration guide](https://github.com/atb00ker/rsauth/blob/main/docs/integration.md).

[ADR-005](../../docs/adr/005-authentication-with-rsauth.md) describes the integration boundary. Mount the provider router and guard in the API. Keep provider types behind the adapter in `packages/middleware`, outside `packages/core`. Reference `auth.users (id)` for account relationships.
