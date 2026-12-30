//! Nova güncelleme modülü.
//!
//! Kullanıcı tarafından başlatılan "Güncellemeleri denetle" eylemini içerir.
//! Güncelleme yalnızca gerçek ve doğrulanmış bir yayın yöntemi varsa sunulur;
//! kullanıcı onayı olmadan güncelleme yapılmaz. Kurulum kullanıcı alanında
//! yapılır; `sudo`/root yok, kullanıcı yapılandırmasına dokunulmaz.
//!
//! İndirme veya doğrulama başarısızsa çalışan Nova ikilisi bozulmaz.

use std::cmp::Ordering;
use std::ffi::OsStr;
use std::fmt;
use std::path::{Path, PathBuf};

pub mod verify;

/// Minimal semver uyumlu sürüm numarası: `MAJOR.MINOR.PATCH` (ön ek "v"
/// opsiyoneldir). `semver` crate'i eklemek yerine yerel olarak tanımlanmıştır.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Version {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
    /// Ön sürüm parçaları (ör. "alpha", "beta.1"). Boşsa sürüm stabildir.
    pub pre: Vec<String>,
}

impl Version {
    /// `"0.1.0"` veya `"v0.1.0"` biçimindeki metni ayrıştırır.
    pub fn parse(s: &str) -> Result<Self, String> {
        let s = s.trim_start_matches('v');
        let (main, pre_str) = match s.split_once('-') {
            Some((m, pre)) => (m, Some(pre)),
            None => (s, None),
        };
        let parts: Vec<&str> = main.split('.').collect();
        if parts.len() != 3 {
            return Err(format!("geçersiz sürüm: '{s}'"));
        }
        let major = parts[0]
            .parse::<u64>()
            .map_err(|_| format!("geçersiz major sürüm: '{}'", parts[0]))?;
        let minor = parts[1]
            .parse::<u64>()
            .map_err(|_| format!("geçersiz minor sürüm: '{}'", parts[1]))?;
        let patch = parts[2]
            .parse::<u64>()
            .map_err(|_| format!("geçersiz patch sürüm: '{}'", parts[2]))?;
        let pre = pre_str
            .map(|pre| pre.split('.').map(|p| p.to_string()).collect())
            .unwrap_or_default();
        Ok(Self {
            major,
            minor,
            patch,
            pre,
        })
    }

    /// Karşılaştırma: ön sürüm sürümü stabil sürümden düşük kabul edilir
    /// (semver kuralı: 1.0.0-alpha < 1.0.0).
    fn cmp_with_pre(&self, other: &Self) -> Ordering {
        match self.major.cmp(&other.major) {
            Ordering::Equal => {}
            other => return other,
        }
        match self.minor.cmp(&other.minor) {
            Ordering::Equal => {}
            other => return other,
        }
        match self.patch.cmp(&other.patch) {
            Ordering::Equal => {}
            other => return other,
        }
        match (self.pre.is_empty(), other.pre.is_empty()) {
            (true, false) => Ordering::Greater, // stabil > ön sürüm
            (false, true) => Ordering::Less,
            (false, false) => {
                for (a, b) in self.pre.iter().zip(other.pre.iter()) {
                    match a.cmp(b) {
                        Ordering::Equal => {}
                        other => return other,
                    }
                }
                self.pre.len().cmp(&other.pre.len())
            }
            (true, true) => Ordering::Equal,
        }
    }
}

impl Ord for Version {
    fn cmp(&self, other: &Self) -> Ordering {
        self.cmp_with_pre(other)
    }
}

impl PartialOrd for Version {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.pre.is_empty() {
            write!(f, "{}.{}.{}", self.major, self.minor, self.patch)
        } else {
            write!(
                f,
                "{}.{}.{}-{}",
                self.major,
                self.minor,
                self.patch,
                self.pre.join(".")
            )
        }
    }
}

/// Bir GitHub yayın/release kaydı.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GitHubRelease {
    /// Yayın etiketi (ör. "v0.2.0").
    pub tag_name: String,
    /// Yayın sürümü (etiketten "v" öneki çıkarılmış hali).
    pub version: Version,
    /// Yayın notları.
    pub body: String,
    /// Yayın URL'si.
    pub html_url: String,
    /// Yayın taslak mı?
    pub draft: bool,
    /// Yayın ön sürüm mı?
    pub prerelease: bool,
    /// Bu host için seçilen kurulum varlığının adı (varsa).
    pub asset_name: Option<String>,
    /// Bu host için seçilen kurulum varlığının https indirme adresi (varsa).
    pub download_url: Option<String>,
    /// Yayındaki `SHA256SUMS.txt` adresi (varsa). Yoksa ikili kurulmaz.
    pub checksums_url: Option<String>,
}

/// Güncelleme denetimi sonucu.
///
/// Nova **iki** yolu destekler (birbirinin yerine geçmez):
/// 1. GitHub Releases ikili self-update (varsa)
/// 2. Repo `main` üzerinden `cargo install --git` (ağ + derleme gerekir)
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateCheck {
    /// Güncelleme yok; mevcut sürüm yayınlanan sürümle aynı veya daha yeni.
    /// Repo yolu hâlâ `cargo install --git` ile denenebilir.
    UpToDate { current: Version },
    /// Depoda henüz (kararlı) GitHub Release yok — ikili self-update yapılamaz.
    /// Repo yolu (`cargo install --git`) önerilir.
    NoPublishedRelease { current: Version },
    /// Güncelleme mevcut.
    UpdateAvailable {
        /// Mevcut sürüm.
        current: Version,
        /// Yeni sürüm.
        latest: Version,
        /// Yayın kaydı.
        release: Box<GitHubRelease>,
    },
    /// Güncelleme denetimi başarısız oldu (ağ, doğrulama vb.).
    Error(String),
}

/// Repo (kaynak) güncellemesinin özeti — UI’da dürüstçe gösterilir.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RepoUpdatePlan {
    /// Git HTTPS URL.
    pub git_url: String,
    /// Dal adı.
    pub branch: String,
    /// Çalıştırılacak komut (görüntü / onay).
    pub command_display: String,
    /// Kullanıcıya uyarı: ağ + derleme gerekir.
    pub warnings: Vec<String>,
}

impl Default for RepoUpdatePlan {
    fn default() -> Self {
        Self::for_nova_main()
    }
}

impl RepoUpdatePlan {
    /// Nova `main` dalı için varsayılan plan.
    pub fn for_nova_main() -> Self {
        let git_url = std::env::var("NOVA_GIT_SOURCE_URL")
            .unwrap_or_else(|_| NOVA_GIT_SOURCE_URL.to_string());
        let branch = std::env::var("NOVA_GIT_BRANCH")
            .unwrap_or_else(|_| NOVA_GIT_DEFAULT_BRANCH.to_string());
        let command_display =
            format!("cargo install --git {git_url} --branch {branch} --force --locked");
        Self {
            git_url,
            branch,
            command_display,
            warnings: vec![
                "Ağ gerekir: GitHub’dan kaynak çekilir.".into(),
                "Derleme gerekir: Rust toolchain (cargo) ile yerelde derlenir; birkaç dakika sürebilir.".into(),
                "Kurulum hedefi genellikle ~/.cargo/bin/nova (PATH’te olmalı).".into(),
                "GitHub Releases ikili yolu ayrıdır; bu komut Releases etiketi beklemez.".into(),
            ],
        }
    }
}

/// `cargo install --git` ile Nova’yı main (veya seçili dal) üzerinden kurar.
///
/// Kullanıcı onayı alınmış olmalıdır. `sudo` kullanılmaz. stdout/stderr
/// yakalanır — ham derleme çıktısı TUI’ye dökülmez.
///
/// Kurulum hedefi **`cargo` bin dizinidir** (`$CARGO_HOME/bin` / `~/.cargo/bin`),
/// Releases yolundaki `~/.local/bin` değil. Yanlış dizine bakmak (#57 sonrası
/// kaynak güncellemesinde) otomatik yeniden başlatmayı düşürürdü.
pub fn install_nova_from_git(plan: &RepoUpdatePlan) -> Result<UpdateOutcome, String> {
    install_nova_from_git_with_progress(plan, &mut |_| {})
}

/// [`install_nova_from_git`] + her çıktı satırı için geri çağırım (TUI günlüğü).
pub fn install_nova_from_git_with_progress(
    plan: &RepoUpdatePlan,
    on_line: &mut dyn FnMut(&str),
) -> Result<UpdateOutcome, String> {
    which_cargo()?;
    let args = vec![
        "install".into(),
        "--git".into(),
        plan.git_url.clone(),
        "--branch".into(),
        plan.branch.clone(),
        "--force".into(),
        "--locked".into(),
    ];
    on_line(&format!("$ {}", plan.command_display));
    let mut installed_from_log: Option<PathBuf> = None;
    {
        let mut capture = |line: &str| {
            if let Some(path) = parse_cargo_installing_nova_path(line) {
                installed_from_log = Some(path);
            }
            on_line(line);
        };
        crate::progress::run_command_streaming("cargo", &args, &[], &mut capture)
            .map_err(|e| format!("{e}. Ağ / toolchain / derleme hatası olabilir."))?;
    }
    let version = Version::parse(env!("CARGO_PKG_VERSION")).unwrap_or_default();
    let cargo_nova = resolve_cargo_nova_binary(installed_from_log.as_deref())?;
    // Arch: `~/.local/bin` PATH’te önde gelir; eski Releases düz dosyası varsa
    // güncel cargo ikilisine bağla. Yeniden başlatma yolu her zaman cargo ikilisi.
    let binary_path = publish_cargo_nova_for_restart(&cargo_nova);
    let install_dir = binary_path
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(cargo_user_bin_dir);
    Ok(UpdateOutcome {
        version,
        install_dir,
        binary_path: binary_path.clone(),
        summary: format!(
            "Nova kaynak güncellemesi tamamlandı (`{}` → {}). Uygulama yeni ikiliyle yeniden başlatılacak.",
            plan.command_display,
            binary_path.display()
        ),
    })
}

/// `cargo install` hedef dizini (`$CARGO_HOME/bin` veya `~/.cargo/bin`).
///
/// Releases self-update `~/.local/bin` kullanır; kaynak güncellemesi buraya yazmaz.
pub fn cargo_user_bin_dir() -> PathBuf {
    if let Some(home) = std::env::var_os("CARGO_HOME").filter(|h| !h.is_empty()) {
        return PathBuf::from(home).join("bin");
    }
    user_home_dir()
        .map(|h| h.join(".cargo").join("bin"))
        .unwrap_or_else(|| PathBuf::from(".cargo/bin"))
}

/// `cargo` çıktısındaki `Installing /path/to/nova` satırından ikili yolunu çıkarır.
pub fn parse_cargo_installing_nova_path(line: &str) -> Option<PathBuf> {
    let t = line.trim();
    let rest = t.strip_prefix("Installing ")?;
    let path = PathBuf::from(rest.trim());
    let name = path.file_name().and_then(|n| n.to_str())?;
    if is_nova_archive_member(name) && path.is_absolute() {
        Some(path)
    } else {
        None
    }
}

/// Kaynak güncellemesi sonrası çalıştırılacak `nova` ikilisini seçer.
fn resolve_cargo_nova_binary(from_log: Option<&Path>) -> Result<PathBuf, String> {
    if let Some(path) = from_log {
        if path.is_file() {
            return Ok(path.to_path_buf());
        }
    }
    let candidate = cargo_user_bin_dir().join(nova_binary_name());
    if candidate.is_file() {
        return Ok(candidate);
    }
    // Windows dışı ortamlarda yalnızca `nova` adı da denenir.
    let unix_name = cargo_user_bin_dir().join("nova");
    if unix_name != candidate && unix_name.is_file() {
        return Ok(unix_name);
    }
    Err(format!(
        "cargo install tamamlandı ama nova ikilisi bulunamadı ({}). \
         CARGO_HOME/bin veya ~/.cargo/bin PATH’te olmalı.",
        candidate.display()
    ))
}

/// Arch PATH uyumu: `~/.local/bin/nova` → cargo ikilisi; restart yolu cargo ikilisi.
///
/// Önceki Releases kurulumu `~/.local/bin/nova` düz dosyası bıraktıysa mağaza
/// shim koruması onu olduğu gibi bırakırdı; Nova self-update’te bilinçli olarak
/// symlink ile değiştirilir ki PATH eski ikiliyi seçmesin.
fn publish_cargo_nova_for_restart(cargo_nova: &Path) -> PathBuf {
    if let Some(local_bin) = crate::store::path::user_local_bin_dir() {
        let shim = local_bin.join("nova");
        if let Ok(meta) = std::fs::symlink_metadata(&shim) {
            if meta.file_type().is_file() {
                // Düz dosya (Releases ikilisi) — üzerine symlink yazılabilsin.
                let _ = std::fs::remove_file(&shim);
            }
        }
        let _ = crate::store::path::ensure_path_shim("nova", cargo_nova);
    }
    cargo_nova.to_path_buf()
}

fn which_cargo() -> Result<PathBuf, String> {
    which::which("cargo").map_err(|_| {
        "cargo bulunamadı — kaynak güncellemesi için Rust toolchain kurulu olmalı".into()
    })
}

/// Güncelleme sağlayıcısı arayüzü. Gerçek GitHub erişimi olmadan test
/// edilebilir.
pub trait UpdateProvider: Send + Sync {
    /// Mevcut sürümü döner (`Cargo.toml` içindeki `version`).
    fn current_version(&self) -> Version;
    /// GitHub deposundaki en son yayın/canlı (non-draft, non-prerelease)
    /// kaydı getirir. Ağ erişimi gerçekleştirir; hata durumunda `Err` döner.
    fn fetch_latest_release(&self) -> Result<Option<GitHubRelease>, String>;
}

/// Güncelleme kurulumu sonucu.
#[derive(Debug, Clone)]
pub struct UpdateOutcome {
    /// Yeni sürüm.
    pub version: Version,
    /// Yükleme dizini (kullanıcı alanı).
    pub install_dir: PathBuf,
    /// Yeniden başlatılacak ikili yolu (`~/.local/bin/nova` veya cargo bin).
    pub binary_path: PathBuf,
    /// Yapılan işlemin kısa özeti.
    pub summary: String,
}

/// Güncelleme kurulum arayüzü. Testlerde sahte bir installer verilebilir.
pub trait UpdateInstaller {
    /// `release` kaydındaki dosyayı `dest_dir` dizinine indirir ve doğrular.
    /// `downloader` ile gerekli dosyalar indirilir. Kurulumdan önce kullanıcı
    /// onayı alınmış olmalıdır.
    fn install_update(
        &self,
        release: &GitHubRelease,
        dest_dir: &Path,
        downloader: &dyn Downloader,
    ) -> Result<UpdateOutcome, String>;
}

/// Uzaktan dosya indiren arayüz.
pub trait Downloader {
    /// `url` adresinden `destination` yoluna indirir.
    fn download(&self, url: &str, destination: &Path) -> Result<PathBuf, String>;
}

/// Kurulum onayı sonucu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpdateDecision {
    /// Kullanıcı onayladı.
    Confirmed,
    /// Kullanıcı reddetti.
    Rejected,
}

/// Güncelleme onay ekranı için gereken bilgiler.
#[derive(Debug, Clone)]
pub struct UpdateConfirmation {
    /// Mevcut sürüm.
    pub current: Version,
    /// Yeni sürüm.
    pub latest: Version,
    /// Yayın notları.
    pub body: String,
    /// Yayın kaynağı URL'si.
    pub source: String,
    /// Hedef dizin (kullanıcı alanı).
    pub install_dir: PathBuf,
    /// Yapılacak işlemlerin kısa açıklaması.
    pub actions: Vec<String>,
}

/// Nova'nın izlediği GitHub deposu.
pub const NOVA_GITHUB_REPO: &str = "Teknoloji-Filozoflari/Nova";
/// Kaynak (repo) güncellemesi için varsayılan dal.
pub const NOVA_GIT_DEFAULT_BRANCH: &str = "main";
/// `cargo install --git` kaynak URL’si.
pub const NOVA_GIT_SOURCE_URL: &str = "https://github.com/Teknoloji-Filozoflari/Nova.git";

/// Gerçek güncelleme sağlayıcısı: GitHub Releases (`NOVA_GITHUB_REPO`).
///
/// Yayın yoksa (`404`) `Ok(None)` döner — bu "güncelsiniz / yayın yok"
/// anlamına gelir; hata sayılmaz. İkili indirme için yayın varlıkları
/// arasından bu host’a uygun aday seçilir ([`pick_release_asset`]).
#[derive(Debug, Clone, Copy, Default)]
pub struct DefaultUpdateProvider;

impl UpdateProvider for DefaultUpdateProvider {
    fn current_version(&self) -> Version {
        Version::parse(env!("CARGO_PKG_VERSION")).unwrap_or_default()
    }

    fn fetch_latest_release(&self) -> Result<Option<GitHubRelease>, String> {
        fetch_nova_latest_release(NOVA_GITHUB_REPO)
    }
}

/// GitHub Releases API'den Nova yayınını okur.
pub fn fetch_nova_latest_release(repo: &str) -> Result<Option<GitHubRelease>, String> {
    let url = format!("https://api.github.com/repos/{repo}/releases/latest");
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(std::time::Duration::from_secs(45)))
        .build()
        .into();
    let mut request = agent
        .get(&url)
        .header("User-Agent", "nova-update")
        .header("Accept", "application/vnd.github+json");
    if let Ok(token) = std::env::var("GITHUB_TOKEN") {
        if !token.trim().is_empty() {
            request = request.header("Authorization", &format!("Bearer {token}"));
        }
    }
    let mut response = match request.call() {
        Ok(r) => r,
        Err(e) => {
            let msg = e.to_string();
            // Yayın yoksa GitHub 404 döner; bunu hata değil "yayın yok" say.
            if msg.contains("404") {
                return Ok(None);
            }
            return Err(format!("GitHub yayınları okunamadı ({repo}): {e}"));
        }
    };
    let status = response.status().as_u16();
    if status == 404 {
        return Ok(None);
    }
    if !(200..300).contains(&status) {
        return Err(format!(
            "GitHub yayınları okunamadı ({repo}): HTTP {status}"
        ));
    }
    let body = response
        .body_mut()
        .read_to_string()
        .map_err(|e| format!("GitHub yanıtı okunamadı: {e}"))?;
    parse_github_release_json(&body)
}

/// GitHub release JSON gövdesini [`GitHubRelease`]'a çevirir.
pub fn parse_github_release_json(body: &str) -> Result<Option<GitHubRelease>, String> {
    #[derive(serde::Deserialize)]
    struct ApiRelease {
        tag_name: String,
        #[serde(default)]
        body: Option<String>,
        html_url: String,
        #[serde(default)]
        draft: bool,
        #[serde(default)]
        prerelease: bool,
        #[serde(default)]
        assets: Vec<ApiAsset>,
    }
    #[derive(serde::Deserialize)]
    struct ApiAsset {
        name: String,
        browser_download_url: String,
    }
    let api: ApiRelease =
        serde_json::from_str(body).map_err(|e| format!("GitHub JSON okunamadı: {e}"))?;
    if api.draft || api.prerelease {
        return Ok(None);
    }
    let version = Version::parse(&api.tag_name)
        .map_err(|e| format!("yayın etiketi ayrıştırılamadı '{}': {e}", api.tag_name))?;
    let (asset_name, download_url) = pick_release_asset_from(
        api.assets
            .iter()
            .map(|a| (a.name.as_str(), a.browser_download_url.as_str())),
    )
    .map(|(n, u)| (Some(n), Some(u)))
    .unwrap_or((None, None));
    let asset_url = |wanted: &str| {
        api.assets
            .iter()
            .find(|a| a.name == wanted)
            .map(|a| a.browser_download_url.clone())
    };
    let checksums_url = asset_url(verify::SHA256SUMS_ASSET);
    Ok(Some(GitHubRelease {
        tag_name: api.tag_name,
        version,
        body: api.body.unwrap_or_default(),
        html_url: api.html_url,
        draft: api.draft,
        prerelease: api.prerelease,
        asset_name,
        download_url,
        checksums_url,
    }))
}

/// Bu host’un işletim sistemi etiketi (varlık skorlaması için).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HostOs {
    Linux,
    /// glibc istemeyen, her dağıtımda açılan tek dosya.
    LinuxStatic,
    Android,
    Windows,
    MacOs,
}

/// Bu host’un CPU mimarisi (varlık skorlaması için).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HostArch {
    X86_64,
    Aarch64,
}

/// Çalışan ikilinin OS/arch bilgisini döner.
pub fn host_platform() -> (HostOs, HostArch) {
    let os = if cfg!(target_os = "windows") {
        HostOs::Windows
    } else if cfg!(target_os = "macos") {
        HostOs::MacOs
    } else if cfg!(target_os = "android") {
        HostOs::Android
    } else if cfg!(target_env = "musl") {
        HostOs::LinuxStatic
    } else {
        HostOs::Linux
    };
    let arch = if cfg!(target_arch = "aarch64") {
        HostArch::Aarch64
    } else {
        HostArch::X86_64
    };
    (os, arch)
}

/// Yayın JSON'undan bu host için uygun ikili/arşiv adayını seçer.
pub fn pick_release_asset(body: &str) -> Result<(String, String), String> {
    pick_release_asset_for(body, host_platform())
}

/// Yayın JSON'undan verilen OS/arch için aday seçer.
pub fn pick_release_asset_for(
    body: &str,
    platform: (HostOs, HostArch),
) -> Result<(String, String), String> {
    #[derive(serde::Deserialize)]
    struct ApiRelease {
        #[serde(default)]
        assets: Vec<ApiAsset>,
    }
    #[derive(serde::Deserialize)]
    struct ApiAsset {
        name: String,
        browser_download_url: String,
    }
    let api: ApiRelease =
        serde_json::from_str(body).map_err(|e| format!("GitHub JSON okunamadı: {e}"))?;
    pick_release_asset_from_for(
        api.assets
            .iter()
            .map(|a| (a.name.as_str(), a.browser_download_url.as_str())),
        platform,
    )
}

/// Varlık listesinden bu host için en uygun adayı seçer.
pub fn pick_release_asset_from<'a, I>(assets: I) -> Result<(String, String), String>
where
    I: IntoIterator<Item = (&'a str, &'a str)>,
{
    pick_release_asset_from_for(assets, host_platform())
}

/// Varlık listesinden verilen OS/arch için en uygun adayı seçer.
///
/// Distro paketleri (`.deb` / `.rpm`) ve checksum dosyaları elenir; tercih
/// sırası: platform eşleşmesi → arch eşleşmesi → `tar.gz`/`zip` arşivi.
pub fn pick_release_asset_from_for<'a, I>(
    assets: I,
    platform: (HostOs, HostArch),
) -> Result<(String, String), String>
where
    I: IntoIterator<Item = (&'a str, &'a str)>,
{
    let (want_os, want_arch) = platform;
    let mut scored: Vec<(i32, String, String)> = Vec::new();
    for (name, url) in assets {
        let n = name.to_lowercase();
        if n.contains("sha256")
            || n.contains("minisig")
            || n.ends_with(".deb")
            || n.ends_with(".rpm")
            || n.contains("nix-expr")
            || n.contains("checksum")
        {
            continue;
        }
        if !(n.contains("nova")
            || n.ends_with(".tar.gz")
            || n.ends_with(".tgz")
            || n == "nova"
            || n == "nova.exe"
            || n.ends_with(".zip"))
        {
            continue;
        }

        let mut score = 0;
        let is_android = n.contains("android");
        let is_static = n.contains("musl");
        let is_linux = n.contains("linux") && !is_android;
        let is_windows = n.contains("windows") || n.contains("pc-windows") || n.ends_with(".exe");
        let is_macos = n.contains("darwin") || n.contains("apple-darwin") || n.contains("macos");

        match want_os {
            // glibc isteyen dosya Alpine'da hiç açılmaz; tek dosya ise her
            // yerde açılır, başkası yoksa o da olur.
            HostOs::Linux | HostOs::LinuxStatic => {
                if is_linux {
                    score += 10;
                }
                let closed = want_os == HostOs::LinuxStatic && !is_static;
                if is_windows || is_macos || is_android || closed {
                    score -= 30;
                }
                if is_static && want_os == HostOs::Linux {
                    score -= 2;
                }
            }
            HostOs::Android => {
                score += if is_android { 10 } else { -30 };
            }
            HostOs::Windows => {
                if is_windows {
                    score += 10;
                }
                if n.ends_with(".zip") {
                    score += 3;
                }
                if is_linux || is_macos || is_android {
                    score -= 30;
                }
            }
            HostOs::MacOs => {
                if is_macos {
                    score += 10;
                }
                if is_linux || is_windows || is_android {
                    score -= 30;
                }
            }
        }

        let is_x86 = n.contains("x86_64") || n.contains("amd64") || n.contains("x64");
        let is_arm = n.contains("aarch64") || n.contains("arm64");
        match want_arch {
            HostArch::X86_64 => {
                if is_x86 {
                    score += 8;
                }
                if is_arm {
                    score -= 20;
                }
            }
            HostArch::Aarch64 => {
                if is_arm {
                    score += 8;
                }
                if is_x86 {
                    score -= 20;
                }
            }
        }

        if n.contains("nova") {
            score += 3;
        }
        if n.ends_with(".tar.gz") || n.ends_with(".tgz") {
            score += 2;
        }
        if n.ends_with(".zip") && want_os == HostOs::Windows {
            score += 2;
        }
        if n.contains("musl") || n.contains("gnu") || n.contains("msvc") {
            score += 1;
        }

        scored.push((score, name.to_string(), url.to_string()));
    }
    scored.sort_by_key(|a| std::cmp::Reverse(a.0));
    scored
        .into_iter()
        .find(|(s, _, _)| *s > 0)
        .map(|(_, name, url)| (name, url))
        .ok_or_else(|| {
            format!(
                "Yayında bu platform ({want_os:?}/{want_arch:?}) için Nova ikilisi/arşivi bulunamadı. \
                 Kaynak koddan derleyin veya uygun bir GitHub release varlığı ekleyin."
            )
        })
}

/// Yayın JSON'undan Linux x86_64 ikili/arşiv adayını seçer.
///
/// Geriye dönük uyumluluk: eski çağrılar ve testler için korunur; her zaman
/// Linux + x86_64 skorlaması kullanır.
pub fn pick_linux_asset(body: &str) -> Result<(String, String), String> {
    pick_release_asset_for(body, (HostOs::Linux, HostArch::X86_64))
}

/// Varlık listesinden en uygun Linux x86_64 adayını seçer.
pub fn pick_linux_asset_from<'a, I>(assets: I) -> Result<(String, String), String>
where
    I: IntoIterator<Item = (&'a str, &'a str)>,
{
    pick_release_asset_from_for(assets, (HostOs::Linux, HostArch::X86_64))
}

/// Yayın ikilisini doğrulayıp kullanıcı alanına kurar (`~/.local/bin/nova`).
///
/// İndirme [`verify::download_verified_asset`] ile yapılır: `SHA256SUMS.txt`
/// zorunlu ve arşivin özeti onunla tutmalı. Doğrulama tutmazsa mevcut ikiliye
/// dokunulmaz.
pub fn install_nova_release(release: &GitHubRelease) -> Result<UpdateOutcome, String> {
    let work_dir = crate::store::store_install_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("nova-update")
        .join(format!("v{}", release.version));
    let bin_dir = crate::store::path::user_local_bin_dir().unwrap_or_else(dirs_fallback_local_bin);
    // Kurulum dosyayı yerinden oynatır; başlatan kopyanın yolu önceden okunur.
    let started = std::env::current_exe().and_then(|exe| exe.canonicalize());
    let outcome = install_verified_release(
        release,
        &work_dir,
        &bin_dir,
        &crate::store::http::HttpDownloader::new(),
    )?;
    let real = |path: PathBuf| path.canonicalize().ok();
    let places = (
        real(outcome.binary_path.clone()),
        user_home_dir().and_then(real),
    );
    if let (Ok(started), (Some(installed), Some(home))) = (started, places) {
        let path = std::env::var_os("PATH").unwrap_or_default();
        // Yenilenemezse yeni Nova açılınca söyler: `nova_opened_by_terminal`.
        let _ = update_started_copy(&installed, &started, &home, &path);
    }
    Ok(outcome)
}

/// Güncellemenin kurduğu Nova açıkken, yeni bir terminalde `nova` yazınca
/// açılacak olan başka kopya.
pub fn nova_opened_by_terminal() -> Option<PathBuf> {
    let running = std::env::current_exe().ok()?.canonicalize().ok()?;
    let ours = crate::store::path::user_local_bin_dir()?.join(nova_binary_name());
    let path = std::env::var_os("PATH")?;
    nova_opened_instead(&running, &ours.canonicalize().ok()?, &path)
}

/// [`install_nova_release`]'in dizinleri ve indiricisi verilen hali
/// (testler ağa çıkmadan ve gerçek `~/.local/bin`'e yazmadan çağırır).
pub fn install_verified_release(
    release: &GitHubRelease,
    work_dir: &Path,
    bin_dir: &Path,
    downloader: &dyn crate::store::install::Downloader,
) -> Result<UpdateOutcome, String> {
    let archive_path = verify::download_verified_asset(release, work_dir, downloader)?;
    let asset_name = release.asset_name.as_deref().unwrap_or_default();

    std::fs::create_dir_all(bin_dir)
        .map_err(|e| format!("kullanıcı bin dizini oluşturulamadı: {e}"))?;
    let dest = bin_dir.join(nova_binary_name());

    let lower = asset_name.to_lowercase();
    if lower.ends_with(".tar.gz") || lower.ends_with(".tgz") {
        extract_nova_binary_from_tar_gz(&archive_path, &dest)?;
    } else if lower.ends_with(".zip") {
        extract_nova_binary_from_zip(&archive_path, &dest)?;
    } else {
        std::fs::copy(&archive_path, &dest).map_err(|e| format!("ikili kopyalanamadı: {e}"))?;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut perms = std::fs::metadata(&dest)
            .map_err(|e| format!("izinler okunamadı: {e}"))?
            .permissions();
        perms.set_mode(0o755);
        std::fs::set_permissions(&dest, perms)
            .map_err(|e| format!("çalıştırma izni verilemedi: {e}"))?;
    }

    let version = &release.version;
    Ok(UpdateOutcome {
        version: version.clone(),
        install_dir: work_dir.to_path_buf(),
        binary_path: dest.clone(),
        summary: format!(
            "Nova v{version} kuruldu: {} (SHA-256 doğrulandı). Uygulama yeni ikiliyle yeniden başlatılacak.",
            dest.display()
        ),
    })
}

/// Güncellemeyi başlatan Nova başka bir yerdeyse (`~/.cargo/bin` gibi) onu da
/// yeniler. Yoksa yeni açılan terminal eskisini açmayı sürdürür.
///
/// Yalnızca evin içindeki ve `PATH`'teki kopyaya dokunulur: evin dışı paket
/// yöneticisinin, `PATH`'te olmayan `target/debug` gibi yerler geliştiricinindir.
fn update_started_copy(
    installed: &Path,
    started: &Path,
    home: &Path,
    path: &OsStr,
) -> Result<(), String> {
    let in_path = || {
        std::env::split_paths(path)
            .filter_map(|dir| dir.canonicalize().ok())
            .any(|dir| Some(dir.as_path()) == started.parent())
    };
    if started == installed || !started.starts_with(home) || !in_path() {
        return Ok(());
    }
    let mut new = std::fs::File::open(installed).map_err(|e| e.to_string())?;
    write_extracted_binary(&mut new, started)
}

/// Terminale `nova` yazınca açılan başka kopya; bu Nova `ours` değilse ya da
/// açılacak olan zaten buysa `None`.
fn nova_opened_instead(running: &Path, ours: &Path, path: &OsStr) -> Option<PathBuf> {
    if running != ours {
        return None;
    }
    let opened = std::env::split_paths(path)
        .map(|dir| dir.join(nova_binary_name()))
        .find(|file| file.is_file())?;
    let same = opened.canonicalize().is_ok_and(|file| file == running)
        || matches!((std::fs::read(&opened), std::fs::read(running)), (Ok(a), Ok(b)) if a == b);
    (!same).then_some(opened)
}

/// Kurulum hedefi ikili adı (`nova` / `nova.exe`).
pub fn nova_binary_name() -> &'static str {
    if cfg!(target_os = "windows") {
        "nova.exe"
    } else {
        "nova"
    }
}

/// Self-update sonrası yeniden başlatılacak ikiliyi doğrular.
///
/// Başarısızsa TUI oturumu bozulmadan kalmalı; bu yüzden `exec` öncesi
/// dosya varlığı / çalıştırılabilirlik kontrol edilir.
pub fn validate_restart_binary(path: &Path) -> Result<PathBuf, String> {
    if path.as_os_str().is_empty() {
        return Err("yeniden başlatma yolu boş".into());
    }
    let meta = std::fs::metadata(path).map_err(|e| {
        format!(
            "yeni ikili bulunamadı ({}): {e}. Güncelleme kuruldu; Nova'yı elle yeniden açın.",
            path.display()
        )
    })?;
    if !meta.is_file() {
        return Err(format!(
            "yeniden başlatma yolu dosya değil: {}. Nova'yı elle yeniden açın.",
            path.display()
        ));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if meta.permissions().mode() & 0o111 == 0 {
            return Err(format!(
                "yeni ikili çalıştırılabilir değil: {}. Nova'yı elle yeniden açın.",
                path.display()
            ));
        }
    }
    Ok(path.to_path_buf())
}

/// Terminal geri yüklendikten sonra yeni Nova ikilisini çalıştırır.
///
/// Unix'te süreç `exec` ile değiştirilir (temiz el değiştirme). `exec`
/// yalnızca hata durumunda döner — o zaman çağıran süreç ayaktadır ve
/// hata mesajı basılabilir; ham/alt ekran zaten kapatılmış olmalıdır.
pub fn restart_into(binary: &Path) -> Result<(), String> {
    let binary = validate_restart_binary(binary)?;
    // Self-update sonrası TUI argümansız açılır; dahili pager argv'si taşınmaz.
    let args: Vec<std::ffi::OsString> = Vec::new();

    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        let err = std::process::Command::new(&binary).args(&args).exec();
        Err(format!(
            "yeni Nova başlatılamadı ({}): {err}. Güncelleme kuruldu; Nova'yı elle yeniden açın.",
            binary.display()
        ))
    }

    #[cfg(not(unix))]
    {
        std::process::Command::new(&binary)
            .args(&args)
            .spawn()
            .map_err(|e| {
                format!(
                    "yeni Nova başlatılamadı ({}): {e}. Güncelleme kuruldu; Nova'yı elle yeniden açın.",
                    binary.display()
                )
            })?;
        std::process::exit(0);
    }
}

fn dirs_fallback_local_bin() -> PathBuf {
    user_home_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join(".local")
        .join("bin")
}

fn user_home_dir() -> Option<PathBuf> {
    crate::config::home_dir()
}

fn is_nova_archive_member(name: &str) -> bool {
    matches!(name, "nova" | "nova.exe")
}

fn extract_nova_binary_from_tar_gz(archive: &Path, dest: &Path) -> Result<(), String> {
    let file = std::fs::File::open(archive).map_err(|e| format!("arşiv açılamadı: {e}"))?;
    let gz = flate2::read::GzDecoder::new(file);
    let mut archive = tar::Archive::new(gz);
    let mut found = false;
    for entry in archive
        .entries()
        .map_err(|e| format!("arşiv okunamadı: {e}"))?
    {
        let mut entry = entry.map_err(|e| format!("arşiv girişi okunamadı: {e}"))?;
        let path = entry
            .path()
            .map_err(|e| format!("arşiv yolu okunamadı: {e}"))?
            .to_path_buf();
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default();
        if !is_nova_archive_member(name) {
            continue;
        }
        write_extracted_binary(&mut entry, dest)?;
        found = true;
        break;
    }
    if !found {
        return Err("arşivde 'nova' / 'nova.exe' adlı ikili bulunamadı".into());
    }
    Ok(())
}

fn extract_nova_binary_from_zip(archive: &Path, dest: &Path) -> Result<(), String> {
    let file = std::fs::File::open(archive).map_err(|e| format!("zip açılamadı: {e}"))?;
    let mut zip = zip::ZipArchive::new(file).map_err(|e| format!("zip okunamadı: {e}"))?;
    let mut found = false;
    for i in 0..zip.len() {
        let mut entry = zip
            .by_index(i)
            .map_err(|e| format!("zip girişi okunamadı: {e}"))?;
        if entry.is_dir() {
            continue;
        }
        let raw_name = entry
            .name()
            .map_err(|e| format!("zip yolu okunamadı: {e}"))?;
        let name = Path::new(raw_name.as_ref())
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default();
        if !is_nova_archive_member(name) {
            continue;
        }
        write_extracted_binary(&mut entry, dest)?;
        found = true;
        break;
    }
    if !found {
        return Err("zip içinde 'nova' / 'nova.exe' adlı ikili bulunamadı".into());
    }
    Ok(())
}

fn write_extracted_binary(reader: &mut impl std::io::Read, dest: &Path) -> Result<(), String> {
    let tmp = dest.with_extension("tmp");
    {
        let mut out =
            std::fs::File::create(&tmp).map_err(|e| format!("geçici ikili yazılamadı: {e}"))?;
        std::io::copy(reader, &mut out).map_err(|e| format!("ikili çıkarılamadı: {e}"))?;
        // Yerine konduğu an çalışabilsin; iki adım arasında Nova kapanabilir.
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            out.set_permissions(std::fs::Permissions::from_mode(0o755))
                .map_err(|e| format!("çalıştırma izni verilemedi: {e}"))?;
        }
    }
    std::fs::rename(&tmp, dest).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        format!("ikili yerine konamadı: {e}")
    })?;
    Ok(())
}

/// Güncelleme onay ekranı için bilgi hazırlar.
pub fn prepare_update_confirmation(
    current: &Version,
    latest: &Version,
    release: &GitHubRelease,
) -> UpdateConfirmation {
    let install_dir = crate::store::store_install_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("nova-update")
        .join(format!("v{}", latest));
    let mut actions = Vec::new();
    actions.push(format!("Nova v{} → v{} güncellenecek.", current, latest));
    actions.push(format!("Yayın kaynağı: {}", release.html_url));
    actions.push(format!(
        "Kurulum kullanıcı alanına yapılır: {} (sudo/root yok, kullanıcı yapılandırması dokunulmaz).",
        install_dir.display()
    ));
    actions.push("İndirilen arşiv kurulmadan önce SHA256SUMS.txt ile doğrulanır.".to_string());
    actions.push("Yayın notları gösterilecek ve indirme/doğrulama ayrı onayla yürür.".to_string());
    UpdateConfirmation {
        current: current.clone(),
        latest: latest.clone(),
        body: release.body.clone(),
        source: release.html_url.clone(),
        install_dir,
        actions,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Sahte sağlayıcı: sabit mevcut sürüm ve yayın döner.
    struct FakeProvider {
        current: Version,
        latest: Option<GitHubRelease>,
    }

    impl UpdateProvider for FakeProvider {
        fn current_version(&self) -> Version {
            self.current.clone()
        }
        fn fetch_latest_release(&self) -> Result<Option<GitHubRelease>, String> {
            Ok(self.latest.clone())
        }
    }

    #[test]
    fn version_parse_and_display() {
        let v = Version::parse("v0.2.0").unwrap();
        assert_eq!(v.major, 0);
        assert_eq!(v.minor, 2);
        assert_eq!(v.patch, 0);
        assert!(v.pre.is_empty());
        assert_eq!(v.to_string(), "0.2.0");

        let pre = Version::parse("1.0.0-alpha.1").unwrap();
        assert_eq!(pre.pre, vec!["alpha".to_string(), "1".to_string()]);
        assert_eq!(pre.to_string(), "1.0.0-alpha.1");
    }

    #[test]
    fn version_ordering() {
        assert!(Version::parse("0.1.0").unwrap() < Version::parse("0.2.0").unwrap());
        assert!(Version::parse("1.0.0").unwrap() > Version::parse("0.9.9").unwrap());
        assert!(Version::parse("0.10.0").unwrap() > Version::parse("0.9.0").unwrap());
        assert!(Version::parse("1.0.0-alpha").unwrap() < Version::parse("1.0.0").unwrap());
        assert_eq!(
            Version::parse("1.0.0").unwrap(),
            Version::parse("v1.0.0").unwrap()
        );
    }

    #[test]
    fn check_up_to_date_when_latest_none() {
        let provider = FakeProvider {
            current: Version::parse("0.1.0").unwrap(),
            latest: None,
        };
        let latest_release = provider.fetch_latest_release().unwrap();
        assert!(latest_release.is_none());
        let check = UpdateCheck::UpToDate {
            current: provider.current_version(),
        };
        assert!(matches!(check, UpdateCheck::UpToDate { .. }));
    }

    #[test]
    fn check_update_available() {
        let current = Version::parse("0.1.0").unwrap();
        let latest = Version::parse("0.2.0").unwrap();
        let release = GitHubRelease {
            tag_name: "v0.2.0".into(),
            version: latest.clone(),
            body: "Yeni özellikler eklendi.".into(),
            html_url: "https://github.com/nova/releases/tag/v0.2.0".into(),
            draft: false,
            prerelease: false,
            asset_name: Some("nova-v0.2.0-x86_64-unknown-linux-musl.tar.gz".into()),
            download_url: Some(
                "https://github.com/nova/releases/download/v0.2.0/nova.tar.gz".into(),
            ),
            checksums_url: None,
        };
        let provider = FakeProvider {
            current,
            latest: Some(release.clone()),
        };
        let latest_release = provider.fetch_latest_release().unwrap().unwrap();
        assert_eq!(latest_release.version, latest);
        assert!(latest_release.version > provider.current_version());
    }

    #[test]
    fn prepare_update_confirmation_contains_versions_and_source() {
        let current = Version::parse("0.1.0").unwrap();
        let latest = Version::parse("0.2.0").unwrap();
        let release = GitHubRelease {
            tag_name: "v0.2.0".into(),
            version: latest.clone(),
            body: "Yeni özellikler.".into(),
            html_url: "https://github.com/nova/releases/tag/v0.2.0".into(),
            draft: false,
            prerelease: false,
            asset_name: None,
            download_url: None,
            checksums_url: None,
        };
        let confirm = prepare_update_confirmation(&current, &latest, &release);
        assert_eq!(confirm.current, current);
        assert_eq!(confirm.latest, latest);
        assert!(confirm.actions.iter().any(|a| a.contains("sudo/root yok")));
        assert!(confirm.source.contains("github.com"));
    }

    #[test]
    fn pick_linux_asset_prefers_linux_x86_64_nova() {
        let (name, url) = pick_linux_asset_from([
            (
                "nova-v1.0.0-aarch64-apple-darwin.tar.gz",
                "https://example/darwin",
            ),
            (
                "nova-v1.0.0-x86_64-unknown-linux-musl.tar.gz",
                "https://example/linux",
            ),
            ("NOTES.txt", "https://example/notes"),
        ])
        .unwrap();
        assert!(name.contains("linux"));
        assert_eq!(url, "https://example/linux");
    }

    #[test]
    fn pick_linux_asset_rejects_non_linux_fixture() {
        // Canlı GitHub olmadan: yalnız Darwin asset’i Linux seçiciden elenir.
        let err = pick_linux_asset_from([(
            "nova-v0.2.0-aarch64-apple-darwin.tar.gz",
            "https://example/darwin",
        )])
        .unwrap_err();
        assert!(
            err.contains("bulunamadı") || err.to_lowercase().contains("linux"),
            "{err}"
        );
    }

    #[test]
    fn pick_release_asset_linux_aarch64() {
        let assets = [
            (
                "nova-v0.2.0-x86_64-unknown-linux-gnu.tar.gz",
                "https://example/linux-x64",
            ),
            (
                "nova-v0.2.0-aarch64-unknown-linux-gnu.tar.gz",
                "https://example/linux-arm",
            ),
            (
                "nova-v0.2.0-x86_64-unknown-linux-gnu.deb",
                "https://example/deb",
            ),
        ];
        let (name, url) =
            pick_release_asset_from_for(assets, (HostOs::Linux, HostArch::Aarch64)).unwrap();
        assert!(name.contains("aarch64"));
        assert!(name.ends_with(".tar.gz"));
        assert_eq!(url, "https://example/linux-arm");
    }

    #[test]
    fn every_linux_build_renews_itself_with_its_own_kind() {
        let all = [
            "nova-v0.5.0-aarch64-linux-android.tar.gz",
            "nova-v0.5.0-aarch64-unknown-linux-musl.tar.gz",
            "nova-v0.5.0-aarch64-unknown-linux-gnu.tar.gz",
            "nova-v0.5.0-x86_64-unknown-linux-musl.tar.gz",
            "nova-v0.5.0-x86_64-unknown-linux-gnu.tar.gz",
        ];
        let pick = |names: &[&str], os, arch| {
            let assets = names.iter().map(|name| (*name, "https://example/x"));
            pick_release_asset_from_for(assets, (os, arch)).map(|(name, _)| name)
        };
        for (os, arch, wanted) in [
            (HostOs::Android, HostArch::Aarch64, 0),
            (HostOs::LinuxStatic, HostArch::Aarch64, 1),
            (HostOs::Linux, HostArch::Aarch64, 2),
            (HostOs::LinuxStatic, HostArch::X86_64, 3),
            (HostOs::Linux, HostArch::X86_64, 4),
        ] {
            assert_eq!(pick(&all, os, arch).unwrap(), all[wanted]);
        }
        // Eski yayınlarda yalnızca glibc isteyen dosya var.
        assert!(pick(&all[4..], HostOs::LinuxStatic, HostArch::X86_64).is_err());
        assert!(pick(&all[1..], HostOs::Android, HostArch::Aarch64).is_err());
    }

    #[test]
    fn pick_release_asset_windows_zip() {
        let assets = [
            (
                "nova-v0.2.0-x86_64-unknown-linux-gnu.tar.gz",
                "https://example/linux",
            ),
            (
                "nova-v0.2.0-x86_64-pc-windows-msvc.zip",
                "https://example/win",
            ),
        ];
        let (name, url) =
            pick_release_asset_from_for(assets, (HostOs::Windows, HostArch::X86_64)).unwrap();
        assert!(name.contains("windows"));
        assert!(name.ends_with(".zip"));
        assert_eq!(url, "https://example/win");
    }

    #[test]
    fn pick_release_asset_macos_aarch64() {
        let assets = [
            (
                "nova-v0.2.0-x86_64-apple-darwin.tar.gz",
                "https://example/mac-x64",
            ),
            (
                "nova-v0.2.0-aarch64-apple-darwin.tar.gz",
                "https://example/mac-arm",
            ),
            (
                "nova-v0.2.0-aarch64-unknown-linux-gnu.tar.gz",
                "https://example/linux-arm",
            ),
        ];
        let (name, url) =
            pick_release_asset_from_for(assets, (HostOs::MacOs, HostArch::Aarch64)).unwrap();
        assert!(name.contains("aarch64") && name.contains("darwin"));
        assert_eq!(url, "https://example/mac-arm");
    }

    #[test]
    fn pick_linux_x86_64_still_ignores_aarch64_and_foreign_os() {
        let (name, _) = pick_linux_asset_from([
            (
                "nova-v0.2.0-aarch64-unknown-linux-gnu.tar.gz",
                "https://example/arm",
            ),
            (
                "nova-v0.2.0-x86_64-pc-windows-msvc.zip",
                "https://example/win",
            ),
            (
                "nova-v0.2.0-x86_64-unknown-linux-gnu.tar.gz",
                "https://example/x64",
            ),
        ])
        .unwrap();
        assert!(name.contains("x86_64") && name.contains("linux"));
    }

    #[test]
    fn extract_nova_binary_from_zip_reads_nova_exe() {
        let dir = std::env::temp_dir().join(format!(
            "nova-zip-extract-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let zip_path = dir.join("nova.zip");
        {
            let file = std::fs::File::create(&zip_path).unwrap();
            let mut zip = zip::ZipWriter::new(file);
            let opts = zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Stored);
            zip.start_file("nova-v0.2.0-x86_64-pc-windows-msvc/nova.exe", opts)
                .unwrap();
            use std::io::Write;
            zip.write_all(b"fake-nova-windows-binary").unwrap();
            zip.finish().unwrap();
        }
        let dest = dir.join("out-nova.exe");
        extract_nova_binary_from_zip(&zip_path, &dest).unwrap();
        assert_eq!(std::fs::read(&dest).unwrap(), b"fake-nova-windows-binary");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn parse_release_json_without_assets_is_ok() {
        let body = r#"{
            "tag_name": "v0.3.0",
            "html_url": "https://github.com/Teknoloji-Filozoflari/Nova/releases/tag/v0.3.0",
            "body": "deneme",
            "draft": false,
            "prerelease": false,
            "assets": []
        }"#;
        let release = parse_github_release_json(body).unwrap().unwrap();
        assert_eq!(release.version.to_string(), "0.3.0");
        assert!(release.download_url.is_none());
        assert!(release.checksums_url.is_none());
    }

    #[test]
    fn parse_release_json_finds_checksums() {
        let base = "https://github.com/Teknoloji-Filozoflari/Nova/releases/download/v0.4.0";
        let body = format!(
            r#"{{
            "tag_name": "v0.4.0",
            "html_url": "https://github.com/Teknoloji-Filozoflari/Nova/releases/tag/v0.4.0",
            "assets": [
                {{"name": "nova-v0.4.0-x86_64-unknown-linux-gnu.tar.gz",
                  "browser_download_url": "{base}/nova-v0.4.0-x86_64-unknown-linux-gnu.tar.gz"}},
                {{"name": "SHA256SUMS.txt", "browser_download_url": "{base}/SHA256SUMS.txt"}}
            ]
        }}"#
        );
        let release = parse_github_release_json(&body).unwrap().unwrap();
        assert_eq!(
            release.checksums_url.as_deref(),
            Some(format!("{base}/SHA256SUMS.txt").as_str())
        );
    }

    #[test]
    fn install_verified_release_extracts_fixture() {
        use verify::test_fixtures::*;
        let root = temp_dir("nova-install-verified");
        let (work, bin) = (root.join("work"), root.join("bin"));
        let dl = MemDownloader::with_fixture();
        let out = install_verified_release(&fixture_release(), &work, &bin, &dl).expect("install");
        assert_eq!(out.binary_path, bin.join(nova_binary_name()));
        assert_eq!(
            std::fs::read(&out.binary_path).unwrap(),
            b"#!/bin/sh\necho nova-release-fixture\n"
        );
        assert!(out.summary.contains("SHA-256"), "{}", out.summary);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[cfg(unix)]
    #[test]
    fn the_new_binary_can_run_as_soon_as_it_is_in_place() {
        use std::os::unix::fs::PermissionsExt;
        let dest = std::env::temp_dir().join(format!("nova-yerine-{}", std::process::id()));
        write_extracted_binary(&mut &b"#!/bin/sh"[..], &dest).unwrap();
        let mode = std::fs::metadata(&dest).unwrap().permissions().mode();
        std::fs::remove_file(&dest).unwrap();
        assert_eq!(mode & 0o777, 0o755);
    }

    /// Ev klasörü: `.cargo/bin` ve `.local/bin` içinde birer `nova`.
    fn home_with_two(name: &str) -> (PathBuf, PathBuf, PathBuf) {
        let home = verify::test_fixtures::temp_dir(name);
        std::fs::create_dir_all(&home).unwrap();
        let home = home.canonicalize().unwrap();
        let put = |dir: &str, content: &[u8]| {
            let dir = home.join(dir);
            std::fs::create_dir_all(&dir).unwrap();
            let file = dir.join(nova_binary_name());
            std::fs::write(&file, content).unwrap();
            file.canonicalize().unwrap()
        };
        let old = put(".cargo/bin", b"old nova");
        let new = put(".local/bin", b"new nova");
        (home, old, new)
    }

    fn path_of(files: &[&Path]) -> std::ffi::OsString {
        std::env::join_paths(files.iter().map(|file| file.parent().unwrap())).unwrap()
    }

    #[test]
    fn the_copy_the_terminal_opens_is_updated_too() {
        let (home, old, new) = home_with_two("nova-iki-kopya");
        update_started_copy(&new, &old, &home, &path_of(&[&old, &new])).unwrap();
        assert_eq!(std::fs::read(&old).unwrap(), b"new nova");
        assert_eq!(std::fs::read(&new).unwrap(), b"new nova");
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn a_copy_the_terminal_does_not_open_is_left_alone() {
        let (home, old, new) = home_with_two("nova-derleme-kopyasi");
        // Kaynaktan derlenen `target/debug/nova` gibi: klasörü PATH'te değil.
        update_started_copy(&new, &old, &home, &path_of(&[&new])).unwrap();
        assert_eq!(std::fs::read(&old).unwrap(), b"old nova");
        // Ev klasörünün dışı paket yöneticisinindir.
        let other_home = home.join(".local");
        update_started_copy(&new, &old, &other_home, &path_of(&[&old, &new])).unwrap();
        assert_eq!(std::fs::read(&old).unwrap(), b"old nova");
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn another_nova_that_a_new_terminal_opens_is_found() {
        let (home, old, new) = home_with_two("nova-once-gelen");
        let ahead = |path: std::ffi::OsString| nova_opened_instead(&new, &new, &path);
        assert_eq!(ahead(path_of(&[&old, &new])), Some(old.clone()));
        // Yeni kopyanın klasörü PATH'te hiç yoksa da eskisi açılır.
        assert_eq!(ahead(path_of(&[&old])), Some(old.clone()));
        assert_eq!(ahead(path_of(&[&new, &old])), None);
        // Güncellemenin kurduğu yerden açılmadıysa söylenecek bir şey yok.
        let path = path_of(&[&new, &old]);
        assert_eq!(nova_opened_instead(&old, &new, &path), None);
        // Aynı dosyanın kopyası aynı sürümdür.
        std::fs::write(&old, b"new nova").unwrap();
        assert_eq!(ahead(path_of(&[&old, &new])), None);
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn install_verified_release_leaves_existing_binary_on_bad_archive() {
        use verify::test_fixtures::*;
        let root = temp_dir("nova-install-bad");
        let (work, bin) = (root.join("work"), root.join("bin"));
        std::fs::create_dir_all(&bin).unwrap();
        let dest = bin.join(nova_binary_name());
        std::fs::write(&dest, b"old nova").unwrap();
        let mut dl = MemDownloader::with_fixture();
        dl.replace(ARCHIVE, b"tampered archive".to_vec());
        let err = install_verified_release(&fixture_release(), &work, &bin, &dl).unwrap_err();
        assert!(err.contains("SHA-256"), "{err}");
        assert_eq!(std::fs::read(&dest).unwrap(), b"old nova");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn validate_restart_binary_rejects_missing_path() {
        let err =
            validate_restart_binary(Path::new("/tmp/nova-definitely-missing-0087")).unwrap_err();
        assert!(err.contains("bulunamadı") || err.contains("elle"));
    }

    #[test]
    fn validate_restart_binary_accepts_executable() {
        let dir = std::env::temp_dir().join(format!(
            "nova-restart-validate-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let bin = dir.join("nova");
        std::fs::write(&bin, b"#!/bin/sh\necho ok\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mut perms = std::fs::metadata(&bin).unwrap().permissions();
            perms.set_mode(0o755);
            std::fs::set_permissions(&bin, perms).unwrap();
        }
        let ok = validate_restart_binary(&bin).unwrap();
        assert_eq!(ok, bin);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn cargo_user_bin_dir_uses_cargo_home_not_local_bin() {
        let _guard = crate::test_env::lock();
        let prev_cargo = std::env::var_os("CARGO_HOME");
        let prev_home = std::env::var_os("HOME");
        let root = std::env::temp_dir().join(format!(
            "nova-cargo-home-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let cargo_home = root.join("cargo-home");
        let fake_home = root.join("home");
        std::fs::create_dir_all(&cargo_home).unwrap();
        std::fs::create_dir_all(fake_home.join(".local/bin")).unwrap();
        std::env::set_var("CARGO_HOME", &cargo_home);
        std::env::set_var("HOME", &fake_home);
        let dir = cargo_user_bin_dir();
        assert_eq!(dir, cargo_home.join("bin"));
        assert!(
            !dir.ends_with(".local/bin"),
            "kaynak güncellemesi ~/.local/bin seçmemeli: {}",
            dir.display()
        );
        match prev_cargo {
            Some(v) => std::env::set_var("CARGO_HOME", v),
            None => std::env::remove_var("CARGO_HOME"),
        }
        match prev_home {
            Some(v) => std::env::set_var("HOME", v),
            None => std::env::remove_var("HOME"),
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn parse_cargo_installing_nova_path_extracts_absolute() {
        let nova = std::env::temp_dir().join("cargo-bin").join("nova");
        assert_eq!(
            parse_cargo_installing_nova_path(&format!("  Installing {}", nova.display())),
            Some(nova)
        );
        assert_eq!(
            parse_cargo_installing_nova_path("   Compiling nova v0.1.0"),
            None
        );
        assert_eq!(
            parse_cargo_installing_nova_path("  Installing relative/nova"),
            None
        );
    }

    #[test]
    fn resolve_cargo_nova_binary_prefers_log_path() {
        let dir = std::env::temp_dir().join(format!(
            "nova-resolve-cargo-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let bin = dir.join("nova");
        std::fs::write(&bin, b"#!/bin/sh\necho nova\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mut perms = std::fs::metadata(&bin).unwrap().permissions();
            perms.set_mode(0o755);
            std::fs::set_permissions(&bin, perms).unwrap();
        }
        let resolved = resolve_cargo_nova_binary(Some(&bin)).unwrap();
        assert_eq!(resolved, bin);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn publish_cargo_nova_replaces_plain_local_bin_for_arch_path() {
        let _guard = crate::test_env::lock();
        let prev_home = std::env::var_os("HOME");
        let root = std::env::temp_dir().join(format!(
            "nova-publish-cargo-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let _ = std::fs::remove_dir_all(&root);
        let home = root.join("home");
        let cargo_bin = root.join("cargo/bin");
        let local_bin = home.join(".local/bin");
        std::fs::create_dir_all(&cargo_bin).unwrap();
        std::fs::create_dir_all(&local_bin).unwrap();
        let cargo_nova = cargo_bin.join("nova");
        std::fs::write(&cargo_nova, b"#!/bin/sh\necho cargo-nova\n").unwrap();
        let stale = local_bin.join("nova");
        std::fs::write(&stale, b"#!/bin/sh\necho stale-releases\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            for p in [&cargo_nova, &stale] {
                let mut perms = std::fs::metadata(p).unwrap().permissions();
                perms.set_mode(0o755);
                std::fs::set_permissions(p, perms).unwrap();
            }
        }
        std::env::set_var("HOME", &home);
        // macOS'ta geçici klasörün yolu bir bağlantıdan geçer.
        let cargo_nova = std::fs::canonicalize(&cargo_nova).unwrap();
        let restart = publish_cargo_nova_for_restart(&cargo_nova);
        assert_eq!(restart, cargo_nova);
        #[cfg(unix)]
        {
            let meta = std::fs::symlink_metadata(&stale).unwrap();
            assert!(
                meta.file_type().is_symlink(),
                "Arch PATH için düz Releases dosyası symlink olmalı"
            );
            assert_eq!(std::fs::read_link(&stale).unwrap(), cargo_nova);
        }
        match prev_home {
            Some(v) => std::env::set_var("HOME", v),
            None => std::env::remove_var("HOME"),
        }
        let _ = std::fs::remove_dir_all(&root);
    }
}
