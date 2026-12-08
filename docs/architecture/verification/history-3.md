# Verification: status history, part 3

Newest first. Moved from `status.md` to keep each file under 20 KB. These entries are newer than [history-2.md](history-2.md); new entries go in `status.md`.

## 2026-12-06 · Fourth run, in a new workspace with the engine, `isonomic-id` and the database all fetched anew: `cargo xtask e2e` passes headless; nothing to fix

- **Siblings:** this repo at 7735f46 (branch `qa/e2e-window-real-engine`), with `isonomic-sdk` acacbbb, `isonomic-ui` 6e0c4a5 and `isonomic-chat` 8893743 next to it at their pins, untouched. Cloned for this run: the engine `isonomic-capsule` at main, 2b992bc; `isonomic-id` at the engine's `ID_REF` d39a507; `isonomic-inference` at its `INFERENCE_REF` 6f71866.
- **Machine:** Linux arm64, 8 cores, no display, an ordinary user, toolchain stable 1.100.1. Each check ran in the foreground under `timeout 1800`.
- **Plain `env -u DISPLAY -u WAYLAND_DISPLAY cargo xtask e2e`:** the engine built with `isonomic-id` in place (1 min 27 s in all). `fetch-sidecars` reported the database "skipped (no such target declared)", and the task stopped at once naming its two missing programs.
- **The database, staged anew:** the arm64 archive was downloaded and its sha256 `569984d4…20e5dd` equals the release's `.sha256`; the release's x86_64 `.sha256` still equals the engine's pin. It went into `/tmp/e2e-bundle-7890`, a copy of the fetched `sidecars`, laid out as in the 2026-12-04 entry. The database server reports version 18.4.
- **With the database staged: PASS.** The command was:
  - `timeout 1800 env -u DISPLAY -u WAYLAND_DISPLAY ISONOMIC_E2E_BUNDLE=/tmp/e2e-bundle-7890 cargo xtask e2e`
  - `the_window_drives_the_real_engine` passed in 0.78 s. `models.recommended` named a model for profile high. No engine or database process was left running.
- **The Linux suite:** `timeout 1800 env -u DISPLAY -u WAYLAND_DISPLAY cargo test --all-features`: 207 pass, none fail. `cargo clippy --all-targets --all-features -- -D warnings` is clean. `cargo +1.98 fmt --all -- --check` (CI's toolchain) is clean; under 1.100.1 the only differences are in `isonomic-ui`, as in the entry below, so fmt was run with `--check` only.
- **Nothing failed, so no code changed.** The request for the engine (an `aarch64-unknown-linux-gnu` database in its `sidecars.json`) is written out in the 2026-12-06 entry "Review follow-up" in [status.md](status.md).
- **Docs:** the 2026-11-16 entries moved from this file to `history-2.md`, to keep it under 20 KB.
- **Not checked here:** nothing on macOS; x86_64 Linux was not run.

## 2026-12-06 · Third run, engine and `isonomic-id` cloned fresh, database staged from a fresh download: `cargo xtask e2e` passes headless; nothing to fix

- **Siblings:** this repo at e8e3825 (branch `qa/e2e-window-real-engine`), with `isonomic-sdk` acacbbb, `isonomic-ui` 6e0c4a5 and `isonomic-chat` 8893743 next to it at their pins. Cloned for this run: the engine `isonomic-capsule` at main, 2b992bc; `isonomic-id` at the engine's `ID_REF` d39a507; `isonomic-inference` at its `INFERENCE_REF` 6f71866.
- **Machine:** Linux arm64, no display, an ordinary user, toolchain stable 1.100.1.
- **Plain `env -u DISPLAY -u WAYLAND_DISPLAY cargo xtask e2e`:** the engine built with `isonomic-id` in place. `fetch-sidecars` reported the database "skipped (no such target declared)", and the task stopped at once naming its two missing programs.
- **The database, staged anew** (the earlier `/tmp/e2e-bundle` was gone): the arm64 archive was downloaded again and its sha256 `569984d4…20e5dd` checked against the release's `.sha256`. It went into `/tmp/e2e-bundle-23028`, a copy of the fetched `sidecars`, laid out as in the 2026-12-04 entry. The database server reports version 18.4.
- **With the database staged: PASS, one run.** The command was:
  - `env -u DISPLAY -u WAYLAND_DISPLAY ISONOMIC_E2E_BUNDLE=/tmp/e2e-bundle-23028 cargo xtask e2e`
  - `the_window_drives_the_real_engine` passed in 0.95 s. `models.recommended` named a model for profile high. No engine or database process was left running.
- **Nothing failed, so no code changed.** The request for the engine (an `aarch64-unknown-linux-gnu` database in its `sidecars.json`) is written out in the 2026-12-06 entry "Review follow-up" in [status.md](status.md).
- **Seen, not fixed:** with rustfmt 1.100.1, `cargo fmt --all -- --check` reports differences only in `isonomic-ui` (`crates/base/src/layout_direction.rs`), a path dependency that belongs to another session. This repo's files are clean. `cargo fmt --all` without `--check` would rewrite that sibling, so it was not run.
- **Not checked here:** nothing on macOS; x86_64 Linux was not run.
