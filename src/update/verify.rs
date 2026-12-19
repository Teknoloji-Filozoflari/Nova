//! Nova self-update indirmesinin doğrulanması.
//!
//! Releases ikili güncellemesi arşivi kurmadan önce şu sırayla denetler:
//!
//! 1. Yayındaki `SHA256SUMS.txt` indirilir (yoksa güncelleme reddedilir).
//! 2. Seçilen arşivin özeti `SHA256SUMS.txt` içinde bulunur.
//! 3. Arşiv indirilir ve SHA-256 karşılaştırılır; uyuşmazsa dosya silinir.
//!
//! Bu bozuk, yarım ya da yanlış indirmeyi yakalar. Özet dosyası arşivle aynı
//! yayından geldiği için yayını değiştirebilen birine karşı koruma sağlamaz.

use crate::store::install::{sha256_file, Downloader};
use crate::update::GitHubRelease;
use std::fs;
use std::path::{Path, PathBuf};

/// Yayındaki özet dosyasının adı.
pub const SHA256SUMS_ASSET: &str = "SHA256SUMS.txt";
/// Özet dosyası için üst sınır (gerçek dosya birkaç KB).
const MAX_SUMS_BYTES: u64 = 1024 * 1024;

/// `sha256sum` biçimindeki metinde `asset_name` için özeti bulur.
///
/// Satır biçimi `<64 hex>  <ad>` (ikili kipte `<64 hex> *<ad>`). Ad tam
/// eşleşmelidir; aynı ad iki kez geçiyorsa hangisinin doğru olduğu
/// bilinemeyeceği için reddedilir. Dönen özet küçük harflidir.
pub fn expected_sha256(sums_text: &str, asset_name: &str) -> Result<String, String> {
    let mut found: Option<String> = None;
    for line in sums_text.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let Some((hash, rest)) = line.split_once(char::is_whitespace) else {
            continue;
        };
        let name = rest.trim_start();
        let name = name.strip_prefix('*').unwrap_or(name);
        if name != asset_name {
            continue;
        }
        if hash.len() != 64 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(format!(
                "{SHA256SUMS_ASSET} içinde '{asset_name}' özeti geçersiz"
            ));
        }
        if found.is_some() {
            return Err(format!(
                "{SHA256SUMS_ASSET} içinde '{asset_name}' birden fazla kez geçiyor"
            ));
        }
        found = Some(hash.to_ascii_lowercase());
    }
    found.ok_or_else(|| format!("{SHA256SUMS_ASSET} içinde '{asset_name}' yok"))
}

/// Yayın varlık adı düz bir dosya adı mı? (yol ayırıcı ve `..` yok)
fn safe_asset_file_name(name: &str) -> Result<&str, String> {
    let ok = !name.is_empty()
        && name != "."
        && name != ".."
        && !name.contains('/')
        && !name.contains('\\')
        && !name.contains('\0');
    if ok {
        Ok(name)
    } else {
        Err(format!("yayın varlık adı geçersiz: '{name}'"))
    }
}

fn require_https<'a>(url: Option<&'a str>, what: &str) -> Result<&'a str, String> {
    let url = url.ok_or_else(|| format!("yayında {what} yok"))?;
    if !url.starts_with("https://") {
        return Err(format!(
            "{what} yalnızca https:// adresinden indirilebilir: '{url}'"
        ));
    }
    Ok(url)
}

fn read_small(path: &Path, what: &str) -> Result<Vec<u8>, String> {
    let len = fs::metadata(path)
        .map_err(|e| format!("{what} okunamadı: {e}"))?
        .len();
    if len > MAX_SUMS_BYTES {
        return Err(format!("{what} beklenenden büyük ({len} bayt)"));
    }
    fs::read(path).map_err(|e| format!("{what} okunamadı: {e}"))
}

/// Yayın arşivini `work_dir` altına indirir ve kurulumdan önce doğrular.
///
/// Doğrulama başarısızsa indirilen arşiv silinir ve hata döner; kurulum
/// yapılmamalıdır. Başarıda diskteki arşivin yolu döner.
pub fn download_verified_asset(
    release: &GitHubRelease,
    work_dir: &Path,
    downloader: &dyn Downloader,
) -> Result<PathBuf, String> {
    let asset_name = safe_asset_file_name(
        release
            .asset_name
            .as_deref()
            .ok_or("yayında bu platform için Nova arşivi yok")?,
    )?;
    let asset_url = require_https(release.download_url.as_deref(), "Nova arşivi")?;
    let sums_url = require_https(release.checksums_url.as_deref(), SHA256SUMS_ASSET)?;

    fs::create_dir_all(work_dir).map_err(|e| format!("indirme dizini oluşturulamadı: {e}"))?;

    let sums_path = work_dir.join(SHA256SUMS_ASSET);
    downloader
        .download(sums_url, &sums_path)
        .map_err(|e| format!("{SHA256SUMS_ASSET} indirilemedi: {e}"))?;
    let sums = read_small(&sums_path, SHA256SUMS_ASSET)?;

    let sums_text =
        std::str::from_utf8(&sums).map_err(|_| format!("{SHA256SUMS_ASSET} UTF-8 değil"))?;
    let expected = expected_sha256(sums_text, asset_name)?;

    let archive = work_dir.join(asset_name);
    downloader
        .download(asset_url, &archive)
        .map_err(|e| format!("Nova indirme başarısız: {e}"))?;
    let actual = sha256_file(&archive).map_err(|e| {
        let _ = fs::remove_file(&archive);
        e.to_string()
    })?;
    if actual != expected {
        let _ = fs::remove_file(&archive);
        return Err(format!(
            "'{asset_name}' SHA-256 uyuşmuyor (beklenen {expected}, inen {actual}); \
             dosya silindi, güncelleme kurulmadı"
        ));
    }

    Ok(archive)
}

#[cfg(test)]
pub(crate) mod test_fixtures {
    use super::*;

    pub(crate) const ARCHIVE: &str = "nova-v9.9.9-x86_64-unknown-linux-gnu.tar.gz";
    pub(crate) const BASE: &str = "https://example.invalid/releases/download/v9.9.9";

    pub(crate) fn fixture_dir() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/nova-release")
    }

    pub(crate) fn fixture_bytes(name: &str) -> Vec<u8> {
        fs::read(fixture_dir().join(name)).unwrap_or_else(|e| panic!("fixture {name}: {e}"))
    }

    /// Fixture yayın kaydı (tüm varlıklar https).
    pub(crate) fn fixture_release() -> GitHubRelease {
        GitHubRelease {
            tag_name: "v9.9.9".into(),
            version: crate::update::Version::parse("9.9.9").unwrap(),
            body: String::new(),
            html_url: "https://example.invalid/releases/tag/v9.9.9".into(),
            draft: false,
            prerelease: false,
            asset_name: Some(ARCHIVE.into()),
            download_url: Some(format!("{BASE}/{ARCHIVE}")),
            checksums_url: Some(format!("{BASE}/{SHA256SUMS_ASSET}")),
        }
    }

    /// Ağ yerine bellekten dosya veren indirici; istenen adresleri kaydeder.
    pub(crate) struct MemDownloader {
        pub(crate) files: Vec<(String, Vec<u8>)>,
        pub(crate) calls: std::cell::RefCell<Vec<String>>,
    }

    impl MemDownloader {
        /// Fixture dizinindeki arşivi ve özet dosyasını sunar.
        pub(crate) fn with_fixture() -> Self {
            let files = [ARCHIVE, SHA256SUMS_ASSET]
                .into_iter()
                .map(|n| (format!("{BASE}/{n}"), fixture_bytes(n)))
                .collect();
            Self {
                files,
                calls: Default::default(),
            }
        }

        pub(crate) fn replace(&mut self, name: &str, bytes: Vec<u8>) {
            let url = format!("{BASE}/{name}");
            self.files.retain(|(u, _)| u != &url);
            self.files.push((url, bytes));
        }

        pub(crate) fn requested(&self, name: &str) -> bool {
            let url = format!("{BASE}/{name}");
            self.calls.borrow().iter().any(|u| u == &url)
        }
    }

    impl Downloader for MemDownloader {
        fn download(
            &self,
            url: &str,
            destination: &Path,
        ) -> Result<PathBuf, crate::store::install::InstallError> {
            self.calls.borrow_mut().push(url.to_string());
            let bytes = self
                .files
                .iter()
                .find(|(u, _)| u == url)
                .map(|(_, b)| b.clone())
                .ok_or_else(|| {
                    crate::store::install::InstallError::Network(format!("404: {url}"))
                })?;
            fs::write(destination, bytes)
                .map_err(|e| crate::store::install::InstallError::Internal(e.to_string()))?;
            Ok(destination.to_path_buf())
        }
    }

    /// Bu teste özgü, henüz var olmayan geçici dizin.
    pub(crate) fn temp_dir(prefix: &str) -> PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir().join(format!("{prefix}-{}-{nanos}", std::process::id()))
    }
}

#[cfg(test)]
mod tests {
    use super::test_fixtures::*;
    use super::*;

    #[test]
    fn expected_sha256_finds_exact_name_only() {
        let a = "a".repeat(64);
        let b = "B".repeat(64);
        let text = format!("{a}  nova.tar.gz.old\n{b} *nova.tar.gz\n");
        assert_eq!(
            expected_sha256(&text, "nova.tar.gz").unwrap(),
            "b".repeat(64)
        );
        assert!(expected_sha256(&text, "nova").is_err());
    }

    #[test]
    fn expected_sha256_rejects_duplicates_and_bad_hashes() {
        let a = "a".repeat(64);
        let dup = format!("{a}  x.tar.gz\n{a}  x.tar.gz\n");
        assert!(expected_sha256(&dup, "x.tar.gz").is_err());
        assert!(expected_sha256("abc123  x.tar.gz\n", "x.tar.gz").is_err());
        let not_hex = format!("{}  x.tar.gz\n", "z".repeat(64));
        assert!(expected_sha256(&not_hex, "x.tar.gz").is_err());
    }

    #[test]
    fn release_downloads_and_verifies() {
        let dir = temp_dir("nova-verify-ok");
        let dl = MemDownloader::with_fixture();
        let path = download_verified_asset(&fixture_release(), &dir, &dl).expect("verified");
        assert_eq!(fs::read(&path).unwrap(), fixture_bytes(ARCHIVE));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn archive_missing_from_checksums_is_rejected_before_download() {
        let dir = temp_dir("nova-verify-notlisted");
        let mut dl = MemDownloader::with_fixture();
        dl.replace(
            SHA256SUMS_ASSET,
            format!("{}  baska-dosya.tar.gz\n", "a".repeat(64)).into_bytes(),
        );
        let err = download_verified_asset(&fixture_release(), &dir, &dl).unwrap_err();
        assert!(err.contains(ARCHIVE), "{err}");
        assert!(!dl.requested(ARCHIVE), "arşiv indirilmemeli");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn archive_hash_mismatch_deletes_file() {
        let dir = temp_dir("nova-verify-mismatch");
        let mut dl = MemDownloader::with_fixture();
        dl.replace(ARCHIVE, b"not the listed archive".to_vec());
        let err = download_verified_asset(&fixture_release(), &dir, &dl).unwrap_err();
        assert!(err.contains("SHA-256 uyuşmuyor"), "{err}");
        assert!(!dir.join(ARCHIVE).exists(), "uyuşmayan arşiv silinmeli");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn missing_checksums_refuse_update() {
        let dir = temp_dir("nova-verify-nosums");
        let mut release = fixture_release();
        release.checksums_url = None;
        let dl = MemDownloader::with_fixture();
        let err = download_verified_asset(&release, &dir, &dl).unwrap_err();
        assert!(err.contains(SHA256SUMS_ASSET), "{err}");
        assert!(dl.calls.borrow().is_empty());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn rejects_http_urls_and_path_like_asset_names() {
        let dir = temp_dir("nova-verify-urls");
        let dl = MemDownloader::with_fixture();

        let mut release = fixture_release();
        release.checksums_url = Some(format!("http://example.invalid/{SHA256SUMS_ASSET}"));
        assert!(download_verified_asset(&release, &dir, &dl).is_err());

        let mut release = fixture_release();
        release.asset_name = Some("../nova".into());
        assert!(download_verified_asset(&release, &dir, &dl).is_err());
        assert!(dl.calls.borrow().is_empty());
        let _ = fs::remove_dir_all(&dir);
    }
}
