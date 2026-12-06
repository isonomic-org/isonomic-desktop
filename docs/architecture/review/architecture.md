# Desktop: architecture review

A review of `isonomic-desktop` at `main` d37965a (2026-12-05), read from the code, `docs/architecture/` and `docs/PROGRESS.md`. Pins: SDK `acacbbb`, Chat `8893743`.

Read on Linux arm64. Nothing here was timed or run on the Intel Mac; every figure that needs it is marked "to measure".

## 1. The shape as built

```
bin/isonomic-desktop   wiring, problem reports, self-check        (5.4k lines, 2.6k of them the self-check)
crates/shell           rail, tabs, Home, logs, Settings, onboarding, first run, menu bar   (15k lines)
crates/engine-link     socket, starting the engine, login agent, settings files
crates/reports         window log, panic hook, watchdog, kept reports, HTTPS sender
crates/device3d        processor-drawn 3D for onboarding
crates/ui              re-export of the component library, plus tokens, logo, motion
xtask                  bundle, report, gate, self-check, release
```

- **Dependencies point one way.** `bin` → `shell` → `ui`; `bin` → `engine-link` → SDK client. `shell` does not depend on `engine-link`: it gets a `Client`, a live watch and small traits (`LogSource`, `ModelSource`, `LoginToggle`, `Backend`, `Workspace`, `Setup`). That seam is the best thing in the design: every view is driven in tests by a scripted implementation.
- **Threads.** The interface's foreground thread; its background pool; one Tokio thread for the link; one more for the report sender when a destination is set; a settings writer; the watchdog; one waiting thread per engine the window spawned.
- **Before the first frame, in order, on the main thread:** resolve the link, create the Capsule folder, start problem reports (reads the launch counter, prunes kept reports, runs the system's version program and waits), sync the login agent (one to three runs of the service manager, each waited for), read every app's settings, read the window size, start the link.

## 2. Findings

### 2.1 Module boundaries

- **Rule 1 holds.** Only `Cargo.toml`'s macro patch names the library; 18 files use the `extern crate ui as gpui` alias and no crate depends on the library by name.
- **`shell` is five crates in one.** The spec lists `shell`, `home`, `catalog`, `activity`, `settings`. Built: one crate of 15k lines, of which onboarding is 8.0k and first run 0.8k. Any edit to an onboarding screen recompiles Home, logs, Settings and the rail, and every one of `shell`'s 16 test programs relinks.
- **Two files sit at the 20 KB limit:** `shell/src/lib.rs` (19.9 KB) and `main.rs` (19.8 KB). The next feature in either has to split it first.
- **First run is reachable only from a self-check.** `main.rs` opens onboarding when the Capsule is not set up and no check is running, and first run only when a check is running. So the self-check proves a flow no person sees, and the flow people see has no end-to-end check.
- **Two layers for models.** `downloads.rs` (first run, model install) and `workspace/` (onboarding, Settings) both wrap `models.*` with their own error wording.
- **`shell` says it "never touches a process, a socket or a path"; it does.** It runs two system programs (the Mac's model and its name), writes the kit file, and reads `HOME`. Rule 4 is about the engine's processes, so this is not a breach, but the claim in `lib.rs` is no longer true.
- **`ui` is not "one line".** It also holds tokens, the logo, motion and onboarding and Settings sizes. That is the right place for them; the spec's sentence is stale.
- **Rule 2 has gaps.** Durations declared in `shell` and `bin`, not in `ui`'s tokens: onboarding's frame gap and 30 ms wait (`onboarding/mod.rs`), `WAIT` and `SAID` (`onboarding/calls.rs`), `WAIT` (`onboarding/terms.rs`), `QUIT_WAIT` (`lifecycle.rs`), the one-second beat (`main.rs`).

### 2.2 Engine link and the socket

- **Sound.** One multiplexed client; views follow watches and streams; nothing polls. A failed connect asks the launcher at most every 10 s; the engine's standard error is kept; problems reach Home in plain words.
- **The launcher blocks the link's only runtime thread.** `launching_connector` calls `launch()` inside the async attempt. With a login agent that is up to three waited runs of the service manager on the one Tokio worker. Nothing else is using the link then, so the cost is a slower first connect, not a stall in the window.
- **No single instance.** The spec has a lock beside the socket and a second launch that forwards its arguments. Neither exists. A second window (the binary run directly, or a forced new instance) gets its own status item and its own settings writer; the two overwrite each other's files, last one wins.
- **State that the spec puts in the engine is in files the window writes:** app settings (`settings/apps/*.json`), the window size, the set-up marker, the start-at-login marker. Recorded in the status files as "until the engine stores settings". These files are the reason `engine-link` knows paths inside the Capsule.
- **The window size is written on every bounds event.** Each event spawns its own background task, so a drag writes the file many times a second, and two tasks can finish out of order and keep an older size. The write is not atomic either.

### 2.3 Identity and onboarding

- **The window never makes or holds a key.** The ID, the kit and "kit saved" are engine calls; the kit document it writes to disk never holds the words. Good.
- **The words do pass through the window.** `kit_export(true)` returns them; onboarding keeps them, and what the person types back, in the view until it closes. They are never logged. They are not cleared after `kit_saved`, and nothing asserts that a panic report written then holds none of them.
- **Copy that is not true yet** (passkey, secure enclave) is listed in `window/status.md`; unchanged.
- **Rule 3 breach, fixed with this review:** the onboarding view ran the system's name program and waited for it while being built, on the foreground thread.
- **`starts_at_login()`** is a file check on the foreground thread when onboarding is built. One `stat`; left.
- **`off_thread`** starts an OS thread per call (terms, finish). Fine at this rate; it exists because the background pool is busy drawing frames.

### 2.4 Model management

- **The engine owns downloads**; the window follows a stream and can drop it without stopping the download. `install.rs` attaches to a running one. Good.
- **The loaded-app cap** (`apps::loaded_cap`: 2, 4, none) is keyed on the profile's name as a string; an unknown name gets 4. A profile the engine adds later is silently "middle".
- **`installed()`** treats every state except not-installed and downloading as installed, so a state added later (a failed or partial file) reads as installed.

### 2.5 Performance

- **First frame (budget 400 ms, to measure).** The waited program runs before the window opens are the largest fixed cost under the window's control: the version program for problem reports, then up to three service manager runs. Neither result is needed to draw.
- **29.8 MB of 3D models are compiled into each architecture's slice**, 18.5 MB of them the 22 Mac enclosure files of which one is ever shown. In the universal app that is about 60 MB of a bundle that was 106 MB at Milestone 0. `window/status.md` (27 Nov) already notes that `Resources` would hold them once.
- **Onboarding draws ahead on every core**, by design, while the engine is starting PostgreSQL on the same four cores. To measure: engine time-to-healthy during onboarding against a plain start.
- **The report sender** builds a runtime at launch and reads the system's root certificates on every attempt. Small; could wait for the first send.
- **Idle memory (budget 150 MB) and tab switch** have no check in `cargo xtask report`.

### 2.6 Security

- **The Capsule folder is made user-only**; the login agent's file is rendered with its paths escaped; an app id is checked before it becomes a file name.
- **Fixed with this review: the report sender's address check.** `http://127.0.0.1:80@other.host/` passed as "this Mac", because the host was read up to the last colon. The request, with the bearer key, would have gone to the other host in plain HTTP. An address with a name before `@` is now refused.
- **Run-time variables steer a release build.** `ISONOMIC_REPORTS_URL` redirects reports (the compiled key is not sent to it, which is right), `ISONOMIC_SELF_CHECK` drives the window with no login agent, `ISONOMIC_SETTINGS` opens an unfinished screen, `ISONOMIC_ENGINE_BIN` names the program started as the engine. All need the person's own environment, so none crosses a boundary today; they should be listed in `security/` and the check-only ones compiled out of a release.
- **The compiled reports key** is in every copy of the app. It can limit abuse at the receiver; it is not a secret.
- **Deep links.** Any page or program can send `isonomic://…`: the window comes forward, the app is built and granted its token, and the link is handed over, also behind onboarding. A link no app opens is written whole to the window log, which a problem report can quote. Links waiting for an app are kept without a limit.
- **`security/status.md` was last written on 14 Nov** and covers none of the above.

### 2.7 Testability

- **Strong.** About 200 tests (204 passed on 4 Dec); scripted backends for every seam; a pure `LinkConfig::resolve`; a recorded service manager; the SDK's in-memory engine; `contain` tests for an app that panics.
- **Gaps.** No test builds `main.rs`'s wiring (which flow opens, what is mounted in a safe start): it is one closure of about 250 lines. The app people see first (onboarding over the real engine) has no end-to-end check. Budgets are not asserted.
- **Cost.** `shell` has 16 test programs and `bin` one, each linking the whole interface library. The dev profile already drops debug info because CI's disk filled.

## 3. Optimizations, ranked

Impact and effort are H, M or L. "Mac" means it needs a timing or a look on the Intel Mac.

| # | Change | Impact | Effort | State |
| --- | --- | --- | --- | --- |
| 1 | Keep the system's name program off the foreground thread (Rule 3) | M | L | Done here |
| 2 | Refuse a report address with a name before `@` | M | L | Done here |
| 3 | Start the window before the version program and the login agent's sync; do both on a thread, the agent before the link's first launch | H | L | Issue. Mac: first frame before and after |
| 4 | Ship the 3D models once in `Resources`, read only this Mac's | H (about 60 MB) | M | Issue. Changes the bundle |
| 5 | One first-time flow: retire first run, or drive onboarding from the self-check | H (the check then covers what people see) | M | Issue |
| 6 | Single instance: the lock and the forwarded arguments the spec has | M | M | Issue |
| 7 | Split onboarding and its 3D out of `shell` into their own crate | M (build and test time, a clear boundary) | M | Issue |
| 8 | One test program for `shell` (the two picture tests stay apart) | M (CI minutes and disk) | L | Issue |
| 9 | Save the window size once the bounds settle, in order, by rename | L | L | Done here (6 Dec) |
| 10 | Run the launcher on a blocking thread, not the link's worker | L | L | Issue |
| 11 | Deep links: log the target, not the link; hold them until setup ends; cap the waiting list | M | L | Logging and the cap done here (6 Dec). Issue: hold them until setup ends |
| 12 | Compile the self-check and `ISONOMIC_SETTINGS` out of a release; list the rest in `security/` | M | M | Issue |
| 13 | Clear the recovery words after `kit_saved`; test that a report written then holds none | M | L | Issue |
| 14 | Move the stray durations into `ui`'s tokens (Rule 2) | L | L | Issue |
| 15 | Match model states and profile names exhaustively, so a new one is a compile error or a stated default | L | L | Issue. Needs the SDK's enums |
| 16 | Add idle memory and tab switch to `cargo xtask report` | M | M | Issue. Mac |
| 17 | Make the report sender's runtime and root certificates on first send | L | L | Issue |
| 18 | Settings, window size and markers into the engine, as the spec has | M | H | Waits on the SDK |
| 19 | Bring `security/status.md` and the stale sentences in `window/spec.md` and `shell/src/lib.rs` up to date | L | L | Issue |

Order to take them: 3, 5, 4, then 6 and 11 together (both are about what arrives from outside), then the small ones.

## 4. What changed with this review

- `crates/shell/src/onboarding/device.rs` (new): the Mac's name, read on a background task; the view shows "This Mac" until it arrives. Test: `a_name_is_trimmed_and_a_missing_one_is_this_mac`.
- `crates/reports/src/send.rs`: `allowed` refuses an empty host and any address with `@` before the path. Test: `only_https_or_this_macs_loopback_is_a_destination`, with three such addresses and the bracketed loopback.

Second pass, 6 Dec:

- `bin/isonomic-desktop/src/window_size.rs`: `Keeper`, one thread that writes the newest size once a resize has settled, by rename. Tests: `a_drag_keeps_its_last_size_and_leaves_no_half_written_file`, `a_size_is_written_once_the_resize_settles`.
- `crates/shell/src/apps.rs`: `link_label` (what the log may say of a link) and a cap of 8 on waiting links. Tests: `the_log_names_the_app_a_link_asks_for_and_nothing_else`, `waiting_links_have_an_end_and_the_newest_stay`.

Findings 2.2 (window size) and 2.6 (the link written whole to the log, the list without a limit) describe `main` d37965a, before these.

## 5. Not checked

- Anything on macOS: first frame, memory, the bundle's size today, the menu bar item, the passkey calls.
- The engine, the SDK, Chat and Isonomic UI beyond the calls this repo makes to them.
- The window against the real engine (`cargo xtask e2e`).
