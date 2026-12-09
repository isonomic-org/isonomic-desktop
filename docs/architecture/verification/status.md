# Verification: status

Newest first. Earlier entries: [history-4.md](history-4.md), then [history-3.md](history-3.md), then [history-2.md](history-2.md), then [history.md](history.md).

## 2026-12-09 · Shared Rust checks; pinned actions, no stored credentials

- `ci.yml`'s job `rust` calls the shared Rust checks in isonomic-sdk (`.github/workflows/rust-ci-shared.yml`) at a fixed commit, with each deploy key passed by name; this repository's own copy, `rust-ci.yml`, is gone. The required checks keep their names, `rust / fmt, clippy, test (ubuntu-latest)` and `rust / file sizes and names`, as does `rust / dependency licences`. macOS still runs only on manual and scheduled runs, and `ci.yml` has neither, so pull requests and pushes to main run Linux only, as before.
- Every action in `desktop-qa.yml`, `publish.yml` and `release.yml` is pinned to a full commit hash, with its version in a comment, and every checkout sets `persist-credentials: false`. `every_workflow_pins_its_actions_and_keeps_no_credentials` checks both, and that `ci.yml` calls the shared checks directly.

## 2026-12-08 · Tightened feature tests against the real engine: 213 of 221 checks pass, 8 known, none fail

- **Run on:** Linux arm64, 8 cores, 31 GB, no GPU, no display, an ordinary user; toolchain stable 1.100.1. The engine `isonomic-capsule` 3d4d6ae (this repo's `CAPSULE_REF`), built `--release` beside its own pins (`isonomic-sdk` acacbbb, `isonomic-ui` 6e0c4a5, `isonomic-inference` 6f71866, `isonomic-id` d39a507). This repo with `isonomic-sdk` ff492ce, `isonomic-chat` 88b68fb and `isonomic-ui` cf92803 next to it. `ISONOMIC_E2E_NETWORK=1`; catalogue entries 1, 29 and 31 (the smallest embeddings and chat entries, and the recommended one).
- **Services staged by hand,** in the engine's layout (isonomic-capsule#111): the database from the pinned version's arm64 release archive, sha256 equal to its published checksum; the cache built from the pinned source, its archive's sha256 equal to the pin; the model server the pinned release's Linux arm64 build, sha256 equal to the release's digest.
- **Results:** core 18 of 19 (1 known); onboarding, the ID and the recovery kit 18 of 18; the app host 17 of 17; conformance 34 of 40 (6 known); connectors 100 of 101 (1 known); models 26 of 26. Nothing was left running after the run.
- **Stop and Continue, as tightened:** on entries 29 and 31, Stop was sent at the first text and the turn ended `cancelled`, and Continue finished it `done`. Entry 31 continued in words to "one hundred"; entry 29 wrote the numbers as digits, to 120.
- **Fixed in the test:** the first run failed "Continue finishes the stopped turn" on entry 29: its reply was right but in digits, so it never held "hundred". The check now also takes the count in digits when it runs through 99 to 100 (the prompt's own "120" is not enough), and its detail shows the reply's end as well as its start. The models test was run again on the same entries after this: 26 of 26.
- **Known and still open:** isonomic-capsule#88, #112, #114; isonomic-desktop#99. None filed: nothing new failed.
- **Not checked:** `cargo xtask features` itself (the engine pins a different SDK, so it was built beside its own pins and the suite run with the two variables set); the other 21 catalogue entries that fit this machine, among them 20, 21 and 27 with their known issues; the window binary's self-checks; macOS, Windows and Linux x86-64.
- **Docs:** the two oldest entries moved from this file to `history-4.md`, to keep it under 20 KB.

## 2026-12-08 · Tightened feature tests: four checks that could pass on a broken feature are tightened, and no engine call can hang a test

- **Tightened:**
  - "downloading a model not in the catalogue is refused" now needs the download to end in an error or a failed outcome with no step installed. Before, any progress step passed it.
  - "Stop ends a Chat turn at its first text" now needs Stop to have been sent and the turn to end `cancelled`. The stopped turn asks for a long reply (the numbers 1 to 120 as words), which no model finishes before Stop arrives, so a turn that still ends `done` fails: it ignored Stop. Stop is sent once, and an error from it is shown in the failure. "Continue finishes the stopped turn" needs the finished reply to reach 100.
  - "the kit document holds the ID and not the words" now fails if any three recovery words appear in a row in the document, however they are separated or numbered. Before, it failed only when all 24 were there. A kit with fewer than three words fails it, since nothing can be looked for.
  - Switching a test to another Capsule fails at once if the old engine did not stop, so a restart check cannot pass against an engine that never went away.
- **Bounded:** each engine call in `apps`, `models` and `connectors` that had no limit now goes through `Rig::call`, which gives up after 30 s. A hung engine now fails its test instead of hanging it, and the rig stops the engine when it is dropped.
- **Smaller fixes:** the cancelled-download check takes the first chosen entry that fits; `core` restores the engine path after its engine that cannot start; `ISONOMIC_E2E_SHOW_PARTS` is documented.
- **Docs:** in [feature-coverage.md](feature-coverage.md), features 19, 21 and 25 are marked KNOWN with their issues, feature 16 credits the window's self-check, and a sentence about a download larger than the free disk is removed (no test checks that). Missing blank lines before headings are restored here and in `history-3.md`.
- **Checked:** `cargo +1.98 fmt --all -- --check`, clippy with `-D warnings`, and `cargo test --all-features` pass on Linux arm64.
- **Not checked:** the suite was not run again against the engine here; the entry above is its run after this tightening. The counts in the 2026-12-07 entry come from the checks before it.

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
