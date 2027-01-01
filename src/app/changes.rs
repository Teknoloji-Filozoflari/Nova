//! Nova'nın bu makinede yaptıklarını durum dosyasına yazar.

use super::work::{nothing_newer, Goal, State, WorkItem};
use super::{now_secs, App};
use crate::config::state::{Change, Deed};
use crate::content::settings::Ask;

impl App {
    /// Biten işi yazar. Hiçbir şeyi değiştirmemiş iş yazılmaz.
    pub(super) fn remember_change(&mut self, at: usize) {
        let Some(work) = &self.work else {
            return;
        };
        let item = &work.items[at];
        let deed = match work.goal {
            Goal::Install => Deed::Installed,
            Goal::Update => Deed::Updated,
            Goal::Remove => Deed::Removed,
            Goal::Apply => Deed::Applied,
            Goal::Undo => Deed::Undone,
            Goal::TurnOn => Deed::TurnedOn,
            Goal::TurnOff => Deed::TurnedOff,
            Goal::Hold => Deed::Held,
            Goal::Free => Deed::Freed,
            Goal::Look => return,
        };
        let done = item.state == State::Done;
        let same = work.goal == Goal::Update && nothing_newer(&item.log);
        if same || !(done || work.goal.is_setting() && is_left_half(item)) {
            return;
        }
        // Anahtar, makinelerin adresi ve bildirimin konusu listede durmaz.
        let answer = work.about.as_ref().and_then(|about| about.answer.as_ref());
        let answer =
            answer.filter(|(ask, _)| !matches!(ask, Ask::Key | Ask::Away | Ask::Phone | Ask::Host));
        let answer = answer.map(|(_, answer)| answer.clone());
        let (id, name) = (item.id.clone(), item.name.clone());
        self.write_change(deed, &id, &name, answer, !done);
    }

    pub(super) fn write_change(
        &mut self,
        deed: Deed,
        id: &str,
        name: &str,
        answer: Option<String>,
        partly: bool,
    ) {
        self.state.file.remember_change(Change {
            deed,
            id: id.into(),
            name: name.into(),
            answer,
            at: now_secs(),
            partly,
        });
        if self.persist_state().is_err() {
            self.report_unsaved();
        }
    }

    /// Eski görünümden kurulan ya da kaldırılan uygulama.
    pub(super) fn remember_outcome(&mut self, deed: Deed, id: &str) {
        let entry = self.store.get_by_id(id);
        let name = entry.map_or(id, |entry| &entry.name).to_string();
        self.write_change(deed, id, &name, None, false);
    }
}

/// Bir adımı olmuş ama sonu gelmemiş, olanı da geri alınmamış iş.
fn is_left_half(item: &WorkItem) -> bool {
    let done = |steps: &[(super::work::Step, State)]| {
        let done = steps.iter().filter(|(_, state)| *state == State::Done);
        done.count()
    };
    let taken_back = !item.undo.is_empty() && done(&item.undo) == item.undo.len();
    done(&item.steps) > 0 && !taken_back
}
