//! Nova'nın kendi sade metinleri.
//!
//! Mağaza ve komut kataloğu başka depolardan gelir ve çalışırken yenilenir;
//! açıklamaları konuyu bilen için yazılmıştır. Buradaki metinler aynı
//! kayıtları hiç bilmeyen birine tek cümleyle anlatır. Kimlikle eşleşir:
//! katalogda olmayan kimlik kimseye görünmez, metni olmayan kayıt katalogdaki
//! açıklamasıyla kalır.

pub mod commands;
pub mod lessons;
pub mod store;

pub use crate::commands::bank::LocalizedString as Text;

use std::sync::OnceLock;

const STORE: &str = include_str!("../../assets/content/store.toml");
const COMMANDS: &str = include_str!("../../assets/content/commands.toml");
const LESSONS: &str = include_str!("../../assets/content/lessons.toml");

/// Mağaza metinleri.
pub fn store() -> &'static store::StoreText {
    static TEXT: OnceLock<store::StoreText> = OnceLock::new();
    TEXT.get_or_init(|| parse(STORE))
}

/// Komut metinleri.
pub fn commands() -> &'static commands::CommandText {
    static TEXT: OnceLock<commands::CommandText> = OnceLock::new();
    TEXT.get_or_init(|| parse(COMMANDS))
}

/// Sıfırdan dersler.
pub fn lessons() -> &'static lessons::Lessons {
    static TEXT: OnceLock<lessons::Lessons> = OnceLock::new();
    TEXT.get_or_init(|| parse(LESSONS))
}

/// Gömülü dosya testlerle doğrulanır; yine de okunamazsa Nova açılır,
/// yalnızca katalogdaki açıklamalar görünür.
fn parse<T: serde::de::DeserializeOwned + Default>(text: &str) -> T {
    toml::from_str(text).unwrap_or_default()
}

/// Testlerde metin kurallarını sınar.
#[cfg(test)]
fn assert_plain(what: &str, text: &Text) {
    for lang in ["tr", "en"] {
        let words = text.pick(lang);
        assert!(!words.trim().is_empty(), "{what}: {lang} boş");
        assert!(
            words.chars().count() <= 46,
            "{what}: {lang} satıra sığmaz: {words}"
        );
        assert!(!words.ends_with('.'), "{what}: {lang} nokta ile bitiyor");
    }
    assert_ne!(
        text.tr.as_deref(),
        None,
        "{what}: Türkçesi yok, İngilizcesi gösterilir"
    );
    assert_ne!(text.en.as_deref(), None, "{what}: İngilizcesi yok");
}
