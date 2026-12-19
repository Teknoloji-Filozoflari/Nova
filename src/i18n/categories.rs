//! Kategori görünen adları (katalog / mağaza / komut bankası).
//!
//! Veri kimlikleri (`CATEGORIES`, `STORE_CATEGORIES`, banka slug'ları) dil
//! değişmez; yalnızca ekranda gösterilen etiketler yerelleştirilir. Etiketler
//! dil dosyalarının `[catalog_short]`, `[catalog_full]`, `[store_categories]`
//! ve `[bank_categories]` bölümlerindedir; anahtar kategori kimliğidir.

use super::locale::Locale;
use super::Language;
use crate::catalog::{CATEGORIES, SHORT_CATEGORY_NAMES};
use std::collections::HashMap;

impl Language {
    /// Bir bölümden etiket: önce bu dil, sonra Türkçe.
    fn category_label(
        self,
        section: fn(&Locale) -> &HashMap<String, String>,
        id: &str,
    ) -> Option<&'static str> {
        section(self.locale())
            .get(id)
            .or_else(|| section(Language::TR.locale()).get(id))
            .map(String::as_str)
    }

    /// Katalog kısa kategori etiketi (sol sekme). Bilinmeyen → kimlik.
    ///
    /// Tam kimliği ([`CATEGORIES`]) veya Türkçe kısa adı
    /// ([`SHORT_CATEGORY_NAMES`]) kabul eder.
    pub fn catalog_short(self, full_id: &str) -> &str {
        let id = if CATEGORIES.contains(&full_id) {
            Some(full_id)
        } else {
            SHORT_CATEGORY_NAMES
                .iter()
                .position(|s| *s == full_id)
                .and_then(|i| CATEGORIES.get(i).copied())
        };
        id.and_then(|id| self.category_label(|l| &l.catalog_short, id))
            .unwrap_or(full_id)
    }

    /// Katalog tam kategori etiketi (liste başlığı / detay). Bilinmeyen → kimlik.
    pub fn catalog_category(self, full_id: &str) -> &str {
        self.category_label(|l| &l.catalog_full, full_id)
            .unwrap_or(full_id)
    }

    /// Mağaza kategori etiketi. Bilinmeyen → kimlik.
    pub fn store_category(self, id: &str) -> &str {
        self.category_label(|l| &l.store_categories, id)
            .unwrap_or(id)
    }

    /// Komut bankası kategori slug etiketi. Bilinmeyen → slug.
    pub fn bank_category(self, slug: &str) -> &str {
        self.category_label(|l| &l.bank_categories, slug)
            .unwrap_or(slug)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::STORE_CATEGORIES;

    #[test]
    fn catalog_short_covers_every_category_and_language() {
        for lang in Language::all() {
            for cat in CATEGORIES {
                let short = lang.catalog_short(cat);
                let full = lang.catalog_category(cat);
                assert!(!short.is_empty(), "{lang:?} {cat}");
                assert!(!full.is_empty(), "{lang:?} {cat}");
            }
            for cat in STORE_CATEGORIES {
                assert!(!lang.store_category(cat).is_empty(), "{lang:?} {cat}");
            }
            assert!(!lang.bank_category("network").is_empty());
        }
        // TR kısa adlar mevcut sabitlerle uyumlu.
        assert_eq!(
            Language::TR.catalog_short("AI ve Kodlama"),
            SHORT_CATEGORY_NAMES[0]
        );
        assert_eq!(
            Language::parse("en").catalog_short("Dosya Yönetimi ve Arama"),
            "Files"
        );
        assert_eq!(
            Language::parse("en").store_category("Geliştirme"),
            "Development"
        );
        assert_eq!(Language::parse("ru").bank_category("packages"), "Пакеты");
        assert_eq!(
            Language::parse("az").bank_category("missing-slug"),
            "missing-slug"
        );
    }
}
