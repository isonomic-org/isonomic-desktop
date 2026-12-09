# Packaging: status

The engine side of packaging (install shapes, bundled services) is recorded in `isonomic-capsule/docs/status.md`. This area's history up to this repo's commit `eb30c136` moved to `isonomic-capsule/docs/status/packaging.md`.

Newest first. Changes to this repo's `cargo xtask bundle` and the app bundle go below.

## 2026-12-09 · The identity service comes from isonomic-account

- `prepare.sh --engine` checks out isonomic-account at the engine's `ID_REF`, still into `../isonomic-id`, the path the engine's manifest names. `a_first_run_checks_out_every_pin` checks the folder.

## 2026-12-08 · The engine and SDK pins agree again

- **`prepare.sh` refused the pinned engine:** `CAPSULE_REF` (3d4d6ae) builds on isonomic-sdk acacbbb, while this repository was on ff492ce, so the release workflow could not build as pinned. `SDK_REF` is now cf626b7 and `CAPSULE_REF` 485f0dc, whose own `SDK_REF` is cf626b7. Isonomic UI stays at cf92803 (both SDK commits pin it) and all three build on the same harness commit.
- **Checked:** the workspace builds, clippy with `-D warnings` is clean and `cargo test --all-features --no-fail-fast` passes (341) on Linux arm64, apart from the window's GPU drawing tests, which a machine without a GPU cannot run.

## 2026-12-08 · What `publish.sh` writes is the feed a window reads (desktop #94)

- **The published update manifest could not be read by any window.** It listed the downloads under `downloads` with no system for the Mac's and no path to the release folder, and signed it in base64; a window reads `{"feed": 1, "releases": [...]}` and a signature in hex. `updates/<channel>.json` is now that feed: the same top fields (channel, version, build, commit, time, path), plus `"feed": 1` and `releases`, each the download's manifest with `"os": "macos"` added to the Mac's and `"url": "/releases/<version>-<build>-<commit>/<file>"`, a path on the feed's own server. `updates/<channel>.json.sig` is the Ed25519 signature in hex. The signing key stays an Ed25519 key in PEM.
- **The summary gives the key a release compiles in:** `ISONOMIC_UPDATE_KEY=<64 hex digits>`, beside the PEM public key.
- **Release builds compile in the feed's address and key** from the repository variables `ISONOMIC_UPDATE_URL` (such as `https://<download address>/updates/stable.json`) and `ISONOMIC_UPDATE_KEY`. While they are unset a build never updates itself, as before.
- The test publishes a build and reads the result as a window does: both downloads found on the feed's server with their hashes, the signature checked with the key the summary printed.

## 2026-12-06 · Release builds in CI: private builds, published on approval

**Rule:** every build goes to the private store and nowhere else: no run artifact, no release page. A build becomes public only when the release owner approves publishing it; nightlies stay private.

- **`release` workflow** (`.github/workflows/release.yml`): starts every night on `main` (once the variable `ISONOMIC_NIGHTLY` is `true`), by hand, or on a tag `v<version>` (a tag that differs from the workspace version is refused). `packaging/ci/plan.sh` decides whether a run builds, the build's kind and its machines (this repository's registered ones); only that plan runs on one of GitHub's machines.

| Job | Holds |
| --- | --- |
| `macos-universal` | `cargo xtask release`: the `.dmg`, its `.sha256`, the manifest, the first-open note |
| `linux-x64`, `linux-arm64` | `packaging/ci/package.sh`: `Isonomic-<version>-<build>-linux-<arch>.tar.gz`, its `.sha256`, a manifest |
| `windows-x64`, only when a hand-started run ticks `windows` | the same script: a `.zip` with the window only |

- **Where a build goes** (`packaging/ci/upload.sh`): the private store, under `<kind>/<version>-<build>-<commit>/`, with `<kind>` `nightly` for `main`, `tags` for a tag, `branches` otherwise. Every machine of a run uploads under the same key and the run's summary lists the keys. A run that cannot reach the store stops before it builds.
- **The store is reached through a step kept outside this repository** (`packaging/ci/common.sh`): the scripts ask it to check, put, get, release, point and refresh, and know nothing else about where builds are kept. The key that reads the step is a file only while the step is fetched, and only to the host whose keys `common.sh` writes down (they are never asked of the network). The step is handed no key and no token: not that key, not the update signing key, not the run's token. The signing key is a file only while the update manifest is signed, after the step has fetched the build.
- **Publishing** (`.github/workflows/publish.yml`, `packaging/ci/publish.sh`): started by hand with a build's key and a channel (`stable` unless named). The job runs in the environment `release`, whose required reviewer is the release owner, and the script refuses to publish when that environment has no required reviewer. It fetches the build and checks each manifest's download against the manifest's hash and the `.sha256` beside it. **Only what passed is published**: each download, its `.sha256` and its manifest go to `releases/<version>-<build>-<commit>/`; a file no manifest names (the first-open note among them) stays private and the summary lists it. Then `updates/<channel>.json.sig` and `updates/<channel>.json` are written (their form: the 2026-12-08 entry), and the distribution is told what changed. The summary prints the public key.
- **Settings:**

| Name | For |
| --- | --- |
| `ISONOMIC_STORE_REPO` | variable: where the storage step is kept (owner/name) |
| `ISONOMIC_STORE_KEY` | secret: the key that may read it |
| `ISONOMIC_STORE_REF` | variable, optional: the commit of the step to use |
| `ISONOMIC_UPDATE_SIGNING_KEY` | secret of the environment `release`: an Ed25519 private key in PEM (or that in base64) |
| `ISONOMIC_NIGHTLY` | variable: `true` switches the nightly on |

- **The engine is pinned:** `CAPSULE_REF` is the isonomic-capsule commit a release ships. `packaging/ci/prepare.sh` checks out the SDK, Isonomic UI and Chat at this repository's pins, the engine at `CAPSULE_REF`, and isonomic-id and isonomic-inference at the engine's own pins, over HTTPS without a key. It refuses an engine whose `SDK_REF` differs from ours. Cargo reaches the harness over HTTPS too, under both spellings of its address.
- **`prepare.sh` deletes no folder and loses no commit.** A sibling that exists is moved to its pin where it stands. In a workflow run's own work folder: the commit it stands at is compared with the one the script recorded, and any other commit is named under `refs/isonomic/kept/` before the move; changed and new files are dropped, ignored ones stay, so the services the engine built are still there and the next build starts warm. Anywhere else: only when the script made the checkout and HEAD is still the recorded commit, with no branch, tag or stash, no change and no new file. A folder already at the pin is kept; any other makes it stop, with nothing touched.
- **Build number:** the commit count, set as `ISONOMIC_BUILD_NUMBER`, so the downloads of one run carry one number.
- **Signing, when its secrets are set:**
  - macOS (`packaging/ci/mac-keychain.sh`): `ISONOMIC_SIGN_P12` and `ISONOMIC_SIGN_P12_PASSWORD` put the Developer ID certificate in a keychain of that run only, and the job runs `cargo xtask release --sign`. `ISONOMIC_NOTARY_KEY` (the `.p8` file, base64), `ISONOMIC_NOTARY_KEY_ID` and `ISONOMIC_NOTARY_ISSUER` also notarize and staple the disk image.
  - Windows: `ISONOMIC_WINDOWS_PFX`, `ISONOMIC_WINDOWS_PFX_PASSWORD` and the variable `ISONOMIC_WINDOWS_TIMESTAMP_URL`: the certificate is in the account's store for the length of the signing, and the program is signed by thumbprint.
  - **No password, key or token is a command's argument.** They go in on a command's input, in its environment, or as a file.
  - Without them the Mac app is ad-hoc signed and the others unsigned. Each manifest says which (`signed`, `notarized`).
- **`cargo xtask release --sign`** (`xtask/src/developer_id.rs`): hardened runtime and secure timestamp on every program and library in the app, the engine and the app with the entitlements, then the disk image; with `ISONOMIC_NOTARY_PROFILE` it submits, staples and asks Gatekeeper, all before the image is hashed. `--sign` with no certificate fails before the build.
- **Problem reports:** the variable `ISONOMIC_REPORTS_URL` and the secret `ISONOMIC_REPORTS_KEY` reach the build when set.
- **Names:** every variable the workflows and scripts define starts with `ISONOMIC_`. Actions are pinned to commits in both workflows. **`.gitattributes`:** shell scripts are checked out with LF, so they run under bash on Windows.

**Tested in `cargo test`** (`xtask/src/ci_scripts/`, `xtask/src/dist_tests.rs`): the scripts run for real in a scratch folder, against stand-in repositories and stand-in commands that write down their arguments.

- `plan.sh`: the nightly switch, the kind for a branch and a tag, Windows only when a hand-started run asks, every machine a registered one.
- The two workflows' shape: when each starts, that both building jobs wait for the plan and take their machines and kind from it, the order prepare, check, build, store, the keychain removed whatever happened, no run artifact, pinned actions, prefixed variables with no expression inside a command, and publishing in the environment `release`.
- `prepare.sh`: first run, kept, moved, each refusal (a commit made in its checkout, a change, a new file, a branch, a tag, somebody's clone, a plain folder, a link), a run's folder keeping the engine's services and naming a commit it did not check out, a failed fetch tried again, the tag and shallow-clone refusals.
- `package.sh`: the archive's files, hash and manifest, with and without the engine; the Windows signing with stand-in tools.
- `mac-keychain.sh`, `upload.sh`, `publish.sh`: what each tool and the storage step are asked, that no secret is on a command line or handed to the step, the step fetched with its key, every refusal, a file no manifest names left unpublished, and the update manifest's signature checked with the public key.
- `dist`: the order of a signed release (certificate, build, sign the app, image, sign and staple, then hash).

**Not checked, and why:**

- **No upload or publish has run against the real store:** the storage step has only met a stand-in here.
- **Nothing here has run on a Mac or on Windows.** The Mac keychain commands and the Windows certificate import have only met stand-ins; the first signed run is their real test. The keychain steps assume the runner's account has a user keychain list.
- **The Mac's universal build on Apple Silicon:** the earlier releases were built on the Intel Mac.
- **The window does not read the update manifest yet:** nothing in the app checks for updates.
- **The Linux package is not an installer:** no desktop entry, no icon, and the engine has no model server pinned for Linux.

## 2026-12-06 · Where a release's update feed and downloads must be (desktop #94)

- **One server.** A window takes the feed, its signature and every download from the server of the `ISONOMIC_UPDATE_URL` it was built with, and from nowhere else. So the feed is published where approved releases are, with the downloads beside it or in another folder of the same server; `--base-url` must name that server, or no window takes the entries.
- **A release's address cannot be changed afterwards** from its environment. A build made to test updating compiles no address and is told one when it runs.
- **Still not done:** nothing publishes the feed, and no build sets `ISONOMIC_UPDATE_URL`. (Done since: the 2026-12-08 entry.)

## 2026-12-06 · The update feed is made from the release manifests (desktop #94)

- **`cargo xtask update-feed <folder>... [--base-url <url>] [--out <folder>]`** reads every manifest in the folders (one folder per release artifact) and writes `updates.json`: the manifests unchanged, the Mac's with `"os": "macos"` added. With `ISONOMIC_UPDATE_SIGNING_KEY` set it writes `updates.json.sig` too; a window reads only a signed feed.
- **`cargo xtask update-key <file>`** makes a signing key in `<file>` (owner-only, never overwriting) and prints the public key a release compiles in as `ISONOMIC_UPDATE_KEY`.
- **A release folder on Linux and Windows is recognised by `LICENSE` beside the programs**, which the packaging script already copies. Removing it from the archive would turn updates off there.
- **Not done:** nothing publishes the feed or the downloads yet, and no build sets `ISONOMIC_UPDATE_URL`. `../updates/history.md` (its oldest entry) lists what a release needs.

## 2026-11-16 · The bundle carries the acceptance check

- `Contents/Resources/acceptance-check` (mode 755), from `packaging/macos/acceptance-check.sh`, copied before signing, so the signature seals it. See verification's status.

## 2026-11-16 · The login agent's standard error is `logs/engine.stderr`

- **What changed:** the engine writes its own rotating `logs/engine.log` (isonomic-capsule #71). The plist's `StandardErrorPath` now points at `logs/engine.stderr`, so the two never write the same file.
- **Existing installs:** the agent is rewritten at the next launch, since its content changed.

## 2026-11-16 · Where problem reports go is set at release

- **Compiled in:** `ISONOMIC_REPORTS_URL` and `ISONOMIC_REPORTS_KEY` in the environment of `cargo xtask bundle` or `release` go into the window when it is compiled. The bundle prints "problem reports: sent to <host>, with a key" or "not sent (no ISONOMIC_REPORTS_URL); kept on the Mac". It never prints the key.
- **The key can be read:** it is compiled into the app, so anyone with the app can extract it. It should only allow posting reports.

## 2026-11-16 · The engine's reports carry the build

- **What's set:** when the bundle compiles the engine, it sets `ISONOMIC_BUILD` (the bundle's build number, the same as `CFBundleVersion` and the window's) and `ISONOMIC_ENGINE_COMMIT` (the engine checkout's full commit). The engine reads both at compile time for its problem reports.
- **Refused:** a bundle whose engine checkout isn't a git checkout.

## 2026-11-16 · The app ships the licence notices

- **Shipped:** `cargo xtask bundle` copies the engine's `sidecars/NOTICES.txt` to `Contents/Resources/NOTICES.txt`. The engine now builds the database and the cache from pinned source, so we distribute our own builds and their licences travel with the app.
- **Refused:** the bundle, and therefore `cargo xtask release`, fails when the engine's file is missing, or when the app has no `NOTICES.txt` or an empty one.
- **Shown:** the window's Isonomic menu has Acknowledgements (see the window status).
- **Tested:** shipping the file, and refusing an app without it or with an empty one.

## 2026-11-16 · The minimum-macOS refusal names each part

- **Why:** build 106's release was refused, correctly, because the bundled database declares macOS 26.0 on both architectures and the cache 15.0. The cause took reading a list of files to see.
- **Now:** the refusal starts with one line per part and architecture: the part's name (a sidecar without its target triple, or the program), the highest minimum among its files, and how many files are above 13.3. The first ten files follow, each with its architecture, then a count of the rest.
- **How:** `macho::slices` reads each slice's architecture with its minimum, so a fused file reports both. `macho::summarize` groups the files.
- **Not changed:** the product's minimum stays 13.3. Fixing the sidecars is the engine's to do; raising the minimum is the maintainer's decision.

Older entries (from 15 Nov 2026 back): `history.md`.
