//! Smart Drop batch rename. Disk checks and moves stay off the UI thread.
use super::*;
use crate::extras::Text;
use crate::state::Field;
use smooth_core::edit::TextBox;
use std::collections::HashMap;
use std::fs;

const FIELD: Field = Field::Extra(Text::RenamePattern);
const ROWS: usize = 6;
fn local(en: &'static str, fr: &'static str) -> &'static str {
    if smooth_core::i18n::language_code() == "fr" {
        fr
    } else {
        en
    }
}

#[derive(Default)]
pub(super) struct Preview {
    files: Vec<String>,
    rows: Vec<Row>,
    pub(super) page: usize,
}
pub struct Report {
    revision: u64,
    apply: bool,
    rows: Vec<Row>,
}
#[derive(Clone)]
struct Row {
    from: String,
    to: String,
    problem: Option<String>,
    moved: bool,
}
impl Row {
    fn changes(&self) -> bool {
        self.from != self.to && self.problem.is_none()
    }
}

fn valid(stem: &str, file: &str) -> bool {
    let base = stem.split('.').next().unwrap_or("").trim_end().to_uppercase();
    let device = matches!(base.as_str(), "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$")
        || base.strip_prefix("COM").or_else(|| base.strip_prefix("LPT")).is_some_and(|s| matches!(s, "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"));
    !device && !stem.is_empty() && !stem.ends_with([' ', '.']) && file.encode_utf16().count() <= 255 && !file.chars().any(|c| c.is_control() || r#"<>:"/\|?*"#.contains(c))
}

fn plan(files: &[String], pattern: &str) -> Vec<Row> {
    let mut targets = HashMap::new();
    let mut sources = HashMap::new();
    let mut rows: Vec<Row> = Vec::new();
    for (i, from) in files.iter().enumerate() {
        let path = Path::new(from);
        let original = path.file_stem().and_then(|n| n.to_str()).unwrap_or("");
        let stem = pattern.replace("{n}", &format!("{:02}", i + 1)).replace("{name}", original);
        let mut file = stem.clone();
        if let Some(ext) = path.extension() {
            file.push('.');
            file.push_str(&ext.to_string_lossy());
        }
        let problem = (!valid(&stem, &file)).then(|| local("Invalid name", "Nom invalide").to_owned());
        let to = if problem.is_none() { path.with_file_name(&file).to_string_lossy().into_owned() } else { file };
        let mut row = Row { from: from.clone(), to, problem, moved: false };
        if row.problem.is_none() {
            if let Some(j) = targets.insert(row.to.to_uppercase(), i) {
                row.problem = Some(local("Duplicate", "Doublon").into());
                rows[j].problem = row.problem.clone();
            }
        }
        if let Some(j) = sources.insert(from.to_uppercase(), i) {
            row.problem = Some(local("Repeated file", "Fichier répété").into());
            rows[j].problem = row.problem.clone();
        }
        rows.push(row);
    }
    rows
}

fn run(mut rows: Vec<Row>, apply: bool) -> Vec<Row> {
    for row in &mut rows {
        if row.problem.is_some() {
            continue;
        }
        if !fs::symlink_metadata(&row.from).is_ok_and(|m| m.is_file()) {
            row.problem = Some(local("File unavailable", "Fichier indisponible").into());
        } else if row.changes() {
            row.problem = match fs::symlink_metadata(&row.to) {
                Ok(_) => Some(local("Name taken", "Nom déjà pris").into()),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
                Err(e) => Some(e.to_string()),
            };
        }
    }
    // Recheck the entire batch before moving anything. A racing writer can
    // still win afterwards, so the move itself must never replace a file.
    if apply && rows.iter().all(|r| r.problem.is_none()) {
        for row in rows.iter_mut().filter(|r| r.changes()) {
            match convert::rename_without_replace(Path::new(&row.from), Path::new(&row.to)) {
                Ok(()) => row.moved = true,
                Err(e) => {
                    row.problem = Some(e.to_string());
                    break;
                }
            }
        }
    }
    rows
}

impl App {
    pub(super) fn start_rename(&mut self, files: Vec<String>) {
        if self.st.extras.convert.naming {
            return self.say("Power Rename", xt("This can take a moment"));
        }
        self.st.extras.convert.rename = Some(Preview { files, ..Default::default() });
        let mut pattern = TextBox::new("{name} {n}");
        pattern.select_all();
        self.st.drafts.insert(FIELD, pattern);
        self.show_convert();
        self.preview_names();
        self.set_field(Some(FIELD));
    }
    pub fn preview_names(&mut self) {
        let x = &mut self.st.extras.convert;
        if x.naming {
            return;
        }
        let Some(p) = &mut x.rename else { return };
        p.rows.clear();
        p.page = 0;
        x.revision += 1;
        self.dirty |= topic::VIEW;
        self.later(Tick::Extra(Beat::Rename), 180);
    }
    pub fn check_names(&mut self) {
        self.name_job(false);
    }
    pub(super) fn apply_names(&mut self) {
        self.name_job(true);
    }
    fn name_job(&mut self, apply: bool) {
        let pattern = self.st.draft(FIELD).to_owned();
        let x = &mut self.st.extras.convert;
        let Some(p) = &x.rename else { return };
        if x.naming || (apply && (!p.rows.iter().any(Row::changes) || p.rows.iter().any(|r| r.problem.is_some()))) {
            return;
        }
        let files = p.files.clone();
        let preview = apply.then(|| p.rows.clone());
        x.naming = apply;
        x.revision += 1;
        let revision = x.revision;
        if apply {
            self.set_field(None);
        }
        self.dirty |= topic::VIEW;
        let post = self.link.post(|r| Msg::Extra(News::Names(r)));
        std::thread::spawn(move || {
            let rows = run(preview.unwrap_or_else(|| plan(&files, &pattern)), apply);
            post(Report { revision, apply, rows });
        });
    }
    pub fn names_ready(&mut self, r: Report) {
        let x = &mut self.st.extras.convert;
        if r.revision != x.revision {
            return;
        }
        x.naming = false;
        let moved: HashMap<_, _> = r.rows.iter().filter(|row| row.moved).map(|row| (row.from.as_str(), row.to.as_str())).collect();
        let error = r.rows.iter().position(|row| row.problem.is_some());
        if r.apply {
            for item in &mut self.st.stash.items {
                if let StashKind::Files(files) = &mut item.kind {
                    for path in files {
                        if let Some(to) = moved.get(path.as_str()) {
                            *path = (*to).into();
                        }
                    }
                }
            }
        }
        let count = moved.len();
        let mut close = false;
        if let Some(p) = &mut x.rename {
            if r.apply && error.is_none() {
                x.rename = None;
                close = true;
            } else {
                if let Some(index) = error {
                    p.page = index / ROWS;
                }
                for (file, row) in p.files.iter_mut().zip(&r.rows) {
                    if row.moved {
                        file.clone_from(&row.to);
                    }
                }
                p.rows = r.rows;
            }
        }
        if count > 0 {
            self.forget_pictures(vec![]);
        }
        if close && self.panel() == Some(&PANEL) {
            self.close(false);
        }
        if r.apply {
            let label = if error.is_some() { local("Stopped · renamed", "Arrêt · fichiers renommés") } else { local("Files renamed", "Fichiers renommés") };
            self.say("Power Rename", &format!("{label} · {count}"));
        }
        self.dirty |= topic::VIEW;
    }
}
pub(super) fn draw(ui: &mut Ui, p: &Preview) {
    let c = ui.c;
    let busy = ui.st.extras.convert.naming;
    let mut a = ui.p.area().inset(20., 16.);
    let mut head = a.cut_top(36.);
    ui.icon_button(head.cut_right(32.), g::CLOSE, xt("Close"), Act::Close);
    ui.text(&format!("Power Rename · {}", p.files.len()), head, 18., 600, c.text);
    a.cut_top(6.);
    let field = a.cut_top(36.);
    if busy {
        ui.text(ui.st.draft(FIELD), field, 14., 500, c.text);
    } else {
        ui.field(field, FIELD, local("Name pattern", "Modèle de nom"), Some(g::EDIT), 14.);
    }
    ui.text(local("{name} original name     {n} number     ·     Extensions kept", "{name} nom actuel     {n} numéro     ·     Extensions conservées"), a.cut_top(32.), 12., 400, c.dim);
    let mut foot = a.cut_bottom(38.);
    let mut header = a.cut_top(30.);
    let w = a.w * 0.46;
    ui.text(local("Current name", "Nom actuel"), header.cut_left(w), 12., 600, c.dim);
    header.cut_left(26.);
    ui.text(local("New name", "Nouveau nom"), header, 12., 600, c.dim);
    for row in p.rows.iter().skip(p.page * ROWS).take(ROWS) {
        let mut line = a.cut_top(34.);
        let full = line;
        let old = line.cut_left(w);
        ui.text(&name(&row.from), old, 13., 400, c.text);
        ui.p.icon(g::RIGHT, line.cut_left(26.), 12., c.dim);
        let mut label = name(&row.to);
        let mut color = c.text;
        if let Some(problem) = &row.problem {
            label = format!("{problem} · {label}");
            color = c.bad;
        } else if row.moved {
            label = format!("✓ {label}");
        }
        ui.text(&label, line, 13., 500, color);
        let tip = format!("{}\n{}\n{}", row.from, row.to, row.problem.as_deref().unwrap_or(""));
        ui.spot(full, &tip, 6., Act::None).tip = Some(tip.clone());
    }
    let pages = p.files.len().div_ceil(ROWS);
    if pages > 1 {
        let prev = foot.cut_left(30.);
        if p.page > 0 {
            ui.icon_button(prev, g::LEFT, local("Previous", "Précédent"), act(Step::Page(p.page - 1)));
        }
        ui.text(&format!("{} / {}", p.page + 1, pages), foot.cut_left(58.), 12., 500, c.dim);
        let next = foot.cut_left(30.);
        if p.page + 1 < pages {
            ui.icon_button(next, g::RIGHT, local("Next", "Suivant"), act(Step::Page(p.page + 1)));
        }
        foot.cut_left(12.);
    }
    let errors = p.rows.iter().filter(|r| r.problem.is_some()).count();
    let changes = p.rows.iter().filter(|r| r.changes()).count();
    if busy || p.rows.is_empty() {
        ui.text(xt("This can take a moment"), foot, 13., 400, c.dim);
    } else if errors > 0 {
        ui.text(&format!("{} · {errors}", local("Check names", "À corriger")), foot, 13., 600, c.bad);
    } else if changes == 0 {
        ui.text(local("No changes", "Aucun changement"), foot, 13., 400, c.dim);
    } else {
        ui.button(foot.cut_right(158.), None, &format!("{} ({changes})", smooth_core::i18n::tr("Rename")), Kind::Primary, act(Step::ApplyNames));
    }
}

pub(super) fn sample(st: &mut State, files: Vec<String>, conflict: bool) {
    let pattern = if conflict { "Bretagne" } else { "Bretagne {n}" };
    st.drafts.insert(FIELD, TextBox::new(pattern));
    st.extras.convert.rename = Some(Preview { rows: plan(&files, pattern), files, page: 0 });
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pattern_handles_unicode_extensions_and_literal_tokens() {
        let files = ["a.b.JPG", "Été {n}", ".env"].map(String::from);
        let rows = plan(&files, "{n} - {name}");
        assert_eq!(rows.iter().map(|r| r.to.as_str()).collect::<Vec<_>>(), ["01 - a.b.JPG", "02 - Été {n}", "03 - .env"]);
    }
    #[test]
    fn no_devices_traversal_or_duplicate_targets() {
        for pattern in ["", "NUL", "con.foo", "lpt²", "file:stream", "../x", r"..\x", "x.", "x ", "a?", &"x".repeat(252)] {
            assert!(plan(&["a.png".into()], pattern)[0].problem.is_some(), "{pattern}");
        }
        assert!(plan(&["a.txt".into(), "A.txt".into()], "{n}").iter().all(|r| r.problem.is_some()));
        let rows = plan(&[r"C:\a\1.png".into(), r"c:\A\2.PNG".into(), r"C:\b\1.png".into()], "image");
        assert!(rows[0].problem.is_some() && rows[1].problem.is_some() && rows[2].problem.is_none());
    }
    #[test]
    fn conflict_after_preview_blocks_whole_batch_then_renames_without_overwrite() {
        let dir = std::env::temp_dir().join(format!("smooth-rename-{}-{}", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        fs::create_dir(&dir).unwrap();
        let files = ["a.txt", "b.txt"].map(|f| dir.join(f).to_str().unwrap().to_owned());
        for (i, file) in files.iter().enumerate() {
            fs::write(file, [i as u8]).unwrap();
        }
        let rows = run(plan(&files, "Trip {n}"), false);
        assert!(rows.iter().all(Row::changes));
        fs::write(&rows[1].to, b"keep").unwrap();
        assert!(convert::rename_without_replace(Path::new(&files[1]), Path::new(&rows[1].to)).is_err());
        let blocked = run(rows, true);
        assert!(blocked[1].problem.is_some() && blocked.iter().all(|r| !r.moved));
        assert_eq!(fs::read(&blocked[1].to).unwrap(), b"keep");
        fs::remove_file(&blocked[1].to).unwrap();
        let done = run(plan(&files, "Trip {n}"), true);
        for (i, r) in done.iter().enumerate() {
            assert!(r.moved && !Path::new(&r.from).exists());
            assert_eq!(fs::read(&r.to).unwrap(), [i as u8]);
            fs::remove_file(&r.to).unwrap();
        }
        fs::remove_dir(dir).unwrap();
    }
}
