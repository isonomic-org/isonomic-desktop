# Feature coverage against the real engine

Every feature of the window, from the code and the specs, and how each is checked end to end against the real engine and its bundled services. The tests are in `crates/shell/tests/features/` and run with `cargo xtask features`; the newest entry in [status.md](status.md) gives the latest run.

## How it runs

- **The suite:** `cargo test -p shell --test features`, one test per area. Each test makes a new scratch Capsule (`"scratch": true`, the ID's keys kept in memory), starts the engine through `engine_link::EngineLink` because nothing listens, as the window does, and quits it at the end. Tests run one at a time.
- **Through the window's own code:** `engine-link` (start, reconnect, problems, settings), `shell::onboarding::engine::EngineBackend` (onboarding), `shell::workspace::engine::EngineWorkspace` (the Models page and the connection rows), `shell::connectors::CONNECTORS` (the connector table), `shell::downloads`; the SDK client for the app host and Chat's sessions; the SDK's conformance crate for the wire contract.
- **Skipped** unless `ISONOMIC_E2E_ENGINE` and `ISONOMIC_E2E_BUNDLE` are set, so `cargo test` in CI only builds it. `cargo xtask features` builds the engine from `../isonomic-capsule` for release, fetches or takes its services, and runs the suite.
- **More, by choice:** `ISONOMIC_E2E_MODELS` (`smallest`, `fits`, or catalogue numbers or ids, comma separated); `ISONOMIC_E2E_NETWORK=1` for the connector rows on the internet; `ISONOMIC_E2E_TOKEN_<KEY>` for a token row's real token; `ISONOMIC_E2E_LOGS=<dir>` keeps each Capsule's logs; `ISONOMIC_E2E_STRICT=1` fails on known failures too.
- **Each check prints one line:** `[area] check: PASS`, `FAIL`, `KNOWN` (fails, with its open issue named) or `SKIP` (and why). A FAIL fails the test.

## The features

"E2E" is covered end to end here against the real engine. "Views" is covered by the window's own view and unit tests against the SDK's testkit, with nothing of it reaching the engine. "No" is not covered, and why.

| # | Feature | Where in the code | Covered | Test |
| --- | --- | --- | --- | --- |
| 1 | The engine started when nothing listens, then connected | `engine-link` | E2E | `core` |
| 2 | Core services healthy; status with cold start; the hardware profile | `engine-link`, `home` | E2E | `core` |
| 3 | Home tab: each service's state | `home` | E2E (data), Views | `core` |
| 4 | Logs view: a service's last lines; an unknown service refused | `logs` | E2E | `core` |
| 5 | Logs view: Retry | `logs` | E2E, KNOWN | `core` (isonomic-capsule#112) |
| 6 | Problems: an engine that cannot start is reported in plain words | `engine-link::problems` | E2E | `core` |
| 7 | Engine crash: started again, the same ID, nothing lost | `engine-link` | E2E | `core` |
| 8 | Second launch joins the running engine | `engine-link` | E2E | `core` |
| 9 | Quit stops the engine and every service; nothing left running | `lifecycle` | E2E | `core` |
| 10 | Onboarding: the terms accepted and kept | `onboarding::engine` | E2E | `identity` |
| 11 | The Isonomic ID: made, the same when asked again, kept after a restart | `onboarding::engine`, `first_run` | E2E | `identity` |
| 12 | Recovery kit: 24 words, the document without the words, refused unless the person asked | `onboarding::kit` | E2E | `identity` |
| 13 | Recovery kit: "I saved it" recorded and kept after a restart | `onboarding::kit` | E2E | `identity` |
| 14 | Recovery kit: restore on another computer; wrong or missing words refused; new words handed out | engine (no window screen yet) | E2E | `identity` |
| 15 | Onboarding's choices kept at Finish and read back after a restart | `onboarding::engine` | E2E | `identity` |
| 16 | First run: memory check, recommended model, its download | `first_run`, `downloads` | E2E | the window's self-check; `models` checks only that one entry is recommended |
| 17 | Models page: catalogue rows, tabs, fit reasons, one recommended | `workspace` | E2E | `models` |
| 18 | Model install: download, listed installed, removed; cancel part way; unknown model refused | `workspace`, `downloads` | E2E | `models` |
| 19 | Inference: every catalogue chat entry that fits answers a question | gateway through the SDK | E2E, KNOWN | `models` (isonomic-inference#56) |
| 20 | Embeddings: every catalogue embeddings entry that fits | gateway through the SDK | E2E | `models` |
| 21 | Chat: a turn on each chat entry; Stop at the first text, then Continue | Chat's sessions | E2E, KNOWN | `models` (isonomic-capsule#116, #120, isonomic-inference#56) |
| 22 | Chat in the window: composer, send, stop and continue, sidebar and next-chat keys | the window binary | E2E | the window's self-check |
| 23 | Links: `isonomic://chat/home` opens Chat | the window binary | E2E | the window's self-check |
| 24 | Tool servers, coming-soon rows: no connect offered | `connectors` | E2E | `connectors` |
| 25 | Tool servers, browser sign-in rows: ask to sign in; sign-in opens the provider's page | `connectors`, `workspace` | E2E (to the page), KNOWN | `connectors` (isonomic-desktop#99) |
| 26 | Tool servers, token rows: refused without a token; a fake one not ready; a real one ready with tools | `connectors`, `workspace` | E2E | `connectors` |
| 27 | Tool servers, a row served by an app on this computer: an error when nothing serves | `connectors` | E2E | `connectors` |
| 28 | Custom server: a command, a missing command, a URL nothing serves | `connectors` | E2E | `connectors` |
| 29 | Disconnect: each connection gone | `workspace` | E2E | `connectors` |
| 30 | App host: grant, own schema, live query, parameters, other schema refused | `apps` | E2E | `apps` |
| 31 | App host: blobs, events, presets and sessions; refusals (no capability, Quit by an app, a bad manifest) | `apps` | E2E | `apps` |
| 32 | The SDK's wire contract (40 checks) | SDK pin | E2E, 6 KNOWN | `conformance` (isonomic-capsule#88, #114) |
| 33 | An app asking for a model it lacks: the install view | `install` | Views | `tests/install.rs` |
| 34 | Settings: every page, its controls kept in the Capsule's settings | `settings` | Views | `tests/settings.rs`, `settings_shots` (no page reaches the engine yet) |
| 35 | Tabs unloaded when memory is short, restored on reopen | `shell` | Views | `tests/unload.rs` |
| 36 | Acknowledgements dialog | `acknowledgements` | Views | `tests/acknowledgements.rs` |
| 37 | Problem reports: captured, kept, the notice and its review | `reports`, `problems` | Views | `tests/problems.rs`, `reports` |
| 38 | Problem reports sent to the receiver | `reports::send` | No | no receiver is configured |
| 39 | Signing in to a browser-sign-in connector to the end | `connectors` | No | needs a person at each provider's page |
| 40 | Menu bar icon, Start at Login, the system key store, the Dock | `menubar`, `engine-link::agent` | No | macOS only |
| 41 | In-app updates | not on main | No | an open pull request (#95) |
| 42 | App catalog (installing apps) | product spec only | No | not built yet |

**Covered end to end: 32 of 42 features (76 %).** With the view tests, 37 of 42. Five of the 32 carry known failures, each filed: Retry (5), the wire contract (32), the browser sign-in rows (25, row 16), Inference (19, entry 27) and Chat (21, entries 20, 21 and 27).

**The latest run** (Linux arm64, 31 GB, engine 3d4d6ae, catalogue entries 1, 29 and 31): 221 checks, 213 pass, 8 known, none fail.

| Test | Checks | Pass | Known |
| --- | --- | --- | --- |
| `core` | 19 | 18 | 1 |
| `identity` | 18 | 18 | 0 |
| `apps` | 17 | 17 | 0 |
| `conformance` | 40 | 34 | 6 |
| `connectors` | 101 | 100 | 1 |
| `models` | 26 | 26 | 0 |

The run before the checks were tightened (engine 773817d, all 24 catalogue entries that fit) had 351 checks: 339 pass, 12 known, none fail; the window binary's two self-checks passed. The catalogue results below come from that run.

## Model catalogue

The engine's catalogue has 36 entries; 24 fit a 31 GB machine and all 24 ran. The other 12 say they need 32 GB, and the test checks that each says why. Entries are numbered in `models.catalogue` order.

| Entries | Kind | Result |
| --- | --- | --- |
| 1 to 6 | embeddings | each downloads, embeds two texts (768 to 2560 dimensions), is removed |
| 7, 8, 9, 12, 13, 14, 18, 19, 22, 23, 25, 29, 30, 31, 32 | chat | each answers, gives a Chat turn, stops at its first text and continues |
| 20 | chat (reasoning) | answers and gives a Chat turn; continued after a stop mid-reasoning, its reasoning and closing tag reach the reply: KNOWN, isonomic-capsule#120 |
| 21 | chat | answers and gives a Chat turn; a stopped turn cannot be continued: KNOWN, isonomic-capsule#116 |
| 27 | chat | the model server exits loading it: KNOWN, isonomic-inference#56 |
| 10, 11, 15, 16, 17, 24, 26, 28, 33 to 36 | chat | not run: each needs 32 GB, and says so |

A download stopped at its first progress ends cancelled and leaves the model not installed. A model the catalogue does not have is refused, as is removing one that is not installed.

## Connector table

All 36 rows, numbered in the table's order:

- **Rows 20 to 36** (coming soon): no connect call.
- **Rows 2 to 5, 8 to 12, 14, 15, 17** (browser sign-in): each asks to sign in, and sign-in opens an `https://` page of the provider's own. Row 16: its endpoint answers 404 (KNOWN, isonomic-desktop#99).
- **Rows 1, 6, 7, 13** (token): each asks for a token first; with a token that is not real none is ready, and each settles within a minute. Row 1 with a real read-only token: ready with its tools.
- **Row 18** (served by an app on this computer): with nothing there it settles at Failed, with a reason.
- **Row 19** (custom server): a small tool server started by command is ready with its 2 tools; a command that does not exist fails with the system's reason; a URL nothing serves is not ready.
- Every connection is disconnected and gone at the end.
