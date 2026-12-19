//! Derleme betiği: `assets/i18n/*.toml` dil dosyalarını ikiliye gömer.
//!
//! Klasördeki her `.toml` dosyası için `$OUT_DIR/i18n_files.rs` içine bir
//! `include_str!` satırı yazılır. Böylece yeni bir dil eklemek için yalnızca
//! dosyayı klasöre koymak yeter; Rust kodu değişmez. Paketler (deb, rpm, Nix,
//! `cargo install`) ek dosya taşımaz, metinler ikilinin içindedir.

use std::env;
use std::fmt::Write as _;
use std::fs;
use std::path::PathBuf;

fn main() {
    let manifest_dir =
        PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let dir = manifest_dir.join("assets").join("i18n");
    println!("cargo:rerun-if-changed=assets/i18n");

    let mut files: Vec<(String, PathBuf)> = fs::read_dir(&dir)
        .unwrap_or_else(|e| panic!("{} okunamadı: {e}", dir.display()))
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "toml"))
        .filter_map(|path| {
            let stem = path.file_stem()?.to_str()?.to_string();
            Some((stem, path))
        })
        .collect();
    // Sıra kararlı olsun (dosya sistemi sırası değişebilir).
    files.sort();

    let mut out = String::from(
        "/// Gömülü dil dosyaları: `(dosya adı kökü, içerik)`. `build.rs` üretir.\n\
         pub(super) static EMBEDDED_LOCALES: &[(&str, &str)] = &[\n",
    );
    for (stem, path) in &files {
        println!("cargo:rerun-if-changed={}", path.display());
        let path = path.to_str().expect("i18n dosya yolu UTF-8 olmalı");
        writeln!(out, "    ({stem:?}, include_str!({path:?})),").unwrap();
    }
    out.push_str("];\n");

    let out_dir = PathBuf::from(env::var_os("OUT_DIR").expect("OUT_DIR"));
    fs::write(out_dir.join("i18n_files.rs"), out).expect("i18n_files.rs yazılamadı");
}
