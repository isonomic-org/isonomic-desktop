# Verification: status

Newest first. Earlier entries: [history-2.md](history-2.md), then [history.md](history.md).

## 2026-12-06 · Review follow-up: the staged bundle's path is made absolute, an empty or unrunnable database program is refused, and the request for the engine is written out

- **Fixed in `xtask/src/e2e.rs`, from the review of the entry below:**
  - A relative `ISONOMIC_E2E_BUNDLE` is made absolute from the directory the task was started in. Before, the check read it from there, but the test, which cargo runs from `crates/engine-link`, read it from another place and could fail on a database the check had just found.
  - A database program must be a file, hold something and be executable. Before, an empty or non-executable file passed the check and failed later in the test. The message says which of missing, empty or not executable each one is.
  - The tree's name and its programs are read from the engine's `sidecars.json` (the one service that declares `keepInBin`), so this file names no product. A manifest with no such service, or two, stops the task before the build.
  - Six unit tests, three of them new: the variable unset, empty, relative and absolute; the manifest read; an empty file, a directory and a non-executable file. The staged programs in the older tests now hold bytes and are executable.
- **Docs:** the entries of this pull request no longer name the database, the cache or a model. Entries already on main are as they were.
- **Siblings:** this repo at 4c68fae plus this change, with `isonomic-sdk` acacbbb, `isonomic-ui` 6e0c4a5 and `isonomic-chat` 8893743 at their pins, untouched. Cloned for this run: the engine at main, now 3d4d6ae (its `SDK_REF` and `UI_REF` still match ours); `isonomic-id` d39a507; `isonomic-inference` 6f71866.
- **Machine:** Linux arm64, 8 cores, no display, an ordinary user, toolchain stable 1.100.1. Each check ran under `timeout 1800`.
- **Plain `env -u DISPLAY -u WAYLAND_DISPLAY cargo xtask e2e`:** stops at once, as before, naming the two programs as "(missing)".
- **A badly staged bundle** (the server a zero-byte file, the setup program mode 644): stops at once with "(empty)" and "(not executable)". Before this change it passed the check.
- **With the database staged, by a relative path: PASS.** The archive was downloaded anew, sha256 `569984d4…20e5dd` equal to the release's `.sha256`. The command, from this repo's root:
  - `timeout 1800 env -u DISPLAY -u WAYLAND_DISPLAY ISONOMIC_E2E_BUNDLE=../../../../../tmp/e2e-bundle-0acbdd cargo xtask e2e`
  - `the_window_drives_the_real_engine` passed in 1.04 s. No engine or database process was left running.
- **The Linux suite:** `timeout 1800 env -u DISPLAY -u WAYLAND_DISPLAY cargo test --all-features`: 210 pass, none fail (207 before, and the three new ones). `cargo clippy --all-targets --all-features -- -D warnings` is clean. `cargo +1.98 fmt --all -- --check` (CI's toolchain) is clean; fmt was run with `--check` only, so the siblings stay unedited.
- **The request for the engine, not yet filed.** It is not in the engine's issues or its `docs/requests.md` (both read on this day). This run was not allowed to post issues or to edit a sibling, so the text is here for the orchestrator to file in `isonomic-capsule`:
  - **Title:** Declare the database for `aarch64-unknown-linux-gnu` in `sidecars.json`.
  - **Why:** on Linux arm64 `cargo xtask fetch-sidecars` reports the database "skipped (no such target declared)". The engine then finds no database server and exits with "fatal: io error: No such file or directory", so the window's `cargo xtask e2e` cannot run there without staging by hand.
  - **What:** add an `aarch64-unknown-linux-gnu` target to the database's entry, a copy of its `x86_64-unknown-linux-gnu` target with `x86_64` replaced by `aarch64` in `url` and `pathInArchive`, and sha256 `569984d426365c6ca3c197d2b3a999b73161ff1f3abc963824a8c3624620e5dd` (equal to that release's published `.sha256`).
  - **Check:** on Linux arm64, plain `cargo xtask e2e` in this repo passes with `ISONOMIC_E2E_BUNDLE` unset. With the tree staged that way it has passed in every run recorded here, with engine 2b992bc and 3d4d6ae.
- **Not checked here:** nothing on macOS; x86_64 Linux was not run.

## 2026-12-06 · Fourth run, in a new workspace with the engine, `isonomic-id` and the database all fetched anew: `cargo xtask e2e` passes headless; nothing to fix

- **Siblings:** this repo at 7735f46 (branch `qa/e2e-window-real-engine`), with `isonomic-sdk` acacbbb, `isonomic-ui` 6e0c4a5 and `isonomic-chat` 8893743 next to it at their pins, untouched. Cloned for this run: the engine `isonomic-capsule` at main, 2b992bc; `isonomic-id` at the engine's `ID_REF` d39a507; `isonomic-inference` at its `INFERENCE_REF` 6f71866.
- **Machine:** Linux arm64, 8 cores, no display, an ordinary user, toolchain stable 1.100.1. Each check ran in the foreground under `timeout 1800`.
- **Plain `env -u DISPLAY -u WAYLAND_DISPLAY cargo xtask e2e`:** the engine built with `isonomic-id` in place (1 min 27 s in all). `fetch-sidecars` reported the database "skipped (no such target declared)", and the task stopped at once naming its two missing programs.
- **The database, staged anew:** the arm64 archive was downloaded and its sha256 `569984d4…20e5dd` equals the release's `.sha256`; the release's x86_64 `.sha256` still equals the engine's pin. It went into `/tmp/e2e-bundle-7890`, a copy of the fetched `sidecars`, laid out as in the 2026-12-04 entry. The database server reports version 18.4.
- **With the database staged: PASS.** The command was:
  - `timeout 1800 env -u DISPLAY -u WAYLAND_DISPLAY ISONOMIC_E2E_BUNDLE=/tmp/e2e-bundle-7890 cargo xtask e2e`
  - `the_window_drives_the_real_engine` passed in 0.78 s. `models.recommended` named a model for profile high. No engine or database process was left running.
- **The Linux suite:** `timeout 1800 env -u DISPLAY -u WAYLAND_DISPLAY cargo test --all-features`: 207 pass, none fail. `cargo clippy --all-targets --all-features -- -D warnings` is clean. `cargo +1.98 fmt --all -- --check` (CI's toolchain) is clean; under 1.100.1 the only differences are in `isonomic-ui`, as in the entry below, so fmt was run with `--check` only.
- **Nothing failed, so no code changed.** The request for the engine (an `aarch64-unknown-linux-gnu` database in its `sidecars.json`) is written out in the 2026-12-06 entry "Review follow-up" above.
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
- **Nothing failed, so no code changed.** The request for the engine (an `aarch64-unknown-linux-gnu` database in its `sidecars.json`) is written out in the 2026-12-06 entry "Review follow-up" above.
- **Seen, not fixed:** with rustfmt 1.100.1, `cargo fmt --all -- --check` reports differences only in `isonomic-ui` (`crates/base/src/layout_direction.rs`), a path dependency that belongs to another session. This repo's files are clean. `cargo fmt --all` without `--check` would rewrite that sibling, so it was not run.
- **Not checked here:** nothing on macOS; x86_64 Linux was not run.

## 2026-12-05 · Repeat, from a second fresh set of clones: `cargo xtask e2e` passes headless with `isonomic-id`; nothing to fix

- **Siblings:** this repo at d4d72ba (branch `qa/e2e-window-real-engine`), with `isonomic-sdk` acacbbb, `isonomic-ui` 6e0c4a5 and `isonomic-chat` 8893743 already next to it at their pins. Cloned for this run: the engine `isonomic-capsule` at main, 2b992bc; `isonomic-id` at the engine's `ID_REF` d39a507; `isonomic-inference` at its `INFERENCE_REF` 6f71866.
- **Machine:** Linux arm64, no display, an ordinary user, toolchain stable 1.100.1.
- **Plain `env -u DISPLAY -u WAYLAND_DISPLAY cargo xtask e2e`:** the engine built with `isonomic-id` in place. `fetch-sidecars` reported the database "skipped (no such target declared)", and the task stopped at once naming its two missing programs, as in the entry below.
- **With the database staged: PASS, twice.** The command was:
  - `env -u DISPLAY -u WAYLAND_DISPLAY ISONOMIC_E2E_BUNDLE=/tmp/e2e-bundle cargo xtask e2e`
  - `the_window_drives_the_real_engine` passed in 2.17 s and then 0.65 s. `models.recommended` named a model for profile high. No engine or database process was left running.
- **The bundle was reused, not rebuilt:** `/tmp/e2e-bundle` is the directory the entry below staged, still on this machine. Its database server reports version 18.4; the archive's sha256 was not checked again in this run.
- **Nothing failed, so no code changed.** The request for the engine (an `aarch64-unknown-linux-gnu` database in its `sidecars.json`) is written out in the 2026-12-06 entry "Review follow-up" above.
- **Not checked here:** nothing on macOS; x86_64 Linux was not run.

## 2026-12-05 · The window against the real engine, from a fresh checkout with `isonomic-id`: `cargo xtask e2e` passes headless on Linux arm64

- **Siblings, each cloned next to this repo:** this repo at bed6fd9 (branch `qa/e2e-window-real-engine`); `isonomic-sdk` at `SDK_REF` acacbbb; `isonomic-ui` at its `UI_REF` 6e0c4a5; `isonomic-chat` at `CHAT_REF` 8893743. The engine `isonomic-capsule` at main, 2b992bc, whose `SDK_REF` and `UI_REF` match ours. `isonomic-id` at the engine's `ID_REF` d39a507, and `isonomic-inference` at its `INFERENCE_REF` 6f71866.
- **Machine:** Linux arm64, 61 GiB, no display (`DISPLAY` and `WAYLAND_DISPLAY` unset), an ordinary user. Toolchain stable 1.100.1.
- **First run, plain `cargo xtask e2e`: stops as intended.** The engine built with `isonomic-id` in place, and `fetch-sidecars` fetched nothing for `aarch64-unknown-linux-gnu`. The task stopped at once, naming the database's two missing programs and how to supply them (the check from the entry below). Before that check, this was a 90 s timeout.
- **The database, staged by hand as in the entry below:** the arm64 archive of version 18.4.0, from the release the engine pins for x86_64. Its sha256 `569984d4…20e5dd` equals the release's `.sha256`. The release's x86_64 `.sha256` equals the engine's pin. It went into a copy of the fetched `sidecars` as `<database>-aarch64-unknown-linux-gnu/{bin,lib,share}`, with only the engine's two programs in `bin`.
- **Second run: PASS.** The command was (the bundle is the staged copy):
  - `env -u DISPLAY -u WAYLAND_DISPLAY ISONOMIC_E2E_BUNDLE=/tmp/e2e-bundle cargo xtask e2e`
  - `the_window_drives_the_real_engine` passed in 1.28 s. `models.recommended` named a model for profile high.
  - Three earlier runs from another copy of the same bundle, each with a fresh scratch Capsule, passed in 0.69 s, 0.90 s and 1.94 s. No engine or database process was left running after them.
- **Nothing to fix:** the only failure is the engine's missing arm64 database. The task already reports it. The request for the engine (an `aarch64-unknown-linux-gnu` database in its `sidecars.json`) is written out in the 2026-12-06 entry "Review follow-up" above.
- **Seen, not fixed:** cargo 1.100 warns "unused field `license` in `workspace.package`" in this repo and the engine. The rules keep that field, and CI's 1.98 does not warn.
- **Moved:** the 2026-11-16 entries from "The icon check runs after first run" down are now in `history.md`, to keep this file under 20 KB.
- **Not checked here:** nothing on macOS; x86_64 Linux, where `fetch-sidecars` supplies the database, was not run.

## 2026-12-04 · The window against the real engine on Linux arm64: `cargo xtask e2e` passes, given the database by hand

- **Siblings, at the pins:** this repo at d37965a; `isonomic-sdk` at `SDK_REF` acacbbb; `isonomic-ui` at its `UI_REF` 6e0c4a5; `isonomic-chat` at `CHAT_REF` 8893743. The engine `isonomic-capsule` is at main, 2b992bc. Its `SDK_REF` and `UI_REF` match ours. `isonomic-id` is at the engine's `ID_REF` d39a507, and `isonomic-inference` at its `INFERENCE_REF` 6f71866. Each was cloned next to this repo.
- **First run, plain `cargo xtask e2e`: FAIL.** The engine built and `fetch-sidecars` ran. The test then timed out after 90 s, "waiting for the engine to answer".
  - **Why:** the engine's `sidecars.json` declares the database only for the two Macs and `x86_64-unknown-linux-gnu`. On `aarch64-unknown-linux-gnu` nothing is fetched. The engine opens its socket, finds no database server in its `aarch64-unknown-linux-gnu` tree, and exits with "fatal: io error: No such file or directory".
  - The cache has no Linux build either, as on x86_64 (history, 2026-11-15). That is not fatal.
- **Fixed here, in `xtask/src/e2e.rs`:**
  - The task now checks for this machine's database (its two programs) before the test. If either is missing, it stops at once and names the machine, the missing paths and how to supply them. Before, the test waited 90 s and then blamed the connection.
  - An `ISONOMIC_E2E_BUNDLE` that is already set is used as the services directory, and nothing is fetched. A machine the engine declares no database for can then still run the test.
  - Three unit tests cover the target names, a bundle holding only another machine's database, and a bundle missing the second program.
- **The database, staged by hand:** the engine's own Linux source (the same project and release, 18.4.0, that its `x86_64-unknown-linux-gnu` entry pins), in its arm64 archive.
  - sha256 `569984d426365c6ca3c197d2b3a999b73161ff1f3abc963824a8c3624620e5dd`, equal to the release's published `.sha256`. The x86_64 `.sha256` from the same release equals the engine's pin.
  - Laid out as the engine lays it out: `<database>-aarch64-unknown-linux-gnu/{bin,lib,share}`, with only the engine's two programs kept in `bin`. It went into a copy of the fetched `sidecars` directory, outside the engine's checkout.
- **Second run: PASS**, headless (no display), as an ordinary user. The command was:
  - `ISONOMIC_E2E_BUNDLE=/tmp/e2e-bundle cargo xtask e2e`
  - `the_window_drives_the_real_engine` passed in 4.3 s: the link started the engine, `welcome` named it, the database came up healthy, the profile answered, and `models.recommended` named a model (profile high, 123.5 GiB). The app grant was refused models, and Quit stopped the engine.
- **For the engine:** declare an `aarch64-unknown-linux-gnu` database in `sidecars.json`, from the same release with the sha256 above. Plain `cargo xtask e2e` then passes on Linux arm64 with no staging. The request for the engine (an `aarch64-unknown-linux-gnu` database in its `sidecars.json`) is written out in the 2026-12-06 entry "Review follow-up" above.
- **Not checked here:** nothing on macOS. The checks CI runs passed; the toolchain was 1.98, as in CI.

## 2026-12-04 · A clean-checkout check of main (ca806c0) on Linux arm64: all pass, nothing to fix

- **Build:** `cargo build --release --workspace --all-features --locked` passes, with no warnings. The siblings are at `SDK_REF`, `CHAT_REF` and the SDK's `UI_REF`.
- **Tests:** `cargo test --all-features --locked`: 204 pass, none fail. Three passed without running their real checks: `real_engine` needs `ISONOMIC_E2E_ENGINE`; the onboarding and settings screenshots need a folder named.
- **Onboarding logic:** the headless tests cover account creation (`accepting_keeps_the_terms_and_face_id_makes_the_id`, the refusal test), the recovery kit (`a_kit_that_does_not_come_holds_the_step_until_it_does`), choosing a model (`the_catalogue_says_which_models_fit_and_why`, `a_mac_short_of_memory_fetches_no_model`) and setting up the workspace (`finishing_keeps_the_choices_and_fetches_the_models_switched_on`). All pass.
- **The local model, headless:** the engine's pinned inference commit (`INFERENCE_REF` 6f71866), `cargo xtask smoke`. The model server was the engine's pinned build (b12387, its Linux arm64 build). The model was the small one the engine recommends, `qwen3.5-2b-q4-k-m`, matching the manifest's sha256. The run had a network namespace with loopback only (`unshare -rn`).
  - The model loaded in 7.1 s and the server enforced its secret (401 without it).
  - A streamed answer came back, ending in `stop`, first token at 3.0 s.
  - An embedding came back too (1 × 2048). PASS with no network.
- **Not checked here:** the window against the real engine (`cargo xtask e2e`): the engine needs `isonomic-id`, which this run had no checkout of. Nothing on macOS.
- **Found:** `cargo fmt --all` also formats path dependencies, so it reaches the sibling checkouts. Under rustfmt 1.11 (stable, 2026-11-25) it would rewrite `isonomic-ui`'s `crates/base/src/layout_direction.rs`. CI's toolchain (1.98) leaves it alone, and `cargo +1.98 fmt --all --check` passes. Run fmt with the CI toolchain, or `--check` first, so the siblings stay unedited.
