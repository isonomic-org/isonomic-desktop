// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! What apps ask of the window from their own code: to install a model
//! (the SDK's window request, isonomic-sdk #31) or to report a problem.
//! Each request is queued, and the shell serves the queue.

use std::sync::Arc;

use ui::Context;

/// The window's answer to apps' requests ([`isonomic_app::WindowRequests`]).
/// An app calls it from its own code with no access to the shell, so it
/// queues each request for [`Shell::serve_requests`](crate::Shell::serve_requests).
pub struct ShellRequests {
    queue: futures::channel::mpsc::UnboundedSender<(String, isonomic_app::WindowRequest)>,
}

/// The requests' two ends: hand the first to the app host, the second to
/// the shell once it exists.
pub fn requests() -> (
    Arc<ShellRequests>,
    futures::channel::mpsc::UnboundedReceiver<(String, isonomic_app::WindowRequest)>,
) {
    let (queue, queued) = futures::channel::mpsc::unbounded();
    (Arc::new(ShellRequests { queue }), queued)
}

impl isonomic_app::WindowRequests for ShellRequests {
    fn request(&self, app: &str, request: isonomic_app::WindowRequest) -> bool {
        match request {
            isonomic_app::WindowRequest::InstallModel { .. }
            | isonomic_app::WindowRequest::Report(_) => self
                .queue
                .unbounded_send((app.to_string(), request))
                .is_ok(),
            // A kind this window does not handle yet.
            _ => false,
        }
    }
}

impl crate::Shell {
    /// Serve apps' window requests from `queued` (see [`requests`]).
    /// Installing a model shows its download with the app's name; the app
    /// learns the outcome from the engine (`models.info`). A reported
    /// problem is written as `app_error` and asked about.
    pub fn serve_requests(
        &mut self,
        mut queued: futures::channel::mpsc::UnboundedReceiver<(
            String,
            isonomic_app::WindowRequest,
        )>,
        source: Arc<dyn crate::install::ModelSource>,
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
}
