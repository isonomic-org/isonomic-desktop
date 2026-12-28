// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! What apps ask of the window from their own code (the SDK's
//! [`isonomic_app::WindowRequest`]): to install a model, report a problem,
//! open another app's link or a Settings page, save a file, or open files.
//! Each request is queued, and the shell serves the queue: each kind in a
//! module of its own.

mod files;
mod open;
mod save;

use std::sync::{Arc, Mutex, MutexGuard};

use isonomic_app::WindowRequest;
use ui::Context;

pub(crate) use open::WindowAsk;
pub(crate) use save::{no_dialog_words, saved_words};

/// The window's answer to apps' requests ([`isonomic_app::WindowRequests`]).
/// An app calls it from its own code with no access to the shell, so it
/// queues each request for [`Shell::serve_requests`](crate::Shell::serve_requests).
pub struct ShellRequests {
    queue: futures::channel::mpsc::UnboundedSender<(String, WindowRequest)>,
    lineup: Shared,
}

/// The requests' far end, for [`Shell::serve_requests`](crate::Shell::serve_requests).
pub struct Queued {
    queued: futures::channel::mpsc::UnboundedReceiver<(String, WindowRequest)>,
    lineup: Shared,
}

/// What of the lineup the window's answers turn on, kept where apps' own
/// code can read it: the shell writes it as apps join the lineup.
#[derive(Default)]
pub(crate) struct Lineup {
    /// The name each app in the lineup takes links by.
    links: Vec<String>,
    /// The apps with a page of their own in Settings.
    paged: Vec<String>,
}

#[derive(Clone, Default)]
pub(crate) struct Shared(Arc<Mutex<Lineup>>);

impl Shared {
    fn lock(&self) -> MutexGuard<'_, Lineup> {
        self.0
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

/// The requests' two ends: hand the first to the app host, the second to
/// the shell once it exists.
pub fn requests() -> (Arc<ShellRequests>, Queued) {
    let (queue, queued) = futures::channel::mpsc::unbounded();
    let lineup = Shared::default();
    let requests = ShellRequests {
        queue,
        lineup: lineup.clone(),
    };
    (Arc::new(requests), Queued { queued, lineup })
}

/// Whether the window takes `request` from the app `app` on: what the SDK
/// allows, of a kind it handles, a link an app in `lineup` takes, and for
/// a page of Settings, one it has.
fn takes(app: &str, request: &WindowRequest, lineup: &Lineup) -> bool {
    if !request.allowed() {
        return false;
    }
    match request {
        WindowRequest::InstallModel { .. }
        | WindowRequest::Report(_)
        | WindowRequest::SaveFile(_)
        | WindowRequest::OpenFiles(_) => true,
        WindowRequest::OpenLink { url } => crate::apps::link_target(url)
            .is_some_and(|target| lineup.links.iter().any(|name| name == target)),
        WindowRequest::OpenSettings { page } => open::has_page(app, page, &lineup.paged),
        // A kind this window does not handle yet.
        _ => false,
    }
}

impl isonomic_app::WindowRequests for ShellRequests {
    fn request(&self, app: &str, request: WindowRequest) -> bool {
        takes(app, &request, &self.lineup.lock())
            && self
                .queue
                .unbounded_send((app.to_string(), request))
                .is_ok()
    }
}

impl crate::Shell {
    /// Serve apps' window requests from `queued` (see [`requests`]).
    /// Installing a model shows its download with the app's name; the app
    /// learns the outcome from the engine (`models.info`). A reported
    /// problem is written as `app_error` and asked about. A link, a
    /// Settings page and files picked for an app are answered at the
    /// window's next draw, which they need.
    pub fn serve_requests(
        &mut self,
        queued: Queued,
        source: Arc<dyn crate::install::ModelSource>,
        cx: &mut Context<Self>,
    ) {
        use futures::StreamExt as _;
        let Queued { mut queued, lineup } = queued;
        self.request_lineup = Some(lineup);
        self.lineup_changed(cx);
        cx.spawn(async move |shell, cx| {
            while let Some((app, request)) = queued.next().await {
                let source = Arc::clone(&source);
                let served = shell.update(cx, |shell, cx| shell.serve(app, request, source, cx));
                if served.is_err() {
                    break; // the shell is gone
                }
            }
        })
        .detach();
    }

    /// Note the lineup again for apps' requests: called as an app joins it.
    pub(crate) fn lineup_changed(&mut self, cx: &mut Context<Self>) {
        let Some(shared) = self.request_lineup.clone() else {
            return;
        };
        let apps: Vec<String> = self
            .listed
            .iter()
            .filter(|entry| entry.is_app())
            .map(|entry| entry.id.to_string())
            .collect();
        let links = apps
            .iter()
            .map(|id| crate::apps::link_segment(id).to_string())
            .collect();
        let paged = apps
            .into_iter()
            .filter(|id| self.has_settings_page(&crate::settings::app_pages::key(id), cx))
            .collect();
        *shared.lock() = Lineup { links, paged };
    }

    /// Answer one request from the app `app`.
    fn serve(
        &mut self,
        app: String,
        request: WindowRequest,
        source: Arc<dyn crate::install::ModelSource>,
        cx: &mut Context<Self>,
    ) {
        match request {
            WindowRequest::Report(problem) => self.app_reported(&app, problem, cx),
            WindowRequest::InstallModel { model } => {
                let name = self.app_name(&app);
                // The app reads the outcome from the engine, not from here.
                drop(self.install_model(model, name, source, cx));
            }
            WindowRequest::OpenLink { url } => self.ask_window(WindowAsk::Link(url), cx),
            WindowRequest::OpenSettings { page } => {
                self.ask_window(WindowAsk::Settings(open::page_key(&app, &page)), cx)
            }
            WindowRequest::SaveFile(file) => self.save_for_app(&app, file, cx),
            WindowRequest::OpenFiles(ask) => self.open_files_for_app(app, ask, cx),
            _ => {}
        }
    }

    /// The name the window shows for the app `app`: its title in the
    /// lineup, or its id when it has none.
    pub(crate) fn app_name(&self, app: &str) -> String {
        self.listed
            .iter()
            .find(|entry| entry.id == app)
            .map_or_else(|| app.to_string(), |entry| entry.title.to_string())
    }
}
