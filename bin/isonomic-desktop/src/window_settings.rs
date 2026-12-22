// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! What the window does with its own settings, while Settings is behind
//! its switch (`ISONOMIC_SETTINGS`): Settings offered on the rail with the
//! engine, the login item and the acknowledgements; the look applied and
//! following the system; closing the window and quitting as General says;
//! the menu bar icon as General says, from the next start.
//!
//! The Capsule's settings are read into memory before the event loop, so
//! reading a field here never touches a file.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use engine_link::agent::LoginAgent;
use isonomic_app::SettingsStore;
use isonomic_client::Client;
use shell::menubar::LoginToggle;
use shell::settings::dialogs::confirm;
use shell::settings::pages::connectors::DEVELOPER_TABS;
use shell::settings::pages::general::{
    CONFIRM_QUIT, CONFIRM_QUIT_DEFAULT, KEEP_RUNNING, KEEP_RUNNING_DEFAULT, MENU_BAR,
    MENU_BAR_DEFAULT,
};
use shell::settings::{APP, KEY};
use shell::Shell;
use ui::{AnyWindowHandle, App, Context, Window};

use crate::parts::AtLogin;

/// Whether Settings is offered in this run.
pub fn offered() -> bool {
    std::env::var_os("ISONOMIC_SETTINGS").is_some()
}

/// The switch `field` as kept, or `default`. Always `default` while
/// Settings is not offered: nothing could have changed it.
pub fn flag(store: &dyn SettingsStore, field: &str, default: bool) -> bool {
    if !offered() {
        return default;
    }
    store
        .get(APP, KEY)
        .and_then(|kept| kept.get(field).and_then(serde_json::Value::as_bool))
        .unwrap_or(default)
}

/// Whether the menu bar icon is put up at start.
pub fn menu_bar(store: &dyn SettingsStore) -> bool {
    flag(store, MENU_BAR, MENU_BAR_DEFAULT)
}

/// Whether the Preview and Data tabs open with their samples at start
/// (Advanced, "Show developer tabs"), as their environment variables do.
pub fn developer_tabs(store: &dyn SettingsStore) -> bool {
    flag(store, DEVELOPER_TABS, false)
}

/// Offer Settings on `shell`, with what it needs from the window.
pub fn offer(
    shell: &mut Shell,
    store: &Arc<dyn SettingsStore>,
    client: Client,
    agent: Option<Arc<LoginAgent>>,
    kept: Option<Arc<reports::kept::Kept>>,
    window: &mut Window,
    cx: &mut Context<Shell>,
) {
    shell.offer_settings(Arc::clone(store), cx);
    shell.offer_settings_engine(Arc::new(client));
    shell.offer_settings_shortcuts(crate::parts::shortcuts());
    if let Some(kept) = kept {
        shell.offer_settings_reports(kept);
    }
    if let Some(agent) = agent {
        shell.offer_settings_login(Arc::new(AtLogin(agent)) as Arc<dyn LoginToggle>);
    }
    shell.offer_acknowledgements(|_, cx| cx.dispatch_action(&crate::Acknowledgements));
    // "Match system" follows the system's mode for the life of the window.
    ui::appearance::follow_system(window).detach();
}

/// The window Quit asks in, once it is open.
pub type QuitWindow = Rc<RefCell<Option<AnyWindowHandle>>>;

/// Quit, asking first where General says to. `quit` stops the engine in
/// order and quits.
pub fn quit(
    store: &dyn SettingsStore,
    window: &QuitWindow,
    quit: impl Fn(&mut App) + 'static,
    cx: &mut App,
) {
    let target = *window.borrow();
    let Some(target) = target.filter(|_| flag(store, CONFIRM_QUIT, CONFIRM_QUIT_DEFAULT)) else {
        quit(cx);
        return;
    };
    shell::lifecycle::show(cx);
    let quit = Rc::new(quit);
    let _ = target.update(cx, |_, window, cx| {
        confirm::open(
            "quit-confirm".into(),
            "Quit Isonomic?",
            "Apps and tasks stop until you open Isonomic again.",
            "Quit",
            Rc::new(move |_, cx| quit(cx)),
            window,
            cx,
        )
    });
}

/// Closing the window hides it while General keeps Isonomic running, and
/// quits otherwise.
pub fn on_close(store: Arc<dyn SettingsStore>, window: &mut Window, cx: &mut App) {
    window.on_window_should_close(cx, move |_, cx| {
        if flag(store.as_ref(), KEEP_RUNNING, KEEP_RUNNING_DEFAULT) {
            cx.hide();
        } else {
            cx.dispatch_action(&crate::Quit);
        }
        false
    });
}
