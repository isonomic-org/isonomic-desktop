// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! "Recover your account": the person's saved kit file and its 24 words
//! give their Isonomic ID back on this computer (`identity.kit_restore`).
//!
//! A card over "Get started". "Recover" stays off until a kit file is read
//! and exactly 24 words are typed. Whatever the engine refuses is said as
//! it says it, and nothing changes: the file and the words stay for another
//! try. A restore spends the old kit, and this version has nowhere to save the
//! new one: the card says so before it is pressed (`SPENDS`) and after
//! (`NO_NEW_KIT`), in place of the engine's note, which asks for the new
//! kit to be saved. Both keep what else that note says: later changes to
//! the ID are set aside. Then onboarding goes on as for a new account. The words are
//! never written anywhere; the field is cleared once they are taken back.

use std::path::PathBuf;
use std::sync::Arc;

use isonomic_proto::identity::RecoveryWords;
use ui::base::{h_flex, v_flex};
use ui::component::alert::Alert;
use ui::component::button::{Button, ButtonVariants as _};
use ui::component::input::{InputEvent, Textarea, TextareaState};
use ui::component::label::Label;
use ui::component::theme::ActiveTheme as _;
use ui::component::{Disableable as _, StyledExt as _};
use ui::onboarding::recover as sizes;
use ui::{
    div, AppContext as _, Context, Entity, EventEmitter, InteractiveElement as _, IntoElement,
    MouseButton, ParentElement as _, PathPromptOptions, Render, SharedString, Styled as _,
    TestSupportExt as _, Window,
};

use super::backend::Backend;

/// How many words a recovery kit has.
pub const WORDS: usize = 24;

/// The longest kit file read: a kit document is a few kilobytes.
const KIT_FILE_MAX: u64 = 64 * 1024;

/// What the card tells onboarding.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Said {
    /// Back to "Get started".
    Back,
    /// The ID is back; onboarding goes on.
    Restored,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Step {
    Ready,
    Reading,
    Restoring,
    /// Taken back.
    Restored,
}

pub struct Recover {
    backend: Arc<dyn Backend>,
    words: Option<Entity<TextareaState>>,
    /// The kit file's name and its document.
    kit: Option<(String, String)>,
    step: Step,
    trouble: Option<SharedString>,
}

impl EventEmitter<Said> for Recover {}

/// The words as typed: lower case, split on any space or line. `Err` says
/// what is wrong with them.
pub fn typed_words(text: &str) -> Result<Vec<String>, String> {
    let words: Vec<String> = text.split_whitespace().map(str::to_lowercase).collect();
    if let Some(odd) = words
        .iter()
        .find(|word| !word.chars().all(|c| c.is_ascii_lowercase()))
    {
        return Err(format!(
            "\u{201c}{odd}\u{201d} isn\u{2019}t a kit word: kit words are letters only."
        ));
    }
    match words.len() {
        WORDS => Ok(words),
        n => Err(format!("{n} of {WORDS} words")),
    }
}

/// A kit file's document: a plain file of text, not empty and not too long
/// to be one. At most `KIT_FILE_MAX` bytes and one more are read, whatever
/// the file says its size is.
pub fn read_kit_file(path: &std::path::Path) -> Result<String, String> {
    use std::io::Read as _;
    let meta = std::fs::metadata(path).map_err(|e| e.to_string())?;
    if !meta.is_file() {
        return Err("This isn\u{2019}t a file a recovery kit is kept in.".into());
    }
    let too_large = || "This file is too large to be a recovery kit.".to_string();
    if meta.len() > KIT_FILE_MAX {
        return Err(too_large());
    }
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .and_then(|file| file.take(KIT_FILE_MAX + 1).read_to_end(&mut bytes))
        .map_err(|e| e.to_string())?;
    if bytes.len() as u64 > KIT_FILE_MAX {
        return Err(too_large());
    }
    let document = String::from_utf8(bytes)
        .map_err(|_| "This file isn\u{2019}t a recovery kit: it isn\u{2019}t text.".to_string())?;
    if document.trim().is_empty() {
        return Err("This file is empty.".into());
    }
    Ok(document)
}

impl Recover {
    pub fn new(backend: Arc<dyn Backend>) -> Self {
        Self {
            backend,
            words: None,
            kit: None,
            step: Step::Ready,
            trouble: None,
        }
    }

    pub fn step(&self) -> &Step {
        &self.step
    }

    pub fn trouble(&self) -> Option<&str> {
        self.trouble.as_deref()
    }

    /// The kit file read, by name.
    pub fn kit_name(&self) -> Option<&str> {
        self.kit.as_ref().map(|(name, _)| name.as_str())
    }

    /// The words in the field, as `typed_words` reads them.
    pub fn typed(&self, cx: &ui::App) -> Result<Vec<String>, String> {
        let text = self
            .words
            .as_ref()
            .map(|field| field.read(cx).value().to_string())
            .unwrap_or_default();
        typed_words(&text)
    }

    /// Can "Recover" be pressed?
    pub fn ready(&self, cx: &ui::App) -> bool {
        self.step == Step::Ready && self.kit.is_some() && self.typed(cx).is_ok()
    }

    /// "Choose kit file…": ask which file, then read it.
    pub fn choose_kit_file(&mut self, cx: &mut Context<Self>) {
        let asked = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Choose".into()),
        });
        cx.spawn(async move |view, cx| {
            if let Ok(Ok(Some(paths))) = asked.await {
                if let Some(path) = paths.into_iter().next() {
                    let _ = view.update(cx, |view, cx| view.use_kit_file(path, cx));
                }
            }
        })
        .detach();
    }

    /// Read the kit file at `path`, off the foreground thread.
    pub fn use_kit_file(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        if !matches!(self.step, Step::Ready) {
            return;
        }
        self.step = Step::Reading;
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        let read = cx
            .background_executor()
            .spawn(async move { read_kit_file(&path) });
        cx.spawn(async move |view, cx| {
            let read = read.await;
            let _ = view.update(cx, |view, cx| {
                view.step = Step::Ready;
                match read {
                    Ok(document) => {
                        view.kit = Some((name, document));
                        view.trouble = None;
                    }
                    Err(why) => {
                        // A file that isn't a kit replaces any read before.
                        view.kit = None;
                        view.trouble = Some(why.into());
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// "Recover": hand the kit and its words to the engine.
    pub fn restore(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.ready(cx) {
            return;
        }
        let (Some((_, document)), Ok(words)) = (self.kit.clone(), self.typed(cx)) else {
            return;
        };
        self.step = Step::Restoring;
        self.trouble = None;
        let asked = self
            .backend
            .restore_kit(document, RecoveryWords::new(words));
        let field = self.words.clone();
        cx.spawn_in(window, async move |view, cx| {
            let answer = asked.await;
            let _ = view.update_in(cx, |view, window, cx| {
                match answer {
                    Ok(_) => {
                        view.step = Step::Restored;
                        // The words are spent with the old kit: off the screen.
                        if let Some(field) = field {
                            field.update(cx, |field, cx| field.set_value("", window, cx));
                        }
                    }
                    Err(why) => {
                        view.step = Step::Ready;
                        view.trouble = Some(why.into());
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn field(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Entity<TextareaState> {
        if let Some(field) = &self.words {
            return field.clone();
        }
        let field = cx.new(|cx| {
            TextareaState::new(window, cx)
                .placeholder("The 24 words from your recovery kit, in order")
        });
        cx.subscribe(&field, |_, _, _: &InputEvent, cx| cx.notify())
            .detach();
        self.words = Some(field.clone());
        field
    }
}

/// Said before a kit is used: it can't be undone.
pub const SPENDS: &str = concat!("A kit works once. This version can\u{2019}t make another, so afterwards this ", computer!(), " holds the only copy of your keys. Changes made to your ID on another computer after the kit was saved are set aside.");

/// Said once an ID is back.
pub const NO_NEW_KIT: &str = concat!("Your Isonomic ID is back on this ", computer!(), ". The kit you used no longer works, and this version can\u{2019}t make another, so this ", computer!(), " now holds the only copy of your keys. Changes made to your ID on another computer after the kit was saved are set aside.");

impl Render for Recover {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let field = self.field(window, cx);
        let muted = cx.theme().muted_foreground;
        let title = Label::new("Recover your account").text_xl().font_semibold();
        let mut card = v_flex()
            .id("recover")
            .test_support()
            .w(sizes::card_width())
            .p_6()
            .gap_4()
            .rounded(cx.theme().radius_lg)
            .border_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().background)
            .shadow_lg()
            .child(title);
        if self.step == Step::Restored {
            return overlay(
                card.child(div().id("recover-note").test_support().child(NO_NEW_KIT))
                    .child(
                        h_flex().justify_end().child(
                            Button::new("recover-continue")
                                .primary()
                                .label("Continue")
                                .on_click(cx.listener(|_, _, _, cx| cx.emit(Said::Restored))),
                        ),
                    ),
            );
        }
        let busy = matches!(self.step, Step::Reading | Step::Restoring);
        let kit_line = match self.kit_name() {
            Some(name) => format!("Kit file: {name}"),
            None => "Choose the kit file you saved.".into(),
        };
        let count = match self.typed(cx) {
            Ok(_) => format!("{WORDS} of {WORDS} words"),
            Err(why) => why,
        };
        card = card
            .child(
                div()
                    .text_sm()
                    .text_color(muted)
                    .child("Your recovery kit gives your Isonomic ID back on this computer."),
            )
            .child(
                div()
                    .id("recover-spends")
                    .test_support()
                    .child(Alert::info("spends", SPENDS)),
            )
            .child(
                h_flex()
                    .gap_3()
                    .items_center()
                    .child(
                        Button::new("recover-choose")
                            .outline()
                            .label("Choose kit file\u{2026}")
                            .disabled(busy)
                            .on_click(cx.listener(|view, _, _, cx| view.choose_kit_file(cx))),
                    )
                    .child(
                        div()
                            .id("recover-kit")
                            .test_support()
                            .text_sm()
                            .child(kit_line),
                    ),
            )
            .child(
                div()
                    .id("recover-words")
                    .test_support()
                    .child(Textarea::new(&field).h(sizes::words_height())),
            )
            .child(
                div()
                    .id("recover-count")
                    .test_support()
                    .text_sm()
                    .text_color(muted)
                    .child(count),
            )
            .children(self.trouble.clone().map(|trouble| {
                div()
                    .id("recover-trouble")
                    .test_support()
                    .child(Alert::error("recover-trouble-alert", trouble))
            }))
            .child(
                h_flex()
                    .justify_end()
                    .gap_2()
                    .child(
                        Button::new("recover-back")
                            .ghost()
                            .label("Back")
                            .disabled(self.step == Step::Restoring)
                            .on_click(cx.listener(|_, _, _, cx| cx.emit(Said::Back))),
                    )
                    .child(
                        Button::new("recover-restore")
                            .primary()
                            .label(if self.step == Step::Restoring {
                                "Recovering\u{2026}"
                            } else {
                                "Recover"
                            })
                            .disabled(!self.ready(cx))
                            .on_click(cx.listener(|view, _, window, cx| view.restore(window, cx))),
                    ),
            );
        overlay(card)
    }
}

/// The card, centred over the page, which it hides from the pointer.
fn overlay(card: impl IntoElement) -> impl IntoElement {
    div()
        .id("recover-overlay")
        .absolute()
        .size_full()
        .flex()
        .items_center()
        .justify_center()
        .occlude()
        // A press here is a press, not the start of moving the window.
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(card)
}

impl super::Onboarding {
    /// Open "Recover your account" over "Get started". Back closes it; a
    /// restored ID goes on as a new account does, to the terms and the
    /// steps after them.
    pub(super) fn begin_recover(&mut self, cx: &mut Context<Self>) {
        if self.recovering.is_some() || self.terms.is_some() || self.wants_terms || !self.settled()
        {
            return;
        }
        let backend = Arc::clone(&self.backend);
        let card = cx.new(|_| Recover::new(backend));
        cx.subscribe(&card, |view, _, said: &Said, cx| {
            view.recovering = None;
            if *said == Said::Restored {
                view.restored = true;
                view.begin_terms(cx);
            }
            cx.notify();
        })
        .detach();
        self.recovering = Some(card);
        cx.notify();
    }

    /// "Recover your account", while it is open.
    pub fn recovering(&self) -> Option<&Entity<Recover>> {
        self.recovering.as_ref()
    }

    /// Was the account recovered from a kit?
    pub fn restored(&self) -> bool {
        self.restored
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_24_words_of_letters_count() {
        let kit = vec!["abandon"; 24].join(" ");
        assert_eq!(typed_words(&kit).unwrap().len(), 24);
        let spaced = format!("  {}\n", vec!["Ribbon"; 24].join("\n  "));
        assert_eq!(typed_words(&spaced).unwrap()[0], "ribbon");
        assert_eq!(
            typed_words(&vec!["word"; 23].join(" ")).unwrap_err(),
            "23 of 24 words"
        );
        assert_eq!(
            typed_words(&vec!["word"; 25].join(" ")).unwrap_err(),
            "25 of 24 words"
        );
        assert_eq!(typed_words("").unwrap_err(), "0 of 24 words");
        let odd = format!("{} r1bbon", vec!["word"; 23].join(" "));
        assert!(typed_words(&odd).unwrap_err().contains("r1bbon"));
    }

    #[test]
    fn a_kit_file_is_text_that_is_neither_empty_nor_huge() {
        let dir = std::env::temp_dir().join(format!("kit-file-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let good = dir.join("kit.txt");
        std::fs::write(&good, "ISONOMIC RECOVERY KIT\n...").unwrap();
        assert!(read_kit_file(&good).is_ok());
        let empty = dir.join("empty.txt");
        std::fs::write(&empty, "  \n").unwrap();
        assert!(read_kit_file(&empty).is_err());
        let binary = dir.join("binary");
        std::fs::write(&binary, [0xff, 0xfe, 0x00, 0x80]).unwrap();
        assert!(read_kit_file(&binary).is_err());
        let huge = dir.join("huge.txt");
        std::fs::write(&huge, "a".repeat(KIT_FILE_MAX as usize + 1)).unwrap();
        assert!(read_kit_file(&huge).unwrap_err().contains("too large"));
        assert!(read_kit_file(&dir.join("missing")).is_err());
        // A folder is no kit file.
        assert!(read_kit_file(&dir).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
