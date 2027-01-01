//! Mağaza kataloğu modülü.
//!
//! Mağaza kataloğu, uygulamanın mevcut araç kataloğundan
//! (`assets/catalog/*.toml`) **ayrı** tutulur. Mağaza, henüz Nova'ya
//! eklenmemiş ancak Nova'nın kullanıcı alanına kurabileceği uygulamaların
//! listesini tutar.
//!
//! Mağaza kaydı aşağıdaki alanları taşır:
//!
//! - `id` — değişmez ve benzersiz kimlik (birleştirme anahtarı)
//! - `name` — uygulama adı
//! - `description` — Türkçe kısa açıklama
//! - `category` — kısa ve anlaşılır kategori adı
//! - `source` — kaynak/proje sayfası
//! - `license` — lisans bilgisi
//! - `executable` — executable adı
//! - `install_method` — kurulum yöntemi (`manual` | `download_archive` |
//!   `pipx` | `npm` | `cargo` | `brew` | `apt` | `dnf` | `pacman` | `uv`)
//! - `supported_platforms` — desteklenen platformlar (`linux-x64`, `linux-aarch64`)
//! - `checksum` — SHA-256 doğrulama özeti
//! - `checksum_type` — "sha256" gibi
//! - `version` — kurulacak sürüm
//! - `download_url` — indirilecek arşivin `https://` adresi (tek-arch yedek)
//! - `artifacts` — mimariye özel arşiv URL/checksum/release desenleri
//! - `install_command` — paket yöneticisi yöntemlerinde kabuksuz argv
//! - `install_notes` — alternatifler ve resmî URL (özellikle `manual`)
//! - `repository_url` — isteğe bağlı GitHub depo URL’si (yıldız / Depo linki;
//!   `release.repo` yokken). Yalnızca `https://github.com/…`
//! - `signature` — isteğe bağlı upstream imza (minisign/cosign/gpg/attestation)
//!
//! Katalog verisi UI koduna gömülmez; ayrı `assets/store/*.toml` dosyalarından
//! (kategoriye göre) `include_str!` ile yüklenir. Açılışta son imzası
//! doğrulanmış yerel kopya tercih edilir; mağazada `U` ile Nova-Store
//! Releases’tan imzalı uzak katalog denenir (`remote`).

pub mod channel;
pub mod extras;
pub mod github;
pub mod guard;
pub mod held;
pub mod host;
pub mod http;
pub mod install;
pub mod loader;
pub mod manifest;
pub mod manual_options;
pub mod native_cli;
pub mod net;
pub mod path;
pub mod platform;
pub mod registry;
pub mod remote;
pub mod repo_sync;
pub mod signature;
pub mod stars;
pub mod step;
pub mod sync;
pub mod trust;
pub mod try_run;
pub mod way;

pub use platform::CpuArch;

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Mağaza kategorileri (kısa ve anlaşılır).
///
/// tuiui / awesome-tuis kapsamına yaklaşır; mevcut Türkçe adlar korunur:
/// Dashboards→Paneller, Development→Geliştirme, Editors→Editörler,
/// File Managers→Dosya ve Arama, Docker/LXC/K8s→Konteyner,
/// Messaging→Mesajlaşma, Multimedia→Medya, Productivity→Verimlilik,
/// Games→Oyunlar, Screensavers→Ekran Koruyucular, Miscellaneous→Günlük.
/// Git/Ağ/Veritabanı/Güvenlik Nova’ya özgüdür.
pub const STORE_CATEGORIES: &[&str] = &[
    "AI",
    "Git",
    "Dosya ve Arama",
    "Geliştirme",
    "Paket ve Sürüm",
    "Editörler",
    "Kabuk ve İstem",
    "Sistem",
    "Paneller",
    "Ağ",
    "Konteyner",
    "Bulut ve Altyapı",
    "Veritabanı",
    "Güvenlik",
    "Medya",
    "Mesajlaşma",
    "Verimlilik",
    "Oyunlar",
    "Ekran Koruyucular",
    "Web",
    "Günlük",
];

/// Mağaza sekmesinin sol panelde görünen adı.
///
/// Mağaza, araç kategorileriyle aynı sekme listesinde yer alır; ayrı bir
/// modal değildir. Bu etiket hem çizimde hem de "hangi sekmedeyim"
/// sorusunun cevabında kullanılır.
pub const STORE_TAB_LABEL: &str = "Mağaza";

/// Ayarlar sekmesinin sol panelde görünen adı (Mağaza'nın altında).
pub const SETTINGS_TAB_LABEL: &str = "Ayarlar";

/// Kurulum yöntemi.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InstallMethod {
    /// Kullanıcının resmî kurulum yönergelerini takip etmesi gerekir.
    /// Nova kurulum yapmaz; yalnızca talimat gösterilir (`curl | bash` vb.).
    Manual,
    /// Nova indirip kullanıcı alanına çıkarır (checksum doğrulanırsa).
    #[default]
    DownloadArchive,
    /// `pipx install …` (kullanıcı onayı sonrası, kabuksuz argv).
    Pipx,
    /// `npm install -g …` (kullanıcı onayı sonrası, kabuksuz argv).
    Npm,
    /// `cargo install …` (kullanıcı onayı sonrası, kabuksuz argv).
    Cargo,
    /// `brew install …` (kullanıcı onayı sonrası, kabuksuz argv).
    Brew,
    /// `sudo apt install …` (kullanıcı onayı sonrası, kabuksuz argv).
    Apt,
    /// `sudo dnf install …` (kullanıcı onayı sonrası, kabuksuz argv).
    Dnf,
    /// `sudo pacman -S …` (kullanıcı onayı sonrası, kabuksuz argv).
    Pacman,
    /// `uv tool install …` (kullanıcı onayı sonrası, kabuksuz argv).
    Uv,
    /// `nix profile install nixpkgs#…` (kullanıcı onayı sonrası, kabuksuz argv).
    Nix,
    /// `go install modül@sürüm` (kullanıcı onayı sonrası, kabuksuz argv).
    Go,
    /// `winget install …` (kullanıcı onayı sonrası, kabuksuz argv).
    Winget,
    /// Termux'ta `pkg install …` (kullanıcı onayı sonrası, kabuksuz argv).
    Pkg,
}

impl InstallMethod {
    /// Bu yöntem için Enter ile "Kur" eylemi sunulabilir mi?
    ///
    /// `manual` dışındaki tüm yöntemler onay sonrası kurulabilir.
    /// `curl | bash` kayıtları bilerek `manual` kalır.
    pub fn is_installable(self) -> bool {
        !matches!(self, InstallMethod::Manual)
    }

    /// Arşiv indirip SHA-256 ile doğrulayan yöntem mi?
    pub fn is_archive(self) -> bool {
        matches!(self, InstallMethod::DownloadArchive)
    }

    /// Paket yöneticisi (pipx/npm/cargo/brew/apt/dnf/pacman/uv) yöntemi mi?
    pub fn is_package_manager(self) -> bool {
        matches!(
            self,
            InstallMethod::Pipx
                | InstallMethod::Npm
                | InstallMethod::Cargo
                | InstallMethod::Brew
                | InstallMethod::Apt
                | InstallMethod::Dnf
                | InstallMethod::Pacman
                | InstallMethod::Uv
                | InstallMethod::Nix
                | InstallMethod::Go
                | InstallMethod::Winget
                | InstallMethod::Pkg
        )
    }

    /// Terminalde soru sorar mı? winget kaynağının koşullarını, kurucu da
    /// Windows'un iznini kişiye sorar; Nova onun adına kabul etmez.
    pub fn asks(self) -> bool {
        self == Self::Winget
    }

    /// `sudo` parola / TTY isteyebilecek sistem PM’i mi (apt/dnf/pacman)?
    pub fn needs_elevated_tty(self) -> bool {
        matches!(
            self,
            InstallMethod::Apt | InstallMethod::Dnf | InstallMethod::Pacman
        )
    }

    /// Arayüzde gösterilecek kısa etiket (ör. detay satırı).
    pub fn short_label(self) -> &'static str {
        match self {
            InstallMethod::Manual => "manual",
            InstallMethod::DownloadArchive => "archive",
            InstallMethod::Pipx => "pipx",
            InstallMethod::Npm => "npm",
            InstallMethod::Cargo => "cargo",
            InstallMethod::Brew => "brew",
            InstallMethod::Apt => "apt",
            InstallMethod::Dnf => "dnf",
            InstallMethod::Pacman => "pacman",
            InstallMethod::Uv => "uv",
            InstallMethod::Nix => "nix",
            InstallMethod::Go => "go",
            InstallMethod::Winget => "winget",
            InstallMethod::Pkg => "pkg",
        }
    }

    /// Arayüzde gösterilecek açıklama.
    pub fn label(self) -> &'static str {
        match self {
            InstallMethod::Manual => "Resmî talimat (Nova kurmuyor)",
            InstallMethod::DownloadArchive => "Nova kullanıcı alanına indirir",
            InstallMethod::Pipx => "pipx (onaylı komut)",
            InstallMethod::Npm => "npm (onaylı komut)",
            InstallMethod::Cargo => "cargo (onaylı komut)",
            InstallMethod::Brew => "brew (onaylı komut)",
            InstallMethod::Apt => "apt (onaylı komut)",
            InstallMethod::Dnf => "dnf (onaylı komut)",
            InstallMethod::Pacman => "pacman (onaylı komut)",
            InstallMethod::Uv => "uv (onaylı komut)",
            InstallMethod::Nix => "nix (onaylı komut)",
            InstallMethod::Go => "go (onaylı komut)",
            InstallMethod::Winget => "winget (onaylı komut)",
            InstallMethod::Pkg => "pkg (onaylı komut)",
        }
    }
}

/// Mimariye özel arşiv varlığı (`[[apps.artifacts]]`).
///
/// `download_archive` kayıtlarında host CPU’ya göre URL / SHA-256 / canlı
/// sürüm asset deseni seçilir. Üst düzey `download_url`/`checksum` yalnızca
/// `artifacts` boşken (eski tek-arch kayıtlar) kullanılır.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ArchArtifact {
    /// CPU mimarisi: `x86_64` veya `aarch64` (eş anlamlılar kabul).
    pub arch: String,
    /// Bu mimari için `https://` indirme adresi.
    pub download_url: String,
    /// SHA-256 özeti (64 hex).
    pub checksum: String,
    /// Checksum türü (varsayılan sha256).
    #[serde(default)]
    pub checksum_type: Option<String>,
    /// Canlı takip için bu mimariye özel asset deseni (opsiyonel).
    #[serde(default)]
    pub asset_pattern: Option<String>,
    /// Canlı takip için bu mimariye özel checksum dosyası deseni.
    #[serde(default)]
    pub checksum_asset_pattern: Option<String>,
}

impl ArchArtifact {
    /// `arch` alanını [`CpuArch`] olarak çözer.
    pub fn cpu_arch(&self) -> Option<CpuArch> {
        CpuArch::parse(&self.arch)
    }
}

/// Tek bir mağaza kaydı.
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct StoreEntry {
    /// Değişmez ve benzersiz kimlik.
    pub id: String,
    /// Uygulama adı.
    pub name: String,
    /// Türkçe kısa açıklama.
    pub description: String,
    /// Kategori (bkz. `STORE_CATEGORIES`).
    pub category: String,
    /// Kaynak/proje sayfası.
    pub source: String,
    /// Lisans bilgisi.
    pub license: String,
    /// Executable adı.
    pub executable: String,
    /// Kurulum yöntemi.
    #[serde(default)]
    pub install_method: InstallMethod,
    /// Desteklenen platformlar.
    #[serde(default)]
    pub supported_platforms: Vec<String>,
    /// SHA-256 doğrulama özeti (opsiyonel; `artifacts` yoksa arşiv için zorunlu).
    #[serde(default)]
    pub checksum: Option<String>,
    /// Checksum türü (opsiyonel).
    #[serde(default)]
    pub checksum_type: Option<String>,
    /// Kurulacak sürüm (ör. "15.2.0"). Yalnızca `download_archive` için.
    #[serde(default)]
    pub version: Option<String>,
    /// İndirilecek arşivin adresi (tek-arch yedek; `artifacts` tercih edilir).
    ///
    /// Yalnızca `download_archive` yöntemde, `artifacts` boşken zorunludur;
    /// `https://` şemasında olmalıdır. Nova bu adresi `curl | sh` gibi bir
    /// kabuk betiği olarak çalıştırmaz, dosyayı indirip doğrular.
    #[serde(default)]
    pub download_url: Option<String>,
    /// Mimariye özel arşiv varlıkları (`x86_64` / `aarch64`).
    #[serde(default)]
    pub artifacts: Vec<ArchArtifact>,
    /// Paket yöneticisi kurulumunda çalıştırılacak argv (kabuk yok).
    ///
    /// Örnek: `["pipx", "install", "aider-chat"]` veya
    /// `["sudo", "apt", "install", "-y", "htop"]`. Yalnızca
    /// [`InstallMethod::is_package_manager`] yöntemlerinde zorunludur.
    /// `curl | bash` / `sh -c` burada kabul edilmez.
    #[serde(default)]
    pub install_command: Option<Vec<String>>,
    /// Resmî / alternatif kurulum yönergesi (özellikle `manual`).
    #[serde(default)]
    pub install_notes: Option<String>,
    /// Canlı sürüm takibi için izlenecek GitHub deposu.
    ///
    /// Depo **gömülü katalogda sabittir**; ağdan gelen veri yalnızca sürüm
    /// ipucu verir, bütünlük upstream'in yayımladığı checksum dosyasından
    /// gelir. `None` ise bu uygulama canlı olarak takip edilmez.
    #[serde(default)]
    pub release: Option<manifest::ReleaseSource>,
    /// İsteğe bağlı GitHub depo adresi (yıldız sayısı / Depo linki).
    ///
    /// `release.repo` yokken detay panelinde yıldız çekmek için kullanılır.
    /// Yalnızca `https://github.com/owner/repo` kabul edilir; `source`
    /// (proje sitesi) yıldız için tek başına yeterli değildir.
    #[serde(default)]
    pub repository_url: Option<String>,
    /// Upstream imza üstverisi (SHA-256 ötesinde, mümkünse doğrulanır).
    ///
    /// Yalnızca `download_archive` kayıtlarında anlamlıdır. UI'da
    /// `hash+sig` rozeti üretir; kurulumda araç PATH'teyse imza da
    /// doğrulanır.
    #[serde(default)]
    pub signature: Option<trust::SignatureSpec>,
    /// Katalogdaki GitHub yıldız sayısı (Nova-Store haftalık günceller).
    ///
    /// Sıralama ve çevrimdışı gösterim içindir; detay paneli canlı sayıyı
    /// çekebildiğinde onu tercih eder.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stars: Option<u64>,
    /// Son 365 günde Homebrew üzerinden istenerek yapılan kurulum sayısı.
    ///
    /// Nova kullanım verisi toplamaz; "en çok kurulan" bilgisi Homebrew'un
    /// herkese açık istatistiğinden gelir.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub installs: Option<u64>,
}

impl StoreEntry {
    /// Popülerlik sıralaması için puan: önce yıldız, sonra kurulum.
    pub fn popularity(&self) -> (u64, u64) {
        (self.stars.unwrap_or(0), self.installs.unwrap_or(0))
    }

    /// Uygulamanın sorguyla eşleşme düzeyi; eşleşmiyorsa `None`.
    ///
    /// Ad ve komut, sonra kategori, sonra açıklama, en son kaynak deposunun
    /// yolu aranır (bkz. [`crate::search::Relevance`]).
    pub fn search_rank(&self, query: &crate::search::Query) -> Option<crate::search::Relevance> {
        query.rank(&crate::search::Fields {
            names: &[self.name.as_str(), self.executable.as_str()],
            categories: &[self.category.as_str()],
            description: &self.description,
            extra: &[source_search_path(&self.source)],
        })
    }

    /// Bu kayıt verilen mimariyi destekliyor mu?
    ///
    /// `supported_platforms` boşsa (eski/gevşek kayıt) tüm mimariler kabul
    /// edilir. Aksi hâlde etiket veya `artifacts` eşleşmesi gerekir.
    pub fn supports_arch(&self, arch: CpuArch) -> bool {
        if self.supported_platforms.is_empty() {
            return true;
        }
        if self
            .supported_platforms
            .iter()
            .any(|p| platform::platform_matches(p, arch))
        {
            return true;
        }
        self.artifact_for(arch).is_some()
    }

    /// Verilen mimari için `[[apps.artifacts]]` kaydı.
    pub fn artifact_for(&self, arch: CpuArch) -> Option<&ArchArtifact> {
        self.artifacts.iter().find(|a| a.cpu_arch() == Some(arch))
    }

    /// Host mimarisi için indirme URL + SHA-256.
    pub fn resolve_download_for(&self, arch: CpuArch) -> Result<(String, String), String> {
        if let Some(art) = self.artifact_for(arch) {
            return Ok((art.download_url.clone(), art.checksum.clone()));
        }
        if !self.artifacts.is_empty() {
            return Err(format!(
                "'{}' için {} mimarisinde arşiv varlığı yok",
                self.id,
                arch.as_str()
            ));
        }
        if !self.supports_arch(arch) {
            return Err(format!(
                "'{}' {} mimarisini desteklemiyor",
                self.id,
                arch.as_str()
            ));
        }
        let url = self
            .download_url
            .as_deref()
            .map(str::trim)
            .filter(|u| !u.is_empty())
            .ok_or_else(|| format!("'{}' için download_url eksik", self.id))?;
        let sum = self
            .checksum
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| format!("'{}' için checksum eksik", self.id))?;
        Ok((url.to_string(), sum.to_string()))
    }

    /// Host mimarisine göre canlı sürüm kaynağı (asset desenleri override).
    ///
    /// Yalnızca `asset_pattern` doluysa (veya artifact override ile doluyorsa)
    /// döner — repo-only `release` yıldız / Depo için kullanılır, U denetimine girmez.
    pub fn release_source_for(&self, arch: CpuArch) -> Option<manifest::ReleaseSource> {
        let mut src = self.release.clone()?;
        if let Some(art) = self.artifact_for(arch) {
            if let Some(pattern) = art.asset_pattern.as_ref().filter(|p| !p.trim().is_empty()) {
                src.asset_pattern = pattern.clone();
            }
            if art.checksum_asset_pattern.is_some() {
                src.checksum_asset_pattern = art.checksum_asset_pattern.clone();
            }
        }
        if !src.tracks_releases() {
            return None;
        }
        Some(src)
    }
}

/// Mağaza dosyasının kök yapısı.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct StoreFile {
    #[serde(default)]
    pub apps: Vec<StoreEntry>,
    /// Hazır araç profilleri ("Web geliştirici", "DevOps" …).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub profiles: Vec<StoreProfile>,
}

/// Tek seferde kurulabilen hazır araç takımı.
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
pub struct StoreProfile {
    /// Benzersiz kimlik (ör. `web`).
    pub id: String,
    /// Görünen ad (ör. "Web geliştirici").
    pub name: String,
    /// Kısa Türkçe açıklama.
    #[serde(default)]
    pub description: String,
    /// Profildeki uygulama kimlikleri.
    #[serde(default)]
    pub apps: Vec<String>,
}

/// Büyük sayıları kısa Türkçe biçimde yazar: `950`, `12,3 bin`, `1,2 milyon`.
pub fn compact_count(n: u64) -> String {
    fn one_decimal(v: f64, unit: &str) -> String {
        let text = format!("{v:.1}");
        let text = text.strip_suffix(".0").unwrap_or(&text).replace('.', ",");
        format!("{text} {unit}")
    }
    match n {
        0..=999 => n.to_string(),
        1_000..=999_949 => one_decimal(n as f64 / 1_000.0, "bin"),
        _ => one_decimal(n as f64 / 1_000_000.0, "milyon"),
    }
}

/// Mağaza katalogı.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Store {
    entries: Vec<StoreEntry>,
    profiles: Vec<StoreProfile>,
}

impl Store {
    /// Girişlerden mağaza katalogu oluşturur.
    ///
    /// # Doğrulama kuralları
    ///
    /// 1. Kimlikler benzersiz olmalıdır.
    /// 2. Kategori `STORE_CATEGORIES` listesinden biri olmalıdır.
    /// 3. `download_archive` yöntemli bir kaydın **hem** `download_url`
    ///    **hem** `checksum` alanı olmalıdır. Doğrulanamayan bir indirme
    ///    için Nova "Kur" eylemi sunmaz; böylece eksik metadata nedeniyle
    ///    checksum'siz dosya çalıştırılmaz.
    /// 4. `download_url` yalnızca `https://` şemasında olabilir.
    /// 5. Paket yöneticisi yöntemleri (`pipx`/`npm`/`cargo`/`brew`/`apt`)
    ///    geçerli bir [`StoreEntry::install_command`] argv taşımalıdır.
    pub fn from_entries(entries: Vec<StoreEntry>) -> Result<Self, String> {
        if entries.is_empty() {
            return Err("mağaza kataloğu boş olamaz".into());
        }
        let mut seen = std::collections::HashSet::new();
        for entry in &entries {
            if !seen.insert(entry.id.clone()) {
                return Err(format!(
                    "mağaza kataloğunda yinelenen kimlik: '{}'",
                    entry.id
                ));
            }
            if !STORE_CATEGORIES.contains(&entry.category.as_str()) {
                return Err(format!(
                    "'{}' için bilinmeyen kategori '{}'; geçerli kategoriler: {}",
                    entry.id,
                    entry.category,
                    STORE_CATEGORIES.join(", ")
                ));
            }
            if entry.install_method.is_archive() {
                validate_archive_entry(entry)?;
            }
            if entry.install_method.is_package_manager() {
                let argv = entry.install_command.as_deref().unwrap_or_default();
                validate_install_command(entry.install_method, argv)
                    .map_err(|e| format!("'{}' için install_command geçersiz: {e}", entry.id))?;
            }
            // Canlı takip kaynağı varsa kendi kurallarına uymalıdır.
            if let Some(release) = &entry.release {
                release.validate().map_err(|e| {
                    format!("'{}' için canlı sürüm kaynağı geçersiz: {e}", entry.id)
                })?;
            }
            if let Some(signature) = &entry.signature {
                if !entry.install_method.is_archive() {
                    return Err(format!(
                        "'{}' için signature yalnızca download_archive kayıtlarında \
                         kullanılabilir",
                        entry.id
                    ));
                }
                signature
                    .validate()
                    .map_err(|e| format!("'{}' için signature geçersiz: {e}", entry.id))?;
            }
        }
        Ok(Self {
            entries,
            profiles: Vec::new(),
        })
    }

    /// Profilleri ekler. Katalogda olmayan uygulamalar ve boş kalan ya da
    /// kimliği tekrarlanan profiller atlanır; liste boşsa gömülü profiller
    /// kullanılır (eski kataloglar profil taşımaz).
    pub fn with_profiles(mut self, profiles: Vec<StoreProfile>) -> Self {
        let source = if profiles.is_empty() {
            crate::store::loader::builtin_profiles()
        } else {
            profiles
        };
        let mut seen = std::collections::BTreeSet::new();
        self.profiles = source
            .into_iter()
            .filter_map(|mut p| {
                if p.id.trim().is_empty() || !seen.insert(p.id.clone()) {
                    return None;
                }
                p.apps.retain(|id| self.entries.iter().any(|e| &e.id == id));
                (!p.apps.is_empty()).then_some(p)
            })
            .collect();
        self
    }

    /// Hazır araç profilleri.
    pub fn profiles(&self) -> &[StoreProfile] {
        &self.profiles
    }

    /// Aynı kategoride, en popüler `limit` benzer araç (kendisi hariç).
    ///
    /// Popülerlik bilgisi olmayan araçlar yalnızca liste dolmazsa eklenir.
    pub fn similar_to(&self, id: &str, limit: usize) -> Vec<&StoreEntry> {
        let Some(me) = self.get_by_id(id) else {
            return Vec::new();
        };
        let mut same: Vec<&StoreEntry> = self
            .entries
            .iter()
            .filter(|e| e.category == me.category && e.id != me.id)
            .collect();
        same.sort_by(|a, b| {
            b.popularity()
                .cmp(&a.popularity())
                .then(a.name.cmp(&b.name))
        });
        same.truncate(limit);
        same
    }

    /// Tüm girişlere salt okunur erişim.
    pub fn entries(&self) -> &[StoreEntry] {
        &self.entries
    }

    /// Test / senkron yolları için girişlere yazılabilir erişim.
    pub fn entries_mut(&mut self) -> &mut [StoreEntry] {
        &mut self.entries
    }

    /// Kimliğe göre giriş döner.
    pub fn get_by_id(&self, id: &str) -> Option<&StoreEntry> {
        self.entries.iter().find(|e| e.id == id)
    }

    /// Kurulum sonrası bir kaydın **bilinen** sürümünü günceller.
    ///
    /// Böylece "yeni sürüm var" göstergesi kurulumdan sonra söner. Gömülü
    /// katalog dosyası değişmez; bu yalnızca bellekteki bilgiyi tazeler.
    pub fn mark_installed(
        &mut self,
        id: &str,
        version: &str,
        checksum: &str,
        download_url: &str,
    ) -> bool {
        let Some(entry) = self.entries.iter_mut().find(|e| e.id == id) else {
            return false;
        };
        if !version.trim().is_empty() {
            entry.version = Some(version.to_string());
        }
        // Yalnızca geçerli değerler yazılır: bozuk özet ya da şemasız adres
        // kaydı geçersiz hâle getirir.
        if is_sha256_hex(checksum) {
            entry.checksum = Some(checksum.to_lowercase());
        }
        if download_url.starts_with("https://") {
            entry.download_url = Some(download_url.to_string());
        }
        true
    }

    /// Kategoriye göre filtreler.
    pub fn by_category(&self, category: &str) -> Vec<&StoreEntry> {
        self.entries
            .iter()
            .filter(|e| e.category == category)
            .collect()
    }

    /// Ad, komut, kategori, açıklama ve kaynak deposunda arama yapar
    /// (büyük/küçük harfe duyarsız). En iyi eşleşme üsttedir
    /// ([`StoreEntry::search_rank`]); aynı düzeydekiler katalog sırasında.
    pub fn search(&self, query: &str) -> Vec<&StoreEntry> {
        let Some(query) = crate::search::Query::new(query) else {
            return Vec::new();
        };
        crate::search::ranked(&self.entries, |e| e.search_rank(&query))
    }
}

/// Kaynak adresinin aranan kısmı: şeması ve alan adı atılmış yol
/// (`https://github.com/sharkdp/bat` → `sharkdp/bat`).
///
/// Alan adı aranmaz: kaynakların çoğu github.com'da olduğundan "git" ya da
/// "hub" araması neredeyse bütün mağazayı getirirdi.
fn source_search_path(source: &str) -> &str {
    let rest = source.split_once("://").map_or(source, |(_, rest)| rest);
    rest.split_once('/').map_or("", |(_, path)| path)
}

/// Mağaza kurulum hedef dizini (kullanıcı alanı).
///
/// Nova'nın kendi veri dizininden ayrı, ancak kullanıcının ev dizini altında
/// tutulan bir konumdur. Sistem dizinlerine yazılmaz.
///
/// `NOVA_STORE_DIR` ortam değişkeni verilmişse o yol kullanılır (yalnızca
/// testler ve taşınabilir kurulumlar için; `NOVA_STATE` ile aynı desendir).
#[allow(clippy::question_mark)]
pub fn store_install_dir() -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os("NOVA_STORE_DIR").filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(dir));
    }
    let xdg_data = std::env::var_os("XDG_DATA_HOME");
    let home = crate::config::home_dir().map(PathBuf::into_os_string);
    let xdg = xdg_data.filter(|v| !v.is_empty());
    let base = match (xdg, home) {
        (Some(xdg), _) => Path::new(xdg.as_os_str()).join("nova"),
        (None, Some(h)) => PathBuf::from(h.as_os_str())
            .join(".local")
            .join("share")
            .join("nova"),
        (None, None) => return None,
    };
    Some(base.join("store"))
}

/// Bir mağaza uygulamasının kurulum dizini (`<store>/<id>`).
pub fn store_app_dir(id: &str) -> Option<PathBuf> {
    Some(store_install_dir()?.join(id))
}

/// Bir mağaza uygulamasının çalıştırılabilir dosyalarının dizini
/// (`<store>/<id>/bin`).
///
/// Nova, mağazadan kurulan uygulamaları buradan tespit eder; böylece
/// kurulumdan sonra araç "kurulu" görünür.
pub fn store_app_bin_dir(id: &str) -> Option<PathBuf> {
    Some(store_app_dir(id)?.join("bin"))
}

/// `checksum` alanının SHA-256 biçiminde olup olmadığını kontrol eder.
///
/// 64 onaltılık karakter olmalıdır; küçük/büyük harf ikisi de kabul edilir.
pub fn is_sha256_hex(value: &str) -> bool {
    let v = value.trim();
    v.len() == 64 && v.chars().all(|c| c.is_ascii_hexdigit())
}

/// `download_archive` kaydının URL/checksum/`artifacts` kurallarını doğrular.
fn validate_archive_entry(entry: &StoreEntry) -> Result<(), String> {
    if entry.artifacts.is_empty() {
        let url = entry.download_url.as_deref().unwrap_or_default();
        if url.trim().is_empty() {
            return Err(format!(
                "'{}' için download_url eksik; indirilebilir kayıtlar \
                 doğrulanabilir bir adres taşımalı (veya [[apps.artifacts]]).",
                entry.id
            ));
        }
        if !url.starts_with("https://") {
            return Err(format!(
                "'{}' için download_url yalnızca https:// şemasında olabilir: '{}'",
                entry.id, url
            ));
        }
        match entry.checksum.as_deref() {
            None => {
                return Err(format!(
                    "'{}' için checksum eksik; indirilebilir kayıtlar SHA-256 \
                     doğrulama özeti taşımalı.",
                    entry.id
                ))
            }
            Some(sum) if !is_sha256_hex(sum) => {
                return Err(format!(
                    "'{}' için checksum SHA-256 değil: '{}'",
                    entry.id, sum
                ))
            }
            Some(_) => {}
        }
        return Ok(());
    }

    let mut seen = std::collections::HashSet::new();
    for art in &entry.artifacts {
        let Some(arch) = art.cpu_arch() else {
            return Err(format!(
                "'{}' artifact arch geçersiz: '{}' (x86_64 veya aarch64)",
                entry.id, art.arch
            ));
        };
        if !seen.insert(arch) {
            return Err(format!(
                "'{}' için yinelenen artifact mimarisi: {}",
                entry.id,
                arch.as_str()
            ));
        }
        if !art.download_url.starts_with("https://") {
            return Err(format!(
                "'{}' ({}) download_url yalnızca https:// olabilir: '{}'",
                entry.id,
                arch.as_str(),
                art.download_url
            ));
        }
        if !is_sha256_hex(&art.checksum) {
            return Err(format!(
                "'{}' ({}) checksum SHA-256 değil: '{}'",
                entry.id,
                arch.as_str(),
                art.checksum
            ));
        }
        if let Some(pattern) = art.asset_pattern.as_deref() {
            if pattern.trim().is_empty() {
                return Err(format!(
                    "'{}' ({}) asset_pattern boş olamaz",
                    entry.id,
                    arch.as_str()
                ));
            }
        }
        if let Some(pattern) = art.checksum_asset_pattern.as_deref() {
            if pattern.trim().is_empty() {
                return Err(format!(
                    "'{}' ({}) checksum_asset_pattern boş olamaz",
                    entry.id,
                    arch.as_str()
                ));
            }
        }
    }
    Ok(())
}

/// Paket yöneticisi `install_command` argv'sini doğrular.
///
/// # Kurallar
///
/// - Boş olamaz; her argüman boşluksuz ve boş olmamalıdır.
/// - Program `sh` / `bash` / `curl` / `wget` / `env` olamaz (sessiz
///   `curl | bash` yolunu kapatır).
/// - Yönteme göre ilk program: `pipx` / `npm` / `cargo` / `brew` / `uv`,
///   veya `apt`/`dnf`/`pacman` için `apt`/`dnf`/`pacman` ya da
///   `sudo apt|dnf|pacman …`.
/// - Argümanlarda tek başına `|` kabul edilmez.
pub fn validate_install_command(method: InstallMethod, argv: &[String]) -> Result<(), String> {
    if !method.is_package_manager() {
        return Err("yalnızca paket yöneticisi yöntemleri install_command taşır".into());
    }
    if argv.is_empty() {
        return Err("install_command boş olamaz".into());
    }
    for (i, arg) in argv.iter().enumerate() {
        if arg.trim().is_empty() {
            return Err(format!("argv[{i}] boş"));
        }
        if arg.contains('\0') {
            return Err(format!("argv[{i}] geçersiz karakter içeriyor"));
        }
        if arg == "|" {
            return Err("kabuk borusu '|' argv olarak kabul edilmez".into());
        }
    }
    let program = argv[0].as_str();
    const FORBIDDEN: &[&str] = &["sh", "bash", "zsh", "fish", "curl", "wget", "env"];
    if FORBIDDEN.contains(&program) {
        return Err(format!(
            "program '{program}' güvenlik nedeniyle reddedildi; paket yöneticisi kullanın"
        ));
    }
    match method {
        InstallMethod::Pipx if program == "pipx" => Ok(()),
        InstallMethod::Npm if program == "npm" => Ok(()),
        InstallMethod::Cargo if program == "cargo" => Ok(()),
        InstallMethod::Brew if program == "brew" => Ok(()),
        InstallMethod::Apt if program == "apt" => Ok(()),
        InstallMethod::Apt if program == "sudo" => {
            if argv.get(1).map(String::as_str) != Some("apt") {
                return Err("sudo sonrası program 'apt' olmalıdır".into());
            }
            Ok(())
        }
        InstallMethod::Dnf if program == "dnf" => Ok(()),
        InstallMethod::Dnf if program == "sudo" => {
            if argv.get(1).map(String::as_str) != Some("dnf") {
                return Err("sudo sonrası program 'dnf' olmalıdır".into());
            }
            Ok(())
        }
        InstallMethod::Pacman if program == "pacman" => validate_pacman_sync_argv(argv),
        InstallMethod::Pacman if program == "sudo" => {
            if argv.get(1).map(String::as_str) != Some("pacman") {
                return Err("sudo sonrası program 'pacman' olmalıdır".into());
            }
            validate_pacman_sync_argv(&argv[1..])
        }
        InstallMethod::Uv if program == "uv" => {
            if argv.get(1).map(String::as_str) != Some("tool") {
                return Err("uv için 'uv tool …' bekleniyor".into());
            }
            let verb = argv.get(2).map(String::as_str);
            if !matches!(verb, Some("install") | Some("upgrade")) {
                return Err("uv tool install|upgrade bekleniyor".into());
            }
            Ok(())
        }
        InstallMethod::Nix if program == "nix" => validate_nix_argv(argv, &["install", "add"]),
        InstallMethod::Go if program == "go" => validate_go_argv(argv),
        InstallMethod::Winget if program == "winget" => Ok(()),
        InstallMethod::Pkg if program == "pkg" => Ok(()),
        InstallMethod::Pipx
        | InstallMethod::Npm
        | InstallMethod::Cargo
        | InstallMethod::Brew
        | InstallMethod::Apt
        | InstallMethod::Dnf
        | InstallMethod::Pacman
        | InstallMethod::Uv
        | InstallMethod::Nix
        | InstallMethod::Go
        | InstallMethod::Winget
        | InstallMethod::Pkg => Err(format!(
            "'{}' yöntemi için program '{program}' beklenmiyor",
            method.short_label()
        )),
        InstallMethod::Manual | InstallMethod::DownloadArchive => unreachable!(),
    }
}

/// `nix` için deneysel özellik bayrağı: `nix profile` ve `nixpkgs#…`
/// flakes/nix-command ister; varsayılan Nix kurulumunda kapalı olabilir.
pub const NIX_FEATURE_ARGS: [&str; 2] = ["--extra-experimental-features", "nix-command flakes"];

/// `nix [--extra-experimental-features …] profile <verb> nixpkgs#ATTR…`
/// biçimini doğrular. Yalnızca `nixpkgs#` kaynaklı paketler kabul edilir.
pub fn validate_nix_argv(argv: &[String], verbs: &[&str]) -> Result<(), String> {
    let mut rest = argv.iter().skip(1).map(String::as_str).peekable();
    if rest.peek() == Some(&NIX_FEATURE_ARGS[0]) {
        rest.next();
        rest.next();
    }
    if rest.next() != Some("profile") {
        return Err("nix için 'nix profile …' bekleniyor".into());
    }
    let verb = rest.next().unwrap_or_default();
    if !verbs.contains(&verb) {
        return Err(format!("nix profile {} bekleniyor", verbs.join("|")));
    }
    let targets: Vec<&str> = rest.filter(|a| !a.starts_with('-')).collect();
    if targets.is_empty() {
        return Err("nix profile hedef paket bekliyor".into());
    }
    if verb == "install" || verb == "add" {
        if let Some(bad) = targets.iter().find(|t| !t.starts_with("nixpkgs#")) {
            return Err(format!("nix yalnızca nixpkgs#… kurar: '{bad}'"));
        }
    }
    Ok(())
}

/// `go install modül@sürüm` dışındaki biçimleri reddeder: bayrak (`-toolexec`
/// başka program çalıştırır), yerel klasör ve birden çok modül geçmez.
fn validate_go_argv(argv: &[String]) -> Result<(), String> {
    let [_, verb, target] = argv else {
        return Err("go için 'go install modül@sürüm' bekleniyor".into());
    };
    let known = |c: char| c.is_ascii_alphanumeric() || "./-_~+".contains(c);
    let module_ok = |module: &str| {
        let host = module.split('/').next().unwrap_or_default();
        host.contains('.')
            && !host.starts_with('.')
            && module
                .split('/')
                .all(|part| !part.is_empty() && part != "..")
            && module.chars().all(known)
    };
    match target.split_once('@') {
        Some((module, version))
            if verb == "install"
                && module_ok(module)
                && !version.is_empty()
                && version.chars().all(known) =>
        {
            Ok(())
        }
        _ => Err(format!("go install modül@sürüm bekleniyor: '{target}'")),
    }
}

/// `pacman` argv’sinde senkron kurulum/yükseltme (`-S` / `-Sy` / `-Syu` …) var mı?
fn validate_pacman_sync_argv(argv: &[String]) -> Result<(), String> {
    // argv[0] == "pacman"
    let has_sync = argv.iter().skip(1).any(|a| {
        let s = a.as_str();
        s == "-S"
            || s == "--sync"
            || (s.starts_with('-') && !s.starts_with("--") && s.chars().skip(1).any(|c| c == 'S'))
    });
    if has_sync {
        Ok(())
    } else {
        Err("pacman için -S/--sync bekleniyor".into())
    }
}

/// Onay ve durum satırında göstermek üzere argv'yi güvenli biçimde birleştirir.
///
/// Kabuk çalıştırmaz; yalnızca görüntüleme içindir. Argümanlar boşluk
/// içeriyorsa tek tırnakla sarmalanır.
pub fn format_install_command(argv: &[String]) -> String {
    argv.iter()
        .map(|a| {
            if a.chars()
                .any(|c| c.is_whitespace() || "\"'`$&|;<>()".contains(c))
            {
                format!("'{a}'")
            } else {
                a.clone()
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Testler için mağaza dizinini geçici bir konuma sabitler.
///
/// `NOVA_STORE_DIR` ortam değişkeni süreç boyunca **bir kez** ayarlanır.
/// Böylece mağaza testleri gerçek kullanıcı dizinine yazmaz; her test
/// kendi alt dizinini kullanır ve sonunda siler.
#[cfg(test)]
pub fn test_store_dir() -> PathBuf {
    static DIR: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    DIR.get_or_init(|| {
        let dir = std::env::temp_dir().join(format!("nova-store-test-{}", std::process::id()));
        std::env::set_var("NOVA_STORE_DIR", &dir);
        dir
    })
    .clone()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Test kataloğundan indirilebilir bir kayıt üretir.
    #[test]
    fn go_installs_one_module_with_a_version() {
        let check = |text: &str| {
            let argv: Vec<String> = text.split(' ').map(str::to_string).collect();
            validate_install_command(InstallMethod::Go, &argv)
        };
        assert!(check("go install github.com/charmbracelet/glow@latest").is_ok());
        assert!(check("go install mvdan.cc/sh/v3/cmd/shfmt@v3.10.0").is_ok());
        assert!(check("go install filippo.io/age/cmd/...@latest").is_ok());
        for bad in [
            "go run github.com/x/y@latest",
            "go install github.com/x/y",
            "go install github.com/x/y@",
            "go install github.com/x/../y@latest",
            "go install ./y@latest",
            "go install /tmp/y@latest",
            "go install -toolexec=/tmp/x github.com/x/y@latest",
            "go install github.com/x/y@latest github.com/x/z@latest",
            "go install yerel@latest",
            "sudo go install github.com/x/y@latest",
            "gofmt install github.com/x/y@latest",
        ] {
            assert!(check(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn compact_count_uses_turkish_units() {
        assert_eq!(compact_count(950), "950");
        assert_eq!(compact_count(1_000), "1 bin");
        assert_eq!(compact_count(12_345), "12,3 bin");
        assert_eq!(compact_count(999_999), "1 milyon");
        assert_eq!(compact_count(2_450_000), "2,5 milyon");
    }

    #[test]
    fn similar_tools_are_same_category_by_popularity() {
        let mut a = installable_entry("a");
        a.stars = Some(10);
        let mut b = installable_entry("b");
        b.stars = Some(500);
        let mut c = installable_entry("c");
        c.installs = Some(9_000);
        let mut other = installable_entry("other");
        other.category = "Git".into();
        other.stars = Some(1_000_000);
        let store = Store::from_entries(vec![a, b, c, other]).unwrap();
        let ids: Vec<&str> = store
            .similar_to("a", 3)
            .iter()
            .map(|e| e.id.as_str())
            .collect();
        assert_eq!(ids, ["b", "c"]);
    }

    #[test]
    fn profiles_drop_unknown_apps_and_duplicates() {
        let store = Store::from_entries(vec![installable_entry("a")])
            .unwrap()
            .with_profiles(vec![
                StoreProfile {
                    id: "p".into(),
                    name: "P".into(),
                    description: String::new(),
                    apps: vec!["a".into(), "yok".into()],
                },
                StoreProfile {
                    id: "p".into(),
                    name: "Kopya".into(),
                    description: String::new(),
                    apps: vec!["a".into()],
                },
                StoreProfile {
                    id: "bos".into(),
                    name: "Boş".into(),
                    description: String::new(),
                    apps: vec!["yok".into()],
                },
            ]);
        assert_eq!(store.profiles().len(), 1);
        assert_eq!(store.profiles()[0].apps, ["a"]);
    }

    fn installable_entry(id: &str) -> StoreEntry {
        StoreEntry {
            id: id.into(),
            name: id.into(),
            description: "d".into(),
            category: "Günlük".into(),
            source: "https://example.org/".into(),
            license: "MIT".into(),
            executable: "rg".into(),
            install_method: InstallMethod::DownloadArchive,
            supported_platforms: vec!["linux-x64".into()],
            checksum: Some("a".repeat(64)),
            checksum_type: Some("sha256".into()),
            version: Some("1.0.0".into()),
            download_url: Some("https://example.org/a.tar.gz".into()),
            artifacts: vec![],
            install_command: None,
            install_notes: None,
            release: None,
            repository_url: None,
            signature: None,
            stars: None,
            installs: None,
        }
    }

    fn pipx_entry(id: &str) -> StoreEntry {
        StoreEntry {
            id: id.into(),
            name: id.into(),
            description: "d".into(),
            category: "Günlük".into(),
            source: "https://example.org/".into(),
            license: "MIT".into(),
            executable: id.into(),
            install_method: InstallMethod::Pipx,
            supported_platforms: vec!["linux-x64".into()],
            checksum: None,
            checksum_type: None,
            version: None,
            download_url: None,
            artifacts: vec![],
            install_command: Some(vec!["pipx".into(), "install".into(), format!("{id}-pkg")]),
            install_notes: Some(format!("pipx: pipx install {id}-pkg")),
            release: None,
            repository_url: None,
            signature: None,
            stars: None,
            installs: None,
        }
    }

    #[test]
    fn is_sha256_hex_accepts_only_64_hex_chars() {
        assert!(is_sha256_hex(&"a".repeat(64)));
        assert!(is_sha256_hex(&"A".repeat(64)));
        assert!(!is_sha256_hex(&"a".repeat(63)));
        assert!(!is_sha256_hex(&"g".repeat(64)));
        assert!(!is_sha256_hex(""));
    }

    #[test]
    fn download_archive_entry_requires_download_url() {
        let mut entry = installable_entry("a");
        entry.download_url = None;
        let err = Store::from_entries(vec![entry]).unwrap_err();
        assert!(err.contains("download_url"), "{err}");
    }

    #[test]
    fn download_archive_entry_requires_checksum() {
        let mut entry = installable_entry("a");
        entry.checksum = None;
        let err = Store::from_entries(vec![entry]).unwrap_err();
        assert!(err.contains("checksum"), "{err}");
    }

    #[test]
    fn download_archive_entry_requires_valid_sha256() {
        let mut entry = installable_entry("a");
        entry.checksum = Some("kisa".into());
        let err = Store::from_entries(vec![entry]).unwrap_err();
        assert!(err.contains("SHA-256"), "{err}");
    }

    #[test]
    fn download_url_must_use_https() {
        let mut entry = installable_entry("a");
        entry.download_url = Some("http://example.org/a.tar.gz".into());
        let err = Store::from_entries(vec![entry]).unwrap_err();
        assert!(err.contains("https"), "{err}");
    }

    #[test]
    fn manual_entry_needs_no_url_or_checksum() {
        let mut entry = installable_entry("a");
        entry.install_method = InstallMethod::Manual;
        entry.download_url = None;
        entry.checksum = None;
        assert!(Store::from_entries(vec![entry]).is_ok());
    }

    #[test]
    fn manual_entries_are_not_installable() {
        assert!(!InstallMethod::Manual.is_installable());
        assert!(InstallMethod::DownloadArchive.is_installable());
        assert!(InstallMethod::Pipx.is_installable());
        assert!(InstallMethod::Apt.is_package_manager());
        assert!(!InstallMethod::DownloadArchive.is_package_manager());
        assert!(InstallMethod::DownloadArchive.is_archive());
    }

    #[test]
    fn package_manager_entry_requires_valid_command() {
        let mut entry = pipx_entry("x");
        entry.install_command = None;
        let err = Store::from_entries(vec![entry.clone()]).unwrap_err();
        assert!(err.contains("install_command"), "{err}");

        entry.install_command = Some(vec!["curl".into(), "https://x".into()]);
        let err = Store::from_entries(vec![entry.clone()]).unwrap_err();
        assert!(
            err.contains("reddedildi") || err.contains("beklenmiyor"),
            "{err}"
        );

        entry.install_command = Some(vec!["pipx".into(), "install".into(), "x-pkg".into()]);
        assert!(Store::from_entries(vec![entry]).is_ok());
    }

    #[test]
    fn apt_command_may_use_sudo_apt() {
        let mut entry = pipx_entry("htop");
        entry.install_method = InstallMethod::Apt;
        entry.install_command = Some(vec![
            "sudo".into(),
            "apt".into(),
            "install".into(),
            "-y".into(),
            "htop".into(),
        ]);
        assert!(Store::from_entries(vec![entry]).is_ok());
    }

    #[test]
    fn dnf_pacman_and_uv_commands_validate() {
        let mut dnf = pipx_entry("htop-dnf");
        dnf.install_method = InstallMethod::Dnf;
        dnf.install_command = Some(vec![
            "sudo".into(),
            "dnf".into(),
            "install".into(),
            "-y".into(),
            "htop".into(),
        ]);
        assert!(Store::from_entries(vec![dnf]).is_ok());

        let mut pacman = pipx_entry("htop-pacman");
        pacman.install_method = InstallMethod::Pacman;
        pacman.install_command = Some(vec![
            "sudo".into(),
            "pacman".into(),
            "-S".into(),
            "--noconfirm".into(),
            "htop".into(),
        ]);
        assert!(Store::from_entries(vec![pacman]).is_ok());

        assert!(validate_install_command(
            InstallMethod::Pacman,
            &["sudo".into(), "pacman".into(), "-Q".into(), "htop".into()]
        )
        .is_err());

        let mut uv = pipx_entry("llm-uv");
        uv.install_method = InstallMethod::Uv;
        uv.install_command = Some(vec![
            "uv".into(),
            "tool".into(),
            "install".into(),
            "llm".into(),
        ]);
        assert!(Store::from_entries(vec![uv]).is_ok());

        assert!(validate_install_command(
            InstallMethod::Uv,
            &["uv".into(), "pip".into(), "install".into(), "x".into()]
        )
        .is_err());
        assert!(InstallMethod::Pacman.needs_elevated_tty());
    }

    #[test]
    fn format_install_command_quotes_risky_args() {
        let formatted = format_install_command(&[
            "npm".into(),
            "install".into(),
            "-g".into(),
            "@scope/pkg".into(),
        ]);
        assert_eq!(formatted, "npm install -g @scope/pkg");
        let quoted = format_install_command(&["echo".into(), "a b".into()]);
        assert!(quoted.contains("'a b'"), "{quoted}");
    }

    #[test]
    fn mark_installed_updates_the_known_version() {
        let mut store = Store::from_entries(vec![installable_entry("a")]).unwrap();
        let sum = "b".repeat(64);
        assert!(store.mark_installed("a", "2.0.0", &sum, "https://example.org/yeni.tar.gz"));
        let entry = store.get_by_id("a").unwrap();
        assert_eq!(entry.version.as_deref(), Some("2.0.0"));
        assert_eq!(entry.checksum.as_deref(), Some(sum.as_str()));
        assert_eq!(
            entry.download_url.as_deref(),
            Some("https://example.org/yeni.tar.gz")
        );
    }

    #[test]
    fn mark_installed_never_writes_invalid_values() {
        let mut store = Store::from_entries(vec![installable_entry("a")]).unwrap();
        let sum = "b".repeat(64);
        store.mark_installed("a", "2.0.0", &sum, "https://example.org/yeni.tar.gz");
        // Bozuk özet ve şemasız adres yok sayılır.
        store.mark_installed("a", "3.0.0", "bozuk", "http://guvensiz");
        let entry = store.get_by_id("a").unwrap();
        assert_eq!(entry.version.as_deref(), Some("3.0.0"));
        assert_eq!(entry.checksum.as_deref(), Some(sum.as_str()));
        assert_eq!(
            entry.download_url.as_deref(),
            Some("https://example.org/yeni.tar.gz")
        );
        // Katalog hâlâ geçerli olmalı.
        assert!(Store::from_entries(store.entries().to_vec()).is_ok());
    }

    #[test]
    fn mark_installed_ignores_unknown_ids() {
        let mut store = Store::from_entries(vec![installable_entry("a")]).unwrap();
        assert!(!store.mark_installed("yok", "1.0.0", &"c".repeat(64), "https://x/y"));
    }
}
