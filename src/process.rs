//! Dış programları platformdan bağımsız bulma.
//!
//! Windows'ta `std::process::Command::new("npm")` yalnızca `npm.exe` arar;
//! oysa npm, yarn, pnpm, pipx gibi araçlar Windows'ta `npm.cmd` biçiminde
//! gelir ve "program not found" hatası verir. Burada ad, `which` ile
//! `PATHEXT` uzantıları da denenerek tam yola çözülür. Rust standart
//! kütüphanesi `.cmd`/`.bat` dosyalarını argümanları güvenle kaçırarak
//! çalıştırır; kabuk (`cmd /C`) ile metin birleştirme yapılmaz.

use std::path::PathBuf;

/// Program adını çalıştırılabilir yola çözer.
///
/// - İçinde yol ayırıcı olan ad (`./x`, `C:\x\y.exe`) olduğu gibi döner.
/// - PATH'te bulunursa tam yol döner (Windows'ta `.cmd`/`.bat` dahil).
/// - Bulunamazsa ad olduğu gibi döner; `spawn` hatası anlaşılır kalır.
pub fn resolve_program(name: &str) -> PathBuf {
    let has_separator = name.contains('/') || (cfg!(windows) && name.contains('\\'));
    if name.is_empty() || has_separator {
        return PathBuf::from(name);
    }
    which::which(name).unwrap_or_else(|_| PathBuf::from(name))
}

/// `spawn` hatasını kullanıcıya sade bir cümleye çevirir.
pub fn spawn_error_message(program: &str, err: &std::io::Error) -> String {
    if err.kind() == std::io::ErrorKind::NotFound {
        format!("'{program}' bu bilgisayarda bulunamadı (PATH içinde yok)")
    } else {
        format!("'{program}' başlatılamadı: {err}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_are_kept_as_is() {
        assert_eq!(resolve_program("./yerel"), PathBuf::from("./yerel"));
        assert_eq!(
            resolve_program("/usr/bin/env"),
            PathBuf::from("/usr/bin/env")
        );
    }

    #[test]
    fn unknown_program_falls_back_to_its_name() {
        let name = "nova-olmayan-program-xyz";
        assert_eq!(resolve_program(name), PathBuf::from(name));
    }

    #[cfg(unix)]
    #[test]
    fn program_on_path_resolves_to_full_path() {
        let resolved = resolve_program("sh");
        assert!(resolved.is_absolute(), "{}", resolved.display());
    }

    #[test]
    fn not_found_message_is_plain() {
        let err = std::io::Error::from(std::io::ErrorKind::NotFound);
        assert_eq!(
            spawn_error_message("npm", &err),
            "'npm' bu bilgisayarda bulunamadı (PATH içinde yok)"
        );
    }
}
