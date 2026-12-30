//! Notes, on a page of the home panel: all of them with a line below to write a short one, or one of them to write on.
use super::{Beat, Do, Text};
use crate::app::{App, Tick};
use crate::overlay::Slot;
use crate::state::{Act, Field, State, Tab};
use crate::ui::{g, Kind, Role, Ui};
use crate::views::{ago, topic};
use crate::win;
use smooth_compose::painter::{Long, Shared};
use smooth_compose::reading::starts_rtl;
use smooth_core::edit::TextBox;
use smooth_core::{rect, Rect};
use smooth_extras::lang::xt;
use smooth_extras::notes::{self, History, Note};
use smooth_platform::util;
use windows::Win32::UI::Input::KeyboardAndMouse::*;

const ROW: f32 = 46.0;
/// The line above a note, and what is around its text.
const HEAD: f32 = 32.0;
const SIDE: f32 = 12.0;
const TOP: f32 = 8.0;
/// Its letters.
const SIZE: f32 = 13.5;
/// Left free at the end of a line, for the caret.
const END: f32 = 3.0;
/// So long it can be said that a note is really to go, in milliseconds.
const ASKS: u64 = 4000;

/// The line for a new note, and the note that is written on.
const JOT: Field = Field::Extra(Text::Jot);
const NOTE: Field = Field::Extra(Text::Note);

#[derive(Clone, Copy, Debug)]
pub enum Step {
    /// To a new one, with what is in the line below already.
    New,
    Open(u64),
    /// Back to all of them.
    All,
    Copy(u64),
    /// Asks first.
    Delete(u64),
}

/// The notes, as they are shown. A part of the state.
#[derive(Default)]
pub struct Pad {
    pub notes: Vec<Note>,
    /// The one that is written on.
    open: Option<u64>,
    /// The one that goes when it is clicked once more.
    asks: Option<u64>,
}
impl Pad {
    fn note(&self) -> Option<&Note> {
        self.notes.iter().find(|n| Some(n.id) == self.open)
    }
}
#[derive(Default)]
pub struct Own {
    history: Option<History>,
    /// How far from the left the caret was when it began to go up or down.
    x: Option<f32>,
    pub changed: bool,
}

/// How high the list of the panel has to be, see `views::home`. Whoever writes needs all there is.
pub fn needs(st: &State) -> f32 {
    let pad = &st.extras.pad;
    match () {
        _ if !st.cfg.extras.notes => 0.0,
        _ if pad.note().is_some() => 1e4,
        _ => pad.notes.len() as f32 * ROW + 42.0,
    }
}
/// For `views::key`: a note is another list than all of them.
pub fn key(st: &State) -> String {
    st.extras.pad.open.filter(|_| st.tab == Tab::Pad).map_or(String::new(), |id| id.to_string())
}
/// Where letters go that are typed while nothing has the caret.
pub fn field(st: &State) -> Option<Field> {
    (st.tab == Tab::Pad && st.cfg.extras.notes).then(|| if st.extras.pad.note().is_some() { NOTE } else { JOT })
}

fn act(s: Step) -> Act {
    Act::Extra(Do::Pad(s))
}
pub fn draw(ui: &mut Ui, mut a: Rect) {
    let pad = &ui.st.extras.pad;
    if let Some(n) = pad.note() {
        return page(ui, n, a);
    }
    let mut foot = a.cut_bottom(36.0);
    a.cut_bottom(6.0);
    ui.icon_button(foot.cut_right(36.0).center(32.0, 32.0), g::EDIT, xt("Write a long note"), act(Step::New));
    foot.cut_right(4.0);
    ui.field(foot, JOT, xt("Write a note"), Some(g::ADD), 13.0);
    if pad.notes.is_empty() {
        ui.empty(a, g::EDIT, xt("No notes yet"), xt("They stay on this computer"));
    } else {
        ui.out.body = Some((a, pad.notes.len() as f32 * ROW));
    }
}
/// The sign to delete one, or the question whether that is meant.
fn bin(ui: &mut Ui, n: &Note, a: &mut Rect) {
    if ui.st.extras.pad.asks == Some(n.id) {
        let name = xt("Delete");
        let w = ui.p.measure(name, 13.0, 600) + 24.0;
        ui.button(a.cut_right(w).center(w, 26.0), None, name, Kind::Primary, act(Step::Delete(n.id)));
    } else {
        ui.icon_button(a.cut_right(30.0).center(28.0, 28.0), g::DELETE, xt("Delete"), act(Step::Delete(n.id)));
    }
}
fn page(ui: &mut Ui, n: &Note, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    let mut head = a.cut_top(HEAD);
    a.cut_top(4.0);
    ui.icon_button(head.cut_left(30.0).center(28.0, 28.0), g::BACK, xt("All notes"), act(Step::All));
    head.cut_left(6.0);
    if !n.blank() {
        bin(ui, n, &mut head);
        head.cut_right(2.0);
        ui.icon_button(head.cut_right(30.0).center(28.0, 28.0), g::COPY, xt("Copy"), act(Step::Copy(n.id)));
        ui.text(&ago(st, n.at), head, 12.0, 400, c.faint);
    }
    let on = st.field == Some(NOTE);
    ui.plate(a, 14.0, if on { c.raised } else { c.well });
    let s = ui.spot(a, xt("Note"), 14.0, Act::Field(NOTE));
    (s.role, s.glow) = (Role::Field, None);
    let r = a.inset(SIDE, TOP);
    let h = shown(st, ui.p.shared(), r.w).map_or(0.0, |l| l.height);
    ui.out.body = Some((r, h.max(r.h)));
}
/// What is written, laid out for a page that wide.
fn shown(st: &State, sh: &Shared, w: f32) -> Option<Long> {
    let t = st.drafts.get(&NOTE)?;
    let text = if st.field == Some(NOTE) { t.display_text() } else { t.text.clone() };
    sh.long(&text, SIZE, w - END, reads_left(st, &text))
}
fn reads_left(st: &State, text: &str) -> bool {
    if text.trim().is_empty() {
        st.rtl
    } else {
        starts_rtl(text)
    }
}

pub fn body(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let pad = &st.extras.pad;
    let mut a = ui.p.area();
    if pad.note().is_some() {
        return writing(ui, a);
    }
    for n in &pad.notes {
        let mut r = a.cut_top(ROW);
        let hit = rect(r.x, r.y + 1.0, r.w, ROW - 2.0);
        ui.spot(hit, n.title(), 12.0, act(Step::Open(n.id)));
        r.cut_left(10.0);
        bin(ui, n, &mut r);
        ui.icon_button(r.cut_right(30.0).center(28.0, 28.0), g::COPY, xt("Copy"), act(Step::Copy(n.id)));
        let when = ago(st, n.at);
        let w = ui.p.measure(&when, 11.5, 400) + 4.0;
        ui.right(&when, r.cut_right(w), 11.5, 400, c.faint);
        r.cut_right(8.0);
        let rest = n.rest();
        ui.p.verbatim(|| {
            if rest.is_empty() {
                ui.text(n.title(), r, 13.0, 400, c.text);
            } else {
                ui.text(n.title(), rect(r.x, r.y + 5.0, r.w, 20.0), 13.0, 600, c.text);
                ui.text(&rest, rect(r.x, r.y + 23.0, r.w, 17.0), 12.0, 400, c.dim);
            }
        });
    }
}
fn writing(ui: &mut Ui, a: Rect) {
    let (st, c) = (ui.st, ui.c);
    let (Some(t), Some(l)) = (st.drafts.get(&NOTE), shown(st, ui.p.shared(), a.w)) else { return };
    let on = st.field == Some(NOTE);
    let s = ui.spot(a, xt("Note"), 0.0, Act::Field(NOTE));
    (s.role, s.glow) = (Role::Field, None);
    // What is laid out counts from the left, also where everything else is turned around.
    let mirrored = ui.p.mirrored();
    let real = |r: Rect| if mirrored { r.mirror(a.w) } else { r };
    if t.text.is_empty() && !t.composing() {
        ui.text(xt("Write something"), rect(a.x, a.y, a.w, 21.0), SIZE, 400, c.faint);
    }
    let preedit = on.then(|| t.preedit_range()).flatten();
    if on && preedit.is_none() {
        let (from, to) = t.selection();
        for r in l.pieces(from, to) {
            ui.p.fill(real(r), 3.0, c.accent.alpha(0.35));
        }
    }
    ui.p.long(&l, a, c.text);
    for r in preedit.map(|(from, to)| l.pieces(from, to)).unwrap_or_default() {
        ui.p.fill(real(rect(r.x, r.bottom() - 2.5, r.w, 1.5)), 0.75, c.accent.alpha(0.85));
    }
    ui.out.edits.push((NOTE, a, SIZE));
    if on {
        let r = l.caret(t.display_caret());
        ui.out.caret = Some(real(rect(r.x, r.y + 1.0, r.w, r.h - 2.0)));
    }
}

fn page_of(text: &str) -> TextBox {
    TextBox { lines: true, ..TextBox::new(text) }
}

impl App {
    /// Put what is written on into the notes, and the notes in order.
    fn leave_note(&mut self) {
        if self.st.field == Some(NOTE) {
            self.set_field(None);
        }
        let pad = &mut self.st.extras.pad;
        if pad.open.take().is_some() {
            notes::tidy(&mut pad.notes);
            self.st.drafts.remove(&NOTE);
            self.extras.pad.history = None;
            self.dirty |= topic::VIEW;
        }
    }
    /// After every painting: a note that was only begun does not stay once the panel is gone.
    pub fn mind_pad(&mut self) {
        let pad = &self.st.extras.pad;
        if pad.note().is_some_and(Note::blank) && field(&self.st).filter(|_| self.panel() == Some(&crate::state::What::Home)).is_none() {
            self.leave_note();
        }
    }
    fn notes_changed(&mut self) {
        self.extras.pad.changed = true;
        self.after(Tick::Extra(Beat::Keep), 800);
        self.dirty |= topic::VIEW;
    }
    fn open_note(&mut self, id: u64) {
        let pad = &mut self.st.extras.pad;
        (pad.open, pad.asks) = (Some(id), None);
        let Some(text) = pad.note().map(|n| n.text.clone()) else { return };
        self.extras.pad.history = Some(History::new(&text));
        self.set_field(None);
        self.st.drafts.insert(NOTE, page_of(&text));
        self.set_field(Some(NOTE));
        self.reveal = true;
        self.dirty |= topic::VIEW;
    }
    pub fn pad_step(&mut self, s: Step) {
        match s {
            Step::New => {
                let text = self.st.drafts.remove(&JOT).map_or(String::new(), |t| t.text.trim().to_string());
                let id = notes::add(&mut self.st.extras.pad.notes, &text, util::now());
                if !text.is_empty() {
                    self.notes_changed();
                }
                self.open_note(id);
            }
            Step::Open(id) => self.open_note(id),
            Step::All => self.leave_note(),
            Step::Copy(id) => {
                let Some(text) = self.st.extras.pad.notes.iter().find(|n| n.id == id).map(|n| n.text.clone()) else { return };
                if self.copy(&text) {
                    self.say(xt("Copied"), "");
                }
            }
            Step::Delete(id) if self.st.extras.pad.asks == Some(id) => {
                self.leave_note();
                self.st.extras.pad.asks = None;
                self.st.extras.pad.notes.retain(|n| n.id != id);
                self.notes_changed();
            }
            Step::Delete(id) => {
                self.st.extras.pad.asks = Some(id);
                self.later(Tick::Extra(Beat::Asks), ASKS);
                self.dirty |= topic::VIEW;
            }
        }
    }
    /// Nobody said that it is meant.
    pub fn pad_kept(&mut self) {
        if self.st.extras.pad.asks.take().is_some() {
            self.dirty |= topic::VIEW;
        }
    }
    /// Enter in the line for a short one.
    pub fn jot(&mut self, text: &str) {
        if !text.is_empty() {
            notes::add(&mut self.st.extras.pad.notes, text, util::now());
            self.st.drafts.insert(JOT, TextBox::default());
            self.notes_changed();
            self.dirty |= topic::EDIT;
        }
    }
    /// Something else is written in the note.
    pub fn note_edited(&mut self) {
        let Some(t) = self.st.drafts.get(&NOTE) else { return };
        if let Some(h) = &mut self.extras.pad.history {
            h.changed(&t.text, t.caret);
        }
        self.keep_note();
    }
    fn keep_note(&mut self) {
        let (Some(t), pad) = (self.st.drafts.get(&NOTE), &mut self.st.extras.pad) else { return };
        if let Some(n) = pad.notes.iter_mut().find(|n| Some(n.id) == pad.open) {
            (n.text, n.at) = (t.text.clone(), util::now());
        }
        self.extras.pad.x = None;
        self.reveal = true;
        self.notes_changed();
    }
    /// The note as it is laid out on the screen, and where that is.
    fn note_lines(&self, n: usize, slot: Slot) -> Option<(Long, Rect)> {
        let s = self.screens[n].surface(slot)?;
        let (r, size) = s.page.edit(NOTE)?;
        let text = &self.st.drafts.get(&NOTE)?.text;
        Some((self.gfx.shared.long(text, size, r.w - END, reads_left(&self.st, text))?, r.offset(s.rect.x, s.rect.y)))
    }
    /// The mouse is in a field. Says whether that was the note: there it also matters how far down.
    pub fn place_in_note(&mut self, n: usize, slot: Slot, f: Field, select: bool) -> bool {
        if f != NOTE {
            return false;
        }
        if let Some((l, r)) = self.note_lines(n, slot) {
            let (x, y) = self.screens[n].desktop_point(self.last.0, self.last.1);
            if let Some(t) = self.st.drafts.get_mut(&NOTE) {
                t.place(l.at(x - r.x, y - r.y), select);
            }
            self.extras.pad.x = None;
            self.reveal = select;
            self.dirty |= topic::EDIT;
        }
        true
    }
    /// The keys that mean something else on a page than in a line. `None`: this is none of them.
    pub fn pad_key(&mut self, k: VIRTUAL_KEY, ctrl: bool) -> Option<bool> {
        if self.st.field != Some(NOTE) || self.focus.is_some() || self.shown.menu.is_some() {
            return None;
        }
        let shift = win::held(VK_SHIFT);
        let x = self.extras.pad.x.take();
        self.reveal = true;
        match k {
            VK_RETURN => {
                self.st.drafts.get_mut(&NOTE)?.insert("\n");
                self.dirty |= topic::EDIT;
                self.note_edited();
            }
            VK_UP | VK_DOWN | VK_PRIOR | VK_NEXT | VK_HOME | VK_END if !ctrl => {
                let (n, slot) = self.front()?;
                let (l, _) = self.note_lines(n, slot)?;
                let t = self.st.drafts.get_mut(&NOTE)?;
                let x = x.unwrap_or_else(|| l.caret(t.caret).x);
                let to = match k {
                    VK_HOME => l.ends(t.caret).0,
                    VK_END => l.ends(t.caret).1,
                    _ => {
                        self.extras.pad.x = Some(x);
                        l.beside(t.caret, x, [(VK_UP, -1), (VK_DOWN, 1), (VK_PRIOR, -10), (VK_NEXT, 10)].into_iter().find(|w| w.0 == k)?.1)
                    }
                };
                t.place(to, shift);
                self.dirty |= topic::EDIT;
            }
            VK_Z | VK_Y if ctrl => {
                let back = k == VK_Z && !shift;
                let (text, caret) = self.extras.pad.history.as_mut()?.go(back).cloned()?;
                let mut t = page_of(&text);
                t.place(caret, false);
                self.st.drafts.insert(NOTE, t);
                self.dirty |= topic::EDIT;
                self.keep_note();
            }
            _ => return None,
        }
        Some(true)
    }
}

/// For pictures of the interface: `notes`, or `note` for one of them.
pub fn show(st: &mut State, one: bool) {
    let now = util::now();
    let pad = &mut st.extras.pad;
    pad.notes.clear();
    for (text, ago) in [
        ("Wifi des invités\nRéseau : Maison\nMot de passe : sur la box", 400_000),
        ("Penser à rappeler le garage", 90_000),
        ("Courses\npommes, pain, café\nlessive\npiles AA pour la télécommande", 4000),
        ("Idées pour le salon\n\n- déplacer la lampe près de la fenêtre, celle qui éclaire trop fort le soir\n- un tapis plus petit\n- trouver un cadre pour la photo de la plage 🏖️\n\nDemander à Léa ce qu'elle en pense.", 60),
    ] {
        notes::add(&mut pad.notes, text, now - ago);
    }
    st.tab = Tab::Pad;
    if one {
        let n = &pad.notes[0];
        pad.open = Some(n.id);
        st.drafts.insert(NOTE, page_of(&n.text));
        st.field = Some(NOTE);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::What;
    use crate::ui::tests::{screen, state, Easel};
    use crate::views;

    #[test]
    fn notes_have_a_page_in_the_home_panel() {
        let easel = Easel::new();
        let (ctx, mut st) = (screen(1080.0), state());
        let acts = |st: &State| {
            let size = views::size(st, &smooth_compose::Gfx::fonts().unwrap(), ctx, &What::Home);
            let mut out = easel.draw(st, ctx, size, |ui| views::draw(ui, &What::Home));
            if let Some((r, h)) = out.body {
                out.spots.extend(easel.draw(st, ctx, (r.w, h), |ui| views::body(ui, &What::Home)).spots);
            }
            (size.1, out)
        };
        let steps = |out: &crate::ui::Out| {
            out.spots.iter().fold((0, 0, 0), |(open, gone, back), s| match s.act {
                Act::Extra(Do::Pad(Step::Open(_))) => (open + 1, gone, back),
                Act::Extra(Do::Pad(Step::Delete(_))) => (open, gone + 1, back),
                Act::Extra(Do::Pad(Step::All)) => (open, gone, back + 1),
                _ => (open, gone, back),
            })
        };
        st.tab = Tab::Pad;
        let (low, out) = acts(&st);
        assert_eq!(steps(&out), (0, 0, 0));
        assert!(out.spots.iter().any(|s| matches!(s.act, Act::Field(JOT))));
        show(&mut st, false);
        assert_eq!(steps(&acts(&st).1), (4, 4, 0));
        let list = views::key(&st, &What::Home, 0);
        show(&mut st, true);
        let (high, out) = acts(&st);
        assert_eq!(steps(&out), (0, 1, 1));
        assert!(high > low, "{high} {low}");
        assert_eq!(views::change(&list, &views::key(&st, &What::Home, 0)), views::Change::Content, "it begins at its top");
        // Without them there is no page, whatever was chosen before.
        st.cfg.extras.notes = false;
        assert!(acts(&st).1.spots.iter().all(|s| !matches!(s.act, Act::Tab(Tab::Pad) | Act::Field(NOTE | JOT) | Act::Extra(_))));
        assert_eq!(field(&st), None);
    }
    #[test]
    fn whoever_writes_sees_where() {
        let easel = Easel::new();
        let (ctx, mut st) = (screen(1080.0), state());
        show(&mut st, true);
        let seen = |st: &State| easel.draw(st, ctx, (396.0, 600.0), body);
        let end = seen(&st).caret.unwrap();
        st.drafts.get_mut(&NOTE).unwrap().place(0, false);
        let top = seen(&st).caret.unwrap();
        assert!(top.y < 5.0 && top.x == 0.0 && end.y > top.y + 100.0, "{top:?} {end:?}");
        // From right to left the page begins on the other side.
        st.rtl = true;
        st.drafts.insert(NOTE, page_of(""));
        assert!(seen(&st).caret.unwrap().x > 380.0);
        st.field = None;
        assert!(seen(&st).caret.is_none());
    }
}
