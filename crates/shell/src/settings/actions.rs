// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! What the pages ask of the view: the login item, Retry, restarting the
//! engine and collecting diagnostics. Each runs off the foreground thread
//! and shows its outcome on its row; a control waiting for an answer is
//! disabled until it comes.

use std::path::PathBuf;
use std::sync::Arc;

use serde_json::Value;
use ui::{AppContext as _, Context};

use super::pages::general::START_AT_LOGIN;
use super::pages::LoginRow;
use super::{diagnostics, Settings};
use crate::menubar::LoginToggle;

/// The file Collect diagnostics suggests.
pub const DIAGNOSTICS_FILE: &str = "isonomic-diagnostics.txt";

impl Settings {
    /// Let General and Engine turn the login item on and off.
    pub fn use_login(&mut self, login: Arc<dyn LoginToggle>, cx: &mut Context<Self>) {
        self.login = Some(login);
        self.login_row = Some(LoginRow::default());
        self.read_login(cx);
    }

    /// Ask the system whether the login item is on: the system is the
    /// truth, whatever was kept.
    pub(super) fn read_login(&mut self, cx: &mut Context<Self>) {
        let Some(login) = self.login.clone() else {
            return;
        };
        let read = cx.background_spawn(async move { login.enabled() });
        cx.spawn(async move |view, cx| {
            let on = read.await;
            let _ = view.update(cx, |view, cx| {
                if let Some(row) = view.login_row.as_mut() {
                    row.on = Some(on);
                }
                view.model.update(cx, |model, cx| {
                    model.set(START_AT_LOGIN, Value::Bool(on), cx)
                });
                cx.notify();
            });
        })
        .detach();
    }

    /// Turn the login item on or off. A refusal puts the switch back and
    /// says the system's reason.
    pub fn set_login(&mut self, on: bool, cx: &mut Context<Self>) {
        let (Some(login), Some(row)) = (self.login.clone(), self.login_row.as_mut()) else {
            return;
        };
        row.busy = true;
        row.error = None;
        cx.notify();
        let set = cx.background_spawn(async move {
            let outcome = login.set_enabled(on);
            (outcome, login.enabled())
        });
        cx.spawn(async move |view, cx| {
            let (outcome, now) = set.await;
            let _ = view.update(cx, |view, cx| {
                if let Some(row) = view.login_row.as_mut() {
                    row.busy = false;
                    row.on = Some(now);
                    row.error = outcome.err();
                }
                view.model.update(cx, |model, cx| {
                    model.set(START_AT_LOGIN, Value::Bool(now), cx)
                });
                cx.notify();
            });
        })
        .detach();
    }

    /// Ask the engine to start the degraded `service` again. Its status
    /// events bring the outcome.
    pub fn retry(&mut self, service: String, cx: &mut Context<Self>) {
        let Some(engine) = self.engine.clone() else {
            return;
        };
        if !self.ops.retrying.insert(service.clone()) {
            return;
        }
        self.ops.retry_failed = None;
        cx.notify();
        let sent = engine.retry(&service);
        cx.spawn(async move |view, cx| {
            let outcome = sent.await;
            let _ = view.update(cx, |view, cx| {
                view.ops.retrying.remove(&service);
                if let Err(why) = outcome {
                    view.ops.retry_failed = Some((service, why));
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Stop the engine in order; the window's link starts it again.
    pub fn restart_engine(&mut self, cx: &mut Context<Self>) {
        let Some(engine) = self.engine.clone() else {
            return;
        };
        if self.ops.restarting {
            return;
        }
        self.ops.restarting = true;
        self.ops.restart_failed = None;
        cx.notify();
        let stop = engine.shutdown();
        cx.spawn(async move |view, cx| {
            let outcome = stop.await;
            let _ = view.update(cx, |view, cx| {
                view.ops.restarting = false;
                view.ops.restart_failed = outcome.err();
                cx.notify();
            });
        })
        .detach();
    }

    /// Gather each service's last lines and the engine's status into one
    /// file, where the person chooses.
    pub fn collect_diagnostics(&mut self, cx: &mut Context<Self>) {
        let Some(engine) = self.engine.clone() else {
            return;
        };
        if self.ops.collecting {
            return;
        }
        self.ops.collecting = true;
        self.ops.diagnostics = None;
        cx.notify();
        let live = self.live.clone();
        let home = std::env::var_os("HOME").map_or_else(|| PathBuf::from("."), PathBuf::from);
        let chosen = cx.prompt_for_new_path(&home, Some(DIAGNOSTICS_FILE));
        cx.spawn(async move |view, cx| {
            let said = match chosen.await {
                Ok(Ok(Some(path))) => {
                    let text = diagnostics::gather(&live, engine.as_ref()).await;
                    let written = {
                        let path = path.clone();
                        cx.background_spawn(async move { std::fs::write(&path, text) })
                            .await
                    };
                    Some(match written {
                        Ok(()) => format!("Saved to {}.", path.display()),
                        Err(error) => format!("Could not save the file: {error}."),
                    })
                }
                Ok(Ok(None)) => None,
                Ok(Err(error)) => Some(format!("Could not open the save dialog: {error}.")),
                Err(_) => None,
            };
            let _ = view.update(cx, |view, cx| {
                view.ops.collecting = false;
                view.ops.diagnostics = said;
                cx.notify();
            });
        })
        .detach();
    }
}
