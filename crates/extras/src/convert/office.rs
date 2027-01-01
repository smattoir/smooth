//! Documents, tables and presentations into other formats, by the Microsoft Office on this computer. It works out of sight, with a
//! copy, and runs no macros. An office that somebody works with is left as it is.
//!
//! From PixelPerch, Copyright (c) 2026 Rover1218, see `LICENSE-PIXELPERCH`.
use super::{Kind, To};
use smooth_platform::util::{reg_delete, reg_set_u32, reg_u32};
use smooth_platform::wins;
use std::io::Read;
use std::mem::ManuallyDrop;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Diagnostics::ToolHelp::*;
use windows::Win32::System::Ole::DISPID_PROPERTYPUT;
use windows::Win32::System::Registry::HKEY_CURRENT_USER;
use windows::Win32::System::Threading::{OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE};
use windows::Win32::System::Variant::{VARIANT, VARIANT_0, VARIANT_0_0, VARIANT_0_0_0, VT_ERROR};
use windows::Win32::UI::WindowsAndMessaging::{EnumWindows, GetClassNameW, GetWindowThreadProcessId, IsWindowVisible};

/// An office that is busy is asked again after so long, and for so long. If it should stop, only as long as it takes to clean up.
const AGAIN: Duration = Duration::from_millis(100);
const PATIENCE: Duration = Duration::from_secs(60);
const HURRY: Duration = Duration::from_secs(2);
/// What Excel says when it is busy.
const EXCEL_BUSY: HRESULT = HRESULT(0x800AC472_u32 as i32);
/// By then an office that was told to quit is gone.
const LEAVING: Duration = Duration::from_secs(5);
/// Nobody has it. With it a file that is locked is refused, and nobody is asked for the right one.
const NO_PASSWORD: &str = "\u{1}none";
const MACROS_OFF: i32 = 3;
const UTF8: i32 = 65001;

/// Excel's default separator depends on the PC. Look at complete records outside
/// quoted fields. Prefer a regular separator to decimal commas in a French table.
fn csv_separator(sample: &[u8]) -> Option<u8> {
    let data = sample.strip_prefix(b"\xef\xbb\xbf").unwrap_or(sample);
    if data.contains(&0) || data.get(..4).is_some_and(|s| s.eq_ignore_ascii_case(b"sep=")) {
        return None; // Leave UTF-16 and Excel's own separator directive to Excel.
    }
    let mut quoted = false;
    let mut rows = Vec::new();
    let mut counts = [0usize; 3];
    let separators = b",;\t";
    for &byte in data {
        if byte == b'"' {
            quoted = !quoted;
        } else if !quoted {
            if matches!(byte, b'\r' | b'\n') {
                if counts != [0; 3] {
                    rows.push(counts);
                    counts = [0; 3];
                    if rows.len() == 16 {
                        break;
                    }
                }
            } else if let Some(i) = separators.iter().position(|&s| s == byte) {
                counts[i] += 1;
            }
        }
    }
    if !quoted && counts != [0; 3] {
        rows.push(counts);
    }
    let first = rows.first()?;
    (0..3).filter(|&i| first[i] != 0).max_by_key(|&i| rows.iter().filter(|row| row[i] == first[i]).count()).map(|i| separators[i])
}

fn csv_import(file: &Path) -> Option<(u8, VARIANT)> {
    if !file.extension()?.eq_ignore_ascii_case("csv") {
        return None;
    }
    let mut sample = Vec::new();
    std::fs::File::open(file).ok()?.take(65536).read_to_end(&mut sample).ok()?;
    // The converter puts a BOM on its copy of non-ASCII UTF-8 input.
    let origin = if sample.starts_with(b"\xef\xbb\xbf") { UTF8.into() } else { none() };
    Some((csv_separator(&sample)?, origin))
}

/// The program of the office for a kind of file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Program {
    Word,
    Excel,
    PowerPoint,
}
impl Program {
    fn of(kind: Kind) -> Option<Program> {
        match kind {
            Kind::Document | Kind::Pdf => Some(Program::Word),
            Kind::Sheet => Some(Program::Excel),
            Kind::Slides => Some(Program::PowerPoint),
            Kind::Picture | Kind::Sound | Kind::Video => None,
        }
    }
    fn class(self) -> Result<GUID> {
        let name = match self {
            Program::Word => w!("Word.Application"),
            Program::Excel => w!("Excel.Application"),
            Program::PowerPoint => w!("PowerPoint.Application"),
        };
        unsafe { CLSIDFromProgID(name) }
    }
    fn exe(self) -> &'static str {
        match self {
            Program::Word => "winword.exe",
            Program::Excel => "excel.exe",
            Program::PowerPoint => "powerpnt.exe",
        }
    }
    /// What it calls its open files.
    fn files(self) -> &'static str {
        match self {
            Program::Word => "Documents",
            Program::Excel => "Workbooks",
            Program::PowerPoint => "Presentations",
        }
    }
    /// The `DisplayAlerts` with which it asks nothing.
    fn quiet(self) -> VARIANT {
        match self {
            Program::Word => 0.into(),
            Program::Excel => false.into(),
            Program::PowerPoint => 1.into(),
        }
    }
}
pub fn can(kind: Kind) -> bool {
    Program::of(kind).is_some_and(|p| p.class().is_ok())
}

/// An argument that is left out.
fn none() -> VARIANT {
    let inner = VARIANT_0_0 { vt: VT_ERROR, wReserved1: 0, wReserved2: 0, wReserved3: 0, Anonymous: VARIANT_0_0_0 { scode: DISP_E_PARAMNOTFOUND.0 } };
    VARIANT { Anonymous: VARIANT_0 { Anonymous: ManuallyDrop::new(inner) } }
}
fn text(p: &Path) -> VARIANT {
    VARIANT::from(p.to_string_lossy().as_ref())
}

/// Something in an office, used by the names of what it can do; and whether there is no time to lose.
struct Obj<'a>(IDispatch, &'a AtomicBool);
impl<'a> Obj<'a> {
    fn invoke(&self, name: &str, flags: DISPATCH_FLAGS, args: &[VARIANT]) -> Result<VARIANT> {
        // The last one comes first.
        let mut args: Vec<VARIANT> = args.iter().rev().cloned().collect();
        let mut put = DISPID_PROPERTYPUT;
        let mut params = DISPPARAMS { rgvarg: args.as_mut_ptr(), cArgs: args.len() as u32, ..Default::default() };
        if flags == DISPATCH_PROPERTYPUT {
            params.rgdispidNamedArgs = &mut put;
            params.cNamedArgs = 1;
        }
        let name = HSTRING::from(name);
        let since = Instant::now();
        loop {
            let (mut id, mut out, mut what) = (0, VARIANT::default(), EXCEPINFO::default());
            let done = unsafe {
                self.0.GetIDsOfNames(&GUID::zeroed(), &PCWSTR(name.as_ptr()), 1, 0, &mut id).and_then(|_| self.0.Invoke(id, &GUID::zeroed(), 0, flags, &params, Some(&mut out), Some(&mut what), None))
            };
            let code = match (&done, what.scode) {
                (Err(e), 0) => e.code(),
                (_, code) => HRESULT(code),
            };
            // They are ours to give back, and nothing looks at them after this.
            unsafe {
                ManuallyDrop::drop(&mut what.bstrSource);
                ManuallyDrop::drop(&mut what.bstrDescription);
                ManuallyDrop::drop(&mut what.bstrHelpFile);
            }
            let patience = if self.1.load(Relaxed) { HURRY } else { PATIENCE };
            match done {
                Ok(()) => return Ok(out),
                Err(_) if [RPC_E_CALL_REJECTED, RPC_E_SERVERCALL_RETRYLATER, EXCEL_BUSY].contains(&code) && since.elapsed() < patience => std::thread::sleep(AGAIN),
                Err(_) => return Err(code.into()),
            }
        }
    }
    fn call(&self, name: &str, args: &[VARIANT]) -> Result<VARIANT> {
        self.invoke(name, DISPATCH_METHOD | DISPATCH_PROPERTYGET, args)
    }
    fn set(&self, name: &str, v: VARIANT) -> Result<()> {
        self.invoke(name, DISPATCH_PROPERTYPUT, &[v]).map(|_| ())
    }
    fn object(&self, name: &str, args: &[VARIANT]) -> Result<Obj<'a>> {
        IDispatch::try_from(&self.call(name, args)?).map(|o| Obj(o, self.1))
    }
    fn number(&self, name: &str) -> Result<i32> {
        i32::try_from(&self.call(name, &[])?)
    }
    fn words(&self, name: &str) -> Result<String> {
        BSTR::try_from(&self.call(name, &[])?).map(|s| String::from_utf16_lossy(&s))
    }
}

/// The programs that run: the number of each, that of the one that started it, and its name.
pub(crate) fn processes() -> Vec<(u32, u32, String)> {
    let mut out = vec![];
    unsafe {
        let Ok(all) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return out };
        let mut e = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut more = Process32FirstW(all, &mut e).is_ok();
        while more {
            let n = e.szExeFile.iter().position(|c| *c == 0).unwrap_or(e.szExeFile.len());
            out.push((e.th32ProcessID, e.th32ParentProcessID, String::from_utf16_lossy(&e.szExeFile[..n])));
            more = Process32NextW(all, &mut e).is_ok();
        }
        let _ = CloseHandle(all);
    }
    out
}
/// Those that Windows started for us: they were not there before, and a service of Windows started them, which it does for no program
/// that somebody opens.
pub(crate) fn ours(exe: &str, before: &[u32], now: &[(u32, u32, String)]) -> Vec<u32> {
    let by_service = |parent: u32| now.iter().any(|(id, _, name)| *id == parent && name.eq_ignore_ascii_case("svchost.exe"));
    now.iter().filter(|(id, parent, name)| name.eq_ignore_ascii_case(exe) && !before.contains(id) && by_service(*parent)).map(|p| p.0).collect()
}
/// Whether a window of that office can be seen. A mere question does not count.
fn shows_a_window(pid: u32) -> bool {
    unsafe extern "system" fn look(h: HWND, l: LPARAM) -> BOOL {
        unsafe {
            let (pid, found) = &mut *(l.0 as *mut (u32, bool));
            let mut of = 0;
            GetWindowThreadProcessId(h, Some(&mut of));
            if of == *pid && IsWindowVisible(h).as_bool() {
                let mut class = [0u16; 32];
                let n = GetClassNameW(h, &mut class).max(0) as usize;
                *found |= ["OpusApp", "XLMAIN", "PPTFrameClass", "PP12FrameClass"].contains(&String::from_utf16_lossy(&class[..n]).as_str());
            }
            (!*found).into()
        }
    }
    let mut ask = (pid, false);
    let _ = unsafe { EnumWindows(Some(look), LPARAM(&mut ask as *mut _ as isize)) };
    ask.1
}
/// What Word lets read a PDF. It is a program of its own, and stays when Word is ended.
const READER: &str = "pdfreflow.exe";
/// Which programs are at work for us, so that they can be ended.
#[derive(Default)]
pub struct At {
    office: AtomicU32,
    /// Those of the same kinds that ran already.
    before: Mutex<Vec<u32>>,
}
impl At {
    fn begin(&self, exe: &str) {
        let same = |name: &str| name.eq_ignore_ascii_case(exe) || name.eq_ignore_ascii_case(READER);
        *self.before.lock().unwrap_or_else(|e| e.into_inner()) = processes().into_iter().filter(|p| same(&p.2)).map(|p| p.0).collect();
    }
    fn find(&self, exe: &str) -> Option<u32> {
        ours(exe, &self.before.lock().unwrap_or_else(|e| e.into_inner()), &processes()).first().copied()
    }
    /// Without what reads the PDF for it, Word gives up by itself.
    pub fn end_reader(&self) {
        if self.office.load(Relaxed) != 0 {
            self.find(READER).map(wins::end);
        }
    }
    /// End the office, unless something can be seen of it: a file that was opened in the meantime may have landed there.
    pub fn end(&self) {
        let pid = self.office.load(Relaxed);
        if pid != 0 && !shows_a_window(pid) {
            wins::end(pid);
        }
    }
}
/// Before it reads a PDF Word says that this may take a while, and waits until somebody has seen it. While this is there, it does not.
struct Unsaid {
    key: String,
    was: Option<u32>,
}
impl Unsaid {
    const NAME: &str = "DisableConvertPdfWarning";
    fn new(version: &str) -> Unsaid {
        let key = format!(r"Software\Microsoft\Office\{version}\Word\Options");
        let was = reg_u32(HKEY_CURRENT_USER, &key, Self::NAME);
        let _ = reg_set_u32(HKEY_CURRENT_USER, &key, Self::NAME, 1);
        Unsaid { key, was }
    }
}
impl Drop for Unsaid {
    fn drop(&mut self) {
        match self.was {
            Some(v) => _ = reg_set_u32(HKEY_CURRENT_USER, &self.key, Self::NAME, v),
            None => reg_delete(HKEY_CURRENT_USER, &self.key, Self::NAME),
        }
    }
}
/// Wait until a program that was told to quit is gone, or else the next file would go to one that is closing.
fn wait_gone(pid: u32) {
    unsafe {
        if let Ok(h) = OpenProcess(PROCESS_SYNCHRONIZE, false, pid) {
            WaitForSingleObject(h, LEAVING.as_millis() as u32);
            let _ = CloseHandle(h);
        }
    }
}
/// Somebody works with that office.
pub fn busy(e: &Error) -> bool {
    e.code() == RPC_E_CALL_REJECTED
}

/// A program of the office at work.
struct Office<'a> {
    program: Program,
    app: Obj<'a>,
    /// It was started for this, and nobody else uses it.
    own: bool,
}
impl<'a> Office<'a> {
    fn open(program: Program, at: &At, halt: &'a AtomicBool) -> Result<Office<'a>> {
        let class = program.class()?;
        at.begin(program.exe());
        let app = Obj(unsafe { CoCreateInstance(&class, None, CLSCTX_LOCAL_SERVER) }?, halt);
        at.office.store(at.find(program.exe()).unwrap_or(0), Relaxed);
        let files = app.object(program.files(), &[])?.number("Count")?;
        // PowerPoint says -1 for yes and the others say true, which is -1 as a number.
        let seen = app.number("Visible")? != 0;
        let office = Office { program, app, own: !seen && files == 0 };
        if office.own {
            office.app.set("DisplayAlerts", program.quiet())?;
        } else if program != Program::PowerPoint {
            // There is only ever one PowerPoint, and it opens files without a window. In Word or Excel the copy would be seen.
            return Err(RPC_E_CALL_REJECTED.into());
        }
        Ok(office)
    }
    /// With macros off. What the program did about them before is put back at once.
    fn open_file(&self, file: &Path) -> Result<Obj<'a>> {
        const MACROS: &str = "AutomationSecurity";
        let was = self.app.call(MACROS, &[])?;
        self.app.set(MACROS, MACROS_OFF.into())?;
        let opened = self.open_safe(file);
        let _ = self.app.set(MACROS, was);
        opened
    }
    fn open_safe(&self, file: &Path) -> Result<Obj<'a>> {
        let files = self.app.object(self.program.files(), &[])?;
        match self.program {
            // Without a question about the format, to read only, and not among the recent ones.
            Program::Word => files.object("Open", &[text(file), false.into(), true.into(), false.into(), NO_PASSWORD.into()]),
            // Without asking other files for their numbers, to read only.
            Program::Excel => {
                if let Some((sep, origin)) = csv_import(file) {
                    // This is a private working copy. Parse from row one, with double quotes
                    // and separate empty fields. Never take ownership of ActiveWorkbook.
                    files.call(
                        "OpenText",
                        &[text(file), origin, 1.into(), 1.into(), 1.into(), false.into(), (sep == b'\t').into(), (sep == b';').into(), (sep == b',').into(), false.into(), false.into()],
                    )?;
                    files.object("Item", &[text(Path::new(file.file_name().ok_or(E_INVALIDARG)?))])
                } else {
                    files.object("Open", &[text(file), 0.into(), true.into(), none(), NO_PASSWORD.into()])
                }
            }
            // To read only, without a window.
            Program::PowerPoint => {
                let with_password = format!("{}::{NO_PASSWORD}::", file.to_string_lossy());
                files.object("Open", &[with_password.as_str().into(), (-1).into(), 0.into(), 0.into()])
            }
        }
    }
    fn close_file(&self, file: &Obj) {
        // Without saving it. PowerPoint does not ask.
        let how: &[VARIANT] = if self.program == Program::PowerPoint { &[] } else { &[0.into()] };
        let _ = file.call("Close", how);
    }
}
impl Drop for Office<'_> {
    fn drop(&mut self) {
        if !self.own {
            return;
        }
        match self.app.object(self.program.files(), &[]).and_then(|f| f.number("Count")) {
            Ok(0) => {
                let _ = self.app.call("Quit", &[]);
            }
            // Somebody opened something in the meantime, and it landed in here. Now it is theirs, with its questions.
            Ok(_) => {
                let ask = if self.program == Program::PowerPoint { 2 } else { -1 };
                let _ = self.app.set("DisplayAlerts", ask.into()).and_then(|_| self.app.set("Visible", (-1).into()));
            }
            // It was ended.
            Err(_) => {}
        }
    }
}

/// A file that was made, and what to add to its name if there are several.
pub type Made = (PathBuf, String);

fn word(doc: &Obj, to: To, out: &Path) -> Result<Vec<Made>> {
    let file = out.join(format!("made.{}", to.ending()));
    let format = match to {
        To::Docx => 16,
        To::Rtf => 6,
        To::Txt => 7,
        _ => {
            doc.call("ExportAsFixedFormat", &[text(&file), 17.into()])?;
            return Ok(vec![(file, String::new())]);
        }
    };
    // The fifth keeps it from the recent files.
    let mut args = vec![text(&file), format.into(), none(), none(), false.into()];
    if to == To::Txt {
        args.extend((0..6).map(|_| none()));
        args.push(UTF8.into());
    }
    doc.call("SaveAs2", &args)?;
    Ok(vec![(file, String::new())])
}
/// CSV has room for one sheet, so each gets a file.
fn excel(book: &Obj, to: To, out: &Path) -> Result<Vec<Made>> {
    let file = out.join(format!("made.{}", to.ending()));
    match to {
        To::Xlsx => book.call("SaveAs", &[text(&file), 51.into()])?,
        To::Csv => {
            let sheets = book.object("Worksheets", &[])?;
            let one = |i: i32| {
                let sheet = sheets.object("Item", &[i.into()])?;
                let made = (out.join(format!("{i}.csv")), sheet.words("Name")?);
                sheet.call("SaveAs", &[text(&made.0), 62.into()])?;
                Ok(made)
            };
            return (1..=sheets.number("Count")?).map(one).collect();
        }
        _ => book.call("ExportAsFixedFormat", &[0.into(), text(&file)])?,
    };
    Ok(vec![(file, String::new())])
}
fn powerpoint(show: &Obj, to: To, out: &Path) -> Result<Vec<Made>> {
    let file = out.join(format!("made.{}", to.ending()));
    show.call("SaveAs", &[text(&file), if to == To::Pptx { 24 } else { 32 }.into()])?;
    Ok(vec![(file, String::new())])
}

/// Make `to` out of `file`, in the folder `out`. `at` says who does it.
pub fn make(kind: Kind, file: &Path, to: To, out: &Path, at: &At, stop: &AtomicBool) -> Result<Vec<Made>> {
    let office = Office::open(Program::of(kind).ok_or(E_INVALIDARG)?, at, stop)?;
    let made = if stop.load(Relaxed) { Ok(vec![]) } else { work(&office, kind, file, to, out) };
    let own = office.own;
    // PowerPoint goes only when nothing holds on to it.
    drop(office);
    if own {
        wait_gone(at.office.load(Relaxed));
    }
    made
}
fn work(office: &Office, kind: Kind, file: &Path, to: To, out: &Path) -> Result<Vec<Made>> {
    let unsaid = if kind == Kind::Pdf { Some(Unsaid::new(&office.app.words("Version")?)) } else { None };
    let opened = office.open_file(file)?;
    drop(unsaid);
    let made = match office.program {
        Program::Word => word(&opened, to, out),
        Program::Excel => excel(&opened, to, out),
        Program::PowerPoint => powerpoint(&opened, to, out),
    };
    office.close_file(&opened);
    made
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn csv_uses_the_table_separator_outside_quoted_fields() {
        assert_eq!(csv_separator("thé,10\ncafé,20\n".as_bytes()), Some(b','));
        assert_eq!(csv_separator(b"\xEF\xBB\xBF\"tea; \"\"hot\"\"\nwith milk\",10\r\ncoffee,20"), Some(b','));
        assert_eq!(csv_separator(b"item;price;count\r\ntea;2,40;1\r\ncoffee;1,20;2"), Some(b';'));
        assert_eq!(csv_separator(b"tea\t10,50\r\ncoffee\t12,80"), Some(b'\t'));
        assert_eq!(csv_separator(b"\"tea, coffee\"\r\n"), None);
        assert_eq!(csv_separator(b"sep=;\r\ntea;10"), None);
        assert_eq!(csv_separator(b"\xff\xfet\x00,\x00"), None);
    }

    #[test]
    fn only_an_office_that_was_started_for_us_is_ours() {
        let p = |id, parent, name: &str| (id, parent, name.to_string());
        let now = [p(1, 0, "svchost.exe"), p(2, 0, "explorer.exe"), p(10, 1, "WINWORD.EXE"), p(11, 2, "winword.exe"), p(12, 1, "WinWord.exe")];
        // The first was there before, and the second was opened by somebody.
        assert_eq!(ours("winword.exe", &[10], &now), [12]);
        assert_eq!(ours("winword.exe", &[], &now), [10, 12]);
        assert!(ours("winword.exe", &[10, 12], &now).is_empty() && ours("excel.exe", &[], &now).is_empty());
    }
    #[test]
    fn this_test_is_among_the_programs_that_run() {
        let me = std::process::id();
        assert!(processes().iter().any(|p| p.0 == me));
        assert!(!shows_a_window(me));
    }
    #[test]
    fn pictures_sounds_and_films_need_no_office() {
        assert!(Program::of(Kind::Picture).is_none() && !can(Kind::Video));
        assert_eq!(Program::of(Kind::Pdf), Some(Program::Word));
    }
}
