//! Clipboard tools and screen OCR. The result belongs to one review, never to the menu or settings.
#[path = "selection.rs"]
mod select;

use super::{workspace::local, App, Do, Extra, News};
use crate::{
    jobs::Msg,
    state::{Act, Menu, State, What},
    ui::{g, Kind, Ui},
};
use smooth_compose::{Align, Bitmap, TextStyle};
use smooth_core::{
    i18n::tr,
    stash::{read_text, StashItem, StashKind},
};
use smooth_platform::{
    clipboard,
    image::{self, Pixels},
    ocr, util, vault,
};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    Screen,
    Read,
    Plain,
    Clean,
    Links,
    Rotate,
    Half,
    Gray,
}

impl Tool {
    fn label(self) -> &'static str {
        match self {
            Self::Screen => local("Text from the screen", "Texte à l’écran"),
            Self::Read => local("Review recognized text", "Relire le texte reconnu"),
            Self::Plain => local("Plain text", "Texte sans mise en forme"),
            Self::Clean => local("Clean up spacing", "Nettoyer les espaces"),
            Self::Links => local("Extract web links", "Extraire les liens web"),
            Self::Rotate => local("Rotate right 90°", "Pivoter de 90° à droite"),
            Self::Half => local("Resize to 50%", "Réduire à 50 %"),
            Self::Gray => local("Grayscale", "Niveaux de gris"),
        }
    }
}

#[derive(Clone, Debug)]
pub enum Step {
    Screen,
    Prepare(u64, Tool),
    Copy(u64),
}
fn act(s: Step) -> Act {
    Act::Extra(Do::Plus(s))
}
pub fn screen_label() -> &'static str {
    local("Quick OCR · Select an area", "OCR rapide · Sélectionner une zone")
}
pub fn screen() -> Act {
    act(Step::Screen)
}
pub fn rows(st: &State, item: &StashItem) -> Vec<(char, &'static str, Act)> {
    if st.extras.modes.private {
        return vec![];
    }
    let list: &[(char, Tool)] = match &item.kind {
        StashKind::Text(_) => &[(g::TEXT, Tool::Plain), (g::EDIT, Tool::Clean), (g::LINK, Tool::Links)],
        StashKind::Image(_) => &[(g::TEXT, Tool::Read), (g::REFRESH, Tool::Rotate), (g::PICTURE, Tool::Half), (g::PICTURE, Tool::Gray)],
        _ => &[],
    };
    list.iter().map(|&(icon, t)| (icon, t.label(), act(Step::Prepare(item.id, t)))).collect()
}

fn clean(text: &str) -> String {
    let mut out = String::new();
    let mut blank = false;
    let text = text.replace("\r\n", "\n");
    for line in text.split(['\n', '\r']) {
        let mut words = line.split_whitespace();
        let Some(first) = words.next() else {
            blank = true;
            continue;
        };
        if !out.is_empty() {
            out.push_str(if blank { "\r\n\r\n" } else { "\r\n" })
        }
        blank = false;
        out.push_str(first);
        for word in words {
            out.push(' ');
            out.push_str(word)
        }
    }
    out
}

fn links(text: &str) -> String {
    let mut found = std::collections::HashSet::new();
    let mut out = vec![];
    for token in text.split(|c: char| c.is_whitespace() || "<>\"'«»“”‘’\x60".contains(c)) {
        let Some(start) = token.match_indices("://").find_map(|(i, _)| {
            let scheme = token[..i].rsplit(|c: char| !c.is_ascii_alphanumeric()).next()?;
            (scheme.eq_ignore_ascii_case("https") || scheme.eq_ignore_ascii_case("http")).then_some(i - scheme.len())
        }) else {
            continue;
        };
        // A copied row can join several links without whitespace or punctuation.
        let mut starts = vec![start];
        for (i, _) in token.match_indices("://") {
            let scheme = [("https", 5), ("http", 4)].into_iter().find_map(|(name, len)| token.get(i.checked_sub(len)?..i).filter(|s| s.eq_ignore_ascii_case(name)).map(|_| i - len));
            // A redirect or a query can itself contain an unescaped URL.
            if let Some(next) = scheme.filter(|&next| next > start && !token[..next].ends_with(['=', '/', '?', '#', '&'])) {
                starts.push(next);
            }
        }
        for (i, &from) in starts.iter().enumerate() {
            let mut url = &token[from..starts.get(i + 1).copied().unwrap_or(token.len())];
            // Keep balanced parentheses in URLs, including wiki page names.
            let mut excess = [('(', ')'), ('[', ']'), ('{', '}')].map(|(open, close)| (close, url.matches(close).count().saturating_sub(url.matches(open).count())));
            loop {
                url = url.trim_end_matches(['.', ',', ';', ':', '!', '?', '…']);
                let Some((_, count)) = excess.iter_mut().find(|(c, n)| *n > 0 && url.ends_with(*c)) else { break };
                *count -= 1;
                url = &url[..url.len() - 1];
            }
            if smooth_core::search::as_url(url).is_some() && found.insert(url) {
                out.push(url)
            }
        }
    }
    out.join("\r\n")
}

fn transform(mut p: Pixels, t: Tool) -> Pixels {
    match t {
        Tool::Half => p.shrink((p.w / 2).max(1), (p.h / 2).max(1)),
        Tool::Gray => {
            for px in p.bgra.as_chunks_mut::<4>().0 {
                let y = (29 * px[0] as u32 + 150 * px[1] as u32 + 77 * px[2] as u32 + 128) >> 8;
                px[..3].fill(y as u8);
            }
            p
        }
        Tool::Rotate => {
            let (w, h) = (p.w as usize, p.h as usize);
            let mut bgra = vec![0; p.bgra.len()];
            for (i, pixel) in p.bgra.as_chunks::<4>().0.iter().enumerate() {
                let at = (i % w * h + (h - 1 - i / w)) * 4;
                bgra[at..at + 4].copy_from_slice(pixel);
            }
            Pixels { w: p.h, h: p.w, bgra }
        }
        _ => p,
    }
}

enum Output {
    Text(String),
    Image(Pixels, Vec<u8>, (u32, u32)),
}
struct Review {
    tool: Tool,
    clip: clipboard::Clip,
    preview: Option<std::rc::Rc<Bitmap>>,
    detail: String,
}
impl Review {
    fn new(tool: Tool, out: Output) -> Self {
        let (clip, preview, detail) = match out {
            Output::Text(t) => {
                let info = format!("{} {}", t.chars().count(), local("characters", "caractères"));
                (clipboard::Clip::Text(t), None, info)
            }
            Output::Image(p, png, (w, h)) => {
                let info = format!("{w} × {h} px");
                (clipboard::Clip::Png(png), Some(Bitmap::new(p.w, p.h, p.bgra)), info)
            }
        };
        Self { tool, clip, preview, detail }
    }
}
#[derive(Default)]
pub struct Session {
    pub turn: u64,
    pending: Option<Arc<AtomicBool>>,
    review: Option<Review>,
}
impl Session {
    pub fn clear(&mut self) {
        if let Some(flag) = self.pending.take() {
            flag.store(true, Ordering::Release)
        }
        self.review = None;
    }
    fn begin(&mut self) -> Arc<AtomicBool> {
        self.clear();
        self.turn = self.turn.wrapping_add(1);
        let cancel = Arc::new(AtomicBool::new(false));
        self.pending = Some(cancel.clone());
        cancel
    }
    fn accept(&mut self, turn: u64) -> bool {
        turn == self.turn && self.pending.take().is_some()
    }
}
pub struct ResultReady {
    turn: u64,
    tool: Tool,
    result: Result<Option<Output>, &'static str>,
}

fn prepare(tool: Tool, source: Option<StashKind>, cancel: &AtomicBool) -> Result<Option<Output>, &'static str> {
    if cancel.load(Ordering::Acquire) {
        return Ok(None);
    }
    let unavailable = tr("Not available");
    let failed = tr("Windows could not read this picture");
    let txt = match (tool, source) {
        (Tool::Plain, Some(StashKind::Text(t))) => t,
        (Tool::Clean, Some(StashKind::Text(t))) => clean(&t),
        (Tool::Links, Some(StashKind::Text(t))) => links(&t),
        (Tool::Rotate | Tool::Half | Tool::Gray, Some(StashKind::Image(path))) => {
            let bytes = vault::read(&path).map_err(|_| unavailable)?;
            if cancel.load(Ordering::Acquire) {
                return Ok(None);
            }
            let p = image::decode(&bytes, 0).map_err(|_| failed)?;
            if p.w as u64 * p.h as u64 > 24_000_000 {
                return Err(local("Picture too large", "Image trop grande"));
            }
            let p = transform(p, tool);
            if cancel.load(Ordering::Acquire) {
                return Ok(None);
            }
            let png = image::png(&p).map_err(|_| failed)?;
            // The clipboard gets the original resolution. Keep only a display-sized bitmap on the UI thread.
            let size = (p.w, p.h);
            let edge = p.w.max(p.h);
            let preview = if edge > 1200 { p.shrink(p.w * 1200 / edge, p.h * 1200 / edge) } else { p };
            return Ok(Some(Output::Image(preview, png, size)));
        }
        (Tool::Read, source @ Some(StashKind::Image(_))) | (Tool::Screen, source @ None) => {
            if !ocr::ready() {
                return Err(local("Install an OCR language in Windows", "Installez une langue OCR dans Windows"));
            }
            let lines = if let Some(StashKind::Image(path)) = source {
                ocr::read(&path)
            } else {
                let Some(p) = select::area(cancel).map_err(|_| local("Could not capture the area", "Capture de la zone impossible"))? else { return Ok(None) };
                if cancel.load(Ordering::Acquire) {
                    return Ok(None);
                }
                ocr::read_bytes(&image::png(&p).map_err(|_| failed)?)
            };
            if cancel.load(Ordering::Acquire) {
                return Ok(None);
            }
            read_text(&lines.map_err(|_| failed)?)
        }
        _ => return Err(unavailable),
    };
    if txt.is_empty() {
        return Err(match tool {
            Tool::Links => local("No HTTP or HTTPS links found", "Aucun lien HTTP ou HTTPS trouvé"),
            Tool::Clean | Tool::Plain => local("No text left", "Aucun texte restant"),
            _ => tr("No text in this picture"),
        });
    }
    Ok(Some(Output::Text(txt)))
}

impl App {
    pub fn plus_action(&mut self, s: Step) {
        if self.st.extras.modes.private {
            return;
        }
        let (tool, source) = match s {
            Step::Copy(turn) => {
                if self.panel() != Some(&What::Extra(Extra::Review)) || self.st.extras.plus.turn != turn {
                    return;
                }
                let Some(r) = &self.st.extras.plus.review else { return };
                if !self.run.hands_off && !clipboard::write(self.link_host(), &r.clip) {
                    return self.say(local("Could not copy", "Copie impossible"), "");
                }
                if let clipboard::Clip::Text(t) = &r.clip {
                    if self.remembers(t) {
                        self.keep(StashKind::Text(t.clone()));
                    }
                }
                self.close(true);
                return self.say(tr("Copied"), "");
            }
            Step::Screen if self.run.hands_off => return,
            Step::Screen => (Tool::Screen, None),
            Step::Prepare(id, tool) => {
                let Some(item) = self.st.stash.get(id) else { return };
                (tool, Some(item.kind.clone()))
            }
        };
        self.close(false);
        let cancel = self.st.extras.plus.begin();
        let turn = self.st.extras.plus.turn;
        let link = self.link.clone();
        util::thread("clipboard plus", move || {
            let result = prepare(tool, source, &cancel);
            if !cancel.load(Ordering::Acquire) {
                link.send(Msg::Extra(News::Review(ResultReady { turn, tool, result })));
            }
        })
    }
    pub fn review_ready(&mut self, r: ResultReady) {
        if self.st.extras.modes.private || !self.st.extras.plus.accept(r.turn) {
            return;
        }
        match r.result {
            Ok(Some(out)) => {
                self.st.extras.plus.review = Some(Review::new(r.tool, out));
                self.open(What::Extra(Extra::Review), None, None);
            }
            Ok(None) => (),
            Err(message) => self.say(r.tool.label(), message),
        }
    }
}

pub fn title(st: &State) -> &'static str {
    st.extras.plus.review.as_ref().map_or("Clipboard Plus", |r| r.tool.label())
}
pub fn draw(ui: &mut Ui) {
    let st = ui.st;
    let Some(r) = &st.extras.plus.review else { return };
    let mut a = ui.p.area().inset(20.0, 18.0);
    let mut head = a.cut_top(34.0);
    ui.icon_button(head.cut_right(34.0), g::CLOSE, tr("Close"), Act::Close);
    ui.text(r.tool.label(), head, 19.0, 600, ui.c.text);
    a.cut_top(12.0);
    let mut bottom = a.cut_bottom(38.0);
    ui.button(bottom.cut_right(128.0), Some(g::COPY), tr("Copy"), Kind::Primary, act(Step::Copy(st.extras.plus.turn)));
    if r.tool == Tool::Screen {
        bottom.cut_right(10.0);
        ui.button(bottom.cut_right(132.0), None, local("Try again", "Recommencer"), Kind::Normal, screen());
    }
    ui.text(&r.detail, bottom, 12.5, 400, ui.c.dim);
    a.cut_bottom(16.0);
    ui.plate(a, 12.0, ui.c.well);
    let area = a.inset(14.0, 12.0);
    if let Some(b) = &r.preview {
        let k = (area.w / b.w as f32).min(area.h / b.h as f32).min(1.0);
        ui.p.image(b, area.center(b.w as f32 * k, b.h as f32 * k), 4.0, 1.0);
    } else if let clipboard::Clip::Text(t) = &r.clip {
        let mut h = 0.0;
        ui.p.verbatim(|| h = ui.p.height(t, 15.0, 400, area.w));
        ui.out.body = Some((area, area.h.max(h + 4.0)));
    }
}
pub fn body(ui: &mut Ui) {
    let Some(r) = &ui.st.extras.plus.review else { return };
    if let clipboard::Clip::Text(t) = &r.clip {
        ui.p.verbatim(|| ui.p.text(t, ui.p.area(), TextStyle { size: 15.0, weight: 400, align: Align::Left, color: ui.c.text, wrap: true }));
    }
}

pub fn pose(st: &mut State, name: &str) -> What {
    if matches!(name, "plus-gray" | "plus-links") {
        let (tool, source) = if name == "plus-gray" {
            (Tool::Gray, StashKind::Image(r"C:\Windows\Web\Wallpaper\Windows\img0.jpg".into()))
        } else {
            (
                Tool::Links,
                StashKind::Text(
                    local(
                        "Opaline (https://example.org/atelier), https://example.org/notes?id=12 and https://example.org/atelier",
                        "Opaline (https://example.org/atelier), https://example.org/notes?id=12 et https://example.org/atelier",
                    )
                    .into(),
                ),
            )
        };
        if let Ok(Some(out)) = prepare(tool, Some(source), &AtomicBool::new(false)) {
            st.extras.plus.review = Some(Review::new(tool, out));
            return What::Extra(Extra::Review);
        }
    }
    if name == "ocr" {
        st.extras.plus.review = Some(Review::new(
            Tool::Screen,
            Output::Text(
                local(
                    "Opaline workshop\r\nThursday, January 14 at 10:30 AM\r\n\r\nAgenda\r\n• Check the contrast on the bar\r\n• Test shortcuts on two monitors",
                    "Atelier Opaline\r\nJeudi 14 janvier à 10 h 30\r\n\r\nOrdre du jour\r\n• Vérifier les contrastes de la barre\r\n• Tester les raccourcis sur deux écrans",
                )
                .into(),
            ),
        ));
        return What::Extra(Extra::Review);
    }
    let kind = if name == "plus-image" { StashKind::Image("demo.png".into()) } else { StashKind::Text(local("Workshop https://example.org", "Atelier https://example.org").into()) };
    st.stash.push(kind, 0, None);
    What::Menu(Menu::Stash(st.stash.items[0].id))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn clean_retains_paragraphs_and_line_boundaries() {
        assert_eq!(clean("\t Un   deux \r\n trois\t!\r\n\r\n\n quatrième\u{a0}ligne \n"), "Un deux\r\ntrois !\r\n\r\nquatrième ligne");
        assert_eq!(clean("a\rb\nc"), "a\r\nb\r\nc");
        assert!(clean("   \r\n\t").is_empty());
    }
    #[test]
    fn links_keep_order_balanced_brackets_and_queries() {
        let s = "Voir (https://ex.org/a_(b)), <HTTP://site/?q=1&n=2> et https://ex.org/a_(b).\nhttps://[::1]:443/…";
        assert_eq!(links(s), "https://ex.org/a_(b)\r\nHTTP://site/?q=1&n=2\r\nhttps://[::1]:443/");
        assert!(links("ftp://example.org badhttps://fake https:///x http://?x").is_empty());
    }
    #[test]
    fn adjacent_links_are_extracted_separately() {
        let redirect = "https://one.example/go?url=https://two.example/b&q=3";
        assert_eq!(links(redirect), redirect);
        assert_eq!(links("https://one.example/ahttps://two.example/b,HTTP://three.example/c"), "https://one.example/a\r\nhttps://two.example/b\r\nHTTP://three.example/c");
    }
    #[test]
    fn plain_text_is_verbatim_and_empty_results_do_not_copy() {
        let example = "   €\t😃 \r\n";
        let convert = |tool| prepare(tool, Some(StashKind::Text(example.into())), &AtomicBool::new(false));
        assert!(matches!(convert(Tool::Plain),Ok(Some(Output::Text(t))) if t==example));
        assert!(convert(Tool::Links).is_err());
        assert!(convert(Tool::Rotate).is_err());
    }
    #[test]
    fn image_turn_preserves_alpha_and_pixel_order() {
        let p = Pixels { w: 3, h: 2, bgra: (1..=6).flat_map(|x| [x, 0, 0, x]).collect() };
        let mut next = transform(p.clone(), Tool::Rotate);
        assert_eq!((next.w, next.h), (2, 3));
        assert_eq!(next.bgra.as_chunks::<4>().0.iter().map(|p| p[3]).collect::<Vec<_>>(), [4, 1, 5, 2, 6, 3]);
        for _ in 0..3 {
            next = transform(next, Tool::Rotate)
        }
        assert_eq!(p, next);
    }
    #[test]
    fn grayscale_and_half_size_keep_premultiplied_channels() {
        let p = Pixels { w: 2, h: 1, bgra: vec![0, 0, 128, 128, 0, 0, 0, 0] };
        assert_eq!(transform(p.clone(), Tool::Gray).bgra, [39, 39, 39, 128, 0, 0, 0, 0]);
        assert_eq!(transform(p, Tool::Half), Pixels { w: 1, h: 1, bgra: vec![0, 0, 64, 64] });
    }
    #[test]
    fn new_selection_or_privacy_discards_late_results() {
        let mut s = Session::default();
        let first = s.begin();
        let turn = s.turn;
        let second = s.begin();
        assert!(first.load(Ordering::Acquire) && !s.accept(turn));
        assert!(s.accept(s.turn) && !s.accept(s.turn));
        assert!(!second.load(Ordering::Acquire));
        let pending = s.begin();
        s.clear();
        assert!(pending.load(Ordering::Acquire) && !s.accept(s.turn));
    }
    #[test]
    fn cancelled_work_does_not_read_an_image() {
        let cancelled = AtomicBool::new(true);
        assert!(matches!(prepare(Tool::Rotate, Some(StashKind::Image("absent.png".into())), &cancelled), Ok(None)));
        assert!(matches!(prepare(Tool::Screen, None, &cancelled), Ok(None)));
    }
    #[test]
    fn image_review_encodes_a_new_png_without_changing_the_source() {
        use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};
        unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).ok().unwrap() }
        let p = Pixels { w: 2, h: 1, bgra: vec![0, 0, 128, 128, 0, 0, 0, 0] };
        let original = image::png(&p).unwrap();
        let path = std::env::temp_dir().join(format!("smooth-plus-{}-{}.png", std::process::id(), util::now()));
        std::fs::write(&path, &original).unwrap();
        let result = prepare(Tool::Rotate, Some(StashKind::Image(path.to_string_lossy().into())), &AtomicBool::new(false));
        let unchanged = std::fs::read(&path);
        std::fs::remove_file(path).unwrap();
        assert_eq!(unchanged.unwrap(), original);
        let Output::Image(preview, png, (1, 2)) = result.unwrap().unwrap() else { panic!("missing image") };
        let decoded = image::decode(&png, 0).unwrap();
        assert_eq!(decoded, preview);
        assert_eq!(decoded, transform(p, Tool::Rotate));
        unsafe { CoUninitialize() }
    }
    #[test]
    fn privacy_and_one_time_codes_do_not_offer_tools() {
        let mut st = crate::ui::tests::state();
        pose(&mut st, "plus-text");
        assert_eq!(rows(&st, &st.stash.items[0]).len(), 3);
        st.extras.modes.private = true;
        assert!(rows(&st, &st.stash.items[0]).is_empty());
        assert!(crate::views::sensitive(&What::Extra(Extra::Review)));
        st.extras.modes.private = false;
        st.stash.items[0].kind = StashKind::Code { code: "0000".into(), from: String::new() };
        assert!(rows(&st, &st.stash.items[0]).is_empty());
    }
}
