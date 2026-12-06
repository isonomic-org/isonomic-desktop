# Verification: status

Newest first.

## 2026-12-06 · Desktop QA on Windows: run on the Windows machine; pull requests keep to registered machines

- **Run on Windows:** run 47626953484, on commit 3de8897 (this branch before this entry's changes, which touch no Rust code). On the registered `windows-x64` machine all 210 tests passed in 141 s, among them:
  - `the_connector_reaches_the_engine_pipe` (`engine-link/tests/connector.rs`, through `LinkConfig::engine_connector`'s pipe path);
  - `an_engine_that_is_missing_or_dies_on_start_says_why` and `the_socket_and_the_engine_binary_come_from_plain_inputs` (`tests/link.rs`, the `.cmd` engine and the drive roots);
  - `settings_survive_a_reopen_and_stay_per_app`, the one to watch;
  - `the_place_is_cut_to_its_crate_however_the_path_is_written`, and the xtask tests.
  - The screenshot tests skipped as expected ("no headless renderer here"), 0 screenshots. Results: `s3://isonomic-ui-parity/runs/desktop/2026-12-06/47626953484-1/windows-x64/`.
  - The same run passed on `linux-x64`, `linux-arm64`, `mac2-m1`, `mac-m4` and on GitHub's Linux and Windows machines.
- **What changed, from review:**
  - A pull request never runs on GitHub's own Linux or Windows machines, not even one that changes the QA set-up: the repository is private and those minutes are paid. It runs on registered machines only. The workflow's comment that called them free is corrected. Nightly and by-hand runs still fall back to them for an OS with no registered machine.
  - The plan moved from the workflow into `qa/ci/plan.sh`. It reads every page of the changed files and checks the count against the pull request's total; a short list tests the workspace on every registered machine.
  - Every variable the QA set-up defines has the `ISONOMIC_` prefix: `ISONOMIC_QA_PACKAGES`, `ISONOMIC_QA_STORE_BUCKET`, `_REGION`, `_ROLE`, `ISONOMIC_QA_PYTHON`, and the plan's and the sibling checkout's own. No repository variable was set under the old names.
  - `qa/ci/bootstrap-mac.sh` stops at the first failed step with a non-zero exit and writes `isonomic-bootstrap.failed`; the done marker means the whole set-up finished.
- **Checked:** Linux arm64, toolchain 1.98: fmt, clippy with `-D warnings`, and all 206 tests pass. `plan.sh` was run for each event against a stand-in for the API: a pull request always plans no GitHub machine.
- **Not checked here:** `plan.sh` inside a real run and the renamed variables on each machine; this pull request's own QA run does both, on the registered machines. `bootstrap-mac.sh` was not run: no Mac was launched.
- **Deviation:** `ONBOARDING_SHOTS` and `SETTINGS_SHOTS`, read by tests already on main, keep their names here; renaming them is a separate change.

## 2026-12-06 · Desktop QA on Windows: a second read of every test, before the first CI run

- **Where it stands:** the branch has main, SDK ff492ce (#75, the pipe transport) and Chat 88b68fb. SDK main is still ff492ce. Chat main (ba3fb78) still pins harness 67c2c14, so the harness patch in `Cargo.toml` stays.
- **What changed:** three xtask tests (`bundle.rs`, `sidecars.rs`, `util.rs`) no longer fail when their scratch folder cannot be removed at the end. Windows refuses to delete a file that a scanner or indexer still holds; the other xtask tests already ignored that.
- **Read for Windows, nothing found to fix:** every test in `engine-link`, `reports`, `shell`, `ui`, `device3d`, `xtask` and the window's own program, with the code it reaches. Paths are compared as paths, embedded text files are parsed rather than compared, and no test needs a Unix program without a fallback.
  - The screenshot tests start GPUI's headless Windows platform, find no headless renderer, and skip.
- **Checked:** Linux arm64, toolchain 1.98: fmt, clippy with `-D warnings`, and all 206 tests pass. Windows (`x86_64-pc-windows-gnullvm`, cross-built): clippy with `-D warnings` passes for every target, tests included.
- **Not checked here:** no Windows test was run, and the Windows test binaries were not linked this time (the disk filled). PR 86's Windows, Mac and Linux jobs run when the job runner pushes this branch.
- **Watch on the first Windows run:** `engine-link`'s `settings_survive_a_reopen_and_stay_per_app` reads the settings files while the writer renames a new one over them. Current Windows allows that; if it ever fails there with "access denied", the writer needs a retry.
- **Still open, for the SDK:** `short_path` and Windows backtrace lines (the 2026-12-05 entry below). Not filed: this session could not write to `isonomic-sdk`.

## 2026-12-05 · Desktop QA on Windows: the tests that could not pass there

- **What changed:** four tests assumed Unix, and one helper cut a Windows path wrongly. Found by reading every test for Windows differences; none of this changes what Linux or macOS check.
  - `engine-link/tests/link.rs`: the plain-inputs test used roots such as `/data/capsule`, which Windows does not call absolute (the SDK then finds no Capsule). The roots carry a drive on Windows, and the test now also checks that a relative root is refused. The engine that dies on start is a command script on Windows, a shell script elsewhere.
  - `engine-link/tests/agent.rs`: the moved app's path is compared as the system writes it, not with `/`.
  - `reports/src/panic.rs`: a panic's place is cut to its crate when the source path has backslashes (`place`, with a test that runs on every system), and keeps its line when the path starts with a drive. Before, a Windows report said `crates\reports\src\panic.rs`.
  - `shell/tests/onboarding_backend.rs`: each test saves its kit file in its own folder. They shared one name, and Windows refuses to make a file another test is still deleting.
  - `.gitattributes`: shell scripts are checked out with LF, so `qa/ci/run.sh` runs under bash on Windows whatever the machine's git setting.
- **Checked:** Linux arm64: fmt, clippy with `-D warnings` and all tests pass (206). Windows (`x86_64-pc-windows-gnu`, cross-built): clippy with `-D warnings` passes. Every test binary also links for `aarch64-pc-windows-gnullvm`.
- **Not checked here:** no Windows test was run. This machine cannot run Windows programs. This session could not push, so PR 86's Windows, Mac and Linux jobs have not run on these commits.
- **Expected on Windows:** the onboarding and Settings screenshot tests skip (GPUI has no headless renderer there), so the run reports 0 screenshots saved.
- **Deviation, for the SDK:** `short_path` in the SDK's `reports` crate reads only `/` as a separator. A Windows backtrace line (`at C:\Users\...\file.rs:12`) would keep its full path, with the user's name, and lose its line number. This repository fixes only the panic's place; the backtrace needs a change in `isonomic-sdk`, not yet requested (this session could not file it).

## 2026-12-05 · Desktop QA on Windows: SDK ff492ce and Chat 88b68fb, on one harness

- **What changed:** `SDK_REF` moves to ff492ce (#75, the Windows named-pipe transport) and `CHAT_REF` to Chat main, 88b68fb. Isonomic UI follows the SDK's `UI_REF`, from 6e0c4a5 to cf92803.
  - The workspace patches the harness so the SDK and Chat share one, d9511fb (the SDK's pin). Chat still pins 67c2c14, and two revisions of one git source give two `harness-core` crates whose types do not meet. Cargo only patches a source from a different source, so the patch writes the same repository with SSH's port, `github.com:22`.
  - `self_check/full.rs` matches Chat's new routes (`Settings`, `Projects`, `Transcript`): only a chat's route names a chat.
- **Checked:** Linux arm64 (this machine), with CI's set-up (harness over SSH with its deploy key): clippy with `-D warnings` passes and all 205 tests pass. Windows (`x86_64-pc-windows-gnu`, cross-built): clippy with `-D warnings` passes and every test binary links. The Windows tests were not run: this machine is arm64 and cannot run x86-64 Windows programs.
- **Not checked here:** the CI run itself. This session could not push, so the Windows, Mac and Linux jobs of PR 86 have not run on this commit.
- **Deviation:** the harness patch is temporary. It goes when Chat pins the SDK's harness (Chat on SDK ff492ce or later); that is a request to Chat.

## 2026-12-05 · Desktop QA on Windows: the window's own code builds; the SDK move waits on Chat

- **What changed:** `engine-link` reaches the engine through `LinkConfig::engine_connector`: the Unix socket on macOS and Linux, and on Windows the SDK's named pipe (`pipe_connector`, `locate::engine_pipe`). A new test (`tests/connector.rs`) connects through it, to a socket on Unix and to a pipe on Windows.
  - xtask's engine gate (`report`, `gate`, `procs`) and the acceptance-check script test are Unix-only now. On Windows, `report` says so. Their dependencies are Unix-only too.
  - The app-bundle steps no longer use Unix file modes or symlinks on Windows.
- **Checked:** the Windows target (`x86_64-pc-windows-gnu`, cross-built on Linux) passes clippy with `-D warnings`, and every test binary links. That build used SDK ff492ce (#75), Chat main 424ba7b and one harness for both. The tests were not run on Windows: this machine cannot run x86-64 Windows binaries. Linux at the current pins: fmt, clippy and all 205 tests pass.
- **Deviation:** `SDK_REF` stays at acacbbb, so the Windows job keeps failing in the SDK client until the pin moves. Every SDK commit with the pipe transport pins harness d9511fb. No Chat commit builds on that harness: 8893743 is on d7d8ab6, Chat main is on 67c2c14. Cargo cannot unify one git source at two revisions. Chat needs a commit on SDK ff492ce or later, and then this repository moves `SDK_REF` and `CHAT_REF` together. With Chat main, `self_check/full.rs` must also match Chat's new routes (`Settings`, `Projects`, `Transcript`).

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

## 2026-11-30 · Desktop QA runs in CI: nightly, by hand, and per pull request

- **What changed:** `.github/workflows/desktop-qa.yml` runs `cargo test` and the onboarding and Settings screenshot tests (`qa/ci/run.sh`). Set-up and machine list: `qa/ci/README.md`.
  - Nightly on every registered CI machine; by hand for named packages; on a pull request only for the packages it changed (`qa/ci/plan.py`), on one machine.
  - It shares Isonomic UI's CI machines (two Macs, Linux x86-64 and ARM64, Windows) through a second runner on each, rather than new machines.
  - Results go to the private results bucket under `runs/desktop/`, deleted after 90 days, and to a 7-day run artifact.
- **Deviation:** the self-check is wired for a Mac but skips until a CI Mac has the engine checkout and model files. No Intel Mac and no GPU Linux machine are running yet.

## 2026-11-16 · The acceptance check runs from the app, with no developer tools

- **What changed:** the app carries the check as `Contents/Resources/acceptance-check`, a POSIX shell script (`packaging/macos/acceptance-check.sh`, shipped by `cargo xtask bundle`).
  - It needs no developer tools, so any Mac with the app can run it: `sh /Applications/Isonomic.app/Contents/Resources/acceptance-check`.
  - Before, the check was `cargo xtask self-check` only.
- **What it does is what `cargo xtask self-check` does:**
  - a scratch Capsule (`"scratch": true`) in the temporary folder, with keys in memory, confirmed from the engine's log;
  - the prompt run, then the relaunch through a link, given the first run's state;
  - the last log lines on a failure.
- **What it adds:**
  - it downloads the model into the scratch Capsule unless `ISONOMIC_CHECK_MODELS` names model files;
  - it prints one line about the machine first: macOS, chip, memory, build;
  - it deletes the Capsule when it ends, pass or fail.
- **In the check build** it also runs the full pass, and copies the screenshots to a folder on the Desktop.
- **Tests:** two hermetic tests (`xtask/src/check_script.rs`) run the script on a stand-in window:
  - the pass, with two runs on one Capsule, then removed;
  - a failure, which prints the engine's last lines and still removes the Capsule.
- **Steps for a person:** `acceptance-check.md`, covering the disk image, letting macOS run the app without opening it, the command, and what to copy back.
- **Below 16 GB:** the check's failure line now says it plainly: "this Mac has 8.0 GB of memory; Isonomic needs at least 16.0 GB, so first run offers no model". It used to be a debug dump.
- **Not verified here:** how macOS's quarantine check treats the app and its bundled programs when they are started from Terminal. `acceptance-check.md` clears the quarantine mark first, which should make that moot. The first Apple Silicon run will confirm it.

## 2026-11-16 · Step 13: the stopped thread's first reply is drawn whole; Chat d413d78

- **The Mac's answer to screenshot 05:** at the stop the thread held turn 1 whole (1223 characters), while the screenshot drew only "Here". The model was whole; Chat's drawing was wrong.
- **Chat d413d78** keeps each reply's own text state, so an earlier reply is drawn from its whole text. `CHAT_REF` moves to it; `SDK_REF` stays at 8f21cb6.
- **Step 13, `stopped-thread-drawn`:** right after the second prompt is stopped, the pass draws a frame and reads the text painted inside the first reply's element. It compares its letters and digits with the reply the thread holds, and fails when fewer than three quarters are drawn. Markup draws as styling, so it is not counted. The check is taken at the stop and reported with the later steps. It needs the check build, like the other id-based steps.
  - Only painted text counts, so a first reply scrolled out of the list's view fails with "has no drawn text". In the pass it is in view.
  - The headless stop test runs the same check. On the SDK's test engine the old drawing fault did not show, so this check has not yet seen it fail. The Mac run is its first real test.
- **Step 6** waits for the reload by Chat's `loads_finished()`, not by the list changing, and so does the headless reload count. Chat d413d78 also keeps a deleted chat deleted when a reload's answer lands after the delete.

## 2026-11-16 · The full pass: the stopped thread explained, the notice centred, first run in progress

- **Screenshot 05 (the stopped state) showed "Here" under both prompts.**
  - **What the script did:** turn 2 is the same prompt as turn 1, "Plan one day in Lisbon", sent again with the kit's `send`. The stop lands at turn 2's first text, so turn 2's "Here" is right.
  - **Turn 1 should show its whole reply.** Two checks here say the window and Chat hold it and draw it whole after a stop:
    - a headless test, `headless_stop`, on the SDK's test engine: the thread holds turn 1's whole reply after turn 2 is stopped;
    - a real render of the same thread, with GPUI's headless renderer, looked at by eye: turn 1's whole reply, with copy and try again under it.
  - **So the Mac's short first reply must come from something only the real engine does.** To tell which, the full pass now prints, beside the stopped screenshot, each turn's reply as the thread holds it: its length and first words.
    - turn 1 held short means the engine, or the kit's fold of its events;
    - turn 1 held whole but drawn short means Chat's drawing.
- **The notice is centred, alone.**
  - Step 11 now waits for Acknowledgements to close, and its closing to settle, before step 12. Before, the problem-report notice was drawn over it.
  - The notice, its review and Acknowledgements are centred on the window (`Dialog::centered`). Checked in a real render.
  - The notice's title capitalises an app named only by its id ("Test-notes", not "test-notes"). A mounted app uses its own name.
- **First run in progress:**
  - a screenshot as first run appears, mid-checks (`first-run-checking`);
  - one with a download running (`first-run-downloading`), when the check downloads (`ISONOMIC_SELF_CHECK_DOWNLOAD=1` with no model in place);
  - as before, the ID step before Continue (`first-run`).
- **Code:** the icon checks move to `self_check/icons.rs`, keeping `mod.rs` under 20 KB.

## 2026-11-16 · The full pass through Chat's ids; the relaunch's count explained

- **Steps through Chat 99f310a's ids** (Isonomic UI 527d955, stable ids):
  - **Step 6:** pin, rename and delete go through each row's menu, `chat-row-menu-<id>` and its `-pin`, `-rename` and `-delete` items.
  - **Step 7:** it reads the found row's last-active text from `command-<id>-meta` before Return.
  - **Step 10:** it opens the picker by its trigger, `("model-picker", "trigger")`, checks that the list (`model_picker::list_id`) is open, and checks that the picked model's row (`model_picker::row_id`) is the chosen one.
- **Step 9's "2 chats, not 3" was the script, not a lost chat:**
  - Chat's `is_loaded()` stays true after the first load, so step 6's wait after `reload()` passed on the old list.
  - The reload's answer, read while the third chat still existed, then landed after the delete, and put that chat back in the sidebar's memory only.
  - The relaunch read Chat's store, which had the two chats it should.
  - Step 6 now waits for the reloaded list itself, which Chat replaces whole, before deleting.
  - **A small race in Chat this exposes:** a reload answered after a delete shows the deleted chat again until the next reload. Passed to isonomic-chat.
- **The problem-report notice now opens:** the shell shows it from its next draw, and nothing asked for one. The step refreshes the window, and is now step 12 with a line of its own.
- **Screenshots:**
  - the model picker open;
  - Acknowledgements, now light and dark;
  - the problem-report notice;
  - the running status bar, which is the thread mid-answer shot.
- **Tested headless:** steps 4–7, 10 and 12 against the SDK's test engine, plus the count a relaunch reads: 2 in memory and 2 in the store after the steps.
