# In-app updates: status

Newest first.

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
- **The Mac app must be in a folder the person can write.** In `/Applications` that is any administrator. Elsewhere Home says the update was not installed; the window does not ask for a password.
- **No way back.** If the new version does not start, the old one is in `.isonomic-update/old` until the next successful launch removes it; nothing restores it by itself.
- **A download is not resumed.** One that breaks starts again at the next check.
- **Files the new release no longer ships stay** in a Linux or Windows folder; only what the new folder holds is replaced.
- **Notarization is not checked by the updater**, only the app's signature; the system checks the rest when it opens the app.
- **The check period is fixed** (six hours); there is no setting to turn updates off in a build that has them on.
