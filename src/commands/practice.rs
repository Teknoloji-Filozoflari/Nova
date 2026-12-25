//! Pratik modu — komutları geçici bir deneme klasöründe güvenle denemek.
//!
//! Her alıştırma aynı tohum dosyalarla başlar (Nova-Commands
//! `metadata/practice-sandbox.json` ile aynı içerik; ikisi birlikte değişir).
//! Kullanıcı bu klasörde açılan kabukta komutu yazar; çıkınca Nova
//! alıştırmanın `check` koşulunu klasörde denetler. Klasör sistemin geçici
//! dizinindedir ve pratik kapanınca silinir.
//!
//! Not: bu bir kum havuzu (sandbox) değildir — kabuk kullanıcının kendi
//! yetkileriyle çalışır; yalnızca çalışma klasörü geçici ve tek kullanımlıktır.

use std::fs;
use std::path::{Component, Path, PathBuf};

use super::bank::PracticeCheck;

/// Deneme klasörü tohumu: (göreli yol, içerik).
pub const SEED_FILES: &[(&str, &str)] = &[
    (
        "notlar.txt",
        "merhaba dünya\nalışveriş: ekmek, süt\nmerhaba dünya\ntoplantı saat 10:00\n",
    ),
    ("isimler.txt", "zeynep\nali\nmehmet\nali\nayşe\nzeynep\n"),
    (
        "app.log",
        "2026-12-05 09:00:01 INFO sunucu başladı\n\
         2026-12-05 09:00:05 INFO bağlantı kabul edildi\n\
         2026-12-05 09:01:12 ERROR veritabanına bağlanılamadı\n\
         2026-12-05 09:02:00 WARN yavaş sorgu\n\
         2026-12-05 09:03:30 ERROR zaman aşımı\n\
         2026-12-05 09:04:00 INFO istek tamamlandı\n",
    ),
    (
        "veri.csv",
        "ad,sehir,yas\nayse,istanbul,29\nali,ankara,34\nzeynep,izmir,25\n",
    ),
    ("a.txt", "elma\narmut\nkiraz\n"),
    ("b.txt", "elma\nmuz\nkiraz\n"),
    ("eski.txt", "silinecek dosya\n"),
    ("script.sh", "#!/bin/sh\necho \"Merhaba Nova\"\n"),
    (".gizli", "gizli ayar=1\n"),
    ("proje/README.md", "# Proje\nDeneme projesi.\n"),
    (
        "proje/src/main.rs",
        "fn main() {\n    println!(\"merhaba\");\n}\n",
    ),
    (
        "proje/src/util.rs",
        "pub fn topla(a: i32, b: i32) -> i32 {\n    a + b\n}\n",
    ),
    ("fotograflar/tatil1.jpg", ""),
    ("fotograflar/tatil2.jpg", ""),
];

/// Tohumdaki boş klasörler.
pub const SEED_DIRS: &[&str] = &["fotograflar/eski"];

/// Göreli ve `..` içermeyen yol mu? (Kontroller klasörün dışına çıkamaz.)
pub fn is_safe_relative(path: &str) -> bool {
    let p = Path::new(path);
    !path.is_empty()
        && p.components()
            .all(|c| matches!(c, Component::Normal(_) | Component::CurDir))
}

/// Tohumu `dir` içine yazar (klasör boş ya da yeni olmalı).
pub fn seed_into(dir: &Path) -> std::io::Result<()> {
    for (rel, body) in SEED_FILES {
        let p = dir.join(rel);
        if let Some(parent) = p.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(&p, body)?;
    }
    for rel in SEED_DIRS {
        fs::create_dir_all(dir.join(rel))?;
    }
    Ok(())
}

/// Sistemin geçici dizininde yeni, tohumlanmış bir deneme klasörü açar.
pub fn create_sandbox() -> std::io::Result<PathBuf> {
    let base = std::env::temp_dir();
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let dir = base.join(format!("nova-pratik-{}-{stamp}", std::process::id()));
    fs::create_dir(&dir)?;
    seed_into(&dir)?;
    Ok(dir)
}

/// Deneme klasörünü siler — yalnızca `nova-pratik-` ile başlayan geçici klasörler.
pub fn remove_sandbox(dir: &Path) {
    let ours = dir
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n.starts_with("nova-pratik-"))
        && dir.starts_with(std::env::temp_dir());
    if ours {
        let _ = fs::remove_dir_all(dir);
    }
}

/// Klasörü baştan tohumlar (alıştırmayı sıfırla).
pub fn reset_sandbox(dir: &Path) -> std::io::Result<()> {
    if dir.exists() {
        for entry in fs::read_dir(dir)? {
            let p = entry?.path();
            if p.is_dir() && !p.is_symlink() {
                fs::remove_dir_all(&p)?;
            } else {
                fs::remove_file(&p)?;
            }
        }
    } else {
        fs::create_dir_all(dir)?;
    }
    seed_into(dir)
}

/// Alıştırma koşulu sağlandı mı?
pub fn check_passes(dir: &Path, check: &PracticeCheck) -> bool {
    if !is_safe_relative(&check.path) {
        return false;
    }
    let p = dir.join(&check.path);
    match check.kind.as_str() {
        "exists" => p.exists(),
        "dir" => p.is_dir(),
        "missing" => fs::symlink_metadata(&p).is_err(),
        "symlink" => fs::symlink_metadata(&p).is_ok_and(|m| m.file_type().is_symlink()),
        "executable" => is_executable(&p),
        "contains" => {
            let Ok(body) = fs::read_to_string(&p) else {
                return false;
            };
            let has = check.text.as_deref().is_none_or(|t| body.contains(t));
            let clean = check.absent.as_deref().is_none_or(|t| !body.contains(t));
            has && clean
        }
        _ => false,
    }
}

#[cfg(unix)]
fn is_executable(p: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    fs::metadata(p).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

#[cfg(not(unix))]
fn is_executable(p: &Path) -> bool {
    p.is_file()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(kind: &str, path: &str, text: Option<&str>, absent: Option<&str>) -> PracticeCheck {
        PracticeCheck {
            kind: kind.into(),
            path: path.into(),
            text: text.map(Into::into),
            absent: absent.map(Into::into),
        }
    }

    #[test]
    fn unsafe_paths_are_rejected() {
        assert!(is_safe_relative("proje/src/main.rs"));
        assert!(!is_safe_relative("../etc/passwd"));
        assert!(!is_safe_relative("/etc/passwd"));
        assert!(!is_safe_relative(""));
    }

    #[test]
    fn sandbox_is_seeded_reset_and_removed() {
        let dir = create_sandbox().unwrap();
        assert!(dir.join("proje/src/main.rs").is_file());
        assert!(dir.join("fotograflar/eski").is_dir());
        assert!(check_passes(
            &dir,
            &check("contains", "app.log", Some("ERROR"), None)
        ));
        assert!(!check_passes(
            &dir,
            &check("contains", "app.log", Some("ERROR"), Some("INFO"))
        ));
        assert!(!check_passes(
            &dir,
            &check("missing", "eski.txt", None, None)
        ));
        fs::remove_file(dir.join("eski.txt")).unwrap();
        assert!(check_passes(
            &dir,
            &check("missing", "eski.txt", None, None)
        ));
        // Windows'ta çalıştırma izni yoktur.
        assert_eq!(
            check_passes(&dir, &check("executable", "script.sh", None, None)),
            cfg!(windows)
        );
        reset_sandbox(&dir).unwrap();
        assert!(dir.join("eski.txt").is_file());
        remove_sandbox(&dir);
        assert!(!dir.exists());
    }

    #[test]
    fn remove_ignores_foreign_folders() {
        let foreign = std::env::temp_dir().join(format!("nova-baska-{}", std::process::id()));
        fs::create_dir_all(&foreign).unwrap();
        remove_sandbox(&foreign);
        assert!(foreign.exists());
        let _ = fs::remove_dir_all(&foreign);
    }

    /// Gömülü bankadaki her alıştırma: çözüm kabukta çalışınca kontrol geçer.
    #[cfg(unix)]
    #[test]
    fn embedded_bank_solutions_pass_their_checks() {
        let bank = crate::commands::load_bank().unwrap();
        let mut ran = 0;
        for cmd in &bank.commands {
            for ex in &cmd.practice {
                let tool = ex.solution.split_whitespace().next().unwrap_or("");
                if which::which(tool).is_err() {
                    continue;
                }
                let dir = create_sandbox().unwrap();
                assert!(
                    !check_passes(&dir, &ex.check),
                    "{}: önceden geçiyor",
                    cmd.id
                );
                let _ = std::process::Command::new("sh")
                    .arg("-c")
                    .arg(&ex.solution)
                    .current_dir(&dir)
                    .output();
                assert!(check_passes(&dir, &ex.check), "{}: {}", cmd.id, ex.solution);
                remove_sandbox(&dir);
                ran += 1;
            }
        }
        assert!(ran >= 10, "en az 10 alıştırma çalışmalıydı ({ran})");
    }
}
