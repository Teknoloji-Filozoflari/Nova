//! Mağaza ağ güvenlik politikası.
//!
//! İndirme ve API istekleri ortak kurallara uyar:
//! - yalnızca HTTPS (`https_only`)
//! - sınırlı yönlendirme sayısı
//! - yanıt gövdesi boyut üst sınırı

use std::time::Duration;

/// İndirilecek en büyük dosya boyutu (byte).
///
/// Claude Code native ikilisi ~300 MB+; 256 MB sınırı kurulumu kesiyordu.
pub const MAX_DOWNLOAD_BYTES: u64 = 512 * 1024 * 1024;
/// Metin (checksum / imza / API) yanıtları için üst sınır.
pub const MAX_TEXT_BYTES: u64 = 2 * 1024 * 1024;
/// İzlenecek en fazla HTTPS yönlendirmesi.
pub const MAX_REDIRECTS: u32 = 3;
/// Tek isteğin toplam zaman sınırı (büyük native ikililer için geniş).
pub const REQUEST_TIMEOUT: Duration = Duration::from_secs(600);

/// Masaüstü uygulaması indirmenin zaman sınırı: 400 MB'lık uygulama yavaş
/// bağlantıda da iner.
pub const APP_TIMEOUT: Duration = Duration::from_secs(1800);

/// Mağaza istekleri için sertleştirilmiş `ureq` ajanı.
pub fn secure_agent() -> ureq::Agent {
    agent_waiting(REQUEST_TIMEOUT)
}

/// Aynı kurallarla, tek isteği en çok `limit` kadar bekleyen ajan.
pub fn agent_waiting(limit: Duration) -> ureq::Agent {
    rules(limit).into()
}

/// Ajanların ortak kuralları.
pub fn rules(limit: Duration) -> ureq::config::Config {
    ureq::Agent::config_builder()
        .timeout_global(Some(limit))
        .https_only(true)
        .max_redirects(MAX_REDIRECTS)
        .max_redirects_will_error(true)
        .build()
}

/// Adresin `https://` ile başladığını doğrular.
pub fn require_https(url: &str) -> Result<(), String> {
    if url.starts_with("https://") {
        Ok(())
    } else {
        Err(format!(
            "yalnızca https:// adresleri kullanılabilir: '{url}'"
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn require_https_accepts_only_https() {
        assert!(require_https("https://example.org/a").is_ok());
        assert!(require_https("http://example.org/a").is_err());
        assert!(require_https("ftp://example.org/a").is_err());
    }

    #[test]
    fn an_agent_can_open_an_encrypted_connection() {
        // Şifreleme kütüphanesi seçilmemiş ajan hiçbir siteye bağlanamaz ve
        // `Tls` hatası verir. Burada hatanın nedeni kapanan bağlantıdır.
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = std::thread::spawn(move || drop(listener.accept()));
        let answer = secure_agent()
            .get(format!("https://127.0.0.1:{port}/"))
            .config()
            .proxy(None)
            .build()
            .call();
        assert!(matches!(answer, Err(ureq::Error::Io(_))), "{answer:?}");
        server.join().unwrap();
    }

    #[test]
    fn redirect_and_size_caps_are_finite() {
        const {
            assert!(MAX_REDIRECTS > 0 && MAX_REDIRECTS <= 10);
            assert!(MAX_DOWNLOAD_BYTES > 0);
            assert!(MAX_TEXT_BYTES > 0 && MAX_TEXT_BYTES < MAX_DOWNLOAD_BYTES);
        }
    }
}
