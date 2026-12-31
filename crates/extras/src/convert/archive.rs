//! Stream files into a ZIP next to the first original. Never publish a partial archive.
use super::{thread, News, Post, Unfinished};
use std::collections::HashSet;
use std::fs::File;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};
use zip::{write::SimpleFileOptions, ZipWriter};

pub fn compress(post: Post<News>, files: Vec<String>) {
    thread("smart-drop", move || {
        let result = archive(&files).map(|p| p.to_string_lossy().into_owned()).map_err(|e| e.to_string());
        post(News::Archive(result));
    });
}

fn archive(files: &[String]) -> io::Result<PathBuf> {
    let invalid = || io::Error::from(ErrorKind::InvalidInput);
    let first = Path::new(files.first().ok_or_else(invalid)?);
    let dir = first.parent().ok_or_else(invalid)?;
    let stem = first.file_stem().and_then(|s| s.to_str()).ok_or_else(invalid)?;
    let tmp = Unfinished::begin(dir, stem)?;
    let mut zip = ZipWriter::new(File::options().write(true).open(tmp.path())?);
    let mut names = HashSet::new();
    for input in files {
        let path = Path::new(input);
        let mut file = File::open(path).map_err(|e| io::Error::new(e.kind(), format!("{input} · {e}")))?;
        let metadata = file.metadata()?;
        if !metadata.is_file() {
            return Err(invalid());
        }
        let base = path.file_name().and_then(|s| s.to_str()).ok_or_else(invalid)?;
        let mut name = base.to_owned();
        let mut n = 1;
        while !names.insert(name.to_lowercase()) {
            n += 1;
            name = format!("({n}) {base}");
        }
        zip.start_file(name, SimpleFileOptions::default().large_file(metadata.len() >= 0xffff_0000))?;
        io::copy(&mut file, &mut zip)?;
    }
    zip.finish()?.sync_all()?;
    tmp.finish(dir, stem, "zip")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    #[test]
    fn zip_keeps_both_names_and_never_replaces_or_leaves_partial_files() {
        let dir = super::super::tests::folder("smart-drop");
        std::fs::create_dir(dir.join("other")).unwrap();
        let files = ["été.txt", "other/ÉTÉ.txt"].map(|p| dir.join(p).to_string_lossy().into_owned());
        for (i, path) in files.iter().enumerate() {
            std::fs::write(path, [i as u8; 1024]).unwrap();
        }
        let old = dir.join("été.zip");
        std::fs::write(&old, b"old").unwrap();
        let made = archive(&files).unwrap();
        assert_eq!(std::fs::read(old).unwrap(), b"old");
        let mut zip = zip::ZipArchive::new(File::open(made).unwrap()).unwrap();
        assert_eq!(zip.len(), 2);
        for (i, name) in ["été.txt", "(2) ÉTÉ.txt"].iter().enumerate() {
            let mut data = vec![];
            let mut entry = zip.by_name(name).unwrap();
            assert!(entry.compressed_size() < entry.size());
            entry.read_to_end(&mut data).unwrap();
            assert_eq!(data, std::fs::read(&files[i]).unwrap());
        }
        drop(zip);
        assert!(archive(&[files[0].clone(), dir.join("missing").to_string_lossy().into_owned()]).is_err());
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 4);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
