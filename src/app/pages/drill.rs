//! Denetimli alıştırmalar: görevi Nova kurar, kullanıcı gerçek komutlarla
//! yapar, sonucu Nova makineye bakarak söyler.

use std::io::{BufRead, Stdout, Write};
use std::process::{Command, Stdio};
use std::time::Duration;

use ratatui::backend::CrosstermBackend;
use ratatui::Terminal;

use super::topic::rich;
use super::{Action, App, Block, Deed, Mark, Page, PageId, Row, Tone};
use crate::content;
use crate::content::drills::{Drill, Field, DOCKER_AS_ROOT, UNREACHED};
use crate::error::NovaError;
use crate::i18n::Msg;
use crate::machine::System;
use crate::process::run_in_foreground;

/// Ekran açıkken yapılan temizliğin en uzun süresi.
const CLEAN_LIMIT: Duration = Duration::from_secs(20);

/// Alıştırmanın yapılacağı şeye ulaşılabiliyor mu?
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reach {
    Ready,
    /// Komutların başına `sudo` gerekir.
    AsRoot,
    /// Oturumun kendi servisleri yok: `sudo` ya da `su` ile girilmiş.
    OtherLogin,
    Missing,
}

/// Açık alıştırma.
#[derive(Debug, Clone, Default)]
pub struct OpenDrill {
    pub id: String,
    /// Görev kuruldu mu? Kurulmadıysa komut satırından önce kurulur.
    pub ready: bool,
    hint: bool,
    answer: bool,
    /// Her denetimin sonucu.
    results: Option<Vec<bool>>,
}

impl OpenDrill {
    fn new(id: &str) -> Self {
        Self {
            id: id.into(),
            ..Self::default()
        }
    }

    fn solved(&self) -> bool {
        self.results
            .as_ref()
            .is_some_and(|all| all.iter().all(|ok| *ok))
    }
}

/// Komut satırından dönünce bilinenler.
enum Tried {
    NotPrepared,
    /// Denetlenemediyse boştur.
    Checked(Option<Vec<bool>>),
}

/// Makinedeki servislere ya da Docker'a ulaşılabiliyor mu?
#[cfg(unix)]
pub(in crate::app) fn reach(field: Field) -> Reach {
    use rustix::fs::{access, Access};
    use std::path::Path;

    if field == Field::Service {
        if !Path::new("/run/systemd/system").is_dir() {
            return Reach::Missing;
        }
        let folder = std::env::var_os("XDG_RUNTIME_DIR");
        let own = folder.is_some_and(|folder| {
            access(Path::new(&folder).join("systemd/private"), Access::WRITE_OK).is_ok()
        });
        return match own {
            true => Reach::Ready,
            false => Reach::OtherLogin,
        };
    }
    if crate::detection::resolve("docker").1.is_none() {
        return Reach::Missing;
    }
    let socket = "/var/run/docker.sock";
    let closed = || Path::new(socket).exists() && access(socket, Access::WRITE_OK).is_err();
    // Kullanıcının kendi Docker'ı başka yerden konuşur.
    let own = || {
        let folder = std::env::var_os("XDG_RUNTIME_DIR");
        folder.is_some_and(|folder| Path::new(&folder).join("docker.sock").exists())
    };
    match std::env::var_os("DOCKER_HOST").is_none() && closed() && !own() {
        true => Reach::AsRoot,
        false => Reach::Ready,
    }
}

#[cfg(not(unix))]
pub(in crate::app) fn reach(_field: Field) -> Reach {
    Reach::Missing
}

/// `sudo` isteyen Docker'da yazılacak hâli.
fn with_sudo(text: &str) -> String {
    text.replace("`docker ", "`sudo docker ")
}

fn sh(script: &str, root: bool) -> Command {
    let before = if root { DOCKER_AS_ROOT } else { "" };
    let mut command = Command::new("sh");
    command.arg("-c").arg(format!("{before}{script}"));
    command
}

impl App {
    /// Alıştırma yapılabilen bir sisteme mi bakılıyor?
    fn has_drills(&self) -> bool {
        let system = self.system();
        system.is_linux() && system != System::Android && !self.is_foreign()
    }

    /// Derslerin altındaki satırlar.
    pub(super) fn drill_rows(&self, page: &mut Page) {
        if !self.has_drills() {
            return;
        }
        page.heading(self.say(Msg::DrillTitle));
        let language = self.ui_lang().id();
        for field in Field::ALL {
            let shelf = content::drills().shelf(field);
            let count = shelf.drills.len().to_string();
            let done = self.drills_done(field);
            let note = match done {
                0 => self.say_with(Msg::DrillCount, &[("n", &count)]),
                done => {
                    let done = done.to_string();
                    self.say_with(Msg::DrillCountDone, &[("done", &done), ("n", &count)])
                }
            };
            page.row(
                Row::new(
                    shelf.title.pick(language),
                    Action::Open(PageId::Drills(field)),
                )
                .note(note)
                .blocks(vec![rich(shelf.text.pick(language))]),
            );
        }
    }

    fn drills_done(&self, field: Field) -> usize {
        let drills = content::drills().shelf(field).drills.iter();
        drills.filter(|drill| self.has_done(drill)).count()
    }

    fn has_done(&self, drill: &Drill) -> bool {
        self.state.file.drills.contains(&drill.id)
    }

    pub(super) fn drills_page(&self, field: Field) -> Page {
        let language = self.ui_lang().id();
        let shelf = content::drills().shelf(field);
        let mut page = Page::new(
            self.path_of(&PageId::Drills(field)),
            shelf.title.pick(language),
        );
        if !self.has_drills() {
            return page;
        }
        page.text = vec![rich(shelf.text.pick(language))];
        let reach = (self.world.reach)(field);
        if matches!(reach, Reach::Missing | Reach::OtherLogin) {
            let (why, task) = match field {
                Field::Service if reach == Reach::OtherLogin => (Msg::DrillOwnLogin, None),
                Field::Service => (Msg::DrillNoServices, None),
                Field::Docker => (Msg::DrillNoDocker, content::settings().task("docker")),
            };
            page.text.push(Block::Gap);
            page.text
                .push(Block::Para(self.say(why).into(), Tone::Warn));
            if let Some(task) = task {
                page.row(self.task_row(task, None));
            }
            return page;
        }
        if reach == Reach::AsRoot {
            page.text.push(Block::Gap);
            let why = self.say(Msg::DrillSudo);
            page.text.push(Block::Para(why.into(), Tone::Warn));
        }
        page.numbered = true;
        for (at, drill) in shelf.drills.iter().enumerate() {
            let mark = match self.has_done(drill) {
                true => Mark::Done,
                false => Mark::Number(at + 1),
            };
            let task = self.as_reached(reach, drill.task.pick(language));
            page.row(
                Row::new(
                    drill.title.pick(language),
                    Action::Open(PageId::Drill(drill.id.clone())),
                )
                .mark(Some(mark))
                .blocks(vec![rich(&task)]),
            );
        }
        page
    }

    fn as_reached(&self, reach: Reach, text: &str) -> String {
        match reach {
            Reach::AsRoot => with_sudo(text),
            _ => text.into(),
        }
    }

    pub(super) fn drill_page(&self, id: &str) -> Page {
        let Some((field, drill)) = content::drills().get(id).filter(|_| self.has_drills()) else {
            return Page::default();
        };
        let fresh = OpenDrill::new(id);
        let open = self.drill.as_ref().filter(|open| open.id == id);
        let open = open.unwrap_or(&fresh);
        let language = self.ui_lang().id();
        let reach = (self.world.reach)(field);
        let shelf = content::drills().shelf(field);
        let mut page = Page::new(self.path_of(&PageId::Drill(id.into())), "");
        page.reading = true;
        page.progress = Some((self.drills_done(field), shelf.drills.len()));
        page.text = vec![
            Block::Title(drill.title.pick(language).into()),
            rich(&self.as_reached(reach, drill.task.pick(language))),
        ];
        if let Some(results) = &open.results {
            let (key, tone) = match open.solved() {
                true => (Msg::ExerciseRight, Tone::Good),
                false => (Msg::DrillWrong, Tone::Warn),
            };
            page.text.push(Block::Gap);
            page.text.push(Block::Para(self.say(key).into(), tone));
            let missed = drill.checks.iter().zip(results).filter(|(_, ok)| !**ok);
            for (check, _) in missed {
                page.text.push(Block::Rich {
                    lead: "• ".into(),
                    parts: vec![(check.miss.pick(language).into(), Tone::Text)],
                });
            }
        }
        if open.hint {
            page.text.push(Block::Gap);
            let hint = self.as_reached(reach, drill.hint.pick(language));
            page.text.push(rich(&hint));
        }
        if open.answer {
            page.text.push(Block::Gap);
            for line in &drill.solution {
                let sudo = reach == Reach::AsRoot && line.starts_with("docker ");
                let before = if sudo { "sudo " } else { "" };
                page.text.push(Block::Command(format!("{before}{line}")));
            }
        }

        let solved = open.solved();
        if solved {
            let mut left = shelf.drills.iter().filter(|drill| !self.has_done(drill));
            match left.next() {
                Some(next) => page.row(
                    Row::new(
                        self.say(Msg::ExerciseNext),
                        Action::Open(PageId::Drill(next.id.clone())),
                    )
                    .note(next.title.pick(language)),
                ),
                None => page.row(Row::new(
                    self.say(Msg::ExerciseOther),
                    Action::Open(PageId::Drills(field)),
                )),
            }
        }
        let start = match open.results {
            None => Msg::ExerciseStart,
            Some(_) => Msg::ExerciseAgain,
        };
        page.row(
            Row::new(self.say(start), Action::Drill(Deed::Shell))
                .note(self.say(Msg::ExerciseStartNote))
                .verb(Msg::PageKeyTry),
        );
        if !open.hint && !solved {
            page.row(
                Row::new(self.say(Msg::ExerciseHint), Action::Drill(Deed::Hint))
                    .verb(Msg::PageKeyShow),
            );
        }
        if !open.answer {
            page.row(
                Row::new(self.say(Msg::ExerciseAnswer), Action::Drill(Deed::Answer))
                    .verb(Msg::PageKeyShow),
            );
        }
        if open.ready && !solved {
            page.row(
                Row::new(self.say(Msg::DrillReset), Action::Drill(Deed::Reset))
                    .note(self.say(Msg::DrillResetNote))
                    .verb(Msg::PageKeyTry),
            );
        }
        page
    }

    /// Alıştırma sayfası açılırken durumunu hazırlar.
    pub(super) fn open_drill(&mut self, id: &str) {
        if self.drill.as_ref().is_none_or(|open| open.id != id) {
            self.drill = Some(OpenDrill::new(id));
        }
    }

    pub(super) fn do_drill(&mut self, deed: Deed) {
        let PageId::Drill(id) = self.nav.current().clone() else {
            return;
        };
        self.open_drill(&id);
        let Some(open) = &mut self.drill else {
            return;
        };
        match deed {
            Deed::Shell | Deed::Reset => {
                if deed == Deed::Reset || open.solved() {
                    *open = OpenDrill::new(&id);
                }
                self.pending_drill = Some(id);
                return;
            }
            Deed::Hint => open.hint = true,
            Deed::Answer => open.answer = true,
            Deed::Next => {}
        }
        self.nav.restart(&PageId::Drill(id), (self.now)());
    }

    /// Komut satırı kapandı: sonucu yazar.
    pub(in crate::app) fn back_from_drill(&mut self, id: &str, results: Option<Vec<bool>>) {
        if results.is_none() {
            self.report(self.say(Msg::DrillNotChecked));
        }
        if let Some(open) = self.drill.as_mut().filter(|open| open.id == id) {
            open.results = results;
            if open.solved() && !self.state.file.drills.iter().any(|done| done == id) {
                self.state.file.drills.push(id.into());
                if self.persist_state().is_err() {
                    self.report_unsaved();
                }
            }
        }
        self.nav.restart(&PageId::Drill(id.into()), (self.now)());
    }

    /// Kurulu görevin sayfası kapandıysa neyin silineceği.
    pub(in crate::app) fn drill_to_clean(&self) -> Option<Field> {
        let field = self.drill_left?;
        let open = self.drill.as_ref().filter(|open| open.ready);
        let stays = open.is_some_and(|open| self.nav.has(&PageId::Drill(open.id.clone())));
        // Aynı şeyle yapılan yeni görev kurulurken zaten silinir.
        let pending = self.pending_drill.as_deref();
        let next = pending.and_then(|id| content::drills().get(id));
        (!stays && next.is_none_or(|(next, _)| next != field)).then_some(field)
    }

    /// Ana döngüde: kapanan alıştırmayı temizler, bekleyeni açar.
    pub(in crate::app) fn run_pending_drill(
        &mut self,
        terminal: &mut Terminal<CrosstermBackend<Stdout>>,
    ) -> Result<(), NovaError> {
        if let Some(field) = self.drill_to_clean() {
            self.clean_drill(field, terminal)?;
        }
        let Some(id) = self.pending_drill.take() else {
            return Ok(());
        };
        let Some((field, drill)) = content::drills().get(&id) else {
            return Ok(());
        };
        let tried = self.off_screen(terminal, |app| app.try_drill(field, drill))?;
        match tried {
            Ok(Tried::Checked(results)) => self.back_from_drill(&id, results),
            Ok(Tried::NotPrepared) => self.report(self.say(Msg::DrillNotReady)),
            Err(error) => {
                let why = error.to_string();
                self.report(&self.say_with(Msg::ShellFailed, &[("why", &why)]));
            }
        }
        Ok(())
    }

    /// Görevi kurar, komut satırını açar, kapanınca yapılanı denetler.
    fn try_drill(&mut self, field: Field, drill: &Drill) -> std::io::Result<Tried> {
        let shelf = content::drills().shelf(field);
        let root = (self.world.reach)(field) == Reach::AsRoot;
        let language = self.ui_lang().id();
        let ready = self.drill.as_ref().is_some_and(|open| open.ready);
        println!();
        if root {
            println!("{}", self.in_lines(self.say(Msg::DrillSudo)));
        }
        if !ready {
            println!("{}", self.in_lines(self.say(Msg::DrillPreparing)));
            self.drill_left = Some(field);
            let script = shelf.preparing(drill);
            let status = run_in_foreground(&mut sh(&script, root))?;
            if !status.success() {
                // Ulaşılamadıysa hiçbir şey kurulmamıştır.
                if status.code() == Some(UNREACHED) {
                    self.drill_left = None;
                }
                println!("\n{}", self.in_lines(self.say(Msg::DrillNotReady)));
                print!("{} ", self.say(Msg::HereContinue));
                std::io::stdout().flush()?;
                std::io::stdin().lock().read_line(&mut String::new())?;
                return Ok(Tried::NotPrepared);
            }
            if let Some(open) = &mut self.drill {
                open.ready = true;
            }
        }
        let reach = if root { Reach::AsRoot } else { Reach::Ready };
        let task = self.as_reached(reach, drill.task.pick(language));
        let task = self.say_with(Msg::ShellTask, &[("task", &task.replace('`', ""))]);
        println!("{}", self.in_lines(&task));
        println!("{}", self.in_lines(self.say(Msg::ShellHow)));

        let shell = match which::which("bash").is_ok() {
            true => ("bash", ["--noprofile", "--norc", "-i"].as_slice()),
            false => ("sh", ["-i"].as_slice()),
        };
        let mut command = Command::new(shell.0);
        command
            .args(shell.1)
            .current_dir(&self.home_dir)
            .env("PS1", "(nova-alistirma) \\w $ ")
            .env("NOVA_PRACTICE", "1");
        run_in_foreground(&mut command)?;
        crate::terminal_guard::line_settings::restore();

        println!("\n{}", self.in_lines(self.say(Msg::DrillChecking)));
        let output = sh(&shelf.checking(drill), root)
            .stdin(Stdio::inherit())
            .stderr(Stdio::null())
            .output()?;
        let said = String::from_utf8_lossy(&output.stdout);
        let results: Vec<bool> = said.lines().map(|line| line == "1").collect();
        let all = results.len() == drill.checks.len();
        Ok(Tried::Checked(all.then_some(results)))
    }

    /// Kurulu görev bırakıldı. Bu arada açılan ve daha kurulmamış görev kalır.
    pub(in crate::app) fn leave_drill(&mut self) {
        self.drill_left = None;
        self.drill = self.drill.take().filter(|open| !open.ready);
    }

    /// Alıştırmadan kalanları siler. Parola gerekirse ekranı bırakır.
    pub(in crate::app) fn clean_drill(
        &mut self,
        field: Field,
        terminal: &mut Terminal<CrosstermBackend<Stdout>>,
    ) -> Result<(), NovaError> {
        self.leave_drill();
        let shelf = content::drills().shelf(field);
        let script = shelf.cleaning();
        let clean = if (self.world.reach)(field) == Reach::AsRoot {
            let cleaned = self.off_screen(terminal, |_| {
                println!();
                run_in_foreground(&mut sh(&script, true))
            })?;
            cleaned.is_ok_and(|status| status.success())
        } else {
            let ended = crate::progress::capture("sh", &["-c", &script], &[], CLEAN_LIMIT);
            ended.is_some_and(|(code, _)| code == 0)
        };
        if !clean {
            let command = &shelf.by_hand;
            self.report(&self.say_with(Msg::DrillLeft, &[("command", command)]));
        }
        Ok(())
    }
}
