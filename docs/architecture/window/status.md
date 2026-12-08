# Window: status

Newest first.

Older entries: `history-8.md`, then `history-7.md`, then `history-6.md`, then `history-5.md`, `history-4.md`, `history-3.md`, `history-2.md` and `history.md`.

## 2026-12-08 · A relaunch's waits are in the window's log; the click writes nothing on the foreground thread (desktop #94)

- **What:** `lifecycle::quit_once_stopped` writes each wait that passes to the window's log (`reports::log::line`, in the background), and the 20 s wait covers the request to stop as well as the stop. The click's note of a good launch (`LaunchGuard::survived`) is written in the background task that replaces the installed copy.
- **Why:** the waits went to standard error only, which an app opened from the desktop keeps nowhere; an engine that never answered the request was waited for without a line and never asked again; the note was a file write on the foreground thread.
- **Deviation recorded:** the update button's tooltip is its name with the version after it ("Relaunch to update: Isonomic 0.9.1 (231)"); its accessibility label is the name alone.
- **Checked.** `bin/isonomic-desktop/src/updates/wiring.rs` still passes (quit and a good launch only once the install was replaced). **Not checked:** the waits have no test and have not run against a real engine.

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

## 2026-11-29 · Setup is kept when the person presses Finish

- **The problem:** setup kept starting again from the logo. The Capsule's "set up" marker (`settings/setup-done`) was written only at handover, after the setup step had followed the first model download to its end and the app's window had opened. Quitting while a model downloaded, or anything that stopped the window on the way into the app, left the Capsule not set up, so the next launch showed onboarding again, and with it the ID steps.
- **Changed:** `EngineBackend::marking_set_up` takes a hook from `main.rs` that writes the marker, and `finish` calls it, off the foreground thread, when the person presses Finish. Handover still writes it too. A write that fails is ignored, as at handover.
- **Not fixed here:** a launch that fails at the Face ID step, before Finish, still starts again. Making the ID uses the system keychain from the engine; that side is the Capsule's and has its own request.

## 2026-11-29 · "Why no password?" is an alert, as on frame 04

- **Changed:** the passkey screen's outlined "Why no password?" button is now the info alert of frame 04 (616:87): the grey card with the Carbon "information" icon, its bold title and the line under it, laid out by the same `note` the later steps use. It sits 24 under the card of what happens next, as in the frame.
- **Deviation kept:** its words are the frame's, and like the rest of this screen they are not true of the engine's ID yet (no passkey, no secure enclave). Listed with the other untrue copy below.
- **Get started:** already as frame 02 (448:4): one pill and the centred "Recover existing account" link under it. Nothing to change.

## 2026-11-28 · Self-check step 12 reviews the sample report at once

- **The problem-report notice step** (`self_check/full/more.rs`, `notice_screen`) failed on three of five Mac builds with no change to its code ("no notice opened within 10s"). It only marked reports due, so the review ran on the shell's next draw, and a window that is not on screen may not draw in time. The step now calls `ProblemReports::review` itself after `watch_reports`; the draw's own review finds the notice already chosen and opens nothing more. The app's own behaviour is unchanged. Not yet confirmed on the Mac: the next build's self-check will tell.

## 2026-11-27 · Pins on harness d7d8ab6

- **Pins.** SDK `acacbbb` and Chat `8893743`, both on harness `d7d8ab6`, the engine's (capsule `bd026f9`). With that harness a chat session with nothing connected is not offered the connection tools, so the small local model answers plain requests instead of saying it has no tool connected. No window code change.

## 2026-11-27 · Onboarding shows the Mac it is on

- **The computer is this Mac's.** Onboarding's 3D computer was always the 13-inch MacBook Pro (2020). It is now the enclosure of the Mac the window is on, from the 3D repository: `onboarding::machine` asks the Mac for its model identifier (`sysctl -n hw.model`, off the foreground thread, where the model was already read) and looks it up in `onboarding/machines.rs`, a table of 100 identifiers over 23 enclosures made from that repository's `assets/index.json` at `65e685e`: every MacBook, MacBook Air and MacBook Pro from 2015, the iMacs, the Mac minis, Mac Studio and the Mac Pros. `laptop::Scene::load` reads that enclosure's model and colours it in the finish the table gives it (silver where the Mac comes in silver).
- **A Mac the table does not know** is shown as the newest enclosure of its line (a `MacBookAir…` as the 13-inch Air of 2022, an `iMac…` as the 24-inch); one that names no line (a virtual machine, a Mac newer than the table) as the design's laptop, as before.
- **Everything else is as it was**: the canvas, the camera (from 12° up, filling 84 % of a 4:3 frame), the flight, the turns and the lit display, which a Mac with no display of its own does not have. The design draws a laptop, and the code keeps that word.
- **The colour is the enclosure's, not this Mac's.** A Mac does not say what colour it is, so a space grey one is shown silver.
- **`ISONOMIC_MAC_MODEL`** names another identifier, to see its model on this Mac.
- **The models** are `assets/onboarding/macs/*.glb`, the 3D repository's `model.glb` of each enclosure, unchanged: 18 MB more in the repository, and built into the app like the rest of onboarding's models, so once for each of the universal app's two architectures. Kept beside the app in `Resources` they would be there once; that is a change to the bundle and is not made here.
- **Not approved one by one.** The 3D repository's `catalog/approvals.toml` approves no enclosure yet; these are shown on Omar's word that onboarding shows the person's own Mac. Nothing is marked approved there by this change.
- **Pictures.** `ONBOARDING_SHOTS_MACS=1` with `ONBOARDING_SHOTS` writes every enclosure as the window shows it at rest.
- **Checked.** `onboarding::machine`: a known Mac is its own enclosure, an unknown one its line's newest or the design's laptop, every identifier's enclosure has a model that reads and a finish. `onboarding::laptop`: every enclosure draws on the laptop's canvas. On the Intel Mac (`MacBookPro15,1`, the 15-inch of 2018) the window shows the 15-inch enclosure; pictures of the first screen taken as an Air, an iMac, a Mac mini, a Mac Studio and both Mac Pros.

## 2026-11-27 · Onboarding's models from the catalogue; its integrations connect

- **Pins.** SDK `91c8d2a` (Isonomic UI `6e0c4a5`, unchanged), for `models.catalogue`, `models.remove` and `connections.*`. Chat stays at `67150eb`.
- **One layer for the models and the connections** (`shell::workspace`): the catalogue, downloads, removal, and the connections' list, add, sign-in, removal and changes (from `connections().changes()`). The window's is `workspace::engine::EngineWorkspace` over the shell's client. Onboarding's `Backend` builds on it; Settings can call it as it is. No Settings screen is in this change: another change builds it.
- **Turn on local AI models** lists `models.catalogue`: every local model, not only the recommended one and what is installed. Each row's line is the publisher, the model's `about` and its size. Beside it, a pill says Recommended (`fits`) or Not recommended, with the library's "i" in it; pointing at the "i" shows `fit_reason` in the library's tooltip. The tabs are the kinds the catalogue has (from each model's capabilities), not a fixed list. The model the engine would start with is switched on when it fits; installed ones stay on and fixed. "Setting up your workspace" starts every model switched on and follows the first, as before.
- **Add integrations** lists the connector catalogue (`shell::connectors`, its rows as data in `connectors/table.rs`): key, name, line, logo, server, how it signs in, and whether it is available. Available: GitHub, Hugging Face, Supabase and Zapier with a pasted token; Linear, Notion, Jira, Confluence, Sentry, Vercel, Cloudflare, Airtable, monday.com, Intercom, Stripe, PayPal and Webflow in the browser; the design app's own server on this Mac at its loopback address; and a custom server by URL or command. Coming soon, with the tag where "Connect" would be: Gmail, Google Drive, Docs and Calendar, Figma's remote server, Slack, Dropbox, Box, Outlook, Teams, OneDrive, Salesforce, HubSpot, Zoom, Asana, Canva and Square (each needs a registered developer app or an allowlist).
- **Connecting.** "Connect" marks a connector, as the design's button did; several can be. One that takes a token or an address shows its field in the row when "Connect" is pressed, and is on once something is typed there. "Setting up your workspace" adds each with `connections.add`; one that answers `needs_sign_in` has the engine's sign-in page opened in the browser (`open_url`). A token goes to the engine as the connection's secret only: it is never logged and never kept with the choices, which keep connector keys.
- **Deviations.** The rows and the motion are the design's; the only things added to them are the pill with its "i", the "Coming soon" tag, and a token row's field once its "Connect" is pressed. The list scrolls, as the catalogue is longer than the panel. Onboarding has left its integrations step when the connections are added, so the rows there do not follow `changes()`; the workspace layer gives the changes to whatever lists them next. The tabs of "Add integrations" are the catalogue's categories, not the design's four. The design's Loom and Mailchimp rows are gone: neither is in the catalogue.
- **Not checked live.** The connector addresses come from the vendors' documentation, not from a call to each.
- **Checked.** `tests/workspace.rs` against the SDK's test engine: the catalogue's pills, their reasons and tabs; two models downloaded and one removed, with the engine's refusal as said; a token connector ready with its secret; a browser connector signed in, its change and a failure followed, and removed. `tests/onboarding_backend.rs`: every model switched on fetched, a browser connector added with its sign-in page opened, and a token connector that asks for its token first, never signs in, and keeps no token in the choices.

