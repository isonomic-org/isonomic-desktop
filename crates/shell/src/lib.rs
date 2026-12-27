// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! The window's shell: a rail of apps down the left, a strip of the open
//! tabs ([`tabs`]) and a host that shows the selected one. An app can have
//! several tabs, each with a view of its own. The shell knows
//! nothing about the engine beyond the live status watch and the log source
//! it hands to the Home tab; it never touches a process, a socket or a path.
//! First-party apps are mounted as further tabs through [`apps`].

/// What the person's computer is called in the window's words: "Mac" on
/// macOS, "computer" elsewhere, so `concat!("This ", computer!(), " only")`
/// fits the computer in use.
#[cfg(target_os = "macos")]
macro_rules! computer {
    () => {
        "Mac"
    };
}
/// What the person's computer is called in the window's words: "Mac" on
/// macOS, "computer" elsewhere, so `concat!("This ", computer!(), " only")`
/// fits the computer in use.
#[cfg(not(target_os = "macos"))]
macro_rules! computer {
    () => {
        "computer"
    };
}

/// The app's own name: "Isonomic Test" in a build made with `test-sign-in`,
/// which is an app of its own beside Isonomic, and "Isonomic" otherwise.
#[cfg(feature = "test-sign-in")]
macro_rules! app_name {
    () => {
        "Isonomic Test"
    };
}
/// The app's own name: "Isonomic Test" in a build made with `test-sign-in`,
/// which is an app of its own beside Isonomic, and "Isonomic" otherwise.
#[cfg(not(feature = "test-sign-in"))]
macro_rules! app_name {
    () => {
        "Isonomic"
    };
}

/// The app's own name, as [`app_name`] gives it.
pub const APP_NAME: &str = app_name!();

pub mod acknowledgements;
pub mod apps;
pub mod connectors;
pub mod data;
pub mod data_store;
pub mod dialog_keys;
pub mod downloads;
pub mod finder;
pub mod first_run;
pub mod folders;
pub mod home;
pub mod install;
pub mod lifecycle;
pub mod light;
pub mod lists;
pub mod logos;
pub mod logs;
pub mod menubar;
pub mod notices;
pub mod onboarding;
pub mod preview;
pub mod problems;
pub mod settings;
pub mod state;
pub mod tabs;
pub mod updates;
pub mod user_input;
mod view;
pub mod workspace;

use std::sync::Arc;

use isonomic_app::{Attention, Registration};
use isonomic_client::Live;
use tokio::sync::watch;
use ui::{
    AnyView, AppContext as _, Context, Entity, FocusHandle, ScrollHandle, SharedString, Window,
};

use apps::{AppHost, AppTab};
use first_run::{Finished, FirstRun, Setup};
use home::HomeTab;
use install::{InstallOutcome, ModelInstall, ModelSource};
use logs::LogSource;
use problems::ProblemReports;
use tabs::OpenTab;

/// One entry in the rail: what can be opened, and the view of its first tab.
struct Listed {
    /// Stable identifier, used for the rail item's element id: `home`, or
    /// an app's id.
    id: SharedString,
    title: SharedString,
    /// The icon's name in Isonomic UI's catalog, as a manifest names it.
    icon: SharedString,
    /// The rail button's focus, so keyboard focus can be followed.
    focus: FocusHandle,
    view: AnyView,
    /// Set for an app. It stays while the window does: the app's first tab
    /// shows it, and it can be built with no tab open (`load_at_start`).
    app: Option<Entity<AppTab>>,
}

impl Listed {
    /// An app, or the place of one: what a deep link can name, and what can
    /// have several tabs.
    fn is_app(&self) -> bool {
        self.app.is_some() || self.view.clone().downcast::<apps::Placeholder>().is_ok()
    }
}

/// Told the id of the tab on screen.
type TabListener = Box<dyn Fn(&str)>;

pub struct Shell {
    home: Entity<HomeTab>,
    /// What the rail lists. Home is the first.
    listed: Vec<Listed>,
    /// The open tabs, left to right. Home is the first.
    open: Vec<OpenTab>,
    /// The tab on screen, by its place in `open`.
    selected: usize,
    /// Keeps the open tabs between runs, where the window has one.
    tab_store: Option<Arc<dyn tabs::TabStore>>,
    strip_scroll: ScrollHandle,
    /// Told the id of the app on screen whenever it changes.
    on_tab: Option<TabListener>,
    /// The rail scrolls when it holds more apps than the window is tall.
    rail_scroll: ScrollHandle,
    /// The rail button last scrolled into view because it had focus.
    rail_followed: Option<usize>,
    /// Shown in place of the tabs until it finishes.
    first_run: Option<Entity<FirstRun>>,
    /// A model an app asked for, shown in place of the tab on screen.
    install: Option<Entity<ModelInstall>>,
    /// How many apps stay loaded; `None` until the profile is known, and
    /// on machines with no cap.
    cap: Option<usize>,
    /// The ids of the tabs, least recently shown first.
    recent: Vec<SharedString>,
    /// Problem reports, once the window has handed them over.
    reports: Option<Entity<ProblemReports>>,
    /// Look at the kept reports at the next draw.
    reports_due: bool,
    /// Settings, where the window offers it.
    settings: settings::host::Slot,
    finder: finder::Slot,
    updates: updates::Slot,
    /// The Preview tab's document, once one was shown.
    preview: Option<Entity<ui::preview::Preview>>,
    /// The Data tab's table, once one was shown.
    data: Option<Entity<ui::data_table::DataTable>>,
    /// Keeps the Data tab's edits, where the window has one.
    table_store: Option<Arc<dyn data_store::TableStore>>,
    /// Hands the editable table's edits to the store.
    data_saving: Option<ui::Subscription>,
    /// The dialogs opened with a name, for checks (`state`); a name
    /// counts while its dialog still holds the other end.
    dialogs: Vec<(SharedString, std::rc::Weak<()>)>,
    notices: notices::Slot,
}

impl Shell {
    /// Build the shell with its system tabs. `live` is the engine link's
    /// watch on connection and service status; `logs` answers `system.logs`.
    pub fn new(
        live: watch::Receiver<Live>,
        logs: Arc<dyn LogSource>,
        cx: &mut Context<Self>,
    ) -> Self {
        let shell = cx.entity().downgrade();
        let home = cx.new(|cx| HomeTab::new(live, logs, cx).with_search_in(shell));
        Self {
            home: home.clone(),
            open: vec![OpenTab {
                id: "home".into(),
                of: 0,
                view: home.clone().into(),
                app: None,
            }],
            listed: vec![Listed {
                id: "home".into(),
                title: "Home".into(),
                icon: "home".into(),
                focus: cx.focus_handle(),
                view: home.into(),
                app: None,
            }],
            selected: 0,
            tab_store: None,
            strip_scroll: ScrollHandle::new(),
            on_tab: None,
            rail_scroll: ScrollHandle::new(),
            rail_followed: None,
            first_run: None,
            install: None,
            cap: None,
            recent: Vec::new(),
            reports: None,
            reports_due: false,
            settings: Default::default(),
            finder: Default::default(),
            updates: Default::default(),
            preview: None,
            data: None,
            table_store: None,
            data_saving: None,
            dialogs: Vec::new(),
            notices: Default::default(),
        }
    }

    /// Cap how many apps stay loaded (see [`apps::loaded_cap`]).
    pub fn set_loaded_cap(&mut self, cap: Option<usize>, cx: &mut Context<Self>) {
        self.cap = cap;
        self.enforce_cap(cx);
    }

    /// Set the cap from the machine's hardware profile once the engine
    /// answers. Until then, no app is unloaded.
    pub fn follow_profile(
        &mut self,
        profile: futures::future::BoxFuture<'static, Result<String, String>>,
        cx: &mut Context<Self>,
    ) {
        cx.spawn(async move |shell, cx| {
            if let Ok(profile) = profile.await {
                let _ = shell.update(cx, |shell, cx| {
                    shell.set_loaded_cap(apps::loaded_cap(&profile), cx)
                });
            }
        })
        .detach();
    }

    /// Unload the least recently opened apps past the cap, never the one
    /// on screen.
    fn enforce_cap(&mut self, cx: &mut Context<Self>) {
        let Some(cap) = self.cap else {
            return;
        };
        let mut loaded = self.app_views();
        loaded.retain(|(_, app)| app.read(cx).is_loaded());
        // An app built behind the others, its tab never opened, goes first.
        loaded.sort_by_key(|(id, _)| self.recent.iter().position(|recent| recent == id));
        let excess = loaded.len().saturating_sub(cap);
        let shown = &self.open[self.selected].id;
        let behind = loaded.iter().filter(|(id, _)| id != shown);
        for (_, app) in behind.take(excess) {
            app.update(cx, |app, cx| app.unload(cx));
        }
    }

    /// What the app the rail lists at `of` asks for, in any of its tabs:
    /// the highest count, or else a dot.
    pub(crate) fn attention(&self, of: usize, cx: &Context<Self>) -> Attention {
        let more = self.more_views().filter(|(tab, _)| tab.of == of);
        let views = self.listed[of].app.iter().chain(more.map(|(_, app)| app));
        let asked = views.map(|app| match app.read(cx).attention() {
            Attention::Count(0) => Attention::None,
            asked => asked,
        });
        asked.fold(Attention::None, |all, asked| match (all, asked) {
            (Attention::Count(a), Attention::Count(b)) => Attention::Count(a.max(b)),
            (Attention::Count(n), _) | (_, Attention::Count(n)) => Attention::Count(n),
            (Attention::Dot, _) | (_, Attention::Dot) => Attention::Dot,
            _ => Attention::None,
        })
    }

    /// Every view of an app the window holds, by the id of the tab that
    /// shows it: the first of each app, open or not, then the others.
    fn app_views(&self) -> Vec<(SharedString, Entity<AppTab>)> {
        let first = self
            .listed
            .iter()
            .filter_map(|e| Some((e.id.clone(), e.app.clone()?)));
        let more = self
            .more_views()
            .map(|(tab, app)| (tab.id.clone(), app.clone()));
        first.chain(more).collect()
    }

    /// The open tabs with a view of an app other than its first.
    fn more_views(&self) -> impl Iterator<Item = (&OpenTab, &Entity<AppTab>)> {
        self.open.iter().filter_map(|tab| {
            let app = tab.app.as_ref()?;
            let first = self.listed[tab.of].app.as_ref();
            (first != Some(app)).then_some((tab, app))
        })
    }

    /// Show the first-run flow until it finishes. `created`: the Capsule
    /// was made at this launch.
    pub fn start_first_run(
        &mut self,
        setup: Arc<dyn Setup>,
        created: bool,
        cx: &mut Context<Self>,
    ) {
        let first_run = cx.new(|cx| FirstRun::new(setup, created, cx));
        cx.subscribe(&first_run, |shell, _, _: &Finished, cx| {
            shell.first_run = None;
            cx.notify();
        })
        .detach();
        self.first_run = Some(first_run);
        cx.notify();
    }

    /// An app asked for `model`: show its download in place of the tab on
    /// screen. Resolves with how it ended. A second request while one is
    /// showing replaces it, and the first resolves `Declined`.
    pub fn install_model(
        &mut self,
        model: String,
        app: String,
        source: Arc<dyn ModelSource>,
        cx: &mut Context<Self>,
    ) -> futures::channel::oneshot::Receiver<InstallOutcome> {
        let (answer, answered) = futures::channel::oneshot::channel();
        let view = cx.new(|cx| ModelInstall::new(source, model, app, cx));
        let mut answer = Some(answer);
        cx.subscribe(&view, move |shell, view, outcome: &InstallOutcome, cx| {
            if let Some(answer) = answer.take() {
                let _ = answer.send(outcome.clone());
            }
            if shell.install.as_ref() == Some(&view) {
                shell.install = None;
                cx.notify();
            }
        })
        .detach();
        self.install = Some(view);
        cx.notify();
        answered
    }

    /// Serve apps' window requests from `queued` (see [`install::requests`]).
    /// Installing a model shows its download with the app's name; the app
    /// learns the outcome from the engine (`models.info`). A reported
    /// problem is written as `app_error` and asked about.
    pub fn serve_requests(
        &mut self,
        mut queued: futures::channel::mpsc::UnboundedReceiver<(
            String,
            isonomic_app::WindowRequest,
        )>,
        source: Arc<dyn ModelSource>,
        cx: &mut Context<Self>,
    ) {
        use futures::StreamExt as _;
        cx.spawn(async move |shell, cx| {
            while let Some((app, request)) = queued.next().await {
                let served = shell.update(cx, |shell, cx| {
                    if let isonomic_app::WindowRequest::Report(problem) = request {
                        return shell.app_reported(&app, problem, cx);
                    }
                    if let isonomic_app::WindowRequest::InstallModel { model } = request {
                        let name = shell
                            .listed
                            .iter()
                            .find(|entry| entry.id == app)
                            .map(|entry| entry.title.to_string())
                            .unwrap_or(app);
                        // The app reads the outcome from the engine, not from here.
                        drop(shell.install_model(model, name, Arc::clone(&source), cx));
                    }
                });
                if served.is_err() {
                    break; // the shell is gone
                }
            }
        })
        .detach();
    }

    /// The model install on screen, if any.
    pub fn model_install(&self) -> Option<&Entity<ModelInstall>> {
        self.install.as_ref()
    }

    /// The first-run flow, while it is showing.
    pub fn first_run(&self) -> Option<&Entity<FirstRun>> {
        self.first_run.as_ref()
    }

    /// The Home tab.
    pub fn home(&self) -> &Entity<HomeTab> {
        &self.home
    }

    /// Put keyboard focus where a keyboard user starts: the selected tab's
    /// rail button, or first run while it shows. The window calls it when
    /// it opens.
    pub fn focus_rail(&self, window: &mut Window, cx: &mut Context<Self>) {
        match &self.first_run {
            // First run stands in for the tabs, so focus starts there.
            Some(first_run) => first_run.read(cx).focus_handle().clone().focus(window, cx),
            None => self.focus_shown(window, cx),
        }
    }

    /// Put the keyboard on the rail button of what is on screen.
    pub(crate) fn focus_shown(&self, window: &mut Window, cx: &mut Context<Self>) {
        let of = self.open[self.selected].of;
        self.listed[of].focus.focus(window, cx);
    }

    /// Be told the id of the app on screen when it changes, as problem
    /// reports record it.
    pub fn on_tab_change(&mut self, tell: impl Fn(&str) + 'static) {
        self.on_tab = Some(Box::new(tell));
    }

    /// The rail button of `id`, for following keyboard focus.
    pub fn rail_focus(&self, id: &str) -> Option<&FocusHandle> {
        Some(&self.listed.iter().find(|entry| entry.id == id)?.focus)
    }

    /// Identifier of the tab on screen.
    pub fn selected_tab(&self) -> &str {
        &self.open[self.selected].id
    }

    /// Identifier of what the tab on screen is of: an app's id, or `home`.
    pub fn selected_app(&self) -> &str {
        &self.listed[self.open[self.selected].of].id
    }

    /// Add an app crate to the rail. The app is built when a tab of it is
    /// first opened.
    pub fn mount(&mut self, registration: Registration, host: AppHost, cx: &mut Context<Self>) {
        let manifest = registration.manifest();
        let (id, title) = (manifest.id.clone(), manifest.name.clone());
        let icon = manifest.icon.clone();
        self.list_in_settings(manifest, cx);
        let app = apps::tab(registration, host, cx);
        self.watch_app(&app, cx);
        if let Some(reports) = &self.reports {
            reports.update(cx, |r, _| r.name_app(&id, &title));
        }
        self.listed.push(Listed {
            id: id.into(),
            title: title.into(),
            icon: icon.into(),
            focus: cx.focus_handle(),
            view: app.clone().into(),
            app: Some(app),
        });
        cx.notify();
    }

    fn watch_app(&self, app: &Entity<AppTab>, cx: &mut Context<Self>) {
        // The rail redraws when the app asks for attention.
        cx.observe(app, |shell, app, cx| {
            shell.attention_changed(&app, cx);
            cx.notify();
        })
        .detach();
        // A contained failure wrote a report: ask about it straight away.
        cx.subscribe(app, |shell, _, _: &apps::Stopped, cx| shell.reports_due(cx))
            .detach();
    }

    /// Open a deep link: show a tab of the app it names, opening one if
    /// there is none, and hand it the link. A link to an app that only has
    /// its place here opens the placeholder, which says so. `false` if
    /// nothing on the rail has that name.
    pub fn open_link(&mut self, url: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(target) = apps::link_target(url) else {
            return false;
        };
        let named = |entry: &Listed| entry.is_app() && apps::link_segment(&entry.id) == target;
        let Some(of) = self.listed.iter().position(named) else {
            return false;
        };
        self.finder.place_changes();
        let at = self.tab_of(of, cx);
        if let Some(app) = self.open[at].app.clone() {
            app.update(cx, |app, cx| app.open_link(url, cx));
        }
        self.show_built(at, window, cx);
        true
    }

    /// Show a tab of the app with `id` and build it if needed, as a click
    /// on the rail would. `false` if no such app is mounted.
    pub fn open_app(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let mounted = |entry: &Listed| entry.app.is_some() && entry.id == id;
        let Some(of) = self.listed.iter().position(mounted) else {
            return false;
        };
        let at = self.tab_of(of, cx);
        self.show_built(at, window, cx);
        true
    }

    /// The app with `id`, if it is mounted: as the tab of it that was shown
    /// last has it, or its first when none is open.
    pub fn app(&self, id: &str) -> Option<&Entity<AppTab>> {
        let of = self.listed.iter().position(|entry| entry.id == id)?;
        match self.last_shown(of) {
            Some(at) => self.open[at].app.as_ref(),
            None => self.listed[of].app.as_ref(),
        }
    }

    /// Select the tab at `at`, and see that its app is built also when it
    /// was on screen already.
    fn show_built(&mut self, at: usize, window: &mut Window, cx: &mut Context<Self>) {
        if at == self.selected {
            if let Some(app) = &self.open[at].app {
                app.update(cx, |app, cx| app.activate(window, cx));
            }
        }
        // Also when it is: Settings may be standing in for it.
        self.select(at, window, cx);
    }

    fn select(&mut self, at: usize, window: &mut Window, cx: &mut Context<Self>) {
        // Choosing a tab puts Settings away.
        if self.settings.shown {
            self.note_opened(finder::on_screen(self, cx), cx);
            self.settings.shown = false;
            self.settings_hidden(cx);
            cx.notify();
        }
        self.bring(at, window, cx);
        // Also when it was the one behind Settings.
        self.note_opened(finder::app_key(self.selected_app()), cx);
    }

    /// Make the tab at `at` the selected one.
    fn bring(&mut self, at: usize, window: &mut Window, cx: &mut Context<Self>) {
        if at >= self.open.len() {
            return;
        }
        self.strip_scroll.scroll_to_item(at);
        if at == self.selected {
            return;
        }
        let from = self.selected_app().to_owned();
        self.selected = at;
        self.shown_changed(&from, window, cx);
    }

    /// Another tab is on screen, after one of the app `from`: say so, and
    /// build its app.
    fn shown_changed(&mut self, from: &str, window: &mut Window, cx: &mut Context<Self>) {
        let app = self.selected_app().to_owned();
        self.finder.tab_changes(from, &app);
        if let Some(tell) = &self.on_tab {
            tell(&app);
        }
        let shown = &self.open[self.selected];
        let (id, app) = (shown.id.clone(), shown.app.clone());
        self.recent.retain(|recent| *recent != id);
        self.recent.push(id);
        if let Some(app) = app {
            app.update(cx, |app, cx| app.activate(window, cx));
            self.enforce_cap(cx);
        }
        cx.notify();
    }
}
