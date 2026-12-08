# Verification: status history, part 3

Newest first. Moved from `status.md` to keep each file under 20 KB. These entries are newer than [history-2.md](history-2.md) and older than [history-4.md](history-4.md); new entries go in `status.md`.

## 2026-12-06 · Desktop QA: one workflow, started nightly or by hand; the plan has tests

- **What was wrong:** `.github/workflows/desktop-qa.yml` held a second copy of an older workflow inside it (a job with input fields, the trigger, permissions and a `plan` job twice). The file was invalid, so run 47635065469 started no job.
- **What changed:**
  - The file is one workflow: Plan (`qa/ci/plan.sh`), GitHub's machines, the listed machines, Report.
  - It starts nightly or by hand, and no longer on pull requests. By hand it takes package names, `all`, or `changed`: the packages the chosen branch changed against main, the workspace for a shared file or a QA set-up change, nothing for docs alone.
  - The machines are the ones the repository variable `ISONOMIC_QA_MACHINES` lists; `plan.py` checks each entry (a name, a system, labels). GitHub's Linux or Windows machine stands in for a system with none listed. No machine is named in this repository.
  - Steps kept outside this repository run through `.github/actions/extra-steps`, before and after a run, when `ISONOMIC_QA_EXTRA_REPO` and `ISONOMIC_QA_EXTRA_KEY` are set. They never fail a run. The run artifact (7 days) holds each machine's `status.md`, logs and screenshots.
  - Package names are checked whatever they came from (by-hand input, or a package's own `Cargo.toml`), and machine names and labels too. The workflow hands plan outputs to commands as variables, never pasted into the command.
  - `xtask/src/qa_plan.rs` tests this in `cargo test`: the packages a change touches, `changed` against a stand-in `git`, which of GitHub's machines stand in, refused names and machine entries, and the workflow's shape (each top-level key and job once; nightly and by hand only; no expression inside a command; `ISONOMIC_`-prefixed variables). The shape tests fail on the invalid file.
  - Every variable the QA set-up defines has the `ISONOMIC_` prefix.
- **Checked:** Linux arm64, toolchain 1.98: the workflow linter passes on all three workflow files; fmt, clippy with `-D warnings` and `cargo test --all-features` pass.
- **Not checked:** the new workflow file in a real run, on any system. The Windows result below is from the earlier workflow.
- **Docs:** the two 2026-12-04 entries moved from this file to `history-2.md`, to keep it under 20 KB.
- **Deviation:** a pull request gets no Desktop QA run of its own; a by-hand run on its branch with `changed` does that job. `qa_plan.rs` skips (and says so) on a system other than Linux that has no `python3`. `ONBOARDING_SHOTS` and `SETTINGS_SHOTS`, read by tests already on main, keep their names.

## 2026-12-06 · The window's code and tests on Windows: 210 tests pass there

- **What changed:**
  - `SDK_REF` moves to ff492ce (#75, the Windows named-pipe transport) and `CHAT_REF` to 88b68fb. Isonomic UI follows the SDK's `UI_REF`. `self_check/full.rs` matches Chat's new routes (`Settings`, `Projects`, `Transcript`).
  - `engine-link` reaches the engine through `LinkConfig::engine_connector`: the Unix socket on macOS and Linux, the SDK's named pipe on Windows. `tests/connector.rs` connects through it on each system.
  - xtask's engine gate (`report`, `gate`, `procs`) and the acceptance-check script test are Unix-only; on Windows `report` says so. The bundle steps use no Unix file modes or symlinks on Windows.
  - Tests that assumed Unix: `engine-link/tests/link.rs` roots carry a drive on Windows and a relative root is refused, and the engine that dies on start is a command script there; `tests/agent.rs` compares the moved app's path as the system writes it; `reports/src/panic.rs` cuts a panic's place to its crate when the path has backslashes; each `shell/tests/onboarding_backend.rs` test saves its kit file in its own folder; three xtask tests no longer fail when their scratch folder cannot be removed.
  - `.gitattributes`: shell scripts are checked out with LF, so `qa/ci/run.sh` runs under bash on Windows.
- **Run on Windows:** run 47626953484: all 210 tests passed on Windows in 141 s, with `the_connector_reaches_the_engine_pipe`, `an_engine_that_is_missing_or_dies_on_start_says_why`, `settings_survive_a_reopen_and_stay_per_app` and `the_place_is_cut_to_its_crate_however_the_path_is_written` among them. The same run passed on Linux x86-64 and ARM64 and on two Apple Silicon Macs. No Rust code that Windows builds has changed since.
- **Expected on Windows:** the onboarding and Settings screenshot tests skip (no headless renderer there), so a run reports 0 screenshots saved.
- **Deviations:**
  - The workspace patches the harness to the SDK's revision (d9511fb): Chat still pins 67c2c14, and one git source at two revisions gives two `harness-core` crates whose types do not meet. The patch goes when Chat pins the SDK's harness.
  - `short_path` in the SDK's `reports` crate reads only `/` as a separator, so a Windows backtrace line keeps its full path and loses its line number. This repository fixes the panic's place only; the backtrace needs a change in `isonomic-sdk`.
  - The self-check is wired for a Mac but skips until the Mac has the engine checkout and model files.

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
- **The request for the engine, not yet filed.** It is not in the engine's issues or its `docs/requests.md` (both read on this day). The text is kept here for `isonomic-capsule` (since filed there as #111):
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
- **Seen, not fixed:** with rustfmt 1.100.1, `cargo fmt --all -- --check` reports differences only in `isonomic-ui` (`crates/base/src/layout_direction.rs`), a path dependency maintained in its own repository. This repo's files are clean. `cargo fmt --all` without `--check` would rewrite that sibling, so it was not run.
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
