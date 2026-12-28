// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! What an app asks the window to show: another app's link, a page of
//! Settings, or its own tab again to take files it asked for. Each needs
//! the window, so it waits for the next draw.

use isonomic_app::{OpenedFile, OWN_PAGE};
use ui::{Context, Window};

use crate::settings::{app_pages, nav};
use crate::Shell;

/// How many asks wait for a draw: apps ask from their own code, so the
/// list has an end. The oldest are dropped.
const ASKS_MAX: usize = 16;

/// A request answered at the window's next draw.
pub(crate) enum WindowAsk {
    /// Route an `isonomic://` link to the app it names.
    Link(String),
    /// Show Settings on the page with this key.
    Settings(String),
    /// Hand the app `app` the files picked for its ask `tag`.
    Files {
        app: String,
        tag: String,
        files: Vec<OpenedFile>,
    },
}

/// Whether Settings has a page the app `app` may name: its own, when it is
/// one of `paged`, or one of the window's.
pub(super) fn has_page(app: &str, page: &str, paged: &[String]) -> bool {
    match page {
        OWN_PAGE => paged.iter().any(|id| id == app),
        page => nav::index(page).is_some(),
    }
}

/// The key of the page `page` that the app `app` asked for: its own page
/// for [`OWN_PAGE`].
pub(super) fn page_key(app: &str, page: &str) -> String {
    match page {
        OWN_PAGE => app_pages::key(app),
        page => page.to_string(),
    }
}

impl Shell {
    /// Keep `ask` for the next draw, and ask for one.
    pub(super) fn ask_window(&mut self, ask: WindowAsk, cx: &mut Context<Self>) {
        if self.window_asks.len() >= ASKS_MAX {
            self.window_asks.remove(0);
        }
        self.window_asks.push(ask);
        cx.notify();
    }

    /// Answer the asks that need the window, after this draw.
    pub(crate) fn answer_window_asks(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.window_asks.is_empty() {
            return;
        }
        let asks = std::mem::take(&mut self.window_asks);
        let shell = cx.entity();
        window.defer(cx, move |window, cx| {
            shell.update(cx, |shell, cx| {
                for ask in asks {
                    shell.answer(ask, window, cx);
                }
            })
        });
    }

    fn answer(&mut self, ask: WindowAsk, window: &mut Window, cx: &mut Context<Self>) {
        match ask {
            WindowAsk::Link(url) => {
                if !self.open_link(&url, window, cx) {
                    let name = crate::apps::link_label(&url);
                    reports::log::line(&format!("no app opens a link to {name}"));
                }
            }
            WindowAsk::Settings(key) => {
                if self.has_settings_page(&key, cx) {
                    self.show_settings_page(&key, window, cx);
                }
            }
            WindowAsk::Files { app, tag, files } => self.hand_files(&app, &tag, files, window, cx),
        }
    }

    /// Hand `files` to the app `app` for its ask `tag`. An app unloaded
    /// meanwhile is built again first, and takes them once it is.
    fn hand_files(
        &mut self,
        app: &str,
        tag: &str,
        files: Vec<OpenedFile>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let loaded = self.app(app).is_some_and(|tab| tab.read(cx).is_loaded());
        if !loaded && !self.open_app(app, window, cx) {
            return;
        }
        if let Some(tab) = self.app(app).cloned() {
            tab.update(cx, |tab, cx| tab.files_opened(tag, files, cx));
        }
    }
}
