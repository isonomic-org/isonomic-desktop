// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! The window's small parts that `main` wires together: the settings store
//! over the Capsule, the app crates compiled in, the login switch, the
//! licence notices, the problem-report sender, the key bindings, the launch
//! timers and the menus.

use std::sync::Arc;

use engine_link::agent::LoginAgent;
use engine_link::settings::FileSettings;
use isonomic_app::{Registration, SettingsStore};
use shell::finder::Command;
use shell::menubar::LoginToggle;
use shell::settings::data_privacy::Shortcut;
use ui::{Action, AppContext as _, KeyBinding, Menu, MenuItem};

use crate::{Acknowledgements, CloseTab, Find, Hide, NextTab, OpenSettings, PreviousTab, Quit};

/// App settings in the Capsule, through the engine link.
pub struct CapsuleSettings(pub FileSettings);

impl SettingsStore for CapsuleSettings {
    fn get(&self, app: &str, key: &str) -> Option<serde_json::Value> {
        self.0.get(app, key)
    }

    fn set(&self, app: &str, key: &str, value: serde_json::Value) {
        self.0.set(app, key, value)
    }

    fn remove(&self, app: &str, key: &str) {
        self.0.remove(app, key)
    }
}

impl CapsuleSettings {
    /// Wait, for at most `within`, until every change so far is saved.
    /// Blocks: call it off the foreground thread.
    pub fn wait_written(&self, within: std::time::Duration) -> bool {
        self.0.wait_written(within)
    }

    /// How many changes `app`'s setting `key` has had since launch.
    pub fn changes(&self, app: &str, key: &str) -> u64 {
        self.0.changes(app, key)
    }
}

/// The app crates compiled into the window, so a crash can be blamed on
/// the app whose code it was in.
pub fn app_crates() -> Vec<reports::panic::AppCrate> {
    use isonomic_app::App as _;
    let chat = isonomic_chat::Chat::manifest();
    let mut crates = vec![reports::panic::AppCrate {
        prefix: reports::panic::crate_of::<isonomic_chat::Chat>(),
        id: chat.id,
        version: chat.version,
    }];
    #[cfg(feature = "example-app")]
    {
        let hello = hello_app::Hello::manifest();
        crates.push(reports::panic::AppCrate {
            prefix: reports::panic::crate_of::<hello_app::Hello>(),
            id: hello.id,
            version: hello.version,
        });
    }
    crates.extend(more_apps::app_crates());
    crates
}

/// The first-party app crates compiled into the window. The lineup puts
/// them in rail order.
pub fn first_party() -> Vec<Registration> {
    let mut apps = vec![
        isonomic_app::register::<isonomic_chat::Chat>(),
        #[cfg(feature = "example-app")]
        isonomic_app::register::<hello_app::Hello>(),
    ];
    apps.extend(more_apps::apps());
    apps
}

/// The menu's switch, backed by the login agent.
pub struct AtLogin(pub Arc<LoginAgent>);

impl LoginToggle for AtLogin {
    fn enabled(&self) -> bool {
        self.0.enabled()
    }

    fn set_enabled(&self, on: bool) -> Result<(), String> {
        self.0
            .set_enabled(on)
            .map(|_| ())
            .map_err(|error| error.to_string())
    }
}

/// The licence notices the app carries: `Contents/Resources/NOTICES.txt`,
/// beside `Contents/MacOS/` where the window runs. None outside a bundle.
pub fn notices() -> Option<String> {
    let exe = std::env::current_exe().ok()?;
    let contents = exe.parent()?.parent()?;
    std::fs::read_to_string(contents.join("Resources").join("NOTICES.txt")).ok()
}

/// The problem-report sender, when this build has a destination.
pub fn report_sender() -> Option<reports::send::HttpSender> {
    let to = reports::send::Destination::configured()?;
    match reports::send::HttpSender::new(to) {
        Ok(sender) => Some(sender),
        Err(error) => {
            reports::log::line(&format!("no report sender: {}", error.kind()));
            None
        }
    }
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
    // An app that has the focus may bind the search box's key too, and its
    // binding would win: the window takes the key before any binding.
    let shell = shell.clone();
    cx.intercept_keystrokes(move |event, on, cx| {
        if on.window_handle() != window || !shell.read(cx).takes_key(&event.keystroke) {
            return;
        }
        cx.stop_propagation();
        let shell = shell.clone();
        on.defer(cx, move |window, cx| {
            shell.update(cx, |shell, cx| shell.toggle_finder(window, cx))
        });
    })
    .detach();
}

/// The keys `bind_keys` binds, as Keyboard shortcuts lists them.
pub fn shortcuts() -> Vec<Shortcut> {
    let find = ("Search apps, settings and commands", shell::finder::KEY);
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
    let command = |name, icon, keys, action| Command {
        name,
        icon,
        keys,
        action,
    };
    vec![
        command(
            "Open Settings",
            "settings",
            Some(SETTINGS_KEY),
            Box::new(OpenSettings),
        ),
        command(
            "Next tab",
            "arrow-right",
            Some(NEXT_TAB_KEY),
            Box::new(NextTab) as Box<dyn Action>,
        ),
        command(
            "Previous tab",
            "arrow-left",
            Some(PREVIOUS_TAB_KEY),
            Box::new(PreviousTab),
        ),
        command(
            "Close the tab",
            "close",
            Some(CLOSE_TAB_KEY),
            Box::new(CloseTab),
        ),
        command(
            "Acknowledgements",
            "document",
            None,
            Box::new(Acknowledgements),
        ),
        command(
            "Hide the window",
            "view-off",
            Some(HIDE_KEY),
            Box::new(Hide),
        ),
        command("Quit Isonomic", "power", Some(QUIT_KEY), Box::new(Quit)),
    ]
}

/// The key that quits.
pub const QUIT_KEY: &str = "cmd-q";
/// The key that hides the window.
pub const HIDE_KEY: &str = "cmd-w";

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

/// The watchdog's beat each second, from the foreground thread; and, once
/// the launch has lasted long enough, a note that it was a good one.
pub fn keep_time(
    beat: reports::watchdog::Beat,
    guard: Arc<reports::guard::LaunchGuard>,
    cx: &mut ui::App,
) {
    // The watchdog's beat comes from this thread, so a stuck frame shows.
    cx.spawn(async move |cx| loop {
        cx.background_executor()
            .timer(std::time::Duration::from_secs(1))
            .await;
        beat.beat();
    })
    .detach();
    // A launch that lasts this long resets the crash-loop guard.
    let survived = guard;
    cx.spawn(async move |cx| {
        cx.background_executor()
            .timer(std::time::Duration::from_secs(
                reports::guard::SURVIVED_SECS,
            ))
            .await;
        survived.survived();
    })
    .detach();
}

/// The app menu.
pub fn set_menus(cx: &mut ui::App) {
    cx.set_menus([Menu::new("Isonomic").items([
        MenuItem::action("Acknowledgements", Acknowledgements),
        MenuItem::separator(),
        MenuItem::action("Hide Isonomic", Hide),
        MenuItem::separator(),
        MenuItem::action("Quit Isonomic", Quit),
    ])]);
}

/// Show the view document `ISONOMIC_PREVIEW_VIEW` names in the Preview tab:
/// a file of view markup, or `sample` for the bundled one. With developer
/// tabs on and nothing named, the sample. The file is read
/// off the foreground thread; one that cannot be read is said in the tab.
pub fn preview_from_env(
    window: ui::AnyWindowHandle,
    shell: ui::Entity<shell::Shell>,
    developer: bool,
    cx: &mut ui::App,
) {
    let named = std::env::var_os("ISONOMIC_PREVIEW_VIEW");
    let Some(named) = named.or_else(|| developer.then(|| "sample".into())) else {
        return;
    };
    cx.spawn(async move |cx| {
        let (title, source) = cx.background_spawn(async move { read_view(&named) }).await;
        let _ = cx.update_window(window, |_, window, cx| {
            shell.update(cx, |shell, cx| {
                shell.open_preview(title, &source, window, cx);
            })
        });
    })
    .detach();
}

/// The title and markup of the view at `named`.
fn read_view(named: &std::ffi::OsStr) -> (String, String) {
    if named == "sample" {
        return ("Sample".to_owned(), shell::preview::SAMPLE.to_owned());
    }
    let path = std::path::Path::new(named);
    let title = path
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_else(|| "View".to_owned());
    match read_capped(path) {
        Ok(source) => (title, source),
        Err(e) => {
            let why = format!("Could not read {}: {e}", path.display());
            (title, error_view(&why))
        }
    }
}

/// The file's text, refused when it is longer than a view may be.
fn read_capped(path: &std::path::Path) -> std::io::Result<String> {
    use std::io::Read as _;
    let limit = ui::views::Limits::default().max_source as u64;
    let mut text = String::new();
    std::fs::File::open(path)?
        .take(limit + 1)
        .read_to_string(&mut text)?;
    if text.len() as u64 > limit {
        return Err(std::io::Error::other(format!(
            "it is longer than a view may be ({limit} bytes)"
        )));
    }
    Ok(text)
}

/// A one-line view that says what went wrong.
fn error_view(why: &str) -> String {
    let text: String = why
        .chars()
        .filter(|c| !matches!(c, '<' | '>' | '{' | '}' | '&'))
        .collect();
    format!("<View version=\"0.1\"><Callout tone=\"danger\">{text}</Callout></View>")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sample_is_bundled() {
        let (title, source) = read_view(std::ffi::OsStr::new("sample"));
        assert_eq!(title, "Sample");
        assert_eq!(source, shell::preview::SAMPLE);
    }

    #[test]
    fn a_file_is_read_with_its_name_as_the_title() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Team plan.view");
        std::fs::write(&path, "<View version=\"0.1\"><Text>Hi</Text></View>").unwrap();
        let (title, source) = read_view(path.as_os_str());
        assert_eq!(title, "Team plan");
        assert!(source.contains("<Text>Hi</Text>"));
    }

    #[test]
    fn a_file_longer_than_a_view_may_be_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("big.view");
        let limit = ui::views::Limits::default().max_source;
        std::fs::write(&path, "x".repeat(limit + 1)).unwrap();
        let (_, source) = read_view(path.as_os_str());
        assert!(source.contains("longer than a view may be"), "{source}");
    }

    #[test]
    fn a_file_that_cannot_be_read_is_said_in_the_view() {
        let (_, source) = read_view(std::ffi::OsStr::new("/no/such/<dir>/x.view"));
        assert!(source.starts_with("<View version=\"0.1\"><Callout tone=\"danger\">Could not read"));
        assert!(!source.contains("<dir>"));
    }
}
