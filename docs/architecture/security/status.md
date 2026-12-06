# Security model: status

Newest first.

## 2026-12-06 · Third pass: the kit file, a link's size, and what steers a release from outside

- **The kit file** was written with the account's default mode, so every account on the Mac could read it. It is now written for its owner only, and a file already at that path is narrowed.
- **A link over 4096 bytes** names no app and is handed to none.
- **Run-time variables a release build reads today** (none crosses a boundary: each needs the person's own environment; `../review/architecture.md`, F6):

| Variable | What it does | Wanted |
| --- | --- | --- |
| `ISONOMIC_CAPSULE_DIR` | Names the Capsule folder | Stays |
| `ISONOMIC_ENGINE_BIN` | Names the program started as the engine | Honoured only outside a bundle |
| `ISONOMIC_REPORTS_URL`, `ISONOMIC_REPORTS_KEY` | Where reports go; the compiled key is not sent to a run-time address | Stays for test builds |
| `ISONOMIC_SELF_CHECK` and its `_FULL`, `_EXPECT`, `_DOWNLOAD` | Drive the window with no login agent | Compiled out of a release |
| `ISONOMIC_SETTINGS` | Opens the unfinished Settings screen | Compiled out of a release |
| `ISONOMIC_MAC_MODEL` | Stands in for this Mac's model in onboarding | Compiled out of a release |

- **Library validation is off** in `packaging/macos/entitlements.plist` until every bundled library carries the release's signature.
- **Still open** (F5 to F7): links arriving behind onboarding, the variables above, the typed recovery words in the window's memory.

## 2026-12-06 · A link from outside is kept out of the log

- Any page or program can send an `isonomic://` link. One that no app opens was written whole to the window log, which a problem report can quote. The log now names only the app asked for, when that is a short plain name.
- Links waiting for an app that is not built yet are capped at 8.
- Still open (`../review/architecture.md`, rows 11 to 13): links arriving behind onboarding, the run-time variables in a release build, the recovery words in the window's memory.

## 2026-12-05 · Reviewed; one fix

- The architecture review (`../review/architecture.md`, section 2.6) lists what the window does today and what is open: run-time variables that steer a release build, deep links, the recovery words in the window's memory.
- Fixed: the problem-report sender refused plain HTTP to another host except through an address with a name before `@`. It now refuses those.

## 2026-11-14 · Services row partly in place

- PostgreSQL is reachable only through a Unix socket in a user-only directory. It opens no network listener.
- The run directory is created user-only, and one that belongs to another user is refused.
- Nothing else in the table exists yet.
