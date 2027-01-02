// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! What the window says about itself for checks: where it is, the dialog
//! it has open, how its link to the engine stands and the downloads it is
//! following. A check asserts on these facts instead of reading them off
//! the screen. Reading them changes nothing and asks the engine nothing:
//! every fact is one the window already holds.

use std::rc::Rc;

use isonomic_client::Live;
use serde_json::{json, Value};
use ui::component::dialog::Dialog;
use ui::component::WindowExt as _;
use ui::{App, Entity, SharedString, Window};

use crate::first_run::ModelStep;
use crate::install::InstallStep;
use crate::Shell;

/// An app's facts for checks. Each app implements it once, on the view
/// that holds its window.
pub trait ReportState: Sized {
    fn report_state(view: &Entity<Self>, window: &mut Window, cx: &mut App) -> AppState;
}

/// The facts at one moment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppState {
    /// Where the window is: `first-run`, `install`, `settings/<page>`
    /// (with `/<tab>` on a page with tabs) or `tab/<tab id>`.
    pub route: String,
    /// The dialog on show, by the id the window gave it when it opened it;
    /// `dialog` for one it did not name.
    pub dialog: Option<String>,
    pub engine: EngineState,
    pub downloads: Vec<Download>,
}

/// The engine link as the window last heard it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EngineState {
    pub connected: bool,
    /// The engine's version, once it has said.
    pub version: Option<String>,
    /// Each service's name and state (`healthy`, `starting`, `degraded`,
    /// `stopped`), in the engine's order.
    pub services: Vec<(String, String)>,
}

/// A model download the window is following.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Download {
    pub model: String,
    pub received: u64,
    /// `None` while the engine does not know the size.
    pub total: Option<u64>,
}

impl EngineState {
    pub fn from_live(live: &Live) -> Self {
        let services = live
            .system
            .iter()
            .flat_map(|system| &system.services)
            .map(|service| {
                let state = serde_json::to_value(service.state)
                    .ok()
                    .and_then(|v| v.as_str().map(str::to_lowercase))
                    .unwrap_or_default();
                (service.name.clone(), state)
            })
            .collect();
        Self {
            connected: live.connected,
            version: live.engine.clone(),
            services,
        }
    }
}

impl AppState {
    /// The facts as one JSON object, for a check that reads them as text.
    pub fn to_json(&self) -> Value {
        json!({
            "route": self.route,
            "dialog": self.dialog,
            "engine": {
                "connected": self.engine.connected,
                "version": self.engine.version,
                "services": self.engine.services.iter()
                    .map(|(name, state)| json!({"name": name, "state": state}))
                    .collect::<Vec<_>>(),
            },
            "downloads": self.downloads.iter()
                .map(|d| json!({"model": d.model, "received": d.received, "total": d.total}))
                .collect::<Vec<_>>(),
        })
    }
}

impl Shell {
    /// Open a dialog that checks know as `id`. The name lives as long as
    /// the dialog: the dialog holds the only strong handle to it, so once
    /// the dialog is gone the name is too, and a later dialog opened
    /// without one is reported as `dialog`.
    pub fn open_named_dialog<F>(
        &mut self,
        id: impl Into<SharedString>,
        window: &mut Window,
        cx: &mut App,
        build: F,
    ) where
        F: Fn(Dialog, &mut Window, &mut App) -> Dialog + 'static,
    {
        let token = Rc::new(());
        self.dialogs.retain(|(_, alive)| alive.strong_count() > 0);
        self.dialogs.push((id.into(), Rc::downgrade(&token)));
        window.open_dialog(cx, move |dialog, window, cx| {
            let _named = &token;
            build(dialog, window, cx)
        });
    }

    /// The name of the newest named dialog still open.
    pub(crate) fn dialog_name(&self) -> Option<&SharedString> {
        self.dialogs
            .iter()
            .rev()
            .find(|(_, alive)| alive.strong_count() > 0)
            .map(|(id, _)| id)
    }

    fn route(&self, cx: &App) -> String {
        if self.first_run.is_some() {
            return "first-run".into();
        }
        if self.install.is_some() {
            return "install".into();
        }
        if let Some(settings) = self.settings() {
            let settings = settings.read(cx);
            let key = settings.page_key(cx);
            return match settings.tab(cx) {
                Some(tab) => format!("settings/{key}/{tab}"),
                None => format!("settings/{key}"),
            };
        }
        format!("tab/{}", self.selected_app())
    }

    fn downloads(&self, cx: &App) -> Vec<Download> {
        let mut downloads = Vec::new();
        if let Some(first_run) = &self.first_run {
            if let ModelStep::Downloading {
                model,
                received,
                total,
            } = first_run.read(cx).model()
            {
                downloads.push(Download {
                    model: model.model.clone(),
                    received: *received,
                    total: *total,
                });
            }
        }
        if let Some(install) = &self.install {
            let install = install.read(cx);
            if let InstallStep::Downloading { received, total } = install.step() {
                downloads.push(Download {
                    model: install.model().to_string(),
                    received: *received,
                    total: *total,
                });
            }
        }
        downloads
    }
}

impl ReportState for Shell {
    fn report_state(view: &Entity<Self>, window: &mut Window, cx: &mut App) -> AppState {
        let open = window.has_active_dialog(cx);
        let shell = view.read(cx);
        let dialog = open.then(|| {
            shell
                .dialog_name()
                .map_or_else(|| "dialog".into(), ToString::to_string)
        });
        AppState {
            route: shell.route(cx),
            dialog,
            engine: EngineState::from_live(shell.no_tabs.read(cx).live()),
            downloads: shell.downloads(cx),
        }
    }
}
