//! Documents by LibreOffice, for computers without Microsoft Office. It runs out of sight and with settings of its own, so one that
//! somebody works with is left alone.
//!
//! From PixelPerch, Copyright (c) 2026 Rover1218, see `LICENSE-PIXELPERCH`.
use super::documents::{LIMIT, LOOK};
use super::office::Made;
use super::{Kind, To, Why};
use crate::lang::xt;
use smooth_platform::util::reg_text;
use std::ffi::OsString;
use std::os::windows::io::AsRawHandle;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::System::JobObjects::*;
use windows::Win32::System::Registry::HKEY_LOCAL_MACHINE;
use windows::Win32::System::Threading::CREATE_NO_WINDOW;

/// Where to get it.
pub const SITE: &str = "https://www.libreoffice.org/download/";

/// The program, if it is on this computer.
fn program() -> Option<PathBuf> {
    let told = reg_text(HKEY_LOCAL_MACHINE, r"SOFTWARE\LibreOffice\UNO\InstallPath", "").filter(|p| !p.is_empty()).map(PathBuf::from);
    let usual = ["ProgramFiles", "ProgramFiles(x86)"].into_iter().filter_map(std::env::var_os).map(|d| PathBuf::from(d).join(r"LibreOffice\program"));
    told.into_iter().chain(usual).map(|d| d.join("soffice.exe")).find(|p| p.is_file())
}
pub fn can(kind: Kind) -> bool {
    !matches!(kind, Kind::Picture | Kind::Sound | Kind::Video) && program().is_some()
}

/// The format in its words. The numbers mean: commas, quotes, UTF-8, from the first line, and a file for every sheet.
fn format(to: To) -> &'static str {
    match to {
        To::Docx => "docx",
        To::Rtf => "rtf",
        To::Txt => "txt:Text (encoded):UTF8",
        To::Xlsx => "xlsx",
        To::Csv => "csv:Text - txt - csv (StarCalc):44,34,76,1,,0,false,true,false,false,false,-1",
        To::Pptx => "pptx",
        _ => "pdf",
    }
}
/// A folder as an address: "file:///E:/a%20b".
fn address(dir: &Path) -> String {
    let mut out = String::from("file:///");
    for b in dir.to_string_lossy().replace('\\', "/").bytes() {
        if b.is_ascii_alphanumeric() || b"/:-_.".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}
fn arguments(kind: Kind, file: &Path, to: To, out: &Path, settings: &Path) -> Vec<OsString> {
    let mut a: Vec<OsString> = vec![format!("-env:UserInstallation={}", address(settings)).into()];
    a.extend(["--headless", "--norestore", "--nolockcheck"].map(OsString::from));
    if kind == Kind::Pdf {
        a.push("--infilter=writer_pdf_import".into());
    }
    a.extend(["--convert-to".into(), format(to).into(), "--outdir".into(), out.into(), file.into()]);
    a
}

/// Whatever is in it ends with it.
struct Job(HANDLE);
impl Job {
    fn new() -> windows::core::Result<Job> {
        unsafe {
            let job = Job(CreateJobObjectW(None, None)?);
            let mut i = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            i.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            SetInformationJobObject(job.0, JobObjectExtendedLimitInformation, &i as *const _ as _, size_of_val(&i) as u32)?;
            Ok(job)
        }
    }
    fn take(&self, p: &Child) -> windows::core::Result<()> {
        unsafe { AssignProcessToJobObject(self.0, HANDLE(p.as_raw_handle())) }
    }
}
impl Drop for Job {
    fn drop(&mut self) {
        let _ = unsafe { CloseHandle(self.0) };
    }
}

/// What it made. With CSV it adds the name of each sheet to that of the file: "file-Sheet1.csv".
fn made(out: &Path, stem: &str) -> Vec<Made> {
    let sheet = |f: &Path| {
        let own = f.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        own.strip_prefix(stem).and_then(|s| s.strip_prefix('-')).unwrap_or_default().to_string()
    };
    let mut all: Vec<Made> = std::fs::read_dir(out).into_iter().flatten().flatten().map(|f| (f.path(), sheet(&f.path()))).collect();
    all.sort();
    all
}
/// Make `to` out of `file`, in the empty folder `out`. `wait` hears how long it takes so far.
pub fn make(kind: Kind, file: &Path, to: To, out: &Path, settings: &Path, stop: &AtomicBool, wait: &dyn Fn(Duration)) -> Result<Vec<Made>, Why> {
    let cannot = Some(xt("LibreOffice cannot convert that file"));
    let program = program().ok_or(Some(xt("This needs Microsoft Office or LibreOffice")))?;
    let job = Job::new().map_err(|_| cannot)?;
    let mut run = Command::new(program);
    run.args(arguments(kind, file, to, out, settings)).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).creation_flags(CREATE_NO_WINDOW.0);
    let mut child = run.spawn().map_err(|_| cannot)?;
    // Nothing runs that could not be ended.
    if job.take(&child).is_err() {
        let _ = child.kill();
        return Err(cannot);
    }
    let since = Instant::now();
    let ended = loop {
        if let Some(how) = child.try_wait().map_err(|_| cannot)? {
            break how;
        }
        if stop.load(Relaxed) {
            return Err(None);
        }
        if since.elapsed() > LIMIT {
            return Err(Some(xt("It took too long")));
        }
        wait(since.elapsed());
        std::thread::sleep(LOOK);
    };
    // If it was cut short, there may be half a file.
    let all = if ended.success() { made(out, &file.file_stem().unwrap_or_default().to_string_lossy()) } else { vec![] };
    if all.is_empty() {
        return Err(cannot);
    }
    Ok(all)
}

#[cfg(test)]
mod tests {
    use super::super::tests::folder;
    use super::*;

    #[test]
    fn it_gets_settings_of_its_own_and_reads_a_pdf_as_text() {
        let a = |kind, to| arguments(kind, Path::new(r"E:\w\a b.pdf"), to, Path::new(r"E:\w\out"), Path::new(r"E:\w\own set"));
        let pdf = a(Kind::Pdf, To::Docx);
        assert_eq!(pdf[0], "-env:UserInstallation=file:///E:/w/own%20set");
        assert!(pdf.contains(&"--infilter=writer_pdf_import".into()) && pdf.contains(&"docx".into()));
        assert_eq!(pdf.last().unwrap(), r"E:\w\a b.pdf");
        assert!(!a(Kind::Document, To::Pdf).iter().any(|x| x.to_string_lossy().starts_with("--infilter")));
    }
    #[test]
    fn the_name_of_each_sheet_is_read_off_its_file() {
        let dir = folder("libre");
        for n in ["a-b-Prices.csv", "a-b-Old.csv"] {
            std::fs::write(dir.join(n), b"1").unwrap();
        }
        let names: Vec<String> = made(&dir, "a-b").into_iter().map(|m| m.1).collect();
        assert_eq!(names, ["Old", "Prices"]);
        let _ = std::fs::remove_dir_all(&dir);
        assert!(made(&dir, "a").is_empty());
    }
}
