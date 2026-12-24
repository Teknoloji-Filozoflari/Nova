//! Komut Rehberi öğrenme araçları: pratik modu ve kopya kâğıdı.

use std::io::Stdout;

use ratatui::backend::CrosstermBackend;
use ratatui::Terminal;

use super::modal::{Modal, PracticeSession};
use super::App;
use crate::commands::{self, practice, CommandEntry};
use crate::error::NovaError;
use crate::i18n::Msg;

/// Basit takvim tarihi (UTC) — dosya başlığı için; ek bağımlılık yok.
fn today_utc() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let days = (secs / 86_400) as i64;
    // Howard Hinnant'ın civil_from_days algoritması.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!("{y:04}-{m:02}-{d:02}")
}

impl App {
    fn english_ui(&self) -> bool {
        self.ui_lang().id().to_ascii_lowercase().starts_with("en")
    }

    // ------------------------------------------------------------ Pratik

    /// `d`: seçili komutun alıştırmasını geçici bir klasörde başlatır.
    pub(super) fn open_practice(&mut self) {
        let en = self.english_ui();
        let Some(cmd) = self.selected_bank_command() else {
            self.status_message = if en {
                "Pick a command first (practice works on command cards).".into()
            } else {
                "Önce bir komut seç (pratik komut kartlarında çalışır).".into()
            };
            return;
        };
        if cmd.practice.is_empty() {
            let with: Vec<&str> = self
                .commands_bank
                .commands
                .iter()
                .filter(|c| !c.practice.is_empty())
                .take(8)
                .map(|c| c.name.as_str())
                .collect();
            self.status_message = if en {
                format!(
                    "No exercise for '{}' yet. Try: {} …",
                    cmd.name,
                    with.join(", ")
                )
            } else {
                format!(
                    "'{}' için henüz alıştırma yok. Şunları dene: {} …",
                    cmd.name,
                    with.join(", ")
                )
            };
            return;
        }
        let id = cmd.id.clone();
        self.open_practice_for(&id);
    }

    /// Komutun alıştırma penceresini açar. Alıştırması olmayan komutta bir
    /// şey yapmaz.
    pub(super) fn open_practice_for(&mut self, id: &str) {
        let mut commands = self.commands_bank.commands.iter();
        if !commands.any(|c| c.id == id && !c.practice.is_empty()) {
            return;
        }
        match practice::create_sandbox() {
            Ok(sandbox) => {
                self.modal = Modal::Practice(Box::new(PracticeSession {
                    command_id: id.into(),
                    index: 0,
                    sandbox,
                    show_hint: false,
                    show_solution: false,
                    result: None,
                    passed: Vec::new(),
                }));
            }
            Err(e) => {
                let why = e.to_string();
                self.status_message = self.say_with(Msg::CmdPracticeFailed, &[("why", &why)]);
            }
        }
    }

    /// Pratik oturumunun komut kaydı.
    pub fn practice_command(&self, session: &PracticeSession) -> Option<&CommandEntry> {
        self.commands_bank
            .commands
            .iter()
            .find(|c| c.id == session.command_id)
    }

    fn practice_check(&self, session: &mut PracticeSession) {
        let Some(ex) = self
            .practice_command(session)
            .and_then(|c| c.practice.get(session.index))
        else {
            return;
        };
        let ok = practice::check_passes(&session.sandbox, &ex.check);
        session.result = Some(ok);
        if ok && !session.passed.contains(&session.index) {
            session.passed.push(session.index);
        }
    }

    /// Pratik modalı tuşları. `Some(modal)` dönerse modal değişir.
    pub(super) fn practice_key(
        &mut self,
        session: &mut PracticeSession,
        code: crossterm::event::KeyCode,
    ) -> Option<Modal> {
        use crossterm::event::KeyCode;
        let count = self
            .practice_command(session)
            .map(|c| c.practice.len())
            .unwrap_or(0);
        match code {
            KeyCode::Esc | KeyCode::Char('q') => {
                practice::remove_sandbox(&session.sandbox);
                let done = session.passed.len();
                self.status_message = if self.english_ui() {
                    format!("Practice closed · {done}/{count} solved · folder removed.")
                } else {
                    format!("Pratik kapandı · {done}/{count} çözüldü · deneme klasörü silindi.")
                };
                return Some(Modal::None);
            }
            KeyCode::Enter => {
                // Kabuk TUI askıdayken açılır; dönüşte otomatik kontrol edilir.
                self.pending_practice_shell = Some(session.clone());
            }
            KeyCode::Char('c') | KeyCode::Char('C') => self.practice_check(session),
            KeyCode::Char('h') | KeyCode::Char('H') => session.show_hint = !session.show_hint,
            KeyCode::Char('s') | KeyCode::Char('S') => {
                session.show_solution = !session.show_solution
            }
            KeyCode::Char('r') | KeyCode::Char('R') => {
                let _ = practice::reset_sandbox(&session.sandbox);
                session.result = None;
            }
            KeyCode::Char('n') | KeyCode::Char('N') | KeyCode::Right | KeyCode::Tab
                if count > 1 =>
            {
                session.index = (session.index + 1) % count;
                let _ = practice::reset_sandbox(&session.sandbox);
                session.result = None;
                session.show_hint = false;
                session.show_solution = false;
            }
            KeyCode::Left | KeyCode::BackTab if count > 1 => {
                session.index = (session.index + count - 1) % count;
                let _ = practice::reset_sandbox(&session.sandbox);
                session.result = None;
                session.show_hint = false;
                session.show_solution = false;
            }
            _ => {}
        }
        None
    }

    /// Bekleyen pratik kabuğunu TUI askıdayken çalıştırır; dönüşte denetler.
    pub fn run_pending_practice_shell(
        &mut self,
        terminal: &mut Terminal<CrosstermBackend<Stdout>>,
    ) -> Result<(), NovaError> {
        let Some(mut session) = self.pending_practice_shell.take() else {
            return Ok(());
        };
        let en = self.english_ui();
        let lang = self.ui_lang().id().to_string();
        let task = self
            .practice_command(&session)
            .and_then(|c| c.practice.get(session.index))
            .map(|ex| ex.task.pick(&lang).to_string())
            .unwrap_or_default();

        crate::terminal_guard::suspend_tui()?;
        println!();
        if en {
            println!(
                "Nova practice — a throwaway folder: {}",
                session.sandbox.display()
            );
            println!("Task: {task}");
            println!("Type your command. When done, type `exit` (or Ctrl+D) to go back and check.");
        } else {
            println!(
                "Nova pratik — geçici deneme klasörü: {}",
                session.sandbox.display()
            );
            println!("Görev: {task}");
            println!(
                "Komutunu yaz. Bitince `exit` yaz (ya da Ctrl+D); Nova'ya dönüp kontrol edilir."
            );
        }
        println!();
        let _ = std::io::Write::flush(&mut std::io::stdout());

        let shell = if which::which("bash").is_ok() {
            "bash"
        } else {
            "sh"
        };
        let mut cmd = std::process::Command::new(shell);
        if shell == "bash" {
            cmd.args(["--noprofile", "--norc", "-i"]);
        } else {
            cmd.arg("-i");
        }
        cmd.current_dir(&session.sandbox)
            .env("PS1", "(nova-pratik) \\W $ ")
            .env("NOVA_PRACTICE", "1");
        let status = crate::process::run_in_foreground(&mut cmd);

        crate::terminal_guard::resume_tui()?;
        terminal.clear()?;

        if let Err(e) = status {
            self.status_message = if en {
                format!("Could not start a shell: {e}")
            } else {
                format!("Kabuk başlatılamadı: {e}")
            };
        }
        self.practice_check(&mut session);
        self.modal = Modal::Practice(Box::new(session));
        Ok(())
    }

    // ------------------------------------------------------------ Kopya kâğıdı

    /// Kopya kâğıdındaki komut kayıtları (eklenme sırasıyla; bankada olmayan atlanır).
    pub fn cheat_sheet_commands(&self) -> Vec<&CommandEntry> {
        self.state
            .file
            .cheat_sheet
            .iter()
            .filter_map(|id| self.commands_bank.commands.iter().find(|c| &c.id == id))
            .collect()
    }

    /// Komut kopya kâğıdında mı?
    pub fn in_cheat_sheet(&self, id: &str) -> bool {
        self.state.file.cheat_sheet.iter().any(|x| x == id)
    }

    /// Space: seçili komutu kopya kâğıdına ekler / çıkarır.
    pub(super) fn toggle_cheat_sheet_selected(&mut self) {
        let en = self.english_ui();
        let Some(cmd) = self.selected_bank_command() else {
            self.status_message = if en {
                "Pick a command to add to the cheat sheet.".into()
            } else {
                "Kopya kâğıdına eklemek için bir komut seç.".into()
            };
            return;
        };
        let id = cmd.id.clone();
        let name = cmd.name.clone();
        let added = match self.toggle_cheat_sheet(&id) {
            Ok(added) => added,
            Err(msg) => {
                self.status_message = format!("Hata: {msg}");
                return;
            }
        };
        let n = self.state.file.cheat_sheet.len();
        self.status_message = match (added, en) {
            (true, false) => format!("▪ '{name}' kopya kâğıdına eklendi ({n}) · w ile dışa aktar"),
            (false, false) => format!("'{name}' kopya kâğıdından çıkarıldı ({n})"),
            (true, true) => format!("▪ '{name}' added to the cheat sheet ({n}) · w to export"),
            (false, true) => format!("'{name}' removed from the cheat sheet ({n})"),
        };
    }

    /// Komutu kopya kâğıdına ekler ya da çıkarır; eklendiyse `true`.
    fn toggle_cheat_sheet(&mut self, id: &str) -> Result<bool, String> {
        let list = &mut self.state.file.cheat_sheet;
        let at = list.iter().position(|x| x == id);
        match at {
            Some(at) => {
                list.remove(at);
            }
            None => list.push(id.into()),
        }
        self.persist_state()?;
        Ok(at.is_none())
    }

    /// Sayfa görünümünde kopya kâğıdı satırı.
    pub(super) fn toggle_sheet_row(&mut self, id: &str) {
        let name = self.commands_bank.commands.iter().find(|c| c.id == id);
        let name = name.map_or_else(|| id.to_string(), |c| c.name.clone());
        let text = match self.toggle_cheat_sheet(id) {
            Ok(true) => self.say_with(Msg::CmdSheetAdded, &[("name", &name)]),
            Ok(false) => self.say_with(Msg::CmdSheetRemoved, &[("name", &name)]),
            Err(error) => format!("{} {error}", self.say(Msg::ErrorPrefix)),
        };
        self.notice(text);
    }

    /// Sayfa görünümünde "kaydet" satırı.
    pub(super) fn save_sheet(&mut self, pdf: bool) {
        let (path, result) = self.save_cheat_sheet(pdf);
        let home = self.home_dir.display().to_string();
        let path = path.display().to_string().replacen(&home, "~", 1);
        let text = match result {
            Ok(()) => self.say_with(Msg::CmdSheetSaved, &[("path", &path)]),
            Err(error) => {
                let why = error.to_string();
                let text = self.say_with(Msg::CmdSheetFailed, &[("path", &path), ("why", &why)]);
                format!("{} {text}", self.say(Msg::ErrorPrefix))
            }
        };
        self.notice(text);
    }

    /// Dışa aktarma klasörü: ~/Belgeler, ~/Documents ya da ev dizini.
    pub fn cheat_sheet_dir(&self) -> std::path::PathBuf {
        for name in ["Belgeler", "Documents"] {
            let p = self.home_dir.join(name);
            if p.is_dir() {
                return p;
            }
        }
        self.home_dir.clone()
    }

    /// Kopya kâğıdını yazar; dönen metin modalda gösterilir.
    pub(super) fn export_cheat_sheet(&self, pdf: bool) -> String {
        let en = self.english_ui();
        if self.cheat_sheet_commands().is_empty() {
            return if en {
                "The cheat sheet is empty: press Space on a command first.".into()
            } else {
                "Kopya kâğıdı boş: önce bir komutta Space'e bas.".into()
            };
        }
        let (path, result) = self.save_cheat_sheet(pdf);
        let home = self.home_dir.display().to_string();
        let shown = path.display().to_string().replacen(&home, "~", 1);
        match result {
            Ok(()) => {
                if en {
                    format!("✓ Saved: {shown}")
                } else {
                    format!("✓ Kaydedildi: {shown}")
                }
            }
            Err(e) => {
                if en {
                    format!("Could not write {}: {e}", path.display())
                } else {
                    format!("{} yazılamadı: {e}", path.display())
                }
            }
        }
    }

    /// Kopya kâğıdını dosyaya yazar; dosyanın yeri ve sonucu.
    fn save_cheat_sheet(&self, pdf: bool) -> (std::path::PathBuf, std::io::Result<()>) {
        let commands = self.cheat_sheet_commands();
        let language = self.ui_lang().id();
        let date = today_utc();
        let stem = if self.english_ui() {
            "nova-cheat-sheet"
        } else {
            "nova-kopya-kagidi"
        };
        let extension = if pdf { "pdf" } else { "md" };
        let path = self.cheat_sheet_dir().join(format!("{stem}.{extension}"));
        let bytes = if pdf {
            commands::cheatsheet::render_pdf(&commands, language, &date)
        } else {
            commands::cheatsheet::render_markdown(&commands, language, &date).into_bytes()
        };
        let result = std::fs::write(&path, bytes);
        (path, result)
    }

    /// Kopya kâğıdı modalı tuşları.
    pub(super) fn cheat_sheet_key(
        &mut self,
        message: &mut Option<String>,
        code: crossterm::event::KeyCode,
    ) -> Option<Modal> {
        use crossterm::event::KeyCode;
        match code {
            KeyCode::Esc | KeyCode::Char('q') => return Some(Modal::None),
            KeyCode::Char('m') | KeyCode::Char('M') => {
                *message = Some(self.export_cheat_sheet(false));
            }
            KeyCode::Char('p') | KeyCode::Char('P') => {
                *message = Some(self.export_cheat_sheet(true));
            }
            KeyCode::Char('x') | KeyCode::Char('X') => {
                self.state.file.cheat_sheet.clear();
                let _ = self.persist_state();
                *message = Some(if self.english_ui() {
                    "Cheat sheet cleared.".into()
                } else {
                    "Kopya kâğıdı temizlendi.".into()
                });
            }
            _ => {}
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::today_utc;

    #[test]
    fn today_is_iso_date() {
        let d = today_utc();
        assert_eq!(d.len(), 10);
        assert_eq!(&d[4..5], "-");
        assert!(d.as_str() >= "2026-01-01");
    }
}
