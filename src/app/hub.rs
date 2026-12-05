//! Hızlı erişim (favoriler + geçmiş) ve güncelleme merkezi.
//!
//! İki küçük, birbirinden bağımsız panel:
//!
//! * **Favoriler ve geçmiş** (`R`): favori araçlar, favori komutlar ve son
//!   başlatılan araçlar tek listede; `Enter` aracı başlatır ya da komut
//!   kartını açar.
//! * **Güncelleme merkezi** (`v`): kurulu Mağaza uygulamalarından yeni sürümü
//!   ya da paket yöneticisi güncellemesi olanlar; `Enter` onay modalını açar
//!   (komut her zaman gösterilir, onaysız hiçbir şey çalışmaz).

use super::{modal, App};
use crate::store::manifest;

/// Favoriler ve geçmiş panelindeki tek satır.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QuickItem {
    /// Favori (yıldızlı) kurulu araç.
    FavoriteTool { id: String, name: String },
    /// Komut Rehberi favorisi.
    FavoriteCommand { id: String, name: String },
    /// Son başlatılan araç (favori değil).
    Recent { id: String, name: String, at: u64 },
}

impl QuickItem {
    /// Görünen ad.
    pub fn name(&self) -> &str {
        match self {
            Self::FavoriteTool { name, .. }
            | Self::FavoriteCommand { name, .. }
            | Self::Recent { name, .. } => name,
        }
    }
}

/// Güncelleme merkezindeki tek satır.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateItem {
    /// Mağaza kimliği.
    pub id: String,
    /// Görünen ad.
    pub name: String,
    /// Kurulu / katalog sürümü (bilinmiyorsa boş).
    pub from: String,
    /// Yeni sürüm ya da paket yöneticisi ipucu.
    pub to: String,
    /// Paket yöneticisi yolu mu (değilse arşiv / GitHub Releases).
    pub via_pm: bool,
    /// Onayda gösterilecek komut / kaynak.
    pub command: String,
}

/// Geçmiş bölümünde en fazla kaç araç gösterilir.
const RECENT_MAX: usize = 8;

impl App {
    /// Favoriler ve geçmiş paneli satırları: favori araçlar, favori komutlar,
    /// sonra favori olmayan son kullanılan araçlar.
    pub fn quick_access_items(&self) -> Vec<QuickItem> {
        use crate::detection::InstalledStatus;
        let mut items = Vec::new();
        let mut seen = std::collections::BTreeSet::new();
        for e in self.catalog.favorites() {
            if self.hidden.contains(&e.id) || e.status != InstalledStatus::Installed {
                continue;
            }
            seen.insert(e.id.clone());
            items.push(QuickItem::FavoriteTool {
                id: e.id.clone(),
                name: e.name.clone(),
            });
        }
        for id in &self.state.file.command_favorites {
            if let Some(c) = self.commands_bank.find_by_id_or_name(id) {
                items.push(QuickItem::FavoriteCommand {
                    id: c.id.clone(),
                    name: c.name.clone(),
                });
            }
        }
        let mut recents = 0;
        for r in &self.state.file.recents {
            if recents >= RECENT_MAX || seen.contains(&r.id) || self.hidden.contains(&r.id) {
                continue;
            }
            let Some(e) = self.catalog.get_by_id(&r.id) else {
                continue;
            };
            seen.insert(r.id.clone());
            recents += 1;
            items.push(QuickItem::Recent {
                id: r.id.clone(),
                name: e.name.clone(),
                at: r.at,
            });
        }
        items
    }

    /// `R`: favoriler ve geçmiş panelini açar.
    pub fn open_quick_access(&mut self) {
        self.quick_access_index = 0;
        self.modal = modal::Modal::History;
    }

    /// Paneldeki seçili satırı uygular: araç başlatılır, komut kartı açılır.
    pub(super) fn activate_quick_access(&mut self) {
        let items = self.quick_access_items();
        let Some(item) = items
            .get(self.quick_access_index.min(items.len().saturating_sub(1)))
            .cloned()
        else {
            return;
        };
        self.modal = modal::Modal::None;
        match item {
            QuickItem::FavoriteTool { id, .. } | QuickItem::Recent { id, .. } => {
                if let Some(entry) = self.catalog.get_by_id(&id).cloned() {
                    self.open_tool_in_launcher(&id);
                    self.launch_catalog_entry(entry);
                }
            }
            QuickItem::FavoriteCommand { id, .. } => {
                self.open_command_card(&id);
            }
        }
    }

    /// Güncelleme merkezi satırları (kurulu + bekleyen güncellemesi olan).
    pub fn update_center_items(&self) -> Vec<UpdateItem> {
        use crate::detection::InstalledStatus;
        let mut items = Vec::new();
        for e in self.store.entries() {
            if self.store_status(&e.id) != InstalledStatus::Installed {
                continue;
            }
            let from = e.version.clone().unwrap_or_default();
            if let Some(release) = self.store_update_for(&e.id) {
                if manifest::is_newer(&release.version, &from) {
                    items.push(UpdateItem {
                        id: e.id.clone(),
                        name: e.name.clone(),
                        from,
                        to: release.version.clone(),
                        via_pm: false,
                        command: release.download_url.clone(),
                    });
                    continue;
                }
            }
            if let Some(pm) = self.store_pm_update_for(&e.id) {
                items.push(UpdateItem {
                    id: e.id.clone(),
                    name: e.name.clone(),
                    from,
                    to: pm.method.short_label().to_string(),
                    via_pm: true,
                    command: pm.rendered(),
                });
            }
        }
        items.sort_by_key(|i| i.name.to_lowercase());
        items
    }

    /// Güncelleme denetimi sürüyor mu?
    pub fn update_check_running(&self) -> bool {
        self.store_check_job.is_some()
    }

    /// Hiç denetim yapılmadı mı (sonuç tabloları boş ve iş yok)?
    pub fn update_check_never_ran(&self) -> bool {
        self.store_updates.is_empty()
            && self.store_pm_updates.is_empty()
            && self.store_check_errors.is_empty()
            && !self.update_check_ran
    }

    /// `v`: güncelleme merkezini açar; ilk açılışta denetimi başlatır.
    pub fn open_update_center(&mut self) {
        if self.update_check_never_ran() && !self.update_check_running() {
            self.check_store_updates();
        }
        self.modal = modal::Modal::Updates { index: 0 };
    }

    /// Seçili satır için onay modalı (komut gösterilir).
    pub(super) fn confirm_update_center_item(&mut self, index: usize) {
        let items = self.update_center_items();
        let Some(item) = items.get(index.min(items.len().saturating_sub(1))) else {
            self.modal = modal::Modal::None;
            return;
        };
        let question = if item.via_pm {
            format!(
                "'{}' paket yöneticisiyle güncellensin mi? ({})\nKomut: {}\nEnter onaylar, Esc vazgeçer.",
                item.name, item.to, item.command
            )
        } else {
            format!(
                "'{}' {} → {} güncellensin mi?\nKaynak: {}\nEnter onaylar, Esc vazgeçer.",
                item.name,
                if item.from.is_empty() {
                    "?"
                } else {
                    &item.from
                },
                item.to,
                item.command
            )
        };
        let version = if item.via_pm {
            self.store_pm_update_for(&item.id)
                .map(|p| format!("pm:{}", p.hint))
                .unwrap_or_default()
        } else {
            item.to.clone()
        };
        self.modal = modal::Modal::Confirm {
            question,
            action: modal::ConfirmAction::UpdateStoreApp {
                id: item.id.clone(),
                name: item.name.clone(),
                version,
            },
        };
    }
}
