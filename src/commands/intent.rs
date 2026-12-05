//! Niyetle arama — "dosya nasıl sıkıştırılır" gibi doğal dil sorgularını
//! banka komutlarına puanlayarak eşler (TR + EN).
//!
//! Düz alt dize araması tek kelimede iyi çalışır, ama cümle halinde yazılan
//! sorgularda hiçbir alanla birebir eşleşmez. Burada sorgu kelimelere
//! ayrılır, dolgu kelimeleri ("nasıl", "how", "bir"…) atılır, Türkçe ekler
//! için ortak kök (ön ek) karşılaştırması yapılır ve birkaç eş anlamlı grup
//! (sıkıştır ↔ arşiv ↔ compress) devreye girer. Her komut, `intent`
//! ifadeleri, adı, etiketleri, özeti ve örnek başlıkları üzerinden puanlanır.
//!
//! UI'dan bağımsızdır; yalnızca saf fonksiyonlar.

use super::bank::CommandEntry;

/// Bu puanın altındaki komutlar niyet sonucu sayılmaz.
pub const MIN_INTENT_SCORE: u32 = 6;

/// Aramada atılan dolgu kelimeleri (katlanmış biçimde).
const STOPWORDS: &[&str] = &[
    // Türkçe
    "nasil",
    "ne",
    "neden",
    "nedir",
    "bir",
    "ile",
    "icin",
    "mi",
    "mu",
    "misin",
    "miyim",
    "ve",
    "veya",
    "ya",
    "da",
    "de",
    "bu",
    "su",
    "o",
    "gibi",
    "ben",
    "benim",
    "bana",
    "beni",
    "sen",
    "istiyorum",
    "isterim",
    "lazim",
    "gerek",
    "yapilir",
    "yapabilirim",
    "yaparim",
    "yapmak",
    "yap",
    "edilir",
    "olur",
    "nerede",
    "kac",
    "tum",
    "butun",
    "biraz",
    "en",
    "cok",
    "hangi",
    "var",
    "yok",
    "kendi",
    "acaba",
    "lutfen",
    "komut",
    "komutu",
    "komutla",
    "terminal",
    "terminalde",
    "linux",
    "linuxta",
    "ile",
    "icinde",
    "olarak",
    "seyi",
    "sey",
    // English
    "how",
    "to",
    "do",
    "does",
    "i",
    "a",
    "an",
    "the",
    "can",
    "my",
    "me",
    "in",
    "of",
    "for",
    "is",
    "are",
    "what",
    "which",
    "with",
    "on",
    "want",
    "way",
    "please",
    "using",
    "use",
    "command",
    "linux",
    "terminal",
    "from",
    "into",
    "it",
    "this",
    "that",
    "all",
    "some",
    "should",
    "would",
    "could",
    "need",
    "you",
    "your",
    "and",
    "or",
    "at",
    "by",
];

/// Eş anlamlı gruplar (katlanmış kökler). Bir kelime gruptaki bir köke
/// uyarsa, gruptaki diğer kökler de aranır.
const SYNONYMS: &[&[&str]] = &[
    &[
        "sikistir", "arsiv", "zip", "compress", "archive", "pack", "gzip", "tar",
    ],
    &["ac", "cikar", "extract", "unpack", "unzip", "decompress"],
    &["sil", "kaldir", "delete", "remove", "erase"],
    &["bul", "ara", "find", "search", "locate"],
    &["indir", "download", "fetch"],
    &["kopyala", "copy", "cogalt"],
    &["tasi", "move", "rename", "yeniden"],
    &["listele", "goster", "list", "show", "display"],
    &["boyut", "buyukluk", "yer", "size", "space", "kapla"],
    &["izin", "yetki", "permission", "chmod", "rights"],
    &["klasor", "dizin", "folder", "directory"],
    &["dosya", "file"],
    &["surec", "islem", "program", "process"],
    &["kapat", "oldur", "durdur", "kill", "stop"],
    &["ag", "internet", "network", "baglanti", "connection"],
    &["port", "soket", "socket"],
    &["gunluk", "log", "kayit", "logs"],
    &["metin", "yazi", "kelime", "text", "word", "string"],
    &["disk", "surucu", "drive"],
    &["bellek", "ram", "memory"],
    &["sunucu", "server", "uzak", "remote"],
    &["yedek", "backup", "yedekle"],
    &["degistir", "replace", "change", "duzenle", "edit"],
    &["karsilastir", "fark", "compare", "diff", "difference"],
    &["say", "count", "sayi"],
    &["sirala", "sort", "order"],
    &["olustur", "yarat", "create", "make", "new"],
    &["calistir", "run", "execute", "baslat", "start"],
    &["zamanla", "schedule", "cron", "her"],
    &["servis", "service", "daemon"],
];

/// Türkçe büyük/küçük harf ve aksanları sadeleştirir; harf/rakam dışını boşluk yapar.
pub fn fold(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        let c = match c {
            'İ' | 'I' | 'ı' | 'î' | 'Î' => 'i',
            'Ş' | 'ş' => 's',
            'Ğ' | 'ğ' => 'g',
            'Ç' | 'ç' => 'c',
            'Ö' | 'ö' => 'o',
            'Ü' | 'ü' | 'û' | 'Û' => 'u',
            'Â' | 'â' => 'a',
            '\u{307}' => continue,
            c => c,
        };
        for l in c.to_lowercase() {
            if l.is_alphanumeric() {
                out.push(l);
            } else {
                out.push(' ');
            }
        }
    }
    out
}

/// Sorgu/metni anlamlı kelimelere ayırır (dolgu kelimeleri atılır).
pub fn tokens(text: &str) -> Vec<String> {
    fold(text)
        .split_whitespace()
        .filter(|t| !STOPWORDS.contains(t))
        .map(str::to_string)
        .collect()
}

fn common_prefix(a: &str, b: &str) -> usize {
    a.chars().zip(b.chars()).take_while(|(x, y)| x == y).count()
}

/// İki kelimenin ne kadar benzediği (0-3). Türkçe ekler için kök karşılaştırması:
/// "sikistirilir" ~ "sikistir", "dosyalari" ~ "dosya".
fn token_match(q: &str, t: &str) -> u32 {
    if q == t {
        return 3;
    }
    let (ql, tl) = (q.chars().count(), t.chars().count());
    let shorter = ql.min(tl);
    let cp = common_prefix(q, t);
    if shorter >= 3 && cp == shorter {
        // Biri diğerinin ön eki (kök + ek).
        return if shorter >= 5 { 3 } else { 2 };
    }
    if cp >= 5 && cp * 10 >= shorter * 7 {
        // Ortak kök uzun (kopyala ~ kopyalanir).
        return 2;
    }
    0
}

/// Bir sorgu kelimesinin eş anlamlı kökleri (kendisi hariç).
fn synonyms_of(q: &str) -> Vec<&'static str> {
    let mut out = Vec::new();
    for group in SYNONYMS {
        if group.iter().any(|s| token_match(q, s) >= 2) {
            for s in group.iter() {
                if token_match(q, s) < 2 && !out.contains(s) {
                    out.push(*s);
                }
            }
        }
    }
    out
}

/// Bir sorgu kelimesinin bir alan kelime listesine en iyi uyumu.
/// Eş anlamlıyla eşleşme en fazla 2 sayılır.
fn best_match(q: &str, syns: &[&str], field: &[String]) -> u32 {
    let mut best = 0;
    for t in field {
        best = best.max(token_match(q, t));
        if best == 3 {
            return best;
        }
        for s in syns {
            if token_match(s, t) >= 2 {
                best = best.max(2);
            }
        }
    }
    best
}

/// Komutun niyet puanı. 0 = alakasız; [`MIN_INTENT_SCORE`] ve üstü sonuç sayılır.
pub fn intent_score(cmd: &CommandEntry, query: &str) -> u32 {
    let q_tokens = tokens(query);
    if q_tokens.is_empty() {
        return 0;
    }
    // Alanlar: (kelimeler, ağırlık). Dile bakmadan TR + EN birlikte —
    // kullanıcı İngilizce arayüzde Türkçe yazabilir.
    let mut name_words = tokens(&cmd.name);
    name_words.extend(tokens(&cmd.id));
    for a in &cmd.aliases {
        name_words.extend(tokens(a));
    }
    let mut intent_words = Vec::new();
    for p in cmd.intent.tr.iter().chain(cmd.intent.en.iter()) {
        intent_words.extend(tokens(p));
    }
    let tag_words: Vec<String> = cmd.tags.iter().flat_map(|t| tokens(t)).collect();
    let mut summary_words = Vec::new();
    for s in [&cmd.summary.tr, &cmd.summary.en].into_iter().flatten() {
        summary_words.extend(tokens(s));
    }
    let mut detail_words = Vec::new();
    for s in [
        &cmd.description.tr,
        &cmd.description.en,
        &cmd.purpose.tr,
        &cmd.purpose.en,
    ]
    .into_iter()
    .flatten()
    {
        detail_words.extend(tokens(s));
    }
    for ex in &cmd.examples {
        for s in [&ex.title.tr, &ex.title.en].into_iter().flatten() {
            detail_words.extend(tokens(s));
        }
    }
    let fields: [(&[String], u32); 5] = [
        (&name_words, 4),
        (&intent_words, 3),
        (&tag_words, 2),
        (&summary_words, 2),
        (&detail_words, 1),
    ];

    let mut total = 0u32;
    let mut matched = 0usize;
    for q in &q_tokens {
        let syns = synonyms_of(q);
        let mut best = 0u32;
        for (words, weight) in fields.iter() {
            best = best.max(best_match(q, &syns, words) * weight);
        }
        if best > 0 {
            matched += 1;
        }
        total += best;
    }
    // Sorgu kelimelerinin en az yarısı bir yere değmeli.
    if matched * 2 < q_tokens.len() {
        return 0;
    }
    // Bir intent ifadesinin tüm kelimeleri sorguda varsa güçlü sinyal.
    for p in cmd.intent.tr.iter().chain(cmd.intent.en.iter()) {
        let pt = tokens(p);
        if !pt.is_empty()
            && pt
                .iter()
                .all(|w| q_tokens.iter().any(|q| token_match(q, w) >= 2))
        {
            total += 6;
            break;
        }
    }
    total
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cmd(v: serde_json::Value) -> CommandEntry {
        serde_json::from_value(v).unwrap()
    }

    fn tar() -> CommandEntry {
        cmd(serde_json::json!({
            "id": "tar", "name": "tar", "category": "archives",
            "summary": {"tr": "Arşiv oluşturur ve açar.", "en": "Create and extract archives."},
            "tags": ["archive", "compress"],
            "intent": {"tr": ["dosya sıkıştır", "arşiv aç"], "en": ["compress files", "extract archive"]}
        }))
    }

    fn ls() -> CommandEntry {
        cmd(serde_json::json!({
            "id": "ls", "name": "ls", "category": "filesystem",
            "summary": {"tr": "Dizin içeriğini listeler.", "en": "Lists directory contents."},
            "intent": {"tr": ["dosyaları listele"], "en": ["list files"]}
        }))
    }

    #[test]
    fn fold_handles_turkish_letters() {
        assert_eq!(fold("SIKIŞTIRILIR İzin"), "sikistirilir izin");
        assert_eq!(fold("dosya.txt"), "dosya txt");
    }

    #[test]
    fn stopwords_are_dropped() {
        assert_eq!(
            tokens("dosya nasıl sıkıştırılır"),
            vec!["dosya", "sikistirilir"]
        );
        assert_eq!(
            tokens("how to compress a folder"),
            vec!["compress", "folder"]
        );
    }

    #[test]
    fn turkish_suffixes_match_stem() {
        assert!(token_match("sikistirilir", "sikistir") >= 2);
        assert!(token_match("dosyalari", "dosya") >= 2);
        assert!(token_match("kopyalanir", "kopyala") >= 2);
        assert_eq!(token_match("dosya", "disk"), 0);
    }

    #[test]
    fn natural_query_finds_tar_not_ls() {
        let q = "dosya nasıl sıkıştırılır";
        let t = intent_score(&tar(), q);
        let l = intent_score(&ls(), q);
        assert!(t >= MIN_INTENT_SCORE, "tar={t}");
        assert!(t > l, "tar={t} ls={l}");
    }

    #[test]
    fn english_and_synonyms_work() {
        assert!(intent_score(&tar(), "how do I zip a folder") >= MIN_INTENT_SCORE);
        assert!(intent_score(&ls(), "show files in a folder") >= MIN_INTENT_SCORE);
    }

    #[test]
    fn unrelated_query_scores_zero() {
        assert_eq!(intent_score(&tar(), "ağ bağlantısı yavaş"), 0);
        assert_eq!(intent_score(&tar(), "nasıl"), 0);
    }
}

#[cfg(test)]
mod bank_tests {
    use super::*;

    fn top(q: &str) -> Vec<String> {
        let bank = crate::commands::load_bank().unwrap();
        let mut v: Vec<(u32, &str)> = bank
            .commands
            .iter()
            .map(|c| (intent_score(c, q), c.id.as_str()))
            .filter(|(s, _)| *s >= MIN_INTENT_SCORE)
            .collect();
        v.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(b.1)));
        v.into_iter()
            .take(5)
            .map(|(s, id)| format!("{id}:{s}"))
            .collect()
    }

    #[test]
    fn embedded_bank_answers_common_questions() {
        for (q, want) in [
            ("dosya nasıl sıkıştırılır", "tar"),
            ("how to compress a folder", "tar"),
            ("hangi port açık", "ss"),
            ("programı kapat", "kill"),
            ("internet çalışıyor mu", "ping"),
            ("dosyadaki kelimeyi değiştir", "sed"),
            ("zip dosyasını aç", "unzip"),
            ("servisi yeniden başlat", "systemctl"),
            ("iki dosyayı karşılaştır", "diff"),
            ("klasör oluştur", "mkdir"),
            ("dosyayı çalıştırılabilir yap", "chmod"),
        ] {
            let got = top(q);
            assert!(
                got.iter()
                    .take(2)
                    .any(|g| g.starts_with(&format!("{want}:"))),
                "{q}: {got:?}"
            );
        }
    }
}
