//! Single-use transfers on a trusted LAN. One private IPv4 interface, one peer,
//! one fixed batch. The PC validates all names and chooses the destination.
mod http;
#[cfg(test)]
mod tests;

use serde::{Deserialize, Serialize};
use smooth_platform::util::random_id;
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream},
    os::windows::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::{Duration, Instant},
};
use windows::{Networking::Connectivity::NetworkInformation, Win32::UI::Shell::FOLDERID_Downloads};

const MAX_FILES: usize = 10;
const MAX_FILE: u64 = 100 * 1024 * 1024;
const MAX_BATCH: u64 = 250 * 1024 * 1024;
const LIFETIME: Duration = Duration::from_secs(300);

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Item {
    pub name: String,
    pub size: u64,
}

pub enum Event {
    Ready(String, Vec<Item>),
    Peer(Ipv4Addr, String, Vec<Item>),
    Progress(usize),
    Done(Option<PathBuf>),
    Cancelled,
    Expired,
    NoNetwork,
    InvalidFiles,
    Failed,
}

#[derive(Default)]
struct Control {
    stop: AtomicBool,
    approved: AtomicBool,
}
#[derive(Default)]
pub struct Handle(Arc<Control>);
impl Handle {
    pub fn approve(&self) {
        self.0.approved.store(true, Ordering::Release)
    }
}
impl Drop for Handle {
    fn drop(&mut self) {
        self.0.stop.store(true, Ordering::Release)
    }
}

#[derive(Clone, Copy)]
struct Lan {
    ip: Ipv4Addr,
    prefix: u8,
}
impl Lan {
    fn accepts(self, ip: Ipv4Addr) -> bool {
        ip.is_private() && (u32::from(ip) ^ u32::from(self.ip)).leading_zeros() >= u32::from(self.prefix)
    }
}
fn network() -> Option<Lan> {
    let active = NetworkInformation::GetInternetConnectionProfile().ok().and_then(|p| p.NetworkAdapter().ok()?.NetworkAdapterId().ok());
    NetworkInformation::GetHostNames()
        .ok()?
        .into_iter()
        .filter_map(|host| {
            let ip = host.CanonicalName().ok()?.to_string().parse::<Ipv4Addr>().ok()?;
            let info = host.IPInformation().ok()?;
            let adapter = info.NetworkAdapter().ok()?;
            let kind = adapter.IanaInterfaceType().ok()?;
            let prefix = info.PrefixLength().ok()?.Value().ok()?;
            if !ip.is_private() || !matches!(kind, 6 | 71) || !(8..=30).contains(&prefix) {
                return None;
            }
            Some(((Some(adapter.NetworkAdapterId().ok()?) == active, kind == 71), Lan { ip, prefix }))
        })
        .max_by_key(|(score, _)| *score)
        .map(|(_, lan)| lan)
}

fn nonce() -> io::Result<String> {
    Ok(format!("{:032x}", random_id()?))
}

fn safe_name(s: &str) -> bool {
    let stem = s.split('.').next().unwrap_or("").trim_end().to_ascii_uppercase();
    !stem.is_empty()
        && s.encode_utf16().count() <= 180
        && s.trim() == s
        && !s.ends_with('.')
        && !s.contains(['<', '>', ':', '"', '/', '\\', '|', '?', '*'])
        && !s.chars().any(|c| c.is_control() || matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'))
        && !matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$")
        && !["COM", "LPT"].iter().any(|p| stem.strip_prefix(p).is_some_and(|n| n.chars().count() == 1 && "0123456789¹²³".contains(n)))
}
fn valid(items: &[Item]) -> bool {
    (1..=MAX_FILES).contains(&items.len())
        && items.iter().all(|i| i.size <= MAX_FILE && safe_name(&i.name))
        && items.iter().map(|i| i.size).sum::<u64>() <= MAX_BATCH
        && items.iter().map(|i| i.name.to_lowercase()).collect::<std::collections::HashSet<_>>().len() == items.len()
}
fn sources(paths: Vec<String>) -> Option<(Vec<Item>, Vec<File>)> {
    if paths.len() > MAX_FILES {
        return None;
    }
    let mut items = vec![];
    let mut files = vec![];
    for path in paths {
        let p = Path::new(&path);
        if !p.is_absolute() || path.starts_with(['\\', '/']) || path.get(2..)?.contains(':') || !p.symlink_metadata().ok()?.is_file() {
            return None;
        }
        let f = OpenOptions::new().read(true).share_mode(1).open(p).ok()?;
        let meta = f.metadata().ok()?;
        if !meta.is_file() {
            return None;
        }
        items.push(Item { name: p.file_name()?.to_str()?.into(), size: meta.len() });
        files.push(f);
    }
    valid(&items).then_some((items, files))
}

struct Peer {
    ip: Ipv4Addr,
    id: String,
    code: String,
}
struct Session<'a> {
    lan: Lan,
    host: String,
    secret: String,
    deadline: Instant,
    control: Arc<Control>,
    peer: Option<Peer>,
    items: Vec<Item>,
    files: Vec<File>,
    received: Option<PathBuf>,
    destination: Option<PathBuf>,
    next: usize,
    terminal: Option<Event>,
    post: &'a dyn Fn(Event),
}
impl Session<'_> {
    fn running(&self) -> bool {
        !self.control.stop.load(Ordering::Acquire) && Instant::now() < self.deadline
    }
    fn incoming(&self) -> bool {
        self.files.is_empty()
    }
    fn folder(&mut self) -> io::Result<&Path> {
        if self.received.is_none() {
            let root = self.destination.as_ref().ok_or(io::ErrorKind::NotFound)?;
            let dir = root.join(format!("Opaline-{}", &nonce()?[..12]));
            fs::create_dir(&dir)?;
            self.received = Some(dir);
        }
        Ok(self.received.as_deref().unwrap())
    }
    fn save(&mut self, reader: &mut impl Read) -> io::Result<()> {
        let item = self.items[self.next].clone();
        let dir = self.folder()?.to_owned();
        let target = dir.join(&item.name);
        let temp = dir.join(format!("{}.partial", nonce()?));
        let mut f = OpenOptions::new().write(true).create_new(true).open(&temp)?;
        let result = copy_exact(reader, &mut f, item.size, || self.running()).and_then(|_| f.flush());
        drop(f);
        // Keep the Windows download marker, and never replace an existing file.
        let result = result.and_then(|_| {
            let mut zone = temp.as_os_str().to_owned();
            zone.push(":Zone.Identifier");
            fs::write(zone, b"[ZoneTransfer]\r\nZoneId=3\r\n")?;
            if !self.running() {
                return Err(io::ErrorKind::Interrupted.into());
            }
            fs::hard_link(&temp, &target)
        });
        let _ = fs::remove_file(temp);
        result
    }
    fn run(mut self, listener: TcpListener) {
        let result = self.serve(listener);
        if self.next == 0 {
            if let Some(dir) = &self.received {
                let _ = fs::remove_dir(dir);
            }
        }
        if self.control.stop.load(Ordering::Acquire) {
            return;
        }
        let event = match result {
            Ok(()) => self.terminal.unwrap_or(Event::Done(self.received)),
            Err(_) if Instant::now() >= self.deadline => Event::Expired,
            Err(_) => Event::Failed,
        };
        (self.post)(event);
    }
    fn serve(&mut self, listener: TcpListener) -> io::Result<()> {
        listener.set_nonblocking(true)?;
        if !self.running() {
            return Err(io::ErrorKind::TimedOut.into());
        }
        (self.post)(Event::Ready(format!("http://{}/#{}", self.host, self.secret), self.items.clone()));
        let mut pending = Vec::<(TcpStream, Instant, Ipv4Addr)>::new();
        while self.running() {
            if let Ok((s, SocketAddr::V4(addr))) = listener.accept() {
                if pending.len() < 8 && (self.lan.accepts(*addr.ip()) || cfg!(test) && self.lan.ip.is_loopback() && addr.ip().is_loopback()) {
                    s.set_nonblocking(true)?;
                    pending.push((s, Instant::now(), *addr.ip()));
                }
            }
            // Browsers sometimes preconnect several idle sockets.
            let mut active = None;
            pending.retain(|(s, at, ip)| {
                if at.elapsed() > Duration::from_secs(5) {
                    return false;
                }
                match s.peek(&mut [0]) {
                    Ok(0) => false,
                    Ok(_) if active.is_none() => {
                        active = Some((s.try_clone(), *ip));
                        false
                    }
                    Ok(_) => true,
                    Err(e) => e.kind() == io::ErrorKind::WouldBlock,
                }
            });
            if let Some((Ok(mut s), ip)) = active {
                s.set_nonblocking(false)?;
                s.set_read_timeout(Some(Duration::from_secs(2)))?;
                s.set_write_timeout(Some(Duration::from_secs(2)))?;
                let _ = self.handle(&mut s, ip);
                if self.terminal.is_some() || (self.next > 0 && self.next == self.items.len()) {
                    return Ok(());
                }
            } else {
                std::thread::sleep(Duration::from_millis(32))
            }
        }
        Err(io::ErrorKind::TimedOut.into())
    }
}

fn copy_exact(reader: &mut impl Read, writer: &mut impl Write, mut len: u64, live: impl Fn() -> bool) -> io::Result<()> {
    let mut buf = [0; 32768];
    while len > 0 {
        if !live() {
            return Err(io::ErrorKind::Interrupted.into());
        }
        let n = reader.read(&mut buf[..len.min(32768) as usize])?;
        if n == 0 {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        if !live() {
            return Err(io::ErrorKind::Interrupted.into());
        }
        writer.write_all(&buf[..n])?;
        len -= n as u64;
    }
    Ok(())
}

pub fn start(paths: Option<Vec<String>>, post: impl Fn(Event) + Send + 'static) -> Handle {
    let handle = Handle::default();
    let control = handle.0.clone();
    smooth_platform::util::thread("Quick Transfer", move || {
        let (items, files) = match paths {
            Some(paths) => match sources(paths) {
                Some(batch) => batch,
                None => return post(Event::InvalidFiles),
            },
            None => (vec![], vec![]),
        };
        let Some(lan) = network() else { return post(Event::NoNetwork) };
        let destination = if files.is_empty() { smooth_platform::apps::known_dir(&FOLDERID_Downloads) } else { None };
        if control.stop.load(Ordering::Acquire) {
            return;
        }
        let Ok(listener) = TcpListener::bind((lan.ip, 0)) else { return post(Event::NoNetwork) };
        let (Ok(addr), Ok(secret)) = (listener.local_addr(), nonce()) else { return post(Event::Failed) };
        if files.is_empty() && destination.is_none() {
            return post(Event::Failed);
        }
        let session =
            Session { lan, host: addr.to_string(), secret, deadline: Instant::now() + LIFETIME, control, peer: None, items, files, received: None, destination, next: 0, terminal: None, post: &post };
        session.run(listener);
    });
    handle
}
