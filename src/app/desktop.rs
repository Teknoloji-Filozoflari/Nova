//! Kurulu masaüstü uygulamaları: arka planda bulunur, işten sonra tazelenir.

use super::work::{Goal, Step};
use super::App;
use crate::desktop::{self, Program};
use crate::i18n::Msg;
use crate::machine::Role;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::sync::Arc;
use std::thread;

/// Son bulunanlar. Windows'ta bakmak saniyeler sürer; ilk gereken sayfada
/// başlar ve yalnızca bir iş bittikten sonra yinelenir.
#[derive(Default)]
pub(super) struct Programs {
    found: Option<Vec<Program>>,
    looking: Option<Receiver<Vec<Program>>>,
    /// Liste her değiştiğinde artar.
    version: usize,
}

impl App {
    /// Bu makinede pencereli uygulama olur mu?
    fn has_a_desktop(&self) -> bool {
        self.own_role() == Role::Desktop && desktop::is_known(self.machine.system)
    }

    /// Bu bilgisayarda bulunanlar; başka bir sisteme bakarken boştur.
    pub(super) fn own_programs(&self) -> &[Program] {
        let found = self.desktop.found.as_deref();
        found
            .filter(|_| !self.is_foreign() && self.has_a_desktop())
            .unwrap_or_default()
    }

    /// Listenin kaçıncı hâli?
    pub(super) fn programs_version(&self) -> usize {
        self.desktop.version
    }

    pub(super) fn looking_for_programs(&self) -> bool {
        self.desktop.looking.is_some()
    }

    /// Makineye en az bir kez bakıldı mı?
    pub(super) fn knows_programs(&self) -> bool {
        self.desktop.found.is_some()
    }

    /// Daha bakılmadıysa arka planda bakar.
    pub(super) fn look_for_programs(&mut self) {
        let known = self.desktop.found.is_some() || self.looking_for_programs();
        if known || !self.has_a_desktop() {
            return;
        }
        let (system, language) = (self.machine.system, self.ui_lang().id());
        let find = Arc::clone(&self.world.desktop);
        let (sender, receiver) = mpsc::channel();
        thread::spawn(move || {
            let _ = sender.send(find(system, language));
        });
        self.desktop.looking = Some(receiver);
    }

    /// İş bitti: daha önce bakıldıysa yenisi getirilir, gelene kadar eskisi
    /// görünür.
    pub(super) fn look_at_programs_again(&mut self) {
        let Some(old) = self.desktop.found.take() else {
            // Süren bakış işten önce başlamıştı.
            if self.desktop.looking.take().is_some() {
                self.look_for_programs();
            }
            return;
        };
        self.desktop.looking = None;
        self.look_for_programs();
        self.desktop.found = Some(old);
    }

    /// Süren bakış bittiyse sonucunu alır; her karede çağrılır.
    pub(super) fn poll_programs(&mut self) {
        let Some(looking) = &self.desktop.looking else {
            return;
        };
        let found = match looking.try_recv() {
            Ok(found) => found,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => Vec::new(),
        };
        self.desktop.looking = None;
        self.change_rows(|app| app.set_programs(found));
    }

    fn set_programs(&mut self, found: Vec<Program>) {
        self.desktop.version += 1;
        self.desktop.found = Some(found);
    }

    /// Uygulama kuruldu ya da kaldırıldı. Kaldırılan, yeni liste gelmeden de
    /// görünmez.
    pub(super) fn desktop_changed(&mut self, goal: Goal, id: &str) {
        if goal != Goal::Remove {
            return;
        }
        if let Some(mut found) = self.desktop.found.take() {
            found.retain(|program| program.id() != id);
            self.set_programs(found);
        }
    }

    /// Web sayfası olan uygulamayı tarayıcıda açar. Açılmazsa adres yine
    /// okunur.
    pub(super) fn visit(&mut self, site: &str) {
        let told = match (self.world.visit)(&format!("https://{site}")) {
            Ok(()) => self.say_with(Msg::DeskVisited, &[("site", site)]),
            Err(why) => format!("{} {why}", self.say(Msg::ErrorPrefix)),
        };
        self.notice(told);
    }

    /// Masaüstü uygulamasının adı ve bu işteki adımları.
    pub(super) fn desktop_job(&self, goal: Goal, id: &str) -> Option<(String, Vec<Step>)> {
        let host = self.shown_host();
        if goal == Goal::Remove {
            let mut programs = self.own_programs().iter();
            let program = programs.find(|program| program.id() == id)?;
            let steps = desktop::removal(program, &host)?;
            return Some((program.name.clone(), steps));
        }
        let app = desktop::app_of(id)?;
        let (_, steps) = desktop::install(app, &host)?;
        Some((app.name.clone(), steps))
    }
}
