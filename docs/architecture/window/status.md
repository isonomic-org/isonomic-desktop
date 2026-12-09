# Window: status

Newest first.

Older entries: `history-10.md`, then `history-9.md`, then `history-8.md`, then `history-7.md`, then `history-6.md`, then `history-5.md`, `history-4.md`, `history-3.md`, `history-2.md` and `history.md`.

## 2026-12-09 · Recover your account from a kit file and its 24 words (desktop #97, gap 5)

- **What:** "Recover existing account" on the "Get started" screen opens "Recover your account" (`shell::onboarding::recover`): "Choose kit file…" (read off the foreground thread: text, not empty, at most 64 KB), a field for the 24 words, and "Recover", which hands both to the engine (`identity.kit_restore`, through `Backend::restore_kit`). "Recover" stays off until a kit file is read and exactly 24 words of letters are typed; the field says how many there are. Whatever the engine refuses is said in its words (or the window's, for engine errors), and nothing changes: the file and the words stay for another try. Taken back, the engine's note shows with "Continue", the words are cleared from the field, and onboarding goes on as for a new account: the terms, the ID (the restored one), then the kit step, which shows the new kit to save, since a restore spends the old one. Back closes the card.
- **Deviations recorded:** the card is drawn with Isonomic UI's own components over the page, with no motion of its own; there is no designed screen for it yet. The engine may replace an ID this computer made but never used (`replace_unused`), since onboarding makes none before "Start new account". The words are never written anywhere.
- **Checked.** `crates/shell/tests/onboarding_recover.rs`: "Recover" asks nothing without a kit file and 24 words, and a file that is not text is refused before the engine is asked; a refusal is said, changes nothing and can be tried again; a restored ID clears the words and goes on to the terms; and over the SDK's in-memory engine, `EngineBackend::restore_kit` takes an exported kit back with its words and refuses, in plain words, one wrong word or a damaged file. Unit tests: only 24 words of letters count; a kit file is text that is neither empty nor too large. `tests/onboarding.rs`: the link opens the card, Back closes it, nothing is chosen. **Not checked:** the system's file picker (not driven in tests), and a restore against the real engine.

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
