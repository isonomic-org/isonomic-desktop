# Verification: status

Newest first. Earlier entries: [history-3.md](history-3.md), then [history-2.md](history-2.md), then [history.md](history.md).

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

## 2026-12-08 · Full-stack suites: review follow-up

- **What changed:**
  - The full-stack suites take a lock, so they run one at a time even when the test harness runs them on several threads. They share the Capsule, the results file and the environment the engine inherits.
  - The Quit check counts only processes of the Capsule under test, not one whose name merely starts the same, such as the memory suite's `Capsule-memory`.
  - The staged services in the entry below are described by what they are and how they were checked.
- **Checked:** fmt, clippy with `-D warnings` and `cargo test --all-features` pass on Linux arm64. The full-stack suites were not run again: the changes do not touch what they check, and they skip without `ISONOMIC_QA_ENGINE`.

## 2026-12-07 · The window against the whole real stack: services, onboarding to Chat, every catalogue model, memory and the connector catalogue

- **What changed:** new full-stack suites, `crates/shell/tests/full_stack` (one test per suite) and `qa/full-stack/run.sh`. They drive the window's own onboarding backend, download path and connector rows against the real engine, its services and real models. The plan is [full-stack.md](full-stack.md). No product code changed.
- **Run on:** Linux arm64, 8 cores, 31 GB, no GPU, no display, an ordinary user.
  - Engine `isonomic-capsule` 3d4d6ae (this repo's `CAPSULE_REF`), built `--release`.
  - Beside it at the engine's pins: `isonomic-sdk` acacbbb, `isonomic-ui` 6e0c4a5, `isonomic-inference` 6f71866 and `isonomic-id` d39a507.
  - This repo with `isonomic-sdk` ff492ce, `isonomic-chat` 88b68fb and `isonomic-ui` cf92803 next to it, untouched.
- **Services staged by hand:** `sidecars.json` declares no Linux arm64 build of any service (isonomic-capsule #111). They were staged in the engine's layout, each checked before use:
  - the database: the pinned version's arm64 release archive, sha256 equal to its published checksum;
  - the cache: built from the pinned source, sha256 equal to the pin;
  - the model server: the pinned release's Linux arm64 build.
- **Each suite** ran in the foreground under `timeout 1800`. The models suite was run again until every model had a verdict.

| Suite | Pass | Fail | Blocked |
| --- | --- | --- | --- |
| Services | 6 | 0 | 0 |
| Onboarding to Chat | 8 | 0 | 0 |
| Models (36 in the catalogue) | 25 | 3 | 8 |
| Memory | 6 | 0 | 1 |
| Connectors | 16 | 4 | 17 |

- **Services: all pass.**
  - The link started the engine, connected, and the database was healthy in 0.7 s.
  - `postgres` and `cache` were healthy, the profile was `high` (31 GB), and the recommended model was `qwen3.5-4b-q4-k-m`.
  - Quit stopped the engine and its services in 2.2 s, with nothing left running.
- **Onboarding to Chat: all pass**, through the window's `EngineBackend`:
  - the terms were kept and a new Isonomic ID was made;
  - the recovery kit was exported (a 1,087-byte document) and marked saved;
  - the catalogue listed 36 models, 24 of them fitting, the first being `qwen3.5-4b-q4-k-m`;
  - Finish was kept, the first model was fetched in 19 s, and Chat answered "42" to "7 times 6" in 6.8 s.
- **Models**, one at a time:
  - Each model was fetched through the window's download path at 116 to 182 MB/s, checksum included.
  - A chat model was asked "pong" straight through the model gateway, then "the capital of France, in one word" as a Chat turn on that model.
  - An embedding model was asked for two embeddings.
  - Then the model was removed.
  - Three of the models labelled "does not fit" (14.3 to 14.4 GB, 32 GB asked for) loaded and answered right in 31 GB.

| Model | Size | Verdict | Note |
| --- | --- | --- | --- |
| `nomic-embed-text-v1.5-q4` | 0.08 GB | PASS | embeddings 2 x 768 |
| `embeddinggemma-2-q8` | 0.31 GB | PASS | embeddings 2 x 768 |
| `nomic-embed-text-v2-moe-q4-k-m` | 0.34 GB | PASS | embeddings 2 x 768 |
| `qwen3.5-0.8b-q4-k-m` | 0.53 GB | PASS | gateway and Chat right; Chat turn 1.7 s |
| `bge-m3-q8` | 0.63 GB | PASS | embeddings 2 x 1024 |
| `qwen3-embedding-0.6b-q8` | 0.64 GB | PASS | embeddings 2 x 1024 |
| `qwen3.5-2b-q4-k-m` | 1.28 GB | PASS | gateway and Chat right; Chat turn 8.6 s |
| `smollm3-3b-q4-k-m` | 1.92 GB | PASS | gateway and Chat right; Chat turn 2.3 s |
| `ministral-3-3b-instruct-2512-q4-k-m` | 2.15 GB | PASS | gateway and Chat right; Chat turn 5.7 s |
| `granite-4.2-3b-q4-k-m` | 2.24 GB | PASS | gateway and Chat right; Chat turn 8.5 s |
| `phi-4-mini-instruct-q4-k-m` | 2.49 GB | PASS | gateway and Chat right; Chat turn 2.5 s |
| `qwen3-embedding-4b-q4-k-m` | 2.50 GB | PASS | embeddings 2 x 2560 |
| `qwen3.5-4b-q4-k-m` | 3.03 GB | PASS | gateway and Chat right; Chat turn 0.5 s |
| `gemma-4-e2b-it-qat-q4-0` | 3.35 GB | PASS | gateway and Chat right; Chat turn 2.0 s |
| `olmo-3-7b-instruct-q4-k-m` | 4.47 GB | FAIL | the model server crashes on load (inference #56) |
| `deepseek-r1-0528-qwen3-8b-q4-k-m` | 5.03 GB | FAIL | gateway with reasoning off: no answer (reasoned to the token limit); Chat turn right (inference #59) |
| `gemma-4-e4b-it-qat-q4-0` | 5.15 GB | PASS | gateway and Chat right; Chat turn 3.7 s |
| `ministral-3-8b-instruct-2512-q4-k-m` | 5.20 GB | PASS | gateway and Chat right; Chat turn 13.4 s |
| `granite-4.2-8b-q4-k-m` | 5.35 GB | PASS | gateway and Chat right; Chat turn 20.9 s |
| `qwen3.5-9b-q4-k-m` | 5.68 GB | PASS | gateway and Chat right; Chat turn 18.2 s |
| `gemma-4-12b-it-qat-q4-0` | 6.98 GB | PASS | gateway and Chat right; Chat turn 9.6 s |
| `ministral-3-14b-instruct-2512-q4-k-m` | 8.24 GB | PASS | gateway and Chat right; Chat turn 21.8 s |
| `phi-4-q4-k` | 9.05 GB | PASS | gateway and Chat right; Chat turn 11.1 s |
| `gpt-oss-20b-mxfp4` | 12.11 GB | PASS | gateway and Chat right; Chat turn 7.8 s |
| `mistral-small-3.2-24b-instruct-2506-q4-k-m` | 14.33 GB | PASS | gateway and Chat right; Chat turn 40.0 s |
| `magistral-small-2509-q4-k-m` | 14.33 GB | FAIL | replies unrelated to the conversation, in both paths (inference #58) |
| `devstral-small-2-24b-instruct-2512-q4-k-m` | 14.33 GB | PASS | gateway and Chat right; Chat turn 40.3 s |
| `gemma-4-26b-a4b-it-qat-q4-0` | 14.44 GB | PASS | gateway and Chat right; Chat turn 4.4 s |
| `qwen3.6-27b-q4-k-m` | 16.8 GB | BLOCKED | disk: 17.2 GB free on this machine |
| `gemma-4-31b-it-qat-q4-0` | 17.7 GB | BLOCKED | disk: 17.2 GB free on this machine |
| `granite-4.2-30b-q4-k-m` | 17.7 GB | BLOCKED | disk: 17.2 GB free on this machine |
| `glm-4.7-flash-q4-k-m` | 18.3 GB | BLOCKED | disk: 17.2 GB free on this machine |
| `qwen3-coder-30b-a3b-instruct-q4-k-m` | 18.6 GB | BLOCKED | disk: 17.2 GB free on this machine |
| `qwen3.8-27b-q4-k-m` | 19.0 GB | BLOCKED | disk: 17.2 GB free on this machine |
| `olmo-3.1-32b-instruct-q4-k-m` | 19.5 GB | BLOCKED | disk: 17.2 GB free on this machine |
| `qwen3.6-35b-a3b-ud-q4-k-xl` | 22.4 GB | BLOCKED | disk: 17.2 GB free on this machine |

- **Memory: 6 pass, 1 blocked**, on a Capsule of its own:
  - "My cat is called Biscuit" was recalled later in the conversation.
  - After an engine restart, the conversation's 20 events were kept and the reopened session still answered "Biscuit".
  - An app's row in its schema and an app's file were still there, and the Isonomic ID was the same.
  - The default embedding model scored cat~kitten 0.86 against cat~invoice 0.44.
  - Blocked: a long-term memory store outside conversations, which the engine does not have yet (isonomic-capsule #18).
- **Connectors**, each row connected as the window connects it:
  - **The custom row**, with a tool server started on this computer: pass, end to end on `qwen3.5-4b-q4-k-m`. The read turn called `connection_read` and answered "lunch with Ana at the harbour at 12:30". The act turn called `connection_act`, asked one approval, was allowed with a window-minted user-action token, and the server received the note.
  - **Browser sign-in rows reach an https sign-in page: pass** for linear, sentry, vercel, cloudflare, notion, jira, confluence, airtable, monday, intercom, stripe and webflow. Their tools are blocked: a person has to sign in to an account.
  - **Token rows given a wrong token:** github is refused in words ("The tool server answered 400."). Supabase, hugging-face and zapier fail: they read as `needs_sign_in` with no words (isonomic-capsule #115). Their tools are blocked: no account tokens here.
  - **paypal fails:** its server answers 404 (isonomic-desktop #99).
  - 17 rows are listed as coming soon and cannot be connected.
  - One row reaches another app's own server on this computer; it was not run, since there is no such app here.
- **Filed from this run:** isonomic-capsule #115, isonomic-inference #58 and #59. Found already filed: isonomic-inference #56, isonomic-capsule #111 and #18, isonomic-desktop #99.
- **Checks:** fmt is clean (`--check` only for the workspace, so the siblings stay unedited; the new files were formatted on their own). `cargo clippy --all-targets --all-features -- -D warnings` is clean. `cargo test --all-features`: 280 pass, none fail, and the five full-stack tests skip without `ISONOMIC_QA_ENGINE`.
- **Not run here:** macOS and Windows. The Mac command and what to paste back are in [full-stack.md](full-stack.md). On Windows the suites compile to nothing, as the services have no Windows build. Eight models are larger than this machine's free disk.
- **Deviations:**
  - The models suite needs a release engine: a debug engine fetched at about 10 MB/s, against 116 to 182 MB/s for a release one.
  - Off macOS the suites keep the test Capsule's keys in memory. A new app cannot then be approved after an engine restart ("the key that signs for your Isonomic ID" is gone), so the memory suite approves its apps before its restart.
  - A test killed mid-run leaves the engine running, as designed for the window, and can leave a connection in the shared Capsule. The models suite's first runs had one; it does not change their verdicts.
- **Docs:** the 2026-12-06 entries from "Review follow-up" down moved to `history-3.md`, to keep this file under 20 KB.
