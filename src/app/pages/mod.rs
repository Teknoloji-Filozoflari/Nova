//! Sayfa görünümü: her sayfa bir başlık, isteğe bağlı bir metin ve
//! seçilebilen satırlardan oluşur.
//!
//! [`App::page`] uygulama durumundan o anki sayfayı kurar; `ui::pages` çizer.
//! Sayfalar durum tutmaz: kurulum bitince, tema değişince ya da başka bir
//! sistem seçilince bir sonraki çizimde kendiliğinden doğru görünür.

mod answer;
mod apps;
mod changes;
mod columns;
mod commands;
mod desktop;
mod drill;
mod exercise;
mod explain;
mod folder;
mod home;
mod input;
mod learn;
mod move_apps;
pub mod nav;
mod nova;
mod own_tool;
mod repair;
mod rights;
mod search;
mod setting;
mod setting_work;
mod setup;
mod startup;
mod store;
mod topic;
mod updates;
mod work;

pub use columns::{Columns, SideList};
pub(super) use drill::reach;
pub use drill::{OpenDrill, Reach};
pub use exercise::{Deed, Exercise};
pub use folder::Folders;
pub(super) use move_apps::Moving;
pub use nav::{Nav, PageId};
pub use own_tool::{Draft, Own};
pub use search::Finder;
pub use store::Ways;
pub use topic::Parts;
pub use updates::AppUpdate;

use super::work::Goal;
use super::App;
use crate::i18n::{Language, Msg};
use crate::machine::{Role, System};
use crate::ui::UiTheme;
pub use explain::Found;
use std::path::PathBuf;

/// Hangi arayüz çiziliyor?
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum View {
    /// Panelli eski ekran.
    #[default]
    Classic,
    /// Sayfa görünümü.
    Pages,
}

/// Bir yazının anlamı; rengini tema verir.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tone {
    #[default]
    Text,
    Dim,
    Bright,
    Accent,
    Good,
    Warn,
    Code,
}

/// Satır başındaki işaret.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    Done,
    Warn,
    Number(usize),
    /// Bekletilmemesi gereken adımın sırası.
    Urgent(usize),
}

/// Bir satırın türü. Arama sonuçları buna göre gruplanır.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    Setting,
    App,
    Command,
    Topic,
    Nova,
    /// Başka sistemin komutları.
    Other,
}

/// Metin parçası; satırlara ekran genişliğine göre `ui` böler.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Block {
    Title(String),
    Para(String, Tone),
    /// "şimdi     Kurulu" gibi bir bilgi satırı.
    Fact {
        label: String,
        mark: Option<Mark>,
        value: String,
        tone: Tone,
    },
    /// Değeri renkli parçalardan oluşan bilgi satırı.
    Colored {
        label: String,
        parts: Parts,
    },
    /// Çalışacak komut.
    Command(String),
    /// Tamamlanmış komut.
    Done(String),
    /// Olmayan komut.
    Failed(String),
    /// Yazılacak dosya.
    File(String),
    /// İçi boşaltılacak klasör.
    Sweep(String),
    /// İşin sonucu; ikinci değer iyi mi?
    Outcome(String, bool),
    /// Bakmak için çalıştırılan komutun yazdığı satır. Sütunları bozulmaz,
    /// sığmayan satır bölünür.
    Output(String),
    /// İki sütunlu liste satırı.
    Pair {
        mark: Option<Mark>,
        name: String,
        note: String,
        tone: Tone,
    },
    /// Olduğu gibi yazılır, sarılmaz (komut çıktısı).
    Raw(String, Tone),
    /// Renkli parçalardan oluşan paragraf; `lead` ilk satırın başında durur
    /// ("• "), öbür satırlar altına hizalanır.
    Rich {
        lead: String,
        parts: Parts,
    },
    Table {
        head: Vec<String>,
        rows: Vec<Vec<Parts>>,
    },
    Gap,
}

/// Uygulama listesiyle yapılacak iş.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ListDeed {
    /// Kurulu uygulamaları dosyaya yaz.
    Save,
    /// Dosyadaki uygulamaları bekleyenlere ekle.
    Take(std::path::PathBuf),
    /// Bekleyenleri unut.
    Drop,
}

/// Bir satırda Enter'a basınca olan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    Open(PageId),
    /// Ana ekrana dön.
    Home,
    /// Bir önceki sayfaya dön.
    Back,
    /// Uygulamanın açıldığı listeye dön.
    List,
    /// Satırları panoya kopyala.
    Copy(Vec<String>),
    /// Uygulamayı aç; `way`, birden çok açılışı olan aracın kaçıncısı.
    Launch {
        id: String,
        way: Option<usize>,
    },
    /// Uygulamayı listenin başında tut ya da tutma.
    Pin(String),
    /// Yenisi çıkan uygulamaları yeniden ara.
    LookForUpdates,
    /// Kur, güncelle ya da kaldır.
    Start {
        goal: Goal,
        ids: Vec<String>,
    },
    /// Açılışta başlayanı kapat ya da aç.
    Switch(String),
    /// Sistemin kendi açılış ayarlarını aç.
    StartupSettings,
    /// Adresi tarayıcıda aç.
    Visit(String),
    /// Süren işi durdur.
    Stop,
    /// Kurulumun bu adımını atla.
    Skip(String),
    /// Atlanan adımı listeye geri al.
    Unskip(String),
    /// Kurulumun bu adımına geç.
    Step(String),
    /// Nova'yı root olarak aç.
    AsRoot,
    /// Komutun alıştırmasını aç.
    Practice(String),
    /// Açık alıştırmada bir şey yap.
    Exercise(Deed),
    /// Açık denetimli alıştırmada bir şey yap.
    Drill(Deed),
    /// Komutu kopya kâğıdına ekle ya da çıkar.
    ToggleSheet(String),
    /// Kopya kâğıdını dosyaya yaz.
    SaveSheet {
        pdf: bool,
    },
    /// Güvenlik raporunu dosyaya yaz.
    SaveReport,
    /// Taşınan uygulama listesiyle bir şey yap.
    AppList(ListDeed),
    /// Yeni görülen kapıları ve hesapları kullanıcı biliyor.
    KnowNews,
    /// Nova'nın bir ayarını değiştir.
    Set(Setting),
    /// Listeleri bu sisteme göre getir.
    View(System),
    /// Mağaza ve komut listelerinin yenisini indir.
    RenewLists,
    /// Nova'nın yenisi var mı diye bak.
    LookForNova,
    /// Bulunan yeni Nova'yı kur.
    UpdateNova,
    /// Panelli eski ekrana geç.
    OldView,
    /// Mağazada olmayan bir programı listeye ekleme adımı.
    Own(Own),
    /// Ayarın sorusuna verilen yanıt.
    Answer {
        task: String,
        value: String,
    },
    /// Kullanıcının eklediği aracı listeden çıkar.
    Forget(String),
    /// Yazı satırına bunu koy.
    Type(String),
    /// Uygulamanın açılacağı klasörü oluştur ve uygulamayı aç.
    MakeFolder {
        id: String,
        way: Option<usize>,
        folder: PathBuf,
    },
    /// Bu türden bütün arama sonuçlarını göster.
    ShowGroup(Kind),
}

/// Nova'nın bir ayarı ve yeni değeri.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Setting {
    Theme(UiTheme),
    Language(Language),
    /// Uygulamaların açılacağı terminal; `None` Nova'nın penceresi.
    Terminal(Option<String>),
    /// Uygulamaların açılacağı klasör; `None` ev klasörü.
    Folder(Option<PathBuf>),
    Role(Role),
}

/// Seçilebilen satır.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub title: String,
    pub title_tone: Tone,
    /// Adın sağındaki kısa yazı.
    pub note: String,
    pub note_tone: Tone,
    /// Kaç kayıt var?
    pub count: Option<usize>,
    /// Adla notun arasında, sağa yaslı kısa yazı: "3,2 GB".
    pub amount: Option<(String, Tone)>,
    /// Not yerine sığdığı kadar bütün ad (komut adları).
    pub names: Vec<String>,
    pub mark: Option<Mark>,
    /// Seçiliyken altta görünen açıklama.
    pub detail: Vec<Block>,
    pub action: Action,
    /// Sağ ok: bilgi sayfası.
    pub info: Option<Action>,
    /// Tuş satırında Enter'ın yaptığı.
    pub verb: Msg,
    /// Sayfa açılınca bu satır seçili gelir.
    pub start: bool,
}

/// Sayfanın bir öğesi.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Item {
    Heading(String),
    Row(Box<Row>),
}

/// Çizilmeye hazır sayfa.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Page {
    /// İstem satırındaki yer: "mağaza/sistem".
    pub path: String,
    pub title: String,
    pub subtitle: String,
    /// Satırların üstündeki metin.
    pub text: Vec<Block>,
    pub items: Vec<Item>,
    /// Tamamlanan ve toplam adım; ince çizgide görünür.
    pub progress: Option<(usize, usize)>,
    /// Satırlar numaralı mı? (işaret sütunu geniş olur)
    pub numbered: bool,
    /// Açıklama alanının yüksekliği; `None` → ekrana göre.
    pub detail_rows: Option<usize>,
    /// Metin okunan sayfa: PgUp/PgDn metni kaydırır, açıklama alanı yoktur.
    pub reading: bool,
    /// Arama sonucu sayısı.
    pub results: Option<usize>,
    /// En alttaki soluk not, uzundan kısaya; sığan ilki yazılır.
    pub foot: Vec<String>,
}

impl Row {
    pub fn new(title: impl Into<String>, action: Action) -> Self {
        Self {
            title: title.into(),
            title_tone: Tone::Text,
            note: String::new(),
            note_tone: Tone::Dim,
            count: None,
            amount: None,
            names: Vec::new(),
            mark: None,
            detail: Vec::new(),
            action,
            info: None,
            verb: Msg::PageKeyOpen,
            start: false,
        }
    }

    pub fn note(mut self, note: impl Into<String>) -> Self {
        self.note = note.into();
        self
    }

    pub fn tone(mut self, tone: Tone) -> Self {
        self.note_tone = tone;
        self
    }

    pub fn count(mut self, count: usize) -> Self {
        self.count = Some(count);
        self
    }

    pub fn amount(mut self, amount: Option<(String, Tone)>) -> Self {
        self.amount = amount;
        self
    }

    pub fn names(mut self, names: Vec<String>) -> Self {
        self.names = names;
        self
    }

    pub fn mark(mut self, mark: Option<Mark>) -> Self {
        self.mark = mark;
        self
    }

    /// Açıklamayı tek paragraf olarak verir.
    pub fn detail(mut self, text: impl Into<String>) -> Self {
        self.detail = vec![Block::Para(text.into(), Tone::Text)];
        self
    }

    pub fn blocks(mut self, detail: Vec<Block>) -> Self {
        self.detail = detail;
        self
    }

    pub fn info(mut self, action: Action) -> Self {
        self.info = Some(action);
        self
    }

    /// Sağ okun yaptığı: satırın bilgisi, yoksa açtığı sayfa. İş başlatmaz.
    pub fn onward(&self) -> Option<Action> {
        let opens = matches!(self.action, Action::Open(_));
        let page = || opens.then(|| self.action.clone());
        self.info.clone().or_else(page)
    }

    pub fn verb(mut self, verb: Msg) -> Self {
        self.verb = verb;
        self
    }
}

impl From<Row> for Item {
    fn from(row: Row) -> Self {
        Self::Row(Box::new(row))
    }
}

impl Page {
    pub fn new(path: impl Into<String>, title: impl Into<String>) -> Self {
        Self {
            path: path.into(),
            title: title.into(),
            ..Self::default()
        }
    }

    pub fn subtitle(mut self, text: impl Into<String>) -> Self {
        self.subtitle = text.into();
        self
    }

    pub fn heading(&mut self, text: impl Into<String>) {
        self.items.push(Item::Heading(text.into()));
    }

    pub fn row(&mut self, row: Row) {
        self.items.push(row.into());
    }

    /// Sayfanın kısa görünüşü: açılınca ne geleceğini gösterir.
    fn preview(&self) -> Vec<Block> {
        if !self.text.is_empty() {
            return self.text.clone();
        }
        let mut blocks = vec![Block::Title(self.title.clone())];
        if !self.subtitle.is_empty() {
            blocks.push(Block::Para(self.subtitle.clone(), Tone::Text));
        }
        blocks.push(Block::Gap);
        for (i, item) in self.items.iter().enumerate() {
            match item {
                Item::Heading(text) => {
                    if i > 0 {
                        blocks.push(Block::Gap);
                    }
                    blocks.push(Block::Para(text.clone(), Tone::Dim));
                }
                Item::Row(row) => blocks.push(Block::Pair {
                    mark: row.mark,
                    name: row.title.clone(),
                    note: match (row.count, &row.amount) {
                        (Some(count), _) => count.to_string(),
                        (_, Some((amount, _))) => amount.clone(),
                        _ => row.note.clone(),
                    },
                    tone: row.title_tone,
                }),
            }
        }
        blocks
    }

    /// Satırlarda adından başka gösterilecek bir şey var mı?
    pub fn has_previews(&self) -> bool {
        self.rows()
            .iter()
            .any(|row| !row.detail.is_empty() || matches!(row.action, Action::Open(_)))
    }

    /// Seçilebilen satırlar, ara başlıklar olmadan.
    pub fn rows(&self) -> Vec<&Row> {
        self.items
            .iter()
            .filter_map(|item| match item {
                Item::Row(row) => Some(row.as_ref()),
                Item::Heading(_) => None,
            })
            .collect()
    }
}

/// Başlığın ilk sözcüğü, yolda yazıldığı gibi: "Dosya ve Arama" → "dosya".
/// "AI" gibi kısaltmalar olduğu gibi kalır.
fn path_word(title: &str, language: &str) -> String {
    let word = title.split_whitespace().next().unwrap_or_default();
    let word = word.trim_end_matches(',');
    if word.chars().count() > 1 && word.chars().take(2).all(char::is_uppercase) {
        return word.into();
    }
    let mut lower = String::new();
    for c in word.chars() {
        match c {
            'İ' => lower.push('i'),
            'I' if matches!(language, "tr" | "az") => lower.push('ı'),
            _ => lower.extend(c.to_lowercase()),
        }
    }
    lower
}

/// `{ad}` yer tutucularını doldurur.
pub(crate) fn fill(template: &str, values: &[(&str, &str)]) -> String {
    let mut text = String::new();
    let mut rest = template;
    while let Some(start) = rest.find('{') {
        let Some(end) = rest[start..].find('}').map(|len| start + len) else {
            break;
        };
        text.push_str(&rest[..start]);
        match values
            .iter()
            .find(|(name, _)| *name == &rest[start + 1..end])
        {
            Some((_, value)) => text.push_str(value),
            None => text.push_str(&rest[start..=end]),
        }
        rest = &rest[end + 1..];
    }
    text.push_str(rest);
    text
}

impl App {
    /// Sayfa görünümüne geçer.
    pub fn show_pages(&mut self) {
        self.view = View::Pages;
        self.install_host = (self.world.host)(self.machine.system);
    }

    /// Listelerin göre seçildiği sistem.
    pub fn system(&self) -> System {
        self.nav.viewing.unwrap_or(self.machine.system)
    }

    /// Başka bir sistemin listelerine mi bakılıyor?
    pub fn is_foreign(&self) -> bool {
        self.system() != self.machine.system
    }

    /// Bakılan sistemin işi. Başka sistemde bilinmez; masaüstü sayılır.
    pub fn role(&self) -> Role {
        if self.is_foreign() {
            Role::Desktop
        } else {
            self.own_role()
        }
    }

    /// Sistemin ekranda yazan adı; bu makineninki sürümüyle.
    pub(crate) fn system_label(&self, system: System) -> String {
        if system == self.machine.system {
            self.machine.name.clone()
        } else {
            system.name().into()
        }
    }

    /// Arayüz metni.
    pub(crate) fn say(&self, key: Msg) -> &'static str {
        self.ui_lang().t(key)
    }

    /// Yer tutuculu arayüz metni.
    pub(crate) fn say_with(&self, key: Msg, values: &[(&str, &str)]) -> String {
        fill(self.say(key), values)
    }

    /// O anki sayfa.
    pub fn page(&self) -> Page {
        if self.nav.searching() {
            return self.search_page();
        }
        self.forget_programs();
        self.page_of(self.nav.current())
    }

    fn page_of(&self, page: &PageId) -> Page {
        match page {
            PageId::Home => self.home_page(),
            PageId::Help => self.help_page(),
            PageId::Apps => self.apps_page(),
            PageId::App(id) => self.app_page(id),
            PageId::Updates => self.updates_page(),
            PageId::MoveApps => self.move_apps_page(),
            PageId::Store => self.store_page(),
            PageId::StoreKind(kind) => self.store_kind_page(kind),
            PageId::StoreSuggested => self.store_suggested_page(),
            PageId::StoreTop => self.store_top_page(),
            PageId::StoreSets => self.store_sets_page(),
            PageId::StoreSet(id) => self.store_set_page(id),
            PageId::Similar(id) => self.similar_page(id),
            PageId::Desktop => self.desktop_page(),
            PageId::DesktopKind(id) => self.desktop_kind_page(id),
            PageId::DesktopApp(id) => self.desktop_app_page(id),
            PageId::Programs => self.programs_page(),
            PageId::Program(id) => self.program_page(id),
            PageId::Work => self.work_page(),
            PageId::Confirm { goal, ids } => self.confirm_page(*goal, ids),
            PageId::Commands => self.commands_page(),
            PageId::Lessons => self.lessons_page(),
            PageId::Lesson(topic) => self.lesson_page(topic),
            PageId::Drills(field) => self.drills_page(*field),
            PageId::Drill(id) => self.drill_page(id),
            PageId::Practice => self.practice_page(),
            PageId::Exercise(id) => self.exercise_page(id),
            PageId::Topics => self.topics_page(),
            PageId::Topic(id) => self.topic_page(id),
            PageId::TopicExamples(id) => self.topic_examples_page(id),
            PageId::Jobs => self.jobs_page(),
            PageId::Job(id) => self.job_page(id),
            PageId::AllCommands => self.all_commands_page(),
            PageId::CommandKind(id) => self.command_kind_page(id),
            PageId::CommandLists => self.command_lists_page(),
            PageId::CommandList(id) => self.command_list_page(id),
            PageId::Command(id) => self.command_page(id),
            PageId::CommandDetail(id) => self.command_detail_page(id),
            PageId::CheatSheet => self.cheat_sheet_page(),
            PageId::Setup => self.setup_page(),
            PageId::Checks => self.checks_page(),
            PageId::Repairs => self.repairs_page(),
            PageId::Settings => self.settings_page(),
            PageId::SettingKind(id) => self.setting_kind_page(id),
            PageId::Startup => self.startup_page(),
            PageId::StartupParts => self.startup_parts_page(),
            PageId::Changes => self.changes_page(),
            PageId::Setting(id) => self.setting_page(id),
            PageId::Answer(id) => self.answer_page(id),
            PageId::NovaTheme => self.theme_page(),
            PageId::NovaLanguage => self.language_page(),
            PageId::NovaTerminal => self.terminal_page(),
            PageId::NovaFolder => self.nova_folder_page(),
            PageId::NovaUpdate => self.nova_update_page(),
            PageId::System => self.system_page(),
            PageId::Forget(id) => self.forget_page(id),
            PageId::AddTool => self.add_tool_page(),
            PageId::OwnTool => self.own_tool_page(),
            PageId::OwnName => self.own_name_page(),
            PageId::OwnNote => self.own_note_page(),
            PageId::OwnFolder => self.own_folder_page(),
            PageId::NoFolder { id, way, folder } => self.no_folder_page(id, *way, folder),
        }
    }

    /// İstem satırında yazan yer.
    fn path_of(&self, page: &PageId) -> String {
        let store = |part: &str| format!("{}/{part}", self.say(Msg::StorePath));
        let command = |part: &str| format!("{}/{part}", self.say(Msg::CmdPath));
        let setting = |part| format!("{}/{}", self.say(Msg::SettingsPath), self.say(part));
        match page {
            PageId::Apps => self.say(Msg::AppsPath).into(),
            PageId::MoveApps => {
                format!("{}/{}", self.say(Msg::AppsPath), self.say(Msg::MovePath))
            }
            PageId::Updates => {
                format!("{}/{}", self.say(Msg::AppsPath), self.say(Msg::UpdatesPath))
            }
            PageId::AddTool
            | PageId::OwnTool
            | PageId::OwnName
            | PageId::OwnNote
            | PageId::OwnFolder => {
                format!("{}/{}", self.say(Msg::AppsPath), self.say(Msg::AddPath))
            }
            PageId::Store => self.say(Msg::StorePath).into(),
            PageId::StoreKind(kind) => {
                let language = self.ui_lang();
                store(&path_word(language.store_category(kind), language.id()))
            }
            PageId::StoreSuggested => store(self.say(Msg::StorePathSuggested)),
            PageId::StoreTop => store(self.say(Msg::StorePathTop)),
            PageId::StoreSets | PageId::StoreSet(_) => store(self.say(Msg::StorePathSets)),
            PageId::Similar(_) => store(self.say(Msg::StorePathSimilar)),
            PageId::Desktop => store(self.say(Msg::DeskPath)),
            PageId::DesktopKind(id) => {
                let mut kinds = crate::content::desktop().kinds().iter();
                let language = self.ui_lang().id();
                let kind = kinds.find(|kind| kind.id == *id);
                let title = kind.map_or(id.as_str(), |kind| kind.title.pick(language));
                store(&path_word(title, language))
            }
            PageId::Programs => store(self.say(Msg::DeskPathHere)),
            PageId::Help => self.say(Msg::HelpPath).into(),
            PageId::Commands => self.say(Msg::CmdPath).into(),
            PageId::Lessons | PageId::Lesson(_) | PageId::Drills(_) | PageId::Drill(_) => {
                command(self.say(Msg::CmdPathLessons))
            }
            PageId::Practice | PageId::Exercise(_) => command(self.say(Msg::CmdPathPractice)),
            PageId::Topics | PageId::Topic(_) | PageId::TopicExamples(_) => {
                command(self.say(Msg::CmdPathTopics))
            }
            PageId::Jobs | PageId::Job(_) => command(self.say(Msg::CmdPathJobs)),
            PageId::AllCommands => command(self.say(Msg::CmdPathAll)),
            PageId::CommandKind(id) => {
                let kinds = self.command_kinds();
                let title = kinds.iter().find(|kind| kind.id == id);
                let title = title.map_or(id.as_str(), |kind| &kind.title);
                command(&path_word(title, self.ui_lang().id()))
            }
            PageId::CommandLists | PageId::CommandList(_) => command(self.say(Msg::CmdPathLists)),
            PageId::Command(id) | PageId::CommandDetail(id) => {
                command(self.command(id).map_or(id.as_str(), |c| &c.name))
            }
            PageId::CheatSheet => command(self.say(Msg::CmdPathSheet)),
            PageId::Setup => self.setup_path().into(),
            PageId::Checks => format!("{}/{}", self.setup_path(), self.say(Msg::ChecksPath)),
            PageId::Repairs => self.say(Msg::RepairsPath).into(),
            PageId::Settings => self.say(Msg::SettingsPath).into(),
            PageId::SettingKind(id) => {
                let folder = crate::content::settings().folders.iter();
                let folder = folder.clone().find(|folder| folder.id == *id);
                let language = self.ui_lang().id();
                let title = folder.map_or(id.as_str(), |folder| folder.title.pick(language));
                let word = path_word(title, language);
                format!("{}/{word}", self.say(Msg::SettingsPath))
            }
            PageId::Startup | PageId::StartupParts => setting(Msg::StartPath),
            PageId::Changes => setting(Msg::ChangesPath),
            PageId::NovaTheme => setting(Msg::ThemePath),
            PageId::NovaLanguage => setting(Msg::LanguagePath),
            PageId::NovaTerminal => setting(Msg::TerminalPath),
            PageId::NovaFolder => setting(Msg::FolderPath),
            PageId::NovaUpdate => setting(Msg::NovaPath),
            PageId::System => self.say(Msg::SystemPath).into(),
            PageId::Home
            | PageId::App(_)
            | PageId::DesktopApp(_)
            | PageId::Program(_)
            | PageId::Setting(_)
            | PageId::Answer(_)
            | PageId::Work
            | PageId::Confirm { .. }
            | PageId::NoFolder { .. }
            | PageId::Forget(_) => String::new(),
        }
    }

    /// Tek bir uygulamanın, komutun ya da işin sayfasında, açıldığı listenin
    /// yeri.
    fn path_above(&self) -> String {
        self.path_of(self.nav.list())
    }

    /// Bulunulan sayfanın yeri.
    fn path_here(&self) -> String {
        match self.path_of(self.nav.current()) {
            path if path.is_empty() => self.path_above(),
            path => path,
        }
    }

    /// Geniş pencerede seçili satırın yanında görünen metin: satır başka bir
    /// sayfa açıyorsa o sayfanın kısa görünüşü, değilse açıklaması.
    pub fn preview(&self, row: &Row) -> Vec<Block> {
        if let Action::Open(PageId::Command(id)) = &row.action {
            return self.command_preview(id);
        }
        if let Action::Open(page) = &row.action {
            let page = self.page_of(page);
            if !page.items.is_empty() || !page.text.is_empty() {
                return page.preview();
            }
        }
        let mut blocks = vec![Block::Title(row.title.clone())];
        blocks.extend(row.detail.iter().cloned());
        blocks
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_path_takes_the_first_word() {
        assert_eq!(path_word("Dosya ve Arama", "tr"), "dosya");
        assert_eq!(path_word("AI", "tr"), "AI");
        assert_eq!(path_word("İletişim", "tr"), "iletişim");
        assert_eq!(path_word("Işık", "az"), "ışık");
        assert_eq!(path_word("Images", "en"), "images");
        assert_eq!(path_word("Я", "ru"), "я");
        assert_eq!(path_word("", "tr"), "");
    }

    #[test]
    fn placeholders_are_filled_by_name() {
        assert_eq!(
            fill(
                "{n} uygulama, {kinds} türde",
                &[("kinds", "21"), ("n", "768")]
            ),
            "768 uygulama, 21 türde"
        );
        assert_eq!(fill("yer tutucu yok", &[("n", "1")]), "yer tutucu yok");
        // Yerine konan yazının içindeki süslü ayraç yer tutucu sayılmaz.
        assert_eq!(
            fill("{text} ve {n}", &[("n", "1"), ("text", "awk '{n}'")]),
            "awk '{n}' ve 1"
        );
        assert_eq!(fill("{bilinmeyen} {", &[("n", "1")]), "{bilinmeyen} {");
    }

    #[test]
    fn every_language_keeps_the_placeholders() {
        let holes = |text: &str| {
            let mut found: Vec<String> = text
                .split('{')
                .skip(1)
                .filter_map(|rest| rest.split_once('}').map(|(name, _)| name.to_string()))
                .collect();
            found.sort();
            found
        };
        for key in Msg::ALL {
            for lang in Language::all() {
                assert_eq!(
                    holes(lang.t(*key)),
                    holes(Language::TR.t(*key)),
                    "{key:?} {lang:?}"
                );
            }
        }
    }
}
