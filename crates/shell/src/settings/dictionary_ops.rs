// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Dictionary's changes: each one is written to the window's settings at
//! once, a removed entry can be put back, and the list is read from and
//! written to a plain text file through the system's pickers, off the
//! foreground thread.

use std::path::PathBuf;

use ui::{AppContext as _, Context, PathPromptOptions};

use super::dictionary::{self, Entry, Merged};
use super::Settings;

/// Said when a change is asked for before the kept list is read.
pub const STILL_READING: &str = "Your words are still being read. Try again in a moment.";

/// The file Export offers.
pub const EXPORT_FILE: &str = "Isonomic dictionary.txt";

/// What Dictionary shows besides the list.
#[derive(Debug, Clone, Default)]
pub struct DictionaryState {
    /// The list as kept, read when Settings is drawn.
    pub words: Vec<Entry>,
    /// The kept settings have been read: until then the list can't be
    /// changed, or what was kept would be lost.
    pub loaded: bool,
    pub search: String,
    /// The last entry removed and its place, while it can be put back.
    pub removed: Option<(usize, Entry)>,
    /// How the last import or export went, in words.
    pub said: Option<String>,
    /// A file picker or a file read or write is under way.
    pub busy: bool,
}

impl Settings {
    fn words(&self, cx: &Context<Self>) -> Vec<Entry> {
        dictionary::read(self.model.read(cx))
    }

    /// Whether the kept list has been read, so a change can't replace it.
    fn words_read(&self, cx: &Context<Self>) -> bool {
        self.model.read(cx).loaded()
    }

    fn keep_words(&mut self, list: &[Entry], cx: &mut Context<Self>) {
        let value = dictionary::to_value(list);
        self.model.update(cx, |model, cx| {
            model.set(dictionary::WORDS, value, cx);
        });
        cx.notify();
    }

    pub fn search_dictionary(&mut self, sought: String, cx: &mut Context<Self>) {
        self.dictionary.search = sought;
        cx.notify();
    }

    /// Put `entry` in the place of the word `was`, or add it when `was` is
    /// `None`. A refusal comes back in words.
    pub fn put_word(
        &mut self,
        was: Option<String>,
        entry: Entry,
        cx: &mut Context<Self>,
    ) -> Result<(), &'static str> {
        if !self.words_read(cx) {
            return Err(STILL_READING);
        }
        let mut list = self.words(cx);
        dictionary::put(&mut list, was.as_deref(), entry)?;
        self.dictionary.removed = None;
        self.keep_words(&list, cx);
        Ok(())
    }

    /// Remove `word`; Undo puts it back where it was.
    pub fn remove_word(&mut self, word: &str, cx: &mut Context<Self>) {
        if !self.words_read(cx) {
            return;
        }
        let mut list = self.words(cx);
        let Some(ix) = list
            .iter()
            .position(|entry| dictionary::same_word(&entry.word, word))
        else {
            return;
        };
        let entry = list.remove(ix);
        self.dictionary.removed = Some((ix, entry));
        self.keep_words(&list, cx);
    }

    /// Put back the entry last removed.
    pub fn undo_remove_word(&mut self, cx: &mut Context<Self>) {
        let Some((ix, entry)) = self.dictionary.removed.take() else {
            return;
        };
        let mut list = self.words(cx);
        if !list
            .iter()
            .any(|kept| dictionary::same_word(&kept.word, &entry.word))
        {
            list.insert(ix.min(list.len()), entry);
        }
        self.keep_words(&list, cx);
    }

    /// Add every entry of `new`, leaving out words already there.
    pub fn add_words(&mut self, new: Vec<Entry>, cx: &mut Context<Self>) -> Merged {
        if !self.words_read(cx) {
            return Merged::default();
        }
        let mut list = self.words(cx);
        let merged = dictionary::merge(&mut list, new);
        self.dictionary.removed = None;
        if merged.added > 0 {
            self.keep_words(&list, cx);
        }
        merged
    }

    /// Ask for a text file in the system's picker and add its entries.
    pub fn import_words(&mut self, cx: &mut Context<Self>) {
        if self.dictionary.busy || !self.words_read(cx) {
            return;
        }
        self.dictionary.busy = true;
        self.dictionary.said = None;
        cx.notify();
        let asked = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Import".into()),
        });
        cx.spawn(async move |view, cx| {
            let path = match asked.await {
                Ok(Ok(Some(paths))) => paths.into_iter().next(),
                Ok(Err(error)) => {
                    let _ = view.update(cx, |view, cx| {
                        view.import_done(
                            Err(format!("The file picker couldn\u{2019}t open ({error}).")),
                            cx,
                        )
                    });
                    return;
                }
                Ok(Ok(None)) | Err(_) => None,
            };
            let Some(path) = path else {
                let _ = view.update(cx, |view, cx| {
                    view.dictionary.busy = false;
                    cx.notify();
                });
                return;
            };
            // Read and taken apart off the foreground thread: a long
            // file never holds up a frame.
            let read = cx
                .background_spawn(async move {
                    std::fs::read_to_string(&path)
                        .map(|text| dictionary::parse_many(&text))
                        .map_err(|error| format!("The file couldn\u{2019}t be read ({error})."))
                })
                .await;
            let _ = view.update(cx, |view, cx| view.import_done(read, cx));
        })
        .detach();
    }

    /// Add the entries a file held, or say why it could not be read.
    pub fn import_done(&mut self, read: Result<Vec<Entry>, String>, cx: &mut Context<Self>) {
        self.dictionary.busy = false;
        self.dictionary.said = Some(match read {
            Ok(found) => imported_words(self.add_words(found, cx)),
            Err(why) => why,
        });
        cx.notify();
    }

    /// Ask where in the system's picker and write the list there.
    pub fn export_words(&mut self, cx: &mut Context<Self>) {
        if self.dictionary.busy || !self.words_read(cx) {
            return;
        }
        self.dictionary.busy = true;
        self.dictionary.said = None;
        cx.notify();
        let text = dictionary::to_text(&self.words(cx));
        let home = std::env::var_os("HOME").map_or_else(|| PathBuf::from("."), PathBuf::from);
        let asked = cx.prompt_for_new_path(&home, Some(EXPORT_FILE));
        cx.spawn(async move |view, cx| {
            let said = match asked.await {
                Ok(Ok(Some(path))) => {
                    let wrote = cx
                        .background_spawn(async move { std::fs::write(&path, text) })
                        .await;
                    Some(match wrote {
                        Ok(()) => "The list was exported.".to_string(),
                        Err(error) => format!("The file couldn\u{2019}t be written ({error})."),
                    })
                }
                Ok(Err(error)) => Some(format!("The file picker couldn\u{2019}t open ({error}).")),
                Ok(Ok(None)) | Err(_) => None,
            };
            let _ = view.update(cx, |view, cx| {
                view.dictionary.busy = false;
                view.dictionary.said = said;
                cx.notify();
            });
        })
        .detach();
    }
}

/// What an import did, in words.
pub fn imported_words(merged: Merged) -> String {
    let added = match merged.added {
        0 => "No new words.".to_string(),
        1 => "1 word added.".to_string(),
        n => format!("{n} words added."),
    };
    match merged.skipped {
        0 => added,
        1 => format!("{added} 1 was already in the list."),
        n => format!("{added} {n} were already in the list."),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_import_says_what_it_added() {
        assert_eq!(
            imported_words(Merged {
                added: 2,
                skipped: 1
            }),
            "2 words added. 1 was already in the list."
        );
        assert_eq!(imported_words(Merged::default()), "No new words.");
    }
}
