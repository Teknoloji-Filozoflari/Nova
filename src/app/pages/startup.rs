//! Açılışta başlayanların sayfası.

use super::{Action, App, Block, Page, PageId, Row, Tone};
use crate::app::work::{Goal, State as Done, Work, WorkItem};
use crate::content;
use crate::i18n::Msg;
use crate::machine::Role;
use crate::startup::{Starter, Startup, State};

impl App {
    /// Ayarlardaki satırı; bu makinede bakılabiliyorsa.
    pub(super) fn startup_row(&self) -> Option<Row> {
        let note = match self.role() {
            Role::Server => Msg::StartNoteServer,
            Role::Desktop => Msg::StartNote,
        };
        let row = Row::new(self.say(Msg::StartTitle), Action::Open(PageId::Startup));
        let row = row.note(self.say(note)).detail(self.say(Msg::StartDetail));
        self.has_startup().then_some(row)
    }

    pub(super) fn startup_page(&self) -> Page {
        let title = self.say(Msg::StartTitle);
        let mut page = Page::new(self.path_of(&PageId::Startup), title);
        let Some(found) = self.found_startup() else {
            page.text = vec![self.told(Msg::StartLooking)];
            return page;
        };
        let elsewhere = self.startup_settings().is_some();
        if *found == Startup::default() && !elsewhere {
            page.text = vec![self.told(Msg::StartNone)];
            return page;
        }
        let (on, off) = apart(&found.programs);
        let is_server = self.own_role() == Role::Server;
        page.subtitle = match on.len() {
            _ if is_server => self.say(Msg::StartSubServer).into(),
            0 => self.say(Msg::StartSubNone).into(),
            n => self.say_with(Msg::StartSub, &[("n", &n.to_string())]),
        };
        self.starter_rows(&mut page, Msg::StartOn, &on);
        self.starter_rows(&mut page, Msg::StartOff, &off);
        if elsewhere {
            page.heading(self.say(Msg::StartElsewhere));
            page.row(
                Row::new(self.say(Msg::StartElsewhereRow), Action::StartupSettings)
                    .detail(self.say(Msg::StartElsewhereWhy)),
            );
        }
        let (on, off) = apart(&found.services);
        let heading = match is_server {
            true => Msg::StartYours,
            false => Msg::StartServices,
        };
        self.starter_rows(&mut page, heading, &on);
        self.starter_rows(&mut page, Msg::StartOff, &off);
        if !found.parts.is_empty() {
            page.heading(self.say(Msg::StartParts));
            let action = Action::Open(PageId::StartupParts);
            page.row(
                Row::new(self.say(Msg::StartPartsRow), action)
                    .count(found.parts.len())
                    .note(self.say(Msg::StartPartsNote)),
            );
        }
        if !found.guards.is_empty() {
            let names = found.guards.join(", ");
            page.foot = vec![self.say_with(Msg::StartGuards, &[("names", &names)])];
        }
        page
    }

    fn told(&self, key: Msg) -> Block {
        Block::Para(self.say(key).into(), Tone::Text)
    }

    fn starter_rows(&self, page: &mut Page, heading: Msg, starters: &[&Starter]) {
        if starters.is_empty() {
            return;
        }
        page.heading(self.say(heading));
        for starter in starters {
            page.row(self.starter_row(starter));
        }
    }

    fn starter_row(&self, starter: &Starter) -> Row {
        let language = self.ui_lang().id();
        let mut row = Row::new(&starter.name, Action::Switch(starter.id.clone()));
        row.verb = match starter.on {
            true => Msg::PageKeyTurnOff,
            false => Msg::PageKeyTurnOn,
        };
        if !starter.on {
            row.title_tone = Tone::Dim;
        }
        if starter.is_service() {
            row = row.note(&starter.about);
        } else if let Some(about) = what_is(&starter.name) {
            row = row.note(about.pick(language));
        }
        row.amount = starter.state.map(|state| {
            let (key, tone) = match state {
                State::Failed => (Msg::StartFailed, Tone::Warn),
                State::Running => (Msg::StartRunning, Tone::Good),
                State::Waiting => (Msg::StartWaiting, Tone::Dim),
                State::Stopped => (Msg::StartStopped, Tone::Dim),
            };
            (self.say(key).into(), tone)
        });
        row.blocks(self.starter_detail(starter))
    }

    /// Enter'ın ne yapacağı ve bunun için ne çalışacağı.
    fn starter_detail(&self, starter: &Starter) -> Vec<Block> {
        let known = content::startup().when_off(&starter.name);
        let what = match (starter.is_service(), starter.on) {
            (true, true) => self.say(Msg::StartServiceOff),
            (true, false) => self.say(Msg::StartServiceOn),
            (false, true) => known.map_or(self.say(Msg::StartWhenOff), |text| {
                text.pick(self.ui_lang().id())
            }),
            (false, false) => self.say(Msg::StartWhenOn),
        };
        let mut blocks = vec![Block::Para(what.into(), Tone::Text)];
        let step = self.startup_step(starter, !starter.on);
        if starter.needs_root() {
            blocks.extend(self.rights_fact(self.rights_for([&step])));
        }
        blocks.extend(step.shown().map(Block::Command));
        blocks.extend(step.writes().map(Block::File));
        if !starter.is_service() && !starter.about.is_empty() {
            blocks.push(self.fact(Msg::StartRuns, &starter.about, Tone::Dim));
        }
        blocks
    }

    pub(super) fn startup_parts_page(&self) -> Page {
        let mut page = Page::new(self.path_of(&PageId::StartupParts), "");
        page.reading = true;
        let names = self.found_startup().map(|found| found.parts.join(", "));
        page.text = vec![
            Block::Title(self.say(Msg::StartParts).into()),
            self.told(Msg::StartPartsWhy),
            Block::Gap,
            Block::Para(names.unwrap_or_default(), Tone::Text),
        ];
        page.row(Row::new(self.say(Msg::WorkToList), Action::Back).verb(Msg::PageKeyGo));
        page
    }

    /// Açılışı değişen servis şu anda çalışıyor mu? Değişiklik ona dokunmaz.
    pub(super) fn what_it_does_now(&self, work: &Work, item: &WorkItem) -> Option<&'static str> {
        if item.state != Done::Done {
            return None;
        }
        let services = &self.found_startup()?.services;
        let service = services.iter().find(|service| service.id == item.id)?;
        let runs = matches!(service.state, Some(State::Running | State::Waiting));
        match work.goal {
            Goal::TurnOff if runs => Some(self.say(Msg::StartStillRuns)),
            Goal::TurnOn if !runs => Some(self.say(Msg::StartNotYet)),
            _ => None,
        }
    }
}

/// Açık olanlar ve kapalılar.
fn apart(starters: &[Starter]) -> (Vec<&Starter>, Vec<&Starter>) {
    starters.iter().partition(|starter| starter.on)
}

/// Mağazadaki uygulamalardan biriyse ne işe yaradığı.
fn what_is(name: &str) -> Option<&'static content::Text> {
    let name = name.to_lowercase();
    let mut apps = content::desktop().apps().iter();
    let app = apps.find(|app| {
        let own = app.name.to_lowercase();
        name.strip_prefix(&own)
            .is_some_and(|rest| !rest.starts_with(char::is_alphanumeric))
    })?;
    Some(&app.about)
}
