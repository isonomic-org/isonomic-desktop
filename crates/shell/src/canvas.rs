// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! The Canvas tab: a board to draw and think on, with shapes, arrows,
//! the pen, the eraser and mind maps.
//!
//! The tab joins the rail the first time a board is shown and stays for
//! the rest of the window's life; a later board replaces the one on
//! screen. Boards are read off the foreground thread by the caller (see
//! [`ui::canvas::read_board`]); a board opened from a file saves back to
//! it.

use std::path::PathBuf;

use ui::board::Board;
use ui::canvas::{blank_board, Canvas};
use ui::{AppContext as _, Context, Entity, Focusable as _, SharedString, Window};

use crate::{Shell, Tab};

/// The Canvas tab's id in the rail.
pub const CANVAS_TAB: &str = "canvas";

/// A board to show in the Canvas tab, read off the foreground thread.
#[derive(Debug)]
pub struct Opened {
    pub board: Board,
    /// The file it saves to, if any.
    pub file: Option<PathBuf>,
    /// What reading it said: parts skipped or repaired.
    pub note: Option<String>,
}

impl Shell {
    /// Show `board` under `title` in the Canvas tab, adding the tab if
    /// needed, bring the tab on screen and give the board the keyboard. A
    /// board that could not be read shows as an empty one, with the reason
    /// under it.
    pub fn open_canvas(
        &mut self,
        title: impl Into<SharedString>,
        board: Result<Opened, String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<Canvas> {
        let canvas = self.show_canvas(title, board, cx);
        if let Some(index) = self.tabs.iter().position(|t| t.id == CANVAS_TAB) {
            self.select(index, window, cx);
        }
        let board = canvas.read(cx).board().clone();
        board.focus_handle(cx).focus(window, cx);
        canvas
    }

    /// Show `board` (or why there is none) under `title` in the Canvas tab
    /// without changing the tab on screen.
    pub fn show_canvas(
        &mut self,
        title: impl Into<SharedString>,
        board: Result<Opened, String>,
        cx: &mut Context<Self>,
    ) -> Entity<Canvas> {
        let title = title.into();
        let canvas = match self.canvas.clone() {
            Some(canvas) => canvas,
            None => self.add_canvas_tab(cx),
        };
        canvas.update(cx, |c, cx| match board {
            Ok(opened) => c.set_board(title, opened.board, opened.file, opened.note, cx),
            Err(why) => c.set_problem(title, why, cx),
        });
        canvas
    }

    fn add_canvas_tab(&mut self, cx: &mut Context<Self>) -> Entity<Canvas> {
        let canvas = cx.new(|cx| Canvas::new("", blank_board(), None, cx));
        self.canvas = Some(canvas.clone());
        self.tabs.push(Tab {
            id: CANVAS_TAB.into(),
            title: "Canvas".into(),
            icon: "palette".into(),
            focus: cx.focus_handle(),
            view: canvas.clone().into(),
            app: None,
        });
        cx.notify();
        canvas
    }

    /// The Canvas tab's content, once a board was shown.
    pub fn canvas(&self) -> Option<&Entity<Canvas>> {
        self.canvas.as_ref()
    }
}
