# Verification: status

Newest first. Earlier entries: [history-3.md](history-3.md), then [history-2.md](history-2.md), then [history.md](history.md).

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
