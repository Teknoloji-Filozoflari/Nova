//! Yenisi çıkan uygulamalar.
//!
//! Bir programın yenisini onu kuran yöntem bilir: apt'tan kurulana apt,
//! Nova'nın indirdiğine yapanın yayın sayfası bakar. cargo ve pipx önceden
//! söylemez; onlar güncellenirken anlaşılır.

use super::{Action, App, Block, Page, PageId, Row, Tone};
use crate::app::script::PendingApp;
use crate::app::work::{Goal, Step};
use crate::i18n::Msg;
use crate::store::host::OutdatedPackages;
use crate::store::install::InstallFileManifest;
use crate::store::manifest::is_newer;
use crate::store::sync::nova_managed_store_id;
use crate::store::way::{newer, Newer};
use crate::store::StoreEntry;

/// Güncellenebilecek kurulu uygulama.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppUpdate {
    id: String,
    name: String,
    /// "1.2 → 1.3" ya da onu kuran yöntem.
    note: String,
    command: Option<String>,
    /// Yenisi kesin var mı?
    known: bool,
}

impl AppUpdate {
    /// Betiğe verilecek hâli.
    pub(in crate::app) fn for_script(&self) -> PendingApp {
        PendingApp {
            id: self.id.clone(),
            name: self.name.clone(),
            note: self.note.clone(),
            command: self.command.clone(),
            known: self.known,
        }
    }
}

impl App {
    pub(super) fn updates_page(&self) -> Page {
        let updates = self.updates.as_deref().unwrap_or_default();
        let (known, unknown): (Vec<_>, Vec<_>) = updates.iter().partition(|update| update.known);
        let looking = self.update_check_running();
        let subtitle = if looking {
            self.say(Msg::UpdatesLooking).into()
        } else if self.updates.is_none() {
            self.say(Msg::UpdatesFailed).into()
        } else if !known.is_empty() {
            let count = known.len().to_string();
            super::apps::sentence(&self.say_with(Msg::AppsUpdates, &[("n", &count)]))
        } else if !unknown.is_empty() {
            self.say(Msg::UpdatesMaybe).into()
        } else {
            self.say(Msg::UpdatesNone).into()
        };
        let title = self.say(Msg::UpdatesTitle);
        let mut page = Page::new(self.path_of(&PageId::Updates), title).subtitle(subtitle);
        if updates.len() > 1 {
            let ids = updates.iter().map(|update| update.id.clone()).collect();
            page.row(
                Row::new(self.say(Msg::AppsUpdateAll), update_action(ids))
                    .note(self.say(Msg::StoreSetInstallNote)),
            );
        }
        for (heading, updates) in [(Msg::UpdatesKnown, known), (Msg::UpdatesUnknown, unknown)] {
            if !updates.is_empty() {
                page.heading(self.say(heading));
            }
            for update in updates {
                let detail = update.command.clone().map(Block::Command);
                page.row(
                    Row::new(update.name.as_str(), update_action(vec![update.id.clone()]))
                        .note(update.note.as_str())
                        .blocks(detail.into_iter().collect()),
                );
            }
        }
        if !looking {
            if !updates.is_empty() {
                page.heading(self.say(Msg::AppsCare));
            }
            page.row(
                Row::new(self.say(Msg::UpdatesLook), Action::LookForUpdates)
                    .note(self.say(Msg::UpdatesLookNote))
                    .verb(Msg::PageKeyLook),
            );
        }
        page
    }

    /// Uygulamalarım sayfasındaki satır.
    pub(super) fn updates_row(&self) -> Row {
        let known = |updates: &[AppUpdate]| updates.iter().filter(|update| update.known).count();
        let (note, tone) = match self.updates.as_deref() {
            _ if self.update_check_running() => {
                (self.say(Msg::AppsUpdatesLooking).into(), Tone::Dim)
            }
            None => (self.say(Msg::AppsUpdatesLook).into(), Tone::Dim),
            Some([]) => (self.say(Msg::AppsNoUpdates).into(), Tone::Dim),
            Some(updates) => match known(updates) {
                0 => (self.say(Msg::UpdatesNoneKnown).into(), Tone::Dim),
                count => {
                    let count = count.to_string();
                    let note = self.say_with(Msg::AppsUpdates, &[("n", &count)]);
                    (note, Tone::Warn)
                }
            },
        };
        Row::new(self.say(Msg::UpdatesTitle), Action::Open(PageId::Updates))
            .note(note)
            .tone(tone)
            .detail(self.say(Msg::AppsUpdateDetail))
    }

    /// Yenisi çıkanları arka planda arar.
    pub(in crate::app) fn look_for_updates(&mut self) {
        if !self.update_check_running() {
            self.check_store_updates();
            // Eski ekranın ayrıntılı iletisi yerine sayfa durumu yazar.
            self.status_message.clear();
        }
    }

    /// Denetimin sonucunu kurulu uygulamalara göre listeye çevirir.
    pub(crate) fn show_updates(&mut self, outdated: &OutdatedPackages) {
        let mut updates: Vec<AppUpdate> = self
            .my_apps()
            .iter()
            .filter_map(|app| self.update_of(app.store?, outdated))
            .collect();
        updates.sort_by_key(|update| !update.known);
        self.updates = Some(updates);
    }

    /// Kaldırılan ya da yenilenen uygulama listeden düşer.
    pub(in crate::app) fn forget_update(&mut self, id: &str) {
        if let Some(updates) = &mut self.updates {
            updates.retain(|update| update.id != id);
        }
    }

    /// Uygulamayı Nova mı indirip açtı?
    pub(in crate::app) fn is_ours(&self, entry: &StoreEntry) -> bool {
        (self.world.find)(&entry.executable)
            .and_then(|program| nova_managed_store_id(&program))
            .is_some_and(|id| id == entry.id)
    }

    fn update_of(&self, entry: &StoreEntry, outdated: &OutdatedPackages) -> Option<AppUpdate> {
        let (note, known) = if self.is_ours(entry) {
            let now = InstallFileManifest::load(&entry.id).map(|manifest| manifest.version);
            match self.store_update_for(&entry.id) {
                Some(release) => {
                    let now = now.unwrap_or_default();
                    if !is_newer(&release.version, &now) {
                        return None;
                    }
                    (format!("{now} → {}", release.version), true)
                }
                // Yayın sayfası yanıt vermedi.
                None if self.store_check_errors.contains_key(&entry.id) => {
                    (now.unwrap_or_default(), false)
                }
                // Kendini yenileyen uygulama; Nova yeniden indirmez.
                None => return None,
            }
        } else {
            let program = (self.world.find)(&entry.executable)?;
            match newer(entry, &self.install_host, &program, outdated)? {
                (_, Newer::No) => return None,
                (method, newer) => (method.short_label().into(), newer == Newer::Yes),
            }
        };
        let steps = self.work_steps(Goal::Update, entry);
        Some(AppUpdate {
            id: entry.id.clone(),
            name: entry.name.clone(),
            note,
            command: steps.iter().rev().find_map(Step::shown),
            known,
        })
    }
}

fn update_action(ids: Vec<String>) -> Action {
    Action::Open(PageId::Confirm {
        goal: Goal::Update,
        ids,
    })
}
