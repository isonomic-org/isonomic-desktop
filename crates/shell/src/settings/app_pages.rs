// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! The apps' own pages, under Apps at the foot of the sidebar: which apps
//! have one, how a page is named, and what a page on show needs from the
//! engine and from its app.
//!
//! A page is read from the app's registration, so it is there before the
//! app is built. Its key is `app/<manifest id>`.

use std::rc::Rc;

use isonomic_app::settings::{AnySetting, Control, Page, Row, Shared};
use isonomic_app::Registration;
use ui::{App, Context, Entity, SharedString, Window};

use super::data_privacy::{InstalledApp, FILES_KIT, WEB_KIT};
use super::pages::app_page;
use super::{nav, Settings};
use crate::apps::{AppState, AppTab, LINEUP};

/// Goes to the place in an app that a link names.
pub type OpenLink = Rc<dyn Fn(&str, &mut Window, &mut App)>;

/// One app's page.
#[derive(Clone)]
pub struct AppPage {
    /// The app's manifest id.
    pub id: String,
    pub name: SharedString,
    /// The icon's name in the library's catalog.
    pub icon: SharedString,
    /// The app's own rows, where it has any.
    pub page: Option<Page>,
    /// Every setting the app keeps.
    pub all: &'static [&'static dyn AnySetting],
    /// Whether the app can be given folders or web access.
    pub access: bool,
    /// The app's tab: builds the app for its acts and lists.
    pub tab: Option<Entity<AppTab>>,
    pub open_link: Option<OpenLink>,
}

/// The key of the page of the app `id`.
pub fn key(id: &str) -> String {
    format!("{}/{id}", app_page::PAGE)
}

impl AppPage {
    /// The page of the app `registration`, or `None` when it has no
    /// settings and nothing it could be given.
    pub fn of(registration: &Registration) -> Option<Self> {
        let app = InstalledApp::from_manifest(registration.manifest());
        let access = app.names_kit(FILES_KIT) || app.names_kit(WEB_KIT);
        let page = registration.settings().cloned();
        if page.is_none() && !access {
            return None;
        }
        // The window's own name and icon for it, as on the rail.
        let place = LINEUP.iter().find(|place| place.id == app.id);
        Some(Self {
            name: place.map_or(app.name.into(), |place| place.name.into()),
            icon: match place {
                Some(place) => place.icon.into(),
                None => registration.manifest().icon.clone().into(),
            },
            id: app.id,
            page,
            all: registration.all_settings(),
            access,
            tab: None,
            open_link: None,
        })
    }

    pub fn key(&self) -> String {
        key(&self.id)
    }

    fn rows(&self) -> Vec<&Row> {
        self.page.as_ref().map(Page::rows).unwrap_or_default()
    }

    fn shares(&self, shared: Shared) -> bool {
        self.page
            .as_ref()
            .is_some_and(|page| page.shares.contains(&shared))
    }

    /// The lists the app itself fills in.
    fn lists(&self) -> Vec<&'static str> {
        let rows = self.rows();
        let lists = rows.iter().filter_map(|row| match row {
            Row::List { options, .. } => Some(*options),
            _ => None,
        });
        lists.collect()
    }

    /// Whether a row of the page needs the app itself.
    pub fn needs_app(&self) -> bool {
        self.rows()
            .iter()
            .any(|row| matches!(row, Row::List { .. } | Row::Act { .. }))
    }

    /// Whether the page shows the engine's models.
    pub fn needs_models(&self) -> bool {
        let rows = self.rows();
        let picks = rows.iter().any(|row| matches!(row, Row::Model { .. }));
        picks || self.shares(Shared::Models)
    }

    /// Whether the page shows how many connectors there are.
    pub fn needs_connectors(&self) -> bool {
        self.shares(Shared::Connectors)
    }

    /// Why the app's last change could not be saved, if one could not.
    fn failed<'a>(&self, cx: &'a App) -> Option<&'a str> {
        self.all.iter().find_map(|setting| setting.failed(cx))
    }

    /// Put every setting of the app back to its default, except what the
    /// person wrote.
    fn reset(&self, cx: &mut App) {
        for setting in self.all {
            if setting.control() != Control::Text {
                setting.reset(cx);
            }
        }
    }
}

impl Settings {
    /// The apps' pages, in rail order.
    pub fn set_app_pages(&mut self, pages: Vec<AppPage>, cx: &mut Context<Self>) {
        self.app_tabs = pages
            .iter()
            .filter_map(|page| page.tab.as_ref())
            .map(|tab| cx.observe(tab, |_, _, cx| cx.notify()))
            .collect();
        self.app_pages = pages;
        // The app fills its lists in again each time Settings is shown.
        self.app_lists_of = None;
        cx.notify();
    }

    pub fn app_pages(&self) -> &[AppPage] {
        &self.app_pages
    }

    /// The app whose page is on show.
    pub fn app_page(&self, cx: &App) -> Option<&AppPage> {
        let ix = self.selection.read(cx).page_ix();
        self.app_pages.get(ix.checked_sub(nav::pages().count())?)
    }

    /// The key of the page on show, an app's by its app
    /// (`app/com.isonomic.chat`).
    pub fn page_key(&self, cx: &App) -> SharedString {
        match self.app_page(cx) {
            Some(app) => app.key().into(),
            None => self.page(cx).into(),
        }
    }

    /// Where the page called `key` is in the sidebar, counted from 0.
    pub(super) fn index(&self, key: &str) -> Option<usize> {
        nav::index(key).or_else(|| {
            let ix = self.app_pages.iter().position(|app| app.key() == key)?;
            Some(nav::pages().count() + ix)
        })
    }

    /// Why an app's last change could not be saved, if one could not.
    pub(super) fn app_save_failed(&self, cx: &App) -> Option<String> {
        let failed = self.app_pages.iter().find_map(|app| app.failed(cx));
        failed.map(str::to_owned)
    }

    /// Put every app's settings back to their defaults.
    pub(super) fn reset_apps(&self, cx: &mut Context<Self>) {
        for app in &self.app_pages {
            app.reset(cx);
        }
    }

    /// Have the app on show fill in the lists of its page, once each time
    /// it is shown; an app that is not built is built for it first.
    pub(super) fn fill_app_lists(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(app) = self.app_page(cx) else {
            self.app_lists_of = None;
            return;
        };
        let (id, lists) = (app.id.clone(), app.lists());
        let Some(tab) = app.tab.clone().filter(|_| !lists.is_empty()) else {
            return;
        };
        let asked = self.app_lists_of.as_ref().filter(|(of, _)| *of == id);
        let built = matches!(tab.read(cx).state(), AppState::Open(_));
        // Asked once to be built, then once for its lists.
        if asked.is_some_and(|(_, read)| *read || !built) {
            return;
        }
        self.app_lists_of = Some((id, built));
        window.defer(cx, move |window, cx| {
            tab.update(cx, |tab, cx| match built {
                true => tab.read_lists(&lists, cx),
                false => tab.build_behind(window, cx),
            })
        });
    }
}
