// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! A flow: a node graph drawn, edited and run with Flow's editor, in a
//! frame with a title.
//!
//! A [`FlowTab`] shows one graph of the standard node pack (values,
//! maths, text, lists, control and graph nodes). The person adds nodes
//! from the palette (Shift-A or a double click), wires ports, undoes and
//! redoes each step, and runs the graph with Ctrl-Enter (Cmd-Enter on
//! macOS); each node shows its result. Nothing is saved: the graph lives
//! as long as the window.
//!
//! Graphs are read off the foreground thread with [`read_flow`], and made
//! with [`blank_flow`] or [`sample_flow`].

use std::sync::OnceLock;

use isonomic_app::ui::{
    component::{h_flex, label::Label, v_flex, ActiveTheme as _, StyledExt as _},
    div, App, AppContext as _, Context, Entity, Global, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, SharedString, Styled as _, TestSupportExt as _, Window,
};
use isonomic_flow::{
    stdlib::StdPack, Document, Engine, FlowEditor, NodeKindId, Point, PortRef, Scope, Value,
};

/// The most bytes of a flow document [`read_flow`] takes.
pub const MAX_DOCUMENT_BYTES: usize = isonomic_flow::format::MAX_BYTES;

/// The one engine every flow runs on: the standard pack, the engine's own
/// pool of threads and its result cache. Made the first time it is asked
/// for.
pub fn engine() -> Engine {
    static ENGINE: OnceLock<Engine> = OnceLock::new();
    ENGINE
        .get_or_init(|| {
            Engine::builder()
                .pack(StdPack::new())
                .build()
                .expect("the standard pack registers")
        })
        .clone()
}

/// A graph with no nodes.
pub fn blank_flow() -> Document {
    engine().new_document()
}

/// A small graph of the standard pack: (2 + 3) × 4, ready to run.
pub fn sample_flow() -> Document {
    let mut document = engine().new_document();
    document
        .transact(Scope::Root, |draft| {
            let number = NodeKindId::new("std/value.float");
            let a = draft.add_node(&number, Point::new(0.0, 0.0))?;
            let b = draft.add_node(&number, Point::new(0.0, 140.0))?;
            let c = draft.add_node(&number, Point::new(240.0, 220.0))?;
            let add = draft.add_node(&NodeKindId::new("std/math.add"), Point::new(240.0, 40.0))?;
            let multiply = draft.add_node(
                &NodeKindId::new("std/math.multiply"),
                Point::new(480.0, 120.0),
            )?;
            draft.set_setting(a, "value", Some(Value::Float(2.0)))?;
            draft.set_setting(b, "value", Some(Value::Float(3.0)))?;
            draft.set_setting(c, "value", Some(Value::Float(4.0)))?;
            draft.connect(PortRef::new(a, "value"), PortRef::new(add, "a"))?;
            draft.connect(PortRef::new(b, "value"), PortRef::new(add, "b"))?;
            draft.connect(PortRef::new(add, "sum"), PortRef::new(multiply, "a"))?;
            draft.connect(PortRef::new(c, "value"), PortRef::new(multiply, "b"))?;
            Ok(())
        })
        .expect("the sample graph is sound");
    document
}

/// Read a flow document. Parts of the file that could not be read, and
/// problems in the graph (such as a node of a pack this window does not
/// have), are said in the note; the rest is shown.
pub fn read_flow(bytes: &[u8]) -> Result<(Document, Option<String>), String> {
    let loaded = engine().load(bytes).map_err(|e| e.to_string())?;
    let mut said = Vec::new();
    match loaded.notes.len() {
        0 => {}
        1 => said.push("One part of the file could not be read.".to_owned()),
        n => said.push(format!("{n} parts of the file could not be read.")),
    }
    match loaded.diagnostics.len() {
        0 => {}
        1 => said.push("The graph has one problem; runs skip what it touches.".to_owned()),
        n => said.push(format!(
            "The graph has {n} problems; runs skip what they touch."
        )),
    }
    let note = (!said.is_empty()).then(|| said.join(" "));
    Ok((loaded.document, note))
}

/// Flow's keys are bound once per app.
struct KeysBound;
impl Global for KeysBound {}

fn bind_keys(cx: &mut App) {
    if cx.has_global::<KeysBound>() {
        return;
    }
    isonomic_flow::ui::init(cx);
    cx.set_global(KeysBound);
}

/// A flow under a title, with a line for what reading it said.
pub struct FlowTab {
    title: SharedString,
    editor: Entity<FlowEditor>,
    notice: Option<SharedString>,
}

impl FlowTab {
    /// A tab showing `document` under `title`.
    pub fn new(title: impl Into<SharedString>, document: Document, cx: &mut Context<Self>) -> Self {
        bind_keys(cx);
        let editor = cx.new(|cx| FlowEditor::new(engine(), document, cx));
        Self {
            title: title.into(),
            editor,
            notice: None,
        }
    }

    /// Show `document` under `title` in place of the graph on screen, with
    /// `note` under it.
    pub fn set_flow(
        &mut self,
        title: impl Into<SharedString>,
        document: Document,
        note: Option<String>,
        cx: &mut Context<Self>,
    ) {
        self.title = title.into();
        self.editor = cx.new(|cx| FlowEditor::new(engine(), document, cx));
        self.notice = note.map(Into::into);
        cx.notify();
    }

    /// Show an empty graph under `title`, with why there is no other.
    pub fn set_problem(
        &mut self,
        title: impl Into<SharedString>,
        why: impl Into<SharedString>,
        cx: &mut Context<Self>,
    ) {
        self.set_flow(title, blank_flow(), None, cx);
        self.notice = Some(why.into());
    }

    pub fn title(&self) -> &SharedString {
        &self.title
    }

    /// The editor on screen.
    pub fn editor(&self) -> &Entity<FlowEditor> {
        &self.editor
    }

    /// What reading the graph said, if anything.
    pub fn notice(&self) -> Option<&SharedString> {
        self.notice.as_ref()
    }
}

impl Render for FlowTab {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let header = h_flex()
            .id("flow-header")
            .test_support()
            .gap_2()
            .px_4()
            .py_2()
            .border_b_1()
            .border_color(theme.border)
            .child(Label::new(self.title.clone()).font_semibold())
            .child(Label::new("Not saved").text_color(theme.muted_foreground));
        let notice = self.notice.clone().map(|line| {
            div()
                .id("flow-notice")
                .test_support()
                .px_4()
                .py_2()
                .border_t_1()
                .border_color(theme.border)
                .child(Label::new(line).text_color(theme.muted_foreground))
        });
        v_flex()
            .id("flow")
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
                    .id("flow-editor")
                    .test_support()
                    .flex_1()
                    .min_h_0()
                    .overflow_hidden()
                    .child(self.editor.clone()),
            )
            .children(notice)
    }
}
