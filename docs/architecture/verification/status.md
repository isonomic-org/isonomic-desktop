# Verification: status

Newest first.

## 2026-12-06 · Third run, engine and `isonomic-id` cloned fresh, database staged from a fresh download: `cargo xtask e2e` passes headless; nothing to fix

- **Siblings:** this repo at e8e3825 (branch `qa/e2e-window-real-engine`), with `isonomic-sdk` acacbbb, `isonomic-ui` 6e0c4a5 and `isonomic-chat` 8893743 next to it at their pins. Cloned for this run: the engine `isonomic-capsule` at main, 2b992bc; `isonomic-id` at the engine's `ID_REF` d39a507; `isonomic-inference` at its `INFERENCE_REF` 6f71866.
- **Machine:** Linux arm64, no display, an ordinary user, toolchain stable 1.100.1.
- **Plain `env -u DISPLAY -u WAYLAND_DISPLAY cargo xtask e2e`:** the engine built with `isonomic-id` in place. `fetch-sidecars` reported "postgres: skipped (no such target declared)", and the task stopped at once naming the missing `postgres` and `initdb`.
- **The database, staged anew** (the earlier `/tmp/e2e-bundle` was gone): the arm64 archive was downloaded again and its sha256 `569984d4…20e5dd` checked against the release's `.sha256`. It went into `/tmp/e2e-bundle-23028`, a copy of the fetched `sidecars`, laid out as in the 2026-12-04 entry. `postgres --version` says 18.4.
- **With the database staged: PASS, one run.** The command was:
  - `env -u DISPLAY -u WAYLAND_DISPLAY ISONOMIC_E2E_BUNDLE=/tmp/e2e-bundle-23028 cargo xtask e2e`
  - `the_window_drives_the_real_engine` passed in 0.95 s. `models.recommended` gave `qwen3.5-4b-q4-k-m` (profile high). No engine or database process was left running.
- **Nothing failed, so no code changed.** The request for the engine stands (an `aarch64-unknown-linux-gnu` postgres in its `sidecars.json`).
- **Seen, not fixed:** with rustfmt 1.100.1, `cargo fmt --all -- --check` reports differences only in `isonomic-ui` (`crates/base/src/layout_direction.rs`), a path dependency that belongs to another session. This repo's files are clean. `cargo fmt --all` without `--check` would rewrite that sibling, so it was not run.
- **Not checked here:** nothing on macOS; x86_64 Linux was not run.

## 2026-12-05 · Repeat, from a second fresh set of clones: `cargo xtask e2e` passes headless with `isonomic-id`; nothing to fix

- **Siblings:** this repo at d4d72ba (branch `qa/e2e-window-real-engine`), with `isonomic-sdk` acacbbb, `isonomic-ui` 6e0c4a5 and `isonomic-chat` 8893743 already next to it at their pins. Cloned for this run: the engine `isonomic-capsule` at main, 2b992bc; `isonomic-id` at the engine's `ID_REF` d39a507; `isonomic-inference` at its `INFERENCE_REF` 6f71866.
- **Machine:** Linux arm64, no display, an ordinary user, toolchain stable 1.100.1.
- **Plain `env -u DISPLAY -u WAYLAND_DISPLAY cargo xtask e2e`:** the engine built with `isonomic-id` in place. `fetch-sidecars` reported "postgres: skipped (no such target declared)", and the task stopped at once naming the missing `postgres` and `initdb`, as in the entry below.
- **With the database staged: PASS, twice.** The command was:
  - `env -u DISPLAY -u WAYLAND_DISPLAY ISONOMIC_E2E_BUNDLE=/tmp/e2e-bundle cargo xtask e2e`
  - `the_window_drives_the_real_engine` passed in 2.17 s and then 0.65 s. `models.recommended` gave `qwen3.5-4b-q4-k-m` (profile high). No engine or database process was left running.
- **The bundle was reused, not rebuilt:** `/tmp/e2e-bundle` is the directory the entry below staged, still on this machine. Its `postgres --version` says 18.4; the archive's sha256 was not checked again in this run.
- **Nothing failed, so no code changed.** The request for the engine stands (an `aarch64-unknown-linux-gnu` postgres in its `sidecars.json`).
- **Not checked here:** nothing on macOS; x86_64 Linux was not run.

## 2026-12-05 · The window against the real engine, from a fresh checkout with `isonomic-id`: `cargo xtask e2e` passes headless on Linux arm64

- **Siblings, each cloned next to this repo:** this repo at bed6fd9 (branch `qa/e2e-window-real-engine`); `isonomic-sdk` at `SDK_REF` acacbbb; `isonomic-ui` at its `UI_REF` 6e0c4a5; `isonomic-chat` at `CHAT_REF` 8893743. The engine `isonomic-capsule` at main, 2b992bc, whose `SDK_REF` and `UI_REF` match ours. `isonomic-id` at the engine's `ID_REF` d39a507, and `isonomic-inference` at its `INFERENCE_REF` 6f71866.
- **Machine:** Linux arm64, 61 GiB, no display (`DISPLAY` and `WAYLAND_DISPLAY` unset), an ordinary user. Toolchain stable 1.100.1.
- **First run, plain `cargo xtask e2e`: stops as intended.** The engine built with `isonomic-id` in place, and `fetch-sidecars` fetched nothing for `aarch64-unknown-linux-gnu`. The task stopped at once, naming the missing `postgres` and `initdb` and how to supply them (the check from the entry below). Before that check, this was a 90 s timeout.
- **The database, staged by hand as in the entry below:** `postgresql-18.4.0-aarch64-unknown-linux-gnu.tar.gz`, from the release the engine pins for x86_64. Its sha256 `569984d4…20e5dd` equals the release's `.sha256`. The release's x86_64 `.sha256` equals the engine's pin. It went into a copy of the fetched `sidecars` as `postgres-aarch64-unknown-linux-gnu/{bin,lib,share}`, with only `postgres` and `initdb` in `bin`.
- **Second run: PASS.** The command was (the bundle is the staged copy):
  - `env -u DISPLAY -u WAYLAND_DISPLAY ISONOMIC_E2E_BUNDLE=/tmp/e2e-bundle cargo xtask e2e`
  - `the_window_drives_the_real_engine` passed in 1.28 s. `models.recommended` gave `qwen3.5-4b-q4-k-m` (profile high).
  - Three earlier runs from another copy of the same bundle, each with a fresh scratch Capsule, passed in 0.69 s, 0.90 s and 1.94 s. No engine or database process was left running after them.
- **Nothing to fix:** the only failure is the engine's missing arm64 database. The task already reports it. The request for the engine stands: declare an `aarch64-unknown-linux-gnu` postgres in its `sidecars.json`, with the sha256 above.
- **Seen, not fixed:** cargo 1.100 warns "unused field `license` in `workspace.package`" in this repo and the engine. The rules keep that field, and CI's 1.98 does not warn.
- **Moved:** the 2026-11-16 entries from "The icon check runs after first run" down are now in `history.md`, to keep this file under 20 KB.
- **Not checked here:** nothing on macOS; x86_64 Linux, where `fetch-sidecars` supplies the database, was not run.

## 2026-12-04 · The window against the real engine on Linux arm64: `cargo xtask e2e` passes, given the database by hand

- **Siblings, at the pins:** this repo at d37965a; `isonomic-sdk` at `SDK_REF` acacbbb; `isonomic-ui` at its `UI_REF` 6e0c4a5; `isonomic-chat` at `CHAT_REF` 8893743. The engine `isonomic-capsule` is at main, 2b992bc. Its `SDK_REF` and `UI_REF` match ours. `isonomic-id` is at the engine's `ID_REF` d39a507, and `isonomic-inference` at its `INFERENCE_REF` 6f71866. Each was cloned next to this repo.
- **First run, plain `cargo xtask e2e`: FAIL.** The engine built and `fetch-sidecars` ran. The test then timed out after 90 s, "waiting for the engine to answer".
  - **Why:** the engine's `sidecars.json` declares postgres only for the two Macs and `x86_64-unknown-linux-gnu`. On `aarch64-unknown-linux-gnu` nothing is fetched. The engine opens its socket, finds no `postgres-aarch64-unknown-linux-gnu/bin/postgres`, and exits with "fatal: io error: No such file or directory".
  - The cache (valkey) has no Linux build either, as on x86_64 (history, 2026-11-15). That is not fatal.
- **Fixed here, in `xtask/src/e2e.rs`:**
  - The task now checks for this machine's database (`postgres` and `initdb`) before the test. If either is missing, it stops at once and names the machine, the missing paths and how to supply them. Before, the test waited 90 s and then blamed the connection.
  - An `ISONOMIC_E2E_BUNDLE` that is already set is used as the services directory, and nothing is fetched. A machine the engine declares no database for can then still run the test.
  - Three unit tests cover the target names, a bundle holding only another machine's database, and a bundle missing `initdb`.
- **The database, staged by hand:** the engine's own Linux source (the same project and release, 18.4.0, that its `x86_64-unknown-linux-gnu` entry pins), as `postgresql-18.4.0-aarch64-unknown-linux-gnu.tar.gz`.
  - sha256 `569984d426365c6ca3c197d2b3a999b73161ff1f3abc963824a8c3624620e5dd`, equal to the release's published `.sha256`. The x86_64 `.sha256` from the same release equals the engine's pin.
  - Laid out as the engine lays it out: `postgres-aarch64-unknown-linux-gnu/{bin,lib,share}`, with only `postgres` and `initdb` kept in `bin`. It went into a copy of the fetched `sidecars` directory, outside the engine's checkout.
- **Second run: PASS**, headless (no display), as an ordinary user. The command was:
  - `ISONOMIC_E2E_BUNDLE=/tmp/e2e-bundle cargo xtask e2e`
  - `the_window_drives_the_real_engine` passed in 4.3 s: the link started the engine, `welcome` named it, postgres came up healthy, the profile answered, and `models.recommended` gave `qwen3.5-4b-q4-k-m` (profile high, 123.5 GiB). The app grant was refused models, and Quit stopped the engine.
- **For the engine (not filed from this run):** declare an `aarch64-unknown-linux-gnu` postgres in `sidecars.json`, from the same release with the sha256 above. Plain `cargo xtask e2e` then passes on Linux arm64 with no staging.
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
