# Progress

Where the window stands. Detail lives in each area's `status.md` under `docs/architecture/`; this page is the summary, newest state only.

## Built

| Area | What works | Where |
| --- | --- | --- |
| Engine link | Starts the engine when nothing listens, connects, supervises it, shows its status, live view and logs, stops it in order on Quit | `crates/engine-link`, `docs/architecture/window/` |
| Onboarding | Terms, Isonomic ID, recovery kit export, model choice and first download, first Chat answer | `crates/shell`, `docs/architecture/data-identity-backups/` |
| Models | The catalogue with fit labels, downloads with progress, cancel and checksum, removal | `crates/shell/src/workspace/engine.rs` |
| Apps | The rail of app icons; Chat runs as an app on its own context | `crates/shell/src/apps.rs` |
| Connectors | The connector catalogue: custom tool servers, browser sign-in rows, token rows | `crates/shell` |
| Settings | Pages and dialogs drawn; still on sample data (see Next) | `crates/shell/src/settings/` |
| In-app updates | A signed feed read from one server, a background download, verification, a relaunch into the new version | `crates/updates`, `docs/architecture/updates/` |
| Packaging | The Mac disk image (Intel and Apple Silicon), Linux and Windows archives, built privately and published only on approval | `xtask`, `packaging/ci/`, `docs/architecture/packaging/` |

## Verified

- Feature tests against the real engine: 221 checks, 213 pass, 8 known with their issues, none fail (`docs/architecture/verification/feature-coverage.md`).
- The window against the whole real stack, with every catalogue model that fits the machine and the connector rows (`docs/architecture/verification/full-stack.md`).
- Not yet: catalogue models that need more than 31 GB of memory, connector rows that need a person to sign in or a real token.

## Pins

`SDK_REF`, `CHAT_REF` and `CAPSULE_REF` name the SDK, Chat and engine commits a build uses. The engine at `CAPSULE_REF` must build on the same SDK commit as the window; the release preparation refuses a build where they differ.

## Next, in order

1. Finish the Capsule integration (#97): user-action tokens for apps, the manifest screen before an app is granted, Activity with approvals, kit restore and status, Settings on the engine's data, and no window files inside the Capsule directory.
2. Use only Isonomic UI components (#96).
3. The window self-check where the window cannot be drawn to an image (#100).
4. The first release with in-app updates switched on (#94).
