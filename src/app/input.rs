//! Tuş ve fare olayları: olay dağıtımı, ana tuş işleyici, Esc sırası, arama kutusu
//! ve fare tıklama alanları.

use super::*;

impl App {
    /// Bir olayı işler ve uygulama durumunu günceller.
    pub(super) fn handle_event(
        &mut self,
        event: Event,
        terminal: &mut Terminal<CrosstermBackend<Stdout>>,
    ) -> Result<(), NovaError> {
        match event {
            Event::Quit => {
                self.running = false;
            }
            Event::Key(key) => self.handle_key(key)?,
            Event::Mouse(mouse) => self.handle_mouse(mouse)?,
            Event::Paste(text) => self.handle_paste(&text)?,
            Event::Resize(w, h) => {
                self.apply_resize(w, h);
                terminal.resize(ratatui::layout::Rect::new(0, 0, w, h))?;
            }
            Event::Ignored => {}
        }
        Ok(())
    }

    /// Terminale yapıştırılan yazı. Eski ekranda tuşlara basılmış sayılır.
    pub(super) fn handle_paste(&mut self, text: &str) -> Result<(), NovaError> {
        use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

        let text = text.replace("\r\n", "\n");
        if self.view == pages::View::Pages && !self.modal.is_open() {
            self.paste_on_page(&text);
            return Ok(());
        }
        for c in text.chars() {
            let code = match c {
                '\n' | '\r' => KeyCode::Enter,
                '\t' => KeyCode::Tab,
                c if c.is_control() => continue,
                c => KeyCode::Char(c),
            };
            self.handle_key(KeyEvent::new(code, KeyModifiers::NONE))?;
        }
        Ok(())
    }

    /// Geçerli düzenin fare tıklama alanları (`ui` çizimiyle aynı hesap).
    /// Terminal boyutu henüz bilinmiyorsa `None`.
    pub(super) fn click_areas(&self) -> Option<crate::ui::ClickAreas> {
        let size = self.terminal_size?;
        let tools_tab = self.tab == Tab::Tools;
        let panes = self.pane_widths();
        let tool_detail_side = tools_tab
            && crate::ui::tool_detail_side_layout(
                size.0 >= crate::ui::WIDE_MIN_WIDTH,
                size.0,
                panes.tabs,
            );
        let actions_count = if tools_tab {
            self.selected_tool()
                .map(|e| if e.has_actions() { e.actions.len() } else { 0 })
                .unwrap_or(0)
        } else {
            0
        };
        Some(crate::ui::click_areas_ex(crate::ui::ClickAreasInput {
            size,
            show_help: self.show_help,
            store_tab: self.tab == Tab::Store,
            commands_tab: self.tab == Tab::Commands,
            tool_detail_side,
            actions_count,
            panes,
            secondary_cols: self.pane_secondary_cols(),
            commands_quick: self.tab == Tab::Commands && self.commands_mode.is_quick_reference(),
            commands_quick_card: self.commands_quick_card,
            commands_grouped: self.commands_mode.needs_group_column(),
        }))
    }

    /// Fare olayını işler: kategori/araç tıklaması ve kaydırma. Tıklama
    /// alanları mevcut terminal boyutundan yeniden hesaplanır; liste
    /// panellerinde `Borders::ALL` ve seçime bağlı kaydırma penceresi
    /// hesaba katılır.
    pub(super) fn handle_mouse(
        &mut self,
        mouse: crossterm::event::MouseEvent,
    ) -> Result<(), NovaError> {
        use crossterm::event::{MouseButton, MouseEventKind};

        // Pencere açıkken olay pencereye gider; ana ekran fareye de kapalıdır
        // (klavye gibi).
        if self.modal.is_open() {
            return self.handle_modal_mouse(mouse);
        }
        if self.view == pages::View::Pages {
            self.handle_page_mouse(mouse);
            return Ok(());
        }

        let Some(areas) = self.click_areas() else {
            return Ok(());
        };

        match mouse.kind {
            MouseEventKind::Down(MouseButton::Left) => {
                self.handle_mouse_click(mouse.column, mouse.row, areas);
            }
            MouseEventKind::ScrollUp => {
                self.status_message.clear();
                self.move_up();
            }
            MouseEventKind::ScrollDown => {
                self.status_message.clear();
                self.move_down();
            }
            _ => {}
        }
        Ok(())
    }

    /// Sol tık: kenarlıklı liste satırına isabet eden öğeyi seçer.
    pub(super) fn handle_mouse_click(&mut self, x: u16, y: u16, areas: crate::ui::ClickAreas) {
        use crate::ui::list_index_at_y;

        // Dikey aksiyon paneli içerik alanının altında; önce onu dene.
        if !matches!(self.tab, Tab::Store | Tab::Settings)
            && areas.actions_height > 0
            && y >= areas.actions_top
            && y < areas.actions_top.saturating_add(areas.actions_height)
        {
            let panel = ratatui::layout::Rect {
                x: 0,
                y: areas.actions_top,
                width: areas.tools_end_x.max(1),
                height: areas.actions_height,
            };
            if let Some(action_index) = crate::ui::action_index_at_y(self, y, panel) {
                self.tool_action_index = action_index;
                self.focus = PanelFocus::ToolActions;
            }
            return;
        }

        // Komut Rehberi rota satırı (başlığın altındaki satır).
        if self.tab == Tab::Commands && areas.wide && y + 1 == areas.content_top {
            if let Some(index) = crate::ui::commands_route_at_x(self, x) {
                self.select_commands_route(index);
            }
            return;
        }

        if y < areas.content_top || y >= areas.content_top.saturating_add(areas.content_height) {
            return;
        }

        let panel_top = areas.content_top;
        let panel_h = areas.content_height;

        if areas.wide && x < areas.category_end_x {
            let tab_len = self.visible_category_indices().len() + 3; // +Komut Rehberi +Mağaza +Ayarlar
            if let Some(row) =
                list_index_at_y(y, panel_top, panel_h, self.selected_tab_index(), tab_len)
            {
                self.set_tab_index(row);
                self.focus = PanelFocus::Category;
                self.tool_index = 0;
                self.reset_tool_action_index();
            }
            return;
        }

        if self.tab == Tab::Commands {
            self.handle_commands_mouse_click(x, y, areas);
            return;
        }

        if self.tab == Tab::Store {
            self.handle_store_mouse_click(x, y, areas);
            return;
        }

        if self.tab == Tab::Settings {
            self.handle_settings_mouse_click(x, y, areas);
            return;
        }

        // Araç paneli (genişte orta/sağ sütun; darda tüm içerik).
        if areas.wide && x >= areas.tools_end_x {
            return;
        }
        let hits = crate::ui::tool_list_hits(self);
        let selected_visual = crate::ui::tool_list_selected_visual(self).unwrap_or(0);
        if let Some(row) = list_index_at_y(y, panel_top, panel_h, selected_visual, hits.len()) {
            let crate::ui::ToolListHit::Tool(idx) = hits[row];
            if idx != self.tool_index {
                self.tool_index = idx;
                self.reset_tool_action_index();
            } else {
                self.tool_index = idx;
            }
            self.focus = PanelFocus::Tool;
        }
    }

    /// Terminal yeniden boyutlandığında dar/geniş modu, odak ve fare
    /// tıklama alanı boyutunu günceller. Terminalin yeniden çizilmesi
    /// çağrıcıya bırakılır.
    pub(super) fn apply_resize(&mut self, w: u16, h: u16) {
        // Dar terminale geçildiğinde kategori paneli gizlenir; odak
        // görünmeyen panelde kalmasın.
        self.narrow_mode = w < crate::ui::WIDE_MIN_WIDTH;
        if self.narrow_mode {
            self.focus = PanelFocus::Tool;
        }
        self.terminal_size = Some((w, h));
    }

    /// Klavye tuşlarını işler.
    ///
    /// Genel API'dir: ana döngü bu metodu çağırır ve entegrasyon testleri de
    /// aynı yolu kullanarak davranışı sınar.
    pub fn handle_key(&mut self, key: crossterm::event::KeyEvent) -> Result<(), NovaError> {
        use crossterm::event::{KeyCode, KeyModifiers};

        if self.view == pages::View::Pages {
            if !self.modal.is_open() {
                self.handle_page_key(key);
                return Ok(());
            }
            // Soruyu açan Enter basılı kalırsa soruyu da onaylamasın.
            if key.code == KeyCode::Enter && !self.settled() {
                return Ok(());
            }
        }

        // Ctrl+P aramanın ortasında da komut paletini açar; açık bir
        // pencerenin metin alanına `p` yazılması bozulmasın diye pencere
        // açıkken devre dışıdır.
        if key.code == KeyCode::Char('p')
            && key.modifiers.contains(KeyModifiers::CONTROL)
            && !self.modal.is_open()
        {
            self.esc_quit_armed = false;
            self.open_palette();
            return Ok(());
        }

        if self.search_active {
            return self.handle_search_key(key);
        }

        // Modal açıkken yalnızca modal tuşları işlenir: ana ekranın `q`,
        // `N`, `D` gibi kısayolları yanlışlıkla tetiklenemez.
        if self.modal.is_open() {
            return self.handle_modal_key(key.code);
        }

        if key.code != KeyCode::Esc {
            self.esc_quit_armed = false;
        }

        match key.code {
            KeyCode::Esc => self.handle_esc(),
            KeyCode::Char('i') | KeyCode::Char('I') if self.tab == Tab::Store => {
                self.store_details_expanded = !self.store_details_expanded;
            }
            KeyCode::Char('x') | KeyCode::Char('X') if self.tab == Tab::Store => {
                self.request_store_uninstall();
            }
            KeyCode::Char('y') | KeyCode::Char('Y') if self.tab == Tab::Store => {
                self.toggle_store_popular_sort();
            }
            KeyCode::Char('t') | KeyCode::Char('T') if self.tab == Tab::Store => {
                self.open_store_profiles();
            }
            KeyCode::Char('w') | KeyCode::Char('W') if self.tab == Tab::Store => {
                self.store_detail_link_index = 0;
                self.open_selected_store_detail_link();
            }
            KeyCode::Char(c @ '1'..='7') if self.tab == Tab::Commands => {
                // Rota satırı: 1 Başlangıç … 7 Hızlı referans.
                let index = (c as usize) - ('1' as usize);
                self.select_commands_route(index);
            }
            KeyCode::Char(c @ '1'..='9') if self.tab == Tab::Store => {
                let index = (c as usize) - ('1' as usize);
                self.launch_store_extra_action(index);
            }
            KeyCode::Char(' ') if self.tab == Tab::Commands => {
                if self.commands_mode == CommandsBrowseMode::ServerSecurity {
                    self.cycle_selected_checklist_state();
                } else if self.commands_mode == CommandsBrowseMode::Context
                    && self.focus == PanelFocus::CommandsCategory
                {
                    self.toggle_commands_profile_or_noop();
                } else {
                    // Seçili komutu kopya kâğıdına ekle / çıkar.
                    self.toggle_cheat_sheet_selected();
                }
            }
            KeyCode::Char('t') | KeyCode::Char('T')
                if self.tab == Tab::Commands
                    && self.commands_mode == CommandsBrowseMode::ServerSecurity =>
            {
                self.open_checklist_target_picker();
            }
            KeyCode::PageUp
                if self.tab == Tab::Commands && self.focus == PanelFocus::CommandsDetail =>
            {
                self.commands_detail_scroll = self
                    .commands_detail_scroll
                    .min(self.commands_detail_scroll_max.get())
                    .saturating_sub(3);
            }
            KeyCode::PageDown
                if self.tab == Tab::Commands && self.focus == PanelFocus::CommandsDetail =>
            {
                self.scroll_commands_detail_down(3);
            }
            KeyCode::Char('e') | KeyCode::Char('E') if self.tab == Tab::Commands => {
                // Kısa kart ↔ tüm bölümler (sözdizimi, seçenekler, platform…).
                self.commands_card_expanded = !self.commands_card_expanded;
                self.commands_detail_scroll = 0;
            }
            KeyCode::Char('o') | KeyCode::Char('O') if self.tab == Tab::Commands => {
                self.cycle_commands_os_filter();
            }
            // Pratik modu: seçili komutu geçici klasörde dene.
            KeyCode::Char('d') | KeyCode::Char('D') if self.tab == Tab::Commands => {
                self.open_practice();
            }
            // Kopya kâğıdı: Space ekle/çıkar (aşağıda), `w` dışa aktar.
            KeyCode::Char('w') | KeyCode::Char('W') if self.tab == Tab::Commands => {
                self.modal = modal::Modal::CheatSheet { message: None };
            }
            KeyCode::Char('i') | KeyCode::Char('I') if self.tab == Tab::Commands => {
                self.cycle_commands_distro_filter();
            }
            KeyCode::Char('s') | KeyCode::Char('S') if self.tab == Tab::Commands => {
                self.cycle_commands_shell_filter();
            }
            KeyCode::Char('y') | KeyCode::Char('Y') if self.tab == Tab::Commands => {
                self.cycle_commands_learning_filter();
            }
            KeyCode::Char('r') | KeyCode::Char('R') if self.tab == Tab::Commands => {
                self.cycle_commands_risk_filter();
            }
            // Hızlı referans: bölüm süzgeci (`b`).
            KeyCode::Char('b') | KeyCode::Char('B')
                if self.tab == Tab::Commands
                    && self.commands_mode == CommandsBrowseMode::QuickReference =>
            {
                self.cycle_quick_reference_category();
            }
            KeyCode::Char('p') | KeyCode::Char('P')
                if self.tab == Tab::Commands
                    && self.commands_mode != CommandsBrowseMode::Context =>
            {
                self.cycle_commands_profile_filter();
            }
            KeyCode::Char('x') | KeyCode::Char('X') if self.tab == Tab::Commands => {
                self.commands_filters.clear();
                // Hızlı referans bölüm süzgeci de temizlenir.
                self.commands_quick_category = None;
                // Host varsayılanı yeniden dayatılmaz; kullanıcı bilerek temizledi.
                self.commands_host_filter_seeded = true;
                self.commands_entry_index = 0;
                self.commands_detail_scroll = 0;
                self.status_message = self
                    .ui_lang()
                    .t(crate::i18n::Msg::CommandsFilterCleared)
                    .to_string();
            }
            KeyCode::Char('q') => {
                self.running = false;
            }
            KeyCode::Char('?') => {
                self.show_help = !self.show_help;
            }
            KeyCode::Char(':') => self.open_palette(),
            KeyCode::Char('/') => {
                self.search_active = true;
                self.search_query.clear();
                self.focus = self.search_target_focus();
            }
            KeyCode::Char('f') | KeyCode::Char('F') => {
                if self.tab == Tab::Store {
                    self.status_message =
                        "Favoriler Mağaza'da yok — araç listesi veya Komut Rehberi bankası.".into();
                } else if self.tab == Tab::Commands {
                    // Banka favorileri (command_favorites); PATH / Mağaza ile karışmaz.
                    self.toggle_selected_command_favorite();
                } else {
                    self.toggle_selected_favorite();
                }
            }
            KeyCode::Char('K') => self.jump_between_tool_and_command(),
            KeyCode::Char('j') | KeyCode::Down => {
                self.status_message.clear();
                self.move_down();
            }
            KeyCode::Char('k') | KeyCode::Up => {
                self.status_message.clear();
                self.move_up();
            }
            KeyCode::Char('h') | KeyCode::Left => {
                // Dikey aksiyon panelinde ← araç listesine döner (↑↓ seçer).
                if self.focus == PanelFocus::ToolActions {
                    self.focus = PanelFocus::Tool;
                } else if self.narrow_mode && self.tab != Tab::Store {
                    // Dar terminalde araç kategorisi paneli gizli olduğundan odak
                    // listede kalır; yön tuşları yanıltıcı olmasın.
                    self.status_message =
                        "Kategori paneli bu genişlikte gizli; terminali genişlet.".into();
                } else {
                    self.focus = self.prev_focus();
                }
            }
            KeyCode::Char('l') | KeyCode::Right => {
                // Aksiyon paneli dikey listedir; → odak taşır (seçim ↑↓ ile).
                self.focus = self.next_focus();
                self.maybe_commit_commands_guide_on_focus();
            }
            KeyCode::Tab => {
                self.focus = self.next_focus_wrapping();
                self.maybe_commit_commands_guide_on_focus();
            }
            KeyCode::BackTab => {
                self.focus = self.prev_focus_wrapping();
            }
            KeyCode::Enter => match self.focus {
                PanelFocus::Category => {
                    self.focus = self.next_focus();
                }
                PanelFocus::Tool => self.select_tool(),
                PanelFocus::ToolDetail => self.activate_tool_detail_focus(),
                PanelFocus::ToolActions => self.select_tool_action(),
                PanelFocus::StoreCategory => {
                    self.focus = PanelFocus::StoreApp;
                }
                PanelFocus::StoreApp => self.select_store_app(),
                PanelFocus::StoreDetail => {
                    self.open_selected_store_detail_link();
                }
                PanelFocus::CommandsSource => {
                    self.focus = if self.commands_mode.needs_group_column() {
                        PanelFocus::CommandsCategory
                    } else {
                        PanelFocus::CommandsList
                    };
                }
                PanelFocus::CommandsCategory => {
                    if self.commands_mode == CommandsBrowseMode::Context {
                        self.toggle_selected_profile();
                    } else {
                        self.commit_commands_guide();
                        self.focus = PanelFocus::CommandsList;
                    }
                }
                PanelFocus::CommandsList => {
                    self.activate_commands_list_item();
                }
                PanelFocus::CommandsDetail => {}
                PanelFocus::ThemePicker => {
                    let _ = self.apply_theme_at_picker_index();
                }
                PanelFocus::LanguagePicker => {
                    let _ = self.apply_language_at_picker_index();
                }
            },
            KeyCode::Char('r') | KeyCode::Char('R') => {
                self.open_quick_access();
            }
            KeyCode::Char('v') | KeyCode::Char('V') => {
                self.open_update_center();
            }
            KeyCode::Char('p') | KeyCode::Char('P') => {
                self.modal = modal::Modal::ProjectPicker {
                    index: self.project_cursor(),
                };
            }
            KeyCode::Char('s') | KeyCode::Char('S') => {
                // Sol paneldeki Ayarlar sekmesine gider (Güncelle + Tema).
                // Gelişmiş tercihler (terminal, medya…) Ayarlar içinde
                // "Gelişmiş" ile veya Esc sonrası eski modal ile açılabilir.
                self.select_settings_tab();
            }
            KeyCode::Char('g') | KeyCode::Char('G') => {
                // Komut Rehberi: Nova-Commands bankası + yerel PATH keşfi.
                self.select_commands_tab();
            }
            KeyCode::Char('m') | KeyCode::Char('M') => {
                // Mağaza artık ayrı bir modal değil, sol paneldeki "Mağaza"
                // sekmesidir. Bu tuş yalnızca o sekmeye kısayoldur.
                self.select_store_tab();
            }
            KeyCode::Char('u') | KeyCode::Char('U') => {
                // Mağaza sekmesindeyken bu tuş Nova'nın kendi güncellemesini
                // değil, mağaza uygulamalarının canlı sürüm denetimini yapar.
                if self.tab == Tab::Store {
                    self.check_store_updates();
                } else {
                    self.start_nova_update_check();
                }
            }
            KeyCode::Char('o') | KeyCode::Char('O') => {
                self.modal = modal::Modal::FilePicker {
                    state: FilePickerState::new(&self.home_dir),
                };
            }
            KeyCode::Char('a') | KeyCode::Char('A') => {
                self.launch_default_ai_tool();
            }
            KeyCode::Char('n') | KeyCode::Char('N') => {
                self.modal = modal::Modal::ToolForm(Box::default());
            }
            KeyCode::Char('d') | KeyCode::Char('D') => {
                if self.tab == Tab::Store {
                    self.request_store_try();
                } else {
                    self.request_delete_selected();
                }
            }
            KeyCode::Char('c') | KeyCode::Char('C') => {
                if self.tab == Tab::Store {
                    self.status_message =
                        "Favori filtresi Mağaza'da yok — araç veya Komut Rehberi.".into();
                } else if self.tab == Tab::Commands {
                    if self.commands_mode == CommandsBrowseMode::SystemPath {
                        self.status_message =
                            "Favori filtresi yalnız katalog komutlarında (PATH değil).".into();
                    } else {
                        self.command_favorite_only = !self.command_favorite_only;
                        self.commands_entry_index = 0;
                        if self.command_favorite_only {
                            self.status_message =
                                "Sadece banka favori komutları (Mağaza/araç favorisi değil)."
                                    .into();
                        } else {
                            self.status_message = "Tüm banka komutları gösteriliyor.".into();
                        }
                    }
                } else {
                    self.favorite_only = !self.favorite_only;
                    if self.favorite_only {
                        self.status_message = "Sadece favoriler gösteriliyor.".into();
                    } else {
                        self.status_message = "Tüm araçlar gösteriliyor.".into();
                    }
                }
            }
            // Odaklı panel boyutu: yalnızca `-` / `+` (ve `=` = `+`).
            // `[` / `]` artık boyutlandırmaz; yardımda `-`/`+` gösterilir.
            KeyCode::Char('-') => {
                self.resize_focused_panel(-1);
            }
            KeyCode::Char('=') | KeyCode::Char('+') => {
                self.resize_focused_panel(1);
            }
            _ => {}
        }
        Ok(())
    }

    /// Esc: en içteki açık şeyi kapatır, yoksa bir adım geri gider.
    ///
    /// Sıra: Ayarlar seçicisi → klavye yardımı → Komut Rehberi'nde bir seviye
    /// yukarı → odak bir panel geri → Araçlarım → çıkış onayı. Uygulama yalnız
    /// Araçlarım'da art arda iki Esc ile kapanır.
    pub(super) fn handle_esc(&mut self) {
        if self.settings_picker.is_some() {
            self.close_settings_picker();
            return;
        }
        if self.show_help {
            self.show_help = false;
            return;
        }
        if self.tab == Tab::Commands && self.commands_esc_back() {
            return;
        }
        if self.prev_focus() != self.focus && self.focus != PanelFocus::Category {
            // Esc bir adım geri gider (detay → liste → kategoriler);
            // uygulamadan yanlışlıkla çıkılmaz.
            self.focus = if self.focus == PanelFocus::ToolActions {
                PanelFocus::Tool
            } else {
                self.prev_focus()
            };
            self.esc_quit_armed = false;
        } else if self.tab != Tab::Tools {
            // Geri gidilecek adım kalmadı: uygulamadan çıkmak yerine
            // Araçlarım'a dön. Çıkış yalnızca Araçlarım'dan (Esc Esc / q).
            self.select_tools_tab();
        } else if self.esc_quit_armed {
            self.running = false;
        } else {
            self.esc_quit_armed = true;
            self.status_message = "Çıkmak için tekrar Esc'ye veya q'ya bas.".into();
        }
    }

    /// Arama modundaki tuşları işler.
    pub(super) fn handle_search_key(
        &mut self,
        key: crossterm::event::KeyEvent,
    ) -> Result<(), NovaError> {
        use crossterm::event::KeyCode;

        match key.code {
            KeyCode::Esc => {
                // İlk Esc aramayı kapatır; uygulama açık kalır.
                self.search_active = false;
                self.search_query.clear();
                self.status_message = "Arama iptal edildi.".into();
            }
            KeyCode::Enter => {
                // Enter aramayı kapatır ve sonuçlara odaklanır.
                self.search_active = false;
                self.focus = self.search_target_focus();
                if self.search_query.is_empty() {
                    self.status_message = "Arama temizlendi.".into();
                } else {
                    let count = self.search_result_count();
                    self.status_message = format!("'{}' için {} sonuç", self.search_query, count);
                }
            }
            KeyCode::Backspace => {
                self.search_query.pop();
                self.reset_tool_selection();
            }
            KeyCode::Down => {
                self.focus = self.search_target_focus();
                self.move_down();
            }
            KeyCode::Up => {
                self.focus = self.search_target_focus();
                self.move_up();
            }
            KeyCode::Char(c) => {
                self.search_query.push(c);
                self.reset_tool_selection();
            }
            _ => {}
        }
        Ok(())
    }
}
