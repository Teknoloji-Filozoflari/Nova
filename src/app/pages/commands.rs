//! Komutlar: ilk sayfa, işler, türler, hazır listeler ve komutun kendi
//! sayfası. Yalnızca bakılan sistemde işe yarayan komutlar listelenir.

use super::apps::sentence;
use super::search::home_of;
use super::store::capitalized;
use super::topic::{blocks_of, parts_of, plain, rich};
use super::{Action, App, Block, Mark, Page, PageId, Row, Tone};
use crate::commands::bank::{LocalizedString, TaskExample, TaskImplementation};
use crate::commands::{CommandEntry, CommandExample, ProfileEntry, RiskLevel, TaskEntry};
use crate::content;
use crate::i18n::Msg;
use crate::machine::System;
use crate::ui::pages::NARROW_BELOW;

/// Komut sayfasında en çok bu kadar benzer komut önerilir.
const SIMILAR_MAX: usize = 3;
/// Türün açıklamasında adı yazılan komut sayısı.
const NAMES_SHOWN: usize = 14;
/// Bundan az komutu kalan hazır liste gösterilmez.
const LIST_MIN: usize = 3;
/// Bu yükseklikten itibaren açıklamaya ve örneğin çıktısına daha çok yer
/// ayrılır.
const TALL_FROM: u16 = 26;
/// Sunucu güvenlik kontrolünün kayıtları; komut değil adım anlatırlar.
const SECURITY_CHECK: &str = "security-check-";
const SECURITY_LIST: &str = "server-security-checklist";

/// Aynı türdeki komutlar.
pub(super) struct CommandKind<'a> {
    pub id: &'a str,
    pub title: String,
    pub commands: Vec<&'a CommandEntry>,
}

impl App {
    pub(super) fn command(&self, id: &str) -> Option<&CommandEntry> {
        self.commands_bank.commands.iter().find(|c| c.id == id)
    }

    pub(super) fn fits(&self, command: &CommandEntry) -> bool {
        content::commands().fits(command, self.system())
    }

    /// Kimlikleri verilenlerden bu sistemde işe yarayanlar, aynı sırayla.
    pub(super) fn fitting(&self, ids: &[String]) -> Vec<&CommandEntry> {
        let commands = ids.iter().filter_map(|id| self.command(id));
        commands.filter(|command| self.fits(command)).collect()
    }

    pub(super) fn command_count(&self) -> usize {
        let bank = self.commands_bank.commands.iter();
        bank.filter(|command| self.fits(command)).count()
    }

    pub(super) fn commands_page(&self) -> Page {
        let count = |key: Msg, n: usize| self.say_with(key, &[("n", &n.to_string())]);
        let open = |title: Msg, page: PageId, note: String, detail: Msg| {
            Row::new(self.say(title), Action::Open(page))
                .note(note)
                .detail(self.say(detail))
        };
        let mut page = Page::new(self.path_of(&PageId::Commands), self.say(Msg::HomeCommands));
        // Alçak pencerede de bütün satırlar görünsün.
        let short = !self.is_tall();
        if short && self.terminal_size.is_some_and(|(w, _)| w >= NARROW_BELOW) {
            page.detail_rows = Some(2);
        }

        page.heading(self.say(Msg::CmdLearn));
        let lessons = content::lessons().on(self.system()).count();
        if lessons > 0 {
            let note = count(Msg::CmdLessonsNote, lessons);
            let row = open(
                Msg::CmdLessons,
                PageId::Lessons,
                note,
                Msg::CmdLessonsDetail,
            );
            page.row(row);
        }
        let practice = self.practice_commands().len();
        if practice > 0 {
            let note = count(Msg::CmdPracticeNote, practice);
            let row = open(
                Msg::CmdPractice,
                PageId::Practice,
                note,
                Msg::CmdPracticeDetail,
            );
            page.row(row);
        }
        let topics = self.topics().iter().map(Vec::len).sum();
        if topics > 0 {
            let note = count(Msg::CmdTopicsNote, topics);
            let row = open(Msg::CmdTopics, PageId::Topics, note, Msg::CmdTopicsDetail);
            page.row(row);
        }

        page.heading(self.say(Msg::CmdRemember));
        let language = self.ui_lang().id();
        let common = content::commands().common(self.system());
        for common in common.iter().take(if short { 4 } else { 5 }) {
            let Some(command) = self.command(&common.command).filter(|c| self.fits(c)) else {
                continue;
            };
            let guide = Action::Open(PageId::Command(command.id.clone()));
            page.row(
                Row::new(common.title.pick(language), guide)
                    .note(&command.name)
                    .tone(Tone::Code)
                    .blocks(self.command_brief(command)),
            );
        }
        let jobs = self.jobs().iter().map(|(_, jobs)| jobs.len()).sum();
        let jobs = count(Msg::CmdJobsNote, jobs);
        page.row(open(Msg::CmdJobs, PageId::Jobs, jobs, Msg::CmdJobsDetail));
        let kinds = self.command_kinds().len().to_string();
        let all = self.command_count().to_string();
        let all = self.say_with(Msg::CmdAllNote, &[("n", &all), ("kinds", &kinds)]);
        page.row(open(
            Msg::CmdAll,
            PageId::AllCommands,
            all,
            Msg::CmdAllDetail,
        ));
        let lists = self.command_lists().len();
        if lists > 0 {
            let note = count(Msg::CmdListsNote, lists);
            let row = open(
                Msg::CmdLists,
                PageId::CommandLists,
                note,
                Msg::CmdListsDetail,
            );
            page.row(row);
        }
        let sheet = self.say(Msg::CmdSheetNote).into();
        page.row(open(
            Msg::CmdSheet,
            PageId::CheatSheet,
            sheet,
            Msg::CmdSheetDetail,
        ));
        page
    }

    fn is_tall(&self) -> bool {
        self.terminal_size
            .is_none_or(|(_, height)| height >= TALL_FROM)
    }

    // --------------------------------------------------------------- Türler

    /// Komutların bütün türleri. Rehbere sonradan eklenen tür, adını
    /// kategorisinden alır ve sona gelir.
    pub(super) fn command_kinds(&self) -> Vec<CommandKind<'_>> {
        let text = content::commands();
        let language = self.ui_lang().id();
        let mut kinds: Vec<CommandKind> = text
            .groups()
            .iter()
            .map(|group| CommandKind {
                id: &group.id,
                title: group.title.pick(language).into(),
                commands: Vec::new(),
            })
            .collect();
        for command in &self.commands_bank.commands {
            if !self.fits(command) {
                continue;
            }
            match kinds.iter_mut().find(|kind| kind.id == command.category) {
                Some(kind) => kind.commands.push(command),
                None => kinds.push(CommandKind {
                    id: &command.category,
                    title: capitalized(&command.category, language),
                    commands: vec![command],
                }),
            }
        }
        kinds.retain(|kind| !kind.commands.is_empty());
        for kind in &mut kinds {
            let group = text.groups().iter().find(|group| group.id == kind.id);
            let first = group.map_or(&[][..], |group| &group.first);
            kind.commands.sort_by_key(|command| {
                let needed = first.iter().position(|id| *id == command.id);
                (
                    needed.unwrap_or(usize::MAX),
                    command.learning_level.sort_key(),
                    command.name.to_lowercase(),
                )
            });
        }
        kinds
    }

    pub(super) fn all_commands_page(&self) -> Page {
        let count = self.command_count().to_string();
        let subtitle = match self.is_foreign() {
            true => Msg::CmdAllTextOther,
            false => Msg::CmdAllText,
        };
        let system = self.system().name();
        let subtitle = self.say_with(subtitle, &[("n", &count), ("system", system)]);
        let mut page =
            Page::new(self.path_of(&PageId::AllCommands), self.say(Msg::CmdAll)).subtitle(subtitle);
        for kind in self.command_kinds() {
            let names: Vec<String> = kind.commands.iter().map(|c| c.name.clone()).collect();
            page.row(
                Row::new(
                    &kind.title,
                    Action::Open(PageId::CommandKind(kind.id.into())),
                )
                .count(names.len())
                .detail(self.some_names(&names))
                .names(names),
            );
        }
        if !self.is_foreign() {
            page.heading(self.say(Msg::CmdElsewhere));
            let others = [System::Windows, System::MacOs, System::Android];
            let others = others.iter().filter(|system| **system != self.system());
            let others: Vec<&str> = others.map(|system| system.name()).collect();
            page.row(
                Row::new(self.say(Msg::CmdOther), Action::Open(PageId::System))
                    .note(others.join(", "))
                    .detail(self.say(Msg::CmdOtherDetail)),
            );
        }
        page
    }

    fn some_names(&self, names: &[String]) -> String {
        let shown = names.len().min(NAMES_SHOWN);
        let text = names[..shown].join(", ");
        match names.len() - shown {
            0 => text,
            more => self.say_with(
                Msg::CmdNamesMore,
                &[("names", &text), ("n", &more.to_string())],
            ),
        }
    }

    pub(super) fn command_kind_page(&self, id: &str) -> Page {
        let kinds = self.command_kinds();
        let Some(kind) = kinds.iter().find(|kind| kind.id == id) else {
            return Page::default();
        };
        let count = kind.commands.len().to_string();
        let mut page = Page::new(self.path_of(&PageId::CommandKind(id.into())), &kind.title)
            .subtitle(self.say_with(Msg::CmdKindText, &[("n", &count)]));
        for command in &kind.commands {
            page.row(self.command_row(command));
        }
        page
    }

    // -------------------------------------------------------- Hazır listeler

    /// Bu sistemin hazır listeleri; dağıtıma özel olanlar başta.
    fn command_lists(&self) -> Vec<(&ProfileEntry, Vec<&CommandEntry>)> {
        let system = self.system();
        let anywhere =
            |list: &ProfileEntry| content::commands().list(&list.id).is_some_and(|l| l.any);
        let mut lists: Vec<(&ProfileEntry, Vec<&CommandEntry>)> = self
            .commands_bank
            .profiles
            .iter()
            .filter(|list| {
                let named = |names: &[String], id: &str| names.iter().any(|name| name == id);
                list.id != SECURITY_LIST
                    && named(&list.operating_systems, system.bank_os())
                    && (list.distributions.is_empty()
                        || anywhere(list)
                        || !system.is_linux()
                        || named(&list.distributions, system.id()))
            })
            .map(|list| (list, self.fitting(&list.related_commands)))
            .filter(|(_, commands)| commands.len() >= LIST_MIN)
            .collect();
        lists.sort_by_key(|(list, commands)| {
            let special = !list.distributions.is_empty() && !anywhere(list);
            (!special, std::cmp::Reverse(commands.len()))
        });
        lists
    }

    /// Listenin adı ve bir cümlelik karşılığı.
    fn list_text<'a>(&self, list: &'a ProfileEntry) -> (&'a str, String) {
        let language = self.ui_lang().id();
        match content::commands().list(&list.id) {
            Some(text) => (text.name.pick(language), text.note.pick(language).into()),
            None => (list.name.pick(language), plain(list.summary.pick(language))),
        }
    }

    pub(super) fn command_lists_page(&self) -> Page {
        let mut page = Page::new(self.path_of(&PageId::CommandLists), self.say(Msg::CmdLists))
            .subtitle(self.say(Msg::CmdListsText));
        for (list, commands) in self.command_lists() {
            let (name, note) = self.list_text(list);
            let names: Vec<String> = commands.iter().map(|c| c.name.clone()).collect();
            let detail = vec![Block::Para(self.some_names(&names), Tone::Dim)];
            page.row(
                Row::new(name, Action::Open(PageId::CommandList(list.id.clone())))
                    .count(names.len())
                    .note(note)
                    .blocks(detail),
            );
        }
        page
    }

    pub(super) fn command_list_page(&self, id: &str) -> Page {
        let lists = self.command_lists();
        let Some((list, commands)) = lists.iter().find(|(list, _)| list.id == id) else {
            return Page::default();
        };
        let (name, note) = self.list_text(list);
        let mut page =
            Page::new(self.path_of(&PageId::CommandLists), name).subtitle(sentence(&note));
        for kind in self.command_kinds() {
            let mut inside = commands.iter().filter(|c| c.category == kind.id).peekable();
            if inside.peek().is_some() {
                page.heading(kind.title);
            }
            for command in inside {
                page.row(self.command_row(command));
            }
        }
        page
    }

    // ---------------------------------------------------------------- İşler

    /// Bu sistemde yapılabilen işler, bölümlerine göre.
    pub(super) fn jobs(&self) -> Vec<(String, Vec<&TaskEntry>)> {
        let language = self.ui_lang().id();
        let groups = content::commands().job_groups();
        let mut jobs: Vec<(String, Vec<&TaskEntry>)> = groups
            .iter()
            .map(|group| (group.title.pick(language).to_string(), Vec::new()))
            .collect();
        for task in &self.commands_bank.tasks {
            if task.id.starts_with(SECURITY_CHECK) || self.ways_that_fit(task).is_empty() {
                continue;
            }
            // Rehbere sonradan eklenen bölümün işleri sonda durur.
            let place = groups
                .iter()
                .position(|g| g.categories.contains(&task.category));
            let place = place.unwrap_or(jobs.len().saturating_sub(1));
            if let Some((_, group)) = jobs.get_mut(place) {
                group.push(task);
            }
        }
        jobs.retain(|(_, group)| !group.is_empty());
        jobs
    }

    /// İşin hazır komutları; adının söylediğini yapan başta gelir.
    fn job_examples<'a>(&self, task: &'a TaskEntry) -> Vec<&'a TaskExample> {
        let ways = self.job_ways(task).into_iter();
        let mut examples: Vec<&TaskExample> = ways.flat_map(|way| &way.examples).collect();
        examples.sort_by_key(|e| !content::commands().is_job_example(&task.id, &e.command));
        let mut shown = Vec::new();
        examples.retain(|example| {
            let new = !shown.contains(&&example.command);
            shown.push(&example.command);
            new
        });
        examples
    }

    /// İşin bu sistemdeki yolları, bankadaki sırayla. Diske bakmaz.
    fn ways_that_fit<'a>(&self, task: &'a TaskEntry) -> Vec<&'a TaskImplementation> {
        let ways = task.implementations.iter();
        ways.filter(|way| !way.examples.is_empty() && !self.fitting(&way.commands).is_empty())
            .collect()
    }

    /// İşin bu sistemdeki yolları. Komutu makinede bulunan yol başta gelir.
    fn job_ways<'a>(&self, task: &'a TaskEntry) -> Vec<&'a TaskImplementation> {
        let mut ways = self.ways_that_fit(task);
        if ways.len() > 1 && !self.is_foreign() {
            ways.sort_by_cached_key(|way| {
                let commands = self.fitting(&way.commands);
                !commands.iter().any(|command| self.is_here(command))
            });
        }
        ways
    }

    /// Komut bu işi bakılan sistemde yapanlardan mı? Arama bunu her komut ve
    /// her iş için sorar.
    pub(super) fn does_job(&self, command: &CommandEntry, task: &TaskEntry) -> bool {
        let mut ways = self.ways_that_fit(task).into_iter();
        ways.any(|way| way.commands.contains(&command.id)) && self.fits(command)
    }

    fn job_name<'a>(&self, task: &'a TaskEntry) -> &'a str {
        let name = content::commands().job(&task.id).unwrap_or(&task.name);
        name.pick(self.ui_lang().id())
    }

    pub(super) fn jobs_page(&self) -> Page {
        let mut page = Page::new(self.path_of(&PageId::Jobs), self.say(Msg::CmdJobsTitle))
            .subtitle(self.say(Msg::CmdJobsText));
        for (title, jobs) in self.jobs() {
            page.heading(title);
            for task in jobs {
                let Some(example) = self.job_examples(task).first().copied() else {
                    continue;
                };
                let command = self.for_this_user(&example.command);
                let explanation = self.explanation(&example.command, &example.explanation);
                page.row(
                    Row::new(
                        self.job_name(task),
                        Action::Open(PageId::Job(task.id.clone())),
                    )
                    .note(&command)
                    .tone(Tone::Code)
                    .blocks(vec![Block::Command(command), explanation]),
                );
            }
        }
        page
    }

    pub(super) fn job_page(&self, id: &str) -> Page {
        let tasks = &self.commands_bank.tasks;
        let Some(task) = tasks.iter().find(|task| task.id == id) else {
            return Page::default();
        };
        let ways = self.job_ways(task);
        let mut page = Page::new(self.path_of(&PageId::Jobs), self.job_name(task));
        page.heading(self.copied_or_put(Msg::CmdJobCommands));
        for example in self.job_examples(task) {
            let command = self.for_this_user(&example.command);
            let explanation = self.explanation(&example.command, &example.explanation);
            let mut row = Row::new(&command, Action::Copy(vec![command.clone()]))
                .blocks(vec![Block::Command(command), explanation])
                .verb(Msg::PageKeyCopy);
            row.title_tone = Tone::Code;
            page.row(row);
        }
        page.heading(self.say(Msg::CmdJobMore));
        let mut shown: Vec<&str> = Vec::new();
        for command in ways.iter().flat_map(|way| self.fitting(&way.commands)) {
            if !shown.contains(&command.id.as_str()) {
                shown.push(&command.id);
                page.row(self.command_row(command));
            }
        }
        page
    }

    // --------------------------------------------------------------- Komut

    pub(super) fn command_row(&self, command: &CommandEntry) -> Row {
        let guide = Action::Open(PageId::Command(command.id.clone()));
        Row::new(&command.name, guide)
            .note(self.command_note(command))
            .blocks(self.command_brief(command))
    }

    /// Komut ne işe yarar, birkaç sözcükle.
    pub(super) fn command_note(&self, command: &CommandEntry) -> String {
        let text = content::commands().command(&command.id);
        let text = text.unwrap_or(&command.summary).pick(self.ui_lang().id());
        plain(text).trim_end_matches('.').into()
    }

    /// Satırın altında görünen: en kolay örnek ve anlamı.
    fn command_brief(&self, command: &CommandEntry) -> Vec<Block> {
        match self.examples_of(command).first() {
            Some(example) => vec![
                Block::Command(self.as_typed(command, example)),
                self.explanation(&example.command, &example.explanation),
            ],
            None => Vec::new(),
        }
    }

    /// Komutun bu sistemdeki örnekleri, kolaydan zora: bankadakiler ve
    /// Nova'nın kendi ekledikleri.
    pub(super) fn examples_of<'a>(&self, command: &'a CommandEntry) -> Vec<&'a CommandExample> {
        let mut examples = self.examples_here(&command.examples);
        examples.extend(content::commands().more(&command.id, self.system()));
        easiest_first(&mut examples);
        examples
    }

    /// Örneğin adı.
    fn example_name(&self, example: &CommandExample) -> String {
        let name = content::commands().example(&example.command);
        plain(name.unwrap_or(&example.title).pick(self.ui_lang().id()))
    }

    /// Örnek ne yapar; `known` bankadaki açıklamasıdır.
    fn explanation(&self, command: &str, known: &LocalizedString) -> Block {
        let text = content::commands().explanation(command).unwrap_or(known);
        rich(text.pick(self.ui_lang().id()))
    }

    /// Bu sistemin örnekleri, kolaydan zora.
    pub(super) fn examples_here<'a>(
        &self,
        examples: &'a [CommandExample],
    ) -> Vec<&'a CommandExample> {
        let os = self.system().bank_os();
        let works =
            |example: &&CommandExample| content::commands().works(&example.command, self.system());
        let own = |e: &&CommandExample| e.platforms.iter().any(|p| p == os) && works(e);
        let general = |e: &&CommandExample| e.platforms.is_empty() && works(e);
        let mut here: Vec<&CommandExample> = match self.system() {
            // Genel örnekler Unix kabuğu içindir.
            System::Windows => examples.iter().filter(own).collect(),
            _ => examples.iter().filter(|e| own(e) || general(e)).collect(),
        };
        if here.is_empty() {
            here = examples.iter().filter(general).collect();
        }
        if here.is_empty() {
            here = examples.iter().collect();
        }
        easiest_first(&mut here);
        here
    }

    /// Yöneticiyken ve sudo kurulu değilken `sudo` yazılmaz: yeni kurulan
    /// Debian sunucuda böyledir. Seçeneği varsa kalır; `sudo -u postgres psql`
    /// onsuz yazılamaz.
    pub(super) fn for_this_user(&self, command: &str) -> String {
        let host = &self.install_host;
        if self.is_foreign() || !host.root || host.sudo {
            return command.into();
        }
        let mut text = String::new();
        let mut kept = 0;
        for (at, sudo) in command.match_indices("sudo ") {
            let (before, after) = (&command[..at], at + sudo.len());
            let begins = |sign: &&str| before.ends_with(sign);
            let begins = before.is_empty() || ["&& ", "| ", "; "].iter().any(begins);
            if begins && !command[after..].starts_with('-') {
                text.push_str(&command[kept..at]);
                kept = after;
            }
        }
        text + &command[kept..]
    }

    /// Örneğin kopyalanacak hâli. `sudo`yu anlatan sayfa onu gizlemez.
    fn as_typed(&self, command: &CommandEntry, example: &CommandExample) -> String {
        match command.name.as_str() {
            "sudo" => example.command.clone(),
            _ => self.for_this_user(&example.command),
        }
    }

    /// Enter ile `command` satırını kopyalayan örnek.
    pub(super) fn example_row(&self, example: &CommandExample, command: String) -> Row {
        let mut detail = vec![
            Block::Command(command.clone()),
            self.explanation(&example.command, &example.explanation),
        ];
        let output = example.output.as_deref().unwrap_or_default().trim_end();
        if !output.is_empty() {
            let label = self.say(Msg::CmdOutput).into();
            detail.push(Block::Para(label, Tone::Dim));
            let lines = output
                .lines()
                .map(|line| Block::Raw(line.into(), Tone::Text));
            detail.extend(lines);
        }
        Row::new(
            self.example_name(example),
            Action::Copy(vec![command.clone()]),
        )
        .note(command)
        .tone(Tone::Code)
        .blocks(detail)
        .verb(Msg::PageKeyCopy)
    }

    pub(super) fn command_page(&self, id: &str) -> Page {
        let Some(command) = self.command(id) else {
            return Page::default();
        };
        let mut page = Page::new(self.path_of(&PageId::Command(id.into())), &command.name)
            .subtitle(sentence(&self.command_note(command)));
        page.detail_rows = Some(if self.is_tall() { 9 } else { 6 });
        if matches!(command.risk, RiskLevel::Dangerous | RiskLevel::Destructive) {
            page.text.push(self.effect_fact(command));
        }
        if let Some(owner) = self.owner_of(command) {
            let text = self.say_with(Msg::CmdOfOther, &[("system", owner)]);
            page.text.push(Block::Para(text, Tone::Warn));
            if let Some(system) = home_of(command) {
                let title = self.say_with(Msg::SystemLook, &[("system", system.name())]);
                page.row(Row::new(title, Action::View(system)).note(self.say(Msg::SystemOthers)));
            }
        } else if self.can_be_missing(command) && !self.is_here(command) {
            match self.missing_row(command) {
                Some(row) => page.row(row),
                None => {
                    let text = self.say(Msg::CmdMissing).into();
                    page.text.push(Block::Para(text, Tone::Dim));
                }
            }
        }

        page.heading(self.copied_or_put(Msg::CmdExamples));
        for example in self.examples_of(command) {
            page.row(self.example_row(example, self.as_typed(command, example)));
        }

        page.heading(self.say(Msg::CmdMore));
        if self.can_practice(command) {
            page.row(
                Row::new(
                    self.say(Msg::CmdPractice),
                    Action::Practice(command.id.clone()),
                )
                .note(self.say(Msg::CmdPracticeHere))
                .detail(self.say(Msg::CmdPracticeText))
                .verb(Msg::PageKeyTry),
            );
        }
        if !self.command_story(command).is_empty() {
            page.row(
                Row::new(
                    self.say(Msg::CmdDetail),
                    Action::Open(PageId::CommandDetail(command.id.clone())),
                )
                .note(self.say(Msg::CmdDetailNote))
                .verb(Msg::PageKeyRead),
            );
        }
        for similar in self.fitting(&command.related).into_iter().take(SIMILAR_MAX) {
            let mut row = self.command_row(similar);
            row.title = self.say_with(Msg::CmdSimilar, &[("name", &similar.name)]);
            page.row(row);
        }
        let (title, note) = match self.in_cheat_sheet(&command.id) {
            true => (Msg::CmdSheetRemove, ""),
            false => (Msg::CmdSheetAdd, self.say(Msg::CmdSheetAddNote)),
        };
        page.row(
            Row::new(self.say(title), Action::ToggleSheet(command.id.clone()))
                .note(note)
                .detail(self.say(Msg::CmdSheetAddDetail))
                .verb(Msg::PageKeyChange),
        );
        page
    }

    /// Geniş pencerede satırın yanında: komutun anlamı ve ilk örnekleri.
    pub(super) fn command_preview(&self, id: &str) -> Vec<Block> {
        let Some(command) = self.command(id) else {
            return Vec::new();
        };
        let mut blocks = vec![
            Block::Title(command.name.clone()),
            Block::Para(sentence(&self.command_note(command)), Tone::Text),
            Block::Gap,
            self.effect_fact(command),
        ];
        for example in self.examples_of(command) {
            blocks.push(Block::Gap);
            blocks.push(Block::Para(self.example_name(example), Tone::Dim));
            blocks.push(Block::Command(self.as_typed(command, example)));
        }
        blocks
    }

    fn effect_fact(&self, command: &CommandEntry) -> Block {
        let (text, warns) = match command.risk {
            RiskLevel::Safe => (Msg::CmdEffectSafe, false),
            RiskLevel::Caution => (Msg::CmdEffectCaution, false),
            RiskLevel::Dangerous => (Msg::CmdEffectDangerous, true),
            RiskLevel::Destructive => (Msg::CmdEffectDestructive, true),
        };
        Block::Fact {
            label: self.say(Msg::CmdEffect).into(),
            mark: warns.then_some(Mark::Warn),
            value: self.say(text).into(),
            tone: if warns { Tone::Warn } else { Tone::Text },
        }
    }

    /// Kabuğun kendi komutları her zaman vardır.
    fn can_be_missing(&self, command: &CommandEntry) -> bool {
        let own = matches!(
            command.kind.as_deref(),
            Some("shell_builtin" | "powershell_cmdlet")
        );
        !own && !self.is_foreign()
    }

    fn is_here(&self, command: &CommandEntry) -> bool {
        !self.can_be_missing(command) || (self.world.find)(&command.name).is_some()
    }

    /// Kurulu olmayan komutu kurmanın yolu: Mağaza ya da kopyalanacak komut.
    fn missing_row(&self, command: &CommandEntry) -> Option<Row> {
        let entries = self.store.entries().iter();
        let entry = entries
            .filter(|entry| entry.executable == command.name)
            .find(|entry| self.installable(entry));
        if let Some(entry) = entry {
            let app = Action::Open(PageId::App(entry.id.clone()));
            return Some(Row::new(self.say(Msg::AppInstall), app).note(self.say(Msg::CmdNotHere)));
        }
        let line = self.for_this_user(&self.command_install_line(command)?);
        Some(
            Row::new(
                self.say(Msg::CmdInstallCopy),
                Action::Copy(vec![line.clone()]),
            )
            .note(self.say(Msg::CmdNotHere))
            .blocks(vec![Block::Command(line)])
            .verb(Msg::PageKeyCopy),
        )
    }

    // ------------------------------------------------------ Ayrıntılı anlatım

    pub(super) fn command_detail_page(&self, id: &str) -> Page {
        let Some(command) = self.command(id) else {
            return Page::default();
        };
        let mut page = Page::new(self.path_of(&PageId::Command(id.into())), "");
        page.reading = true;
        page.text = vec![Block::Title(command.name.clone())];
        page.text.extend(self.command_story(command));
        page.row(Row::new(self.say(Msg::CmdBackToExamples), Action::Back).verb(Msg::PageKeyGo));
        page
    }

    /// Açıklama, yazılışı, seçenekleri ve sık yapılan hatalar.
    fn command_story(&self, command: &CommandEntry) -> Vec<Block> {
        let language = self.ui_lang().id();
        let mut blocks = blocks_of(command.description.pick(language));
        if !command.syntax.trim().is_empty() {
            blocks.push(Block::Gap);
            blocks.push(Block::Fact {
                label: self.say(Msg::CmdSyntax).into(),
                mark: None,
                value: command.syntax.trim().into(),
                tone: Tone::Code,
            });
        }
        let mut section = |title: Msg, content: Vec<Block>| {
            if !content.is_empty() {
                blocks.push(Block::Gap);
                blocks.push(Block::Title(self.say(title).into()));
                blocks.extend(content);
            }
        };
        section(Msg::CmdWhen, blocks_of(command.when_to_use.pick(language)));
        let options: Vec<Vec<super::Parts>> = command
            .flags
            .iter()
            .map(|option| {
                let names = [Some(option.flag.as_str()), option.long.as_deref()];
                let names: Vec<&str> = names.into_iter().flatten().collect();
                vec![
                    vec![(names.join(", "), Tone::Code)],
                    parts_of(option.meaning.pick(language)),
                ]
            })
            .collect();
        let options = match options.is_empty() {
            true => Vec::new(),
            false => vec![Block::Table {
                head: Vec::new(),
                rows: options,
            }],
        };
        section(Msg::CmdOptions, options);
        let mistakes = command.common_mistakes.iter();
        let mistakes = mistakes.map(|text| Block::Rich {
            lead: "• ".into(),
            parts: parts_of(text.pick(language)),
        });
        section(Msg::CmdMistakes, mistakes.collect());
        if blocks.first() == Some(&Block::Gap) {
            blocks.remove(0);
        }
        blocks
    }
}

/// Düzeyi yazılmamış örnek kolay sayılmaz, zor da sayılmaz.
fn easiest_first(examples: &mut [&CommandExample]) {
    examples.sort_by_key(|example| {
        let level = example.difficulty.filter(|level| level.is_specified());
        level.map_or(1, |level| level.sort_key())
    });
}
