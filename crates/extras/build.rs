//! Packs the names of the emojis, which are long in forty languages.
use std::path::Path;
use std::{env, fs};

fn main() {
    println!("cargo:rerun-if-changed=data");
    let out = env::var("OUT_DIR").expect("cargo says where to");
    let mut table = String::from("static NAMES: &[(&str, &[u8])] = &[\n");
    let mut files: Vec<_> = fs::read_dir("data/names").expect("data/names").flatten().map(|f| f.path()).collect();
    files.sort();
    for f in files {
        let code = f.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        // Where lines end with a carriage return too, there would be one behind every last word.
        let text = fs::read_to_string(&f).expect("names are UTF-8").replace('\r', "");
        let to = Path::new(&out).join(format!("{code}.names"));
        fs::write(&to, miniz_oxide::deflate::compress_to_vec(text.as_bytes(), 10)).expect("the packed names can be written");
        table += &format!("    (\"{code}\", include_bytes!(r\"{}\")),\n", to.display());
    }
    fs::write(Path::new(&out).join("names.rs"), table + "];\n").expect("the list of names can be written");
}
