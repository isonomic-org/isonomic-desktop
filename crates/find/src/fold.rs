// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Text as it is compared: lower case, without accents, one space between
//! words. Each letter knows where it was in the text it came from.

use std::ops::Range;

use unicode_normalization::{char::is_combining_mark, UnicodeNormalization as _};

#[derive(Clone, Debug, Default)]
pub(crate) struct Folded {
    pub letters: Vec<char>,
    /// For each letter, its bytes in the text it came from.
    from: Vec<Range<usize>>,
}

impl Folded {
    pub fn new(text: &str) -> Self {
        let mut folded = Self::default();
        for (at, original) in text.char_indices() {
            let bytes = at..at + original.len_utf8();
            if original.is_ascii() {
                folded.push(original.to_ascii_lowercase(), bytes);
                continue;
            }
            // Taken apart, a sign such as ™ may give capitals.
            for letter in original.to_lowercase().nfkd().flat_map(char::to_lowercase) {
                folded.push(letter, bytes.clone());
            }
        }
        if folded.letters.last() == Some(&' ') {
            folded.letters.pop();
            folded.from.pop();
        }
        folded
    }

    fn push(&mut self, letter: char, bytes: Range<usize>) {
        if is_mark(letter) {
            // It belongs to the letter it stands on.
            if let Some(last) = self.from.last_mut() {
                last.end = bytes.end;
            }
        } else if letter.is_whitespace() || letter.is_control() {
            if self.letters.last().is_some_and(|last| *last != ' ') {
                self.letters.push(' ');
                self.from.push(bytes);
            }
        } else {
            // The same letter at the end of a Greek word.
            let letter = if letter == 'ς' { 'σ' } else { letter };
            self.letters.push(letter);
            self.from.push(bytes);
        }
    }

    /// Where words start: after a space, and at a letter or digit after
    /// anything else, so that "plan" starts one in "launch-plan".
    pub fn starts(&self) -> impl Iterator<Item = usize> + '_ {
        let in_word = |at: usize| {
            let letter = self.letters[at];
            letter.is_alphanumeric() || is_combining_mark(letter)
        };
        (0..self.letters.len()).filter(move |&at| {
            let after_space = at == 0 || self.letters[at - 1] == ' ';
            self.letters[at] != ' ' && (after_space || (in_word(at) && !in_word(at - 1)))
        })
    }

    /// Where `part` first is.
    pub fn position(&self, part: &[char]) -> Option<usize> {
        self.letters
            .windows(part.len().max(1))
            .position(|window| window == part)
    }

    /// The bytes the letters in `ranges` came from, in order, joined where
    /// they touch.
    pub fn origin(&self, mut ranges: Vec<Range<usize>>) -> Vec<Range<usize>> {
        ranges.sort_by_key(|range| (range.start, range.end));
        let mut bytes: Vec<Range<usize>> = Vec::new();
        for from in ranges.into_iter().flat_map(|range| &self.from[range]) {
            match bytes.last_mut() {
                Some(last) if from.start <= last.end => last.end = last.end.max(from.end),
                _ => bytes.push(from.clone()),
            }
        }
        bytes
    }
}

/// An accent or another mark that people leave out when they type, or a
/// letter with no width. The marks other scripts write their vowels with
/// stay: without them words that differ would be the same.
fn is_mark(letter: char) -> bool {
    matches!(
        letter,
        '\u{300}'..='\u{36f}'
            | '\u{1ab0}'..='\u{1aff}'
            | '\u{1dc0}'..='\u{1dff}'
            | '\u{20d0}'..='\u{20ff}'
            | '\u{fe20}'..='\u{fe2f}'
            // Hebrew points and Arabic vowel signs.
            | '\u{591}'..='\u{5bd}'
            | '\u{5bf}'
            | '\u{5c1}'..='\u{5c2}'
            | '\u{5c4}'..='\u{5c5}'
            | '\u{5c7}'
            | '\u{640}'
            | '\u{64b}'..='\u{65f}'
            | '\u{670}'
            // No width: soft hyphen, joiners, marks of direction, variants.
            | '\u{ad}'
            | '\u{200b}'..='\u{200f}'
            | '\u{202a}'..='\u{202e}'
            | '\u{2060}'..='\u{2069}'
            | '\u{fe00}'..='\u{fe0f}'
            | '\u{feff}'
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fold(text: &str) -> String {
        Folded::new(text).letters.into_iter().collect()
    }

    #[test]
    fn case_accents_and_extra_spaces_go() {
        assert_eq!(fold("  Résumé\t 2026 "), "resume 2026");
        assert_eq!(fold("Re\u{301}sume\u{301}"), "resume");
        assert_eq!(fold("İstanbul"), "istanbul");
        assert_eq!(fold("ΟΔΟΣ"), fold("οδος"));
        assert_eq!(fold("a\u{200b}b"), "ab");
        assert_eq!(fold("שָׁלוֹם"), "שלום");
    }

    #[test]
    fn vowel_signs_that_make_the_word_stay() {
        assert_ne!(fold("की"), fold("कु"));
    }

    #[test]
    fn letters_know_where_they_came_from() {
        let text = "Le Re\u{301}sumé";
        let folded = Folded::new(text);
        let at = folded.position(&['r', 'e', 's']).unwrap();
        let bytes = folded.origin(std::iter::once(at..at + 3).collect());
        assert_eq!(bytes.len(), 1);
        assert_eq!(&text[bytes[0].clone()], "Re\u{301}s");
    }
}
