//! Arama: metni karşılaştırmaya hazırlama ve sonuçları alaka sırasına koyma.
//!
//! Araçlarım ve Mağaza aynı kuralı kullanır. Modül yalnızca metinle çalışır;
//! katalog, mağaza ya da arayüz türlerini bilmez, bu yüzden hepsi buna
//! bağlanabilir.

pub mod words;

/// Arama karşılaştırması için metni sadeleştirir.
///
/// Rust'ın `to_lowercase` fonksiyonu Türkçe metinlerde iki tuzak yaratır:
/// - `İ` harfi `i` + birleşik nokta (U+0307) olarak açılır; bu yüzden
///   "SİSTEM" araması "Sistem" ile eşleşmez.
/// - Büyük `I` ASCII `i` (U+0069) olur, ama Türkçe küçük `ı` U+0131'dir;
///   bu yüzden "BAĞLANTI" araması "Bağlantı" ile eşleşmez.
///
/// Arama amacıyla bu farklar önemsizdir; birleşik nokta atılır ve `ı`
/// yerine `i` kullanılır.
pub fn normalize(text: &str) -> String {
    text.to_lowercase()
        .chars()
        .filter(|c| *c != '\u{307}')
        .map(|c| if c == 'ı' { 'i' } else { c })
        .collect()
}

/// Bir kaydın sorguyla ne kadar iyi eşleştiği; küçük olan daha iyidir.
///
/// Sonuçlar bu düzeye göre sıralanır; aynı düzeydekiler katalog sırasını
/// korur.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Relevance {
    /// Ad ya da komut aynen sorgu.
    Exact,
    /// Ad ya da komut sorguyla başlıyor.
    Prefix,
    /// Adda ya da komutta bir kelime sorguyla başlıyor ("cli" →
    /// "GitHub CLI").
    WordPrefix,
    /// Sorgu adın ya da komutun içinde geçiyor ("git" → "lazygit").
    Contains,
    /// Sorgu kategori adında geçiyor.
    Category,
    /// Açıklamada bir kelime sorguyla başlıyor.
    DescriptionWord,
    /// Sorgu açıklamanın içinde geçiyor ("ağ" → "sağlar").
    Description,
    /// Sorgu yalnızca ek alanlarda (ör. kaynak deposunun yolu) geçiyor.
    Extra,
}

/// Bir kaydın aranan alanları, önem sırasıyla.
#[derive(Debug, Clone, Copy, Default)]
pub struct Fields<'a> {
    /// Ad ve komut: en güçlü eşleşmeler buradan gelir.
    pub names: &'a [&'a str],
    /// Kategori adları (ör. tam ve kısa ad).
    pub categories: &'a [&'a str],
    /// Açıklama.
    pub description: &'a str,
    /// Ek alanlar; en zayıf eşleşme.
    pub extra: &'a [&'a str],
}

/// Sadeleştirilmiş arama sorgusu; her kayıtta yeniden kullanılır.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Query {
    text: String,
}

impl Query {
    /// Sorguyu hazırlar. Boş sorgu `None` verir: boş arama hiçbir şeyi
    /// süzmez.
    pub fn new(raw: &str) -> Option<Self> {
        let text = normalize(raw);
        (!text.is_empty()).then_some(Self { text })
    }

    /// Kaydın en iyi eşleşme düzeyi; hiçbir alanda geçmiyorsa `None`.
    ///
    /// Sorgu tek parça aranır: "nova test" yalnızca bu iki kelimeyi yan
    /// yana içeren alanlarla eşleşir.
    pub fn rank(&self, fields: &Fields<'_>) -> Option<Relevance> {
        let q = self.text.as_str();
        let best_name = fields
            .names
            .iter()
            .filter_map(|name| {
                let name = normalize(name);
                if name == q {
                    Some(Relevance::Exact)
                } else if name.starts_with(q) {
                    Some(Relevance::Prefix)
                } else if starts_a_word(&name, q) {
                    Some(Relevance::WordPrefix)
                } else if name.contains(q) {
                    Some(Relevance::Contains)
                } else {
                    None
                }
            })
            .min();
        if best_name.is_some() {
            return best_name;
        }
        if fields.categories.iter().any(|c| normalize(c).contains(q)) {
            return Some(Relevance::Category);
        }
        let description = normalize(fields.description);
        if starts_a_word(&description, q) {
            return Some(Relevance::DescriptionWord);
        }
        if description.contains(q) {
            return Some(Relevance::Description);
        }
        fields
            .extra
            .iter()
            .any(|x| normalize(x).contains(q))
            .then_some(Relevance::Extra)
    }
}

/// Eşleşen kayıtları alaka sırasına koyar; eşleşmeyenleri atar.
///
/// Sıralama kararlıdır: aynı düzeydekiler geldikleri sırayı korur.
pub fn ranked<'a, T>(
    items: impl IntoIterator<Item = &'a T>,
    rank: impl Fn(&T) -> Option<Relevance>,
) -> Vec<&'a T> {
    let mut hits: Vec<(Relevance, &'a T)> = items
        .into_iter()
        .filter_map(|item| Some((rank(item)?, item)))
        .collect();
    hits.sort_by_key(|(relevance, _)| *relevance);
    hits.into_iter().map(|(_, item)| item).collect()
}

/// `text` içinde `q` bir kelimenin başında geçiyor mu?
///
/// Kelime başı, öncesinde harf ya da rakam olmayan bir harf ya da rakamdır:
/// "github cli (gh)" içinde "github", "cli" ve "gh".
fn starts_a_word(text: &str, q: &str) -> bool {
    let mut previous_is_word = false;
    for (i, c) in text.char_indices() {
        let is_word = c.is_alphanumeric();
        if is_word && !previous_is_word && text[i..].starts_with(q) {
            return true;
        }
        previous_is_word = is_word;
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rank(query: &str, fields: Fields<'_>) -> Option<Relevance> {
        Query::new(query).expect("boş olmayan sorgu").rank(&fields)
    }

    fn named<'a>(names: &'a [&'a str]) -> Fields<'a> {
        Fields {
            names,
            ..Fields::default()
        }
    }

    #[test]
    fn normalize_folds_turkish_capitals() {
        assert_eq!(normalize("SİSTEM"), "sistem");
        assert_eq!(normalize("BAĞLANTI"), normalize("Bağlantı"));
        assert_eq!(normalize("Özel Araçlar"), "özel araçlar");
    }

    #[test]
    fn empty_query_filters_nothing() {
        assert_eq!(Query::new(""), None);
        // Yalnızca birleşik noktadan oluşan sorgu da sadeleşince boştur.
        assert_eq!(Query::new("\u{307}"), None);
        assert!(Query::new(" ").is_some(), "boşluk da bir sorgudur");
    }

    #[test]
    fn name_matches_are_ranked_by_where_the_query_sits() {
        assert_eq!(
            rank("rg", named(&["ripgrep (rg)", "rg"])),
            Some(Relevance::Exact)
        );
        assert_eq!(
            rank("rip", named(&["ripgrep (rg)", "rg"])),
            Some(Relevance::Prefix)
        );
        assert_eq!(
            rank("cli", named(&["GitHub CLI (gh)"])),
            Some(Relevance::WordPrefix)
        );
        assert_eq!(rank("git", named(&["lazygit"])), Some(Relevance::Contains));
        assert_eq!(rank("xyz", named(&["lazygit"])), None);
    }

    #[test]
    fn the_best_of_name_and_command_wins() {
        // Ad yalnızca içeriyor, komut aynen sorgu: Exact.
        assert_eq!(
            rank("mc", named(&["Midnight Commander", "mc"])),
            Some(Relevance::Exact)
        );
        assert_eq!(
            rank("gh", named(&["GitHub CLI (gh)", "gh"])),
            Some(Relevance::Exact)
        );
    }

    #[test]
    fn a_multi_word_query_can_start_at_any_word() {
        let fields = named(&["Nova Test Aracı"]);
        assert_eq!(rank("nova test", fields), Some(Relevance::Prefix));
        assert_eq!(rank("TEST ARACI", fields), Some(Relevance::WordPrefix));
        assert_eq!(rank("est ara", fields), Some(Relevance::Contains));
    }

    #[test]
    fn other_fields_rank_below_any_name_match() {
        let fields = Fields {
            names: &["delta"],
            categories: &["Git ve Geliştirici Araçları", "Git"],
            description: "Ağ trafiğini izler; özet sağlar.",
            extra: &["dandavison/delta"],
        };
        assert_eq!(rank("del", fields), Some(Relevance::Prefix));
        assert_eq!(rank("GİT", fields), Some(Relevance::Category));
        assert_eq!(rank("ağ", fields), Some(Relevance::DescriptionWord));
        assert_eq!(rank("ğla", fields), Some(Relevance::Description), "sağlar");
        assert_eq!(rank("dandavison", fields), Some(Relevance::Extra));
        assert_eq!(rank("trafik", fields), None, "trafiğini ≠ trafik");
    }

    #[test]
    fn a_word_start_in_the_description_beats_a_match_inside_a_word() {
        let word = Fields {
            description: "Ağ trafiğini izler.",
            ..Fields::default()
        };
        let inside = Fields {
            description: "Özet bilgi sağlar.",
            ..Fields::default()
        };
        assert_eq!(rank("ağ", word), Some(Relevance::DescriptionWord));
        assert_eq!(rank("ağ", inside), Some(Relevance::Description));
    }

    #[test]
    fn levels_are_ordered_from_best_to_weakest() {
        use Relevance::*;
        let levels = [
            Exact,
            Prefix,
            WordPrefix,
            Contains,
            Category,
            DescriptionWord,
            Description,
            Extra,
        ];
        assert!(levels.windows(2).all(|w| w[0] < w[1]));
    }

    #[test]
    fn ranked_drops_misses_and_keeps_order_within_a_level() {
        // "bq" ve "aq" aynı düzeyde (içinde geçiyor): gelen sıra korunur.
        let items = ["bq", "q", "aq", "nothing", "q-prefix"];
        let query = Query::new("q").unwrap();
        let hits = ranked(&items, |s| query.rank(&named(&[*s])));
        assert_eq!(hits, [&"q", &"q-prefix", &"bq", &"aq"]);
    }
}
