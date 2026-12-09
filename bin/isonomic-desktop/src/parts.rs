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
use shell::menubar::LoginToggle;
use ui::{KeyBinding, Menu, MenuItem};

use crate::{Acknowledgements, Hide, OpenSettings, Quit};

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

/// The app crates compiled into the window, so a crash can be blamed on
/// the app whose code it was in.
pub fn app_crates() -> Vec<reports::panic::AppCrate> {
    use isonomic_app::App as _;
    let chat = isonomic_chat::Chat::manifest();
    #[allow(unused_mut)]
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
    crates
}

/// The first-party app crates compiled into the window, in rail order.
pub fn first_party() -> Vec<Registration> {
    vec![
        isonomic_app::register::<isonomic_chat::Chat>(),
        #[cfg(feature = "example-app")]
        isonomic_app::register::<hello_app::Hello>(),
    ]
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

/// The window's keys: Quit, Hide and Settings.
pub fn bind_keys(cx: &mut ui::App) {
    cx.bind_keys([
        KeyBinding::new("cmd-q", Quit, None),
        KeyBinding::new("cmd-w", Hide, None),
        KeyBinding::new("cmd-,", OpenSettings, None),
    ]);
}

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
