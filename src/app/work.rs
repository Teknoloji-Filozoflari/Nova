//! Kurma, güncelleme ve kaldırma işi.
//!
//! Sayfada yazan komutlar sırayla ve arka planda çalışır; bu sırada Nova'da
//! gezilebilir. Bir uygulamanın komutu hata verirse onun kalan adımları
//! atlanır, sıradaki uygulamaya geçilir. sudo'nun soracağı parola için ekran
//! baştan bir kez bırakılır.

use super::fetch::Lists;
use super::pages::{self, Block, Found, PageId, Reach};
use super::setup::{About, Rights};
use super::App;
use crate::content::drills::Field;
use crate::content::settings::{Ask, Line, View};
use crate::content::Text;
use crate::desktop::{self, Program};
use crate::detection::InstalledStatus;
use crate::error::NovaError;
use crate::i18n::Msg;
use crate::machine::{Family, System};
use crate::process::{run_in_foreground, watch_interrupts};
use crate::settings::choices::{Choices, Known};
use crate::settings::{Here, Seen};
use crate::startup::{startup, Startup};
use crate::store::held::Held;
use crate::store::host::HostTools;
use crate::store::install::InstallOutcome;
use crate::store::step::run_in_view;
use crate::store::sync::nova_managed_store_id;
use crate::store::way::{removal_steps, upgrade_steps, InstallHost, InstallWay};
use crate::store::{InstallMethod, Store, StoreEntry};
use crate::ui::pages::wrap;
use crate::update::{GitHubRelease, UpdateOutcome};
use ratatui::{backend::CrosstermBackend, Terminal};
use serde::{Deserialize, Serialize};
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
/// Terminale yazılan açıklamanın en uzun satırı; daha uzunu zor okunur.
const READABLE: usize = 76;
/// Uygulama başına saklanan çıktı satırı.
const LOG_LINES: usize = 400;

/// İşin amacı.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Goal {
    Install,
    Update,
    Remove,
    /// Ayarı uygula.
    Apply,
    /// Ayarı eski hâline döndür.
    Undo,
    /// Hiçbir şeyi değiştirmeyen komutları çalıştır.
    Look,
    /// Açılışta başlat.
    TurnOn,
    /// Açılışta başlatma.
    TurnOff,
    /// Paketi bu sürümde tut.
    Hold,
    /// Sabit paketi serbest bırak.
    Free,
}

impl Goal {
    /// İş bir uygulamada değil, bir ayarda mı?
    pub fn is_setting(self) -> bool {
        matches!(self, Self::Apply | Self::Undo | Self::Look)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Waiting,
    Running,
    Done,
    Failed,
}

/// Bir uygulamanın ya da ayarın adımları ve durumu.
#[derive(Debug, Clone)]
pub struct WorkItem {
    pub id: String,
    pub name: String,
    pub steps: Vec<(Step, State)>,
    pub state: State,
    pub problem: Option<Problem>,
    /// Komutların yazdığı son satırlar.
    pub log: Vec<String>,
    /// Ayarı geri alacak adımlar.
    pub undo: Vec<(Step, State)>,
    /// Yarım kalırsa dışarıda bırakabilir: bir adım olmazsa `undo`
    /// kendiliğinden çalışır.
    pub lock: bool,
    /// Adımların içerikteki satırları; ayar olmayan işte boştur.
    pub lines: Vec<Option<&'static Line>>,
}

impl WorkItem {
    pub(super) fn new(id: &str, name: &str, steps: Vec<Step>) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            steps: steps.into_iter().map(|s| (s, State::Waiting)).collect(),
            state: State::Waiting,
            problem: None,
            log: Vec::new(),
            undo: Vec::new(),
            lock: false,
            lines: Vec::new(),
        }
    }

    /// Olmayan adımın ne anlama geldiği; içerik biliyorsa.
    pub(super) fn why(&self) -> Option<&'static Text> {
        let steps = self.steps.iter();
        let at = steps
            .map(|(_, state)| state)
            .position(|state| *state == State::Failed)?;
        self.lines.get(at).copied().flatten()?.fail.as_ref()
    }
}

enum Phase {
    /// Nova'nın ekranı bırakması bekleniyor: sudo parola soracak ya da
    /// komut terminalde çalışacak.
    Terminal,
    Running(Receiver<Event>),
    /// Komutlar bitti, makineye yeniden bakılıyor.
    Checking,
    Ended,
}

/// Uygulamaların kurulması, güncellenmesi, kaldırılması ya da bir ayarın
/// uygulanması.
pub struct Work {
    pub goal: Goal,
    pub items: Vec<WorkItem>,
    /// İş bir ayardaysa o ayar.
    pub about: Option<About>,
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
    /// Bakan işin yazdıklarından anlaşılan.
    pub(super) found: Option<Found>,
}

/// Çalışan işin bildirdikleri; sayılar uygulamanın ve adımın sırasıdır.
enum Event {
    Step(usize, usize, State),
    /// Yarım kalan ayarı geri alan adım.
    Undo(usize, usize, State),
    Line(usize, String),
    Ended(usize, Result<Option<InstallOutcome>, Problem>),
}

pub type RunStep = dyn Fn(&Step, &mut dyn FnMut(&str), &AtomicBool) -> Result<Option<InstallOutcome>, Problem>
    + Send
    + Sync;

pub type FindPrograms = dyn Fn(System, &str) -> Vec<Program> + Send + Sync;

pub type FindStartup = dyn Fn(System, &str) -> Startup + Send + Sync;

/// Sürümü sabitlenen paketleri bulur.
pub type FindHeld = dyn Fn(&HostTools) -> Held + Send + Sync;

pub type Look = dyn Fn(Family, &mut dyn FnMut(Seen)) + Send + Sync;

/// İşin Nova'nın dışına dokunduğu yerler; testler sahtesini verir.
pub struct World {
    pub run: Arc<RunStep>,
    /// sudo şu an parola sormadan çalışıyor mu?
    pub unlocked: fn() -> bool,
    /// Programın bağlantıları izlenmiş yolu.
    pub find: fn(&str) -> Option<PathBuf>,
    /// Program kurulu mu ve nerede?
    pub detect: fn(&str) -> (InstalledStatus, Option<PathBuf>),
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
    /// Yeni terminalde bunun yerine açılacak olan Nova.
    pub other_nova: fn() -> Option<PathBuf>,
    /// Makineye bakar: önce hızlı okunanları, sonra hepsini verir.
    pub look: Arc<Look>,
    /// Bir sorunun makineden okunan seçenekleri.
    pub choices: fn(Ask) -> Choices,
    /// Verilen yanıtın makinedeki hâli.
    pub known: fn(&Choices, Ask, &str) -> Known,
    /// Kurulu masaüstü uygulamaları; adları verilen dildedir.
    pub desktop: Arc<FindPrograms>,
    /// Makineyle birlikte başlayanlar; adları verilen dildedir.
    pub startup: Arc<FindStartup>,
    /// Sürümü sabitlenen paketler.
    pub held: Arc<FindHeld>,
    /// Çalışan programın hangi servise ya da konteynere ait olduğu
    /// (`/proc/<pid>/cgroup`).
    pub unit: fn(u32) -> Option<String>,
    /// Denetimli alıştırmanın yapılacağı şeye ulaşılabiliyor mu?
    pub reach: fn(Field) -> Reach,
    /// Adresi tarayıcıda açar.
    pub visit: fn(&str) -> Result<(), String>,
}

impl World {
    pub(super) fn real() -> Self {
        Self {
            run: Arc::new(crate::store::step::run),
            unlocked: crate::store::host::sudo_credentials_cached,
            find: |program| {
                let path = crate::detection::resolve(program).1?;
                let path = path.canonicalize().unwrap_or(path);
                Some(crate::process::plain_path(path))
            },
            detect: crate::detection::resolve,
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
            other_nova: crate::update::nova_opened_by_terminal,
            look: Arc::new(|family, tell| {
                let mut seen = Seen::glance(&Here, family);
                tell(seen.clone());
                seen.finish(&Here, family);
                tell(seen);
            }),
            choices: |ask| Choices::find(&Here, ask),
            known: |choices, ask, answer| choices.known(&Here, ask, answer),
            desktop: Arc::new(|system, language| desktop::programs(&Here, system, language)),
            startup: Arc::new(|system, language| startup(&Here, system, language)),
            held: Arc::new(|tools| Held::read(&Here, tools)),
            unit: |pid| std::fs::read_to_string(format!("/proc/{pid}/cgroup")).ok(),
            reach: pages::reach,
            visit: crate::browser::open_https_url,
        }
    }
}

impl Work {
    pub fn running(&self) -> bool {
        matches!(self.phase, Phase::Running(_) | Phase::Checking)
    }

    /// Komutlar bitti, sonucuna mı bakılıyor?
    pub(super) fn checking(&self) -> bool {
        matches!(self.phase, Phase::Checking)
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
fn drive(items: &[Todo], run: &RunStep, stop: &AtomicBool, tell: &mut dyn FnMut(Event)) {
    // Birkaç uygulamanın ortak komutu (`apt update`, cargo'nun kurulması) bir
    // kez çalışır; olmadıysa öbürlerinde de yeniden denenmez.
    let mut known: Vec<(&Step, Option<Problem>)> = Vec::new();
    for (i, Todo { steps, rescue }) in items.iter().enumerate() {
        if stop.load(Ordering::Relaxed) {
            return;
        }
        let mut outcome = None;
        let mut problem = None;
        let mut changed = false;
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
                    changed |= !step.is_about_packages();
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
        if problem.is_some() {
            let tidy = steps.iter().filter(|step| step.tidies());
            for step in tidy {
                let _ = run(step, &mut |_| {}, &AtomicBool::new(false));
            }
        }
        if problem.is_some() && changed {
            take_back(i, rescue, run, tell);
        }
        tell(Event::Ended(i, problem.map_or(Ok(outcome), Err)));
    }
}

/// Yarım kalan ayarı geri alır. İş durdurulmuş olsa da sonuna kadar gider.
fn take_back(i: usize, steps: &[Step], run: &RunStep, tell: &mut dyn FnMut(Event)) {
    let never = AtomicBool::new(false);
    for (j, step) in steps.iter().enumerate() {
        tell(Event::Undo(i, j, State::Running));
        let mut lines = Vec::new();
        let done = run(step, &mut |line| lines.push(line.to_string()), &never).is_ok();
        if !done {
            for line in lines {
                tell(Event::Line(i, line));
            }
        }
        let state = if done { State::Done } else { State::Failed };
        tell(Event::Undo(i, j, state));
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
pub(super) fn nothing_newer(log: &[String]) -> bool {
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
        WhyBadFile, WhyBusy, WhyCertificate, WhyDenied, WhyDiskFull, WhyNoFile, WhyNoMemory,
        WhyNoNetwork, WhyNoPackage, WhyNoProgram, WhyOldCompiler, WhyOldLists, WhyServer,
        WhyStopped, WhyUnknown,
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
        ("indirilemedi: http status: 404", WhyNoFile),
        ("sha256sums içinde", WhyNoFile),
        ("indirilemedi: http status: ", WhyServer),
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
    pub fn waits_for_terminal(&self) -> bool {
        let work = self.work.as_ref();
        work.is_some_and(|work| matches!(work.phase, Phase::Terminal))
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
            Goal::Apply | Goal::Undo | Goal::Look | Goal::TurnOn | Goal::TurnOff => {
                return Vec::new();
            }
            Goal::Hold | Goal::Free => return self.hold_steps(goal, entry),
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

    /// Mağaza ya da masaüstü uygulamasının adı ve bu işteki adımları.
    pub(crate) fn job(&self, goal: Goal, id: &str) -> Option<(String, Vec<Step>)> {
        if matches!(goal, Goal::TurnOn | Goal::TurnOff) {
            return self.startup_job(goal, id);
        }
        if let Some(entry) = self.store.get_by_id(id) {
            return Some((entry.name.clone(), self.work_steps(goal, entry)));
        }
        self.desktop_job(goal, id)
    }

    /// Adımlar bu Mac'te olmayan Homebrew'u mu istiyor?
    pub(super) fn needs_brew<'a>(&self, mut steps: impl Iterator<Item = &'a Step>) -> bool {
        let runs_brew = |step: &Step| match step {
            Step::Run(plan) => plan.method == InstallMethod::Brew,
            Step::Order(order) => order.argv.first().is_some_and(|program| program == "brew"),
            _ => false,
        };
        !self.is_foreign() && self.install_host.no_brew && steps.any(runs_brew)
    }

    /// İşi başlatır. sudo parola soracaksa önce ekran bırakılır
    /// ([`App::run_pending_terminal`]).
    pub(crate) fn start_work(&mut self, goal: Goal, ids: &[String]) {
        if self.work_running() || self.waits_for_terminal() {
            let busy = self.work_title();
            self.notice(self.say_with(Msg::WorkWait, &[("work", &busy)]));
            return;
        }
        if self.installing_nova() {
            self.notice(self.say(Msg::WorkBusy));
            return;
        }
        let (about, items) = if goal.is_setting() {
            self.setting_work(goal, ids).unzip()
        } else {
            let items = ids.iter().filter_map(|id| {
                let (name, steps) = self.job(goal, id)?;
                Some(WorkItem::new(id, &name, steps))
            });
            (None, Some(items.collect()))
        };
        let mut items = items.unwrap_or_default();
        items.retain(|item| !item.steps.is_empty());
        if items.is_empty() {
            self.notice(self.say(Msg::WorkNothing));
            return;
        }
        if items
            .iter()
            .any(|item| self.needs_brew(item.steps.iter().map(|(step, _)| step)))
        {
            self.nav.open(PageId::Setting("homebrew".into()));
            self.notice(self.say(Msg::StoreNeedsBrew));
            return;
        }
        let steps = || items.iter().flat_map(|item| &item.steps);
        let sudo = steps().any(|(step, _)| step.uses_sudo());
        let rights = match steps().any(|(step, _)| step.needs_root()) {
            true => self.rights(),
            false => Rights::Enough,
        };
        if !rights.may_try() {
            let why = match rights {
                Rights::NoSudo => Some(self.say(Msg::WorkNeedsRoot).into()),
                _ => self.rights_text(rights),
            };
            self.notice(why.unwrap_or_default());
            return;
        }
        let view = steps().any(|(step, _)| step.needs_view());
        let leaves = view || sudo && !(self.world.unlocked)();
        self.work = Some(Work {
            goal,
            items,
            about,
            since: (self.now)(),
            phase: Phase::Terminal,
            stop: Arc::default(),
            asked_to_leave: None,
            leaving: false,
            seen: true,
            found: None,
        });
        if matches!(self.nav.current(), PageId::Confirm { .. }) {
            self.nav.back();
        }
        if self.nav.current() == &PageId::Work {
            self.nav.back();
        }
        self.nav.open(PageId::Work);
        if !leaves {
            self.begin_work();
        }
    }

    /// Adımları arka planda çalıştırmaya başlar.
    pub(super) fn begin_work(&mut self) {
        let now = (self.now)();
        let run = Arc::clone(&self.world.run);
        let unlocked = self.world.unlocked;
        let Some(work) = &mut self.work else {
            return;
        };
        let items = work.plan();
        let stop = Arc::clone(&work.stop);
        let sudo = items.iter().any(Todo::uses_sudo);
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
        // Komutlar bittiyse sonucun okunması beklenmez.
        if !self.work_running() || self.work.as_ref().is_some_and(Work::checking) {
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
        self.poll_look();
        self.poll_programs();
        self.poll_startup();
        self.poll_held();
        self.save_list_when_known();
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
                Err(TryRecvError::Disconnected) => return self.commands_ended(),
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
                if state == State::Done && item.steps[j].0.uses_sudo() {
                    self.setup.sudo_worked();
                }
                if state == State::Running {
                    work.since = now;
                }
            }
            Event::Undo(i, j, state) => work.items[i].undo[j].1 = state,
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
                        self.no_longer_waits(goal, &id);
                        match goal {
                            Goal::TurnOn | Goal::TurnOff => {
                                self.starter_changed(&id, goal == Goal::TurnOn);
                            }
                            _ if desktop::owns(&id) => self.desktop_changed(goal, &id),
                            Goal::Remove => self.record_removed(&id),
                            Goal::Install | Goal::Update => {
                                self.record_installed(&id, version.as_deref());
                            }
                            Goal::Hold | Goal::Free => self.held_changed(goal, &id),
                            Goal::Apply | Goal::Undo | Goal::Look => {}
                        }
                    }
                    Err(problem) => {
                        item.state = State::Failed;
                        item.problem = Some(problem);
                    }
                }
                self.remember_change(i);
            }
        }
    }

    /// Değişen ayarın sonucu, makineye yeniden bakılınca belli olur.
    fn commands_ended(&mut self) {
        let Some(work) = &mut self.work else {
            return;
        };
        if !matches!(work.goal, Goal::Apply | Goal::Undo) {
            return self.end_work();
        }
        let done = work.items.iter().all(|item| item.state == State::Done);
        let tells = work.about.as_ref();
        let tells = tells.is_some_and(|about| about.has_a_state(work.goal));
        // Birkaç temizlikten biri olmasa da öbürlerinin boşalttığı ölçülür.
        let some = work.items.len() > 1 && work.in_state(State::Done).next().is_some();
        let waits = (done || some) && tells && !work.leaving;
        if waits {
            work.phase = Phase::Checking;
        }
        self.remember_backup();
        self.look_after_change();
        // Bakılamayan sistemde beklenecek bir şey de yoktur.
        if !waits || !self.looking() {
            self.end_work();
        }
    }

    /// Makineye bakıldı; sonucu beklenen iş varsa biter.
    pub(super) fn work_checked(&mut self) {
        if self.work.as_ref().is_some_and(Work::checking) {
            self.end_work();
        }
    }

    fn end_work(&mut self) {
        let found = self.find_out();
        let host = (self.world.host)(self.machine.system);
        let here = self.nav.current() == &PageId::Work;
        let Some(work) = &mut self.work else {
            return;
        };
        work.phase = Phase::Ended;
        work.seen = here;
        work.found = found;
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
        self.look_at_programs_again();
        self.look_at_startup_again();
        self.look_at_held_again();
        if !self.looking() {
            self.forget_look();
        }
        self.nav.restart(&PageId::Work, (self.now)());
        let applied = self
            .work
            .as_ref()
            .is_some_and(|work| work.goal == Goal::Apply);
        if applied && self.setting_outcome().1 {
            self.nav.restart(&PageId::Setup, (self.now)());
        }
        if !here {
            let (text, good) = self.work_result();
            let sign = if good {
                "✓"
            } else {
                self.say(Msg::ErrorPrefix)
            };
            let mut told = format!("{sign} {text}.");
            if self.asks_to_try_login() {
                told = format!("{told} {}", self.say(Msg::SetTryLogin));
            }
            self.notice(told);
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
        if let Some(about) = &work.about {
            return about.task.title.pick(self.ui_lang().id()).into();
        }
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
        if work.goal.is_setting() {
            let (text, good) = self.setting_outcome();
            return (format!("{}: {text}", self.work_name()), good);
        }
        let (yes, no) = match work.goal {
            Goal::Install => (Msg::WorkInstalled, Msg::WorkNotInstalled),
            Goal::Update => (Msg::WorkUpdated, Msg::WorkNotUpdated),
            Goal::TurnOn => (Msg::StartIsOn, Msg::StartNotChanged),
            Goal::TurnOff => (Msg::StartIsOff, Msg::StartNotChanged),
            Goal::Hold => (Msg::WorkHeld, Msg::WorkNotHeld),
            Goal::Free => (Msg::WorkFreed, Msg::WorkNotFreed),
            _ => (Msg::WorkRemoved, Msg::WorkNotRemoved),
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
            .filter_map(|id| self.job(Goal::Remove, id))
            .flat_map(|(_, steps)| {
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
    pub(crate) fn run_pending_terminal(
        &mut self,
        terminal: &mut Terminal<CrosstermBackend<Stdout>>,
    ) -> Result<(), NovaError> {
        if !self.waits_for_terminal() {
            return Ok(());
        }
        let granted = self.off_screen(terminal, |app| {
            let work = app.work.as_ref();
            let has = |wanted: fn(&Step) -> bool| work.is_some_and(|work| work.has(wanted));
            let view = has(Step::needs_view);
            let locked = has(Step::uses_sudo) && !(app.world.unlocked)();
            app.introduce_work(locked)?;
            if locked {
                let granted = run_in_foreground(Command::new("sudo").arg("-v"));
                crate::terminal_guard::line_settings::restore();
                if !granted.is_ok_and(|status| status.success()) {
                    return Ok(false);
                }
            }
            // sudo parolayı hiç hatırlamayacak biçimde ayarlanmışsa komutlar
            // burada çalışır, parolayı her birinde sorar.
            let forgets = locked && !(app.world.unlocked)();
            if forgets {
                println!("\n  {}", app.say(Msg::WorkPasswordAgain));
            }
            if forgets || view {
                app.work_in_view()?;
            }
            Ok(true)
        })?;
        if !matches!(granted, Ok(true)) {
            self.work = None;
            self.nav.back();
            self.notice(self.say(Msg::WorkNoPassword));
        } else if self.waits_for_terminal() {
            self.begin_work();
        }
        Ok(())
    }

    /// Terminale geçerken ne olacağını yazar.
    fn introduce_work(&self, locked: bool) -> std::io::Result<()> {
        let mut out = std::io::stdout();
        write!(out, "{}", self.introduction(locked))?;
        out.flush()
    }

    /// Parola sorulacaksa komutların hepsi, sorulmayacaksa her komut sırası
    /// gelince yazılır.
    pub(in crate::app) fn introduction(&self, locked: bool) -> String {
        let mut told = String::from("\n");
        for block in self.page().text {
            match block {
                Block::Title(title) => told += &format!("{}\n", self.in_lines(&title)),
                Block::Para(text, _) => told += &self.in_lines(&text),
                // Komut kopyalanabilir; satırlarına Nova karışmaz.
                Block::Command(command) if locked => told += &format!("  $ {command}\n"),
                Block::File(path) if locked => told += &format!("  + {path}\n"),
                Block::Sweep(path) if locked => told += &format!("  - {path}\n"),
                _ => {}
            }
        }
        if locked {
            told += &format!("\n{}\n", self.in_lines(self.say(Msg::WorkPassword)));
        }
        told
    }

    /// Terminale yazılacak açıklama, okunacak genişlikte.
    pub(super) fn in_lines(&self, text: &str) -> String {
        let width = self.terminal_size.map_or(80, |(width, _)| width);
        let width = usize::from(width).saturating_sub(4).min(READABLE);
        let lines = wrap(text, width).into_iter();
        lines.map(|line| format!("  {line}\n")).collect()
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
        let unlocked = self.world.unlocked;
        let run = move |step: &Step, line: &mut dyn FnMut(&str), stop: &AtomicBool| {
            if let Some(command) = step.shown() {
                println!("\n$ {command}");
            } else if let Some(path) = step.writes() {
                println!("\n+ {path}");
            } else if let Some(path) = step.empties() {
                println!("\n- {path}");
            }
            // Arkada parola sorulamaz; sorulacaksa komut öne alınır.
            if step.needs_view() || step.uses_sudo() && !unlocked() {
                let ended = run_in_view(step);
                crate::terminal_guard::line_settings::restore();
                return ended.map(|()| None);
            }
            let mut line = |text: &str| {
                println!("{text}");
                line(text);
            };
            run(step, &mut line, stop)
        };
        {
            let _watch = watch_interrupts(&stop);
            drive(&items, &run, &stop, &mut |event| {
                let _ = sender.send(event);
            });
        }
        drop(sender);
        self.poll_work();
        if self.work.as_ref().is_some_and(Work::left_something_to_read) {
            print!("\n{} ", self.say(Msg::HereContinue));
            std::io::stdout().flush()?;
            std::io::stdin().lock().read_line(&mut String::new())?;
        }
        Ok(())
    }
}

/// Bir uygulamanın ya da ayarın çalışacak adımları.
struct Todo {
    steps: Vec<Step>,
    /// Bir adım olmazsa çalışacaklar.
    rescue: Vec<Step>,
}

impl Todo {
    fn uses_sudo(&self) -> bool {
        self.steps.iter().any(Step::uses_sudo)
    }
}

impl Work {
    /// Terminalde kalan yazı Nova'nın ekranı gelmeden okunmalı mı? Olmayan
    /// komutun hatası, bakmak için çalıştırılanın yazdığı ve üretilen parola
    /// yalnızca oradadır.
    fn left_something_to_read(&self) -> bool {
        let failed = |item: &WorkItem| {
            let problem = item.problem.as_ref();
            problem.is_some_and(|problem| *problem != Problem::Stopped)
        };
        let told = |(step, _): &(Step, State)| {
            let Step::Order(order) = step else {
                return false;
            };
            order.view == Some(View::Read)
                || self.goal == Goal::Look && order.view == Some(View::Ask)
        };
        let mut items = self.items.iter();
        items.any(|item| failed(item) || item.steps.iter().any(told))
    }

    fn has(&self, wanted: fn(&Step) -> bool) -> bool {
        let mut steps = self.items.iter().flat_map(|item| &item.steps);
        steps.any(|(step, _)| wanted(step))
    }

    fn plan(&self) -> Vec<Todo> {
        let steps = |steps: &[(Step, State)]| steps.iter().map(|(step, _)| step.clone()).collect();
        let todo = |item: &WorkItem| Todo {
            steps: steps(&item.steps),
            rescue: steps(if item.lock { &item.undo } else { &[] }),
        };
        self.items.iter().map(todo).collect()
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
        // Yeni sürümün sayfası açılmış, dosyaları daha konmamış.
        let fetched = |why: &str| reason(&Problem::Other(why.into()), &[]);
        let page = "ağ hatası: 'https://github.com/a/b/releases/latest/download/SHA256SUMS'";
        let missing = format!("{page} indirilemedi: http status: 404");
        assert_eq!(fetched(&missing), Msg::WhyNoFile);
        let unlisted = "indirme hatası: SHA256SUMS içinde a.deb yok";
        assert_eq!(fetched(unlisted), Msg::WhyNoFile);
        let broken = format!("{page} indirilemedi: http status: 503");
        assert_eq!(fetched(&broken), Msg::WhyServer);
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
