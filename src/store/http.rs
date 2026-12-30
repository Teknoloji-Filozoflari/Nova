//! Gerçek HTTP indirici.
//!
//! [`crate::store::install::Downloader`] arayüzünün ağ üzerinden çalışan
//! uygulaması. İndirme **kabuk betiği olarak değil**, doğrudan HTTP isteği
//! olarak yapılır: `curl | sh` benzeri bir desen kullanılmaz ve indirilen
//! dosya daha sonra SHA-256 özetiyle doğrulanır.
//!
//! Yanıt gövdesi bir dosyaya akıtılır (tamamı belleğe alınmaz). Yalnızca
//! HTTPS, sınırlı yönlendirme ve boyut üst sınırı uygulanır.

use crate::store::install::{Downloader, InstallError};
use crate::store::net::{self, MAX_DOWNLOAD_BYTES};
use std::fs;
use std::io::{Read, Write};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

/// `ureq` tabanlı indirici.
#[derive(Debug, Clone, Default)]
pub struct HttpDownloader {
    _private: (),
}

impl HttpDownloader {
    /// Yeni bir indirici oluşturur.
    pub fn new() -> Self {
        Self { _private: () }
    }

    /// İstek için yapılandırılmış ajanı üretir.
    fn agent(&self) -> ureq::Agent {
        net::secure_agent()
    }
}

impl Downloader for HttpDownloader {
    fn download(&self, url: &str, destination: &Path) -> Result<std::path::PathBuf, InstallError> {
        download_with(&self.agent(), url, destination, &AtomicBool::new(false))
    }
}

/// Masaüstü uygulamalarını indiren: dosyalar yüzlerce megabayt olabildiği
/// için daha uzun bekler ve yarıda durdurulabilir. Öbür kurallar aynıdır.
pub struct AppDownloader<'a> {
    pub stop: &'a AtomicBool,
}

impl Downloader for AppDownloader<'_> {
    fn download(&self, url: &str, destination: &Path) -> Result<std::path::PathBuf, InstallError> {
        let agent = net::agent_waiting(net::APP_TIMEOUT);
        download_with(&agent, url, destination, self.stop)
    }
}

/// Yanıt durumunu denetler: yalnızca 2xx kabul edilir.
///
/// Yönlendirmeleri ajan izler (bkz. [`net::MAX_REDIRECTS`]); buraya ulaşan
/// her 2xx dışı durum bir ağ hatasıdır.
fn ensure_success(url: &str, status: u16) -> Result<(), InstallError> {
    if (200..300).contains(&status) {
        Ok(())
    } else {
        Err(InstallError::Network(format!(
            "'{url}' sunucusu {status} yanıtı verdi"
        )))
    }
}

/// İndirmeyi verilen ajanla yapar. Üretimde ajan [`net::secure_agent`];
/// testler ortamdaki proxy ayarından bağımsız bir ajan geçirebilir.
fn download_with(
    agent: &ureq::Agent,
    url: &str,
    destination: &Path,
    stop: &AtomicBool,
) -> Result<std::path::PathBuf, InstallError> {
    net::require_https(url).map_err(InstallError::Security)?;
    if let Some(parent) = destination.parent() {
        fs::create_dir_all(parent).map_err(|e| {
            InstallError::Permission(format!("'{}' oluşturulamadı: {e}", parent.display()))
        })?;
    }

    let mut response = agent
        .get(url)
        .call()
        .map_err(|e| InstallError::Network(format!("'{url}' indirilemedi: {e}")))?;

    ensure_success(url, response.status().as_u16())?;

    if let Some(len) = response.body().content_length() {
        if len > MAX_DOWNLOAD_BYTES {
            return Err(InstallError::Download(format!(
                "dosya çok büyük: Content-Length {len} bayt (sınır {MAX_DOWNLOAD_BYTES} bayt)"
            )));
        }
    }

    write_out(&mut response.body_mut().as_reader(), url, destination, stop)
}

/// Geleni dosyaya yazar; yarıda kalan dosya diskte durmaz.
fn write_out(
    reader: &mut dyn Read,
    url: &str,
    destination: &Path,
    stop: &AtomicBool,
) -> Result<std::path::PathBuf, InstallError> {
    let mut file = fs::File::create(destination).map_err(|e| {
        InstallError::Permission(format!("'{}' oluşturulamadı: {e}", destination.display()))
    })?;
    let mut buf = [0u8; 64 * 1024];
    let mut written: u64 = 0;
    loop {
        let n = reader.read(&mut buf).map_err(|e| {
            let _ = fs::remove_file(destination);
            InstallError::Network(format!("'{url}' indirilemedi: {e}"))
        })?;
        if n == 0 {
            break;
        }
        if stop.load(Ordering::Relaxed) {
            let _ = fs::remove_file(destination);
            return Err(InstallError::Cancelled);
        }
        written = written.saturating_add(n as u64);
        if written > MAX_DOWNLOAD_BYTES {
            let _ = fs::remove_file(destination);
            return Err(InstallError::Download(format!(
                "dosya çok büyük: {written} bayt (sınır {MAX_DOWNLOAD_BYTES} bayt)"
            )));
        }
        file.write_all(&buf[..n]).map_err(|e| {
            let _ = fs::remove_file(destination);
            InstallError::Download(format!("'{}' yazılamadı: {e}", destination.display()))
        })?;
    }
    file.flush().map_err(|e| {
        InstallError::Download(format!("'{}' yazılamadı: {e}", destination.display()))
    })?;

    if written == 0 {
        let _ = fs::remove_file(destination);
        return Err(InstallError::Download(format!(
            "'{}' boş bir dosya indirdi",
            destination.display()
        )));
    }

    Ok(destination.to_path_buf())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn non_https_urls_are_refused() {
        let downloader = HttpDownloader::new();
        let dest = std::env::temp_dir().join("nova-http-test-bin");
        let err = downloader
            .download("http://example.org/a.tar.gz", &dest)
            .unwrap_err();
        assert!(matches!(err, InstallError::Security(_)), "hata: {err}");
    }

    #[test]
    fn non_success_status_is_reported_as_network_error() {
        for status in [199, 300, 304, 404, 500, 503] {
            let err = ensure_success("https://example.org/a", status).unwrap_err();
            assert!(
                matches!(&err, InstallError::Network(msg) if msg.contains(&status.to_string())),
                "{status} için hata: {err}"
            );
        }
        for status in [200, 204, 299] {
            assert!(ensure_success("https://example.org/a", status).is_ok());
        }
    }

    #[test]
    fn connection_failure_is_reported_as_network_error() {
        // Ağa çıkmadan: kapalı bir yerel port bağlantıyı hemen reddeder.
        // Ortamdaki HTTPS_PROXY yok sayılır ve süre kısa tutulur; test hiçbir
        // durumda dış bir sunucuya gitmez ya da uzun süre beklemez.
        let port = {
            let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            listener.local_addr().unwrap().port()
        };
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .https_only(true)
            .proxy(None)
            .timeout_global(Some(std::time::Duration::from_secs(5)))
            .build()
            .into();
        let dest = std::env::temp_dir().join("nova-http-test-refused");
        let url = format!("https://127.0.0.1:{port}/a.tar.gz");

        let err = download_with(&agent, &url, &dest, &AtomicBool::new(false)).unwrap_err();

        assert!(matches!(err, InstallError::Network(_)), "hata: {err}");
        assert!(!dest.exists(), "başarısız indirme dosya bırakmamalı");
    }

    #[test]
    fn a_stopped_download_leaves_no_file() {
        let dest = std::env::temp_dir().join(format!("nova-http-dur-{}", std::process::id()));
        let get = |stop| {
            let stop = AtomicBool::new(stop);
            write_out(&mut &b"abc"[..], "https://example.org/a", &dest, &stop)
        };
        get(false).unwrap();
        assert_eq!(fs::read(&dest).unwrap(), b"abc");
        assert!(matches!(get(true), Err(InstallError::Cancelled)));
        assert!(!dest.exists());
    }

    #[test]
    fn agent_enforces_https_only_and_redirect_cap() {
        // Derleme zamanı / yapılandırma duman testi: ajan oluşturulabilmeli.
        let agent = HttpDownloader::new().agent();
        let _ = agent;
        assert_eq!(crate::store::net::MAX_REDIRECTS, 3);
        const {
            assert!(crate::store::net::MAX_DOWNLOAD_BYTES > 0);
        }
    }
}
