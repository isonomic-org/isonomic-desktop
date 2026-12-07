# In-app updates: status

Newest first.

## 2026-12-07 · A staged release kept, withdrawn or clickable as the feed moves; the engine waited for (desktop #94)

- **A later release that failed to stage threw away the one already staged.** `Install::stage` unpacks into `next` and replaces `new` only once the copy has passed its checks (`crates/updates/src/install.rs`).
- **A withdrawn release stayed on offer.** A check that reads the feed removes a staged release it no longer lists for this machine (`Updater::withdraw`, `Feed::lists`), so a click can no longer install it.
- **The button went busy while a later release downloaded**, and a click on it just then did nothing. A staged release now stays "Relaunch to update" until a later one has taken its place.
- **The new version could meet the old engine.** Quit gives up waiting for the engine after 20 s; a relaunch now quits only once the engine has stopped (`lifecycle::quit_once_stopped`). Deviation from the spec's first text: the relaunch has no time limit.
- **A double click relaunched twice** (two tries, two warnings when it failed). A click while one is on its way does nothing.
- **"1.0" sorted before "1.0.0".** Trailing zeros no longer count in a version or a minimum system.
- **Two Mac copies in one folder shared their staging** and could remove each other's. The folder beside the app carries its name: `.isonomic-update-<app name>`. Deviation: it was `.isonomic-update`.
- **An app run from a mounted volume** (`/Volumes`, such as its disk image without translocation) counted as installed and said "cannot be installed here" at each check. It no longer updates.
- **The build's update settings were read on the foreground thread**, which could write the log. Now in the background with the rest of the start.
- **Checked on Linux:** `crates/updates/tests/staged.rs` (a failing later release leaves the staged one on offer and clickable during its download; withdrawn or replaced by another build, a staged release goes), `tests/install.rs` (a failed stage keeps the staged copy; the Mac's folder name; `/Volumes`), `feed.rs` (trailing zeros), `wiring.rs` (a double click is one try). Changed: `tests/notices.rs` now expects a failed click's notice to go when its staged release is withdrawn (it stayed, with the release, before).
- **Not checked:** the relaunch's wait on a real engine.

## 2026-12-06 · A notice that outlived its release, a feed address with no file, checks by the clock (desktop #94)

- **Home's notice stayed after its release was gone.** A check that found nothing later than what runs, or found the release withdrawn, left "Update not installed" on Home until a later release was staged. The state now says which release a problem is about (`State::about`), and a check that reads the feed drops a problem about any release the feed no longer has for this machine (`Updater::settle`). Kept on purpose: a release that is still listed and held back for a day keeps its notice, a failed click's notice stays while the staged release is still on offer, and a check that could not read the feed changes nothing.
- **A feed address with no file found nothing, silently.** For `https://host` or `https://host?x=1` the download was looked for at `https://<file name>` and the signature at `https://host.sig`. `Config::new` now refuses an address without a path that ends in a file name, with "updates are off: the feed's address names no file" in the log. `Release::location` no longer builds an address on another server even if it is handed one.
- **"Every six hours" was six hours awake.** A timer does not run while the computer sleeps. The loop now looks at the clock once a minute and checks when six hours have gone by on it (`crates/updates/src/schedule.rs`); six hours awake is enough too, so a clock set back cannot put a check off. Deviation from the first entry below: the period is by the clock on the wall.
- **The joins in the window had no test.** `bin/isonomic-desktop/src/updates.rs` is now two small pieces that take what they call: `relaunch` (replace, then count the launch good and quit, only when replaced) and `join` (the button's click, and each state shown as it comes). `start` only puts the updater into them.
- `State`, `Stage` and their changes moved to `crates/updates/src/state.rs`, the check loop to `schedule.rs`, to keep `lib.rs` small.
- **Checked on Linux** (aarch64), new tests:
  - `crates/updates/tests/notices.rs`: a refused release's notice through a held-back check and a check that cannot read the feed (stays), then withdrawn (gone, nothing new said); an install folder that cannot be written, then a feed with nothing later (gone); another release in the first one's place whose download does not arrive (gone); a failed click's notice through a check and a withdrawal while the staged copy is on offer (stays).
  - `crates/updates/src/state.rs`, `schedule.rs`, `config.rs`, `feed.rs`: a problem goes with its release; due by the clock asleep or awake, and with the clock set back; eight shapes of address that name no file; where a download is for an address with no path.
  - `bin/isonomic-desktop/src/updates/wiring.rs`, in an off-screen window: a click whose replace fails neither quits nor counts the launch good, one that replaces does both, once; the rail shows each state the updater sends, its button calls the click only when ready, a failed click's words and counts arrive whole, and a problem that is gone goes from the window.
- **Still not run on a Mac.** One command, on the Intel MacBook Pro, from this checkout: `cargo test -p updates --test disk_image -- --ignored`. It makes a real disk image holding an ad-hoc signed app, stages and swaps it, and checks that an app changed after signing is refused; its whole output is what to bring back.
- **Limits:**
  - A check that falls due as the computer wakes may run before the network is back. It is logged and the next one is six hours on, as for any check that fails.
  - The clock is looked at once a minute, so a check can be up to a minute late.
  - A clock set forward brings the next check early, once.

## 2026-12-06 · One place to update from, and five more faults fixed (desktop #94)

- **Updates come from the release address only.** New rule: a window updates from the one place approved releases are published, by a signed update manifest, and from nowhere else. What changed to hold it:
  - **Downloads stay on the feed's server.** A signed entry whose `url` names another server is not taken (`Updater::latest`), and a redirect to another server is not followed (`fetch::redirected`, `fetch::same_server`). Deviation from the last entry here: a redirect to `//other.example/a` or to a whole address elsewhere, followed since then, is now refused.
  - **The compiled address wins**, as the compiled key already did (`Config::choose`). A run-time `ISONOMIC_UPDATE_URL` counts only in a build that compiled none.
  - The update manifest is the feed of `spec.md`, unchanged: the release build's own manifests, signed as a whole. The signature and each download's size and SHA-256 were already checked before "Relaunch to update" shows.
- **A failed relaunch changed the state twice** (the button back, then the reason). A window that saw the first alone forgot the click and never said the failure over itself. Now it is one change (`State::click_failed`).
- **The window guessed which problem answered a click**, from a flag set at the click. A click that changed nothing (nothing was ready any more) left the flag set, and the next background problem was said over the window as if it were the click's. The updater now marks the click's own failures (`State::failed_clicks`) and the shell keeps no flag: it says a problem over the window exactly when that count has moved.
- **A download that never arrived was said as "downloaded but not installed" and held back a day.** A file that cannot be written, or an address that leads off the feed's server, is now "could not be downloaded", with no note: the next check tries again (`Trouble::NotDownloaded`). A server that sends more than the feed lists is still a refused release, left alone for a day so it is not fetched at every check, and is now said as "was not installed: the server sent more than the N bytes the release lists". The other refusals read "was not installed" too.
- **A redirect to a path from an address with a query and no path** (`https://host?x=1`) was put after the query. The path now takes the place of everything after the server.
- **Checked on Linux** (aarch64), new tests:
  - `crates/updates/tests/rounds.rs`: 300 failing clicks while another thread follows the state as fast as it can, which never sees the button back without the reason (it fails every time when the two-step change is put back); a download folder that cannot be made, said as not downloaded, not noted, and taken at the next check once it can; a signed entry on another server not taken, a redirect to another server not followed, another folder of the same server taken.
  - `crates/updates/tests/updater.rs`: a download longer than listed, its words, that no part is kept and that it is not fetched again; a click with nothing ready changes no state; a redirect from an address with a query and no path, over the loopback.
  - `crates/updates/tests/https.rs`: redirects on the same server followed; to the same machine under another name, refused although its certificate is trusted.
  - `crates/updates/src/fetch.rs`, `config.rs`: where a redirect leads for every shape of address asked; the compiled address against a run-time one.
  - `crates/shell/tests/updates.rs`: the button seen back before the reason (three states) is still said; a click that changed nothing, then background problems, passes nothing over the window, and a failed click after that is said.
- **Limits:**
  - Two names for one server (a default port written out, `https://host:443`) count as two servers. The feed, its downloads and its redirects must use one spelling.
  - `cargo xtask update-feed --base-url` must name a folder on the feed's server, or no window takes the entries.
  - A release build can no longer be pointed at a test feed from its environment; a test of updating needs a build that compiled no address.
  - A disk that fills during a download is tried again at every check (six hours), each time up to the release's size.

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
