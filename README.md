# isonomic-desktop

The Isonomic window: a GPUI app with one bar on top that holds the window's buttons, its tabs and a plus to open a new tab of any app. It starts the engine (`isonomic-capsule`) and talks to it over one Unix socket through `isonomic-sdk`.

With no tab open the window says "No tabs open" and shows its notices above that; there is no Home tab. Folders are linked to an app on its page in Settings.

Where the work stands: `docs/PROGRESS.md`. What a service must do to receive problem reports: `docs/report-receiver.md`.

## Layout

Clone the three repos side by side:

```
isonomic-capsule/   the engine
isonomic-sdk/       the API between window and engine (pinned by SDK_REF)
isonomic-ui/        the component library, the isonomic-ui-kit repository (pinned by UI_REF)
isonomic-desktop/   this repo
```

Check out `isonomic-sdk` at the commit in `SDK_REF` and `isonomic-ui-kit` into `isonomic-ui` at the commit in `UI_REF` (the SDK's own when this repository has none); CI does the same.

## Develop

```
cargo fmt --all
cargo clippy --all-targets --all-features -- -D warnings
cargo test --all-features
```

To see a view document in the Preview tab, start the window with `ISONOMIC_PREVIEW_VIEW=<file of view markup>`, or `ISONOMIC_PREVIEW_VIEW=sample` for the bundled one.

To see a table in the Data tab, start the window with `ISONOMIC_DATA_VIEW=<file>` (comma-separated text with a header line, or tab-separated for a `.tsv` file), or `ISONOMIC_DATA_VIEW=sample` for the bundled one. Edits to it are kept in the engine (the Data schema, `data_tables`), not written to the file.

The gear in the bar opens Settings (Cmd+, on the Mac, Ctrl+, elsewhere). Rows for a later version, the "Only this device" switch and removing another computer are left out of it in this version: their code is kept, and drawn only by tests and by a debug build started with `ISONOMIC_SETTINGS_LEFT_OUT=1`. `ISONOMIC_SETTINGS_SHOTS=<folder> cargo test -p shell --test settings_shots` saves a picture of every Settings page and tab, light and dark, where a headless renderer is available; `ISONOMIC_SETTINGS_SHOTS_ONLY=<key>` keeps the pages whose key holds it.

GPUI's macOS backend needs Rust 1.98 or later. The Command Line Tools are enough; Xcode is not needed.

## Build the app

```
cargo xtask bundle               # dist/Isonomic.app, Intel + Apple Silicon
cargo xtask bundle --host-only   # this Mac's architecture only, faster
```

It builds the window and the sibling engine repo in release mode for both architectures, fuses each pair with `lipo`, copies both PostgreSQL trees (fetched and verified by the engine repo's `cargo xtask fetch-sidecars`), writes `Info.plist` (`com.isonomic.desktop`), with the reasons an added app gives for the microphone and speech recognition, and signs everything ad hoc. Cross-building needs both targets: `rustup target add x86_64-apple-darwin aarch64-apple-darwin`.

## Build with more apps

An app is a crate in its own repository, compiled into the window. A list kept outside this repository names the ones to add:

```json
{ "apps": [ { "repository": "notes", "commit": "<full commit>",
              "crate": "crates/notes", "type": "notes::Notes" } ] }
```

```
cargo xtask with-apps <list> <work folder>             # on a Mac: the disk image, Intel + Apple Silicon
cargo xtask with-apps <list> <work folder> --prepare   # everything but the build
cargo test --locked -p more-apps                       # in <work folder>/isonomic-desktop: each app opens
```

The step clones this repository at its commit into the work folder, checks out what it pins and each app at its commit beside it, with the access your git has, and writes the clone's `crates/more-apps`. The clone cannot be pushed, and the step refuses a list or a work folder inside this checkout and does not run in a workflow. It stops at a checkout there that somebody has worked in. The image is in `<work folder>/isonomic-desktop/dist/release`. `xtask/src/added_apps.rs` has the rest of the list's form: building an app as the window opens, Mac features, and why macOS is asked for the microphone. The versions of what the apps need are kept beside the list, in a file of the same name with `.lock`. With `--test-version` it builds Isonomic Test instead, into `dist/test-version`.

## The test version

`cargo xtask release --test-version` builds Isonomic Test into `dist/test-version/`: the same app with email and wallet sign-in on, for test accounts, until the real sign-in service is there. It carries a stand-in for that service (`email-login-test`, from the `../isonomic-id` checkout) and runs it on this computer; no mail is sent, the window shows the code. Built with `ISONOMIC_TEST_SIGN_IN_URL` (an `https://` address) set, it signs in against that hosted test service instead: the address is kept in the build and handed to the engine it starts, the stand-in is not run, and the service emails each code to the address given, so use a real inbox. The service's test key is never built in, since it changes each time the service is set up again: at start the app takes `ISONOMIC_TEST_SIGN_IN_KEY` if it is set, or else the first line of the file `Isonomic Test sign-in key` beside its Capsule folder; without either, sign-in is off. The shared hosted test setup plays it with `deploy/test/action.yml`, which builds it and signs a new test account in, reading the code from the service's test mail, with the address and key it is given for that run. Ordinary builds take neither, and neither value belongs in this repository or its workflows. The account service's own program for test accounts can take the stand-in's place under its name, and the window shows its codes too; with the stand-in or that program, test addresses end in `.test`. It is an app of its own: its own name, identifier and Capsule folder (`Isonomic Test`, beside Isonomic's), no links, no login item, no updates. The release workflow never builds it and `publish` refuses it. `packaging/macos/first-open-test.md` goes with it. To play it on hosted machines, run the `app-stories` workflow with `test_version` ticked; the app is kept nowhere.

## Release builds

The `release` workflow (nightly on `main`, Actions > release > Run workflow, or a tag `v<version>`) builds the downloads on the registered machines: the Mac disk image (`cargo xtask release`), and the Linux and Windows archives (`packaging/ci/package.sh`). A run started by hand builds the Mac download, and the others when ticked. Every build goes to a private store and nowhere else. The `publish` workflow copies one build to the release store and signs its update manifest, once the release owner approves the run; it refuses a Mac download that is not signed and notarized, and any build that would not read that channel or trust the signing key. Publishing replaces the channel's whole manifest, so once a channel has Linux downloads, tick `linux` too. The variable `ISONOMIC_MAC_MACHINE` set to `hosted` builds the Mac download on a fresh hosted Mac instead of the registered one. The engine a build ships is isonomic-capsule at the commit in `CAPSULE_REF`. `.github/workflows/release.yml` and `publish.yml` list the settings they read. The engine runs from its own helper app inside Isonomic (`Contents/Helpers/Isonomic Engine.app`, identifier `<app>.engine`), so it can carry a provisioning profile: a signed release (`--sign`) needs the engine's Developer ID profile, with keychain sharing on, in `ISONOMIC_ENGINE_PROFILE` (the secret `ISONOMIC_ENGINE_PROFILE_DATA` in the workflow), or stops. Without it the account's key can't be kept in the Secure Enclave.

A website test build is the one exception to that approval. `website-build` builds the universal Mac image and a Linux archive on a push to `ci/website-build` or `ci/website-build-newest`, and keeps them as the run's files. A push to `ci/website-release`, naming that run and its commit in `.github/WEBSITE_BUILD_RUN` and `WEBSITE_BUILD_COMMIT`, publishes them as a pre-release tagged `v<version>-<build>-test`, never marked latest, with no approval. That has nothing to do with `publish`, the release store or updates. The run's token can only tag a build commit whose workflow files match `main`'s, so `website-build.yml` is kept on `main` too.

## Updates

A release built with `ISONOMIC_UPDATE_URL` (the address approved releases are published at) and `ISONOMIC_UPDATE_KEY` (the signer's public key) keeps itself up to date, from that address only: it reads the signed update manifest there, downloads a later release in the background, verifies it, and shows a button at the bottom left to relaunch into it. `cargo xtask update-feed` makes the feed from the release manifests and `cargo xtask update-key` makes the key pair. The `updates` crate (`crates/updates`) documents the format and the checks.

## Run the gate

```
cargo xtask report               # build, then run the Milestone 0 gate
cargo xtask report --no-build    # use the app already in dist/
```

It starts the app's engine against a scratch Capsule, waits for healthy, force-kills PostgreSQL and times the recovery, asks for an ordered shutdown, checks that nothing is left running, and prints one block to paste back (also saved to `dist/report.txt`). The window's own part of the gate (the bar, the light, Quit) is checked by eye. On Linux it runs the engine repo's release build instead, for everything except the app.

## Test the window

`cargo test -p shell --test settings_stories` runs every story headless, of Settings and of the windows around it; the pull request checks run it too. `qa/stories/README.md` says how to run a few of them and how one is written. `cargo xtask bundle --check-build` makes the app that UI tests drive: when `ISONOMIC_UI_AUTOMATION_SOCKET` names a socket, it lists and works the window's controls over it. No release build has that port: it does not compile into one.

## Test against the real engine

- **Feature tests:** `cargo xtask features` builds the engine from `../isonomic-capsule` for release, fetches or takes its services, and runs `crates/shell/tests/features/`. Without `ISONOMIC_E2E_ENGINE` and `ISONOMIC_E2E_BUNDLE` set, `cargo test` builds them and skips them. `ISONOMIC_E2E_MODELS` (`smallest`, `fits`, or catalogue numbers or ids) runs more models; `ISONOMIC_E2E_NETWORK=1` the connector rows on the internet; `ISONOMIC_E2E_STRICT=1` fails on known failures too.
- **The whole stack:** `ISONOMIC_QA_ENGINE=<engine binary> ISONOMIC_QA_BUNDLE=<services dir> qa/full-stack/run.sh` runs the services, onboarding, models, memory and connector suites in order (or the ones named), each under `timeout`, and writes `summary.md` to `ISONOMIC_QA_OUT` (default `/tmp/isonomic-qa`). On macOS, with the engine next to this repository: `(cd ../isonomic-capsule && cargo build --release --bin isonomic-capsule && cargo xtask fetch-sidecars)`, then `ISONOMIC_QA_ENGINE=../isonomic-capsule/target/release/isonomic-capsule ISONOMIC_QA_BUNDLE=../isonomic-capsule/sidecars qa/full-stack/run.sh`. Off macOS the Capsule is a scratch one with its keys in memory; the database refuses to run as root.

## Architecture

The architecture documentation of this project is maintained outside this repository.
