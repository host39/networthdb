## The product

NetworthDB is the owner's consolidated place for personal financial information. It should let the owner look at bank accounts and statements together instead of tracking them across disconnected places. The immediate goal is to keep that working product intact while moving to the shared host39 foundation.

## Migration outcomes

- Inventory the workflows already implemented in the Node app, including how accounts and statements are brought together and viewed. Use the inventory as the migration baseline rather than inventing a new budget, reporting or bank-integration roadmap from this meeting.
- Start with empty books: nobody has used the app before, so no data of the Node app is taken over and there is no import (owner's decision, 2026-12-22). Calculations and summaries still match the Node app. Treat any intentional behavior change as a product decision, not an accidental consequence of the rewrite.
- Use RS Auth for access to the migrated app and verify that signing in and reaching the owner’s information works end to end. There is no temporary compatibility layer.

### Additional project details

- The current Node/npm implementation is well underway. Check current functionality/issues before migration; no new finance feature list was specified in the meeting.
- Open the missing Rust-port issue first and integrate RS Auth as part of the move. Port directly to Rust without introducing a Node bridge.

## What to validate

A new user can sign up, add accounts and statements, and see the figures the Node app would show for them. The migration is done when those product outcomes hold, not simply when the backend is written in Rust. Additional requirements should come from the existing product and issue backlog.
