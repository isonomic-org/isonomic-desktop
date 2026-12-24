// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! What this person tends to choose, and what they chose for a text.
//!
//! No text that was typed and no title is held: an item is its key, and a
//! text is a hash under a key of this person's own. That key is kept with
//! the hashes, so whoever has both can still test a guess.

use std::collections::HashMap;

use serde_json::{json, Value};
use sha2::{Digest as _, Sha256};

use crate::{ItemKey, Millis, Query};

const DAY: f64 = 86_400_000.;
/// A use counts half as much after this many days.
const HALF_LIFE_DAYS: f64 = 14.;
/// How many items, and how many texts, are remembered.
const MOST: usize = 300;
/// The longest start of a text looked up.
const LONGEST_START: usize = 16;

#[derive(Clone, Copy, Debug, PartialEq)]
struct Uses {
    count: f64,
    at: Millis,
}

impl Uses {
    fn now(self, now: Millis) -> f64 {
        let days = now.saturating_sub(self.at).max(0) as f64 / DAY;
        self.count * 0.5f64.powf(days / HALF_LIFE_DAYS)
    }
}

#[derive(Clone, Debug, PartialEq)]
struct Choice {
    item: ItemKey,
    at: Millis,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Habits {
    key: [u8; 32],
    uses: HashMap<ItemKey, Uses>,
    /// By the hash of the text.
    choices: HashMap<String, Choice>,
}

impl Habits {
    /// None yet. `key` goes into the hashes of the texts, and has to be
    /// random.
    pub fn new(key: [u8; 32]) -> Self {
        Self {
            key,
            uses: HashMap::new(),
            choices: HashMap::new(),
        }
    }

    /// `item` was chosen for `query`, or from the list before anything was
    /// typed.
    pub fn choose(&mut self, query: &Query, item: &ItemKey, now: Millis) {
        let before = self.uses.get(item).map_or(0., |uses| uses.now(now));
        let uses = Uses {
            count: before + 1.,
            at: now,
        };
        self.uses.insert(item.clone(), uses);
        while self.uses.len() > MOST {
            let weakest = self
                .uses
                .iter()
                .filter(|(other, _)| *other != item)
                .min_by(|a, b| a.1.now(now).total_cmp(&b.1.now(now)).then(a.0.cmp(b.0)));
            let weakest = weakest.map(|(item, _)| item.clone());
            weakest.and_then(|item| self.uses.remove(&item));
        }
        if query.is_empty() {
            return;
        }
        let choice = Choice {
            item: item.clone(),
            at: now,
        };
        let text = self.hash(query.letters());
        self.choices.insert(text.clone(), choice);
        while self.choices.len() > MOST {
            let oldest = self
                .choices
                .iter()
                .filter(|(other, _)| **other != text)
                .min_by(|a, b| a.1.at.cmp(&b.1.at).then(a.0.cmp(b.0)));
            let oldest = oldest.map(|(text, _)| text.clone());
            oldest.and_then(|text| self.choices.remove(&text));
        }
    }

    /// How much of a habit `item` is, from 0 to 1: a half after one use.
    pub(crate) fn strength(&self, item: &ItemKey, now: Millis) -> f64 {
        let uses = self.uses.get(item).map_or(0., |uses| uses.now(now));
        1. - 0.5f64.powf(uses)
    }

    /// What was last chosen for this very text.
    pub(crate) fn chosen_for(&self, query: &Query) -> Option<&ItemKey> {
        self.chosen(query.letters())
    }

    /// What was chosen for the starts of this text, without the text itself.
    pub(crate) fn chosen_for_starts_of(&self, query: &Query) -> Vec<&ItemKey> {
        if self.choices.is_empty() {
            return Vec::new();
        }
        let letters = query.letters();
        (1..letters.len().min(LONGEST_START + 1))
            .filter(|&end| letters[end - 1] != ' ')
            .filter_map(|end| self.chosen(&letters[..end]))
            .collect()
    }

    fn chosen(&self, text: &[char]) -> Option<&ItemKey> {
        Some(&self.choices.get(&self.hash(text))?.item)
    }

    fn hash(&self, text: &[char]) -> String {
        let text: String = text.iter().collect();
        let hash = Sha256::new()
            .chain_update(self.key)
            .chain_update(text)
            .finalize();
        hex(&hash[..16])
    }

    /// As it is kept.
    pub fn to_value(&self) -> Value {
        let mut uses: Vec<_> = self.uses.iter().collect();
        uses.sort_by_key(|(item, _)| *item);
        let mut choices: Vec<_> = self.choices.iter().collect();
        choices.sort_by_key(|(text, _)| *text);
        json!({
            "key": hex(&self.key),
            "uses": uses.iter()
                .map(|(item, uses)| json!([item.source, item.id, uses.count, uses.at]))
                .collect::<Vec<_>>(),
            "choices": choices.iter()
                .map(|(text, choice)| json!([text, choice.item.source, choice.item.id, choice.at]))
                .collect::<Vec<_>>(),
        })
    }

    /// From what was kept. `None` without a key; anything else that can't be
    /// read is left out.
    pub fn from_value(value: &Value) -> Option<Self> {
        let key = unhex(value.get("key")?.as_str()?)?;
        let listed = |name: &str| {
            let list = value.get(name).and_then(Value::as_array);
            list.into_iter().flatten().take(MOST)
        };
        let text = |value: &Value| value.as_str().map(str::to_owned);
        let uses = listed("uses").filter_map(|entry| {
            let count = entry.get(2)?.as_f64().filter(|count| *count >= 0.)?;
            let at = entry.get(3)?.as_i64()?;
            let item = ItemKey::new(text(entry.get(0)?)?, text(entry.get(1)?)?);
            Some((item, Uses { count, at }))
        });
        let choices = listed("choices").filter_map(|entry| {
            let item = ItemKey::new(text(entry.get(1)?)?, text(entry.get(2)?)?);
            let at = entry.get(3)?.as_i64()?;
            Some((text(entry.get(0)?)?, Choice { item, at }))
        });
        Some(Self {
            key,
            uses: uses.collect(),
            choices: choices.collect(),
        })
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn unhex(text: &str) -> Option<[u8; 32]> {
    let digits: Vec<u32> = text
        .chars()
        .map(|digit| digit.to_digit(16))
        .collect::<Option<_>>()?;
    let mut key = [0; 32];
    if digits.len() != 2 * key.len() {
        return None;
    }
    for (at, digit) in digits.into_iter().enumerate() {
        key[at / 2] = key[at / 2] * 16 + digit as u8;
    }
    Some(key)
}
