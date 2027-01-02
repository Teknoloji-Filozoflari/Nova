//! Arayüz açılmadan sorulanlar: `nova check`, `nova update` ve `nova export`
//! için kurulu uygulamalar.
//!
//! Hepsi arayüzün baktığı yerden bakar; böylece betik ile ekran aynı şeyi
//! söyler. Makinede ve Nova'nın dosyalarında bir şey değiştirmezler.

use super::{state::AppState, App};
use crate::catalog::Catalog;
use crate::config::state::StateFile;
use crate::config::transfer::AppList;
use crate::settings::Verdict;
use serde::Serialize;
use std::thread;
use std::time::Duration;

/// Çıktının biçimi. Alan eklenince değişmez; anlamı değişince artar.
pub const FORMAT: u32 = 1;

/// Arka plandaki işin bitip bitmediğine bakma aralığı.
const TICK: Duration = Duration::from_millis(20);

/// Bakılan makine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Machine {
    pub id: String,
    pub name: String,
}

/// `nova check` sonucu.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CheckReport {
    pub format: u32,
    pub nova: &'static str,
    pub system: Machine,
    /// Hemen bakılması gereken bir şey yok.
    pub ok: bool,
    /// Hemen bakılması gerekenlerin sayısı.
    pub urgent: usize,
    /// Bakılamayanların sayısı; `ok` bunlar için bir şey söylemez.
    pub unknown: usize,
    pub checks: Vec<Check>,
    /// Güvenlik kontrolü sayfasında bilinen hâlden bu yana değişenler. O sayfa
    /// hiç açılmadıysa yoktur.
    pub new: Option<New>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Check {
    pub id: String,
    pub title: String,
    pub status: Status,
    /// Ekranda yazan durum; bakılamadıysa yoktur.
    pub text: Option<String>,
    /// Düzelten işin adı.
    pub fix: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Good,
    /// Yapılabilecek bir şey var, acil değil.
    Open,
    Urgent,
    /// Bakılamadı; çoğunlukla yetki ister.
    Unknown,
}

impl Status {
    /// Betiklerin okuduğu ad.
    pub fn name(self) -> &'static str {
        match self {
            Status::Good => "good",
            Status::Open => "open",
            Status::Urgent => "urgent",
            Status::Unknown => "unknown",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct New {
    /// Bilinen hâlin yazıldığı an, Unix saniyesi.
    pub since: u64,
    pub doors: Vec<String>,
    pub accounts: Vec<String>,
    pub admins: Vec<String>,
}

/// `nova update` sonucu.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct UpdateReport {
    pub format: u32,
    pub nova: &'static str,
    pub system: Machine,
    /// Sistemin paketleri; öğrenilemediyse yoktur.
    pub packages: Option<Packages>,
    /// Makine yeniden başlatılmayı bekliyor.
    pub reboot: bool,
    pub apps: Vec<PendingApp>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Packages {
    pub waiting: usize,
    /// İçlerinden güvenlik güncellemesi olanlar.
    pub security: usize,
    /// Paket listesi eski: sayı az olabilir.
    pub old_list: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PendingApp {
    pub id: String,
    pub name: String,
    /// "1.2 → 1.3" ya da onu kuran yöntem.
    pub note: String,
    pub command: Option<String>,
    /// Yenisi kesin var. Değilse güncellerken anlaşılır.
    pub known: bool,
}

/// Kişinin kataloğu ve ayarlarıyla arayüzsüz uygulama. Okunamayan durum
/// dosyası bakmayı engellemez; uyarısı da döner.
pub fn open() -> Result<(App, Option<String>), String> {
    let catalog = crate::catalog::loader::load_default();
    let catalog = catalog.map_err(|error| format!("araç kataloğu yüklenemedi: {error}"))?;
    let path = crate::config::state::state_path();
    let read = path.map(|path| crate::config::transfer::read_state(&path));
    let (file, warning) = match read {
        Some(Ok((file, _))) => (file, None),
        Some(Err(error)) => (StateFile::default(), Some(error)),
        None => (StateFile::default(), None),
    };
    Ok((without_a_screen(catalog, file), warning))
}

/// Arayüzsüz uygulama. Durum dosyasının yolu verilmez: bakmak bir şey yazmaz.
pub fn without_a_screen(catalog: Catalog, file: StateFile) -> App {
    let state = AppState {
        file,
        ..Default::default()
    };
    let mut app = App::with_state(catalog, state, false);
    app.show_pages();
    app
}

impl App {
    /// Güvenlik kontrolünü çalıştırır. Bu sistemde kontrol yoksa `None`.
    pub fn check_for_script(&mut self) -> Option<CheckReport> {
        if !self.has_checks() {
            return None;
        }
        self.look_to_the_end();
        let checks = self.checks_for_script();
        let count = |status| checks.iter().filter(|check| check.status == status).count();
        let (urgent, unknown) = (count(Status::Urgent), count(Status::Unknown));
        let new = self.news().map(|news| New {
            since: news.since,
            doors: news.doors,
            accounts: news.people,
            admins: news.admins,
        });
        let nothing_new = new.as_ref().is_none_or(|new| {
            new.doors.is_empty() && new.accounts.is_empty() && new.admins.is_empty()
        });
        Some(CheckReport {
            format: FORMAT,
            nova: env!("CARGO_PKG_VERSION"),
            system: self.machine_for_script(),
            ok: urgent == 0 && nothing_new,
            urgent,
            unknown,
            checks,
            new,
        })
    }

    /// Bekleyen güncellemeleri arar; kurmaz. Aranamadıysa `None`.
    pub fn updates_for_script(&mut self) -> Option<UpdateReport> {
        self.updates = None;
        self.look_for_updates();
        self.look_to_the_end();
        while self.update_check_running() {
            thread::sleep(TICK);
            self.poll_store_check();
        }
        let apps = self.updates.as_ref()?;
        let apps = apps.iter().map(|update| update.for_script()).collect();
        let seen = self.seen();
        let packages = seen.and_then(|seen| {
            let updates = seen.updates.as_ref()?;
            Some(Packages {
                waiting: updates.all,
                security: updates.security,
                old_list: seen.old_lists,
            })
        });
        Some(UpdateReport {
            format: FORMAT,
            nova: env!("CARGO_PKG_VERSION"),
            system: self.machine_for_script(),
            packages,
            reboot: seen.is_some_and(|seen| seen.reboot),
            apps,
        })
    }

    /// Kurulu uygulamalar ve sabit sürümler; bakılan her şeyin gelmesini
    /// bekler.
    pub fn apps_for_script(&mut self) -> AppList {
        self.look_for_programs();
        self.look_at_held_once();
        while self.looking_for_programs() || self.looks_at_held() {
            thread::sleep(TICK);
            self.poll_programs();
            self.poll_held();
        }
        self.app_list()
    }

    fn machine_for_script(&self) -> Machine {
        Machine {
            id: self.machine.system.id().into(),
            name: self.machine.name.clone(),
        }
    }

    /// Yavaş okunanlar da gelene kadar bekler.
    fn look_to_the_end(&mut self) {
        self.look_around();
        while self.looking() {
            thread::sleep(TICK);
            self.poll_look();
        }
    }

    fn checks_for_script(&self) -> Vec<Check> {
        let language = self.ui_lang().id();
        let checks = self.checks().map(|task| {
            let state = self.state_to_show(task);
            let status = match state.as_ref().map(|state| state.verdict) {
                Some(Verdict::Good) => Status::Good,
                Some(Verdict::Open) => Status::Open,
                Some(Verdict::Urgent) => Status::Urgent,
                None => Status::Unknown,
            };
            let bad = matches!(status, Status::Open | Status::Urgent);
            let fix = self.fixes(task).next().filter(|_| bad);
            Check {
                id: task.id.clone(),
                title: task.title.pick(language).into(),
                status,
                text: state.and_then(|state| state.text(task, language)),
                fix: fix.map(|fix| fix.title.pick(language).into()),
            }
        });
        checks.collect()
    }
}
