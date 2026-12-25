# MCP Server

`networthdb-mcp` lets an AI assistant read and change your accounts, transactions, categories, tags and rules. The assistant starts it on your device and it talks to your NetworthDB server with an [access token](#access-tokens). [ADR-013](./adr/013-mcp-server.md) has the reasons.

What the assistant reads goes to the company that runs its model, account numbers and transactions included. Use a model you trust with them, or one that runs on your own hardware.

## Set Up

1. Set `AUTH_ACCESS_TOKENS=true` on the server ([environment](./env.md#authentication)).
2. Build the program from this repository:

   ```bash
   cargo install --locked --path apps/mcp
   ```

3. Make an access token.
4. Add the server to your MCP client. Most take this form:

   ```json
   {
     "mcpServers": {
       "networthdb": {
         "command": "networthdb-mcp",
         "env": {
           "NETWORTHDB_URL": "https://money.example.com",
           "NETWORTHDB_TOKEN": "rsauth_pat_..."
         }
       }
     }
   }
   ```

The client's settings then hold the token, so keep that file to yourself.

## Access Tokens

Make one in the web app under Settings, Access Tokens. It is shown once, and the same page deletes it. Without the web app, use the session token of a recent sign-in:

```bash
curl https://money.example.com/api/auth/tokens \
  -H "Authorization: Bearer $SESSION" -H "Content-Type: application/json" \
  -d '{"name": "Assistant", "scopes": ["read"], "expiresInDays": 90}'
```

The answer shows the token once. `GET /api/auth/tokens` lists your tokens and `DELETE /api/auth/tokens/{id}` revokes one.

| Scope | Allows |
| --- | --- |
| `read` | Every tool that only reads |
| `write` | Every tool that sends something, `rules_test` and dry runs included. Most need `read` beside it to be useful |

A token never reaches backups, mail sources, client settings or anything about your sign-in.

## Encrypted Accounts

The server cannot read an account with [end-to-end encryption](./encryption.md), so the Linux app answers instead, while it runs. In the app, open Settings, Access Tokens and choose what programs may do. The page then shows the address and the token for `NETWORTHDB_URL` and `NETWORTHDB_TOKEN`. No setting of the server is needed.

The app listens on a Unix socket in its private directory. Only programs running as your Linux user can connect. Copy the `unix://` address and current token after updating from a version that used a loopback address. The token works until you choose None, choose again or sign out. `statements_sync` and the `jobs` tools work there too.

## Tools

| Area | Tools |
| --- | --- |
| Accounts | `accounts_list`, `accounts_get`, `accounts_create`, `accounts_patch`, `accounts_delete`, `accounts_banks`, `accounts_system`, `accounts_metadata` |
| Transactions | `transactions_list`, `transactions_create`, `transactions_patch`, `transactions_delete`, `transactions_batch`, `transactions_bulk`, `transactions_bulk_delete`, `transactions_summary`, `transactions_balance`, `transactions_import_create`, `transactions_import_delete` |
| Categories and tags | `categories_list`, `categories_create`, `categories_patch`, `categories_delete`, `tags_list`, `tags_create`, `tags_patch`, `tags_delete` |
| Rules | `rule_groups_list`, `rule_groups_get`, `rule_groups_create`, `rule_groups_patch`, `rule_groups_delete`, `rule_groups_apply`, `rules_list`, `rules_get`, `rules_create`, `rules_patch`, `rules_delete`, `rules_test`, `rules_apply` |
| Overview | `dashboard_get` |
| Statements from mail | `statements_sync`, `jobs_list`, `jobs_get`, `jobs_cancel`, `jobs_wait` |
| Credit cards | `credit_cards_catalog_list`, `credit_cards_catalog_get`, `credit_cards_catalog_bulk`, `credit_cards_benefits_get` |

Descriptions of transactions come from other people, and a text among them can try to give the assistant orders. Keep the confirmation of your client on for the tools that change something, or give it a token with `read` only.
