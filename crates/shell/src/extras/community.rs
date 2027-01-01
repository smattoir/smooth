//! A moderated list of scene codes, read only on request. No profile upload.
use smooth_extras::kept::Scene;
use std::sync::LazyLock;

const LIMIT: usize = 16 * 1024;
const INCLUDED: &str = include_str!("../../res/community-v1.tsv");
// A damaged bundled file must not prevent Opaline from opening. The test below
// still makes that packaging error visible before release.
static STARTER: LazyLock<Vec<Entry>> = LazyLock::new(|| parse(INCLUDED).unwrap_or_default());

pub struct Entry {
    pub title: String,
    pub author: String,
    pub scene: Scene,
}

fn label(text: &str, max: usize) -> Option<String> {
    let text = text.trim();
    (!text.is_empty() && text.chars().count() <= max && text.chars().all(|c| c.is_alphanumeric() || " -_’'.".contains(c))).then(|| text.to_owned())
}

pub(super) fn parse(text: &str) -> Option<Vec<Entry>> {
    if text.len() > LIMIT {
        return None;
    }
    let mut list = Vec::<Entry>::new();
    for line in text.lines() {
        // Only LF and CRLF delimit rows. Other controls can disappear in
        // trim() or be mistaken for line breaks by publication tooling.
        if line.chars().any(|c| c.is_control() && c != '\t' || matches!(c, '\u{2028}' | '\u{2029}')) {
            return None;
        }
        let mut fields = line.split('\t');
        let title = label(fields.next()?, 14)?;
        let author = label(fields.next()?, 28)?;
        let scene = Scene::read(fields.next()?)?;
        if fields.next().is_some() || list.len() >= 32 || list.iter().any(|e| e.title == title || e.scene == scene) {
            return None;
        }
        list.push(Entry { title, author, scene });
    }
    (!list.is_empty()).then_some(list)
}

fn source_url() -> String {
    format!("https://raw.githubusercontent.com/{}/main/crates/shell/res/community-v1.tsv", smooth_core::release::REPO)
}

pub fn fetch() -> Option<Vec<Entry>> {
    let data = smooth_platform::web::fetch(&source_url(), LIMIT, |_| {}).ok()?;
    parse(std::str::from_utf8(&data).ok()?)
}

#[derive(Default)]
pub struct Catalog {
    online: Option<Vec<Entry>>,
    pub busy: bool,
}
impl Catalog {
    pub fn entries(&self) -> &[Entry] {
        self.online.as_deref().unwrap_or(&STARTER)
    }
    pub fn updated(&self) -> bool {
        self.online.is_some()
    }
    pub fn replace(&mut self, list: Option<Vec<Entry>>, selection: &mut u8) -> bool {
        let Some(list) = list else { return false };
        let old = self.entries().get(*selection as usize);
        *selection = old.and_then(|e| list.iter().position(|v| v.scene == e.scene)).unwrap_or(0) as u8;
        self.online = Some(list);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bundled_tsv_is_valid() {
        assert_eq!(parse(INCLUDED).map(|entries| entries.len()), Some(8));
        assert_eq!(smooth_core::release::REPO, "smattoir/smooth");
        assert_eq!(source_url(), "https://raw.githubusercontent.com/smattoir/smooth/main/crates/shell/res/community-v1.tsv");
    }
    #[test]
    fn line_endings_and_malformed_rows_follow_the_publication_contract() {
        let normalized = INCLUDED.replace("\r\n", "\n");
        let base = normalized.trim_end_matches('\n');
        for valid in [base.to_owned(), format!("{base}\n"), base.replace('\n', "\r\n"), format!("{}\r\n", base.replace('\n', "\r\n"))] {
            assert_eq!(parse(&valid).map(|entries| entries.len()), Some(8));
        }
        for invalid in [
            base.replace('\n', "\r"),
            base.replace('\n', "\u{b}"),
            base.replace('\n', "\u{2028}"),
            base.replace('\n', "\u{2029}"),
            format!("{base}\r"),
            format!("{base}\n\n"),
            format!("\u{feff}{base}"),
            format!("{base}\ninvalid"),
            base.replacen('\t', " ", 1),
            base.replacen('\t', "\t\t", 1),
            format!("{base}\n{}", base.lines().next().unwrap()),
            "x".repeat(LIMIT + 1),
        ] {
            assert!(parse(&invalid).is_none());
        }
        let theme = base.lines().next().unwrap().split('|').nth(1).unwrap();
        let rows = (0..33).map(|n| format!("Entry{n:02}\tOpaline\tscene1|{theme}|{}|{}|", n / 8, n % 8)).collect::<Vec<_>>();
        assert_eq!(parse(&rows[..32].join("\n")).map(|entries| entries.len()), Some(32));
        assert!(parse(&rows.join("\n")).is_none());
    }
    #[test]
    fn bundled_collection_and_refresh_are_atomic() {
        let mut c = Catalog::default();
        assert_eq!(c.entries().len(), 8);
        let mut i = 3;
        let reversed = INCLUDED.lines().rev().collect::<Vec<_>>().join("\r\n");
        assert!(c.replace(parse(&reversed), &mut i));
        assert_eq!(i, 4);
        assert!(!c.replace(parse(&format!("{INCLUDED}\nerror")), &mut i));
        assert_eq!(c.entries()[i as usize].title, "Toundra");
        assert!(c.updated());
    }
    #[test]
    fn reject_invalid_codes_oversize_duplicates_and_invisible_text() {
        for invalid in [
            "".into(),
            "x".repeat(LIMIT + 1),
            format!("{INCLUDED}\n{INCLUDED}"),
            INCLUDED.replace("Minuit", "Min\u{202e}uit"),
            INCLUDED.replace("Nacre", "https://example.org"),
            INCLUDED.replace("|3|0|", "|3|0|C:\\private"),
            INCLUDED.replace("Toundra", "Nacre"),
        ] {
            assert!(parse(&invalid).is_none());
        }
    }
}
