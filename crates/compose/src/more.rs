//! More ways to write: letters that are all as wide, for plain text and code, emojis, and texts of several lines that somebody is
//! writing. An addition of this fork; `painter.rs` only names it.
use super::*;

/// The first of these that is there.
const FACES: [&str; 3] = ["Cascadia Mono", "Consolas", "Courier New"];
/// Named outright: what the typeface of the interface has too, such as ☺ and ♥, comes without colours from there, and the newest
/// ones Windows does not look for here by itself.
const EMOJIS: &str = "Segoe UI Emoji";

thread_local! {
    static FORMATS: RefCell<HashMap<(bool, u32), IDWriteTextFormat>> = Default::default();
}

impl Shared {
    fn plain_format(&self, emojis: bool, size: f32) -> Result<IDWriteTextFormat> {
        let key = (emojis, (size * 100.0) as u32);
        if let Some(f) = FORMATS.with_borrow(|f| f.get(&key).cloned()) {
            return Ok(f);
        }
        let face = if emojis { EMOJIS } else { FACES.into_iter().find(|f| self.has_family(f)).unwrap_or(FACES[1]) };
        let f = unsafe {
            let f = self.dwrite.CreateTextFormat(&HSTRING::from(face), None, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, size, &*self.locale.borrow())?;
            f.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
            f.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
            if emojis {
                f.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)?;
            }
            f
        };
        FORMATS.with_borrow_mut(|all| all.insert(key, f.clone()));
        Ok(f)
    }
    /// How wide each letter is.
    pub fn mono_wide(&self, size: f32) -> f32 {
        let ten = || -> Result<f32> {
            let mut m = DWRITE_TEXT_METRICS::default();
            unsafe { self.dwrite.CreateTextLayout(&[b'0' as u16; 10], &self.plain_format(false, size)?, 1e5, 100.0)?.GetMetrics(&mut m)? };
            Ok(m.width)
        };
        ten().map_or(size * 0.55, |w| w / 10.0)
    }
}

/// A text of several lines as it is laid out, with everything that is needed to write in it. Places count from its upper left
/// corner, whatever the direction it is read in, and characters as in `core::edit`.
pub struct Long {
    layout: IDWriteTextLayout,
    /// Where each character begins, in units of UTF-16, and where the text ends.
    units: Vec<u32>,
    pub height: f32,
    line: f32,
}
impl Shared {
    /// Broken into lines so wide, with its own digits. `rtl`: how it is read.
    pub fn long(&self, text: &str, size: f32, width: f32, rtl: bool) -> Option<Long> {
        let mut n = 0;
        let ends = text.chars().map(|c| {
            n += c.len_utf16() as u32;
            n
        });
        let units: Vec<u32> = std::iter::once(0).chain(ends).collect();
        // The same for every line, whatever is in it: an emoji is higher than letters.
        let line = (size * 1.5).round();
        let make = || -> Result<_> {
            unsafe {
                let f = self.format(size, 400, Align::Left, true, false, rtl)?;
                let l = self.dwrite.CreateTextLayout(&text.encode_utf16().collect::<Vec<_>>(), &f, width.max(1.0), 1e6)?;
                l.SetTrimming(&DWRITE_TRIMMING::default(), None)?;
                l.SetLineSpacing(DWRITE_LINE_SPACING_METHOD_UNIFORM, line, line * 0.76)?;
                let mut m = DWRITE_TEXT_METRICS::default();
                l.GetMetrics(&mut m)?;
                Ok((l, m.lineCount.max(1)))
            }
        };
        let (layout, lines) = make().ok()?;
        Some(Long { layout, units, height: lines as f32 * line, line })
    }
}
impl Long {
    fn unit(&self, at: usize) -> u32 {
        self.units.get(at).or(self.units.last()).copied().unwrap_or(0)
    }
    /// Where the caret is before character `at`.
    pub fn caret(&self, at: usize) -> Rect {
        let (mut x, mut y, mut m) = (0.0, 0.0, DWRITE_HIT_TEST_METRICS::default());
        let _ = unsafe { self.layout.HitTestTextPosition(self.unit(at), false, &mut x, &mut y, &mut m) };
        rect(x, self.top(y, m.height), 1.6, self.line)
    }
    /// Where the line begins that something is in. What is written in it may be lower than the line.
    fn top(&self, y: f32, h: f32) -> f32 {
        ((y + h / 2.0) / self.line).floor() * self.line
    }
    /// The character at a point, or the nearest in its line.
    pub fn at(&self, x: f32, y: f32) -> usize {
        let y = y.clamp(1.0, (self.height - 1.0).max(1.0));
        let (mut behind, mut inside, mut m) = (BOOL(0), BOOL(0), DWRITE_HIT_TEST_METRICS::default());
        if unsafe { self.layout.HitTestPoint(x, y, &mut behind, &mut inside, &mut m) }.is_err() {
            return 0;
        }
        let place = |unit: u32| self.units.partition_point(|u| *u <= unit).saturating_sub(1);
        let (first, next) = (place(m.textPosition), place(m.textPosition + m.length));
        // Behind the last sign of a line begins the next one.
        if behind.as_bool() && (self.caret(next).y - self.caret(first).y).abs() < 1.0 {
            next
        } else {
            first
        }
    }
    /// So many lines further down, or up, from where `caret` is. At the ends it stays where it is.
    pub fn beside(&self, at: usize, x: f32, lines: i32) -> usize {
        let y = self.caret(at).cy() + lines as f32 * self.line;
        if (y < 0.0 || y > self.height) && lines.abs() == 1 {
            return at;
        }
        self.at(x, y)
    }
    /// The first and the last place in the line that `at` is in.
    pub fn ends(&self, at: usize) -> (usize, usize) {
        let y = self.caret(at).cy();
        let (a, b) = (self.at(-1e5, y), self.at(1e5, y));
        (a.min(b), a.max(b))
    }
    /// What is between two characters, a piece for each line or more.
    pub fn pieces(&self, from: usize, to: usize) -> Vec<Rect> {
        let (from, to) = (self.unit(from), self.unit(to));
        if from >= to {
            return vec![];
        }
        // Never more of them than there are signs.
        let (mut found, mut n) = (vec![DWRITE_HIT_TEST_METRICS::default(); (to - from) as usize + 1], 0);
        if unsafe { self.layout.HitTestTextRange(from, to - from, 0.0, 0.0, Some(&mut found), &mut n) }.is_err() {
            return vec![];
        }
        // An empty line shows that it belongs to it too.
        found.iter().take(n as usize).map(|m| rect(m.left, self.top(m.top, m.height), m.width.max(4.0), self.line)).collect()
    }
}

impl Painter<'_> {
    /// All of it, from the upper left corner of `a`.
    pub fn long(&self, l: &Long, a: Rect, col: Color) {
        let Some(b) = self.brush(col) else { return };
        let a = self.at(a);
        unsafe { self.dc.DrawTextLayout(v2(a.x, a.y), &l.layout, &b, D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT) }
    }
    /// One line from the left edge of `a`, whatever the language, and cut at its right one.
    pub fn mono(&self, s: &str, a: Rect, size: f32, col: Color) {
        self.plain(s, a, false, size, col, D2D1_DRAW_TEXT_OPTIONS_CLIP);
    }
    /// An emoji in the middle of `a`.
    pub fn emoji(&self, s: &str, a: Rect, size: f32, col: Color) {
        self.plain(s, a, true, size, col, D2D1_DRAW_TEXT_OPTIONS_NONE);
    }
    fn plain(&self, s: &str, a: Rect, emojis: bool, size: f32, col: Color, how: D2D1_DRAW_TEXT_OPTIONS) {
        if s.is_empty() || !self.sees(a) {
            return;
        }
        let (Some(b), Ok(f)) = (self.brush(col), self.gfx.shared.plain_format(emojis, size)) else { return };
        let text: Vec<u16> = s.encode_utf16().collect();
        unsafe { self.dc.DrawText(&text, &f, &r(self.at(a)), &b, how | D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT, DWRITE_MEASURING_MODE_NATURAL) }
    }
}

#[cfg(test)]
mod tests {
    use crate::Gfx;

    #[test]
    fn places_in_a_text_of_several_lines() {
        let sh = Gfx::fonts().unwrap();
        let text = "one two\n\nthree 😀 four\n";
        let l = sh.long(text, 14.0, 400.0, false).unwrap();
        let line = l.line;
        assert_eq!(l.height, line * 4.0, "the last line is empty and there all the same");
        // Every place is found again where its caret is.
        for i in 0..=text.chars().count() {
            let c = l.caret(i);
            assert_eq!(l.at(c.x, c.cy()), i, "{i} at {c:?}");
        }
        assert_eq!((l.caret(0).x, l.caret(8).y, l.caret(9).y), (0.0, line, line * 2.0));
        assert_eq!(l.ends(3), (0, 7));
        assert_eq!(l.ends(8), (8, 8));
        assert_eq!(l.at(1e4, 1.0), 7, "right of a line is its end");
        assert_eq!(l.at(-50.0, 1e4), text.chars().count(), "below everything is the last line");
        // Down and up again.
        let x = l.caret(3).x;
        assert_eq!((l.beside(3, x, 1), l.beside(8, x, -1), l.beside(3, x, -1)), (8, 3, 3));
        assert!((l.caret(l.beside(8, x, 1)).x - x).abs() < 5.0);
        assert_eq!(l.beside(3, x, 40), text.chars().count());
        let p = l.pieces(4, 12);
        assert_eq!(p.len(), 3, "{p:?}");
        assert!(l.pieces(3, 3).is_empty());
    }
    #[test]
    fn long_lines_are_broken_and_ends_stay_in_their_line() {
        let sh = Gfx::fonts().unwrap();
        let text = "word ".repeat(40);
        let l = sh.long(&text, 14.0, 200.0, false).unwrap();
        assert!(l.height > l.line * 3.0);
        let (a, b) = l.ends(1);
        assert_eq!(a, 0);
        assert!(b > 5 && l.caret(b).y == 0.0, "{b} is in line {}", l.caret(b).y / l.line);
        let next = l.beside(0, 0.0, 1);
        assert_eq!(l.caret(next).y, l.line);
        assert_eq!(l.caret(next).x, 0.0);
        // A word longer than a line is broken as well.
        assert!(sh.long(&"x".repeat(200), 14.0, 200.0, false).unwrap().height > l.line * 2.0);
        // An empty text has one line to begin in.
        let none = sh.long("", 14.0, 200.0, false).unwrap();
        assert_eq!((none.height, none.at(50.0, 5.0), none.caret(0).x), (none.line, 0, 0.0));
    }
    #[test]
    fn what_is_read_from_right_to_left_begins_there() {
        let sh = Gfx::fonts().unwrap();
        let l = sh.long("שלום עולם", 14.0, 300.0, true).unwrap();
        assert!(l.caret(0).x > 290.0 && l.caret(9).x < l.caret(0).x);
        assert_eq!(l.at(299.0, 5.0), 0);
    }
}
