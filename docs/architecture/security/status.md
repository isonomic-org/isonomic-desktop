# Security model: status

Newest first.

## 2026-12-06 · In-app updates: one place they come from (desktop #94)

- **One server.** The update manifest, its signature and every download come from the server of the address the release compiled in. A signed entry on another server is not taken and a redirect to another server is not followed, so a mistake in a signed manifest or on the server cannot send windows elsewhere for a download.
- **Not steered from outside.** `ISONOMIC_UPDATE_URL` at run time is read only by a build that compiled no address, as `ISONOMIC_UPDATE_KEY` already was. This replaces the table's line below that kept the run-time address for release builds.
- **Unchanged:** the signature of the manifest, and the size and SHA-256 of the download against it, are checked before the window offers to relaunch.

## 2026-12-06 · In-app updates: what is trusted (desktop #94)

- **The signer's key, nothing else.** The window carries an Ed25519 public key. It reads the update feed only when the feed's signature verifies with it, and takes a download only when its size and SHA-256 are the ones that signed feed lists. The server, the network and any redirect are not trusted. The signing key is kept outside every repository and build.
- **Never backwards.** Only a release later than the one running is taken, so an old signed feed cannot bring an old version back to a newer window. It can hold a window on a version that is no longer the newest.
- **Addresses** are HTTPS; plain HTTP only to this machine. A redirect to anything else is refused.
- **Archives** are unpacked by the system's own tool into a folder of their own; a file name in the feed is a plain name, never a path. On macOS the new app's code signature is verified before it is offered.
- **New run-time variables in a release build:**

| Variable | What it does | Wanted |
| --- | --- | --- |
| `ISONOMIC_UPDATE_URL` | Names the feed's address | Stays for test builds; the feed must still carry the compiled key's signature |
| `ISONOMIC_UPDATE_KEY` | The key a feed is checked with | Read only by a build that compiled none in, so a release cannot be pointed at a feed someone else signed |

- **Certificates.** Fetches trust the system's certificates. A test on Linux serves the feed over TLS on the loopback and checks that a server with an untrusted certificate is read from not at all. Like every program that uses the system's certificates, the window honours `SSL_CERT_FILE`; that widens who can serve a feed, never whose signature it must carry.
- **Not claimed:** protection from someone who can already write to the folder Isonomic is installed in, where the update is staged; they could replace the app itself.
- **Open:** the Mac check is the app's signature, not its notarization. An ad-hoc signed build verifies too, so until releases are signed with a Developer ID the feed's signature is the only proof of origin.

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
