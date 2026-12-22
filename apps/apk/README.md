# NetworthDB for Android

The Android app: the shared shell ([`packages/native`](../../packages/native/README.md)) in one activity, for arm64 phones with Android 7 or newer.

| Command | What it does |
| --- | --- |
| `make apk` | Builds `gen/android/app/build/outputs/apk/universal/release/app-universal-release.apk`. Needs Java 21, the Android SDK and the NDK (`ANDROID_HOME`, `NDK_HOME`) and `rustup target add aarch64-linux-android` |
| `pnpm --filter @networthdb/apk tauri:dev` | Runs the app on a connected device against the web dev server |

The [Apps workflow](../../.github/workflows/native.yml) builds the same APK and attaches it to each release. Every build is signed with the debug key of the machine that made it, so an APK from another machine does not install over it. Uninstall the app first.

## Android Project

`gen/android` is what `tauri android init` writes, with these changes. Make them again after writing it anew:

1. `app/build.gradle.kts` signs release builds with the debug key.
2. `MainActivity.kt` keeps the page clear of the system bars and the keyboard.
3. `AndroidManifest.xml` turns off backups and transfers to a new phone, since the app's folder holds the session.
