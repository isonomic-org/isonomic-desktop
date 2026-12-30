// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! The app host: first-party apps are crates compiled into the window.
//!
//! An app crate implements the SDK's `isonomic_app::App` and the window
//! links it with `isonomic_app::register`. Each registration becomes a lineup
//! entry. The shell shows new or expanded permissions before it asks
//! the engine for the app's token (`apps.grant`, from the app's own
//! manifest), scopes a client to it and hands the app its context. From then
//! on the tab draws the app's root view and its tabs follow its attention
//! signal. The shell never calls the engine for the app. An app with work of
//! its own to do can be built when the window opens instead
//! ([`AppTab::load_at_start`]).
//!
//! An app can have several tabs. Each builds the app again
//! ([`AppTab::another`]), so no two share a view; they share the token.
//!
//! The hardware profile caps how many apps stay loaded ([`loaded_cap`]).
//! Past the cap the shell unloads the least recently used: the app's
//! `on_unload` runs, its view is dropped, and the next open builds it
//! again with the token it already has.

pub mod asks;
mod consent;
mod lineup;
mod links;

use std::sync::{Mutex, MutexGuard};

use futures::future::{FutureExt as _, Shared};
use std::rc::Rc;
use std::sync::Arc;

use isonomic_app::{
    AppContext, Attention, LoadedApp, OpenedFile, Registration, SettingsStore, WindowRequests,
};
use isonomic_client::{AppClient, Client};

use crate::lifecycle::{ASK_AGAIN, ASK_AGAIN_MOST};
use crate::user_input::UserInput;
pub(crate) use lineup::Placeholder;
pub use lineup::{lineup, place_of, Entry, Place, LINEUP};
use links::keep_link;
pub use links::{link_label, link_segment, link_target, LINK_MAX, PENDING_LINKS_MAX};
use tokio::sync::watch;
use ui::base::h_flex;
use ui::component::alert::Alert;
use ui::component::spinner::Spinner;
use ui::component::theme::ActiveTheme as _;
use ui::component::Sizable as _;
use ui::{
    div, AppContext as _, Context, InteractiveElement as _, IntoElement, ParentElement as _,
    Render, SharedString, Styled as _, Task, TestSupportExt as _, Window,
};

/// How many apps stay loaded on a machine of `profile` (the engine
/// supervisor's spec): `None` means no cap.
pub fn loaded_cap(profile: &str) -> Option<usize> {
    match profile {
        "low" => Some(2),
        "high" => None,
        _ => Some(4),
    }
}

/// What the window gives every app: the engine and a settings store.
#[derive(Clone)]
pub struct AppHost {
    client: Client,
    settings: Arc<dyn SettingsStore>,
    /// Where apps' window requests go; none means every request is refused.
    requests: Option<Arc<dyn WindowRequests>>,
    /// Whether the person is acting in an app now, for approval tokens.
    input: Arc<UserInput>,
    fixture: bool,
}

impl AppHost {
    /// `client` is the shell's own client; apps only ever see a client
    /// scoped to their token.
    pub fn new(client: Client, settings: Arc<dyn SettingsStore>) -> Self {
        Self {
            client,
            settings,
            requests: None,
            input: Arc::default(),
            fixture: false,
        }
    }

    /// A test window with preapproved apps. Never records decisions.
    pub fn for_fixture(client: Client, settings: Arc<dyn SettingsStore>) -> Self {
        Self {
            fixture: true,
            ..Self::new(client, settings)
        }
    }

    /// Hand apps' requests (such as installing a model) to `requests`.
    pub fn with_requests(mut self, requests: Arc<dyn WindowRequests>) -> Self {
        self.requests = Some(requests);
        self
    }
}

/// An app panicked in a call the window made, and a report was written.
pub struct Stopped;

impl ui::EventEmitter<Stopped> for AppTab {}

/// Where an app's tab is.
pub enum AppState {
    /// Not opened yet.
    Closed,
    /// Waiting for a decision on the registered manifest.
    Reviewing,
    /// Stay closed until the person explicitly returns to review.
    Declined,
    /// Waiting for the engine to grant its token.
    Granting,
    Open(LoadedApp),
    /// The engine refused the grant, or could not be reached.
    Failed(String),
}

/// An app's token, which all its tabs share.
#[derive(Default)]
enum Grant {
    #[default]
    None,
    /// Asked of the engine, by the ask with this number; every tab that
    /// opens meanwhile waits for it.
    Asking(u64, Asking),
    Granted(AppClient),
}

/// An app's token, and how many times it was asked for.
#[derive(Default)]
struct Grants {
    now: Grant,
    asks: u64,
}

type Asking = Shared<Task<Result<AppClient, String>>>;

/// One app's tab: its registration, its state, and what its tab shows.
pub struct AppTab {
    registration: Registration,
    // The lineup keeps the first tab even when only another view is open.
    siblings: Vec<ui::WeakEntity<AppTab>>,
    host: AppHost,
    state: AppState,
    grant_request: consent::GrantRequest,
    attention: Attention,
    /// The app's token, asked for or granted. Kept across an unload, and
    /// shared by every tab of the app.
    client: Rc<Mutex<Grants>>,
    /// Deep links that arrived before the app was built.
    pending_links: Vec<String>,
    /// Files picked for the app's asks (by tag) before it was built.
    pending_files: Vec<(String, Vec<OpenedFile>)>,
    /// Being built without its tab being opened.
    behind: bool,
}

impl AppTab {
    pub fn new(registration: Registration, host: AppHost) -> Self {
        Self {
            registration,
            siblings: Vec::new(),
            host,
            state: AppState::Closed,
            grant_request: Default::default(),
            attention: Attention::None,
            client: Rc::default(),
            pending_links: Vec::new(),
            pending_files: Vec::new(),
            behind: false,
        }
    }

    /// Another tab of the same app, not opened yet: a view of its own, on
    /// the token the app has.
    pub fn another(&self) -> Self {
        Self {
            client: Rc::clone(&self.client),
            ..Self::new(self.registration.clone(), self.host.clone())
        }
    }

    pub(crate) fn add_sibling(&mut self, cx: &mut Context<Self>) -> ui::Entity<Self> {
        let tab = cx.new(|_| self.another());
        self.siblings.retain(|weak| weak.upgrade().is_some());
        self.siblings.push(tab.downgrade());
        tab
    }

    pub(crate) fn live_tab(first: &ui::Entity<Self>, cx: &ui::App) -> Option<ui::Entity<Self>> {
        std::iter::once(first.clone())
            .chain(
                first
                    .read(cx)
                    .siblings
                    .iter()
                    .filter_map(|weak| weak.upgrade()),
            )
            .find(|tab| matches!(tab.read(cx).state(), AppState::Open(_)))
    }

    /// A failed settings callback stops only the view that supplied it.
    pub(crate) fn settings_call<T>(
        &mut self,
        cx: &mut Context<Self>,
        call: impl FnOnce(&LoadedApp, &mut ui::App) -> T,
    ) -> Option<T> {
        let AppState::Open(app) = &self.state else {
            return None;
        };
        match reports::panic::contain(|| call(app, cx)) {
            Ok(value) => Some(value),
            Err(error) => {
                self.stopped(error, cx);
                None
            }
        }
    }

    fn grants(&self) -> MutexGuard<'_, Grants> {
        self.client.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn granted(&self) -> Option<AppClient> {
        match &self.grants().now {
            Grant::Granted(client) => Some(client.clone()),
            _ => None,
        }
    }

    /// The engine's answer to the app's grant: the one on its way, which
    /// another tab of the app may have asked for, or a new ask.
    fn grant(&self, approved: asks::Approved, cx: &mut Context<Self>) -> Asking {
        let mut grants = self.grants();
        if let Grant::Asking(_, asking) = &grants.now {
            return asking.clone();
        }
        grants.asks += 1;
        let ask = grants.asks;
        let client = self.host.client.clone();
        // Settled here, not by a tab: the tabs waiting may all be gone.
        let shared = Rc::clone(&self.client);
        let asking = cx
            .spawn(async move |_, _| {
                let granted = approved.grant(&client).await;
                let mut grants = shared.lock().unwrap_or_else(|e| e.into_inner());
                // Unless it was forgotten, and another asked since.
                if matches!(grants.now, Grant::Asking(asked, _) if asked == ask) {
                    // A failed grant is asked again by the next tab to open.
                    grants.now = match &granted {
                        Ok(client) => Grant::Granted(client.clone()),
                        Err(_) => Grant::None,
                    };
                }
                granted
            })
            .shared();
        grants.now = Grant::Asking(ask, asking.clone());
        asking
    }

    pub fn registration(&self) -> &Registration {
        &self.registration
    }

    pub fn state(&self) -> &AppState {
        &self.state
    }

    /// What the app last asked of the window.
    pub fn attention(&self) -> Attention {
        self.attention
    }

    /// The tab was selected. The first time, grant the app's token, then
    /// build the app. Later calls do nothing; a failed grant is tried again.
    pub fn activate(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.behind = false;
        self.ask(window, cx).detach();
    }

    /// Build the app without its tab being opened: once the engine is
    /// connected, and again after a failed grant, waiting longer each time.
    /// It ends once the app has been built, by this or by the person; from
    /// then on the app unloads and opens as any other. The keyboard stays
    /// where it is.
    pub(crate) fn load_at_start(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mut live = self.host.client.live();
        cx.spawn_in(window, async move |tab, cx| {
            let mut pause = ASK_AGAIN;
            while live.wait_for(|live| live.connected).await.is_ok() {
                let asked = tab.update_in(cx, |tab, window, cx| {
                    if !matches!(tab.state, AppState::Closed | AppState::Failed(_))
                        || tab.granted().is_some()
                    {
                        return None;
                    }
                    tab.behind = true;
                    Some(tab.ask(window, cx))
                });
                let Ok(Some(asked)) = asked else {
                    return; // built once already, or the tab is gone
                };
                asked.await;
                if !matches!(
                    tab.read_with(cx, |tab, _| tab.granted().is_none()
                        && matches!(tab.state, AppState::Failed(_))),
                    Ok(true)
                ) {
                    return;
                }
                cx.background_executor().timer(pause).await;
                pause = (pause * 2).min(ASK_AGAIN_MOST);
            }
        })
        .detach();
    }

    /// Grant the token if there is none yet, and build the app. The task
    /// ends once the engine has answered.
    fn ask(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Task<()> {
        if !matches!(self.state, AppState::Closed | AppState::Failed(_)) {
            return Task::ready(());
        }
        if let Some(client) = self.granted() {
            self.open(client, window, cx);
            return Task::ready(());
        }
        let Some(approved) = self.prior_approval() else {
            self.state = AppState::Reviewing;
            cx.notify();
            return Task::ready(());
        };
        self.start_grant(approved, window, cx)
    }

    fn start_grant(
        &mut self,
        approved: asks::Approved,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Task<()> {
        let request = self.grant_request.begin();
        self.state = AppState::Granting;
        cx.notify();
        let asking = self.grant(approved, cx);
        cx.spawn_in(window, async move |tab, cx| {
            let granted = asking.await;
            let _ = tab.update_in(cx, |tab, window, cx| match granted {
                _ if !tab.grant_request.accepts(request, &tab.state) => {}
                Ok(client) => tab.open(client, window, cx),
                Err(error) => {
                    tab.state = AppState::Failed(error);
                    cx.notify();
                }
            });
        })
    }

    /// Hand the app a deep link. An app that isn't built yet gets it once
    /// it is; the caller activates the tab.
    pub fn open_link(&mut self, url: &str, cx: &mut Context<Self>) {
        match &self.state {
            AppState::Open(app) => {
                if let Err(error) = reports::panic::contain(|| app.open_link(url, cx)) {
                    return self.stopped(error, cx);
                }
                // An app may open its links as it draws.
                let view = app.view().entity_id();
                ui::App::notify(cx, view);
            }
            AppState::Declined => {}
            _ => keep_link(&mut self.pending_links, url),
        }
    }

    /// Hand the app the files picked for its ask `tag`. An app that isn't
    /// built yet gets them once it is.
    pub fn files_opened(&mut self, tag: &str, files: Vec<OpenedFile>, cx: &mut Context<Self>) {
        match &self.state {
            AppState::Open(app) => {
                if let Err(error) = reports::panic::contain(|| app.files_opened(tag, files, cx)) {
                    self.stopped(error, cx);
                }
            }
            AppState::Declined => {}
            _ => self.pending_files.push((tag.to_string(), files)),
        }
    }

    /// The app panicked in a call the window made: its tab says so, the
    /// panic hook has written an `app_failed` report, and the next open
    /// builds it again.
    fn stopped(&mut self, error: String, cx: &mut Context<Self>) {
        self.state = AppState::Failed(format!("It stopped working ({error})"));
        self.attention = Attention::None;
        cx.emit(Stopped);
        cx.notify();
    }

    /// Built, or being built: it counts against the cap.
    pub fn is_loaded(&self) -> bool {
        matches!(self.state, AppState::Open(_) | AppState::Granting)
    }

    /// Tell the app, then drop its view. The next activation builds it
    /// again.
    pub fn unload(&mut self, cx: &mut Context<Self>) {
        if !matches!(self.state, AppState::Open(_)) {
            return;
        }
        if let AppState::Open(app) = std::mem::replace(&mut self.state, AppState::Closed) {
            // A panic while unloading is reported; the tab is closed either way.
            let _ = reports::panic::contain(|| app.unload(cx));
        }
        // An unloaded app can't ask for attention.
        self.attention = Attention::None;
        cx.notify();
    }

    /// The tab was closed: unload the app if it is built, and forget a
    /// grant on its way, a failure and links and files still waiting. The next
    /// activation starts over.
    pub fn close(&mut self, cx: &mut Context<Self>) {
        self.unload(cx);
        self.state = AppState::Closed;
        self.pending_links.clear();
        self.pending_files.clear();
        // The answer still reaches the app's other tabs that wait for it;
        // the next to open asks again.
        let mut grants = self.grants();
        if matches!(grants.now, Grant::Asking(..)) {
            grants.now = Grant::None;
        }
        drop(grants);
        cx.notify();
    }

    fn open(&mut self, client: AppClient, window: &mut Window, cx: &mut Context<Self>) {
        // Only the shared grant task may publish a token across tabs.
        let id = self.registration.manifest().id.clone();
        let (mut context, attention) =
            AppContext::new(&id, client, Arc::clone(&self.host.settings));
        if let Some(requests) = &self.host.requests {
            context = context.with_window(Arc::clone(requests));
        }
        // The shell's client mints, and only while the person acts here.
        context = context.with_user_actions(self.host.input.source(self.host.client.agents()));
        let registration = &self.registration;
        let focused = window.focused(cx);
        let built = reports::panic::contain(|| registration.open(context, window, cx));
        if std::mem::take(&mut self.behind) {
            // An app may take the keyboard as it is built; nobody opened it.
            match focused {
                Some(focused) => focused.focus(window, cx),
                None => window.blur(cx),
            }
        }
        let app = match built {
            Ok(app) => app,
            Err(error) => return self.stopped(error, cx),
        };
        for url in std::mem::take(&mut self.pending_links) {
            if let Err(error) = reports::panic::contain(|| app.open_link(&url, cx)) {
                return self.stopped(error, cx);
            }
        }
        for (tag, files) in std::mem::take(&mut self.pending_files) {
            if let Err(error) = reports::panic::contain(|| app.files_opened(&tag, files, cx)) {
                return self.stopped(error, cx);
            }
        }
        self.state = AppState::Open(app);
        self.follow(attention, cx);
        cx.notify();
    }

    /// Redraw when the app asks for (or stops asking for) attention.
    fn follow(&mut self, mut attention: watch::Receiver<Attention>, cx: &mut Context<Self>) {
        self.attention = *attention.borrow_and_update();
        cx.spawn(async move |tab, cx| {
            while attention.changed().await.is_ok() {
                let latest = *attention.borrow_and_update();
                let redrawn = tab.update(cx, |tab, cx| {
                    tab.attention = latest;
                    cx.notify();
                });
                if redrawn.is_err() {
                    break; // the tab is gone
                }
            }
        })
        .detach();
    }
}

impl Render for AppTab {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let id = self.registration.manifest().id.clone();
        let host = div()
            .id(SharedString::from(format!("app-{id}")))
            .test_support()
            .size_full();
        let muted = cx.theme().muted_foreground;
        let name = self.registration.manifest().name.clone();
        match &self.state {
            AppState::Open(app) => {
                let arm = |input: &Arc<UserInput>, id: &str| {
                    let (input, id) = (Arc::clone(input), id.to_string());
                    move |window: &mut Window, cx: &mut ui::App| input.arm(&id, window, cx)
                };
                let (down, up) = (arm(&self.host.input, &id), arm(&self.host.input, &id));
                let (key, key_up) = (arm(&self.host.input, &id), arm(&self.host.input, &id));
                host.capture_any_mouse_down(move |_, window, cx| down(window, cx))
                    .capture_any_mouse_up(move |_, window, cx| up(window, cx))
                    .capture_key_down(move |event, window, cx| {
                        if !event.is_held {
                            key(window, cx)
                        }
                    })
                    // A focused button clicks on the release of Enter or Space.
                    .capture_key_up(move |_, window, cx| key_up(window, cx))
                    .child(app.view())
                    .into_any_element()
            }
            AppState::Reviewing => host
                .child(consent::asking(self.registration.manifest(), cx))
                .into_any_element(),
            AppState::Declined => host.child(consent::declined(&name, cx)).into_any_element(),
            AppState::Closed | AppState::Granting => host
                .child(
                    h_flex()
                        .id("app-opening")
                        .test_support()
                        .size_full()
                        .justify_center()
                        .gap_2()
                        .text_color(muted)
                        .child(Spinner::new().small())
                        .child(format!("Opening {name}")),
                )
                .into_any_element(),
            AppState::Failed(error) => host
                .child(
                    div().id("app-failed").test_support().p_6().child(
                        Alert::error(
                            "app-failed-alert",
                            format!("{error}. Open it again to retry."),
                        )
                        .title(format!("{name} couldn't open")),
                    ),
                )
                .into_any_element(),
        }
    }
}

/// Make the entity for `registration`'s tab.
pub fn tab(registration: Registration, host: AppHost, cx: &mut ui::App) -> ui::Entity<AppTab> {
    cx.new(|_| AppTab::new(registration, host))
}
