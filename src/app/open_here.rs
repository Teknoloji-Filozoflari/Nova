//! Uygulamayı Nova'nın durduğu pencerede açma.
//!
//! Sunucuda başka pencere yoktur. Nova ekranı bırakır, uygulama aynı
//! terminalde çalışır, kapanınca Nova kaldığı sayfayla geri gelir.

use super::pages::{PageId, View};
use super::App;
use crate::catalog::CatalogEntry;
use crate::command_line;
use crate::config::state::AttemptStatus;
use crate::detection::InstalledStatus;
use crate::error::NovaError;
use crate::i18n::Msg;
use crate::launcher::{LaunchAction, Prepared};
use crate::process::run_in_foreground;
use ratatui::{backend::CrosstermBackend, Terminal};
use std::io::{BufRead, ErrorKind, Stdout, Write};
use std::process::Command;
use std::time::{Duration, Instant};

/// Bundan kısa süren program ekrana bir şey yazıp bitmiş sayılır.
const SHORT: Duration = Duration::from_secs(1);

/// Bu pencerede açılmayı bekleyen uygulama.
#[derive(Debug)]
pub(crate) struct HereRun {
    pub name: String,
    /// Ekrana yazılan komut; araç çalıştırılmıyorsa boş.
    pub shown: String,
    pub prepared: Prepared,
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
        crate::catalog::catalog_entry_from_tool(&tool).ok()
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
        if let Err(error) = ended {
            run.prepared.discard();
            self.report(&self.not_started(&run.name, &error));
        }
        Ok(())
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

    fn run_here(&self, run: &HereRun) -> std::io::Result<()> {
        let mut out = std::io::stdout();
        if !run.shown.is_empty() {
            // Alttaki boş satırlar, yazan programın imleci her durumda
            // aşağı itmesini sağlar.
            write!(out, "\n$ {}\n\n\n\x1b[2A", run.shown)?;
            out.flush()?;
        }
        let before = crossterm::cursor::position().ok();
        let started = Instant::now();
        let request = &run.prepared.request;
        let status = run_in_foreground(
            Command::new(&request.program)
                .args(&request.args)
                .current_dir(&request.working_directory),
        );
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
        if ended.needs_pause() {
            writeln!(out)?;
            if let Some(code) = status.code().filter(|code| *code != 0) {
                let code = code.to_string();
                let values = [("name", run.name.as_str()), ("code", &code)];
                writeln!(out, "{}", self.say_with(Msg::HereEnded, &values))?;
            }
            write!(out, "{} ", self.say(Msg::HereContinue))?;
            out.flush()?;
            std::io::stdin().lock().read_line(&mut String::new())?;
        }
        Ok(())
    }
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
