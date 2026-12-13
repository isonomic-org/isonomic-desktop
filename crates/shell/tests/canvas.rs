// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! The Canvas tab in a headless window: a board joins the rail and draws;
//! the tools draw shapes, strokes and mind maps and erase them; undo and
//! redo take steps back and forward; a board from a file saves back to it;
//! a later board replaces the first, and a problem is said.

extern crate ui as gpui;

use std::path::Path;
use std::sync::Arc;

use futures::future::BoxFuture;
use isonomic_client::Live;
use shell::canvas::{Opened, CANVAS_TAB};
use shell::logs::LogSource;
use shell::Shell;
use tokio::sync::watch;
use ui::board::{prop, Board, ShapeKind, Tool};
use ui::canvas::{blank_board, read_board, sample_board, Canvas, SaveState};
use ui::test::TestWindowExt as _;
use ui::{
    point, px, size, AnyWindowHandle, AppContext as _, Bounds, Entity, Pixels, Point,
    TestAppContext, WindowBounds, WindowOptions,
};

struct NoLogs;

impl LogSource for NoLogs {
    fn last_lines(&self, _: &str) -> BoxFuture<'static, Result<Vec<String>, String>> {
        Box::pin(async { Ok(Vec::new()) })
    }

    fn retry(&self, _: &str) -> BoxFuture<'static, Result<(), String>> {
        Box::pin(async { Ok(()) })
    }
}

fn open(cx: &mut TestAppContext) -> (AnyWindowHandle, Entity<Shell>) {
    let (_, live) = watch::channel(Live::default());
    cx.update(|cx| {
        ui::init(cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds {
                origin: Point::default(),
                size: size(px(1100.), px(800.)),
            })),
            ..Default::default()
        };
        ui::open_window(options, cx, |_, cx| {
            cx.new(|cx| Shell::new(live, Arc::new(NoLogs), cx))
        })
        .expect("open test window")
    })
}

fn frames(cx: &mut TestAppContext, window: AnyWindowHandle) {
    for _ in 0..3 {
        cx.update_window(window, |_, window, cx| window.render_frame(cx))
            .unwrap();
        cx.run_until_parked();
    }
}

fn shown(cx: &mut TestAppContext, window: AnyWindowHandle, id: &'static str) -> bool {
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        window.try_find(id).map(|e| e.visible()).unwrap_or(false)
    })
    .unwrap()
}

fn canvas(
    cx: &mut TestAppContext,
    window: AnyWindowHandle,
    shell: &Entity<Shell>,
    title: &str,
    board: Result<Opened, String>,
) -> Entity<Canvas> {
    let title = title.to_owned();
    let canvas = cx
        .update_window(window, |_, window, cx| {
            shell.update(cx, |shell, cx| shell.open_canvas(title, board, window, cx))
        })
        .unwrap();
    frames(cx, window);
    canvas
}

fn unsaved(board: Board) -> Result<Opened, String> {
    Ok(Opened {
        board,
        file: None,
        note: None,
    })
}

/// The live shapes of the board on screen, by kind.
fn live(cx: &mut TestAppContext, canvas: &Entity<Canvas>, kind: ShapeKind) -> usize {
    cx.update(|cx| {
        let board = canvas.read(cx).board().read(cx).state().board().clone();
        board
            .shapes()
            .filter(|s| !s.deleted && s.kind == kind)
            .count()
    })
}

fn mind_maps(cx: &mut TestAppContext, canvas: &Entity<Canvas>) -> usize {
    cx.update(|cx| {
        let view = canvas.read(cx).board().read(cx);
        let board = view.state().board();
        board
            .shapes()
            .filter(|s| !s.deleted && s.props.get(prop::MIND_MAP).is_some())
            .count()
    })
}

fn tool(cx: &mut TestAppContext, canvas: &Entity<Canvas>) -> Tool {
    cx.update(|cx| canvas.read(cx).board().read(cx).state().tool().clone())
}

/// A point on the board, as a share of its width and height.
fn on_board(cx: &mut TestAppContext, window: AnyWindowHandle, x: f32, y: f32) -> Point<Pixels> {
    let bounds = cx
        .update_window(window, |_, window, cx| {
            window.render_frame(cx);
            window.find("canvas-board").bounds()
        })
        .unwrap();
    point(
        bounds.origin.x + bounds.size.width * x,
        bounds.origin.y + bounds.size.height * y,
    )
}

fn click(cx: &mut TestAppContext, window: AnyWindowHandle, id: &'static str) {
    cx.update_window(window, |_, window, cx| window.click(id, cx))
        .unwrap();
    frames(cx, window);
}

fn drag(cx: &mut TestAppContext, window: AnyWindowHandle, from: (f32, f32), to: (f32, f32)) {
    let from = on_board(cx, window, from.0, from.1);
    let to = on_board(cx, window, to.0, to.1);
    cx.update_window(window, |_, window, cx| window.drag(from, to, cx))
        .unwrap();
    frames(cx, window);
}

#[ui::test]
fn a_board_opens_the_canvas_tab_and_draws(cx: &mut TestAppContext) {
    let (window, shell) = open(cx);
    assert!(!shown(cx, window, "rail-canvas"));

    let canvas = canvas(cx, window, &shell, "Sample", unsaved(sample_board()));
    assert_eq!(
        shell.read_with(cx, |shell, _| shell.selected_tab().to_string()),
        CANVAS_TAB
    );
    for id in [
        "rail-canvas",
        "canvas",
        "canvas-header",
        "canvas-tools",
        "canvas-board",
        "canvas-tool-select",
        "canvas-tool-pen",
        "canvas-tool-eraser",
        "canvas-tool-mind-map",
    ] {
        assert!(shown(cx, window, id), "{id} is not on screen");
    }
    assert!(!shown(cx, window, "canvas-notice"));
    assert_eq!(
        cx.update(|cx| canvas.read(cx).title().to_string()),
        "Sample"
    );
    assert_eq!(
        cx.update(|cx| canvas.read(cx).save_state().clone()),
        SaveState::NoFile
    );
    assert_eq!(live(cx, &canvas, ShapeKind::StickyNote), 2);
    assert_eq!(live(cx, &canvas, ShapeKind::Arrow), 2);
    assert_eq!(mind_maps(cx, &canvas), 1);
    let painted = cx.update(|cx| canvas.read(cx).board().read(cx).state().paint_stats());
    assert!(painted.shapes > 0, "{painted:?}");

    // Home is one click away, and the Canvas tab stays in the rail.
    click(cx, window, "rail-home");
    assert!(shown(cx, window, "rail-canvas"));
    assert!(!shown(cx, window, "canvas"));
}

#[ui::test]
fn the_shape_tools_draw_and_undo_takes_them_back(cx: &mut TestAppContext) {
    let (window, shell) = open(cx);
    let canvas = canvas(cx, window, &shell, "Untitled", unsaved(blank_board()));
    assert_eq!(tool(cx, &canvas), Tool::Select);

    for (id, kind) in [
        ("canvas-tool-rectangle", ShapeKind::Rectangle),
        ("canvas-tool-ellipse", ShapeKind::Ellipse),
        ("canvas-tool-diamond", ShapeKind::Diamond),
        ("canvas-tool-note", ShapeKind::StickyNote),
    ] {
        click(cx, window, id);
        assert_eq!(tool(cx, &canvas), Tool::Shape(kind.clone()), "{id}");
        drag(cx, window, (0.2, 0.2), (0.4, 0.4));
        assert_eq!(live(cx, &canvas, kind), 1, "{id} drew one shape");
    }
    click(cx, window, "canvas-tool-arrow");
    drag(cx, window, (0.6, 0.2), (0.8, 0.5));
    assert_eq!(live(cx, &canvas, ShapeKind::Arrow), 1);

    // Undo takes the arrow back, and redo brings it again.
    click(cx, window, "canvas-undo");
    assert_eq!(live(cx, &canvas, ShapeKind::Arrow), 0);
    click(cx, window, "canvas-redo");
    assert_eq!(live(cx, &canvas, ShapeKind::Arrow), 1);
}

#[ui::test]
fn the_pen_draws_and_the_eraser_removes(cx: &mut TestAppContext) {
    let (window, shell) = open(cx);
    let canvas = canvas(cx, window, &shell, "Untitled", unsaved(blank_board()));

    click(cx, window, "canvas-tool-pen");
    assert_eq!(tool(cx, &canvas), Tool::Pen);
    let camera =
        |cx: &mut TestAppContext| cx.update(|cx| canvas.read(cx).board().read(cx).camera());
    let before = camera(cx);
    assert!(before.is_some());
    drag(cx, window, (0.2, 0.5), (0.8, 0.5));
    assert_eq!(live(cx, &canvas, ShapeKind::Freehand), 1);
    // The view stays where it was while the first stroke is drawn.
    assert_eq!(camera(cx), before);
    // The pen stays the tool.
    assert_eq!(tool(cx, &canvas), Tool::Pen);
    drag(cx, window, (0.2, 0.7), (0.8, 0.7));
    assert_eq!(live(cx, &canvas, ShapeKind::Freehand), 2);

    let second = strokes(cx, &canvas)[1].clone();

    // A drag across the first stroke cuts away the part it touches,
    // leaving two pieces, and leaves the other stroke as it was.
    click(cx, window, "canvas-tool-eraser");
    assert_eq!(tool(cx, &canvas), Tool::Eraser);
    drag(cx, window, (0.5, 0.4), (0.5, 0.6));
    let after = strokes(cx, &canvas);
    assert_eq!(after.len(), 3);
    assert!(after.contains(&second), "the other stroke was changed");

    // The cut is one step: undo brings the whole stroke back.
    click(cx, window, "canvas-undo");
    assert_eq!(live(cx, &canvas, ShapeKind::Freehand), 2);
    assert!(strokes(cx, &canvas).contains(&second));

    // A drag along a whole stroke erases all of it.
    drag(cx, window, (0.1, 0.7), (0.9, 0.7));
    assert_eq!(live(cx, &canvas, ShapeKind::Freehand), 1);
}

/// The live freehand strokes, in ID order, as their records' text.
fn strokes(cx: &mut TestAppContext, canvas: &Entity<Canvas>) -> Vec<String> {
    cx.update(|cx| {
        let view = canvas.read(cx).board().read(cx);
        let mut live: Vec<_> = view
            .state()
            .board()
            .shapes()
            .filter(|s| !s.deleted && s.kind == ShapeKind::Freehand)
            .collect();
        live.sort_by_key(|s| s.id);
        live.iter().map(|s| format!("{s:?}")).collect()
    })
}

#[ui::test]
fn the_mind_map_tool_places_a_map(cx: &mut TestAppContext) {
    let (window, shell) = open(cx);
    let canvas = canvas(cx, window, &shell, "Untitled", unsaved(blank_board()));

    click(cx, window, "canvas-tool-mind-map");
    assert_eq!(tool(cx, &canvas), Tool::MindMap);
    let at = on_board(cx, window, 0.5, 0.5);
    cx.update_window(window, |_, window, cx| window.drag(at, at, cx))
        .unwrap();
    frames(cx, window);
    assert_eq!(mind_maps(cx, &canvas), 1);
    // Placing a map goes back to select, with its root selected.
    assert_eq!(tool(cx, &canvas), Tool::Select);
    let selected = cx.update(|cx| canvas.read(cx).board().read(cx).state().selection().len());
    assert_eq!(selected, 1);
}

fn saved_board(path: &Path) -> Board {
    read_board(&std::fs::read_to_string(path).unwrap())
        .unwrap()
        .0
}

#[ui::test]
fn a_board_from_a_file_saves_back_to_it(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("plans.board");
    std::fs::write(&path, ui::board::save(&sample_board())).unwrap();
    let (board, note) = read_board(&std::fs::read_to_string(&path).unwrap()).unwrap();
    assert!(note.is_none());

    let (window, shell) = open(cx);
    let opened = Opened {
        board,
        file: Some(path.clone()),
        note: None,
    };
    let canvas = canvas(cx, window, &shell, "plans", Ok(opened));
    let state = |cx: &mut TestAppContext| cx.update(|cx| canvas.read(cx).save_state().clone());
    assert_eq!(state(cx), SaveState::Saved);

    click(cx, window, "canvas-tool-rectangle");
    drag(cx, window, (0.7, 0.7), (0.9, 0.9));
    let rectangles = live(cx, &canvas, ShapeKind::Rectangle);
    let before = sample_board()
        .shapes()
        .filter(|s| s.kind == ShapeKind::Rectangle)
        .count();
    assert_eq!(rectangles, before + 1);
    assert_eq!(state(cx), SaveState::Unsaved);
    assert_eq!(
        saved_board(&path)
            .shapes()
            .filter(|s| s.kind == ShapeKind::Rectangle)
            .count(),
        before,
        "nothing is written before a save"
    );

    click(cx, window, "canvas-save");
    assert_eq!(state(cx), SaveState::Saved);
    let saved = saved_board(&path);
    let on_file = saved
        .shapes()
        .filter(|s| !s.deleted && s.kind == ShapeKind::Rectangle)
        .count();
    assert_eq!(on_file, rectangles);
    // No file is left beside it.
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
}

#[ui::test]
fn a_canvas_with_no_file_says_it_cannot_save(cx: &mut TestAppContext) {
    let (window, shell) = open(cx);
    let canvas = canvas(cx, window, &shell, "Untitled", unsaved(blank_board()));
    click(cx, window, "canvas-tool-pen");
    drag(cx, window, (0.2, 0.5), (0.8, 0.5));
    assert_eq!(
        cx.update(|cx| canvas.read(cx).save_state().clone()),
        SaveState::NoFile
    );
    canvas.update(cx, |c, cx| c.save(cx));
    frames(cx, window);
    assert!(shown(cx, window, "canvas-notice"));
}

#[ui::test]
fn a_later_board_replaces_the_first_and_a_problem_is_said(cx: &mut TestAppContext) {
    let (window, shell) = open(cx);
    let first = canvas(cx, window, &shell, "Sample", unsaved(sample_board()));
    click(cx, window, "canvas-tool-pen");
    let again = canvas(cx, window, &shell, "Untitled", unsaved(blank_board()));
    assert_eq!(again, first);
    assert_eq!(
        shell.read_with(cx, |shell, _| shell.canvas().cloned()),
        Some(first.clone())
    );
    assert_eq!(live(cx, &again, ShapeKind::StickyNote), 0);
    // The tool in use stays.
    assert_eq!(tool(cx, &again), Tool::Pen);
    let rail = cx
        .update_window(window, |_, window, _| window.find_all("rail-canvas").len())
        .unwrap();
    assert_eq!(rail, 1, "one Canvas tab");

    let why = "Could not open broken.board: not a board".to_owned();
    let broken = canvas(cx, window, &shell, "Broken", Err(why.clone()));
    assert!(shown(cx, window, "canvas-notice"));
    assert_eq!(
        cx.update(|cx| broken.read(cx).notice().map(|n| n.to_string())),
        Some(why)
    );
    assert_eq!(
        cx.update(|cx| broken.read(cx).save_state().clone()),
        SaveState::NoFile
    );

    // A board after a problem starts with nothing said.
    canvas(cx, window, &shell, "Sample", unsaved(sample_board()));
    assert!(!shown(cx, window, "canvas-notice"));
}

#[test]
fn a_document_that_is_not_a_board_is_refused() {
    assert!(read_board("{}").is_err());
    assert!(read_board("not json").is_err());
    let (board, note) = read_board(&ui::board::save(&Board::new())).unwrap();
    assert_eq!(board.pages().len(), 1, "a board with no page gets one");
    assert!(note.is_none());
}
