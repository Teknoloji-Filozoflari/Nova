//! Sunucu kurulumu, makine ayarları, onarım ve güvenlik kontrolü: metinleri ve
//! komutları.
//!
//! Komutlar burada yazı olarak durur. Makineye göre hangi adımların
//! çalışacağını `crate::settings` belirler.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Deserializer};

use super::Text;
use crate::machine::Family;

/// Bir satıra sığmayan işi yapan betikler.
const SCRIPTS: [(&str, &str); 3] = [
    (
        "docker-wall",
        include_str!("../../assets/content/docker-wall.sh"),
    ),
    ("site", include_str!("../../assets/content/site.sh")),
    (
        "private-net",
        include_str!("../../assets/content/private-net.sh"),
    ),
];

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    /// Yeni sunucuda sırayla yapılacaklar.
    pub setup: Vec<String>,
    /// Masaüstünde sırayla yapılacaklar.
    pub desktop: Vec<String>,
    /// Öbür sistemlerde sırayla yapılacaklar.
    pub windows: Vec<String>,
    pub mac: Vec<String>,
    pub termux: Vec<String>,
    /// Sorundan başlayan işler.
    pub repairs: Vec<String>,
    /// Güvenlik kontrolünün maddeleri.
    pub checks: Vec<String>,
    pub folders: Vec<Folder>,
    words: BTreeMap<String, Word>,
    questions: BTreeMap<Ask, Question>,
    #[serde(default)]
    zones: BTreeMap<String, String>,
    /// Seçilebilecek DNS sunucuları.
    #[serde(default)]
    pub resolvers: Vec<Resolver>,
    /// Kabukların ayar dosyasına yazılacak satırlar.
    shells: BTreeMap<String, Vec<String>>,
    /// Yanıtlanmamış yerlerde görünen örnekler; bunlarla bir şey çalışmaz.
    examples: BTreeMap<String, Text>,
    /// Nova'nın yazdığı dosyaların içindeki sözler.
    says: BTreeMap<String, Text>,
    tasks: Vec<Task>,
}

/// Aynı konudaki ayarlar.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Folder {
    pub id: String,
    pub title: Text,
    pub note: Text,
    pub tasks: Vec<String>,
    /// Öbürlerinden ayrı duran, önce bakılması gerekenler.
    #[serde(default)]
    pub apart: Vec<String>,
    /// Klasörün satırında durumu yazan işler; bilinen ilki yazılır.
    #[serde(default)]
    pub now: Vec<Now>,
}

/// Klasörün satırına yazılan durum.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Now {
    pub task: String,
    /// Klasörün yanında tek başına anlaşılmayan durumun yazısı: "Açık" yerine
    /// "güvenlik duvarı açık". Yoksa işin kendi yazısı kullanılır.
    #[serde(default)]
    pub says: BTreeMap<String, Text>,
}

impl Folder {
    /// Klasördeki bütün işler.
    pub fn all(&self) -> impl Iterator<Item = &String> {
        self.tasks.iter().chain(&self.apart)
    }
}

/// Herkese açık bir DNS sunucusu.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Resolver {
    pub name: String,
    pub note: Text,
    pub servers: Vec<String>,
}

/// Bilmeyen için: işte geçen bir sözcüğün tek satırlık anlamı.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Word {
    pub name: Text,
    pub means: Text,
}

/// İşin başlamadan önce sorduğu şey.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Ask {
    /// Açılacak hesabın adı.
    User,
    /// Var olan hesaplardan biri.
    Person,
    Zone,
    Name,
    Port,
    Service,
    /// Yedeğin yazılacağı klasör.
    Place,
    /// Yapıştırılan açık SSH anahtarı.
    Key,
    /// Yedeğin gideceği öbür makine: `hesap@adres:kapı`.
    Away,
    /// Bildirimin gideceği konu ya da adres.
    Phone,
    /// Adları çözecek sunucu: bilinen birinin adı ya da adresler.
    Dns,
    /// Yayınlanacak alan adı ve programın kapısı: `ornek.com 3000`.
    Site,
    /// Sunucuya dışarıdan ulaşılan adres ya da ad.
    Host,
    /// Özel ağa girecek cihazın adı.
    Device,
}

impl Ask {
    /// Yanıtın komutlarda yazılacağı yer.
    pub fn place(self) -> &'static str {
        match self {
            Self::User | Self::Person => "user",
            Self::Zone => "zone",
            Self::Name => "name",
            Self::Port => "port",
            Self::Service => "service",
            Self::Place => "place",
            Self::Key => "key",
            Self::Away => "away",
            Self::Phone => "phone",
            Self::Dns => "dns",
            Self::Site => "site",
            Self::Host => "host",
            Self::Device => "device",
        }
    }

    /// Geri almak için yanıt gerekmez: iş kendi dosyalarını siler. Nova
    /// yeniden açılınca yanıt unutulmuştur, geri alma unutulmaz.
    pub fn undone_alone(self) -> bool {
        matches!(self, Self::Away | Self::Phone | Self::Dns | Self::Host)
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Question {
    pub title: Text,
    pub text: Text,
    /// Yanıt olmadığında neyin yanlış olduğu.
    pub wrong: Text,
    /// Yanıt işe yarasa da söylenmesi gereken tehlike.
    pub care: Option<Text>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Risk {
    Low,
    Medium,
}

/// Bakan işin çıktısından hangi soru yanıtlanır?
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Explain {
    /// Makine neden kapandı?
    Stops,
    /// Kapıları kim açtı?
    Doors,
    /// Diskler sağlam mı?
    Disks,
    /// Hangi Docker uygulamasının yenisi çıktı?
    Images,
}

/// Bir ayar, onarım ya da kontrol.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Task {
    pub id: String,
    pub title: Text,
    pub why: Text,
    /// Aramada işi bulduran öbür sözcükler.
    pub words: String,
    #[serde(default)]
    pub minutes: u8,
    /// Yoksa iş yalnızca bakar.
    pub risk: Option<Risk>,
    pub guard: Option<Text>,
    /// Geri alma komutu yoksa ya da yetmiyorsa ne yapılacağı.
    pub undo_text: Option<Text>,
    /// Önce bitmesi gerekenler, sırayla.
    #[serde(default)]
    pub need: Vec<String>,
    pub need_why: Option<Text>,
    /// Sözlükten gösterilecek sözcük.
    pub word: Option<String>,
    /// Seni dışarıda bırakabilir: bitince girebildiğin sorulur.
    #[serde(default)]
    pub lock: bool,
    pub ask: Option<Ask>,
    /// Masaüstü uygulamalarıyla ilgili; sunucuda gösterilmez.
    #[serde(default)]
    pub desktop: bool,
    /// Kendi sayfası olan parçalar; işin kendi komutu yoktur.
    #[serde(default)]
    pub parts: Vec<String>,
    /// İşin kendi komutu yoktur; bunların hepsini birden yapar.
    #[serde(default)]
    pub sums: Vec<String>,
    /// Yapılacak bir şey yoksa gösterilmez.
    #[serde(default)]
    pub rare: bool,
    /// Klasöründeki kısa adı ve yanındaki söz: "Çöp kutusu", "boşaltınca
    /// geri gelmez".
    pub short: Option<Text>,
    pub brief: Option<Text>,
    /// Çıkan yazı nasıl okunur?
    pub read: Option<Text>,
    /// Komutların yazdıklarından Nova'nın çıkaracağı sonuç.
    pub explain: Option<Explain>,
    /// Komutların hepsi olduysa varılan sonuç.
    pub fine: Option<Text>,
    /// Buradan gidilecek düzeltmeler.
    #[serde(default)]
    pub fix: Vec<String>,
    /// Girebildiğini söyleyince başlayacak iş: kendiliğinden geri dönüşü
    /// durdurur.
    pub confirm: Option<String>,
    /// Bitmiş işi yinelemek anlamlıysa satırının adı.
    pub again: Option<Text>,
    /// Durumların metinleri. Anahtarı `settings::state` verir.
    #[serde(default)]
    pub states: BTreeMap<String, Text>,
    apt: Option<Way>,
    dnf: Option<Way>,
    pacman: Option<Way>,
    zypper: Option<Way>,
    nix: Option<Way>,
    /// Bu dört ailede aynıysa.
    each: Option<Way>,
    /// Her Linux'ta aynıysa.
    any: Option<Way>,
    /// NixOS'ta bu ayar `configuration.nix` dosyasındadır; `any` geçmez.
    #[serde(default)]
    declared: bool,
    windows: Option<Way>,
    mac: Option<Way>,
    /// Android'de Termux.
    termux: Option<Way>,
    /// Kullanıcının kendi bilgisayarında çalışacaklar; Nova yalnızca gösterir.
    pub own: Option<Own>,
}

/// İşin bir ailedeki adımları.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Way {
    #[serde(deserialize_with = "lines")]
    pub run: Vec<Line>,
    #[serde(default, deserialize_with = "lines")]
    pub undo: Vec<Line>,
    /// İşin dayandığı program; kurulu değilse iş gösterilmez.
    pub tool: Option<String>,
    /// Çıktısı bu ailede başka okunuyorsa.
    pub read: Option<Text>,
    /// Yalnızca bu ailede dikkat edilecek şey.
    pub guard: Option<Text>,
}

/// Tek adım: bir komut, yazılacak bir dosya ya da boşaltılacak bir klasör.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Line {
    pub run: Option<String>,
    /// Yazılacak dosya; içeriği `lines` ya da `script`.
    pub file: Option<String>,
    pub lines: Vec<String>,
    /// Nova'nın içindeki betiğin adı; olduğu gibi yazılır.
    pub script: Option<String>,
    /// Dosyada gizli bir şey var: yalnızca root okur, eskisi saklanmaz.
    pub private: bool,
    /// Dosyanın bütünü değil, bu sözcükle başlayan satırı değişir.
    pub swap: Option<String>,
    /// İçi boşaltılacak klasör. Nova kendisi siler; içindeki bağları izlemez.
    pub clear: Option<String>,
    /// Klasörde yalnızca bu kadar günden eskiler silinir.
    pub older: u64,
    /// Kabuğun ayar dosyasında Nova'nın bölümü.
    pub shell: Option<ShellWork>,
    /// Hepsi varsa çalışır: program adı, `/yol`, `user:ad` ya da `@işaret`.
    pub when: Vec<String>,
    /// Biri varsa çalışmaz.
    pub unless: Vec<String>,
    pub view: Option<View>,
    /// Sıfırdan başka sorun sayılmayan çıkış kodları.
    pub fine: Vec<i32>,
    /// Çıktının yalnızca bunlarla başlayan satırları gösterilir.
    pub keep: Vec<String>,
    /// Çıktıdaki Docker imajları yayın yerlerine sorulur; komutun yazdığı
    /// yerine sonuç gösterilir.
    pub registry: bool,
    /// Komut olmadıysa bunun anlamı.
    pub fail: Option<Text>,
    /// Komut bir şey yazmadıysa bunun anlamı.
    pub empty: Option<Text>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ShellWork {
    Write,
    Remove,
}

/// Komutun terminali nasıl kullandığı.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum View {
    /// Soru sorar. Yazdıkları okunana kadar ekranda kalır.
    Ask,
    /// Soru sorar ve sonunda okunacak bir şey yazar: üretilen parola.
    Read,
    /// Bütün ekranı kullanır; ondan çıkınca iş biter.
    Full,
}

/// Kullanıcının kendi bilgisayarında çalışacak komutlar.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Own {
    /// Linux ve macOS.
    pub unix: Vec<String>,
    /// PowerShell; `unix` ile aynıysa boştur.
    #[serde(default)]
    pub windows: Vec<String>,
}

/// Düz yazı da olur, tablo da: `"sudo apt update"` ya da `{ run = "…" }`.
fn lines<'de, D: Deserializer<'de>>(from: D) -> Result<Vec<Line>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Written {
        Run(String),
        Line(Box<Line>),
    }
    let written = Vec::<Written>::deserialize(from)?;
    let lines = written.into_iter().map(|written| match written {
        Written::Run(run) => Line {
            run: Some(run),
            ..Line::default()
        },
        Written::Line(line) => *line,
    });
    Ok(lines.collect())
}

impl Settings {
    pub fn tasks(&self) -> &[Task] {
        &self.tasks
    }

    pub fn task(&self, id: &str) -> Option<&Task> {
        self.tasks.iter().find(|task| task.id == id)
    }

    pub fn word(&self, id: &str) -> Option<&Word> {
        self.words.get(id)
    }

    pub fn question(&self, ask: Ask) -> Option<&Question> {
        self.questions.get(&ask)
    }

    /// Bu ailede sırayla yapılacaklar; listesi olmayanda boştur.
    pub fn steps(&self, family: Family, server: bool) -> &[String] {
        match family {
            Family::Nix | Family::Other => &[],
            Family::Mac => &self.mac,
            Family::Windows => &self.windows,
            Family::Termux => &self.termux,
            _ if server => &self.setup,
            _ => &self.desktop,
        }
    }

    /// Saat dilimleri ve onları bulduran ülke ve şehir adları, virgülle.
    pub fn zones(&self) -> impl Iterator<Item = (&str, &str)> {
        let zones = self.zones.iter();
        zones.map(|(zone, names)| (zone.as_str(), names.as_str()))
    }

    /// Nova'nın yazdığı dosyaya girecek söz.
    pub fn says(&self, name: &str) -> Option<&Text> {
        self.says.get(name)
    }

    /// Dosyaya yazılacak betiğin satırları. Açıklamaları Nova'yı geliştirene
    /// yazılmıştır, kullanıcının makinesine gitmez.
    pub fn script(&self, name: &str) -> Option<Vec<&'static str>> {
        let (_, text) = SCRIPTS.iter().find(|(id, _)| *id == name)?;
        let said = |line: &&str| !line.trim().is_empty() && !line.trim().starts_with('#');
        Some(text.lines().filter(said).collect())
    }

    /// Bu kabuğun ayar dosyasına yazılacak satırlar.
    pub fn shell(&self, id: &str) -> &[String] {
        self.shells.get(id).map_or(&[], Vec::as_slice)
    }

    pub fn example(&self, place: &str) -> Option<&Text> {
        self.examples.get(place)
    }

    /// İşlerin dayandığı ve adımların koşullarında adı geçen programlar ve
    /// yollar.
    pub fn conditions(&self) -> BTreeSet<&str> {
        let ways = || self.tasks.iter().flat_map(Task::ways);
        let lines = ways().flat_map(|way| way.run.iter().chain(&way.undo));
        lines
            .flat_map(|line| line.when.iter().chain(&line.unless))
            .chain(ways().filter_map(|way| way.tool.as_ref()))
            .map(String::as_str)
            .filter(|name| !name.starts_with('@') && !name.starts_with("user:"))
            .collect()
    }
}

impl Task {
    /// Hiçbir şeyi değiştirmeyen iş.
    pub fn looks_only(&self) -> bool {
        self.risk.is_none()
    }

    /// İşin bu ailedeki adımları; o ailede yapılamıyorsa yoktur.
    pub fn way(&self, family: Family) -> Option<&Way> {
        let own = match family {
            Family::Apt => self.apt.as_ref().or(self.each.as_ref()),
            Family::Dnf => self.dnf.as_ref().or(self.each.as_ref()),
            Family::Pacman => self.pacman.as_ref().or(self.each.as_ref()),
            Family::Zypper => self.zypper.as_ref().or(self.each.as_ref()),
            Family::Nix if self.declared => return None,
            Family::Nix => self.nix.as_ref(),
            Family::Other => None,
            Family::Mac => return self.mac.as_ref(),
            Family::Windows => return self.windows.as_ref(),
            Family::Termux => return self.termux.as_ref(),
        };
        own.or(self.any.as_ref())
    }

    /// Çıkan yazı bu ailede nasıl okunur?
    pub fn read(&self, family: Family) -> Option<&Text> {
        let own = self.way(family).and_then(|way| way.read.as_ref());
        own.or(self.read.as_ref())
    }

    /// Yapmadan önce bilinmesi gereken.
    pub fn guard(&self, family: Family) -> Option<&Text> {
        let own = self.way(family).and_then(|way| way.guard.as_ref());
        own.or(self.guard.as_ref())
    }

    fn ways(&self) -> impl Iterator<Item = &Way> {
        let linux = [
            &self.apt,
            &self.dnf,
            &self.pacman,
            &self.zypper,
            &self.nix,
            &self.each,
            &self.any,
        ];
        let others = [&self.windows, &self.mac, &self.termux];
        linux.into_iter().chain(others).flatten()
    }

    /// Durumun metni.
    pub fn state(&self, key: &str) -> Option<&Text> {
        self.states.get(key)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command_line::split;
    use crate::content::settings;
    use crate::settings::answer::checked;

    /// Adımlarda ve metinlerde doldurulan yerler.
    const PLACES: &[&str] = &[
        "user",
        "me",
        "group",
        "port",
        "disk",
        "ssh_port",
        "service",
        "zone",
        "name",
        "place",
        "address",
        "ssh",
        "n",
        "s",
        "size",
        "app",
        "names",
        "home",
        "temp",
        "local",
        "unused",
        "now",
        "next",
        "release",
        "fedora",
        "suite",
        "sources",
        "codename",
        "next_codename",
        "place_unit",
        "away_user",
        "away_host",
        "away_port",
        "phone",
        "machine",
        "user_home",
        "failed",
        "swap_mb",
        "swap_size",
        "dns",
        "dns_servers",
        "dns_comma",
        "dns_space",
        "network",
        "site_host",
        "site_port",
        "host",
        "device",
        "first_device",
    ];

    fn all_lines(task: &Task) -> Vec<&Line> {
        let ways = task.ways();
        ways.flat_map(|way| way.run.iter().chain(&way.undo))
            .collect()
    }

    fn texts(task: &Task) -> Vec<(String, &Text)> {
        let id = &task.id;
        let mut texts = vec![
            (format!("{id} başlık"), &task.title),
            (format!("{id} neden"), &task.why),
        ];
        let more = [
            ("dikkat", &task.guard),
            ("geri alma", &task.undo_text),
            ("önce neden", &task.need_why),
            ("okuma", &task.read),
            ("sonuç", &task.fine),
            ("yineleme", &task.again),
        ];
        for way in task.ways() {
            texts.extend(way.read.iter().map(|text| (format!("{id} okuma"), text)));
            texts.extend(way.guard.iter().map(|text| (format!("{id} dikkat"), text)));
        }
        for (what, text) in more {
            texts.extend(text.iter().map(|text| (format!("{id} {what}"), text)));
        }
        for (key, text) in &task.states {
            texts.push((format!("{id} durum {key}"), text));
        }
        for line in all_lines(task) {
            for text in line.fail.iter().chain(&line.empty) {
                texts.push((format!("{id} adım"), text));
            }
        }
        texts
    }

    /// Süslü ayraç içindeki adlar: "{user}" → "user". `{{.Names}}` sayılmaz.
    fn places(text: &str) -> Vec<String> {
        let mut found = Vec::new();
        for part in text.split('{').skip(1) {
            if let Some((name, _)) = part.split_once('}') {
                let plain = |letter: char| letter.is_ascii_lowercase() || letter == '_';
                if !name.is_empty() && name.chars().all(plain) {
                    found.push(name.to_string());
                }
            }
        }
        found
    }

    #[test]
    fn every_list_is_there() {
        let settings = settings();
        assert_eq!(settings.setup.len(), 11);
        assert_eq!(settings.checks.len(), 11);
        assert_eq!(settings.repairs.len(), 13);
        assert_eq!(settings.folders.len(), 10);
        assert!(settings.desktop.len() >= 4);
        let ids: BTreeSet<&str> = settings.tasks().iter().map(|t| t.id.as_str()).collect();
        assert_eq!(ids.len(), settings.tasks().len(), "aynı kimlik iki kez");
    }

    #[test]
    fn every_name_leads_to_something() {
        let settings = settings();
        let lists = [
            ("setup", &settings.setup),
            ("desktop", &settings.desktop),
            ("repairs", &settings.repairs),
            ("checks", &settings.checks),
            ("windows", &settings.windows),
            ("mac", &settings.mac),
            ("termux", &settings.termux),
        ];
        let folders = settings.folders.iter();
        let folders = folders.flat_map(|f| [&f.tasks, &f.apart].map(|list| (f.id.as_str(), list)));
        let inside = settings
            .tasks()
            .iter()
            .flat_map(|t| [&t.need, &t.parts, &t.fix, &t.sums].map(|list| (t.id.as_str(), list)));
        for (from, list) in lists.into_iter().chain(folders).chain(inside) {
            for id in list {
                assert!(settings.task(id).is_some(), "{from}: {id} yok");
            }
        }
        for now in settings.folders.iter().flat_map(|folder| &folder.now) {
            let task = settings.task(&now.task).expect(&now.task);
            for state in now.says.keys() {
                assert!(task.states.contains_key(state), "{}: {state}", now.task);
            }
        }
        for task in settings.tasks() {
            if let Some(word) = &task.word {
                assert!(settings.word(word).is_some(), "{}: {word} yok", task.id);
            }
            if let Some(id) = &task.confirm {
                let confirm = settings.task(id).expect(id);
                assert!(task.lock && !confirm.lock, "{}: {id}", task.id);
            }
            if let Some(ask) = task.ask {
                assert!(settings.question(ask).is_some(), "{}: {ask:?}", task.id);
            }
            let listed = settings
                .folders
                .iter()
                .flat_map(Folder::all)
                .chain(lists.iter().flat_map(|(_, list)| *list))
                .chain(settings.tasks().iter().flat_map(|task| &task.parts))
                // Yalnızca başka bir işin istediği araç.
                .chain(settings.tasks().iter().flat_map(|task| &task.need));
            assert!(
                listed.into_iter().any(|id| *id == task.id),
                "{}: hiçbir listede yok",
                task.id
            );
        }
    }

    #[test]
    fn texts_are_short_and_in_two_languages() {
        let settings = settings();
        let short = |what: &str, text: &Text, most: usize| {
            for lang in ["tr", "en"] {
                let own = if lang == "tr" { &text.tr } else { &text.en };
                let words = own.as_deref().unwrap_or_default();
                assert!(!words.trim().is_empty(), "{what}: {lang} yok");
                let count = words.chars().count();
                assert!(count <= most, "{what}: {lang} {count} harf: {words}");
                assert!(!words.contains('\''), "{what}: düz kesme işareti: {words}");
                for place in places(words) {
                    assert!(PLACES.contains(&place.as_str()), "{what}: {place}");
                }
            }
        };
        let ends = |what: &str, text: &Text, closed: bool| {
            for words in [&text.tr, &text.en].into_iter().flatten() {
                let end = words.ends_with(['.', '?', '!']);
                assert_eq!(end, closed, "{what}: {words}");
            }
        };
        for task in settings.tasks() {
            for (what, text) in texts(task) {
                short(&what, text, 170);
            }
            short(&task.id, &task.title, 34);
            for (key, text) in &task.states {
                short(&format!("{} {key}", task.id), text, 38);
                ends(&format!("{} {key}", task.id), text, false);
            }
            ends(&task.id, &task.why, true);
            for text in [&task.guard, &task.undo_text, &task.read, &task.fine]
                .into_iter()
                .flatten()
                .chain(
                    task.ways()
                        .flat_map(|way| way.read.iter().chain(&way.guard)),
                )
            {
                ends(&task.id, text, true);
            }
            for text in [&task.need_why, &task.again].into_iter().flatten() {
                ends(&task.id, text, false);
            }
        }
        for folder in &settings.folders {
            short(&folder.id, &folder.title, 34);
            short(&folder.id, &folder.note, 46);
        }
        for word in settings.words.values() {
            short("sözlük", &word.name, 12);
            short("sözlük", &word.means, 60);
        }
        for resolver in &settings.resolvers {
            short("DNS", &resolver.note, 46);
        }
        for question in settings.questions.values() {
            short("soru", &question.title, 46);
            short("soru", &question.text, 170);
            short("soru", &question.wrong, 140);
            if let Some(care) = &question.care {
                short("soru", care, 140);
                ends("soru", care, true);
            }
        }
        for ask in [Ask::Key, Ask::Place, Ask::Phone] {
            let question = settings.question(ask).unwrap();
            assert!(question.care.is_some(), "{ask:?}: tehlikesi söylenmiyor");
        }
    }

    /// Saat dilimlerinin adları İngilizcedir; kendi dilinde yazan da bulsun.
    #[test]
    fn cities_are_found_by_their_own_names() {
        let zones: BTreeMap<&str, &str> = settings().zones().collect();
        for (zone, names) in &zones {
            let mut seen = BTreeSet::new();
            assert_eq!(checked(Ask::Zone, zone).as_deref(), Ok(*zone));
            for name in names.split(", ") {
                assert_eq!(name, name.trim().to_lowercase(), "{zone}");
                assert!(!name.is_empty() && !name.contains(','), "{zone}: {name}");
                assert!(seen.insert(name), "{zone}: {name} iki kez");
            }
        }
        for (name, zone) in [
            ("ankara", "Europe/Istanbul"),
            ("almanya", "Europe/Berlin"),
            ("londra", "Europe/London"),
            ("москва", "Europe/Moscow"),
            ("bakı", "Asia/Baku"),
            ("toshkent", "Asia/Tashkent"),
            ("астана", "Asia/Almaty"),
            ("aşgabat", "Asia/Ashgabat"),
        ] {
            let names = zones.get(zone).copied().unwrap_or_default();
            assert!(names.split(", ").any(|known| known == name), "{name}");
        }
    }

    /// Aratan sözler virgülle ayrılır: "yeniden başlat" yazanı da bulsun,
    /// tek başına "yeniden" yazana çıkmasın.
    #[test]
    fn search_words_are_written_as_people_type_them() {
        for task in settings().tasks() {
            let mut seen = BTreeSet::new();
            for said in task.words.split(", ") {
                assert_eq!(said, said.trim().to_lowercase(), "{}: {said:?}", task.id);
                let count = said.split_whitespace().count();
                assert!((1..=4).contains(&count), "{}: {said:?}", task.id);
                assert!(!said.contains(','), "{}: {said:?}", task.id);
                assert!(seen.insert(said), "{}: {said} iki kez", task.id);
            }
        }
    }

    #[test]
    fn commands_are_plain_programs() {
        for task in settings().tasks() {
            for line in all_lines(task) {
                let kinds = [&line.run, &line.file, &line.clear];
                assert_eq!(
                    kinds.into_iter().flatten().count() + usize::from(line.shell.is_some()),
                    1,
                    "{}: adım tek bir iş yapar",
                    task.id
                );
                for (path, place) in line
                    .clear
                    .iter()
                    .flat_map(|path| places(path).into_iter().map(move |place| (path, place)))
                {
                    // Kişinin klasöründen yalnızca cargo'nun indirdikleri gider.
                    let cargo = path.starts_with(r"{home}\.cargo\registry\");
                    let known = ["temp", "local"].contains(&place.as_str());
                    assert!(known || cargo, "{}: {path}", task.id);
                }
                let written = !line.lines.is_empty() || line.script.is_some();
                assert_eq!(line.file.is_some(), written, "{}", task.id);
                if let Some(name) = &line.script {
                    assert!(settings().script(name).is_some(), "{}: {name}", task.id);
                    assert!(line.lines.is_empty(), "{}", task.id);
                }
                for place in line.lines.iter().flat_map(|line| places(line)) {
                    assert!(PLACES.contains(&place.as_str()), "{}: {place}", task.id);
                }
                let Some(run) = &line.run else { continue };
                let words = split(run).unwrap_or_else(|sign| panic!("{run}: {sign}"));
                let program = match words[0].as_str() {
                    "sudo" => &words[1],
                    first => first,
                };
                // Kendi uygulamalarımızın kurucusu, indirilen depodan ve
                // kendi klasöründe çalışır.
                let own = |word: &String| {
                    let word = word.strip_prefix("--chdir=").unwrap_or(word);
                    word.starts_with("/opt/") && task.id.starts_with("server-")
                };
                // Ya da Nova'nın koyduğu, içeriği görünen betik.
                let placed = |word: &String| {
                    let ways = settings().tasks().iter().flat_map(|task| &task.each);
                    let mut files = ways.flat_map(|way| &way.run);
                    files.any(|line| line.file.as_ref() == Some(word) && line.script.is_some())
                };
                let ours = ["sh", "env"].contains(&program)
                    && words.get(2).is_some_and(|word| own(word) || placed(word));
                assert!(
                    ours || !["sh", "bash", "su", "env", "curl", "wget"].contains(&program),
                    "{}: {run}",
                    task.id
                );
                for place in places(run) {
                    assert!(PLACES.contains(&place.as_str()), "{run}: {place}");
                }
                // Soru sorabilen paket komutları arka planda takılmamalı.
                let asks = ["install", "upgrade", "autoremove", "remove", "distro-sync"];
                if ["apt", "dnf"].contains(&program)
                    && words.iter().any(|w| asks.contains(&w.as_str()))
                {
                    let sure = words.iter().any(|word| word == "-y");
                    assert!(sure || line.view.is_some(), "{}: {run} -y ister", task.id);
                }
                if program == "pacman" {
                    let looks = |word: &String| ["-Qu", "-Dk"].contains(&word.as_str());
                    let sure = |word: &String| word == "--noconfirm";
                    let quiet = words.iter().any(|word| looks(word) || sure(word));
                    assert!(quiet, "{}: {run} --noconfirm ister", task.id);
                }
            }
        }
    }

    /// Bölümün sonu, satırların arasında ya da metnin kapanışında aranır.
    #[test]
    fn shell_lines_can_be_written_and_pasted() {
        assert_eq!(settings().shells.len(), 4);
        for (shell, lines) in &settings().shells {
            assert!(lines.len() > 5, "{shell}");
            for line in lines {
                assert!(
                    line.is_ascii() && !line.trim().is_empty(),
                    "{shell}: {line}"
                );
                let ends = line.contains("nova >>>")
                    || line.contains("nova <<<")
                    || line == "EOF"
                    || line.starts_with("'@");
                assert!(!ends, "{shell}: {line}");
            }
        }
    }

    /// Hepsini birden yapan iş, tek başına da yapılabilen ve geri dönüşü olan
    /// işlerden oluşur; "önce bir bak" dediklerimiz arasında olmaz.
    #[test]
    fn cleaning_everything_leaves_out_what_does_not_come_back() {
        let settings = settings();
        let folder = settings.folders.iter().find(|f| f.id == "space").unwrap();
        let all = settings.task("clean-all").unwrap();
        assert!(all.ways().next().is_none() && all.risk == Some(Risk::Low));
        for id in &all.sums {
            let part = settings.task(id).unwrap();
            assert!(folder.tasks.contains(id), "{id}: tek tek de yapılabilmeli");
            assert_eq!(part.risk, Some(Risk::Low), "{id}");
            assert!(
                part.sums.is_empty() && part.ask.is_none() && !part.lock,
                "{id}"
            );
            assert!(part.ways().all(|way| way.undo.is_empty()), "{id}");
        }
        for id in ["trash", "docker-unused"] {
            assert!(folder.apart.contains(&id.to_string()), "{id}");
            assert!(
                settings.task(id).unwrap().guard.is_some(),
                "{id}: uyarısı yok"
            );
        }
    }

    /// Kullanıcının kendi dosyalarına giden bir silme komutu yazılamaz.
    #[test]
    fn deleting_goes_only_to_known_places() {
        const PLACES: [&str; 10] = [
            "{home}/.cargo/registry/cache",
            "{home}/.cargo/registry/src",
            "{home}/.npm/_cacache",
            "{home}/.cache/pip",
            "{home}/Library/Caches/pip",
            "{home}/.cache/thumbnails",
            "{home}/.local/share/Trash/files",
            "{home}/.local/share/Trash/info",
            "{home}/Library/Developer/Xcode/DerivedData",
            "/var/lib/apt/lists/partial",
        ];
        for task in settings().tasks() {
            for line in all_lines(task) {
                let words = split(line.run.as_deref().unwrap_or_default()).unwrap();
                let Some(at) = words.iter().position(|word| word == "rm") else {
                    continue;
                };
                let paths = words[at + 1..].iter().filter(|word| !word.starts_with('-'));
                for path in paths {
                    let ours = ["/etc/", "/opt/", "/swap.nova/"];
                    let ours = ours.iter().any(|start| path.starts_with(start));
                    assert!(
                        ours || PLACES.contains(&path.as_str()),
                        "{}: {path}",
                        task.id
                    );
                }
            }
        }
    }

    /// Durumu okunamayan işin sonunda ne olduğunu kendi cümlesi söyler.
    #[test]
    fn a_change_without_a_state_says_what_happened() {
        for task in settings().tasks() {
            let changes = !task.looks_only() && task.own.is_none() && task.parts.is_empty();
            if changes && task.states.is_empty() {
                assert!(task.fine.is_some(), "{}", task.id);
            }
        }
    }

    #[test]
    fn a_change_says_how_to_take_it_back() {
        for task in settings().tasks() {
            if task.looks_only() {
                let undo = task.ways().any(|way| !way.undo.is_empty());
                assert!(!undo && task.undo_text.is_none(), "{}", task.id);
                assert!(!task.lock, "{}", task.id);
                let read = task.read.is_some() || task.ways().all(|way| way.read.is_some());
                assert!(read, "{}: çıktısı nasıl okunur?", task.id);
                continue;
            }
            assert!(task.minutes > 0, "{}: süresi yok", task.id);
            for way in task.ways() {
                assert!(
                    !way.undo.is_empty() || task.undo_text.is_some(),
                    "{}: nasıl geri alınır?",
                    task.id
                );
            }
        }
    }

    /// Kurucunun ürettiği parola bir daha gösterilmez; okunmadan kapanmamalı.
    #[test]
    fn a_new_password_stays_on_the_screen() {
        for id in ["server-dilhane", "server-izlek", "server-sahife"] {
            let task = settings().task(id).unwrap();
            assert_eq!(task.need, ["docker"], "{id}");
            for way in task.ways() {
                let mut lines = way.run.iter();
                let installs = |line: &&Line| line.run.as_ref().unwrap().ends_with("Sunucu-Kur.sh");
                assert_eq!(lines.find(installs).unwrap().view, Some(View::Read), "{id}");
            }
        }
    }

    #[test]
    fn only_ssh_and_the_firewall_can_lock_you_out() {
        let locks: Vec<&str> = settings()
            .tasks()
            .iter()
            .filter(|task| task.lock)
            .map(|task| task.id.as_str())
            .collect();
        assert_eq!(
            locks,
            ["ssh-password", "ssh-second", "firewall", "ssh-private"]
        );
        for id in locks {
            let task = settings().task(id).unwrap();
            assert!(task.guard.is_some(), "{id}");
            for way in task.ways() {
                assert!(!way.undo.is_empty(), "{id}: geri alınamıyor");
            }
        }
    }

    #[test]
    fn the_setup_works_where_the_package_manager_is_known() {
        let settings = settings();
        for id in settings.setup.iter().chain(&settings.desktop) {
            let task = settings.task(id).unwrap();
            for family in [Family::Apt, Family::Dnf, Family::Zypper] {
                assert!(
                    task.way(family).is_some() || task.own.is_some() || !task.parts.is_empty(),
                    "{id}: {family:?} ailesinde yapılamıyor"
                );
            }
        }
        // Arch otomatik güncellemeyi önermez.
        for id in ["user", "admin"] {
            let task = settings.task(id).unwrap();
            assert!(task.way(Family::Pacman).is_some(), "{id}");
        }
        let missing = |id: &&String| settings.task(id).unwrap().way(Family::Pacman).is_none();
        let missing: Vec<&String> = settings.setup.iter().filter(missing).collect();
        // Anahtarı kendi bilgisayarından gönderirsin, saat iki işten oluşur.
        assert_eq!(missing, ["ssh-key", "auto-update", "clock"]);
        for id in ["docker", "server-dilhane", "server-izlek", "server-sahife"] {
            let task = settings.task(id).unwrap();
            assert!(task.way(Family::Pacman).is_some(), "{id}");
        }
        for id in ["update", "user", "ssh-password", "firewall"] {
            assert!(
                settings.task(id).unwrap().way(Family::Other).is_none(),
                "{id}"
            );
        }
        for id in ["disk", "failed-services", "zone"] {
            assert!(
                settings.task(id).unwrap().way(Family::Other).is_some(),
                "{id}"
            );
        }
    }

    /// NixOS ayarlarını kendi dosyasından okur; komutla değişen ayar ya hata
    /// verir ya da bir sonraki güncellemede geri döner.
    #[test]
    fn nixos_is_not_changed_behind_its_file() {
        let has = |id| settings().task(id).unwrap().way(Family::Nix).is_some();
        for id in [
            "zone",
            "name",
            "trim",
            "start-service",
            "wrong-time",
            "firewall",
            "user",
            "package-cache",
        ] {
            assert!(!has(id), "{id}");
        }
        for id in [
            "update",
            "nix-config",
            "old-systems",
            "unused-packages",
            "ports",
            "restart-service",
            "disk",
        ] {
            assert!(has(id), "{id}");
        }
        for task in settings().tasks() {
            let Some(way) = task.way(Family::Nix) else {
                continue;
            };
            for line in way.run.iter().chain(&way.undo) {
                let run = line.run.as_deref().unwrap_or_default();
                let fixed = ["systemctl enable", "timedatectl set", "hostnamectl"];
                assert!(!fixed.iter().any(|word| run.contains(word)), "{run}");
                assert!(line.file.is_none(), "{}", task.id);
            }
        }
    }

    const OTHERS: [Family; 3] = [Family::Mac, Family::Windows, Family::Termux];

    fn here(family: Family) -> impl Iterator<Item = (&'static Task, &'static Way)> {
        let tasks = settings().tasks().iter();
        tasks.filter_map(move |task| Some((task, task.way(family)?)))
    }

    #[test]
    fn what_every_linux_shares_stays_on_linux() {
        for task in settings().tasks() {
            for family in OTHERS {
                let own = match family {
                    Family::Mac => &task.mac,
                    Family::Windows => &task.windows,
                    _ => &task.termux,
                };
                assert_eq!(task.way(family).is_some(), own.is_some(), "{}", task.id);
            }
        }
    }

    /// Öbür sistemlerin her birinde ayar da onarım da vardır.
    #[test]
    fn the_other_systems_are_not_empty() {
        let settings = settings();
        for family in OTHERS {
            let has = |ids: &[String]| {
                let tasks = ids.iter().filter_map(|id| settings.task(id));
                tasks.filter(|task| task.way(family).is_some()).count()
            };
            let folders = settings.folders.iter();
            let folders = folders.filter(|folder| has(&folder.tasks) > 0).count();
            assert!(folders >= 3, "{family:?}: {folders} konu");
            assert!(has(&settings.repairs) >= 2, "{family:?}");
            let steps = settings.steps(family, true);
            assert!(steps.len() >= 3, "{family:?}: {steps:?}");
            assert_eq!(has(steps), steps.len(), "{family:?}: {steps:?}");
            assert_eq!(steps, settings.steps(family, false));
        }
        assert_eq!(settings.steps(Family::Apt, true), &settings.setup[..]);
        assert_eq!(settings.steps(Family::Dnf, false), &settings.desktop[..]);
        assert_eq!(settings.steps(Family::Zypper, true), &settings.setup[..]);
        assert!(settings.steps(Family::Other, true).is_empty());
    }

    /// Listenin bir adımı bitti mi, anlaşılabilmelidir.
    #[test]
    fn every_step_of_a_list_has_a_state() {
        for family in OTHERS {
            for id in settings().steps(family, false) {
                let task = settings().task(id).unwrap();
                assert!(!task.states.is_empty(), "{family:?}: {id}");
            }
        }
    }

    #[test]
    fn no_system_gets_the_commands_of_another() {
        let foreign = |family| match family {
            Family::Windows => ["apt", "brew", "pkg", "systemctl", "defaults"].as_slice(),
            Family::Mac => &["apt", "pkg", "systemctl", "reg", "winget"],
            _ => &["sudo", "brew", "systemctl", "reg", "winget"],
        };
        for family in OTHERS {
            for (task, way) in here(family) {
                for line in way.run.iter().chain(&way.undo) {
                    let run = line.run.as_deref().unwrap_or_default();
                    let words = split(run).unwrap();
                    let found = words.iter().find(|w| foreign(family).contains(&w.as_str()));
                    assert_eq!(found, None, "{family:?} {}: {run}", task.id);
                    assert!(line.file.is_none(), "{}", task.id);
                }
            }
        }
    }

    /// Windows PowerShell'de `sc` başka bir komuttur; kopyalanan komut orada
    /// da aynı işi yapmalıdır. PowerShell'e yanıt yazılmaz: metni o yorumlar.
    #[test]
    fn windows_commands_mean_the_same_in_powershell() {
        for (task, way) in here(Family::Windows) {
            for line in way.run.iter().chain(&way.undo) {
                let Some(run) = line.run.as_deref() else {
                    continue;
                };
                let words = split(run).unwrap();
                let at = usize::from(words[0] == "sudo");
                assert_ne!(words[at], "sc", "{}: {run}", task.id);
                if words[at] == "powershell" {
                    assert_eq!(words[at + 1..at + 3], ["-NoProfile", "-Command"], "{run}");
                    // DNS adresleri yazı değil, okunup yeniden yazılmış IP'dir.
                    let mut answers = places(run).into_iter();
                    assert!(answers.all(|place| place == "dns_comma"), "{run}");
                }
                // Yol, Linux'ta yazılan örnekte de eksiksiz kalmalıdır.
                assert_eq!(
                    run.matches('\\').count(),
                    words.join(" ").matches('\\').count(),
                    "{run}"
                );
            }
        }
    }

    /// Aynı işin çıktısı her sistemde başka okunur.
    #[test]
    fn what_is_read_belongs_to_the_system() {
        for family in OTHERS {
            for (task, way) in here(family).filter(|(task, _)| task.looks_only()) {
                let own = way.read.is_some() || task.any.is_none();
                assert!(own, "{family:?}: {} çıktısı nasıl okunur?", task.id);
                assert!(task.read(family).is_some(), "{}", task.id);
            }
        }
        let ports = settings().task("ports").unwrap();
        assert_ne!(ports.read(Family::Windows), ports.read(Family::Apt));
        assert_eq!(ports.read(Family::Apt), ports.read.as_ref());
    }

    #[test]
    fn a_line_can_be_plain_text_or_a_table() {
        #[derive(Deserialize)]
        struct Sample {
            way: Way,
        }
        let sample: Sample = toml::from_str(
            "[way]\nrun = [\"sudo apt update\", { run = \"passwd\", view = \"ask\" }]",
        )
        .unwrap();
        assert_eq!(sample.way.run[0].run.as_deref(), Some("sudo apt update"));
        assert_eq!(sample.way.run[0].view, None);
        assert_eq!(sample.way.run[1].view, Some(View::Ask));
        assert!(sample.way.undo.is_empty());
        let wrong = "[way]\nrun = [{ rum = \"passwd\" }]";
        assert!(toml::from_str::<Sample>(wrong).is_err());
    }
}
