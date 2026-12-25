//! Gündelik sözcüklerle arama: "diskim doldu" yazan `df` bulur.
//!
//! Kayıtların metinleri bir kez sözcüklerine ayrılıp [`Index`] içinde
//! toplanır; her sorgu önce sözcüklerle, sonra kayıtlarla karşılaştırılır.
//! Büyük küçük harf, aksan ve Türkçe ekler fark etmez; aynı anlama gelen
//! sözcükler birbirinin yerine geçer.

use std::collections::HashMap;

/// Tek başına bir şey aratmayan sözcükler; yanında başkası varsa atılır.
const FILLERS: [&str; 62] = [
    "ve",
    "veya",
    "ya",
    "bir",
    "bu",
    "su",
    "nasil",
    "ne",
    "neden",
    "niye",
    "nerede",
    "mi",
    "mu",
    "icin",
    "ile",
    "istiyorum",
    "lazim",
    "gerek",
    "et",
    "yap",
    "yapmak",
    "yapilir",
    "bana",
    "benim",
    "var",
    "olan",
    "uygulama",
    "uygulamasi",
    "program",
    "programi",
    "arac",
    "araci",
    "komut",
    "komutu",
    "how",
    "to",
    "the",
    "a",
    "an",
    "is",
    "are",
    "in",
    "on",
    "of",
    "for",
    "my",
    "i",
    "do",
    "want",
    "what",
    "why",
    "where",
    "with",
    "and",
    "app",
    "tool",
    "command",
    "как",
    "в",
    "и",
    "на",
    "программа",
];

/// Her işe uyan sözcükler. Tutarsa kaydı öne geçirir, tutmazsa elemez:
/// "resim aç" yazan, "resim gösterir" diyeni de bulur.
const WEAK: [&str; 30] = [
    "al", "ac", "gor", "bak", "goster", "kullan", "calistir", "yeni", "en", "iyi", "cok", "tum",
    "butun", "hepsi", "hizli", "kolay", "basit", "get", "open", "show", "see", "view", "use",
    "run", "new", "best", "all", "fast", "easy", "simple",
];

/// Aynı anlama gelen sözcükler, sadeleştirilmiş yazılışlarıyla.
///
/// Rehberin metinleri Türkçe ve İngilizcedir; öbür dillerin temel sözcükleri
/// de buradan karşılığını bulur. İki anlama gelen sözcük (Türkçe "günlük",
/// "hesap") yanlış sonuç getirmesin diye yer almaz.
const SAME: [&[&str]; 33] = [
    &["parola", "sifre", "password", "пароль", "parol", "құпиясөз"],
    &[
        "guncelle",
        "guncelleme",
        "yukselt",
        "update",
        "upgrade",
        "обновить",
        "обновление",
        "yangila",
        "жаңарту",
        "tazele",
    ],
    &[
        "yedek",
        "yedekle",
        "backup",
        "бэкап",
        "резервная",
        "резервное",
    ],
    &[
        "servis",
        "hizmet",
        "service",
        "служба",
        "сервис",
        "xidmet",
        "xizmat",
        "қызмет",
        "hyzmat",
    ],
    &[
        "sil",
        "kaldir",
        "delete",
        "remove",
        "удалить",
        "ochir",
        "жою",
    ],
    &[
        "ag", "aga", "agi", "agda", "agim", "network", "сеть", "sebeke", "tarmoq", "желі",
    ],
    &["internet", "интернет"],
    &[
        "gunlukler",
        "gunlugu",
        "log",
        "logs",
        "journal",
        "журнал",
        "лог",
    ],
    &["duvari", "duvar", "firewall", "брандмауэр", "фаервол"],
    &[
        "kullanici",
        "user",
        "пользователь",
        "istifadeci",
        "foydalanuvchi",
        "пайдаланушы",
        "ulanyjy",
    ],
    &["dolu", "doldu", "doluyor", "full", "заполнен"],
    &[
        "guvenlik",
        "security",
        "безопасность",
        "tehlukesizlik",
        "xavfsizlik",
        "қауіпсіздік",
        "howpsuzlyk",
    ],
    &["disk", "диск"],
    &["dosya", "file", "файл", "fayl"],
    &[
        "klasor",
        "dizin",
        "folder",
        "directory",
        "папка",
        "каталог",
        "qovluq",
        "қалта",
        "bukja",
    ],
    &[
        "kopyala",
        "copy",
        "копировать",
        "скопировать",
        "kocur",
        "nusxala",
        "көшіру",
    ],
    &[
        "bul",
        "ara",
        "find",
        "search",
        "найти",
        "поиск",
        "axtar",
        "qidir",
        "іздеу",
    ],
    &["kur", "yukle", "install", "установить", "ornat", "орнату"],
    &["wifi", "wi-fi", "kablosuz", "wireless", "wlan", "вайфай"],
    &["surec", "process", "процесс", "proses", "jarayon"],
    &[
        "bellek",
        "hafiza",
        "ram",
        "memory",
        "память",
        "yaddas",
        "xotira",
        "жады",
    ],
    &[
        "islemci",
        "cpu",
        "processor",
        "процессор",
        "prosessor",
        "protsessor",
    ],
    &[
        "resim",
        "resmi",
        "fotograf",
        "picture",
        "photo",
        "изображение",
        "картинка",
        "сурет",
    ],
    &["muzik", "music", "музыка", "musiqi", "musiqa"],
    &["metin", "text", "текст", "metn", "matn", "мәтін"],
    &["arsiv", "archive", "архив", "arxiv"],
    &["sunucu", "server", "сервер", "serwer"],
    &["baglan", "connect", "подключиться"],
    &[
        "izin",
        "permission",
        "права",
        "icaze",
        "ruxsat",
        "рұқсат",
        "rugsat",
    ],
    &["ses", "audio", "sound", "звук"],
    &["veritabani", "database", "базаданных"],
    &["duzenleyici", "editor", "редактор"],
    &[
        "yoneticisi",
        "manager",
        "менеджер",
        "menejeri",
        "menedzheri",
    ],
];

/// Yakın anlamlı sözcükler: birden çok sözcük yazılınca, ek almış sözcük
/// kadar sayılır.
const LIKE: [&[&str]; 8] = [
    &[
        "sunucu",
        "server",
        "bilgisayar",
        "computer",
        "makine",
        "machine",
        "pc",
        "sistem",
        "system",
    ],
    &[
        "kapat",
        "durdur",
        "sonlandir",
        "oldur",
        "stop",
        "close",
        "kill",
    ],
    &["baslat", "calistir", "start", "run", "launch"],
    &[
        "sil", "temizle", "bosalt", "delete", "remove", "clean", "clear",
    ],
    &["izin", "yetki", "permission", "rights"],
    &["degistir", "duzenle", "ayarla", "change", "edit", "set"],
    &["ad", "adi", "adini", "isim", "ismi", "ismini", "name"],
    &["boyut", "buyukluk", "size"],
];

/// Bir sözcüğün tuttuğu yere göre puanı: aynısı, başı, ek almış hâli.
const NAME: [f32; 3] = [14.0, 11.0, 8.0];
/// Tamamı yazılmış bir sözcükle başlayan başka ad: "find" ile "findmnt".
const NAME_BEGINS: f32 = 5.0;
const PHRASE: [f32; 3] = [9.0, 7.0, 5.0];
const BRIEF: [f32; 3] = [6.0, 5.0, 3.0];
const STORY: [f32; 3] = [4.0, 3.0, 2.0];
/// Sade cümlenin ilk sözcüğü asıl işi söyler.
const FIRST_WORD: f32 = 2.0;
/// Yazılanın tamamı ad ise, ad onunla başlıyorsa ya da yazılan bir isteğin
/// içinde geçiyorsa.
const WHOLE_NAME: f32 = 25.0;
const WHOLE_START: f32 = 9.0;
const WHOLE_PHRASE: f32 = 7.0;
/// Bundan kısa yazı yalnızca adların başında aranır; yoksa "ağ" yazınca
/// "ağaç" da gelir.
const START_FROM: usize = 3;
/// Bu uzunluktan itibaren sözcüğe her ek gelebilir.
const STEM_FROM: usize = 4;
/// Bundan uzun kuyruk ek değildir.
const ENDING_MAX: usize = 8;
/// Üç harfli sözcüğün alabildiği ekler. Uzun sözcükte kuyruğun sesli harfi
/// olması yeter; kısada "log" ile "login" karışırdı.
const SHORT_ENDINGS: [&str; 26] = [
    "a", "e", "i", "u", "si", "su", "yi", "yu", "in", "un", "im", "um", "da", "de", "ta", "te",
    "dan", "den", "tan", "ten", "lar", "ler", "lari", "leri", "la", "le",
];
/// Bu uzunluktan itibaren bir harfi yanlış yazılmış sözcük de anlaşılır.
const TYPO_FROM: usize = 4;

/// Karşılaştırma için sade yazı: küçük harfli ve aksansız ("Güvenliği" →
/// "guvenligi").
pub fn fold(text: &str) -> String {
    let letters = text.chars().flat_map(char::to_lowercase);
    letters.filter_map(plain_letter).collect()
}

fn plain_letter(letter: char) -> Option<char> {
    Some(match letter {
        // Birleşik işaretler ve kesme: "İ" küçülünce "i" ile bir nokta olur,
        // "Nova’nın" ve "oʻrnat" tek sözcüktür.
        '\u{300}'..='\u{36f}' | '\'' | '’' | '‘' | 'ʻ' | 'ʼ' | '`' => return None,
        'â' | 'á' | 'à' | 'ä' | 'ã' | 'å' => 'a',
        'ç' | 'ć' | 'č' => 'c',
        'ə' | 'é' | 'è' | 'ê' | 'ë' => 'e',
        'ğ' => 'g',
        'ı' | 'î' | 'í' | 'ì' | 'ï' => 'i',
        'ñ' | 'ň' | 'ń' => 'n',
        'ö' | 'ó' | 'ò' | 'ô' | 'õ' => 'o',
        'ş' | 'ś' | 'š' => 's',
        'ü' | 'ú' | 'ù' | 'û' => 'u',
        'ý' | 'ÿ' => 'y',
        'ž' | 'ź' | 'ż' => 'z',
        'ё' => 'е',
        other => other,
    })
}

/// Sade yazının sözcükleri. Tireli ad hem bütün hem parça parça bulunur:
/// "ssh-keygen", "ssh", "keygen".
fn words_of(text: &str) -> Vec<String> {
    let mut words = Vec::new();
    for word in whole_words(&fold(text)) {
        words.push(word.to_string());
        if word.contains(['-', '.', '_']) {
            let parts = word.split(['-', '.', '_']);
            let parts = parts.filter(|part| part.chars().nth(1).is_some());
            words.extend(parts.map(str::to_string));
        }
    }
    words
}

fn whole_words(folded: &str) -> impl Iterator<Item = &str> {
    folded
        .split(|c: char| !c.is_alphanumeric() && !matches!(c, '-' | '.' | '_' | '+' | '#'))
        .map(|word| word.trim_matches(['-', '.', '_']))
        .filter(|word| !word.is_empty())
}

/// Bir kaydın aranan metinleri, sözcüklerine ayrılmış.
#[derive(Debug, Default)]
pub struct Texts {
    /// Adların bütün hâlleri.
    whole: Vec<String>,
    names: Vec<String>,
    /// İnsanların bunu ararken yazdıkları.
    phrases: Vec<Vec<String>>,
    /// Tek cümlelik sade karşılığı.
    brief: Vec<String>,
    /// Uzun açıklama.
    story: Vec<String>,
}

impl Texts {
    pub fn new<'a>(names: impl IntoIterator<Item = &'a str>) -> Self {
        let mut texts = Self::default();
        for name in names {
            let folded = fold(name);
            let whole = whole_words(&folded).collect::<Vec<_>>().join(" ");
            if !texts.whole.contains(&whole) {
                texts.whole.push(whole);
                texts.names.extend(words_of(name));
            }
        }
        texts
    }

    pub fn phrases<'a>(mut self, phrases: impl IntoIterator<Item = &'a str>) -> Self {
        let phrases = phrases.into_iter().map(words_of);
        self.phrases
            .extend(phrases.filter(|words| !words.is_empty()));
        self
    }

    pub fn brief(mut self, text: &str) -> Self {
        self.brief = words_of(text);
        self
    }

    pub fn story(mut self, text: &str) -> Self {
        self.story.extend(words_of(text));
        self
    }

    /// İngilizce açıklama. Oradaki "not" olumsuzluktur, Türkçe "not" değil.
    pub fn english_story(mut self, text: &str) -> Self {
        let words = words_of(text).into_iter();
        self.story.extend(words.filter(|word| word != "not"));
        self
    }

    /// İlk adın uzunluğu.
    pub fn name_length(&self) -> usize {
        self.whole.first().map_or(0, |name| name.chars().count())
    }
}

/// Kaydın sözcükleri, [`Index::words`] içindeki sıralarıyla.
#[derive(Debug)]
struct Entry {
    whole: Vec<String>,
    names: Vec<usize>,
    phrases: Vec<Vec<usize>>,
    brief: Vec<usize>,
    story: Vec<usize>,
}

/// Aranabilen bütün kayıtlar.
#[derive(Debug, Default)]
pub struct Index {
    /// Kayıtlarda geçen her sözcük, bir kez.
    words: Vec<String>,
    places: HashMap<String, usize>,
    entries: Vec<Entry>,
}

/// Sorguyla eşleşen bir kayıt.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Found {
    /// Kaydın sırası: [`Index::add`] çağrılarının sırası.
    pub entry: usize,
    pub points: f32,
    /// Yazılan, kaydın adının ta kendisi mi?
    pub is_name: bool,
}

/// Yazılan sözcük kayıttaki sözcüğü ne kadar yakından tutuyor?
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Near {
    Same,
    Start,
    Ended,
    /// Yalnızca adların başı sayılır: "gi" ile "git".
    NameStart,
}

/// Yazılan bir sözcük.
struct Word {
    text: String,
    /// Aynı anlama gelenler; kendisi de aralarındaysa `known`.
    same: &'static [&'static str],
    known: bool,
    /// Tamamı yazıldı mı? Arkasından başka sözcük gelen de tamdır.
    whole: bool,
    /// Yakın anlamlılar.
    like: &'static [&'static str],
    /// Tutmayan kayıt elenir mi?
    needed: bool,
    /// Kayıtlardaki her sözcüğe yakınlığı.
    near: Vec<Option<Near>>,
}

impl Index {
    pub fn add(&mut self, texts: Texts) {
        let phrases = texts.phrases.into_iter();
        let entry = Entry {
            whole: texts.whole,
            names: self.places(texts.names),
            phrases: phrases.map(|words| self.places(words)).collect(),
            brief: self.places(texts.brief),
            story: self.places(texts.story),
        };
        self.entries.push(entry);
    }

    fn places(&mut self, words: Vec<String>) -> Vec<usize> {
        let words = words.into_iter().map(|word| {
            if let Some(place) = self.places.get(&word) {
                return *place;
            }
            self.words.push(word.clone());
            self.places.insert(word, self.words.len() - 1);
            self.words.len() - 1
        });
        words.collect()
    }

    /// Sorgunun bütün sözcüklerini tutan kayıtlar; böylesi yoksa en çoğunu
    /// tutanlar. Hiçbir kayıtta geçmeyen sözcük sonuçları gizlemez.
    pub fn find(&self, query: &str) -> Vec<Found> {
        let asked = asked_words(query);
        let words = (0..asked.len()).filter_map(|at| Word::new(&asked, at, &self.words));
        let mut words: Vec<Word> = words.collect();
        if !words.iter().any(|word| word.needed) {
            words.iter_mut().for_each(|word| word.needed = true);
        }
        let whole: Vec<&str> = words.iter().map(|word| word.text.as_str()).collect();
        let whole = whole.join(" ");
        let mut most = 1;
        let mut found = Vec::new();
        for (at, entry) in self.entries.iter().enumerate() {
            let (mut held, mut missed, mut points) = (0, 0, 0.0);
            for word in &words {
                match word.points(entry) {
                    Some(more) => {
                        points += more;
                        held += usize::from(word.needed);
                    }
                    None => missed += 1,
                }
            }
            if held < most {
                continue;
            }
            if held > most {
                most = held;
                found.clear();
            }
            let all = missed == 0;
            found.push(Found {
                entry: at,
                points: points
                    + if all {
                        entry.bonus(&whole, &words)
                    } else {
                        0.0
                    },
                is_name: all && entry.whole.contains(&whole),
            });
        }
        found
    }
}

impl Entry {
    /// Yazılanın tamamı birlikte tutuyorsa eklenen puan.
    fn bonus(&self, whole: &str, words: &[Word]) -> f32 {
        let together = |phrase: &Vec<usize>| {
            // Tek sözcük her istekte tek başınadır; isteğin tamamı olmalı.
            let fits = words.len() > 1 || phrase.len() == 1;
            fits && phrase.windows(words.len()).any(|place| {
                let mut pairs = words.iter().zip(place);
                pairs.all(|(word, at)| word.near[*at].is_some_and(|near| near < Near::NameStart))
            })
        };
        // Karşılığı bilinen sözcük tamdır; onunla başlayan ad başka bir şeydir.
        let half = !matches!(words, [word] if word.known);
        if self.whole.iter().any(|name| name == whole) {
            WHOLE_NAME
        } else if half && self.whole.iter().any(|name| name.starts_with(whole)) {
            WHOLE_START
        } else if self.phrases.iter().any(together) {
            WHOLE_PHRASE
        } else {
            0.0
        }
    }
}

impl Word {
    /// Sorgunun `at` sırasındaki sözcüğü; kayıtların hiçbirinde geçmiyorsa
    /// `None`.
    fn new(asked: &[String], at: usize, words: &[String]) -> Option<Self> {
        let text = asked[at].as_str();
        let known = |group: &&&[&str]| group.contains(&text);
        // Ek almış hâli de olur: "parolamı". Yarım yazılmış sözcük
        // tamamlanana kadar yalnızca kendisidir.
        let ended = |group: &&&[&str]| group.iter().any(|word| is_ended(text, word));
        let group = SAME.iter().find(known).or_else(|| SAME.iter().find(ended));
        let like = LIKE.iter().find(known).or_else(|| LIKE.iter().find(ended));
        let is_known = group.as_ref().is_some_and(known);
        let mut word = Self {
            text: text.into(),
            same: group.copied().unwrap_or_default(),
            known: is_known,
            whole: is_known || at + 1 < asked.len(),
            like: like
                .copied()
                .filter(|_| asked.len() > 1)
                .unwrap_or_default(),
            needed: !WEAK.contains(&text),
            near: Vec::new(),
        };
        word.near = words.iter().map(|other| word.near(other)).collect();
        if word.near.iter().all(Option::is_none) && text.chars().count() >= TYPO_FROM {
            let close = |other: &String| is_typo_of(text, other).then_some(Near::Ended);
            word.near = words.iter().map(close).collect();
        }
        word.near.iter().any(Option::is_some).then_some(word)
    }

    fn near(&self, word: &str) -> Option<Near> {
        let text = self.text.as_str();
        if text == word || self.same.contains(&word) {
            return Some(Near::Same);
        }
        let starts = word.starts_with(text);
        // Tamamı yazılmış sözcük, karşılıkları gibi yalnızca ek alır; yoksa
        // "ara" yazınca "araç" da gelirdi.
        if starts && !self.whole && text.chars().nth(START_FROM - 1).is_some() {
            return Some(Near::Start);
        }
        let ended = |stem: &&str| is_long_ended(word, stem);
        if self.same.iter().any(ended)
            || (!self.known && (is_ended(word, text) || is_ended(text, word)))
            || self.like.contains(&word)
            || self.like.iter().any(ended)
        {
            return Some(Near::Ended);
        }
        starts.then_some(Near::NameStart)
    }

    /// En iyi tuttuğu yerin puanı; başka yerde de geçiyorsa biraz fazlası.
    fn points(&self, entry: &Entry) -> Option<f32> {
        let nearest = |words: &[usize]| words.iter().filter_map(|at| self.near[*at]).min();
        let best = |words: &[usize], points: [f32; 3]| match nearest(words)? {
            Near::NameStart => None,
            near => Some(points[near as usize]),
        };
        let name = nearest(&entry.names).map(|near| match near {
            Near::NameStart if self.whole => NAME_BEGINS,
            Near::NameStart => NAME[Near::Start as usize],
            near => NAME[near as usize],
        });
        let phrases = entry.phrases.iter();
        let phrases = phrases.filter_map(|phrase| best(phrase, PHRASE));
        let phrase = phrases.max_by(f32::total_cmp);
        let first = entry.brief.first().and_then(|at| self.near[*at]);
        let first = first.filter(|near| *near < Near::NameStart);
        let first = first.map_or(0.0, |_| FIRST_WORD);
        let brief = best(&entry.brief, BRIEF).map(|points| points + first);
        let held = [name, phrase, brief, best(&entry.story, STORY)];
        let held = held.into_iter().flatten();
        let most = held.clone().max_by(f32::total_cmp)?;
        Some((most + held.sum::<f32>()) / 2.0)
    }
}

/// Sorgunun en çok bu kadar sözcüğüne bakılır.
const ASKED: usize = 16;

/// Sorgunun aranacak sözcükleri.
fn asked_words(query: &str) -> Vec<String> {
    let folded = fold(query);
    let all: Vec<&str> = whole_words(&folded).collect();
    let mut kept = all.clone();
    kept.retain(|word| !FILLERS.contains(word));
    if kept.is_empty() {
        kept = all;
    }
    // "Güvenlik duvarı" tek bir şeyin adıdır; "güvenlik" ayrıca aranmaz.
    let wall = kept.iter().position(|word| word.starts_with("duvar"));
    if let Some(at) = wall.filter(|at| *at > 0 && kept[at - 1] == "guvenlik") {
        kept.remove(at - 1);
    }
    kept.into_iter().take(ASKED).map(str::to_string).collect()
}

/// `word`, `stem` sözcüğünün ek almış hâli mi?
fn is_ended(word: &str, stem: &str) -> bool {
    if stem.chars().count() != STEM_FROM - 1 {
        return is_long_ended(word, stem);
    }
    word.strip_prefix(stem).is_some_and(|ending| {
        let vowel = stem.chars().rev().find(|letter| is_vowel(*letter));
        // Ses uyumu: "logu" olur, "login" ek değildir.
        let clashes = match vowel {
            Some('o' | 'u') => ending.starts_with('i'),
            Some('a' | 'e' | 'i') => ending.starts_with('u'),
            _ => false,
        };
        SHORT_ENDINGS.contains(&ending) && !clashes
    })
}

/// Uzun sözcüklerde: "diskini" ve yumuşayan "trafiği" ek almıştır;
/// "systemctl" ("system") ve "findmnt" ("find") başka sözcüklerdir.
fn is_long_ended(word: &str, stem: &str) -> bool {
    if word.as_bytes().first() != stem.as_bytes().first()
        || word.len() <= stem.len()
        || stem.chars().nth(STEM_FROM - 1).is_none()
    {
        return false;
    }
    if let Some(ending) = word.strip_prefix(stem) {
        // "fail2ban", "fail" sözcüğünün ek almışı değildir.
        return ending.chars().count() <= ENDING_MAX
            && ending.chars().all(char::is_alphabetic)
            && (ending.contains(is_vowel)
                || matches!(ending, "m" | "n" | "r" | "t" | "k" | "l" | "s"));
    }
    let soft = match stem.as_bytes()[stem.len() - 1] {
        b'k' => 'g',
        b'p' => 'b',
        b't' => 'd',
        _ => return false,
    };
    word.strip_prefix(&stem[..stem.len() - 1])
        .and_then(|rest| rest.strip_prefix(soft))
        .is_some_and(|rest| rest.starts_with(is_vowel))
}

fn is_vowel(letter: char) -> bool {
    matches!(
        letter,
        'a' | 'e' | 'i' | 'o' | 'u' | 'а' | 'е' | 'и' | 'о' | 'у' | 'ы' | 'э' | 'ю' | 'я' | 'і'
    )
}

/// Bir harf eksik, fazla ya da yanlış; ya da yan yana iki harf yer değişmiş.
fn is_typo_of(text: &str, word: &str) -> bool {
    let (a, b): (Vec<char>, Vec<char>) = (text.chars().collect(), word.chars().collect());
    if a.len().abs_diff(b.len()) > 1 {
        return false;
    }
    let same = a.iter().zip(&b).take_while(|(a, b)| a == b).count();
    let (a, b) = (&a[same..], &b[same..]);
    match (a, b) {
        ([], _) | (_, []) => true,
        ([a1, a2, a @ ..], [b1, b2, b @ ..]) if (a1, a2) == (b2, b1) && a == b => true,
        ([_, a_rest @ ..], [_, b_rest @ ..]) => a_rest == b_rest || a_rest == b || a == b_rest,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn index(entries: impl IntoIterator<Item = Texts>) -> Index {
        let mut index = Index::default();
        entries.into_iter().for_each(|texts| index.add(texts));
        index
    }

    /// Bulunan kayıtlar, en iyisi başta.
    fn found(index: &Index, query: &str) -> Vec<usize> {
        let mut found = index.find(query);
        found.sort_by(|a, b| b.points.total_cmp(&a.points));
        found.iter().map(|found| found.entry).collect()
    }

    #[test]
    fn letters_lose_their_marks() {
        assert_eq!(fold("GÜVENLİĞİ"), "guvenligi");
        assert_eq!(fold("Işık"), "isik");
        assert_eq!(fold("ŞƏBƏKƏ"), "sebeke");
        assert_eq!(fold("Oʻrnat"), "ornat");
        assert_eq!(fold("Nova’nın kâğıdı"), "novanin kagidi");
        assert_eq!(fold("Ёлка"), "елка");
    }

    #[test]
    fn a_name_is_found_whole_and_by_its_parts() {
        assert_eq!(
            words_of("ssh-keygen (OpenSSH)"),
            ["ssh-keygen", "ssh", "keygen", "openssh"]
        );
        assert_eq!(
            words_of("Node.js, C++ ve C#"),
            ["node.js", "node", "js", "c++", "ve", "c#"]
        );
        assert_eq!(words_of("--help …"), ["help"]);
    }

    #[test]
    fn endings_are_told_from_other_words() {
        for (word, stem) in [
            ("diskini", "disk"),
            ("dosyam", "dosya"),
            ("files", "file"),
            ("trafigi", "trafik"),
            ("parolayi", "parola"),
            ("rengi", "renk"),
            ("sesi", "ses"),
            ("loglari", "log"),
        ] {
            assert!(is_ended(word, stem), "{word} {stem}");
        }
        for (word, stem) in [
            ("systemctl", "system"),
            ("systemd", "system"),
            ("findmnt", "find"),
            ("login", "log"),
            ("fail2ban", "fail"),
            ("disk", "diskini"),
            ("disk", "dis"),
            ("agac", "ag"),
        ] {
            assert!(!is_ended(word, stem), "{word} {stem}");
        }
    }

    #[test]
    fn fillers_go_unless_nothing_else_is_left() {
        assert_eq!(asked_words("Disk nasıl dolu mu?"), ["disk", "dolu"]);
        assert_eq!(asked_words("nasıl"), ["nasil"]);
        assert_eq!(asked_words(" … "), [""; 0]);
        assert_eq!(asked_words("güvenlik duvarı"), ["duvari"]);
        assert_eq!(asked_words("güvenlik açığı"), ["guvenlik", "acigi"]);
        // Yapıştırılan uzun metnin başına bakılır; ekran beklemez.
        assert_eq!(asked_words(&"disk ".repeat(2000)).len(), 16);
    }

    #[test]
    fn the_name_weighs_most_and_the_description_least() {
        let index = index([
            Texts::new(["a"]).story("Bağlı disk bölümleri"),
            Texts::new(["b"]).brief("Kalan disk yeri"),
            Texts::new(["c"]).phrases(["disk dolu mu"]),
            Texts::new(["disk"]),
            Texts::new(["d"]).brief("Müzik çalar"),
        ]);
        assert_eq!(found(&index, "disk"), [3, 2, 1, 0]);
        assert!(index
            .find("disk")
            .iter()
            .all(|f| f.is_name == (f.entry == 3)));
    }

    #[test]
    fn a_whole_request_beats_scattered_words() {
        let index = index([
            Texts::new(["a"]).phrases(["disk ekle", "dolu listele"]),
            Texts::new(["b"]).phrases(["diskim dolu mu"]),
        ]);
        assert_eq!(found(&index, "disk dolu"), [1, 0]);
    }

    #[test]
    fn two_letters_are_the_start_of_a_name() {
        let index = index([
            Texts::new(["git"]),
            Texts::new(["tar"]).brief("Gizli dosyaları da alır"),
        ]);
        assert_eq!(found(&index, "gi"), [0]);
        assert_eq!(found(&index, "giz"), [1]);
    }

    #[test]
    fn same_meaning_counts_the_same() {
        let index = index([
            Texts::new(["passwd"]).phrases(["şifre değiştir"]),
            Texts::new(["find"]).phrases(["dosya bul"]),
            Texts::new(["findmnt"]),
        ]);
        let own = index.find("şifre değiştir");
        assert_eq!(own.len(), 1);
        for other in ["parola değiştir", "parolamı değiştir", "password değiştir"] {
            assert_eq!(index.find(other), own, "{other}");
        }
        assert_eq!(found(&index, "bul"), [1], "findmnt aramak demek değildir");
        assert_eq!(found(&index, "find"), [1, 2], "ama adı öyle başlar");
    }

    #[test]
    fn the_records_that_hold_most_words_are_kept() {
        let index = index([
            Texts::new(["a"]).phrases(["disk dolu"]),
            Texts::new(["b"]).phrases(["disk"]),
        ]);
        assert_eq!(index.find("disk dolu eyvah"), index.find("disk dolu"));
        assert_eq!(found(&index, "disk dolu"), [0]);
        assert_eq!(found(&index, "eyvah"), [0; 0]);
        assert_eq!(found(&index, ""), [0; 0]);
    }

    #[test]
    fn a_word_that_fits_everything_does_not_exclude() {
        let index = index([
            Texts::new(["a"]).brief("Diski açar"),
            Texts::new(["b"]).brief("Resmi terminalde gösterir"),
            Texts::new(["c"]).phrases(["resim aç"]),
            Texts::new(["acme"]),
        ]);
        assert_eq!(found(&index, "resim aç"), [2, 1]);
        assert_eq!(found(&index, "aç"), [3, 2], "tek başına aranır");
    }

    #[test]
    fn near_meanings_help_when_more_than_one_word_is_typed() {
        let index = index([
            Texts::new(["a"]).phrases(["bilgisayarı kapat"]),
            Texts::new(["b"]).phrases(["sunucu ekle"]),
        ]);
        assert_eq!(found(&index, "sunucuyu kapat"), [0]);
        assert_eq!(found(&index, "sunucu"), [1]);
    }

    #[test]
    fn one_wrong_letter_is_understood() {
        let index = index([Texts::new(["htop"]), Texts::new(["ufw"]).brief("Güvenlik")]);
        for typo in ["hotp", "htopp", "hto", "htap", "thop"] {
            assert_eq!(found(&index, typo), [0], "{typo}");
        }
        assert_eq!(found(&index, "güvnelik"), [1]);
        assert_eq!(
            found(&index, "gvnelik"),
            [0; 0],
            "iki yanlış tahmin edilmez"
        );
        assert_eq!(found(&index, "ofw"), [0; 0], "üç harf başka bir addır");
    }

    /// Yanlışlıkla yapıştırılan sayfalarca yazı aramayı bekletmez.
    #[test]
    fn only_the_first_words_of_a_long_text_are_looked_for() {
        let text: Vec<String> = (0..500).map(|n| format!("htop{n}")).collect();
        let asked = asked_words(&text.join(" "));
        assert_eq!(asked, text[..ASKED]);
    }

    #[test]
    fn the_word_lists_are_written_plainly() {
        for lists in [[&FILLERS[..], &WEAK].concat(), SAME.concat(), LIKE.concat()] {
            let mut seen = std::collections::HashSet::new();
            for word in lists {
                assert_eq!(fold(word), word, "sade yazılmalı");
                assert!(seen.insert(word), "{word} iki kez geçiyor");
            }
        }
    }
}
