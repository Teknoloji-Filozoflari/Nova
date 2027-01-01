//! Host’a göre paket yöneticisi seçimi ve PM güncelleme planı.
//!
//! Katalogda tek `install_method` / `install_command` vardır; alternatifler
//! `install_notes` satırlarında (`apt: …`, `dnf: …`, `pacman: …`, `brew: …`,
//! `uv: …`, …) tutulur. Bu modül:
//!
//! 1. Host’ta hangi PM’lerin PATH’te olduğunu tespit eder.
//! 2. OS tercihine göre uygun komutu seçer:
//!    - Arch: **pacman > apt > dnf > nix > pipx > uv > npm > go > cargo > brew**
//!    - diğer Linux: **apt > dnf > pacman > nix > pipx > uv > npm > go > cargo > brew**
//! 3. Kurulu PM uygulamaları için `install` → `upgrade` argv üretir ve
//!    apt/dnf/pacman/brew/npm için “outdated” çıktısından güncelleme adaylarını
//!    bulur.

use super::held::Held;
use crate::settings::Here;
use crate::store::{format_install_command, validate_install_command, InstallMethod, StoreEntry};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::process::{Command, Stdio};
use std::time::Duration;

/// Çalıştığımız işletim sistemi ailesi (tercih sırası için).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HostOs {
    /// Arch Linux ve türevleri (`ID=arch` / `ID_LIKE` içinde arch).
    Arch,
    /// Diğer Linux dağıtımları.
    Linux,
    MacOs,
    Other,
}

/// Host’ta PATH üzerinden görünen paket yöneticileri.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct HostTools {
    pub apt: bool,
    pub dnf: bool,
    pub pacman: bool,
    pub brew: bool,
    pub pipx: bool,
    pub uv: bool,
    pub npm: bool,
    pub cargo: bool,
    pub nix: bool,
    pub go: bool,
    pub winget: bool,
    /// Termux'un `pkg`si; FreeBSD'dekiyle ilgisi yoktur.
    pub pkg: bool,
    pub flatpak: bool,
    pub snap: bool,
    /// Hazır Linux programlarının aradığı kitaplık yerinde mi? Alpine gibi
    /// dağıtımlarda yoktur.
    pub glibc: bool,
}

impl HostTools {
    /// `which` ile gerçek host’u tarar.
    pub fn detect() -> Self {
        let termux = std::env::var_os("TERMUX_VERSION").is_some();
        Self {
            glibc: std::path::Path::new("/lib64/ld-linux-x86-64.so.2").exists(),
            ..Self::found(|name| which::which(name).is_ok(), termux)
        }
    }

    /// Termux'ta `apt` de vardır ama `sudo` ile çalışmaz; orada paketler
    /// `pkg` ile kurulur.
    fn found(has: impl Fn(&str) -> bool, termux: bool) -> Self {
        Self {
            apt: !termux && has("apt"),
            dnf: has("dnf"),
            pacman: has("pacman"),
            brew: has("brew"),
            pipx: has("pipx"),
            uv: has("uv"),
            npm: has("npm"),
            cargo: has("cargo"),
            nix: has("nix"),
            go: has("go"),
            winget: has("winget"),
            pkg: termux && has("pkg"),
            flatpak: has("flatpak"),
            snap: has("snap"),
            glibc: false,
        }
    }

    /// Testler için sabit bir küme (dnf/pacman/uv kapalı).
    pub fn from_flags(apt: bool, brew: bool, pipx: bool, npm: bool, cargo: bool) -> Self {
        Self {
            apt,
            dnf: false,
            pacman: false,
            brew,
            pipx,
            uv: false,
            npm,
            cargo,
            ..Self::default()
        }
    }

    /// nix bayrağını ayarlar (builder).
    pub fn with_nix(mut self, nix: bool) -> Self {
        self.nix = nix;
        self
    }

    /// dnf bayrağını ayarlar (builder).
    pub fn with_dnf(mut self, dnf: bool) -> Self {
        self.dnf = dnf;
        self
    }

    /// pacman bayrağını ayarlar (builder).
    pub fn with_pacman(mut self, pacman: bool) -> Self {
        self.pacman = pacman;
        self
    }

    /// uv bayrağını ayarlar (builder).
    pub fn with_uv(mut self, uv: bool) -> Self {
        self.uv = uv;
        self
    }

    /// Verilen yöntem host’ta çalıştırılabilir mi?
    pub fn supports(&self, method: InstallMethod) -> bool {
        match method {
            InstallMethod::Apt => self.apt,
            InstallMethod::Dnf => self.dnf,
            InstallMethod::Pacman => self.pacman,
            InstallMethod::Brew => self.brew,
            InstallMethod::Pipx => self.pipx,
            InstallMethod::Uv => self.uv,
            InstallMethod::Npm => self.npm,
            InstallMethod::Cargo => self.cargo,
            InstallMethod::Nix => self.nix,
            InstallMethod::Go => self.go,
            InstallMethod::Winget => self.winget,
            InstallMethod::Pkg => self.pkg,
            InstallMethod::Manual | InstallMethod::DownloadArchive => false,
        }
    }
}

/// Seçilen kurulum planı (yöntem + kabuksuz argv).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstallPlan {
    pub method: InstallMethod,
    pub argv: Vec<String>,
}

impl InstallPlan {
    pub fn rendered(&self) -> String {
        format_install_command(&self.argv)
    }

    /// Argv `sudo` ile mi başlıyor?
    pub fn uses_sudo(&self) -> bool {
        self.argv.first().map(String::as_str) == Some("sudo")
    }

    /// TUI’yi askıya alıp gerçek TTY ile çalıştırmak gerekir mi?
    ///
    /// `sudo` parola isterse (önbellekte değilse) ham modda parola okunamaz;
    /// apt/dnf/pacman planlarında kimlik bilgisi yoksa `true` döner.
    pub fn needs_tty_suspend(&self) -> bool {
        if !self.method.needs_elevated_tty() && !self.uses_sudo() {
            return false;
        }
        if !self.uses_sudo() {
            // Kök kullanıcısı / sudo’suz apt|dnf|pacman — TTY askısı gerekmez.
            return false;
        }
        !sudo_credentials_cached()
    }
}

/// Paket yöneticisi ile güncelleme planı (`U` sonrası ↑).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PmUpdatePlan {
    pub method: InstallMethod,
    pub argv: Vec<String>,
    /// UI’de gösterilecek kısa ipucu (ör. paket adı veya “brew upgrade”).
    pub hint: String,
}

impl PmUpdatePlan {
    pub fn rendered(&self) -> String {
        format_install_command(&self.argv)
    }

    pub fn as_install_plan(&self) -> InstallPlan {
        InstallPlan {
            method: self.method,
            argv: self.argv.clone(),
        }
    }

    pub fn needs_tty_suspend(&self) -> bool {
        self.as_install_plan().needs_tty_suspend()
    }
}

/// `sudo -n true` ile parola önbelleği / NOPASSWD kontrolü.
pub fn sudo_credentials_cached() -> bool {
    Command::new("sudo")
        .args(["-n", "true"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

/// Host OS tahmini (macOS / Arch / diğer Linux).
///
/// Arch: `/etc/os-release` içinde `ID=arch` veya `ID_LIKE` … `arch`, ya da
/// `/etc/arch-release` dosyasının varlığı.
pub fn detect_host_os() -> HostOs {
    if cfg!(target_os = "macos") {
        HostOs::MacOs
    } else if cfg!(target_os = "linux") {
        if is_arch_linux() {
            HostOs::Arch
        } else {
            HostOs::Linux
        }
    } else {
        HostOs::Other
    }
}

/// Arch Linux (ve `ID_LIKE=arch` türevleri) mi?
pub fn is_arch_linux() -> bool {
    if fs::metadata("/etc/arch-release").is_ok() {
        return true;
    }
    let Ok(text) = fs::read_to_string("/etc/os-release") else {
        return false;
    };
    parse_os_release_is_arch(&text)
}

/// Test edilebilir os-release ayrıştırıcısı.
pub fn parse_os_release_is_arch(text: &str) -> bool {
    let mut id = None;
    let mut id_like = None;
    for line in text.lines() {
        let line = line.trim();
        if let Some(rest) = line.strip_prefix("ID=") {
            id = Some(unquote_os_release(rest));
        } else if let Some(rest) = line.strip_prefix("ID_LIKE=") {
            id_like = Some(unquote_os_release(rest));
        }
    }
    if id.as_deref() == Some("arch") {
        return true;
    }
    id_like
        .as_deref()
        .is_some_and(|s| s.split_whitespace().any(|t| t == "arch"))
}

fn unquote_os_release(value: &str) -> String {
    let v = value.trim();
    if (v.starts_with('"') && v.ends_with('"')) || (v.starts_with('\'') && v.ends_with('\'')) {
        v[1..v.len() - 1].to_string()
    } else {
        v.to_string()
    }
}

/// OS’e göre tercih sırası (soldan sağa yüksek öncelik).
///
/// Arch: **pacman > apt > dnf > nix > pipx > uv > npm > go > cargo > brew**.
/// Diğer Linux: **apt > dnf > pacman > nix > pipx > uv > npm > go > cargo > brew**.
/// macOS’ta brew öne alınır; uv pipx’ten sonra gelir.
pub fn preferred_methods(os: HostOs) -> &'static [InstallMethod] {
    match os {
        HostOs::Arch => &[
            InstallMethod::Pacman,
            InstallMethod::Apt,
            InstallMethod::Dnf,
            InstallMethod::Nix,
            InstallMethod::Pipx,
            InstallMethod::Uv,
            InstallMethod::Npm,
            InstallMethod::Go,
            InstallMethod::Cargo,
            InstallMethod::Brew,
        ],
        // Dizide olmayan yöntem hiç denenmez; Windows ve Termux buraya düşer.
        HostOs::Linux | HostOs::Other => &[
            InstallMethod::Winget,
            InstallMethod::Pkg,
            InstallMethod::Apt,
            InstallMethod::Dnf,
            InstallMethod::Pacman,
            InstallMethod::Nix,
            InstallMethod::Pipx,
            InstallMethod::Uv,
            InstallMethod::Npm,
            InstallMethod::Go,
            InstallMethod::Cargo,
            InstallMethod::Brew,
        ],
        HostOs::MacOs => &[
            InstallMethod::Brew,
            InstallMethod::Nix,
            InstallMethod::Pipx,
            InstallMethod::Uv,
            InstallMethod::Npm,
            InstallMethod::Go,
            InstallMethod::Cargo,
            InstallMethod::Apt,
            InstallMethod::Dnf,
            InstallMethod::Pacman,
        ],
    }
}

/// `install_notes` satırlarından desteklenen PM seçeneklerini çıkarır.
///
/// Tanınan etiketler: `apt`, `dnf`, `pacman`, `brew`, `pipx`, `uv`, `npm`,
/// `cargo`, `nix`, `go`. `curl` / `pip` / `gh` / `Resmî` yok sayılır.
pub fn parse_notes_options(notes: &str) -> Vec<InstallPlan> {
    let mut out = Vec::new();
    for raw in notes.lines() {
        // `#` yorum başlatır, ama yalnızca satır başında ya da boşluktan
        // sonra: `nixpkgs#ripgrep` gibi argümanlar bölünmez.
        let line = strip_note_comment(raw).trim();
        if line.is_empty() {
            continue;
        }
        let Some((label, rest)) = line.split_once(':') else {
            continue;
        };
        let label = label.trim().to_ascii_lowercase();
        let method = match label.as_str() {
            "apt" => InstallMethod::Apt,
            "dnf" => InstallMethod::Dnf,
            "pacman" => InstallMethod::Pacman,
            "brew" => InstallMethod::Brew,
            "pipx" => InstallMethod::Pipx,
            "uv" => InstallMethod::Uv,
            "npm" => InstallMethod::Npm,
            "cargo" => InstallMethod::Cargo,
            "nix" => InstallMethod::Nix,
            "go" => InstallMethod::Go,
            _ => continue,
        };
        let cmd = rest.trim();
        if cmd.is_empty() {
            continue;
        }
        let mut argv = split_command_line(cmd);
        if argv.is_empty() {
            continue;
        }
        if method == InstallMethod::Apt {
            ensure_sys_yes(&mut argv, "install");
        }
        if method == InstallMethod::Dnf {
            ensure_sys_yes(&mut argv, "install");
        }
        if method == InstallMethod::Pacman {
            ensure_pacman_noconfirm(&mut argv);
        }
        if method == InstallMethod::Nix {
            ensure_nix_features(&mut argv);
        }
        if validate_install_command(method, &argv).is_ok() {
            out.push(InstallPlan { method, argv });
        }
    }
    out
}

/// `install_notes` içindeki `AUR: paru -S NAME` (ya da `yay -S NAME`)
/// satırından AUR paket adını döner.
///
/// Nova-Store, Arch resmi depolarında (core/extra) olmayan paketleri
/// `pacman:` yerine bu satırla yazar; Nova AUR paketlerini kendisi kurmaz.
pub fn aur_package_name(notes: &str) -> Option<String> {
    for raw in notes.lines() {
        let line = strip_note_comment(raw).trim();
        let Some((label, rest)) = line.split_once(':') else {
            continue;
        };
        if !label.trim().eq_ignore_ascii_case("aur") {
            continue;
        }
        let argv = split_command_line(rest.trim());
        let Some(pos) = argv.iter().position(|a| a == "-S") else {
            continue;
        };
        if let Some(name) = argv[pos + 1..].iter().find(|a| !a.starts_with('-')) {
            return Some(name.clone());
        }
    }
    None
}

/// Arch’ta paket yalnızca AUR’daysa (host’ta çalışacak hiçbir resmi
/// plan yok, notlarda `AUR:` satırı var) AUR paket adını döner.
///
/// Böyle bir kayıtta Nova kurulumu başlatmaz: `pacman -S` “hedef
/// bulunamadı” ile, `apt` ise “bulunamadı” ile düşerdi. Kullanıcıya AUR
/// komutu gösterilir.
pub fn aur_only_package(entry: &StoreEntry, host: &HostTools, os: HostOs) -> Option<String> {
    if os != HostOs::Arch || !entry.install_method.is_package_manager() {
        return None;
    }
    let notes = entry.install_notes.as_deref()?;
    let name = aur_package_name(notes)?;
    let primary_runs = entry.install_command.is_some() && host.supports(entry.install_method);
    let note_runs = parse_notes_options(notes)
        .iter()
        .any(|plan| host.supports(plan.method));
    if primary_runs || note_runs {
        None
    } else {
        Some(name)
    }
}

/// [`aur_only_package`] için kullanıcıya gösterilen açıklama.
pub fn aur_only_message(app_name: &str, aur_name: &str) -> String {
    format!(
        "'{app_name}' Arch resmi depolarında yok, yalnızca AUR’da. Nova AUR \
         paketlerini kendisi derleyip kurmaz; PKGBUILD’i inceleyip bir terminalde \
         kurabilirsiniz: paru -S {aur_name} (ya da yay -S {aur_name})"
    )
}

/// Katalog birincili + notes alternatiflerinden host’a uyan planı seçer.
///
/// Host’ta hiç uygun PM yoksa birincil planı (katalog) döner; kurulum
/// sırasında “PM bulunamadı” hatası yine anlaşılır kalır.
pub fn resolve_install_plan(
    entry: &StoreEntry,
    host: &HostTools,
    os: HostOs,
) -> Option<InstallPlan> {
    if !entry.install_method.is_package_manager() {
        return None;
    }
    let mut by_method: BTreeMap<InstallMethod, InstallPlan> = BTreeMap::new();

    if let Some(argv) = entry.install_command.as_ref() {
        if validate_install_command(entry.install_method, argv).is_ok() {
            by_method.insert(
                entry.install_method,
                InstallPlan {
                    method: entry.install_method,
                    argv: argv.clone(),
                },
            );
        }
    }
    if let Some(notes) = entry.install_notes.as_deref() {
        for plan in parse_notes_options(notes) {
            by_method.entry(plan.method).or_insert(plan);
        }
    }

    for method in preferred_methods(os) {
        if host.supports(*method) {
            if let Some(plan) = by_method.remove(method) {
                return Some(plan);
            }
        }
    }

    // Hiçbiri host’ta yok: katalog birinciline düş.
    by_method.remove(&entry.install_method).or_else(|| {
        entry.install_command.as_ref().map(|argv| InstallPlan {
            method: entry.install_method,
            argv: argv.clone(),
        })
    })
}

/// Kurulum argv’sinden güncelleme argv’si üretir.
pub fn upgrade_argv(method: InstallMethod, install_argv: &[String]) -> Option<Vec<String>> {
    if install_argv.is_empty() {
        return None;
    }
    match method {
        InstallMethod::Pipx => {
            // pipx install [flags…] PKG → pipx upgrade PKG
            let pkg = package_token(install_argv, "install")?;
            Some(vec!["pipx".into(), "upgrade".into(), pkg])
        }
        // Aynı komut yeni sürümü kurar.
        InstallMethod::Go => Some(install_argv.to_vec()),
        InstallMethod::Nix => {
            // nix profile install nixpkgs#ATTR → nix profile upgrade ATTR
            let attr = nix_attr(install_argv)?;
            Some(nix_profile_argv("upgrade", attr))
        }
        InstallMethod::Uv => {
            // uv tool install [flags…] PKG → uv tool upgrade PKG
            let pkg = uv_package_name(install_argv)?;
            Some(vec!["uv".into(), "tool".into(), "upgrade".into(), pkg])
        }
        InstallMethod::Npm => {
            // npm install|-i -g PKG → npm update -g PKG
            let pkg = package_token(install_argv, "install")
                .or_else(|| package_token(install_argv, "i"))?;
            Some(vec!["npm".into(), "update".into(), "-g".into(), pkg])
        }
        InstallMethod::Brew => {
            // brew install FORMULA → brew upgrade FORMULA
            let formula = package_token(install_argv, "install")?;
            Some(vec!["brew".into(), "upgrade".into(), formula])
        }
        InstallMethod::Apt => {
            // sudo apt install -y PKG → sudo apt install --only-upgrade -y PKG
            let pkg = sys_package_name(install_argv)?;
            let mut out = Vec::new();
            if install_argv.first().map(String::as_str) == Some("sudo") {
                out.push("sudo".into());
            }
            out.extend([
                "apt".into(),
                "install".into(),
                "--only-upgrade".into(),
                "-y".into(),
                pkg,
            ]);
            Some(out)
        }
        InstallMethod::Dnf => {
            // sudo dnf install -y PKG → sudo dnf upgrade -y PKG
            let pkg = sys_package_name(install_argv)?;
            let mut out = Vec::new();
            if install_argv.first().map(String::as_str) == Some("sudo") {
                out.push("sudo".into());
            }
            out.extend(["dnf".into(), "upgrade".into(), "-y".into(), pkg]);
            Some(out)
        }
        InstallMethod::Pacman => {
            // sudo pacman -S --noconfirm PKG → aynı (kurulu paketi yükseltir)
            let pkg = sys_package_name(install_argv)?;
            let mut out = Vec::new();
            if install_argv.first().map(String::as_str) == Some("sudo") {
                out.push("sudo".into());
            }
            out.extend(["pacman".into(), "-S".into(), "--noconfirm".into(), pkg]);
            Some(out)
        }
        InstallMethod::Cargo => {
            // cargo install … → aynı argv + --force (yoksa)
            let mut out = install_argv.to_vec();
            if !out.iter().any(|a| a == "--force") {
                let pos = out.iter().position(|a| a == "install")?;
                out.insert(pos + 1, "--force".into());
            }
            Some(out)
        }
        InstallMethod::Winget => {
            let id = winget_id(install_argv)?;
            Some(argv(&[
                "winget", "upgrade", "-e", "--id", &id, "-s", "winget",
            ]))
        }
        // `pkg install` kurulu paketi yeniler.
        InstallMethod::Pkg => Some(install_argv.to_vec()),
        InstallMethod::Manual | InstallMethod::DownloadArchive => None,
    }
}

/// Kurulum argv’sinden kaldırma argv’si üretir.
pub fn uninstall_argv(method: InstallMethod, install_argv: &[String]) -> Option<Vec<String>> {
    if install_argv.is_empty() {
        return None;
    }
    match method {
        InstallMethod::Pipx => {
            let pkg = package_token(install_argv, "install")?;
            Some(vec!["pipx".into(), "uninstall".into(), pkg])
        }
        InstallMethod::Uv => {
            let pkg = uv_package_name(install_argv)?;
            Some(vec!["uv".into(), "tool".into(), "uninstall".into(), pkg])
        }
        InstallMethod::Nix => {
            let attr = nix_attr(install_argv)?;
            Some(nix_profile_argv("remove", attr))
        }
        InstallMethod::Npm => {
            let pkg = package_token(install_argv, "install")
                .or_else(|| package_token(install_argv, "i"))?;
            Some(vec!["npm".into(), "uninstall".into(), "-g".into(), pkg])
        }
        InstallMethod::Brew => {
            let formula = package_token(install_argv, "install")?;
            Some(vec!["brew".into(), "uninstall".into(), formula])
        }
        InstallMethod::Apt => {
            let pkg = sys_package_name(install_argv)?;
            let mut out = Vec::new();
            if install_argv.first().map(String::as_str) == Some("sudo") {
                out.push("sudo".into());
            }
            out.extend(["apt".into(), "remove".into(), "-y".into(), pkg]);
            Some(out)
        }
        InstallMethod::Dnf => {
            let pkg = sys_package_name(install_argv)?;
            let mut out = Vec::new();
            if install_argv.first().map(String::as_str) == Some("sudo") {
                out.push("sudo".into());
            }
            out.extend(["dnf".into(), "remove".into(), "-y".into(), pkg]);
            Some(out)
        }
        InstallMethod::Pacman => {
            let pkg = sys_package_name(install_argv)?;
            let mut out = Vec::new();
            if install_argv.first().map(String::as_str) == Some("sudo") {
                out.push("sudo".into());
            }
            out.extend(["pacman".into(), "-R".into(), "--noconfirm".into(), pkg]);
            Some(out)
        }
        InstallMethod::Cargo => {
            let pkg = cargo_package_name(install_argv)?;
            Some(vec!["cargo".into(), "uninstall".into(), pkg])
        }
        InstallMethod::Winget => {
            let id = winget_id(install_argv)?;
            Some(argv(&[
                "winget",
                "uninstall",
                "-e",
                "--id",
                &id,
                "-s",
                "winget",
            ]))
        }
        InstallMethod::Pkg => {
            let package = sys_package_name(install_argv)?;
            Some(argv(&["pkg", "uninstall", "-y", &package]))
        }
        // go'nun kaldırma komutu yoktur.
        InstallMethod::Go | InstallMethod::Manual | InstallMethod::DownloadArchive => None,
    }
}

/// Kaldırma argv doğrulaması.
pub fn validate_uninstall_command(method: InstallMethod, argv: &[String]) -> Result<(), String> {
    if argv.is_empty() {
        return Err("uninstall argv boş".into());
    }
    let program = argv[0].as_str();
    match method {
        InstallMethod::Pipx
            if program == "pipx" && argv.get(1).map(String::as_str) == Some("uninstall") =>
        {
            Ok(())
        }
        InstallMethod::Uv
            if program == "uv"
                && argv.get(1).map(String::as_str) == Some("tool")
                && argv.get(2).map(String::as_str) == Some("uninstall") =>
        {
            Ok(())
        }
        InstallMethod::Nix if program == "nix" => {
            crate::store::validate_nix_argv(argv, &["remove"])
        }
        InstallMethod::Npm
            if program == "npm" && argv.get(1).map(String::as_str) == Some("uninstall") =>
        {
            Ok(())
        }
        InstallMethod::Brew
            if program == "brew" && argv.get(1).map(String::as_str) == Some("uninstall") =>
        {
            Ok(())
        }
        InstallMethod::Cargo
            if program == "cargo" && argv.get(1).map(String::as_str) == Some("uninstall") =>
        {
            Ok(())
        }
        InstallMethod::Winget | InstallMethod::Pkg
            if program == method.short_label()
                && argv.get(1).map(String::as_str) == Some("uninstall") =>
        {
            Ok(())
        }
        InstallMethod::Apt => {
            let (prog, rest) = if program == "sudo" {
                (argv.get(1).map(String::as_str), &argv[2..])
            } else {
                (Some(program), &argv[1..])
            };
            if prog != Some("apt") {
                return Err("apt bekleniyor".into());
            }
            if rest.first().map(String::as_str) != Some("remove") {
                return Err("apt remove bekleniyor".into());
            }
            Ok(())
        }
        InstallMethod::Dnf => {
            let (prog, rest) = if program == "sudo" {
                (argv.get(1).map(String::as_str), &argv[2..])
            } else {
                (Some(program), &argv[1..])
            };
            if prog != Some("dnf") {
                return Err("dnf bekleniyor".into());
            }
            if rest.first().map(String::as_str) != Some("remove") {
                return Err("dnf remove bekleniyor".into());
            }
            Ok(())
        }
        InstallMethod::Pacman => {
            let (prog, rest) = if program == "sudo" {
                (argv.get(1).map(String::as_str), &argv[2..])
            } else {
                (Some(program), &argv[1..])
            };
            if prog != Some("pacman") {
                return Err("pacman bekleniyor".into());
            }
            if rest.first().map(String::as_str) != Some("-R") {
                return Err("pacman -R bekleniyor".into());
            }
            Ok(())
        }
        _ => Err(format!(
            "'{}' için uninstall argv geçersiz: {}",
            method.short_label(),
            format_install_command(argv)
        )),
    }
}

/// Host’a göre seçilmiş kurulum planından kaldırma planı.
pub fn resolve_uninstall_plan(
    entry: &StoreEntry,
    host: &HostTools,
    os: HostOs,
) -> Option<InstallPlan> {
    let install = resolve_install_plan(entry, host, os)?;
    let argv = uninstall_argv(install.method, &install.argv)?;
    validate_uninstall_command(install.method, &argv).ok()?;
    Some(InstallPlan {
        method: install.method,
        argv,
    })
}

/// apt/dnf/pacman/brew/npm “outdated” çıktılarından paket adı kümeleri.
#[derive(Debug, Clone, Default)]
pub struct OutdatedPackages {
    pub apt: BTreeSet<String>,
    pub dnf: BTreeSet<String>,
    pub pacman: BTreeSet<String>,
    pub brew: BTreeSet<String>,
    pub npm: BTreeSet<String>,
    pub winget: BTreeSet<String>,
    pub pkg: BTreeSet<String>,
    /// pipx/uv/cargo için güvenilir toplu denetim yok; `true` ise kurulu
    /// uygulamalar güncelleme adayı sayılır (iyimser).
    pub optimistic_pipx: bool,
    pub optimistic_uv: bool,
    pub optimistic_cargo: bool,
    pub optimistic_nix: bool,
    pub optimistic_go: bool,
    /// Sorulamayanlar (ağ yok, komut hata verdi).
    pub unsure: BTreeSet<InstallMethod>,
    /// Sürümü sabitlenenler; yenileri çıksa da güncellenmez.
    pub held: Held,
}

impl OutdatedPackages {
    /// Paketin yenisi var mı? Topluca sorulamayan ya da yanıt vermeyen
    /// yöntemde `None`.
    pub fn has(&self, method: InstallMethod, package: &str) -> Option<bool> {
        use InstallMethod::{Apt, Brew, Dnf, Npm, Pacman, Pkg, Winget};
        if self.held.has(method, package) == Some(true) {
            return Some(false);
        }
        let (found, short) = match method {
            Apt => (&self.apt, package.split('/').next()),
            Dnf => (&self.dnf, package.split('.').next()),
            Brew => (&self.brew, package.rsplit('/').next()),
            Pacman => (&self.pacman, None),
            Npm => (&self.npm, None),
            Winget => (&self.winget, None),
            Pkg => (&self.pkg, None),
            _ => return None,
        };
        if found.contains(package) || short.is_some_and(|name| found.contains(name)) {
            Some(true)
        } else if self.unsure.contains(&method) {
            None
        } else {
            Some(false)
        }
    }

    /// Gerçek host komutlarıyla doldurur (ağ/IO; arka plan işinde çağrılır).
    pub fn probe(host: &HostTools) -> Self {
        let mut out = Self {
            optimistic_pipx: host.pipx,
            optimistic_uv: host.uv,
            optimistic_cargo: host.cargo,
            optimistic_nix: host.nix,
            optimistic_go: host.go,
            held: Held::read(&Here, host),
            ..Self::default()
        };
        let mut ask = |method, program, args: &[&str]| {
            run_capture(program, args).unwrap_or_else(|| {
                out.unsure.insert(method);
                String::new()
            })
        };
        let apt = host
            .apt
            .then(|| ask(InstallMethod::Apt, "apt", &["list", "--upgradable"]));
        let dnf = host
            .dnf
            .then(|| ask(InstallMethod::Dnf, "dnf", &["check-update", "-q"]));
        let brew = host
            .brew
            .then(|| ask(InstallMethod::Brew, "brew", &["outdated", "--quiet"]));
        let npm = host.npm.then(|| {
            ask(
                InstallMethod::Npm,
                "npm",
                &["outdated", "-g", "--parseable"],
            )
        });
        let pkg = host
            .pkg
            .then(|| ask(InstallMethod::Pkg, "apt", &["list", "--upgradable"]));
        out.pkg = pkg.map_or_else(BTreeSet::new, |text| parse_apt_upgradable(&text));
        out.apt = apt.map_or_else(BTreeSet::new, |text| parse_apt_upgradable(&text));
        out.dnf = dnf.map_or_else(BTreeSet::new, |text| parse_dnf_check_update(&text));
        out.brew = brew.map_or_else(BTreeSet::new, |text| parse_brew_outdated(&text));
        out.npm = npm.map_or_else(BTreeSet::new, |text| parse_npm_outdated(&text));
        if host.pacman {
            // Yenisi yokken de hata koduyla biter; ağa çıkmaz.
            let text = run_capture("pacman", &["-Qu"]).unwrap_or_default();
            out.pacman = parse_pacman_outdated(&text);
        }
        if host.winget {
            match ask_winget().and_then(|(code, text)| winget_ids(code, &text)) {
                Some(ids) => out.winget = ids,
                None => {
                    out.unsure.insert(InstallMethod::Winget);
                }
            }
        }
        out
    }

    /// Testler için boş (iyimser bayraklar kapalı) küme.
    pub fn empty() -> Self {
        Self::default()
    }
}

/// Kurulu PM uygulamaları için güncelleme planları üretir.
///
/// - apt/dnf/pacman/brew/npm: yalnızca outdated listesinde görünen paketler.
/// - pipx/uv/cargo: host’ta PM varsa ve uygulama kuruluysa iyimser aday
///   (güvenilir toplu “outdated” yok).
pub fn collect_pm_updates(
    entries: &[StoreEntry],
    installed_ids: &BTreeSet<String>,
    host: &HostTools,
    os: HostOs,
    outdated: &OutdatedPackages,
) -> BTreeMap<String, PmUpdatePlan> {
    let mut plans = BTreeMap::new();
    for entry in entries {
        if !entry.install_method.is_package_manager() {
            continue;
        }
        if !installed_ids.contains(&entry.id) {
            continue;
        }
        let Some(install) = resolve_install_plan(entry, host, os) else {
            continue;
        };
        if !host.supports(install.method) {
            continue;
        }
        let Some(pkg) = package_name_for_method(install.method, &install.argv) else {
            continue;
        };
        let wanted = outdated
            .has(install.method, &pkg)
            .unwrap_or(match install.method {
                InstallMethod::Pipx => outdated.optimistic_pipx,
                InstallMethod::Uv => outdated.optimistic_uv,
                InstallMethod::Cargo => outdated.optimistic_cargo,
                InstallMethod::Nix => outdated.optimistic_nix,
                InstallMethod::Go => outdated.optimistic_go,
                _ => false,
            });
        if !wanted {
            continue;
        }
        let Some(argv) = upgrade_argv(install.method, &install.argv) else {
            continue;
        };
        if validate_upgrade_command(install.method, &argv).is_err() {
            continue;
        }
        plans.insert(
            entry.id.clone(),
            PmUpdatePlan {
                method: install.method,
                argv,
                hint: pkg,
            },
        );
    }
    plans
}

/// Güncelleme argv doğrulaması (install’tan biraz daha geniş fiiller).
pub fn validate_upgrade_command(method: InstallMethod, argv: &[String]) -> Result<(), String> {
    if argv.is_empty() {
        return Err("upgrade argv boş".into());
    }
    let program = argv[0].as_str();
    match method {
        InstallMethod::Pipx
            if program == "pipx" && argv.get(1).map(String::as_str) == Some("upgrade") =>
        {
            Ok(())
        }
        InstallMethod::Uv => validate_install_command(method, argv),
        InstallMethod::Nix if program == "nix" => {
            crate::store::validate_nix_argv(argv, &["upgrade"])
        }
        InstallMethod::Npm
            if program == "npm" && argv.get(1).map(String::as_str) == Some("update") =>
        {
            Ok(())
        }
        InstallMethod::Brew
            if program == "brew" && argv.get(1).map(String::as_str) == Some("upgrade") =>
        {
            Ok(())
        }
        InstallMethod::Apt => {
            let (prog, rest) = if program == "sudo" {
                (argv.get(1).map(String::as_str), &argv[2..])
            } else {
                (Some(program), &argv[1..])
            };
            if prog != Some("apt") {
                return Err("apt bekleniyor".into());
            }
            if rest.first().map(String::as_str) != Some("install") {
                return Err("apt install bekleniyor".into());
            }
            if !rest.iter().any(|a| a == "--only-upgrade") {
                return Err("--only-upgrade bekleniyor".into());
            }
            Ok(())
        }
        InstallMethod::Dnf => {
            let (prog, rest) = if program == "sudo" {
                (argv.get(1).map(String::as_str), &argv[2..])
            } else {
                (Some(program), &argv[1..])
            };
            if prog != Some("dnf") {
                return Err("dnf bekleniyor".into());
            }
            if rest.first().map(String::as_str) != Some("upgrade") {
                return Err("dnf upgrade bekleniyor".into());
            }
            Ok(())
        }
        InstallMethod::Pacman | InstallMethod::Go | InstallMethod::Winget | InstallMethod::Pkg => {
            validate_install_command(method, argv)
        }
        InstallMethod::Cargo if program == "cargo" => validate_install_command(method, argv),
        _ => Err(format!(
            "'{}' için upgrade argv geçersiz: {}",
            method.short_label(),
            format_install_command(argv)
        )),
    }
}

/// Kurulum argv’sinden paket adını çıkarır (paket-kapsamlı güncelleme için).
pub fn package_name_for_method(method: InstallMethod, argv: &[String]) -> Option<String> {
    match method {
        InstallMethod::Apt | InstallMethod::Dnf | InstallMethod::Pacman | InstallMethod::Pkg => {
            sys_package_name(argv)
        }
        InstallMethod::Winget => winget_id(argv),
        InstallMethod::Brew => package_token(argv, "install"),
        InstallMethod::Pipx => package_token(argv, "install"),
        InstallMethod::Uv => uv_package_name(argv),
        InstallMethod::Npm => package_token(argv, "install").or_else(|| package_token(argv, "i")),
        InstallMethod::Cargo => cargo_package_name(argv),
        InstallMethod::Nix => nix_attr(argv).map(str::to_string),
        InstallMethod::Go => argv.last().cloned(),
        InstallMethod::Manual | InstallMethod::DownloadArchive => None,
    }
}

/// Host’a göre paket-kapsamlı güncelleme planı (outdated probe yok).
///
/// Kurulu detay “Güncelle” eylemi sürüm taraması çalıştırmaz; yalnızca
/// bilinen `install_command` / notes argv’sinden upgrade üretir.
pub fn resolve_upgrade_plan(
    entry: &StoreEntry,
    host: &HostTools,
    os: HostOs,
) -> Option<PmUpdatePlan> {
    if !entry.install_method.is_package_manager() {
        return None;
    }
    let install = resolve_install_plan(entry, host, os)?;
    if !host.supports(install.method) {
        return None;
    }
    let pkg = package_name_for_method(install.method, &install.argv)?;
    let argv = upgrade_argv(install.method, &install.argv)?;
    validate_upgrade_command(install.method, &argv).ok()?;
    Some(PmUpdatePlan {
        method: install.method,
        argv,
        hint: pkg,
    })
}

fn argv(words: &[&str]) -> Vec<String> {
    words.iter().map(|word| word.to_string()).collect()
}

/// `winget … --id KİMLİK` içindeki kimlik.
fn winget_id(argv: &[String]) -> Option<String> {
    let at = argv.iter().position(|arg| arg == "--id")?;
    argv.get(at + 1).cloned()
}

fn sys_package_name(argv: &[String]) -> Option<String> {
    // Son konumsal argüman paket adıdır (-y / --yes / --only-upgrade / --noconfirm atlanır).
    argv.iter()
        .rev()
        .find(|a| {
            !a.starts_with('-')
                && !matches!(
                    a.as_str(),
                    "apt" | "dnf" | "pacman" | "pkg" | "sudo" | "install" | "upgrade" | "update"
                )
        })
        .cloned()
}

fn strip_note_comment(raw: &str) -> &str {
    let bytes = raw.as_bytes();
    for (i, b) in bytes.iter().enumerate() {
        if *b == b'#' && (i == 0 || bytes[i - 1].is_ascii_whitespace()) {
            return &raw[..i];
        }
    }
    raw
}

/// `nixpkgs#ATTR` argümanından ATTR'yi döner.
pub fn nix_attr(argv: &[String]) -> Option<&str> {
    argv.iter()
        .find_map(|a| a.strip_prefix("nixpkgs#"))
        .filter(|attr| {
            !attr.is_empty()
                && attr
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || "._-+".contains(c))
        })
}

/// `nix --extra-experimental-features … profile VERB ATTR`.
fn nix_profile_argv(verb: &str, attr: &str) -> Vec<String> {
    let mut argv = vec!["nix".to_string()];
    argv.extend(crate::store::NIX_FEATURE_ARGS.iter().map(|s| s.to_string()));
    argv.extend(["profile".to_string(), verb.to_string(), attr.to_string()]);
    argv
}

/// Notlardaki `nix profile …` satırına deneysel özellik bayrağını ekler.
fn ensure_nix_features(argv: &mut Vec<String>) {
    if argv.first().map(String::as_str) == Some("nix")
        && argv.get(1).map(String::as_str) != Some(crate::store::NIX_FEATURE_ARGS[0])
    {
        for (i, a) in crate::store::NIX_FEATURE_ARGS.iter().enumerate() {
            argv.insert(1 + i, a.to_string());
        }
    }
}

fn uv_package_name(argv: &[String]) -> Option<String> {
    // uv tool install|upgrade [flags…] PKG
    let mut seen_tool = false;
    let mut after_verb = false;
    for a in argv {
        if !seen_tool {
            if a == "tool" {
                seen_tool = true;
            }
            continue;
        }
        if !after_verb {
            if a == "install" || a == "upgrade" {
                after_verb = true;
            }
            continue;
        }
        if a.starts_with('-') {
            continue;
        }
        return Some(a.clone());
    }
    None
}

fn cargo_package_name(argv: &[String]) -> Option<String> {
    let mut after_install = false;
    for a in argv {
        if !after_install {
            if a == "install" {
                after_install = true;
            }
            continue;
        }
        if a.starts_with('-') {
            continue;
        }
        return Some(a.clone());
    }
    None
}

fn package_token(argv: &[String], verb: &str) -> Option<String> {
    let mut after = false;
    for a in argv {
        if !after {
            if a == verb {
                after = true;
            }
            continue;
        }
        if a.starts_with('-') {
            continue;
        }
        return Some(a.clone());
    }
    None
}

fn ensure_sys_yes(argv: &mut Vec<String>, verb: &str) {
    let has_yes = argv
        .iter()
        .any(|a| a == "-y" || a == "--yes" || a == "--assumeyes");
    if has_yes {
        return;
    }
    if let Some(pos) = argv.iter().position(|a| a == verb) {
        argv.insert(pos + 1, "-y".into());
    }
}

fn ensure_pacman_noconfirm(argv: &mut Vec<String>) {
    if argv.iter().any(|a| a == "--noconfirm") {
        return;
    }
    // -S / -Sy / -Syu / --sync sonrasına ekle.
    if let Some(pos) = argv.iter().position(|a| {
        let s = a.as_str();
        s == "-S"
            || s == "--sync"
            || (s.starts_with('-') && !s.starts_with("--") && s.chars().skip(1).any(|c| c == 'S'))
    }) {
        argv.insert(pos + 1, "--noconfirm".into());
    }
}

fn split_command_line(cmd: &str) -> Vec<String> {
    // Katalog notları tırnaksız basit argv kullanır; boşlukla bölmek yeterli.
    cmd.split_whitespace()
        .map(str::to_string)
        .filter(|s| !s.is_empty())
        .collect()
}

/// Komutun yazdıkları. `dnf check-update` ve `npm outdated` yenisi varken
/// hata koduyla biter; yalnızca bir şey yazmadan hata veren yanıtsız sayılır.
fn run_capture(program: &str, args: &[&str]) -> Option<String> {
    let output = Command::new(crate::process::resolve_program(program))
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .ok()?;
    let text = String::from_utf8_lossy(&output.stdout).into_owned();
    (output.status.success() || !text.trim().is_empty()).then_some(text)
}

/// winget'in yanıtı bu sürede gelmezse beklenmez.
const WINGET_LIMIT: Duration = Duration::from_secs(60);

fn ask_winget() -> Option<(i32, String)> {
    crate::progress::capture("winget", &WINGET_ASKS[1..], &[], WINGET_LIMIT)
}

/// Yenisi olanları soran komut. Koşullar daha kabul edilmediyse sormaz, hata
/// verir.
pub const WINGET_ASKS: [&str; 3] = ["winget", "upgrade", "--disable-interactivity"];

/// `winget upgrade` tablosunun satırları; yanıt alınamadıysa yoktur.
///
/// Başlık Windows'un dilindedir, altındaki çizgi değişmez. İkinci tablo
/// `--all` ile yenilenmeyenlerdir ve sayılmaz.
pub fn winget_rows(code: i32, text: &str) -> Option<Vec<&str>> {
    // Kurulu olanların hiçbiri kaynakta yok; yenisi çıkan yok.
    const NOTHING_FOUND: i32 = 0x8A15_0014_u32 as i32;
    const NOTHING_NEW: i32 = 0x8A15_002B_u32 as i32;
    if ![0, NOTHING_FOUND, NOTHING_NEW].contains(&code) {
        return None;
    }
    let is_rule = |line: &&str| line.len() > 20 && line.chars().all(|c| c == '-');
    let mut lines = text.lines().map(str::trim_end);
    lines.find(is_rule);
    let is_app = |line: &&str| {
        let mut from = [" winget", " msstore"].iter();
        from.any(|from| line.ends_with(from))
    };
    Some(lines.take_while(is_app).collect())
}

/// Yenisi olan uygulamaların kimlikleri. Satırdaki bütün sözcükler alınır:
/// sütunların yeri adların uzunluğuna göre değişir, kimlikte boşluk olmaz.
fn winget_ids(code: i32, text: &str) -> Option<BTreeSet<String>> {
    let rows = winget_rows(code, text)?;
    // Kısaltılmış kimlik aranan kimliğe benzemez; "yenisi yok" denemez.
    if rows.iter().any(|row| row.contains('…')) {
        return None;
    }
    let words = rows.iter().flat_map(|row| row.split_whitespace());
    Some(words.map(str::to_string).collect())
}

/// `apt list --upgradable` çıktısından paket adları.
pub fn parse_apt_upgradable(text: &str) -> BTreeSet<String> {
    let mut set = BTreeSet::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with("Listing") {
            continue;
        }
        // htop/noble 3.3.0-1 [upgradable from: …]
        if let Some(name) = line.split('/').next() {
            let name = name.trim();
            if !name.is_empty() && name.chars().all(|c| c.is_ascii_graphic()) {
                set.insert(name.to_string());
            }
        }
    }
    set
}

/// `dnf check-update -q` çıktısından paket adları (`htop.x86_64 …` → `htop`).
pub fn parse_dnf_check_update(text: &str) -> BTreeSet<String> {
    let mut set = BTreeSet::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with("Last metadata") || line.starts_with("Security:") {
            continue;
        }
        let Some(first) = line.split_whitespace().next() else {
            continue;
        };
        // name.arch veya name
        let name = first.split('.').next().unwrap_or(first).trim();
        if !name.is_empty()
            && name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '+')
        {
            set.insert(name.to_string());
        }
    }
    set
}

/// `pacman -Qu` çıktısından paket adları (`htop 3.2.0-1 -> 3.3.0-1`).
pub fn parse_pacman_outdated(text: &str) -> BTreeSet<String> {
    let mut set = BTreeSet::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let Some(name) = line.split_whitespace().next() else {
            continue;
        };
        if !name.is_empty()
            && name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '+' || c == '.')
        {
            set.insert(name.to_string());
        }
    }
    set
}

/// `brew outdated --quiet` satırları.
pub fn parse_brew_outdated(text: &str) -> BTreeSet<String> {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(str::to_string)
        .collect()
}

/// `npm outdated -g --parseable`: `path:wanted:current:latest[:depType]`
pub fn parse_npm_outdated(text: &str) -> BTreeSet<String> {
    let mut set = BTreeSet::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        // Son path bileşeni paket adıdır; scoped (@a/b) için path’ten çıkar.
        let path = line.split(':').next().unwrap_or("");
        let name = path
            .rsplit('/')
            .next()
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        // Scoped: …/node_modules/@scope/pkg
        if path.contains("/@") {
            let parts: Vec<_> = path.split('/').collect();
            if let Some(i) = parts.iter().rposition(|p| p.starts_with('@')) {
                if let Some(pkg) = parts.get(i + 1) {
                    set.insert(format!("{}/{}", parts[i], pkg));
                    continue;
                }
            }
        }
        if let Some(n) = name {
            set.insert(n);
        }
    }
    set
}

#[cfg(test)]
mod tests {

    #[test]
    fn aur_name_from_notes() {
        let notes = "AUR: paru -S pacman4console\napt: sudo apt install pacman4console\n";
        assert_eq!(aur_package_name(notes).as_deref(), Some("pacman4console"));
        assert_eq!(
            aur_package_name("aur: yay -S --needed foo-bin").as_deref(),
            Some("foo-bin")
        );
        assert_eq!(aur_package_name("pacman: sudo pacman -S foo"), None);
    }

    fn aur_entry() -> StoreEntry {
        pm_entry(
            "pacman4console",
            InstallMethod::Apt,
            &["sudo", "apt", "install", "-y", "pacman4console"],
            "AUR: paru -S pacman4console\napt: sudo apt install pacman4console\n",
        )
    }

    #[test]
    fn aur_only_on_arch_without_official_package() {
        let e = aur_entry();
        let arch = HostTools::default().with_pacman(true);
        assert_eq!(
            aur_only_package(&e, &arch, HostOs::Arch).as_deref(),
            Some("pacman4console")
        );
        // Ubuntu’da apt planı çalışır: AUR mesajı yok.
        let ubuntu = HostTools::from_flags(true, false, false, false, false);
        assert_eq!(aur_only_package(&e, &ubuntu, HostOs::Linux), None);
        // Arch + nix kurulu ve notlarda nix satırı varsa nix planı kullanılır.
        let mut with_nix = aur_entry();
        with_nix.install_notes = Some(format!(
            "{}nix: nix profile install nixpkgs#pacman4console\n",
            with_nix.install_notes.clone().unwrap()
        ));
        let arch_nix = HostTools::default().with_pacman(true).with_nix(true);
        assert_eq!(aur_only_package(&with_nix, &arch_nix, HostOs::Arch), None);
        assert!(
            aur_only_message("pacman4console", "pacman4console").contains("paru -S pacman4console")
        );
    }
    use super::*;

    fn pm_entry(id: &str, method: InstallMethod, argv: &[&str], notes: &str) -> StoreEntry {
        StoreEntry {
            id: id.into(),
            name: id.into(),
            description: "t".into(),
            category: "Sistem".into(),
            source: "https://example.org".into(),
            license: "MIT".into(),
            executable: id.into(),
            install_method: method,
            supported_platforms: vec!["linux-x64".into()],
            checksum: None,
            checksum_type: None,
            version: None,
            download_url: None,
            artifacts: vec![],
            install_command: Some(argv.iter().map(|s| (*s).to_string()).collect()),
            install_notes: Some(notes.into()),
            release: None,
            repository_url: None,
            signature: None,
            stars: None,
            installs: None,
        }
    }

    #[test]
    fn parse_notes_skips_unsupported_and_comments() {
        let notes = "\
apt: sudo apt install bat  # bazen batcat
brew: brew install bat
cargo: cargo install bat
dnf: sudo dnf install bat
pacman: sudo pacman -S bat
uv: uv tool install bat
curl: curl -fsSL https://x | bash
Resmî: https://example.org/
go: go install example@latest
";
        let opts = parse_notes_options(notes);
        let methods: Vec<_> = opts.iter().map(|p| p.method).collect();
        assert!(methods.contains(&InstallMethod::Apt));
        assert!(methods.contains(&InstallMethod::Brew));
        assert!(methods.contains(&InstallMethod::Cargo));
        assert!(methods.contains(&InstallMethod::Dnf));
        assert!(methods.contains(&InstallMethod::Pacman));
        assert!(methods.contains(&InstallMethod::Uv));
        assert_eq!(opts.len(), 6);
        let apt = opts
            .iter()
            .find(|p| p.method == InstallMethod::Apt)
            .unwrap();
        assert!(apt.argv.iter().any(|a| a == "-y"));
        assert_eq!(apt.argv.last().map(String::as_str), Some("bat"));
        let dnf = opts
            .iter()
            .find(|p| p.method == InstallMethod::Dnf)
            .unwrap();
        assert!(dnf.argv.iter().any(|a| a == "-y"));
        let pacman = opts
            .iter()
            .find(|p| p.method == InstallMethod::Pacman)
            .unwrap();
        assert!(pacman.argv.iter().any(|a| a == "--noconfirm"));
        assert_eq!(pacman.argv.last().map(String::as_str), Some("bat"));
        let uv = opts.iter().find(|p| p.method == InstallMethod::Uv).unwrap();
        assert_eq!(uv.argv, vec!["uv", "tool", "install", "bat"]);
    }

    #[test]
    fn linux_prefers_apt_when_available() {
        let entry = pm_entry(
            "htop",
            InstallMethod::Brew,
            &["brew", "install", "htop"],
            "apt: sudo apt install htop\nbrew: brew install htop\n",
        );
        let host = HostTools::from_flags(true, true, false, false, false);
        let plan = resolve_install_plan(&entry, &host, HostOs::Linux).unwrap();
        assert_eq!(plan.method, InstallMethod::Apt);
        assert_eq!(plan.argv[0], "sudo");
    }

    #[test]
    fn linux_prefers_dnf_when_apt_missing() {
        let entry = pm_entry(
            "htop",
            InstallMethod::Brew,
            &["brew", "install", "htop"],
            "apt: sudo apt install htop\ndnf: sudo dnf install htop\nbrew: brew install htop\n",
        );
        let host = HostTools::from_flags(false, true, false, false, false).with_dnf(true);
        let plan = resolve_install_plan(&entry, &host, HostOs::Linux).unwrap();
        assert_eq!(plan.method, InstallMethod::Dnf);
        assert_eq!(plan.argv[1], "dnf");
        assert!(plan.argv.iter().any(|a| a == "-y"));
    }

    #[test]
    fn arch_prefers_pacman_over_apt() {
        let entry = pm_entry(
            "htop",
            InstallMethod::Apt,
            &["sudo", "apt", "install", "-y", "htop"],
            "apt: sudo apt install htop\npacman: sudo pacman -S htop\nbrew: brew install htop\n",
        );
        let host = HostTools::from_flags(true, true, false, false, false).with_pacman(true);
        let plan = resolve_install_plan(&entry, &host, HostOs::Arch).unwrap();
        assert_eq!(plan.method, InstallMethod::Pacman);
        assert_eq!(plan.argv[1], "pacman");
        assert!(plan.argv.iter().any(|a| a == "--noconfirm"));
        assert!(plan.method.needs_elevated_tty());
        assert!(plan.uses_sudo());
    }

    #[test]
    fn linux_prefers_pacman_after_apt_dnf() {
        let entry = pm_entry(
            "htop",
            InstallMethod::Apt,
            &["sudo", "apt", "install", "-y", "htop"],
            "apt: sudo apt install htop\npacman: sudo pacman -S htop\n",
        );
        let host = HostTools::from_flags(false, false, false, false, false).with_pacman(true);
        let plan = resolve_install_plan(&entry, &host, HostOs::Linux).unwrap();
        assert_eq!(plan.method, InstallMethod::Pacman);
    }

    #[test]
    fn parse_os_release_detects_arch_and_derivatives() {
        assert!(parse_os_release_is_arch("NAME=Arch Linux\nID=arch\n"));
        assert!(parse_os_release_is_arch(
            "ID=endeavouros\nID_LIKE=\"arch\"\n"
        ));
        assert!(!parse_os_release_is_arch("ID=ubuntu\nID_LIKE=debian\n"));
    }

    #[test]
    fn linux_prefers_uv_over_npm_when_pipx_missing() {
        let entry = pm_entry(
            "llm",
            InstallMethod::Pipx,
            &["pipx", "install", "llm"],
            "pipx: pipx install llm\nuv: uv tool install llm\nnpm: npm install -g llm\n",
        );
        let host = HostTools::from_flags(false, false, false, true, false).with_uv(true);
        let plan = resolve_install_plan(&entry, &host, HostOs::Linux).unwrap();
        assert_eq!(plan.method, InstallMethod::Uv);
        assert_eq!(plan.argv, vec!["uv", "tool", "install", "llm"]);
    }

    #[test]
    fn nixos_host_uses_nix_line_with_upgrade_and_remove() {
        let entry = pm_entry(
            "ripgrep",
            InstallMethod::Pacman,
            &["sudo", "pacman", "-S", "--noconfirm", "ripgrep"],
            "pacman: sudo pacman -S ripgrep\nnix: nix profile install nixpkgs#ripgrep\n",
        );
        let host = HostTools::from_flags(false, false, false, false, false).with_nix(true);
        let plan = resolve_install_plan(&entry, &host, HostOs::Linux).unwrap();
        assert_eq!(plan.method, InstallMethod::Nix);
        assert_eq!(
            plan.argv,
            vec![
                "nix",
                "--extra-experimental-features",
                "nix-command flakes",
                "profile",
                "install",
                "nixpkgs#ripgrep"
            ]
        );
        let up = upgrade_argv(InstallMethod::Nix, &plan.argv).unwrap();
        assert_eq!(up[3..], ["profile", "upgrade", "ripgrep"]);
        assert!(validate_upgrade_command(InstallMethod::Nix, &up).is_ok());
        let rm = uninstall_argv(InstallMethod::Nix, &plan.argv).unwrap();
        assert_eq!(rm[3..], ["profile", "remove", "ripgrep"]);
        assert!(validate_uninstall_command(InstallMethod::Nix, &rm).is_ok());

        // pacman varsa Arch'ta pacman önce gelir.
        let arch = HostTools::from_flags(false, false, false, false, false)
            .with_nix(true)
            .with_pacman(true);
        let plan = resolve_install_plan(&entry, &arch, HostOs::Arch).unwrap();
        assert_eq!(plan.method, InstallMethod::Pacman);
    }

    #[test]
    fn nix_line_outside_nixpkgs_is_ignored() {
        let opts = parse_notes_options("nix: nix profile install github:evil/flake\n");
        assert!(opts.is_empty());
    }

    #[test]
    fn linux_falls_back_to_cargo_without_apt() {
        let entry = pm_entry(
            "gitui",
            InstallMethod::Apt,
            &["sudo", "apt", "install", "-y", "gitui"],
            "cargo: cargo install gitui\nbrew: brew install gitui\napt: sudo apt install gitui\n",
        );
        let host = HostTools::from_flags(false, false, false, false, true);
        let plan = resolve_install_plan(&entry, &host, HostOs::Linux).unwrap();
        assert_eq!(plan.method, InstallMethod::Cargo);
        assert_eq!(plan.argv, vec!["cargo", "install", "gitui"]);
    }

    #[test]
    fn macos_prefers_brew() {
        let entry = pm_entry(
            "htop",
            InstallMethod::Apt,
            &["sudo", "apt", "install", "-y", "htop"],
            "apt: sudo apt install htop\nbrew: brew install htop\n",
        );
        let host = HostTools::from_flags(true, true, false, false, false);
        let plan = resolve_install_plan(&entry, &host, HostOs::MacOs).unwrap();
        assert_eq!(plan.method, InstallMethod::Brew);
    }

    #[test]
    fn no_host_pm_returns_catalog_primary() {
        let entry = pm_entry(
            "crush",
            InstallMethod::Brew,
            &["brew", "install", "charmbracelet/tap/crush"],
            "brew: brew install charmbracelet/tap/crush\ngo: go install x@latest\n",
        );
        let host = HostTools::from_flags(false, false, false, false, false);
        let plan = resolve_install_plan(&entry, &host, HostOs::Linux).unwrap();
        assert_eq!(plan.method, InstallMethod::Brew);
    }

    #[test]
    fn upgrade_argv_transforms() {
        assert_eq!(
            upgrade_argv(
                InstallMethod::Pipx,
                &["pipx".into(), "install".into(), "aider-chat".into()]
            ),
            Some(vec!["pipx".into(), "upgrade".into(), "aider-chat".into()])
        );
        assert_eq!(
            upgrade_argv(
                InstallMethod::Uv,
                &["uv".into(), "tool".into(), "install".into(), "llm".into()]
            ),
            Some(vec![
                "uv".into(),
                "tool".into(),
                "upgrade".into(),
                "llm".into()
            ])
        );
        assert_eq!(
            upgrade_argv(
                InstallMethod::Npm,
                &["npm".into(), "i".into(), "-g".into(), "@a/b".into()]
            ),
            Some(vec![
                "npm".into(),
                "update".into(),
                "-g".into(),
                "@a/b".into()
            ])
        );
        assert_eq!(
            upgrade_argv(
                InstallMethod::Brew,
                &["brew".into(), "install".into(), "htop".into()]
            ),
            Some(vec!["brew".into(), "upgrade".into(), "htop".into()])
        );
        assert_eq!(
            upgrade_argv(
                InstallMethod::Apt,
                &[
                    "sudo".into(),
                    "apt".into(),
                    "install".into(),
                    "-y".into(),
                    "htop".into()
                ]
            ),
            Some(vec![
                "sudo".into(),
                "apt".into(),
                "install".into(),
                "--only-upgrade".into(),
                "-y".into(),
                "htop".into()
            ])
        );
        assert_eq!(
            upgrade_argv(
                InstallMethod::Dnf,
                &[
                    "sudo".into(),
                    "dnf".into(),
                    "install".into(),
                    "-y".into(),
                    "htop".into()
                ]
            ),
            Some(vec![
                "sudo".into(),
                "dnf".into(),
                "upgrade".into(),
                "-y".into(),
                "htop".into()
            ])
        );
        assert_eq!(
            upgrade_argv(
                InstallMethod::Pacman,
                &[
                    "sudo".into(),
                    "pacman".into(),
                    "-S".into(),
                    "--noconfirm".into(),
                    "htop".into()
                ]
            ),
            Some(vec![
                "sudo".into(),
                "pacman".into(),
                "-S".into(),
                "--noconfirm".into(),
                "htop".into()
            ])
        );
        let cargo = upgrade_argv(
            InstallMethod::Cargo,
            &[
                "cargo".into(),
                "install".into(),
                "--locked".into(),
                "yazi-fm".into(),
            ],
        )
        .unwrap();
        assert!(cargo.iter().any(|a| a == "--force"));
        assert!(cargo.iter().any(|a| a == "yazi-fm"));
    }

    #[test]
    fn parse_outdated_outputs() {
        let apt = parse_apt_upgradable(
            "Listing...\nhtop/noble 3.3.0-1 amd64 [upgradable from: 3.2.0-1]\nfd-find/noble 1 [upgradable from: 0]\n",
        );
        assert!(apt.contains("htop"));
        assert!(apt.contains("fd-find"));

        let dnf = parse_dnf_check_update(
            "htop.x86_64                  3.3.0-1.fc40           updates\nbat.x86_64 1.0-1 updates\n",
        );
        assert!(dnf.contains("htop"));
        assert!(dnf.contains("bat"));

        let pacman = parse_pacman_outdated("htop 3.2.0-1 -> 3.3.0-1\nbat 0.24.0-1 -> 0.25.0-1\n");
        assert!(pacman.contains("htop"));
        assert!(pacman.contains("bat"));

        let brew = parse_brew_outdated("htop\nbat\n");
        assert!(brew.contains("htop") && brew.contains("bat"));

        let npm = parse_npm_outdated(
            "/usr/lib/node_modules/fx:3.0.0:2.0.0:3.0.0\n/usr/lib/node_modules/@openai/codex:1.2.0:1.0.0:1.2.0\n",
        );
        assert!(npm.contains("fx"));
        assert!(npm.contains("@openai/codex"));
    }

    #[test]
    fn collect_pm_updates_respects_outdated_and_installed() {
        let htop = pm_entry(
            "htop",
            InstallMethod::Apt,
            &["sudo", "apt", "install", "-y", "htop"],
            "apt: sudo apt install htop\nbrew: brew install htop\n",
        );
        let fx = pm_entry(
            "fx",
            InstallMethod::Npm,
            &["npm", "install", "-g", "fx"],
            "npm: npm install -g fx\n",
        );
        let host = HostTools::from_flags(true, false, false, true, false);
        let mut outdated = OutdatedPackages::empty();
        outdated.apt.insert("htop".into());
        // fx outdated değil → plan yok
        let installed = BTreeSet::from(["htop".into(), "fx".into()]);
        let plans = collect_pm_updates(&[htop, fx], &installed, &host, HostOs::Linux, &outdated);
        assert!(plans.contains_key("htop"));
        assert!(!plans.contains_key("fx"));
        assert_eq!(
            plans["htop"].argv,
            vec!["sudo", "apt", "install", "--only-upgrade", "-y", "htop"]
        );
    }

    #[test]
    fn collect_pm_updates_dnf_and_optimistic_uv() {
        let htop = pm_entry(
            "htop",
            InstallMethod::Brew,
            &["brew", "install", "htop"],
            "dnf: sudo dnf install htop\nbrew: brew install htop\n",
        );
        let llm = pm_entry(
            "llm",
            InstallMethod::Pipx,
            &["pipx", "install", "llm"],
            "uv: uv tool install llm\npipx: pipx install llm\n",
        );
        let host = HostTools::from_flags(false, false, false, false, false)
            .with_dnf(true)
            .with_uv(true);
        let mut outdated = OutdatedPackages::empty();
        outdated.dnf.insert("htop".into());
        outdated.optimistic_uv = true;
        let installed = BTreeSet::from(["htop".into(), "llm".into()]);
        let plans = collect_pm_updates(&[htop, llm], &installed, &host, HostOs::Linux, &outdated);
        assert_eq!(
            plans["htop"].argv,
            vec!["sudo", "dnf", "upgrade", "-y", "htop"]
        );
        assert_eq!(plans["llm"].argv, vec!["uv", "tool", "upgrade", "llm"]);
    }

    #[test]
    fn collect_pm_updates_pacman_on_arch() {
        let htop = pm_entry(
            "htop",
            InstallMethod::Apt,
            &["sudo", "apt", "install", "-y", "htop"],
            "apt: sudo apt install htop\npacman: sudo pacman -S htop\n",
        );
        let host = HostTools::from_flags(true, false, false, false, false).with_pacman(true);
        let mut outdated = OutdatedPackages::empty();
        outdated.pacman.insert("htop".into());
        outdated.apt.insert("htop".into());
        let installed = BTreeSet::from(["htop".into()]);
        let plans = collect_pm_updates(&[htop], &installed, &host, HostOs::Arch, &outdated);
        assert_eq!(
            plans["htop"].argv,
            vec!["sudo", "pacman", "-S", "--noconfirm", "htop"]
        );
    }

    #[test]
    fn collect_pm_updates_optimistic_pipx_when_enabled() {
        let aider = pm_entry(
            "aider",
            InstallMethod::Pipx,
            &["pipx", "install", "aider-chat"],
            "pipx: pipx install aider-chat\n",
        );
        let host = HostTools::from_flags(false, false, true, false, false);
        let mut outdated = OutdatedPackages::empty();
        outdated.optimistic_pipx = true;
        let installed = BTreeSet::from(["aider".into()]);
        let plans = collect_pm_updates(&[aider], &installed, &host, HostOs::Linux, &outdated);
        assert_eq!(plans["aider"].argv, vec!["pipx", "upgrade", "aider-chat"]);
    }

    #[test]
    fn plan_needs_tty_suspend_only_for_uncached_sudo() {
        let no_sudo = InstallPlan {
            method: InstallMethod::Apt,
            argv: vec!["apt".into(), "install".into(), "-y".into(), "htop".into()],
        };
        assert!(!no_sudo.needs_tty_suspend());

        let pipx = InstallPlan {
            method: InstallMethod::Pipx,
            argv: vec!["pipx".into(), "install".into(), "x".into()],
        };
        assert!(!pipx.needs_tty_suspend());
    }

    #[test]
    fn termux_has_pkg_instead_of_apt() {
        let termux = HostTools::found(|name| ["apt", "pkg", "npm"].contains(&name), true);
        assert!(termux.pkg && termux.npm && !termux.apt);
        // FreeBSD'nin `pkg`si başka bir programdır.
        let other = HostTools::found(|name| ["apt", "pkg"].contains(&name), false);
        assert!(other.apt && !other.pkg);
    }

    #[test]
    fn winget_names_what_is_newer() {
        let table = "\
Ad      Kimlik       Sürüm  Kullanılabilir Kaynak\n\
-------------------------------------------------\n\
bat     sharkdp.bat  0.24.0 0.25.0         winget\n\
1 yükseltme var.\n";
        let ids = winget_ids(0, table).unwrap();
        assert!(ids.contains("sharkdp.bat"));
        assert!(!ids.contains("yükseltme"));
        // Dar ekranda kısaltılan kimlikten "yenisi yok" sonucu çıkmaz.
        assert_eq!(
            winget_ids(0, &table.replace("sharkdp.bat ", "sharkdp.b… ")),
            None
        );
        assert_eq!(winget_ids(5, table), None);
    }
}
