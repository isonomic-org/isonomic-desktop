# Window: status, earlier entries (10)

Moved from `status.md` on 2026-12-09. Newest first. Older still: `history-9.md`.

## 2026-12-07 · A failed update click is said in its own words (desktop #94)

- **What:** `UpdateStatus` carries the last failed click's words (`click_answer`) beside their count, and `Shell::set_update` says those over the window when the count moves, not whatever `problem` holds by then.
- **Why:** the window sees only the newest state. A check that cleared or replaced the problem between the click's failure and the window's next look left the click unsaid, or said the check's problem as the click's answer.
- **Checked.** `crates/shell/tests/updates.rs` (seven tests): a click said when the problem has been cleared or replaced since.

## 2026-12-06 · Only a failed update click is said over the window (desktop #94)

- **What:** the shell no longer remembers that "Relaunch to update" was clicked. `UpdateStatus` carries the count of failed clicks, and `Shell::set_update` passes a message over the window exactly when that count has moved.
- **Why:** the remembered click was dropped when the button was seen back before the reason, so that failure was never said; and it was kept when a click changed nothing, so a later background problem was said as if it answered a click.
- **Checked.** `crates/shell/tests/updates.rs` (six tests): both cases, and the ones before.

## 2026-12-06 · A failed update click is said every time (desktop #94)

- **What:** Home's "Update not installed" notice now follows the updater's problem: it is there while the problem holds and goes when a release is staged or a relaunch begins (`HomeTab::replace_notice`). A click on "Relaunch to update" that fails is also said in a passing message over the window, on whichever tab is open, each time it fails, the same words or not.
- **Why:** the notice was shown once per wording, so a second identical failure left the button going busy and coming back with nothing said.
- **Checked.** `crates/shell/tests/updates.rs` (four tests).

## 2026-12-06 · The rail has an update button at its foot (desktop #94)

- **What:** while a later release is being downloaded the foot of the rail shows a busy icon button named "Update available"; once it is verified the button is named "Relaunch to update", carries a dot, and a click relaunches into the new version. It sits above the gear, at the bottom left of the window. Something that went wrong is a notice on Home, "Update not installed".
- **Where:** `shell::updates` (the button, `Shell::set_update`, `Shell::on_relaunch`); `rail_foot` now holds it and the gear. The window's `updates.rs` feeds it from the `updates` crate. The area is `../updates/`.
- **Deviation.** The names are the tooltip and the accessibility label: the rail holds icon buttons only.
- **Off the foreground thread:** finding the installed copy, the checks, the download, the swap and starting the waiter. The click only starts a task.
- **Checked.** `crates/shell/tests/updates.rs` (three tests), one test in the binary; the rest is in `../updates/status.md`.

## 2026-12-06 · Every computer has its logo; onboarding's models are the 3D repository's newest, and pinned

- **The problem:** the Mac mini (2024) onboarding shows had no logo on its lid. Its model had no logo piece at all; nor had eleven more of the 23 enclosures (both Mac Pros, the Mac Studio, every MacBook Air, the 12-inch MacBook and both 2016 13-inch MacBook Pros).
- **Found:** the 3D repository (`isonomic-3d`) has those twelve re-rendered with their logo on its `main` at 4d1adbf (ff2642b there, its pull request 66). Each has the logo piece (`*_logo`) the other computers have, in the same material, so it takes the finish's colour and stays polished.
- **Replaced:** 25 of the 40 bundled models were older than that `main`: those twelve, the five drives and five pills, the Face ID tile, the holder and the padlock. The other fifteen were already its bytes. Every one is copied unchanged; none is edited and no logo is drawn in by hand.
- **The padlock** has a new piece, its key cylinder (`plug`). Its body is now every piece but the shackle, each by its own name (`kit::body`), so the cylinder moves with it and the order of the pieces in the file does not matter. Was: one run of vertices from the first piece to the last.
- **The pin:** `assets/onboarding/models.sha256` names the 3D repository commit the models are taken at and, for each model, its SHA-256, its path there and the last commit to change it. `crates/device3d/tests/bundled_models.rs` fails when a file is added, removed or not the pinned bytes, when a computer has no logo piece, and when a line's commit or source is not well formed or does not fit the file (a computer from `assets/apple/`, a drive from `assets/drives/drive_<name>/`, and so on; no source twice).
- **Checked against the 3D repository:** `every_line_matches_the_3d_repository` reads each line's source at the pin from a checkout (`ISONOMIC_3D_DIR`) and fails unless its bytes have the line's SHA-256 and the last commit to change it is the line's. Run here against a fresh clone: all 40 lines hold; a line given another commit fails.
- **Deviation.** That test is ignored by default: a build, and CI, has no checkout of the 3D repository. Nothing tells when the 3D repository moves ahead of the pin.
- **One name.** "The 3D repository" throughout, also in earlier entries, which said "the devices repository".
- **Also looked at:** the website repository has ten far smaller copies made for the web, not masters; the component library and the organisation's other repositories hold no model. The 3D repository's `assets/index.json` differs from 65e685e in one pill's colour only, so `machines.rs` stands.
- **Seen:** old and new drawn side by side with `device3d` on Linux (the four desktop computers from in front and above, a laptop, the drives, pills, tile, holder and padlock). Not seen in the window on a Mac.

## 2026-12-06 · Third review pass: the version program is not waited for; the kit file is its owner's; a link has a longest size

- **Found by the architecture review** (`../review/architecture.md`, F2, F7, F5).
- **Launch.** Problem reports ran the system's version program and waited for it before the window opened. It now runs on its own thread (`problems::version_later`) and fills the version in when it answers.
- **Deviation.** A report written in the first moments of a launch, before the program answers, names the system ("macos") and not its version.
- **Kit file.** `onboarding/calls.rs` writes it readable and writable by its owner only, also over a file already there.
- **Deep links.** `apps::link_target` answers nothing for a link over 4096 bytes (`LINK_MAX`), so it is handed to no app and not kept.
- **Not done:** the login agent's sync still runs before the window opens (F2 says what has to wait for it).
- **Checked.** One test each: `problems` in the binary; `onboarding::calls` and `apps` in `shell`.

## 2026-12-06 · The window's size is written once a resize settles; a link from outside is not written to the log

- **Found by the architecture review** (`../review/architecture.md`, rows 9 and 11).
- **Window size.** Every bounds event started its own background task that wrote `settings/window.json`, so a drag wrote it many times a second, two writes could land out of order and keep an older size, and a crash mid-write could leave half a file. `window_size::Keeper` is one thread: it writes the newest size once none has followed it for `ui::tokens::window_size_settle()` (400 ms), by rename.
- **Deviation.** A size changed in the last 400 ms before Quit is not kept; the one before it is.
- **Deep links.** A link no app opens was written whole to the window log, which a problem report can quote. The log now says only the app the link names, and only when that is a short plain name (`apps::link_label`). Links waiting for an app that is not built yet are capped at 8, newest kept (`apps::PENDING_LINKS_MAX`).
- **Not done:** links still reach an app while onboarding is in front (row 11's third part).
- **Checked.** `window_size` (two tests) in the binary; `apps` (two tests) in `shell`.

## 2026-12-05 · The Mac's name is read off the foreground thread; a report address with `@` is refused

- **Found by the architecture review** (`../review/architecture.md`).
- **Rule 3:** onboarding ran the system's name program and waited for it while its view was built, on the foreground thread. `onboarding/device.rs` now reads it on a background task; the view says "This Mac" until it arrives, and when it can't be read, as before.
- **Report sender:** `http://127.0.0.1:80@other.host/` passed as this Mac's loopback, so a report and its key could go to another host in plain HTTP. `reports::send` now refuses an empty host and any address with a name before `@`, for HTTPS too. Only a run-time `ISONOMIC_REPORTS_URL` could have carried one.
- **Checked.** `onboarding::device` and `tests/send.rs` in `reports`.
