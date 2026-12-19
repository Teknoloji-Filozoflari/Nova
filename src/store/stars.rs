//! Mağaza / Kurulu detay için GitHub yıldız sayısı.
//!
//! Yalnızca **doğrulanmış** depo adreslerinden okunur:
//! - `release.repo` (`owner/repo` veya `https://github.com/owner/repo`)
//! - isteğe bağlı `repository_url` (yalnızca `https://github.com/owner/repo…`)
//!
//! `source` tek başına yıldız için kullanılmaz (proje sitesi ≠ GitHub deposu).
//! İstekler UI iş parçacığı dışında yapılır.
//! `GITHUB_TOKEN` varsa kimlikli istek atılır ama **ekrana yazılmaz**.
//!
//! # Önbellek
//!
//! Kimliksiz GitHub API'si IP başına saatte 60 istekle sınırlıdır. Alınan
//! sayılar alındıkları zamanla `stars-cache.toml` dosyasına yazılır ve
//! [`STARS_TTL_SECS`] boyunca ağa çıkmadan gösterilir. Süresi geçmiş sayı
//! gösterilmeye devam eder; detay açıldığında arka planda bir kez yenilenir.
//! Yenileme başarısız olursa eski sayı kalır. Hatalar diske yazılmaz: bu
//! oturumda o depo yeniden sorulmaz, bir sonraki açılışta sorulur.

use crate::store::StoreEntry;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// Yıldız önbelleği anahtarı: `owner/repo`.
pub type StarsRepoKey = String;

/// Kalıcı yıldız sayısının geçerlilik süresi (7 gün).
///
/// Yıldız sayısı yavaş değişir; bir depo haftada en fazla bir kez sorulur.
pub const STARS_TTL_SECS: u64 = 7 * 24 * 60 * 60;

/// Yıldız sayısını çeken fonksiyon (`owner`, `name`); testlerde sahtesi
/// verilir.
pub type StarsFetchFn = fn(&str, &str) -> Result<u64, String>;

/// Bir deponun bilinen yıldız sayısı.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CachedStars {
    /// Yıldız sayısı.
    pub stars: u64,
    /// Sayının alındığı UNIX zamanı (saniye).
    pub fetched_at: u64,
}

impl CachedStars {
    /// Sayı hâlâ taze mi?
    pub fn is_fresh(&self, now: u64) -> bool {
        now.saturating_sub(self.fetched_at) < STARS_TTL_SECS
    }
}

/// `stars-cache.toml` dosyasının biçimi.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
struct StarsFile {
    #[serde(default)]
    repos: BTreeMap<StarsRepoKey, CachedStars>,
}

/// Yıldız önbelleği: bilinen sayılar (diskten ve bu oturumdan) ve bu
/// oturumda sorulmuş depolar.
#[derive(Debug, Clone, Default)]
pub struct StarsCache {
    /// Kalıcı kopyanın yolu; `None` ise yalnızca bellekte tutulur.
    path: Option<PathBuf>,
    known: BTreeMap<StarsRepoKey, CachedStars>,
    asked: BTreeSet<StarsRepoKey>,
}

impl StarsCache {
    /// Yalnızca bellekte tutulan önbellek (testler, `$HOME` yok).
    pub fn in_memory() -> Self {
        Self::default()
    }

    /// `path`teki önbelleği okur. Dosya yoksa ya da bozuksa boş başlar;
    /// bozuk dosya silinmez, ilk başarılı sorguda üzerine yazılır.
    pub fn load(path: PathBuf) -> Self {
        let known = std::fs::read_to_string(&path)
            .ok()
            .and_then(|text| toml::from_str::<StarsFile>(&text).ok())
            .map(|file| file.repos)
            .unwrap_or_default();
        Self {
            path: Some(path),
            known,
            asked: BTreeSet::new(),
        }
    }

    /// Bilinen yıldız sayısı (süresi geçmiş olsa bile).
    pub fn stars(&self, key: &str) -> Option<u64> {
        self.known.get(key).map(|c| c.stars)
    }

    /// Depo bu oturumda sorulup sonuç alındı mı (başarılı ya da değil)?
    pub fn was_asked(&self, key: &str) -> bool {
        self.asked.contains(key)
    }

    /// Depo şimdi sorulmalı mı? Sayı bilinmiyorsa ya da süresi geçmişse ve
    /// bu oturumda henüz sorulmadıysa.
    pub fn needs_fetch(&self, key: &str, now: u64) -> bool {
        !self.asked.contains(key) && self.known.get(key).is_none_or(|c| !c.is_fresh(now))
    }

    /// Bir sorgunun sonucunu işler. Başarılı sayı kaydedilir ve (kalıcıysa)
    /// diske yazılır; hata bilinen sayıyı silmez. Depo bu oturumda yeniden
    /// sorulmaz.
    pub fn record(&mut self, outcome: StarsFetchOutcome, now: u64) {
        self.asked.insert(outcome.key.clone());
        if let Ok(stars) = outcome.result {
            self.insert(outcome.key, stars, now);
            if let Some(path) = &self.path {
                // Önbellek: yazılamazsa sayı yalnızca bu oturumda kalır.
                let _ = save_stars_file(path, &self.known);
            }
        }
    }

    /// Bir sayıyı alındığı zamanla yazar (diske yazmaz).
    pub fn insert(&mut self, key: impl Into<StarsRepoKey>, stars: u64, fetched_at: u64) {
        self.known
            .insert(key.into(), CachedStars { stars, fetched_at });
    }
}

/// Kalıcı yıldız önbelleğinin yolu (`<store>/stars-cache.toml`).
pub fn cache_path() -> Option<PathBuf> {
    Some(crate::store::store_install_dir()?.join("stars-cache.toml"))
}

/// Bilinen sayıları atomik olarak yazar (geçici dosya + yeniden adlandırma).
fn save_stars_file(path: &Path, repos: &BTreeMap<StarsRepoKey, CachedStars>) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("'{}' oluşturulamadı: {e}", parent.display()))?;
    }
    let file = StarsFile {
        repos: repos.clone(),
    };
    let text = toml::to_string_pretty(&file)
        .map_err(|e| format!("yıldız önbelleği TOML'a çevrilemedi: {e}"))?;
    let tmp = path.with_extension(format!("tmp-{}", std::process::id()));
    std::fs::write(&tmp, text).map_err(|e| format!("'{}' yazılamadı: {e}", tmp.display()))?;
    std::fs::rename(&tmp, path).map_err(|e| format!("'{}' yerine konamadı: {e}", path.display()))
}

/// Arka plan yıldız sorgusu sonucu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StarsFetchOutcome {
    /// `owner/repo` anahtarı.
    pub key: StarsRepoKey,
    /// Sayı veya hata (hata metni UI’da token içermemelidir).
    pub result: Result<u64, String>,
}

/// Doğrulanmış GitHub deposu (`owner` / `name`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifiedGithubRepo {
    pub owner: String,
    pub name: String,
}

impl VerifiedGithubRepo {
    /// Önbellek / API yolu anahtarı.
    pub fn key(&self) -> StarsRepoKey {
        format!("{}/{}", self.owner, self.name)
    }

    /// Tarayıcıda açılabilir HTTPS adres.
    pub fn https_url(&self) -> String {
        format!("https://github.com/{}/{}", self.owner, self.name)
    }
}

/// `owner/repo` veya `https://github.com/owner/repo[/…]` → doğrulanmış depo.
///
/// GitHub dışı host’lar ve eksik parçalar reddedilir. Yolun yalnızca
/// `owner/repo` (isteğe bağlı trailing slash / `.git`) kısmı alınır.
pub fn parse_verified_github_repo(raw: &str) -> Option<VerifiedGithubRepo> {
    let raw = raw.trim();
    if raw.is_empty() {
        return None;
    }

    let path = if let Some(rest) = raw.strip_prefix("https://github.com/") {
        rest
    } else if let Some(rest) = raw.strip_prefix("http://github.com/") {
        // Yıldız API’si için kabul edilmez; HTTPS zorunlu.
        let _ = rest;
        return None;
    } else if raw.starts_with("https://") || raw.starts_with("http://") {
        return None;
    } else {
        raw
    };

    let path = path.trim_start_matches('/').trim_end_matches('/');
    let path = path.strip_suffix(".git").unwrap_or(path);
    let mut parts = path.split('/');
    let owner = parts.next()?.trim();
    let name = parts.next()?.trim();
    // Fazladan yol (issues, tree, …) varsa yine owner/repo yeterli — kabul.
    if owner.is_empty() || name.is_empty() {
        return None;
    }
    if owner.contains(' ') || name.contains(' ') {
        return None;
    }
    if !owner
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return None;
    }
    if !name
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.')
    {
        return None;
    }
    Some(VerifiedGithubRepo {
        owner: owner.to_string(),
        name: name.to_string(),
    })
}

/// Mağaza kaydından yıldız için doğrulanmış depo.
///
/// Öncelik: `release.repo` → `repository_url`. `source` kullanılmaz.
pub fn verified_repo_for_store_entry(entry: &StoreEntry) -> Option<VerifiedGithubRepo> {
    if let Some(release) = &entry.release {
        if let Some(repo) = parse_verified_github_repo(&release.repo) {
            return Some(repo);
        }
    }
    entry
        .repository_url
        .as_deref()
        .and_then(parse_verified_github_repo)
}

/// Kurulu araç detayı: özel `repo_url` veya güvenilir Mağaza eşleşmesi.
///
/// Özel `repo_url` yalnızca GitHub ise kabul edilir. Mağaza tarafında
/// `verified_repo_for_store_entry` kuralları geçerlidir.
pub fn verified_repo_for_tool(
    tool_repo_url: Option<&str>,
    store: Option<&StoreEntry>,
) -> Option<VerifiedGithubRepo> {
    if let Some(url) = tool_repo_url {
        if let Some(repo) = parse_verified_github_repo(url) {
            return Some(repo);
        }
    }
    store.and_then(verified_repo_for_store_entry)
}

#[derive(Debug, Deserialize)]
struct RepoApiResponse {
    stargazers_count: u64,
}

/// GitHub depo yıldız sayısını çeker (`GET /repos/{owner}/{repo}`).
///
/// `GITHUB_TOKEN` ortam değişkeni varsa `Authorization` eklenir; değer
/// hiçbir yerde loglanmaz / döndürülmez.
pub fn fetch_stargazers_count(owner: &str, name: &str) -> Result<u64, String> {
    let repo = VerifiedGithubRepo {
        owner: owner.to_string(),
        name: name.to_string(),
    };
    // Yeniden doğrula (çağıran güvenilir olsa da).
    let parsed = parse_verified_github_repo(&repo.key())
        .ok_or_else(|| "geçersiz GitHub deposu".to_string())?;
    let url = format!(
        "https://api.github.com/repos/{}/{}",
        parsed.owner, parsed.name
    );
    crate::store::net::require_https(&url)?;

    let agent = crate::store::net::secure_agent();
    let mut request = agent
        .get(&url)
        .header("Accept", "application/vnd.github+json")
        .header("User-Agent", "Nova-desktop-store-stars")
        .header("X-GitHub-Api-Version", "2022-11-28");
    if let Ok(token) = std::env::var("GITHUB_TOKEN") {
        let token = token.trim();
        if !token.is_empty() {
            request = request.header("Authorization", &format!("Bearer {token}"));
        }
    }

    let mut response = request
        .call()
        .map_err(|_| "GitHub API isteği başarısız".to_string())?;
    let status = response.status().as_u16();
    if status == 403 {
        let body = response
            .body_mut()
            .with_config()
            .limit(crate::store::net::MAX_TEXT_BYTES)
            .read_to_string()
            .unwrap_or_default();
        if body.contains("rate limit") {
            return Err("GitHub API hız sınırına ulaşıldı".into());
        }
        return Err("GitHub API 403".into());
    }
    if status == 404 {
        return Err("depo bulunamadı".into());
    }
    if !(200..300).contains(&status) {
        return Err(format!("GitHub API {status}"));
    }
    let text = response
        .body_mut()
        .with_config()
        .limit(crate::store::net::MAX_TEXT_BYTES)
        .read_to_string()
        .map_err(|_| "GitHub API yanıtı okunamadı".to_string())?;
    let parsed: RepoApiResponse =
        serde_json::from_str(&text).map_err(|_| "GitHub API yanıtı ayrıştırılamadı".to_string())?;
    Ok(parsed.stargazers_count)
}

/// UI satırı için yıldız metni. Token / ham hata yok.
///
/// Bilinen sayı (süresi geçmiş olsa bile) gösterilir; sorulup alınamadıysa
/// "—", henüz sorulmadıysa "…".
pub fn stars_display_line(cache: &StarsCache, key: &str) -> String {
    match cache.stars(key) {
        Some(n) => format!("Yıldız: {n}"),
        None if cache.was_asked(key) => "Yıldız: —".into(),
        None => "Yıldız: …".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::InstallMethod;

    fn entry_with_release(repo: &str) -> StoreEntry {
        StoreEntry {
            id: "x".into(),
            name: "x".into(),
            description: "d".into(),
            category: "Git".into(),
            source: "https://example.org/".into(),
            license: "MIT".into(),
            executable: "x".into(),
            install_method: InstallMethod::Manual,
            supported_platforms: vec!["linux-x64".into()],
            checksum: None,
            checksum_type: None,
            version: None,
            download_url: None,
            artifacts: vec![],
            install_command: None,
            install_notes: Some("n".into()),
            release: Some(crate::store::manifest::ReleaseSource {
                repo: repo.into(),
                tag_prefix: None,
                asset_pattern: "a".into(),
                checksum_asset_pattern: None,
            }),
            repository_url: None,
            signature: None,
            stars: None,
            installs: None,
        }
    }

    #[test]
    fn parses_owner_repo_and_https() {
        assert_eq!(
            parse_verified_github_repo("jesseduffield/lazygit")
                .unwrap()
                .key(),
            "jesseduffield/lazygit"
        );
        assert_eq!(
            parse_verified_github_repo("https://github.com/BurntSushi/ripgrep")
                .unwrap()
                .key(),
            "BurntSushi/ripgrep"
        );
        assert_eq!(
            parse_verified_github_repo("https://github.com/BurntSushi/ripgrep.git")
                .unwrap()
                .key(),
            "BurntSushi/ripgrep"
        );
        assert_eq!(
            parse_verified_github_repo("https://github.com/a/b/issues/1")
                .unwrap()
                .key(),
            "a/b"
        );
    }

    #[test]
    fn rejects_non_github_and_http() {
        assert!(parse_verified_github_repo("https://gitlab.com/a/b").is_none());
        assert!(parse_verified_github_repo("http://github.com/a/b").is_none());
        assert!(parse_verified_github_repo("https://example.org/a/b").is_none());
        assert!(parse_verified_github_repo("").is_none());
        assert!(parse_verified_github_repo("onlyone").is_none());
    }

    #[test]
    fn store_prefers_release_repo_over_repository_url() {
        let mut e = entry_with_release("owner/from-release");
        e.repository_url = Some("https://github.com/owner/from-url".into());
        assert_eq!(
            verified_repo_for_store_entry(&e).unwrap().key(),
            "owner/from-release"
        );
    }

    #[test]
    fn store_falls_back_to_repository_url() {
        let mut e = entry_with_release("bad");
        e.release = None;
        e.repository_url = Some("https://github.com/foo/bar".into());
        assert_eq!(verified_repo_for_store_entry(&e).unwrap().key(), "foo/bar");
        // source GitHub olsa bile tek başına yetmez
        e.repository_url = None;
        e.source = "https://github.com/foo/bar".into();
        assert!(verified_repo_for_store_entry(&e).is_none());
    }

    fn outcome(key: &str, result: Result<u64, String>) -> StarsFetchOutcome {
        StarsFetchOutcome {
            key: key.into(),
            result,
        }
    }

    /// Bu teste özel, henüz var olmayan önbellek dosyası.
    fn test_path(tag: &str) -> PathBuf {
        let path = crate::store::test_store_dir().join(format!("stars-cache-{tag}.toml"));
        let _ = std::fs::remove_file(&path);
        path
    }

    const NOW: u64 = 1_800_000_000;

    #[test]
    fn display_never_embeds_tokenish_errors() {
        let mut cache = StarsCache::in_memory();
        assert_eq!(stars_display_line(&cache, "a/b"), "Yıldız: …");
        cache.record(outcome("a/b", Ok(42)), NOW);
        assert_eq!(stars_display_line(&cache, "a/b"), "Yıldız: 42");
        cache.record(
            outcome("c/d", Err("GitHub API 403 token=gizli".into())),
            NOW,
        );
        assert_eq!(stars_display_line(&cache, "c/d"), "Yıldız: —");
    }

    #[test]
    fn a_fetched_count_is_saved_and_read_back() {
        let path = test_path("kayit");
        let mut cache = StarsCache::load(path.clone());
        cache.record(outcome("BurntSushi/ripgrep", Ok(70_892)), NOW);
        let text = std::fs::read_to_string(&path).expect("önbellek yazılmalı");
        assert!(text.contains("BurntSushi/ripgrep"), "{text}");

        // Sonraki açılış: sayı ve alındığı zaman geri gelir, ağa gerek yok.
        let next = StarsCache::load(path.clone());
        assert_eq!(next.stars("BurntSushi/ripgrep"), Some(70_892));
        assert!(!next.needs_fetch("BurntSushi/ripgrep", NOW + 60));
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn a_count_is_fresh_for_a_week() {
        let mut cache = StarsCache::in_memory();
        cache.insert("a/b", 10, NOW);
        assert!(!cache.needs_fetch("a/b", NOW + STARS_TTL_SECS - 1));
        assert!(cache.needs_fetch("a/b", NOW + STARS_TTL_SECS));
        assert!(
            cache.needs_fetch("yeni/depo", NOW),
            "bilinmeyen depo sorulur"
        );
    }

    #[test]
    fn a_failed_refresh_keeps_the_old_count_and_is_not_retried() {
        let path = test_path("hata");
        let mut cache = StarsCache::load(path.clone());
        cache.insert("a/b", 10, NOW - STARS_TTL_SECS);
        assert!(cache.needs_fetch("a/b", NOW));
        cache.record(
            outcome("a/b", Err("GitHub API hız sınırına ulaşıldı".into())),
            NOW,
        );
        assert_eq!(stars_display_line(&cache, "a/b"), "Yıldız: 10");
        assert!(
            !cache.needs_fetch("a/b", NOW),
            "bu oturumda yeniden sorulmaz"
        );
        // Hata diske yazılmaz.
        assert!(!path.exists(), "yalnız başarılı sayı dosyaya yazılır");
        // Bilinmeyen depo da bu oturumda bir kez sorulur.
        cache.record(outcome("c/d", Err("depo bulunamadı".into())), NOW);
        assert!(!cache.needs_fetch("c/d", NOW));
    }

    #[test]
    fn a_missing_or_broken_file_starts_empty() {
        let missing = StarsCache::load(test_path("yok"));
        assert_eq!(missing.stars("a/b"), None);

        let path = test_path("bozuk");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, "bu [ toml değil").unwrap();
        let mut broken = StarsCache::load(path.clone());
        assert_eq!(broken.stars("a/b"), None);
        assert!(path.exists(), "bozuk dosya silinmez");
        // İlk başarılı sorgu dosyayı düzeltir.
        broken.record(outcome("a/b", Ok(5)), NOW);
        assert_eq!(StarsCache::load(path.clone()).stars("a/b"), Some(5));
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn cache_file_sits_next_to_the_other_store_caches() {
        let path = cache_path().expect("mağaza dizini");
        assert_eq!(path.file_name().unwrap(), "stars-cache.toml");
        assert_eq!(
            Some(path.as_path().parent().unwrap()),
            crate::store::store_install_dir().as_deref()
        );
    }
}
