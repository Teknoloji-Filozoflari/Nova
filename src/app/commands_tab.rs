//! Komut Rehberi sekmesi: modlar, süzgeçler, görevler, kavramlar, kontrol listesi, hızlı
//! referans ve komut kartı. Komutlar hiçbir zaman otomatik çalıştırılmaz.

use super::*;

impl App {
    /// Komut Rehberi fare tıklaması (mod / grup / liste / yan detay).
    pub(super) fn handle_commands_mouse_click(
        &mut self,
        x: u16,
        y: u16,
        areas: crate::ui::ClickAreas,
    ) {
        use crate::ui::list_index_at_y;

        let panel_top = areas.content_top;
        let panel_h = areas.content_height;
        // Geniş: [grup] | liste [| yan detay] — rotalar üst satırda.
        if areas.wide {
            let grouped = self.commands_mode.needs_group_column();
            let mut cursor = 0u16;
            let list_end = if areas.commands_detail_side {
                areas.commands_list_end_x
            } else {
                u16::MAX
            };

            if grouped && areas.commands_group_w > 0 {
                let group_end = cursor.saturating_add(areas.commands_group_w);
                if x < group_end {
                    let n = self.commands_group_len();
                    if let Some(row) =
                        list_index_at_y(y, panel_top, panel_h, self.commands_category_index, n)
                    {
                        self.commands_category_index = row;
                        self.commands_entry_index = 0;
                        self.commands_task_drill = None;
                        self.focus = PanelFocus::CommandsCategory;
                    }
                    return;
                }
                cursor = group_end;
            }

            if x < list_end || x >= cursor {
                let n = self.commands_list_len();
                let row = if self.commands_mode.is_quick_reference() {
                    // Hızlı referans: tablo kenarlıksız ve kendi penceresini
                    // kaydırır — genel liste eşlemesi kullanılmaz. Tablo
                    // yerleşimi çizimle aynı hesaptan gelir.
                    crate::ui::quick_reference::row_index_at_y(
                        y,
                        areas.commands_quick_top,
                        areas.commands_quick_height,
                        self.commands_entry_index,
                        n,
                    )
                } else {
                    list_index_at_y(y, panel_top, panel_h, self.commands_entry_index, n)
                };
                if let Some(row) = row {
                    self.commit_commands_guide();
                    self.commands_entry_index = row;
                    self.focus = PanelFocus::CommandsList;
                    self.show_selected_command_info();
                }
            }
            // Sağ detay tıklaması: yalnızca odak (bağlantı yok).
        } else {
            let n = self.commands_list_len();
            let row = if self.commands_mode.is_quick_reference() {
                crate::ui::quick_reference::row_index_at_y(
                    y,
                    areas.commands_quick_top,
                    areas.commands_quick_height,
                    self.commands_entry_index,
                    n,
                )
            } else {
                list_index_at_y(y, panel_top, panel_h, self.commands_entry_index, n)
            };
            if let Some(row) = row {
                self.commands_entry_index = row;
                self.focus = PanelFocus::CommandsList;
            }
        }
    }

    /// Komut Rehberi'nde Esc: bir seviye yukarı çıkar. Gidilecek seviye
    /// yoksa `false` döner (Esc ortak geri adımlarla sürer).
    pub(super) fn commands_esc_back(&mut self) -> bool {
        if self.commands_task_drill.is_some() {
            // Görev drill-down'dan komut listesine çık — çalıştırma yok.
            self.commands_task_drill = None;
            self.commands_entry_index = 0;
            self.status_message = self
                .ui_lang()
                .t(crate::i18n::Msg::CommandsStatusTaskBack)
                .to_string();
        } else if self.commands_quick_card {
            // Hızlı referans: kart şeridini kapat, tabloya dön.
            self.close_quick_reference_card();
        } else if self.commands_guide_committed {
            // Progressive breadcrumb: grup/liste seviyesinden moda geri.
            self.commands_guide_committed = false;
            self.focus = PanelFocus::CommandsSource;
            self.status_message = self
                .ui_lang()
                .t(crate::i18n::Msg::CommandsStatusNavBack)
                .to_string();
        } else {
            return false;
        }
        true
    }

    /// Seçili banka komutunun favorisini değiştirir (PATH / Mağaza / görev değil).
    pub(super) fn toggle_selected_command_favorite(&mut self) {
        if self.commands_mode == CommandsBrowseMode::SystemPath {
            self.status_message =
                "Favori yalnız katalog komutlarında (Sistemimde Bulunan değil).".into();
            return;
        }
        if self.commands_list_shows_tasks() {
            self.status_message = "Favori görev satırında değil; önce komuta gir (Enter).".into();
            return;
        }
        let cmds = self.filtered_bank_commands();
        if cmds.is_empty() {
            self.status_message = "Favorilenecek banka komutu yok.".into();
            return;
        }
        let idx = self.commands_entry_index.min(cmds.len() - 1);
        let id = cmds[idx].id.clone();
        let name = cmds[idx].name.clone();
        let now_fav = if self.state.file.command_favorites.contains(&id) {
            self.state.file.command_favorites.remove(&id);
            false
        } else {
            self.state.file.command_favorites.insert(id.clone());
            true
        };
        if let Err(msg) = self.persist_state() {
            self.status_message = format!("Hata: komut favorisi kaydedilemedi ({msg})");
            return;
        }
        self.status_message = if now_fav {
            format!("★ Banka favorisi: {name} (araç/Mağaza favorisi değil)")
        } else {
            format!("☆ Banka favorisi kaldırıldı: {name}")
        };
    }

    /// Banka komutu favori mi?
    pub fn is_command_favorite(&self, id: &str) -> bool {
        self.state.file.command_favorites.contains(id)
    }

    /// Komut Rehberi sekmesine geçer (`g` kısayolu).
    ///
    /// Görev odaklı IA: Başlangıç → görev → bağlam → tüm komutlar → PATH.
    /// Mağaza kataloğu buraya karışmaz; komutlar otomatik çalıştırılmaz.
    pub fn select_commands_tab(&mut self) {
        self.set_tab(Tab::Commands);
        self.commands_mode = CommandsBrowseMode::Start;
        self.commands_category_index = 0;
        self.commands_entry_index = 0;
        self.commands_task_drill = None;
        self.commands_guide_committed = false;
        self.seed_commands_host_filters_if_needed();
        self.refresh_local_commands_stub();
        self.focus = PanelFocus::CommandsList;
        self.apply_saved_commands_level();
        let chips = self.commands_filters.summary_chips();
        if chips.is_empty() {
            self.status_message = self
                .ui_lang()
                .t(crate::i18n::Msg::CommandsStatusOpened)
                .to_string();
        } else {
            self.status_message = format!(
                "{} · {} · {}",
                self.ui_lang().t(crate::i18n::Msg::CommandsStatusOpened),
                self.ui_lang()
                    .t(crate::i18n::Msg::CommandsHostFilterDefault),
                chips.join(" ")
            );
        }
    }

    /// Güvenilir host OS/distro’yu düzenlenebilir süzgeç varsayılanı yap (bir kez).
    pub(super) fn seed_commands_host_filters_if_needed(&mut self) {
        if self.commands_host_filter_seeded {
            return;
        }
        self.commands_host_filter_seeded = true;
        let distros = commands::bank_distro_values(&self.commands_bank.commands);
        let (os, distro) = commands::host_filter_defaults(&distros);
        // Yalnız boş süzgeçte uygula — kullanıcının önceki seçimini ezme.
        if self.commands_filters.os.is_none() {
            self.commands_filters.os = os;
        }
        if self.commands_filters.distro.is_none() {
            self.commands_filters.distro = distro;
        }
    }

    /// Yerel PATH keşfini yeniler (bank eşleşmesi yalnız `bank_id`).
    pub fn refresh_local_commands(&mut self) {
        self.commands_local = commands::local::discover_path(
            Some(&self.commands_bank),
            commands::local::DEFAULT_PATH_DISCOVERY_LIMIT,
        );
    }

    /// Eski ad — [`Self::refresh_local_commands`].
    pub fn refresh_local_commands_stub(&mut self) {
        self.refresh_local_commands();
    }

    /// Dual-concept kaynak (PATH keşfi ↔ banka).
    pub fn commands_source(&self) -> CommandsSource {
        self.commands_mode.source()
    }

    /// Banka kategorileri (sıralı, tekil) — Tüm komutlar modu.
    pub fn commands_bank_categories(&self) -> Vec<&str> {
        bank_categories(&self.commands_bank)
    }

    /// Gezinme modunu değiştirir; liste/grup seçimini sıfırlar.
    pub fn set_commands_mode(&mut self, mode: CommandsBrowseMode) {
        self.commands_mode = mode;
        self.commands_category_index = 0;
        self.commands_entry_index = 0;
        self.commands_task_drill = None;
        self.commands_guide_committed = false;
        self.commands_detail_scroll = 0;
        // Kart şeridi yalnız hızlı referansta geçerli.
        if mode != CommandsBrowseMode::QuickReference {
            self.commands_quick_card = false;
        }
        if mode == CommandsBrowseMode::SystemPath {
            self.refresh_local_commands_stub();
        }
    }

    /// Rota satırından bir rota seçer ve odağı içeriğe taşır.
    pub fn select_commands_route(&mut self, index: usize) {
        if index >= CommandsBrowseMode::ALL.len() {
            return;
        }
        self.set_commands_mode(CommandsBrowseMode::from_index(index));
        self.commands_guide_committed = false;
        self.focus = if self.commands_mode.needs_group_column() {
            PanelFocus::CommandsCategory
        } else {
            PanelFocus::CommandsList
        };
    }

    /// İlk açılış seviye sorusu henüz yanıtlanmadıysa gösterir.
    ///
    /// Yalnızca `main` çağırır; testler ve başka modallar etkilenmez.
    pub fn open_onboarding_if_needed(&mut self) {
        if !self.state.file.onboarding_done && matches!(self.modal, modal::Modal::None) {
            self.modal = modal::Modal::Onboarding { index: 0 };
        }
    }

    /// Seviye sorusunu kapatır ve yanıtı kalıcı olarak kaydeder.
    ///
    /// Ekran değişmez: Nova her zaman Araçlarım'da açılır. Kayıtlı seviye,
    /// Komutlar ilk açıldığında uygulanır (bkz. [`Self::apply_saved_commands_level`]).
    /// 0 → Başlangıç rotası, 1 → Tüm komutlar + orta seviye,
    /// 2 → Tüm komutlar + ileri seviye. `None` (Esc) yalnızca geçer.
    pub fn finish_onboarding(&mut self, choice: Option<usize>) {
        self.modal = modal::Modal::None;
        self.state.file.onboarding_done = true;
        if let Some(choice) = choice {
            self.state.file.commands_level = Some(choice.min(2) as u8);
        }
        let saved = self.persist_state();
        self.status_message = match (choice, saved) {
            (_, Err(e)) => e,
            (Some(_), Ok(())) => {
                "Seviyen kaydedildi. Komutlar (G) bu seviyeden başlayacak; soru bir daha sorulmayacak."
                    .into()
            }
            (None, Ok(())) => "Seviye sorusu geçildi; bir daha sorulmayacak.".into(),
        };
    }

    /// Kayıtlı seviyeyi Komutlar'a uygular (oturumda bir kez).
    pub(super) fn apply_saved_commands_level(&mut self) {
        if self.commands_level_applied {
            return;
        }
        self.commands_level_applied = true;
        let Some(level) = self.state.file.commands_level else {
            return;
        };
        self.commands_filters.learning = commands::LearningLevelFilter::All;
        match level {
            0 => self.select_commands_route(0),
            _ => {
                let idx = CommandsBrowseMode::ALL
                    .iter()
                    .position(|m| *m == CommandsBrowseMode::AllCommands)
                    .unwrap_or(0);
                self.select_commands_route(idx);
                self.commands_filters.learning = if level == 1 {
                    commands::LearningLevelFilter::Intermediate
                } else {
                    commands::LearningLevelFilter::Advanced
                };
                // Seviye süzgecinde boş kalmayan ilk kategoriyi seç.
                for i in 0..self.commands_group_len() {
                    self.commands_category_index = i;
                    self.commands_entry_index = 0;
                    if self.commands_list_len() > 0 {
                        break;
                    }
                }
                self.focus = PanelFocus::CommandsList;
            }
        }
    }

    /// Araç kartından komut kartına: aracın programıyla eşleşen banka komutu.
    pub fn bank_command_for_tool(
        &self,
        entry: &crate::catalog::CatalogEntry,
    ) -> Option<&commands::CommandEntry> {
        let exe = std::path::Path::new(entry.executable.trim())
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("");
        [exe, entry.id.as_str()]
            .into_iter()
            .filter(|n| !n.is_empty())
            .find_map(|n| self.commands_bank.find_by_id_or_name(n))
    }

    /// Komut kartından araç kartına: bu komutu çalıştıran kurulu araç.
    pub fn launcher_tool_for_command(
        &self,
        cmd: &commands::CommandEntry,
    ) -> Option<&crate::catalog::CatalogEntry> {
        self.catalog.entries().iter().find(|e| {
            e.status == crate::detection::InstalledStatus::Installed
                && !self.hidden.contains(&e.id)
                && self
                    .bank_command_for_tool(e)
                    .is_some_and(|c| c.id == cmd.id)
        })
    }

    /// Komut sekmesinde seçili banka komutu (görev / kavram satırı değilse).
    pub fn selected_bank_command(&self) -> Option<&commands::CommandEntry> {
        if self.tab != Tab::Commands
            || self.commands_mode == CommandsBrowseMode::SystemPath
            || self.commands_list_shows_tasks()
            || self.commands_list_shows_concepts()
        {
            return None;
        }
        let cmds = self.filtered_bank_commands();
        cmds.get(self.commands_entry_index.min(cmds.len().saturating_sub(1)))
            .copied()
    }

    /// Banka komutunun kartını açar: Tüm komutlar → kategorisi → komut.
    pub fn open_command_card(&mut self, id: &str) -> bool {
        let Some(category) = self
            .commands_bank
            .find_by_id_or_name(id)
            .map(|c| (c.id.clone(), c.category.clone()))
        else {
            return false;
        };
        let (cmd_id, cat) = category;
        self.search_query.clear();
        self.search_active = false;
        self.select_commands_tab();
        self.command_favorite_only = false;
        let idx = CommandsBrowseMode::ALL
            .iter()
            .position(|m| *m == CommandsBrowseMode::AllCommands)
            .unwrap_or(0);
        self.select_commands_route(idx);
        if let Some(ci) = self
            .commands_bank_categories()
            .iter()
            .position(|c| *c == cat)
        {
            self.commands_category_index = ci;
        }
        let find = |app: &Self| {
            app.filtered_bank_commands()
                .iter()
                .position(|c| c.id == cmd_id)
        };
        // Süzgeç komutu gizliyorsa süzgeçleri temizle (kart yine açılsın).
        let found = find(self).or_else(|| {
            self.commands_filters.clear();
            find(self)
        });
        if let Some(ei) = found {
            self.commands_entry_index = ei;
        }
        self.commands_detail_scroll = 0;
        self.focus = PanelFocus::CommandsList;
        true
    }

    /// `K`: araç kartı ↔ komut kartı arasında geçiş.
    pub(super) fn jump_between_tool_and_command(&mut self) {
        if self.tab == Tab::Commands {
            let target = self
                .selected_bank_command()
                .and_then(|c| self.launcher_tool_for_command(c))
                .map(|e| e.id.clone());
            match target {
                Some(id) => {
                    self.open_tool_in_launcher(&id);
                }
                None => {
                    self.status_message = "Bu komut Araçlarım'da kurulu bir araç değil.".into();
                }
            }
        } else if !matches!(self.tab, Tab::Store | Tab::Settings) {
            let target = self
                .selected_tool()
                .and_then(|e| self.bank_command_for_tool(e))
                .map(|c| c.id.clone());
            match target {
                Some(id) => {
                    self.open_command_card(&id);
                }
                None => {
                    self.status_message = "Bu araç için Komut Rehberi'nde kart yok.".into();
                }
            }
        }
    }

    /// Komut PATH'te var mı? Sonuç önbelleğe alınır (çizim her karede sorar).
    pub fn command_on_path(&self, name: &str) -> bool {
        let name = name.trim();
        if name.is_empty() || name.contains(['/', '\\', ' ']) {
            return false;
        }
        if let Some(v) = self.command_on_path_cache.borrow().get(name) {
            return *v;
        }
        let found = which::which(name).is_ok();
        self.command_on_path_cache
            .borrow_mut()
            .insert(name.to_string(), found);
        found
    }

    /// Bu bilgisayarın dağıtımına uyan kurulum komutu (yoksa `None`).
    pub fn command_install_line(&self, cmd: &crate::commands::CommandEntry) -> Option<String> {
        let distro = self.host_distro.as_deref()?;
        commands::install_line::install_line_for(cmd, distro)
    }

    /// Gezinme (mod) sütunu çizilsin mi? Commit sonrası breadcrumb'a alınır.
    ///
    /// Geniş ekranda gezinme sütunu yoktur: rotalar başlık altındaki satırdadır.
    pub fn commands_mode_panel_visible(&self) -> bool {
        self.narrow_mode
            && (!self.commands_mode.needs_group_column() || !self.commands_guide_committed)
    }

    /// Gruplu modda liste/detaya inince mod panelini breadcrumb'a alır (max 3 panel).
    pub fn commit_commands_guide(&mut self) {
        if self.commands_mode.needs_group_column() {
            self.commands_guide_committed = true;
            if self.focus == PanelFocus::CommandsSource {
                self.focus = PanelFocus::CommandsCategory;
            }
        }
    }

    pub(super) fn maybe_commit_commands_guide_on_focus(&mut self) {
        if self.tab != Tab::Commands {
            return;
        }
        if matches!(
            self.focus,
            PanelFocus::CommandsList | PanelFocus::CommandsDetail
        ) {
            self.commit_commands_guide();
        }
    }

    /// Progressive breadcrumb (mod › grup › görev).
    pub fn commands_breadcrumb(&self) -> String {
        use crate::i18n::Msg;
        let lang = self.ui_lang();
        let sep = lang.t(Msg::CommandsBreadcrumbSep);
        let mut parts =
            vec![crate::i18n::commands_mode_label(self.commands_mode, lang).to_string()];
        if self.commands_mode.needs_group_column() {
            let group = match self.commands_mode {
                CommandsBrowseMode::ByTask => self
                    .commands_bank
                    .task_categories()
                    .get(self.commands_category_index)
                    .map(|c| lang.bank_category(c).to_string()),
                CommandsBrowseMode::Context => self
                    .commands_bank
                    .profiles
                    .get(self.commands_category_index)
                    .map(|p| p.name.pick(lang.id()).to_string()),
                CommandsBrowseMode::AllCommands => self
                    .commands_bank_categories()
                    .get(self.commands_category_index)
                    .copied()
                    .map(|c| lang.bank_category(c).to_string()),
                _ => None,
            };
            if let Some(g) = group {
                parts.push(g);
            }
        }
        if let Some(ref tid) = self.commands_task_drill {
            if let Some(task) = self.commands_bank.find_task(tid) {
                parts.push(task.name.pick(lang.id()).to_string());
            }
        }
        parts.join(sep)
    }

    /// Grup sütunu satır sayısı.
    pub fn commands_group_len(&self) -> usize {
        match self.commands_mode {
            CommandsBrowseMode::ByTask => self.commands_bank.task_categories().len(),
            CommandsBrowseMode::Context => self.commands_bank.profiles.len(),
            CommandsBrowseMode::AllCommands => self.commands_bank_categories().len(),
            _ => 0,
        }
    }

    /// Liste satır sayısı (görev / komut / checklist / PATH).
    pub fn commands_list_len(&self) -> usize {
        if self.commands_mode == CommandsBrowseMode::SystemPath {
            self.filtered_local_commands().len()
        } else if self.commands_mode == CommandsBrowseMode::ServerSecurity {
            self.filtered_checklist_steps().len()
        } else if self.commands_list_shows_tasks() {
            self.filtered_tasks().len()
        } else if self.commands_list_shows_concepts() {
            self.filtered_concepts().len()
        } else {
            self.filtered_bank_commands().len()
        }
    }

    /// Liste şu an görev satırları mı gösteriyor?
    pub fn commands_list_shows_tasks(&self) -> bool {
        self.commands_mode == CommandsBrowseMode::ByTask && self.commands_task_drill.is_none()
    }

    /// Başlangıç: konu (konsept) listesi — arama yokken.
    pub fn commands_list_shows_concepts(&self) -> bool {
        self.commands_mode == CommandsBrowseMode::Start && self.search_query.is_empty()
    }

    /// Başlangıç konuları (konseptler); arama/süzgeç dürüstçe boş bırakabilir.
    pub fn filtered_concepts(&self) -> Vec<&commands::ConceptEntry> {
        let mut concepts: Vec<&commands::ConceptEntry> = self
            .commands_bank
            .concepts
            .iter()
            .filter(|c| {
                !self.hide_command_drafts()
                    || c.verification.status != commands::VerificationStatus::Draft
            })
            .collect();
        if !self.search_query.is_empty() {
            let q = self.search_query.to_ascii_lowercase();
            let lang = self.ui_lang().id();
            concepts.retain(|c| {
                c.id.to_ascii_lowercase().contains(&q)
                    || c.title.pick(lang).to_ascii_lowercase().contains(&q)
                    || c.summary.pick(lang).to_ascii_lowercase().contains(&q)
                    || c.tags.iter().any(|t| t.to_ascii_lowercase().contains(&q))
                    || c.related_commands
                        .iter()
                        .any(|id| id.to_ascii_lowercase().contains(&q))
            });
        }
        // Öğrenme yolu sırası (start_learning ile aynı PATH_ORDER önceliği).
        const PATH_ORDER: &[&str] = &[
            "terminal-basics",
            "path",
            "shell-pipes-redirection",
            "permissions",
            "networking-basics",
            "json-data",
            "package-managers",
            "storage",
            "systemd",
            "debugging",
        ];
        concepts.sort_by_key(|c| {
            PATH_ORDER
                .iter()
                .position(|id| *id == c.id)
                .unwrap_or(usize::MAX)
        });
        concepts
    }

    /// Sunucu güvenlik kontrol listesi adımları.
    pub fn filtered_checklist_steps(&self) -> Vec<commands::ChecklistStepView> {
        let mut steps = commands::server_security_steps(&self.commands_bank);
        if self.search_query.is_empty() {
            return steps;
        }
        let q = self.search_query.to_ascii_lowercase();
        let lang = self.ui_lang().id();
        steps.retain(|s| {
            s.id.to_ascii_lowercase().contains(&q)
                || s.title.pick(lang).to_ascii_lowercase().contains(&q)
                || s.summary.pick(lang).to_ascii_lowercase().contains(&q)
                || s.related_commands
                    .iter()
                    .any(|c| c.to_ascii_lowercase().contains(&q))
        });
        steps
    }

    /// Checklist adım durumu (yerel state; yoksa unchecked).
    pub fn checklist_step_state(
        &self,
        step: &commands::ChecklistStepView,
    ) -> commands::ChecklistStepState {
        use commands::ChecklistStepState;
        match self
            .state
            .file
            .command_checklist
            .get(&step.state_key_for(&self.checklist_target))
            .map(|s| s.as_str())
        {
            Some("ok") => ChecklistStepState::Ok,
            Some("review") => ChecklistStepState::Review,
            Some("na") => ChecklistStepState::Na,
            _ => ChecklistStepState::Unchecked,
        }
    }

    pub(super) fn cycle_selected_checklist_state(&mut self) {
        let steps = self.filtered_checklist_steps();
        let Some(step) = steps
            .get(self.commands_entry_index.min(steps.len().saturating_sub(1)))
            .cloned()
        else {
            self.status_message = "Kontrol listesi boş.".into();
            return;
        };
        let next = self.checklist_step_state(&step).next();
        let key = step.state_key_for(&self.checklist_target);
        if next == commands::ChecklistStepState::Unchecked {
            self.state.file.command_checklist.remove(&key);
        } else {
            self.state
                .file
                .command_checklist
                .insert(key, next.as_str().to_string());
        }
        let lang = self.ui_lang().id();
        let _ = self.persist_state();
        self.status_message = format!(
            "{}: {} → {}",
            self.ui_lang().t(crate::i18n::Msg::CommandsChecklistStatus),
            step.title.pick(lang),
            next.label(lang)
        );
    }

    /// Etkin checklist hedefinin görünen adı (varsayılan dil ile yerelleşir).
    pub fn checklist_target_display_name(&self) -> String {
        let lang = self.ui_lang();
        match self.state.checklist_target_by_id(&self.checklist_target) {
            Some(t)
                if t.id == commands::CHECKLIST_DEFAULT_TARGET
                    && commands::is_default_checklist_target_name(&t.name) =>
            {
                lang.t(crate::i18n::Msg::CommandsChecklistTargetThisDevice)
                    .to_string()
            }
            Some(t) => t.name.clone(),
            None if self.checklist_target == commands::CHECKLIST_DEFAULT_TARGET => lang
                .t(crate::i18n::Msg::CommandsChecklistTargetThisDevice)
                .to_string(),
            None => self.checklist_target.clone(),
        }
    }

    pub(super) fn checklist_target_cursor(&self) -> usize {
        self.state
            .checklist_targets()
            .iter()
            .position(|t| t.id == self.checklist_target)
            .unwrap_or(0)
    }

    pub(super) fn open_checklist_target_picker(&mut self) {
        self.state.ensure_checklist_targets(self.ui_lang().id());
        self.modal = modal::Modal::ChecklistTargetPicker {
            index: self.checklist_target_cursor(),
        };
    }

    pub(super) fn activate_checklist_target_at(&mut self, index: usize) {
        let Some(target) = self.state.checklist_targets().get(index).cloned() else {
            self.status_message = self
                .ui_lang()
                .t(crate::i18n::Msg::CommandsChecklistTargetEmpty)
                .to_string();
            return;
        };
        self.checklist_target = target.id.clone();
        self.state.set_prefs_checklist_target(&target.id);
        let _ = self.persist_state();
        self.status_message = format!(
            "{}: {}",
            self.ui_lang()
                .t(crate::i18n::Msg::CommandsChecklistTargetActive),
            self.checklist_target_display_name()
        );
    }

    pub(super) fn cycle_commands_os_filter(&mut self) {
        if self.commands_mode == CommandsBrowseMode::SystemPath {
            self.status_message = "OS süzgeci yalnız bankada (PATH değil).".into();
            return;
        }
        let values = commands::bank_os_values(&self.commands_bank.commands);
        self.commands_filters.os = commands::cycle_optional(&self.commands_filters.os, &values);
        self.after_commands_filter_change();
    }

    pub(super) fn cycle_commands_distro_filter(&mut self) {
        if self.commands_mode == CommandsBrowseMode::SystemPath {
            self.status_message = "Distro süzgeci yalnız bankada.".into();
            return;
        }
        let values = commands::bank_distro_values(&self.commands_bank.commands);
        self.commands_filters.distro =
            commands::cycle_optional(&self.commands_filters.distro, &values);
        self.after_commands_filter_change();
    }

    pub(super) fn cycle_commands_shell_filter(&mut self) {
        if self.commands_mode == CommandsBrowseMode::SystemPath {
            self.status_message = "Shell süzgeci yalnız bankada.".into();
            return;
        }
        let values = commands::bank_shell_values(&self.commands_bank.commands);
        self.commands_filters.shell =
            commands::cycle_optional(&self.commands_filters.shell, &values);
        self.after_commands_filter_change();
    }

    pub(super) fn cycle_commands_learning_filter(&mut self) {
        if self.commands_mode == CommandsBrowseMode::SystemPath {
            self.status_message = "Seviye süzgeci yalnız bankada.".into();
            return;
        }
        self.commands_filters.learning = self.commands_filters.learning.next();
        self.after_commands_filter_change();
    }

    pub(super) fn cycle_commands_risk_filter(&mut self) {
        if self.commands_mode == CommandsBrowseMode::SystemPath {
            self.status_message = "Risk süzgeci yalnız bankada.".into();
            return;
        }
        self.commands_filters.risk = commands::cycle_risk(self.commands_filters.risk);
        self.after_commands_filter_change();
    }

    pub(super) fn cycle_commands_profile_filter(&mut self) {
        if self.commands_mode == CommandsBrowseMode::SystemPath {
            self.status_message = "Profil süzgeci yalnız bankada.".into();
            return;
        }
        let values: Vec<String> = self
            .commands_bank
            .profiles
            .iter()
            .map(|p| p.id.clone())
            .collect();
        self.commands_filters.profile =
            commands::cycle_optional(&self.commands_filters.profile, &values);
        self.after_commands_filter_change();
    }

    pub(super) fn after_commands_filter_change(&mut self) {
        self.commands_entry_index = 0;
        self.commands_detail_scroll = 0;
        let chips = self.commands_filters.summary_chips();
        if chips.is_empty() {
            self.status_message = self
                .ui_lang()
                .t(crate::i18n::Msg::CommandsFilterCleared)
                .to_string();
        } else {
            self.status_message = format!(
                "{} · {}",
                self.ui_lang().t(crate::i18n::Msg::CommandsFilterHint),
                chips.join(" ")
            );
        }
    }

    /// Banka komutları — moda göre süzülür; Local ile birleştirilmez.
    ///
    /// Arama doluyken Tüm komutlar / Başlangıç / bağlamda geniş tarama;
    /// boşken moda özgü küme. Favori süzgeci yalnız komut listelerinde.
    pub fn filtered_bank_commands(&self) -> Vec<&commands::CommandEntry> {
        let searching = !self.search_query.is_empty();
        let mode = self.commands_mode;
        let start_order = if mode == CommandsBrowseMode::Start && !searching {
            commands::start_learning_command_ids(&self.commands_bank)
        } else {
            Vec::new()
        };
        let start_ids: std::collections::BTreeSet<&str> =
            start_order.iter().map(|s| s.as_str()).collect();
        let profile_cmd_ids = if mode == CommandsBrowseMode::Context && !searching {
            self.context_related_command_ids()
        } else {
            std::collections::BTreeSet::new()
        };
        let drill_ids: std::collections::BTreeSet<&str> =
            if let Some(ref tid) = self.commands_task_drill {
                self.commands_bank
                    .find_task(tid)
                    .map(|t| t.related_commands.iter().map(|s| s.as_str()).collect())
                    .unwrap_or_default()
            } else {
                std::collections::BTreeSet::new()
            };
        let cats = self.commands_bank_categories();
        let cat = cats
            .get(self.commands_category_index)
            .copied()
            .unwrap_or("");

        let profile_filter_ids: std::collections::BTreeSet<&str> =
            if let Some(ref pid) = self.commands_filters.profile {
                self.commands_bank
                    .find_profile(pid)
                    .map(|p| p.related_commands.iter().map(|s| s.as_str()).collect())
                    .unwrap_or_default()
            } else {
                std::collections::BTreeSet::new()
            };

        // Niyetle arama: "dosya nasıl sıkıştırılır" gibi cümleler için puan.
        let intent_scores: std::collections::HashMap<&str, u32> = if searching {
            self.commands_bank
                .commands
                .iter()
                .map(|c| (c.id.as_str(), commands::intent_score(c, &self.search_query)))
                .collect()
        } else {
            std::collections::HashMap::new()
        };
        let intent_of = |c: &commands::CommandEntry| -> u32 {
            intent_scores.get(c.id.as_str()).copied().unwrap_or(0)
        };
        // Yalnız niyetle eşleşenler için eşik: en iyi puanın yarısı — "dosya"
        // gibi tek ortak kelime tüm dosya komutlarını listeye dökmesin.
        let intent_floor = intent_scores
            .values()
            .copied()
            .max()
            .map(|best| (best / 2).max(commands::MIN_INTENT_SCORE))
            .unwrap_or(commands::MIN_INTENT_SCORE);

        let mut cmds: Vec<&commands::CommandEntry> = self
            .commands_bank
            .commands
            .iter()
            .filter(|c| {
                if mode == CommandsBrowseMode::ServerSecurity
                    || mode == CommandsBrowseMode::SystemPath
                {
                    return false;
                }
                if !self.bank_command_passes_filters(c) {
                    return false;
                }
                if !profile_filter_ids.is_empty()
                    && !profile_filter_ids.contains(c.id.as_str())
                    && !profile_filter_ids.contains(c.name.as_str())
                {
                    return false;
                }
                if !self.matches_command_search(c) && intent_of(c) < intent_floor {
                    return false;
                }
                if mode == CommandsBrowseMode::QuickReference {
                    // Hızlı referans: tüm banka + bölüm süzgeci (arama zaten uygulandı).
                    return match &self.commands_quick_category {
                        Some(cat) => c.category.eq_ignore_ascii_case(cat),
                        None => true,
                    };
                }
                if searching {
                    // Arama: katalog genelinde (PATH / checklist değil).
                    return true;
                }
                match mode {
                    CommandsBrowseMode::Start => {
                        start_ids.contains(c.id.as_str()) || start_ids.contains(c.name.as_str())
                    }
                    CommandsBrowseMode::ByTask => {
                        !drill_ids.is_empty()
                            && (drill_ids.contains(c.id.as_str())
                                || drill_ids.contains(c.name.as_str()))
                    }
                    CommandsBrowseMode::Context => {
                        profile_cmd_ids.contains(c.id.as_str())
                            || profile_cmd_ids.contains(c.name.as_str())
                    }
                    CommandsBrowseMode::AllCommands => c.category == cat,
                    CommandsBrowseMode::ServerSecurity | CommandsBrowseMode::SystemPath => false,
                    CommandsBrowseMode::QuickReference => true,
                }
            })
            .collect();

        // Başlangıç: öğrenme sırasını koru.
        if mode == CommandsBrowseMode::Start && !searching {
            cmds.sort_by_key(|c| {
                start_order
                    .iter()
                    .position(|id| id == &c.id || id == &c.name)
                    .unwrap_or(usize::MAX)
            });
        }
        // Hızlı referans: alfabetik — tablo okunabilirliği (komut adı).
        if mode == CommandsBrowseMode::QuickReference {
            cmds.sort_by(|a, b| a.name.cmp(&b.name).then(a.id.cmp(&b.id)));
        }
        // Aramada en iyi eşleşme üste: tam ad, sonra adla başlayan, sonra diğerleri.
        if searching {
            let q = self.search_query.trim().to_lowercase();
            let rank = |c: &commands::CommandEntry| {
                let name = c.name.to_lowercase();
                if name == q || c.aliases.iter().any(|a| a.to_lowercase() == q) {
                    0u8
                } else if name.starts_with(&q) {
                    1
                } else if name.contains(&q) {
                    2
                } else {
                    3
                }
            };
            // Aynı kovada niyet puanı yüksek olan üste (cümle sorguları).
            cmds.sort_by_key(|c| (rank(c), std::cmp::Reverse(intent_of(c))));
        }
        cmds
    }

    /// Hızlı referans tablosunun bölüm süzgeç değerleri (`Tümü` + banka kategorileri).
    pub fn quick_reference_categories(&self) -> Vec<Option<String>> {
        let mut out: Vec<Option<String>> = vec![None];
        for cat in self.commands_bank_categories() {
            out.push(Some(cat.to_string()));
        }
        out
    }

    /// Bölüm süzgecini döngüle (`Tümü` → ilk kategori → … → `Tümü`).
    pub fn cycle_quick_reference_category(&mut self) {
        let values = self.quick_reference_categories();
        let current = self.commands_quick_category.clone();
        let next = values
            .iter()
            .position(|v| *v == current)
            .map(|i| values[(i + 1) % values.len()].clone())
            .unwrap_or(None);
        self.commands_quick_category = next;
        self.commands_entry_index = 0;
        self.commands_detail_scroll = 0;
        let lang = self.ui_lang();
        let label = match &self.commands_quick_category {
            Some(cat) => lang.bank_category(cat).to_string(),
            None => lang.t(crate::i18n::Msg::CommandsQuickFilterAll).to_string(),
        };
        self.status_message = format!(
            "{}: {label}",
            lang.t(crate::i18n::Msg::CommandsQuickFilterSection)
        );
    }

    /// Hızlı referans kart şeridini aç/kapat (Enter).
    ///
    /// Tablo birincil görünümdür; kart açılınca tablo küçülür, komutun
    /// tam kartı (sözdizimi · seçenekler · örnekler · ipucu) alt şeritte
    /// çizilir.
    pub fn toggle_quick_reference_card(&mut self) {
        if self.commands_quick_card {
            self.close_quick_reference_card();
        } else {
            self.commands_quick_card = true;
            self.commands_detail_scroll = 0;
            self.focus = PanelFocus::CommandsDetail;
            self.status_message = self
                .ui_lang()
                .t(crate::i18n::Msg::CommandsQuickCardOpen)
                .to_string();
        }
    }

    /// Hızlı referans kart şeridini kapat (Esc) — tabloya dön.
    pub fn close_quick_reference_card(&mut self) {
        self.commands_quick_card = false;
        self.commands_detail_scroll = 0;
        self.focus = PanelFocus::CommandsList;
        self.status_message = self
            .ui_lang()
            .t(crate::i18n::Msg::CommandsQuickCardClose)
            .to_string();
    }

    /// Seçili görev kategorisindeki görevler (arama: tüm görevler).
    pub fn filtered_tasks(&self) -> Vec<&commands::TaskEntry> {
        let cats = self.commands_bank.task_categories();
        let cat = cats
            .get(self.commands_category_index)
            .copied()
            .unwrap_or("");
        let searching = !self.search_query.is_empty();
        let lang = self.ui_lang().id();
        let q = self.search_query.to_ascii_lowercase();
        self.commands_bank
            .tasks
            .iter()
            .filter(|t| {
                if self.hide_command_drafts()
                    && t.verification.status == commands::VerificationStatus::Draft
                {
                    return false;
                }
                if !searching && t.category != cat {
                    return false;
                }
                if !searching {
                    return true;
                }
                t.id.to_ascii_lowercase().contains(&q)
                    || t.name.pick(lang).to_ascii_lowercase().contains(&q)
                    || t.summary.pick(lang).to_ascii_lowercase().contains(&q)
                    || t.category.to_ascii_lowercase().contains(&q)
                    || t.tags
                        .iter()
                        .any(|tag| tag.to_ascii_lowercase().contains(&q))
                    || t.intent
                        .all_for_lang(lang)
                        .iter()
                        .any(|p| p.to_ascii_lowercase().contains(&q))
                    || self.commands_search_index.entries.iter().any(|e| {
                        e.entry_type == "task"
                            && e.id == t.id
                            && (e.name.as_ref().is_some_and(|n| n.matches_query(&q, lang))
                                || e.tags
                                    .iter()
                                    .any(|tag| tag.to_ascii_lowercase().contains(&q)))
                    })
            })
            .collect()
    }

    /// Seçili profillerin birleşik ilgili komut id'leri (hiç seçili değilse tüm profiller).
    pub(super) fn context_related_command_ids(&self) -> std::collections::BTreeSet<&str> {
        let mut ids = std::collections::BTreeSet::new();
        let selected = &self.commands_selected_profiles;
        for p in &self.commands_bank.profiles {
            if !selected.is_empty() && !selected.contains(&p.id) {
                continue;
            }
            for c in &p.related_commands {
                ids.insert(c.as_str());
            }
        }
        ids
    }

    /// Yerel PATH girişleri (arama süzgeçli) — bank verification süzgeci yok.
    pub fn filtered_local_commands(&self) -> Vec<&commands::LocalEntry> {
        self.commands_local
            .entries
            .iter()
            .filter(|e| {
                if self.search_query.is_empty() {
                    return true;
                }
                let q = self.search_query.to_ascii_lowercase();
                e.name.to_ascii_lowercase().contains(&q)
                    || e.path.to_ascii_lowercase().contains(&q)
                    || e.bank_id
                        .as_ref()
                        .map(|id| id.to_ascii_lowercase().contains(&q))
                        .unwrap_or(false)
            })
            .collect()
    }

    pub(super) fn matches_command_search(&self, cmd: &commands::CommandEntry) -> bool {
        if self.search_query.is_empty() {
            return true;
        }
        let q = self.search_query.to_ascii_lowercase();
        let lang = self.ui_lang().id();
        if cmd.id.to_ascii_lowercase().contains(&q)
            || cmd.name.to_ascii_lowercase().contains(&q)
            || cmd.category.to_ascii_lowercase().contains(&q)
            || cmd.summary.pick(lang).to_ascii_lowercase().contains(&q)
            || cmd.description.pick(lang).to_ascii_lowercase().contains(&q)
            || cmd.risk.as_str().contains(&q)
            || cmd.learning_level.as_str().contains(&q)
            || cmd.learning_level.label(lang).contains(&q)
            || cmd.verification.status.as_str().contains(&q)
            || cmd.tags.iter().any(|t| t.to_ascii_lowercase().contains(&q))
            || cmd
                .aliases
                .iter()
                .any(|a| a.to_ascii_lowercase().contains(&q))
            || cmd.flags.iter().any(|f| {
                f.flag.to_ascii_lowercase().contains(&q)
                    || f.meaning.pick(lang).to_ascii_lowercase().contains(&q)
            })
            || cmd
                .nova
                .concepts
                .iter()
                .any(|c| c.to_ascii_lowercase().contains(&q))
            || cmd
                .intent
                .all_for_lang(lang)
                .iter()
                .any(|p| p.to_ascii_lowercase().contains(&q))
            || cmd.examples.iter().any(|ex| {
                ex.command.to_ascii_lowercase().contains(&q)
                    || ex.title.pick(lang).to_ascii_lowercase().contains(&q)
                    || ex.explanation.pick(lang).to_ascii_lowercase().contains(&q)
            })
            || self.commands_bank.tasks.iter().any(|t| {
                t.related_commands
                    .iter()
                    .any(|id| id == &cmd.id || id == &cmd.name)
                    && (t.id.to_ascii_lowercase().contains(&q)
                        || t.name.pick(lang).to_ascii_lowercase().contains(&q)
                        || t.intent
                            .all_for_lang(lang)
                            .iter()
                            .any(|p| p.to_ascii_lowercase().contains(&q)))
            })
            || self.commands_bank.concepts.iter().any(|c| {
                c.related_commands
                    .iter()
                    .any(|id| id == &cmd.id || id == &cmd.name)
                    && (c.id.to_ascii_lowercase().contains(&q)
                        || c.title.pick(lang).to_ascii_lowercase().contains(&q)
                        || c.summary.pick(lang).to_ascii_lowercase().contains(&q))
            })
        {
            return true;
        }
        // search-index.json (ayrı kind) — intent/tag UI araması.
        self.commands_search_index.entries.iter().any(|e| {
            e.entry_type == "command"
                && e.id == cmd.id
                && (e.name.as_ref().is_some_and(|n| n.matches_query(&q, lang))
                    || e.tags.iter().any(|t| t.to_ascii_lowercase().contains(&q))
                    || e.category
                        .as_ref()
                        .map(|c| c.to_ascii_lowercase().contains(&q))
                        .unwrap_or(false)
                    || e.risk
                        .as_ref()
                        .map(|r| r.to_ascii_lowercase().contains(&q))
                        .unwrap_or(false)
                    || e.verification
                        .as_ref()
                        .map(|v| v.to_ascii_lowercase().contains(&q))
                        .unwrap_or(false))
        })
    }

    /// Komut Rehberi yan detay etkin mi?
    ///
    /// Gruplu + mod paneli açıkken yan detay 4. içerik paneli olur — kapalı
    /// (max 3); detay alt şeritte kalır. Commit sonrası Grup+Liste+Detay.
    pub fn commands_detail_side_active(&self) -> bool {
        let Some((w, _)) = self.terminal_size else {
            return false;
        };
        let panes = self.pane_widths();
        self.tab == Tab::Commands
            && w >= crate::ui::WIDE_MIN_WIDTH
            && crate::ui::commands_wide_cols(
                w,
                &panes,
                self.commands_mode.needs_group_column(),
                self.commands_mode.is_quick_reference(),
            )
            .detail_side
    }

    /// Liste satırında Enter: görev drill veya bilgi (asla çalıştırmaz).
    pub(super) fn activate_commands_list_item(&mut self) {
        if self.commands_mode == CommandsBrowseMode::QuickReference {
            // Hızlı referansta Enter kart şeridini açar/kapatır (tasarım-1).
            self.toggle_quick_reference_card();
            return;
        }
        if self.commands_mode == CommandsBrowseMode::ServerSecurity {
            let steps = self.filtered_checklist_steps();
            let Some(step) =
                steps.get(self.commands_entry_index.min(steps.len().saturating_sub(1)))
            else {
                self.status_message = "Kontrol listesi boş.".into();
                return;
            };
            let lang = self.ui_lang().id();
            let st = self.checklist_step_state(step);
            self.status_message = format!(
                "{} · {} · {} — {}",
                step.title.pick(lang),
                st.label(lang),
                step.risk.label(lang),
                self.ui_lang()
                    .t(crate::i18n::Msg::CommandsChecklistNeverScan)
            );
            return;
        }
        if self.commands_list_shows_tasks() {
            let (task_id, task_name) = {
                let tasks = self.filtered_tasks();
                let Some(task) = tasks
                    .get(self.commands_entry_index.min(tasks.len().saturating_sub(1)))
                    .copied()
                else {
                    self.status_message = "Seçili görev yok.".into();
                    return;
                };
                let lang = self.ui_lang().id();
                (task.id.clone(), task.name.pick(lang).to_string())
            };
            self.commands_task_drill = Some(task_id);
            self.commands_entry_index = 0;
            self.commit_commands_guide();
            self.status_message = format!(
                "{}: {task_name}",
                self.ui_lang().t(crate::i18n::Msg::CommandsStatusTaskDrill)
            );
            return;
        }
        self.show_selected_command_info();
    }

    /// Space / Enter ile profil çoklu seçim (Kullanım bağlamı).
    pub(super) fn toggle_commands_profile_or_noop(&mut self) {
        if self.commands_mode != CommandsBrowseMode::Context {
            return;
        }
        if self.focus == PanelFocus::CommandsCategory || self.focus == PanelFocus::CommandsList {
            // Liste odaktayken Space yine seçili profil satırını (grup) değiştirmez;
            // grup panelindeyken profili aç/kapa.
            if self.focus == PanelFocus::CommandsCategory {
                self.toggle_selected_profile();
            }
        }
    }

    pub(super) fn toggle_selected_profile(&mut self) {
        if self.commands_mode != CommandsBrowseMode::Context {
            return;
        }
        let Some(p) = self
            .commands_bank
            .profiles
            .get(self.commands_category_index)
        else {
            return;
        };
        let id = p.id.clone();
        let lang = self.ui_lang().id();
        let name = p.name.pick(lang).to_string();
        let draft = p.verification.status == commands::VerificationStatus::Draft;
        if self.commands_selected_profiles.contains(&id) {
            self.commands_selected_profiles.remove(&id);
            self.status_message = format!("Profil kaldırıldı: {name}");
        } else {
            self.commands_selected_profiles.insert(id);
            let draft_note = if draft {
                " · draft/doğrulanmamış"
            } else {
                ""
            };
            self.status_message = format!("Profil eklendi: {name}{draft_note}");
        }
        self.commands_entry_index = 0;
    }

    /// Seçili banka / yerel / görev hakkında durum satırı bilgisi (çalıştırmaz).
    pub fn show_selected_command_info(&mut self) {
        if self.commands_list_shows_tasks() {
            let tasks = self.filtered_tasks();
            let Some(task) = tasks
                .get(self.commands_entry_index.min(tasks.len().saturating_sub(1)))
                .copied()
            else {
                self.status_message = "Seçili görev yok.".into();
                return;
            };
            let lang = self.ui_lang().id();
            self.status_message = format!(
                "Görev [{}] {} · {} · Enter: ilgili komutlar (çalıştırılmaz)",
                task.category,
                task.name.pick(lang),
                task.verification.status.as_str()
            );
            return;
        }
        if self.commands_list_shows_concepts() {
            let concepts = self.filtered_concepts();
            let Some(concept) = concepts
                .get(
                    self.commands_entry_index
                        .min(concepts.len().saturating_sub(1)),
                )
                .copied()
            else {
                self.status_message = self
                    .ui_lang()
                    .t(crate::i18n::Msg::CommandsNoTopicSelected)
                    .to_string();
                return;
            };
            let lang = self.ui_lang().id();
            self.status_message = format!(
                "Konu {} · {} komut · Bank · {} (çalıştırılmaz)",
                concept.title.pick(lang),
                concept.related_commands.len(),
                concept.verification.status.as_str()
            );
            return;
        }
        match self.commands_source() {
            CommandsSource::Bank => {
                let cmds = self.filtered_bank_commands();
                let Some(cmd) =
                    cmds.get(self.commands_entry_index.min(cmds.len().saturating_sub(1)))
                else {
                    self.status_message = "Bilgi bankasında seçili komut yok.".into();
                    return;
                };
                let lang = self.ui_lang().id();
                self.status_message = format!(
                    "Bank [{}] {} · risk={} · doğrulama={} · {}",
                    cmd.category,
                    cmd.name,
                    cmd.risk.as_str(),
                    cmd.verification.status.as_str(),
                    cmd.summary.pick(lang)
                );
            }
            CommandsSource::Local => {
                let ents = self.filtered_local_commands();
                let Some(ent) =
                    ents.get(self.commands_entry_index.min(ents.len().saturating_sub(1)))
                else {
                    self.status_message =
                        "Bu cihazda (PATH) eşleşen giriş yok — bank doğrulaması değil.".into();
                    return;
                };
                let bank_note = match &ent.bank_id {
                    Some(id) => format!("bank_id={id} (eşleşme; verified miras yok)"),
                    None => "bank eşleşmesi yok".into(),
                };
                self.status_message = format!(
                    "Cihazda bulundu: {} → {} · {} · kind={}",
                    ent.name,
                    ent.path,
                    bank_note,
                    commands::LOCAL_KIND
                );
            }
        }
    }

    /// Komut Rehberi’nde draft banka kayıtlarını gizleme tercihini çevirir.
    pub fn toggle_hide_command_drafts(&mut self) -> Result<bool, String> {
        let next = !self.state.file.prefs.hide_command_drafts;
        self.state.file.prefs.hide_command_drafts = next;
        self.persist_state()
            .map_err(|e| format!("Tercih kaydedilemedi: {e}"))?;
        let lang = self.ui_lang();
        let state = if next {
            lang.t(crate::i18n::Msg::HideCommandDraftsHintOn)
        } else {
            lang.t(crate::i18n::Msg::HideCommandDraftsHintOff)
        };
        self.status_message = format!(
            "{} {}",
            lang.t(crate::i18n::Msg::HideCommandDraftsToggled),
            state
        );
        // Liste indeksi geçersiz kalmasın.
        self.commands_entry_index = 0;
        Ok(next)
    }

    /// Draft banka kayıtları gizlensin mi?
    /// Favori / taslak / OS-distro-seviye süzgeçlerinden geçer mi?
    ///
    /// Tüm komutlar kategori sayıları ile liste aynı kuralı kullanır.
    pub fn bank_command_passes_filters(&self, c: &commands::CommandEntry) -> bool {
        if self.command_favorite_only && !self.is_command_favorite(&c.id) {
            return false;
        }
        if self.hide_command_drafts()
            && c.verification.status == commands::VerificationStatus::Draft
        {
            return false;
        }
        self.commands_filters.matches(c)
    }

    /// Detayı aşağı kaydırır; içerik bitince durur (son çizimdeki ölçüye göre).
    pub fn scroll_commands_detail_down(&mut self, step: u16) {
        let max = self.commands_detail_scroll_max.get();
        self.commands_detail_scroll = self.commands_detail_scroll.saturating_add(step).min(max);
    }

    pub fn hide_command_drafts(&self) -> bool {
        self.state.file.prefs.hide_command_drafts
    }
}
