//! Kurulu komutları tespit etme modülü.
//! PATH üzerinden çalıştırılabilir dosyaların varlığını kontrol eder.
//!
//! Üç sonuç döndürür: kurulu, kurulu değil ve kontrol edilemedi.
//! "Kontrol edilemedi", komut adının geçersiz olduğu veya PATH bilgisinin
//! kullanılamadığı durumları ifade eder; bu ayrım kullanıcıya yanlış
//! "kurulu değil" bilgisi vermemek için gereklidir.

use std::cell::RefCell;
use std::collections::HashSet;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

/// Bir komutun kurulu olma durumu.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum InstalledStatus {
    /// Komut PATH üzerinde bulundu.
    Installed,
    /// Komut PATH üzerinde yok.
    Missing,
    /// Varlık kontrolü yapılamadı (geçersiz ad, boş PATH, yetki hatası...).
    #[default]
    Unknown,
}

impl InstalledStatus {
    /// Arayüzde gösterilecek kısa işaret.
    pub fn symbol(self) -> &'static str {
        match self {
            InstalledStatus::Installed => "✓",
            InstalledStatus::Missing => "✗",
            InstalledStatus::Unknown => "?",
        }
    }

    /// Durumun Türkçe açıklaması.
    pub fn label(self) -> &'static str {
        match self {
            InstalledStatus::Installed => "Kurulu",
            InstalledStatus::Missing => "Kurulu değil",
            InstalledStatus::Unknown => "Kontrol edilemedi",
        }
    }
}

thread_local! {
    /// PATH klasörlerindeki dosya adları; yalnızca [`many`] sürerken doludur.
    static LISTED: RefCell<Option<HashSet<String>>> = const { RefCell::new(None) };
}

/// Çok sayıda programı arka arkaya ararken PATH klasörlerini bir kez okur.
///
/// Mağazanın yüzlerce programından birkaçı kuruludur. Her biri için her
/// klasöre (Windows'ta her uzantıyla) ayrı ayrı bakmak açılışı saniyelerce
/// geciktirir; adı hiçbir klasörde geçmeyen program doğrudan elenir.
pub fn many<T>(work: impl FnOnce() -> T) -> T {
    let folders = std::env::var_os("PATH").unwrap_or_default();
    LISTED.set(names_in(std::env::split_paths(&folders)));
    let result = work();
    LISTED.set(None);
    result
}

/// Klasörlerdeki dosyaların uzantılı ve uzantısız adları, küçük harfle.
/// Okunamayan bir klasör varsa liste eksiktir ve kullanılmaz.
fn names_in(folders: impl IntoIterator<Item = PathBuf>) -> Option<HashSet<String>> {
    let mut names = HashSet::new();
    for folder in folders {
        let folder = match folder.as_os_str().is_empty() {
            true => PathBuf::from("."),
            false if folder.starts_with("~") => return None,
            false => folder,
        };
        let files = match std::fs::read_dir(folder) {
            Ok(files) => files,
            Err(err) if matches!(err.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) => {
                continue
            }
            Err(_) => return None,
        };
        for file in files {
            let name = PathBuf::from(file.ok()?.file_name());
            for part in [Some(name.as_os_str()), name.file_stem()] {
                names.extend(part.map(|part| part.to_string_lossy().to_lowercase()));
            }
        }
    }
    Some(names)
}

/// PATH'te aranması boşuna mı?
fn is_unlisted(name: &str) -> bool {
    LISTED.with_borrow(|listed| {
        listed
            .as_ref()
            .is_some_and(|names| !names.contains(&name.to_lowercase()))
    })
}

fn on_path(name: &str) -> Result<PathBuf, which::Error> {
    match is_unlisted(name) {
        true => Err(which::Error::CannotFindBinaryPath),
        false => which::which(name),
    }
}

/// Komutun durumunu ve PATH üzerinde çözümlenen yolunu döner.
pub fn resolve(cmd: &str) -> (InstalledStatus, Option<PathBuf>) {
    let trimmed = cmd.trim();
    // Yalnızca boşluk, boşluk içeren veya boş olan giriş bir komut adı değildir.
    if trimmed.is_empty() || trimmed.contains(char::is_whitespace) {
        return (InstalledStatus::Unknown, None);
    }

    // `~/yol` biçimindeki girdiler ev dizinine göre çözülür. PATH'te olmayan
    // bir dosya yolu (`~/.minimax-code/bin/mcode` gibi) için de bu genişletme
    // gerekir; `~` yoksa veya `HOME` tanımlıysa orijinal hâl korunur.
    let expanded = if let Some(rest) = trimmed.strip_prefix("~/") {
        match crate::config::home_dir() {
            Some(home) => home.join(rest),
            None => PathBuf::from(rest),
        }
    } else if trimmed == "~" {
        crate::config::home_dir().unwrap_or_default()
    } else {
        PathBuf::from(trimmed)
    };

    // Komut doğrudan bir yol ise (içinde '/' var) varlığına bak.
    let expanded_text = expanded.as_os_str().to_string_lossy();
    if expanded_text.contains('/') || (cfg!(windows) && expanded_text.contains('\\')) {
        let path = &expanded;
        return match std::fs::metadata(path) {
            Ok(meta) if is_executable(&meta) => {
                (InstalledStatus::Installed, Some(path.to_path_buf()))
            }
            Ok(_) => (InstalledStatus::Missing, None),
            Err(err) if err.kind() == ErrorKind::NotFound => (InstalledStatus::Missing, None),
            Err(_) => (InstalledStatus::Unknown, None),
        };
    }

    // PATH hiç tanımlı değilse arama yapılamaz; bu "kurulu değil" değildir.
    if let Ok(path_var) = std::env::var("PATH") {
        if path_var.trim().is_empty() {
            return (InstalledStatus::Unknown, None);
        }
    } else {
        return (InstalledStatus::Unknown, None);
    }

    match on_path(trimmed) {
        Ok(path) => {
            // npm yer tutucusu / yanlış mimari: “kurulu” sayma; gerçek ikili ara.
            if crate::store::path::is_broken_cli_placeholder(&path)
                || is_another_program(trimmed, &path)
            {
                if let Some(good) = resolve_runnable_fallback(trimmed) {
                    return (InstalledStatus::Installed, Some(good));
                }
                return (InstalledStatus::Missing, None);
            }
            (InstalledStatus::Installed, Some(path))
        }
        Err(which::Error::CannotFindBinaryPath) => {
            // PATH'te yoksa: (1) Nova mağaza bin, (2) yaygın kullanıcı bin
            // dizinleri (pipx/cargo/npm -g sıkça buraya yazar ama PATH'e
            // eklenmemiş olabilir).
            let found = resolve_runnable_fallback(trimmed)
                .or_else(|| resolve_renamed(trimmed, find_exactly));
            match found {
                Some(path) => (InstalledStatus::Installed, Some(path)),
                None => (InstalledStatus::Missing, None),
            }
        }
        // Yetki hatası gibi diğer tüm durumlar "kontrol edilemedi" sayılır.
        Err(_) => (InstalledStatus::Unknown, None),
    }
}

/// PATH'teki ve bilinen klasörlerdeki programlar, ada göre.
pub fn programs() -> Vec<PathBuf> {
    let path = std::env::var_os("PATH").unwrap_or_default();
    let known = crate::config::home_dir().map(|home| known_folders(&home));
    programs_in(std::env::split_paths(&path).chain(known.into_iter().flatten()))
}

/// Klasörlerdeki programlar; aynı addan ilk klasördeki kalır.
fn programs_in(folders: impl IntoIterator<Item = PathBuf>) -> Vec<PathBuf> {
    let mut found = std::collections::BTreeMap::new();
    for folder in folders {
        for file in std::fs::read_dir(folder).into_iter().flatten().flatten() {
            let (name, path) = (file.file_name(), file.path());
            if !found.contains_key(&name)
                && runs_by_name(&path)
                && std::fs::metadata(&path).is_ok_and(|meta| is_executable(&meta))
            {
                found.insert(name, path);
            }
        }
    }
    found.into_values().collect()
}

/// Mağaza / kullanıcı bin’lerinde kırık yer tutucu olmayan ilk eşleşme.
fn resolve_runnable_fallback(cmd: &str) -> Option<PathBuf> {
    if let Some(path) = resolve_in_store(cmd) {
        if !crate::store::path::is_broken_cli_placeholder(&path) {
            return Some(path);
        }
    }
    resolve_in_known_folders(cmd)
}

/// Mağazadan kurulan bir uygulamanın çalıştırılabilir dosyasını bulur.
///
/// Nova mağaza uygulamalarını `$XDG_DATA_HOME/nova/store/<id>/bin/` altına
/// kurar. Bu dizin PATH'te olmadığı için normal PATH araması onları bulamaz;
/// burada mağaza dizini taranır.
fn resolve_in_store(cmd: &str) -> Option<PathBuf> {
    let store_dir = crate::store::store_install_dir()?;
    let entries = std::fs::read_dir(&store_dir).ok()?;
    for entry in entries.flatten() {
        let candidate = entry.path().join("bin").join(cmd);
        if let Ok(meta) = std::fs::metadata(&candidate) {
            if is_executable(&meta) {
                return Some(candidate);
            }
        }
    }
    None
}

/// Programların kurulduğu ama PATH'te olmayabilen klasörler.
///
/// pipx, cargo, npm ve go kullanıcının klasörüne yazar; oturum bunları
/// tanımayabilir. Debian'da sıradan kullanıcının PATH'inde `sbin` yoktur:
/// `iotop` ya da `lynis` kurulu olduğu hâlde bulunamaz.
fn known_folders(home: &Path) -> Vec<PathBuf> {
    // ~/.local/bin gerçek native shim’i npm-global yer tutucusundan önce gelir.
    let mut folders: Vec<PathBuf> = [
        ".local/bin",
        ".cargo/bin",
        "bin",
        ".npm-global/bin",
        "go/bin",
    ]
    .iter()
    .map(|folder| home.join(folder))
    .collect();
    // Bu kurucular kendilerini PATH'e eklemez.
    if let Some(programs) = std::env::var_os("ProgramFiles").filter(|_| cfg!(windows)) {
        let own = ["7-Zip", "LLVM/bin", "CMake/bin"];
        folders.extend(own.map(|folder| Path::new(&programs).join(folder)));
    }
    if cfg!(unix) {
        folders.extend(
            [
                "/usr/local/sbin",
                "/usr/sbin",
                "/sbin",
                "/usr/local/games",
                "/usr/games",
            ]
            .map(PathBuf::from),
        );
    }
    folders
}

/// Bu yoldaki program, aynı adı taşıyan başka bir program mı?
///
/// Debian ve Fedora'da `sg` komutu parola paketinin `newgrp` programına
/// bağlıdır; ast-grep kurulu görünmesin.
fn is_another_program(cmd: &str, path: &Path) -> bool {
    cmd == "sg"
        && path
            .canonicalize()
            .is_ok_and(|real| real.file_name() == Some("newgrp".as_ref()))
}

/// Debian ve Ubuntu'nun başka adla ya da PATH dışına kurduğu programlar.
/// Kendi adları başka bir paketindir ya da eklenti olarak çalışırlar.
const RENAMED: [(&str, &str); 9] = [
    ("bat", "batcat"),
    ("fd", "fdfind"),
    ("fuck", "thefuck"),
    ("todo", "todoman"),
    ("tetris", "tetris-bsd"),
    ("pipes.sh", "pipes"),
    // ImageMagick 6'da `magick` yoktur.
    ("magick", "convert-im6.q16"),
    ("git-absorb", "/usr/lib/git-core/git-absorb"),
    (
        "docker-compose",
        "/usr/libexec/docker/cli-plugins/docker-compose",
    ),
];

/// Programı dağıtımın verdiği adla arar.
fn resolve_renamed(cmd: &str, find: impl Fn(&str) -> Option<PathBuf>) -> Option<PathBuf> {
    let (_, other) = RENAMED.iter().find(|(name, _)| *name == cmd)?;
    find(other)
}

/// Yol ya da PATH'teki ad.
fn find_exactly(name: &str) -> Option<PathBuf> {
    on_path(name)
        .ok()
        .or_else(|| resolve_in_known_folders(name))
}

/// PATH'te bulunmayan programı bilinen klasörlerde arar.
fn resolve_in_known_folders(cmd: &str) -> Option<PathBuf> {
    let home = crate::config::home_dir()?;
    resolve_in(known_folders(&home), cmd)
}

/// Klasörlerin ilkinde bulunan, çalışabilir program.
fn resolve_in(folders: Vec<PathBuf>, cmd: &str) -> Option<PathBuf> {
    for folder in folders {
        let candidate = folder.join(cmd);
        if let Ok(meta) = std::fs::metadata(&candidate) {
            if is_executable(&meta)
                && !crate::store::path::is_broken_cli_placeholder(&candidate)
                && !is_another_program(cmd, &candidate)
            {
                return Some(candidate);
            }
        }
    }
    None
}

/// Unix'te çalıştırılabilirlik bitini kontrol eder.
#[cfg(unix)]
fn is_executable(meta: &std::fs::Metadata) -> bool {
    use std::os::unix::fs::PermissionsExt;
    meta.is_file() && meta.permissions().mode() & 0o111 != 0
}

#[cfg(not(unix))]
fn is_executable(meta: &std::fs::Metadata) -> bool {
    meta.is_file()
}

/// Dosyanın adı bir programın adı mı? Windows çalıştırma izni tutmaz;
/// `System32`deki binlerce `.dll` de klasörde dosyadır.
pub(crate) fn runs_by_name(path: &Path) -> bool {
    let extension = path.extension().unwrap_or_default().to_ascii_lowercase();
    let runs = ["exe", "cmd", "bat", "com"];
    cfg!(not(windows)) || runs.iter().any(|known| extension == *known)
}

/// Verilen komutun kurulu olup olmadığını döner. "Kontrol edilemedi"
/// durumunu da kesin olumsuz olarak raporlar; kesin ayrım için
/// `resolve` kullanılmalıdır.
pub fn is_installed(cmd: &str) -> bool {
    resolve(cmd).0 == InstalledStatus::Installed
}

/// Birden fazla komutun durumunu döner.
pub fn detect_many<'a>(cmds: &'a [&'a str]) -> Vec<(&'a str, InstalledStatus)> {
    cmds.iter().map(|cmd| (*cmd, resolve(cmd).0)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_command_is_unknown() {
        assert_eq!(resolve("").0, InstalledStatus::Unknown);
        assert_eq!(resolve("   ").0, InstalledStatus::Unknown);
    }

    #[test]
    fn command_with_spaces_is_unknown() {
        assert_eq!(resolve("ls -la").0, InstalledStatus::Unknown);
    }

    #[test]
    fn nonexistent_command_is_missing() {
        assert_eq!(
            resolve("bu-comut-kesinlikle-yok-xyz123").0,
            InstalledStatus::Missing
        );
        assert!(!is_installed("bu-comut-kesinlikle-yok-xyz123"));
    }

    #[test]
    fn existing_command_is_installed_on_posix() {
        if cfg!(unix) {
            let (status, path) = resolve("sh");
            if which::which("sh").is_ok() {
                assert_eq!(status, InstalledStatus::Installed);
                assert!(path.is_some());
            }
        }
    }

    #[test]
    fn absolute_path_to_missing_file_is_missing() {
        assert_eq!(
            resolve("/bu/yol/kesinlikle/yok/xyz").0,
            InstalledStatus::Missing
        );
    }

    #[test]
    fn absolute_path_to_non_executable_file_is_missing() {
        let tmp = std::env::temp_dir().join("nova-detection-test.txt");
        std::fs::write(&tmp, "x").expect("test dosyası yazılamadı");
        let result = resolve(tmp.to_str().unwrap()).0;
        std::fs::remove_file(&tmp).ok();
        if cfg!(unix) {
            assert_eq!(result, InstalledStatus::Missing);
        }
    }

    #[cfg(unix)]
    #[test]
    fn programs_are_listed_once_and_by_name() {
        use std::os::unix::fs::PermissionsExt;
        let root = std::env::temp_dir().join(format!("nova-programlar-{}", std::process::id()));
        let folders = [root.join("ilk"), root.join("yok"), root.join("son")];
        for (folder, name, mode) in [
            (0, "ssh", 0o755),
            (2, "ssh", 0o755),
            (2, "htop", 0o755),
            (2, "notlar.txt", 0o644),
        ] {
            std::fs::create_dir_all(&folders[folder]).unwrap();
            let file = folders[folder].join(name);
            std::fs::write(&file, "").unwrap();
            std::fs::set_permissions(&file, std::fs::Permissions::from_mode(mode)).unwrap();
        }
        std::fs::create_dir_all(folders[0].join("klasor")).unwrap();
        let found = programs_in(folders.clone());
        std::fs::remove_dir_all(&root).unwrap();
        // PATH'te önce gelen klasördeki çalışır.
        assert_eq!(found, [folders[2].join("htop"), folders[0].join("ssh")]);
    }

    /// Toplu aramada da tek tek aramadaki sonuç çıkar.
    #[test]
    fn looking_for_many_finds_the_same_programs() {
        let names = ["cargo", "git", "sh", "cmd", "bu-komut-yok-xyz123"];
        let one_by_one: Vec<_> = names.iter().map(|name| resolve(name)).collect();
        let together: Vec<_> = many(|| names.iter().map(|name| resolve(name)).collect());
        assert_eq!(one_by_one, together);
        assert_eq!(together[0].0, InstalledStatus::Installed);
        assert!(LISTED.with_borrow(Option::is_none), "liste eskimesin");
    }

    #[test]
    fn a_library_is_not_a_program_on_windows() {
        assert!(runs_by_name(Path::new("Git.EXE")));
        assert_eq!(runs_by_name(Path::new("kernel32.dll")), cfg!(unix));
        assert_eq!(runs_by_name(Path::new("htop")), cfg!(unix));
    }

    #[test]
    fn folders_are_listed_by_both_names() {
        let root = std::env::temp_dir().join(format!("nova-adlar-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("Bat.EXE"), "").unwrap();
        let names = names_in([root.clone(), root.join("yok")]).unwrap();
        std::fs::remove_dir_all(&root).unwrap();
        assert!(names.contains("bat") && names.contains("bat.exe"));
        // which bu klasörü açar; burada açılmadığı için liste eksik kalırdı.
        assert_eq!(names_in(["~/bin".into()]), None);
    }

    #[test]
    fn store_installed_binary_is_detected() {
        // Mağazadan kurulan uygulamalar PATH'te olmasa da "kurulu" görünmeli.
        let store = crate::store::test_store_dir();
        let app_dir = store.join("test-detect-app");
        let bin = app_dir.join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        let exe = bin.join("nova-test-probe");
        std::fs::write(&exe, b"x").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let (status, path) = resolve("nova-test-probe");
        assert_eq!(status, InstalledStatus::Installed);
        assert_eq!(path, Some(exe));
        let _ = std::fs::remove_dir_all(&app_dir);
    }

    #[test]
    fn user_local_bin_is_detected_without_path() {
        let home = crate::config::home_dir().expect("ev klasörü gerekli");
        let bin = home.join(".local").join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        let exe = bin.join("nova-userbin-probe");
        std::fs::write(&exe, b"x").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        // which::which bulamazsa bile kullanıcı bin'i görünmeli.
        let (status, path) = resolve("nova-userbin-probe");
        assert_eq!(status, InstalledStatus::Installed);
        assert_eq!(path.as_deref(), Some(exe.as_path()));
        let _ = std::fs::remove_file(&exe);
    }

    #[cfg(unix)]
    #[test]
    fn go_and_admin_folders_are_searched_too() {
        // go'nun yazdığı klasör PATH'te olmayabilir; Debian'da sıradan
        // kullanıcının PATH'inde sbin klasörleri yoktur.
        let folders = known_folders(Path::new("/home/ayse"));
        let place = |dir: &str| folders.iter().position(|d| d == Path::new(dir));
        assert!(place("/home/ayse/go/bin").is_some());
        for dir in ["/usr/local/sbin", "/usr/sbin", "/sbin", "/usr/games"] {
            assert!(place(dir) > place("/home/ayse/go/bin"), "{dir}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn another_program_with_the_same_name_is_not_the_app() {
        // Debian ve Fedora'da `sg`, ast-grep değil parola paketinin `newgrp`
        // bağlantısıdır.
        let dir = std::env::temp_dir().join(format!("nova-sg-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for name in ["newgrp", "ast-grep"] {
            std::fs::write(dir.join(name), "x").unwrap();
        }
        let link = dir.join("sg");
        std::os::unix::fs::symlink(dir.join("newgrp"), &link).unwrap();
        for file in ["newgrp", "ast-grep"] {
            use std::os::unix::fs::PermissionsExt;
            let runnable = std::fs::Permissions::from_mode(0o755);
            std::fs::set_permissions(dir.join(file), runnable).unwrap();
        }
        assert!(is_another_program("sg", &link));
        // Fedora'da `/usr/sbin`, `/usr/bin`in kendisidir: PATH'te elenen
        // program bilinen klasörlerde yeniden bulunmaz.
        assert_eq!(resolve_in(vec![dir.clone()], "sg"), None);
        std::fs::remove_file(&link).unwrap();
        std::os::unix::fs::symlink(dir.join("ast-grep"), &link).unwrap();
        assert!(!is_another_program("sg", &link));
        assert_eq!(resolve_in(vec![dir.clone()], "sg"), Some(link));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_program_the_distribution_renamed_is_found() {
        let only = |file: &'static str| move |name: &str| (name == file).then(|| name.into());
        assert_eq!(
            resolve_renamed("bat", only("batcat")),
            Some(PathBuf::from("batcat"))
        );
        assert_eq!(
            resolve_renamed("fd", only("fdfind")),
            Some(PathBuf::from("fdfind"))
        );
        assert_eq!(resolve_renamed("bat", only("fdfind")), None);
        assert_eq!(resolve_renamed("htop", only("htop")), None);
    }

    #[test]
    fn detect_many_returns_pairs() {
        let result = detect_many(&["sh", "bu-comut-yok-xyz"]);
        assert_eq!(result.len(), 2);
        assert_eq!(result[0].0, "sh");
        assert_eq!(result[1].1, InstalledStatus::Missing);
    }

    #[test]
    fn symbol_and_label_are_consistent() {
        assert_eq!(InstalledStatus::Installed.symbol(), "✓");
        assert_eq!(InstalledStatus::Missing.label(), "Kurulu değil");
        assert_eq!(InstalledStatus::Unknown.label(), "Kontrol edilemedi");
    }

    #[test]
    fn tilde_expands_to_home() {
        let home = crate::config::home_dir().expect("ev klasörü gerekli");
        let test_file = home.join(".nova-tilde-test-file");
        std::fs::write(&test_file, "x").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&test_file, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let (status, path) = resolve("~/.nova-tilde-test-file");
        assert_eq!(status, InstalledStatus::Installed);
        assert_eq!(path.as_deref(), Some(test_file.as_path()));
        let _ = std::fs::remove_file(&test_file);
    }

    #[test]
    fn npm_placeholder_is_not_reported_installed_when_real_binary_exists() {
        let home = crate::config::home_dir().expect("ev klasörü gerekli");
        let npm = home.join(".npm-global").join("bin");
        let local = home.join(".local").join("bin");
        std::fs::create_dir_all(&npm).unwrap();
        std::fs::create_dir_all(&local).unwrap();
        let probe = "nova-claude-placeholder-probe";
        let bad = npm.join(probe);
        let good = local.join(probe);
        std::fs::write(
            &bad,
            b"#!/usr/bin/env node\nError: claude native binary not installed.\n",
        )
        .unwrap();
        let mut elf = vec![0x7f, b'E', b'L', b'F'];
        elf.extend_from_slice(&[0; 60]);
        std::fs::write(&good, &elf).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&bad, std::fs::Permissions::from_mode(0o755)).unwrap();
            std::fs::set_permissions(&good, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        // PATH’te npm-global önce olsa bile yer tutucu atlanır; local ELF alınır.
        let old_path = std::env::var_os("PATH");
        let mut paths = vec![npm.clone(), local.clone()];
        if let Some(ref p) = old_path {
            paths.extend(std::env::split_paths(p));
        }
        std::env::set_var("PATH", std::env::join_paths(&paths).unwrap());
        let (status, path) = resolve(probe);
        assert_eq!(status, InstalledStatus::Installed);
        assert_eq!(path.as_deref(), Some(good.as_path()));
        match old_path {
            Some(p) => std::env::set_var("PATH", p),
            None => std::env::remove_var("PATH"),
        }
        let _ = std::fs::remove_file(&bad);
        let _ = std::fs::remove_file(&good);
    }
}
