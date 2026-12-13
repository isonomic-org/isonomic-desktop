# Progress

Where the window stands: a summary, newest state only.

## Built

| Area | What works | Where |
| --- | --- | --- |
| Engine link | Starts the engine when nothing listens, connects, supervises it, shows its status, live view and logs, stops it in order on Quit | `crates/engine-link` |
| Onboarding | Terms, Isonomic ID, recovery kit export, recovering an account from a saved kit and its words, the Mac it runs on shown in 3D, model choice and first download, first Chat answer | `crates/shell/src/first_run/`, `crates/shell/src/onboarding/`, `crates/device3d` |
| Models | The catalogue with fit labels, downloads with progress and cancel (the engine checks each checksum), removal | `crates/shell/src/workspace/engine.rs`, `crates/shell/src/downloads.rs` |
| Apps | The rail of app icons; Chat runs as an app with its own grant and context; an app gets the person's token for an approval only while the person acts in it | `crates/shell/src/apps/` |
| Linked folders | For an app whose manifest names the files kit, a bar under the app shows how many folders are linked (no count until the first list arrives, with a spinner while it is read) and opens them in a drawer: each folder with its path (and whether it can be reached now), "Link a folder…" through the system's folder picker, and Unlink. A folder is linked for reading and for changes that ask first (linking a read-only folder again widens it to that); the list is read from the engine on every open and after every change. Chat names the kit, so Chat has the bar; each "ask first" prompt is Chat's own | `crates/shell/src/folders.rs` |
| Search | A field on Home that asks every loaded app and opens a hit in its app | `crates/shell/src/search.rs` |
| Preview | A view document drawn live with Isonomic UI components in a Preview tab, in a frame the view cannot change. The view reaches nothing outside it: every request is refused and said under the view, only the clock is given; links in its text go to that refusal too, pictures are never loaded from an address, and its popups stay inside the frame; dialogs, questions and notices are refused. A new version or a find-and-replace edit keeps the state of what did not change. Shown today from a file or the bundled sample (`ISONOMIC_PREVIEW_VIEW`); Chat also draws views inline in its replies; the assistant's own views reach both once the engine's view tools write them | `crates/ui/src/preview.rs`, `crates/shell/src/preview.rs` |
| Data | A table of data in a Data tab, drawn with the grid: scrolling, selection, sorting, filtering, search and copy, read only (nothing the person does changes the data; what the grid refuses is said under the table). From 100,000 rows, sorting, filtering and grouping run off the window's thread, the rows shown stay until the new ones are in, and the status bar says "Updating rows…". Shown today from a comma- or tab-separated file or the bundled sample (`ISONOMIC_DATA_VIEW`), read off the foreground thread. The table frame is the ui crate's, so other surfaces can show tabular results the same way | `crates/ui/src/data_table.rs`, `crates/shell/src/data.rs` |
| Connectors | The connector catalogue: custom tool servers, browser sign-in rows, token rows | `crates/shell/src/connectors/` |
| Settings | Pages and dialogs drawn, on sample data except the recovery kit's row (the engine's kit status), offered only when `ISONOMIC_SETTINGS` is set (see Next) | `crates/shell/src/settings/` |
| Problem reports | Crash, panic and hang reports kept on this computer; when the window has a reports address (`ISONOMIC_REPORTS_URL`, compiled into release builds) it sends them as the person's setting says: ask, send automatically or never; with no address nothing is sent | `crates/reports` |
| In-app updates | A signed feed read from one server, a background download, verification, a relaunch into the new version; off until a release build carries the feed's address and key | `crates/updates` |
| Packaging | The Mac disk image (Intel and Apple Silicon), Linux and Windows archives, built in CI and kept private until a release is published. Without signing settings the Mac app is signed ad hoc and the others are unsigned | `xtask`, `packaging/ci/` |

## Verified

Both suites below have run only on Linux arm64, on the current pins (the engine at 97dbf0b). The Milestone 0 gate and the first universal disk image were checked on the Intel Mac.

- **Feature tests against the real engine**: all 216 checks pass, the SDK's conformance checks and the connector rows on the internet included; none is known to fail. Those 216 choose no catalogue entry; the entries below were run in the models suite on its own. The conformance checks install the smallest embeddings model first, as they need one. Five catalogue entries were run: two chat models, a reasoning one among them, pass download, answer, Chat turn, Stop, Continue and removal; the embeddings model downloads and embeds; a third chat model passes up to its Chat turn (the run was stopped there); the smallest chat model answers the Chat turn's sum wrongly, which the models suite lists as known, by model id. A Chat turn once did not start on one entry and passed when run again.
- **The window against the whole real stack**: services, onboarding to Chat and memory across a restart all pass; the custom connector row passes end to end, and every other row installs or reaches its sign-in page. A long-term memory store outside a conversation is not in the engine yet. The catalogue suite was not run again.
- **Not yet:** either suite on macOS, Windows or Linux x86-64; the whole catalogue on the current engine, and models that need 32 GB or more; connector rows that need a person to sign in or a real token; the window's self-checks since the checks were tightened.

## Pins

`SDK_REF`, `CHAT_REF` and `CAPSULE_REF` name the SDK, Chat and engine commits a build uses. `UI_REF` names the Isonomic UI commit; for now it is newer than the SDK's own pin, which it overrides, because Chat, the editor, Views and Grid need it. Views and Grid are taken at release tags in `Cargo.toml`, as the editor is. The engine at `CAPSULE_REF` must build on the same SDK commit as the window; the release preparation refuses a build where they differ. The editor stays at the release Chat builds on (rc.9) until Chat moves to a newer one.

## Next, in order

1. Finish the Capsule integration (#97): the manifest screen before an app is granted, Activity with approvals, Retry on a degraded service, Settings on the engine's data, and no window files inside the Capsule directory; and decide whether App catalog and Backups are in this version. Settings and the files wait on a settings interface in the SDK and the engine. The engine now serves `permissions.*` and `system.retry` (the feature tests check both), so the manifest screen and Activity wait only on the window, and the logs view's Retry reaches the engine.
2. Use only Isonomic UI components (#96).
3. The window's self-check where the window cannot be drawn to an image (#100).
4. The first release with in-app updates on. Release builds already read `ISONOMIC_UPDATE_URL` and `ISONOMIC_UPDATE_KEY` from the repository's variables; updates turn on once those are set.
