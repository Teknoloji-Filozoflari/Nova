//! Araçlarım sekmesi: araç listesi ve seçimi, başlatma, AI eylemleri, favoriler, araç
//! detayı ve özel araçlar.

use super::*;

impl App {
    /// Arama değiştiğinde seçim ilk sonuca döner.
    pub(super) fn reset_tool_selection(&mut self) {
        self.tool_index = 0;
        self.store_app_index = 0;
        self.commands_entry_index = 0;
        self.reset_tool_action_index();
    }

    /// Seçili aracın favorisini değiştirir.
    pub(super) fn toggle_selected_favorite(&mut self) {
        let tools = self.filtered_tools();
        if tools.is_empty() {
            return;
        }
        let idx = self.tool_index.min(tools.len() - 1);
        let entry_id = tools[idx].id.clone();
        let entry_name = tools[idx].name.clone();
        let new_fav = self.catalog.toggle_favorite(&entry_id);
        if new_fav {
            self.state.file.favorites.insert(entry_id.clone());
        } else {
            self.state.file.favorites.remove(&entry_id);
        }
        let saved = self.persist_state();
        let tail = match saved {
            Ok(()) => "",
            Err(msg) => {
                self.status_message = format!("Hata: favori kaydedilemedi ({msg})");
                return;
            }
        };
        if new_fav {
            self.status_message = format!("'{}' favorilere eklendi.{tail}", entry_name);
        } else {
            self.status_message = format!("'{}' favorilerden çıkarıldı.{tail}", entry_name);
        }
    }

    /// Araçlarım ekranına döner (Komutlar / Mağaza / Ayarlar'dan Esc).
    pub fn select_tools_tab(&mut self) {
        self.set_tab(Tab::Tools);
        self.esc_quit_armed = false;
        let visible = self.visible_category_indices();
        if !visible.contains(&self.category_index) {
            self.category_index = visible.first().copied().unwrap_or(0);
            self.tool_index = 0;
        }
        self.reset_tool_action_index();
        self.focus = if self.narrow_mode {
            PanelFocus::Tool
        } else {
            PanelFocus::Category
        };
        self.status_message = "Araçlarım. Çıkmak için Esc'ye iki kez veya q'ya bas.".into();
    }

    /// Kurulu aracı Araçlarım listesinde seçer.
    pub fn open_tool_in_launcher(&mut self, tool_id: &str) -> bool {
        let Some(category) = self.catalog.get_by_id(tool_id).map(|e| e.category.clone()) else {
            return false;
        };
        let Some(cat_idx) = CATEGORIES.iter().position(|c| *c == category) else {
            return false;
        };
        self.search_query.clear();
        self.search_active = false;
        self.favorite_only = false;
        self.set_tab(Tab::Tools);
        self.category_index = cat_idx;
        let Some(ti) = self.filtered_tools().iter().position(|e| e.id == tool_id) else {
            return false;
        };
        self.tool_index = ti;
        self.reset_tool_action_index();
        self.focus = PanelFocus::Tool;
        true
    }

    /// Kurulu yan-detay düzeni etkin mi?
    pub fn tool_detail_side_layout_active(&self) -> bool {
        let Some((w, _)) = self.terminal_size else {
            return false;
        };
        let tools_tab = self.tab == Tab::Tools;
        tools_tab && crate::ui::tool_detail_side_layout(true, w, self.pane_widths().tabs)
    }

    /// Kurulu detay odak satırı sayısı: bağlantılar + (varsa) Güncelle.
    pub fn tool_detail_focus_len(&self) -> usize {
        let links = crate::ui::tool_detail_links(self).len();
        let update = usize::from(self.selected_tool_update_offer().is_some());
        links + update
    }

    /// Odak bir bağlantı satırında mı?
    pub fn tool_detail_focus_is_link(&self, link_index: usize) -> bool {
        self.tool_detail_link_index == link_index
            && link_index < crate::ui::tool_detail_links(self).len()
    }

    /// Odak Güncelle satırında mı?
    pub fn tool_detail_focus_is_update(&self) -> bool {
        let n_links = crate::ui::tool_detail_links(self).len();
        self.selected_tool_update_offer().is_some() && self.tool_detail_link_index == n_links
    }

    pub(super) fn move_tool_detail_focus(&mut self, delta: i32) {
        let n = self.tool_detail_focus_len();
        if n == 0 {
            return;
        }
        if delta > 0 {
            self.tool_detail_link_index = (self.tool_detail_link_index + 1).min(n - 1);
        } else {
            self.tool_detail_link_index = self.tool_detail_link_index.saturating_sub(1);
        }
    }

    /// Kurulu detay Enter: bağlantı aç veya güncelleme onay modalı.
    pub fn activate_tool_detail_focus(&mut self) {
        if self.tool_detail_focus_is_update() {
            self.confirm_selected_tool_update();
            return;
        }
        self.open_selected_tool_detail_link();
    }

    /// Seçili kurulu detay bağlantısını tarayıcıda açar.
    pub fn open_selected_tool_detail_link(&mut self) {
        let links = crate::ui::tool_detail_links(self);
        if links.is_empty() {
            self.status_message = "Açılacak https proje bağlantısı yok.".into();
            return;
        }
        let idx = self
            .tool_detail_link_index
            .min(links.len().saturating_sub(1));
        self.tool_detail_link_index = idx;
        let link = &links[idx];
        match crate::browser::open_https_url(&link.url) {
            Ok(()) => {
                self.status_message = format!("{} tarayıcıda açılıyor: {}", link.label, link.url);
            }
            Err(e) => {
                self.status_message = format!("Bağlantı açılamadı: {e}");
            }
        }
    }

    /// Seçili kurulu araç için güvenilir güncelleme teklifi (probe yok).
    pub fn selected_tool_update_offer(&self) -> Option<crate::store::sync::ToolUpdateOffer> {
        let entry = self.selected_tool()?;
        let host = self
            .store_host_tools_override
            .unwrap_or_else(host::HostTools::detect);
        let os = host::detect_host_os();
        let store = crate::store::sync::find_store_for_catalog_tool(
            self.store.entries(),
            &entry.id,
            &entry.executable,
            &entry.args,
        );
        let managed_id = entry
            .resolved_path
            .as_ref()
            .and_then(|p| crate::store::sync::nova_managed_store_id(p));
        let store_id = managed_id
            .as_deref()
            .or_else(|| store.map(|s| s.id.as_str()))
            .unwrap_or(entry.id.as_str());

        crate::store::sync::tool_update_offer(
            self.store.entries(),
            &entry.id,
            &entry.executable,
            &entry.args,
            entry.resolved_path.as_deref(),
            self.store_updates.get(store_id),
            self.store_pm_updates.get(store_id),
            &host,
            os,
        )
    }

    /// Kurulu detay Güncelle → onay modalı (tam komut).
    pub fn confirm_selected_tool_update(&mut self) {
        let Some(offer) = self.selected_tool_update_offer() else {
            self.status_message =
                "Bu araç için güvenilir güncelleme yolu yok (kurulum kaynağı bilinmiyor).".into();
            return;
        };
        // PM planını start_store_update bulabilsin diye önbelleğe koy.
        if let crate::store::sync::ToolUpdateOffer::PackageManager { store_id, plan, .. } = &offer {
            self.store_pm_updates.insert(store_id.clone(), plan.clone());
        }
        let version = match &offer {
            crate::store::sync::ToolUpdateOffer::Archive { to_version, .. } => to_version.clone(),
            crate::store::sync::ToolUpdateOffer::PackageManager { plan, .. } => {
                format!("pm:{}", plan.hint)
            }
        };
        self.modal = modal::Modal::Confirm {
            question: offer.confirm_question(),
            action: modal::ConfirmAction::UpdateStoreApp {
                id: offer.store_id().to_string(),
                name: offer.name().to_string(),
                version,
            },
        };
    }

    /// Seçili aracı yeni bir terminal sekmesinde başlatmayı ister.
    ///
    /// Hata olsa bile Nova çalışmaya devam eder: başlatma hatası TUI'yi
    /// bozmaz, yalnızca durum satırında görünür. Başarı mesajı bilinçli
    /// olarak "istendi" der; aracın gerçekten çalıştığını Nova doğrulayamaz.
    ///
    /// AI aksiyonları olan araçlarda Enter Mağaza kurulu menüsü gibi
    /// ortalanmış aksiyon modalını açar; diğerlerinde doğrudan başlatır.
    pub fn select_tool(&mut self) {
        if self.tab == Tab::Settings {
            self.activate_settings_action();
            return;
        }
        let tools = self.filtered_tools();
        let Some(entry) = tools
            .get(self.tool_index.min(tools.len().saturating_sub(1)))
            .map(|entry| (**entry).clone())
        else {
            self.status_message = "Başlatılacak araç yok.".into();
            return;
        };
        if entry.has_actions() {
            self.open_tool_actions_menu(&entry);
            return;
        }
        self.launch_catalog_entry(entry);
    }

    /// Kurulu AI aracı için Mağaza tarzı aksiyon modalını açar.
    pub fn open_tool_actions_menu(&mut self, entry: &crate::catalog::CatalogEntry) {
        if !entry.has_actions() {
            self.status_message = "Bu araç için aksiyon yok.".into();
            return;
        }
        self.tool_action_index = 0;
        self.modal = modal::Modal::ToolActionsMenu {
            tool_id: entry.id.clone(),
            name: entry.name.clone(),
            index: 0,
        };
    }

    /// Modal / eski odak yolu: seçili AI eylemini başlatır.
    pub fn select_tool_action(&mut self) {
        let Some(entry) = self.selected_tool().cloned() else {
            self.status_message = "Başlatılacak araç yok.".into();
            return;
        };
        if !entry.has_actions() {
            self.focus = PanelFocus::Tool;
            self.status_message = "Bu araç için aksiyon yok.".into();
            return;
        }
        let idx = self
            .tool_action_index
            .min(entry.actions.len().saturating_sub(1));
        let Some(action) = entry.actions.get(idx).cloned() else {
            self.status_message = "Başlatılacak aksiyon yok.".into();
            return;
        };
        self.launch_catalog_entry(entry.with_action(&action));
    }

    /// Verilen araç kimliği ve aksiyon indeksinden başlatır (modal Enter).
    pub(super) fn launch_tool_action_by_id(&mut self, tool_id: &str, index: usize) {
        let Some(entry) = self.catalog.get_by_id(tool_id).cloned() else {
            self.status_message = format!("Araç '{tool_id}' katalogda yok.");
            return;
        };
        if entry.actions.is_empty() {
            self.status_message = "Bu araç için aksiyon yok.".into();
            return;
        }
        let idx = index.min(entry.actions.len().saturating_sub(1));
        let Some(action) = entry.actions.get(idx).cloned() else {
            self.status_message = "Başlatılacak aksiyon yok.".into();
            return;
        };
        self.tool_action_index = idx;
        self.launch_catalog_entry(entry.with_action(&action));
    }

    /// Seçili araç AI aksiyonları taşıyor mu?
    pub fn selected_tool_has_actions(&self) -> bool {
        self.selected_tool()
            .map(|e| e.has_actions())
            .unwrap_or(false)
    }

    pub(super) fn selected_tool_actions_len(&self) -> usize {
        self.selected_tool().map(|e| e.actions.len()).unwrap_or(0)
    }

    pub(super) fn reset_tool_action_index(&mut self) {
        self.tool_action_index = 0;
        self.tool_detail_link_index = 0;
        if self.focus == PanelFocus::ToolActions && !self.selected_tool_has_actions() {
            self.focus = PanelFocus::Tool;
        }
    }

    /// Ayarlardaki varsayılan AI CLI aracını başlatır (`a` kısayolu).
    ///
    /// Tercih yoksa veya araç artık uygun değilse başlatıcı çağrılmaz; durum
    /// satırında ne yapılacağı söylenir.
    pub fn launch_default_ai_tool(&mut self) {
        let Some(id) = self.state.file.prefs.default_ai_tool.clone() else {
            self.status_message =
                "Varsayılan AI aracı seçilmedi. Ayarlar → Gelişmiş'ten ayarla.".into();
            return;
        };
        let Some(entry) = self.catalog.get_by_id(&id).cloned() else {
            self.status_message =
                format!("Varsayılan AI '{id}' katalogda yok; Ayarlar → Gelişmiş'ten güncelle.");
            return;
        };
        if entry.category != "AI ve Kodlama" {
            self.status_message =
                format!("'{id}' AI kategorisinde değil; varsayılan AI başlatılmadı.");
            return;
        }
        self.launch_catalog_entry(entry);
    }

    /// Katalog girdisini kurulum durumuna göre başlatır (veya reddeder).
    pub(super) fn launch_catalog_entry(&mut self, entry: crate::catalog::CatalogEntry) {
        // Kurulu olmayan araç için başlatıcı **hiç çağrılmaz**; eksik komut
        // adı kullanıcıya söylenir. Launcher da aynı kontrolü yapar
        // (savunma katmanı), ama kullanıcıya en yakın yerde reddetmek
        // gereksiz bir emülatör aramasını da önler.
        use crate::detection::InstalledStatus;
        match entry.status {
            InstalledStatus::Missing => {
                let history_error =
                    self.persist_attempt(&entry, crate::config::state::AttemptStatus::Rejected);
                self.status_message = format!(
                    "'{}' kurulu değil; '{}' komutu PATH üzerinde bulunamadı. \
                     Kurulumu senin onayınla yapılmalı.",
                    entry.name, entry.executable
                );
                if let Err(e) = history_error {
                    self.status_message
                        .push_str(&format!(" (geçmiş kaydedilemedi: {e})"));
                }
                return;
            }
            InstalledStatus::Unknown => {
                let history_error =
                    self.persist_attempt(&entry, crate::config::state::AttemptStatus::Rejected);
                self.status_message = format!(
                    "'{}' için kurulum durumu kontrol edilemedi; başlatılmadı.",
                    entry.name
                );
                if let Err(e) = history_error {
                    self.status_message
                        .push_str(&format!(" (geçmiş kaydedilemedi: {e})"));
                }
                return;
            }
            InstalledStatus::Installed => {}
        }

        let options = self.launch_options();
        let started = if self.opens_here() {
            crate::launcher::prepare(&entry, &self.home_dir, &options).map(|prepared| {
                self.open_here(&entry, prepared);
                String::new()
            })
        } else {
            (self.launcher)(&entry, &self.home_dir, &options).map(|outcome| {
                if self.view == pages::View::Pages {
                    self.say_with(crate::i18n::Msg::HereElsewhere, &[("name", &entry.name)])
                } else {
                    outcome.message()
                }
            })
        };
        match started {
            Ok(message) => {
                self.status_message = match self
                    .persist_attempt(&entry, crate::config::state::AttemptStatus::RequestSent)
                {
                    Ok(()) => message,
                    Err(e) => format!("{message} (geçmiş kaydedilemedi: {e})"),
                };
            }
            Err(err) => {
                let history_error = self
                    .persist_attempt(&entry, crate::config::state::AttemptStatus::Rejected)
                    .err();
                // Var olmayan bir dizin yüzünden başlatma reddedildiyse
                // hiçbir şey oluşturulmaz; yalnızca onay sorulur.
                use crate::catalog::WorkingDirectory;
                let missing = match &entry.working_directory {
                    WorkingDirectory::Project(path) => Some(path.clone()),
                    WorkingDirectory::Custom(path) => Some(path.clone()),
                    WorkingDirectory::Current | WorkingDirectory::Home => None,
                };
                if let Some(dir) = missing.filter(|p| !p.exists()) {
                    let id = entry.id.clone();
                    self.status_message = format!(
                        "{err} Dizini oluşturmak için onay isteniyor (Enter oluşturur, Esc vazgeçer)."
                    );
                    if let Some(e) = history_error {
                        self.status_message
                            .push_str(&format!(" (geçmiş kaydedilemedi: {e})"));
                    }
                    self.modal = modal::Modal::Confirm {
                        question: format!(
                            "'{}' dizini yok. Oluşturulsun mu? Enter onaylar, Esc vazgeçer.",
                            dir.display()
                        ),
                        action: modal::ConfirmAction::CreateDir {
                            path: dir,
                            tool_id: id,
                        },
                    };
                } else {
                    self.status_message = err.to_string();
                    if let Some(e) = history_error {
                        self.status_message
                            .push_str(&format!(" (geçmiş kaydedilemedi: {e})"));
                    }
                }
            }
        }
    }

    /// Başlatma denemesini günceller ve kalıcı durum varsa diske yazar.
    pub(super) fn persist_attempt(
        &mut self,
        entry: &crate::catalog::CatalogEntry,
        status: crate::config::state::AttemptStatus,
    ) -> Result<(), String> {
        self.state
            .record_attempt(&entry.id, &entry.name, now_secs(), status);
        self.persist_state()
    }

    /// Bu sekmeye özgü başlatma seçenekleri.
    ///
    /// Proje dizini girdileri (`working_directory = "project"`) o an seçili
    /// proje dizinine taşınır; seçim yoksa girdinin kendi varsayılanına.
    pub fn launch_options(&self) -> crate::launcher::LaunchOptions {
        crate::launcher::LaunchOptions {
            project_dir: self.state.active_project.clone(),
            default_working_dir: self
                .state
                .file
                .prefs
                .default_working_dir
                .as_ref()
                .map(PathBuf::from),
            preferred_terminal: self.state.file.prefs.preferred_terminal.clone(),
        }
    }

    /// Başlatıcıyı test/entegrasyon için değiştirir.
    pub fn set_launcher(&mut self, launcher: LaunchFn) {
        self.launcher = launcher;
    }

    /// Bir girişin mevcut arama sorgusuyla eşleşip eşleşmediğini döner.
    /// Ad, komut, kategori ve açıklamaya bakar; büyük/küçük harfe duyarsızdır.
    pub fn matches_search(&self, entry: &crate::catalog::CatalogEntry) -> bool {
        crate::search::Query::new(&self.search_query)
            .is_none_or(|query| entry.search_rank(&query).is_some())
    }

    /// Seçili kategoriyi döner.
    pub fn selected_category(&self) -> Option<&str> {
        CATEGORIES.get(self.category_index).copied()
    }

    /// Filtrelenmiş araç listesini döner (kategori, arama, favori filtresi uygulanmış).
    /// Arama sırasında en iyi eşleşme üsttedir; aynı düzeydekiler katalog
    /// sırasında kalır.
    ///
    /// Ana başlatıcı **yalnızca kurulu** araçları gösterir. Kurulu olmayanlar
    /// Mağaza sekmesinde kalır (`filtered_store_apps` her iki durumu da listeler).
    pub fn filtered_tools(&self) -> Vec<&crate::catalog::CatalogEntry> {
        let category = self.selected_category().unwrap_or("");

        // Arama yapılırken seçili kategori filtresi uygulanmaz; aksi hâlde
        // kullanıcı başka kategorideki bir aracı asla bulamaz.
        let searching = !self.search_query.is_empty();

        let mut tools: Vec<&crate::catalog::CatalogEntry> = if self.favorite_only {
            self.catalog
                .favorites()
                .into_iter()
                .filter(|e| searching || category.is_empty() || e.category == category)
                .collect()
        } else if searching {
            self.catalog.entries().iter().collect()
        } else {
            self.catalog.by_category(category)
        };

        // Arama sonuçları en iyi eşleşme üstte (ad, kategori, açıklama).
        if let Some(query) = crate::search::Query::new(&self.search_query) {
            tools = crate::search::ranked(tools, |e| e.search_rank(&query));
        }
        if !self.hidden.is_empty() {
            tools.retain(|e| !self.hidden.contains(&e.id));
        }
        tools.retain(|e| e.status == crate::detection::InstalledStatus::Installed);

        tools
    }

    /// Ana listede (kurulu + gizlisiz + isteğe bağlı favori/arama) en az bir
    /// araç olan kategoriler. Boş kategoriler sol panelde gizlenir.
    pub fn visible_category_indices(&self) -> Vec<usize> {
        CATEGORIES
            .iter()
            .enumerate()
            .filter(|(_, cat)| self.category_has_launcher_tools(cat))
            .map(|(i, _)| i)
            .collect()
    }

    /// Kategoride ana başlatıcıda gösterilecek en az bir araç var mı?
    pub fn category_has_launcher_tools(&self, category: &str) -> bool {
        self.catalog.by_category(category).into_iter().any(|e| {
            e.status == crate::detection::InstalledStatus::Installed
                && !self.hidden.contains(&e.id)
                && (!self.favorite_only || e.favorite)
                && (self.search_query.is_empty() || self.matches_search(e))
        })
    }

    /// Kullanıcıya gösterilmeyen (gizlenmiş) araç kimlikleri.
    pub fn hidden_tools(&self) -> &std::collections::BTreeSet<String> {
        &self.hidden
    }

    /// Bir aracı Nova görünümünden çıkarır.
    ///
    /// `state.toml`'da tanımlanmış araç için kayıt silinir; `config.toml`'dan
    /// gelen araç için dosya **değiştirilmez**, yalnızca `hidden_tools`'a
    /// eklenir (elle yazılmış yorumlar korunur).
    pub fn remove_tool(&mut self, id: &str) -> Result<bool, String> {
        let from_config = self.state.file.custom_tools.iter().all(|t| t.id != id);
        if from_config {
            self.hidden.insert(id.to_string());
            self.state.file.hidden_tools.insert(id.to_string());
        } else {
            self.state.file.custom_tools.retain(|t| t.id != id);
        }
        self.state.file.favorites.remove(id);
        if let Some(entry) = self.catalog.entries_mut().iter_mut().find(|e| e.id == id) {
            entry.favorite = false;
        }
        self.persist_state()?;
        Ok(from_config)
    }

    /// Seçili aracı döner.
    pub fn selected_tool(&self) -> Option<&crate::catalog::CatalogEntry> {
        let tools = self.filtered_tools();
        if tools.is_empty() {
            return None;
        }
        tools.get(self.tool_index.min(tools.len() - 1)).copied()
    }

    /// Seçili kategorideki araç sayısını döner.
    pub fn tool_count(&self) -> usize {
        self.filtered_tools().len()
    }

    /// Yeni aracı kaydeder (gözden geçirmeden sonra çağrılır).
    ///
    /// Kayıt kalıcı olduysa `true`, aksi halde `false` döner (hata
    /// `status_message` içinde bildirilir).
    pub fn save_new_tool(&mut self, form: &form::ToolForm, valid: &form::ValidTool) -> bool {
        let existing: Vec<String> = self
            .catalog
            .entries()
            .iter()
            .map(|e| e.id.clone())
            .chain(self.hidden.iter().cloned())
            .chain(self.state.file.custom_tools.iter().map(|t| t.id.clone()))
            .collect();
        let entry = form.to_entry(valid, &existing);
        let id = entry.id.clone();
        if let Err(e) = self.catalog.insert_entry(entry.clone()) {
            self.status_message = format!("Hata: araç kaydedilemedi: {e}");
            return false;
        }
        self.state.file.custom_tools.push(entry);
        // Yeni araç, kategori seçimi farklı olsa da görünsün.
        self.favorite_only = false;
        self.search_query.clear();
        self.status_message = match self.persist_state() {
            Ok(()) => {
                format!(
                    "✓ '{}' kaydedildi (id: {}). Kurulum durumu: {}. Programın elle \
                     kurulması gerekebilir; Nova kurulum yapmaz.",
                    valid.name,
                    id,
                    self.catalog
                        .entries()
                        .iter()
                        .find(|e| e.id == id)
                        .map(|e| e.status.label())
                        .unwrap_or("kontrol edilemedi")
                )
            }
            Err(e) => format!("Hata: araç kaydedilemedi (state.toml yazılamadı: {e})"),
        };
        let saved = !self.status_message.starts_with("Hata");
        if !saved {
            // Kayıt kalıcı olmadı: bellekteki katalogdan da geri al.
            self.catalog.remove_entry(&id);
            if let Some(pos) = self.state.file.custom_tools.iter().position(|t| t.id == id) {
                self.state.file.custom_tools.remove(pos);
            }
        }
        saved
    }

    /// Seçili araç için silme onayı ister.
    pub fn request_delete_selected(&mut self) {
        let tools = self.filtered_tools();
        let Some(entry) = tools.get(self.tool_index.min(tools.len().saturating_sub(1))) else {
            self.status_message = "Silinecek araç seçilmedi.".into();
            return;
        };
        let id = entry.id.clone();
        let name = entry.name.clone();
        let origin = entry.origin;
        if origin == crate::config::EntryOrigin::Builtin {
            self.status_message = format!(
                "Hata: '{}' uygulamayla gelen bir araç; silinemez (yalnızca özel araçlar silinir).",
                name
            );
            return;
        }
        let from_config = self.config_tool_ids.contains(&id);
        let detail = if from_config {
            "Araç config.toml'da tanımlı; dosya değiştirilmez, Nova'da gizlenir."
        } else {
            "Bu araç Nova'nın state.toml dosyasından kalıcı olarak silinir."
        };
        self.modal = modal::Modal::Confirm {
            question: format!("'{name}' silinsin mi? {detail} Enter onaylar, Esc vazgeçer."),
            action: modal::ConfirmAction::DeleteTool { id, name },
        };
    }
}
