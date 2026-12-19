//! Arşivden kurulan araçların man sayfaları ve kabuk tamamlamaları.
//!
//! Birçok GitHub sürüm arşivi ikilinin yanında `doc/rg.1`, `complete/_rg`,
//! `autocomplete/bat.bash` gibi dosyalar taşır. Paket yöneticisi bunları
//! sisteme koyar; Nova'nın arşiv kurulumu yalnızca ikiliyi alıyordu. Burada
//! bu dosyalar bulunur ve kabukların **kendiliğinden** baktığı kullanıcı
//! dizinlerine kopyalanır (`$XDG_DATA_HOME`, yoksa `~/.local/share`):
//!
//! | Tür | Hedef | Kim okur |
//! | --- | --- | --- |
//! | man | `man/man<N>/<ad>.<N>[.gz]` | man-db: PATH'teki `~/.local/bin` → `~/.local/share/man` |
//! | bash | `bash-completion/completions/<exe>` | bash-completion 2.x, istendiğinde yükler |
//! | zsh | `zsh/site-functions/_<exe>` | `fpath`'e eklenirse (zsh'in kullanıcı için varsayılan dizini yok) |
//! | fish | `fish/vendor_completions.d/<exe>.fish` | fish, kullanıcı vendor tamamlamaları |
//!
//! Kurallar:
//!
//! - Yalnızca düz dosyalar, en fazla [`MAX_EXTRA_BYTES`]; sembolik bağ izlenmez.
//! - İçerik biçimi denetlenir (man: roff başlığı ya da gzip; zsh: `#compdef`;
//!   bash/fish: ikili değil). Yanlış eşleşen bir dosya yerleşmez.
//! - Kullanıcının ya da başka bir paketin dosyasının **üzerine yazılmaz**:
//!   hedef varsa ve bu uygulamanın önceki kurulumuna ait değilse atlanır.
//! - Yazılan her yol kurulum manifest'ine girer; kaldırma ve geri alma
//!   yalnızca bunları, yalnızca bilinen alt dizinlerde siler.

use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

/// Yerleştirilecek bir dosyanın en büyük boyutu.
pub const MAX_EXTRA_BYTES: u64 = 4 * 1024 * 1024;
/// Arşivde aranacak en fazla dizin derinliği.
const MAX_DEPTH: usize = 5;

/// Ek dosyanın türü.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ExtraKind {
    /// Man sayfası; bölüm numarası (`1`–`9`).
    Man(u8),
    /// bash tamamlaması.
    Bash,
    /// zsh tamamlaması.
    Zsh,
    /// fish tamamlaması.
    Fish,
}

impl ExtraKind {
    fn order(self) -> u8 {
        match self {
            Self::Bash => 0,
            Self::Zsh => 1,
            Self::Fish => 2,
            Self::Man(section) => 10 + section,
        }
    }

    /// Kısa etiket (özet satırı).
    pub fn label(self) -> &'static str {
        match self {
            ExtraKind::Man(_) => "man",
            ExtraKind::Bash => "bash",
            ExtraKind::Zsh => "zsh",
            ExtraKind::Fish => "fish",
        }
    }
}

/// Arşivde bulunan bir ek dosya.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Extra {
    /// Tür.
    pub kind: ExtraKind,
    /// Arşivden çıkarılmış kaynak dosya.
    pub source: PathBuf,
    /// Hedef dizindeki dosya adı.
    pub target_name: String,
}

impl Extra {
    /// Veri dizinine göre hedef yol.
    pub fn target(&self, data_dir: &Path) -> PathBuf {
        kind_dir(data_dir, self.kind).join(&self.target_name)
    }
}

fn kind_dir(data_dir: &Path, kind: ExtraKind) -> PathBuf {
    match kind {
        ExtraKind::Man(section) => data_dir.join("man").join(format!("man{section}")),
        ExtraKind::Bash => data_dir.join("bash-completion").join("completions"),
        ExtraKind::Zsh => data_dir.join("zsh").join("site-functions"),
        ExtraKind::Fish => data_dir.join("fish").join("vendor_completions.d"),
    }
}

/// Kullanıcı veri dizini: `$XDG_DATA_HOME`, yoksa `~/.local/share`.
pub fn user_data_dir() -> Option<PathBuf> {
    if let Some(xdg) = std::env::var_os("XDG_DATA_HOME").filter(|v| !v.is_empty()) {
        let path = PathBuf::from(xdg);
        // XDG belirtimi: göreli yol geçersizdir, yok sayılır.
        if path.is_absolute() {
            return Some(path);
        }
    }
    Some(crate::config::home_dir()?.join(".local").join("share"))
}

/// Bir yol, Nova'nın ek dosya yazdığı dizinlerden birinde mi?
///
/// Kaldırma manifest'teki yolları siler; manifest bozulmuş ya da elle
/// değiştirilmiş olsa bile başka bir dosyaya dokunulmasın diye denetlenir.
fn is_extra_location(path: &Path) -> bool {
    let Some(parent) = path.parent() else {
        return false;
    };
    let tail: Vec<String> = parent
        .components()
        .rev()
        .take(2)
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect();
    let [last, before] = tail.as_slice() else {
        return false;
    };
    let man_section = before == "man"
        && last.len() == 4
        && last.starts_with("man")
        && last.as_bytes()[3].is_ascii_digit()
        && last.as_bytes()[3] != b'0';
    man_section
        || (before == "bash-completion" && last == "completions")
        || (before == "zsh" && last == "site-functions")
        || (before == "fish" && last == "vendor_completions.d")
}

/// Dosyanın ilk baytları (en fazla `n`).
fn head(path: &Path, n: usize) -> Option<Vec<u8>> {
    let mut buf = vec![0u8; n];
    let mut file = fs::File::open(path).ok()?;
    let read = file.read(&mut buf).ok()?;
    buf.truncate(read);
    Some(buf)
}

fn is_text(path: &Path) -> bool {
    head(path, 8192).is_some_and(|h| !h.contains(&0))
}

/// `ad.N` ya da `ad.N.gz` ise bölüm numarası.
fn man_section(name: &str) -> Option<u8> {
    let base = name.strip_suffix(".gz").unwrap_or(name);
    let (stem, ext) = base.rsplit_once('.')?;
    if stem.is_empty() || ext.len() != 1 {
        return None;
    }
    let digit = ext.as_bytes()[0];
    (b'1'..=b'9').contains(&digit).then_some(digit - b'0')
}

fn looks_like_man_page(path: &Path, name: &str) -> bool {
    let Some(h) = head(path, 8192) else {
        return false;
    };
    if name.ends_with(".gz") {
        return h.starts_with(&[0x1f, 0x8b]);
    }
    if h.contains(&0) {
        return false;
    }
    // roff: `.TH`, `.Dd`, `.\"` ya da `'\"` ile başlar (boş satırlar hariç).
    let text = String::from_utf8_lossy(&h);
    text.lines()
        .find(|l| !l.trim().is_empty())
        .is_some_and(|l| l.starts_with('.') || l.starts_with("'\\\""))
}

fn looks_like_zsh_completion(path: &Path) -> bool {
    let Some(h) = head(path, 4096) else {
        return false;
    };
    let text = String::from_utf8_lossy(&h);
    text.lines()
        .find(|l| !l.trim().is_empty())
        .is_some_and(|l| l.trim_start().starts_with("#compdef"))
}

/// Bir dosya adının hangi türe ait olduğunu (içerik denetiminden önce) söyler.
fn classify(name: &str, parent: &str, exe: &str) -> Option<(ExtraKind, String)> {
    if let Some(section) = man_section(name) {
        return Some((ExtraKind::Man(section), name.to_string()));
    }
    let parent = parent.to_lowercase();
    let bash_names = [
        format!("{exe}.bash"),
        format!("{exe}.bash-completion"),
        format!("{exe}-completion.bash"),
    ];
    if bash_names.iter().any(|n| n == name) || (name == exe && parent.contains("bash")) {
        return Some((ExtraKind::Bash, exe.to_string()));
    }
    if name == format!("_{exe}") || name == format!("{exe}.zsh") {
        return Some((ExtraKind::Zsh, format!("_{exe}")));
    }
    if name == format!("{exe}.fish") {
        return Some((ExtraKind::Fish, format!("{exe}.fish")));
    }
    None
}

/// Çıkarılmış arşivde `exe` için man sayfalarını ve tamamlamaları bulur.
///
/// Sonuç kararlıdır (dizinler ada göre sıralı gezilir); aynı hedefe giden
/// ikinci dosya atlanır.
pub fn discover(staging: &Path, exe: &str) -> Vec<Extra> {
    let exe = exe.trim();
    if exe.is_empty() || exe.contains(['/', '\\']) || exe.contains(char::is_whitespace) {
        return Vec::new();
    }
    let mut found: Vec<Extra> = Vec::new();
    walk(staging, exe, 0, &mut found);
    // Özet ve testler için sabit sıra: bash, zsh, fish, sonra man bölümleri.
    found.sort_by_key(|e| (e.kind.order(), e.target_name.clone()));
    found
}

fn walk(dir: &Path, exe: &str, depth: usize, found: &mut Vec<Extra>) {
    if depth > MAX_DEPTH {
        return;
    }
    let Ok(read) = fs::read_dir(dir) else {
        return;
    };
    let mut entries: Vec<_> = read.flatten().collect();
    entries.sort_by_key(|e| e.file_name());
    let parent = dir
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    for entry in entries {
        let path = entry.path();
        // Sembolik bağ izlenmez (arşiv dışına işaret edebilir).
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.is_dir() {
            walk(&path, exe, depth + 1, found);
            continue;
        }
        if !meta.is_file() || meta.len() == 0 || meta.len() > MAX_EXTRA_BYTES {
            continue;
        }
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if name.contains(char::is_whitespace) || name.starts_with('.') {
            continue;
        }
        let Some((kind, target_name)) = classify(name, &parent, exe) else {
            continue;
        };
        let valid = match kind {
            ExtraKind::Man(_) => looks_like_man_page(&path, name),
            ExtraKind::Zsh => looks_like_zsh_completion(&path),
            ExtraKind::Bash | ExtraKind::Fish => is_text(&path),
        };
        if !valid {
            continue;
        }
        if found
            .iter()
            .any(|f| f.kind == kind && f.target_name == target_name)
        {
            continue;
        }
        found.push(Extra {
            kind,
            source: path,
            target_name,
        });
    }
}

/// [`place`] sonucu.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Placement {
    /// Yazılan (ya da önceki kurulumdan bu uygulamaya ait olup yenilenen)
    /// hedefler.
    pub placed: Vec<(ExtraKind, PathBuf)>,
    /// Atlanan hedefler ve nedenleri.
    pub skipped: Vec<String>,
}

impl Placement {
    /// Yazılan yollar (manifest için).
    pub fn paths(&self) -> Vec<PathBuf> {
        self.placed.iter().map(|(_, p)| p.clone()).collect()
    }

    /// Özet: `man 2, bash, zsh, fish` gibi; hiçbir şey yazılmadıysa `None`.
    pub fn summary(&self) -> Option<String> {
        if self.placed.is_empty() {
            return None;
        }
        let man = self
            .placed
            .iter()
            .filter(|(k, _)| matches!(k, ExtraKind::Man(_)))
            .count();
        let mut parts = Vec::new();
        if man > 0 {
            parts.push(format!("man {man}"));
        }
        for kind in [ExtraKind::Bash, ExtraKind::Zsh, ExtraKind::Fish] {
            if self.placed.iter().any(|(k, _)| *k == kind) {
                parts.push(kind.label().to_string());
            }
        }
        Some(parts.join(", "))
    }
}

/// Bulunan dosyaları `data_dir` altına kopyalar.
///
/// `owned`, bu uygulamanın önceki kurulumunun yazdığı yollardır (manifest):
/// onların üzerine yazılır; başka bir var olan dosyaya dokunulmaz. Hata
/// kurulumu bozmaz; atlananlar nedenleriyle döner.
pub fn place(extras: &[Extra], data_dir: &Path, owned: &[PathBuf]) -> Placement {
    let mut out = Placement::default();
    for extra in extras {
        let target = extra.target(data_dir);
        match fs::symlink_metadata(&target) {
            Ok(_) if !owned.contains(&target) => {
                out.skipped
                    .push(format!("{} zaten var, dokunulmadı", target.display()));
                continue;
            }
            Ok(meta) if !meta.is_file() => {
                out.skipped
                    .push(format!("{} düz dosya değil, dokunulmadı", target.display()));
                continue;
            }
            _ => {}
        }
        match copy_into(&extra.source, &target) {
            Ok(()) => out.placed.push((extra.kind, target)),
            Err(e) => out
                .skipped
                .push(format!("{} yazılamadı: {e}", target.display())),
        }
    }
    out
}

/// Geçici dosyaya yazıp yerine taşır; yarım dosya bırakmaz.
fn copy_into(source: &Path, target: &Path) -> std::io::Result<()> {
    let dir = target
        .parent()
        .ok_or_else(|| std::io::Error::other("hedefin dizini yok"))?;
    fs::create_dir_all(dir)?;
    let name = target
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let tmp = dir.join(format!(".{name}.nova-tmp"));
    let _ = fs::remove_file(&tmp);
    fs::copy(source, &tmp)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&tmp, fs::Permissions::from_mode(0o644))?;
    }
    fs::rename(&tmp, target).inspect_err(|_| {
        let _ = fs::remove_file(&tmp);
    })
}

/// Manifest'teki ek dosyaları siler.
///
/// Yalnızca bilinen alt dizinlerdeki düz dosyalar silinir; sembolik bağa,
/// dizine ya da başka bir yere dokunulmaz. Boşalan tür dizinleri kalır
/// (kabuklar ve man onları kendisi de oluşturabilir).
pub fn remove(paths: &[PathBuf]) {
    for path in paths {
        if !is_extra_location(path) {
            continue;
        }
        if fs::symlink_metadata(path).is_ok_and(|m| m.is_file()) {
            let _ = fs::remove_file(path);
        }
    }
}

#[cfg(test)]
mod tests;
