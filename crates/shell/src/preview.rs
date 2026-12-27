// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! The Preview tab: a view document drawn live in its preview frame.
//!
//! The tab joins the lineup the first time a document is shown and stays
//! for the rest of the window's life; a later document replaces the one
//! on screen, and nodes both share keep their state. The view reaches
//! nothing outside its frame (see [`ui::preview`]).

use ui::preview::Preview;
use ui::views::{Edit, EditError};
use ui::{AppContext as _, Context, Entity, SharedString, Window};

use crate::{Listed, Shell};

/// The Preview tab's id in the lineup.
pub const PREVIEW_TAB: &str = "preview";

/// A small sample document, shown when the window is asked for a preview
/// without one.
pub const SAMPLE: &str = include_str!("preview_sample.view");

impl Shell {
    /// Show `source` under `title` in the Preview tab, adding the tab if
    /// needed, and bring the tab on screen.
    pub fn open_preview(
        &mut self,
        title: impl Into<SharedString>,
        source: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<Preview> {
        let preview = self.show_preview(title, source, cx);
        if let Some(of) = self.listed.iter().position(|t| t.id == PREVIEW_TAB) {
            let at = self.tab_of(of, cx);
            self.select(at, window, cx);
        }
        preview
    }

    /// Show `source` under `title` in the Preview tab without changing the
    /// tab on screen.
    pub fn show_preview(
        &mut self,
        title: impl Into<SharedString>,
        source: &str,
        cx: &mut Context<Self>,
    ) -> Entity<Preview> {
        let title = title.into();
        if let Some(preview) = self.preview.clone() {
            preview.update(cx, |p, cx| p.set_source(title, source, cx));
            return preview;
        }
        let preview = cx.new(|cx| Preview::new(title, source, cx));
        self.preview = Some(preview.clone());
        self.listed.push(Listed {
            id: PREVIEW_TAB.into(),
            title: "Preview".into(),
            icon: "eye".into(),
            focus: cx.focus_handle(),
            view: preview.clone().into(),
            app: None,
        });
        cx.notify();
        preview
    }

    /// Edit the document in the Preview tab by find and replace. Fails,
    /// changing nothing, when no preview is shown or an edit does not match.
    pub fn edit_preview(&mut self, edits: &[Edit], cx: &mut Context<Self>) -> Result<(), String> {
        let Some(preview) = self.preview.clone() else {
            return Err("No preview is shown.".to_owned());
        };
        preview
            .update(cx, |p, cx| p.apply_edits(edits, cx))
            .map_err(|e: EditError| e.to_string())
    }

    /// The Preview tab's content, once a document was shown.
    pub fn preview(&self) -> Option<&Entity<Preview>> {
        self.preview.as_ref()
    }
}
