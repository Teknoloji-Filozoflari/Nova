//! Makineyle birlikte başlayanlar: arka planda bakılır, seçilen açılır ya da
//! kapatılır.

use super::pages::Action;
use super::work::{reason, Goal, Problem, Step};
use super::App;
use crate::config::state::Deed;
use crate::i18n::Msg;
use crate::machine::System;
use crate::startup::{is_known, Starter, Startup};
use crate::store::step::Order;
use std::sync::atomic::AtomicBool;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::sync::Arc;
use std::thread;

/// Son bulunanlar. Yenisi gelene kadar eskisi görünür.
#[derive(Default)]
pub(super) struct Found {
    found: Option<Startup>,
    looking: Option<Receiver<Startup>>,
    /// Hangi dilin adlarıyla bakıldı?
    language: &'static str,
}

impl App {
    /// Bu makinede açılışta başlayanlar görülebilir mi?
    pub(super) fn has_startup(&self) -> bool {
        !self.is_foreign() && is_known(self.machine.system)
    }

    pub(super) fn found_startup(&self) -> Option<&Startup> {
        self.startup.found.as_ref()
    }

    pub(super) fn looking_at_startup(&self) -> bool {
        self.startup.looking.is_some()
    }

    fn starter(&self, id: &str) -> Option<&Starter> {
        let found = self.found_startup()?;
        let mut all = found.programs.iter().chain(&found.services);
        all.find(|starter| starter.id == id)
    }

    /// Arka planda yeniden bakar. Süren bakış değişiklikten önce başlamış
    /// olabilir; beklenmez.
    pub(super) fn look_at_startup(&mut self) {
        if !self.has_startup() {
            return;
        }
        let (system, language) = (self.machine.system, self.ui_lang().id());
        if self.startup.language != language {
            self.startup.found = None;
        }
        let find = Arc::clone(&self.world.startup);
        let (sender, receiver) = mpsc::channel();
        thread::spawn(move || {
            let _ = sender.send(find(system, language));
        });
        self.startup.looking = Some(receiver);
        self.startup.language = language;
    }

    /// İş bitti: daha önce bakıldıysa yenisi getirilir.
    pub(super) fn look_at_startup_again(&mut self) {
        if self.startup.found.is_some() || self.looking_at_startup() {
            self.look_at_startup();
        }
    }

    /// Süren bakış bittiyse sonucunu alır; her karede çağrılır.
    pub(super) fn poll_startup(&mut self) {
        let Some(looking) = &self.startup.looking else {
            return;
        };
        let found = match looking.try_recv() {
            Ok(found) => found,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => Startup::default(),
        };
        self.startup.looking = None;
        self.saw_startup(found);
    }

    /// Bulunanları sayfaya geçirir.
    pub fn saw_startup(&mut self, found: Startup) {
        self.change_rows(|app| app.startup.found = Some(found));
    }

    /// Yeni bakış gelene kadar listede son hâli görünür.
    pub(super) fn starter_changed(&mut self, id: &str, on: bool) {
        let Some(found) = &mut self.startup.found else {
            return;
        };
        let all = found.programs.iter_mut().chain(&mut found.services);
        for starter in all.filter(|starter| starter.id == id) {
            starter.on = on;
        }
    }

    /// Açma ya da kapama işinin adı ve adımı.
    pub(super) fn startup_job(&self, goal: Goal, id: &str) -> Option<(String, Vec<Step>)> {
        let starter = self.starter(id)?;
        let step = self.startup_step(starter, goal == Goal::TurnOn);
        Some((starter.name.clone(), vec![step]))
    }

    pub(super) fn startup_step(&self, starter: &Starter, on: bool) -> Step {
        let host = &self.install_host;
        starter.step(on, host.sudo && !host.root)
    }

    /// Kapalıysa açar, açıksa kapatır. Yetki istemeyen değişiklik bir anda
    /// biter; onun için sayfadan çıkılmaz.
    pub(super) fn switch_starter(&mut self, id: &str) {
        let Some(starter) = self.starter(id) else {
            return;
        };
        let on = !starter.on;
        if starter.needs_root() {
            let goal = if on { Goal::TurnOn } else { Goal::TurnOff };
            return self.start_work(goal, &[id.to_string()]);
        }
        let (name, step) = (starter.name.clone(), self.startup_step(starter, on));
        let named = [("name", name.as_str())];
        match self.run_now(&step) {
            Ok(()) => {
                let done = if on { Msg::StartIsOn } else { Msg::StartIsOff };
                self.notice(format!("✓ {}.", self.say_with(done, &named)));
                let row = Action::Switch(id.into());
                self.starter_changed(id, on);
                let deed = if on { Deed::TurnedOn } else { Deed::TurnedOff };
                self.write_change(deed, id, &name, None, false);
                self.select_row(|other| other.action == row);
            }
            Err(why) => {
                let sign = self.say(Msg::ErrorPrefix);
                let what = self.say_with(Msg::StartNotChanged, &named);
                self.notice(format!("{sign} {what}. {why}"));
            }
        }
        self.look_at_startup();
    }

    /// Bir anda biten adımı hemen yapar; olmazsa nedenini söyler.
    fn run_now(&self, step: &Step) -> Result<(), String> {
        let mut log = Vec::new();
        let run = Arc::clone(&self.world.run);
        let done = run(
            step,
            &mut |line| log.push(line.to_string()),
            &AtomicBool::new(false),
        );
        done.map(|_| ()).map_err(|problem| {
            let code = match problem {
                Problem::Exit(Some(code)) => code.to_string(),
                _ => "?".into(),
            };
            match (&problem, reason(&problem, &log)) {
                (Problem::Other(why), Msg::WhyUnknown) => why.clone(),
                (_, why) => self.say_with(why, &[("code", &code)]),
            }
        })
    }

    /// Sistemin kendi açılış ayarlarını açan komut.
    pub(super) fn startup_settings(&self) -> Option<&'static [&'static str]> {
        match self.machine.system {
            System::Windows => Some(&[
                "rundll32",
                "url.dll,FileProtocolHandler",
                "ms-settings:startupapps",
            ]),
            System::MacOs => Some(&[
                "open",
                "x-apple.systempreferences:com.apple.LoginItems-Settings.extension",
            ]),
            _ => None,
        }
    }

    pub(super) fn open_startup_settings(&mut self) {
        let Some(words) = self.startup_settings() else {
            return;
        };
        let step = Step::Order(Order {
            argv: words.iter().map(|word| word.to_string()).collect(),
            ..Order::default()
        });
        let told = match self.run_now(&step) {
            Ok(()) => self.say(Msg::StartOpened).into(),
            Err(why) => format!("{} {why}", self.say(Msg::ErrorPrefix)),
        };
        self.notice(told);
    }
}
