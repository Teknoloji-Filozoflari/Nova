//! "Bir şey bozuldu" ve kurulumdan sonraki güvenlik kontrolü.

use super::{Action, App, Mark, Page, PageId, Row, Tone};
use crate::app::report::News;
use crate::content;
use crate::content::settings::Task;
use crate::i18n::Msg;
use crate::machine::Family;
use crate::settings::Verdict;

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
        let news = self.news();
        let said = |key, news: &News| self.say_with(key, &[("ago", &self.ago_now(news.since))]);
        match &news {
            Some(news) if !news.is_empty() => {
                page.heading(said(Msg::NewsHeading, news));
                for (key, names, look) in [
                    (Msg::NewsDoors, &news.doors, "ports"),
                    (Msg::NewsPeople, &news.people, "check-accounts"),
                    (Msg::NewsAdmins, &news.admins, "check-admins"),
                ] {
                    if !names.is_empty() {
                        page.row(self.news_row(key, names, look));
                    }
                }
                let known = Row::new(self.say(Msg::NewsKnown), Action::KnowNews);
                page.row(known.detail(self.say(Msg::NewsKnownDetail)));
                page.heading(self.say(Msg::ChecksTitle));
            }
            // İlk bakıştan hemen sonra bir şey söylenmez.
            Some(news) if news.is_old() => page.heading(said(Msg::NewsNone, news)),
            _ => {}
        }
        for task in self.checks() {
            page.row(self.task_row(task, None));
        }
        if news.is_some() {
            page.heading(self.say(Msg::ReportHeading));
            let save = Row::new(self.say(Msg::ReportSave), Action::SaveReport);
            let save = save.note(self.say(Msg::ReportNote));
            page.row(save.detail(self.say(Msg::ReportDetail)));
        }
        page
    }

    /// Yeni görülen kapı ya da hesap; seçilince ona bakan sayfa açılır.
    fn news_row(&self, key: Msg, names: &[String], look: &str) -> Row {
        let action = Action::Open(PageId::Setting(look.into()));
        let row = Row::new(self.say_with(key, &[("names", &names.join(", "))]), action);
        let task = content::settings().task(look);
        let why = task.map_or("", |task| task.why.pick(self.ui_lang().id()));
        row.detail(why).mark(Some(Mark::Warn)).tone(Tone::Warn)
    }

    /// Kontrolün adı, durumu ve iyi değilse düzeltmesi; rapora yazılır.
    pub(in crate::app) fn report_lines(&self) -> Vec<String> {
        let language = self.ui_lang().id();
        let mut lines = Vec::new();
        for task in self.checks() {
            let title = task.title.pick(language);
            let state = self.state_to_show(task);
            let text = state.as_ref().and_then(|state| state.text(task, language));
            let text = text.unwrap_or_else(|| self.say(Msg::ReportUnseen).into());
            let verdict = state.map(|state| state.verdict);
            let mark = match verdict {
                Some(Verdict::Good) => '✓',
                Some(Verdict::Urgent) => '!',
                _ => '·',
            };
            lines.push(format!("- {mark} {title}: {text}"));
            let fix = self
                .fixes(task)
                .next()
                .filter(|_| verdict == Some(Verdict::Urgent));
            if let Some(fix) = fix {
                let name = fix.title.pick(language);
                let line = self.say_with(Msg::ReportFix, &[("name", name)]);
                lines.push(format!("  {line}"));
            }
        }
        lines
    }

    pub(in crate::app) fn has_checks(&self) -> bool {
        self.checks().next().is_some()
    }

    pub(in crate::app) fn checks(&self) -> impl Iterator<Item = &'static Task> + '_ {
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
        let detail = match self.system().family() {
            Family::Mac => Msg::ChecksDetailMac,
            _ => Msg::ChecksDetail,
        };
        Some(row.note(note).detail(self.say(detail)))
    }
}
