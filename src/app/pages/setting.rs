//! Bir ayar nasıl uygulandı, ne çıktı?

use super::apps::sentence;
use super::{App, Block, Tone};
use crate::app::setup::About;
use crate::app::work::{Goal, Problem, State, Work, WorkItem};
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
            text.extend(ended.then(|| self.look_result(work, task)).flatten());
            for item in &work.items {
                text.push(Block::Gap);
                text.extend(self.look_text(work, item));
            }
            return text;
        }
        let problem = |item: &WorkItem| Some(self.setting_problem(item.problem.as_ref()?, item));
        let problem = work.items.iter().find_map(problem);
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
        }
        text
    }

    /// Neden olmadı?
    fn setting_problem(&self, problem: &Problem, item: &WorkItem) -> String {
        let why = self.explain(problem, item);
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
        if task.lock && self.seen().is_some_and(|seen| seen.ssh.installed) {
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
            if let Some(why) = item.line.and_then(|line| line.fail.as_ref()) {
                return Some(Block::Outcome(why.pick(language).into(), false));
            }
        } else if let Some(fine) = &task.fine {
            return Some(Block::Outcome(fine.pick(language).into(), true));
        }
        let read = task.read.as_ref()?;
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
        let meaning = item.line.and_then(|line| line.empty.as_ref());
        if let Some(meaning) = meaning.filter(|_| silent) {
            let meaning = meaning.pick(self.ui_lang().id());
            text.push(Block::Output(meaning.into()));
        }
        text
    }
}
