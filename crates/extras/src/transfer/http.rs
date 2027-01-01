use super::*;
use serde_json::json;
use std::io::{BufRead, BufReader, Seek};

const PAGE: &str = include_str!("phone.html");

fn head(out: &mut impl Write, status: &str, kind: &str, size: u64) -> io::Result<()> {
    write!(out,"HTTP/1.1 {status}\r\nConnection: close\r\nContent-Type: {kind}\r\nContent-Length: {size}\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nX-Content-Type-Options: nosniff\r\nContent-Security-Policy: default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; connect-src 'self'; frame-ancestors 'none'; base-uri 'none'; form-action 'none'\r\n\r\n")
}
fn reply(out: &mut impl Write, data: serde_json::Value) -> io::Result<()> {
    let b = data.to_string();
    head(out, "200 OK", "application/json", b.len() as u64)?;
    out.write_all(b.as_bytes())
}
fn deny(out: &mut impl Write) -> io::Result<()> {
    head(out, "403 Forbidden", "text/plain", 0)
}

impl Session<'_> {
    pub(super) fn handle(&mut self, stream: &mut TcpStream, ip: Ipv4Addr) -> io::Result<()> {
        let mut reader = BufReader::new(stream.try_clone()?);
        let mut block = Vec::new();
        let start = Instant::now();
        while !block.ends_with(b"\r\n\r\n") {
            if !self.running() || start.elapsed() > Duration::from_secs(3) || block.len() >= 8192 {
                return deny(stream);
            }
            if reader.by_ref().take((8192 - block.len()) as u64).read_until(b'\n', &mut block)? == 0 {
                return Ok(());
            }
        }
        let mut headers = [httparse::EMPTY_HEADER; 48];
        let mut req = httparse::Request::new(&mut headers);
        if !matches!(req.parse(&block), Ok(httparse::Status::Complete(_))) {
            return deny(stream);
        }
        let header = |key: &str| {
            let mut found = req.headers.iter().filter(|h| h.name.eq_ignore_ascii_case(key));
            let h = found.next()?;
            if found.next().is_some() {
                return None;
            }
            std::str::from_utf8(h.value).ok()
        };
        if header("Host") != Some(&self.host) || req.headers.iter().any(|h| h.name.eq_ignore_ascii_case("Transfer-Encoding")) {
            return deny(stream);
        }
        if req.method == Some("GET") && req.path == Some("/") {
            head(stream, "200 OK", "text/html; charset=utf-8", PAGE.len() as u64)?;
            return stream.write_all(PAGE.as_bytes());
        }
        let Some(id) = header("X-Device") else { return deny(stream) };
        if req.method != Some("POST")
            || header("X-Opaline") != Some(&self.secret)
            || header("Origin") != Some(format!("http://{}", self.host).as_str())
            || id.len() != 32
            || !id.bytes().all(|c| c.is_ascii_hexdigit())
            || self.peer.as_ref().is_some_and(|p| p.ip != ip || p.id != id)
        {
            return deny(stream);
        }
        let len = header("Content-Length").and_then(|v| v.parse::<u64>().ok());
        match req.path.unwrap_or("") {
            "/mode" => reply(stream, json!({"upload":self.incoming()})),
            "/join" => {
                let Some(len) = len.filter(|n| *n <= 8192) else { return deny(stream) };
                let mut body = Vec::new();
                copy_exact(&mut reader, &mut body, len, || self.running())?;
                let Ok(items) = serde_json::from_slice::<Vec<Item>>(&body) else { return deny(stream) };
                if self.peer.is_some() {
                    if (self.incoming() && self.items != items) || (!self.incoming() && !items.is_empty()) {
                        return deny(stream);
                    }
                } else {
                    if self.incoming() {
                        if !valid(&items) {
                            return deny(stream);
                        }
                        self.items = items;
                    } else if !items.is_empty() {
                        return deny(stream);
                    }
                    let code = format!("{:06}", random_id()? % 1_000_000);
                    (self.post)(Event::Peer(ip, code.clone(), self.items.clone()));
                    self.peer = Some(Peer { ip, id: id.to_string(), code });
                }
                reply(stream, json!({"code":self.peer.as_ref().unwrap().code}))
            }
            _ if self.peer.is_none() => deny(stream),
            "/cancel" => {
                self.terminal = Some(Event::Cancelled);
                reply(stream, json!({"ok":true}))
            }
            "/status" => {
                if !self.control.approved.load(Ordering::Acquire) {
                    return reply(stream, json!({"waiting":true}));
                }
                reply(stream, json!({"items":self.items,"next":self.next}))
            }
            route if route == format!("/file/{}", self.next) && self.control.approved.load(Ordering::Acquire) && self.running() => {
                let size = self.items[self.next].size;
                let incoming = self.incoming();
                if incoming && len != Some(size) {
                    return deny(stream);
                }
                // Only an authenticated, approved file request may end the session
                // on I/O failure. Idle browser preconnections can close at any time.
                let result = if incoming { self.save(&mut reader) } else { self.send(stream, size) };
                if let Err(e) = result {
                    self.terminal = Some(if Instant::now() >= self.deadline { Event::Expired } else { Event::Failed });
                    if incoming {
                        let _ = head(stream, "500 Write failed", "text/plain", 0);
                    }
                    return Err(e);
                }
                self.next += 1;
                (self.post)(Event::Progress(self.next));
                if incoming {
                    reply(stream, json!({"ok":true}))
                } else {
                    Ok(())
                }
            }
            _ => deny(stream),
        }
    }

    fn send(&mut self, stream: &mut TcpStream, size: u64) -> io::Result<()> {
        let file = &mut self.files[self.next];
        file.rewind()?;
        head(stream, "200 OK", "application/octet-stream", size)?;
        let deadline = self.deadline;
        let flag = &self.control.stop;
        copy_exact(file, stream, size, || !flag.load(Ordering::Acquire) && Instant::now() < deadline)
    }
}
