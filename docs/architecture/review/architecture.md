# Isonomic Desktop: architecture review and optimization plan

Date: 6 December 2026 (third pass; first pass 5 December). Reviewed: `isonomic-desktop` at `main` d37965a plus the review branch. Pins: SDK `acacbbb`, Chat `8893743`.

Sources: `CLAUDE.md`, `docs/architecture/` (every area's `spec.md` and `status.md`), `docs/PROGRESS.md`, the source of all seven workspace members, the CI workflow, `packaging/`, and the SDK's client and `proto` crates where the window calls them.

Limits of this review, stated up front:
- Read and tested on Linux arm64 only. Nothing was timed or looked at on the Intel Mac: first frame, idle memory, bundle size today, the menu bar item and the passkey calls are all "to measure".
- The engine, the SDK, Chat and Isonomic UI were read only at the calls this repo makes.
- The window was not run against the real engine (`cargo xtask e2e`).
- This file is written in the form of this repo's other architecture reviews, to be copied to `desktop/architecture.md` in `isonomic-research` (see `status.md`).

## 1. Current architecture

**Purpose.** One installed product, two programs: the window (this repo) and the engine. They share one local socket and one interface, the SDK. First-party apps are crates compiled into the window and shown as tabs.

**Workspace.**

| Member | Holds | Lines (src) |
|---|---|---|
| `bin/isonomic-desktop` | wiring, problem reports at launch, the self-check | 3.5k (2.6k the self-check) |
| `crates/shell` | rail, tabs, Home, logs, Settings, onboarding, first run, menu bar | 15.1k (8.1k onboarding) |
| `crates/engine-link` | socket, starting the engine, login agent, settings files | 1.0k |
| `crates/reports` | window log, panic hook, watchdog, kept reports, HTTPS sender | 1.2k |
| `crates/device3d` | processor-drawn 3D for onboarding | 1.2k |
| `crates/ui` | re-export of the component library; tokens, logo, motion | 1.1k |
| `xtask` | bundle, report, gate, self-check, release | 3.3k |

**Dependencies point one way.** `bin` → `shell` → `ui`; `bin` → `engine-link` → SDK client. `shell` does not depend on `engine-link`: it is given a `Client`, a live watch and small traits (`LogSource`, `ModelSource`, `LoginToggle`, `Backend`, `Workspace`, `Setup`). Every view is driven in tests by a scripted implementation of those. This seam is the best thing in the design.

**Threads.** The interface's foreground thread and its background pool; one Tokio worker for the link; one for the report sender when a destination is set; a settings writer; a window-size writer; the watchdog; one waiting thread per engine the window spawned.

**Launch path, on the main thread before the first frame.** Resolve the link; create the Capsule folder (user-only); start problem reports (launch counter, prune kept reports); sync the login agent (one to three waited runs of the system's service manager); read every app's settings; read the window size; start the link. Then the event loop opens onboarding (Capsule not set up) or the app's window.

**Engine link.** One multiplexed client that reconnects on its own. A failed connect asks the launcher, at most every 10 s, to start the engine: through the login agent when the app is in a bundle, else by spawning the binary in its own process group with its standard error kept. Views follow watches and streams; nothing polls.

**Apps.** A tab builds its app on first open: the shell asks the engine for the app's token from its manifest, scopes a client to it and hands that over. The hardware profile caps how many apps stay loaded. A panic inside an app's call is contained and reported against that app.

**State the window writes itself**, until the engine stores settings: `settings/apps/*.json`, `settings/window.json`, the set-up marker, the start-at-login marker.

**Checks.** About 210 tests on Linux; 16 test programs in `shell`. Required in CI: fmt, clippy, test on Linux, and file sizes and names. macOS runs after merge.

## 2. Findings, ranked by impact

### F1. Testability: the first-time flow people see has no end-to-end check

Evidence:
- `main.rs` opens onboarding when the Capsule is not set up and no check is running, and first run only when a check is running. The self-check (2.6k lines) therefore proves a flow no person sees.
- Onboarding (8.1k lines) is tested against a scripted backend only. Nothing drives it over the real engine or the SDK's in-memory one end to end.
- The wiring that decides which flow opens, and what is mounted in a safe start, is one closure of about 250 lines in `main.rs` that no test builds.
- `downloads.rs` (first run) and `workspace/` (onboarding, Settings) both wrap the engine's model calls, each with its own error wording.

Impact: the most likely place for a release to break (a new person's first five minutes) is the least checked, and two flows are kept alive for one purpose.

Fix:
1. Drive onboarding from the self-check by its element ids, then retire first run and `downloads.rs`.
2. Move the choice of flow and of what is mounted into a pure function (`state`, `check`, `safe`, `translocated` in; a plan out) and test it. This also brings `main.rs` (19.8 KB) off the 20 KB limit.

### F2. Performance: programs are run and waited for before the window opens

Evidence:
- Problem reports ran the system's version program and waited (fixed here, see section 4).
- `agent.sync()` runs before the link starts: a file compare, then one to three runs of the service manager, each waited for. Its result is only logged.
- Neither is needed to draw. The first-frame budget is 400 ms on the Intel Mac and has never been measured with a login agent present.

Impact: a fixed cost on every launch of an installed app, on the slowest supported Mac.

Fix:
1. Run `sync` on a thread started before the link. The launcher must wait for it before its first `kickstart`, or the first launch after an update spawns the engine outside the agent. Two readers depend on its result and need the same wait: the menu's Start at Login tick and onboarding's switch (both read whether the agent's file exists).
2. Measure first frame before and after on the Intel Mac and add the figure to `cargo xtask report`.

### F3. Size and speed of the shipped binary

Evidence:
- 30 MB of 3D models are compiled into each architecture's slice (`assets/onboarding`), 18.5 MB of them the 22 Mac enclosure files, of which one is ever shown. In the universal app that is about 60 MB of a bundle that was 106 MB at Milestone 0.
- The workspace has no `[profile.release]`. The shipped window is built with the defaults: no link-time optimization, 16 code generation units. `xtask bundle` passes `--release` and nothing else.
- Onboarding draws its 3D on the processor, a frame at a time, on every core, while the engine starts the database on the same four cores.

Impact: download size, and frame time in the one flow that is processor-bound.

Fix:
1. Ship the models once in `Contents/Resources` and read only this Mac's enclosure.
2. Add a release profile (thin link-time optimization, one code generation unit, symbols kept: the panic hook blames an app by function name, and `contain` needs unwinding, so no abort on panic and no symbol stripping). Measure size, frame time and macOS build minutes before keeping it: the CI budget is fixed.
3. Measure the engine's time to healthy during onboarding against a plain start; cap onboarding's drawing threads if it suffers.

### F4. Reliability: there is no single instance

Evidence: the spec has a lock beside the socket and a second launch that forwards its arguments. Neither exists. The binary run directly, or a forced new instance, gets its own status item, its own settings writer and its own window-size writer.

Impact: two windows overwrite each other's files, last one wins; a deep link given as an argument opens a second window instead of reaching the first.

Fix: take the lock in `engine-link` before anything is written; on failure forward the arguments over the lock's socket and exit 0.

### F5. Security: what arrives from outside reaches an app with little in between

Evidence:
- Any page or program can send `isonomic://…`. The window comes forward, the named app is built and granted its token, and the link is handed over, also while onboarding is in front.
- Fixed here and in the second pass: the link is no longer written whole to the log, waiting links are capped at 8, and a link over 4096 bytes names no app.
- A panic's message goes into a problem report as written. Paths under the home folder are shortened; nothing else is.

Impact: an app can be driven before the person has an ID, and whatever an app does with a link's path is reachable from a web page.

Fix:
1. Hold links until setup has ended.
2. State in the app platform that a link is untrusted input, and that an app must ask before a link changes or sends anything.
3. Keep panic messages free of values: a lint or review rule for `expect` and `panic!` that format data.

### F6. Security: a release build can be steered from its environment

Evidence:
- `ISONOMIC_REPORTS_URL` redirects reports (the compiled key is not sent there, which is right). `ISONOMIC_SELF_CHECK` drives the window with no login agent. `ISONOMIC_SETTINGS` opens an unfinished screen. `ISONOMIC_ENGINE_BIN` names the program started as the engine.
- The entitlements turn library validation off for the engine and the app until every bundled library carries the release's signature.
- The compiled reports key is in every copy of the app.

Impact: none crosses a boundary today, since all need the person's own environment. Together they are the list an attacker with a foothold would use to persist, and none is written down in `security/`.

Fix: compile the check-only variables out of a release; honour `ISONOMIC_ENGINE_BIN` only outside a bundle; sign every bundled library and drop the entitlement; treat the reports key as a rate limit, not a secret. `security/status.md` now lists all four (this pass).

### F7. Identity: the recovery words stay in the window's memory

Evidence:
- The window never makes or holds a key. The ID, the kit and "kit saved" are engine calls. The words arrive in the SDK's wrapper, which prints as redacted, and are never logged.
- They are kept in the view, with what the person types back as plain strings, until onboarding closes. They are not cleared after `kit_saved`.
- The kit file was written readable by every account on the Mac (fixed here).
- Copy that is not true yet (passkey, secure enclave) is listed in `window/status.md`.

Impact: low while the wrapper is used everywhere; the typed copies are the weak point.

Fix: clear the kit and the typed words once the engine has confirmed; compare through the wrapper; add a test that a report written during the confirm step holds none of the words.

### F8. Module boundaries: `shell` is five crates in one

Evidence:
- The spec lists `shell`, `home`, `catalog`, `activity`, `settings`. Built: one crate of 15.1k lines.
- An edit to an onboarding screen recompiles Home, logs, Settings and the rail, and relinks all 16 of `shell`'s test programs, each against the whole interface library. The dev profile already drops debug info because CI's disk filled.
- `shell/src/lib.rs` (19.9 KB) and `main.rs` (19.8 KB) sit at the 20 KB limit.
- `shell` says it "never touches a process, a socket or a path". It runs two system programs, writes the kit file and reads `HOME`.
- Rule 1 holds: no crate but `ui` names the component library.

Impact: build and CI time, and the next feature in either large file has to split it first.

Fix: move onboarding with `device3d` into its own crate behind the `Backend` trait; fold `shell`'s test programs into one (the two picture tests stay apart); correct the sentence in `lib.rs`.

### F9. State the spec puts in the engine is in files the window writes

Evidence: section 1, last paragraph. These files are why `engine-link` knows paths inside the Capsule, and why F4 loses data.

Fix: waits on the SDK (settings calls). Until then the writes are atomic and ordered (window size fixed in the second pass).

### F10. Performance budgets are not asserted

Evidence: idle memory (150 MB) and tab switch have no check in `cargo xtask report`; first frame is reported, not gated.

Fix: add both to the report and fail the gate past the budget.

### F11. Model management defaults are silent

Evidence:
- The engine owns downloads; the window follows a stream and can drop it without stopping the download. Good.
- `apps::loaded_cap` is keyed on the profile's name as a string; an unknown name gets 4.
- `installed()` treats every state except not-installed and downloading as installed, so a failed or partial state added later reads as installed.

Fix: match the SDK's enums exhaustively, so a new state is a compile error or a stated default.

### F12. Engine link: the launcher blocks the link's only worker

Evidence: `launching_connector` calls `launch()` inside the async attempt: up to three waited runs of the service manager on the one Tokio worker. Nothing else uses the link then, so the cost is a slower first connect.

Fix: run it with `spawn_blocking`. Do it together with F2 step 1.

### Smaller items

- **Rule 2.** Durations declared outside `ui`'s tokens: onboarding's frame gap and 30 ms wait, `WAIT` and `SAID` in `onboarding/calls.rs`, `WAIT` in `terms.rs`, `QUIT_WAIT` in `lifecycle.rs`, the one-second beat in `main.rs`.
- **The report sender** builds its runtime at launch and reads the root certificates on every attempt. Both could wait for the first send.
- **`off_thread`** starts a thread per call (terms, finish). Fine at this rate.
- **The Capsule folder** is made user-only when created; an existing one is not checked.
- **Stale sentences:** `window/spec.md` calls `ui` "one line"; it also holds tokens, the logo and motion, which is the right place for them.

## 3. Action plan

In order. Impact and effort are H, M or L. "Mac" means it needs a timing or a look on the Intel Mac.

| # | Step | Finding | Impact | Effort | State |
|---|---|---|---|---|---|
| 1 | Login agent's sync off the launch path, launcher on a blocking thread | F2, F12 | H | M | Issue. Mac |
| 2 | Drive onboarding from the self-check; retire first run; pure launch plan | F1 | H | M | Issue |
| 3 | Models once in `Resources`; release profile | F3 | H | M | Issue. Mac |
| 4 | Single instance | F4 | M | M | Issue |
| 5 | Hold links until setup ends; link rule in the app platform | F5 | M | L | Issue (SDK request for the rule) |
| 6 | Compile check-only variables out of a release; sign bundled libraries | F6 | M | M | Issue |
| 7 | Clear the words after `kit_saved`, with a report test | F7 | M | L | Issue |
| 8 | Onboarding into its own crate; one test program for `shell` | F8 | M | M | Issue |
| 9 | Idle memory and tab switch in the report, gated | F10 | M | M | Issue. Mac |
| 10 | Exhaustive matches on model states and profiles | F11 | L | L | Issue. Needs the SDK's enums |
| 11 | Durations into tokens; sender made on first send; stale sentences | Smaller | L | L | Issue |
| 12 | Settings, window size and markers into the engine | F9 | M | H | Waits on the SDK |

Expected effect: step 1 removes every waited program from the launch path; step 2 puts the flow every new person meets under the release check and deletes about 1.5k lines; step 3 takes roughly 60 MB off the universal app; steps 4 to 7 close what reaches the window from outside it.

## 4. Done with this review

Each with a test, in this repo's pull request:

| Pass | Change | Where | Test |
|---|---|---|---|
| 1 | The Mac's name is read off the foreground thread (Rule 3) | `shell/src/onboarding/device.rs` | `a_name_is_trimmed_and_a_missing_one_is_this_mac` |
| 1 | A report address with a name before `@` is refused | `reports/src/send.rs` | `only_https_or_this_macs_loopback_is_a_destination` |
| 2 | The window size is written once a resize settles, in order, by rename | `bin/…/window_size.rs` | `a_drag_keeps_its_last_size_and_leaves_no_half_written_file`, `a_size_is_written_once_the_resize_settles` |
| 2 | A link no app opens is not written to the log; waiting links capped at 8 | `shell/src/apps.rs` | `the_log_names_the_app_a_link_asks_for_and_nothing_else`, `waiting_links_have_an_end_and_the_newest_stay` |
| 3 | The system's version is read on its own thread, not before the window (F2) | `bin/…/problems.rs` | `the_systems_version_arrives_later_and_nothing_waits_for_it` |
| 3 | The kit file is written for its owner only (F7) | `shell/src/onboarding/calls.rs` | `the_kit_file_is_whole_and_only_its_owner_reads_it` |
| 3 | A link over 4096 bytes names no app (F5) | `shell/src/apps.rs` | `a_link_past_the_longest_names_no_app` |

Findings above describe `main` d37965a where a row here has since changed it.
