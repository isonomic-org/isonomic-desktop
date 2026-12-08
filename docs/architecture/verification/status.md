# Verification: status

Newest first. Earlier entries: [history-3.md](history-3.md), then [history-2.md](history-2.md), then [history.md](history.md).

## 2026-12-08 · Review of the feature tests: four checks that could pass on a broken feature are tightened, and no engine call can hang a test

- **Tightened:**
  - "downloading a model not in the catalogue is refused" now needs the download to end in an error or a failed outcome with no step installed. Before, any progress step passed it.
  - "Stop ends a Chat turn at its first text" now needs Stop to have been sent and the turn to end `cancelled`. A turn that finishes before Stop reaches the engine is a SKIP and is not continued.
  - "the kit document holds the ID and not the words" now fails if any three recovery words appear in a row in the document, however they are separated or numbered. Before, it failed only when all 24 were there.
  - Switching a test to another Capsule fails at once if the old engine did not stop, so a restart check cannot pass against an engine that never went away.
- **Bounded:** each engine call in `apps`, `models` and `connectors` that had no limit now goes through `Rig::call`, which gives up after 30 s. A hung engine now fails its test instead of hanging it, and the rig stops the engine when it is dropped.
- **Smaller fixes:** the cancelled-download check takes the first chosen entry that fits; `core` restores the engine path after its engine that cannot start; `ISONOMIC_E2E_SHOW_PARTS` is documented.
- **Docs:** in [feature-coverage.md](feature-coverage.md), features 19, 21 and 25 are marked KNOWN with their issues, feature 16 credits the window's self-check, and a sentence about a download larger than the free disk is removed (no test checks that). Missing blank lines before headings are restored here and in `history-3.md`.
- **Checked:** `cargo +1.98 fmt --all -- --check`, clippy with `-D warnings`, and `cargo test --all-features` pass on Linux arm64.
- **Not checked:** the suite was not run again against the engine, which is not checked out on this machine. The counts in the 2026-12-07 entry come from the checks before this tightening.

## 2026-12-07 · Feature tests against the real engine, committed: 339 of 351 checks pass, 12 known, none fail; two issues filed

- **What changed:**
  - `crates/shell/tests/features/`: the window's features end to end against the real engine, through the window's own crates and the SDK. One test per area (`core`, `identity`, `apps` with the SDK's conformance checks, `models`, `connectors`), each on its own scratch Capsule with its own engine, one at a time. Every check prints a PASS, FAIL, KNOWN (with its open issue) or SKIP line. Skipped unless `ISONOMIC_E2E_ENGINE` and `ISONOMIC_E2E_BUNDLE` are set.
  - `cargo xtask features`: as `cargo xtask e2e`, with the engine built for release, then the feature tests. `ISONOMIC_E2E_MODELS`, `ISONOMIC_E2E_NETWORK`, `ISONOMIC_E2E_TOKEN_<KEY>`, `ISONOMIC_E2E_LOGS` and `ISONOMIC_E2E_STRICT` choose what more runs.
  - [feature-coverage.md](feature-coverage.md) is rewritten as the feature list (42 features, from the code and the specs) and what covers each: 32 end to end here (76 %), 5 more by view tests, 5 not covered (each says why).
  - `shell` gains `engine-link` and the SDK's `isonomic-conformance` as dev-dependencies.
- **Run:** Linux arm64, 8 cores, 31 GB, no screen; toolchain stable 1.100.1. This repo with `isonomic-sdk` ff492ce, `isonomic-ui` and `isonomic-chat` at their pins. The engine at main (773817d) with its own pins, built for release; its services for Linux arm64 staged by hand from each project's arm64 release (isonomic-capsule#111).
- **Results:** core 18 of 19 (1 known); onboarding, the ID and the recovery kit 18 of 18; the app host 17 of 17; conformance 34 of 40 (6 known); connectors 100 of 101 (1 known), row 1 with a real read-only token; models 152 of 156 (4 known), all 24 catalogue entries that fit this machine. The window binary on a virtual display: its prompt self-check (first run with the model download, a Chat turn, Stop and Continue, the keys) and its link check pass. Nothing was left running after any run.
- **Filed:** isonomic-capsule#116 (entry 21: a stopped turn cannot be continued, "The model stream ended early"), isonomic-capsule#120 (a reasoning model stopped mid-reasoning and continued puts its reasoning and the closing tag into the reply). Known and still open: isonomic-capsule#88, #112, #114; isonomic-inference#56; isonomic-desktop#99.
- **Checked:** `cargo +1.98 fmt --all -- --check` and clippy with `-D warnings` pass; `cargo test --all-features`: 282 pass, 1 ignored. Each run under `timeout 1800`.
- **Not checked:** `cargo xtask features` itself end to end: it builds the engine from `../isonomic-capsule` against this repo's SDK sibling, and the engine pins a different SDK (acacbbb, this repo ff492ce); the engine was built beside its own pins and the suite run with the two variables set. macOS, Windows and Linux x86-64; the 12 catalogue entries that need 32 GB; browser sign-in to the end; token rows 6, 7 and 13 with real tokens.
- **Deviations:** the tests mirror Chat's manifest (sessions, any local model, its own schema) instead of depending on Chat's crate. The first `identity.get` from onboarding answers `created: false` on a new Capsule (the engine has already made the ID); onboarding does not read the flag, so the test checks only that an ID is there. Catalogue entries and connector rows are named by number in this repository.
- **Docs:** the two oldest 2026-12-06 entries moved from this file to `history-3.md`, to keep it under 20 KB.

## 2026-12-07 · Feature coverage against the real engine: 249 of 260 checks pass; three issues filed

- **What ran:** every window feature that reaches the engine, through the window's own crates (`engine-link`, the workspace, onboarding's backend, the connector table) and the SDK, against the engine at main (773817d) with its services staged for Linux arm64. That covers the whole model catalogue, every connector row and the window binary's self-check. The detail, with how each check was made, is in [feature-coverage.md](feature-coverage.md).
- **Results:** core 27 of 28; SDK conformance at the window's pin 34 of 40; connector table 65 of 66; model catalogue 112 of 114; the window binary 11 of 12. In all, 249 of 260 (95.8 %). 13 of 18 features ran end to end (72 %): 24 of 36 catalogue entries (the rest need 32 GB) and 34 of 36 connector rows.
- **The window binary:** its prompt self-check passes on a virtual display with the real engine and a model first run downloaded, and so does its link check on the same Capsule. The check build cannot pass on a system that cannot render the window to an image: isonomic-desktop#100.
- **Filed:** isonomic-capsule#114 (a preset's title model outside the manifest answered `unknown_model`), isonomic-inference#56 (catalogue entry 27 never loads: its chat template), isonomic-desktop#100. Seen again: isonomic-capsule#88 (permissions calls), #111 (Linux arm64 services), #112 (`system.retry`), isonomic-desktop#99 (row 16's endpoint).
- **Checked:** Linux arm64, toolchain stable 1.100.1. `cargo fmt --all -- --check`, clippy with `-D warnings` and `cargo test --all-features` (232 pass, 1 ignored) pass. No code changed.
- **Not checked:** macOS, Windows and Linux x86-64; browser sign-in to the end; token rows with real tokens other than row 1.
- **Docs:** the two 2026-12-05 entries moved from this file to `history-2.md`, to keep it under 20 KB.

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
- **The request for the engine, not yet filed.** It is not in the engine's issues or its `docs/requests.md` (both read on this day). This run was not allowed to post issues or to edit a sibling, so the text is here for the orchestrator to file in `isonomic-capsule`:
  - **Title:** Declare the database for `aarch64-unknown-linux-gnu` in `sidecars.json`.
  - **Why:** on Linux arm64 `cargo xtask fetch-sidecars` reports the database "skipped (no such target declared)". The engine then finds no database server and exits with "fatal: io error: No such file or directory", so the window's `cargo xtask e2e` cannot run there without staging by hand.
  - **What:** add an `aarch64-unknown-linux-gnu` target to the database's entry, a copy of its `x86_64-unknown-linux-gnu` target with `x86_64` replaced by `aarch64` in `url` and `pathInArchive`, and sha256 `569984d426365c6ca3c197d2b3a999b73161ff1f3abc963824a8c3624620e5dd` (equal to that release's published `.sha256`).
  - **Check:** on Linux arm64, plain `cargo xtask e2e` in this repo passes with `ISONOMIC_E2E_BUNDLE` unset. With the tree staged that way it has passed in every run recorded here, with engine 2b992bc and 3d4d6ae.
- **Not checked here:** nothing on macOS; x86_64 Linux was not run.
