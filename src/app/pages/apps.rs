//! Uygulamalarım ve kurulu bir uygulamanın sayfası.

use super::store::site_of;
use super::{Action, App, Block, Item, Page, PageId, Row, Tone};
use crate::app::work::Goal;
use crate::catalog::CatalogEntry;
use crate::command_line;
use crate::config::{EntryOrigin, LaunchKind, ToolAction};
use crate::content;
use crate::detection::InstalledStatus;
use crate::i18n::Msg;
use crate::store::StoreEntry;

/// Az uygulamada ara başlık yer kaplar, işe yaramaz.
const HEADINGS_FROM: usize = 9;
/// Son açılanlardan en çok bu kadarı başa gelir.
const RECENT_FIRST: usize = 5;

/// Kurulu bir uygulama. İki kayıttan en az biri vardır.
#[derive(Clone, Copy)]
pub(crate) struct MyApp<'a> {
    /// Nova'nın açabildiği araç.
    pub tool: Option<&'a CatalogEntry>,
    pub store: Option<&'a StoreEntry>,
}

impl<'a> MyApp<'a> {
    /// Sayfasının kimliği: Mağaza kimliği, Mağazada yoksa araç kimliği.
    pub(super) fn id(&self) -> &'a str {
        match (self.store, self.tool) {
            (Some(store), _) => &store.id,
            (None, Some(tool)) => &tool.id,
            (None, None) => "",
        }
    }

    /// Açarken, sabitlerken ve geçmişte kullanılan kimlik.
    fn tool_id(&self) -> &'a str {
        self.tool.map_or_else(|| self.id(), |tool| &tool.id)
    }

    pub(super) fn executable(&self) -> &'a str {
        match (self.tool, self.store) {
            (Some(tool), _) => &tool.executable,
            (None, Some(store)) => &store.executable,
            (None, None) => "",
        }
    }

    /// Hep aynı argümanlarla açılan programı onlarsız başlatmanın anlamı yoktur.
    pub(super) fn args(&self) -> &'a [String] {
        self.tool.map_or(&[], |tool| &tool.args)
    }

    /// Bu argümanlarla çalışan komut.
    fn command_with(&self, args: &[String]) -> String {
        let args = args.iter().map(String::as_str);
        command_line::join(std::iter::once(self.executable()).chain(args))
    }

    /// Düz açılır mı? `gh` gibi araçların her açılışı bir seçenek ister.
    fn opens_plainly(&self) -> bool {
        let ways = self.ways();
        self.opens() && (ways.is_empty() || ways.iter().any(|way| way.args.is_empty()))
    }

    /// Çalıştırılır mı? Bazı araçlar yalnızca yazı basar ya da kabuğa
    /// eklenir; onları argümansız başlatmanın anlamı yoktur.
    fn opens(&self) -> bool {
        self.tool.is_none_or(|tool| {
            !matches!(
                tool.launch_kind,
                LaunchKind::CommandHelp | LaunchKind::ShellIntegrationInfo
            )
        })
    }

    fn ways(&self) -> &'a [ToolAction] {
        self.tool.map_or(&[], |tool| &tool.actions)
    }

    /// Ek bilgi olarak okunacak sabit metin.
    fn text(&self) -> Option<&'a str> {
        let tool = self.tool?;
        tool.help_text.as_deref().or(tool.info_text.as_deref())
    }

    fn site(&self) -> Option<&'a str> {
        if let Some(store) = self.store {
            return Some(site_of(store));
        }
        let tool = self.tool?;
        let site = tool.project_url.as_deref().or(tool.repo_url.as_deref())?;
        Some(site.trim_start_matches("https://").trim_end_matches('/'))
    }
}

/// Aynı program mı? Hazır argümanla çalışan araç (`curl` ile hız testi)
/// programın kendisi sayılmaz.
fn same_program(tool: &CatalogEntry, store: &StoreEntry) -> bool {
    tool.id == store.id
        || (tool.executable == store.executable && tool.launch_kind != LaunchKind::CustomCommand)
}

impl App {
    pub(super) fn apps_page(&self) -> Page {
        let title = self.say(Msg::AppsTitle);
        let mut page = Page::new(self.path_of(&PageId::Apps), title);
        let apps = self.my_apps();
        if apps.is_empty() {
            page.text = vec![Block::Para(self.say(Msg::AppsNone).into(), Tone::Text)];
        } else {
            let way = match self.opens_here() {
                true => Msg::AppsHere,
                false => Msg::AppsElsewhere,
            };
            page = page.subtitle(self.say(way));
        }

        let first = apps.iter().filter(|app| self.rank(app).is_some()).count();
        let headings = apps.len() >= HEADINGS_FROM && first > 0 && first < apps.len();
        for (i, app) in apps.iter().enumerate() {
            match i {
                0 if headings => page.heading(self.say(Msg::AppsOften)),
                _ if headings && i == first => page.heading(self.say(Msg::AppsOthers)),
                _ => {}
            }
            page.row(self.my_app_row(app));
        }

        if !apps.is_empty() {
            page.heading(self.say(Msg::AppsCare));
            page.row(self.updates_row());
            page.row(self.move_apps_row());
        }
        let count = self.store.entries().len().to_string();
        page.row(
            Row::new(self.say(Msg::AppsGetMore), Action::Open(PageId::Store))
                .note(self.say_with(Msg::AppsCount, &[("n", &count)]))
                .detail(self.say(Msg::HomeStoreDetail)),
        );
        if apps.is_empty() {
            page.row(self.move_apps_row());
        }
        page.items.extend(self.programs_row().map(Item::from));
        page.row(
            Row::new(self.say(Msg::AppsAddOwn), Action::Open(PageId::AddTool))
                .note(self.say(Msg::AppsAddOwnNote)),
        );
        page
    }

    pub(super) fn my_app_row(&self, app: &MyApp) -> Row {
        let mut detail = vec![Block::Command(app.command_with(app.args()))];
        let others: Vec<&str> = app
            .ways()
            .iter()
            .filter(|way| !way.args.is_empty())
            .map(|way| self.way_title(way))
            .collect();
        if !others.is_empty() {
            let others = format!("→ {}", others.join(", "));
            detail.push(Block::Para(others, Tone::Dim));
        }
        let story = match (app.store, app.tool) {
            (Some(store), _) => self.store_story(store),
            // Listede kesilecek kadar uzunsa.
            (None, Some(_)) => Some(self.app_note(app))
                .filter(|note| note.chars().count() > 46)
                .map(|note| sentence(&note)),
            (None, None) => None,
        };
        detail.extend(story.map(|text| Block::Para(text, Tone::Dim)));
        Row::new(self.app_name(app), self.open_action(app))
            .note(self.app_note(app))
            .blocks(detail)
            .info(Action::Open(PageId::App(app.id().into())))
    }

    /// Enter'da ne olur? Düz açılamayan araçta seçenekleri, çalıştırmanın
    /// anlamlı olmadığı araçta kullanımı gelir.
    fn open_action(&self, app: &MyApp) -> Action {
        if app.opens_plainly() {
            return Action::Launch {
                id: app.tool_id().into(),
                way: None,
            };
        }
        if app.opens() {
            return Action::Open(PageId::App(app.id().into()));
        }
        Action::Open(match self.guide_for(app.executable()) {
            Some(command) => PageId::Command(command.into()),
            None => PageId::App(app.id().into()),
        })
    }

    pub(super) fn app_page(&self, id: &str) -> Page {
        let installed = match self.is_foreign() {
            true => None,
            false => self.my_app(id),
        };
        let mut page = match (installed, self.store.get_by_id(id)) {
            (Some(app), _) => self.my_app_page(&app),
            (None, Some(entry)) => self.store_app_page(entry),
            (None, None) => Page::default(),
        };
        // Uygulama şu an kuruluyorsa ya da kurulamadıysa sayfası o işe götürür.
        if let Some((row, running)) = self.work_row_for(&[id]) {
            let begins_work = |item: &Item| match item {
                Item::Row(row) => matches!(
                    row.action,
                    Action::Start { .. } | Action::Open(PageId::Confirm { .. })
                ),
                Item::Heading(_) => false,
            };
            page.items.retain(|item| !(running && begins_work(item)));
            page.items.insert(0, row.into());
        }
        page
    }

    fn my_app_page(&self, app: &MyApp) -> Page {
        let mut page = Page::new(self.path_above(), "");
        page.reading = true;
        page.text = vec![
            Block::Title(self.app_name(app).into()),
            Block::Para(sentence(&self.app_note(app)), Tone::Text),
            Block::Gap,
            self.installed_fact(),
            self.fact(Msg::FactCommand, &app.command_with(app.args()), Tone::Code),
        ];
        page.text.extend(
            app.site()
                .map(|site| self.fact(Msg::FactSite, site, Tone::Dim)),
        );
        // Rehberi olan aracın kullanımı orada, örnekleriyle anlatılır.
        let guide = self.guide_for(app.executable());
        if let Some(text) = app.text().filter(|_| guide.is_none()) {
            page.text.push(Block::Gap);
            page.text.extend(fixed_text(self.own_text(text)));
        }

        for row in self.open_rows(app) {
            page.row(row);
        }
        if let Some(row) = self.guide_row(app.executable()) {
            page.row(row);
        }
        if let Some(store) = app.store {
            self.add_care(&mut page, store);
        }
        let pin = match self.is_pinned(app.tool_id()) {
            true => Msg::AppUnpin,
            false => Msg::AppPin,
        };
        page.row(
            Row::new(self.say(pin), Action::Pin(app.tool_id().into())).verb(Msg::PageKeyChange),
        );
        if self.added_by_hand(app.tool_id()) {
            page.row(
                Row::new(
                    self.say(Msg::AppForget),
                    Action::Open(PageId::Forget(app.tool_id().into())),
                )
                .note(self.say(Msg::AppForgetNote)),
            );
        }
        page
    }

    /// Güncelleme, kaldırma ve sabitleme satırları. Program Nova'nın ya da bir paket
    /// yöneticisinin kurduğu yerde değilse ona dokunulmaz, yeri yazılır.
    fn add_care(&self, page: &mut Page, store: &StoreEntry) {
        let confirm = |goal, store: &StoreEntry| {
            Action::Open(PageId::Confirm {
                goal,
                ids: vec![store.id.clone()],
            })
        };
        let mut known = false;
        for (goal, title, note) in [
            (Goal::Update, Msg::AppUpdate, Msg::AppUpdateNote),
            (Goal::Remove, Msg::AppUninstall, Msg::AppUninstallNote),
        ] {
            if self.work_steps(goal, store).is_empty() {
                continue;
            }
            known = true;
            // Sabit pakete paket yöneticisi de dokunmaz.
            if goal != Goal::Update || self.is_held(store) != Some(true) {
                page.row(Row::new(self.say(title), confirm(goal, store)).note(self.say(note)));
            }
        }
        if let Some(held) = self.is_held(store) {
            let (goal, title, note) = match held {
                true => (Goal::Free, Msg::AppFree, Msg::AppFreeNote),
                false => (Goal::Hold, Msg::AppHold, Msg::AppHoldNote),
            };
            page.row(Row::new(self.say(title), confirm(goal, store)).note(self.say(note)));
        }
        if let Some(path) = (self.world.find)(&store.executable).filter(|_| !known) {
            let path = path.display().to_string();
            page.text.push(self.fact(Msg::FactPlace, &path, Tone::Dim));
            page.text.push(Block::Gap);
            page.text
                .push(Block::Para(self.say(Msg::AppByHand).into(), Tone::Dim));
        }
    }

    /// "Aç" satırı ya da aracın kendi seçenekleri.
    pub(super) fn open_rows(&self, app: &MyApp) -> Vec<Row> {
        let here = match self.opens_here() {
            true => Msg::AppOpenHere,
            false => Msg::AppOpenElsewhere,
        };
        let launch = |way| Action::Launch {
            id: app.tool_id().into(),
            way,
        };
        if app.ways().is_empty() {
            let row = Row::new(self.say(Msg::AppOpen), launch(None)).note(self.say(here));
            return if app.opens() { vec![row] } else { Vec::new() };
        }
        app.ways()
            .iter()
            .enumerate()
            .map(|(i, way)| {
                let row = Row::new(self.way_title(way), launch(Some(i)));
                if way.args.is_empty() {
                    row.note(self.say(here))
                } else {
                    row.note(app.command_with(&way.args)).tone(Tone::Code)
                }
            })
            .collect()
    }

    /// Açılış yolunun adı. Çoğu araçta ortak olanlar arayüzün dilindedir.
    fn way_title<'a>(&'a self, way: &'a ToolAction) -> &'a str {
        match way.id.as_str() {
            "open" if way.label == "Aç" => self.say(Msg::AppOpen),
            "resume" => self.say(Msg::AppResume),
            "logout" => self.say(Msg::AppLogout),
            "help" => self.say(Msg::AppHelp),
            _ => self.own_text(&way.label),
        }
    }

    /// Nova'nın kendi araç listesindeki metnin arayüzün dilindeki karşılığı.
    fn own_text<'a>(&self, text: &'a str) -> &'a str {
        content::tools().pick(text, self.ui_lang().id())
    }

    pub(super) fn app_name<'a>(&self, app: &MyApp<'a>) -> &'a str {
        match (app.store, app.tool) {
            (_, Some(tool)) if tool.origin == EntryOrigin::User => &tool.name,
            (Some(store), _) => &store.name,
            (None, Some(tool)) => self.tool_name(tool),
            (None, None) => "",
        }
    }

    /// Aracın listedeki adı. Kullanıcının verdiği ada dokunulmaz.
    pub(in crate::app) fn tool_name<'a>(&self, tool: &'a CatalogEntry) -> &'a str {
        match tool.origin {
            EntryOrigin::User => &tool.name,
            EntryOrigin::Builtin => self.own_text(&tool.name),
        }
    }

    /// Kurulu uygulamalar: sabitlenenler, son açılanlar, sonra ada göre.
    pub(crate) fn my_apps(&self) -> Vec<MyApp<'_>> {
        let hidden = self.hidden_tools();
        let tools = self.catalog.entries();
        let mut apps: Vec<MyApp> = tools
            .iter()
            .filter(|tool| tool.status == InstalledStatus::Installed && !hidden.contains(&tool.id))
            .map(|tool| MyApp {
                tool: Some(tool),
                store: self.store_entry_of(tool),
            })
            .collect();
        // Araç listesinde olmayan Mağaza uygulamaları; bir programı kuran
        // birkaç kayıt varsa ilki.
        for store in self.store.entries() {
            if self.store_status(&store.id) == InstalledStatus::Installed
                && !hidden.contains(&store.id)
                && !tools.iter().any(|tool| same_program(tool, store))
                && !apps.iter().any(|app| app.executable() == store.executable)
            {
                apps.push(MyApp {
                    tool: None,
                    store: Some(store),
                });
            }
        }
        apps.sort_by_cached_key(|app| {
            (
                self.rank(app).unwrap_or(usize::MAX),
                self.app_name(app).to_lowercase(),
            )
        });
        apps
    }

    /// Bu kimlikteki kurulu uygulama.
    pub(in crate::app) fn my_app(&self, id: &str) -> Option<MyApp<'_>> {
        self.my_apps()
            .into_iter()
            .find(|app| app.id() == id || app.tool_id() == id)
    }

    fn store_entry_of(&self, tool: &CatalogEntry) -> Option<&StoreEntry> {
        self.store.get_by_id(&tool.id).or_else(|| {
            let entries = self.store.entries().iter();
            entries.clone().find(|store| same_program(tool, store))
        })
    }

    /// Başa alınan uygulamanın yeri: sabitlenenler 0, son açılanlar sırayla.
    fn rank(&self, app: &MyApp) -> Option<usize> {
        let id = app.tool_id();
        if self.is_pinned(id) {
            return Some(0);
        }
        let recents = self.state.file.recents.iter().take(RECENT_FIRST);
        recents
            .map(|recent| &recent.id)
            .position(|recent| recent == id)
            .map(|i| i + 1)
    }

    fn is_pinned(&self, id: &str) -> bool {
        self.state.file.favorites.contains(id)
    }

    pub(super) fn toggle_pin(&mut self, id: &str) {
        let favorites = &mut self.state.file.favorites;
        let pinned = !favorites.remove(id);
        if pinned {
            favorites.insert(id.into());
        }
        if let Some(tool) = self
            .catalog
            .entries_mut()
            .iter_mut()
            .find(|tool| tool.id == id)
        {
            tool.favorite = pinned;
        }
        if self.persist_state().is_err() {
            self.report_unsaved();
        }
    }

    /// Rehberde bu programı anlatan komutun kimliği.
    pub(super) fn guide_for(&self, executable: &str) -> Option<&str> {
        let commands = &self.commands_bank.commands;
        let command = commands
            .iter()
            .find(|command| command.id == executable)
            .or_else(|| commands.iter().find(|command| command.name == executable))?;
        Some(&command.id)
    }

    /// Uygulama ne işe yarar, birkaç sözcükle.
    pub(super) fn app_note(&self, app: &MyApp) -> String {
        match (app.store, app.tool) {
            (Some(store), _) => self.store_note(store),
            (None, Some(tool)) => match content::tools().note(&tool.description) {
                Some(note) => note.pick(self.ui_lang().id()).into(),
                None => tool.description.trim_end_matches('.').into(),
            },
            (None, None) => String::new(),
        }
    }

    pub(super) fn fact(&self, label: Msg, value: &str, tone: Tone) -> Block {
        Block::Fact {
            label: self.say(label).into(),
            mark: None,
            value: value.into(),
            tone,
        }
    }
}

/// Sonunda nokta olan cümle.
pub(super) fn sentence(text: &str) -> String {
    let text = text.trim();
    if text.is_empty() || text.ends_with(['.', '?', '!', '…']) {
        text.into()
    } else {
        format!("{text}.")
    }
}

/// Katalogdaki sabit metin: girintili satırlar komuttur, hizaları korunur.
fn fixed_text(text: &str) -> Vec<Block> {
    let mut blocks: Vec<Block> = Vec::new();
    for line in text.trim_end().lines() {
        if line.trim().is_empty() {
            blocks.push(Block::Gap);
        } else if line.starts_with(' ') {
            blocks.push(Block::Raw(line.into(), Tone::Code));
        } else if let Some(Block::Para(open, _)) = blocks.last_mut() {
            // Katalogda elle bölünmüş cümle ekran enine göre yeniden bölünür.
            open.push(' ');
            open.push_str(line);
        } else {
            blocks.push(Block::Para(line.into(), Tone::Text));
        }
    }
    blocks
}
