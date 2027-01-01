//! Süren iş, sonucu ve işten önceki onay sorusu.

use super::{Action, App, Block, Item, Mark, Page, PageId, Row, Tone};
use crate::app::work::{reason, Goal, Problem, State, Step, Work, WorkItem};
use crate::content::settings::Task;
use crate::i18n::Msg;

/// Komut sürerken çıktısının görünen son satırları.
const LIVE_LINES: usize = 6;
/// Olmayan komutun çıktısından gösterilen satırlar; gerisi hatadan öncedir.
const FAILED_LINES: usize = 14;

impl App {
    pub(super) fn work_page(&self) -> Page {
        let mut page = Page::new(self.path_above(), "");
        page.reading = true;
        let Some(work) = &self.work else {
            page.row(self.to_list_row());
            return page;
        };
        page.text = match &work.about {
            Some(about) => self.setting_work_text(work, about),
            None => self.work_text(work),
        };
        // Kurulumun bir adımıysa komutlar değil adımlar sayılır.
        let steps = self.setup_progress().filter(|_| self.on_the_way());
        page.progress = steps.or_else(|| work_progress(work));
        for row in self.work_rows(work) {
            page.row(row);
        }
        page
    }

    fn work_text(&self, work: &Work) -> Vec<Block> {
        let mut text = vec![Block::Title(self.work_title())];
        if let [item] = &work.items[..] {
            if let Some(problem) = &item.problem {
                text.push(Block::Para(self.explain(problem, item), Tone::Warn));
            }
            if let Some(note) = self.what_it_does_now(work, item) {
                text.push(Block::Para(note.into(), Tone::Text));
            }
            if let Some(where_) = self.where_it_is(work, item) {
                text.push(Block::Para(where_.into(), Tone::Text));
            }
            text.push(Block::Gap);
            text.extend(self.item_text(work, item));
            return text;
        }
        text.push(Block::Gap);
        for (label, state) in [
            (Msg::WorkSetDone, State::Done),
            (Msg::FactNow, State::Running),
            (Msg::WorkSetNext, State::Waiting),
        ] {
            let names: Vec<&str> = work.in_state(state).map(|i| i.name.as_str()).collect();
            if !names.is_empty() {
                text.push(self.fact(label, &names.join(", "), Tone::Text));
            }
        }
        for item in work.in_state(State::Failed) {
            let why = item.problem.as_ref().map(|p| self.explain(p, item));
            text.push(Block::Fact {
                label: self.say(Msg::WorkSetFailed).into(),
                mark: Some(Mark::Warn),
                value: format!("{}: {}", item.name, why.unwrap_or_default()),
                tone: Tone::Warn,
            });
        }
        // Topluca kurarken yalnızca çalışanın ve nedeni anlaşılmayanların
        // komutları görünür.
        let unclear = |item: &&WorkItem| {
            let problem = item.problem.as_ref();
            problem.is_some_and(|problem| reason(problem, &item.log) == Msg::WhyUnknown)
        };
        let running = work.in_state(State::Running).take(1);
        for item in running.chain(work.in_state(State::Failed).filter(unclear)) {
            text.push(Block::Gap);
            text.extend(self.item_text(work, item));
        }
        text
    }

    /// Tek uygulamanın komutları ve çıktısı.
    pub(super) fn item_text(&self, work: &Work, item: &WorkItem) -> Vec<Block> {
        let mut text = step_lines(&item.steps);
        let by_nova = item
            .steps
            .iter()
            .any(|(step, _)| matches!(step, Step::Unpack(_) | Step::Release(..) | Step::Fetch(_)));
        if by_nova && item.state == State::Running {
            text.push(Block::Para(self.say(Msg::WorkUnpacking).into(), Tone::Text));
        }
        let shown = match item.state {
            State::Running => LIVE_LINES,
            State::Failed if work.items.len() > 1 => LIVE_LINES,
            State::Failed => FAILED_LINES,
            State::Waiting | State::Done => 0,
        };
        let from = item.log.len().saturating_sub(shown);
        text.extend(
            item.log[from..]
                .iter()
                .map(|line| Block::Raw(format!("  {line}"), Tone::Dim)),
        );
        if item.state == State::Running {
            let passed = (self.now)().saturating_duration_since(work.since).as_secs();
            let time = self.time_text(passed);
            text.push(Block::Para(
                self.say_with(Msg::WorkTime, &[("time", &time)]),
                Tone::Dim,
            ));
        }
        text
    }

    /// "42 sn", "3 dk 5 sn".
    fn time_text(&self, seconds: u64) -> String {
        let (minutes, rest) = ((seconds / 60).to_string(), (seconds % 60).to_string());
        let key = match seconds {
            0..60 => Msg::TimeSeconds,
            _ => Msg::TimeMinutes,
        };
        self.say_with(key, &[("m", &minutes), ("s", &rest)])
    }

    /// Neden olmadı ve ne yapılabilir?
    pub(super) fn explain(&self, problem: &Problem, item: &WorkItem) -> String {
        let why = reason(problem, &item.log);
        match problem {
            Problem::Other(text) if why == Msg::WhyUnknown && !text.is_empty() => text.clone(),
            Problem::Exit(code) => {
                let code = code.map_or("?".into(), |code| code.to_string());
                self.say_with(why, &[("code", &code)])
            }
            _ => self.say_with(why, &[("code", "?")]),
        }
    }

    /// "htop kuruluyor" ya da bittiyse sonucu.
    pub(crate) fn work_title(&self) -> String {
        let Some(work) = &self.work else {
            return String::new();
        };
        if !work.running() && !self.waits_for_terminal() {
            return self.work_result().0;
        }
        let key = match work.goal {
            Goal::Install => Msg::WorkInstalling,
            Goal::Update => Msg::WorkUpdating,
            Goal::Remove => Msg::WorkRemoving,
            Goal::Apply => Msg::SetApplying,
            Goal::Undo => Msg::SetUndoing,
            Goal::Look => Msg::SetLooking,
            Goal::TurnOn => Msg::StartTurningOn,
            Goal::TurnOff => Msg::StartTurningOff,
            Goal::Hold => Msg::WorkHolding,
            Goal::Free => Msg::WorkFreeing,
        };
        self.say_with(key, &[("name", &self.work_name())])
    }

    pub(super) fn to_list_row(&self) -> Row {
        Row::new(self.say(Msg::WorkToList), Action::List).verb(Msg::PageKeyGo)
    }

    fn work_rows(&self, work: &Work) -> Vec<Row> {
        if self.waits_for_terminal() {
            return Vec::new();
        }
        let to_list = self.to_list_row();
        if work.running() {
            // İlk satır zararsızdır: alışkanlıkla basılan Enter işi durdurmaz.
            let mut rows = vec![Row::new(self.say(Msg::WorkBackground), Action::List)
                .note(self.say(Msg::WorkBackgroundNote))
                .verb(Msg::PageKeyGo)];
            if !work.stopping() && !work.checking() {
                let note = match work.can_be_cut() {
                    true => Msg::WorkStopNote,
                    false => Msg::WorkStopLater,
                };
                rows.push(
                    Row::new(self.say(Msg::WorkStop), Action::Stop)
                        .note(self.say(note))
                        .verb(Msg::PageKeyStop),
                );
            }
            return rows;
        }
        if let Some(about) = &work.about {
            return self.setting_work_rows(work, about);
        }
        let mut rows = Vec::new();
        let left = work.left();
        if !left.is_empty() {
            let again = Action::Start {
                goal: work.goal,
                ids: left,
            };
            rows.push(Row::new(self.say(Msg::WorkRetry), again).verb(goal_verb(work.goal)));
            // İnen dosya silindi; onu kuran komut tek başına çalışmaz.
            let fetched = |item: &WorkItem| {
                let mut steps = item.steps.iter();
                steps.any(|(step, _)| matches!(step, Step::Fetch(_)))
            };
            if let [item] = &work.items[..] {
                let commands: Vec<String> = item
                    .steps
                    .iter()
                    .filter(|(_, state)| *state != State::Done && !fetched(item))
                    .filter_map(|(step, _)| step.shown())
                    .collect();
                rows.extend(self.copy_row(commands));
            }
        } else if matches!(work.goal, Goal::Install | Goal::Update) {
            match &work.items[..] {
                [item] => {
                    if let Some(app) = self.my_app(&item.id) {
                        rows.extend(self.open_rows(&app).into_iter().take(1));
                        rows.extend(self.guide_row(app.executable()));
                    }
                }
                _ => rows.push(
                    Row::new(self.say(Msg::HomeApps), Action::Open(PageId::Apps))
                        .note(self.say(Msg::AppsHere)),
                ),
            }
        }
        rows.push(to_list);
        rows
    }

    /// Bu uygulamalarda süren ya da olmamış iş; ikinci değer sürüyor mu?
    pub(super) fn work_row_for(&self, ids: &[&str]) -> Option<(Row, bool)> {
        // Ayarın adı bir uygulamanınkiyle aynı olabilir.
        let work = self.work.as_ref().filter(|work| work.about.is_none())?;
        let running = work.running();
        let ours = |item: &WorkItem| {
            ids.contains(&item.id.as_str()) && (running || item.state != State::Done)
        };
        work.items.iter().any(ours).then_some(())?;
        Some((self.work_row()?, running))
    }

    /// Bu ayar şu anda uygulanıyor mu?
    pub(super) fn is_worked_on(&self, task: &Task) -> bool {
        let work = self.work.as_ref().filter(|work| work.running());
        let about = work.and_then(|work| work.about.as_ref());
        about.is_some_and(|about| about.task.id == task.id)
    }

    /// Süren ya da sonucu görülmemiş iş, ana ekranın ilk satırı.
    pub(super) fn work_row(&self) -> Option<Row> {
        let work = self.work.as_ref().filter(|work| work.wants_attention())?;
        let mut row = Row::new(self.work_title(), Action::Open(PageId::Work));
        if work.running() {
            row.title_tone = Tone::Accent;
            if let Some((done, all)) = work_progress(work) {
                row = row.note(format!("{done}/{all}"));
            }
            return Some(row.detail(self.say(Msg::WorkLook)));
        }
        let (_, good) = self.work_result();
        row.title_tone = if good { Tone::Good } else { Tone::Warn };
        Some(row.note(self.say(Msg::WorkSeeResult)))
    }

    /// Çalışacak her şeyi gösteren onay sorusu.
    pub(super) fn confirm_page(&self, goal: Goal, ids: &[String]) -> Page {
        let mut page = Page::new(self.path_above(), "");
        page.reading = true;
        let jobs = ids.iter().filter_map(|id| self.job(goal, id));
        let jobs: Vec<(String, Vec<Step>)> = jobs.collect();
        let names: Vec<&str> = jobs.iter().map(|(name, _)| name.as_str()).collect();
        let name = self.names_or_count(names.iter().copied());
        let (question, yes) = match goal {
            Goal::Install => (Msg::ConfirmInstall, Msg::AppInstall),
            Goal::Update => (Msg::ConfirmUpdate, Msg::AppUpdate),
            Goal::Hold => (Msg::ConfirmHold, Msg::AppHold),
            Goal::Free => (Msg::ConfirmFree, Msg::AppFree),
            _ => (Msg::ConfirmRemove, Msg::AppUninstall),
        };
        page.text = vec![Block::Title(self.say_with(question, &[("name", &name)]))];
        if names.len() > 1 {
            page.text.push(Block::Para(names.join(", "), Tone::Text));
        }
        if goal == Goal::Remove && !self.also_removed.is_empty() {
            let names = self.also_removed.join(", ");
            let warning = self.say_with(Msg::ConfirmAlso, &[("names", &names)]);
            page.text.push(Block::Para(warning, Tone::Warn));
        }
        page.text.extend(self.hold_text(goal, ids));
        page.text.push(Block::Gap);

        let rights = self.rights_for(jobs.iter().flat_map(|(_, steps)| steps));
        let mut commands: Vec<String> = Vec::new();
        let mut downloads = Vec::new();
        let mut discards = Vec::new();
        let mut compiles = false;
        for (name, steps) in &jobs {
            for step in steps {
                compiles |= step.compiles();
                let command = step.shown().map(|command| rights.command(command));
                match (step, command) {
                    // Ortak komut bir kez çalışır.
                    (_, Some(command)) if !commands.contains(&command) => commands.push(command),
                    (Step::Unpack(_) | Step::Release(..) | Step::Fetch(_), _) => {
                        downloads.push(name.as_str());
                    }
                    (Step::Discard(_) | Step::DropImage(_), _) => discards.push(name.as_str()),
                    _ => {}
                }
            }
        }
        page.text
            .extend(commands.iter().cloned().map(Block::Command));
        for (key, names) in [
            (Msg::ConfirmByNova, downloads),
            (Msg::ConfirmDiscard, discards),
        ] {
            if !names.is_empty() {
                let text = self.say_with(key, &[("names", &names.join(", "))]);
                page.text.push(Block::Para(text, Tone::Text));
            }
        }
        page.text.extend(self.rights_fact(rights));
        let asks = commands.iter().any(|command| command.starts_with("sudo "));
        let notes = [
            (compiles, Msg::StoreCompiles),
            (asks && rights.may_try(), Msg::WorkPasswordNote),
        ];
        for (i, (_, note)) in notes.into_iter().filter(|(on, _)| *on).enumerate() {
            if i == 0 {
                page.text.push(Block::Gap);
            }
            page.text
                .push(Block::Para(self.say(note).into(), Tone::Dim));
        }

        let cancel = Row::new(self.say(Msg::WorkCancel), Action::Back).verb(Msg::PageKeyGo);
        let yes = Row::new(
            self.say(yes),
            Action::Start {
                goal,
                ids: ids.to_vec(),
            },
        )
        .verb(goal_verb(goal));
        let yes = rights.may_try().then_some(yes);
        // Silen eylem kendiliğinden seçili gelmez.
        let rows = match goal {
            Goal::Remove => [Some(cancel), yes],
            _ => [yes, Some(cancel)],
        };
        let rows = std::iter::once(self.as_root_row(rights)).chain(rows);
        page.items.extend(rows.flatten().map(Item::from));
        page
    }
}

/// Adımların ekrandaki hâli; Nova'nın kendi içinde yaptığı görünmez.
pub(super) fn step_lines(steps: &[(Step, State)]) -> Vec<Block> {
    let line = |(step, state): &(Step, State)| {
        let command = step.shown();
        let written = step.writes();
        let text = command.clone().or_else(|| written.clone());
        let text = text.or_else(|| step.empties())?;
        Some(match state {
            State::Done => Block::Done(text),
            State::Failed => Block::Failed(text),
            _ if command.is_some() => Block::Command(text),
            _ if written.is_some() => Block::File(text),
            _ => Block::Sweep(text),
        })
    };
    steps.iter().filter_map(line).collect()
}

pub(super) fn goal_verb(goal: Goal) -> Msg {
    match goal {
        Goal::Install => Msg::PageKeyInstall,
        Goal::Update => Msg::PageKeyUpdate,
        Goal::Remove => Msg::PageKeyRemove,
        Goal::Apply => Msg::PageKeyApply,
        Goal::Undo => Msg::PageKeyUndo,
        Goal::Look => Msg::PageKeyRun,
        Goal::TurnOn => Msg::PageKeyTurnOn,
        Goal::TurnOff => Msg::PageKeyTurnOff,
        Goal::Hold => Msg::PageKeyHold,
        Goal::Free => Msg::PageKeyFree,
    }
}

/// Biten ve toplam: birkaç uygulamada uygulama, tek uygulamada komut sayısı.
/// Tek komutluk işte gösterilecek ilerleme yoktur.
fn work_progress(work: &Work) -> Option<(usize, usize)> {
    let count = |states: Vec<State>| {
        let done = states.iter().filter(|state| **state == State::Done).count();
        (states.len() > 1).then_some((done, states.len()))
    };
    match &work.items[..] {
        [item] => count(
            item.steps
                .iter()
                .filter(|(step, _)| step.shown().or(step.writes()).or(step.empties()).is_some())
                .map(|(_, state)| *state)
                .collect(),
        ),
        items => count(items.iter().map(|item| item.state).collect()),
    }
}
