//! "Bir şey bozuldu" ve kurulumdan sonraki güvenlik kontrolü.

use super::{Action, App, Page, PageId, Row};
use crate::content;
use crate::content::settings::Task;
use crate::i18n::Msg;

impl App {
    pub(super) fn repairs_page(&self) -> Page {
        let title = self.say(Msg::RepairsTitle);
        let mut page = Page::new(self.path_of(&PageId::Repairs), title);
        page.subtitle = self.said_or_warned(Msg::RepairsText);
        for task in self.tasks_here(&content::settings().repairs) {
            // Sorununu arayan için makinenin durumu gürültüdür.
            page.row(self.task_row(task, None).note("").mark(None));
        }
        page
    }

    pub(super) fn checks_page(&self) -> Page {
        let title = self.say(Msg::ChecksTitle);
        let mut page = Page::new(self.path_of(&PageId::Checks), title);
        page.subtitle = self.said_or_warned(Msg::ChecksText);
        for task in self.checks() {
            page.row(self.task_row(task, None));
        }
        page
    }

    fn checks(&self) -> impl Iterator<Item = &'static Task> + '_ {
        self.tasks_here(&content::settings().checks)
    }

    /// Sayfanın açıklaması; başka bir sisteme bakarken uyarı.
    fn said_or_warned(&self, text: Msg) -> String {
        match self.is_foreign() {
            true => self.foreign_warning(),
            false => self.say(text).into(),
        }
    }

    /// Ana ekranın son satırı; bakılacak yeri bilinmeyen sistemde yoktur.
    pub(super) fn repairs_row(&self) -> Option<Row> {
        self.tasks_here(&content::settings().repairs).next()?;
        let row = Row::new(self.say(Msg::RepairsTitle), Action::Open(PageId::Repairs));
        let row = row.note(self.say(Msg::RepairsNote));
        Some(row.detail(self.say(Msg::RepairsDetail)))
    }

    /// Kurulum listesinin sonundaki satır.
    pub(super) fn checks_row(&self) -> Option<Row> {
        let count = Some(self.checks().count()).filter(|count| *count > 0)?;
        let row = Row::new(self.say(Msg::ChecksRun), Action::Open(PageId::Checks));
        let note = self.say_with(Msg::ChecksNote, &[("n", &count.to_string())]);
        Some(row.note(note).detail(self.say(Msg::ChecksDetail)))
    }
}
