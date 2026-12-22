# NetworthDB: Native

The Tauri 2 shell of the Linux app ([`apps/dap`](../../apps/dap/README.md)) and the Android app ([`apps/apk`](../../apps/apk/README.md)): one window with the web app of [`apps/web`](../../apps/web).

| Part | Where |
| --- | --- |
| Requests of the page | `src/api.rs`: the page has no network of its own. Each request is one `api` command, answered by [`packages/device`](../device), which sends it to the server or answers it on the device |
| Saving files | `src/files.rs`: the `save_file` command asks with the system's dialog where to save. Web views ignore downloads |
| Bytes of a command | `src/ipc.rs`: Android delivers them as a list of numbers, so a command that takes only raw bytes fails there |
| Secrets | `src/secrets.rs`: the key of an encrypted account stays in the Secret Service or in Android's Keystore |
| Links | `src/navigation.rs`: the window never leaves the app, web links open in the system's browser |

The page calls both commands in [`apps/web/src/native.ts`](../../apps/web/src/native.ts). They are commands and not a scheme of the app, because the web view of Android drops the body of a request to one.

## What the Page May Do

Each app grants its window only the two commands, opening `https://` links and the parts of Tauri its back button needs (`capabilities/default.json`). The content security policy (`tauri.conf.json`) allows no script from elsewhere and no connection but the one to the shell.

## Cargo Workspace

`Cargo.toml` here is also the workspace of both apps. It is separate from the root workspace because Tauri needs WebKitGTK or the Android NDK. `make native-check` checks it, the root `make check` does not.

On Debian and Ubuntu it needs:

```bash
sudo apt install libwebkit2gtk-4.1-dev librsvg2-dev libxdo-dev libssl-dev file
```

The test of the Secret Service needs an unlocked one, so `make native-check` leaves it out:

```bash
cargo test --manifest-path packages/native/Cargo.toml -p networthdb-native -- --ignored
```
