//! Ayar uygulanırken ve uygulandıktan sonra: ne çalıştı, ne çıktı, şimdi ne
//! yapılabilir?

use super::apps::sentence;
use super::setting::copied;
use super::work::goal_verb;
use super::{Action, App, Block, Row, Tone};
use crate::app::setup::About;
use crate::app::work::{Goal, Problem, State, Step, Work, WorkItem};
use crate::content;
use crate::content::settings::Task;
use crate::i18n::Msg;

impl App {
    /// Süren ya da biten ayar işi: komutlar, sonra sonuç.
    pub(super) fn setting_work_text(&self, work: &Work, about: &About) -> Vec<Block> {
        let language = self.ui_lang().id();
        let task = about.task;
        let title = task.title.pick(language);
        let mut text = vec![match work.goal {
            Goal::Undo => Block::Title(self.say_with(Msg::SetUndoTitle, &[("name", title)])),
            _ => Block::Title(title.into()),
        }];
        if work.goal != Goal::Undo {
            text.push(Block::Para(task.why.pick(language).into(), Tone::Text));
        }
        let ended = !work.running() && !self.waits_for_terminal();
        if work.goal == Goal::Look {
            if ended {
                text.extend(match &work.found {
                    Some(found) => self.found_text(found),
                    None => self.look_result(work, task).into_iter().collect(),
                });
            }
            for item in &work.items {
                text.push(Block::Gap);
                text.extend(self.look_text(work, item));
            }
            return text;
        }
        let problem = |item: &WorkItem| Some(self.setting_problem(item.problem.as_ref()?, item));
        // Biri olmadıysa öbürleri sürer; sonuç hepsi bitince söylenir.
        let known = ended || work.items.len() == 1;
        let problem = work.items.iter().filter(|_| known).find_map(problem);
        text.extend(problem.clone().map(|why| Block::Outcome(why, false)));
        text.push(Block::Gap);
        for item in &work.items {
            text.extend(self.item_text(work, item));
            text.extend(self.rescue_text(item));
        }
        if work.checking() {
            text.push(Block::Para(self.say(Msg::SetChecking).into(), Tone::Dim));
        }
        if ended && problem.is_none() {
            let (result, good) = self.setting_outcome();
            text.push(Block::Gap);
            text.push(Block::Outcome(sentence(&result), good));
            text.extend(self.after_word(work, task, good));
            if work.goal == Goal::Apply {
                text.extend(self.undo_facts(&self.steps_to_undo(task)));
            }
        }
        text
    }

    /// Biten ayardan sonra yapılabilecekler. İlk satır hiçbir zaman geri
    /// almaz: alışkanlıkla basılan Enter yapılanı bozmasın.
    pub(super) fn setting_work_rows(&self, work: &Work, about: &About) -> Vec<Row> {
        let task = about.task;
        let start = |title: Msg, goal: Goal| {
            let action = Action::Start {
                goal,
                ids: vec![task.id.clone()],
            };
            Row::new(self.say(title), action).verb(goal_verb(goal))
        };
        let to_list = self.to_list_row();
        if work.goal == Goal::Look {
            let mut rows = self.fix_rows(task);
            rows.push(to_list);
            rows.push(start(Msg::SetLookAgain, Goal::Look));
            return rows;
        }
        if !work.left().is_empty() {
            let mut rows = match work.goal {
                Goal::Apply => self.next_rows(task, false),
                _ => Vec::new(),
            };
            rows.extend(self.failed_rows(work, start(Msg::WorkRetry, work.goal), to_list));
            return rows;
        }
        let good = self.setting_outcome().1;
        let retry = (!good).then(|| start(Msg::WorkRetry, work.goal));
        if work.goal == Goal::Undo {
            return std::iter::once(to_list).chain(retry).collect();
        }
        let steps = self.steps_to_undo(task);
        let undo = |title: Msg| {
            let row = start(title, Goal::Undo);
            (!steps.is_empty()).then(|| with_command(row, &steps))
        };
        let fixes = self.next_rows(task, good);
        let next = self.step_after(task).filter(|_| good && self.on_the_way());
        if self.may_be_locked_out(task) {
            // Onaylanmayan ayar kendiliğinden geri alınır.
            let confirm = task.confirm.as_ref().filter(|_| good);
            let confirm = confirm.and_then(|id| content::settings().task(id));
            let (note, action) = match next {
                _ if confirm.is_some() => {
                    let confirm = confirm.into_iter();
                    let ids: Vec<String> = confirm.clone().map(|task| task.id.clone()).collect();
                    let titles = confirm.map(|task| task.title.pick(self.ui_lang().id()));
                    let goal = Goal::Apply;
                    (titles.collect(), Action::Start { goal, ids })
                }
                Some(step) => (self.next_named(step), Action::Step(step.id.clone())),
                None => (self.say(Msg::SetToList).into(), Action::List),
            };
            let fine = Row::new(self.say(Msg::SetLoggedIn), action)
                .note(note)
                .verb(Msg::PageKeyNext);
            let rows = [Some(fine), undo(Msg::SetLockedOut), retry];
            // Onay zaten ilk satırdır.
            let fixes = fixes.into_iter().filter(|_| confirm.is_none());
            return rows.into_iter().flatten().chain(fixes).collect();
        }
        if let Some(step) = next {
            let title = step.title.pick(self.ui_lang().id());
            let next = Row::new(self.say(Msg::SetupNext), Action::Step(step.id.clone()))
                .note(title)
                .tone(Tone::Text);
            let after = [undo(Msg::SetUndo), Some(to_list)];
            return std::iter::once(next)
                .chain(fixes)
                .chain(after.into_iter().flatten())
                .collect();
        }
        let after = [Some(to_list), retry, undo(Msg::SetUndo)];
        fixes
            .into_iter()
            .chain(after.into_iter().flatten())
            .collect()
    }

    /// Bitmeyen ayardan sonra. Nova yarım kalanı geri alamadıysa önce geri
    /// alma komutları gelir.
    fn failed_rows(&self, work: &Work, retry: Row, to_list: Row) -> Vec<Row> {
        let items = work.items.iter();
        let undo: Vec<&(Step, State)> = items.clone().flat_map(|item| &item.undo).collect();
        let stuck = undo.iter().any(|(_, state)| *state == State::Failed);
        let rescue = undo.iter().map(|(step, _)| step);
        let mut rows = Vec::new();
        if stuck {
            let mut row = Row::new(self.say(Msg::SetCopyUndo), Action::Copy(copied(rescue)));
            row.verb = Msg::PageKeyCopy;
            rows.push(row.note(self.say(Msg::AppCopyNote)));
        }
        rows.push(retry);
        let left = items
            .flat_map(|item| &item.steps)
            .filter(|(_, state)| *state != State::Done);
        rows.extend(self.copy_steps_row(left.map(|(step, _)| step)));
        rows.push(to_list);
        rows
    }

    /// Bu ayar yanlışsa SSH ile girilemez mi?
    fn may_be_locked_out(&self, task: &Task) -> bool {
        task.lock && self.seen().is_some_and(|seen| seen.ssh.installed)
    }

    /// Biten işten sonra yeni bir pencereden girmeyi denemek gerekir mi?
    pub(crate) fn asks_to_try_login(&self) -> bool {
        let work = self.work.as_ref();
        let work = work.filter(|work| work.goal == Goal::Apply && work.left().is_empty());
        let about = work.and_then(|work| work.about.as_ref());
        about.is_some_and(|about| self.may_be_locked_out(about.task))
    }

    /// Neden olmadı?
    fn setting_problem(&self, problem: &Problem, item: &WorkItem) -> String {
        // İçerik bu komutun neden olmadığını biliyorsa çıkış kodu yerine onu söyler.
        let known = item.why().filter(|_| matches!(problem, Problem::Exit(_)));
        let why = match known {
            Some(known) => known.pick(self.ui_lang().id()).to_string(),
            None => self.explain(problem, item),
        };
        match problem {
            Problem::Stopped => why,
            _ => format!("{}. {why}", self.setting_outcome().0),
        }
    }

    /// Sonucun altındaki cümle: dışarıda bırakabilecek ayarda yeni bir
    /// pencereden girmesi istenir.
    fn after_word(&self, work: &Work, task: &Task, good: bool) -> Option<Block> {
        if work.goal != Goal::Apply {
            return None;
        }
        if self.may_be_locked_out(task) {
            return Some(Block::Para(self.say(Msg::SetTryLogin).into(), Tone::Warn));
        }
        let checked = good && !task.states.is_empty() && task.fine.is_none();
        checked.then(|| Block::Para(self.say(Msg::SetChecked).into(), Tone::Dim))
    }

    /// Yarım kalan ayarı geri almak için çalışanlar.
    fn rescue_text(&self, item: &WorkItem) -> Vec<Block> {
        if item.undo.iter().all(|(_, state)| *state == State::Waiting) {
            return Vec::new();
        }
        let failed = item.undo.iter().any(|(_, state)| *state == State::Failed);
        let (key, tone) = match failed {
            true => (Msg::SetNotRescued, Tone::Warn),
            false => (Msg::SetRescued, Tone::Text),
        };
        let mut text = vec![Block::Gap, Block::Para(self.say(key).into(), tone)];
        text.extend(super::work::step_lines(&item.undo));
        text
    }

    /// Bakılınca ne anlaşıldı? İlk olmayan komut sorunun yerini gösterir.
    fn look_result(&self, work: &Work, task: &Task) -> Option<Block> {
        let language = self.ui_lang().id();
        let failed = |item: &&WorkItem| item.state != State::Done;
        if let Some(item) = work.items.iter().find(failed) {
            if item.problem.as_ref() == Some(&Problem::Stopped) {
                return Some(Block::Outcome(self.say(Msg::WhyStopped).into(), false));
            }
            if let Some(why) = item.why() {
                return Some(Block::Outcome(why.pick(language).into(), false));
            }
        } else if let Some(fine) = &task.fine {
            return Some(Block::Outcome(fine.pick(language).into(), true));
        }
        let read = task.read(self.machine.system.family())?;
        Some(self.fact(Msg::SetHowToRead, read.pick(language), Tone::Bright))
    }

    /// Bakmak için çalışan komut ve yazdıkları.
    fn look_text(&self, work: &Work, item: &WorkItem) -> Vec<Block> {
        if item.state == State::Running {
            return self.item_text(work, item);
        }
        let mut text = super::work::step_lines(&item.steps);
        text.extend(item.log.iter().cloned().map(Block::Output));
        let silent = item.state == State::Done && item.log.is_empty();
        let line = item.lines.first().copied().flatten();
        let meaning = line.and_then(|line| line.empty.as_ref());
        if let Some(meaning) = meaning.filter(|_| silent) {
            let meaning = meaning.pick(self.ui_lang().id());
            text.push(Block::Output(meaning.into()));
        }
        text
    }
}

/// Tek komutla geri alınıyorsa komut satırın yanında durur.
pub(super) fn with_command(row: Row, steps: &[Step]) -> Row {
    match steps {
        [step] => row.note(step.shown().unwrap_or_default()).tone(Tone::Code),
        _ => row,
    }
}
