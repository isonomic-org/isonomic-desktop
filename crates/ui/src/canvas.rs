// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! A canvas: a board of shapes, connectors, freehand drawings and mind
//! maps, edited with a bar of tools, in a frame with a title.
//!
//! A canvas shows one [`Board`]. The person draws with the tools along the
//! top (select, hand, shapes, sticky notes, arrows and lines, pen, eraser
//! and mind map), edits text by double clicking, and undoes and redoes
//! each step. A canvas opened from a file saves back to it: the board is
//! written as a document off the foreground thread, to a file next to the
//! old one that then takes its place.
//!
//! Boards are read off the foreground thread with [`read_board`], and
//! made with [`blank_board`] or [`sample_board`].

use std::path::{Path, PathBuf};

use isonomic_app::ui::{
    component::{
        button::{Button, ButtonVariants as _},
        h_flex,
        label::Label,
        v_flex, ActiveTheme as _, Disableable as _, Selectable as _, Sizable as _, StyledExt as _,
    },
    div, App, AppContext as _, Context, Entity, Focusable as _, Global, InteractiveElement as _,
    IntoElement, ParentElement as _, Render, SharedString, Styled as _, Subscription,
    TestSupportExt as _, Window,
};
use isonomic_board::{
    model::{FracIndex, IdGen, Op, Page, Transaction},
    Board, BoardEvent, BoardView, ShapeKind, Tool, DEFAULT_ACTOR,
};

pub use crate::canvas_sample::sample_board;

/// The most bytes of a board document [`read_board`] takes.
pub const MAX_DOCUMENT_BYTES: usize = isonomic_board::MAX_DOCUMENT_BYTES;

/// The tools in the bar, with their element ids and labels.
pub const TOOLS: [(&str, &str, Tool); 11] = [
    ("canvas-tool-select", "Select", Tool::Select),
    ("canvas-tool-hand", "Hand", Tool::Hand),
    (
        "canvas-tool-rectangle",
        "Rectangle",
        Tool::Shape(ShapeKind::Rectangle),
    ),
    (
        "canvas-tool-ellipse",
        "Ellipse",
        Tool::Shape(ShapeKind::Ellipse),
    ),
    (
        "canvas-tool-diamond",
        "Diamond",
        Tool::Shape(ShapeKind::Diamond),
    ),
    (
        "canvas-tool-note",
        "Note",
        Tool::Shape(ShapeKind::StickyNote),
    ),
    (
        "canvas-tool-arrow",
        "Arrow",
        Tool::Connector(ShapeKind::Arrow),
    ),
    ("canvas-tool-line", "Line", Tool::Connector(ShapeKind::Line)),
    ("canvas-tool-pen", "Pen", Tool::Pen),
    ("canvas-tool-eraser", "Eraser", Tool::Eraser),
    ("canvas-tool-mind-map", "Mind map", Tool::MindMap),
];

/// A board with one empty page.
pub fn blank_board() -> Board {
    let mut ids = IdGen::new(DEFAULT_ACTOR);
    let mut board = Board::new();
    if let Some(page) = ids.mint() {
        let tx = Transaction::new().with(Op::CreatePage(Page::new(
            page,
            "Page 1",
            FracIndex::first(),
        )));
        board.apply(&tx);
    }
    board
}

/// A board read from a document, and a line about what could not be read
/// or was repaired, if anything. A document with no page gets an empty
/// one. Says what is wrong with text that is not a board document.
pub fn read_board(text: &str) -> Result<(Board, Option<String>), String> {
    let loaded = isonomic_board::load(text).map_err(|e| e.to_string())?;
    let (skipped, repaired) = (loaded.skipped, loaded.repaired);
    let mut board = loaded.board;
    if board.pages().is_empty() {
        let mut ids = isonomic_board::fresh_ids(&board, DEFAULT_ACTOR);
        if let Some(page) = ids.mint() {
            let tx = Transaction::new().with(Op::CreatePage(Page::new(
                page,
                "Page 1",
                FracIndex::first(),
            )));
            board.apply(&tx);
        }
    }
    let note = match (skipped, repaired) {
        (0, 0) => None,
        (skipped, 0) => Some(format!("{skipped} part(s) of the file could not be read.")),
        (0, repaired) => Some(format!("{repaired} part(s) of the file were repaired.")),
        (skipped, repaired) => Some(format!(
            "{skipped} part(s) of the file could not be read and {repaired} were repaired."
        )),
    };
    Ok((board, note))
}

/// Where a canvas stands with its file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SaveState {
    /// The canvas has no file: what is drawn stays in the window.
    NoFile,
    /// The file holds what is drawn.
    Saved,
    /// Something was drawn since the file was last written.
    Unsaved,
    /// The board is being written.
    Saving,
}

impl SaveState {
    fn label(&self) -> &'static str {
        match self {
            SaveState::NoFile => "Not saved to a file",
            SaveState::Saved => "Saved",
            SaveState::Unsaved => "Unsaved changes",
            SaveState::Saving => "Saving…",
        }
    }
}

/// The board's keys are bound once per app.
struct KeysBound;

impl Global for KeysBound {}

fn bind_keys(cx: &mut App) {
    if !cx.has_global::<KeysBound>() {
        isonomic_board::init(cx);
        cx.set_global(KeysBound);
    }
}

/// A board under a title, with its tools, its save state and a line for
/// what went wrong.
pub struct Canvas {
    title: SharedString,
    board: Entity<BoardView>,
    file: Option<PathBuf>,
    state: SaveState,
    /// Counts the board's changes, so a save knows whether it caught them
    /// all.
    revision: u64,
    /// Whether the board's first view was kept. Until a board has a camera
    /// it shows its content whole, so the view would follow the first
    /// shapes drawn while they are drawn.
    camera_kept: bool,
    notice: Option<SharedString>,
    _events: Subscription,
}

impl Canvas {
    /// `board` under `title`, saved to `file` if there is one.
    pub fn new(
        title: impl Into<SharedString>,
        board: Board,
        file: Option<PathBuf>,
        cx: &mut Context<Self>,
    ) -> Canvas {
        bind_keys(cx);
        let view = cx.new(|cx| BoardView::new(board, cx));
        let events = cx.subscribe(&view, |this, _, event: &BoardEvent, cx| match event {
            BoardEvent::Changed(_) => {
                this.revision += 1;
                if this.file.is_some() {
                    if this.state != SaveState::Saving {
                        this.state = SaveState::Unsaved;
                    }
                    cx.notify();
                }
            }
            BoardEvent::ToolChanged(_) | BoardEvent::SelectionChanged(_) => cx.notify(),
            _ => {}
        });
        let state = if file.is_some() {
            SaveState::Saved
        } else {
            SaveState::NoFile
        };
        Canvas {
            title: title.into(),
            board: view,
            file,
            state,
            revision: 0,
            camera_kept: false,
            notice: None,
            _events: events,
        }
    }

    /// Show another board under `title`, saved to `file` if there is one,
    /// with `note` on the line under it. The tool in use stays.
    pub fn set_board(
        &mut self,
        title: impl Into<SharedString>,
        board: Board,
        file: Option<PathBuf>,
        note: Option<String>,
        cx: &mut Context<Self>,
    ) {
        self.board.update(cx, |view, cx| view.open(board, cx));
        self.title = title.into();
        self.state = if file.is_some() {
            SaveState::Saved
        } else {
            SaveState::NoFile
        };
        self.file = file;
        self.revision += 1;
        self.camera_kept = false;
        self.notice = note.map(Into::into);
        cx.notify();
    }

    /// Show an empty board under `title`, not saved anywhere, and say why
    /// on the line under it.
    pub fn set_problem(
        &mut self,
        title: impl Into<SharedString>,
        why: impl Into<SharedString>,
        cx: &mut Context<Self>,
    ) {
        self.set_board(title, blank_board(), None, None, cx);
        self.notice = Some(why.into());
    }

    pub fn title(&self) -> &SharedString {
        &self.title
    }

    /// The element that draws and edits the board.
    pub fn board(&self) -> &Entity<BoardView> {
        &self.board
    }

    /// The file the canvas saves to.
    pub fn file(&self) -> Option<&Path> {
        self.file.as_deref()
    }

    pub fn save_state(&self) -> &SaveState {
        &self.state
    }

    /// What went wrong last, or what opening the board said.
    pub fn notice(&self) -> Option<&SharedString> {
        self.notice.as_ref()
    }

    /// Pick the tool the pointer draws with.
    pub fn set_tool(&mut self, tool: Tool, cx: &mut Context<Self>) {
        self.board.update(cx, |view, cx| view.set_tool(tool, cx));
        cx.notify();
    }

    /// Write the board to its file. The document is made and written off
    /// the foreground thread; changes made meanwhile stay unsaved.
    pub fn save(&mut self, cx: &mut Context<Self>) {
        let Some(file) = self.file.clone() else {
            self.notice = Some("This canvas has no file to save to.".into());
            cx.notify();
            return;
        };
        if self.state == SaveState::Saving {
            return;
        }
        let board = self.board.read(cx).state().board().clone();
        let revision = self.revision;
        self.state = SaveState::Saving;
        cx.notify();
        let write = cx.background_spawn(async move { write_board(&board, &file) });
        cx.spawn(async move |this, cx| {
            let result = write.await;
            let _ = this.update(cx, |this, cx| {
                match result {
                    Ok(()) if this.revision == revision => {
                        this.state = SaveState::Saved;
                        this.notice = None;
                    }
                    Ok(()) => this.state = SaveState::Unsaved,
                    Err(why) => {
                        this.state = SaveState::Unsaved;
                        this.notice = Some(why.into());
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn render_tools(&self, cx: &App) -> impl IntoElement {
        let active = self.board.read(cx).state().tool().clone();
        let mut bar = h_flex()
            .id("canvas-tools")
            .test_support()
            .gap_1()
            .px_2()
            .py_1()
            .flex_wrap()
            .border_b_1()
            .border_color(cx.theme().border);
        for (id, label, tool) in TOOLS {
            let pressed = tool == active;
            let board = self.board.clone();
            bar = bar.child(
                Button::new(id)
                    .ghost()
                    .small()
                    .label(label)
                    .selected(pressed)
                    .on_click(move |_, window, cx| {
                        board.update(cx, |view, cx| view.set_tool(tool.clone(), cx));
                        board.focus_handle(cx).focus(window, cx);
                    }),
            );
        }
        bar
    }
}

impl Canvas {
    /// Once the board was laid out, keep the view it first shows.
    fn keep_camera(&mut self, cx: &mut Context<Self>) {
        if self.camera_kept {
            return;
        }
        let Some(camera) = self.board.read(cx).camera() else {
            return;
        };
        self.camera_kept = true;
        let board = self.board.clone();
        cx.defer(move |cx| board.update(cx, |view, cx| view.set_camera(camera, cx)));
    }
}

impl Render for Canvas {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.keep_camera(cx);
        let theme = cx.theme();
        let (can_undo, can_redo) = {
            let store = self.board.read(cx).state().store();
            (store.can_undo(), store.can_redo())
        };
        let board = self.board.clone();
        let undo = Button::new("canvas-undo")
            .ghost()
            .small()
            .label("Undo")
            .disabled(!can_undo)
            .on_click(move |_, window, cx| {
                board.update(cx, |view, cx| view.undo(cx));
                board.focus_handle(cx).focus(window, cx);
            });
        let board = self.board.clone();
        let redo = Button::new("canvas-redo")
            .ghost()
            .small()
            .label("Redo")
            .disabled(!can_redo)
            .on_click(move |_, window, cx| {
                board.update(cx, |view, cx| view.redo(cx));
                board.focus_handle(cx).focus(window, cx);
            });
        let save = Button::new("canvas-save")
            .small()
            .label("Save")
            .disabled(self.file.is_none() || self.state != SaveState::Unsaved)
            .on_click(cx.listener(|this, _, _, cx| this.save(cx)));
        let header = h_flex()
            .id("canvas-header")
            .test_support()
            .gap_2()
            .px_4()
            .py_2()
            .border_b_1()
            .border_color(theme.border)
            .child(Label::new(self.title.clone()).font_semibold())
            .child(
                div()
                    .id("canvas-save-state")
                    .test_support()
                    .child(Label::new(self.state.label()).text_color(theme.muted_foreground)),
            )
            .child(div().flex_1())
            .child(undo)
            .child(redo)
            .child(save);
        let notice = self.notice.clone().map(|line| {
            div()
                .id("canvas-notice")
                .test_support()
                .px_4()
                .py_2()
                .border_t_1()
                .border_color(theme.border)
                .child(Label::new(line).text_color(theme.muted_foreground))
        });
        v_flex()
            .id("canvas")
            .test_support()
            .size_full()
            .overflow_hidden()
            .border_1()
            .border_color(theme.border)
            .rounded(theme.radius)
            .bg(theme.background)
            .child(header)
            .child(self.render_tools(cx))
            .child(
                div()
                    .id("canvas-board")
                    .test_support()
                    .flex_1()
                    .min_h_0()
                    .overflow_hidden()
                    .child(self.board.clone()),
            )
            .children(notice)
    }
}

/// Write `board` to `file`: into a new file next to it, which then takes
/// the old one's place, so a failed write leaves the old file whole.
fn write_board(board: &Board, file: &Path) -> Result<(), String> {
    let text = isonomic_board::try_save(board)
        .map_err(|e| format!("Could not save {}: {e}", file.display()))?;
    let name = file
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "canvas".to_owned());
    let temp = file.with_file_name(format!(".{name}.saving"));
    std::fs::write(&temp, text)
        .and_then(|()| std::fs::rename(&temp, file))
        .map_err(|e| {
            let _ = std::fs::remove_file(&temp);
            format!("Could not save {}: {e}", file.display())
        })
}
