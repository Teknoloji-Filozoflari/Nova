//! Sürümü sabitlenen uygulamalar: sayfası açılınca arka planda sorulur.

use super::pages::{Block, Tone};
use super::work::{Goal, Step};
use super::App;
use crate::i18n::Msg;
use crate::store::held::{hold_commands, Held};
use crate::store::way::package_of;
use crate::store::{InstallMethod, StoreEntry};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::sync::Arc;
use std::thread;

/// Son bulunanlar. Yenisi gelene kadar eskisi görünür.
#[derive(Default)]
pub(super) struct Look {
    found: Option<Held>,
    looking: Option<Receiver<Held>>,
}

impl App {
    /// Uygulamanın paketi ve sabitlenebiliyorsa onu kuran yöntem.
    fn held_package(&self, entry: &StoreEntry) -> Option<(InstallMethod, String)> {
        if self.is_foreign() || self.is_ours(entry) {
            return None;
        }
        let program = (self.world.find)(&entry.executable)?;
        let (method, package) = package_of(entry, &self.install_host, &program)?;
        hold_commands(method, &package, true, false)?;
        Some((method, package))
    }

    /// Sürümü sabit mi? Sabitlenemeyen ya da daha sorulmayan uygulamada
    /// yanıt yoktur.
    pub(super) fn is_held(&self, entry: &StoreEntry) -> Option<bool> {
        let held = self.held.found.as_ref()?;
        let (method, package) = self.held_package(entry)?;
        held.has(method, &package)
    }

    pub(super) fn hold_steps(&self, goal: Goal, entry: &StoreEntry) -> Vec<Step> {
        let Some((method, package)) = self.held_package(entry) else {
            return Vec::new();
        };
        let found = self.held.found.as_ref();
        let needs_plugin = found.is_some_and(|held| held.needs_plugin);
        let steps = hold_commands(method, &package, goal == Goal::Hold, needs_plugin);
        let steps = self.install_host.ready(steps.unwrap_or_default());
        steps.into_iter().map(Step::Run).collect()
    }

    /// Onay sorusunun altındaki açıklama.
    pub(super) fn hold_text(&self, goal: Goal, ids: &[String]) -> Vec<Block> {
        if goal != Goal::Hold {
            return Vec::new();
        }
        let mut entries = ids.iter().filter_map(|id| self.store.get_by_id(id));
        let by_winget = entries.any(|entry| {
            let package = self.held_package(entry);
            package.is_some_and(|(method, _)| method == InstallMethod::Winget)
        });
        let itself = by_winget.then_some(Msg::ConfirmHoldSelf);
        let texts = [Msg::ConfirmHoldText].into_iter().chain(itself);
        texts
            .map(|text| Block::Para(self.say(text).into(), Tone::Text))
            .collect()
    }

    /// Uygulamanın sayfası açıldı: paketi sabitlenebiliyorsa sorar.
    pub(super) fn look_at_held(&mut self, id: &str) {
        let entry = self.store.get_by_id(id);
        if entry.is_some_and(|entry| self.held_package(entry).is_some()) {
            self.ask_held();
        }
    }

    /// Daha sorulmadıysa bütün paketler için sorar.
    pub(super) fn look_at_held_once(&mut self) {
        if self.held.found.is_none() && self.held.looking.is_none() {
            self.ask_held();
        }
    }

    fn ask_held(&mut self) {
        let find = Arc::clone(&self.world.held);
        let tools = self.install_host.tools;
        let (sender, receiver) = mpsc::channel();
        thread::spawn(move || {
            let _ = sender.send(find(&tools));
        });
        self.held.looking = Some(receiver);
    }

    /// İş bitti: daha önce sorulduysa yeniden sorulur.
    pub(super) fn look_at_held_again(&mut self) {
        if self.held.found.is_some() || self.held.looking.is_some() {
            self.ask_held();
        }
    }

    /// Süren bakış bittiyse sonucunu alır; her karede çağrılır.
    pub(super) fn poll_held(&mut self) {
        let Some(looking) = &self.held.looking else {
            return;
        };
        let found = match looking.try_recv() {
            Ok(found) => found,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => Held::default(),
        };
        self.held.looking = None;
        self.change_rows(|app| app.held.found = Some(found));
    }

    pub(super) fn looks_at_held(&self) -> bool {
        self.held.looking.is_some()
    }

    /// Komut bitti; yeni bakış gelene kadar son hâli görünür.
    pub(super) fn held_changed(&mut self, goal: Goal, id: &str) {
        let entry = self.store.get_by_id(id);
        let package = entry.and_then(|entry| self.held_package(entry));
        let Some((method, package)) = package else {
            return;
        };
        let hold = goal == Goal::Hold;
        if let Some(found) = &mut self.held.found {
            found.change(method, &package, hold);
        }
        if hold {
            self.forget_update(id);
        }
    }
}
