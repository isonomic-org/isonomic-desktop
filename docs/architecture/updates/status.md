# In-app updates: status

Newest first.

## 2026-12-08 · The published feed is one a window reads; a finished swap is kept (desktop #94)

- **A feed entry's `url` may be a path** (`/releases/0.9.1-231/<file>`): the download is then on the feed's own server. The release workflow's publish step writes entries this way (`../packaging/status.md`, same date). `//host/...` names a server and is held to the same-server rule as before.
- **A swap that had finished but still had its note was undone at the next launch**, when the process ended between the last rename and the note's removal. Every noted item installed and none left staged now means the swap finished: the note goes and the new copy stays.
- **Tested now:** a swap cut short that cannot be put back (the installed folder no longer writable) leaves the items moved aside, the staged copy and the note in place.
- **"Permission denied" from an unpacking tool no longer counts as disk trouble by itself**: an archive can cause it (a read-only folder with files inside), and that is the download's fault, refused for a day. A folder that really cannot be written is still found by the write probe.
- **Still open:** a name that is not UTF-8 is noted lossily, so an added item under such a name is not moved back.

## 2026-12-08 · A full disk is not a refused release, a swap cut short is put back, a relaunch that says what it waits for (desktop #94)

- **A disk that filled while a download was unpacked marked the release refused for a day**, against the spec. Every failure of the unpacking tools was "the download could not be unpacked". A tool that stops saying the disk is full or cannot be written, or that leaves a folder that can no longer be written, is now `StageError::Disk`: said as "cannot be installed here", not noted, tried at the next check (`install.rs`: `Failed::while_writing`). The tools run in the plain locale so their words are known.
- **A problem a check found after the click showed on Home during the relaunch.** `Updater::problem` says nothing once a relaunch has begun; it is a line in the log.
- **A swap cut short (the window killed, the power lost) left the installed copy part old, part new**, and the next launch removed the old part. A swap notes that it is under way (`.isonomic-update/swapping`) and removes the note when done or undone; a launch that finds it puts every item back first (`Install::put_back`, in `install/swap.rs`), and the release stays staged; if an item cannot be put back, nothing is removed.
- **A linked folder in a download could lead the swap out of the staging folder.** The one folder an archive holds, and the staged copy, must be real folders. This needed a signed feed entry, so it is a second guard.
- **The relaunch's waits were not in the log file, and an engine that never answered was waited for without a word.** They were written to standard error only. Each wait is now a line in the window's log, written off the foreground thread, and the request to stop is inside the 20 s wait: an engine that does not answer is asked again like one that does not stop (`lifecycle::quit_once_stopped`).
- **The click wrote a file on the foreground thread** (the note that this launch was a good one). It is written in the background with the swap.
- **On Windows a path with a typographic quote could end the waiter's script early**, after the swap. The path is no longer part of the script: the waiter reads it from its environment (`ISONOMIC_RELAUNCH_OPEN`).
- **A connection that closed early could be taken for a wrong release** and held back a day. Fewer bytes than the feed lists is a download that did not arrive: logged, tried at the next check.
- **"The folder cannot be written" stayed on Home after the folder was put right**, when the next download then failed on the network. It goes as soon as the folder check passes.
- **A system version that could not be read at one launch withdrew a staged release** on macOS. Whether the feed still lists a staged release is asked by version, build and SHA-256 only (`Feed::lists`).
- **An app the system runs from a place of its own** (opened where it was downloaded, never moved) counted as installed. It no longer updates.
- **Docs:** the spec says the tooltip adds the version to the name; wording.
- **Checked on Linux:** `crates/updates/tests/cut_short.rs`, `tests/disk_image.rs`, `tests/install.rs`, `feed.rs` and `relaunch.rs` have a test for each of the above in the `updates` crate.
- **Not checked:** the relaunch's waits still have no test and have not run against a real engine. macOS and Windows have still not run.
- **Limits, new or newly written down:**
  - On Windows the swap happens while the engine and its services still run; if the system refuses to rename a folder with a running program in it, the click fails, is undone and is said. To be seen on Windows.
  - The note of a refused release holds one release: a second refusal takes the first one's place.
  - A swap that was put back is only logged.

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
- `status.md` is split to stay under the size limit: earlier entries are in `history.md`.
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
