//! What is in a ZIP file, and the words of a document that is one inside, as those of Word, Excel, PowerPoint and LibreOffice
//! are. Only what is asked for is unpacked, and never more than so much of it.
use std::collections::HashMap;
use std::io::{Read, Seek, SeekFrom};

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    /// With `/` between folders, and one at the end of a folder.
    pub name: String,
    pub size: u64,
    packed: u64,
    offset: u64,
    /// 0: as it is, 8: deflated.
    method: u16,
    secret: bool,
}
impl Entry {
    pub fn folder(&self) -> bool {
        self.name.ends_with('/')
    }
}

/// No list is longer than this, whatever the file says about itself.
const MOST_ENTRIES: usize = 50_000;
/// The list of all files is read at once.
const MOST_LIST: u64 = 32 << 20;

fn u16_at(b: &[u8], i: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(i..i + 2)?.try_into().ok()?))
}
fn u32_at(b: &[u8], i: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(i..i + 4)?.try_into().ok()?))
}
fn u64_at(b: &[u8], i: usize) -> Option<u64> {
    Some(u64::from_le_bytes(b.get(i..i + 8)?.try_into().ok()?))
}
fn part(f: &mut (impl Read + Seek), at: u64, n: u64) -> Option<Vec<u8>> {
    f.seek(SeekFrom::Start(at)).ok()?;
    let mut b = vec![];
    f.take(n).read_to_end(&mut b).ok()?;
    Some(b)
}

/// All files in a ZIP file, in its own order. `None` if it is none.
pub fn entries(f: &mut (impl Read + Seek)) -> Option<Vec<Entry>> {
    let len = f.seek(SeekFrom::End(0)).ok()?;
    // The list is at the end, and what says where it begins is last. Only a comment may follow.
    let back = len.min(22 + 65_535);
    let tail = part(f, len - back, back)?;
    let end = (0..tail.len().checked_sub(21)?).rev().find(|i| tail[*i..].starts_with(b"PK\x05\x06"))?;
    let (mut size, mut at) = (u32_at(&tail, end + 12)? as u64, u32_at(&tail, end + 16)? as u64);
    if at == u32::MAX as u64 || size == u32::MAX as u64 || u16_at(&tail, end + 10)? == u16::MAX {
        // A big one: the numbers have a place of their own, and right before the end is written where.
        let place = end.checked_sub(20).filter(|i| tail[*i..].starts_with(b"PK\x06\x07")).and_then(|i| u64_at(&tail, i + 8));
        let big = place.and_then(|p| part(f, p, 56)).filter(|b| b.starts_with(b"PK\x06\x06"));
        if let Some(b) = big {
            (size, at) = (u64_at(&b, 40)?, u64_at(&b, 48)?);
        }
    }
    if size > MOST_LIST {
        return None;
    }
    let list = part(f, at, size)?;
    let (mut out, mut i) = (vec![], 0);
    while out.len() < MOST_ENTRIES && list.get(i..).is_some_and(|b| b.starts_with(b"PK\x01\x02")) {
        let (flags, method) = (u16_at(&list, i + 8)?, u16_at(&list, i + 10)?);
        let (mut packed, mut size) = (u32_at(&list, i + 20)? as u64, u32_at(&list, i + 24)? as u64);
        let [name, extra, note] = [u16_at(&list, i + 28)?, u16_at(&list, i + 30)?, u16_at(&list, i + 32)?].map(usize::from);
        let mut offset = u32_at(&list, i + 42)? as u64;
        let raw = list.get(i + 46..i + 46 + name)?;
        // What does not fit is written behind the name, in this order.
        let mut more = list.get(i + 46 + name..i + 46 + name + extra)?;
        while more.len() >= 4 {
            let (kind, n) = (u16_at(more, 0)?, u16_at(more, 2)? as usize);
            let Some(what) = more.get(4..4 + n) else { break };
            if kind == 1 {
                let mut k = 0;
                for v in [&mut size, &mut packed, &mut offset] {
                    if *v == u32::MAX as u64 {
                        *v = u64_at(what, k).unwrap_or(*v);
                        k += 8;
                    }
                }
            }
            more = &more[4 + n..];
        }
        let named = std::str::from_utf8(raw).map_or_else(|_| raw.iter().map(|b| old_letter(*b)).collect(), String::from);
        out.push(Entry { name: named.replace('\\', "/"), size, packed, offset, method, secret: flags & 1 != 0 });
        i += 46 + name + extra + note;
    }
    (!out.is_empty() || size == 0).then_some(out)
}
/// Programs that do not say otherwise write names as DOS did.
fn old_letter(b: u8) -> char {
    const HIGH: &str = "ÇüéâäàåçêëèïîìÄÅÉæÆôöòûùÿÖÜ¢£¥₧ƒáíóúñÑªº¿⌐¬½¼¡«»░▒▓│┤╡╢╖╕╣║╗╝╜╛┐└┴┬├─┼╞╟╚╔╩╦╠═╬╧╨╤╥╙╘╒╓╫╪┘┌█▄▌▐▀αßΓπΣσµτΦΘΩδ∞φε∩≡±≥≤⌠⌡÷≈°∙·√ⁿ²■\u{a0}";
    if b < 128 {
        b as char
    } else {
        HIGH.chars().nth(b as usize - 128).unwrap_or('?')
    }
}

/// One of the files, if it is no larger than `most`.
pub fn unpack(f: &mut (impl Read + Seek), e: &Entry, most: usize) -> Option<Vec<u8>> {
    if e.secret || e.folder() || e.size > most as u64 || e.packed > most as u64 {
        return None;
    }
    // Its name is written there once more, and may have something else behind it.
    let head = part(f, e.offset, 30).filter(|h| h.starts_with(b"PK\x03\x04"))?;
    let skip = 30 + u16_at(&head, 26)? as u64 + u16_at(&head, 28)? as u64;
    let b = part(f, e.offset + skip, e.packed)?;
    match e.method {
        0 => Some(b),
        8 => miniz_oxide::inflate::decompress_to_vec_with_limit(&b, most).ok(),
        _ => None,
    }
}

/// A few thousand pages, as text.
const MOST_WORDS: usize = 24 << 20;
/// More than anybody reads at a look.
const LONG: usize = 256 << 10;

/// The words of a document, by the ending of its name. `None` for what is none.
pub fn words(f: &mut (impl Read + Seek), ending: &str) -> Option<String> {
    let all = entries(f)?;
    let mut read = |name: &str| {
        let e = all.iter().find(|e| e.name == name)?;
        unpack(f, e, MOST_WORDS).map(|b| String::from_utf8_lossy(&b).into_owned())
    };
    let text = match ending {
        "docx" | "docm" | "dotx" | "dotm" => plain(&read("word/document.xml")?, &["w:p"], &["w:tab", "w:br", "w:cr"], &["w:instrText", "w:delText"]),
        "odt" | "ott" | "odp" | "otp" | "fodt" => {
            plain(&read("content.xml")?, &["text:p", "text:h"], &["text:tab", "text:line-break"], &["office:automatic-styles", "svg:title", "svg:desc", "office:annotation"])
        }
        "pptx" | "pptm" | "ppsx" | "potx" => {
            let mut out = String::new();
            // In the order of their numbers, which is that of most talks.
            for n in 1..=200 {
                let Some(x) = read(&format!("ppt/slides/slide{n}.xml")) else { break };
                let one = plain(&x, &["a:p"], &["a:br", "a:tab"], &[]);
                if !one.trim().is_empty() {
                    out += &format!("— {n} —\n{}\n\n", one.trim());
                }
                if out.len() > LONG {
                    break;
                }
            }
            out
        }
        "xlsx" | "xlsm" | "xltx" => {
            let shared = read("xl/sharedStrings.xml").map(|x| pieces(&x, "si")).unwrap_or_default();
            let sheet = all.iter().map(|e| &e.name).filter(|n| n.starts_with("xl/worksheets/") && n.ends_with(".xml")).min_by_key(|n| (n.len(), n.to_string()))?.clone();
            table(&rows(&read(&sheet)?, &shared))
        }
        "ods" | "ots" => table(&their_rows(&read("content.xml")?)),
        _ => return None,
    };
    let text = text.trim_matches(['\n', '\r']);
    (!text.trim().is_empty()).then(|| cut(text, LONG).to_string())
}
/// The first `n` bytes, or a letter less.
fn cut(s: &str, n: usize) -> &str {
    let mut n = n.min(s.len());
    while !s.is_char_boundary(n) {
        n -= 1;
    }
    &s[..n]
}

/// One piece of XML.
enum Bit<'a> {
    /// Its name, what else is in it, and whether it ends there.
    Open(&'a str, &'a str, bool),
    Close(&'a str),
    Text(&'a str),
}
/// Goes through XML without looking whether it is right.
fn bits(x: &str) -> impl Iterator<Item = Bit<'_>> {
    let mut rest = x;
    std::iter::from_fn(move || loop {
        if rest.is_empty() {
            return None;
        }
        let Some(tag) = rest.strip_prefix('<') else {
            let (text, next) = rest.split_at(rest.find('<').unwrap_or(rest.len()));
            rest = next;
            return Some(Bit::Text(text));
        };
        let end = if tag.starts_with("!--") { tag.find("-->").map(|i| i + 2) } else { tag.find('>') };
        let Some(end) = end else {
            rest = "";
            return None;
        };
        let inner = &tag[..end];
        rest = &tag[end + 1..];
        if inner.starts_with(['?', '!']) {
            continue;
        }
        if let Some(name) = inner.strip_prefix('/') {
            return Some(Bit::Close(name.trim()));
        }
        let whole = inner.ends_with('/');
        let inner = inner.trim_end_matches('/');
        let (name, more) = inner.split_at(inner.find(char::is_whitespace).unwrap_or(inner.len()));
        return Some(Bit::Open(name, more, whole));
    })
}
/// `&amp;` and the like as what they stand for.
fn unquote(s: &str) -> String {
    let (mut out, mut rest) = (String::with_capacity(s.len()), s);
    while let Some(i) = rest.find('&') {
        out += &rest[..i];
        rest = &rest[i..];
        let end = rest.char_indices().take(12).find(|c| c.1 == ';').map(|c| c.0);
        let one = end.and_then(|e| match &rest[1..e] {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            n => {
                let n = n.strip_prefix('#')?;
                let n = n.strip_prefix(['x', 'X']).map_or_else(|| n.parse().ok(), |h| u32::from_str_radix(h, 16).ok());
                n.and_then(char::from_u32)
            }
        });
        match (one, end) {
            (Some(c), Some(e)) => {
                out.push(c);
                rest = &rest[e + 1..];
            }
            _ => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out + rest
}
fn said<'a>(more: &'a str, name: &str) -> Option<&'a str> {
    let mut from = 0;
    while let Some(i) = more[from..].find(name) {
        let i = from + i;
        let rest = &more[i + name.len()..];
        if more[..i].ends_with(char::is_whitespace) {
            if let Some(v) = rest.trim_start().strip_prefix('=').map(str::trim_start) {
                let q = v.chars().next().filter(|c| matches!(c, '"' | '\''))?;
                return v[1..].split(q).next();
            }
        }
        from = i + name.len();
    }
    None
}
/// The text of XML, with a new line after each of `lines`, a gap for each of `gaps` and nothing of what is in `without`.
fn plain(x: &str, lines: &[&str], gaps: &[&str], without: &[&str]) -> String {
    let (mut out, mut deep) = (String::new(), 0);
    for b in bits(x) {
        match b {
            Bit::Open(n, _, false) if without.contains(&n) => deep += 1,
            Bit::Close(n) if without.contains(&n) => deep = (deep - 1i32).max(0),
            _ if deep > 0 => {}
            Bit::Close(n) | Bit::Open(n, _, true) if lines.contains(&n) => out.push('\n'),
            Bit::Open(n, ..) if gaps.contains(&n) => out.push(if n.ends_with("tab") { '\t' } else { '\n' }),
            Bit::Open("text:s", more, _) => out.extend(std::iter::repeat_n(' ', said(more, "text:c").and_then(|n| n.parse().ok()).unwrap_or(1).min(80))),
            // Between two pieces XML may be laid out for reading; within a line nothing is.
            Bit::Text(t) if !(t.trim().is_empty() && t.contains('\n')) => out += &unquote(t),
            _ => {}
        }
        if out.len() > LONG * 2 {
            break;
        }
    }
    out
}
/// The text in each `name`.
fn pieces(x: &str, name: &str) -> Vec<String> {
    let (mut out, mut one, mut sound) = (vec![], None::<String>, 0);
    for b in bits(x) {
        match b {
            Bit::Open(n, _, whole) if n == name => {
                one = (!whole).then(String::new);
                if whole {
                    out.push(String::new());
                }
            }
            Bit::Close(n) if n == name => out.extend(one.take()),
            // How it is said in Japanese.
            Bit::Open("rPh", _, false) => sound += 1,
            Bit::Close("rPh") => sound -= 1,
            Bit::Text(t) if sound == 0 => {
                if let Some(o) = &mut one {
                    *o += &unquote(t);
                }
            }
            _ => {}
        }
    }
    out
}
/// How much of a table there is.
const ROWS: usize = 400;
const COLUMNS: usize = 24;
/// Which column a cell is in: `C7` is the third.
fn column(cell: &str) -> usize {
    cell.bytes().take_while(u8::is_ascii_alphabetic).fold(0usize, |n, b| n.saturating_mul(26).saturating_add((b.to_ascii_uppercase() - b'A') as usize + 1)).saturating_sub(1)
}
/// The cells of a sheet of Excel.
fn rows(x: &str, shared: &[String]) -> Vec<Vec<String>> {
    let (mut out, mut row): (Vec<Vec<String>>, _) = (vec![], vec![]);
    let (mut at, mut kind, mut value, mut inside) = (0, "", String::new(), false);
    for b in bits(x) {
        match b {
            Bit::Open("row", ..) => row = vec![],
            Bit::Close("row") => {
                out.push(std::mem::take(&mut row));
                if out.len() >= ROWS {
                    break;
                }
            }
            Bit::Open("c", more, _) => {
                at = said(more, "r").map_or(row.len(), column);
                kind = said(more, "t").unwrap_or("");
                value.clear();
            }
            Bit::Open("v" | "t", _, false) => inside = true,
            Bit::Close("v" | "t") => inside = false,
            Bit::Text(t) if inside => value += &unquote(t),
            Bit::Close("c") if at < COLUMNS && !value.is_empty() => {
                let v = match kind {
                    "s" => value.trim().parse::<usize>().ok().and_then(|i| shared.get(i)).cloned().unwrap_or_default(),
                    "b" => if value == "1" { "✓" } else { "✗" }.into(),
                    "" | "n" => number(&value),
                    _ => value.clone(),
                };
                row.resize(row.len().max(at + 1), String::new());
                row[at] = v;
            }
            _ => {}
        }
    }
    out
}
/// Excel writes 0.1 + 0.2 with all its digits.
fn number(s: &str) -> String {
    match s.trim().parse::<f64>() {
        Ok(v) if s.len() > 12 => {
            let t = format!("{v:.6}");
            t.trim_end_matches('0').trim_end_matches('.').to_string()
        }
        _ => s.to_string(),
    }
}
/// The cells of the first sheet of LibreOffice.
fn their_rows(x: &str) -> Vec<Vec<String>> {
    let (mut out, mut row): (Vec<Vec<String>>, Vec<String>) = (vec![], vec![]);
    let (mut value, mut times, mut inside, mut note) = (String::new(), 1, false, false);
    for b in bits(x) {
        match b {
            Bit::Close("table:table") => break,
            Bit::Open("table:table-row", ..) => row = vec![],
            Bit::Close("table:table-row") => {
                out.push(std::mem::take(&mut row));
                if out.len() >= ROWS {
                    break;
                }
            }
            Bit::Open("table:table-cell" | "table:covered-table-cell", more, whole) => {
                times = said(more, "table:number-columns-repeated").and_then(|n| n.parse().ok()).unwrap_or(1).min(COLUMNS);
                value.clear();
                inside = !whole;
                if whole {
                    row.extend(std::iter::repeat_n(String::new(), times));
                }
            }
            Bit::Close("table:table-cell" | "table:covered-table-cell") => {
                row.extend(std::iter::repeat_n(value.clone(), times));
                inside = false;
            }
            Bit::Open("office:annotation", _, false) => note = true,
            Bit::Close("office:annotation") => note = false,
            Bit::Text(t) if inside && !note && !t.trim().is_empty() => value += &unquote(t),
            _ => {}
        }
        row.truncate(COLUMNS);
    }
    out
}
/// Cells below each other, in letters that are all as wide.
fn table(rows: &[Vec<String>]) -> String {
    const WIDE: usize = 28;
    let short = |s: &str| {
        let s = s.replace(['\n', '\r', '\t'], " ");
        let n = s.chars().count();
        if n > WIDE {
            s.chars().take(WIDE - 1).chain(['…']).collect()
        } else {
            s
        }
    };
    let rows: Vec<Vec<String>> = rows.iter().map(|r| r.iter().map(|c| short(c.trim())).collect()).collect();
    let mut wide: HashMap<usize, usize> = HashMap::new();
    for (i, c) in rows.iter().flat_map(|r| r.iter().enumerate()) {
        let w = wide.entry(i).or_default();
        *w = (*w).max(c.chars().count());
    }
    let mut out = String::new();
    for r in &rows {
        let mut line = String::new();
        for (i, c) in r.iter().enumerate().filter(|(i, _)| wide.get(i).is_some_and(|w| *w > 0)) {
            line += c;
            line.extend(std::iter::repeat_n(' ', wide[&i] - c.chars().count() + 3));
        }
        out += line.trim_end();
        out.push('\n');
    }
    out.trim_end().to_string()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::io::Cursor;

    /// A ZIP file of so many files, every other one deflated.
    pub fn zip(files: &[(&str, &[u8])]) -> Vec<u8> {
        let (mut out, mut list) = (vec![], vec![]);
        for (i, (name, data)) in files.iter().enumerate() {
            let method = (i % 2 * 8) as u16;
            let packed = if method == 8 { miniz_oxide::deflate::compress_to_vec(data, 6) } else { data.to_vec() };
            let at = out.len() as u32;
            let mut both = vec![];
            both.extend([20u16, 0, method, 0, 0].iter().flat_map(|v| v.to_le_bytes()));
            both.extend([0u32, packed.len() as u32, data.len() as u32].iter().flat_map(|v| v.to_le_bytes()));
            both.extend([name.len() as u16, 0].iter().flat_map(|v| v.to_le_bytes()));
            out.extend(b"PK\x03\x04");
            out.extend(&both);
            out.extend(name.as_bytes());
            out.extend(&packed);
            list.extend(b"PK\x01\x02\x14\x00");
            list.extend(&both);
            list.extend([0u8; 10]);
            list.extend(at.to_le_bytes());
            list.extend(name.as_bytes());
        }
        let at = out.len() as u32;
        out.extend(&list);
        out.extend(b"PK\x05\x06\0\0\0\0");
        out.extend([files.len() as u16; 2].iter().flat_map(|v| v.to_le_bytes()));
        out.extend([list.len() as u32, at].iter().flat_map(|v| v.to_le_bytes()));
        out.extend([4, 0]);
        out.extend(b"note");
        out
    }

    #[test]
    fn a_zip_file_tells_what_is_in_it() {
        let z = zip(&[("a.txt", b"hello"), ("dir/", b""), ("dir/b.txt", &[b'x'; 5000]), ("dir\\c.txt", b"yes yes yes yes")]);
        let mut f = Cursor::new(&z);
        let all = entries(&mut f).unwrap();
        assert_eq!(all.iter().map(|e| (e.name.as_str(), e.size, e.folder())).collect::<Vec<_>>(), [("a.txt", 5, false), ("dir/", 0, true), ("dir/b.txt", 5000, false), ("dir/c.txt", 15, false)]);
        assert_eq!(unpack(&mut f, &all[0], 100).unwrap(), b"hello");
        assert_eq!(unpack(&mut f, &all[3], 100).unwrap(), b"yes yes yes yes");
        assert_eq!(unpack(&mut f, &all[2], 100), None, "more than may be");
        assert_eq!(unpack(&mut f, &all[1], 100), None, "a folder");
    }
    #[test]
    fn what_is_no_zip_file_is_left_alone() {
        for b in [&b""[..], b"PK\x05\x06", b"hello, this is only a text", &[0; 4096]] {
            assert_eq!(entries(&mut Cursor::new(b)), None);
        }
        // One that promises more than there is, wherever it ends.
        let z = zip(&[("a.txt", b"hello"), ("b.txt", b"hello hello hello")]);
        for n in 0..z.len() {
            let mut f = Cursor::new(&z[..n]);
            for e in entries(&mut f).unwrap_or_default() {
                unpack(&mut f, &e, 1000);
            }
        }
        for i in 0..z.len() {
            let mut bad = z.clone();
            bad[i] ^= 0xff;
            let mut f = Cursor::new(&bad);
            for e in entries(&mut f).unwrap_or_default() {
                unpack(&mut f, &e, 1000);
            }
        }
    }
    #[test]
    fn documents_give_their_words() {
        let say = |files: &[(&str, &str)], ending| {
            let files: Vec<(&str, &[u8])> = files.iter().map(|f| (f.0, f.1.as_bytes())).collect();
            words(&mut Cursor::new(zip(&files)), ending)
        };
        let word = "<?xml version=\"1.0\"?><w:document><w:body><w:p><w:r><w:t>Bonjour</w:t></w:r><w:r><w:t xml:space=\"preserve\"> à &amp; tous</w:t></w:r></w:p>\n<w:p/><w:p><w:r><w:tab/><w:t>fin</w:t><w:instrText>PAGE</w:instrText></w:r></w:p></w:body></w:document>";
        assert_eq!(say(&[("word/document.xml", word)], "docx").unwrap(), "Bonjour à & tous\n\n\tfin");
        let open = "<office:document-content><office:body><text:h>Titre</text:h><text:p>a<text:s text:c=\"3\"/>b<text:line-break/>c</text:p></office:body></office:document-content>";
        assert_eq!(say(&[("content.xml", open)], "odt").unwrap(), "Titre\na   b\nc");
        let slide = |t: &str| format!("<p:sld><a:p><a:r><a:t>{t}</a:t></a:r></a:p></p:sld>");
        assert_eq!(say(&[("ppt/slides/slide2.xml", &slide("deux")), ("ppt/slides/slide1.xml", &slide("un"))], "pptx").unwrap(), "— 1 —\nun\n\n— 2 —\ndeux");
        assert_eq!(say(&[("word/document.xml", "<w:p></w:p>")], "docx"), None, "nothing to read");
        assert_eq!(say(&[("other.xml", "x")], "docx"), None);
        assert_eq!(say(&[("word/document.xml", word)], "zip"), None);
    }
    #[test]
    fn sheets_become_tables() {
        let shared = "<sst><si><t>Nom</t></si><si><r><t>Pr</t></r><r><t>ix</t></r><rPh><t>x</t></rPh></si></sst>";
        let sheet = "<worksheet><sheetData><row r=\"1\"><c r=\"A1\" t=\"s\"><v>0</v></c><c r=\"C1\" t=\"s\"><v>1</v></c></row><row r=\"2\"><c r=\"A2\" t=\"inlineStr\"><is><t>Pomme</t></is></c><c r=\"C2\"><v>0.30000000000000004</v></c></row></sheetData></worksheet>";
        let z = zip(&[("xl/sharedStrings.xml", shared.as_bytes()), ("xl/worksheets/sheet1.xml", sheet.as_bytes())]);
        assert_eq!(words(&mut Cursor::new(z), "xlsx").unwrap(), "Nom     Prix\nPomme   0.3");
        let own = "<table:table><table:table-row><table:table-cell><text:p>a</text:p></table:table-cell><table:table-cell table:number-columns-repeated=\"2\"/><table:table-cell><text:p>b</text:p></table:table-cell></table:table-row></table:table>";
        let z = zip(&[("content.xml", own.as_bytes())]);
        assert_eq!(words(&mut Cursor::new(z), "ods").unwrap(), "a   b");
        assert_eq!([column("A1"), column("Z9"), column("AA10"), column("")], [0, 25, 26, 0]);
    }
    #[test]
    fn signs_in_xml_stand_for_others() {
        assert_eq!(unquote("a &lt;b&gt; &#233;&#x1F600; &no; & c"), "a <b> é😀 &no; & c");
        assert_eq!(said(" xr=\"1\" r='B2' t=\"s\"", "r"), Some("B2"));
        assert_eq!(said(" a=\"1\"", "r"), None);
    }
}
