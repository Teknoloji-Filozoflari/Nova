//! Makine ayarları: konu klasörleri ve ayarın sayfası.
//!
//! Sayfa, Enter'a basmadan önce her şeyi söyler: neden gerekli, şimdi nasıl,
//! ne kadar sürer, nasıl geri alınır, hangi dosya yazılır, ne çalışır.

use super::setting_work::with_command;
use super::work::goal_verb;
use super::{Action, App, Block, Mark, Page, PageId, Role, Row, Tone};
use crate::app::setup::{Rights, COCKPIT};
use crate::app::work::{Goal, Step};
use crate::content;
use crate::content::settings::{Ask, Folder, Own, Risk, Task, View};
use crate::i18n::Msg;
use crate::machine::Family;
use crate::settings::answer::checked;
use crate::settings::files::RootFile;
use crate::settings::section;
use crate::settings::state::{in_words, size, weight};
use crate::settings::{Job, Plan, State, Verdict};

/// Klasörün açıklamasında adı yazan işler.
const NAMED: usize = 3;
/// Silinecek paketlerden adı yazılanlar.
const PACKAGES: usize = 8;

/// Servis yöneticisi olmayan makinede (kapta) çalışmayan programlar. Kabın
/// çekirdeği de kendisinin değildir.
const OF_SYSTEMD: [&str; 6] = [
    "sysctl",
    "systemctl",
    "journalctl",
    "timedatectl",
    "hostnamectl",
    "resolvectl",
];

impl App {
    // ----------------------------------------------------------- Klasörler

    /// Bu iş burada yapılabilir mi?
    pub(crate) fn has_task(&self, task: &'static Task) -> bool {
        let Some(ground) = self.ground() else {
            return false;
        };
        if task.desktop && self.role() == Role::Server {
            return false;
        }
        if !task.parts.is_empty() {
            return self.tasks_here(&task.parts).next().is_some();
        }
        if !task.sums.is_empty() {
            return self.tasks_here(&task.sums).next().is_some();
        }
        if task.own.is_some() {
            return ground.family.is_linux();
        }
        if task.way(ground.family).is_none() || !ground.has_the_tool(task) {
            return false;
        }
        let services = ground.seen.is_none_or(|seen| seen.systemd);
        let steps = || ground.sample(task).steps;
        services || !steps().iter().any(|job| is_of_systemd(&job.step))
    }

    /// Kimliği verilenlerden burada yapılabilenler.
    pub(super) fn tasks_here(
        &self,
        ids: &'static [String],
    ) -> impl Iterator<Item = &'static Task> + '_ {
        let tasks = ids.iter().filter_map(|id| content::settings().task(id));
        tasks.filter(|task| self.has_task(task))
    }

    /// Konu klasörleri; burada yapılacak işi olmayan konu gösterilmez.
    pub(super) fn setting_kind_rows(&self) -> Vec<Row> {
        let language = self.ui_lang().id();
        let row = |folder: &'static Folder| {
            let names = self.shown_tasks(folder.all());
            let names: Vec<String> = names
                .map(|task| task.title.pick(language).trim_end_matches('?'))
                .map(|name| in_a_sentence(name, language))
                .collect();
            let action = Action::Open(PageId::SettingKind(folder.id.clone()));
            let now = self.folder_now(folder);
            let (note, tone) =
                now.unwrap_or_else(|| (folder.note.pick(language).into(), Tone::Dim));
            let row = Row::new(folder.title.pick(language), action)
                .note(note)
                .tone(tone)
                .detail(self.names_inside(&names));
            (!names.is_empty()).then_some(row)
        };
        content::settings().folders.iter().filter_map(row).collect()
    }

    /// Konunun şu anki durumu: "42 güncelleme bekliyor". Bilinmiyorsa yoktur.
    fn folder_now(&self, folder: &'static Folder) -> Option<(String, Tone)> {
        let language = self.ui_lang().id();
        if !folder.apart.is_empty() {
            let bytes = self.space_to_free(folder)?;
            let size = in_words(&size(bytes), language);
            let key = if bytes == 0 {
                Msg::SpaceEmpty
            } else {
                Msg::SpaceNote
            };
            return Some((self.say_with(key, &[("size", &size)]), Tone::Dim));
        }
        folder.now.iter().find_map(|now| {
            let task = content::settings().task(&now.task)?;
            let state = self.known_state(task).filter(|_| self.has_task(task))?;
            let own = now.says.get(state.key);
            let text = own.map(|text| text.pick(language).to_string());
            let tone = match state.verdict {
                Verdict::Urgent => Tone::Warn,
                _ => Tone::Dim,
            };
            Some((text.or_else(|| state.text(task, language))?, tone))
        })
    }

    /// Bu klasördekilerin boşaltabileceği yer; daha ölçülmediyse yoktur.
    fn space_to_free(&self, folder: &'static Folder) -> Option<u64> {
        let seen = self
            .seen()
            .filter(|seen| seen.whole && !self.is_foreign())?;
        weight(seen, &folder.all().collect::<Vec<_>>())
    }

    /// "İçinde: a, b, c ve 2 iş daha."
    fn names_inside(&self, names: &[String]) -> String {
        // Tek bir adı gizleyen yazı, o ad kadar yer tutar.
        let shown = if names.len() <= NAMED + 1 {
            names.len()
        } else {
            NAMED
        };
        let (named, more) = (names[..shown].join(", "), names.len() - shown);
        match more {
            0 => self.say_with(Msg::SettingsInside, &[("names", &named)]),
            _ => self.say_with(
                Msg::SettingsInsideMore,
                &[("names", &named), ("n", &more.to_string())],
            ),
        }
    }

    pub(super) fn setting_kind_page(&self, id: &str) -> Page {
        let language = self.ui_lang().id();
        let mut page = Page::new(self.path_of(&PageId::SettingKind(id.into())), "");
        let mut folders = content::settings().folders.iter();
        if let Some(folder) = folders.find(|folder| folder.id == id) {
            page.title = folder.title.pick(language).into();
            page.subtitle = folder.note.pick(language).into();
            if !folder.apart.is_empty() {
                self.fill_space_page(&mut page, folder);
                return page;
            }
            for task in self.shown_tasks(&folder.tasks) {
                page.row(self.task_row(task, None));
            }
        }
        page
    }

    /// Klasörde görünenler: pek az kişide olan, ancak bulununca görünür.
    fn shown_tasks<'a>(
        &'a self,
        ids: impl IntoIterator<Item = &'static String> + 'a,
    ) -> impl Iterator<Item = &'static Task> + 'a {
        let tasks = ids.into_iter();
        let tasks = tasks.filter_map(|id| content::settings().task(id));
        let tasks = tasks.filter(|task| self.has_task(task));
        tasks.filter(|task| {
            let open = || self.known_state(task).is_some_and(|state| !state.is_good());
            !task.rare || self.is_foreign() || open()
        })
    }

    /// Önce hepsini birden yapan iş, sonra tek tek yapılabilenler, en altta
    /// önce bakılması gerekenler.
    fn fill_space_page(&self, page: &mut Page, folder: &'static Folder) {
        let kept = |key, size: &str| self.say_with(key, &[("size", size)]);
        match self.space_to_free(folder) {
            None => {}
            Some(0) => page.subtitle = kept(Msg::SpaceClean, ""),
            Some(bytes) => {
                let size = in_words(&size(bytes), self.ui_lang().id());
                page.subtitle = kept(Msg::SpaceFree, &size);
            }
        }
        let (all, each): (Vec<_>, Vec<_>) = self
            .shown_tasks(&folder.tasks)
            .partition(|task| !task.sums.is_empty());
        let apart = self.shown_tasks(&folder.apart).collect();
        let groups = [
            (None, all),
            (Some(Msg::SpaceEach), each),
            (Some(Msg::SpaceLook), apart),
        ];
        for (heading, tasks) in groups {
            if let Some(heading) = heading.filter(|_| !tasks.is_empty()) {
                page.heading(self.say(heading));
            }
            for task in tasks {
                page.row(self.space_row(task));
            }
        }
    }

    /// "Paket önbelleği   3,2 GB   indirilmiş kurulum dosyaları".
    fn space_row(&self, task: &'static Task) -> Row {
        let language = self.ui_lang().id();
        let title = task.short.as_ref().unwrap_or(&task.title);
        let brief = task.brief.as_ref().map(|brief| brief.pick(language));
        let bytes = self.seen().filter(|_| !self.is_foreign()).and_then(|seen| {
            if task.sums.is_empty() {
                return seen.size_of(&task.id);
            }
            let parts = self.parts_of(task).0;
            let ids: Vec<&String> = parts.iter().map(|(part, _)| &part.id).collect();
            self.known_state(task).and_then(|_| weight(seen, &ids))
        });
        let amount = bytes.map(|bytes| match bytes {
            0 => (self.say(Msg::SpaceEmpty).to_string(), Tone::Dim),
            _ => (in_words(&size(bytes), language), Tone::Text),
        });
        let action = Action::Open(PageId::Setting(task.id.clone()));
        Row::new(title.pick(language), action)
            .amount(amount)
            .note(brief.unwrap_or_default())
            .detail(task.why.pick(language))
    }

    /// İşin listelerdeki satırı: adı ve şu anki durumu.
    pub(super) fn task_row(&self, task: &'static Task, number: Option<usize>) -> Row {
        let language = self.ui_lang().id();
        let action = Action::Open(PageId::Setting(task.id.clone()));
        let row = Row::new(task.title.pick(language), action).detail(task.why.pick(language));
        let numbered = number.map(Mark::Number);
        let Some(state) = self.known_state(task) else {
            let asked = !task.states.is_empty();
            let note = match () {
                () if asked && self.is_foreign() => "",
                () if asked && self.looking() => self.say(Msg::SetLookingNow),
                () if task.looks_only() => self.say(Msg::SetLooksOnly),
                () => "",
            };
            return row.note(note).mark(numbered);
        };
        let (mark, tone) = match state.verdict {
            Verdict::Good => (Some(Mark::Done), Tone::Good),
            Verdict::Urgent => (Some(number.map_or(Mark::Warn, Mark::Urgent)), Tone::Warn),
            Verdict::Open => (numbered, Tone::Dim),
        };
        let note = state.text(task, language).unwrap_or_default();
        row.note(note).tone(tone).mark(mark)
    }

    /// Ayarın şu anki durumu. Başka bir sisteme bakarken bilinmez.
    fn known_state(&self, task: &Task) -> Option<State> {
        self.task_state(&task.id).filter(|_| !self.is_foreign())
    }

    pub(super) fn is_done(&self, task: &Task) -> bool {
        self.known_state(task).is_some_and(|state| state.is_good())
    }

    // ------------------------------------------------------- Ayarın sayfası

    pub(super) fn setting_page(&self, id: &str) -> Page {
        let mut page = Page::new(self.path_above(), "");
        page.reading = true;
        let Some(task) = content::settings().task(id) else {
            page.row(self.to_list_row());
            return page;
        };
        page.progress = self.setup_progress().filter(|_| self.on_the_way());
        let steps = self.steps_to_show(task);
        let offers = self.offers(task, &steps);
        page.text = self.setting_text(task, &steps, offers.rights);
        for row in self.setting_rows(task, &steps, offers) {
            page.row(row);
        }
        if page.items.is_empty() {
            page.row(self.to_list_row());
        }
        page
    }

    /// Sayfada yazacak adımlar. Sorusu yanıtlanmamış işinkiler örnektir;
    /// hiçbiri çalışmaz.
    fn steps_to_show(&self, task: &'static Task) -> Shown {
        if !task.sums.is_empty() {
            let parts = match self.is_foreign() || self.seen().is_none() {
                true => self.parts_of(task).0,
                false => self.parts_to_run(task),
            };
            let steps = parts.into_iter().flat_map(|(_, steps)| steps);
            let mut plan = Plan::default();
            plan.steps
                .extend(steps.map(|step| Job { step, line: None }));
            return Shown { plan, waits: false };
        }
        let answer = self.task_answer(task);
        let ground = self.ground_of(task);
        let plan = ground.and_then(|ground| ground.plan(task));
        // Bitmiş işin sorusu yeni bir istektir. Yedeğin yeri bellidir.
        let again = self.is_settled(task) && task.ask != Some(Ask::Place);
        let waits = task.ask.is_some() && answer.is_none() && (plan.is_none() || again);
        // Önce yapılması gereken iş bitmeden yeri bilinmeyenler de örnektir.
        let waits = waits || (plan.is_none() && self.need_row(task).is_some());
        let sample = || ground.map(|ground| ground.sample(task));
        let plan = plan.filter(|_| !waits).or_else(sample);
        Shown {
            plan: plan.unwrap_or_default(),
            waits,
        }
    }

    /// Kişinin kendi bilgisayarında yapacakları. Yanıtı verilen işin geri
    /// kalanını Nova yapar.
    fn own_part<'a>(&self, task: &'a Task) -> Option<&'a Own> {
        let left = self.is_foreign() || self.task_answer(task).is_none();
        task.own.as_ref().filter(|_| left)
    }

    fn setting_text(&self, task: &'static Task, steps: &Shown, rights: Rights) -> Vec<Block> {
        let language = self.ui_lang().id();
        let (plan, own) = (&steps.plan, self.own_part(task));
        let mut text = vec![
            Block::Title(task.title.pick(language).into()),
            Block::Para(task.why.pick(language).into(), Tone::Text),
        ];
        if self.is_foreign() && task.own.is_none() {
            text.push(Block::Para(self.foreign_warning(), Tone::Warn));
        }
        text.push(Block::Gap);
        let facts = text.len();
        text.extend(self.state_fact(task));
        if own.is_some() {
            let where_ = self.say(Msg::SetOwnComputer);
            text.push(self.fact(Msg::FactWhere, where_, Tone::Text));
        }
        text.push(self.cost_fact(task));
        text.extend(self.how_to_undo(task, steps));
        let word = task.word.as_ref();
        if let Some(word) = word.and_then(|id| content::settings().word(id)) {
            text.push(Block::Fact {
                label: word.name.pick(language).into(),
                mark: None,
                value: word.means.pick(language).into(),
                tone: Tone::Dim,
            });
        }
        // Yeri doldurulamayan uyarı burada geçerli değildir: SSH kurulu
        // olmayan makinede SSH kapısı sorulmaz.
        let guard = task
            .guard(self.system().family())
            .filter(|_| own.is_some() == task.own.is_some());
        let guard = guard.map(|guard| guard.pick(language));
        let guard = guard.and_then(|guard| self.ground()?.text(guard));
        text.extend(guard.map(|guard| self.fact(Msg::FactCare, &guard, Tone::Warn)));
        text.extend(self.same_disk(task));
        text.extend(self.doors_to_close(task));
        text.extend(self.packages_to_go(task));
        text.extend(self.left_alone(task));
        text.extend(self.rights_fact(rights));
        // Ekranı kaplayan programdan nasıl çıkılacağı önce bilinmelidir.
        let covers =
            |step: &Step| matches!(step, Step::Order(order) if order.view == Some(View::Full));
        let read = task.read(self.system().family()).filter(|_| {
            plan.steps.iter().any(|job| covers(&job.step))
                || (task.own.is_some() && task.looks_only())
        });
        text.extend(read.map(|read| self.fact(Msg::SetHowToRead, read.pick(language), Tone::Text)));
        if text.len() > facts && task.parts.is_empty() {
            text.push(Block::Gap);
        }
        match own {
            Some(own) => text.extend(self.own_lines(own)),
            None if !task.parts.is_empty() => {}
            // "Docker kurulu değil" diyenin altına başka söz gerekmez.
            None if plan.steps.is_empty() && self.is_settled(task) => {
                text.pop();
            }
            None if plan.steps.is_empty() => {
                text.push(Block::Para(self.say(Msg::WorkNothing).into(), Tone::Dim));
            }
            None => {
                let example = || Block::Para(self.say(Msg::SetExample).into(), Tone::Dim);
                text.extend(steps.waits.then(example));
                text.extend(
                    plan.steps
                        .iter()
                        .flat_map(|job| self.step_blocks(&job.step)),
                );
            }
        }
        text
    }

    /// "Bu makine Debian 13. Komutu kopyala, Fedora üzerinde çalıştır."
    pub(super) fn foreign_warning(&self) -> String {
        let (here, there) = (self.machine.name.as_str(), self.system().name());
        self.say_with(Msg::SetForeign, &[("here", here), ("there", there)])
    }

    /// "şimdi ! Kapalı". Bilinmeyen durum söylenmez.
    fn state_fact(&self, task: &Task) -> Option<Block> {
        let Some(state) = self.state_to_show(task) else {
            let soon = self.looking() && !self.is_foreign() && !task.states.is_empty();
            let looking = || self.fact(Msg::FactNow, self.say(Msg::SetLookingNow), Tone::Dim);
            return soon.then(looking);
        };
        let (mark, tone) = match state.verdict {
            Verdict::Good => (Some(Mark::Done), Tone::Good),
            Verdict::Urgent => (Some(Mark::Warn), Tone::Warn),
            Verdict::Open => (None, Tone::Text),
        };
        Some(Block::Fact {
            label: self.say(Msg::FactNow).into(),
            mark,
            value: state.text(task, self.ui_lang().id())?,
            tone,
        })
    }

    /// Ne kadar sürer, ne kadar risklidir?
    fn cost_fact(&self, task: &Task) -> Block {
        let Some(risk) = task.risk else {
            let nothing = self.say(Msg::SetChangesNothing);
            return self.fact(Msg::CmdEffect, nothing, Tone::Text);
        };
        let minutes = self.say_with(Msg::SetMinutes, &[("n", &task.minutes.to_string())]);
        let (risk, tone) = match risk {
            Risk::Low => (Msg::SetRiskLow, Tone::Text),
            Risk::Medium => (Msg::SetRiskMedium, Tone::Warn),
        };
        Block::Colored {
            label: self.say(Msg::FactTakes).into(),
            parts: vec![
                (format!("{minutes}, "), Tone::Text),
                (self.say(risk).into(), tone),
            ],
        }
    }

    /// Geri almanın yolu. Şimdi geri alınabiliyorsa çalışacak komutların
    /// hepsi yazar.
    fn how_to_undo(&self, task: &'static Task, shown: &Shown) -> Vec<Block> {
        if task.looks_only() {
            return Vec::new();
        }
        let steps = self.steps_to_undo_here(task);
        if !steps.is_empty() {
            return self.undo_facts(&steps);
        }
        let steps = shown.plan.undo.iter().map(|job| job.step.clone());
        let steps: Vec<Step> = steps.collect();
        let later = || vec![self.fact(Msg::FactUndo, self.say(Msg::SetUndoLater), Tone::Dim)];
        let language = self.ui_lang().id();
        let said = task.undo_text.as_ref().map(|text| text.pick(language));
        match &steps[..] {
            [] => {
                let said = said.map(|text| self.fact(Msg::FactUndo, text, Tone::Dim));
                said.into_iter().collect()
            }
            _ if self.is_foreign() => self.undo_facts(&steps),
            _ if shown.waits => later(),
            // Bu hâle Nova getirmedi; geri alacağı bir şey yok.
            _ if self.is_settled(task) => Vec::new(),
            [step] if step.shown().is_some() => self.undo_facts(&steps),
            _ => later(),
        }
    }

    /// Adımın ekrandaki hâli: komut ya da dosya ve satırları.
    fn step_blocks(&self, step: &Step) -> Vec<Block> {
        let mut blocks: Vec<Block> = Vec::new();
        blocks.extend(step.shown().map(Block::Command));
        blocks.extend(step.writes().map(Block::File));
        blocks.extend(step.empties().map(Block::Sweep));
        let lines = match step {
            Step::Place(file) => &file.lines[..],
            Step::Keys(file) => &file.keys,
            Step::Section(section) => &section.lines,
            _ => &[],
        };
        let shown = match step {
            Step::Place(file) if lines.len() > WHOLE_FILE => telling(file),
            _ => lines.iter().map(String::as_str).collect(),
        };
        let raw = |line: &str| Block::Raw(format!("  {line}"), Tone::Dim);
        blocks.extend(shown.iter().map(|line| raw(line)));
        let left = lines.len() - shown.len();
        if left > 0 {
            let left = left.to_string();
            blocks.push(raw(&self.say_with(Msg::SetMoreLines, &[("n", &left)])));
        }
        if matches!(step, Step::Section(section) if section.lines.is_empty()) {
            blocks.push(raw(&format!("- {} … {}", section::START, section::END)));
        }
        blocks
    }

    /// Geri alırken çalışacaklar, alt alta.
    pub(super) fn undo_facts(&self, steps: &[Step]) -> Vec<Block> {
        let mut lines = Vec::new();
        for block in steps.iter().flat_map(|step| self.step_blocks(step)) {
            lines.push(match block {
                Block::File(path) => format!("+ {path}"),
                Block::Sweep(path) => format!("- {path}"),
                Block::Command(text) | Block::Raw(text, _) => text,
                _ => continue,
            });
        }
        let label = |at: usize| if at == 0 { self.say(Msg::FactUndo) } else { "" };
        let line = |(at, text): (usize, String)| Block::Fact {
            label: label(at).into(),
            mark: None,
            value: text.trim_start().into(),
            tone: Tone::Dim,
        };
        lines.into_iter().enumerate().map(line).collect()
    }

    /// Seçilen yedek klasörü dosyalarla aynı diskteyse uyarı.
    fn same_disk(&self, task: &Task) -> Option<Block> {
        let (ask, _) = self.task_answer(task)?;
        let near = self.known(task).is_some_and(|known| known.same_disk);
        let care = content::settings().question(ask)?.care.as_ref();
        let care = care.filter(|_| near && !self.is_foreign())?;
        let care = care.pick(self.ui_lang().id());
        Some(Block::Fact {
            label: String::new(),
            mark: None,
            value: care.into(),
            tone: Tone::Warn,
        })
    }

    /// Duvar açılınca dışarıya kapanacak, şu anda kullanılan kapılar.
    fn doors_to_close(&self, task: &Task) -> Option<Block> {
        if task.id != "firewall" || self.is_foreign() || self.is_done(task) {
            return None;
        }
        let seen = self.seen()?;
        let kept = |port: u16| {
            let cockpit = port == COCKPIT && self.system().family() == Family::Dnf;
            cockpit || seen.ssh.ports.contains(&port)
        };
        let doors = seen
            .doors
            .iter()
            .filter(|door| door.udp || !kept(door.port));
        let names: Vec<String> = doors
            .map(|door| match door.udp {
                true => format!("{}/udp", door.port),
                false => door.port.to_string(),
            })
            .collect();
        let open = content::settings().task("open-port")?;
        let values = [
            ("ports", names.join(", ")),
            ("task", open.title.pick(self.ui_lang().id()).to_string()),
        ];
        let values = values.each_ref().map(|(name, text)| (*name, text.as_str()));
        (!names.is_empty()).then(|| Block::Fact {
            label: String::new(),
            mark: None,
            value: self.say_with(Msg::SetCloses, &values),
            tone: Tone::Warn,
        })
    }

    /// Silinecek kullanılmayan paketler.
    fn packages_to_go(&self, task: &'static Task) -> Option<Block> {
        let ours = |id: &String| id == "unused-packages";
        let goes = ours(&task.id)
            || self
                .parts_to_run(task)
                .iter()
                .any(|(part, _)| ours(&part.id));
        let seen = self.seen().filter(|_| goes)?;
        let unused = seen.unused.as_ref().filter(|_| !self.is_foreign())?;
        let shown = match unused.len() {
            // Tek bir adı gizleyen yazı, o ad kadar yer tutar.
            all if all <= PACKAGES + 1 => all,
            _ => PACKAGES,
        };
        let names = unused[..shown].join(", ");
        let text = match unused.len() - shown {
            0 => names,
            more => {
                let more = more.to_string();
                self.say_with(Msg::SetRemovesMore, &[("names", &names), ("n", &more)])
            }
        };
        (!unused.is_empty()).then(|| self.fact(Msg::SetRemoves, &text, Tone::Text))
    }

    /// Hepsini birden temizlerken yetki yüzünden atlananlar ve hiç
    /// dokunulmayanlar.
    fn left_alone(&self, task: &'static Task) -> Vec<Block> {
        if task.sums.is_empty() {
            return Vec::new();
        }
        let language = self.ui_lang().id();
        let mut left = self.parts_of(task).1;
        left.retain(|part| !self.is_done(part));
        let names = left.iter().map(|part| part.short.as_ref());
        let names = names.flatten().map(|name| name.pick(language));
        let names: Vec<&str> = names.collect();
        let skipped = (!names.is_empty()).then(|| {
            let why = self.say_with(Msg::SpaceNoRights, &[("names", &names.join(", "))]);
            self.fact(Msg::FactSkipped, &why, Tone::Warn)
        });
        let kept = self.fact(Msg::FactKept, self.say(Msg::SpaceKept), Tone::Text);
        skipped.into_iter().chain([kept]).collect()
    }

    /// Kullanıcının kendi bilgisayarında çalıştıracağı komutlar.
    fn own_commands(&self, own: &[String]) -> Vec<String> {
        let ground = self.ground();
        let fill = |command: &String| ground.map_or(command.clone(), |ground| ground.own(command));
        own.iter().map(fill).collect()
    }

    fn own_lines(&self, own: &Own) -> Vec<Block> {
        let commands = |lines: &[String]| -> Vec<Block> {
            let lines = self.own_commands(lines).into_iter();
            lines.map(Block::Command).collect()
        };
        if own.windows.is_empty() {
            return commands(&own.unix);
        }
        let heading = |text: &str| Block::Para(text.into(), Tone::Dim);
        let mut text = vec![heading(OWN_UNIX)];
        text.extend(commands(&own.unix));
        text.push(Block::Gap);
        text.push(heading("Windows, PowerShell"));
        text.extend(commands(&own.windows));
        text
    }

    // ------------------------------------------------------------ Satırlar

    fn setting_rows(&self, task: &'static Task, steps: &Shown, offers: Offers) -> Vec<Row> {
        let skip = || self.skip_row(task);
        if !task.parts.is_empty() {
            let parts = self.tasks_here(&task.parts);
            let parts = parts.map(|part| self.task_row(part, None));
            return parts.chain(skip()).collect();
        }
        let own = self.own_part(task);
        let copy = match own {
            Some(own) => self.own_copy_rows(own),
            // Örnek komut kopyalanmaz: olduğu gibi çalıştırılır.
            None if steps.waits => Vec::new(),
            None => {
                let steps = steps.plan.steps.iter().map(|job| &job.step);
                self.copy_steps_row(steps).into_iter().collect()
            }
        };
        let question = self.question_row(task, steps.waits);
        if self.is_foreign() {
            let question = question.filter(|_| own.is_none());
            return question.into_iter().chain(copy).collect();
        }
        if let Some(running) = self.running_row(task) {
            return std::iter::once(running).chain(copy).collect();
        }
        let mut rows: Vec<Row> = self.need_row(task).into_iter().collect();
        let as_root = self.as_root_row(offers.rights);
        let may_ask = rows.is_empty() && (offers.rights.may_try() || as_root.is_none());
        let question = question.filter(|_| may_ask);
        if own.is_some() {
            rows.extend(self.root_keys_row(task));
            rows.extend(copy);
            rows.extend(question);
            rows.extend(
                self.fix_rows(task)
                    .into_iter()
                    .filter(|_| task.looks_only()),
            );
            rows.extend(skip());
            return rows;
        }
        rows.extend(as_root);
        rows.extend(offers.start);
        rows.extend(self.one_by_one_row(task));
        rows.extend(question);
        // Bakılan yerde sorun yoksa düzeltmesi, bitmemiş ayarın da devamı
        // önerilmez.
        let known = self.known_state(task).is_some();
        if known && self.is_done(task) != task.looks_only() {
            rows.extend(self.fix_rows(task));
        }
        rows.extend(copy);
        rows.extend(offers.undo);
        rows.extend(skip());
        rows
    }

    /// Hepsini birden değil, listeden seçerek yapmak.
    fn one_by_one_row(&self, task: &Task) -> Option<Row> {
        let mut folders = content::settings().folders.iter();
        let folder = folders.find(|folder| folder.all().any(|id| *id == task.id))?;
        let action = Action::Open(PageId::SettingKind(folder.id.clone()));
        let row = Row::new(self.say(Msg::SpaceOneByOne), action);
        let row = row.note(self.say(Msg::SetToList)).verb(Msg::PageKeyGo);
        (!task.sums.is_empty()).then_some(row)
    }

    /// Ayarın sorusu ve verilmiş yanıtı.
    fn question_row(&self, task: &'static Task, waits: bool) -> Option<Row> {
        let ask = task.ask?;
        let language = self.ui_lang().id();
        let question = content::settings().question(ask)?;
        let known = || (ask == Ask::Place && !self.is_foreign()).then(|| self.backup_place())?;
        let answer = self
            .task_answer(task)
            .map(|(_, answer)| answer)
            .or_else(known);
        let settled = self.is_settled(task);
        let answer = answer.filter(|_| !settled || ask == Ask::Place);
        // Yanıtsız da yapılabilen ya da bitmiş iş bir kez daha istenir.
        let again = task.again.as_ref();
        let again = again.filter(|_| answer.is_none() && (settled || !waits));
        let title = again.unwrap_or(&question.title).pick(language);
        let row = Row::new(title, Action::Open(PageId::Answer(task.id.clone())));
        Some(match answer {
            Some(answer) => row
                .note(self.answer_name(ask, answer))
                .verb(Msg::PageKeyChange),
            None => row.verb(Msg::PageKeyAnswer),
        })
    }

    /// Barındırıcının root'a koyduğu anahtarı kişinin hesabına da ekleyen
    /// yanıt. Seçenekli satırlar (yalnızca bir komuta izin veren) geçmez.
    fn root_keys_row(&self, task: &Task) -> Option<Row> {
        let seen = self.seen().filter(|seen| seen.root)?;
        let person = seen.person().filter(|person| person.keys == Some(0))?;
        let keys = seen.root_keys.iter();
        let keys: Vec<String> = keys.filter_map(|key| checked(Ask::Key, key).ok()).collect();
        let answer = Action::Answer {
            task: task.id.clone(),
            value: keys.join("\n"),
        };
        let title = self.say_with(Msg::SetRootKeys, &[("user", &person.name)]);
        let row = Row::new(title, answer).verb(Msg::PageKeySelect);
        (task.ask == Some(Ask::Key) && !keys.is_empty()).then_some(row)
    }

    /// Ayarın sayfasından başlatılabilecekler. Yetkinin yetmediği iş
    /// önerilmez; yetip yetmediği yine de söylenir.
    fn offers(&self, task: &'static Task, steps: &Shown) -> Offers {
        let mut offers = Offers::default();
        if self.is_foreign() || self.running_row(task).is_some() {
            return offers;
        }
        // Yanıtlanınca çalışacak olanların yetkisi baştan bilinir.
        if steps.waits {
            offers.rights = self.rights_for(steps.plan.steps.iter().map(|job| &job.step));
        }
        let mut offered = |row: Row, steps: &[Step]| {
            let rights = self.rights_for(steps);
            offers.rights = offers.rights.max(rights);
            rights.may_try().then_some(row)
        };
        let start = self.start_row(task).filter(|_| !steps.waits);
        let start = start.and_then(|(row, steps)| offered(row, &steps));
        let steps = self.steps_to_undo_here(task);
        let undo = (!steps.is_empty()).then(|| {
            let row = Row::new(self.say(Msg::SetUndo), start_of(Goal::Undo, task));
            offered(
                with_command(row.verb(goal_verb(Goal::Undo)), &steps),
                &steps,
            )
        });
        (offers.start, offers.undo) = (start, undo.flatten());
        offers
    }

    /// İşi başlatan satır ve adımları; şimdi başlatılamıyorsa yoktur.
    fn start_row(&self, task: &'static Task) -> Option<(Row, Vec<Step>)> {
        if self.need_row(task).is_some() {
            return None;
        }
        let (goal, usual) = match task.looks_only() {
            true => (Goal::Look, Msg::SetRun),
            false if !task.sums.is_empty() => (Goal::Apply, Msg::SpaceRun),
            false => (Goal::Apply, Msg::SetApply),
        };
        let wanted = task.looks_only() || !self.is_settled(task);
        // Yanıt isteyen işin "bir daha"sı sorusudur; yedeğinki değil, yeri belli.
        let start_again = matches!(task.ask, None | Some(Ask::Place));
        let title = match (&task.again, wanted) {
            (_, true) => self.say(usual),
            (Some(again), false) if start_again => again.pick(self.ui_lang().id()),
            _ => return None,
        };
        let (_, items) = self.setting_work(goal, std::slice::from_ref(&task.id))?;
        let steps = items.into_iter().flat_map(|item| item.steps);
        let steps: Vec<Step> = steps.map(|(step, _)| step).collect();
        let password = match steps.iter().any(Step::uses_sudo) {
            true => Msg::StoreAsksPassword,
            false => Msg::StoreNoPassword,
        };
        let row = Row::new(title, start_of(goal, task)).note(self.say(password));
        (!steps.is_empty()).then(|| (row.verb(goal_verb(goal)), steps))
    }

    /// Bu ayar şu anda uygulanıyorsa işi gösteren satır.
    fn running_row(&self, task: &Task) -> Option<Row> {
        self.is_worked_on(task).then(|| self.work_row())?
    }

    /// Önce bitmesi gereken, daha bitmemiş iş ve onu isteyen. O iş de başka
    /// birini istiyorsa ondan başlanır.
    pub(super) fn first_need(&self, task: &'static Task) -> Option<(&'static Task, &'static Task)> {
        let mut needs = self.tasks_here(&task.need);
        let need = needs.find(|need| !self.is_done(need))?;
        self.first_need(need).or(Some((task, need)))
    }

    /// "Önce: SSH anahtarını ekle".
    fn need_row(&self, task: &'static Task) -> Option<Row> {
        if self.seen().is_none() || self.is_foreign() || self.is_done(task) {
            return None;
        }
        let (task, need) = self.first_need(task)?;
        let language = self.ui_lang().id();
        let title = self.say_with(Msg::SetFirst, &[("name", need.title.pick(language))]);
        let why = task.need_why.as_ref().map(|why| why.pick(language));
        let action = Action::Open(PageId::Setting(need.id.clone()));
        Some(
            Row::new(title, action)
                .note(why.unwrap_or_default())
                .tone(Tone::Warn),
        )
    }

    /// Bu işin gösterdiği, daha yapılmamış öbür işler.
    pub(super) fn fix_rows(&self, task: &'static Task) -> Vec<Row> {
        let fixes = self.fixes(task);
        fixes.map(|fix| self.fix_row(task, fix)).collect()
    }

    /// Ayar olduysa sıradakiler, olmadıysa nedenine bakılacak yerler.
    pub(super) fn next_rows(&self, task: &'static Task, good: bool) -> Vec<Row> {
        let fixes = self.fixes(task).filter(|fix| fix.looks_only() != good);
        fixes.map(|fix| self.fix_row(task, fix)).collect()
    }

    pub(in crate::app) fn fixes(
        &self,
        task: &'static Task,
    ) -> impl Iterator<Item = &'static Task> + '_ {
        self.tasks_here(&task.fix).filter(|fix| !self.is_done(fix))
    }

    /// Aynı soruyu soran iş, verilmiş yanıtla açılır.
    fn fix_row(&self, task: &'static Task, fix: &'static Task) -> Row {
        let mut row = self.task_row(fix, None);
        let answer = self.task_answer(task);
        if let Some((ask, answer)) = answer.filter(|(ask, _)| fix.ask == Some(*ask)) {
            row.action = Action::Answer {
                task: fix.id.clone(),
                value: answer.into(),
            };
            row = row.note(self.answer_name(ask, answer));
        }
        row
    }

    /// Uygulanmış ayarı geri alacak adımlar. Nova'nın yapmış olmadığı bir hâl
    /// geri alınmaz: elle yazılmış duvar, kapalı SSH.
    fn steps_to_undo_here(&self, task: &'static Task) -> Vec<Step> {
        let applied = match self.state_to_show(task) {
            _ if task.ask == Some(Ask::Person) => self.is_settled(task),
            Some(state) => UNDONE.contains(&state.key),
            None => task.states.is_empty(),
        };
        // Yanıt yokken kimin ya da neyin geri alınacağı belli değildir.
        let alone = task.ask.is_none_or(Ask::undone_alone);
        let clear = alone || self.task_answer(task).is_some();
        if self.is_foreign() || self.seen().is_none() || !applied || !clear {
            return Vec::new();
        }
        self.steps_to_undo(task)
    }

    /// Adımları panoya kopyalayan satır.
    pub(super) fn copy_steps_row<'a>(&self, steps: impl Iterator<Item = &'a Step>) -> Option<Row> {
        let steps: Vec<&Step> = steps.collect();
        let title = match steps.len() {
            1 => Msg::AppCopyCommand,
            _ => Msg::AppCopyCommands,
        };
        // Klasörü Nova'nın kendisi boşaltıyorsa kopyalanan yarım kalırdı.
        if steps.iter().any(|step| step.empties().is_some()) {
            return None;
        }
        let lines = copied(steps);
        let row = (!lines.is_empty()).then(|| Row::new(self.say(title), Action::Copy(lines)))?;
        Some(row.note(self.say(Msg::AppCopyNote)).verb(Msg::PageKeyCopy))
    }

    fn own_copy_rows(&self, own: &Own) -> Vec<Row> {
        let row = |title: String, commands: &[String]| {
            Row::new(title, Action::Copy(self.own_commands(commands)))
                .note(self.say(Msg::SetOwnNote))
                .verb(Msg::PageKeyCopy)
        };
        if own.windows.is_empty() {
            return vec![row(self.say(Msg::AppCopyCommand).into(), &own.unix)];
        }
        let named = |system| self.say_with(Msg::SetCopyFor, &[("system", system)]);
        vec![
            row(named(OWN_UNIX), &own.unix),
            row(named("Windows"), &own.windows),
        ]
    }
}

/// Nova'nın uyguladığı ayarın durumları. Bozulan ya da daha onaylanmayan da
/// geri alınabilir.
const UNDONE: [&str; 4] = ["good", "trying", "broken", "late"];

/// Komutları aynı olan sistemler.
const OWN_UNIX: &str = "Linux, macOS";

/// Ayarın sayfasında yazacak adımlar.
struct Shown {
    plan: Plan,
    /// Sorusu yanıtlanmadı; adımlar örnek değerlerle.
    waits: bool,
}

/// Ayarın sayfasından başlatılabilecek işler.
#[derive(Default)]
struct Offers {
    start: Option<Row>,
    undo: Option<Row>,
    /// Bunlar için yetki yetiyor mu?
    rights: Rights,
}

fn start_of(goal: Goal, task: &Task) -> Action {
    Action::Start {
        goal,
        ids: vec![task.id.clone()],
    }
}

fn is_of_systemd(step: &Step) -> bool {
    let Step::Order(order) = step else {
        return false;
    };
    let mut words = order.argv.iter().filter(|word| *word != "sudo");
    words
        .next()
        .is_some_and(|word| OF_SYSTEMD.contains(&word.as_str()))
}

/// Bundan uzun dosyanın yalnızca ne yaptığını söyleyen satırları görünür.
/// Bütünü "Komutları kopyala" ile alınır.
const WHOLE_FILE: usize = 7;

/// Uzun dosyanın ekranda görünen satırları: systemd'nin neyi, ne zaman
/// çalıştıracağı.
fn telling(file: &RootFile) -> Vec<&str> {
    let of_systemd = file.path.starts_with("/etc/systemd/");
    let tells = |line: &&str| {
        let keys = ["Exec", "On", "Path"];
        of_systemd && keys.iter().any(|key| line.starts_with(key))
    };
    file.lines
        .iter()
        .map(String::as_str)
        .filter(tells)
        .collect()
}

/// Adımların terminale yapıştırılınca aynı işi yapan hâli.
pub(super) fn copied<'a>(steps: impl IntoIterator<Item = &'a Step>) -> Vec<String> {
    let steps: Vec<&Step> = steps.into_iter().collect();
    let lines = steps.iter().enumerate().flat_map(|(at, step)| match step {
        // Paketinden önce yazılan dosyanın klasörü daha yoktur.
        Step::Place(file) => file.pasted(steps[at..].iter().any(|step| step.is_about_packages())),
        Step::Section(section) => section.pasted(),
        step => step.shown().into_iter().collect(),
    });
    lines.collect()
}

/// Adın cümle içindeki hâli: "Sistemi güncelle" → "sistemi güncelle".
/// "SSH anahtarını ekle" gibi kısaltmayla başlayan olduğu gibi kalır.
pub(super) fn in_a_sentence(name: &str, language: &str) -> String {
    let mut letters = name.chars();
    let Some(first) = letters.next() else {
        return String::new();
    };
    let rest = letters.as_str();
    if rest.starts_with(char::is_uppercase) {
        return name.into();
    }
    let first = match first {
        'İ' => "i".into(),
        'I' if matches!(language, "tr" | "az") => "ı".into(),
        _ => first.to_lowercase().to_string(),
    };
    first + rest
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_inside_a_sentence_starts_small() {
        for (name, language, wanted) in [
            ("Sistemi güncelle", "tr", "sistemi güncelle"),
            ("İnternet yok", "tr", "internet yok"),
            ("Işığı aç", "tr", "ışığı aç"),
            ("Install", "en", "install"),
            ("SSH anahtarını ekle", "tr", "SSH anahtarını ekle"),
            ("IP adresini gör", "tr", "IP adresini gör"),
            ("", "tr", ""),
        ] {
            assert_eq!(in_a_sentence(name, language), wanted);
        }
    }
}
