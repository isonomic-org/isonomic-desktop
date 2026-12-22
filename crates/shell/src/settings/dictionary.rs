// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! The custom words every listening app is to read: one shared list, each
//! entry a word and, where it helps, how it sounds. Until the engine keeps
//! settings (and with them this list) it lives in the window's settings
//! as `dictionary.words`, and moves to the engine with them.
//!
//! As text, for pasting, import and export, the list is one entry per
//! line: the word, then ` = ` and how it sounds when that is given.

use std::collections::HashSet;

use serde_json::{json, Map, Value};

use super::model::SettingsModel;

/// The list, in the window's settings.
pub const WORDS: &str = "dictionary.words";
/// Suggest words from corrections: saved now, used once an app listens.
pub const SUGGEST: &str = "dictionary.suggest";
/// How many entries a listening app passes with each recording.
pub const PER_RECORDING: usize = 200;
/// Between a word and how it sounds, in a line of text.
pub const SOUNDS_LIKE: &str = " = ";

/// One entry of the list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub word: String,
    /// How the word sounds, in plain letters; empty when not given.
    pub sounds_like: String,
}

impl Entry {
    pub fn new(word: &str, sounds_like: &str) -> Self {
        Self {
            word: tidy(word),
            sounds_like: tidy(sounds_like),
        }
    }

    /// The entry as one line of text.
    pub fn line(&self) -> String {
        if self.sounds_like.is_empty() {
            self.word.clone()
        } else {
            format!("{}{SOUNDS_LIKE}{}", self.word, self.sounds_like)
        }
    }
}

/// Spaces at the ends dropped and runs of spaces made one.
fn tidy(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The same word, whatever its case.
pub fn same_word(a: &str, b: &str) -> bool {
    a.trim().to_lowercase() == b.trim().to_lowercase()
}

/// The list as the window's settings keep it; an entry that cannot be read
/// is left out.
pub fn read(model: &SettingsModel) -> Vec<Entry> {
    model.value(WORDS).map(from_value).unwrap_or_default()
}

pub fn from_value(value: &Value) -> Vec<Entry> {
    let Some(entries) = value.as_array() else {
        return Vec::new();
    };
    entries
        .iter()
        .filter_map(|entry| {
            let word = entry.get("word")?.as_str()?;
            let sounds = entry
                .get("sounds_like")
                .and_then(Value::as_str)
                .unwrap_or_default();
            let entry = Entry::new(word, sounds);
            (!entry.word.is_empty()).then_some(entry)
        })
        .collect()
}

pub fn to_value(list: &[Entry]) -> Value {
    Value::Array(
        list.iter()
            .map(|entry| {
                let mut kept = Map::new();
                kept.insert("word".into(), json!(entry.word));
                if !entry.sounds_like.is_empty() {
                    kept.insert("sounds_like".into(), json!(entry.sounds_like));
                }
                Value::Object(kept)
            })
            .collect(),
    )
}

/// One line of text as an entry, or `None` for a line with no word.
pub fn parse_line(line: &str) -> Option<Entry> {
    let (word, sounds) = match line.split_once('=') {
        Some((word, sounds)) => (word, sounds),
        None => (line, ""),
    };
    let entry = Entry::new(word, sounds);
    (!entry.word.is_empty()).then_some(entry)
}

/// Every entry in `text`, one per line, each word once (the first wins).
pub fn parse_many(text: &str) -> Vec<Entry> {
    let mut seen = HashSet::new();
    text.lines()
        .filter_map(parse_line)
        .filter(|entry| seen.insert(entry.word.to_lowercase()))
        .collect()
}

/// The list as text, one entry per line.
pub fn to_text(list: &[Entry]) -> String {
    let mut text = list.iter().map(Entry::line).collect::<Vec<_>>().join("\n");
    if !text.is_empty() {
        text.push('\n');
    }
    text
}

/// What adding many entries did.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Merged {
    pub added: usize,
    /// Already in the list, so left as they were.
    pub skipped: usize,
}

/// `new` added after `list`, leaving out words the list already has.
pub fn merge(list: &mut Vec<Entry>, new: Vec<Entry>) -> Merged {
    let mut seen: HashSet<String> = list.iter().map(|kept| kept.word.to_lowercase()).collect();
    let mut merged = Merged::default();
    for entry in new {
        if seen.insert(entry.word.to_lowercase()) {
            list.push(entry);
            merged.added += 1;
        } else {
            merged.skipped += 1;
        }
    }
    merged
}

/// Put `entry` in the list in the place of `was` (a word), or at the end
/// when `was` is `None`. Refused, in words, when the word is empty or is
/// already another entry's.
pub fn put(list: &mut Vec<Entry>, was: Option<&str>, entry: Entry) -> Result<(), &'static str> {
    if entry.word.is_empty() {
        return Err("Type a word.");
    }
    if entry.word.contains('=') {
        return Err("A word can\u{2019}t hold \u{201c}=\u{201d}.");
    }
    let place = was.and_then(|was| list.iter().position(|kept| same_word(&kept.word, was)));
    let taken = list
        .iter()
        .enumerate()
        .any(|(ix, kept)| Some(ix) != place && same_word(&kept.word, &entry.word));
    if taken {
        return Err("That word is already in the list.");
    }
    match place {
        Some(ix) => list[ix] = entry,
        None => list.push(entry),
    }
    Ok(())
}

/// The entries whose word or sound holds what is sought, with their place
/// in the list.
pub fn matching<'a>(list: &'a [Entry], sought: &str) -> Vec<(usize, &'a Entry)> {
    let sought = sought.trim().to_lowercase();
    list.iter()
        .enumerate()
        .filter(|(_, entry)| {
            sought.is_empty()
                || entry.word.to_lowercase().contains(&sought)
                || entry.sounds_like.to_lowercase().contains(&sought)
        })
        .collect()
}

/// The count, with the limit a recording takes.
pub fn count_words(count: usize) -> String {
    let words = if count == 1 { "word" } else { "words" };
    if count > PER_RECORDING {
        format!(
            "{count} {words}. Apps that listen use the first {PER_RECORDING} with each recording."
        )
    } else {
        format!("{count} of {PER_RECORDING} {words}. Apps that listen use up to {PER_RECORDING} with each recording.")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_read_a_word_and_how_it_sounds() {
        assert_eq!(parse_line("  Isonomic "), Some(Entry::new("Isonomic", "")));
        assert_eq!(
            parse_line("Anud = ah nood"),
            Some(Entry::new("Anud", "ah nood"))
        );
        assert_eq!(parse_line("   "), None);
        assert_eq!(parse_line(" = sounds"), None);
    }

    #[test]
    fn many_lines_keep_each_word_once() {
        let list = parse_many("one\n\nOne = won\ntwo = too\n");
        assert_eq!(list, vec![Entry::new("one", ""), Entry::new("two", "too")]);
        assert_eq!(parse_many(&to_text(&list)), list);
    }

    #[test]
    fn kept_and_read_back_the_same() {
        let list = vec![Entry::new("a", ""), Entry::new("b", "bee")];
        assert_eq!(from_value(&to_value(&list)), list);
        assert!(from_value(&json!([{"word": ""}, {"nope": 1}, 3])).is_empty());
        assert!(from_value(&json!("not a list")).is_empty());
    }

    #[test]
    fn put_adds_edits_and_refuses_twins() {
        let mut list = vec![Entry::new("alpha", "")];
        assert_eq!(
            put(&mut list, None, Entry::new("", "x")),
            Err("Type a word.")
        );
        assert!(put(&mut list, None, Entry::new("ALPHA", "")).is_err());
        assert!(put(&mut list, None, Entry::new("a=b", "")).is_err());
        put(&mut list, None, Entry::new("beta", "")).unwrap();
        put(&mut list, Some("alpha"), Entry::new("Alpha", "al fa")).unwrap();
        assert_eq!(list[0], Entry::new("Alpha", "al fa"));
        assert!(put(&mut list, Some("beta"), Entry::new("alpha", "")).is_err());
        assert_eq!(list.len(), 2);
    }

    #[test]
    fn merge_leaves_out_what_is_there() {
        let mut list = vec![Entry::new("a", "")];
        let merged = merge(&mut list, parse_many("A\nb\nc"));
        assert_eq!(
            merged,
            Merged {
                added: 2,
                skipped: 1
            }
        );
        assert_eq!(list.len(), 3);
    }

    #[test]
    fn search_finds_by_word_or_sound() {
        let list = vec![
            Entry::new("Isonomic", "eye so nom ick"),
            Entry::new("Capsule", ""),
        ];
        assert_eq!(matching(&list, "nom ick").len(), 1);
        assert_eq!(matching(&list, "caps")[0].0, 1);
        assert_eq!(matching(&list, " ").len(), 2);
    }

    #[test]
    fn the_count_names_the_limit() {
        assert!(count_words(1).starts_with("1 of 200 word."));
        assert!(count_words(201).contains("first 200"));
    }
}
