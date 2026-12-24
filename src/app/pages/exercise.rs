//! Bir komutun alıştırması: görev, yapılanın sonucu, ipucu ve cevap.

use super::topic::rich;
use super::{Action, App, Block, Page, PageId, Row, Tone, View};
use crate::app::modal::{Modal, PracticeSession};
use crate::commands::practice;
use crate::i18n::Msg;

/// Alıştırma sayfasında yapılabilenler.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Deed {
    /// Deneme klasöründe komut satırı aç.
    Shell,
    Hint,
    Answer,
    /// Deneme klasörünü ilk hâline döndür.
    Reset,
    Next,
}

/// Açık alıştırma. Bırakılınca deneme klasörü silinir.
#[derive(Debug)]
pub struct Exercise {
    pub session: PracticeSession,
}

impl Drop for Exercise {
    fn drop(&mut self) {
        practice::remove_sandbox(&self.session.sandbox);
    }
}

impl App {
    pub(super) fn exercise_page(&self, id: &str) -> Page {
        let open = self.practice.as_ref().map(|exercise| &exercise.session);
        let Some((session, command)) = open
            .filter(|session| session.command_id == id)
            .and_then(|session| Some((session, self.practice_command(session)?)))
        else {
            return Page::default();
        };
        let Some(exercise) = command.practice.get(session.index) else {
            return Page::default();
        };
        let language = self.ui_lang().id();
        let mut page = Page::new(self.path_of(&PageId::Exercise(id.into())), "");
        page.reading = true;
        page.progress = Some((session.passed.len(), command.practice.len()));
        page.text = vec![
            Block::Title(self.say_with(Msg::ExerciseTitle, &[("name", &command.name)])),
            rich(exercise.task.pick(language)),
        ];
        let result = match session.result {
            Some(true) => Some((Msg::ExerciseRight, Tone::Good)),
            Some(false) => Some((Msg::ExerciseWrong, Tone::Warn)),
            None => None,
        };
        if let Some((key, tone)) = result {
            page.text.push(Block::Gap);
            page.text.push(Block::Para(self.say(key).into(), tone));
        }
        let hint = exercise.hint.pick(language);
        if session.show_hint || session.show_solution {
            page.text.push(Block::Gap);
        }
        if session.show_hint {
            page.text
                .push(self.fact(Msg::ExerciseHintLabel, hint, Tone::Text));
        }
        if session.show_solution {
            let answer = &exercise.solution;
            page.text
                .push(self.fact(Msg::ExerciseAnswerLabel, answer, Tone::Code));
        }

        let solved = session.result == Some(true);
        let more = command.practice.len() > 1;
        let next = Row::new(self.say(Msg::ExerciseNext), Action::Exercise(Deed::Next));
        if solved && session.passed.len() < command.practice.len() {
            page.row(next.clone());
        } else if solved {
            let list = match self.nav.previous() {
                Some(PageId::Practice) => Action::Back,
                _ => Action::Open(PageId::Practice),
            };
            page.row(Row::new(self.say(Msg::ExerciseOther), list));
        }
        let start = match session.result {
            None => Msg::ExerciseStart,
            Some(_) => Msg::ExerciseAgain,
        };
        page.row(
            Row::new(self.say(start), Action::Exercise(Deed::Shell))
                .note(self.say(Msg::ExerciseStartNote))
                .verb(Msg::PageKeyTry),
        );
        if !hint.is_empty() && !session.show_hint && !solved {
            page.row(
                Row::new(self.say(Msg::ExerciseHint), Action::Exercise(Deed::Hint))
                    .verb(Msg::PageKeyShow),
            );
        }
        if !session.show_solution {
            page.row(
                Row::new(
                    self.say(Msg::ExerciseAnswer),
                    Action::Exercise(Deed::Answer),
                )
                .verb(Msg::PageKeyShow),
            );
        }
        if session.result.is_some() {
            page.row(
                Row::new(self.say(Msg::ExerciseReset), Action::Exercise(Deed::Reset))
                    .verb(Msg::PageKeyChange),
            );
        }
        if more && !solved {
            page.row(next);
        }
        page
    }

    /// Alıştırmayı yeni bir deneme klasöründe açar.
    pub(super) fn start_exercise(&mut self, id: &str) {
        if let Some(session) = self.new_practice(id) {
            self.practice = Some(Exercise { session });
            self.nav.open(PageId::Exercise(id.into()));
        }
    }

    pub(super) fn do_exercise(&mut self, deed: Deed) {
        let Some(mut session) = self.practice.as_ref().map(|open| open.session.clone()) else {
            return;
        };
        match deed {
            Deed::Shell => {
                self.pending_practice_shell = Some(session);
                return;
            }
            Deed::Hint => session.show_hint = true,
            Deed::Answer => session.show_solution = true,
            Deed::Reset => session.result = None,
            Deed::Next => {
                let count = self
                    .practice_command(&session)
                    .map_or(1, |command| command.practice.len());
                let after = |step| (session.index + step) % count;
                session.index = (1..count)
                    .map(after)
                    .find(|index| !session.passed.contains(index))
                    .unwrap_or_else(|| after(1));
                session.show_hint = false;
                session.show_solution = false;
                session.result = None;
            }
        }
        if matches!(deed, Deed::Reset | Deed::Next) {
            if let Err(error) = practice::reset_sandbox(&session.sandbox) {
                let why = error.to_string();
                let text = self.say_with(Msg::CmdPracticeFailed, &[("why", &why)]);
                self.report(&text);
            }
        }
        self.show_exercise(session);
    }

    /// Komut satırı kapandı: yapılanı denetler ve alıştırmaya döner.
    pub(in crate::app) fn back_from_practice(&mut self, mut session: PracticeSession) {
        self.practice_check(&mut session);
        match self.view {
            View::Pages => self.show_exercise(session),
            View::Classic => self.modal = Modal::Practice(Box::new(session)),
        }
    }

    /// Alıştırma sayfasını yeni durumuyla, ilk satırı seçili gösterir.
    fn show_exercise(&mut self, session: PracticeSession) {
        let page = PageId::Exercise(session.command_id.clone());
        if let Some(open) = &mut self.practice {
            open.session = session;
        }
        self.nav.restart(&page, (self.now)());
    }

    /// Sayfası kapanan alıştırmayı bitirir; yerine başkası açılmış olanın
    /// sayfasını da geçer.
    pub(super) fn leave_exercise(&mut self) {
        let open = self
            .practice
            .as_ref()
            .map(|open| PageId::Exercise(open.session.command_id.clone()));
        while !self.nav.searching()
            && matches!(self.nav.current(), PageId::Exercise(_))
            && Some(self.nav.current()) != open.as_ref()
        {
            self.nav.back();
        }
        if open.is_some_and(|page| !self.nav.has(&page)) {
            self.practice = None;
        }
    }
}
