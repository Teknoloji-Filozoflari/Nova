//! Dil dosyalarının okunması (`assets/i18n/*.toml`).
//!
//! Dosyalar derleme sırasında ikiliye gömülür (bkz. `build.rs`) ve ilk
//! kullanımda bir kez ayrıştırılır. Çalışma anında diskten dosya okunmaz.

use super::Msg;
use serde::Deserialize;
use std::collections::HashMap;
use std::sync::OnceLock;

include!(concat!(env!("OUT_DIR"), "/i18n_files.rs"));

/// Temel dil: her eksik metin bu dile düşer. Dosyası her zaman bulunmalıdır.
pub(super) const BASE_ID: &str = "tr";

/// Bir dil dosyasının ham hali.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct LocaleFile {
    pub(super) meta: Meta,
    #[serde(default)]
    pub(super) ui: HashMap<String, String>,
    #[serde(default)]
    pub(super) catalog_short: HashMap<String, String>,
    #[serde(default)]
    pub(super) catalog_full: HashMap<String, String>,
    #[serde(default)]
    pub(super) store_categories: HashMap<String, String>,
    #[serde(default)]
    pub(super) bank_categories: HashMap<String, String>,
}

/// `[meta]` bölümü.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Meta {
    /// Kalıcı kod (`state.toml` `prefs.language`).
    pub(super) id: String,
    /// Yerel ad (seçicide gösterilir).
    pub(super) name: String,
    /// `parse` için ek adlar (küçük harf karşılaştırılır).
    #[serde(default)]
    pub(super) aliases: Vec<String>,
    /// Seçicideki sıra; küçük önce. Verilmezse sona eklenir.
    #[serde(default = "default_order")]
    pub(super) order: i64,
}

fn default_order() -> i64 {
    i64::MAX
}

/// Ayrıştırılmış, kullanıma hazır dil.
pub(super) struct Locale {
    pub(super) id: String,
    pub(super) name: String,
    aliases: Vec<String>,
    /// [`Msg::ALL`] sırasıyla metinler; dosyada olmayan anahtar `None`.
    ui: Vec<Option<String>>,
    pub(super) catalog_short: HashMap<String, String>,
    pub(super) catalog_full: HashMap<String, String>,
    pub(super) store_categories: HashMap<String, String>,
    pub(super) bank_categories: HashMap<String, String>,
}

impl Locale {
    fn from_file(file: LocaleFile) -> Self {
        let LocaleFile {
            meta,
            mut ui,
            catalog_short,
            catalog_full,
            store_categories,
            bank_categories,
        } = file;
        let ui = Msg::ALL.iter().map(|m| ui.remove(m.key())).collect();
        Self {
            id: meta.id.trim().to_lowercase(),
            name: meta.name,
            aliases: meta
                .aliases
                .iter()
                .map(|a| a.trim().to_lowercase())
                .collect(),
            ui,
            catalog_short,
            catalog_full,
            store_categories,
            bank_categories,
        }
    }

    /// Bu dilde anahtarın metni (yoksa `None`).
    pub(super) fn ui(&self, key: Msg) -> Option<&str> {
        self.ui.get(key as usize)?.as_deref()
    }

    /// Kod veya takma ad eşleşiyor mu? (`name` küçük harfe çevrilmiş olmalı.)
    pub(super) fn matches(&self, name: &str) -> bool {
        self.id == name || self.aliases.iter().any(|a| a == name)
    }
}

/// Yüklü tüm diller; ilk eleman her zaman temel dil ([`BASE_ID`]).
pub(super) struct Registry {
    pub(super) locales: Vec<Locale>,
}

/// Bir dosyayı ayrıştırır (testler de kullanır).
pub(super) fn parse_file(src: &str) -> Result<LocaleFile, toml::de::Error> {
    toml::from_str(src)
}

fn build() -> Registry {
    let mut parsed: Vec<(i64, Locale)> = Vec::new();
    for (stem, src) in EMBEDDED_LOCALES {
        let file = match parse_file(src) {
            Ok(file) => file,
            // Bozuk bir dil dosyası uygulamayı durdurmasın; testler yakalar.
            Err(_) if *stem != BASE_ID => continue,
            Err(e) => panic!("assets/i18n/{stem}.toml ayrıştırılamadı: {e}"),
        };
        let order = file.meta.order;
        let locale = Locale::from_file(file);
        if locale.id.is_empty() || parsed.iter().any(|(_, l)| l.id == locale.id) {
            continue;
        }
        parsed.push((order, locale));
    }
    // Temel dil başta, sonra `order`, eşitlikte kod.
    parsed.sort_by(|(oa, a), (ob, b)| {
        (a.id != BASE_ID, *oa, &a.id).cmp(&(b.id != BASE_ID, *ob, &b.id))
    });
    assert!(
        parsed.first().is_some_and(|(_, l)| l.id == BASE_ID),
        "assets/i18n/{BASE_ID}.toml (temel dil) bulunamadı"
    );
    Registry {
        locales: parsed.into_iter().map(|(_, l)| l).collect(),
    }
}

/// Dil kaydı (ilk çağrıda kurulur).
pub(super) fn registry() -> &'static Registry {
    static REGISTRY: OnceLock<Registry> = OnceLock::new();
    REGISTRY.get_or_init(build)
}
