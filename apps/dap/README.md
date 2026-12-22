# NetworthDB for Linux

The desktop app: the shared shell ([`packages/native`](../../packages/native/README.md)) in one window.

| Command | What it does |
| --- | --- |
| `make desktop` | Builds the `.deb` and the AppImage into `packages/native/target/release/bundle` |
| `make dev-desktop` | Runs the app against the web dev server |
| `make native-check` | Formatting, Clippy and tests of the shell and both apps |

The [Apps workflow](../../.github/workflows/native.yml) builds the same packages and attaches them to each release.

## First Start

Enter the address of your server, then sign in. The app keeps the address and the session in `~/.local/share/com.host39.networthdb`, which only you can read. Change Server on the sign-in page goes back to the first step.

A second start brings the open window forward.
