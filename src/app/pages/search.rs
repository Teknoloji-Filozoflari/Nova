//! Ortak arama: yazılan her şey uygulamalarda, komutlarda, konularda ve
//! Nova'nın kendi sayfalarında aranır; sonuçlar türüne göre gruplanır.

use super::apps::MyApp;
use super::store::capitalized;
use super::{Action, App, Block, Item, Kind, Mark, Page, PageId, Row, Tone};
use crate::commands::{CommandEntry, CommandExample, LocalizedString, RiskLevel, TaskEntry};
use crate::content;
use crate::content::desktop::DesktopApp;
use crate::content::settings::Task;
use crate::i18n::{Language, Msg};
use crate::machine::{Role, System};
use crate::search::words::{Found, Index, Texts};
use crate::store::StoreEntry;
use std::cell::RefCell;
use std::collections::HashMap;

/// Her türden başta gösterilen sonuç sayısı.
const SHOWN: usize = 3;
/// İlk üçten sonrakiler, türünün en iyisinin en az bu kadarı puan alırsa
/// sonuç sayılır.
const WORTH: f32 = 0.45;
/// Bulunulan bölümün sonuçları, en iyisi bütün sonuçların en iyisinin en az
/// bu kadarı puan aldıysa başa gelir. Satıra komut seçilirken puana bakılmaz:
/// aranan zaten komuttur.
const OWN_SECTION: f32 = 0.3;

/// Satırları aranan sayfalar. Aynı işi yapan satır birkaç sayfada varsa ilki
/// aranır.
const PAGES: [PageId; 16] = [
    PageId::Home,
    PageId::Setup,
    PageId::Settings,
    PageId::NovaTheme,
    PageId::NovaLanguage,
    PageId::System,
    PageId::Apps,
    PageId::Store,
    PageId::StoreSets,
    PageId::Desktop,
    PageId::Commands,
    PageId::Lessons,
    PageId::Topics,
    PageId::Jobs,
    PageId::AllCommands,
    PageId::CommandLists,
];

/// Aranabilen her şey ve son aramanın sonuçları.
#[derive(Default)]
pub struct Finder {
    known: RefCell<Known>,
    /// Arama sürerken bakılan programlar: bu makinede var mı?
    programs: RefCell<HashMap<String, bool>>,
}

/// Neye göre hazırlandı: dil, sistem, makinenin işi, kurulu uygulama ve
/// yapılabilen ayar sayısı, masaüstü listesinin kaçıncı hâli olduğu.
type State = (Language, System, Role, usize, usize, usize);

#[derive(Default)]
struct Known {
    state: Option<State>,
    index: Index,
    /// Dizindeki kayıtlar, aynı sırayla.
    things: Vec<Thing>,
    query: String,
    groups: Vec<Group>,
}

/// Bulunabilen bir şey.
struct Thing {
    what: What,
    kind: Kind,
    /// Aynı sözcüklerle bulunanlardan hangisi öne geçsin?
    bias: f32,
    name_length: usize,
}

#[derive(Debug, Clone)]
enum What {
    /// Mağazadaki uygulama.
    App(String),
    /// Mağazada olmayan kurulu araç.
    Tool(String),
    /// Listedeki masaüstü uygulaması.
    Desktop(&'static DesktopApp),
    /// Listede olmayan kurulu masaüstü uygulaması.
    Program(String),
    Command(String),
    /// Makine ayarı, onarım ya da kontrol.
    Task(&'static Task),
    /// Bir sayfanın satırı; güncel hâli gösterilirken o sayfadan alınır.
    Row(PageId, Action),
    Help,
}

/// Bir türün sonuçları, en iyisi başta.
#[derive(Clone)]
struct Group {
    kind: Kind,
    best: f32,
    /// Sonuç sayılmak için sözcüklerin alması gereken puan.
    enough: f32,
    things: Vec<What>,
}

impl App {
    /// Aranan yazının sonuçları.
    pub(super) fn search_page(&self) -> Page {
        let mut page = Page::new(self.path_here(), "");
        let mine = match self.is_foreign() {
            true => Vec::new(),
            false => self.my_apps(),
        };
        let mut groups = self.groups_found(&mine);
        if let Some(kind) = self.nav.group {
            groups.retain(|group| group.kind == kind);
        }
        page.results = Some(groups.iter().map(|group| group.things.len()).sum());
        if groups.is_empty() {
            page.text = vec![Block::Para(self.say(Msg::PageNoMatch).into(), Tone::Text)];
        }
        let mut pages = Vec::new();
        for group in groups {
            page.heading(self.kind_name(group.kind));
            let count = group.things.len();
            // Tek bir sonucu gizleyen satır kendisi kadar yer tutar.
            let all = self.nav.group.is_some() || count <= SHOWN + 1;
            let shown = if all { count } else { SHOWN };
            let rows = group.things[..shown].iter();
            let rows = rows.filter_map(|what| self.found_row(what, &mine, &mut pages));
            page.items.extend(rows.map(Item::from));
            if !all {
                let more = (count - shown).to_string();
                page.row(
                    Row::new(
                        self.say_with(Msg::SearchMore, &[("n", &more)]),
                        Action::ShowGroup(group.kind),
                    )
                    .verb(Msg::PageKeyShow),
                );
            }
        }
        page
    }

    /// Program bu makinede var mı?
    ///
    /// Arama sonuçları her çizimde yeniden kurulur ve onlarca programı sorar;
    /// her birini diskte aramak Windows'ta saniyeler sürer. Arama bitene kadar
    /// ilk cevap geçerlidir, başka her sayfa yeniden bakar.
    pub(super) fn has_program(&self, name: &str) -> bool {
        let look = || (self.world.find)(name).is_some();
        if !self.nav.searching() {
            return look();
        }
        if let Some(known) = self.finder.programs.borrow().get(name) {
            return *known;
        }
        let found = look();
        let mut programs = self.finder.programs.borrow_mut();
        programs.insert(name.into(), found);
        found
    }

    /// Bir sonraki arama programlara yeniden bakar.
    pub(super) fn forget_programs(&self) {
        self.finder.programs.borrow_mut().clear();
    }

    /// Yenilenen listeler yeniden taranır.
    pub(crate) fn forget_found(&mut self) {
        self.finder = Finder::default();
    }

    fn kind_name(&self, kind: Kind) -> &'static str {
        match kind {
            Kind::Setting => self.say(Msg::HomeSettings),
            Kind::App => self.say(Msg::SearchApps),
            Kind::Command => self.say(Msg::SearchCommands),
            Kind::Topic => self.say(Msg::CmdTopics),
            Kind::Nova => "Nova",
            Kind::Other => self.say(Msg::SearchOther),
        }
    }

    // ------------------------------------------------------------ Sonuçlar

    /// Sonuçlar türlerine göre; en iyi sonucun türü başta, bulunulan bölüm
    /// ondan da önce.
    fn groups_found(&self, mine: &[MyApp]) -> Vec<Group> {
        let tasks = content::settings().tasks().iter();
        let tasks: Vec<&Task> = tasks.filter(|task| self.has_task(task)).collect();
        let state = (
            self.ui_lang(),
            self.system(),
            self.role(),
            mine.len(),
            tasks.len(),
            self.programs_version(),
        );
        if self.finder.known.borrow().state != Some(state) {
            let mut fresh = crate::detection::many(|| self.searchable(mine, &tasks));
            fresh.state = Some(state);
            self.finder.known.replace(fresh);
        }
        let mut known = self.finder.known.borrow_mut();
        let query = self.nav.query.trim();
        if known.query != query {
            known.groups = known.look_for(query);
            known.query = query.into();
        }
        let mut groups = known.groups.clone();
        let best = groups.first().map_or(0.0, |group| group.best);
        let section = self.nav.current().section();
        let own = |group: &Group| {
            let close = self.picked.is_some() || group.best >= best * OWN_SECTION;
            Some(group.kind) == section && close
        };
        if let Some(at) = groups.iter().position(own) {
            groups[..=at].rotate_right(1);
        }
        groups
    }

    /// Sonucun satırı; bu arada kalkmışsa `None`. `pages`, bu çizimde
    /// kurulmuş sayfalardır.
    fn found_row(
        &self,
        what: &What,
        mine: &[MyApp],
        pages: &mut Vec<(PageId, Page)>,
    ) -> Option<Row> {
        // Kurulu uygulama Enter ile açılır, bilgisi sağ okla gelir.
        let my_row = |id: &str| {
            let app = mine.iter().find(|app| app.id() == id)?;
            Some(self.my_app_row(app).mark(Some(Mark::Done)))
        };
        match what {
            What::App(id) => my_row(id).or_else(|| Some(self.store_row(self.store.get_by_id(id)?))),
            What::Tool(id) => my_row(id),
            What::Desktop(app) => Some(self.desktop_row(app)),
            What::Program(id) => self.unlisted_row(id),
            What::Task(task) => Some(self.task_row(task, None)),
            What::Command(id) => {
                let command = self.command(id)?;
                let mut row = self.command_row(command);
                if let Some(owner) = self.owner_of(command) {
                    row.note = format!("{owner}: {}", row.note);
                }
                Some(row)
            }
            What::Row(id, action) => {
                if !pages.iter().any(|(built, _)| built == id) {
                    pages.push((id.clone(), self.page_of(id)));
                }
                let (_, page) = pages.iter().find(|(built, _)| built == id)?;
                let rows = page.rows();
                let row = rows.into_iter().find(|row| row.action == *action)?;
                let mut row = row.clone();
                // Dersin sırası ve içindekilerin sayısı kendi sayfasında
                // anlamlıdır.
                row.mark = row.mark.filter(|mark| !matches!(mark, Mark::Number(_)));
                row.count = None;
                // Adı tek başına ne olduğunu söylemez: "English".
                Some(match row.note.is_empty() && row.names.is_empty() {
                    true => row.note(&page.title),
                    false => row,
                })
            }
            What::Help => Some(self.help_row()),
        }
    }

    fn help_row(&self) -> Row {
        let name = capitalized(self.say(Msg::HelpPath), self.ui_lang().id());
        Row::new(name, Action::Open(PageId::Help)).note(self.say(Msg::HelpTitle))
    }

    // --------------------------------------------------------------- Dizin

    /// Bakılan sistemde bulunabilecek her şey.
    fn searchable(&self, mine: &[MyApp], tasks: &[&'static Task]) -> Known {
        let mut known = Known::default();
        for entry in self.listed_apps() {
            let installed = mine.iter().any(|app| app.id() == entry.id);
            known.add(
                What::App(entry.id.clone()),
                Kind::App,
                self.app_bias(entry, installed),
                self.app_texts(entry),
            );
        }
        for app in mine.iter().filter(|app| app.store.is_none()) {
            let texts =
                Texts::new([self.app_name(app), app.executable()]).brief(&self.app_note(app));
            known.add(What::Tool(app.id().into()), Kind::App, 3.0, texts);
        }
        for app in self.desktop_apps() {
            let row = self.desktop_row(app);
            let texts = Texts::new([app.name.as_str()])
                .phrases(app.words.split(", ").filter(|word| !word.is_empty()))
                .brief(app.about.pick(self.ui_lang().id()));
            let bias = if row.mark.is_some() { 3.0 } else { 1.0 };
            let what = What::Desktop(app);
            known.add(what, Kind::App, bias, in_both(texts, &app.about));
        }
        for program in self.unlisted_programs() {
            let texts = Texts::new([program.name.as_str()]);
            known.add(What::Program(program.id()), Kind::App, 3.0, texts);
        }
        for task in tasks {
            let texts = Texts::new([task.title.pick(self.ui_lang().id())])
                .phrases(both(&task.title))
                .phrases(task.words.split(", "));
            let texts = in_both(texts, &task.why);
            // Yalnızca bakan kontrol, ayarın kendisinden sonra gelir.
            // Sunucuya uygulama kurmak da bir makine ayarı değildir: "dil"
            // yazan Dilhane'yi değil, dili arıyor olabilir.
            let checks = content::settings().checks.contains(&task.id);
            let bias = if checks || task.id.starts_with("server-") {
                2.0
            } else {
                12.0
            };
            known.add(What::Task(task), Kind::Setting, bias, texts);
        }
        let jobs: Vec<&TaskEntry> = self.jobs().into_iter().flat_map(|(_, jobs)| jobs).collect();
        for command in &self.commands_bank.commands {
            let kind = match self.fits(command) {
                true => Kind::Command,
                false => Kind::Other,
            };
            let jobs = jobs.iter().filter(|job| self.does_job(command, job));
            known.add(
                What::Command(command.id.clone()),
                kind,
                self.command_bias(command),
                self.command_texts(command)
                    .phrases(jobs.flat_map(|job| words_of_job(job))),
            );
        }
        let mut seen: Vec<(&Action, &str)> = Vec::new();
        let pages = PAGES.map(|id| (self.page_of(&id), id));
        for (page, id) in &pages {
            for row in page.rows() {
                // Dersle konunun adı aynıdır; ders öne geçer.
                let known_already = |(action, title): &(&Action, &str)| {
                    **action == row.action || *title == row.title
                };
                let Some(kind) = kind_of(&row.action) else {
                    continue;
                };
                if seen.iter().any(known_already) {
                    continue;
                }
                seen.push((&row.action, &row.title));
                known.add(
                    What::Row(id.clone(), row.action.clone()),
                    kind,
                    row_bias(&row.action),
                    self.row_texts(row),
                );
            }
        }
        let help = self.help_row();
        known.add(What::Help, Kind::Nova, 0.0, self.row_texts(&help));
        known
    }

    /// Çok kurulan, kurulu olan ve Nova'nın önerdiği uygulama öne geçer;
    /// kuramadığı geride kalır.
    fn app_bias(&self, entry: &StoreEntry, installed: bool) -> f32 {
        let used = entry.installs.or(entry.stars).unwrap_or(0) as f32;
        let mut bias = (used + 1.0).log10() * 0.8 - 1.0;
        if installed || content::store().suggested(self.role()).contains(&entry.id) {
            bias += 3.0;
        }
        if !installed && !self.installable(entry) {
            bias -= 4.0;
        }
        bias
    }

    fn app_texts(&self, entry: &StoreEntry) -> Texts {
        let mut texts = Texts::new([entry.name.as_str(), &entry.executable])
            .story(&entry.description)
            .story(self.ui_lang().store_category(&entry.category));
        if let Some(plain) = content::store().app(&entry.id) {
            texts = texts.brief(plain.pick(self.ui_lang().id()));
            texts = in_both(texts, plain);
        }
        texts
    }

    /// Kolay ve türünün en gereklilerinden olan komut öne geçer, öbür
    /// tehlikeliler geride kalır.
    fn command_bias(&self, command: &CommandEntry) -> f32 {
        let level = command.learning_level;
        let level = match level.is_specified() {
            true => f32::from(level.sort_key()),
            false => 1.0,
        };
        let danger = matches!(command.risk, RiskLevel::Dangerous | RiskLevel::Destructive);
        let mut groups = content::commands().groups().iter();
        let first = groups
            .find(|group| group.id == command.category)
            .and_then(|group| {
                self.fitting(&group.first)
                    .iter()
                    .position(|c| c.id == command.id)
            });
        5.0 - 2.0 * level
            + match first {
                Some(place) => (4.0 - 0.5 * place as f32).max(1.0),
                None if danger => -3.0,
                None => 0.0,
            }
    }

    fn command_texts(&self, command: &CommandEntry) -> Texts {
        let mut names = vec![command.name.as_str(), &command.id];
        names.extend(command.aliases.iter().map(String::as_str));
        let intent = &command.intent;
        let mut phrases: Vec<&str> = Vec::new();
        for said in [&intent.tr, &intent.en, &command.tags] {
            phrases.extend(said.iter().map(String::as_str));
        }
        let common = content::commands().common(self.system()).iter();
        let common = common.filter(|common| common.command == command.id);
        phrases.extend(common.flat_map(|common| both(&common.title)));
        let examples = self.examples_of(command);
        let named = |e: &&CommandExample| content::commands().example(&e.command);
        phrases.extend(examples.iter().filter_map(named).flat_map(both));
        let more = content::commands().more(&command.id, self.system());
        phrases.extend(more.flat_map(|example| both(&example.title)));
        let mut texts = Texts::new(names)
            .phrases(phrases)
            .brief(&self.command_note(command));
        for text in [
            Some(&command.summary),
            content::commands().command(&command.id),
        ] {
            texts = text.into_iter().fold(texts, in_both);
        }
        texts
    }

    fn row_texts(&self, row: &Row) -> Texts {
        let texts = Texts::new([row.title.as_str()]).phrases(self.other_words(&row.action));
        match &row.action {
            // Yanında yalnızca içindekilerin adları yazar.
            Action::Open(PageId::StoreTop | PageId::StoreSuggested) => texts,
            _ if row.note_tone == Tone::Code => texts.story(&row.note),
            _ => texts.brief(&row.note),
        }
    }

    /// Satırı bulduran, üstünde yazmayan sözcükler: arayüzün dilinde ve
    /// İngilizce.
    fn other_words<'a>(&'a self, action: &'a Action) -> Vec<&'a str> {
        let key = match action {
            Action::Open(PageId::Setup) => match self.is_for_a_computer() {
                true => Msg::FindSetupDesktop,
                false => Msg::FindSetup,
            },
            Action::Open(PageId::Checks) => Msg::FindChecks,
            Action::Open(PageId::Repairs) => Msg::FindRepairs,
            Action::Open(PageId::Startup) => Msg::FindStartup,
            Action::Open(PageId::Changes) => Msg::FindChanges,
            Action::Open(PageId::Settings) => Msg::FindSettings,
            Action::Open(PageId::NovaTheme) => Msg::FindTheme,
            Action::Open(PageId::NovaLanguage) => Msg::FindLanguage,
            Action::Open(PageId::NovaTerminal) => Msg::FindTerminal,
            Action::Open(PageId::NovaFolder) => Msg::FindFolder,
            Action::Open(PageId::AddTool) => Msg::FindAdd,
            Action::Open(PageId::MoveApps) => Msg::FindMove,
            Action::Open(PageId::NovaUpdate) => Msg::FindNova,
            Action::Open(PageId::System) => Msg::FindSystem,
            Action::Open(PageId::Help) => Msg::FindHelp,
            Action::Open(PageId::Desktop) => Msg::FindDesk,
            Action::Open(PageId::Programs) => Msg::FindDeskHere,
            Action::RenewLists => Msg::FindLists,
            Action::View(System::Android) => return vec!["termux", "telefon", "phone"],
            Action::Open(PageId::Job(id)) => {
                let mut tasks = self.commands_bank.tasks.iter();
                let task = tasks.find(|task| task.id == *id);
                return task.map_or_else(Vec::new, words_of_job);
            }
            Action::Open(PageId::Topic(id) | PageId::Lesson(id)) => {
                let Some(topic) = self.topic(id) else {
                    return Vec::new();
                };
                let tags = topic.tags.iter().map(String::as_str);
                return tags.chain(both(&topic.title)).collect();
            }
            Action::Open(PageId::Drills(field)) => {
                let words = &content::drills().shelf(*field).words;
                return words.split(", ").collect();
            }
            _ => return Vec::new(),
        };
        let said = [self.ui_lang(), Language::parse("en")].map(|language| language.t(key));
        said.into_iter().flat_map(|text| text.split(", ")).collect()
    }

    /// Bu sistemde olmayan komutun hangi sistemde olduğu.
    pub(super) fn owner_of(&self, command: &CommandEntry) -> Option<&'static str> {
        if self.fits(command) {
            return None;
        }
        let fits = |system| content::commands().fits(command, system);
        let everywhere = [System::Debian, System::Fedora, System::Arch].map(fits);
        if everywhere == [true; 3] {
            return Some(System::Linux.name());
        }
        Some(home_of(command).map_or("BSD", System::name))
    }
}

/// Komutun bulunduğu, listelerine bakılabilen ilk sistem.
pub(super) fn home_of(command: &CommandEntry) -> Option<System> {
    let mut systems = System::ALL.into_iter();
    systems.find(|system| content::commands().fits(command, *system))
}

/// Metnin Türkçesi ve İngilizcesi; hangi dilde yazılırsa yazılsın bulunur.
fn both(text: &LocalizedString) -> impl Iterator<Item = &str> {
    let texts = [text.tr.as_deref(), text.en.as_deref()];
    texts.into_iter().flatten()
}

fn in_both(texts: Texts, text: &LocalizedString) -> Texts {
    let texts = texts.story(text.tr.as_deref().unwrap_or_default());
    texts.english_story(text.en.as_deref().unwrap_or_default())
}

/// İşin adı ve onu ararken yazılanlar.
fn words_of_job(job: &TaskEntry) -> Vec<&str> {
    let said = job.intent.tr.iter().chain(&job.intent.en);
    said.map(String::as_str).chain(both(&job.name)).collect()
}

/// Yapılacak iş ve ders öne geçer; tür satırı içindekilerden sonra gelir.
/// "Güncelle" yazan da Nova'dan önce makinesini düşünür.
fn row_bias(action: &Action) -> f32 {
    match action {
        // Baştan sona yol gösteren liste, içindeki işlerden önce gelir.
        Action::Open(
            PageId::Setup | PageId::Checks | PageId::Repairs | PageId::Programs | PageId::Startup,
        ) => 14.0,
        Action::Open(PageId::Job(_)) => 2.0,
        Action::Open(PageId::Lesson(_)) => 1.0,
        Action::Open(PageId::NovaUpdate) | Action::RenewLists => -5.0,
        // "Dil" yazan, saat dilimini aramıyor.
        Action::Open(PageId::NovaTheme | PageId::NovaLanguage) => 11.0,
        Action::Open(
            PageId::StoreKind(_)
            | PageId::DesktopKind(_)
            | PageId::CommandKind(_)
            | PageId::SettingKind(_),
        ) => -3.0,
        _ => 0.0,
    }
}

/// Bu işi yapan satır hangi türün sonuçlarında durur? Kendisi zaten aranan
/// uygulama ve komut satırları ile geçici satırların türü yoktur.
fn kind_of(action: &Action) -> Option<Kind> {
    match action {
        Action::Open(PageId::AddTool | PageId::MoveApps) => Some(Kind::App),
        Action::Open(page) if page.is_about_one() => None,
        Action::Open(page) => match page.section()? {
            Kind::Command => Some(Kind::Topic),
            kind => Some(kind),
        },
        Action::View(_) | Action::Set(_) | Action::RenewLists | Action::OldView => Some(Kind::Nova),
        _ => None,
    }
}

impl Known {
    fn add(&mut self, what: What, kind: Kind, bias: f32, texts: Texts) {
        self.things.push(Thing {
            what,
            kind,
            bias,
            name_length: texts.name_length(),
        });
        self.index.add(texts);
    }

    fn look_for(&self, query: &str) -> Vec<Group> {
        let found = self.index.find(query).into_iter();
        let mut found: Vec<(f32, Found, &Thing)> = found
            .map(|found| {
                let thing = &self.things[found.entry];
                // Adı yazılan uygulama, aynı adlı komuttan önce gelir.
                let named = found.is_name
                    && matches!(
                        thing.what,
                        What::App(_) | What::Tool(_) | What::Desktop(_) | What::Program(_)
                    );
                let named = if named { 8.0 } else { 0.0 };
                (found.points + thing.bias + named, found, thing)
            })
            .collect();
        found.sort_by(|(a, _, one), (b, _, other)| {
            let shorter = one.name_length.cmp(&other.name_length);
            b.total_cmp(a).then(shorter)
        });
        // Başka sistemin komutu, burada karşılığı yoksa ya da adıyla
        // aranıyorsa gösterilir.
        let is_here = |kind| matches!(kind, Kind::Command | Kind::Topic);
        let any_here = found.iter().any(|(_, _, thing)| is_here(thing.kind));
        let named_here = found
            .iter()
            .any(|(_, found, thing)| found.is_name && is_here(thing.kind));
        let mut groups: Vec<Group> = Vec::new();
        for (best, found, thing) in found {
            if thing.kind == Kind::Other && any_here && (named_here || !found.is_name) {
                continue;
            }
            match groups.iter_mut().find(|group| group.kind == thing.kind) {
                Some(group) => {
                    if group.things.len() < SHOWN || found.points >= group.enough {
                        group.things.push(thing.what.clone());
                    }
                }
                None => groups.push(Group {
                    kind: thing.kind,
                    best,
                    enough: found.points * WORTH,
                    things: vec![thing.what.clone()],
                }),
            }
        }
        // Başka sistemin komutları her zaman sonda.
        groups.sort_by_key(|group| group.kind == Kind::Other);
        groups
    }
}
