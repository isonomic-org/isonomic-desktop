// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! What the window hands Settings and what Settings changes in the window:
//! the apps on the rail, the window's keys, the problem reports kept on
//! this computer and how they are sent, an app's sub-page under Apps, and
//! putting every window setting back to its default.

use std::sync::Arc;

use futures::future::BoxFuture;
use futures::future::{FutureExt as _, Shared};

use reports::kept::Kept;
use reports::settings::{Mode, ReportSettings};
use reports::store::Pending;
use ui::{AppContext as _, Context};

use super::data::Loaded;
use super::data_privacy::{InstalledApp, Shortcut};
use super::pages::{advanced, apps};
use super::Settings;

/// The report-mode saves under way, the last one last.
pub type Saving = Shared<BoxFuture<'static, ()>>;

impl Settings {
    /// The apps on the rail, in rail order.
    pub fn set_apps(&mut self, installed: Vec<InstalledApp>, cx: &mut Context<Self>) {
        if self.apps != installed {
            self.apps = installed;
            self.privacy.asked = false;
            cx.notify();
        }
    }

    /// The apps on the rail, as Settings has them.
    pub fn apps(&self) -> &[InstalledApp] {
        &self.apps
    }

    /// The keys the window handles.
    pub fn set_shortcuts(&mut self, shortcuts: Vec<Shortcut>, cx: &mut Context<Self>) {
        self.shortcuts = shortcuts;
        cx.notify();
    }

    /// What Keyboard shortcuts' search holds.
    pub fn search_shortcuts(&mut self, sought: String, cx: &mut Context<Self>) {
        self.shortcut_search = sought;
        cx.notify();
    }

    /// The problem reports this window keeps, and their setting.
    pub fn use_reports(&mut self, kept: Arc<Kept>, cx: &mut Context<Self>) {
        self.reports = Some(kept);
        self.read_reports(cx);
    }

    /// Read the kept reports and how they are sent, off the foreground
    /// thread.
    pub(super) fn read_reports(&mut self, cx: &mut Context<Self>) {
        let Some(kept) = self.reports.clone() else {
            return;
        };
        let changes = self.privacy.report_changes;
        self.privacy.report_reads += 1;
        let reads = self.privacy.report_reads;
        let saved = self.report_saving.clone();
        let read = cx.background_spawn(async move {
            // After the saves under way, so the mode read is the one saved.
            if let Some(saved) = saved {
                saved.await;
            }
            (kept.pending(), kept.settings())
        });
        cx.spawn(async move |view, cx| {
            let (pending, settings) = read.await;
            let _ = view.update(cx, |view, cx| {
                // A later read, or a change made since this one began,
                // wins over it.
                if view.privacy.report_reads != reads {
                    return;
                }
                view.privacy.reports = Loaded::Ready(pending);
                if view.privacy.report_changes == changes {
                    view.privacy.report_mode = Some(settings.mode);
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Ask each time, send automatically, or never send. Shown at once,
    /// then saved after the save before it, so the last choice is the one
    /// kept. When the last choice cannot be saved, the reason is shown and
    /// the mode is read back from what was saved; a choice replaced by a
    /// later one is not reported.
    pub fn set_report_mode(&mut self, mode: Mode, cx: &mut Context<Self>) {
        let Some(kept) = self.reports.clone() else {
            return;
        };
        self.privacy.report_mode = Some(mode);
        self.privacy.report_failed = None;
        self.privacy.report_changes += 1;
        let change = self.privacy.report_changes;
        cx.notify();
        let earlier = self.report_saving.take();
        let saved = cx
            .background_spawn(async move {
                if let Some(earlier) = earlier {
                    earlier.await;
                }
                kept.save_settings(&ReportSettings { mode })
                    .map_err(|error| error.to_string())
            })
            .shared();
        self.report_saving = Some(saved.clone().map(|_| ()).boxed().shared());
        cx.spawn(async move |view, cx| {
            let answer = saved.await;
            let _ = view.update(cx, |view, cx| {
                if let Err(error) = answer {
                    if view.privacy.report_changes != change {
                        return;
                    }
                    view.privacy.report_failed =
                        Some(format!("The setting couldn\u{2019}t be saved ({error})."));
                    view.read_reports(cx);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// Delete one kept report. It cannot be put back.
    pub fn delete_report(&mut self, report: Pending, cx: &mut Context<Self>) {
        let Some(kept) = self.reports.clone() else {
            return;
        };
        if let Loaded::Ready(list) = &mut self.privacy.reports {
            list.retain(|kept| kept.path != report.path);
        }
        self.privacy.report_failed = None;
        cx.notify();
        let deleted = cx.background_spawn(async move { kept.discard(&report) });
        cx.spawn(async move |view, cx| {
            let answer = deleted.await;
            let _ = view.update(cx, |view, cx| {
                if let Err(error) = answer {
                    view.privacy.report_failed =
                        Some(format!("The report couldn\u{2019}t be deleted ({error})."));
                }
                view.read_reports(cx);
            });
        })
        .detach();
    }

    /// Open the sub-page of the app `id` under Apps.
    pub fn open_installed_app(&mut self, id: String, cx: &mut Context<Self>) {
        if self.page(cx) != apps::PAGE {
            self.open(apps::PAGE, cx);
        }
        self.app_open = Some(id);
        self.selection.update(cx, |selection, cx| {
            selection.open_sub_page(apps::APP_PAGE, cx)
        });
    }

    /// The app whose sub-page is open under Apps.
    pub fn app_open(&self) -> Option<&str> {
        self.app_open.as_deref()
    }

    /// Put every window setting back to its default, and apply the look
    /// that gives; and every app's, except what the person wrote there. What the engine holds is not touched, nor the
    /// person's own words in Dictionary.
    pub fn reset_all(&mut self, cx: &mut Context<Self>) {
        self.dictionary.removed = None;
        let model = self.model.clone();
        model.update(cx, |model, cx| model.reset_all(cx));
        advanced::after_reset(&model, cx);
        self.reset_apps(cx);
    }

    /// Open Connectors on its Custom tab.
    pub fn open_custom_connectors(&mut self, cx: &mut Context<Self>) {
        let page = super::pages::connectors::PAGE;
        let Some(ix) = super::nav::index(page) else {
            return;
        };
        self.open(page, cx);
        self.selection
            .update(cx, |selection, cx| selection.select_tab(ix, 2, cx));
    }
}
