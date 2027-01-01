//! The QR code and the live listener only exist while this panel is open.
use super::{workspace::local, App, Do, Extra, News};
use crate::{
    jobs::Msg,
    state::{Act, State, What},
    ui::{bytes, g, Kind, Ui},
    views::topic,
};
use smooth_compose::{Align, TextStyle};
use smooth_core::{i18n::tr, qr, stash::StashKind};
use smooth_extras::transfer::{self, Event, Item};

pub fn title() -> &'static str {
    local("Quick Transfer", "Transfert rapide")
}
pub fn receive() -> &'static str {
    local("Receive from a phone", "Recevoir du téléphone")
}
pub fn send() -> &'static str {
    local("Send to a phone", "Envoyer au téléphone")
}

#[derive(Clone, Debug)]
pub enum Step {
    Open(Option<u64>),
    Start(u64),
    Approve(u64),
}
fn act(step: Step) -> Act {
    Act::Extra(Do::Transfer(step))
}
pub fn open(id: Option<u64>) -> Act {
    act(Step::Open(id))
}

#[derive(Default, PartialEq, Eq, Clone, Copy)]
enum Phase {
    #[default]
    Setup,
    Starting,
    Scan,
    Confirm,
    Sharing,
    Done,
    Error,
}
#[derive(Default)]
pub struct Session {
    turn: u64,
    phase: Phase,
    handle: Option<transfer::Handle>,
    paths: Option<Vec<String>>,
    sending: bool,
    items: Vec<Item>,
    qr: Option<qr::Code>,
    peer: String,
    code: String,
    count: usize,
    detail: String,
    folder: Option<String>,
}
impl Session {
    pub fn clear(&mut self) {
        if self.handle.is_some() || self.sending || self.phase != Phase::Setup {
            *self = Self { turn: self.turn.wrapping_add(1), ..Default::default() };
        }
    }
    fn begin(&mut self, paths: Option<Vec<String>>) {
        *self = Self { turn: self.turn.wrapping_add(1), sending: paths.is_some(), paths, ..Default::default() };
    }
    fn error(&mut self, s: &str) {
        self.phase = Phase::Error;
        self.handle = None;
        self.qr = None;
        self.code.clear();
        self.peer.clear();
        self.detail = s.into();
        if self.count > 0 && !self.sending {
            self.detail.push_str(local(" Files already received remain in Downloads.", " Les fichiers déjà reçus restent dans Téléchargements."));
        }
    }
    fn accept(&mut self, turn: u64, event: Event) {
        if self.turn == turn && self.handle.is_some() {
            self.update(event);
        }
    }
    fn update(&mut self, event: Event) {
        match event {
            Event::Ready(url, items) => {
                self.items = items;
                let Some(q) = qr::code(&url) else { return self.error(local("Could not create the QR code.", "Impossible de créer le QR code.")) };
                self.qr = Some(q);
                self.phase = Phase::Scan;
            }
            Event::Peer(ip, code, items) => {
                self.phase = Phase::Confirm;
                self.items = items;
                self.qr = None;
                self.peer = ip.to_string();
                self.code = format!("{} {}", &code[..3], &code[3..]);
            }
            Event::Progress(n) => self.count = n,
            Event::Done(folder) => {
                self.phase = Phase::Done;
                self.handle = None;
                self.count = self.items.len();
                self.folder = folder.as_ref().and_then(|p| p.to_str()).map(str::to_owned);
                self.detail = folder
                    .and_then(|p| p.file_name().map(|n| format!("{}  /  {}", tr("Downloads"), n.to_string_lossy())))
                    .unwrap_or_else(|| local("Check the downloads on your phone.", "Vérifiez les téléchargements sur le téléphone.").into());
            }
            Event::Cancelled => self.error(local("Transfer cancelled on the phone.", "Transfert annulé sur le téléphone.")),
            Event::Expired => self.error(local("Session expired. Start a new transfer.", "Session expirée. Lancez un nouveau transfert.")),
            Event::NoNetwork => self.error(local("Connect to a local Wi-Fi or Ethernet network.", "Connectez le PC à un réseau local Wi-Fi ou Ethernet.")),
            Event::InvalidFiles => {
                self.error(local("Check file names, sizes and availability. Zip folders first.", "Vérifiez les noms, la taille et la disponibilité des fichiers. Compressez les dossiers en ZIP."))
            }
            Event::Failed => self.error(local("Transfer interrupted. Check the network and disk.", "Transfert interrompu. Vérifiez le réseau et le disque.")),
        }
    }
}
impl App {
    pub fn transfer_action(&mut self, step: Step) {
        if self.st.extras.modes.private {
            return;
        }
        if let Step::Open(id) = step {
            let paths = match id {
                Some(id) => {
                    let Some(StashKind::Files(files)) = self.st.stash.get(id).map(|i| &i.kind) else { return };
                    Some(files.clone())
                }
                None => None,
            };
            self.st.extras.transfer.begin(paths);
            return self.open(What::Extra(Extra::Transfer), None, None);
        }
        if self.panel() != Some(&What::Extra(Extra::Transfer)) || self.run.hands_off {
            return;
        }
        let s = &mut self.st.extras.transfer;
        match step {
            Step::Start(turn) if s.phase == Phase::Setup && s.turn == turn => {
                s.phase = Phase::Starting;
                let link = self.link.clone();
                s.handle = Some(transfer::start(s.paths.take(), move |event| link.send(Msg::Extra(News::Transfer(turn, event)))));
            }
            Step::Approve(turn) if s.phase == Phase::Confirm && s.turn == turn => {
                if let Some(h) = &s.handle {
                    s.phase = Phase::Sharing;
                    s.code.clear();
                    h.approve();
                }
            }
            _ => return,
        }
        self.dirty |= topic::VIEW;
    }
    pub fn transfer_event(&mut self, turn: u64, event: Event) {
        if self.st.extras.modes.private || self.panel() != Some(&What::Extra(Extra::Transfer)) {
            return;
        }
        self.st.extras.transfer.accept(turn, event);
        self.dirty |= topic::VIEW;
    }
}
pub fn key(st: &State) -> (String, String) {
    let s = &st.extras.transfer;
    (format!("transfer-{}-{}", s.turn, s.phase as u8), s.count.to_string())
}

pub fn draw(ui: &mut Ui) {
    let s = &ui.st.extras.transfer;
    let c = ui.c;
    let mut a = ui.p.area().inset(22.0, 20.0);
    let mut head = a.cut_top(34.0);
    ui.p.icon(g::PHONE, head.cut_left(24.0), 19.0, c.accent);
    head.cut_left(8.0);
    ui.text(if s.sending { send() } else { receive() }, head, 19.0, 600, c.text);
    a.cut_top(12.0);
    let mut foot = a.cut_bottom(38.0);
    a.cut_bottom(14.0);
    let end = matches!(s.phase, Phase::Done | Phase::Error);
    ui.button(foot.cut_right(104.0), None, if end { tr("Close") } else { tr("Cancel") }, Kind::Normal, Act::Close);
    foot.cut_right(10.0);
    if s.phase == Phase::Setup {
        ui.button(foot.cut_right(198.0), Some(g::QR), local("Show QR code", "Afficher le QR code"), Kind::Primary, act(Step::Start(s.turn)));
        ui.plate(a, 16.0, c.well);
        let compact = a.h < 270.0;
        let mut b = a.inset(18.0, if compact { 10.0 } else { 18.0 });
        ui.text(local("On a trusted network", "Sur un réseau de confiance"), b.cut_top(32.0), 16.0, 600, c.text);
        let lines = [
            local("Connect both devices to the same local network.", "Connectez les deux appareils au même réseau local."),
            local("Scan the QR code with the phone’s camera.", "Scannez le QR code avec l’appareil photo du téléphone."),
            local("Compare the codes before approving on this PC.", "Comparez les codes avant de valider sur ce PC."),
        ];
        for (i, line) in lines.into_iter().enumerate() {
            let mut r = b.cut_top(if compact { 28.0 } else { 34.0 });
            ui.text(&(i + 1).to_string(), r.cut_left(22.0), 14.0, 600, c.accent);
            ui.text(line, r, 13.5, 400, c.text);
        }
        if !compact {
            b.cut_top(9.0);
        }
        ui.text(local("Unencrypted HTTP · 5 minutes · one phone", "HTTP non chiffré · 5 minutes · un seul téléphone"), b.cut_top(26.0), 13.0, 600, c.accent);
        ui.text(local("10 files · 100 MB each · 250 MB total", "10 fichiers · 100 Mo chacun · 250 Mo au total"), b.cut_top(24.0), 13.0, 400, c.dim);
        let line = if let Some(paths) = &s.paths {
            format!("{}  ·  {}", paths.len(), local("Selected in Smart Drop", "Sélection Smart Drop"))
        } else {
            local("Save to Downloads", "Enregistrement dans Téléchargements").into()
        };
        ui.text(&line, b.cut_top(25.0), 13.0, 400, c.dim);
        return;
    }
    if s.phase == Phase::Starting {
        return ui.center(local("Preparing…", "Préparation…"), a, 15.0, 500, c.text);
    }
    if let Some(q) = &s.qr {
        // Keep each QR module a whole number of screen pixels, including at 125% DPI.
        let space = (a.h - 40.0).min(a.w).min(250.0);
        let units = (q.size + 8) as f32;
        let scale = ui.p.scale;
        let side = (space * scale / units).floor().max(1.0) * units / scale;
        let frame = a.cut_top(space).center(space, space);
        ui.p.fill(frame, 14.0, smooth_core::color::Color::WHITE);
        let mut square = frame.center(side, side);
        square.x = (square.x * scale).round() / scale;
        square.y = (square.y * scale).round() / scale;
        crate::views::clips::squares(ui, q, square);
        a.cut_top(8.0);
        ui.center(local("Scan within 5 minutes · Keep this panel open", "Scannez sous 5 minutes · Gardez ce panneau ouvert"), a.cut_top(26.0), 13.5, 500, c.text);
        return;
    }
    if s.phase == Phase::Error {
        ui.p.text(&s.detail, a, TextStyle { size: 15.0, weight: 500, align: Align::Left, color: c.text, wrap: true });
        return;
    }
    if s.phase == Phase::Confirm {
        ui.button(foot.cut_right(156.0), Some(g::CHECK), local("Approve", "Autoriser"), Kind::Primary, act(Step::Approve(s.turn)));
        let mut band = a.cut_top(54.0);
        ui.plate(band, 12.0, c.well);
        band = band.inset(14.0, 0.0);
        ui.p.verbatim(|| ui.right(&s.code, band.cut_right(125.0), 24.0, 600, c.accent));
        ui.text(&format!("{}  ·  {}", local("Phone", "Téléphone"), s.peer), band, 14.0, 600, c.text);
        ui.text(local("Approve only if both codes match.", "Autorisez uniquement si les deux codes sont identiques."), a.cut_top(36.0), 13.0, 400, c.dim);
    } else if s.phase == Phase::Sharing {
        let message = if s.sending { local("Download each file on the phone.", "Téléchargez chaque fichier sur le téléphone.") } else { local("Receiving files…", "Réception des fichiers…") };
        ui.text(message, a.cut_top(32.0), 15.0, 600, c.text);
        ui.text(&format!("{}  ·  {} / {}", s.peer, s.count, s.items.len()), a.cut_top(26.0), 13.0, 400, c.dim);
    } else {
        if let Some(path) = &s.folder {
            ui.button(foot.cut_right(190.0), Some(g::FOLDER), local("Open folder", "Ouvrir le dossier"), Kind::Primary, Act::Url(path.clone()));
        }
        ui.text(local("Transfer complete", "Transfert terminé"), a.cut_top(32.0), 17.0, 600, c.accent);
        ui.text(&s.detail, a.cut_top(26.0), 13.0, 400, c.dim);
    }
    let count = s.items.len();
    let total = bytes(s.items.iter().map(|i| i.size).sum());
    ui.text(&format!("{count}  ·  {total}"), foot, 12.5, 500, c.dim);
    a.cut_top(8.0);
    ui.plate(a, 12.0, c.well);
    let area = a.inset(12.0, 6.0);
    let mut h = 0.0;
    for item in &s.items {
        h += row_height(ui, item, area.w)
    }
    ui.out.body = Some((area, h.max(area.h)));
}
fn row_height(ui: &Ui, item: &Item, w: f32) -> f32 {
    ui.p.height(&item.name, 13.5, 400, w - 110.0).max(22.0) + 16.0
}
pub fn body(ui: &mut Ui) {
    let s = &ui.st.extras.transfer;
    let mut a = ui.p.area();
    for (n, item) in s.items.iter().enumerate() {
        let mut r = a.cut_top(row_height(ui, item, a.w));
        ui.p.icon(if n < s.count { g::CHECK } else { g::FILE }, r.cut_left(26.0), 15.0, ui.c.accent);
        ui.right(&bytes(item.size), r.cut_right(84.0), 12.5, 400, ui.c.dim);
        ui.p.verbatim(|| ui.p.text(&item.name, r, TextStyle { size: 13.5, weight: 400, align: Align::Left, color: ui.c.text, wrap: true }));
    }
}

pub fn pose(st: &mut State, name: &str) -> What {
    let s = &mut st.extras.transfer;
    s.sending = name == "transfer-send";
    let items = vec![Item { name: "Rivage.png".into(), size: 2541000 }, Item { name: "Forêt.jpg".into(), size: 1301000 }, Item { name: "Lac.png".into(), size: 1905000 }];
    match name {
        "transfer-qr" => s.update(Event::Ready("http://192.0.2.1:12345/#00000000000000000000000000000000".into(), vec![])),
        "transfer-peer" | "transfer-send" => s.update(Event::Peer([192, 0, 2, 14].into(), "528103".into(), items)),
        "transfer-done" => {
            s.items = items;
            s.update(Event::Done(Some("Opaline-0123456789ab".into())))
        }
        _ => (),
    }
    What::Extra(Extra::Transfer)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn closing_discards_the_qr_and_late_messages_cannot_approve_a_new_transfer() {
        let mut s = Session::default();
        s.begin(None);
        s.handle = Some(transfer::Handle::default());
        let first = s.turn;
        s.accept(first, Event::Ready("http://192.0.2.1:12345/#00000000000000000000000000000000".into(), vec![]));
        assert!(s.qr.is_some());
        s.clear();
        assert!(s.qr.is_none() && s.handle.is_none());
        s.begin(Some(vec!["Rivage.txt".into()]));
        s.handle = Some(transfer::Handle::default());
        let peer = || Event::Peer([192, 0, 2, 14].into(), "001234".into(), vec![Item { name: "test.txt".into(), size: 3 }]);
        s.accept(first, peer());
        assert!(s.phase == Phase::Setup && s.code.is_empty() && s.items.is_empty());
        s.accept(s.turn, peer());
        assert!(s.phase == Phase::Confirm);
        assert_eq!(s.code, "001 234");
        s.accept(s.turn, Event::Cancelled);
        assert!(s.phase == Phase::Error && s.code.is_empty() && s.handle.is_none());
        s.accept(s.turn, Event::Done(None));
        assert!(s.phase == Phase::Error);
        s.clear();
        assert!(s.paths.is_none() && s.items.is_empty() && s.peer.is_empty());
    }
}
