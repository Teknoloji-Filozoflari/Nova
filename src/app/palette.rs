//! Komut paleti (`:` veya `Ctrl+P`): kurulu araçlar, Mağaza kayıtları, banka
//! komutları ve Nova eylemleri tek aramada.
//!
//! Sıralama `crate::search` ile Araçlarım ve Mağaza aramasıyla aynıdır;
//! aynı alaka düzeyinde önce eylemler, sonra araçlar, komutlar ve Mağaza
//! gelir. Enter bir aracı veya kaydı **başlatmaz**, yalnızca onun sekmesine
//! gidip seçer; başlatmak için bir Enter daha gerekir. Eylemler ise doğrudan
//! çalışır (ör. güncelleme merkezini açar), tıpkı kısayol tuşları gibi.

use super::*;
use crate::i18n::Msg;
use crate::search::{Fields, Query, Relevance};

/// Palette en fazla bu kadar sonuç gösterir; daha fazlası için sorgu
/// daraltılır.
pub const PALETTE_LIMIT: usize = 50;

/// Sonucun türü; aynı alaka düzeyinde sıralamayı belirler.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum PaletteKind {
    /// Nova eylemi (sekme, pencere, denetim).
    Action,
    /// Kurulu araç (Araçlarım).
    Tool,
    /// Komut Rehberi banka komutu.
    Command,
    /// Mağaza kaydı.
    Store,
}

/// Palette'ten çalıştırılabilen Nova eylemleri.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaletteAction {
    /// Araçlarım sekmesi.
    ToolsTab,
    /// Komut Rehberi sekmesi (`G`).
    CommandsTab,
    /// Mağaza sekmesi (`M`).
    StoreTab,
    /// Ayarlar sekmesi (`S`).
    SettingsTab,
    /// Güncelleme merkezi (`V`).
    UpdateCenter,
    /// Nova güncelleme denetimi (`U`).
    NovaUpdateCheck,
    /// Yeni özel araç formu (`N`).
    NewTool,
    /// Proje dizinleri (`P`).
    Projects,
    /// Favoriler ve geçmiş (`R`).
    QuickAccess,
    /// Dosya seçici (`O`).
    FilePicker,
    /// Varsayılan AI aracı (`A`).
    DefaultAi,
    /// Yardım (`?`).
    Help,
}

impl PaletteAction {
    /// Palette'teki sıra.
    pub const ALL: [PaletteAction; 12] = [
        PaletteAction::ToolsTab,
        PaletteAction::CommandsTab,
        PaletteAction::StoreTab,
        PaletteAction::SettingsTab,
        PaletteAction::UpdateCenter,
        PaletteAction::NovaUpdateCheck,
        PaletteAction::NewTool,
        PaletteAction::Projects,
        PaletteAction::QuickAccess,
        PaletteAction::FilePicker,
        PaletteAction::DefaultAi,
        PaletteAction::Help,
    ];

    fn label(self, lang: crate::i18n::Language) -> &'static str {
        lang.t(match self {
            PaletteAction::ToolsTab => Msg::Tools,
            PaletteAction::CommandsTab => Msg::HelpCommandsTab,
            PaletteAction::StoreTab => Msg::Store,
            PaletteAction::SettingsTab => Msg::HelpSettings,
            PaletteAction::UpdateCenter => Msg::HelpUpdates,
            PaletteAction::NovaUpdateCheck => Msg::HelpUpdateCheck,
            PaletteAction::NewTool => Msg::HelpNewTool,
            PaletteAction::Projects => Msg::HelpProjects,
            PaletteAction::QuickAccess => Msg::HelpRecents,
            PaletteAction::FilePicker => Msg::HelpFilePicker,
            PaletteAction::DefaultAi => Msg::HelpDefaultAi,
            PaletteAction::Help => Msg::HelpHelp,
        })
    }

    /// Eylemin kısayol tuşu (palette'te ipucu olarak gösterilir).
    fn shortcut(self) -> &'static str {
        match self {
            PaletteAction::ToolsTab => "",
            PaletteAction::CommandsTab => "G",
            PaletteAction::StoreTab => "M",
            PaletteAction::SettingsTab => "S",
            PaletteAction::UpdateCenter => "V",
            PaletteAction::NovaUpdateCheck => "U",
            PaletteAction::NewTool => "N",
            PaletteAction::Projects => "P",
            PaletteAction::QuickAccess => "R",
            PaletteAction::FilePicker => "O",
            PaletteAction::DefaultAi => "A",
            PaletteAction::Help => "?",
        }
    }
}

/// Enter'a basılınca gidilecek yer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PaletteTarget {
    /// Araçlarım'da bu kimlikli araç.
    Tool(String),
    /// Mağaza'da bu kimlikli kayıt.
    StoreApp(String),
    /// Komut Rehberi'nde bu kimlikli banka komutu.
    Command(String),
    /// Nova eylemi.
    Action(PaletteAction),
}

/// Palette satırı.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PaletteItem {
    /// Tür.
    pub kind: PaletteKind,
    /// Görünen ad.
    pub name: String,
    /// Kısa açıklama veya kısayol tuşu.
    pub detail: String,
    /// Enter'ın hedefi.
    pub target: PaletteTarget,
}

impl PaletteKind {
    /// Satırın başındaki tür etiketi.
    pub fn label(self, lang: crate::i18n::Language) -> &'static str {
        match self {
            PaletteKind::Action => "Nova",
            PaletteKind::Tool => lang.t(Msg::Tools),
            PaletteKind::Command => lang.t(Msg::CommandsGuide),
            PaletteKind::Store => lang.t(Msg::Store),
        }
    }
}

impl App {
    /// Komut paletini boş sorguyla açar.
    pub fn open_palette(&mut self) {
        self.search_active = false;
        self.search_query.clear();
        self.modal = modal::Modal::Palette {
            query: String::new(),
            index: 0,
        };
    }

    /// Sorguya uyan palette satırları, en iyi eşleşme üstte.
    ///
    /// Boş sorgu yalnızca Nova eylemlerini listeler: binlerce kaydı sırasız
    /// göstermek arama yapmaktan daha yavaştır.
    pub fn palette_items(&self, raw_query: &str) -> Vec<PaletteItem> {
        let lang = self.ui_lang();
        let action_item = |a: PaletteAction| PaletteItem {
            kind: PaletteKind::Action,
            name: a.label(lang).to_string(),
            detail: a.shortcut().to_string(),
            target: PaletteTarget::Action(a),
        };
        let Some(query) = Query::new(raw_query) else {
            return PaletteAction::ALL.into_iter().map(action_item).collect();
        };

        let mut hits: Vec<(Relevance, PaletteItem)> = Vec::new();
        for a in PaletteAction::ALL {
            let label = a.label(lang);
            if let Some(r) = query.rank(&Fields {
                names: &[label],
                ..Fields::default()
            }) {
                hits.push((r, action_item(a)));
            }
        }
        for e in self.catalog.entries() {
            if e.status != crate::detection::InstalledStatus::Installed
                || self.hidden.contains(&e.id)
            {
                continue;
            }
            if let Some(r) = e.search_rank(&query) {
                hits.push((
                    r,
                    PaletteItem {
                        kind: PaletteKind::Tool,
                        name: e.name.clone(),
                        detail: e.description.clone(),
                        target: PaletteTarget::Tool(e.id.clone()),
                    },
                ));
            }
        }
        for c in &self.commands_bank.commands {
            let summary = c.summary.pick(lang.id());
            if let Some(r) = query.rank(&Fields {
                names: &[c.name.as_str(), c.id.as_str()],
                categories: &[c.category.as_str()],
                description: summary,
                extra: &[],
            }) {
                hits.push((
                    r,
                    PaletteItem {
                        kind: PaletteKind::Command,
                        name: c.name.clone(),
                        detail: summary.to_string(),
                        target: PaletteTarget::Command(c.id.clone()),
                    },
                ));
            }
        }
        let host = crate::store::CpuArch::host();
        for e in self.store.entries() {
            if !host.is_none_or(|arch| e.supports_arch(arch)) {
                continue;
            }
            if let Some(r) = e.search_rank(&query) {
                hits.push((
                    r,
                    PaletteItem {
                        kind: PaletteKind::Store,
                        name: e.name.clone(),
                        detail: e.description.clone(),
                        target: PaletteTarget::StoreApp(e.id.clone()),
                    },
                ));
            }
        }
        // Kararlı: aynı düzey ve türdekiler kaynak sırasını korur.
        hits.sort_by_key(|(r, item)| (*r, item.kind));
        hits.truncate(PALETTE_LIMIT);
        hits.into_iter().map(|(_, item)| item).collect()
    }

    /// Palette hedefine gider. Eylem kendi penceresini açabilir
    /// (`self.modal`); açmazsa pencere kapalı kalır.
    pub fn activate_palette_target(&mut self, target: PaletteTarget) {
        self.modal = modal::Modal::None;
        match target {
            PaletteTarget::Tool(id) => {
                if !self.open_tool_in_launcher(&id) {
                    self.status_message = format!("'{id}' Araçlarım'da bulunamadı.");
                }
            }
            PaletteTarget::Command(id) => {
                if !self.open_command_card(&id) {
                    self.status_message = format!("'{id}' Komut Rehberi'nde bulunamadı.");
                }
            }
            PaletteTarget::StoreApp(id) => {
                if !self.select_store_app_by_id(&id) {
                    self.status_message = format!("'{id}' Mağaza'da bulunamadı.");
                }
            }
            PaletteTarget::Action(action) => self.run_palette_action(action),
        }
    }

    fn run_palette_action(&mut self, action: PaletteAction) {
        match action {
            PaletteAction::ToolsTab => self.select_tools_tab(),
            PaletteAction::CommandsTab => self.select_commands_tab(),
            PaletteAction::StoreTab => self.select_store_tab(),
            PaletteAction::SettingsTab => self.select_settings_tab(),
            PaletteAction::UpdateCenter => self.open_update_center(),
            PaletteAction::NovaUpdateCheck => self.start_nova_update_check(),
            PaletteAction::NewTool => {
                self.modal = modal::Modal::ToolForm(Box::default());
            }
            PaletteAction::Projects => {
                self.modal = modal::Modal::ProjectPicker {
                    index: self.project_cursor(),
                };
            }
            PaletteAction::QuickAccess => self.open_quick_access(),
            PaletteAction::FilePicker => {
                self.modal = modal::Modal::FilePicker {
                    state: FilePickerState::new(&self.home_dir),
                };
            }
            PaletteAction::DefaultAi => self.launch_default_ai_tool(),
            PaletteAction::Help => self.show_help = true,
        }
    }

    /// Mağaza sekmesine geçip verilen kaydı seçer (arama temizlenir).
    pub fn select_store_app_by_id(&mut self, id: &str) -> bool {
        let Some(category) = self
            .store
            .entries()
            .iter()
            .find(|e| e.id == id)
            .map(|e| e.category.clone())
        else {
            return false;
        };
        let Some(cat_idx) = STORE_CATEGORIES.iter().position(|c| *c == category) else {
            return false;
        };
        self.select_store_tab();
        self.search_query.clear();
        self.search_active = false;
        self.store_category_index = cat_idx;
        let Some(app_idx) = self.filtered_store_apps().iter().position(|e| e.id == id) else {
            return false;
        };
        self.store_app_index = app_idx;
        self.focus = PanelFocus::StoreApp;
        true
    }
}
