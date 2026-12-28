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

use std::sync::Arc;

use isonomic_app::WindowRequest;
use ui::Context;

pub(crate) use open::WindowAsk;
pub(crate) use save::{no_dialog_words, saved_words};

/// The window's answer to apps' requests ([`isonomic_app::WindowRequests`]).
/// An app calls it from its own code with no access to the shell, so it
/// queues each request for [`Shell::serve_requests`](crate::Shell::serve_requests).
pub struct ShellRequests {
    queue: futures::channel::mpsc::UnboundedSender<(String, WindowRequest)>,
}

/// The requests' two ends: hand the first to the app host, the second to
/// the shell once it exists.
pub fn requests() -> (
    Arc<ShellRequests>,
    futures::channel::mpsc::UnboundedReceiver<(String, WindowRequest)>,
) {
    let (queue, queued) = futures::channel::mpsc::unbounded();
    (Arc::new(ShellRequests { queue }), queued)
}

/// Whether the window takes `request` on: what the SDK allows, of a kind
/// it handles, and for a page of Settings, one it has.
fn takes(request: &WindowRequest) -> bool {
    if !request.allowed() {
        return false;
    }
    match request {
        WindowRequest::InstallModel { .. }
        | WindowRequest::Report(_)
        | WindowRequest::SaveFile(_)
        | WindowRequest::OpenFiles(_) => true,
        WindowRequest::OpenLink { url } => crate::apps::link_target(url).is_some(),
        WindowRequest::OpenSettings { page } => open::has_page(page),
        // A kind this window does not handle yet.
        _ => false,
    }
}

impl isonomic_app::WindowRequests for ShellRequests {
    fn request(&self, app: &str, request: WindowRequest) -> bool {
        takes(&request)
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
        mut queued: futures::channel::mpsc::UnboundedReceiver<(String, WindowRequest)>,
        source: Arc<dyn crate::install::ModelSource>,
        cx: &mut Context<Self>,
    ) {
        use futures::StreamExt as _;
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
