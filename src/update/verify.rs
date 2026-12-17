//! Nova self-update indirmesinin doğrulanması.
//!
//! Releases ikili güncellemesi arşivi kurmadan önce şu sırayla denetler:
//!
//! 1. Yayındaki `SHA256SUMS.txt` indirilir (yoksa güncelleme reddedilir).
//! 2. [`NOVA_RELEASE_PUBLIC_KEY`] sabitlenmişse `SHA256SUMS.txt.minisig`
//!    **zorunludur** ve bu anahtarla doğrulanır; imza yoksa ya da tutmazsa
//!    güncelleme reddedilir (imzasız yola düşülmez).
//! 3. Seçilen arşivin özeti `SHA256SUMS.txt` içinde bulunur.
//! 4. Arşiv indirilir ve SHA-256 karşılaştırılır; uyuşmazsa dosya silinir.
//!
//! Anahtar sabitlenmemişken (bugünkü durum) yalnızca 1, 3 ve 4 uygulanır:
//! bu bozuk ya da yarım indirmeyi yakalar, ama sunucuyu ele geçiren birine
//! karşı koruma sağlamaz. Koruma, anahtar bu sabite yazıldığında başlar.

use crate::store::install::{sha256_file, Downloader};
use crate::update::GitHubRelease;
use minisign_verify::{PublicKey, Signature};
use std::fs;
use std::path::{Path, PathBuf};

/// Nova sürüm imzalama genel anahtarı (minisign, base64 `RW…`).
///
/// `None`: henüz sabitlenmiş anahtar yok; self-update yalnızca SHA-256 ile
/// doğrular. Anahtar üretildiğinde buraya `Some("RW…")` yazılır ve aynı satır
/// `assets/keys/nova-release.pub` dosyasına konur (test ikisini eşler; Release
/// iş akışı o dosya varken imzasız yayımlamaz).
pub const NOVA_RELEASE_PUBLIC_KEY: Option<&str> = None;

/// Yayındaki özet dosyasının adı.
pub const SHA256SUMS_ASSET: &str = "SHA256SUMS.txt";
/// Özet dosyasının minisign imzasının adı.
pub const SHA256SUMS_SIG_ASSET: &str = "SHA256SUMS.txt.minisig";

/// Özet ve imza dosyaları için üst sınır (gerçek dosya birkaç KB).
const MAX_SUMS_BYTES: u64 = 1024 * 1024;

/// İndirmenin hangi düzeyde doğrulandığı.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReleaseVerification {
    /// `SHA256SUMS.txt` sabitlenmiş anahtarla imzalı ve arşiv özeti tuttu.
    Signed,
    /// Anahtar sabitlenmemiş; yalnızca arşiv özeti tuttu.
    ChecksumOnly,
}

impl ReleaseVerification {
    /// Kullanıcıya gösterilecek kısa açıklama.
    pub fn describe(self) -> &'static str {
        match self {
            ReleaseVerification::Signed => "SHA-256 ve minisign imzası doğrulandı",
            ReleaseVerification::ChecksumOnly => {
                "SHA-256 doğrulandı (sürüm imza anahtarı henüz sabitlenmedi)"
            }
        }
    }
}

/// Doğrulanmış indirme.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifiedAsset {
    /// Diskteki arşiv.
    pub path: PathBuf,
    /// Doğrulama düzeyi.
    pub verification: ReleaseVerification,
}

/// Sabitlenmiş sürüm anahtarını yükler (`None`: sabitlenmemiş).
pub fn release_public_key() -> Result<Option<PublicKey>, String> {
    NOVA_RELEASE_PUBLIC_KEY
        .map(|b64| {
            PublicKey::from_base64(b64)
                .map_err(|e| format!("gömülü Nova sürüm genel anahtarı geçersiz: {e}"))
        })
        .transpose()
}

/// `SHA256SUMS.txt` baytlarını minisign imzasıyla doğrular.
///
/// Yalnızca ön-özetli (`ED`, minisign 0.8+ varsayılanı) imza kabul edilir.
pub fn verify_checksums_signature(
    sums: &[u8],
    signature_text: &str,
    key: &PublicKey,
) -> Result<(), String> {
    let signature = Signature::decode(signature_text)
        .map_err(|e| format!("{SHA256SUMS_SIG_ASSET} çözülemedi: {e}"))?;
    key.verify(sums, &signature, false)
        .map_err(|e| format!("{SHA256SUMS_ASSET} imzası doğrulanamadı: {e}"))
}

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
/// `key` `Some` ise `SHA256SUMS.txt.minisig` zorunludur. Doğrulama
/// başarısızsa indirilen arşiv silinir ve hata döner; kurulum yapılmamalıdır.
pub fn download_verified_asset(
    release: &GitHubRelease,
    work_dir: &Path,
    downloader: &dyn Downloader,
    key: Option<&PublicKey>,
) -> Result<VerifiedAsset, String> {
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

    let verification = match key {
        Some(key) => {
            let sig_url = require_https(release.checksums_sig_url.as_deref(), SHA256SUMS_SIG_ASSET)
                .map_err(|e| format!("{e}; imzasız yayın kurulmaz"))?;
            let sig_path = work_dir.join(SHA256SUMS_SIG_ASSET);
            downloader
                .download(sig_url, &sig_path)
                .map_err(|e| format!("{SHA256SUMS_SIG_ASSET} indirilemedi: {e}"))?;
            let sig = read_small(&sig_path, SHA256SUMS_SIG_ASSET)?;
            let sig = String::from_utf8(sig)
                .map_err(|_| format!("{SHA256SUMS_SIG_ASSET} UTF-8 değil"))?;
            verify_checksums_signature(&sums, &sig, key)?;
            ReleaseVerification::Signed
        }
        None => ReleaseVerification::ChecksumOnly,
    };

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

    Ok(VerifiedAsset {
        path: archive,
        verification,
    })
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

    /// Fixture imzası üretim anahtarıyla değil, test anahtarıyla atılmıştır.
    pub(crate) fn fixture_public_key() -> PublicKey {
        let b64 = String::from_utf8(fixture_bytes("minisign.pub.b64")).unwrap();
        PublicKey::from_base64(b64.trim()).expect("fixture pubkey")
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
            checksums_sig_url: Some(format!("{BASE}/{SHA256SUMS_SIG_ASSET}")),
        }
    }

    /// Ağ yerine bellekten dosya veren indirici; istenen adresleri kaydeder.
    pub(crate) struct MemDownloader {
        pub(crate) files: Vec<(String, Vec<u8>)>,
        pub(crate) calls: std::cell::RefCell<Vec<String>>,
    }

    impl MemDownloader {
        /// Fixture dizinindeki üç varlığı sunar.
        pub(crate) fn with_fixture() -> Self {
            let files = [ARCHIVE, SHA256SUMS_ASSET, SHA256SUMS_SIG_ASSET]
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

        pub(crate) fn remove(&mut self, name: &str) {
            let url = format!("{BASE}/{name}");
            self.files.retain(|(u, _)| u != &url);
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

    fn other_key() -> PublicKey {
        // Nova-Commands test anahtarı: geçerli ama bu fixture'ı imzalamamış.
        let b64 = fs::read_to_string(
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("tests/fixtures/nova-commands/minisign.pub.b64"),
        )
        .unwrap();
        PublicKey::from_base64(b64.trim()).unwrap()
    }

    #[test]
    fn pinned_key_matches_assets_file_when_present() {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets/keys/nova-release.pub");
        let file_key = fs::read_to_string(&path).ok().map(|text| {
            text.lines()
                .find(|l| l.starts_with("RW"))
                .expect("RW line in nova-release.pub")
                .trim()
                .to_string()
        });
        assert_eq!(
            NOVA_RELEASE_PUBLIC_KEY.map(str::to_string),
            file_key,
            "NOVA_RELEASE_PUBLIC_KEY ile assets/keys/nova-release.pub birlikte değişmeli"
        );
        release_public_key().expect("pinned key parses");
    }

    #[test]
    fn fixture_signature_verifies_with_fixture_key() {
        let sums = fixture_bytes(SHA256SUMS_ASSET);
        let sig = String::from_utf8(fixture_bytes(SHA256SUMS_SIG_ASSET)).unwrap();
        verify_checksums_signature(&sums, &sig, &fixture_public_key()).expect("verify");
    }

    #[test]
    fn signature_from_another_key_is_rejected() {
        let sums = fixture_bytes(SHA256SUMS_ASSET);
        let sig = String::from_utf8(fixture_bytes(SHA256SUMS_SIG_ASSET)).unwrap();
        assert!(verify_checksums_signature(&sums, &sig, &other_key()).is_err());
    }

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
    fn signed_release_downloads_and_verifies() {
        let dir = temp_dir("nova-verify-ok");
        let dl = MemDownloader::with_fixture();
        let got =
            download_verified_asset(&fixture_release(), &dir, &dl, Some(&fixture_public_key()))
                .expect("verified");
        assert_eq!(got.verification, ReleaseVerification::Signed);
        assert_eq!(fs::read(&got.path).unwrap(), fixture_bytes(ARCHIVE));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn pinned_key_requires_signature_asset() {
        let dir = temp_dir("nova-verify-nosig");
        let mut release = fixture_release();
        release.checksums_sig_url = None;
        let dl = MemDownloader::with_fixture();
        let err =
            download_verified_asset(&release, &dir, &dl, Some(&fixture_public_key())).unwrap_err();
        assert!(err.contains(SHA256SUMS_SIG_ASSET), "{err}");
        assert!(!dl.requested(ARCHIVE), "arşiv indirilmemeli");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn tampered_checksums_are_rejected_before_archive_download() {
        let dir = temp_dir("nova-verify-tampered");
        let mut dl = MemDownloader::with_fixture();
        let mut sums = fixture_bytes(SHA256SUMS_ASSET);
        sums[0] = if sums[0] == b'0' { b'1' } else { b'0' };
        dl.replace(SHA256SUMS_ASSET, sums);
        let err =
            download_verified_asset(&fixture_release(), &dir, &dl, Some(&fixture_public_key()))
                .unwrap_err();
        assert!(err.contains("imzası doğrulanamadı"), "{err}");
        assert!(!dl.requested(ARCHIVE));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn wrong_key_is_rejected() {
        let dir = temp_dir("nova-verify-wrongkey");
        let dl = MemDownloader::with_fixture();
        assert!(
            download_verified_asset(&fixture_release(), &dir, &dl, Some(&other_key())).is_err()
        );
        assert!(!dl.requested(ARCHIVE));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn archive_hash_mismatch_deletes_file() {
        let dir = temp_dir("nova-verify-mismatch");
        let mut dl = MemDownloader::with_fixture();
        dl.replace(ARCHIVE, b"not the signed archive".to_vec());
        let err =
            download_verified_asset(&fixture_release(), &dir, &dl, Some(&fixture_public_key()))
                .unwrap_err();
        assert!(err.contains("SHA-256 uyuşmuyor"), "{err}");
        assert!(!dir.join(ARCHIVE).exists(), "uyuşmayan arşiv silinmeli");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn missing_checksums_refuse_update_even_without_key() {
        let dir = temp_dir("nova-verify-nosums");
        let mut release = fixture_release();
        release.checksums_url = None;
        let dl = MemDownloader::with_fixture();
        let err = download_verified_asset(&release, &dir, &dl, None).unwrap_err();
        assert!(err.contains(SHA256SUMS_ASSET), "{err}");
        assert!(dl.calls.borrow().is_empty());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn unpinned_key_checks_hash_and_skips_signature() {
        let dir = temp_dir("nova-verify-unpinned");
        let mut dl = MemDownloader::with_fixture();
        dl.remove(SHA256SUMS_SIG_ASSET);
        let got = download_verified_asset(&fixture_release(), &dir, &dl, None).expect("ok");
        assert_eq!(got.verification, ReleaseVerification::ChecksumOnly);
        assert!(!dl.requested(SHA256SUMS_SIG_ASSET));

        let mut bad = MemDownloader::with_fixture();
        bad.replace(ARCHIVE, b"corrupt".to_vec());
        assert!(download_verified_asset(&fixture_release(), &dir, &bad, None).is_err());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn rejects_http_urls_and_path_like_asset_names() {
        let dir = temp_dir("nova-verify-urls");
        let dl = MemDownloader::with_fixture();

        let mut release = fixture_release();
        release.checksums_url = Some(format!("http://example.invalid/{SHA256SUMS_ASSET}"));
        assert!(download_verified_asset(&release, &dir, &dl, None).is_err());

        let mut release = fixture_release();
        release.asset_name = Some("../nova".into());
        assert!(download_verified_asset(&release, &dir, &dl, None).is_err());
        assert!(dl.calls.borrow().is_empty());
        let _ = fs::remove_dir_all(&dir);
    }
}
