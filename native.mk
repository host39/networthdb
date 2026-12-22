# The Tauri apps (`apps/dap`, `apps/apk`) and `packages/native` are their own
# Cargo workspace (`packages/native/README.md`): the root targets never build them, since they need
# WebKitGTK or the Android NDK.

.PHONY: desktop apk native-check dev-desktop desktop-window

NATIVE := packages/native

desktop:
	pnpm --filter @networthdb/dap tauri:build

# The OpenSSL in SQLCipher needs this tool of the NDK, and Tauri names only the others.
apk: export RANLIB_aarch64_linux_android ?= $(firstword $(wildcard $(NDK_HOME)/toolchains/llvm/prebuilt/*/bin/llvm-ranlib))
apk:
	pnpm --filter @networthdb/apk tauri:build

native-check:
	mkdir -p apps/web/dist
	cargo fmt --manifest-path $(NATIVE)/Cargo.toml --all -- --check
	cargo clippy --manifest-path $(NATIVE)/Cargo.toml --workspace --all-targets -- -D warnings
	cargo test --manifest-path $(NATIVE)/Cargo.toml --workspace

dev-desktop:
	$(MAKE) --no-print-directory -j 2 dev-web desktop-window

desktop-window:
	pnpm --filter @networthdb/dap tauri dev
