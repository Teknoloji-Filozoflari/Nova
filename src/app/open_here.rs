//! Uygulamayı Nova'nın durduğu pencerede açma.
//!
//! Sunucuda başka pencere yoktur. Nova ekranı bırakır, uygulama aynı
//! terminalde çalışır, kapanınca Nova kaldığı sayfayla geri gelir.

use super::pages::{Action, PageId, View};
use super::App;
use crate::catalog::CatalogEntry;
use crate::command_line;
use crate::config::state::AttemptStatus;
use crate::detection::InstalledStatus;
use crate::error::NovaError;
use crate::i18n::{Language, Msg};
use crate::launcher::{LaunchAction, Prepared};
use crate::machine::System;
use crate::process::{nova_file, run_in_foreground};
use crate::ui::UiTheme;
use ratatui::{backend::CrosstermBackend, Terminal};
use std::ffi::{OsStr, OsString};
use std::io::{BufRead, ErrorKind, Stdout, Write};
use std::process::Command;
use std::time::{Duration, Instant};

/// Bundan kısa süren program ekrana bir şey yazıp bitmiş sayılır.
const SHORT: Duration = Duration::from_secs(1);

/// root'un programları. Açan kişinin kendi klasörleri aralarında değildir.
const ROOT_PATH: &str = "/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin";
/// root olarak açılan Nova'nın dili, teması ve sayfaları bu değişkenlerle
/// gelir.
pub const AS_ROOT_LANGUAGE: &str = "NOVA_LANGUAGE";
const AS_ROOT_THEME: &str = "NOVA_THEME";
const AS_ROOT_PAGES: &str = "NOVA_PAGES";
/// root'un Nova'sına geçen değişkenler: terminal, dil, bağlantı ve vekil
/// sunucu. Gerisi açan kişinindir; root onun klasörlerine yazmamalıdır.
const SHARED: [&str; 13] = [
    "TERM",
    "COLORTERM",
    "TERM_PROGRAM",
    "TMUX",
    "STY",
    "NOVA_SAFE_GLYPHS",
    "LANG",
    "LANGUAGE",
    "TZ",
    "SSH_CONNECTION",
    "SSH_CLIENT",
    "SSH_TTY",
    "WSL_DISTRO_NAME",
];

fn is_shared(name: &OsStr) -> bool {
    let name = name.to_string_lossy();
    SHARED.contains(&name.as_ref())
        || name.starts_with("LC_")
        || name.to_lowercase().ends_with("_proxy")
}

/// Bu pencerede açılmayı bekleyen uygulama.
#[derive(Debug)]
pub(crate) struct HereRun {
    pub name: String,
    /// Ekrana yazılan komut; araç çalıştırılmıyorsa boş.
    pub shown: String,
    pub prepared: Prepared,
    /// Açılan, root yetkisiyle çalışacak yeni bir Nova mı?
    pub as_root: bool,
}

/// Biten programdan geriye kalan bilgi.
#[derive(Debug, Clone, Copy)]
struct Ended {
    ok: bool,
    /// Ekrana yazı bıraktı mı? Terminal imlecin yerini söylemezse bilinmez.
    wrote: Option<bool>,
    ran: Duration,
}

impl Ended {
    /// Nova geri gelince ekrandaki yazı kaybolur; okunacak bir şey varsa önce
    /// Enter beklenir. Tam ekran uygulama ekranı bulduğu gibi bırakır.
    fn needs_pause(self) -> bool {
        !self.ok || self.wrote.unwrap_or(self.ran < SHORT)
    }
}

impl App {
    /// Uygulamalar Nova'nın penceresinde mi açılsın?
    ///
    /// Nova Desktop'ın sekmeleri vardır; ayarlardan bir terminal seçen de
    /// uygulamayı orada ister.
    pub(crate) fn opens_here(&self) -> bool {
        self.view == View::Pages
            && self.state.file.prefs.preferred_terminal.is_none()
            && !crate::launcher::terminal::inside_nova_desktop()
    }

    /// Uygulamayı açar. `way`, birden çok açılışı olan aracın kaçıncısı.
    pub(crate) fn open_app(&mut self, id: &str, way: Option<usize>) {
        let Some(mut entry) = self.openable(id) else {
            return;
        };
        if let Some(folder) = self.missing_folder(&entry) {
            let id = id.into();
            return self.nav.open(PageId::NoFolder { id, way, folder });
        }
        if let Some(way) = way.and_then(|i| entry.actions.get(i).cloned()) {
            entry = entry.with_action(&way);
        }
        self.start(entry);
    }

    /// Aracı bu pencerede ya da seçilen terminalde başlatır.
    fn start(&mut self, entry: CatalogEntry) {
        let name = self.tool_name(&entry).to_string();
        let options = self.launch_options();
        let refused = if entry.status != InstalledStatus::Installed {
            Some(self.say_with(Msg::HereMissing, &[("name", &name)]))
        } else if !self.opens_here() {
            match (self.launcher)(&entry, &self.home_dir, &options) {
                Ok(_) => {
                    self.notice(self.say_with(Msg::HereElsewhere, &[("name", &name)]));
                    None
                }
                Err(_) => Some(self.say_with(Msg::HereNoTerminal, &[("name", &name)])),
            }
        } else {
            match crate::launcher::prepare(&entry, &self.home_dir, &options) {
                Ok(prepared) => {
                    self.open_here(&entry, prepared);
                    None
                }
                Err(error) => {
                    let why = error.to_string();
                    Some(self.say_with(Msg::HereFailed, &[("name", &name), ("why", &why)]))
                }
            }
        };
        let status = match &refused {
            Some(_) => AttemptStatus::Rejected,
            None => AttemptStatus::RequestSent,
        };
        let saved = self.persist_attempt(&entry, status);
        if let Some(why) = refused {
            self.report(&why);
        } else if saved.is_err() {
            self.report_unsaved();
        }
    }

    /// Aracın kaydı. Paket yöneticisiyle kurulmuş Mağaza uygulamasının ayrı
    /// kaydı yoktur; burada üretilir.
    pub(crate) fn openable(&self, id: &str) -> Option<CatalogEntry> {
        if let Some(entry) = self.catalog.get_by_id(id) {
            return Some(entry.clone());
        }
        let tool = crate::store::sync::tool_entry_from_store(self.store.get_by_id(id)?);
        let mut entry = crate::catalog::catalog_entry_from_tool(&tool).ok()?;
        (entry.status, entry.resolved_path) = (self.world.detect)(&entry.executable);
        Some(entry)
    }

    /// İsteği sıraya koyar; ana döngü ekranı bırakıp çalıştırır.
    pub(crate) fn open_here(&mut self, entry: &CatalogEntry, prepared: Prepared) {
        let shown = if prepared.action == LaunchAction::Program {
            let args = prepared.request.args.iter();
            let args: Vec<_> = args.map(|arg| arg.to_string_lossy()).collect();
            let args = args.iter().map(|arg| arg.as_ref());
            command_line::join(std::iter::once(entry.executable.as_str()).chain(args))
        } else {
            String::new()
        };
        self.pending_here = Some(HereRun {
            name: self.tool_name(entry).into(),
            shown,
            prepared,
            as_root: false,
        });
    }

    /// Bekleyen uygulamayı bu pencerede çalıştırır ve kapanmasını bekler.
    pub(crate) fn run_pending_here(
        &mut self,
        terminal: &mut Terminal<CrosstermBackend<Stdout>>,
    ) -> Result<(), NovaError> {
        let Some(run) = self.pending_here.take() else {
            return Ok(());
        };
        let ended = self.off_screen(terminal, |app| app.run_here(&run))?;
        if run.as_root {
            self.back_from_root();
        }
        match ended {
            Ok(true) if run.as_root && self.elevates() => {
                self.notice(self.say(Msg::RootWindowsOpened));
            }
            Ok(_) => {}
            Err(error) => {
                run.prepared.discard();
                self.report(&self.not_started(&run.name, &error));
            }
        }
        Ok(())
    }

    // ---------------------------------------------------- Nova, root olarak

    /// Nova'yı root olarak açan komut; `su` yoksa yoktur. Windows'ta yönetici
    /// olarak açanı.
    pub(crate) fn as_root_command(&self) -> Option<String> {
        if self.elevates() {
            let script = elevation(&nova_file()?.to_string_lossy());
            return Some(format!("powershell -NoProfile -Command \"{script}\""));
        }
        let args = self.as_root_args()?;
        let args: Vec<_> = args.iter().map(|arg| arg.to_string_lossy()).collect();
        let args = args.iter().map(|arg| arg.as_ref());
        Some(command_line::join(std::iter::once("su").chain(args)))
    }

    /// Yetkiyi Windows'un kendisi mi verir? Nova o zaman yeni bir pencerede
    /// açılır.
    fn elevates(&self) -> bool {
        self.machine.system == System::Windows
    }

    /// root'un kabuğu yerine Nova başlar; arada başka bir kabuk çalışmaz.
    fn as_root_args(&self) -> Option<Vec<OsString>> {
        let nova = nova_file()?;
        if self.elevates() {
            let script = elevation(&nova.to_string_lossy());
            return Some(
                ["-NoProfile", "-Command", &script]
                    .map(OsString::from)
                    .into(),
            );
        }
        // Mac'te root hesabı kapalıdır.
        self.machine.system.family().is_linux().then_some(())?;
        self.seen().filter(|seen| seen.has("su"))?;
        Some(vec!["--shell".into(), nova.into(), "root".into()])
    }

    /// Nova'yı bu pencerede root olarak açar; parolasını `su` sorar.
    pub(crate) fn open_as_root(&mut self) {
        let (Some(args), Some(shown)) = (self.as_root_args(), self.as_root_command()) else {
            self.notice(self.say(Msg::WorkNeedsRoot));
            return;
        };
        if self.busy() {
            return;
        }
        let (program, folder) = if self.elevates() {
            ("powershell".into(), self.home_dir.clone())
        } else {
            // Parolayı soran program sistemin kendi `su`su olmalıdır.
            let su = which::which_in("su", Some(ROOT_PATH), "/");
            (su.unwrap_or_else(|_| "su".into()), "/".into())
        };
        self.pending_here = Some(HereRun {
            name: "Nova".into(),
            shown,
            prepared: Prepared::program(program, args, folder),
            as_root: true,
        });
    }

    /// Sıradan hesabın satırından açılan Nova, onun kaldığı yerden ve onun
    /// dili ve temasıyla sürer. Öyle açılmadıysa `false`.
    pub fn opened_as_root(&mut self, given: impl Fn(&str) -> Option<String>) -> bool {
        let look = (given(AS_ROOT_LANGUAGE), given(AS_ROOT_THEME));
        let (true, (Some(language), Some(theme))) = (self.install_host.root, look) else {
            return false;
        };
        let prefs = &mut self.state.file.prefs;
        prefs.language = Some(Language::parse(&language).id().into());
        prefs.theme = Some(UiTheme::parse(&theme).id().into());
        self.opened_as_root = true;
        let pages = given(AS_ROOT_PAGES).unwrap_or_default();
        let pages = serde_json::from_str::<Vec<PageId>>(&pages).unwrap_or_default();
        for page in pages {
            self.run_action(Action::Open(page));
        }
        true
    }

    /// root'un Nova'sı kapandı; orada yapılanlar burada da görünür.
    pub(crate) fn back_from_root(&mut self) {
        self.install_host = (self.world.host)(self.machine.system);
        self.refresh_detection();
        self.look_after_change();
    }

    // ------------------------------------------------------------ Çalıştırma

    /// Bekleyenin komutu. `names`, Nova'nın ortam değişkenlerinin adları.
    pub(crate) fn here_command(
        &self,
        run: &HereRun,
        names: impl IntoIterator<Item = OsString>,
    ) -> Command {
        let request = &run.prepared.request;
        let mut command = Command::new(&request.program);
        command
            .args(&request.args)
            .current_dir(&request.working_directory);
        if run.as_root && !self.elevates() {
            for name in names.into_iter().filter(|name| !is_shared(name)) {
                command.env_remove(name);
            }
            command
                .env("PATH", ROOT_PATH)
                .env("USER", "root")
                .env("LOGNAME", "root")
                .env("SUDO_USER", self.seen().map_or("", |seen| &seen.me))
                .env(AS_ROOT_LANGUAGE, self.ui_lang().id())
                .env(AS_ROOT_THEME, self.ui_theme().id());
            if let Ok(pages) = serde_json::to_string(&self.nav.way_here()) {
                command.env(AS_ROOT_PAGES, pages);
            }
        }
        command
    }

    /// Program başlamadan terminale yazılan: ne çalışıyor, ne sorulacak?
    pub(crate) fn here_introduction(&self, run: &HereRun) -> String {
        if run.shown.is_empty() {
            return String::new();
        }
        let why = match run.as_root {
            true if self.elevates() => self.say(Msg::RootWindowsAsk),
            true => self.say(Msg::RootPassword),
            false => "",
        };
        let why = match why {
            "" => String::new(),
            why => format!("{}\n", self.in_lines(why)),
        };
        // Alttaki boş satırlar, yazan programın imleci her durumda aşağı
        // itmesini sağlar.
        format!("\n{why}$ {}\n\n\n\x1b[2A", run.shown)
    }

    /// Uygulama neden başlamadı?
    fn not_started(&self, name: &str, error: &std::io::Error) -> String {
        if error.kind() == ErrorKind::NotFound {
            return self.say_with(Msg::HereMissing, &[("name", name)]);
        }
        let why = error.to_string();
        self.say_with(Msg::HereFailed, &[("name", name), ("why", &why)])
    }

    /// Nova'nın ekranını bırakır, verilen işi yapar ve ekrana geri döner.
    pub(crate) fn off_screen<T>(
        &mut self,
        terminal: &mut Terminal<CrosstermBackend<Stdout>>,
        work: impl FnOnce(&mut Self) -> std::io::Result<T>,
    ) -> Result<std::io::Result<T>, NovaError> {
        crate::terminal_guard::suspend_tui()?;
        let result = work(self);
        crate::terminal_guard::resume_tui()?;
        terminal.clear()?;
        // Bu sırada basılan tuşlar Nova'ya sayılmaz; pencere yeniden
        // boyutlanmış olabilir.
        while crossterm::event::poll(Duration::ZERO)? {
            crossterm::event::read()?;
        }
        if let Ok((width, height)) = crossterm::terminal::size() {
            self.apply_resize(width, height);
        }
        Ok(result)
    }

    /// Uygulamayı çalıştırır; sorunsuz bittiyse doğrudur.
    fn run_here(&self, run: &HereRun) -> std::io::Result<bool> {
        let mut out = std::io::stdout();
        write!(out, "{}", self.here_introduction(run))?;
        out.flush()?;
        let before = crossterm::cursor::position().ok();
        let started = Instant::now();
        let names = std::env::vars_os().map(|(name, _)| name);
        let status = run_in_foreground(&mut self.here_command(run, names));
        crate::terminal_guard::line_settings::restore();
        let status = status?;
        let ended = Ended {
            ok: status.success(),
            // Bir kez susan terminale yeniden sorulmaz; yanıt için beklenir.
            wrote: before.and_then(|before| {
                let after = crossterm::cursor::position().ok()?;
                Some(before != after)
            }),
            ran: started.elapsed(),
        };
        let failed = status.code().filter(|code| *code != 0);
        // root'un Nova'sından geriye okunacak bir şey kalmaz; açılmadıysa
        // `su`nun hatası kalır. Parola yazmaktan vazgeçen bekletilmez.
        let pause = match run.as_root {
            true => failed.is_some(),
            false => ended.needs_pause(),
        };
        if pause {
            writeln!(out)?;
            if run.as_root {
                let why = match self.elevates() {
                    true => Msg::RootWindowsRefused,
                    false => Msg::RootRefused,
                };
                writeln!(out, "{}", self.in_lines(self.say(why)))?;
            } else if let Some(code) = failed {
                let code = code.to_string();
                let values = [("name", run.name.as_str()), ("code", &code)];
                writeln!(out, "{}", self.say_with(Msg::HereEnded, &values))?;
            }
            write!(out, "{} ", self.say(Msg::HereContinue))?;
            out.flush()?;
            std::io::stdin().lock().read_line(&mut String::new())?;
        }
        Ok(ended.ok)
    }
}

/// Nova'yı yönetici olarak açan PowerShell komutu. PowerShell eğik kesme
/// işaretlerini de tırnak sayar; ikilenen tırnak yolun parçasıdır.
pub(crate) fn elevation(nova: &str) -> String {
    let mut path = String::new();
    for letter in nova.chars() {
        path.push(letter);
        if "'‘’‚‛".contains(letter) {
            path.push(letter);
        }
    }
    format!("Start-Process -Verb RunAs -FilePath '{path}'")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ended(ok: bool, wrote: Option<bool>, seconds: f32) -> bool {
        Ended {
            ok,
            wrote,
            ran: Duration::from_secs_f32(seconds),
        }
        .needs_pause()
    }

    #[test]
    fn what_the_program_wrote_can_be_read() {
        // Tam ekran uygulama ekranı bulduğu gibi bırakır.
        assert!(!ended(true, Some(false), 0.4));
        assert!(!ended(true, Some(false), 60.0));
        // Yazıp çıkan program ne kadar sürerse sürsün okunur.
        assert!(ended(true, Some(true), 0.2));
        assert!(ended(true, Some(true), 12.0));
    }

    #[test]
    fn a_failure_is_always_shown() {
        assert!(ended(false, Some(false), 5.0));
        assert!(ended(false, None, 5.0));
    }

    #[test]
    fn without_an_answer_from_the_terminal_the_time_decides() {
        assert!(ended(true, None, 0.9));
        assert!(!ended(true, None, 5.0));
    }
}
