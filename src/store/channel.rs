//! İmzalı yayın kanalı ile imzasız `main` yedeği arasındaki seçim kuralı.
//!
//! Mağaza kataloğu ve komut bankası iki yoldan yenilenebilir: minisign ile
//! imzalanmış GitHub Releases yayını ve imzasız `main` dalı. Kural ikisi
//! için de aynıdır; bu modül onu tek yerde tutar.

use std::fmt;

/// İmzalı yayının neden uygulanamadığı.
///
/// Ayrım önemlidir: yalnızca [`Unreachable`](Self::Unreachable) durumunda
/// imzasız `main` yedeği denenebilir.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SignedRefreshError {
    /// Yayın indirilemedi: uzak deneme kapalı, ağ hatası ya da yayın yok (404).
    Unreachable(String),
    /// Yayın indirildi ama uygulanmadı: imza ya da içerik doğrulanamadı veya
    /// güvenilen kopya diske yazılamadı.
    Rejected(String),
}

impl SignedRefreshError {
    /// Kullanıcıya gösterilecek neden.
    pub fn reason(&self) -> &str {
        match self {
            Self::Unreachable(reason) | Self::Rejected(reason) => reason,
        }
    }
}

impl fmt::Display for SignedRefreshError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.reason())
    }
}

/// İmzalı sonucu tercih eder; imzasız `main`'i yalnızca güvenli olduğunda dener.
///
/// - `signed`: imzalı yenilemenin sonucu ve insan özeti.
/// - `has_trusted_copy`: diskte imzası doğrulanan bir kopya var mı?
/// - `unsigned`: imzasız `main` yenilemesi (veri, insan özeti).
///
/// Dönüş: uygulanacak veri (`None` = mevcut korunur) ve durum satırı.
pub fn signed_first<T>(
    signed: Result<(T, String), SignedRefreshError>,
    has_trusted_copy: impl FnOnce() -> bool,
    unsigned: impl FnOnce() -> (Option<T>, String),
) -> (Option<T>, String) {
    match signed {
        // Doğrulanmış imzalı yayın kesindir; imzasız main onu ezemez.
        Ok((value, note)) => (Some(value), note),
        // İmzası ya da içeriği tutmayan yayın kurcalama işareti olabilir:
        // imzasız yola düşmek o uyarıyı susturur.
        Err(SignedRefreshError::Rejected(reason)) => (
            None,
            format!(
                "İmzalı Releases yayını uygulanamadı: {reason}. Mevcut sürüm korundu; imzasız main denenmedi."
            ),
        ),
        // İmzalı kanal bir kez doğrulandıysa ona bağlı kalınır; yayını
        // kaldırmak imzasız main'e geri düşürmenin yolu olmamalı.
        Err(SignedRefreshError::Unreachable(reason)) if has_trusted_copy() => (
            None,
            format!(
                "İmzalı Releases yayınına ulaşılamadı: {reason}. Son doğrulanmış imzalı sürüm korundu; imzasız main kullanılmadı."
            ),
        ),
        // Hiç imzalı kopya doğrulanmadıysa tek güncelleme yolu main'dir.
        Err(SignedRefreshError::Unreachable(reason)) => {
            let (value, note) = unsigned();
            (
                value,
                format!("İmzalı Releases yayınına ulaşılamadı: {reason}. {note}"),
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unsigned_must_not_run() -> (Option<&'static str>, String) {
        panic!("imzasız main denenmemeliydi")
    }

    #[test]
    fn a_verified_signed_release_is_final() {
        let (value, note) = signed_first(
            Ok(("imzalı", "imzalı yayın uygulandı".to_string())),
            || panic!("imzalı sonuç varken diskteki kopyaya bakılmamalı"),
            unsigned_must_not_run,
        );
        assert_eq!(value, Some("imzalı"));
        assert_eq!(note, "imzalı yayın uygulandı");
    }

    #[test]
    fn a_rejected_release_does_not_fall_back_to_unsigned_main() {
        let (value, note) = signed_first(
            Err(SignedRefreshError::Rejected(
                "catalog.json: banka imzası doğrulanamadı".into(),
            )),
            || false,
            unsigned_must_not_run,
        );
        assert_eq!(value, None);
        assert!(note.contains("banka imzası doğrulanamadı"), "{note}");
        assert!(note.contains("imzasız main denenmedi"), "{note}");
    }

    #[test]
    fn a_verified_copy_on_disk_blocks_unsigned_main() {
        let (value, note) = signed_first(
            Err(SignedRefreshError::Unreachable(
                "sunucu 404 yanıtı verdi".into(),
            )),
            || true,
            unsigned_must_not_run,
        );
        assert_eq!(value, None);
        assert!(note.contains("404"), "{note}");
        assert!(note.contains("imzasız main kullanılmadı"), "{note}");
    }

    #[test]
    fn unsigned_main_is_used_until_a_signed_release_is_first_verified() {
        let (value, note) = signed_first(
            Err(SignedRefreshError::Unreachable(
                "sunucu 404 yanıtı verdi".into(),
            )),
            || false,
            || (Some("main"), "imzasız main uygulandı".to_string()),
        );
        assert_eq!(value, Some("main"));
        assert!(note.contains("404"), "{note}");
        assert!(note.contains("imzasız main uygulandı"), "{note}");
    }

    #[test]
    fn the_reason_is_shown_as_is() {
        let err = SignedRefreshError::Rejected("imza bozuk".into());
        assert_eq!(err.to_string(), "imza bozuk");
        assert_eq!(err.reason(), "imza bozuk");
    }
}
