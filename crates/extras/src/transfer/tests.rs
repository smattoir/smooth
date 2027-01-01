use super::*;
use serde_json::Value;
use std::net::Shutdown;
use std::sync::mpsc;

struct Temp(PathBuf);
impl Temp {
    fn new() -> Self {
        let dir = std::env::temp_dir().join(format!("opaline-test-{}", nonce().unwrap()));
        fs::create_dir(&dir).unwrap();
        Self(dir)
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        if self.0.parent() == Some(std::env::temp_dir().as_path()) && self.0.file_name().unwrap().to_string_lossy().starts_with("opaline-test-") {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
}

struct Test {
    handle: Handle,
    recv: mpsc::Receiver<Event>,
    addr: SocketAddr,
    key: String,
    dir: Temp,
    worker: std::thread::JoinHandle<()>,
}
fn start_test(send: bool) -> Test {
    start_test_batch(send, false)
}
fn start_test_batch(send: bool, batch: bool) -> Test {
    let dir = Temp::new();
    let dest = dir.0.clone();
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let addr = listener.local_addr().unwrap();
    let (tx, recv) = mpsc::channel();
    let handle = Handle::default();
    let control = handle.0.clone();
    let worker = std::thread::spawn(move || {
        let (items, files) = if send {
            let p = dest.join("Forêt.txt");
            fs::write(&p, b"Opaline-test").unwrap();
            let mut paths = vec![p.to_string_lossy().into()];
            if batch {
                for (name, contents) in [("Été 🌿.txt", &b"unicode-test"[..]), ("vide.bin", &b""[..])] {
                    let p = dest.join(name);
                    fs::write(&p, contents).unwrap();
                    paths.push(p.to_string_lossy().into());
                }
            }
            sources(paths).unwrap()
        } else {
            (vec![], vec![])
        };
        let session = Session {
            lan: Lan { ip: Ipv4Addr::LOCALHOST, prefix: 8 },
            host: addr.to_string(),
            secret: nonce().unwrap(),
            deadline: Instant::now() + Duration::from_secs(30),
            control,
            peer: None,
            items,
            files,
            received: None,
            destination: Some(dest),
            next: 0,
            terminal: None,
            post: &|e| tx.send(e).unwrap(),
        };
        session.run(listener);
    });
    let Event::Ready(url, _) = recv.recv_timeout(Duration::from_secs(5)).unwrap() else { panic!() };
    let key = url.split_once('#').unwrap().1.into();
    Test { handle, recv, addr, key, dir, worker }
}
impl Test {
    fn request(&self, route: &str, body: &[u8], key: &str, id: &str) -> (u16, Vec<u8>) {
        let mut tcp = TcpStream::connect(self.addr).unwrap();
        tcp.set_read_timeout(Some(Duration::from_secs(4))).unwrap();
        write!(tcp, "POST {route} HTTP/1.1\r\nHost: {}\r\nOrigin: http://{}\r\nX-Device: {id}\r\nX-Opaline: {key}\r\nContent-Length: {}\r\n\r\n", self.addr, self.addr, body.len()).unwrap();
        tcp.write_all(body).unwrap();
        tcp.shutdown(Shutdown::Write).unwrap();
        let mut data = vec![];
        tcp.read_to_end(&mut data).unwrap();
        let pos = data.windows(4).position(|s| s == b"\r\n\r\n").unwrap() + 4;
        (std::str::from_utf8(&data[9..12]).unwrap().parse().unwrap(), data[pos..].to_vec())
    }
    fn post(&self, path: &str, body: &[u8]) -> (u16, Vec<u8>) {
        self.request(path, body, &self.key, "12345678901234567890123456789012")
    }
    fn event(&self) -> Event {
        self.recv.recv_timeout(Duration::from_secs(4)).unwrap()
    }
}
#[test]
fn outgoing_requires_matching_phone_and_pc_approval_then_closes() {
    let t = start_test(true);
    assert_eq!(t.request("/mode", b"", "wrong", "12345678901234567890123456789012").0, 403);
    let joined: Value = serde_json::from_slice(&t.post("/join", b"[]").1).unwrap();
    let Event::Peer(_, code, items) = t.event() else { panic!() };
    assert_eq!(joined["code"], code);
    assert_eq!(items[0].name, "Forêt.txt");
    assert_eq!(t.post("/status", b"").1, br#"{"waiting":true}"#);
    assert_eq!(t.post("/file/0", b"").0, 403);
    t.handle.approve();
    assert_eq!(t.request("/status", b"", &t.key, "22345678901234567890123456789012").0, 403);
    assert_eq!(t.post("/file/1", b"").0, 403);
    let status: Value = serde_json::from_slice(&t.post("/status", b"").1).unwrap();
    assert_eq!(status["items"][0]["name"], "Forêt.txt");
    assert_eq!(t.post("/file/0", b"").1, b"Opaline-test");
    assert!(matches!(t.event(), Event::Progress(1)));
    assert!(matches!(t.event(), Event::Done(None)));
    t.worker.join().unwrap();
    assert!(TcpStream::connect(t.addr).is_err());
}
#[test]
fn incoming_batch_is_confined_and_not_written_before_approval() {
    let t = start_test(false);
    assert_eq!(t.post("/join", br#"[{"name":"a.txt","size":3},{"name":"b.bin","size":0}]"#).0, 200);
    assert!(matches!(t.event(), Event::Peer(_, _, _)));
    assert_eq!(t.post("/file/0", b"abc").0, 403);
    assert_eq!(fs::read_dir(&t.dir.0).unwrap().count(), 0);
    t.handle.approve();
    assert_eq!(t.post("/file/0", b"abcd").0, 403);
    assert_eq!(t.post("/file/0", b"abc").0, 200);
    assert_eq!(t.post("/file/0", b"abc").0, 403);
    assert_eq!(t.post("/file/1", b"").0, 200);
    assert!(matches!(t.event(), Event::Progress(1)));
    assert!(matches!(t.event(), Event::Progress(2)));
    let Event::Done(Some(dir)) = t.event() else { panic!() };
    t.worker.join().unwrap();
    assert_eq!(dir.parent(), Some(t.dir.0.as_path()));
    assert_eq!(fs::read(dir.join("a.txt")).unwrap(), b"abc");
    assert!(fs::read_to_string(dir.join("a.txt:Zone.Identifier")).unwrap().contains("ZoneId=3"));
    assert_eq!(fs::metadata(dir.join("b.bin")).unwrap().len(), 0);
    assert_eq!(fs::read_dir(dir).unwrap().count(), 2);
}
#[test]
fn names_and_quotas_are_checked_before_writing() {
    for name in ["../secret", "a:b", "LPT1.txt", "CON .txt", "foo.", "a\\b", "aux", "bad\u{202e}txt", "  ", "COM¹.png"] {
        assert!(!safe_name(name), "{name}")
    }
    let item = |name: &str, size| Item { name: name.into(), size };
    assert!(valid(&[item("Été 2027.jpg", 10)]));
    assert!(!valid(&[item("X", 1), item("x", 2)]));
    assert!(!valid(&[item("too-big", u64::MAX)]));
    assert!(!valid(&[item("a", MAX_FILE), item("b", MAX_FILE), item("c", MAX_FILE)]));
    assert!(!valid(&[]));
    assert!(valid(&(0..MAX_FILES).map(|n| item(&format!("Été {n}.txt"), 0)).collect::<Vec<_>>()));
    assert!(!valid(&(0..=MAX_FILES).map(|n| item(&format!("file-{n}"), 0)).collect::<Vec<_>>()));
    assert!(valid(&[item("limit.bin", MAX_FILE)]));
    assert!(!valid(&[item("over.bin", MAX_FILE + 1)]));
    assert!(valid(&[item("a.bin", MAX_FILE), item("b.bin", MAX_FILE), item("c.bin", MAX_BATCH - 2 * MAX_FILE)]));
    assert!(!valid(&[item("a.bin", MAX_FILE), item("b.bin", MAX_FILE), item("c.bin", MAX_BATCH - 2 * MAX_FILE + 1)]));
}
#[test]
fn cancelled_and_expired_sessions_stop() {
    let t = start_test(false);
    drop(t.handle);
    t.worker.join().unwrap();
    assert!(TcpStream::connect(t.addr).is_err());
    assert!(t.recv.try_recv().is_err());
    let control = Arc::<Control>::default();
    let (tx, rx) = mpsc::channel();
    let s = Session {
        lan: Lan { ip: Ipv4Addr::LOCALHOST, prefix: 8 },
        host: String::new(),
        secret: String::new(),
        deadline: Instant::now(),
        control,
        peer: None,
        items: vec![],
        files: vec![],
        received: None,
        destination: None,
        next: 0,
        terminal: None,
        post: &|e| tx.send(e).unwrap(),
    };
    s.run(TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap());
    assert!(matches!(rx.try_recv(), Ok(Event::Expired)));
    assert!(rx.try_recv().is_err());
}

#[test]
fn only_the_paired_phone_can_cancel_or_continue_the_original_batch() {
    let t = start_test(false);
    let manifest = br#"[{"name":"a.txt","size":3}]"#;
    assert_eq!(t.post("/cancel", b"").0, 403);
    let first = t.post("/join", manifest);
    assert_eq!(first.0, 200);
    assert!(matches!(t.event(), Event::Peer(_, _, _)));
    assert_eq!(t.post("/join", manifest), first);
    assert_eq!(t.post("/join", br#"[{"name":"other.txt","size":3}]"#).0, 403);
    assert_eq!(t.request("/cancel", b"", &t.key, "22345678901234567890123456789012").0, 403);
    assert_eq!(t.post("/cancel", b"").0, 200);
    assert!(matches!(t.event(), Event::Cancelled));
    t.worker.join().unwrap();
    assert_eq!(fs::read_dir(&t.dir.0).unwrap().count(), 0);
    assert!(TcpStream::connect(t.addr).is_err());
}

#[test]
fn cancelling_after_first_upload_preserves_only_the_completed_file() {
    let t = start_test(false);
    assert_eq!(t.post("/join", r#"[{"name":"Été 🌿.txt","size":3},{"name":"later.bin","size":4}]"#.as_bytes()).0, 200);
    assert!(matches!(t.event(), Event::Peer(_, _, _)));
    t.handle.approve();
    assert_eq!(t.post("/file/0", b"abc").0, 200);
    assert!(matches!(t.event(), Event::Progress(1)));
    assert_eq!(t.post("/cancel", b"").0, 200);
    assert!(matches!(t.event(), Event::Cancelled));
    t.worker.join().unwrap();
    let dir = fs::read_dir(&t.dir.0).unwrap().next().unwrap().unwrap().path();
    assert_eq!(fs::read(dir.join("Été 🌿.txt")).unwrap(), b"abc");
    assert_eq!(fs::read_dir(dir).unwrap().count(), 1);
}

#[test]
fn partial_upload_is_discarded_and_the_pc_gets_a_terminal_event() {
    let t = start_test(false);
    assert_eq!(t.post("/join", br#"[{"name":"a.txt","size":10}]"#).0, 200);
    assert!(matches!(t.event(), Event::Peer(_, _, _)));
    t.handle.approve();
    let mut tcp = TcpStream::connect(t.addr).unwrap();
    write!(tcp, "POST /file/0 HTTP/1.1\r\nHost: {}\r\nOrigin: http://{}\r\nX-Device: 12345678901234567890123456789012\r\nX-Opaline: {}\r\nContent-Length: 10\r\n\r\nabc", t.addr, t.addr, t.key)
        .unwrap();
    tcp.shutdown(Shutdown::Write).unwrap();
    assert!(matches!(t.event(), Event::Failed));
    t.worker.join().unwrap();
    assert_eq!(fs::read_dir(&t.dir.0).unwrap().count(), 0);
    assert!(TcpStream::connect(t.addr).is_err());
}

#[test]
fn a_failed_second_file_never_overwrites_or_removes_completed_files() {
    let t = start_test(false);
    assert_eq!(t.post("/join", br#"[{"name":"a.txt","size":3},{"name":"b.txt","size":3}]"#).0, 200);
    assert!(matches!(t.event(), Event::Peer(_, _, _)));
    t.handle.approve();
    assert_eq!(t.post("/file/0", b"abc").0, 200);
    assert!(matches!(t.event(), Event::Progress(1)));
    let dir = fs::read_dir(&t.dir.0).unwrap().next().unwrap().unwrap().path();
    fs::write(dir.join("b.txt"), b"existing").unwrap();
    assert_eq!(t.post("/file/1", b"xyz").0, 500);
    assert!(matches!(t.event(), Event::Failed));
    t.worker.join().unwrap();
    assert_eq!(fs::read(dir.join("a.txt")).unwrap(), b"abc");
    assert_eq!(fs::read(dir.join("b.txt")).unwrap(), b"existing");
    assert_eq!(fs::read_dir(dir).unwrap().count(), 2);
}
#[test]
fn subnet_filter_and_copy_limits() {
    let lan = Lan { ip: Ipv4Addr::new(192, 168, 2, 4), prefix: 24 };
    assert!(lan.accepts(Ipv4Addr::new(192, 168, 2, 7)));
    assert!(!lan.accepts(Ipv4Addr::new(192, 168, 3, 7)));
    assert!(!lan.accepts(Ipv4Addr::LOCALHOST));
    let mut out = vec![];
    assert!(copy_exact(&mut &b"ok"[..], &mut out, 2, || false).is_err());
    assert!(out.is_empty());
    assert!(copy_exact(&mut &b"ok"[..], &mut out, 3, || true).is_err());
}

#[test]
#[ignore = "requires Node and Playwright, see tests/transfer-phone.cjs"]
fn local_phone_check() {
    for (mode, browser, locale) in [
        ("receive", "chromium", "fr-FR"),
        ("receive-batch", "chromium", "fr-FR"),
        ("send", "webkit", "fr-FR"),
        ("send-batch", "webkit", "fr-FR"),
        ("cancel", "chromium", "en-US"),
        ("cancel-batch", "chromium", "en-US"),
    ] {
        let t = start_test_batch(!mode.starts_with("receive"), mode.ends_with("batch"));
        let mut child = std::process::Command::new("node")
            .arg("tests/transfer-phone.cjs")
            .arg(format!("http://{}/#{}", t.addr, t.key))
            .args([mode, browser, locale])
            .stdin(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        let Event::Peer(_, code, _) = t.recv.recv_timeout(Duration::from_secs(18)).unwrap() else { panic!() };
        assert_eq!(code.len(), 6);
        child.stdin.take().unwrap().write_all(code.as_bytes()).unwrap();
        if mode != "cancel" {
            t.handle.approve();
        }
        assert!(child.wait().unwrap().success());
        if mode == "cancel-batch" {
            assert!(matches!(t.event(), Event::Progress(1)));
            assert!(matches!(t.event(), Event::Cancelled));
        } else if mode == "cancel" {
            assert!(matches!(t.event(), Event::Cancelled));
        } else {
            let count = if mode.ends_with("batch") { 3 } else { 1 };
            for index in 1..=count {
                assert!(matches!(t.event(), Event::Progress(n) if n == index));
            }
            let Event::Done(folder) = t.event() else { panic!() };
            if let Some(dir) = folder {
                assert_eq!(fs::read(dir.join("Rivage.txt")).unwrap(), b"mobile-test");
                if mode.ends_with("batch") {
                    assert_eq!(fs::read(dir.join("Été 🌿.txt")).unwrap(), b"unicode-test");
                    assert_eq!(fs::read(dir.join("vide.bin")).unwrap(), b"");
                }
            }
        }
        t.worker.join().unwrap();
    }
}
