//! The settings come back as they were left: the page, how far down it was, and what was looked for.
use super::{Beat, News};
use crate::app::{App, Tick};
use crate::jobs::Msg;
use crate::state::{Field, Page, State, What};
use smooth_core::edit::TextBox;
use smooth_extras::sound::hotkeys::Hotkeys;
use std::time::{Duration, Instant};
use windows::Win32::UI::Input::KeyboardAndMouse::{MOD_ALT, MOD_NOREPEAT, VK_Z};

/// Who comes much later wants something else.
const LONG: Duration = Duration::from_secs(30 * 60);
/// So long Alt + Z is ours. Other programs have a use for it as well.
const KEY: u64 = 120_000;

/// How the settings were left. A part of the state.
pub struct Left {
    page: Page,
    down: f32,
    find: String,
    when: Instant,
}
#[derive(Default)]
pub struct Own {
    key: Option<Hotkeys>,
    /// What is still to be written into the field for looking.
    find: Option<String>,
}

/// How far down a page of the settings begins that is only just opened.
pub fn down(st: &State, w: &What) -> Option<f32> {
    let l = st.extras.left.as_ref()?;
    (*w == What::Settings(l.page) && l.when.elapsed() < LONG && l.down > 0.0).then_some(l.down)
}
/// The page to open for `what`.
fn page(left: Option<&Left>, what: What) -> What {
    match left {
        Some(l) if what == What::Settings(Page::General) && l.when.elapsed() < LONG => What::Settings(l.page),
        _ => what,
    }
}

impl App {
    /// Something else is about to be there, or nothing. Says what is to be opened.
    pub fn back(&mut self, what: What) -> What {
        if matches!(self.panel(), Some(What::Settings(_))) {
            if !matches!(what, What::Settings(_)) {
                self.settings_left();
            }
            return what;
        }
        let what = page(self.st.extras.left.as_ref(), what);
        if matches!(what, What::Settings(_)) {
            self.extras.back.key = None;
            let l = self.st.extras.left.as_ref();
            self.extras.back.find = l.filter(|l| what == What::Settings(l.page) && l.when.elapsed() < LONG && !l.find.is_empty()).map(|l| l.find.clone());
        }
        what
    }
    /// After the fields were made empty.
    pub fn find_again(&mut self) {
        if let Some(t) = self.extras.back.find.take() {
            self.st.drafts.insert(Field::Find, TextBox::new(&t));
        }
    }
    pub fn settings_left(&mut self) {
        let Some(p) = self.shown.panel.as_ref() else { return };
        let (What::Settings(page), monitor) = (&p.what, p.monitor) else { return };
        let page = *page;
        let down = self.screen(monitor).and_then(|s| s.surface(crate::overlay::Slot::Sheet)).map_or(0.0, |s| s.scrolled());
        let find = self.st.drafts.get(&Field::Find).map_or(String::new(), |t| t.text.clone());
        self.st.extras.left = Some(Left { page, down, find, when: Instant::now() });
        if self.st.cfg.extras.back_key && !self.run.trial && !self.run.hands_off {
            let post = self.link.post(|_| Msg::Extra(News::Back));
            self.extras.back.key = Hotkeys::of(vec![(MOD_ALT | MOD_NOREPEAT, VK_Z)], post);
            self.later(Tick::Extra(Beat::Back), KEY as _);
        }
    }
    pub fn settings_back(&mut self) {
        self.open(What::Settings(Page::General), None, None);
    }
    pub fn back_key_over(&mut self) {
        self.extras.back.key = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_settings_open_where_they_were_left() {
        let l = Left { page: Page::Extras, down: 300.0, find: String::new(), when: Instant::now() };
        assert_eq!(page(Some(&l), What::Settings(Page::General)), What::Settings(Page::Extras));
        // Whoever asks for a page gets that one.
        assert_eq!(page(Some(&l), What::Settings(Page::Look)), What::Settings(Page::Look));
        assert_eq!(page(Some(&l), What::Home), What::Home);
        assert_eq!(page(None, What::Settings(Page::General)), What::Settings(Page::General));
        let mut st = State::new(Default::default(), smooth_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None });
        st.extras.left = Some(l);
        assert_eq!(down(&st, &What::Settings(Page::Extras)), Some(300.0));
        assert_eq!(down(&st, &What::Settings(Page::Look)), None);
    }
}
