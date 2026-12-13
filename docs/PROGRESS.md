# Progress

Where the window stands: a summary, newest state only.

## Built

| Area | What works | Where |
| --- | --- | --- |
| Engine link | Starts the engine when nothing listens, connects, supervises it, shows its status, live view and logs, stops it in order on Quit | `crates/engine-link` |
| Onboarding | Terms, Isonomic ID, recovery kit export, recovering an account from a saved kit and its words, the Mac it runs on shown in 3D, model choice and first download, first Chat answer | `crates/shell/src/first_run/`, `crates/shell/src/onboarding/`, `crates/device3d` |
| Models | The catalogue with fit labels, downloads with progress and cancel (the engine checks each checksum), removal | `crates/shell/src/workspace/engine.rs`, `crates/shell/src/downloads.rs` |
| Apps | The rail of app icons; Chat runs as an app with its own grant and context; an app gets the person's token for an approval only while the person acts in it. Before an app is first let in, its tab shows what its manifest asks for (models, its own conversations and each tool kit, its data, files, linked accounts, sites) with Allow and Not now; nothing reaches the engine until the person allows it. The yes is kept with the window's settings, and the screen comes back only when an app asks for more. A self-check goes straight in | `crates/shell/src/apps/` |
| Activity | A rail tab listing, for every app that runs assistant conversations, the approvals waiting for the person (allowed or denied there, with a token the window mints as the person presses), its tool kits (turned on or off there), the approvals the person chose to remember (each can be ended) and how many folders are linked. Read from the engine when the tab opens, after every change and on Refresh; an app never opened is said to hold nothing | `crates/shell/src/activity.rs`, `crates/shell/src/activity_view.rs` |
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

Both suites below have run only on Linux arm64, and both predate the current pins: the latest runs used the engine at 3d4d6ae, and the catalogue results of the feature tests come from an earlier run on 773817d. The Milestone 0 gate and the first universal disk image were checked on the Intel Mac.

- **Feature tests against the real engine**: 221 checks, 213 pass, 8 known with their issues, none fail. One of the 8, a payment connector row's endpoint (#99), is fixed since; not yet run again.
- **The window against the whole real stack**: services and onboarding to Chat all pass; 25 of 36 catalogue models pass, 3 fail with filed issues, 8 were not run for want of disk; the custom connector row passes end to end, browser sign-in rows reach their sign-in page, 4 rows fail with filed issues (one of them #99, fixed since).
- **Not yet:** either suite on macOS, Windows or Linux x86-64; catalogue models that need 32 GB or more; connector rows that need a person to sign in or a real token; the window's self-checks since the checks were tightened.

## Pins

`SDK_REF`, `CHAT_REF` and `CAPSULE_REF` name the SDK, Chat and engine commits a build uses. `UI_REF` names the Isonomic UI commit; for now it is newer than the SDK's own pin, which it overrides, because Chat, the editor, Views and Grid need it. Views and Grid are taken at release tags in `Cargo.toml`, as the editor is. The engine at `CAPSULE_REF` must build on the same SDK commit as the window; the release preparation refuses a build where they differ.

## Next, in order

1. Finish the Capsule integration (#97): Retry on a degraded service, Settings on the engine's data, and no window files inside the Capsule directory (the manifest screen's kept answers among them); and decide whether App catalog and Backups are in this version. Settings and the files wait on a settings interface in the SDK and the engine (isonomic-sdk#122), and Retry on the engine serving `system.retry`. Activity's remembered approvals are checked only against the in-memory engine, which lists none; they need a run against the real engine.
2. Use only Isonomic UI components (#96). Done: onboarding reads its colours from the theme, so it follows the dark appearance too; the mark is the library's `IsonomicMark` and "Start new account" its `CallToAction`; a test fails on a colour literal, pixel text size or hand-made press cursor outside the `ui` crate. Left: Settings built from the library's settings layout, which waits on it gaining sidebar sections, sub-pages and dialogs (isonomic-ui#544); onboarding's text sizes moved to the library's text roles; `shell` reaching the library only through `ui`.
3. The window's self-check where the window cannot be drawn to an image (#100).
4. The first release with in-app updates on. Release builds already read `ISONOMIC_UPDATE_URL` and `ISONOMIC_UPDATE_KEY` from the repository's variables; updates turn on once those are set.
