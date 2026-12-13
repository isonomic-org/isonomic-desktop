// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! The sample board: a heading, a few shapes joined by arrows, sticky
//! notes and a small mind map, made with the board's own commands.

use isonomic_board::{
    Board, BoardState, Command, End, MapCommand, NewConnector, NewShape, Parent, ShapeKind,
    StylePatch, Vec2,
};

/// A board to try the tools on.
pub fn sample_board() -> Board {
    let mut state = BoardState::new(crate::canvas::blank_board());
    let Some(page) = state.page() else {
        return state.board().clone();
    };
    state.run(&Command::AddShape(NewShape::text(
        page,
        Vec2::new(0.0, -140.0),
        "A canvas to think on",
    )));

    let step = |state: &mut BoardState, kind, x, color: &str, text: &str| {
        let shape = NewShape::new(kind, page, Vec2::new(x, 0.0))
            .sized(160.0, 90.0)
            .styled(StylePatch::color(color))
            .with_text(text);
        state
            .run(&Command::AddShape(shape))
            .created
            .first()
            .copied()
    };
    let idea = step(&mut state, ShapeKind::Rectangle, 0.0, "blue", "Idea");
    let sketch = step(&mut state, ShapeKind::Ellipse, 260.0, "green", "Sketch");
    let decide = step(&mut state, ShapeKind::Diamond, 520.0, "yellow", "Decide");
    for (from, to) in [(idea, sketch), (sketch, decide)] {
        if let (Some(from), Some(to)) = (from, to) {
            state.run(&Command::AddConnector(NewConnector::arrow(
                page,
                End::shape(from),
                End::shape(to),
            )));
        }
    }

    for (n, text) in ["Draw with the pen", "Erase with the eraser"]
        .into_iter()
        .enumerate()
    {
        let note = NewShape::new(
            ShapeKind::StickyNote,
            page,
            Vec2::new(n as f64 * 220.0, 180.0),
        )
        .with_text(text);
        state.run(&Command::AddShape(note));
    }

    let made = state.run(&Command::Map(MapCommand::New {
        parent: Parent::Page(page),
        at: Vec2::new(200.0, 520.0),
        text: "Plan".into(),
    }));
    // The map, then its root.
    if let Some(&root) = made.created.get(1) {
        for text in ["Goals", "People", "Dates"] {
            state.run(&Command::Map(MapCommand::AddChild {
                topic: root,
                text: text.into(),
                side: None,
            }));
        }
    }
    state.board().clone()
}
