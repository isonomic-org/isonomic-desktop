// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Settings: seventeen pages in six headed sections, then a page for each
//! app there is, drawn with the library's settings window (sidebar,
//! search, page tabs, sub-pages).
//!
//! The window's own settings live in one model every page observes
//! (`model`); what the engine knows comes only through the SDK's client
//! (`engine`). The sidebar's map is `nav`, the shared states are
//! `states`, and each page is built in `pages`. Which apps have a page is
//! `app_pages`: no app is named here.

pub mod account_engine;
#[cfg(debug_assertions)]
pub mod account_fake;
pub mod account_ops;
mod account_own_email;
pub mod account_port;
pub mod account_sign_in;
mod account_wallet;
pub mod actions;
pub mod app_pages;
pub mod backup_engine;
pub mod backup_ops;
pub mod backup_port;
pub mod compute_ops;
pub mod connectors_ops;
pub mod data;
pub mod data_account;
pub mod data_privacy;
pub mod diagnostics;
pub mod dialogs;
pub mod dictionary;
pub mod dictionary_ops;
pub mod engine;
mod files_ops;
pub mod host;
pub mod icons;
pub mod ids;
pub mod listing;
pub mod model;
pub mod models_ops;
pub mod nav;
pub mod only_here;
pub mod pages;
pub mod privacy_ops;
pub mod providers_ops;
mod search_key;
pub mod states;
pub mod storage_ops;
#[cfg(feature = "test-sign-in")]
mod test_code;
pub mod wallet_pairing;
pub mod window_ops;

pub(crate) use pages::account::{account_avatar, PAGE as ACCOUNT_PAGE};

use std::collections::HashMap;
use std::sync::Arc;

use isonomic_app::SettingsStore;
use isonomic_client::Live;
use ui::component::setting::{Settings as SettingsWindow, SettingsSelection};
use ui::{
    div, AppContext as _, Context, Entity, FocusHandle, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, Styled as _, Subscription, Task, TestSupportExt as _, Window,
};

use crate::menubar::LoginToggle;
use account_port::AccountPort;
use app_pages::AppPages;
use backup_ops::BackupData;
use data::{ConnectorsData, ModelsData};
use data_account::AccountData;
use data_privacy::{PrivacyData, Shortcut};
use dictionary_ops::DictionaryState;
use engine::SettingsEngine;
use model::{ModelEvent, SettingsModel};
use pages::about::AboutInputs;
use pages::account::KitRow;
use pages::{EngineOps, LoginRow, PageInputs};
use storage_ops::StorageData;

pub use model::{APP, KEY};
pub use models_ops::DownloadEnded;

/// The heading over the apps' pages.
pub const APPS: &str = "Apps";

pub struct Settings {
    /// Stands just before the sidebar's search field, so the field can be
    /// reached: the library keeps the field to itself.
    before_search: FocusHandle,
    /// Listening for the key that goes there, while Settings is on show.
    search_key: Option<Subscription>,
    selection: Entity<SettingsSelection>,
    model: Entity<SettingsModel>,
    engine: Option<Arc<dyn SettingsEngine>>,
    /// Whether the engine is reachable, as its client last said.
    connected: bool,
    /// What the engine last said about itself.
    live: Live,
    /// Actions on the engine under way.
    ops: EngineOps,
    files: files_ops::FilesOps,
    /// The login item, where this copy has one.
    login: Option<Arc<dyn LoginToggle>>,
    login_row: Option<LoginRow>,
    /// What About shows from the window.
    about: AboutInputs,
    /// The recovery kit's row, once Settings follows the engine.
    kit: Option<KitRow>,
    /// Whether what this version leaves out is drawn all the same: rows
    /// for a later version, saving and restoring a recovery kit, and
    /// removing another computer.
    left_out: bool,
    /// The kit's status still being asked for; replacing it drops it.
    kit_ask: Option<Task<()>>,
    /// What Models shows from the engine.
    models: ModelsData,
    /// Downloads this window follows, by model id.
    downloads: HashMap<String, Task<()>>,
    /// What Connectors shows from the engine.
    connectors: ConnectorsData,
    /// Following the connections while Connectors is shown.
    following: Option<Task<()>>,
    /// The apps in the window, following them, and whose page is on show.
    app_list: Entity<AppPages>,
    following_apps: Option<Subscription>,
    on_show: app_pages::OnShow,
    /// What Privacy & permissions shows.
    privacy: PrivacyData,
    /// The keys the window handles.
    shortcuts: Vec<Shortcut>,
    /// What Keyboard shortcuts' search holds.
    shortcut_search: String,
    /// The problem reports this window keeps.
    reports: Option<Arc<reports::kept::Kept>>,
    /// The last save of the report mode, which the next one waits for.
    report_saving: Option<window_ops::Saving>,
    /// What Account and Devices & sync show, and Account's dialogs.
    account: AccountData,
    /// What account questions are asked of, and what follows its changes.
    account_port: Arc<dyn AccountPort>,
    account_changes: Option<Task<()>>,
    /// Redrawing Resend's countdown, and following a wallet.
    email_tick: Option<Task<()>>,
    /// How many times connecting a wallet was started or let go: what
    /// belongs to an earlier attempt is dropped.
    wallet_ask: u64,
    /// What Dictionary shows besides its list.
    dictionary: DictionaryState,
    /// What Capsule & storage shows from the system.
    storage: StorageData,
    backups: BackupData,
    /// What is picked on Compute, and whether its view was chosen.
    compute: compute_ops::ComputeState,
    /// Following the engine's reachability.
    _live: Option<Task<()>>,
}

impl Settings {
    /// Settings on its first page, with what `store` has kept, asking
    /// `engine` for what the engine knows where it is given.
    pub fn new(
        store: Arc<dyn SettingsStore>,
        engine: Option<Arc<dyn SettingsEngine>>,
        cx: &mut Context<Self>,
    ) -> Self {
        let model = cx.new(|cx| SettingsModel::new(store, cx));
        // The look the kept settings choose, once they are read.
        cx.subscribe(&model, |_, model, event, cx| {
            if matches!(event, ModelEvent::Loaded | ModelEvent::Restored) {
                pages::appearance::apply(&model, cx);
            }
        })
        .detach();
        Self::with_model(model, engine, cx)
    }

    /// Settings on the window's own settings `model`, which the window
    /// made when it started.
    pub fn with_model(
        model: Entity<SettingsModel>,
        engine: Option<Arc<dyn SettingsEngine>>,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.observe(&model, |_, _, cx| cx.notify()).detach();
        // Compute's kept view, once the kept settings are read.
        cx.subscribe(&model, |view, _, event, cx| {
            if *event == ModelEvent::Loaded {
                view.compute_loaded(cx);
            }
        })
        .detach();
        let selection = cx.new(|_| SettingsSelection::new());
        cx.observe(&selection, |view, _, cx| {
            view.page_shown(cx);
            cx.notify();
        })
        .detach();
        let (first, live) = match &engine {
            Some(engine) => {
                let mut live = engine.live();
                let first = live.borrow_and_update().clone();
                let task = cx.spawn(async move |view, cx| {
                    // Wakes only when the client publishes a change.
                    while live.changed().await.is_ok() {
                        let latest = live.borrow_and_update().clone();
                        let now = latest.connected;
                        let gone = view
                            .update(cx, |view, cx| {
                                view.live = latest;
                                cx.notify();
                                if view.connected != now {
                                    view.connected = now;
                                    // Back: ask again for what the
                                    // pages show from the engine. Gone:
                                    // an ask still waiting is dropped
                                    // and its row says why.
                                    if view.kit.is_some() {
                                        view.refresh(cx);
                                    } else {
                                        view.ask_again(cx);
                                    }
                                    cx.notify();
                                }
                            })
                            .is_err();
                        if gone {
                            break;
                        }
                    }
                });
                (first, Some(task))
            }
            None => (
                Live {
                    connected: true,
                    ..Live::default()
                },
                None,
            ),
        };
        Self {
            before_search: cx.focus_handle(),
            search_key: None,
            selection,
            model,
            engine,
            connected: first.connected,
            live: first,
            ops: EngineOps::default(),
            files: files_ops::FilesOps::default(),
            login: None,
            login_row: None,
            about: AboutInputs::default(),
            kit: None,
            left_out: false,
            kit_ask: None,
            models: ModelsData::default(),
            downloads: HashMap::new(),
            connectors: ConnectorsData::default(),
            following: None,
            app_list: cx.new(|_| AppPages::default()),
            following_apps: None,
            on_show: app_pages::OnShow::default(),
            privacy: PrivacyData::default(),
            shortcuts: Vec::new(),
            shortcut_search: String::new(),
            reports: None,
            report_saving: None,
            account: AccountData {
                sign_in: false,
                ..AccountData::default()
            },
            account_port: std::sync::Arc::new(account_port::Unavailable),
            account_changes: None,
            email_tick: None,
            wallet_ask: 0,
            dictionary: DictionaryState::default(),
            storage: StorageData::default(),
            backups: BackupData::default(),
            compute: compute_ops::ComputeState::default(),
            _live: live,
        }
        .with_build_port(cx)
    }

    /// Ask the engine again for what the pages show from it: each time
    /// Settings is shown.
    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        if let Some(engine) = self.engine.clone() {
            self.follow_kit(engine, cx);
        }
        self.read_login(cx);
        self.ask_again(cx);
    }

    /// Read again what the page on show has from the engine.
    fn ask_again(&mut self, cx: &mut Context<Self>) {
        self.models.asked = false;
        self.connectors.asked = false;
        self.privacy.asked = false;
        self.on_show.asked = false;
        self.account.asked = false;
        self.backups.asked = false;
        self.page_shown(cx);
    }

    /// The account port this build answers with.
    fn with_build_port(mut self, cx: &mut Context<Self>) -> Self {
        let engine = self.engine.clone();
        self.take_port(
            account_port::for_this_build(|| match engine {
                Some(engine) => engine.accounts(),
                None => std::sync::Arc::new(account_port::Unavailable),
            }),
            cx,
        );
        // The check build plays the stories of what is left out too. A
        // release build can't be asked to.
        #[cfg(debug_assertions)]
        if std::env::var_os("ISONOMIC_SETTINGS_LEFT_OUT").is_some() {
            self.left_out = true;
        }
        self
    }

    /// Ask the engine for what the page on show needs, once each time it
    /// is shown; stop following what a page that left needs.
    fn page_shown(&mut self, cx: &mut Context<Self>) {
        self.follow_apps(cx);
        self.note_app_page(cx);
        let page = self.page(cx);
        let models_page = matches!(
            page,
            pages::models::PAGE | pages::storage::PAGE | pages::compute::PAGE
        );
        if !models_page {
            self.models.asked = false;
        }
        self.compute_shown(page, cx);
        self.backups_shown(page, cx);
        if !matches!(page, pages::storage::PAGE | pages::compute::PAGE) {
            self.storage.asked = false;
        } else if !self.storage.asked {
            // The system's answers, with or without the engine.
            self.load_storage(cx);
        }
        if page != pages::connectors::PAGE {
            self.stop_following();
        }
        if page != pages::privacy::PAGE {
            self.privacy.asked = false;
        } else if !self.privacy.asked {
            // Kept reports are the window's own: read even with no engine,
            // once each time the page is shown.
            self.read_reports(cx);
            if self.engine.is_none() || !self.connected {
                self.privacy.asked = true;
            }
        }
        let account_page = matches!(page, pages::account::PAGE | pages::devices::PAGE);
        if !account_page {
            self.account.asked = false;
        } else if !self.account.asked {
            // The account port answers with or without the engine.
            self.load_account(cx);
        }
        if self.engine.is_none() || !self.connected {
            return;
        }
        self.read_app_on_show(cx);
        match page {
            pages::models::PAGE | pages::storage::PAGE | pages::compute::PAGE
                if !self.models.asked =>
            {
                self.load_models(cx)
            }
            pages::connectors::PAGE if !self.connectors.asked => self.load_connections(cx),
            pages::privacy::PAGE if !self.privacy.asked => self.load_privacy(cx),
            _ => {}
        }
    }

    /// What About shows from the window: updates and the acknowledgements.
    pub fn set_about(&mut self, about: AboutInputs, cx: &mut Context<Self>) {
        self.about = about;
        cx.notify();
    }

    /// Actions on the engine under way, and how the last ones went.
    pub fn ops(&self) -> &EngineOps {
        &self.ops
    }

    /// The login item's row, where this copy has one.
    pub fn login_row(&self) -> Option<&LoginRow> {
        self.login_row.as_ref()
    }

    /// Open the page called `key` (one of `nav`'s, or an app's); false
    /// when there is none. The selection moves at once, so what the page needs from the
    /// engine is asked for at once too.
    pub fn open(&mut self, key: &str, cx: &mut Context<Self>) -> bool {
        self.follow_apps(cx);
        let Some(ix) = self.index(key, cx) else {
            return false;
        };
        self.selection
            .update(cx, |selection, cx| selection.select_page(ix, cx));
        true
    }

    /// Open the page called `key` on the tab at `tab`; without one, or
    /// without that tab, on the tab it was left on.
    pub fn open_on(&mut self, key: &str, tab: Option<usize>, cx: &mut Context<Self>) -> bool {
        let there = nav::pages().find(|page| page.key == key);
        if let (Some(ix), Some(tab)) = (nav::index(key), tab) {
            if there.is_some_and(|page| tab < page.tabs.len()) {
                self.selection
                    .update(cx, |selection, cx| selection.select_tab(ix, tab, cx));
            }
        }
        self.open(key, cx)
    }

    /// The key of the page on show. Every app's page is `app` here;
    /// `page_key` says whose.
    pub fn page(&self, cx: &ui::App) -> &'static str {
        let ix = self.selection.read(cx).page_ix();
        match nav::pages().nth(ix) {
            Some(page) => page.key,
            None if self.app_page(cx).is_some() => pages::app_page::PAGE,
            None => nav::FIRST,
        }
    }

    /// The tab on show, in words and dashes (`installed`), on a page with
    /// tabs.
    pub fn tab(&self, cx: &ui::App) -> Option<String> {
        let selection = self.selection.read(cx);
        let page = nav::pages().nth(selection.page_ix())?;
        let tab = page.tabs.get(selection.tab_ix(selection.page_ix()))?;
        Some(pages::slug(tab))
    }

    /// What the pages and the rest of the window open pages with.
    pub fn selection(&self) -> &Entity<SettingsSelection> {
        &self.selection
    }

    /// Whether Settings was given an engine to ask.
    pub fn has_engine(&self) -> bool {
        self.engine.is_some()
    }

    /// The window's own settings.
    pub fn model(&self) -> &Entity<SettingsModel> {
        &self.model
    }

    /// Whether the pages that need the engine say it is not running.
    pub fn offline(&self) -> bool {
        self.engine.is_some() && !self.connected
    }
}

impl Settings {
    /// Where the focus goes when the window shows Settings: before its
    /// first control, so Tab reaches that next.
    pub fn take_focus(&self) -> FocusHandle {
        self.before_search.clone()
    }
}

impl Render for Settings {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.listen_for_search(cx);
        self.notice_search(cx);
        let inputs = PageInputs {
            selection: self.selection.clone(),
            model: self.model.clone(),
            view: cx.entity().downgrade(),
            engine: self.engine.clone(),
            offline: self.offline(),
            live: self.live.clone(),
            kit: self.kit.clone(),
            left_out: self.left_out,
            ops: self.ops.clone(),
            files: self.files_row(cx),
            login: self.login_row.clone(),
            about: self.about.clone(),
            models: self.models.clone(),
            connectors: self.connectors.clone(),
            apps: self.app_list.read(cx).apps().to_vec(),
            privacy: self.privacy.clone(),
            shortcuts: self.shortcuts.clone(),
            shortcut_search: self.shortcut_search.clone(),
            reports_kept: self.reports.is_some(),
            account: self.account.clone(),
            kit_guard: self.kit_guard(),
            dictionary: DictionaryState {
                words: dictionary::read(self.model.read(cx)),
                loaded: self.model.read(cx).loaded(),
                ..self.dictionary.clone()
            },
            storage: self.storage.clone(),
            backups: self.backups.clone(),
            can_delete_all: self.can_delete_all_data(),
            compute: self.compute.clone(),
        };
        let mut window = nav::window(SettingsWindow::new(ids::WINDOW).selection(&self.selection));
        for section in nav::SECTIONS {
            window = window.section(section.title, pages::section_pages(section, &inputs));
        }
        let apps = inputs.apps.iter().filter(|app| app.has_page());
        let apps: Vec<_> = apps
            .map(|app| pages::app_page::build(app, &inputs))
            .collect();
        if !apps.is_empty() {
            window = window.section(APPS, apps);
        }
        // The library keeps the window's own state (its search field
        // among it) under this element's path, so the path stays the same
        // from page to page; the page on show is marked beside it.
        let page = match self.app_page(cx) {
            Some(app) => ids::page(&pages::app_page::screen(&app.id)),
            None => ids::page(self.page(cx)),
        };
        let save_failed = self.model.read(cx).save_failed().map(states::save_failed);
        div()
            .id(ids::AREA)
            .test_support()
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .children(save_failed)
            .child(
                div()
                    .id(page)
                    .test_support()
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full(),
            )
            .child(div().track_focus(&self.before_search))
            .child(div().flex_1().min_h_0().w_full().child(window))
    }
}
