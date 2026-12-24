//! Makine ayarları: konu klasörleri ve ayarın sayfası.
//!
//! Sayfa, Enter'a basmadan önce her şeyi söyler: neden gerekli, şimdi nasıl,
//! ne kadar sürer, nasıl geri alınır, hangi dosya yazılır, ne çalışır.

use super::setting_work::with_command;
use super::work::goal_verb;
use super::{Action, App, Block, Mark, Page, PageId, Role, Row, Tone};
use crate::app::work::{Goal, Step};
use crate::content;
use crate::content::settings::{Folder, Own, Risk, Task, View};
use crate::i18n::Msg;
use crate::machine::Family;
use crate::settings::{Plan, State, Verdict};

/// Klasörün açıklamasında adı yazan işler.
const NAMED: usize = 3;
/// Servis yöneticisi olmayan makinede (kapta) çalışmayan programlar.
const OF_SYSTEMD: [&str; 5] = [
    "systemctl",
    "journalctl",
    "timedatectl",
    "hostnamectl",
    "resolvectl",
];
/// Cockpit'in kapısı. firewalld onu kendiliğinden açık tutar.
const COCKPIT: u16 = 9090;

impl App {
    // ----------------------------------------------------------- Klasörler

    /// Bu iş burada yapılabilir mi?
    pub(crate) fn has_task(&self, task: &'static Task) -> bool {
        let Some(ground) = self.ground(None) else {
            return false;
        };
        if task.desktop && self.role() == Role::Server {
            return false;
        }
        if !task.parts.is_empty() {
            return self.tasks_here(&task.parts).next().is_some();
        }
        if task.own.is_some() {
            return true;
        }
        let services = ground.seen.is_none_or(|seen| seen.systemd);
        let steps = || ground.sample(task).steps;
        task.way(ground.family).is_some()
            && (services || !steps().iter().any(|job| is_of_systemd(&job.step)))
    }

    /// Kimliği verilenlerden burada yapılabilenler.
    fn tasks_here(&self, ids: &'static [String]) -> impl Iterator<Item = &'static Task> + '_ {
        let tasks = ids.iter().filter_map(|id| content::settings().task(id));
        tasks.filter(|task| self.has_task(task))
    }

    /// Konu klasörleri; burada yapılacak işi olmayan konu gösterilmez.
    pub(super) fn setting_kind_rows(&self) -> Vec<Row> {
        let language = self.ui_lang().id();
        let row = |folder: &'static Folder| {
            let names = self.tasks_here(&folder.tasks);
            let names: Vec<String> = names
                .map(|task| in_a_sentence(task.title.pick(language), language))
                .collect();
            let action = Action::Open(PageId::SettingKind(folder.id.clone()));
            let row = Row::new(folder.title.pick(language), action)
                .note(folder.note.pick(language))
                .detail(self.names_inside(&names));
            (!names.is_empty()).then_some(row)
        };
        content::settings().folders.iter().filter_map(row).collect()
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
            for task in self.tasks_here(&folder.tasks) {
                page.row(self.task_row(task, None));
            }
        }
        page
    }

    /// İşin listelerdeki satırı: adı ve şu anki durumu.
    pub(super) fn task_row(&self, task: &'static Task, number: Option<usize>) -> Row {
        let language = self.ui_lang().id();
        let action = Action::Open(PageId::Setting(task.id.clone()));
        let row = Row::new(task.title.pick(language), action).detail(task.why.pick(language));
        let number = number.map(Mark::Number);
        let Some(state) = self.known_state(task) else {
            let asked = !task.states.is_empty();
            let note = match () {
                () if asked && self.is_foreign() => "",
                () if asked && self.looking() => self.say(Msg::SetLookingNow),
                () if task.looks_only() => self.say(Msg::SetLooksOnly),
                () => "",
            };
            return row.note(note).mark(number);
        };
        let (mark, tone) = match state.verdict {
            Verdict::Good => (Some(Mark::Done), Tone::Good),
            Verdict::Urgent => (number.or(Some(Mark::Warn)), Tone::Warn),
            Verdict::Open => (number, Tone::Dim),
        };
        let note = state.text(task, language).unwrap_or_default();
        row.note(note).tone(tone).mark(mark)
    }

    /// Ayarın şu anki durumu. Başka bir sisteme bakarken bilinmez.
    fn known_state(&self, task: &Task) -> Option<State> {
        self.task_state(&task.id).filter(|_| !self.is_foreign())
    }

    fn is_done(&self, task: &Task) -> bool {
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
        // Yanıtı bekleyen yerlerde örnek görünür; örnekle bir şey çalışmaz.
        let ground = self.ground(self.task_answer(task));
        let plan = ground.map(|ground| ground.plan(task).unwrap_or_else(|| ground.sample(task)));
        let plan = plan.unwrap_or_default();
        page.text = self.setting_text(task, &plan);
        for row in self.setting_rows(task, &plan) {
            page.row(row);
        }
        if page.items.is_empty() {
            page.row(self.to_list_row());
        }
        page
    }

    fn setting_text(&self, task: &'static Task, plan: &Plan) -> Vec<Block> {
        let language = self.ui_lang().id();
        let mut text = vec![
            Block::Title(task.title.pick(language).into()),
            Block::Para(task.why.pick(language).into(), Tone::Text),
        ];
        if self.is_foreign() && task.own.is_none() {
            let there = self.system().name();
            let names = [("here", self.machine.name.as_str()), ("there", there)];
            let warning = self.say_with(Msg::SetForeign, &names);
            text.push(Block::Para(warning, Tone::Warn));
        }
        text.push(Block::Gap);
        let facts = text.len();
        text.extend(self.state_fact(task));
        if task.own.is_some() {
            let where_ = self.say(Msg::SetOwnComputer);
            text.push(self.fact(Msg::FactWhere, where_, Tone::Text));
        }
        text.push(self.cost_fact(task));
        text.extend(self.how_to_undo(task, plan));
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
        let guard = task.guard.as_ref().map(|guard| guard.pick(language));
        let guard = guard.and_then(|guard| self.ground(None)?.text(guard));
        text.extend(guard.map(|guard| self.fact(Msg::FactCare, &guard, Tone::Warn)));
        text.extend(self.doors_to_close(task));
        // Ekranı kaplayan programdan nasıl çıkılacağı önce bilinmelidir.
        let covers =
            |step: &Step| matches!(step, Step::Order(order) if order.view == Some(View::Full));
        let read = task.read.as_ref().filter(|_| {
            plan.steps.iter().any(|job| covers(&job.step))
                || (task.own.is_some() && task.looks_only())
        });
        text.extend(read.map(|read| self.fact(Msg::SetHowToRead, read.pick(language), Tone::Text)));
        if text.len() > facts && task.parts.is_empty() {
            text.push(Block::Gap);
        }
        match &task.own {
            Some(own) => text.extend(self.own_lines(own)),
            None if !task.parts.is_empty() => {}
            // "Docker kurulu değil" diyenin altına başka söz gerekmez.
            None if plan.steps.is_empty() && self.is_done(task) => {
                text.pop();
            }
            None if plan.steps.is_empty() => {
                text.push(Block::Para(self.say(Msg::WorkNothing).into(), Tone::Dim));
            }
            None => text.extend(plan.steps.iter().flat_map(|job| step_blocks(&job.step))),
        }
        text
    }

    /// "şimdi ! Kapalı". Bilinmeyen durum söylenmez.
    fn state_fact(&self, task: &Task) -> Option<Block> {
        let Some(state) = self.known_state(task) else {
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
    fn how_to_undo(&self, task: &'static Task, plan: &Plan) -> Vec<Block> {
        if task.looks_only() {
            return Vec::new();
        }
        let steps = self.steps_to_undo_here(task);
        if !steps.is_empty() {
            return self.undo_facts(&steps);
        }
        let steps: Vec<Step> = plan.undo.iter().map(|job| job.step.clone()).collect();
        let language = self.ui_lang().id();
        let said = task.undo_text.as_ref().map(|text| text.pick(language));
        match &steps[..] {
            [] => {
                let said = said.map(|text| self.fact(Msg::FactUndo, text, Tone::Dim));
                said.into_iter().collect()
            }
            // Bu hâle Nova getirmedi; geri alacağı bir şey yok.
            _ if self.is_done(task) => Vec::new(),
            [step] if step.shown().is_some() => self.undo_facts(&steps),
            _ if self.is_foreign() => self.undo_facts(&steps),
            _ => vec![self.fact(Msg::FactUndo, self.say(Msg::SetUndoLater), Tone::Dim)],
        }
    }

    /// Geri alırken çalışacaklar, alt alta.
    pub(super) fn undo_facts(&self, steps: &[Step]) -> Vec<Block> {
        let mut lines = Vec::new();
        for block in steps.iter().flat_map(step_blocks) {
            lines.push(match block {
                Block::File(path) => format!("+ {path}"),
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

    /// Duvar açılınca dışarıya kapanacak, şu anda kullanılan kapılar.
    fn doors_to_close(&self, task: &Task) -> Option<Block> {
        if task.id != "firewall" || self.is_foreign() || self.is_done(task) {
            return None;
        }
        let seen = self.seen()?;
        let kept = |port: u16| {
            let cockpit = port == COCKPIT && self.system().family() == Some(Family::Dnf);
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

    /// Kullanıcının kendi bilgisayarında çalıştıracağı komutlar.
    fn own_commands(&self, own: &[String]) -> Vec<String> {
        let ground = self.ground(None);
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

    fn setting_rows(&self, task: &'static Task, plan: &Plan) -> Vec<Row> {
        if !task.parts.is_empty() {
            let parts = self.tasks_here(&task.parts);
            return parts.map(|part| self.task_row(part, None)).collect();
        }
        let copy = match &task.own {
            Some(own) => self.own_copy_rows(own),
            None => {
                let steps = plan.steps.iter().map(|job| &job.step);
                self.copy_steps_row(steps).into_iter().collect()
            }
        };
        if self.is_foreign() {
            return copy;
        }
        if let Some(running) = self.running_row(task) {
            return std::iter::once(running).chain(copy).collect();
        }
        let done = self.is_done(task);
        let need = match self.seen() {
            Some(_) if !done => self.first_need(task),
            _ => None,
        };
        let ready = need.is_none();
        let mut rows: Vec<Row> = need.into_iter().collect();
        if task.own.is_some() {
            rows.extend(copy);
            rows.extend(
                self.fix_rows(task)
                    .into_iter()
                    .filter(|_| task.looks_only()),
            );
            return rows;
        }
        // Yanıtlanmış soru, bitmiş işte de yeni bir istektir.
        let wanted = !done || task.looks_only() || self.task_answer(task).is_some();
        if ready && wanted {
            rows.extend(self.start_row(task, None));
        } else if ready && task.ask.is_none() {
            let again = task.again.as_ref();
            let again = again.map(|text| text.pick(self.ui_lang().id()));
            rows.extend(again.and_then(|title| self.start_row(task, Some(title))));
        }
        // Bakılan yerde sorun yoksa düzeltmesi, bitmemiş ayarın da devamı
        // önerilmez.
        let known = self.known_state(task).is_some();
        if known && done != task.looks_only() {
            rows.extend(self.fix_rows(task));
        }
        rows.extend(copy);
        let steps = self.steps_to_undo_here(task);
        if !steps.is_empty() {
            let row = Row::new(self.say(Msg::SetUndo), start(Goal::Undo, task));
            rows.push(with_command(row.verb(goal_verb(Goal::Undo)), &steps));
        }
        rows
    }

    /// İşi başlatan satır; şimdi başlatılamıyorsa yoktur.
    fn start_row(&self, task: &'static Task, title: Option<&str>) -> Option<Row> {
        let (goal, usual) = match task.looks_only() {
            true => (Goal::Look, Msg::SetRun),
            false => (Goal::Apply, Msg::SetApply),
        };
        let (_, items) = self.setting_work(goal, std::slice::from_ref(&task.id))?;
        let mut steps = items.iter().flat_map(|item| &item.steps).peekable();
        steps.peek()?;
        let password = match steps.any(|(step, _)| step.uses_sudo()) {
            true => Msg::StoreAsksPassword,
            false => Msg::StoreNoPassword,
        };
        let title = title.unwrap_or(self.say(usual));
        let row = Row::new(title, start(goal, task)).note(self.say(password));
        Some(row.verb(goal_verb(goal)))
    }

    /// Bu ayar şu anda uygulanıyorsa işi gösteren satır.
    fn running_row(&self, task: &Task) -> Option<Row> {
        let work = self.work.as_ref().filter(|work| work.running())?;
        let about = work.about.as_ref()?;
        (about.task.id == task.id).then(|| self.work_row())?
    }

    /// "Önce: SSH anahtarını ekle". Bitmemiş ilk iş; onun da önce bitmesi
    /// gerekeni varsa o.
    fn first_need(&self, task: &'static Task) -> Option<Row> {
        let mut need = self
            .tasks_here(&task.need)
            .filter(|need| !self.is_done(need));
        let need = need.next()?;
        if let Some(earlier) = self.first_need(need) {
            return Some(earlier);
        }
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
        let fixes = self.tasks_here(&task.fix);
        fixes
            .filter(|fix| !self.is_done(fix))
            .map(|fix| self.task_row(fix, None))
            .collect()
    }

    /// Uygulanmış ayarı geri alacak adımlar. Nova'nın yapmış olmadığı bir hâl
    /// geri alınmaz: elle yazılmış duvar, kapalı SSH.
    fn steps_to_undo_here(&self, task: &'static Task) -> Vec<Step> {
        let applied = match self.known_state(task) {
            Some(state) => state.key == "good",
            None => task.states.is_empty(),
        };
        // Yanıt yokken kimin ya da neyin geri alınacağı belli değildir.
        let clear = task.ask.is_none() || self.task_answer(task).is_some();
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

/// Komutları aynı olan sistemler.
const OWN_UNIX: &str = "Linux, macOS";

fn start(goal: Goal, task: &Task) -> Action {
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

/// Adımın ekrandaki hâli: komut ya da dosya ve satırları.
fn step_blocks(step: &Step) -> Vec<Block> {
    let mut blocks: Vec<Block> = Vec::new();
    blocks.extend(step.shown().map(Block::Command));
    blocks.extend(step.writes().map(Block::File));
    let lines = match step {
        Step::Place(file) => &file.lines[..],
        Step::Keys(file) => &file.keys,
        _ => &[],
    };
    let lines = lines.iter();
    blocks.extend(lines.map(|line| Block::Raw(format!("  {line}"), Tone::Dim)));
    blocks
}

/// Adımların terminale yapıştırılınca aynı işi yapan hâli.
pub(super) fn copied<'a>(steps: impl IntoIterator<Item = &'a Step>) -> Vec<String> {
    let steps: Vec<&Step> = steps.into_iter().collect();
    let lines = steps.iter().enumerate().flat_map(|(at, step)| match step {
        // Paketinden önce yazılan dosyanın klasörü daha yoktur.
        Step::Place(file) => file.pasted(steps[at..].iter().any(|step| step.is_about_packages())),
        step => step.shown().into_iter().collect(),
    });
    lines.collect()
}

/// Adın cümle içindeki hâli: "Sistemi güncelle" → "sistemi güncelle".
/// "SSH anahtarını ekle" gibi kısaltmayla başlayan olduğu gibi kalır.
fn in_a_sentence(name: &str, language: &str) -> String {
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
