// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! The apps in the window, as Settings sees them, and the page each has
//! under Apps at the foot of the sidebar.
//!
//! [`AppPages`] is the one list: the window puts an app in when it mounts
//! it. The sidebar, the pages that have a row per app and the search box
//! all read it and are drawn again when it changes, so an app's page comes
//! and goes with the app. Settings knows no app by name.

use isonomic_proto::manifest::Manifest;
use ui::{App, Context, Entity, SharedString};

use super::data_privacy::{FILES_KIT, WEB_KIT};
use super::pages::app_page;
use super::{nav, Settings};

/// One app in the window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstalledApp {
    /// Its manifest's id.
    pub id: String,
    pub name: String,
    pub version: String,
    /// Its icon's name in the library's catalog.
    pub icon: String,
    /// The tool kits its manifest names, in its order.
    pub kits: Vec<String>,
    /// Local settings validated when this app was mounted.
    pub own_page: Option<super::own_page::OwnPage>,
}

impl InstalledApp {
    pub fn from_manifest(manifest: &Manifest) -> Self {
        let agents = manifest.capabilities.agents.as_ref();
        Self {
            id: manifest.id.clone(),
            name: manifest.name.clone(),
            version: manifest.version.clone(),
            icon: manifest.icon.clone(),
            own_page: None,
            kits: agents.map(|agents| agents.kits.clone()).unwrap_or_default(),
        }
    }

    /// Whether its manifest names the kit `kit`.
    pub fn names_kit(&self, kit: &str) -> bool {
        self.kits.iter().any(|k| k == kit)
    }

    /// An app can offer local controls without requesting access.
    pub fn has_page(&self) -> bool {
        self.own_page.is_some() || self.has_permissions()
    }

    /// Whether the window can offer this app folders or web access.
    pub fn has_permissions(&self) -> bool {
        self.names_kit(FILES_KIT) || self.names_kit(WEB_KIT)
    }

    /// The key of its page.
    pub fn key(&self) -> String {
        key(&self.id)
    }
}

/// The key of the page of the app `id`: `app/<id>`.
pub fn key(id: &str) -> String {
    format!("{}/{id}", app_page::PAGE)
}

/// The app a page key names, when it is one of an app's page.
pub fn app_of(key: &str) -> Option<&str> {
    key.strip_prefix(app_page::PAGE)?.strip_prefix('/')
}

/// The apps in the window, in lineup order.
#[derive(Debug, Default)]
pub struct AppPages {
    apps: Vec<InstalledApp>,
    /// How many times the list changed.
    changes: u64,
}

impl AppPages {
    /// Every app, with a page or not.
    pub fn apps(&self) -> &[InstalledApp] {
        &self.apps
    }

    /// The apps that have a page, in the sidebar's order.
    pub fn paged(&self) -> impl Iterator<Item = &InstalledApp> {
        self.apps.iter().filter(|app| app.has_page())
    }

    /// Whether the app `id` is in the window.
    pub fn has(&self, id: &str) -> bool {
        self.apps.iter().any(|app| app.id == id)
    }

    pub(super) fn shows_permissions(&self, id: &str) -> bool {
        self.apps
            .iter()
            .any(|app| app.id == id && app.has_permissions())
    }

    /// Put `app` in: in place of what it was, or last.
    pub fn add(&mut self, app: InstalledApp, cx: &mut Context<Self>) {
        match self.apps.iter_mut().find(|there| there.id == app.id) {
            Some(there) if *there == app => return,
            Some(there) => *there = app,
            None => self.apps.push(app),
        }
        self.changed(cx);
    }

    /// Take the app `id` out.
    pub fn remove(&mut self, id: &str, cx: &mut Context<Self>) {
        let before = self.apps.len();
        self.apps.retain(|app| app.id != id);
        if self.apps.len() != before {
            self.changed(cx);
        }
    }

    /// Have these apps and no others.
    pub fn set(&mut self, apps: Vec<InstalledApp>, cx: &mut Context<Self>) {
        if self.apps != apps {
            self.apps = apps;
            self.changed(cx);
        }
    }

    fn changed(&mut self, cx: &mut Context<Self>) {
        self.changes += 1;
        cx.notify();
    }
}

/// Which app's page is on show, and what was done about it.
#[derive(Debug, Default)]
pub(super) struct OnShow {
    /// The list as Settings last followed it.
    changes: u64,
    /// Where the page on show was in the sidebar, when last noted.
    page: usize,
    /// The app whose page is on show.
    app: Option<String>,
    /// What it holds was asked for since its page was shown.
    pub asked: bool,
}

impl Settings {
    /// Follow the apps in `list` from now on.
    pub fn use_apps(&mut self, list: Entity<AppPages>, cx: &mut Context<Self>) {
        self.following_apps = Some(cx.observe(&list, |view, _, cx| {
            view.follow_apps(cx);
            view.page_shown(cx);
            cx.notify();
        }));
        self.app_list = list;
        self.follow_apps(cx);
        cx.notify();
    }

    /// Have these apps and no others.
    pub fn set_apps(&mut self, apps: Vec<InstalledApp>, cx: &mut Context<Self>) {
        self.app_list.update(cx, |list, cx| list.set(apps, cx));
    }

    /// The apps in the window, as Settings has them.
    pub fn app_list(&self) -> &Entity<AppPages> {
        &self.app_list
    }

    /// The app whose page is on show.
    pub fn app_page<'a>(&self, cx: &'a App) -> Option<&'a InstalledApp> {
        let ix = self.selection.read(cx).page_ix();
        let ix = ix.checked_sub(nav::pages().count())?;
        self.app_list.read(cx).paged().nth(ix)
    }

    /// The key of the page on show, an app's with its app in it.
    pub fn page_key(&self, cx: &App) -> SharedString {
        match self.app_page(cx) {
            Some(app) => app.key().into(),
            None => self.page(cx).into(),
        }
    }

    /// Where the page called `key` is in the sidebar, counted from 0.
    pub(super) fn index(&self, key: &str, cx: &App) -> Option<usize> {
        let Some(id) = app_of(key) else {
            return nav::index(key);
        };
        let ix = self.app_list.read(cx).paged().position(|app| app.id == id);
        Some(nav::pages().count() + ix?)
    }

    /// Open the page of `app`, from any page.
    pub fn open_app_page(&mut self, app: &str, cx: &mut Context<Self>) -> bool {
        self.open(&key(app), cx)
    }

    /// The list may have changed: stay on the same app's page where it now
    /// is, or go to the first page when that app is gone.
    pub(super) fn follow_apps(&mut self, cx: &mut Context<Self>) {
        let changes = self.app_list.read(cx).changes;
        if self.on_show.changes == changes {
            return;
        }
        self.on_show.changes = changes;
        // What a gone app held is forgotten, and an answer still on its
        // way for it is dropped.
        let list = self.app_list.read(cx);
        self.privacy.held.retain(|app, _| list.has(app));
        for (app, asks) in &mut self.privacy.asks {
            *asks += u64::from(!list.has(app));
        }
        self.privacy.asked = false;
        self.on_show.asked = false;
        let Some(app) = self.on_show.app.clone() else {
            return;
        };
        let there = self.index(&key(&app), cx);
        let ix = there.or_else(|| nav::index(nav::FIRST)).unwrap_or_default();
        if self.selection.read(cx).page_ix() != ix {
            self.selection
                .update(cx, |selection, cx| selection.select_page(ix, cx));
        }
    }

    /// Note which app's page is on show. A refusal said on one page is not
    /// said on the next.
    pub(super) fn note_app_page(&mut self, cx: &mut Context<Self>) {
        self.on_show.page = self.selection.read(cx).page_ix();
        let app = self.app_page(cx).map(|app| app.id.clone());
        if self.on_show.app != app {
            self.on_show.app = app;
            self.on_show.asked = false;
            self.privacy.failed = None;
        }
    }

    /// The sidebar's search moves to another page as it is drawn, and tells
    /// nobody: look once the frame is over.
    pub(super) fn notice_search(&self, cx: &mut Context<Self>) {
        let view = cx.weak_entity();
        cx.defer(move |cx| {
            let _ = view.update(cx, |view, cx| {
                if view.selection.read(cx).page_ix() != view.on_show.page {
                    view.page_shown(cx);
                    cx.notify();
                }
            });
        });
    }

    /// Read what the app on show holds, once each time its page is shown.
    pub(super) fn read_app_on_show(&mut self, cx: &mut Context<Self>) {
        if let Some(app) = self
            .on_show
            .app
            .clone()
            .filter(|id| !self.on_show.asked && self.app_list.read(cx).shows_permissions(id))
        {
            self.on_show.asked = true;
            self.read_held(app, cx);
        }
    }
}
