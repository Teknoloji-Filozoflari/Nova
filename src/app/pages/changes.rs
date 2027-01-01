//! "Nova ne değiştirdi?": bu makinede yapılanlar, en yenisi üstte.

use super::{Action, App, Block, Page, PageId, Row, Tone};
use crate::app::now_secs;
use crate::config::state::{Change, Deed};
use crate::content::{self, settings::Task};
use crate::desktop;
use crate::i18n::Msg;
use crate::settings::plan::Ground;

const DAY: u64 = 24 * 60 * 60;

impl App {
    /// Ayarlardaki satırı. Başka bir sistemin listesine bakarken yoktur.
    pub(super) fn changes_row(&self) -> Option<Row> {
        let row = Row::new(self.say(Msg::ChangesTitle), Action::Open(PageId::Changes));
        let row = row
            .note(self.say(Msg::ChangesNote))
            .detail(self.say(Msg::ChangesSub));
        (!self.is_foreign()).then_some(row)
    }

    pub(super) fn changes_page(&self) -> Page {
        let title = self.say(Msg::ChangesTitle);
        let mut page = Page::new(self.path_of(&PageId::Changes), title);
        let changes = &self.state.file.changes;
        if changes.is_empty() {
            let none = self.say(Msg::ChangesNone).into();
            page.text = vec![Block::Para(none, Tone::Text)];
            return page;
        }
        page.subtitle = self.say(Msg::ChangesSub).into();
        let now = now_secs();
        let mut last = None;
        for change in changes {
            let heading = match now.saturating_sub(change.at) {
                age if age < DAY => Msg::ChangesToday,
                age if age < 7 * DAY => Msg::ChangesWeek,
                _ => Msg::ChangesOlder,
            };
            if last.replace(heading) != Some(heading) {
                page.heading(self.say(heading));
            }
            page.row(self.change_row(change, now));
        }
        page
    }

    fn change_row(&self, change: &Change, now: u64) -> Row {
        let task = content::settings().task(&change.id);
        let task = task.filter(|_| matches!(change.deed, Deed::Applied | Deed::Undone));
        let title = task.map_or(change.name.as_str(), |task| {
            task.title.pick(self.ui_lang().id())
        });
        let title = if title.is_empty() { &change.id } else { title };
        let title = match &change.answer {
            Some(answer) => format!("{title}: {answer}"),
            None => title.into(),
        };
        let (what, tone) = match change.deed {
            _ if change.partly => (Msg::ChangesPartly, Tone::Warn),
            Deed::Installed => (Msg::ChangesInstalled, Tone::Dim),
            Deed::Updated => (Msg::ChangesUpdated, Tone::Dim),
            Deed::Removed => (Msg::ChangesRemoved, Tone::Dim),
            Deed::Applied => (Msg::ChangesApplied, Tone::Dim),
            Deed::Undone => (Msg::ChangesUndone, Tone::Dim),
            Deed::TurnedOn => (Msg::ChangesOn, Tone::Dim),
            Deed::TurnedOff => (Msg::ChangesOff, Tone::Dim),
            Deed::Held => (Msg::ChangesHeld, Tone::Dim),
            Deed::Freed => (Msg::ChangesFreed, Tone::Dim),
        };
        let row = Row::new(title, self.place_of_change(change, task));
        let row = row.note(format!("{} · {}", self.say(what), self.ago(now, change.at)));
        row.tone(tone).blocks(self.change_detail(change, task))
    }

    /// Değişikliğin yeri; geri alma da oradadır.
    fn place_of_change(&self, change: &Change, task: Option<&'static Task>) -> Action {
        if let Some(task) = task {
            return match (&change.answer, task.ask) {
                (Some(value), Some(_)) => Action::Answer {
                    task: task.id.clone(),
                    value: value.clone(),
                },
                _ => Action::Open(PageId::Setting(task.id.clone())),
            };
        }
        Action::Open(match change.deed {
            Deed::TurnedOn | Deed::TurnedOff => PageId::Startup,
            // İçerikten kalkmış ayar.
            Deed::Applied | Deed::Undone => PageId::Settings,
            _ if desktop::owns(&change.id) => match desktop::app_of(&change.id) {
                Some(app) => PageId::DesktopApp(app.id.clone()),
                None => PageId::Program(change.id.clone()),
            },
            _ if self.knows_app(&change.id) => PageId::App(change.id.clone()),
            _ => PageId::Apps,
        })
    }

    /// Mağazada ya da araçların arasında duruyor mu?
    fn knows_app(&self, id: &str) -> bool {
        let mut tools = self.catalog.entries().iter();
        self.store.get_by_id(id).is_some() || tools.any(|tool| tool.id == id)
    }

    /// Geri almak için ne çalışacağı ya da neden geri alınamadığı.
    fn change_detail(&self, change: &Change, task: Option<&'static Task>) -> Vec<Block> {
        let Some(task) = task else {
            return Vec::new();
        };
        let mut blocks = vec![Block::Para(
            task.why.pick(self.ui_lang().id()).into(),
            Tone::Text,
        )];
        if change.deed == Deed::Undone && !change.partly {
            return blocks;
        }
        // Sorusu olan ayar, yanıtı bilinmeden geri alınamaz.
        let answer = task.ask.zip(change.answer.as_deref());
        let ground = self
            .ground()
            .filter(|_| answer.is_some() == task.ask.is_some());
        let plan = ground.and_then(|ground| Ground { answer, ..ground }.plan(task));
        let undo = plan.map_or_else(Vec::new, |plan| plan.undo);
        let steps: Vec<_> = undo.into_iter().map(|job| job.step).collect();
        if !steps.is_empty() {
            blocks.extend(self.undo_facts(&steps));
            return blocks;
        }
        let said = task.undo_text.as_ref();
        let said = said.map(|text| text.pick(self.ui_lang().id()));
        blocks.extend(said.map(|text| self.fact(Msg::FactUndo, text, Tone::Dim)));
        blocks
    }

    pub(in crate::app) fn ago_now(&self, at: u64) -> String {
        self.ago(now_secs(), at)
    }

    /// "3 gün önce". Saat geri alınmışsa "az önce" yazar.
    fn ago(&self, now: u64, at: u64) -> String {
        let minutes = now.saturating_sub(at) / 60;
        let (key, n) = match minutes {
            0 => return self.say(Msg::AgoNow).into(),
            1..=59 => (Msg::AgoMinutes, minutes),
            60..=1439 => (Msg::AgoHours, minutes / 60),
            1440..=43_199 => (Msg::AgoDays, minutes / 1440),
            _ => (Msg::AgoMonths, minutes / 43_200),
        };
        self.say_with(key, &[("n", &n.to_string())])
    }
}
