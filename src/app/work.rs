//! Kurma, güncelleme ve kaldırma işi.
//!
//! Sayfada yazan komutlar sırayla ve arka planda çalışır; bu sırada Nova'da
//! gezilebilir. Bir uygulamanın komutu hata verirse onun kalan adımları
//! atlanır, sıradaki uygulamaya geçilir. sudo'nun soracağı parola için ekran
//! baştan bir kez bırakılır.

use super::fetch::Lists;
use super::pages::{Block, PageId};
use super::App;
use crate::error::NovaError;
use crate::i18n::Msg;
use crate::machine::System;
use crate::process::run_in_foreground;
use crate::store::host::HostTools;
use crate::store::install::InstallOutcome;
use crate::store::sync::nova_managed_store_id;
use crate::store::way::{removal_steps, upgrade_steps, InstallHost, InstallWay};
use crate::store::{Store, StoreEntry};
use crate::update::{GitHubRelease, UpdateOutcome};
use ratatui::{backend::CrosstermBackend, Terminal};
use std::io::{BufRead, Stdout, Write};
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender, TryRecvError};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

pub use crate::store::step::{Problem, Step};

/// sudo parolayı 5 ile 15 dakika hatırlar; uzun iş sürerken bundan önce
/// yenilenir.
const KEEP_EVERY: Duration = Duration::from_secs(60);
/// Çıkmak için ikinci Ctrl+C bu süre içinde gelmelidir.
const SURE_WITHIN: Duration = Duration::from_secs(6);
/// Uygulama başına saklanan çıktı satırı.
const LOG_LINES: usize = 400;

/// İşin amacı.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Goal {
    Install,
    Update,
    Remove,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Waiting,
    Running,
    Done,
    Failed,
}

/// Bir uygulamanın adımları ve durumu.
#[derive(Debug, Clone)]
pub struct WorkItem {
    pub id: String,
    pub name: String,
    pub steps: Vec<(Step, State)>,
    pub state: State,
    pub problem: Option<Problem>,
    /// Komutların yazdığı son satırlar.
    pub log: Vec<String>,
}

enum Phase {
    /// sudo'nun parola sorması bekleniyor.
    Password,
    Running(Receiver<Event>),
    Ended,
}

/// Bir ya da birkaç uygulamanın kurulması, güncellenmesi ya da kaldırılması.
pub struct Work {
    pub goal: Goal,
    pub items: Vec<WorkItem>,
    /// Çalışan adımın başladığı an.
    pub(super) since: Instant,
    phase: Phase,
    stop: Arc<AtomicBool>,
    /// Son çıkma isteği.
    asked_to_leave: Option<Instant>,
    /// Çalışan komut bitince Nova kapanacak mı?
    leaving: bool,
    /// Sonuç görüldü mü?
    seen: bool,
}

/// Çalışan işin bildirdikleri; sayılar uygulamanın ve adımın sırasıdır.
enum Event {
    Step(usize, usize, State),
    Line(usize, String),
    Ended(usize, Result<Option<InstallOutcome>, Problem>),
}

pub type RunStep = dyn Fn(&Step, &mut dyn FnMut(&str), &AtomicBool) -> Result<Option<InstallOutcome>, Problem>
    + Send
    + Sync;

/// İşin Nova'nın dışına dokunduğu yerler; testler sahtesini verir.
pub struct World {
    pub run: Arc<RunStep>,
    /// sudo şu an parola sormadan çalışıyor mu?
    pub unlocked: fn() -> bool,
    /// Programın bağlantıları izlenmiş yolu.
    pub find: fn(&str) -> Option<PathBuf>,
    /// Hiçbir şeyi değiştirmeyen bir komutun yazdıkları.
    pub ask: fn(&[&str]) -> Option<String>,
    /// Nova'nın açık olduğu makine.
    pub host: fn(System) -> InstallHost,
    /// Mağaza ve komut listelerinin yenisi.
    pub renew: fn(&Store, Option<&str>) -> Lists,
    /// PATH'teki programlar, ada göre.
    pub programs: fn() -> Vec<PathBuf>,
    /// Nova'nın bu sürümünü indirir, doğrular ve kurar.
    pub install_nova: fn(&GitHubRelease) -> Result<UpdateOutcome, String>,
}

impl World {
    pub(super) fn real() -> Self {
        Self {
            run: Arc::new(crate::store::step::run),
            unlocked: crate::store::host::sudo_credentials_cached,
            find: |program| {
                let path = crate::detection::resolve(program).1?;
                Some(path.canonicalize().unwrap_or(path))
            },
            ask: |argv| {
                let (program, args) = argv.split_first()?;
                let output = Command::new(program)
                    .args(args)
                    .env("LC_ALL", "C.UTF-8")
                    .stdin(std::process::Stdio::null())
                    .output()
                    .ok()?;
                Some(String::from_utf8_lossy(&output.stdout).into_owned())
            },
            host: |system| InstallHost::here(system, HostTools::detect()),
            renew: Lists::download,
            programs: crate::detection::programs,
            install_nova: crate::update::install_nova_release,
        }
    }
}

impl Work {
    pub fn running(&self) -> bool {
        matches!(self.phase, Phase::Running(_))
    }

    /// Ctrl+C iki kez basıldı mı?
    pub fn leaving(&self) -> bool {
        self.leaving
    }

    pub fn stopping(&self) -> bool {
        self.stop.load(Ordering::Relaxed)
    }

    /// Sonucu daha görülmemiş ya da süren iş; ana ekranda yer alır.
    pub(super) fn wants_attention(&self) -> bool {
        self.running() || !self.seen
    }

    pub(super) fn in_state(&self, state: State) -> impl Iterator<Item = &WorkItem> {
        self.items.iter().filter(move |item| item.state == state)
    }

    /// Olmayan ve hiç başlamayanların kimlikleri.
    pub(super) fn left(&self) -> Vec<String> {
        let left = self.items.iter().filter(|item| item.state != State::Done);
        left.map(|item| item.id.clone()).collect()
    }

    /// Çalışan komut yarıda kesilebilir mi?
    pub(super) fn can_be_cut(&self) -> bool {
        self.in_state(State::Running)
            .flat_map(|item| &item.steps)
            .filter(|(_, state)| *state == State::Running)
            .all(|(step, _)| step.can_be_cut())
    }
}

/// Adımları sırayla yapar ve olanları bildirir.
fn drive(items: &[Vec<Step>], run: &RunStep, stop: &AtomicBool, tell: &mut dyn FnMut(Event)) {
    // Birkaç uygulamanın ortak komutu (`apt update`, cargo'nun kurulması) bir
    // kez çalışır; olmadıysa öbürlerinde de yeniden denenmez.
    let mut known: Vec<(&Step, Option<Problem>)> = Vec::new();
    for (i, steps) in items.iter().enumerate() {
        if stop.load(Ordering::Relaxed) {
            return;
        }
        let mut outcome = None;
        let mut problem = None;
        for (j, step) in steps.iter().enumerate() {
            let command = step.shown().is_some();
            let before = known.iter().find(|(other, _)| command && *other == step);
            let result = match before {
                Some((_, None)) => Ok(None),
                Some((_, Some(problem))) => Err(problem.clone()),
                // Durdurulan iş yeni komut başlatmaz.
                None if command && stop.load(Ordering::Relaxed) => {
                    problem = Some(Problem::Stopped);
                    break;
                }
                None => {
                    tell(Event::Step(i, j, State::Running));
                    let result = run(step, &mut |line| tell(Event::Line(i, line.into())), stop);
                    match result {
                        // Durdurulan komut hata koduyla biter.
                        Err(_) if stop.load(Ordering::Relaxed) => Err(Problem::Stopped),
                        result => result,
                    }
                }
            };
            if command && before.is_none() {
                known.push((step, result.as_ref().err().cloned()));
            }
            match result {
                Ok(found) => {
                    tell(Event::Step(i, j, State::Done));
                    outcome = found.or(outcome);
                }
                Err(why) => {
                    tell(Event::Step(i, j, State::Failed));
                    if !step.may_fail() || why == Problem::Stopped {
                        problem = Some(why);
                        break;
                    }
                }
            }
        }
        tell(Event::Ended(i, problem.map_or(Ok(outcome), Err)));
    }
}

/// Dönen değer yaşadıkça sudo'nun izni tazelenir.
fn keep_unlocked(unlocked: fn() -> bool) -> Sender<()> {
    let (guard, ended) = mpsc::channel();
    thread::spawn(move || {
        while ended.recv_timeout(KEEP_EVERY) == Err(RecvTimeoutError::Timeout) {
            unlocked();
        }
    });
    guard
}

/// Güncelleme komutu daha yenisini bulamadı mı? Paket yöneticileri bunu
/// yazar ama hata saymaz.
fn nothing_newer(log: &[String]) -> bool {
    log.iter().any(|line| {
        let line = line.trim().to_lowercase();
        // apt; "10 upgraded" ile karışmasın diye satırın başına bakılır.
        line.starts_with("0 upgraded, 0 newly installed")
            // dnf, pacman, zypper, flatpak
            || line.contains("nothing to do")
            // pipx
            || line.contains("is already at latest version")
            // cargo
            || line.contains("is already installed, use --force")
            // snap
            || line.contains("has no updates available")
            // brew
            || line.starts_with("warning:") && line.ends_with("already installed")
    })
}

/// Hatanın okuyanın anlayacağı nedeni.
pub(super) fn reason(problem: &Problem, log: &[String]) -> Msg {
    use Msg::{
        WhyBadFile, WhyBusy, WhyCertificate, WhyDenied, WhyDiskFull, WhyNoMemory, WhyNoNetwork,
        WhyNoPackage, WhyNoProgram, WhyOldCompiler, WhyOldLists, WhyServer, WhyStopped, WhyUnknown,
    };
    const SIGNS: &[(&str, Msg)] = &[
        ("could not get lock", WhyBusy),
        ("unable to acquire the dpkg frontend lock", WhyBusy),
        ("unable to lock database", WhyBusy),
        ("is another process using it", WhyBusy),
        ("no space left on device", WhyDiskFull),
        ("don't have enough free space", WhyDiskFull),
        ("not enough free disk space", WhyDiskFull),
        ("enospc", WhyDiskFull),
        ("peer certificate", WhyCertificate),
        ("certificate verify failed", WhyCertificate),
        ("certificate verification failed", WhyCertificate),
        ("failed to verify certificate", WhyCertificate),
        ("issuer certificate", WhyCertificate),
        ("certificate is not yet valid", WhyCertificate),
        ("temporary failure", WhyNoNetwork),
        ("could not resolve", WhyNoNetwork),
        ("couldn't resolve", WhyNoNetwork),
        ("could not connect", WhyNoNetwork),
        ("couldn't connect", WhyNoNetwork),
        ("network is unreachable", WhyNoNetwork),
        ("no route to host", WhyNoNetwork),
        ("connection timed out", WhyNoNetwork),
        ("connection refused", WhyNoNetwork),
        ("failed to establish a new connection", WhyNoNetwork),
        ("failed to retrieve file", WhyNoNetwork),
        ("spurious network error", WhyNoNetwork),
        ("enotfound", WhyNoNetwork),
        ("eai_again", WhyNoNetwork),
        ("dial tcp", WhyNoNetwork),
        ("failed to lookup address", WhyNoNetwork),
        ("host not found", WhyNoNetwork),
        ("timeout: ", WhyNoNetwork),
        // Nova'nın kendi indirmeleri.
        ("): http ", WhyServer),
        ("yanıtı verdi", WhyServer),
        ("checksum uyuşmazlığı", WhyBadFile),
        ("arşiv hatası", WhyBadFile),
        ("imza doğrulanamadı", WhyBadFile),
        ("ağ hatası", WhyNoNetwork),
        ("  404  not found", WhyOldLists),
        ("unable to locate package", WhyNoPackage),
        ("has no installation candidate", WhyNoPackage),
        ("target not found", WhyNoPackage),
        ("no match for argument", WhyNoPackage),
        ("no matching distribution found", WhyNoPackage),
        ("in registry `crates-io`", WhyNoPackage),
        ("npm error 404", WhyNoPackage),
        ("requires rustc", WhyOldCompiler),
        ("is not supported by the following package", WhyOldCompiler),
        ("`edition2024` is required", WhyOldCompiler),
        ("older than the `2024` edition", WhyOldCompiler),
        ("requires go >=", WhyOldCompiler),
        ("requires a different python", WhyOldCompiler),
        ("signal: 9", WhyNoMemory),
        ("cannot allocate memory", WhyNoMemory),
        ("is not in the sudoers", WhyDenied),
        ("a password is required", WhyDenied),
        ("permission denied", WhyDenied),
        ("eacces", WhyDenied),
        ("are you root", WhyDenied),
    ];
    let mut text = match problem {
        Problem::Stopped => return WhyStopped,
        Problem::NoProgram => return WhyNoProgram,
        Problem::Exit(_) => String::new(),
        Problem::Other(why) => why.clone(),
    };
    for line in log {
        text.push('\n');
        text.push_str(line);
    }
    let text = text.to_lowercase();
    SIGNS
        .iter()
        .find(|(sign, _)| text.contains(sign))
        .map_or(WhyUnknown, |(_, why)| *why)
}

/// Paketle birlikte kalkacak öteki paketler; `apt-get -s` ya da
/// `dnf --assumeno` çıktısından.
fn also_removed(text: &str, package: &str) -> Vec<String> {
    let mut names = Vec::new();
    let mut dependents = false;
    for line in text.lines() {
        let mut words = line.split_whitespace();
        let name = if let Some(rest) = line.strip_prefix("Remv ") {
            rest.split_whitespace().next()
        } else if line.starts_with(' ') && dependents {
            words.next()
        } else {
            dependents = line.starts_with("Removing dependent packages");
            None
        };
        names.extend(name.filter(|name| *name != package).map(str::to_string));
    }
    names
}

impl App {
    /// Bir iş sürüyor mu?
    pub fn work_running(&self) -> bool {
        self.work.as_ref().is_some_and(Work::running)
    }

    /// Başlamak için sudo parolası mı bekleniyor?
    pub fn waits_for_password(&self) -> bool {
        let work = self.work.as_ref();
        work.is_some_and(|work| matches!(work.phase, Phase::Password))
    }

    /// Bakılan sistemin kurulum bilgisi.
    pub(crate) fn shown_host(&self) -> InstallHost {
        if self.is_foreign() {
            InstallHost::elsewhere(self.system())
        } else {
            self.install_host.clone()
        }
    }

    /// Bir uygulama için yapılacaklar; Nova yapamıyorsa boş.
    pub(crate) fn work_steps(&self, goal: Goal, entry: &StoreEntry) -> Vec<Step> {
        let own = || Box::new(entry.clone());
        let program = || (self.world.find)(&entry.executable);
        let host = &self.install_host;
        let (commands, last) = match goal {
            Goal::Install => match self.way_of(entry) {
                InstallWay::Archive => return vec![Step::Unpack(own())],
                InstallWay::Steps(commands) => (Some(commands), Step::Check(own())),
                InstallWay::Manual => return Vec::new(),
            },
            Goal::Update | Goal::Remove => {
                let Some(program) = program() else {
                    return Vec::new();
                };
                let by_nova = nova_managed_store_id(&program).is_some_and(|id| id == entry.id);
                match goal {
                    Goal::Remove if by_nova => return vec![Step::Discard(own())],
                    Goal::Remove => (removal_steps(entry, host, &program), Step::Forget(own())),
                    _ if by_nova => {
                        let release = self.store_update_for(&entry.id).cloned();
                        return vec![Step::Release(own(), release.map(Box::new))];
                    }
                    _ => (upgrade_steps(entry, host, &program), Step::Check(own())),
                }
            }
        };
        let Some(commands) = commands else {
            return Vec::new();
        };
        commands.into_iter().map(Step::Run).chain([last]).collect()
    }

    /// Yönetici isteyen adımlar bu makinede çalışabilir mi?
    pub(crate) fn can_run(&self, steps: &[Step]) -> bool {
        self.install_host.sudo || !steps.iter().any(Step::uses_sudo)
    }

    /// İşi başlatır. sudo parola soracaksa önce ekran bırakılır
    /// ([`App::run_pending_password`]).
    pub(crate) fn start_work(&mut self, goal: Goal, ids: &[String]) {
        if self.work_running() || self.waits_for_password() {
            let busy = self.work_title();
            self.notice(self.say_with(Msg::WorkWait, &[("work", &busy)]));
            return;
        }
        if self.installing_nova() {
            self.notice(self.say(Msg::WorkBusy));
            return;
        }
        let items: Vec<WorkItem> = ids
            .iter()
            .filter_map(|id| self.store.get_by_id(id))
            .filter_map(|entry| {
                let steps = self.work_steps(goal, entry);
                (!steps.is_empty()).then(|| WorkItem {
                    id: entry.id.clone(),
                    name: entry.name.clone(),
                    steps: steps.into_iter().map(|s| (s, State::Waiting)).collect(),
                    state: State::Waiting,
                    problem: None,
                    log: Vec::new(),
                })
            })
            .collect();
        if items.is_empty() {
            self.notice(self.say(Msg::WorkNothing));
            return;
        }
        let steps = || items.iter().flat_map(|item| &item.steps);
        let sudo = steps().any(|(step, _)| step.uses_sudo());
        if sudo && !self.install_host.sudo {
            self.notice(self.say(Msg::WorkNeedsRoot));
            return;
        }
        let locked = sudo && !(self.world.unlocked)();
        self.work = Some(Work {
            goal,
            items,
            since: (self.now)(),
            phase: Phase::Password,
            stop: Arc::default(),
            asked_to_leave: None,
            leaving: false,
            seen: true,
        });
        if matches!(self.nav.current(), PageId::Confirm { .. }) {
            self.nav.back();
        }
        if self.nav.current() == &PageId::Work {
            self.nav.back();
        }
        self.nav.open(PageId::Work);
        if !locked {
            self.begin_work();
        }
    }

    /// Adımları arka planda çalıştırmaya başlar.
    fn begin_work(&mut self) {
        let now = (self.now)();
        let run = Arc::clone(&self.world.run);
        let unlocked = self.world.unlocked;
        let Some(work) = &mut self.work else {
            return;
        };
        let items = work.plan();
        let stop = Arc::clone(&work.stop);
        let sudo = items.iter().flatten().any(Step::uses_sudo);
        let (sender, events) = mpsc::channel();
        work.phase = Phase::Running(events);
        work.since = now;
        thread::spawn(move || {
            let _awake = sudo.then(|| keep_unlocked(unlocked));
            drive(&items, run.as_ref(), &stop, &mut |event| {
                // Nova kapanıyorsa dinleyen yoktur; iş yine de tamamlanır.
                let _ = sender.send(event);
            });
        });
    }

    /// Süren işi durdurur; çalışan sistem paketi komutunun bitmesi beklenir.
    pub(crate) fn stop_work(&mut self) {
        let Some(work) = self.work.as_ref().filter(|work| work.running()) else {
            return;
        };
        work.stop.store(true, Ordering::Relaxed);
        if !work.can_be_cut() {
            self.notice(self.say(Msg::WorkStopping));
        }
    }

    /// Nova'dan çıkar. Süren iş varsa önce sorar, sonra çalışan komutun
    /// bitmesini bekler: paket yöneticisi yarıda bırakılmaz.
    pub(crate) fn quit_pages(&mut self) {
        if !self.work_running() {
            self.running = false;
            return;
        }
        let now = (self.now)();
        let title = self.work_title();
        let Some(work) = &mut self.work else {
            return;
        };
        let asked = work.asked_to_leave.replace(now);
        let sure = asked.is_some_and(|at| now.saturating_duration_since(at) < SURE_WITHIN);
        let answer = if sure || work.leaving {
            work.leaving = true;
            self.stop_work();
            Msg::WorkLeaving
        } else {
            Msg::WorkQuit
        };
        self.notice(self.say_with(answer, &[("work", &title)]));
    }

    /// Çalışan işten gelenleri işler; her karede çağrılır.
    pub(crate) fn poll_work(&mut self) {
        loop {
            let Some(Work {
                phase: Phase::Running(events),
                ..
            }) = &self.work
            else {
                return;
            };
            match events.try_recv() {
                Ok(event) => self.apply_event(event),
                Err(TryRecvError::Empty) => return,
                Err(TryRecvError::Disconnected) => return self.end_work(),
            }
        }
    }

    fn apply_event(&mut self, event: Event) {
        let now = (self.now)();
        let Some(work) = &mut self.work else {
            return;
        };
        match event {
            Event::Step(i, j, state) => {
                let item = &mut work.items[i];
                item.steps[j].1 = state;
                item.state = State::Running;
                if state == State::Running {
                    work.since = now;
                }
            }
            Event::Line(i, line) => {
                let log = &mut work.items[i].log;
                if log.len() == LOG_LINES {
                    log.remove(0);
                }
                log.push(line);
            }
            Event::Ended(i, result) => {
                let item = &mut work.items[i];
                match result {
                    Ok(outcome) => {
                        item.state = State::Done;
                        let (goal, id) = (work.goal, item.id.clone());
                        let version = outcome.map(|outcome| outcome.version);
                        match goal {
                            Goal::Remove => self.record_removed(&id),
                            _ => self.record_installed(&id, version.as_deref()),
                        }
                    }
                    Err(problem) => {
                        item.state = State::Failed;
                        item.problem = Some(problem);
                    }
                }
            }
        }
    }

    fn end_work(&mut self) {
        let host = (self.world.host)(self.machine.system);
        let here = self.nav.current() == &PageId::Work;
        let Some(work) = &mut self.work else {
            return;
        };
        work.phase = Phase::Ended;
        work.seen = here;
        for item in &mut work.items {
            // İşi yapan iş parçacığı çöktüyse sonuç gelmemiştir.
            if item.state == State::Running {
                item.state = State::Failed;
                item.problem = Some(Problem::Other(String::new()));
            }
        }
        let old_lists = work.in_state(State::Failed).any(|item| {
            let problem = item.problem.as_ref();
            problem.is_some_and(|problem| reason(problem, &item.log) == Msg::WhyOldLists)
        });
        if work.leaving {
            self.running = false;
        }
        self.install_host = host;
        self.install_host.old_lists |= old_lists;
        self.refresh_detection();
        self.nav.restart(&PageId::Work, (self.now)());
        if !here {
            let (text, good) = self.work_result();
            let sign = if good {
                "✓"
            } else {
                self.say(Msg::ErrorPrefix)
            };
            self.notice(format!("{sign} {text}."));
        }
    }

    /// İş sayfası ekrandaysa sonucu görülmüştür.
    pub(crate) fn look_at_work(&mut self) {
        if self.nav.current() == &PageId::Work {
            if let Some(work) = &mut self.work {
                work.seen = true;
            }
        }
    }

    /// İşin yapıldığı uygulamanın adı ya da kaç uygulama olduğu.
    pub(crate) fn work_name(&self) -> String {
        let Some(work) = &self.work else {
            return String::new();
        };
        self.names_or_count(work.items.iter().map(|item| item.name.as_str()))
    }

    pub(crate) fn names_or_count<'a>(&self, names: impl Iterator<Item = &'a str>) -> String {
        let names: Vec<&str> = names.collect();
        match names[..] {
            [one] => one.into(),
            _ => self.say_with(Msg::AppsCount, &[("n", &names.len().to_string())]),
        }
    }

    /// "htop kuruldu" gibi bir sonuç ve her şey oldu mu? Bir kısmı olmadıysa
    /// önce olmayanlar söylenir.
    pub(crate) fn work_result(&self) -> (String, bool) {
        let Some(work) = &self.work else {
            return (String::new(), true);
        };
        let (yes, no) = match work.goal {
            Goal::Install => (Msg::WorkInstalled, Msg::WorkNotInstalled),
            Goal::Update => (Msg::WorkUpdated, Msg::WorkNotUpdated),
            Goal::Remove => (Msg::WorkRemoved, Msg::WorkNotRemoved),
        };
        let (done, left): (Vec<_>, Vec<_>) = work
            .items
            .iter()
            .partition(|item| item.state == State::Done);
        let (same, done): (Vec<_>, Vec<_>) = done
            .into_iter()
            .partition(|item| work.goal == Goal::Update && nothing_newer(&item.log));
        let groups = [(no, &left), (Msg::WorkNewest, &same), (yes, &done)];
        let sentences = groups.map(|(key, items)| {
            let names = items.iter().map(|item| item.name.as_str());
            let name = (!items.is_empty()).then(|| self.names_or_count(names));
            name.map(|name| self.say_with(key, &[("name", &name)]))
        });
        let text: Vec<String> = sentences.into_iter().flatten().collect();
        (text.join(". "), left.is_empty())
    }

    /// Kaldırılınca birlikte gidecek öteki paketler.
    pub(super) fn look_for_dependents(&mut self, ids: &[String]) {
        self.also_removed = ids
            .iter()
            .filter_map(|id| self.store.get_by_id(id))
            .flat_map(|entry| {
                let steps = self.work_steps(Goal::Remove, entry);
                let packages = steps.iter().filter_map(|step| match step {
                    Step::Run(plan) => {
                        let package = plan.argv.last()?.as_str();
                        let question: &[&str] = match plan.method {
                            crate::store::InstallMethod::Apt => &["apt-get", "-s", "remove"],
                            crate::store::InstallMethod::Dnf => &["dnf", "remove", "--assumeno"],
                            _ => return None,
                        };
                        let question = [question, &[package]].concat();
                        Some(also_removed(&(self.world.ask)(&question)?, package))
                    }
                    _ => None,
                });
                packages.flatten().collect::<Vec<_>>()
            })
            .collect();
    }

    /// Bekleyen iş varsa ekranı bırakır, sudo'nun parola sormasını sağlar ve
    /// işi başlatır. Nova parolayı görmez.
    pub(crate) fn run_pending_password(
        &mut self,
        terminal: &mut Terminal<CrosstermBackend<Stdout>>,
    ) -> Result<(), NovaError> {
        if !self.waits_for_password() {
            return Ok(());
        }
        let granted = self.off_screen(terminal, |app| {
            app.introduce_password()?;
            let granted = run_in_foreground(Command::new("sudo").arg("-v"));
            crate::terminal_guard::line_settings::restore();
            match granted {
                Ok(status) if status.success() => {
                    // sudo parolayı hiç hatırlamayacak biçimde ayarlanmışsa
                    // komutlar burada çalışır, parolayı her birinde sorar.
                    if !(app.world.unlocked)() {
                        println!("\n  {}", app.say(Msg::WorkPasswordAgain));
                        app.work_in_view()?;
                    }
                    Ok(true)
                }
                _ => Ok(false),
            }
        })?;
        if !matches!(granted, Ok(true)) {
            self.work = None;
            self.nav.back();
            self.notice(self.say(Msg::WorkNoPassword));
        } else if self.waits_for_password() {
            self.begin_work();
        }
        Ok(())
    }

    /// Parola istenmeden önce ne olacağını yazar.
    fn introduce_password(&self) -> std::io::Result<()> {
        let mut out = std::io::stdout();
        writeln!(out)?;
        for block in self.page().text {
            match block {
                Block::Title(title) => writeln!(out, "  {title}\n")?,
                Block::Command(command) => writeln!(out, "  $ {command}")?,
                _ => {}
            }
        }
        writeln!(out, "\n  {}\n", self.say(Msg::WorkPassword))?;
        out.flush()
    }

    /// Adımları bu pencerede, Nova'nın ekranı kapalıyken yapar.
    fn work_in_view(&mut self) -> std::io::Result<()> {
        let run = Arc::clone(&self.world.run);
        let Some(work) = &mut self.work else {
            return Ok(());
        };
        let (items, stop) = (work.plan(), Arc::clone(&work.stop));
        let (sender, events) = mpsc::channel();
        work.phase = Phase::Running(events);
        let run = move |step: &Step, line: &mut dyn FnMut(&str), stop: &AtomicBool| match step {
            Step::Run(plan) => {
                println!("\n$ {}", plan.rendered());
                let (program, args) = plan.argv.split_first().unzip();
                let mut command = Command::new(program.map_or("true", String::as_str));
                command
                    .args(args.unwrap_or_default())
                    .envs(crate::store::step::environment(plan.method));
                let status = run_in_foreground(&mut command);
                crate::terminal_guard::line_settings::restore();
                match status {
                    Ok(status) if status.success() => Ok(None),
                    Ok(status) => Err(Problem::Exit(status.code())),
                    Err(error) => Err(Problem::Other(error.to_string())),
                }
            }
            _ => run(step, line, stop),
        };
        drive(&items, &run, &stop, &mut |event| {
            let _ = sender.send(event);
        });
        drop(sender);
        self.poll_work();
        if !self.work_result().1 {
            print!("\n{} ", self.say(Msg::HereContinue));
            std::io::stdout().flush()?;
            std::io::stdin().lock().read_line(&mut String::new())?;
        }
        Ok(())
    }
}

impl Work {
    fn plan(&self) -> Vec<Vec<Step>> {
        let steps = |item: &WorkItem| item.steps.iter().map(|(step, _)| step.clone()).collect();
        self.items.iter().map(steps).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_reason_is_told_from_the_output() {
        let why = |lines: &[&str]| {
            let log: Vec<String> = lines.iter().map(|line| line.to_string()).collect();
            reason(&Problem::Exit(Some(100)), &log)
        };
        assert_eq!(
            why(&["E: Unable to locate package htop"]),
            Msg::WhyNoPackage
        );
        // Ağ yoksa paket de bulunamaz; asıl neden ağdır.
        assert_eq!(
            why(&[
                "W: Failed to fetch http://deb.debian.org/dists/trixie/InRelease  Temporary failure resolving 'deb.debian.org'",
                "E: Unable to locate package htop",
            ]),
            Msg::WhyNoNetwork
        );
        assert_eq!(
            why(&["E: Could not get lock /var/lib/dpkg/lock-frontend. It is held by process 812 (unattended-upgr)"]),
            Msg::WhyBusy
        );
        assert_eq!(
            why(&["E: Failed to fetch http://deb.debian.org/pool/h.deb  404  Not Found [IP: 1.2.3.4 80]"]),
            Msg::WhyOldLists
        );
        assert_eq!(
            why(&["error: rustc 1.75.0 is not supported by the following package:"]),
            Msg::WhyOldCompiler
        );
        assert_eq!(why(&["  (signal: 9, SIGKILL: kill)"]), Msg::WhyNoMemory);
        for tls in [
            "  [60] SSL peer certificate or SSH remote key was not OK",
            "[SSL: CERTIFICATE_VERIFY_FAILED] certificate verify failed: unable to get local issuer",
            "tls: failed to verify certificate: x509: certificate signed by unknown authority",
            "Certificate verification failed: The certificate is NOT trusted.",
        ] {
            assert_eq!(why(&[tls]), Msg::WhyCertificate, "{tls}");
        }
        assert_eq!(why(&["Setting up ca-certificates"]), Msg::WhyUnknown);
        assert_eq!(why(&["bir şey oldu"]), Msg::WhyUnknown);
        assert_eq!(reason(&Problem::Stopped, &[]), Msg::WhyStopped);
        assert_eq!(reason(&Problem::NoProgram, &[]), Msg::WhyNoProgram);
        assert_eq!(
            reason(&Problem::Other("io: Connection refused".into()), &[]),
            Msg::WhyNoNetwork
        );
    }

    #[test]
    fn packages_that_go_together_are_read_from_apt_and_dnf() {
        let apt = "Reading package lists...\nRemv git-remote-hg [1.0]\nRemv curl [8.14.1-2]\n";
        assert_eq!(also_removed(apt, "curl"), ["git-remote-hg"]);
        let dnf = "\
Package          Arch   Version       Repository  Size
Removing:
 gnupg2-verify   x86_64 2.4.9-5.fc43  anaconda    348.5 KiB
Removing dependent packages:
 dnf5-plugins    x86_64 5.2.18.0-5    anaconda    1.3 MiB
Removing unused dependencies:
 libksba         x86_64 1.6.7-4       anaconda    398.5 KiB

Transaction Summary:
 Removing:          3 packages
";
        assert_eq!(also_removed(dnf, "gnupg2-verify"), ["dnf5-plugins"]);
        assert!(also_removed("", "curl").is_empty());
    }
}
