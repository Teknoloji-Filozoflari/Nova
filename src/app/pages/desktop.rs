//! Masaüstü uygulamaları: türleri, uygulamanın sayfası ve bu bilgisayarda
//! kurulu olanlar.

use super::apps::sentence;
use super::{Action, App, Block, Item, Mark, Page, PageId, Row, Tone};
use crate::app::work::{Goal, State, Step, Work, WorkItem};
use crate::content;
use crate::content::desktop::{DesktopApp, Kind};
use crate::content::settings::Task;
use crate::desktop::{self, Program, Source};
use crate::i18n::Msg;
use crate::machine::{Role, System};

/// Bizim uygulamalarımızın türü.
const OURS: &str = "ours";
/// Sunucuya kurulan uygulamaların ayar klasörü ve işlerinin ön adı.
const HOSTING: &str = "hosting";
const SERVER: &str = "server-";

/// Bu adımlar kurulu olanın yerine mi geçer? AppImage ile paket yan yana durur.
fn renews(steps: &[Step], copies: &[&Program]) -> bool {
    let image = steps.iter().any(|step| matches!(step, Step::Image(..)));
    copies
        .iter()
        .all(|copy| (copy.source == Source::AppImage) == image)
}

/// Paketi kuran aracın adı.
fn tool_name(source: Source) -> &'static str {
    match source {
        Source::Apt => "apt",
        Source::Dnf => "dnf",
        Source::Pacman => "pacman",
        Source::Zypper => "zypper",
        Source::Flatpak | Source::SystemFlatpak => "Flatpak",
        Source::Snap => "snap",
        Source::Brew => "Homebrew",
        Source::Winget => "winget",
        Source::Registry => "Windows",
        Source::Appx => "Microsoft Store",
        Source::AppImage => "AppImage",
        Source::Folder | Source::Release => "",
    }
}

impl App {
    /// Bakılan sistemde görünen uygulamalar: kurulabilenler ve kurulu olanlar.
    pub(super) fn desktop_apps(&self) -> Vec<&'static DesktopApp> {
        if self.role() == Role::Server || !desktop::is_known(self.system()) {
            return Vec::new();
        }
        let host = self.shown_host();
        let apps = content::desktop().apps().iter();
        apps.filter(|app| {
            app.web || desktop::install(app, &host).is_some() || self.copies(app).next().is_some()
        })
        .collect()
    }

    /// Uygulamanın bu bilgisayardaki kurulu hâlleri; aynı uygulama hem paket
    /// hem Flatpak olarak kurulmuş olabilir.
    pub(super) fn copies<'a>(&'a self, app: &'a DesktopApp) -> impl Iterator<Item = &'a Program> {
        let programs = self.own_programs().iter();
        programs.filter(|program| program.app.as_deref() == Some(app.id.as_str()))
    }

    /// Kendi uygulamalarımızı sunucuya kuran işler.
    fn server_tasks(&self) -> Vec<&'static Task> {
        let folders = content::settings().folders.iter();
        let tasks = folders.filter(|folder| folder.id == HOSTING);
        tasks
            .flat_map(|folder| self.tasks_here(&folder.tasks))
            .filter(|task| task.id.starts_with(SERVER))
            .collect()
    }

    /// Mağazanın başındaki satırlar: pencereli uygulamalar ve bizimkiler.
    pub(super) fn desktop_rows(&self) -> Vec<Row> {
        let apps = self.desktop_apps();
        let mut rows = Vec::new();
        if !apps.is_empty() {
            rows.push(
                Row::new(self.say(Msg::DeskTitle), Action::Open(PageId::Desktop))
                    .count(apps.len())
                    .note(self.say(Msg::DeskNote)),
            );
        }
        let ours = content::desktop().kinds().iter();
        let ours = ours.filter(|kind| kind.id == OURS);
        rows.extend(ours.filter_map(|kind| self.desktop_kind_row(kind, &apps)));
        rows
    }

    /// Türün satırı; burada içi boşsa `None`.
    fn desktop_kind_row(&self, kind: &Kind, apps: &[&DesktopApp]) -> Option<Row> {
        let language = self.ui_lang().id();
        let names = apps.iter().filter(|app| app.kind == kind.id);
        let mut names: Vec<&str> = names.map(|app| app.name.as_str()).collect();
        if names.is_empty() && kind.id == OURS {
            // Sunucuda bizimkilerin yalnızca sunucu hâlleri vardır.
            let tasks = self.server_tasks();
            names.extend(tasks.iter().filter_map(|task| server_name(task)));
        }
        if names.is_empty() {
            return None;
        }
        let page = PageId::DesktopKind(kind.id.clone());
        let row = Row::new(kind.title.pick(language), Action::Open(page));
        Some(match kind.id == OURS {
            true => row.note(names.join(", ")).detail(kind.note.pick(language)),
            false => row
                .count(names.len())
                .note(kind.note.pick(language))
                .detail(names.join(", ")),
        })
    }

    pub(super) fn desktop_page(&self) -> Page {
        let apps = self.desktop_apps();
        let subtitle = self.say_with(Msg::StoreSub, &[("n", &apps.len().to_string())]);
        let mut page =
            Page::new(self.path_of(&PageId::Desktop), self.say(Msg::DeskTitle)).subtitle(subtitle);
        page.items.extend(self.programs_row().map(Item::from));
        page.heading(self.say(Msg::StoreByKind));
        for kind in content::desktop().kinds() {
            let row = self.desktop_kind_row(kind, &apps);
            page.items.extend(row.map(Item::from));
        }
        page
    }

    pub(super) fn desktop_kind_page(&self, id: &str) -> Page {
        let mut kinds = content::desktop().kinds().iter();
        let Some(kind) = kinds.find(|kind| kind.id == id) else {
            return Page::default();
        };
        let language = self.ui_lang().id();
        let path = self.path_of(&PageId::DesktopKind(id.into()));
        let mut page =
            Page::new(path, kind.title.pick(language)).subtitle(kind.note.pick(language));
        for app in self.desktop_apps() {
            if app.kind == id {
                page.row(self.desktop_row(app));
            }
        }
        let tasks = match id {
            OURS => self.server_tasks(),
            _ => Vec::new(),
        };
        if !tasks.is_empty() {
            page.heading(self.say(Msg::DeskServer));
        }
        for task in tasks {
            page.row(self.task_row(task, None));
        }
        page
    }

    /// Listelerdeki uygulama satırı.
    pub(super) fn desktop_row(&self, app: &DesktopApp) -> Row {
        let installed = self.copies(app).next().is_some();
        let about = app.about.pick(self.ui_lang().id());
        let mut note = about.trim_end_matches('.').to_string();
        if app.is_preview() {
            note = format!("{note}, {}", self.say(Msg::DeskPreview));
        }
        Row::new(
            app.name.as_str(),
            Action::Open(PageId::DesktopApp(app.id.clone())),
        )
        .mark(installed.then_some(Mark::Done))
        .note(note)
    }

    /// Listedeki uygulamanın sayfası: kur, yenile, kaldır.
    pub(super) fn desktop_app_page(&self, id: &str) -> Page {
        let mut page = Page::new(self.path_above(), "");
        page.reading = true;
        let Some(app) = content::desktop().app(id) else {
            page.row(self.to_list_row());
            return page;
        };
        let copies: Vec<&Program> = self.copies(app).collect();
        let way = desktop::install(app, &self.shown_host());
        let about = app.about.pick(self.ui_lang().id());
        page.text = vec![
            Block::Title(app.name.clone()),
            Block::Para(sentence(about), Tone::Text),
        ];
        if app.is_preview() {
            let note = self.say(Msg::DeskPreviewNote).into();
            page.text.push(Block::Para(note, Tone::Warn));
        }
        page.text.push(Block::Gap);
        if app.web {
            let from = self.say(Msg::DeskWeb);
            page.text.push(self.fact(Msg::FactFrom, from, Tone::Text));
            page.text
                .push(self.fact(Msg::FactSite, &app.site, Tone::Dim));
            let visit = Action::Visit(app.site.clone());
            page.row(Row::new(self.say(Msg::DeskVisit), visit).verb(Msg::PageKeyOpen));
            return page;
        }
        page.text.extend(self.program_fact(!copies.is_empty()));
        let from = match (&copies[..], &way) {
            ([], Some((source, _))) => self.origin(*source),
            ([], None) => self.say(Msg::FromSite).into(),
            (copies, _) => self.tools_of(copies),
        };
        page.text.push(self.fact(Msg::FactFrom, &from, Tone::Text));
        page.text
            .push(self.fact(Msg::FactSite, &app.site, Tone::Dim));

        let work = desktop::work_id(app);
        let mut ids: Vec<String> = copies.iter().map(|program| program.id()).collect();
        ids.push(work.clone());
        let ids: Vec<&str> = ids.iter().map(String::as_str).collect();
        let (working, running) = self.work_row_for(&ids).unzip();
        page.items.extend(working.map(Item::from));
        let free = running != Some(true);
        match way {
            Some((source, steps)) if copies.is_empty() => {
                self.offer_install(&mut page, work, source, &steps, free);
            }
            // Depoda olmayan uygulamayı sistem güncellemesi yenilemez.
            // Başka türden kurulmuşsa yenilemez, yanına ikincisini koyardı.
            Some((Source::Release, steps)) if free && renews(&steps, &copies) => {
                let ask = self.ask_first(Goal::Update, work);
                let row = Row::new(self.say(Msg::AppUpdate), ask);
                page.row(row.note(self.say(Msg::AppUpdateNote)));
            }
            _ => {}
        }
        for program in copies.iter().filter(|_| free) {
            let note = match copies.len() {
                1 => self.say(Msg::AppUninstallNote).into(),
                _ => self.tools_of(&[program]),
            };
            page.items
                .extend(self.remove_row(program, &note).map(Item::from));
        }
        let name = format!("{SERVER}{}", app.id);
        for task in self.server_tasks() {
            if task.id == name {
                page.row(self.task_row(task, None));
            }
        }
        page
    }

    /// Kurma satırı ve çalışacak komutlar.
    fn offer_install(
        &self,
        page: &mut Page,
        work: String,
        source: Source,
        steps: &[Step],
        free: bool,
    ) {
        let rights = self.rights_for(steps);
        page.text.extend(self.rights_fact(rights));
        let commands = steps.iter().filter_map(Step::shown);
        let commands: Vec<String> = commands.map(|text| rights.command(text)).collect();
        page.text.push(Block::Gap);
        let by_nova = (source == Source::Release).then_some(Msg::StoreByNova);
        let image = steps.iter().any(|step| matches!(step, Step::Image(..)));
        let image = image.then_some(Msg::DeskImageNote);
        let brew = self.needs_brew(steps.iter()).then_some(Msg::StoreNeedsBrew);
        let lines = commands.iter().cloned().map(Block::Command);
        page.text.extend(lines);
        for note in by_nova.into_iter().chain(image).chain(brew) {
            page.text
                .push(Block::Para(self.say(note).into(), Tone::Dim));
        }
        page.items.extend(self.as_root_row(rights).map(Item::from));
        if free && !self.is_foreign() && rights.may_try() {
            let note = match steps.iter().any(Step::uses_sudo) {
                true => Msg::StoreAsksPassword,
                false => Msg::StoreNoPassword,
            };
            let install = Action::Start {
                goal: Goal::Install,
                ids: vec![work],
            };
            let row = Row::new(self.say(Msg::AppInstall), install);
            page.row(row.note(self.say(note)).verb(Msg::PageKeyInstall));
        }
        // İndirilen dosyayı kuran komut tek başına çalışmaz.
        if source != Source::Release {
            page.items.extend(self.copy_row(commands).map(Item::from));
        }
    }

    fn ask_first(&self, goal: Goal, id: String) -> Action {
        Action::Open(PageId::Confirm {
            goal,
            ids: vec![id],
        })
    }

    fn remove_row(&self, program: &Program, note: &str) -> Option<Row> {
        desktop::removal(program, &self.shown_host())?;
        let ask = self.ask_first(Goal::Remove, program.id());
        Some(Row::new(self.say(Msg::AppUninstall), ask).note(note))
    }

    /// "şimdi  Kurulu"; başka bir sisteme bakarken bilinmez.
    fn program_fact(&self, installed: bool) -> Option<Block> {
        if self.is_foreign() {
            return None;
        }
        Some(if installed {
            self.installed_fact()
        } else if self.looking_for_programs() {
            self.fact(Msg::FactNow, self.say(Msg::AppsUpdatesLooking), Tone::Dim)
        } else {
            self.fact(Msg::FactNow, self.say(Msg::FactNotInstalled), Tone::Text)
        })
    }

    /// Kurulurken nereden gelir?
    fn origin(&self, source: Source) -> String {
        match source {
            Source::Apt | Source::Dnf | Source::Pacman | Source::Zypper => {
                let system = self.system().name();
                self.say_with(Msg::FromSystem, &[("system", system)])
            }
            Source::Flatpak | Source::SystemFlatpak => "Flathub".into(),
            Source::Snap => "Snap Store".into(),
            Source::Release => self.say(Msg::FromNova).into(),
            source => tool_name(source).into(),
        }
    }

    /// Kurulu hâllerini kuran araçlar: "apt, Flatpak".
    fn tools_of(&self, copies: &[&Program]) -> String {
        let mut names: Vec<&str> = Vec::new();
        for program in copies {
            let name = match program.source {
                Source::Folder => self.say(Msg::DeskFolder),
                source => tool_name(source),
            };
            if !names.contains(&name) {
                names.push(name);
            }
        }
        names.join(", ")
    }

    // ---------------------------------------------------- Kurulu olanlar

    /// Kurulu olanların satırı; yalnızca bu bilgisayarda.
    pub(super) fn programs_row(&self) -> Option<Row> {
        if self.is_foreign() || self.desktop_apps().is_empty() {
            return None;
        }
        let count = self.installed_rows().len();
        let row = Row::new(self.say(Msg::DeskHere), Action::Open(PageId::Programs))
            .note(self.say(Msg::DeskHereNote));
        Some(if count > 0 { row.count(count) } else { row })
    }

    pub(super) fn programs_page(&self) -> Page {
        let title = self.say(Msg::DeskHere);
        let mut page = Page::new(self.path_of(&PageId::Programs), title);
        let rows = self.installed_rows();
        if rows.is_empty() {
            let why = match self.looking_for_programs() {
                true => Msg::DeskLooking,
                false => Msg::DeskNone,
            };
            page.text = vec![Block::Para(self.say(why).into(), Tone::Text)];
        } else {
            page = page.subtitle(self.say(Msg::DeskHereSub));
        }
        page.items.extend(rows.into_iter().map(Item::from));
        page
    }

    /// Kurulu her uygulama bir kez; iki yoldan kurulanın notunda ikisi de
    /// yazar.
    fn installed_rows(&self) -> Vec<Row> {
        let mut rows: Vec<(Row, Vec<&Program>)> = Vec::new();
        for program in self.own_programs() {
            let row = self.installed_row(program);
            match rows
                .iter_mut()
                .find(|(other, _)| other.action == row.action)
            {
                Some((_, copies)) => copies.push(program),
                None => rows.push((row, vec![program])),
            }
        }
        rows.into_iter()
            .map(|(row, copies)| row.note(self.tools_of(&copies)))
            .collect()
    }

    fn installed_row(&self, program: &Program) -> Row {
        let page = match program.listed() {
            Some(app) => PageId::DesktopApp(app.id.clone()),
            None => PageId::Program(program.id()),
        };
        Row::new(program.name.as_str(), Action::Open(page))
    }

    /// Listede olmayan kurulu uygulamalar: arama için.
    pub(super) fn unlisted_programs(&self) -> impl Iterator<Item = &Program> {
        let programs = self.own_programs().iter();
        programs.filter(|program| program.listed().is_none())
    }

    pub(super) fn unlisted_row(&self, id: &str) -> Option<Row> {
        let mut programs = self.unlisted_programs();
        let program = programs.find(|program| program.id() == id)?;
        let row = self.installed_row(program).mark(Some(Mark::Done));
        Some(row.note(self.tools_of(&[program])))
    }

    /// Listede olmayan kurulu uygulamanın sayfası.
    pub(super) fn program_page(&self, id: &str) -> Page {
        let mut page = Page::new(self.path_above(), "");
        page.reading = true;
        let mut programs = self.own_programs().iter();
        let Some(program) = programs.find(|program| program.id() == id) else {
            // Az önce kaldırıldı.
            page.text.extend(self.program_fact(false));
            page.row(self.to_list_row());
            return page;
        };
        page.text = vec![Block::Title(program.name.clone()), Block::Gap];
        page.text.extend(self.program_fact(true));
        let from = self.tools_of(&[program]);
        page.text.push(self.fact(Msg::FactFrom, &from, Tone::Text));
        let (working, running) = self.work_row_for(&[id]).unzip();
        page.items.extend(working.map(Item::from));
        if running == Some(true) {
            return page;
        }
        match self.remove_row(program, self.say(Msg::AppUninstallNote)) {
            Some(row) => page.row(row),
            None => {
                let why = self.say(Msg::WorkNothing).into();
                page.text.push(Block::Para(why, Tone::Warn));
                page.row(self.to_list_row());
            }
        }
        page
    }

    /// Az önce kurulan uygulama nerede bulunur?
    pub(super) fn where_it_is(&self, work: &Work, item: &WorkItem) -> Option<&'static str> {
        let new = work.goal == Goal::Install && item.state == State::Done;
        desktop::app_of(&item.id).filter(|_| new)?;
        Some(self.say(match self.machine.system {
            System::Windows => Msg::DeskFindWindows,
            System::MacOs => Msg::DeskFindMac,
            _ => Msg::DeskFindLinux,
        }))
    }
}

/// "server-izlek" işinin kurduğu uygulamanın adı.
fn server_name(task: &Task) -> Option<&'static str> {
    let id = task.id.strip_prefix(SERVER)?;
    match content::desktop().app(id) {
        Some(app) => Some(&app.name),
        // Sahife yalnızca sunucuda çalışır.
        None => (id == "sahife").then_some("Sahife"),
    }
}
