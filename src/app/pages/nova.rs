//! Nova'nın kendi ayarları ve "Sistem değiştir".

use super::{Action, App, Block, Mark, Page, PageId, Role, Row, Setting, Tone, View};
use crate::app::fetch::NovaCheck;
use crate::app::work::reason;
use crate::config::state::{Prefs, StateWarning};
use crate::config::EntryOrigin;
use crate::i18n::{Language, Msg};
use crate::launcher::terminal::{find_adapter_by_name, inside_nova_desktop, TERMINALS};
use crate::machine::System;
use crate::store::step::Problem;
use crate::ui::UiTheme;

/// Seçeneğin satırı; geçerli olanın yanında ✓ durur.
fn choice(title: impl Into<String>, setting: Setting, chosen: bool) -> Row {
    Row::new(title, Action::Set(setting))
        .mark(chosen.then_some(Mark::Done))
        .verb(Msg::PageKeyApply)
}

impl App {
    pub(super) fn settings_page(&self) -> Page {
        let title = self.say(Msg::HomeSettings);
        let mut page = Page::new(self.path_of(&PageId::Settings), title);
        let mut machine = self.setting_kind_rows();
        // Yer aç ile birlikte bilgisayarı hafifleten iki sayfa.
        let space = Action::Open(PageId::SettingKind("space".into()));
        let after = machine.iter().position(|row| row.action == space);
        if let Some(row) = self.startup_row() {
            machine.insert(after.map_or(machine.len(), |at| at + 1), row);
        }
        if !machine.is_empty() {
            page.subtitle = self.say(Msg::SettingsText).into();
        }
        machine.extend(self.changes_row());
        for row in machine {
            page.row(row);
        }
        page.heading(self.say(Msg::SettingsNova));
        let system = match self.is_foreign() {
            true => self.system_label(self.system()),
            false => self.machine_name(),
        };
        page.row(
            Row::new(self.say(Msg::SystemTitle), Action::Open(PageId::System))
                .note(self.say_with(Msg::SystemNow, &[("system", &system)]))
                .detail(self.say(Msg::SystemWhy)),
        );
        let language = self.ui_lang();
        page.row(
            Row::new(self.say(Msg::ThemeTitle), Action::Open(PageId::NovaTheme))
                .note(self.ui_theme().label_for(language))
                .detail(self.say(Msg::ThemeWhy)),
        );
        page.row(
            Row::new(
                self.say(Msg::LanguageTitle),
                Action::Open(PageId::NovaLanguage),
            )
            .note(language.native_name())
            .detail(self.say(Msg::LanguageWhy)),
        );
        if self.offers_terminals() {
            let note = match self.chosen_terminal() {
                Some((name, _)) => name,
                None => self.say(Msg::TerminalHereNote).into(),
            };
            page.row(
                Row::new(
                    self.say(Msg::TerminalTitle),
                    Action::Open(PageId::NovaTerminal),
                )
                .note(note)
                .detail(self.say(Msg::TerminalWhy)),
            );
        }
        page.row(
            Row::new(self.say(Msg::FolderTitle), Action::Open(PageId::NovaFolder))
                .note(self.short_path(&self.start_folder()))
                .detail(self.say(Msg::FolderWhy)),
        );
        page.row(self.nova_update_row());
        let lists = match self.renewing_lists() {
            true => Msg::ListsRunning,
            false => Msg::ListsNote,
        };
        page.row(
            Row::new(self.say(Msg::ListsTitle), Action::RenewLists)
                .note(self.say(lists))
                .detail(self.say(Msg::ListsWhy))
                .verb(Msg::PageKeyUpdate),
        );
        page.row(
            Row::new(self.say(Msg::OldViewTitle), Action::OldView)
                .note(self.say(Msg::OldViewNote))
                .detail(self.say(Msg::OldViewWhy)),
        );
        page
    }

    pub(super) fn theme_page(&self) -> Page {
        let title = self.say(Msg::ThemeTitle);
        let mut page = Page::new(self.path_of(&PageId::NovaTheme), title);
        page.subtitle = self.say(Msg::ThemeWhy).into();
        let (now, language) = (self.ui_theme(), self.ui_lang());
        for theme in UiTheme::all().iter().copied() {
            let title = theme.label_for(language);
            page.row(choice(title, Setting::Theme(theme), theme == now));
        }
        page
    }

    pub(super) fn language_page(&self) -> Page {
        let title = self.say(Msg::LanguageTitle);
        let mut page = Page::new(self.path_of(&PageId::NovaLanguage), title);
        page.subtitle = self.say(Msg::LanguageWhy).into();
        let now = self.ui_lang();
        for language in Language::all().iter().copied() {
            let title = language.native_name();
            page.row(choice(title, Setting::Language(language), language == now));
        }
        page
    }

    pub(super) fn terminal_page(&self) -> Page {
        let title = self.say(Msg::TerminalTitle);
        let mut page = Page::new(self.path_of(&PageId::NovaTerminal), title);
        page.subtitle = self.say(Msg::TerminalWhy).into();
        let chosen = self.chosen_terminal();
        page.row(
            choice(
                self.say(Msg::TerminalHere),
                Setting::Terminal(None),
                chosen.is_none(),
            )
            .detail(self.say(Msg::TerminalHereWhy)),
        );
        let mut offered = self.terminals();
        if let Some(chosen) = &chosen {
            if !offered.contains(chosen) {
                offered.push(chosen.clone());
            }
        }
        for (name, program) in offered {
            let now = chosen.as_ref().is_some_and(|(_, id)| *id == program);
            let why = self.say_with(Msg::TerminalOtherWhy, &[("name", &name)]);
            page.row(choice(name, Setting::Terminal(Some(program)), now).detail(why));
        }
        page
    }

    /// Kurulu terminal uygulamaları: adı ve programı.
    fn terminals(&self) -> Vec<(String, String)> {
        // tmux yalnızca onun içindeyken yeni pencere açabilir.
        let inside_tmux = std::env::var_os("TMUX").is_some_and(|value| !value.is_empty());
        TERMINALS
            .iter()
            .filter(|terminal| terminal.executable() != "tmux" || inside_tmux)
            .filter(|terminal| (self.world.find)(terminal.executable()).is_some())
            .map(|terminal| (terminal.name().into(), terminal.executable().into()))
            .collect()
    }

    fn chosen_terminal(&self) -> Option<(String, String)> {
        let program = self.state.file.prefs.preferred_terminal.clone()?;
        let name = match find_adapter_by_name(&program) {
            Some(terminal) => terminal.name().into(),
            None => program.clone(),
        };
        Some((name, program))
    }

    /// Sunucuda seçecek terminal yoktur; Nova Desktop'ta her şey sekme olur.
    fn offers_terminals(&self) -> bool {
        !inside_nova_desktop() && (self.chosen_terminal().is_some() || !self.terminals().is_empty())
    }

    pub(super) fn system_page(&self) -> Page {
        let title = self.say(Msg::SystemTitle);
        let mut page = Page::new(self.path_of(&PageId::System), title);
        let machine = self.machine_name();
        page.subtitle = self.say_with(Msg::SystemText, &[("machine", &machine)]);
        let mine = self.machine.system;
        if self.is_foreign() {
            page.row(
                Row::new(self.say(Msg::SystemBack), Action::View(mine))
                    .note(machine)
                    .verb(Msg::PageKeyGo),
            );
        } else if self.has_role() {
            page.heading(self.say(Msg::SystemMine));
            for (role, title) in [
                (Role::Server, Msg::SystemServer),
                (Role::Desktop, Msg::SystemDesktop),
            ] {
                let now = self.role() == role;
                page.row(
                    choice(self.say(title), Setting::Role(role), now)
                        .detail(self.say(Msg::SystemRoleWhy)),
                );
            }
        }
        page.heading(self.say(Msg::SystemOthers));
        // Adı bilinmeyen Linux'un ayrı listesi yoktur.
        let others = System::ALL
            .into_iter()
            .filter(|system| *system != mine && *system != System::Linux);
        for system in others {
            let name = [("system", system.name())];
            let now = self.system() == system;
            page.row(
                Row::new(self.say_with(Msg::SystemLook, &name), Action::View(system))
                    .mark(now.then_some(Mark::Done))
                    .detail(self.say_with(Msg::SystemLookWhy, &name)),
            );
        }
        page
    }

    /// Sunucu mu masaüstü mü diye sorulan makine mi?
    pub(super) fn has_role(&self) -> bool {
        let system = self.machine.system;
        system.is_linux() && system != System::Android
    }

    /// Bu makinenin işi: kullanıcı düzelttiyse onunki.
    pub(in crate::app) fn own_role(&self) -> Role {
        let chosen = self.state.file.prefs.machine_role.as_deref();
        chosen
            .filter(|_| self.has_role())
            .and_then(Role::parse)
            .unwrap_or(self.machine.role)
    }

    fn nova_update_row(&self) -> Row {
        let version = env!("CARGO_PKG_VERSION");
        let (note, tone) = match &self.fetch.nova {
            _ if self.looking_for_nova() => (self.say(Msg::NovaLooking).into(), Tone::Dim),
            _ if self.installing_nova() => (self.say(Msg::NovaNowInstalling).into(), Tone::Warn),
            Some(NovaCheck::New(release) | NovaCheck::NotInstalled(release, _)) => {
                let version = release.version.to_string();
                let note = self.say_with(Msg::NovaOut, &[("version", &version)]);
                (note, Tone::Warn)
            }
            _ => {
                let note = self.say_with(Msg::NovaNow, &[("version", version)]);
                (note, Tone::Dim)
            }
        };
        Row::new(self.say(Msg::NovaTitle), Action::Open(PageId::NovaUpdate))
            .note(note)
            .tone(tone)
            .detail(self.say(Msg::NovaWhy))
    }

    pub(super) fn nova_update_page(&self) -> Page {
        let mut page = Page::new(self.path_of(&PageId::NovaUpdate), "");
        page.reading = true;
        let version = env!("CARGO_PKG_VERSION");
        page.text = vec![
            Block::Title(self.say(Msg::NovaTitle).into()),
            self.fact(Msg::FactNow, version, Tone::Text),
            Block::Gap,
        ];
        let mut say = |text: String, tone| page.text.push(Block::Para(text, tone));
        let mut site = None;
        match &self.fetch.nova {
            _ if self.looking_for_nova() => say(self.say(Msg::NovaLooking).into(), Tone::Dim),
            None => {}
            Some(NovaCheck::Newest) => say(self.say(Msg::NovaNewest).into(), Tone::Good),
            Some(NovaCheck::Failed(why)) => match known_reason(why) {
                Some(reason) => say(self.say(reason).into(), Tone::Warn),
                None => {
                    say(self.say(Msg::NovaFailed).into(), Tone::Warn);
                    say(why.clone(), Tone::Dim);
                }
            },
            Some(NovaCheck::Installed(version)) => {
                let values = [("version", version.as_str())];
                say(self.say_with(Msg::NovaInstalled, &values), Tone::Good);
                return page;
            }
            Some(NovaCheck::New(release)) if self.installing_nova() => {
                let version = release.version.to_string();
                let values = [("version", version.as_str())];
                say(self.say_with(Msg::NovaFound, &values), Tone::Good);
                say(self.say(Msg::NovaInstalling).into(), Tone::Text);
                return page;
            }
            Some(NovaCheck::NotInstalled(_, why)) => {
                say(self.say(Msg::NovaNotInstalled).into(), Tone::Warn);
                match known_reason(why) {
                    Some(reason) => say(self.say(reason).into(), Tone::Text),
                    None => say(why.clone(), Tone::Dim),
                }
                page.row(
                    Row::new(self.say(Msg::WorkRetry), Action::UpdateNova)
                        .note(self.say(Msg::NovaInstallNote))
                        .verb(Msg::PageKeyInstall),
                );
            }
            Some(NovaCheck::New(release)) => {
                let version = release.version.to_string();
                let values = [("version", version.as_str())];
                say(self.say_with(Msg::NovaFound, &values), Tone::Good);
                if release.download_url.is_some() {
                    page.row(
                        Row::new(self.say_with(Msg::NovaInstall, &values), Action::UpdateNova)
                            .note(self.say(Msg::NovaInstallNote))
                            .verb(Msg::PageKeyInstall),
                    );
                } else {
                    say(self.say(Msg::NovaNoFile).into(), Tone::Text);
                    site = Some(release.html_url.clone());
                }
            }
        }
        if let Some(site) = site {
            let shown = site.trim_start_matches("https://");
            page.text.push(self.fact(Msg::FactSite, shown, Tone::Dim));
            page.row(
                Row::new(self.say(Msg::AppCopySite), Action::Copy(vec![site]))
                    .verb(Msg::PageKeyCopy),
            );
        }
        if !self.looking_for_nova() {
            page.row(
                Row::new(self.say(Msg::NovaLookAgain), Action::LookForNova)
                    .note(self.say(Msg::UpdatesLookNote))
                    .verb(Msg::PageKeyLook),
            );
        }
        page
    }

    pub(super) fn forget_page(&self, id: &str) -> Page {
        let Some(tool) = self.catalog.get_by_id(id) else {
            return Page::default();
        };
        let title = self.say_with(Msg::AppForgetAsk, &[("name", &tool.name)]);
        let mut page = Page::new(self.path_above(), title);
        page.subtitle = self.say(Msg::AppForgetText).into();
        page.row(
            Row::new(self.say(Msg::AppForget), Action::Forget(id.into())).verb(Msg::PageKeyRemove),
        );
        page.row(Row::new(self.say(Msg::WorkCancel), Action::Back).verb(Msg::PageKeyGo));
        page
    }

    /// Kullanıcının kendi eklediği araç mı? Mağazadan kurulanlar da aynı
    /// listede durur; onları kullanıcı eklememiştir.
    pub(super) fn added_by_hand(&self, id: &str) -> bool {
        let tool = self.catalog.get_by_id(id);
        tool.is_some_and(|tool| tool.origin == EntryOrigin::User)
            && self.store.get_by_id(id).is_none()
    }

    /// Kullanıcının eklediği aracı listeden çıkarır.
    pub(super) fn forget_tool(&mut self, id: &str) {
        let Some(tool) = self
            .catalog
            .get_by_id(id)
            .filter(|_| self.added_by_hand(id))
        else {
            return;
        };
        let name = tool.name.clone();
        self.nav.back_to_list();
        let before = self.state.file.clone();
        if self.remove_tool(id).is_ok() {
            self.catalog.remove_entry(id);
            self.notice(self.say_with(Msg::AppForgotten, &[("name", &name)]));
        } else {
            // Kaydedilemeyen değişiklik sonraki kayıtla birlikte yazılırdı.
            self.state.file = before;
            self.hidden.remove(id);
            self.report_unsaved();
        }
    }

    /// Seçilen ayarı uygular, kaydeder ve sonucu yazar.
    pub(super) fn apply_setting(&mut self, setting: Setting) {
        let (key, name) = match setting {
            Setting::Theme(theme) => {
                if self.set_theme(theme).is_err() {
                    return self.report_unsaved();
                }
                let name = theme.label_for(self.ui_lang()).to_string();
                (Msg::ThemeSet, name)
            }
            Setting::Language(language) => {
                if self.set_language(language).is_err() {
                    return self.report_unsaved();
                }
                (Msg::LanguageSet, language.native_name().to_string())
            }
            Setting::Terminal(program) => {
                if !self.prefer(|prefs| prefs.preferred_terminal = program) {
                    return self.report_unsaved();
                }
                match self.chosen_terminal() {
                    Some((name, _)) => (Msg::TerminalSet, name),
                    None => (Msg::TerminalSetHere, String::new()),
                }
            }
            Setting::Folder(folder) => {
                let folder = folder.map(|folder| folder.display().to_string());
                if !self.prefer(|prefs| prefs.default_working_dir = folder) {
                    return self.report_unsaved();
                }
                self.answered(&PageId::NovaFolder);
                (Msg::FolderSet, self.short_path(&self.start_folder()))
            }
            Setting::Role(role) => {
                // Nova'nın kendi bulduğu ayrıca saklanmaz.
                let corrected = (role != self.machine.role).then(|| role.id().to_string());
                if !self.prefer(|prefs| prefs.machine_role = corrected) {
                    return self.report_unsaved();
                }
                (Msg::SystemRoleSaved, self.machine_name())
            }
        };
        let values = [("name", name.as_str()), ("machine", name.as_str())];
        self.notice(self.say_with(key, &values));
    }

    /// Tercihi değiştirip kaydeder; kaydedilemezse eskisi kalır.
    fn prefer(&mut self, change: impl FnOnce(&mut Prefs)) -> bool {
        let old = self.state.file.prefs.clone();
        change(&mut self.state.file.prefs);
        let saved = self.persist_state().is_ok();
        if !saved {
            self.state.file.prefs = old;
        }
        saved
    }

    /// Listeleri seçilen sisteme göre getirir; komutlar orada çalıştırılmaz.
    pub(super) fn view_system(&mut self, system: System) {
        self.nav.home();
        if system == self.machine.system {
            self.nav.viewing = None;
            self.notice(self.say(Msg::PageBackHere));
        } else {
            self.nav.viewing = Some(system);
            let name = [("system", system.name())];
            self.notice(self.say_with(Msg::SystemLooking, &name));
        }
    }

    /// Bir iş sürerken başka bir iş ya da ekran değişimi başlamaz.
    pub(in crate::app) fn busy(&mut self) -> bool {
        let busy = self.work_running()
            || self.waits_for_terminal()
            || self.install_job.is_some()
            || self.pending_tty_pm.is_some()
            || self.installing_nova()
            || !self.store_queue.is_empty();
        if busy {
            self.notice(self.say(Msg::WorkBusy));
        }
        busy
    }

    /// Panelli eski ekrana geçer ve bunu hatırlar.
    pub(super) fn show_old_view(&mut self) {
        if self.busy() {
            return;
        }
        self.state.file.prefs.classic_view = true;
        self.view = View::Classic;
        match self.persist_state() {
            Ok(()) => self.notice(self.say(Msg::OldViewSet)),
            Err(_) => self.report_unsaved(),
        }
    }

    /// Eski ekrandan sayfa görünümüne döner ve bunu hatırlar.
    pub(in crate::app) fn show_new_view(&mut self) {
        if self.busy() {
            return;
        }
        self.state.file.prefs.classic_view = false;
        self.status_message.clear();
        self.nav.home();
        self.show_pages();
        if self.persist_state().is_err() {
            self.report_unsaved();
        }
    }

    /// Bulunan yeni Nova'yı indirip kurar.
    pub(super) fn update_nova(&mut self) {
        if !self.busy() {
            self.install_nova();
        }
    }

    /// Yeni eklenen aracı söyler; programı yoksa listede görünmeyeceğini de.
    pub(in crate::app) fn tell_tool_added(&mut self) {
        let Some(tool) = self.state.file.custom_tools.last() else {
            return;
        };
        if self.view == View::Pages {
            let name = tool.name.clone();
            let key = match self.my_app(&tool.id) {
                Some(_) => Msg::AppAdded,
                None => Msg::AppAddedMissing,
            };
            self.notice(self.say_with(key, &[("name", &name)]));
        }
    }

    /// Açılışta söylenecekler: okunamayan ayarlar ve bulunamayan klasör.
    pub fn starting_notes(&mut self, warning: Option<StateWarning>) -> Vec<String> {
        let mut notes: Vec<String> = warning
            .map(|warning| match warning {
                StateWarning::NoHome => self.say(Msg::StateNoHome).into(),
                StateWarning::Broken(kept) => {
                    self.say_with(Msg::StateBroken, &[("file", &self.short_path(&kept))])
                }
            })
            .into_iter()
            .collect();
        let lost = self.state.lost_tools.iter();
        notes.extend(lost.map(|name| self.say_with(Msg::ToolNotLoaded, &[("name", name)])));
        notes.extend(self.forget_missing_folder());
        if let Some(other) = (self.world.other_nova)() {
            notes.push(self.say_with(Msg::OtherNova, &[("file", &self.short_path(&other))]));
        }
        notes
    }

    pub(in crate::app) fn report(&mut self, why: &str) {
        self.notice(format!("{} {why}", self.say(Msg::ErrorPrefix)));
    }

    /// Ayar dosyası yazılamadı.
    pub(in crate::app) fn report_unsaved(&mut self) {
        let file = self.state.path.as_deref();
        let file = file.map_or_else(String::new, |file| self.short_path(file));
        self.report(&self.say_with(Msg::NotSaved, &[("file", &file)]));
    }
}

/// Hatanın sade nedeni; tanınmıyorsa `None`.
fn known_reason(why: &str) -> Option<Msg> {
    let reason = reason(&Problem::Other(why.into()), &[]);
    (reason != Msg::WhyUnknown).then_some(reason)
}
