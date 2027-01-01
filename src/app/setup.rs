//! Makineye bakma ve ayarları uygulama.
//!
//! Makineye yalnızca bir neden olunca bakılır: Nova açılınca, ayarlara
//! girilince ve bir ayar uygulanınca. Bakış arka planda sürer; hızlı okunanlar
//! hemen, paket yöneticisi ve SSH biraz sonra gelir.

use super::pages::PageId;
use super::work::{Goal, State, Step, WorkItem};
use super::{now_secs, App};
use crate::config::state::Backup;
use crate::content;
use crate::content::settings::{Ask, Task};
use crate::i18n::Msg;
use crate::machine::System;
use crate::settings;
use crate::settings::choices::{Choices, Known};
use crate::settings::state::in_words;
use crate::settings::{Ground, Job, Seen};
use std::collections::BTreeMap;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

/// İki bakışın en kısa arası. Her bakış sshd'ye bir bağlantı açar; sık
/// yineleyeni sshd bir süre geri çevirir.
const LOOK_EVERY: Duration = Duration::from_secs(20);

/// Cockpit'in kapısı. firewalld onu kendiliğinden açık tutar.
pub(super) const COCKPIT: u16 = 9090;

/// Makinenin son görülen hâli ve sorulara verilen yanıtlar.
#[derive(Default)]
pub struct Setup {
    seen: Option<Seen>,
    looking: Option<Receiver<Seen>>,
    /// Son bakışın başladığı an.
    looked_at: Option<Instant>,
    /// Süren bakış bir değişikliğin sonucuna mı bakıyor?
    after_change: bool,
    /// En son hangi sayfada bakılıp bakılmayacağına karar verildi?
    pub(super) page: Option<PageId>,
    /// İşin sorusuna verilen yanıt; işin kimliğine göre.
    pub(super) answers: BTreeMap<String, String>,
    /// En son açılan sorunun makineden okunan seçenekleri.
    pub(super) choices: Choices,
    /// Yanıtların bu makinedeki hâlleri; işin kimliğine göre.
    pub(super) known: BTreeMap<String, Known>,
    /// Bu oturumda `sudo` ile bir komut çalıştı mı?
    sudo_worked: bool,
}

/// root isteyen işi bu hesap yapabilir mi? Eksiği çok olan sonra gelir.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
pub(crate) enum Rights {
    #[default]
    Enough,
    /// Hesap yönetici görünmüyor; `sudo` yine de izin verebilir.
    Doubtful,
    /// Yeni verilen yetki bir sonraki girişte başlar.
    NextLogin,
    /// Makinede `sudo` yok.
    NoSudo,
    /// Windows'ta Nova yönetici olarak açılmadı.
    NotElevated,
}

impl Rights {
    /// İş denenebilir mi?
    pub(crate) fn may_try(self) -> bool {
        self <= Self::Doubtful
    }

    /// Komutun çalışacağı hâli: `sudo` olmayan makinede onu root yazar.
    pub(crate) fn command(self, command: String) -> String {
        match command.strip_prefix("sudo ") {
            Some(bare) if self == Self::NoSudo => bare.into(),
            _ => command,
        }
    }
}

/// Birden yapılan işlerden biri ve bu makinedeki adımları.
pub(crate) type Part = (&'static Task, Vec<Step>);

/// Neyin sorulduğu ve verilen yanıt.
type Answer = (Ask, String);

/// Üzerinde çalışılan ayar.
pub struct About {
    pub task: &'static Task,
    /// İş başlarkenki yanıt; sonradan değişen yanıt sonucu etkilemez.
    pub answer: Option<Answer>,
    /// İş başlarkenki durum.
    before: Option<settings::State>,
    /// İşin ya da parçalarının başlarken kapladığı yer, bayt.
    sizes: BTreeMap<&'static str, u64>,
    /// Yedeğin klasörünü açan, parolasını belirleyen adım.
    opens: Option<usize>,
}

impl About {
    fn answer(&self) -> Option<(Ask, &str)> {
        answer_ref(&self.answer)
    }

    /// Sonucu makineye bakınca belli olur mu?
    pub(super) fn has_a_state(&self, goal: Goal) -> bool {
        // Hazır bir sonuç yazısı olsa da geri almanın sonucu makinededir.
        let written = self.task.fine.is_some() && goal != Goal::Undo;
        let state = !written && !self.task.states.is_empty();
        state || !self.sizes.is_empty()
    }

    /// Boşalan yer. Ölçülemeyen parça sayılmaz.
    fn freed(&self, seen: &Seen) -> u64 {
        let freed = |(id, before): (&&str, &u64)| before.saturating_sub(seen.size_of(id)?).into();
        let freed = self.sizes.iter().filter_map(freed);
        freed.sum()
    }
}

fn answer_ref(answer: &Option<Answer>) -> Option<(Ask, &str)> {
    answer.as_ref().map(|(ask, text)| (*ask, text.as_str()))
}

impl Setup {
    fn take(&mut self, mut seen: Seen) {
        if let Some(old) = self.seen.take() {
            if !seen.whole {
                seen.complete_from(old);
            } else if seen.ssh.active && !self.after_change {
                // sshd bu kez yanıt vermediyse son bilinen geçerlidir. Az önce
                // değişen ayarda değil: eski yanıt sonucu yanlış gösterirdi.
                seen.ssh.password = seen.ssh.password.or(old.ssh.password);
            }
        }
        if self.sudo_worked {
            seen.sudo_worked();
        }
        self.seen = Some(seen);
    }

    /// `sudo` ile bir komut çalıştı: hesabın yetkisi vardır.
    pub(super) fn sudo_worked(&mut self) {
        self.sudo_worked = true;
        self.seen.iter_mut().for_each(Seen::sudo_worked);
    }
}

impl App {
    /// Makinenin son görülen hâli.
    pub(crate) fn seen(&self) -> Option<&Seen> {
        self.setup.seen.as_ref()
    }

    /// Makineye şu anda bakılıyor mu?
    pub(crate) fn looking(&self) -> bool {
        self.setup.looking.is_some()
    }

    /// Makineye arka planda bakar; az önce bakıldıysa bakmaz.
    pub(crate) fn look_around(&mut self) {
        let now = (self.now)();
        let recent = self
            .setup
            .looked_at
            .is_some_and(|at| now.saturating_duration_since(at) < LOOK_EVERY);
        if !recent && !self.looking() {
            self.look(false);
        }
    }

    /// Değişikliğin sonucunu görmek için hemen bakar. Süren bakış
    /// değişiklikten önce başlamıştır; beklenmez.
    pub(super) fn look_after_change(&mut self) {
        self.look(true);
    }

    /// Bir sonraki bakış gecikmeden yapılır.
    pub(super) fn forget_look(&mut self) {
        self.setup.looked_at = None;
    }

    fn look(&mut self, after_change: bool) {
        let family = self.machine.system.family();
        let look = Arc::clone(&self.world.look);
        let (sender, receiver) = mpsc::channel();
        thread::spawn(move || {
            look(family, &mut |seen| {
                let _ = sender.send(seen);
            });
        });
        self.setup.looking = Some(receiver);
        self.setup.looked_at = Some((self.now)());
        self.setup.after_change = after_change;
    }

    /// Süren bakıştan gelenleri alır; her karede çağrılır.
    pub(crate) fn poll_look(&mut self) {
        while let Some(looking) = &self.setup.looking {
            match looking.try_recv() {
                Ok(seen) => self.saw(seen),
                Err(TryRecvError::Empty) => return,
                Err(TryRecvError::Disconnected) => {
                    self.setup.looking = None;
                    self.work_checked();
                }
            }
        }
    }

    /// Makinede görülenleri sayfalara geçirir.
    pub fn saw(&mut self, seen: Seen) {
        let known = self.tells_the_result(&seen);
        self.change_rows(|app| app.setup.take(seen));
        self.note_first_look();
        self.forget_done_skips();
        if known {
            self.work_checked();
        }
    }

    /// Sonradan yapılan adım artık atlanmış değildir: ileride yeniden
    /// gerekirse söylenir.
    fn forget_done_skips(&mut self) {
        let mut skipped = std::mem::take(&mut self.state.file.skipped_steps);
        let before = skipped.len();
        skipped.retain(|id| !self.task_state(id).is_some_and(|state| state.is_good()));
        let changed = skipped.len() != before;
        self.state.file.skipped_steps = skipped;
        if changed && self.persist_state().is_err() {
            self.report_unsaved();
        }
    }

    /// root isteyen işi bu hesap yapabilir mi? Bakılamayan sistemde yalnızca
    /// `sudo`nun kurulu olup olmadığı bilinir.
    pub(crate) fn rights(&self) -> Rights {
        if self.machine.system == System::Windows {
            return match self.seen().is_none_or(|seen| seen.root) {
                true => Rights::Enough,
                false => Rights::NotElevated,
            };
        }
        let Some(seen) = self.seen() else {
            return match self.install_host.sudo || self.install_host.root {
                true => Rights::Enough,
                false => Rights::NoSudo,
            };
        };
        match () {
            () if seen.can_sudo => Rights::Enough,
            () if !seen.has("sudo") => Rights::NoSudo,
            () if seen.sudo_after_login => Rights::NextLogin,
            () => Rights::Doubtful,
        }
    }

    /// Yetki neden yetmiyor ve ne yapılabilir?
    pub(crate) fn rights_text(&self, rights: Rights) -> Option<String> {
        let me = self.seen().map_or("", |seen| &seen.me);
        let user = [("user", me)];
        Some(match rights {
            Rights::Enough => return None,
            Rights::NotElevated => self.say(Msg::RootWindows).into(),
            Rights::Doubtful if self.machine.system == System::MacOs => {
                self.say_with(Msg::RootMac, &user)
            }
            Rights::Doubtful => self.say_with(Msg::RootNotAdmin, &user),
            Rights::NextLogin => self.say(Msg::RootNextLogin).into(),
            Rights::NoSudo if self.as_root_command().is_some() => self.say(Msg::RootNoSudo).into(),
            Rights::NoSudo => self.say(Msg::WorkNeedsRoot).into(),
        })
    }

    /// Bu bakış, biten ayarın sonucunu söylüyor mu? Yavaş okunanlar gelmeden
    /// de söyleyebilir.
    fn tells_the_result(&self, seen: &Seen) -> bool {
        let about = self.work.as_ref().and_then(|work| work.about.as_ref());
        about.is_some_and(|about| {
            let state = self.state_in(seen, &about.task.id, about.answer());
            seen.whole || state.is_some()
        })
    }

    /// İşin bu makinedeki durumu; bilinmiyorsa yoktur.
    pub fn task_state(&self, id: &str) -> Option<settings::State> {
        self.state_in(self.seen()?, id, None)
    }

    fn state_in(
        &self,
        seen: &Seen,
        id: &str,
        answer: Option<(Ask, &str)>,
    ) -> Option<settings::State> {
        let task = content::settings().task(id)?;
        if !task.sums.is_empty() {
            let parts = self.parts_of(task).0.into_iter();
            let parts: Vec<&String> = parts.map(|(part, _)| &part.id).collect();
            return settings::state::cleaned(seen, &parts);
        }
        let backup = self.state.file.backup.as_ref();
        match answer {
            // Yeni açılan hesabın durumu, Nova'yı açanınki değil.
            Some((Ask::User, name)) => {
                let mut seen = seen.clone();
                seen.user = Some(name.into());
                settings::state(id, &seen, backup, now_secs())
            }
            _ => settings::state(id, seen, backup, now_secs()),
        }
    }

    /// İşin adımlarının kurulacağı makine, sorusuna verilen yanıtla.
    pub(crate) fn ground_of(&self, task: &Task) -> Option<Ground<'_>> {
        let known = self.known(task).filter(|_| !self.is_foreign());
        Some(Ground {
            answer: self.task_answer(task),
            known: known.unwrap_or_default(),
            ..self.ground()?
        })
    }

    /// Verilen yanıtın bu makinedeki hâli.
    pub(super) fn known(&self, task: &Task) -> Option<Known> {
        self.setup.known.get(&task.id).copied()
    }

    /// Adımların kurulacağı makine. Başka bir sisteme bakarken bu makineden
    /// bir şey alınmaz.
    pub(crate) fn ground(&self) -> Option<Ground<'_>> {
        let family = self.system().family();
        let here = !self.is_foreign();
        let seen = self.seen().filter(|_| here);
        let backup = self.state.file.backup.as_ref().filter(|_| here);
        Some(Ground {
            family,
            seen,
            backup: backup.map(|backup| backup.place.as_str()),
            answer: None,
            known: Known::default(),
            old_lists: here
                && (self.install_host.old_lists || seen.is_some_and(|seen| seen.old_lists)),
            ubuntu: self.system() == System::Ubuntu,
            lang: self.ui_lang().id(),
        })
    }

    /// Birkaç işi birden yapan işin parçaları ve adımları; sonra yetkinin
    /// yetmediği parçalar.
    pub(crate) fn parts_of(&self, task: &'static Task) -> (Vec<Part>, Vec<&'static Task>) {
        let parts = task.sums.iter();
        let parts = parts.filter_map(|id| content::settings().task(id));
        let parts = parts.filter(|part| self.has_task(part));
        let (mut ours, mut left) = (Vec::new(), Vec::new());
        for part in parts {
            let plan = self.ground_of(part).and_then(|ground| {
                let sample = || ground.seen.is_none().then(|| ground.sample(part));
                ground.plan(part).or_else(sample)
            });
            let Some(plan) = plan else {
                continue;
            };
            let steps: Vec<Step> = plan.steps.into_iter().map(|job| job.step).collect();
            let root = !self.is_foreign() && steps.iter().any(Step::needs_root);
            match root && !self.rights().may_try() {
                true => left.push(part),
                false => ours.push((part, steps)),
            }
        }
        (ours, left)
    }

    /// Parçalardan yapılacak bir şeyi olanlar.
    pub(crate) fn parts_to_run(&self, task: &'static Task) -> Vec<Part> {
        let mut parts = self.parts_of(task).0;
        parts.retain(|(part, _)| !self.is_settled(part));
        parts
    }

    /// Yanıttaki, bu makinede zaten öyle mi? Kapı, servis, anahtar ve yedek
    /// her seferinde yeniden istenebilir.
    fn is_already(&self, (ask, text): (Ask, &str)) -> bool {
        let Some(seen) = self.seen() else {
            return false;
        };
        match ask {
            Ask::User => {
                let state = self.state_in(seen, "user", Some((ask, text)));
                state.is_some_and(|state| state.is_good())
            }
            Ask::Person => {
                let mut people = seen.people.iter();
                people.any(|person| person.name == text && person.admin)
            }
            Ask::Zone => seen.zone.as_deref() == Some(text),
            Ask::Name => seen.name.as_deref() == Some(text),
            Ask::Dns => {
                let now = seen.dns_set.as_deref();
                now.is_some_and(|now| settings::dns::is(text, now))
            }
            Ask::Site => {
                let mut sites = seen.sites.iter();
                sites.any(|site| text == format!("{} {}", site.host, site.port))
            }
            Ask::Host => seen.net.as_ref().is_some_and(|net| net.host == text),
            Ask::Device => {
                let net = seen.net.as_ref();
                net.is_some_and(|net| net.devices.iter().any(|(name, _)| name == text))
            }
            Ask::Port | Ask::Service | Ask::Place | Ask::Key | Ask::Away | Ask::Phone => false,
        }
    }

    /// Ayar bitmiş mi? Yanıtlandıysa istenen, istenmediyse şimdiki hâl
    /// geçerlidir.
    pub(super) fn is_settled(&self, task: &Task) -> bool {
        match self.task_answer(task) {
            _ if self.is_foreign() => false,
            Some(answer) => self.is_already(answer),
            None => self
                .task_state(&task.id)
                .is_some_and(|state| state.is_good()),
        }
    }

    /// Ayarın sayfasında yazan durum: yeni hesap açılırken onunki.
    pub(super) fn state_to_show(&self, task: &Task) -> Option<settings::State> {
        let seen = self.seen().filter(|_| !self.is_foreign())?;
        self.state_in(seen, &task.id, self.task_answer(task))
    }

    /// İşin sorusuna verilmiş yanıt.
    pub(crate) fn task_answer(&self, task: &Task) -> Option<(Ask, &str)> {
        Some((task.ask?, self.setup.answers.get(&task.id)?.as_str()))
    }

    /// İşi geri alacak adımlar ve yanıtı. Az önce uygulandıysa uygularken
    /// bilinenler geçerlidir: yeni açılan hesap artık "var olan hesap"tır.
    /// Bitmeyen geri alma kaldığı yerden sürer.
    fn undo_steps(&self, task: &'static Task) -> Option<(Option<Answer>, Vec<Step>)> {
        let work = self.work.as_ref().filter(|work| !work.running());
        let about = work.and_then(|work| Some((work, work.about.as_ref()?)));
        if let Some((work, about)) = about.filter(|(_, about)| about.task.id == task.id) {
            let applied = work.items.iter().filter(|item| item.state == State::Done);
            let steps: Vec<&(Step, State)> = match work.goal {
                Goal::Apply => applied.flat_map(|item| &item.undo).collect(),
                Goal::Undo => {
                    let steps = work.items.iter().flat_map(|item| &item.steps);
                    steps.filter(|(_, state)| *state != State::Done).collect()
                }
                _ => Vec::new(),
            };
            if !steps.is_empty() {
                let steps = steps.into_iter().map(|(step, _)| step.clone());
                return Some((about.answer.clone(), steps.collect()));
            }
        }
        let answer = self.task_answer(task);
        let ground = self.ground_of(task)?;
        let undo = match task.ask {
            Some(ask) if answer.is_none() && ask.undone_alone() => ground.undo(task)?,
            _ => ground.plan(task)?.undo,
        };
        let answer = answer.map(|(ask, text)| (ask, text.to_string()));
        Some((answer, undo.into_iter().map(|job| job.step).collect()))
    }

    /// İşi geri alacak adımlar; geri alınamıyorsa boştur.
    pub(super) fn steps_to_undo(&self, task: &'static Task) -> Vec<Step> {
        let steps = self.undo_steps(task).map(|(_, steps)| steps);
        steps.unwrap_or_default()
    }

    /// Ayar işinin yapılacakları; bu makinede yapılamıyorsa yoktur.
    pub(super) fn setting_work(
        &self,
        goal: Goal,
        ids: &[String],
    ) -> Option<(About, Vec<WorkItem>)> {
        let task = content::settings().task(ids.first()?)?;
        // Başka bir sistemin komutları burada çalışmaz.
        if self.is_foreign() {
            return None;
        }
        let seen = self.seen()?;
        let title = task.title.pick(self.ui_lang().id());
        let mut opens = None;
        let mut sized = vec![task.id.as_str()];
        let (answer, items) = if !task.sums.is_empty() {
            let parts = self.parts_to_run(task);
            sized = parts.iter().map(|(part, _)| part.id.as_str()).collect();
            let language = self.ui_lang().id();
            let item =
                |(part, steps): Part| WorkItem::new(&part.id, part.title.pick(language), steps);
            (None, parts.into_iter().map(item).collect())
        } else if goal == Goal::Undo {
            let (answer, steps) = self.undo_steps(task)?;
            (answer, vec![WorkItem::new(&task.id, title, steps)])
        } else {
            let answer = self.task_answer(task);
            let plan = self.ground_of(task)?.plan(task)?;
            opens = plan.steps.iter().position(|job| {
                let mut unless = job.line.into_iter().flat_map(|line| &line.unless);
                unless.any(|condition| condition == "@backed-up")
            });
            let steps = |jobs: Vec<Job>| jobs.into_iter().map(|job| job.step);
            let items = match goal {
                Goal::Look => plan
                    .steps
                    .into_iter()
                    .map(|job| {
                        let name = job.step.shown().unwrap_or_default();
                        let mut item = WorkItem::new(&task.id, &name, vec![job.step]);
                        item.lines = vec![job.line];
                        item
                    })
                    .collect(),
                _ => {
                    let lines = plan.steps.iter().map(|job| job.line).collect();
                    let mut item = WorkItem::new(&task.id, title, steps(plan.steps).collect());
                    item.lines = lines;
                    item.undo = steps(plan.undo)
                        .map(|step| (step, State::Waiting))
                        .collect();
                    item.lock = task.lock;
                    vec![item]
                }
            };
            (answer.map(|(ask, text)| (ask, text.to_string())), items)
        };
        let before = self.state_in(seen, &task.id, answer_ref(&answer));
        let sizes = sized.into_iter();
        let sizes = sizes.filter_map(|id| Some((id, seen.size_of(id)?)));
        let about = About {
            task,
            answer,
            before,
            sizes: sizes.filter(|_| goal == Goal::Apply).collect(),
            opens,
        };
        Some((about, items))
    }

    /// Yedek alındıysa yerini ve zamanını saklar. Yalnızca klasörü açılabildiyse
    /// yerini saklar: parolası belirlenmiştir, bir daha sorulmaz.
    pub(super) fn remember_backup(&mut self) {
        let Some(work) = self.work.as_ref().filter(|work| work.goal == Goal::Apply) else {
            return;
        };
        let done = work.items.iter().all(|item| item.state == State::Done);
        let about = work.about.as_ref();
        let Some(about) = about.filter(|about| about.task.ask == Some(Ask::Place)) else {
            return;
        };
        let mut steps = work.items.iter().flat_map(|item| &item.steps);
        let opening = about.opens.and_then(|at| steps.nth(at));
        let opened = opening.is_some_and(|(_, state)| *state == State::Done);
        let answered = about.answer.as_ref().map(|(_, place)| place.clone());
        if opened {
            let known = self.setup.known.entry(about.task.id.clone()).or_default();
            known.repository = true;
        }
        let last = self.state.file.backup.as_ref();
        if !done && (!opened || last.is_some()) {
            return;
        }
        let place = answered.or_else(|| last.map(|backup| backup.place.clone()));
        let at = if done { now_secs() } else { 0 };
        self.state.file.backup = place.map(|place| Backup { place, at });
        if self.persist_state().is_err() {
            self.report_unsaved();
        }
    }

    /// Ayar işi nasıl bitti ve iyi mi? Komutların hatasız bitmesi yetmez;
    /// makinenin yeni durumuna bakılır.
    pub(crate) fn setting_outcome(&self) -> (String, bool) {
        let work = self.work.as_ref();
        let Some((work, about)) = work.and_then(|work| Some((work, work.about.as_ref()?))) else {
            return (String::new(), true);
        };
        let task = about.task;
        let language = self.ui_lang().id();
        let say = |key, good| (self.say(key).to_string(), good);
        let freed = self.seen().map_or(0, |seen| about.freed(seen));
        let size = in_words(&settings::state::size(freed), language);
        let failed = work.items.iter().find(|item| item.state != State::Done);
        if let Some(item) = failed {
            return match work.goal {
                Goal::Look => {
                    let why = item.why().map(|text| text.pick(language).to_string());
                    (
                        why.unwrap_or_else(|| self.say(Msg::SetLooked).into()),
                        false,
                    )
                }
                Goal::Undo => say(Msg::SetNotUndone, false),
                _ if freed > 0 && work.items.len() > 1 => {
                    let left = work.items.iter().filter(|item| item.state != State::Done);
                    let names: Vec<&str> = left.map(|item| item.name.as_str()).collect();
                    let values = [("size", size.as_str()), ("names", &names.join(", "))];
                    (self.say_with(Msg::SetFreedSome, &values), false)
                }
                _ => say(Msg::SetNotApplied, false),
            };
        }
        if freed > 0 {
            return (self.say_with(Msg::SetFreed, &[("size", &size)]), true);
        }
        if let Some(fine) = task.fine.as_ref().filter(|_| work.goal != Goal::Undo) {
            return (fine.pick(language).to_string(), true);
        }
        let state = self
            .seen()
            .and_then(|seen| self.state_in(seen, &task.id, about.answer()));
        let text = state
            .as_ref()
            .and_then(|state| state.text(task, language))
            .unwrap_or_default();
        // Sorulan ayarda istenenin kendisi olmuş mu? Başkasının yönetici olması
        // yetmez; seçilen saat dilimi de UTC olabilir.
        let as_wanted = |state: &settings::State| match about.answer() {
            Some(
                answer @ (
                    Ask::Person | Ask::Zone | Ask::Name | Ask::Dns | Ask::Site | Ask::Device,
                    _,
                ),
            ) => self.is_already(answer),
            _ => state.is_good(),
        };
        match (work.goal, state) {
            (Goal::Look, _) => say(Msg::SetLooked, true),
            (Goal::Undo, now) => match now.is_some() && now == about.before {
                true => (self.say_with(Msg::SetStill, &[("state", &text)]), false),
                false => say(Msg::SetUndone, true),
            },
            _ if task.states.is_empty() => say(Msg::SetDone, true),
            (_, None) => say(Msg::SetUnseen, false),
            (_, Some(state)) if as_wanted(&state) => (text, true),
            _ => (self.say_with(Msg::SetNotYet, &[("state", &text)]), false),
        }
    }
}
