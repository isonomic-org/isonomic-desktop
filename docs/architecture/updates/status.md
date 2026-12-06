# In-app updates: status

Newest first.

## 2026-12-06 · Five faults in the first build of updates, fixed (desktop #94)

- **A release that cannot be staged was downloaded in full at every check and every launch.** Now the install folder is tried before the download (`Install::can_stage`), and a release refused after its download is noted in the Capsule's `updates/refused.json` and left alone for a day (`crates/updates/src/refused.rs`). The wording when the folder cannot be written is new: "Isonomic 0.9.1 (231) is available but cannot be installed here: …".
- **A check in flight at the click could undo the relaunch**: the button re-armed while the window was quitting, or the staged copy was deleted before it was put in place. Now a round changes the state only through `Updater::offer`, which never writes over `Relaunching`; it looks again after reading the feed; `prepare` stages nothing once the relaunch has begun; and `relaunch` holds the install's lock from before the state changes until the swap is done.
- **A second failure in the same words showed nothing.** The state now counts problems said (`State::problems`), and a problem is cleared when a release is staged or a relaunch begins. Home's notice follows the problem (`HomeTab::replace_notice`), and a failed click is also said in a passing message over the window, each time.
- **A feed address with a query never found its signature** (`updates.json?x=1.sig`). `feed::signature_location` puts `.sig` after the path; a fragment is dropped from the configured address.
- **A redirect to `//other.example/a` was fetched as a path on the same server.** It now leads to that server by the same scheme. A relative address with `://` inside its query is no longer taken for a whole address.
- **Checked on Linux** (aarch64), new tests:
  - `crates/updates/tests/rounds.rs`: an install folder that cannot be written, over three rounds and a second launch, with no download; a release that cannot be unpacked, downloaded once, then again only a day on; the click landing while the feed is read, and while a later release downloads; a relaunch failing twice in the same words; a feed address with a query and a fragment.
  - `crates/updates/tests/https.rs` (Linux): a TLS server on the loopback with a certificate made for the test and added to the trusted ones. The feed, a download, redirects to a path, to another server by the same scheme and to a whole address, a redirect to plain HTTP refused, a whole round of the updater over HTTPS, and a server with an untrusted certificate, from which nothing is read.
  - `crates/updates/tests/disk_image.rs`: the Mac's disk-image steps in order (attach, copy under the installed app's name, verify the signature, detach whatever happened) with stand-ins for the three system tools that check the arguments they are given; an app whose signature fails, an image with no app, a file that is not an image.
  - `crates/shell/tests/updates.rs`: the notice goes when the problem does; a click that fails twice in the same words is said twice; a background failure passes nothing over the window.
- **Still not run: the Mac's real tools and the Windows waiter.** `disk_image.rs` has a second test for a Mac, off by default because it attaches a disk image: `cargo test -p updates --test disk_image -- --ignored` makes a real image holding an ad-hoc signed app, stages and swaps it, and checks that an app changed after signing is refused. It has not been run. The Windows waiter is still covered only by the command it builds.
- **Limits that follow from the fixes:**
  - A refusal that was passing (a full disk while unpacking) also waits a day.
  - The HTTPS test needs the system's `openssl` to make its certificate, so it runs on Linux only.
  - `Install::with_tools` exists so the disk-image steps can be run with stand-ins; the window never calls it.

## 2026-12-06 · Built: check, download, verify, the rail's button, relaunch (desktop #94)

- **What:** everything in `spec.md`. A window with a feed address and key checks ten seconds after it opens and every six hours, downloads a later release into the Capsule's `updates` folder, verifies it, stages it beside the installed copy and shows the button; a click swaps it in and relaunches.
- **The feed format is new.** The release workflow keeps its downloads as run artifacts and publishes nothing, so there was no feed to read. The feed lists that workflow's own manifests unchanged (`cargo xtask update-feed`), signed with a key kept outside the repository (`cargo xtask update-key`).
- **Checked on Linux** (aarch64), by tests:
  - `crates/updates` unit tests: version order, which entry is taken, entries that are refused, a manifest becoming an entry, the signature (also against the standard's first test vector), size and hash, redirects, each system's waiter, and that a release's compiled key wins over a run-time one.
  - `crates/updates/tests/install.rs`: real archives through the system's archive tool: staged, swapped, undone, cleaned; a download that is not Isonomic; the Mac's whole-bundle swap.
  - `crates/updates/tests/updater.rs`: a server on the loopback publishing a signed feed and a download made the way the release build makes one. The whole path, ending with the "new version" opened only after the "old window" process has ended; an up-to-date window; a forged, changed or missing signature; a download one byte off or longer than listed; an unreachable server; a release staged at an earlier launch; a relaunch that cannot replace the install.
  - `crates/shell/tests/updates.rs`: the button in an off-screen window: shown only with an update, named, clickable only when ready, at the bottom left above the gear; a failure as one notice on Home.
  - `xtask`: the Mac's and Linux's manifests become a signed feed a window takes.
- **Seen on Linux** (aarch64, a virtual display): two builds of the window, numbers 300 and 301. Build 300 in a release folder, build 301 packed as the release build packs it, a feed signed by `cargo xtask update-feed` served on the loopback. Build 300 checked ten seconds after it opened, downloaded and staged 301, and showed the button with its dot and the tooltip "Relaunch to update: Isonomic 0.9.0 (301)". A click replaced the program, the window quit, build 301 opened by itself, removed `.isonomic-update`, checked the feed and showed no button. The folder had no engine in it, so the engine's part of the folder was not exercised.

**Not checked, and why:**

- **macOS and Windows have not run.** The disk-image step (attach, copy the app, verify its signature, detach) and the Windows waiter are written against those systems' own tools and are covered here only as far as the commands they build. A test build updating itself on each is still to be seen: on the Mac, install a release with `ISONOMIC_UPDATE_URL` and `ISONOMIC_UPDATE_KEY` compiled in, publish a later one, and watch the button.
- **Windows has no release yet** to update from (packaging's status: the engine does not build there).
- **No feed is published.** The release workflow needs three things once it publishes: `ISONOMIC_UPDATE_URL` and `ISONOMIC_UPDATE_KEY` in the build's environment, a step that runs `cargo xtask update-feed` over the four artifacts with `ISONOMIC_UPDATE_SIGNING_KEY` set, and somewhere to put the files. Until then every build has updates off.

**Deviations and limits:**

- **The button is an icon.** The rail is 56 px wide and holds icon buttons only, so "Update available" and "Relaunch to update" are the button's tooltip and accessibility label, not text on it.
- **The Mac app must be in a folder the person can write.** In `/Applications` that is any administrator. Elsewhere Home says the update cannot be installed here, and nothing is downloaded; the window does not ask for a password.
- **No way back.** If the new version does not start, the old one is in `.isonomic-update/old` until the next successful launch removes it; nothing restores it by itself.
- **A download is not resumed.** One that breaks starts again at the next check.
- **Files the new release no longer ships stay** in a Linux or Windows folder; only what the new folder holds is replaced.
- **Notarization is not checked by the updater**, only the app's signature; the system checks the rest when it opens the app.
- **The check period is fixed** (six hours); there is no setting to turn updates off in a build that has them on.
