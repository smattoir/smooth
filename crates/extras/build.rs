//! Packs the emoji names and fork UI translations for all 40 Smooth languages.
use std::path::Path;
use std::{env, fs};

fn pack_dir(src: &str, suffix: &str, var: &str, out_file: &str) {
    println!("cargo:rerun-if-changed={src}");
    let out = env::var("OUT_DIR").expect("cargo says where to");
    let mut table = format!("static {var}: &[(&str, &[u8])] = &[\n");
    let mut files: Vec<_> = fs::read_dir(src).expect(src).flatten().map(|f| f.path()).filter(|p| p.extension().is_some_and(|e| e == "txt")).collect();
    files.sort();
    for f in files {
        let code = f.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        let text = fs::read_to_string(&f).expect("UTF-8").replace('\r', "");
        let to = Path::new(&out).join(format!("{code}.{suffix}"));
        fs::write(&to, miniz_oxide::deflate::compress_to_vec(text.as_bytes(), 10)).expect("packed data can be written");
        table += &format!("    (\"{code}\", include_bytes!(r\"{}\")),\n", to.display());
    }
    fs::write(Path::new(&out).join(out_file), table + "];\n").expect("table can be written");
}

fn main() {
    pack_dir("data/names", "names", "NAMES", "names.rs");
    pack_dir("lang", "lang", "LANGS", "lang.rs");
}
