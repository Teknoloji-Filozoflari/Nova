//! Nova'nın kendi sade metinleri.
//!
//! Mağaza ve komut kataloğu başka depolardan gelir ve çalışırken yenilenir;
//! açıklamaları konuyu bilen için yazılmıştır. Buradaki metinler aynı
//! kayıtları hiç bilmeyen birine tek cümleyle anlatır. Kimlikle eşleşir:
//! katalogda olmayan kimlik kimseye görünmez, metni olmayan kayıt katalogdaki
//! açıklamasıyla kalır.

pub mod commands;
pub mod desktop;
pub mod drills;
pub mod lessons;
pub mod packages;
pub mod settings;
pub mod startup;
pub mod store;
pub mod tools;

pub use crate::commands::bank::LocalizedString as Text;

use std::sync::OnceLock;

const STORE: &str = include_str!("../../assets/content/store.toml");
const COMMANDS: &str = include_str!("../../assets/content/commands.toml");
const DRILLS: &str = include_str!("../../assets/content/drills.toml");
const LESSONS: &str = include_str!("../../assets/content/lessons.toml");
const TOOLS: &str = include_str!("../../assets/content/tools.toml");
const PACKAGES: &str = include_str!("../../assets/content/packages.toml");
const SETTINGS: &str = include_str!("../../assets/content/settings.toml");
const DESKTOP: &str = include_str!("../../assets/content/desktop.toml");
const STARTUP: &str = include_str!("../../assets/content/startup.toml");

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

/// Denetimli alıştırmalar.
pub fn drills() -> &'static drills::Drills {
    static TEXT: OnceLock<drills::Drills> = OnceLock::new();
    TEXT.get_or_init(|| parse(DRILLS))
}

/// Nova'nın kendi araç listesinin metinleri.
pub fn tools() -> &'static tools::ToolText {
    static TEXT: OnceLock<tools::ToolText> = OnceLock::new();
    TEXT.get_or_init(|| parse(TOOLS))
}

/// Mağaza uygulamalarının katalogda olmayan paket adları.
pub fn packages() -> &'static packages::Packages {
    static NAMES: OnceLock<packages::Packages> = OnceLock::new();
    NAMES.get_or_init(|| parse(PACKAGES))
}

/// Açılışta başlayanların açıklamaları.
pub fn startup() -> &'static startup::Startup {
    static TEXT: OnceLock<startup::Startup> = OnceLock::new();
    TEXT.get_or_init(|| parse(STARTUP))
}

/// Sunucu kurulumu, makine ayarları, onarım ve güvenlik kontrolü.
pub fn settings() -> &'static settings::Settings {
    static TEXT: OnceLock<settings::Settings> = OnceLock::new();
    TEXT.get_or_init(|| parse(SETTINGS))
}

/// Masaüstü uygulamaları.
pub fn desktop() -> &'static desktop::Desktop {
    static TEXT: OnceLock<desktop::Desktop> = OnceLock::new();
    TEXT.get_or_init(|| parse(DESKTOP))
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
