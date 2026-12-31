//! Güvenlik kontrolünün raporu ve son bilinen hâlden bu yana değişenler:
//! açılan kapı, eklenen hesap, yönetici olan hesap.

use super::learn::today_utc;
use super::pages::nav::PageId;
use super::{now_secs, App};
use crate::config::state::{write_private, Known};
use crate::i18n::Msg;
use crate::settings::seen::Seen;
use std::collections::BTreeSet;

/// "Yeni bir şey yok" demek için geçmesi gereken süre, saniye.
const OLD_ENOUGH: u64 = 60 * 60;

/// Kullanıcının bildiği hâlde olmayanlar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct News {
    /// Bilinen hâlin yazıldığı an.
    pub since: u64,
    pub doors: Vec<String>,
    pub people: Vec<String>,
    pub admins: Vec<String>,
}

impl News {
    pub(super) fn is_empty(&self) -> bool {
        self.doors.is_empty() && self.people.is_empty() && self.admins.is_empty()
    }

    pub(super) fn is_old(&self) -> bool {
        now_secs().saturating_sub(self.since) >= OLD_ENOUGH
    }
}

/// Makinenin şu anki kapıları ve hesapları.
fn known_now(seen: &Seen) -> Known {
    let door = |port: u16, udp: bool| match udp {
        true => format!("{port}/udp"),
        false => port.to_string(),
    };
    let admins = seen.people.iter().filter(|person| person.admin);
    let admins = admins.map(|person| &person.name).chain(&seen.rulers);
    Known {
        at: now_secs(),
        doors: seen.doors.iter().map(|at| door(at.port, at.udp)).collect(),
        people: seen.people.iter().map(|one| one.name.clone()).collect(),
        admins: admins.cloned().collect(),
    }
}

impl App {
    /// Tam bakılmış bu makine; başkasının listesine bakarken yoktur. Kapılar ve
    /// hesaplar yalnızca Linux'ta okunur.
    fn fully_seen(&self) -> Option<&Seen> {
        let seen = self.seen().filter(|seen| seen.whole)?;
        let linux = self.system().family().is_linux();
        (linux && !self.is_foreign() && self.has_checks()).then_some(seen)
    }

    /// Son bilinen hâlden bu yana değişenler. Bilinen hâl yoksa yoktur.
    pub(super) fn news(&self) -> Option<News> {
        let now = known_now(self.fully_seen()?);
        let known = self.state.file.known.as_ref()?;
        let new = |now: &BTreeSet<String>, old: &BTreeSet<String>| {
            let mut new: Vec<String> = now.difference(old).cloned().collect();
            // Kapılar sayı sırasıyla: 80, 443, 8080.
            new.sort_by_key(|name| {
                let port = name.split('/').next().unwrap_or_default();
                port.parse::<u16>().unwrap_or(0)
            });
            new
        };
        Some(News {
            since: known.at,
            doors: new(&now.doors, &known.doors),
            people: new(&now.people, &known.people),
            admins: new(&now.admins, &known.admins),
        })
    }

    /// Güvenlik kontrolüne ilk girişte görülen hâl, bilinen hâl olur.
    pub(super) fn note_first_look(&mut self) {
        if self.state.file.known.is_none() && self.nav.current() == &PageId::Checks {
            self.know_news();
        }
    }

    /// Şu anki hâl artık bilinen hâldir.
    pub(super) fn know_news(&mut self) {
        let Some(now) = self.fully_seen().map(known_now) else {
            return;
        };
        self.change_rows(|app| app.state.file.known = Some(now));
        if self.persist_state().is_err() {
            self.report_unsaved();
        }
    }

    /// Raporu kullanıcının belgelerine, yalnızca onun okuyacağı izinle yazar.
    pub(super) fn save_report(&mut self) {
        let Some(text) = self.report_text() else {
            return;
        };
        let name = format!("{}-{}.md", self.say(Msg::ReportFile), today_utc());
        let path = self.cheat_sheet_dir().join(name);
        let result = write_private(&path, &text);
        self.tell_saved(&path, result);
    }

    /// Raporun metni. Makinenin adı ve adresi yazılmaz.
    fn report_text(&self) -> Option<String> {
        let now = known_now(self.fully_seen()?);
        let mut lines = vec![
            format!("# {}", self.say(Msg::ReportTitle)),
            String::new(),
            format!("{} · {}", today_utc(), self.machine.name),
            String::new(),
        ];
        let news = self.news();
        if let Some(news) = news.filter(|news| !news.is_empty() || news.is_old()) {
            let heading = match news.is_empty() {
                true => Msg::NewsNone,
                false => Msg::NewsHeading,
            };
            let ago = self.ago_now(news.since);
            lines.push(format!("## {}", self.say_with(heading, &[("ago", &ago)])));
            lines.push(String::new());
            for (key, names) in [
                (Msg::NewsDoors, &news.doors),
                (Msg::NewsPeople, &news.people),
                (Msg::NewsAdmins, &news.admins),
            ] {
                if !names.is_empty() {
                    let names = names.join(", ");
                    lines.push(format!("- {}", self.say_with(key, &[("names", &names)])));
                }
            }
            if !news.is_empty() {
                lines.push(String::new());
            }
        }
        lines.push(format!("## {}", self.say(Msg::ChecksTitle)));
        lines.push(String::new());
        lines.extend(self.report_lines());
        lines.push(String::new());
        let mut doors: Vec<&String> = now.doors.iter().collect();
        doors.sort_by_key(|door| {
            door.split('/')
                .next()
                .and_then(|port| port.parse::<u16>().ok())
        });
        let doors: Vec<&str> = doors.into_iter().map(String::as_str).collect();
        match doors.is_empty() {
            true => lines.push(format!("## {}", self.say(Msg::DoorsNoneOutside))),
            false => {
                lines.push(format!("## {}", self.say(Msg::DoorsOutside)));
                lines.push(String::new());
                lines.push(doors.join(", "));
            }
        }
        lines.push(String::new());
        let version = [("version", env!("CARGO_PKG_VERSION"))];
        lines.push(self.say_with(Msg::ReportEnd, &version));
        Some(lines.join("\n") + "\n")
    }
}
