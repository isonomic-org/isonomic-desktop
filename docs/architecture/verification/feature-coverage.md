# Feature coverage against the real engine

The window's features, run end to end through the SDK against the real engine: its bundled services, the model library's whole catalogue, and every row of the connector table. Measured on 2026-12-07. The newest entry in [status.md](status.md) summarises it.

## What ran

- **Machine:** Linux arm64, 8 cores, 31 GB of memory, no screen (a virtual display for the window), an ordinary user. Toolchain stable 1.100.1.
- **This repository:** main at b4b3b2e, with `isonomic-sdk` ff492ce (`SDK_REF`), `isonomic-chat` and `isonomic-ui` at their pins.
- **The engine:** `isonomic-capsule` main at 773817d, built with its own pins (SDK acacbbb, UI 6e0c4a5, `isonomic-inference` 6f71866, `isonomic-id` d39a507). A release build, except where noted.
- **Services:** the engine declares no Linux arm64 programs (isonomic-capsule#111), so its services folder was staged by hand from each project's own arm64 release: the database (sha256 equal to the release's published one), the vector store, the model server (release b12387), and the cache built from its pinned source.
- **Each run:** a new scratch Capsule (`"scratch": true`, keys kept in memory), the engine started by `engine-link` because nothing listened, and stopped by Quit.
- **The driver:** a scratch program outside this repository that calls the window's own crates: `engine_link::EngineLink`, `shell::workspace::engine::EngineWorkspace` (the Models page and the connector rows), `shell::onboarding::engine::EngineBackend` (onboarding), `shell::connectors::CONNECTORS`, and the SDK client with Chat's manifest. Then the window binary itself, through its self-check.

## Results

| Pass | Checks | Pass | Fail | Not run |
| --- | --- | --- | --- | --- |
| Window, engine link and services (core) | 28 | 27 | 1 | 0 |
| SDK conformance, the window's pin, real engine | 40 | 34 | 6 | 0 |
| Connector table | 66 | 65 | 1 | 2 rows |
| Model catalogue | 114 | 112 | 2 | 12 entries |
| The window binary's self-check | 12 | 11 | 1 | 0 |
| **Total** | **260** | **249** | **11** | |

249 of 260 checks pass (95.8 %). The window's own suite, `cargo test --all-features`, passes too: 232 tests, 1 ignored.

## Coverage

| Feature | Run here | How |
| --- | --- | --- |
| Engine link: start, connect, start again after a crash | yes | core |
| Services: the database and the cache healthy; status | yes | core |
| The problems view | yes | core |
| The logs view: lines; Retry | yes (Retry fails) | core |
| Quit stops the engine and every service | yes | core, self-check |
| First run: profile, recommended model, model download | yes | core, self-check |
| Onboarding: the ID, the recovery kit, kit saved | yes | core, self-check |
| The app host: grant, SQL, live queries, blobs, events, sessions, refusals | yes | core, conformance |
| Chat: reply, stop, continue, sidebar and next-chat keys, links | yes | self-check |
| The Models page: catalogue, download, remove | yes | models |
| Local models: every catalogue entry that fits | 24 of 36 entries | models |
| Connections: connect, sign-in page, tools, disconnect | 34 of 36 rows | connectors |
| Permissions on the wire | yes (the engine lacks them) | conformance |
| Signing in to a connector in the browser, to the end | no | needs the provider accounts |
| A token connector with a real token, other than row 1 | no | needs the tokens |
| macOS only: menu bar, start at login, the keychain, screenshots | no | needs a Mac |
| The Settings window by hand | no | unit tests only |
| Problem reports sent to the receiver | no | needs the receiver |

13 of the 18 features ran end to end: 72 %. By item: 24 of 36 catalogue entries (67 %), 34 of 36 connector rows (94 %).

## Core: the window, the engine link and the services

27 of 28 pass. In order: the link starts the engine when nothing listens (0.6 s) and connects. The database and the cache come up healthy (0.7 s). Status lists them, with a cold start of 57 ms; the vector store is on the lazy tier and is left out of status until first used, as the engine documents. No problem is reported. The profile, the recommended model, and the logs of both services are read.

Onboarding through `EngineBackend`: the ID is made once (a second call keeps it), the recovery kit has 24 words and a document, and kit saved is recorded. Chat's manifest is granted. Under its token: a table in its schema is written and read, and a live query sees a new row. Another schema is refused, as is the models interface for an app without the capability. A 300 KB blob round-trips and is deleted. An event reaches its subscriber. Presets are listed, and a session is made, renamed, opened and archived.

The Models page's catalogue lists 36 entries, 24 fitting this machine, and the connection list starts empty. The engine is then killed with `SIGKILL`: the link starts it again and the database is healthy within 11.1 s, with the same ID and Chat's rows still there. Quit then stops the engine and every service, and nothing is left running.

- **Fail:** Retry in the logs view. `system.retry` answers `unknown_method` ("this engine does not serve system.retry yet"): isonomic-capsule#112.

## SDK conformance

The SDK's conformance crate at the window's pin (ff492ce), run on the real engine's socket with the database running: 34 of 40 pass.

- **Five fail** (`tokens.shell_only`, `tokens.every_interface`, `permissions.shell_only`, `permissions.scoped`, `permissions.request_needs_person`): the engine pins SDK acacbbb, which predates the permissions calls, and answers them `unknown_method`. Tracked as isonomic-capsule#88.
- **One fails** (`agents.model_rules`): an app's preset whose title model is outside its manifest is answered `unknown_model` for the reply model, not `capability_denied`. The engine checks the manifest and the catalogue one model at a time. Filed as isonomic-capsule#114.

## Connector table

Each row of `crates/shell/src/connectors/table.rs` (rows numbered in the table's order) was connected through `EngineWorkspace::connect` with what its row asks for, then waited on until it settled. A ready connection's tools were listed. A connection that asks for sign-in had its sign-in started, and the page it opens was checked to be the provider's own `https://` page. Every connection was then disconnected and checked to be gone. 65 of 66 checks pass.

- **Row 1** (a token row), with a real read-only token: ready, 46 tools listed, disconnected.
- **Rows 2 to 5, 8 to 12, 14, 15 and 17** (browser sign-in): each asks to sign in, and sign-in opens the provider's authorisation page.
- **Rows 6, 7 and 13** (token rows), with a token that is not real: each settles at "needs sign-in", without hanging.
- **Row 19** (custom server), with a small local tool server started by command: ready, its 2 tools listed.
- **Rows 20 to 23 and 25 to 36** (coming soon): no connect call is offered.
- **Fail, row 16:** its endpoint answers 404, so it never connects; the same host answers 401 with sign-in on a different path. isonomic-desktop#99.
- **Not run:** row 18, which reaches a server that a desktop app on the person's own computer runs (that app is not on this machine), and row 24, a coming-soon row of the same provider.

## Model catalogue

Every entry in the engine's `models.catalogue` (36, in its order) that it says fits this machine was downloaded through the Models page (`EngineWorkspace::download`) and checked listed as installed. A chat entry then answered one question through `models.stream`, with "Paris" required in the reply, and through a Chat session on that model, with "5" required. An embeddings entry embedded two texts. Each was then removed through the Models page and checked not installed. Downloads ran at 150 to 190 MB/s with the release engine; the first four entries ran on a debug engine (about 10 MB/s, from its unoptimised hashing).

| # | Kind | Size | Fits | Result |
| --- | --- | --- | --- | --- |
| 1 | embeddings | 0.1 GB | yes | pass; 768 dims |
| 2 | embeddings | 0.3 GB | yes | pass; 768 dims |
| 3 | embeddings | 0.6 GB | yes | pass; 1024 dims |
| 4 | embeddings | 2.3 GB | yes | pass; 2560 dims |
| 5 | embeddings | 0.3 GB | yes | pass; 768 dims |
| 6 | embeddings | 0.6 GB | yes | pass; 1024 dims |
| 7 | chat | 3.1 GB | yes | pass; reply 5.1 s, Chat turn 0.6 s |
| 8 | chat | 4.8 GB | yes | pass; reply 5.3 s, Chat turn 1.2 s |
| 9 | chat | 6.5 GB | yes | pass; reply 10.7 s, Chat turn 3.2 s |
| 10 | chat | 13.4 GB | no | not run: needs 32 GB |
| 11 | chat | 16.4 GB | no | not run: needs 32 GB |
| 12 | chat | 2.0 GB | yes | pass; reply 11.6 s, Chat turn 1.5 s |
| 13 | chat | 4.8 GB | yes | pass; reply 25.7 s, Chat turn 3.5 s |
| 14 | chat | 7.7 GB | yes | pass; reply 40.9 s, Chat turn 5.8 s |
| 15 | chat | 13.3 GB | no | not run: needs 32 GB |
| 16 | chat | 13.3 GB | no | not run: needs 32 GB |
| 17 | chat | 13.3 GB | no | not run: needs 32 GB |
| 18 | chat | 2.3 GB | yes | pass; reply 5.2 s, Chat turn 1.5 s |
| 19 | chat | 8.4 GB | yes | pass; reply 16.1 s, Chat turn 6.6 s |
| 20 | chat | 4.7 GB | yes | pass; reply 22.6 s, Chat turn 24.7 s (it reasons first) |
| 21 | chat | 11.3 GB | yes | pass; reply 12.1 s, Chat turn 2.9 s |
| 22 | chat | 2.1 GB | yes | pass; reply 5.4 s, Chat turn 1.7 s |
| 23 | chat | 5.0 GB | yes | pass; reply 11.0 s, Chat turn 4.1 s |
| 24 | chat | 16.5 GB | no | not run: needs 32 GB |
| 25 | chat | 1.8 GB | yes | pass; reply 5.9 s, Chat turn 1.4 s |
| 26 | chat | 17.1 GB | no | not run: needs 32 GB |
| 27 | chat | 4.2 GB | yes | **fail**: the model server exits loading it; isonomic-inference#56 |
| 28 | chat | 18.1 GB | no | not run: needs 32 GB |
| 29 | chat | 0.5 GB | yes | pass; reply 10.7 s (debug engine), Chat turn 6.6 s |
| 30 | chat | 1.2 GB | yes | pass; reply 5.5 s, Chat turn 0.9 s |
| 31 | chat | 2.8 GB | yes | pass; reply 5.4 s, Chat turn 1.8 s |
| 32 | chat | 5.3 GB | yes | pass; reply 10.8 s, Chat turn 3.9 s |
| 33 | chat | 15.7 GB | no | not run: needs 32 GB |
| 34 | chat | 20.8 GB | no | not run: needs 32 GB |
| 35 | chat | 17.7 GB | no | not run: needs 32 GB |
| 36 | chat | 17.3 GB | no | not run: needs 32 GB |

"Reply" is the whole `models.stream` answer, the model's load included; "Chat turn" is send to `turn.end` on the loaded model. The times are this machine's CPU and say nothing about the Intel Mac.

- **Entry 27:** the model file's built-in chat template uses a filter on a variable that is undefined without tools. With `--jinja`, the bundled server (b12387) cannot build a parser for it and exits, so `models.stream` answers `model_unavailable` and the Chat turn ends `failed`. It fails the same way when the server is started by hand on the file. isonomic-inference#56.
- **Not run:** the 12 entries the engine marks as needing 32 GB; this machine has 31.

## The window binary

The window itself (`cargo build -p isonomic-desktop`), on a virtual display, with `ISONOMIC_SELF_CHECK`, `ISONOMIC_SELF_CHECK_DOWNLOAD=1` and the release engine. It runs on a scratch Capsule:

- **Prompt check: PASS.** The engine connected at 0.47 s and the icons loaded. First run made the ID and downloaded its recommended model (2.8 GB) in 20 s. Then Chat mounted and the prompt was typed and sent: "2 + 3 equals 5.", first text 8.4 s, end 10.0 s. The second turn was stopped at its first text and continued (first text 0.6 s, end 2.0 s). `ctrl-.` and `ctrl-b` toggled the sidebar and `alt-down` opened the next chat.
- **Link check on the same Capsule: PASS.** No first run, `isonomic://chat/home` opened, Chat on screen and given the link. No engine, service or model process was left afterwards.
- **Fail: the check build.** With `--features check-build`, the self-check stops after first run, because its icon step needs the window rendered to an image, which this system cannot do. With `ISONOMIC_SELF_CHECK_FULL=1` it stops at the first screenshot. isonomic-desktop#100.

## Issues

- Filed by this run: isonomic-capsule#114, isonomic-inference#56, isonomic-desktop#100.
- Already open, seen again: isonomic-capsule#88, #111 and #112; isonomic-desktop#99.
