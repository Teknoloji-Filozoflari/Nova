//! Gezinme: sekme ve liste hareketi, panel odağı ve panel boyutları.

use super::*;

impl App {
    /// Aşağı doğru hareket eder.
    pub(super) fn move_down(&mut self) {
        match self.focus {
            PanelFocus::Category => self.move_tab_down(),
            PanelFocus::Tool => {
                if self.tab == Tab::Settings {
                    self.settings_action_index =
                        (self.settings_action_index + 1).min(ui::SETTINGS_ACTIONS - 1);
                    return;
                }
                let tools = self.filtered_tools();
                if tools.is_empty() {
                    return;
                }
                let max = tools.len().saturating_sub(1);
                let next = (self.tool_index + 1).min(max);
                if next != self.tool_index {
                    self.tool_index = next;
                    self.reset_tool_action_index();
                }
            }
            PanelFocus::ToolDetail => self.move_tool_detail_focus(1),
            PanelFocus::CommandsDetail => {
                self.scroll_commands_detail_down(1);
            }
            PanelFocus::ToolActions => {
                let max = self.selected_tool_actions_len().saturating_sub(1);
                self.tool_action_index = (self.tool_action_index + 1).min(max);
            }
            PanelFocus::StoreCategory => {
                let max = STORE_CATEGORIES.len().saturating_sub(1);
                self.store_category_index = (self.store_category_index + 1).min(max);
                // Kategori değişince uygulama seçimi başa döner.
                self.store_app_index = 0;
            }
            PanelFocus::StoreApp => {
                let apps = self.filtered_store_apps();
                if apps.is_empty() {
                    return;
                }
                let max = apps.len().saturating_sub(1);
                self.store_app_index = (self.store_app_index + 1).min(max);
                self.store_detail_link_index = 0;
            }
            PanelFocus::StoreDetail => {
                let n = crate::ui::store_detail_links(self).len();
                if n == 0 {
                    return;
                }
                self.store_detail_link_index = (self.store_detail_link_index + 1).min(n - 1);
            }
            PanelFocus::CommandsSource => {
                self.set_commands_mode(self.commands_mode.next());
            }
            PanelFocus::CommandsCategory => {
                let max = self.commands_group_len().saturating_sub(1);
                self.commands_category_index = (self.commands_category_index + 1).min(max);
                self.commands_entry_index = 0;
                self.commands_task_drill = None;
                self.commands_detail_scroll = 0;
            }
            PanelFocus::CommandsList => {
                let n = self.commands_list_len();
                if n == 0 {
                    return;
                }
                self.commands_entry_index =
                    (self.commands_entry_index + 1).min(n.saturating_sub(1));
                self.commands_detail_scroll = 0;
            }
            PanelFocus::ThemePicker => {
                let max = crate::ui::UiTheme::all().len().saturating_sub(1);
                self.theme_picker_index = (self.theme_picker_index + 1).min(max);
            }
            PanelFocus::LanguagePicker => {
                let max = crate::i18n::Language::all().len().saturating_sub(1);
                self.language_picker_index = (self.language_picker_index + 1).min(max);
            }
        }
    }

    /// Yukarı doğru hareket eder.
    pub(super) fn move_up(&mut self) {
        match self.focus {
            PanelFocus::Category => self.move_tab_up(),
            PanelFocus::Tool => {
                if self.tab == Tab::Settings {
                    self.settings_action_index = self.settings_action_index.saturating_sub(1);
                    return;
                }
                let prev = self.tool_index.saturating_sub(1);
                if prev != self.tool_index {
                    self.tool_index = prev;
                    self.reset_tool_action_index();
                }
            }
            PanelFocus::ToolDetail => self.move_tool_detail_focus(-1),
            PanelFocus::CommandsDetail => {
                self.commands_detail_scroll = self
                    .commands_detail_scroll
                    .min(self.commands_detail_scroll_max.get())
                    .saturating_sub(1);
            }
            PanelFocus::ToolActions => {
                // ↑ ilk aksiyondayken araç listesine döner.
                if self.tool_action_index == 0 {
                    self.focus = PanelFocus::Tool;
                } else {
                    self.tool_action_index = self.tool_action_index.saturating_sub(1);
                }
            }
            PanelFocus::StoreCategory => {
                self.store_category_index = self.store_category_index.saturating_sub(1);
                self.store_app_index = 0;
            }
            PanelFocus::StoreApp => {
                self.store_app_index = self.store_app_index.saturating_sub(1);
                self.store_detail_link_index = 0;
            }
            PanelFocus::StoreDetail => {
                self.store_detail_link_index = self.store_detail_link_index.saturating_sub(1);
            }
            PanelFocus::CommandsSource => {
                self.set_commands_mode(self.commands_mode.prev());
            }
            PanelFocus::CommandsCategory => {
                self.commands_category_index = self.commands_category_index.saturating_sub(1);
                self.commands_entry_index = 0;
                self.commands_task_drill = None;
                self.commands_detail_scroll = 0;
            }
            PanelFocus::CommandsList => {
                self.commands_entry_index = self.commands_entry_index.saturating_sub(1);
                self.commands_detail_scroll = 0;
            }
            PanelFocus::ThemePicker => {
                self.theme_picker_index = self.theme_picker_index.saturating_sub(1);
            }
            PanelFocus::LanguagePicker => {
                self.language_picker_index = self.language_picker_index.saturating_sub(1);
            }
        }
    }

    /// Sekme listesinde aşağı hareket eder.
    ///
    /// Görünür (kurulu araçlı) kategoriler → Komut Rehberi → Mağaza → Ayarlar.
    /// Odak Category panelinde kalır (`m` / `select_store_tab` odak değiştirir).
    pub(super) fn move_tab_down(&mut self) {
        match self.tab {
            Tab::Settings => return,
            Tab::Store => {
                self.set_tab(Tab::Settings);
                self.settings_action_index = 0;
                return;
            }
            Tab::Commands => {
                self.set_tab(Tab::Store);
                self.store_category_index = 0;
                self.store_app_index = 0;
                return;
            }
            Tab::Tools => {}
        }
        let visible = self.visible_category_indices();
        if visible.is_empty() {
            self.select_commands_tab();
            self.focus = PanelFocus::Category;
            return;
        }
        if let Some(pos) = visible.iter().position(|&i| i == self.category_index) {
            if pos + 1 < visible.len() {
                self.category_index = visible[pos + 1];
                self.tool_index = 0;
                self.reset_tool_action_index();
            } else {
                self.select_commands_tab();
                self.focus = PanelFocus::Category;
            }
        } else {
            self.category_index = visible[0];
            self.tool_index = 0;
            self.reset_tool_action_index();
        }
    }

    /// Sekme listesinde yukarı hareket eder.
    pub(super) fn move_tab_up(&mut self) {
        match self.tab {
            Tab::Settings => {
                // select_store_tab tema/dil seçicilerini de kapatır.
                self.select_store_tab();
                self.focus = PanelFocus::Category;
                return;
            }
            Tab::Store => {
                self.select_commands_tab();
                self.focus = PanelFocus::Category;
                return;
            }
            Tab::Commands => {
                self.set_tab(Tab::Tools);
                let visible = self.visible_category_indices();
                self.category_index = visible.last().copied().unwrap_or(0);
                self.tool_index = 0;
                self.reset_tool_action_index();
                return;
            }
            Tab::Tools => {}
        }
        let visible = self.visible_category_indices();
        if let Some(pos) = visible.iter().position(|&i| i == self.category_index) {
            if pos > 0 {
                self.category_index = visible[pos - 1];
                self.tool_index = 0;
                self.reset_tool_action_index();
            }
        } else if let Some(&first) = visible.first() {
            self.category_index = first;
            self.tool_index = 0;
            self.reset_tool_action_index();
        }
    }

    /// Etkin sekmeyi değiştirir. Sekme yalnız buradan değişir: Ayarlar'dan
    /// çıkınca tema/dil seçicisi kapanır, böylece başka bir sekmede açık
    /// kalamaz.
    pub fn set_tab(&mut self, tab: Tab) {
        if tab != Tab::Settings {
            self.settings_picker = None;
        }
        self.tab = tab;
    }

    /// Sol panelde seçili sekmenin satır indeksi (çizilen liste üzerinden).
    ///
    /// Satırlar: görünür kategoriler + Komut Rehberi + Mağaza + Ayarlar.
    pub fn selected_tab_index(&self) -> usize {
        let visible = self.visible_category_indices();
        let n = visible.len();
        match self.tab {
            Tab::Settings => n + 2,
            Tab::Store => n + 1,
            Tab::Commands => n,
            Tab::Tools => visible
                .iter()
                .position(|&i| i == self.category_index)
                .unwrap_or(0),
        }
    }

    /// Sol paneldeki satıra göre sekmeyi seçer.
    ///
    /// Görünür kategori satırlarından sonra Komut Rehberi, Mağaza, en sonda Ayarlar.
    pub fn set_tab_index(&mut self, row: usize) {
        let visible = self.visible_category_indices();
        if row < visible.len() {
            self.set_tab(Tab::Tools);
            self.category_index = visible[row];
            self.tool_index = 0;
            self.store_app_index = 0;
            self.reset_tool_action_index();
        } else if row == visible.len() {
            self.select_commands_tab();
        } else if row == visible.len() + 1 {
            self.select_store_tab();
        } else {
            self.select_settings_tab();
        }
    }

    /// Etkin ekranın sütun / yükseklik tercihleri (`state.toml` → kırpılmış).
    pub fn pane_widths(&self) -> crate::ui::PaneWidths {
        crate::ui::PaneWidths::for_screen(self.ui_screen(), &self.state.file.prefs)
    }

    /// Aktif ana sekme (boyut kalıcılığı anahtarı).
    pub fn ui_screen(&self) -> crate::config::state::UiScreen {
        use crate::config::state::UiScreen;
        if self.tab == Tab::Store {
            UiScreen::Store
        } else if self.tab == Tab::Commands {
            UiScreen::Commands
        } else if self.tab == Tab::Settings {
            UiScreen::Settings
        } else {
            UiScreen::Tools
        }
    }

    /// Yan-detay eşiği için ikincil sütun sayısı.
    ///
    /// Gruplu + mod görünür: 2 (Mod+Grup). Commit sonrası veya Başlangıç/PATH: 1.
    /// Pane-resize davranışı aynı kalır: yalnızca Commands ekranı `secondary_cols` kullanır.
    pub fn pane_secondary_cols(&self) -> u16 {
        if self.tab == Tab::Commands
            && self.commands_mode.needs_group_column()
            && self.commands_mode_panel_visible()
        {
            2
        } else {
            1
        }
    }

    /// Detay paneli (yan veya alt) şu an görünür mü?
    pub fn detail_panel_visible(&self) -> bool {
        let Some((w, h)) = self.terminal_size else {
            // Boyut bilinmiyorsa (birim test) alt detayı zincire alma;
            // yan detay ayrı `*_side_active` kontrolleriyle eklenir.
            return false;
        };
        // Hızlı referansta kart şeridi yalnız açıkken görünür.
        if self.tab == Tab::Commands
            && self.commands_mode.is_quick_reference()
            && !self.commands_quick_card
        {
            return false;
        }
        w >= crate::ui::MEDIUM_MIN_WIDTH && h >= 10
    }

    /// Odaklı paneli `-` / `+` ile bir adım boyutlandırır; yalnızca bu ekrana yazar.
    pub(super) fn resize_focused_panel(&mut self, delta: i16) {
        let screen = self.ui_screen();
        let panes = self.pane_widths();
        let focus = self.focus;

        let is_vertical = match focus {
            PanelFocus::ToolActions => true,
            PanelFocus::ToolDetail => !self.tool_detail_side_layout_active(),
            PanelFocus::StoreDetail => !self.store_detail_side_active(),
            PanelFocus::CommandsDetail => !self.commands_detail_side_active(),
            PanelFocus::StoreCategory if self.narrow_mode && self.tab == Tab::Store => true,
            PanelFocus::CommandsSource if self.narrow_mode && self.tab == Tab::Commands => true,
            _ => false,
        };

        let slot = match focus {
            PanelFocus::Category => "tabs",
            PanelFocus::StoreCategory
            | PanelFocus::CommandsSource
            | PanelFocus::CommandsCategory => {
                if is_vertical {
                    "secondary_height"
                } else {
                    "secondary"
                }
            }
            PanelFocus::Tool
            | PanelFocus::StoreApp
            | PanelFocus::CommandsList
            | PanelFocus::ThemePicker
            | PanelFocus::LanguagePicker => {
                // Ayarlar: picker açıkken ayar paneli `secondary`, liste `list`.
                if self.tab == Tab::Settings
                    && focus == PanelFocus::Tool
                    && self.settings_side_picker_open()
                {
                    "secondary"
                } else {
                    "list"
                }
            }
            PanelFocus::ToolDetail | PanelFocus::StoreDetail | PanelFocus::CommandsDetail => {
                if is_vertical {
                    "detail_height"
                } else {
                    "detail_width"
                }
            }
            PanelFocus::ToolActions => "actions_height",
        };

        let (cur, min_v, max_v, label) = match slot {
            "tabs" => (
                panes.tabs,
                crate::ui::TABS_PANEL_WIDTH_MIN,
                crate::ui::TABS_PANEL_WIDTH_MAX,
                "genişlik",
            ),
            "secondary" => (
                panes.secondary,
                crate::ui::SECONDARY_PANEL_WIDTH_MIN,
                crate::ui::SECONDARY_PANEL_WIDTH_MAX,
                "genişlik",
            ),
            "list" => (
                panes.list,
                crate::ui::LIST_PANEL_WIDTH_MIN,
                crate::ui::LIST_PANEL_WIDTH_MAX,
                "genişlik",
            ),
            "detail_width" => (
                panes.detail_width,
                crate::ui::STORE_DETAIL_PANEL_WIDTH.min(crate::ui::TOOL_DETAIL_PANEL_WIDTH),
                crate::ui::DETAIL_PANEL_WIDTH_MAX,
                "genişlik",
            ),
            "detail_height" => (
                panes.detail_height,
                crate::ui::DETAIL_HEIGHT_MIN,
                crate::ui::DETAIL_HEIGHT_MAX,
                "yükseklik",
            ),
            "actions_height" => {
                let needed = crate::ui::actions_panel_rows(self.selected_tool_actions_len());
                let cur = if panes.actions_height > 0 {
                    panes.actions_height.max(needed)
                } else {
                    needed
                };
                (
                    cur,
                    needed.max(crate::ui::ACTIONS_PANEL_BORDER_ROWS + 1),
                    crate::ui::ACTIONS_HEIGHT_MAX,
                    "yükseklik",
                )
            }
            "secondary_height" => (
                panes.secondary_height,
                crate::ui::STORE_CAT_HEIGHT_MIN,
                crate::ui::STORE_CAT_HEIGHT_MAX,
                "yükseklik",
            ),
            _ => unreachable!(),
        };

        let next_i = cur as i16 + delta;
        if next_i < min_v as i16 {
            self.status_message =
                format!("{}: en küçük {label} ({min_v})", self.focus_panel_name());
            return;
        }
        if next_i > max_v as i16 {
            self.status_message =
                format!("{}: en büyük {label} ({max_v})", self.focus_panel_name());
            return;
        }
        let next = next_i as u16;

        // Kardeşten yer çal: yatayda list↔detail veya tabs↔list.
        let sizes = self.state.file.prefs.pane_sizes.get_mut(screen);
        match slot {
            "tabs" => sizes.tabs = Some(next),
            "secondary" => sizes.secondary = Some(next),
            "list" => {
                sizes.list = Some(next);
                // Detay yan paneldeyken listeden çalınan/eklenen yer detaya yansır.
            }
            "detail_width" => {
                sizes.detail_width = Some(next);
                // Detay büyürken listeden çal (kardeş).
                if delta > 0 {
                    let list_cur = panes.list;
                    if list_cur > crate::ui::LIST_PANEL_WIDTH_MIN {
                        sizes.list = Some(list_cur - 1);
                    }
                } else {
                    let list_cur = panes.list;
                    if list_cur < crate::ui::LIST_PANEL_WIDTH_MAX {
                        sizes.list = Some(list_cur + 1);
                    }
                }
            }
            "detail_height" => sizes.detail_height = Some(next),
            "actions_height" => sizes.actions_height = Some(next),
            "secondary_height" => sizes.secondary_height = Some(next),
            _ => {}
        }

        // tabs/secondary/list büyürken mümkünse listeden veya secondary'den çal.
        if matches!(slot, "tabs" | "secondary") && delta > 0 {
            let list_cur = self.pane_widths().list;
            if list_cur > crate::ui::LIST_PANEL_WIDTH_MIN {
                self.state.file.prefs.pane_sizes.get_mut(screen).list = Some(list_cur - 1);
            }
        } else if slot == "list" && delta > 0 {
            // Liste büyürken detay genişlik tercihini daralt (yan düzen).
            let d = self.pane_widths().detail_width;
            let dmin = crate::ui::STORE_DETAIL_PANEL_WIDTH.min(crate::ui::TOOL_DETAIL_PANEL_WIDTH);
            if d > dmin {
                self.state
                    .file
                    .prefs
                    .pane_sizes
                    .get_mut(screen)
                    .detail_width = Some(d - 1);
            }
        }

        match self.persist_state() {
            Ok(()) => {
                self.status_message = format!(
                    "{} {label}: {next}  (−/+ boyut · Tab panel)",
                    self.focus_panel_name()
                );
            }
            Err(e) => {
                self.status_message = format!("Panel boyutu kaydedilemedi: {e}");
            }
        }
    }

    /// Odaklı panelin durum çubuğu adı.
    pub fn focus_panel_name(&self) -> &'static str {
        match self.focus {
            PanelFocus::Category => "Sekmeler",
            PanelFocus::Tool if self.tab == Tab::Settings => "Ayarlar",
            PanelFocus::Tool => "Araçlar",
            PanelFocus::ToolDetail => "Detay",
            PanelFocus::ToolActions => "Aksiyonlar",
            PanelFocus::StoreCategory => "Mağaza kategorileri",
            PanelFocus::StoreApp => "Uygulamalar",
            PanelFocus::StoreDetail => "Mağaza detay",
            PanelFocus::CommandsSource => "Komut kaynağı",
            PanelFocus::CommandsCategory => "Banka kategorileri",
            PanelFocus::CommandsList => "Komut listesi",
            PanelFocus::CommandsDetail => "Komut detay",
            PanelFocus::ThemePicker => "Tema",
            PanelFocus::LanguagePicker => "Dil",
        }
    }

    /// Etkin odak zinciri (görsel sıra: soldan sağa, sonra yukarıdan aşağı).
    ///
    /// Dar terminalde gizlenen paneller zincirden çıkarılır. Detay ve alt
    /// aksiyon paneli görünürken zincire eklenir.
    pub(super) fn focus_chain(&self) -> Vec<PanelFocus> {
        let detail_vis = self.detail_panel_visible();
        if self.tab == Tab::Commands {
            let mut v = Vec::with_capacity(6);
            // Geniş: rota satırı (CommandsSource) her zaman ilk durak; sol
            // kategori sütunu Komutlar ekranında yok.
            if !self.narrow_mode || self.commands_mode_panel_visible() {
                v.push(PanelFocus::CommandsSource);
            }
            if self.commands_mode.needs_group_column() {
                v.push(PanelFocus::CommandsCategory);
            }
            v.push(PanelFocus::CommandsList);
            if detail_vis {
                v.push(PanelFocus::CommandsDetail);
            }
            return v;
        }
        if self.tab == Tab::Store {
            let mut v = Vec::with_capacity(5);
            if !self.narrow_mode {
                v.push(PanelFocus::Category);
            }
            v.push(PanelFocus::StoreCategory);
            v.push(PanelFocus::StoreApp);
            if detail_vis {
                v.push(PanelFocus::StoreDetail);
            }
            return v;
        }
        if self.tab == Tab::Settings {
            let mut v = Vec::with_capacity(3);
            if !self.narrow_mode {
                v.push(PanelFocus::Category);
            }
            v.push(PanelFocus::Tool);
            match self.settings_picker {
                Some(SettingsPicker::Theme) => v.push(PanelFocus::ThemePicker),
                Some(SettingsPicker::Language) => v.push(PanelFocus::LanguagePicker),
                None => {}
            }
            return v;
        }
        // Kurulu araçlar
        let mut v = Vec::with_capacity(4);
        if !self.narrow_mode {
            v.push(PanelFocus::Category);
        }
        v.push(PanelFocus::Tool);
        if self.tool_detail_side_layout_active() {
            v.push(PanelFocus::ToolDetail);
        }
        // AI aksiyonları alt panel değil; Enter → ToolActionsMenu modal.
        if detail_vis && !self.tool_detail_side_layout_active() && self.tab != Tab::Settings {
            v.push(PanelFocus::ToolDetail);
        }
        v
    }

    /// Odak zincirinde bir sonraki panele geçer (son panelde kalır; ←→ için).
    pub(super) fn next_focus(&self) -> PanelFocus {
        let chain = self.focus_chain();
        let idx = chain.iter().position(|f| *f == self.focus).unwrap_or(0);
        chain
            .get(idx + 1)
            .copied()
            .unwrap_or_else(|| *chain.last().expect("odak zinciri boş olamaz"))
    }

    /// Odak zincirinde bir önceki panele geçer (ilk panelde kalır; ←→ için).
    pub(super) fn prev_focus(&self) -> PanelFocus {
        let chain = self.focus_chain();
        let idx = chain.iter().position(|f| *f == self.focus).unwrap_or(0);
        chain
            .get(idx.saturating_sub(1))
            .copied()
            .unwrap_or(chain[0])
    }

    /// Tab: sonraki panel; sonda başa sarar.
    pub(super) fn next_focus_wrapping(&self) -> PanelFocus {
        let chain = self.focus_chain();
        let idx = chain.iter().position(|f| *f == self.focus).unwrap_or(0);
        chain[(idx + 1) % chain.len()]
    }

    /// Shift+Tab: önceki panel; başta sona sarar.
    pub(super) fn prev_focus_wrapping(&self) -> PanelFocus {
        let chain = self.focus_chain();
        let idx = chain.iter().position(|f| *f == self.focus).unwrap_or(0);
        chain[(idx + chain.len() - 1) % chain.len()]
    }

    /// Aramadan sonra odaklanılacak panel.
    pub(super) fn search_target_focus(&self) -> PanelFocus {
        if self.tab == Tab::Commands {
            PanelFocus::CommandsList
        } else if self.tab == Tab::Store {
            PanelFocus::StoreApp
        } else {
            PanelFocus::Tool
        }
    }

    /// Arama sonuç sayısı (etkin panele göre).
    pub(super) fn search_result_count(&self) -> usize {
        if self.tab == Tab::Commands {
            self.commands_list_len()
        } else if self.tab == Tab::Store {
            self.filtered_store_apps().len()
        } else {
            self.filtered_tools().len()
        }
    }
}
