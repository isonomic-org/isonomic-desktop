// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! A problem the person reports themselves, from About in Settings: they
//! say what went wrong, it is written like any other report, and the same
//! notice then shows it and asks what to do with it, whatever the
//! "Problem reports" setting says. Nothing is sent before that answer.

use std::rc::Rc;
use std::sync::Arc;

use reports::store::Pending;
use reports::{Component, Kind, Report};
use serde_json::{json, Value};
use ui::component::alert::Alert;
use ui::component::button::{Button, ButtonVariants as _};
use ui::component::dialog::DialogFooter;
use ui::component::form::{field, Form};
use ui::component::input::{Textarea, TextareaState};
use ui::component::WindowExt as _;
use ui::{
    div, App, AppContext as _, Context, Entity, Focusable as _, InteractiveElement as _,
    ParentElement as _, TestSupportExt as _, Window,
};

use super::{notice, ProblemReports};
use crate::dialog_keys::{DialogKeys, Enter};

/// The report's field with the person's words, one line each.
const WORDS: &str = "description";
/// The report's message: what went wrong is in [`WORDS`].
const MESSAGE: &str = "A problem the person described";

const EMPTY: &str = "Say what went wrong first.";
const NOT_SAVED: &str = "The report could not be saved. Try again.";

/// Whether the person wrote `document` themselves.
pub(crate) fn is_by_hand(document: &Value) -> bool {
    document.get(WORDS).is_some()
}

/// `words` as the report's lines. The scrubber removes what stands between
/// two straight quotes, so an apostrophe inside a word is written as the
/// curly one: "didn't … can't" would lose everything between them.
fn lines(words: &str) -> Vec<String> {
    let chars: Vec<char> = words.chars().collect();
    let letter = |at: Option<usize>| {
        at.and_then(|at| chars.get(at))
            .is_some_and(|c| c.is_alphabetic())
    };
    let words: String = chars
        .iter()
        .enumerate()
        .map(|(at, c)| match c {
            '\'' if letter(at.checked_sub(1)) && letter(Some(at + 1)) => '\u{2019}',
            c => *c,
        })
        .collect();
    let lines = words.lines().map(str::trim_end);
    lines.map(str::to_string).collect()
}

struct Words {
    text: Entity<TextareaState>,
    refused: Option<&'static str>,
}

impl ProblemReports {
    /// Reports can be written here: Settings offers to start one.
    pub(crate) fn can_write(&self) -> bool {
        self.writer.is_some()
    }

    /// Write a report with the person's `words`, then ask about it. `form`
    /// closes once it is written, and says so when it can't be.
    fn write_by_hand(
        &mut self,
        words: &str,
        form: Entity<Words>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(writer) = self.writer.clone().filter(|_| !self.writing) else {
            return;
        };
        self.writing = true;
        let mut report = Report::new(Kind::AppError, Component::Window, MESSAGE);
        report.extra.insert(WORDS.into(), json!(lines(words)));
        let kept = Arc::clone(&self.kept);
        cx.spawn_in(window, async move |this, cx| {
            let written = cx
                .background_spawn(async move {
                    let path = writer.save(report).ok()?;
                    let written: Pending = kept.pending().into_iter().find(|r| r.path == path)?;
                    let id = kept.report_id(&written);
                    Some((written, id))
                })
                .await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.writing = false;
                let Some((report, id)) = written else {
                    reports::log::line("report by hand not saved");
                    return form.update(cx, |form, cx| {
                        form.refused = Some(NOT_SAVED);
                        cx.notify();
                    });
                };
                window.close_dialog(cx);
                (this.current, this.current_id) = (Some(report), id);
                this.include_id = false;
                notice::open(cx.entity(), window, cx);
                cx.notify();
            });
        })
        .detach();
    }
}

/// Ask what went wrong, then write the report and ask about it.
pub(crate) fn open(reports: Entity<ProblemReports>, window: &mut Window, cx: &mut App) {
    let text = cx.new(|cx| TextareaState::new(window, cx).rows(6));
    let start = text.focus_handle(cx);
    let form = cx.new(|_| Words {
        text,
        refused: None,
    });
    let keys = DialogKeys::new(cx);
    let drawn = keys.clone();
    window.open_dialog(cx, move |dialog, _, cx| {
        let state = form.read(cx);
        let fields = Form::vertical().child(
            field()
                .label("What went wrong?")
                .description(
                    "Say what you did and what happened. You see the whole report before \
                     anything is sent.",
                )
                .child(Textarea::new(&state.text)),
        );
        let refused = state.refused.map(|why| {
            div()
                .id("report-by-hand-refused")
                .test_support()
                .child(Alert::error("refused", why))
        });
        let (form, reports) = (form.clone(), reports.clone());
        let next = Rc::new(move |window: &mut Window, cx: &mut App| {
            let words = form.read(cx).text.read(cx).value().trim().to_string();
            if words.is_empty() {
                return form.update(cx, |form, cx| {
                    form.refused = Some(EMPTY);
                    cx.notify();
                });
            }
            let form = form.clone();
            reports.update(cx, |r, cx| r.write_by_hand(&words, form, window, cx));
        });
        drawn.dress(
            dialog.title("Report a problem").centered(),
            div()
                .id("report-by-hand")
                .test_support()
                .child(fields)
                .children(refused),
            DialogFooter::new()
                .child(
                    Button::new("report-by-hand-cancel")
                        .label("Cancel")
                        .on_click(|_, window, cx| window.close_dialog(cx)),
                )
                .child(
                    Button::new("report-by-hand-next")
                        .primary()
                        .label("Continue")
                        .on_click(move |_, window, cx| next(window, cx)),
                ),
            Enter::Stays,
            cx,
        )
    });
    keys.start(Some(&start), window, cx);
}

#[cfg(test)]
mod tests {
    use super::lines;

    #[test]
    fn an_apostrophe_in_a_word_is_not_taken_for_a_quote() {
        let said = "It didn't open.\nI can't say 'why'.  ";
        let kept = lines(said);
        assert_eq!(
            kept,
            ["It didn\u{2019}t open.", "I can\u{2019}t say 'why'."]
        );
    }
}
