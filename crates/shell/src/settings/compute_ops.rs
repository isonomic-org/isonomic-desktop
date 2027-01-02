// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Compute's own state: what is picked for the inspector, and which view
//! (Hardware, Flow, List) the person last chose, kept in the window's
//! settings under `compute.view`.

use serde_json::Value;
use ui::Context;

use super::model::ModelEvent;
use super::nav;
use super::pages::compute;
use super::Settings;

/// What is picked on Compute.
#[derive(Debug, Clone, Default)]
pub struct ComputeState {
    /// The model picked under Running here; `None` for this device.
    pub selected: Option<String>,
    /// The page is on show and its kept view was chosen for it.
    pub shown: bool,
    /// The view chosen on arriving, when nothing was kept: a view that
    /// differs from it was the person's choice.
    pub arrived: usize,
    /// The tab last seen on Compute: the kit keeps it while away.
    pub tab: usize,
}

impl Settings {
    /// Show `model` in Compute's inspector, or this device for `None`.
    pub fn pick_on_compute(&mut self, model: Option<String>, cx: &mut Context<Self>) {
        self.compute.selected = model;
        cx.notify();
    }

    /// What is picked on Compute.
    pub fn compute(&self) -> &ComputeState {
        &self.compute
    }

    /// The selection moved to `page`. On arriving at Compute its kept view
    /// is chosen; once there, a view the person picks is kept.
    pub(super) fn compute_shown(&mut self, page: &str, cx: &mut Context<Self>) {
        if page != compute::PAGE {
            self.compute.shown = false;
            return;
        }
        let Some(ix) = nav::index(compute::PAGE) else {
            return;
        };
        // As the theme applies it: the kept choice, or the system's.
        let reduce = ui::appearance::motion_reduced(cx);
        let model = self.model.read(cx);
        let kept = model.value(compute::VIEW).and_then(Value::as_str);
        let wanted = compute::remembered(kept, reduce);
        let kept = kept.and_then(|kept| compute::VIEWS.iter().position(|v| *v == kept));
        let loaded = model.loaded();
        let tab = self.selection.read(cx).tab_ix(ix);
        if !self.compute.shown {
            self.compute.shown = true;
            self.compute.arrived = wanted;
            if tab != self.compute.tab {
                // Compute was reached without the selection saying so (by
                // search), and this is the person's first pick there.
                self.compute.tab = tab;
                if loaded && tab != kept.unwrap_or(wanted) {
                    self.keep_compute_view(tab, cx);
                }
                return;
            }
            self.compute.tab = wanted;
            if tab != wanted {
                self.selection
                    .update(cx, |selection, cx| selection.select_tab(ix, wanted, cx));
            }
            return;
        }
        self.compute.tab = tab;
        if loaded && tab != kept.unwrap_or(self.compute.arrived) {
            self.keep_compute_view(tab, cx);
        }
    }

    /// Preserve a tab picked before the first read. After a failed write
    /// the store has the last saved view and the rejected pick must go.
    pub(super) fn compute_read(&mut self, event: &ModelEvent, cx: &mut Context<Self>) {
        let page = self.page(cx);
        let Some(ix) = nav::index(compute::PAGE) else {
            return;
        };
        let tab = self.selection.read(cx).tab_ix(ix);
        if *event == ModelEvent::Restored {
            // On re-entry the current tab must not look like a fresh pick.
            self.compute.tab = tab;
        } else if page == compute::PAGE && self.compute.shown && tab != self.compute.arrived {
            self.keep_compute_view(tab, cx);
            return;
        }
        self.compute.shown = false;
        self.compute_shown(page, cx);
    }

    fn keep_compute_view(&mut self, tab: usize, cx: &mut Context<Self>) {
        let view = compute::VIEWS
            .get(tab)
            .copied()
            .unwrap_or(compute::VIEWS[0]);
        self.model.update(cx, |model, cx| {
            model.set(compute::VIEW, Value::String(view.into()), cx)
        });
    }
}
