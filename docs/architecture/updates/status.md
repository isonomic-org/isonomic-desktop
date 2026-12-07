# In-app updates: status

Newest first.

## 2026-12-07 · A click names what it installs, a stop that is waited for, a machine that cannot keep a copy (desktop #94)

- **A click on a button whose release had just gone said it failed.** A check could remove a withdrawn staged copy while the button still said "Relaunch to update"; a click then said "could not relaunch … no update is ready". The click now looks at what is staged, under the same lock as the check, and with nothing there it quietly takes the button down (`Updater::relaunch`). A check that withdraws a copy also says so before letting go of the lock (`Updater::withdraw`).
- **A click while a later release was being staged installed it under the earlier one's name**, and a failure was then said about the wrong release and cleared at once. A newly staged release is offered while the staging lock is still held (`Updater::prepare`), and the click names the release by what is staged.
- **A check could hide a staged release after a failed relaunch.** What holds with nothing new was read without the lock, so a swap half done looked like nothing staged and, once the swap was undone, the button stayed gone for six hours. It is now read and said under the lock (`Updater::rest`, `Updater::settle`).
- **A machine that could not keep a good download marked the release refused for a day.** Staging now tells a download that is not a release (`StageError::Refused`) from a folder or disk that could not keep it (`StageError::Disk`, `Trouble::NotInstalled`): the second is said as "available but cannot be installed here", is not noted, and the next check tries again.
- **The folder check before a download missed what the swap moves.** Moving a folder to another parent changes the folder itself, so a copy with a folder this account cannot write downloaded and staged at every check and failed only at the click. `Install::can_stage` now also writes in the app (macOS) or in each folder of the installed copy.
- **A failed click could go unsaid, or another problem be said in its place**, when a check changed the problem before the window saw the click's state. The state keeps the click's own words with its count (`State::click_answer`), and the window says those.
- **The relaunch could quit with the old engine still there, or hang without a word.** Not connected at the click, it quit at once; a shutdown request that failed quit at once too; a stop that never ended waited silently. Now an engine that is not connected is waited for 20 s and stopped if it comes, a stop is asked for again every 20 s while it is still connected (a failed request included), and each wait that passes is logged (`lifecycle::quit_once_stopped`). Deviation from the entry below: an engine that stays away for 20 s after the click is taken as not running.
- **`cargo xtask update-feed` could leave an old signature beside a new feed.** It signs before writing anything, so a bad key changes nothing, and removes an earlier `updates.json.sig` when it does not sign.
- **Docs:** the spec and `Config::choose` now say the rule the code keeps: each of the address and the key is read at run time only where the build compiled none of it in.
- `status.md` is split to stay under the size limit: entries before this round are in `history.md`.
- **Checked on Linux:** `crates/updates/tests/staged.rs` (a click on a button whose staged copy has gone fails no click and says nothing; a staging folder taken away after the check is "cannot be installed here", not noted, and staged at the next check; a folder of the installed copy that cannot be written is found before any download), `tests/install.rs` and `tests/disk_image.rs` (which stage failures are refusals), `crates/shell/tests/updates.rs` (a failed click is said when a check has changed or cleared the problem since), `xtask/src/update_feed.rs` (a bad key writes nothing; no stale signature).
- **Not checked:** the relaunch's new waits have no test; they need an engine link, and have not run against a real engine. The check before a download on macOS writes a file in the app's top folder for a moment; not yet seen on a Mac.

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

Older entries: [history.md](history.md).
