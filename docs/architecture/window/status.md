# Window: status

Newest first.

Older entries: `history-9.md`, then `history-8.md`, then `history-7.md`, then `history-6.md`, then `history-5.md`, `history-4.md`, `history-3.md`, `history-2.md` and `history.md`.

## 2026-12-09 · The shell's drawing and the window's small parts in their own files

- **What:** no behaviour change. `impl Render for Shell` and `catalog_icon` move from `crates/shell/src/lib.rs` to `crates/shell/src/view.rs`; the settings store over the Capsule, the app crate lists, the login switch, the key bindings, the launch timers (the watchdog's beat and the crash-loop guard's good-launch note), the menus, the notices and the report sender move from `bin/isonomic-desktop/src/main.rs` to `bin/isonomic-desktop/src/parts.rs`, called in the same order as before.
- **Why:** both files were within a few hundred bytes of the 20 KB limit; they are now about 15 KB and 16 KB.
- **Checked.** `cargo clippy --all-targets --all-features -- -D warnings`, the plain build, and `cargo test --all-features -p shell -p isonomic-desktop` unchanged.

## 2026-12-09 · The editor moves to its release candidate

- **What:** the workspace takes the editor at its release candidate, tag `v1.0.0-rc.2` (the commit `6814a37`), instead of a commit of the first candidate. The lock changes only in the editor's own crates; there is still one Isonomic UI, one copy of its icon assets, and the same Loro versions. `UI_REF` stays at 60d3866 and the sibling-checkout patch of the editor's Isonomic UI address still applies.
- **Checked.** The workspace builds with the sibling checkouts at their pins, passes formatting, clippy and its tests.

## 2026-12-09 · The window builds with the editor

- **What:** the `ui` crate takes the editor (`isonomic-editor`, pinned to a release tag) and re-exports it as `ui::editor`, so the window and the apps it shows can put a document, comment or composer editor on screen with the same components and theme. `UI_REF` in this repository pins Isonomic UI at 60d3866, the commit the editor is built on (the SDK's `UI_REF` is older); `SDK_REF`, `CHAT_REF` and `CAPSULE_REF` stay where they are. The workspace manifest patches the editor's Isonomic UI address to the sibling checkout, so the build holds one copy of the library (its icon assets can only be linked once).
- **Why:** without the patch the build does not resolve (two copies of the icon assets); without the newer Isonomic UI the editor does not compile (it uses the press states and the underline and strike-through text ranges).
- **Deviation recorded:** `UI_REF` here overrides the SDK's until the SDK moves to 60d3866 or later; then `UI_REF` here goes and the SDK's pin applies again. The release workflow's manifest test now also accepts HTTPS addresses, which need no key.
- **Checked.** The workspace builds, passes clippy and its tests with the editor in the build. **Not checked:** the editor on screen in the window; nothing shows one yet.

## 2026-12-09 · Apps get the person's token for an approval, only while the person acts in them (desktop #97, gap 3)

- **What:** each app's context gets `ShellUserActions` over the shell's own client (`shell::user_input`), so an app can ask for the token it needs to decide an approval (`AppContext::user_action`, minted by the engine's `approvals.user_action`). The gate is armed by capture-phase listeners on the app tab's root: a mouse press or release, or a key press (not a repeat) or release; a focused button clicks on the release of Enter or Space. Pointer events reach a tab only while it is on screen under the pointer, key events only while focus is inside it, and the window must be active. The gate is cleared at the end of that event's dispatch (even if the window is gone by then), the first ask takes it, and only an ask on the thread that dispatched the input counts. So one input mints at most one token, and an app's timers, streams, model output or background tasks don't get one while the app asks only from its controls.
- **Not a defence against an app that fakes input to itself:** an app runs in the window's process and could dispatch synthetic input into its own tab. The engine checks each token against one approval, once.
- **Deviation recorded:** a keyboard binding that the window dispatches as an action, rather than as a key event, does not arm the gate. Allow and Deny by click, or by Enter or Space on a focused button, do.
- **Chat:** Chat at the current `CHAT_REF` already asks for the token inside its approval card's handlers, so Allow and Deny (by click, or by the card's keys on a focused card) now work in the window. An approval card that expires asks from a timer and is refused, so the approval stays pending and Chat says "Allow again from this window."
- **Ask inside the handler:** the gate closes at the end of the input's dispatch, so an ask from a subscription, an observer or a deferred callback that the handler sets off is refused; an app asks synchronously in its handler, as Chat does.
- **Checked.** `crates/shell/tests/user_actions.rs`: an ask outside a click is refused (`no_user_input`) and nothing reaches the engine; an ask from the app's own click handler is minted by the shell's client; an ask after the click is refused again; Enter on the focused button, its press and release dispatched as two events, gets a token, and an ask after it is refused. `shell::user_input`'s unit tests: one input lets one app ask once; an ask from another thread during the input does not take the gate.

## 2026-12-09 · Home has a search field across the loaded apps (desktop #97, gap 6)

- **What:** `shell::search::Search`, at the top of Home: a field, and under it each loaded app's answers to `Shell::search`, asked again at every change and whenever Home comes back on screen (apps load and unload while it is away). A hit shows its title and its second line; picking it hands its link to `Shell::open_link`, which selects that app and opens the hit there; a link that names no mounted app opens the app that gave the hit. An empty field lists nothing; a search with no answers says "Nothing found for …".
- **Deviation recorded:** only loaded apps are asked (as `Shell::search` already did): an app not opened since launch, or unloaded, answers nothing until it is opened. Chat at the current `CHAT_REF` answers no search yet, so today only apps that answer show hits.
- **Checked.** `crates/shell/tests/search.rs`, all through the field: typed before any app is loaded it says nothing was found; once the SDK's smallest app is loaded, Home coming back lists its one matching hit for the same words; picking it selects that app and opens the hit's link there; the field emptied by hand lists nothing. **Not tested:** an app unloaded by the cap, and a link that names no mounted app. Hits are asked again only when the field changes or Home comes back, not while Home stays on screen.

## 2026-12-08 · The self-check goes on where the window cannot be rendered to an image (desktop #100)

- **What:** `self_check::screens::renders` asks once per run whether the window can be rendered to an image. Only the platform's own "not implemented" answer counts as cannot; any other rendering error is still a failure of the step that renders. Where it cannot, the check build's icon step says `icons: drawing skipped: …` and the self-check goes on to the prompt, Stop, Continue and key steps; the full pass says `full pass; no screenshots: …` once at its start and then takes none, instead of a line for every screenshot.
- **Why:** on Linux the check build always failed at the icon step ("render_to_image not implemented for this platform"), so its later steps never ran there, while the plain build passed the same run.
- **Deviation recorded:** a build or run that takes no screenshots (the plain build, or no Capsule directory) now says so once at the start, not once per screenshot.
- **Checked.** A unit test: only the platform's "not implemented" counts as a system that cannot render. **Not checked:** the prompt self-check of the check build on Linux with a virtual display and the real engine (the test platform renders to an image, so it cannot stand in); #100 stays open for that run.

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
