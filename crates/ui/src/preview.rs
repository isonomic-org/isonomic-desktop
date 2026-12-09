// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! A preview of a view document: the view drawn live with Isonomic UI
//! components, in a frame the view cannot change.
//!
//! A view written elsewhere (by an assistant, or read from a file) is shown
//! with [`Preview`]. Its outside world is [`PreviewHost`], which refuses
//! everything a view may ask (data, queries, calls, links, images, slots,
//! notices, questions and dialogs) and gives only the time. Links in its
//! text go to that host too, pictures are asked of it by name and never
//! loaded from an address, and its popups are drawn inside the frame. What
//! the person types stays in the preview's memory and is dropped with it.
//!
//! The document is changed the way the view tools change it: replaced
//! whole ([`Preview::set_source`]), streamed in ([`Preview::append`]), or
//! edited by find and replace ([`Preview::apply_edits`]). Nodes that are
//! still there keep their state across every change.

use std::{cell::RefCell, rc::Rc};

use isonomic_app::ui::{
    component::{h_flex, label::Label, v_flex, ActiveTheme as _, StyledExt as _},
    div, App, AppContext as _, Context, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, SharedString, Styled as _, Subscription, TestSupportExt as _,
    Window,
};
use views_gpui::{
    Diagnostic, Edit, EditError, Effect, Host, HostError, Limits, MemoryStore, Severity, Time,
    ViewEvent, ViewPane,
};

/// The host of a preview: it refuses every request and remembers the last
/// one it refused, so the frame can say so.
#[derive(Debug, Default)]
pub struct PreviewHost {
    refused: RefCell<Option<String>>,
}

impl PreviewHost {
    pub fn new() -> Rc<PreviewHost> {
        Rc::new(PreviewHost::default())
    }

    /// The last thing the view asked for and did not get.
    pub fn last_refused(&self) -> Option<String> {
        self.refused.borrow().clone()
    }

    /// Forget what was refused, for a new document.
    pub fn forget(&self) {
        self.refused.borrow_mut().take();
    }

    fn refuse<T>(&self, what: String) -> Result<T, HostError> {
        *self.refused.borrow_mut() = Some(what.clone());
        Err(HostError::Denied(what))
    }
}

impl Host for PreviewHost {
    fn data(&self, name: &str) -> Result<views_gpui::Value, HostError> {
        self.refuse(format!("data '{name}'"))
    }

    fn query(&self, name: &str, _args: &views_gpui::Value) -> Result<views_gpui::Value, HostError> {
        self.refuse(format!("query '{name}'"))
    }

    fn call(&self, name: &str, _args: &views_gpui::Value) -> Result<views_gpui::Value, HostError> {
        self.refuse(format!("function '{name}'"))
    }

    fn open(&self, target: &str) -> Result<(), HostError> {
        self.refuse(format!("opening '{target}'"))
    }

    fn image(&self, asset: &str) -> Result<std::sync::Arc<[u8]>, HostError> {
        self.refuse(format!("image '{asset}'"))
    }

    fn slot(&self, name: &str) -> Result<(), HostError> {
        self.refuse(format!("slot '{name}'"))
    }

    fn notify(&self, _text: &str) -> Result<(), HostError> {
        self.refuse("a notification".into())
    }

    fn confirm(&self, _text: &str) -> Result<(), HostError> {
        self.refuse("a question to the reader".into())
    }

    fn dialog(&self, title: &str) -> Result<(), HostError> {
        self.refuse(format!("a dialog '{title}'"))
    }

    /// The view's popups (popovers, menus, tooltips, lists, calendars) are
    /// drawn inside the preview's frame; its dialogs, questions and
    /// notices are refused above. The pane asks once, when it is made.
    fn contain_overlays(&self) -> bool {
        true
    }

    /// The clock, in UTC: timers run and `now()` answers.
    fn time(&self) -> Option<Time> {
        let since = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .ok()?;
        Some(Time {
            seconds: since.as_secs_f64(),
            offset_minutes: 0,
        })
    }
}

/// A view document in its preview frame: a header with the word Preview
/// and the document's title, the live view, and a line about what the view
/// was refused or got wrong.
pub struct Preview {
    title: SharedString,
    version: u32,
    host: Rc<PreviewHost>,
    pane: Entity<ViewPane>,
    _acted: Subscription,
}

impl Preview {
    /// A preview of `source`, which may be empty or partial.
    pub fn new(title: impl Into<SharedString>, source: &str, cx: &mut Context<Self>) -> Preview {
        let host = PreviewHost::new();
        let pane = {
            let host: Rc<dyn Host> = host.clone();
            cx.new(|_| ViewPane::with_host(source, host, MemoryStore::handle(), Limits::default()))
        };
        // A refused action changes the frame's line.
        let acted = cx.subscribe(&pane, |_, _, event: &ViewEvent, cx| {
            if let ViewEvent::Acted(effects) = event {
                if effects
                    .iter()
                    .any(|e| matches!(e, Effect::Host { ok: false, .. }))
                {
                    cx.notify();
                }
            }
        });
        Preview {
            title: title.into(),
            version: 1,
            host,
            pane,
            _acted: acted,
        }
    }

    pub fn title(&self) -> &SharedString {
        &self.title
    }

    /// The document's version: 1 when made, one more for each new document
    /// or edit. Streamed pieces are part of the version they arrive in.
    pub fn version(&self) -> u32 {
        self.version
    }

    pub fn pane(&self) -> &Entity<ViewPane> {
        &self.pane
    }

    pub fn host(&self) -> &Rc<PreviewHost> {
        &self.host
    }

    /// The document as it stands now.
    pub fn source<'a>(&self, cx: &'a App) -> &'a str {
        self.pane.read(cx).source()
    }

    /// Show another document, or a new version of this one, under `title`.
    pub fn set_source(
        &mut self,
        title: impl Into<SharedString>,
        source: &str,
        cx: &mut Context<Self>,
    ) {
        self.title = title.into();
        self.host.forget();
        self.pane.update(cx, |pane, cx| pane.set_source(source, cx));
        self.changed(cx);
    }

    /// The next piece of a document that is still being written.
    pub fn append(&mut self, chunk: &str, cx: &mut Context<Self>) {
        self.pane.update(cx, |pane, cx| pane.append(chunk, cx));
        cx.notify();
    }

    /// Find and replace edits, all or nothing. On an error nothing changes.
    pub fn apply_edits(&mut self, edits: &[Edit], cx: &mut Context<Self>) -> Result<(), EditError> {
        self.pane
            .update(cx, |pane, cx| pane.apply_edits(edits, cx))?;
        self.changed(cx);
        Ok(())
    }

    /// Everything wrong with the document, as the view tools report it.
    pub fn diagnostics(&self, cx: &App) -> Vec<Diagnostic> {
        self.pane.read(cx).diagnostics()
    }

    /// The line under the view: what it was refused, and its problems.
    pub fn status(&self, cx: &App) -> Option<String> {
        let errors = self
            .diagnostics(cx)
            .iter()
            .filter(|d| d.severity == Severity::Error)
            .count();
        let mut parts = Vec::new();
        if let Some(last) = self.host.last_refused() {
            parts.push(format!("Previews do not allow {last}."));
        }
        match errors {
            0 => {}
            1 => parts.push("1 problem in this view.".to_owned()),
            n => parts.push(format!("{n} problems in this view.")),
        }
        (!parts.is_empty()).then(|| parts.join(" "))
    }

    fn changed(&mut self, cx: &mut Context<Self>) {
        self.version += 1;
        cx.notify();
    }
}

impl Render for Preview {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let header = h_flex()
            .id("preview-header")
            .test_support()
            .gap_2()
            .px_4()
            .py_2()
            .border_b_1()
            .border_color(theme.border)
            .child(Label::new("Preview").text_color(theme.muted_foreground))
            .child(Label::new(self.title.clone()).font_semibold());
        let status = self.status(cx).map(|line| {
            div()
                .id("preview-status")
                .test_support()
                .px_4()
                .py_2()
                .border_t_1()
                .border_color(theme.border)
                .child(Label::new(line).text_color(theme.muted_foreground))
        });
        v_flex()
            .id("preview")
            .test_support()
            .size_full()
            .overflow_hidden()
            .border_1()
            .border_color(theme.border)
            .rounded(theme.radius)
            .bg(theme.background)
            .child(header)
            .child(
                div()
                    .id("preview-view")
                    .test_support()
                    .flex_1()
                    .min_h_0()
                    .overflow_hidden()
                    .child(self.pane.clone()),
            )
            .children(status)
    }
}
