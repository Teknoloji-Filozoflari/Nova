//! Yeni sunucuda ya da bilgisayarda sırayla yapılacaklar ve bunlardan
//! bekletilmemesi gerekenlerin ana ekranda önerilmesi.

use super::setting::in_a_sentence;
use super::{Action, App, Mark, Page, PageId, Row, Tone};
use crate::content;
use crate::content::settings::Task;
use crate::i18n::Msg;
use crate::machine::{Family, Role, System};
use crate::settings::Verdict;

/// Ana ekranda en çok bu kadar iş önerilir.
const SUGGESTED: usize = 2;

impl App {
    // --------------------------------------------------------------- Liste

    /// Liste bir bilgisayar için mi? Başka bir Linux'a sunucu diye bakılır.
    pub(super) fn is_for_a_computer(&self) -> bool {
        let linux = self.system().family().is_linux();
        !linux || (!self.is_foreign() && self.own_role() == Role::Desktop)
    }

    fn is_a_phone(&self) -> bool {
        self.system() == System::Android
    }

    /// Sırayla yapılacaklar; adı bilinmeyen Linux'ta liste yoktur.
    pub(super) fn setup_steps(&self) -> Vec<&'static Task> {
        let family = self.system().family();
        let steps = content::settings().steps(family, !self.is_for_a_computer());
        self.tasks_here(steps).collect()
    }

    /// Bu adım bitti ya da atlandı mı?
    pub fn passed(&self, id: &str) -> bool {
        let skipped = self.state.file.skipped_steps.contains(id);
        let good = || self.task_state(id).is_some_and(|state| state.is_good());
        !self.is_foreign() && (skipped || good())
    }

    fn is_skipped(&self, step: &Task) -> bool {
        self.passed(&step.id) && !self.is_done(step)
    }

    /// Verilen adımdan sonra gelen, daha geçilmemiş ilk adım; sondan başa
    /// döner.
    pub fn next_step(&self, after: Option<&str>) -> Option<&'static Task> {
        let steps = self.setup_steps();
        let at = after.and_then(|id| steps.iter().position(|step| step.id == id));
        let (before, rest) = steps.split_at(at.map_or(0, |at| at + 1));
        let mut order = rest.iter().chain(before);
        let left = |step: &&&Task| !self.passed(&step.id) && after != Some(&step.id);
        order.find(left).copied()
    }

    /// Geçilen ve bütün adımlar; makineye daha bakılmadıysa bilinmez.
    pub(super) fn setup_progress(&self) -> Option<(usize, usize)> {
        if self.is_foreign() || self.seen().is_none() {
            return None;
        }
        let steps = self.setup_steps();
        let passed = steps.iter().filter(|step| self.passed(&step.id));
        Some((passed.count(), steps.len()))
    }

    pub(super) fn setup_path(&self) -> &'static str {
        self.say(match self.is_for_a_computer() {
            true => Msg::SetupPathDesktop,
            false => Msg::SetupPath,
        })
    }

    fn setup_title(&self) -> &'static str {
        self.say(match self.is_for_a_computer() {
            true if self.is_a_phone() => Msg::SetupTitlePhone,
            true => Msg::SetupTitleDesktop,
            false => Msg::SetupTitle,
        })
    }

    pub(super) fn setup_page(&self) -> Page {
        let mut page = Page::new(self.setup_path(), self.setup_title());
        page.subtitle = match self.is_foreign() {
            true => self.foreign_warning(),
            false => self.say(Msg::SetupText).into(),
        };
        page.numbered = true;
        page.progress = self.setup_progress();
        let next = self.next_step(None);
        for (at, step) in self.setup_steps().into_iter().enumerate() {
            let number = at + 1;
            let mut row = self.task_row(step, Some(number));
            if self.is_skipped(step) {
                row = row.note(self.say(Msg::SetupSkipped)).tone(Tone::Dim);
                row.mark = Some(Mark::Number(number));
            }
            row.start = next.is_some_and(|next| next.id == step.id);
            page.row(row);
        }
        // Linux masaüstünün listesi güvenlik kontrolüyle bitmez, Mac'inki biter.
        let mac = self.system().family() == Family::Mac;
        let checks = self
            .checks_row()
            .filter(|_| mac || !self.is_for_a_computer());
        if let Some(mut row) = checks {
            row.start = next.is_none();
            page.heading(self.say(Msg::ChecksWhen));
            page.row(row);
        }
        page
    }

    // ------------------------------------------------------- Listeden gelen

    /// Bulunulan sayfaya kurulum listesinden mi gelindi?
    pub(super) fn on_the_way(&self) -> bool {
        !self.is_foreign() && self.nav.is_from(&PageId::Setup)
    }

    /// Biten işten sonra gidilecek adım: önce adımın öbür yarısı, sonra
    /// sıradaki. Adım olmayan iş bittiyse onu bekleyen adım.
    pub(super) fn step_after(&self, task: &'static Task) -> Option<&'static Task> {
        let steps = self.setup_steps();
        let holds = |step: &&&Task| step.id == task.id || step.parts.contains(&task.id);
        if let Some(step) = steps.iter().find(holds) {
            let mut parts = self.tasks_here(&step.parts);
            let left = parts.find(|part| part.id != task.id && !self.is_done(part));
            return left.or_else(|| self.next_step(Some(&step.id)));
        }
        let waits = |id: &str| steps.iter().find(|step| step.id == id && !self.passed(id));
        let waiting = self.nav.settings_below().find_map(waits).copied();
        waiting.or_else(|| self.next_step(None))
    }

    /// Adımı atlayan ya da listeye geri alan satır. Ana ekranda önerilen iş
    /// için "bunu bir daha önerme" der.
    pub(super) fn skip_row(&self, task: &'static Task) -> Option<Row> {
        let listed = |tasks: Vec<&Task>| tasks.iter().any(|step| step.id == task.id);
        if self.is_done(task) {
            return None;
        }
        let skip =
            |title| Row::new(self.say(title), Action::Skip(task.id.clone())).verb(Msg::PageKeySkip);
        if self.on_the_way() && listed(self.setup_steps()) {
            if !self.is_skipped(task) {
                return Some(skip(Msg::SetupSkip));
            }
            let back = Action::Unskip(task.id.clone());
            return Some(Row::new(self.say(Msg::SetupUnskip), back).verb(Msg::PageKeyUndo));
        }
        let suggested = self.nav.is_from(&PageId::Home) && listed(self.suggestions());
        suggested.then(|| skip(Msg::SetupNever))
    }

    pub(super) fn skip_step(&mut self, id: &str) {
        self.state.file.skipped_steps.insert(id.into());
        self.nav.back_to_list();
        self.nav.restart(&PageId::Setup, (self.now)());
        self.save_skips();
    }

    pub(super) fn unskip_step(&mut self, id: &str) {
        self.state.file.skipped_steps.remove(id);
        self.save_skips();
    }

    fn save_skips(&mut self) {
        if self.persist_state().is_err() {
            self.report_unsaved();
        }
    }

    /// Biten işin sayfalarını kapatır ve adımı listeden açar.
    pub(super) fn go_to_step(&mut self, id: String) {
        self.nav.back_to_list();
        self.run_action(Action::Open(PageId::Setting(id)));
    }

    // ----------------------------------------------------------- Ana ekran

    /// Bekletilmemesi gereken adımlar. Önce başka bir iş gerekiyorsa o
    /// önerilir; atlanan ve onun yüzünden bekleyen önerilmez.
    fn suggestions(&self) -> Vec<&'static Task> {
        let whole = self.seen().is_some_and(|seen| seen.whole);
        if !whole || self.is_foreign() {
            return Vec::new();
        }
        let urgent = |step: &&'static Task| {
            let state = self.task_state(&step.id);
            state.is_some_and(|state| state.verdict == Verdict::Urgent) && !self.passed(&step.id)
        };
        let steps = self.setup_steps().into_iter().filter(urgent);
        let first = |step| self.first_need(step).map_or(step, |(_, need)| need);
        let waiting = |task: &&Task| !self.passed(&task.id) && !self.is_worked_on(task);
        let tasks = steps.map(first).filter(waiting);
        tasks.take(SUGGESTED).collect()
    }

    /// "Nova'nın önerisi" başlığı ve satırları; öneri yoksa boş.
    pub(super) fn suggestion_rows(&self) -> Option<(&'static str, Vec<Row>)> {
        let language = self.ui_lang().id();
        let row = |task: &'static Task| {
            let action = Action::Open(PageId::Setting(task.id.clone()));
            let minutes = self.say_with(Msg::SetMinutes, &[("n", &task.minutes.to_string())]);
            Row::new(task.title.pick(language), action)
                .note(minutes)
                .detail(task.why.pick(language))
                .mark(Some(Mark::Warn))
        };
        let rows: Vec<Row> = self.suggestions().into_iter().map(row).collect();
        let heading = match rows.len() {
            0 => return None,
            1 => Msg::HomeSuggestOne,
            _ => Msg::HomeSuggestMany,
        };
        Some((self.say(heading), rows))
    }

    /// Ana ekranda kurulum listesinin satırı; listesi olmayan sistemde yoktur.
    pub(super) fn setup_row(&self) -> Option<Row> {
        let steps = self.setup_steps();
        if steps.is_empty() {
            return None;
        }
        let count = steps.len().to_string();
        let done = steps.iter().filter(|step| self.is_done(step)).count();
        let skipped = steps.iter().filter(|step| self.is_skipped(step)).count();
        let known = self.seen().is_some_and(|seen| seen.whole) && !self.is_foreign();
        let note = match (known, done) {
            (true, done) if done == steps.len() => self.say(Msg::HomeSetupAll).into(),
            (true, done) if done + skipped == steps.len() => {
                self.say_with(Msg::HomeSetupSkipped, &[("n", &skipped.to_string())])
            }
            (true, 1..) => {
                let values = [("n", count.as_str()), ("done", &done.to_string())];
                self.say_with(Msg::HomeSetupDone, &values)
            }
            _ => self.say_with(Msg::HomeSetupNote, &[("n", &count)]),
        };
        let detail = match self.is_for_a_computer() {
            true if self.is_a_phone() => Msg::HomeSetupDetailPhone,
            true => Msg::HomeSetupDetailDesktop,
            false => Msg::HomeSetupDetail,
        };
        let row = Row::new(self.setup_title(), Action::Open(PageId::Setup)).note(note);
        Some(row.detail(self.say_with(detail, &[("n", &count)])))
    }

    /// Sıradaki adımın cümle içindeki adı: "sıradaki: güvenlik duvarını aç".
    pub(super) fn next_named(&self, step: &Task) -> String {
        let language = self.ui_lang().id();
        let name = in_a_sentence(step.title.pick(language), language);
        self.say_with(Msg::SetupNextName, &[("name", &name)])
    }
}
