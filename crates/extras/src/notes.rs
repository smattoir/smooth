//! Short notes, kept in `notes.json`. The idea comes from PixelPerch, Copyright (c) 2026 Rover1218, see `LICENSE-PIXELPERCH`.
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Note {
    /// Stays the same, whatever is written and wherever it stands in the list.
    pub id: u64,
    pub text: String,
    /// When it was last written in, in seconds since 1970.
    #[serde(default)]
    pub at: i64,
}
impl Note {
    pub fn blank(&self) -> bool {
        self.text.trim().is_empty()
    }
    fn lines(&self) -> impl Iterator<Item = &str> {
        self.text.lines().map(str::trim).filter(|l| !l.is_empty())
    }
    /// Its first line with something in it.
    pub fn title(&self) -> &str {
        self.lines().next().unwrap_or("")
    }
    /// What comes after that, as far as it fits in a line.
    pub fn rest(&self) -> String {
        let mut out = String::new();
        for l in self.lines().skip(1) {
            if out.len() > 200 {
                break;
            }
            if !out.is_empty() {
                out += " · ";
            }
            out += l;
        }
        out
    }
}
/// A new note at the top. Returns what it goes by.
pub fn add(notes: &mut Vec<Note>, text: &str, at: i64) -> u64 {
    let id = notes.iter().map(|n| n.id).max().unwrap_or(0) + 1;
    notes.insert(0, Note { id, text: text.into(), at });
    id
}
/// Without the blank ones, the last written in first.
pub fn tidy(notes: &mut Vec<Note>) {
    notes.retain(|n| !n.blank());
    notes.sort_by_key(|n| std::cmp::Reverse(n.at));
}

/// What was in a text before, and where the caret was.
type Was = (String, usize);
#[derive(Clone, Copy, PartialEq)]
enum Step {
    Letter,
    Gone,
    Other,
}
/// The way back through what was written.
pub struct History {
    now: Was,
    back: Vec<Was>,
    forth: Vec<Was>,
    last: Step,
}
/// So many steps are remembered, and so many bytes of text.
const STEPS: usize = 300;
const BYTES: usize = 4 << 20;
impl History {
    pub fn new(text: &str) -> History {
        History { now: (text.into(), text.chars().count()), back: vec![], forth: vec![], last: Step::Other }
    }
    /// After every change.
    pub fn changed(&mut self, text: &str, caret: usize) {
        let (before, n) = (self.now.0.chars().count(), text.chars().count());
        let step = match () {
            _ if n == before + 1 && caret == self.now.1 + 1 => Step::Letter,
            _ if n + 1 == before && self.now.1.abs_diff(caret) <= 1 => Step::Gone,
            _ => Step::Other,
        };
        // Letters that were typed one after the other go together, one word and the space before it at a time.
        let word = step == Step::Letter && !text.chars().nth(caret - 1).is_some_and(char::is_whitespace);
        if step != self.last || !(word || step == Step::Gone) {
            self.back.push(std::mem::take(&mut self.now));
            let mut bytes: usize = self.back.iter().map(|w| w.0.len()).sum();
            while self.back.len() > STEPS || bytes > BYTES && self.back.len() > 1 {
                bytes -= self.back.remove(0).0.len();
            }
        }
        (self.now, self.last) = ((text.into(), caret), step);
        self.forth.clear();
    }
    /// One step back, or forth again.
    pub fn go(&mut self, back: bool) -> Option<&Was> {
        let (from, to) = if back { (&mut self.back, &mut self.forth) } else { (&mut self.forth, &mut self.back) };
        to.push(std::mem::replace(&mut self.now, from.pop()?));
        self.last = Step::Other;
        Some(&self.now)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_note_goes_by_its_first_words() {
        let n = |text: &str| Note { id: 1, text: text.into(), at: 0 };
        assert_eq!((n("\n  Shopping \nmilk\n\n eggs").title(), n("\n  Shopping \nmilk\n\n eggs").rest().as_str()), ("Shopping", "milk · eggs"));
        assert_eq!((n(" \n").title(), n("one").rest().as_str()), ("", ""));
        assert!(n(" \n\t").blank() && !n("a").blank());
        assert!(n(&"word\n".repeat(5000)).rest().len() < 300);
    }
    #[test]
    fn the_last_written_comes_first_and_blank_ones_go() {
        let mut all = vec![];
        let a = add(&mut all, "old", 1);
        let b = add(&mut all, "  ", 9);
        let c = add(&mut all, "new", 5);
        assert_eq!([a, b, c], [1, 2, 3]);
        tidy(&mut all);
        assert_eq!(all.iter().map(|n| n.id).collect::<Vec<_>>(), [3, 1]);
        assert_eq!(add(&mut all, "", 0), 4, "no number is given twice while its note is there");
    }
    #[test]
    fn what_was_written_comes_back_word_by_word() {
        let mut h = History::new("");
        let mut text = String::new();
        for c in "one two".chars() {
            text.push(c);
            h.changed(&text, text.chars().count());
        }
        // The space goes with the word that follows it.
        assert_eq!(h.go(true).unwrap().0, "one");
        assert_eq!(h.go(true).unwrap().0, "");
        assert!(h.go(true).is_none());
        assert_eq!(h.go(false).unwrap(), &("one".to_string(), 3));
        // Something new ends the way forth.
        h.changed("one!", 4);
        assert!(h.go(false).is_none());
        assert_eq!(h.go(true).unwrap().0, "one");
        // What was deleted key by key is one step too, and what was pasted.
        let mut h = History::new("abc");
        h.changed("ab", 2);
        h.changed("a", 1);
        h.changed("a pasted text", 13);
        assert_eq!(h.go(true).unwrap().0, "a");
        assert_eq!(h.go(true).unwrap().0, "abc");
    }
    #[test]
    fn the_way_back_has_an_end() {
        let mut h = History::new("");
        for i in 0..1000 {
            h.changed(&format!("{i} {}", "x".repeat(20_000)), 0);
        }
        assert!(h.back.len() <= STEPS && h.back.iter().map(|w| w.0.len()).sum::<usize>() <= BYTES + 20_010);
    }
}
