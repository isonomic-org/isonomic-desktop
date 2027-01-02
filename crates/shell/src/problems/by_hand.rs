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
/// Far under what a receiver takes.
const MOST: usize = 5000;
const TOO_LONG: &str = "Use at most 5,000 characters.";
const NOT_SAVED: &str = "The report could not be saved. Try again.";

/// Whether the person wrote `document` themselves.
pub(crate) fn is_by_hand(document: &Value) -> bool {
    document.get(WORDS).is_some()
}

/// What follows an apostrophe in "didn't", "it's", "we're" and the like.
const ENDINGS: [&str; 7] = ["t", "s", "re", "ve", "ll", "d", "m"];

/// `words` as the report's lines, scrubbed as one text first, so what is
/// quoted over several lines goes too; each line is scrubbed again when
/// the report is written.
fn lines(words: &str) -> Vec<String> {
    let words = reports::scrub::line(&with_apostrophes(words), None);
    let lines = words.lines().map(str::trim_end);
    lines.map(str::to_string).collect()
}

/// `words` with the apostrophes of short forms written curly. The scrubber
/// removes what stands between two straight ones, so "didn't … can't"
/// would lose everything between them.
fn with_apostrophes(words: &str) -> String {
    let mut out = String::with_capacity(words.len());
    for (at, c) in words.char_indices() {
        if c != '\'' {
            out.push(c);
            continue;
        }
        let after = &words[at + c.len_utf8()..];
        let end = after.find(|c: char| !c.is_alphanumeric());
        let short = out.ends_with(char::is_alphabetic)
            && ENDINGS.contains(&&after[..end.unwrap_or(after.len())]);
        out.push(if short { '\u{2019}' } else { c });
    }
    out
}

struct Words {
    text: Entity<TextareaState>,
    refused: Option<&'static str>,
    /// The dialog was closed. Its form outlives it by the closing's
    /// movement, so this is what says it was cancelled.
    closed: bool,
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
                if form.read(cx).closed {
                    // Cancelled meanwhile: it is deleted before the
                    // others are looked at.
                    if let Some((report, _)) = written {
                        this.current = Some(report);
                        return this.dont_send(window, cx);
                    }
                    return this.review(window, cx);
                }
                let Some((report, id)) = written else {
                    reports::log::line("report by hand not saved");
                    return form.update(cx, |form, cx| {
                        form.refused = Some(NOT_SAVED);
                        cx.notify();
                    });
                };
                this.composing = false;
                form.update(cx, |form, _| form.closed = true);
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

/// Cancel only the form being edited. Pending notices then take their turn.
fn cancel(
    form: &Entity<Words>,
    reports: &Entity<ProblemReports>,
    window: &mut Window,
    cx: &mut App,
) {
    if form.read(cx).closed {
        return;
    }
    form.update(cx, |form, _| form.closed = true);
    reports.update(cx, |r, cx| {
        r.composing = false;
        r.review(window, cx);
    });
}

/// Ask what went wrong, then write the report and ask about it.
pub(crate) fn open(reports: Entity<ProblemReports>, window: &mut Window, cx: &mut App) {
    let allowed = reports.update(cx, |r, _| {
        if r.current.is_some() || r.composing || r.writing || !r.can_write() {
            return false;
        }
        r.composing = true;
        true
    });
    if !allowed {
        return;
    }
    let text = cx.new(|cx| TextareaState::new(window, cx).rows(6));
    let start = text.focus_handle(cx);
    let form = cx.new(|_| Words {
        text,
        refused: None,
        closed: false,
    });
    let keys = DialogKeys::new(cx);
    let drawn = keys.clone();
    window.open_dialog(cx, move |dialog, _, cx| {
        let state = form.read(cx);
        let fields = Form::vertical().child(
            field()
                .label("What went wrong?")
                .description(
                    "Say what you did and what happened, and leave out anything private. \
                     You can see the whole report before you send it.",
                )
                .child(Textarea::new(&state.text)),
        );
        let refused = state.refused.map(|why| {
            div()
                .id("report-by-hand-refused")
                .test_support()
                .child(Alert::error("refused", why))
        });
        let (closed, cancelled) = (form.clone(), form.clone());
        let (close_reports, cancel_reports) = (reports.clone(), reports.clone());
        let (form, reports) = (form.clone(), reports.clone());
        let next = Rc::new(move |window: &mut Window, cx: &mut App| {
            if form.read(cx).closed {
                return;
            }
            let words = form.read(cx).text.read(cx).value().trim().to_string();
            let refused = match words.chars().count() {
                0 => Some(EMPTY),
                n if n > MOST => Some(TOO_LONG),
                _ => None,
            };
            if refused.is_some() {
                return form.update(cx, |form, cx| {
                    form.refused = refused;
                    cx.notify();
                });
            }
            let form = form.clone();
            reports.update(cx, |r, cx| r.write_by_hand(&words, form, window, cx));
        });
        drawn.dress(
            dialog
                .title("Report a problem")
                .centered()
                // Esc and the corner's button; Cancel says it itself.
                .on_close(move |_, window, cx| cancel(&closed, &close_reports, window, cx)),
            div()
                .id("report-by-hand")
                .test_support()
                .child(fields)
                .children(refused),
            DialogFooter::new()
                .child(
                    Button::new("report-by-hand-cancel")
                        .label("Cancel")
                        .on_click(move |_, window, cx| {
                            window.close_dialog(cx);
                            cancel(&cancelled, &cancel_reports, window, cx);
                        }),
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
    fn short_forms_keep_their_words_and_quotes_lose_theirs() {
        let said = "It didn't open.\nI can't say why.  ";
        assert_eq!(
            lines(said),
            ["It didn\u{2019}t open.", "I can\u{2019}t say why."]
        );
        for said in ["key'hunter2'", "it said \"my\nhunter2\nplan\" twice"] {
            assert!(!lines(said).concat().contains("hunter2"), "{said}");
        }
    }
}
