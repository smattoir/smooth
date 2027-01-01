//! A transient view of recent Downloads. Only the opt-in flag is persisted.
use super::{workspace::local, App, Do, Extra};
use crate::{
    state::{Act, State, What},
    ui::{bytes, g, Ctx, Kind, Ui},
    views::topic,
};
use smooth_core::i18n::tr;
use smooth_platform::downloads::{self as files, RecentFile};
use std::collections::BTreeSet;

pub fn title() -> &'static str {
    local("Smart Downloads", "Téléchargements malins")
}
pub fn size(st: &State, ctx: Ctx) -> (f32, f32) {
    let session = &st.extras.smart_downloads;
    let rows = session.items.len().clamp(3, 8);
    let h = 210.0 + rows as f32 * 42.0 + if session.message.is_some() { 28.0 } else { 0.0 };
    (590.0f32.min(ctx.w - 24.0), (h + 34.0).min(ctx.h - 24.0))
}

#[derive(Clone, Debug)]
pub enum Step {
    Open,
    Refresh,
    Page(usize),
    Select(usize),
    SortSelected,
    Auto(bool),
}
fn act(step: Step) -> Act {
    Act::Extra(Do::Downloads(step))
}

#[derive(Default)]
pub struct Session {
    pub items: Vec<RecentFile>,
    selected: BTreeSet<usize>,
    page: usize,
    message: Option<&'static str>,
}
impl Session {
    pub fn clear(&mut self) {
        *self = Self::default();
    }
    fn refresh(&mut self) {
        self.replace_items(files::recent(), false);
    }
    fn refresh_after_auto_sort(&mut self) {
        self.replace_items(files::recent(), true);
    }
    fn selected_path(&self, path: &str) -> bool {
        self.selected.iter().any(|i| self.items.get(*i).is_some_and(|item| item.path == path))
    }
    fn replace_items(&mut self, items: Vec<RecentFile>, preserve_selection: bool) {
        let selected: Vec<_> =
            if preserve_selection { self.selected.iter().filter_map(|i| self.items.get(*i)).map(|item| (item.path.clone(), item.bytes, item.modified)).collect() } else { Vec::new() };
        self.selected = items
            .iter()
            .enumerate()
            .filter_map(|(i, item)| selected.iter().any(|(path, bytes, modified)| path == &item.path && *bytes == item.bytes && *modified == item.modified).then_some(i))
            .collect();
        self.items = items;
        self.page = 0;
        self.message = None;
    }
}

fn result_message(error: &'static str) -> &'static str {
    match error {
        "Downloads unavailable" => local("Downloads folder unavailable.", "Dossier Téléchargements indisponible."),
        "Outside Downloads" | "Unsafe folder" => local("This location cannot be sorted safely.", "Cet emplacement ne peut pas être rangé en sécurité."),
        "Name already exists" => local("A file with this name already exists. Nothing was replaced.", "Ce nom existe déjà. Aucun fichier n'a été remplacé."),
        "File unavailable" | "File changed" => local("The file changed or is no longer available.", "Le fichier a changé ou n'est plus disponible."),
        _ => local("Could not move this file.", "Impossible de déplacer ce fichier."),
    }
}

impl App {
    pub fn downloads_step(&mut self, step: Step) {
        if self.st.extras.modes.private {
            return;
        }
        if matches!(step, Step::Open) {
            self.st.extras.smart_downloads.refresh();
            return self.open(What::Extra(Extra::Downloads), None, None);
        }
        if self.panel() != Some(&What::Extra(Extra::Downloads)) || self.run.hands_off || self.run.trial {
            return;
        }
        match step {
            Step::Refresh => self.st.extras.smart_downloads.refresh(),
            Step::Page(page) => {
                let session = &mut self.st.extras.smart_downloads;
                if page < session.items.len() {
                    session.page = page;
                }
            }
            Step::Select(i) => {
                let session = &mut self.st.extras.smart_downloads;
                if i < session.items.len() {
                    if !session.selected.insert(i) {
                        session.selected.remove(&i);
                    }
                    session.message = None;
                }
            }
            Step::SortSelected => {
                let selected: Vec<_> = {
                    let session = &self.st.extras.smart_downloads;
                    session.selected.iter().filter_map(|i| session.items.get(*i).cloned()).collect()
                };
                if !selected.is_empty() {
                    let mut moved = 0;
                    let mut problem = None;
                    for file in selected {
                        match files::sort(&file.path, file.bytes, file.modified) {
                            Ok(target) => {
                                if let Some(new) = target.to_str() {
                                    self.download_moved(&file.path, new);
                                }
                                moved += 1;
                            }
                            Err(e) => problem = Some(result_message(e)),
                        }
                    }
                    let session = &mut self.st.extras.smart_downloads;
                    session.refresh();
                    session.message = problem.or_else(|| (moved > 0).then_some(local("Files sorted.", "Fichiers rangés.")));
                }
            }
            Step::Auto(on) => {
                if self.st.extras.kept.auto_sort_downloads != on {
                    self.st.extras.kept.auto_sort_downloads = on;
                    self.keep_extras();
                }
            }
            Step::Open => unreachable!(),
        }
        self.dirty |= topic::VIEW;
    }

    /// Call once for a newly completed download, independently of notification settings.
    pub fn sort_download(&mut self, file: &files::Download) -> Option<String> {
        if self.run.trial || self.run.hands_off || self.st.extras.modes.private || !self.st.extras.kept.auto_sort_downloads {
            return None;
        }
        // A selected file belongs to the manual action until the user clears that selection.
        if self.panel() == Some(&What::Extra(Extra::Downloads)) && self.st.extras.smart_downloads.selected_path(&file.path) {
            return None;
        }
        match files::sort(&file.path, file.bytes, file.modified) {
            Ok(target) => {
                if self.panel() == Some(&What::Extra(Extra::Downloads)) {
                    self.st.extras.smart_downloads.refresh_after_auto_sort();
                    self.dirty |= topic::VIEW;
                }
                target.to_str().map(str::to_owned)
            }
            Err(e) => {
                if self.panel() == Some(&What::Extra(Extra::Downloads)) {
                    self.st.extras.smart_downloads.message = Some(result_message(e));
                    self.dirty |= topic::VIEW;
                }
                None
            }
        }
    }
}

pub fn draw(ui: &mut Ui) {
    let c = ui.c;
    let s = &ui.st.extras.smart_downloads;
    let mut a = ui.p.area().inset(20.0, 18.0);
    let mut head = a.cut_top(36.0);
    ui.icon_button(head.cut_right(36.0), g::CLOSE, tr("Close"), Act::Close);
    head.cut_right(6.0);
    ui.icon_button(head.cut_right(36.0), g::REFRESH, local("Refresh", "Actualiser"), act(Step::Refresh));
    ui.p.icon(g::DOWNLOAD, head.cut_left(26.0), 20.0, c.accent);
    head.cut_left(8.0);
    ui.text(title(), head, 20.0, 600, c.text);
    a.cut_top(12.0);
    ui.text(local("Recent files in Downloads · last 7 days", "Fichiers récents dans Téléchargements · 7 derniers jours"), a.cut_top(26.0), 13.0, 400, c.dim);
    let on = ui.st.extras.kept.auto_sort_downloads;
    let mut toggle = a.cut_top(48.0);
    ui.plate(toggle, 12.0, c.well);
    toggle = toggle.inset(12.0, 0.0);
    let mut toggle_label = toggle;
    toggle_label.cut_right(62.0);
    ui.text(local("Sort future completed downloads automatically", "Ranger automatiquement les prochains téléchargements terminés"), toggle_label, 13.0, 500, c.text);
    ui.toggle(toggle, 4.0, 12.0, on, local("Automatic sorting", "Rangement automatique"), act(Step::Auto(!on)));
    a.cut_top(9.0);
    let mut commands = a.cut_top(35.0);
    if !s.selected.is_empty() {
        let label = format!("{} ({})", local("Sort selection", "Ranger la sélection"), s.selected.len());
        ui.button(commands.cut_right(178.0), Some(g::FOLDER), &label, Kind::Primary, act(Step::SortSelected));
    }
    ui.text(local("Choose files to move to the folders shown", "Sélectionnez les fichiers à ranger"), commands, 12.0, 400, c.dim);
    if let Some(message) = s.message {
        ui.text(message, a.cut_top(28.0), 12.5, 500, c.accent);
    }
    a.cut_top(8.0);
    if s.items.is_empty() {
        ui.empty(
            a,
            g::DOWNLOAD,
            local("No recent files", "Aucun fichier récent"),
            local("Only direct files in Downloads are shown.", "Seuls les fichiers à la racine de Téléchargements sont affichés."),
        );
        return;
    }
    let per_page = ((a.h - 34.0) / 42.0).floor().clamp(1.0, 8.0) as usize;
    let total = s.items.len().div_ceil(per_page);
    let page = s.page.min(total - 1);
    let start = page * per_page;
    for (i, item) in s.items.iter().enumerate().skip(start).take(per_page) {
        let mut row = a.cut_top(42.0);
        let selected = s.selected.contains(&i);
        if selected {
            ui.plate(row, 10.0, c.well);
        }
        ui.spot(row, &item.name, 10.0, act(Step::Select(i))).role = crate::ui::Role::Toggle(selected);
        row = row.inset(8.0, 0.0);
        ui.p.icon(if selected { g::CHECK } else { g::FILE }, row.cut_left(24.0), 15.0, c.accent);
        ui.right(&bytes(item.bytes), row.cut_right(80.0), 12.0, 400, c.dim);
        ui.text(&format!("→ {}", item.category.folder()), row.cut_right(126.0), 12.5, 500, c.dim);
        row.cut_right(10.0);
        ui.text(&item.name, row, 13.0, 500, c.text);
    }
    if s.items.len() > per_page {
        let mut nav = a.cut_bottom(30.0);
        if page + 1 < total {
            ui.button(nav.cut_right(104.0), Some(g::RIGHT), tr("Next"), Kind::Quiet, act(Step::Page(page + 1)));
        }
        if page > 0 {
            ui.button(nav.cut_left(126.0), Some(g::BACK), tr("Previous"), Kind::Quiet, act(Step::Page(page - 1)));
        }
        ui.center(&format!("{} / {}", page + 1, total), nav, 12.0, 400, c.dim);
    }
}

/// Synthetic render preview; never touches the user's Downloads folder.
pub fn pose(st: &mut State, what: &str) -> What {
    use std::time::SystemTime;
    let s = &mut st.extras.smart_downloads;
    s.clear();
    for (name, bytes) in [("Rivage.jpg", 2_451_000), ("Notes.pdf", 184_000), ("Album.zip", 10_400_000)] {
        s.items.push(RecentFile { path: String::new(), name: name.into(), bytes, category: files::category(name), modified: SystemTime::now() });
    }
    if what == "full" {
        for i in 4..=23 {
            let mut item = s.items[1].clone();
            item.name = format!("Opaline-{i:02}.pdf");
            s.items.push(item);
        }
        s.page = 1;
        s.selected.extend([9, 12]);
    }
    What::Extra(Extra::Downloads)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::SystemTime;

    fn item(name: &str, bytes: u64) -> RecentFile {
        RecentFile { path: format!("H:\\smooth-test\\{name}"), name: name.into(), bytes, category: files::category(name), modified: SystemTime::UNIX_EPOCH }
    }

    #[test]
    fn auto_refresh_keeps_multiple_manual_selections_by_file_identity() {
        let mut session = Session::default();
        session.replace_items(vec![item("a.pdf", 1), item("b.zip", 2), item("c.jpg", 3)], false);
        session.selected.extend([0, 2]);
        assert!(session.selected_path(&item("a.pdf", 1).path));
        session.replace_items(vec![item("c.jpg", 3), item("b.zip", 2), item("a.pdf", 1)], true);
        assert_eq!(session.selected, BTreeSet::from([0, 2]));
        assert!(!session.selected_path(&item("b.zip", 2).path));

        session.replace_items(vec![item("new.txt", 1), item("a.pdf", 1), item("c.jpg", 4)], true);
        assert_eq!(session.selected, BTreeSet::from([1]));
        assert!(session.selected_path(&item("a.pdf", 1).path));
        assert!(!session.selected_path(&item("c.jpg", 3).path));
    }

    #[test]
    fn explicit_refresh_clears_manual_selection() {
        let mut session = Session::default();
        session.replace_items(vec![item("a.pdf", 1)], false);
        session.selected.insert(0);
        session.replace_items(vec![item("a.pdf", 1)], false);
        assert!(session.selected.is_empty());
    }
}
