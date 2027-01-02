// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! What the window can do from anywhere: one table of commands, with their
//! names, keys and icons, that the search box, the app menu and the
//! Keyboard shortcuts page all show; the key bindings; and what serves them.

use shell::finder::Command;
use shell::settings::data_privacy::Shortcut;
use ui::appearance::Mode;
use ui::{Action, AppContext as _, KeyBinding, Menu, MenuItem};

use crate::{
    Acknowledgements, CloseTab, Find, ForgetHabits, ForgetRecent, GetModel, Hide,
    KeyboardShortcuts, MatchSystem, NewChat, NextTab, OpenSettings, PreviousTab, Quit, UseDark,
    UseLight,
};

/// What the search box is called where it can be opened from.
const SEARCH: &str = "Search apps, chats, settings and commands";

/// The link to an empty chat.
const NEW_CHAT: &str = "isonomic://chat/new";

/// The link that opens a session of `app`; none for an app without such
/// links.
pub fn session_link(app: &str, session: &str) -> Option<String> {
    use isonomic_app::App as _;
    (app == isonomic_chat::Chat::manifest().id).then(|| format!("isonomic://chat/s/{session}"))
}

/// The window's keys: Quit, Hide, Settings (Cmd-, on the Mac, Ctrl-,
/// elsewhere), the open tabs' and the search box's.
pub fn bind_keys(cx: &mut ui::App) {
    cx.bind_keys([
        KeyBinding::new(QUIT_KEY, Quit, None),
        KeyBinding::new(HIDE_KEY, Hide, None),
        KeyBinding::new(SETTINGS_KEY, OpenSettings, None),
        KeyBinding::new(NEXT_TAB_KEY, NextTab, None),
        KeyBinding::new(PREVIOUS_TAB_KEY, PreviousTab, None),
        KeyBinding::new(CLOSE_TAB_KEY, CloseTab, None),
        KeyBinding::new(shell::finder::KEY, Find, None),
    ]);
}

/// Serve the keys of the open tabs, the search box and Settings on `shell`,
/// in `window`.
pub fn on_shell_keys(
    window: ui::AnyWindowHandle,
    shell: &ui::Entity<shell::Shell>,
    cx: &mut ui::App,
) {
    type Act = fn(&mut shell::Shell, &mut ui::Window, &mut ui::Context<shell::Shell>);
    fn serve<A: ui::Action>(
        window: ui::AnyWindowHandle,
        shell: &ui::Entity<shell::Shell>,
        act: Act,
        cx: &mut ui::App,
    ) {
        let shell = shell.clone();
        cx.on_action(move |_: &A, cx| {
            let shell = shell.clone();
            // After the key's own dispatch, which holds the window.
            cx.defer(move |cx| {
                let _ = cx.update_window(window, |_, window, cx| {
                    shell.update(cx, |shell, cx| act(shell, window, cx))
                });
            });
        });
    }
    serve::<NextTab>(window, shell, |s, w, cx| s.step_tab(false, w, cx), cx);
    serve::<PreviousTab>(window, shell, |s, w, cx| s.step_tab(true, w, cx), cx);
    serve::<CloseTab>(window, shell, |s, w, cx| s.close_shown_tab(w, cx), cx);
    serve::<OpenSettings>(window, shell, |s, w, cx| s.show_settings(w, cx), cx);
    serve::<Find>(window, shell, |s, w, cx| s.toggle_finder(w, cx), cx);
    serve::<NewChat>(
        window,
        shell,
        |s, w, cx| {
            s.go_to_link(NEW_CHAT, w, cx);
        },
        cx,
    );
    serve::<KeyboardShortcuts>(
        window,
        shell,
        |s, w, cx| s.show_settings_page("keyboard-shortcuts", w, cx),
        cx,
    );
    serve::<GetModel>(
        window,
        shell,
        |s, w, cx| s.show_settings_tab("models", Some(1), w, cx),
        cx,
    );
    serve::<ForgetRecent>(window, shell, |s, _, _| s.forget_recent(), cx);
    serve::<ForgetHabits>(window, shell, |s, _, _| s.forget_habits(), cx);
    serve::<UseLight>(window, shell, |s, _, cx| s.use_mode(Mode::Light, cx), cx);
    serve::<UseDark>(window, shell, |s, _, cx| s.use_mode(Mode::Dark, cx), cx);
    serve::<MatchSystem>(window, shell, |s, _, cx| s.use_mode(Mode::System, cx), cx);
    // An app that has the focus may bind the search box's keys too, and its
    // binding would win: the window takes them before any binding.
    let shell = shell.clone();
    cx.intercept_keystrokes(move |event, on, cx| {
        if on.window_handle() != window {
            return;
        }
        let key = shell.update(cx, |shell, cx| shell.box_key(&event.keystroke, on, cx));
        let Some(key) = key else {
            return;
        };
        cx.stop_propagation();
        let shell = shell.clone();
        on.defer(cx, move |window, cx| {
            shell.update(cx, |shell, cx| shell.press_box_key(key, window, cx))
        });
    })
    .detach();
}

/// The keys `bind_keys` binds, as Keyboard shortcuts lists them.
pub fn shortcuts() -> Vec<Shortcut> {
    let find = (SEARCH, shell::finder::KEY);
    let commands = commands();
    let keyed = commands.iter().filter_map(|c| Some((c.name, c.keys?)));
    std::iter::once(find)
        .chain(keyed)
        .map(|(name, keys)| Shortcut {
            name: name.into(),
            keys: keys.into(),
        })
        .collect()
}

/// What the window can do from anywhere, as the search box lists it.
pub fn commands() -> Vec<Command> {
    let plain = |name, icon, words, action| Command {
        name,
        icon,
        keys: None,
        words,
        suggested: false,
        in_settings: false,
        action,
    };
    let keyed = |keys, command| Command {
        keys: Some(keys),
        ..command
    };
    let in_settings = |suggested, command| Command {
        suggested,
        in_settings: true,
        ..command
    };
    let theme: &[&str] = &["theme", "night", "appearance"];
    vec![
        in_settings(
            true,
            keyed(
                SETTINGS_KEY,
                plain(
                    "Open Settings",
                    "settings",
                    &["preferences"],
                    Box::new(OpenSettings) as Box<dyn Action>,
                ),
            ),
        ),
        Command {
            suggested: true,
            ..plain("New chat", "chat", &["ask", "prompt"], Box::new(NewChat))
        },
        in_settings(
            true,
            plain(
                "Get a model",
                "download",
                &["download", "local ai"],
                Box::new(GetModel),
            ),
        ),
        in_settings(
            true,
            plain(
                "Show keyboard shortcuts",
                "keyboard",
                &["hotkeys"],
                Box::new(KeyboardShortcuts),
            ),
        ),
        in_settings(false, plain("Light", "light", theme, Box::new(UseLight))),
        in_settings(false, plain("Dark", "asleep", theme, Box::new(UseDark))),
        in_settings(
            false,
            plain("Match the system", "laptop", theme, Box::new(MatchSystem)),
        ),
        keyed(
            NEXT_TAB_KEY,
            plain("Next tab", "arrow-right", &[], Box::new(NextTab)),
        ),
        keyed(
            PREVIOUS_TAB_KEY,
            plain("Previous tab", "arrow-left", &[], Box::new(PreviousTab)),
        ),
        keyed(
            CLOSE_TAB_KEY,
            plain("Close the tab", "close", &[], Box::new(CloseTab)),
        ),
        plain(
            "Forget recent items",
            "recently-viewed",
            &["clear history"],
            Box::new(ForgetRecent),
        ),
        plain(
            "Forget what search has learned",
            "erase",
            &["reset search", "habits"],
            Box::new(ForgetHabits),
        ),
        plain(
            "Acknowledgements",
            "document",
            &["licences", "licenses"],
            Box::new(Acknowledgements),
        ),
        keyed(
            HIDE_KEY,
            plain(
                "Hide Isonomic",
                "view-off",
                &["hide the window"],
                Box::new(Hide),
            ),
        ),
        keyed(
            QUIT_KEY,
            plain("Quit Isonomic", "power", &["exit"], Box::new(Quit)),
        ),
    ]
}

/// List them in the search box of `shell`, once its apps are in the lineup:
/// a new chat needs Chat.
pub fn offer(shell: &mut shell::Shell) {
    use isonomic_app::App as _;
    let mut commands = commands();
    if shell.app(&isonomic_chat::Chat::manifest().id).is_none() {
        commands.retain(|command| !command.action.partial_eq(&NewChat));
    }
    shell.offer_commands(commands);
}

/// The app menu: these commands, by their names in the table.
pub fn set_menus(cx: &mut ui::App) {
    let commands = commands();
    let item = |action: &dyn Action| {
        let command = commands.iter().find(|c| c.action.partial_eq(action));
        MenuItem::Action {
            name: command.map_or("", |command| command.name).into(),
            action: action.boxed_clone(),
            os_action: None,
            checked: false,
            disabled: false,
        }
    };
    cx.set_menus([Menu::new("Isonomic").items([
        item(&Acknowledgements),
        MenuItem::separator(),
        item(&OpenSettings),
        MenuItem::action(SEARCH, Find),
        MenuItem::separator(),
        item(&Hide),
        MenuItem::separator(),
        #[cfg(all(unix, feature = "test-sign-in"))]
        MenuItem::action(
            crate::test_version::START_OVER,
            crate::test_version::StartOver,
        ),
        item(&Quit),
    ])]);
}

/// The key that quits: Cmd-Q on the Mac, Ctrl-Q elsewhere.
#[cfg(target_os = "macos")]
pub const QUIT_KEY: &str = "cmd-q";
#[cfg(not(target_os = "macos"))]
pub const QUIT_KEY: &str = "ctrl-q";
/// The key that hides the window: Cmd-W on the Mac, Ctrl-W elsewhere.
#[cfg(target_os = "macos")]
pub const HIDE_KEY: &str = "cmd-w";
#[cfg(not(target_os = "macos"))]
pub const HIDE_KEY: &str = "ctrl-w";

/// The keys that show the open tab after and before the one on screen.
pub const NEXT_TAB_KEY: &str = "ctrl-tab";
pub const PREVIOUS_TAB_KEY: &str = "ctrl-shift-tab";
/// The key that closes the tab on screen.
#[cfg(target_os = "macos")]
pub const CLOSE_TAB_KEY: &str = "cmd-shift-w";
#[cfg(not(target_os = "macos"))]
pub const CLOSE_TAB_KEY: &str = "ctrl-shift-w";

/// The key that opens Settings.
#[cfg(target_os = "macos")]
pub const SETTINGS_KEY: &str = "cmd-,";
#[cfg(not(target_os = "macos"))]
pub const SETTINGS_KEY: &str = "ctrl-,";
