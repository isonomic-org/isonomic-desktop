# Progress

Where the window stands. Detail lives in each area's `status.md` under `docs/architecture/`; this page is the summary, newest state only.

## Built

| Area | What works | Where |
| --- | --- | --- |
| Engine link | Starts the engine when nothing listens, connects, supervises it, shows its status, live view and logs, stops it in order on Quit | `crates/engine-link`, `docs/architecture/window/` |
| Onboarding | Terms, Isonomic ID, recovery kit export, recovering an account from a saved kit and its words, the Mac it runs on shown in 3D, model choice and first download, first Chat answer | `crates/shell/src/first_run/`, `crates/shell/src/onboarding/`, `crates/device3d`, `docs/architecture/data-identity-backups/` |
| Models | The catalogue with fit labels, downloads with progress and cancel (the engine checks each checksum), removal | `crates/shell/src/workspace/engine.rs`, `crates/shell/src/downloads.rs` |
| Apps | The rail of app icons; Chat runs as an app with its own grant and context; an app gets the person's token for an approval only while the person acts in it | `crates/shell/src/apps.rs` |
| Search | A field on Home that asks every loaded app and opens a hit in its app | `crates/shell/src/search.rs` |
| Connectors | The connector catalogue: custom tool servers, browser sign-in rows, token rows | `crates/shell/src/connectors/` |
| Settings | Pages and dialogs drawn, on sample data except the recovery kit's row (the engine's kit status), offered only when `ISONOMIC_SETTINGS` is set (see Next) | `crates/shell/src/settings/`, `docs/architecture/settings/` |
| Problem reports | Crash, panic and hang reports kept on this computer; when the window has a reports address (`ISONOMIC_REPORTS_URL`, compiled into release builds) it sends them as the person's setting says: ask, send automatically or never; with no address nothing is sent | `crates/reports` |
| In-app updates | A signed feed read from one server, a background download, verification, a relaunch into the new version; off until a release build carries the feed's address and key | `crates/updates`, `docs/architecture/updates/` |
| Packaging | The Mac disk image (Intel and Apple Silicon), Linux and Windows archives, built in CI and kept private until a release is published. Without signing settings the Mac app is signed ad hoc and the others are unsigned | `xtask`, `packaging/ci/`, `docs/architecture/packaging/` |

## Verified

Both suites below have run only on Linux arm64, and both predate the current pins: the latest runs used the engine at 3d4d6ae, and the catalogue results in the feature coverage come from an earlier run on 773817d. The Milestone 0 gate and the first universal disk image were checked on the Intel Mac (`docs/architecture/plan/status.md`, `docs/architecture/packaging/history.md`).

- **Feature tests against the real engine** (`docs/architecture/verification/feature-coverage.md`): 221 checks, 213 pass, 8 known with their issues (one of them #99), none fail.
- **The window against the whole real stack** (`docs/architecture/verification/full-stack.md`, results in `history-4.md`): services and onboarding to Chat all pass; 25 of 36 catalogue models pass, 3 fail with filed issues, 8 were not run for want of disk; the custom connector row passes end to end, browser sign-in rows reach their sign-in page, 4 rows fail with filed issues.
- **Not yet:** either suite on macOS, Windows or Linux x86-64; catalogue models that need 32 GB or more; connector rows that need a person to sign in or a real token; the window's self-checks since the checks were tightened.

## Pins

`SDK_REF`, `CHAT_REF` and `CAPSULE_REF` name the SDK, Chat and engine commits a build uses. `UI_REF` names the Isonomic UI commit; for now it is newer than the SDK's own pin, which it overrides, because the editor needs it. The engine at `CAPSULE_REF` must build on the same SDK commit as the window; the release preparation refuses a build where they differ.

## Next, in order

1. Finish the Capsule integration (#97): the manifest screen before an app is granted, Activity with approvals, Retry on a degraded service, Settings on the engine's data, and no window files inside the Capsule directory; and decide whether App catalog and Backups are in this version. Settings and the files wait on a settings interface in the SDK and the engine; the manifest screen and Activity wait on the engine serving `permissions.*`, and Retry on it serving `system.retry`.
2. Use only Isonomic UI components (#96).
3. The window's self-check where the window cannot be drawn to an image (#100).
4. The first release with in-app updates on. Release builds already read `ISONOMIC_UPDATE_URL` and `ISONOMIC_UPDATE_KEY` from the repository's variables; updates turn on once those are set (`docs/architecture/packaging/status.md`).
