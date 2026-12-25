//! Mağaza sekmesi: kategori ve uygulama gezinmesi, detay, profiller, ekstra komutlar,
//! sürüm denetimi (`u`) ve GitHub yıldızları.

use super::*;

impl App {
    /// Mağaza sekmesi fare tıklaması (geniş: üç sütun; dar: dikey iki panel).
    pub(super) fn handle_store_mouse_click(
        &mut self,
        x: u16,
        y: u16,
        areas: crate::ui::ClickAreas,
    ) {
        use crate::ui::list_index_at_y;

        let panel_top = areas.content_top;
        let panel_h = areas.content_height;

        if areas.wide {
            if x < areas.store_category_end_x {
                if let Some(row) = list_index_at_y(
                    y,
                    panel_top,
                    panel_h,
                    self.store_category_index,
                    STORE_CATEGORIES.len(),
                ) {
                    self.store_category_index = row;
                    self.store_app_index = 0;
                    self.focus = PanelFocus::StoreCategory;
                }
            } else if x < areas.store_apps_end_x {
                let apps = self.filtered_store_apps();
                if let Some(row) =
                    list_index_at_y(y, panel_top, panel_h, self.store_app_index, apps.len())
                {
                    self.store_app_index = row;
                    self.store_detail_link_index = 0;
                    self.focus = PanelFocus::StoreApp;
                }
            } else if areas.store_detail_side {
                // Sağ detay: tıklama kaynak/depo URL'sini tarayıcıda açar.
                self.focus = PanelFocus::StoreDetail;
                let links = crate::ui::store_detail_links(self);
                if links.is_empty() {
                    self.status_message = "Bu uygulama için açılabilir https kaynağı yok.".into();
                } else {
                    // Birden fazla bağlantı varsa tıklama satırına göre seç;
                    // aksi hâlde (veya satır eşleşmezse) ilk bağlantıyı aç.
                    let rel_y = y.saturating_sub(panel_top);
                    if links.len() > 1 && rel_y > 8 {
                        self.store_detail_link_index = 1.min(links.len() - 1);
                    } else {
                        self.store_detail_link_index = 0;
                    }
                    self.open_selected_store_detail_link();
                }
            }
            return;
        }

        // Dar: kategoriler üstte, uygulamalar altta.
        let cat_h = areas.store_category_end_y.saturating_sub(areas.content_top);
        if y < areas.store_category_end_y {
            if let Some(row) = list_index_at_y(
                y,
                panel_top,
                cat_h,
                self.store_category_index,
                STORE_CATEGORIES.len(),
            ) {
                self.store_category_index = row;
                self.store_app_index = 0;
                self.focus = PanelFocus::StoreCategory;
            }
        } else {
            let apps = self.filtered_store_apps();
            let apps_h = panel_h.saturating_sub(cat_h);
            if let Some(row) = list_index_at_y(
                y,
                areas.store_category_end_y,
                apps_h,
                self.store_app_index,
                apps.len(),
            ) {
                self.store_app_index = row;
                self.focus = PanelFocus::StoreApp;
            }
        }
    }

    /// Mağaza sekmesine geçer.
    ///
    /// `m` kısayolu da budur. Odağı doğrudan uygulama listesine götürür:
    /// kullanıcı kurulum eylemini hemen görebilsin diye.
    pub fn select_store_tab(&mut self) {
        self.set_tab(Tab::Store);
        self.store_category_index = 0;
        self.store_app_index = 0;
        self.focus = PanelFocus::StoreApp;
        self.status_message =
            "Mağaza: solda mağaza kategorileri, sağda o kategorideki uygulamalar.".into();
    }

    /// Geniş mağazada sağ detay paneli etkin mi?
    pub fn store_detail_side_active(&self) -> bool {
        let Some((w, _)) = self.terminal_size else {
            return false;
        };
        let panes = self.pane_widths();
        self.tab == Tab::Store
            && w >= crate::ui::WIDE_MIN_WIDTH
            && w >= crate::ui::detail_side_min_width(panes.tabs, panes.secondary, 1)
    }

    /// Seçili mağaza detay bağlantısını sistem tarayıcısında açar.
    pub fn open_selected_store_detail_link(&mut self) {
        let links = crate::ui::store_detail_links(self);
        if links.is_empty() {
            self.status_message = "Açılacak https kaynak/depo bağlantısı yok.".into();
            return;
        }
        let idx = self.store_detail_link_index.min(links.len() - 1);
        self.store_detail_link_index = idx;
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

    /// Mağaza için filtrelenmiş uygulama listesi (kategori ve arama filtresi).
    ///
    /// Arama sırasında kategori filtresi uygulanmaz: kullanıcı bütün
    /// mağazada aradığını bulabilmelidir. Sonuçlar en iyi eşleşme üstte
    /// gelir ([`crate::store::Store::search`]).
    pub fn filtered_store_apps(&self) -> Vec<&StoreEntry> {
        let category = self.selected_store_category();
        let searching = !self.search_query.is_empty();
        let host_arch = crate::store::CpuArch::host();
        let matches_arch = |e: &&StoreEntry| match host_arch {
            Some(arch) => e.supports_arch(arch),
            None => true,
        };
        let mut apps: Vec<&StoreEntry> = if searching {
            self.store
                .search(&self.search_query)
                .into_iter()
                .filter(matches_arch)
                .collect()
        } else {
            self.store
                .by_category(category)
                .into_iter()
                .filter(matches_arch)
                .collect()
        };
        if self.store_sort_popular {
            // Kararlı sıralama: eşit puanlılar katalog sırasını korur. Arama
            // sırasında alaka düzeyi önce gelir (komutu aynen sorgu olan,
            // deposunda geçenden önce); popülerlik her düzeyin içini sıralar.
            let query = crate::search::Query::new(&self.search_query);
            apps.sort_by_cached_key(|e| {
                (
                    query.as_ref().and_then(|q| e.search_rank(q)),
                    std::cmp::Reverse(e.popularity()),
                )
            });
        }
        apps
    }

    /// Mağaza listesini popülerlik ↔ katalog sırası arasında değiştirir.
    pub fn toggle_store_popular_sort(&mut self) {
        self.store_sort_popular = !self.store_sort_popular;
        self.store_app_index = 0;
        self.status_message = if self.store_sort_popular {
            "Sıralama: en popüler üstte (GitHub yıldızı, sonra Homebrew kurulumu). y ile geri al."
                .into()
        } else {
            "Sıralama: katalog sırası.".into()
        };
    }

    /// Hazır araç takımları penceresini açar.
    pub fn open_store_profiles(&mut self) {
        if self.store.profiles().is_empty() {
            self.status_message = "Mağaza kataloğunda hazır takım yok.".into();
            return;
        }
        self.modal = modal::Modal::StoreProfiles { index: 0 };
    }

    /// Takımdaki araçları üç gruba ayırır: kurulu, Nova'nın kurabileceği,
    /// elle kurulması gereken (manuel ya da bu mimaride desteklenmeyen).
    pub fn store_profile_plan(
        &self,
        profile: &crate::store::StoreProfile,
    ) -> (Vec<&StoreEntry>, Vec<&StoreEntry>, Vec<&StoreEntry>) {
        let host_arch = crate::store::CpuArch::host();
        let mut installed = Vec::new();
        let mut to_install = Vec::new();
        let mut manual = Vec::new();
        for id in &profile.apps {
            let Some(entry) = self.store.get_by_id(id) else {
                continue;
            };
            if self.store_status(&entry.id) == crate::detection::InstalledStatus::Installed {
                installed.push(entry);
            } else if entry.install_method.is_installable()
                && host_arch.is_none_or(|arch| entry.supports_arch(arch))
            {
                to_install.push(entry);
            } else {
                manual.push(entry);
            }
        }
        (installed, to_install, manual)
    }

    /// Seçilen takım için kurulum onayını açar.
    pub fn confirm_store_profile(&mut self, index: usize) {
        let Some(profile) = self.store.profiles().get(index).cloned() else {
            return;
        };
        let (installed, to_install, manual) = self.store_profile_plan(&profile);
        let names = |list: &[&StoreEntry]| {
            list.iter()
                .map(|e| e.name.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        };
        let installed_count = installed.len();
        let to_install_ids: Vec<String> = to_install.iter().map(|e| e.id.clone()).collect();
        let to_install_names = names(&to_install);
        let manual_names = names(&manual);
        let (installed, to_install, manual) = (installed_count, to_install_ids, manual_names);
        if to_install.is_empty() {
            self.modal = modal::Modal::None;
            self.status_message = if manual.is_empty() {
                format!(
                    "'{}' takımındaki araçların hepsi zaten kurulu.",
                    profile.name
                )
            } else {
                format!(
                    "'{}': Nova'nın kurabileceği eksik araç yok. Elle kurulacaklar: {manual}",
                    profile.name
                )
            };
            return;
        }
        let mut question = format!(
            "'{}' takımından {} araç sırayla kurulsun mu? {to_install_names}.",
            profile.name,
            to_install.len()
        );
        if installed > 0 {
            question.push_str(&format!(" Zaten kurulu: {installed}."));
        }
        if !manual.is_empty() {
            question.push_str(&format!(" Elle kurulacak (Nova atlar): {manual}."));
        }
        question.push_str(" Enter onaylar, Esc vazgeçer.");
        let apps = to_install;
        self.modal = modal::Modal::Confirm {
            question,
            action: modal::ConfirmAction::InstallStoreProfile {
                name: profile.name.clone(),
                apps,
            },
        };
    }

    /// Seçili mağaza kategorisinin adı.
    pub fn selected_store_category(&self) -> &str {
        STORE_CATEGORIES
            .get(self.store_category_index)
            .copied()
            .unwrap_or("")
    }

    /// Seçili mağaza uygulamasını döner (detay paneli için).
    pub fn selected_store_app(&self) -> Option<&StoreEntry> {
        let apps = self.filtered_store_apps();
        if apps.is_empty() {
            return None;
        }
        apps.get(self.store_app_index.min(apps.len() - 1)).copied()
    }

    /// Manuel / trust-D mağaza kaydı için kurulum seçenekleri modalını açar.
    ///
    /// Uzun `install_notes` metni durum satırına yazılmaz; Bun / Homebrew /
    /// curl / kaynak gibi satırlar seçilebilir listede sunulur. Nova bu
    /// komutları çalıştırmaz.
    pub fn open_store_manual_menu(&mut self, entry: &StoreEntry) {
        let open_lbl = self.ui_lang().t(crate::i18n::Msg::StoreManualOpenSource);
        let options = crate::store::manual_options::options_for_entry(entry, open_lbl);
        self.status_message = self
            .ui_lang()
            .t(crate::i18n::Msg::StoreManualStatusHint)
            .to_string();
        self.modal = modal::Modal::StoreManualMenu {
            id: entry.id.clone(),
            name: entry.name.clone(),
            index: 0,
            options,
        };
    }

    /// Seçili mağaza uygulamasına yönelik eylemi başlatır.
    ///
    /// Öncelik sırası:
    ///
    /// 1. Canlı denetimde bulunmuş **yeni sürüm** varsa güncelleme onayı
    ///    sorulur.
    /// 2. **Kurulu** uygulamada yeniden kurulum sorulmaz; kaldırma /
    ///    güncelleme denetimi menüsü açılır.
    /// 3. Doğrulanabilir özeti olmayan kayıtta Nova kurulum yapmaz; resmî
    ///    yönerge seçeneklerini modalda gösterir.
    /// 4. Diğer hâllerde kurulum onayı sorulur.
    pub fn select_store_app(&mut self) {
        let apps = self.filtered_store_apps();
        let Some(entry) = apps
            .get(self.store_app_index.min(apps.len().saturating_sub(1)))
            .cloned()
        else {
            self.status_message = "Seçili mağaza uygulaması yok.".into();
            return;
        };

        let update = self.store_update_for(&entry.id).cloned();
        let has_archive_update = update.as_ref().is_some_and(|r| {
            manifest::is_newer(&r.version, &entry.version.clone().unwrap_or_default())
        });
        let pm_update = self.store_pm_update_for(&entry.id).cloned();
        let installed =
            self.store_status(&entry.id) == crate::detection::InstalledStatus::Installed;

        if has_archive_update {
            let release = update.expect("güncelleme var");
            self.modal = modal::Modal::Confirm {
                question: format!(
                    "'{}' {} sürümünden {} sürümüne güncellensin mi? \
                     Enter onaylar, Esc vazgeçer.",
                    entry.name,
                    entry.version.clone().unwrap_or_default(),
                    release.version
                ),
                action: modal::ConfirmAction::UpdateStoreApp {
                    id: entry.id.clone(),
                    name: entry.name.clone(),
                    version: release.version.clone(),
                },
            };
        } else if let Some(pm) = pm_update {
            let cmd = pm.rendered();
            self.modal = modal::Modal::Confirm {
                question: format!(
                    "'{}' paket yöneticisiyle güncellensin mi? ({}) {cmd} \
                     Enter onaylar, Esc vazgeçer.",
                    entry.name,
                    pm.method.short_label()
                ),
                action: modal::ConfirmAction::UpdateStoreApp {
                    id: entry.id.clone(),
                    name: entry.name.clone(),
                    version: format!("pm:{}", pm.hint),
                },
            };
        } else if installed {
            // Kurulu: yeniden kurma yok — kaldır veya güncelleme denetle.
            self.modal = modal::Modal::StoreInstalledMenu {
                id: entry.id.clone(),
                name: entry.name.clone(),
                index: 0,
            };
        } else if !entry.install_method.is_installable() {
            // curl|bash vb. manual: uzun notları durum satırına dökme —
            // Kurulu menüsü gibi okunabilir seçenek modalı aç.
            // `apps` hâlâ `self.store` ödünçünü tuttuğu için yönteme
            // geçmeden önce kaydı sahiplenip bırak.
            let owned = entry.clone();
            drop(apps);
            self.open_store_manual_menu(&owned);
        } else {
            if let Some(arch) = crate::store::CpuArch::host() {
                if !entry.supports_arch(arch) {
                    self.status_message = format!(
                        "'{}' bu mimaride ({}) desteklenmiyor.",
                        entry.name,
                        arch.as_str()
                    );
                    return;
                }
            }
            let confirm = crate::store::install::prepare_confirmation(entry);
            self.modal = modal::Modal::Confirm {
                question: confirm.question_text(),
                action: modal::ConfirmAction::InstallStoreApp {
                    id: entry.id.clone(),
                    name: entry.name.clone(),
                },
            };
        }
    }

    /// Kurulu mağaza uygulamasını kaldırır (arşiv dizini veya PM uninstall).
    /// Seçili Mağaza uygulamasının ekstra komutları (ör. `--resume`).
    ///
    /// Eylemler gömülü katalogdan gelir: aynı programı çalıştıran ve eylem
    /// listesi dolu olan ilk katalog girişi. Dönüş: (katalog kimliği, eylemler).
    pub fn store_extra_actions(&self) -> Option<(String, Vec<crate::config::ToolAction>)> {
        let entry = self.selected_store_app()?;
        let exe = entry.executable.trim();
        if exe.is_empty() {
            return None;
        }
        self.catalog
            .entries()
            .iter()
            .find(|c| c.executable == exe && !c.actions.is_empty())
            .map(|c| (c.id.clone(), c.actions.clone()))
    }

    /// Mağaza kartındaki `1`–`9` ekstra komutunu başlatır (yalnızca kuruluysa).
    pub(super) fn launch_store_extra_action(&mut self, index: usize) {
        let Some(entry) = self.selected_store_app().cloned() else {
            return;
        };
        let Some((catalog_id, actions)) = self.store_extra_actions() else {
            self.status_message = format!("'{}' için ekstra komut yok.", entry.name);
            return;
        };
        if index >= actions.len() {
            self.status_message = format!("Bu araçta {} ekstra komut var.", actions.len());
            return;
        }
        if self.store_status(&entry.id) != crate::detection::InstalledStatus::Installed {
            self.status_message = format!("Önce '{}' kurulmalı (Enter).", entry.name);
            return;
        }
        self.launch_tool_action_by_id(&catalog_id, index);
    }

    /// Seçili Mağaza uygulaması için kurmadan çalıştırma argv'si (varsa).
    pub fn store_try_argv(&self) -> Option<Vec<String>> {
        let entry = self.selected_store_app()?;
        crate::store::try_run::try_argv(entry, |prog| {
            crate::detection::resolve(prog).0 == crate::detection::InstalledStatus::Installed
        })
    }

    /// `d`: kurmadan dene onayını açar (komut onayda görünür).
    pub(super) fn request_store_try(&mut self) {
        let Some(entry) = self.selected_store_app().cloned() else {
            return;
        };
        let Some(argv) = self.store_try_argv() else {
            self.status_message = format!(
                "'{}' kurmadan denenemiyor (npm, pipx/uv veya nix ile gelen araçlarda; npx, uvx, pipx ya da nix kurulu olmalı).",
                entry.name
            );
            return;
        };
        let cmd = crate::store::format_install_command(&argv);
        self.modal = modal::Modal::Confirm {
            question: format!(
                "'{}' kurmadan denensin mi?\nKomut: {cmd}\nGeçici bir ortamda yeni sekmede açılır; kalıcı kurulum yapılmaz.\nEnter onaylar, Esc vazgeçer.",
                entry.name
            ),
            action: modal::ConfirmAction::TryStoreApp {
                id: entry.id.clone(),
                name: entry.name.clone(),
                argv,
            },
        };
    }

    /// Onaylanan deneme komutunu yeni terminal sekmesinde başlatır.
    pub(super) fn launch_store_try(&mut self, id: &str, name: &str, argv: Vec<String>) {
        let Some((program, args)) = argv.split_first() else {
            return;
        };
        let mut entry = crate::catalog::CatalogEntry::new(
            format!("try-{id}"),
            format!("{name} (deneme)"),
            "Kurmadan deneme",
            "Mağaza",
            program.clone(),
            args.to_vec(),
            crate::catalog::LaunchMode::Terminal,
            crate::catalog::WorkingDirectory::Home,
            false,
        );
        entry.launch_kind = crate::config::LaunchKind::CustomCommand;
        self.launch_catalog_entry(entry);
    }

    /// `x`: seçili Mağaza uygulaması kuruluysa kaldırma onayını açar.
    pub(super) fn request_store_uninstall(&mut self) {
        let Some(entry) = self.selected_store_app().cloned() else {
            return;
        };
        if self.store_status(&entry.id) != crate::detection::InstalledStatus::Installed {
            self.status_message = format!("'{}' kurulu değil; silinecek bir şey yok.", entry.name);
            return;
        }
        self.modal = modal::Modal::Confirm {
            question: self.uninstall_question(&entry.id, &entry.name),
            action: modal::ConfirmAction::UninstallStoreApp {
                id: entry.id.clone(),
                name: entry.name.clone(),
            },
        };
    }

    /// Kaldırma onayı metni: kullanıcı neyin çalışacağını onaydan önce görür.
    ///
    /// Paket yöneticisi yolunda tam komut, arşiv yolunda silinecek dizin
    /// gösterilir. Çok satırlı metin `draw_store_confirm` ile çizilir.
    pub(super) fn uninstall_question(&self, id: &str, name: &str) -> String {
        let head = format!("'{name}' kaldırılsın mı?");
        let Some(entry) = self.store.get_by_id(id) else {
            return format!("{head} Enter onaylar, Esc vazgeçer.");
        };
        let detail = if entry.install_method.is_archive() {
            crate::store::store_app_dir(id).map(|dir| format!("Silinecek dizin: {}", dir.display()))
        } else if entry.install_method.is_package_manager() {
            let host = self
                .store_host_tools_override
                .unwrap_or_else(host::HostTools::detect);
            host::resolve_uninstall_plan(entry, &host, host::detect_host_os())
                .map(|plan| format!("Komut: {}", plan.rendered()))
        } else {
            None
        };
        match detail {
            Some(line) => format!("{head}\n{line}\nEnter onaylar, Esc vazgeçer."),
            None => format!("{head} Enter onaylar, Esc vazgeçer."),
        }
    }

    /// Kurulu mağaza uygulamalarını ana katalogla senkronize eder.
    ///
    /// Başlangıçta yalnızca kullanıcı alanı PM / arşiv kurulumlarını
    /// (pipx/npm/cargo/brew/uv/archive) taşır — apt/dnf/pacman ile
    /// sistemde zaten var olan paketler kataloğu şişirmez. Enter ile
    /// kurulum sonrası [`Self::sync_store_app_to_catalog`] her yöntemi
    /// kapsar.
    ///
    /// - Katalogda aynı `id` veya `executable` varsa eklenmez.
    /// - Yoksa mağaza kaydı `custom_tools` + kategoriye eklenir
    ///   (ör. store `AI` → katalog `AI ve Kodlama`).
    /// - Gizlenmiş kimlikler yeniden eklenmez.
    pub fn sync_installed_store_apps_to_catalog(&mut self) {
        use crate::store::InstallMethod;
        let installed_ids: Vec<String> = self
            .store
            .entries()
            .iter()
            .filter(|e| {
                matches!(
                    e.install_method,
                    InstallMethod::Pipx
                        | InstallMethod::Npm
                        | InstallMethod::Cargo
                        | InstallMethod::Brew
                        | InstallMethod::Uv
                        | InstallMethod::Nix
                        | InstallMethod::Go
                        | InstallMethod::DownloadArchive
                ) && self.store_status.get(&e.id).copied().unwrap_or_default()
                    == crate::detection::InstalledStatus::Installed
            })
            .map(|e| e.id.clone())
            .collect();
        for id in installed_ids {
            self.sync_store_app_to_catalog(&id);
        }
    }

    /// Tek bir mağaza uygulamasını ana kataloğa bağlar (eşleş veya ekle).
    pub fn sync_store_app_to_catalog(&mut self, store_id: &str) {
        let Some(store_entry) = self.store.get_by_id(store_id).cloned() else {
            return;
        };
        if self.hidden.contains(&store_entry.id) {
            return;
        }

        let already =
            self.catalog.entries().iter().any(|e| {
                crate::store::sync::catalog_matches_store(&e.id, &e.executable, &store_entry)
            });
        if already {
            return;
        }

        let tool = crate::store::sync::tool_entry_from_store(&store_entry);
        let id = tool.id.clone();
        if let Err(e) = self.catalog.insert_entry(tool.clone()) {
            // Kimlik çakışması vb. — sessizce atla; kurulum yine başarılı.
            self.status_message = format!(
                "Uyarı: '{}' kataloğa eklenemedi ({e}); Mağaza’dan çalıştırılabilir.",
                store_entry.name
            );
            return;
        }
        if !self.state.file.custom_tools.iter().any(|t| t.id == id) {
            self.state.file.custom_tools.push(tool);
            let _ = self.persist_state();
        }
    }

    /// Mağazadaki tüm uygulamaların kurulum durumunu yeniden belirler.
    ///
    /// Durum her çizimde değil, yalnızca bu çağrıda hesaplanır; liste
    /// önbellekten okur.
    pub fn refresh_store_status(&mut self) {
        let detect = self.world.detect;
        let entries = self.store.entries().iter();
        self.store_status = crate::detection::many(|| {
            entries
                .map(|entry| (entry.id.clone(), detect(&entry.executable).0))
                .collect()
        });
    }

    /// Mağazadaki bir uygulamanın kurulum durumunu döner.
    pub fn store_status(&self, id: &str) -> crate::detection::InstalledStatus {
        self.store_status
            .get(id)
            .copied()
            .unwrap_or(crate::detection::InstalledStatus::Unknown)
    }

    /// Mağazadaki uygulamaların canlı sürümlerini ve PM güncellemelerini denetler.
    ///
    /// Denetim arka planda yürür: GitHub Releases + apt/brew/npm outdated
    /// (pipx/cargo için kuruluysa iyimser plan). Ana döngü kilitlenmez.
    pub fn check_store_updates(&mut self) {
        if self.store_check_job.is_some() {
            self.status_message = "Sürüm denetimi zaten sürüyor.".into();
            return;
        }
        let host_arch = crate::store::CpuArch::host();
        // Sayfa görünümü yalnızca Nova'nın kurduklarını sorar: GitHub saatte
        // 60 soruya yanıt verir.
        let all = self.view == pages::View::Classic;
        let sources: Vec<(String, ReleaseSource)> = self
            .store
            .entries()
            .iter()
            .filter(|e| all || self.is_ours(e))
            .filter(|e| host_arch.is_none_or(|a| e.supports_arch(a)))
            .filter_map(|e| {
                let src = match host_arch {
                    Some(arch) => e.release_source_for(arch),
                    None => e.release.clone(),
                }?;
                Some((e.id.clone(), src))
            })
            .collect();
        let pm_entries: Vec<StoreEntry> = self
            .store
            .entries()
            .iter()
            .filter(|e| e.install_method.is_package_manager())
            .filter(|e| host_arch.is_none_or(|a| e.supports_arch(a)))
            .cloned()
            .collect();
        let installed_ids: std::collections::BTreeSet<String> = self
            .store_status
            .iter()
            .filter(|(_, s)| **s == crate::detection::InstalledStatus::Installed)
            .map(|(id, _)| id.clone())
            .collect();
        let (tx, rx) = mpsc::channel();
        let provider = Arc::clone(&self.store_release_provider);
        let cache_path = self.store_cache_path.clone().or_else(manifest::cache_path);
        let outdated_override = self.store_outdated_override.clone();
        let host_override = self.store_host_tools_override;
        std::thread::spawn(move || {
            // İmzalı uzak katalog: doğrulanırsa uygulanır; aksi hâlde yok sayılır.
            let (signed_catalog, catalog_note) =
                match crate::store::remote::try_refresh_from_remote(None) {
                    Ok((store, crate::store::remote::CatalogRefresh::Updated { entries })) => (
                        Some(store),
                        Some(format!(
                            "Nova-Store kataloğu imzalı güncellendi ({entries} kayıt)."
                        )),
                    ),
                    Ok((_, crate::store::remote::CatalogRefresh::KeptTrusted { reason })) => {
                        (None, Some(format!("Katalog korundu: {reason}")))
                    }
                    Err(reason) => (None, Some(format!("Katalog: uzak yok/imza yok — {reason}"))),
                };

            let mut results: BTreeMap<String, Result<ResolvedRelease, String>> = BTreeMap::new();
            let mut cache = cache_path
                .as_ref()
                .map(|p| manifest::load_cache(p))
                .unwrap_or_default();
            let now = manifest::now_secs();
            for (id, source) in sources {
                // Taze önbellek kaydı ağa çıkmaz.
                let resolved = match cache.fresh(&id, now) {
                    Some(cached) => Ok(cached.release.clone()),
                    None => {
                        // Süresi dolmuş kayıt **koşullu** sorgulanır: sunucu
                        // değişiklik yoksa 304 döner ve API hız sınırı harcanmaz.
                        let etag = cache.get(&id).and_then(|c| c.etag.clone());
                        match provider.resolve(&source, etag.as_deref()) {
                            Ok(ConditionalRelease::NotModified) => cache
                                .get(&id)
                                .map(|c| c.release.clone())
                                .ok_or_else(|| "önbellek kaydı bulunamadı".to_string()),
                            Ok(ConditionalRelease::Fresh { release, etag }) => {
                                cache.put(&id, release.clone(), now, etag);
                                Ok(release)
                            }
                            Err(e) => Err(e),
                        }
                    }
                };
                results.insert(id, resolved);
            }
            if let Some(path) = cache_path {
                let _ = manifest::save_cache(&path, &cache);
            }

            let host = host_override.unwrap_or_else(host::HostTools::detect);
            let os = host::detect_host_os();
            let outdated =
                outdated_override.unwrap_or_else(|| host::OutdatedPackages::probe(&host));
            let pm_updates =
                host::collect_pm_updates(&pm_entries, &installed_ids, &host, os, &outdated);
            let _ = tx.send(StoreCheckOutcome {
                releases: results,
                pm_updates,
                signed_catalog,
                catalog_note,
                outdated,
            });
        });

        self.store_check_job = Some(StoreCheckJob { receiver: rx });
        self.status_message =
            "Mağaza kataloğu (imza), sürümler ve PM güncellemeleri denetleniyor...".into();
    }

    /// `u` denetiminin sonucunu kullanıcının anlayacağı tek cümleye çevirir.
    ///
    /// Sayı, Güncelleme merkezinin (`v`) gösterdiği listeyle aynıdır: yalnız
    /// **kurulu** uygulamalar. Adlar yazılır, nereye bakılacağı söylenir.
    pub fn update_check_summary(&self) -> String {
        let items = self.update_center_items();
        // Yalnız kurulu uygulamaların hataları: katalogdaki yüzlerce kurulmamış
        // uygulamanın GitHub sınırı kullanıcıyı ilgilendirmez.
        let failed = self
            .store_check_errors
            .keys()
            .filter(|id| self.store_status(id) == crate::detection::InstalledStatus::Installed)
            .count();
        let mut msg = if items.is_empty() {
            "Denetim bitti: kurulu Mağaza uygulamalarınızın tümü güncel.".to_string()
        } else {
            let names: Vec<String> = items
                .iter()
                .take(3)
                .map(|i| {
                    if i.via_pm {
                        format!("{}: paket yöneticisiyle", i.name)
                    } else if i.from.is_empty() {
                        format!("{} → {}", i.name, i.to)
                    } else {
                        format!("{} {} → {}", i.name, i.from, i.to)
                    }
                })
                .collect();
            let more = items.len().saturating_sub(names.len());
            let list = if more > 0 {
                format!("{} ve {more} tane daha", names.join(", "))
            } else {
                names.join(", ")
            };
            format!(
                "Denetim bitti: kurulu {} uygulamanın güncellemesi var ({list}). \
                 Görmek ve güncellemek için v (Güncelleme merkezi).",
                items.len()
            )
        };
        if failed > 0 {
            msg.push_str(&format!(
                " {failed} uygulamanın sürümü öğrenilemedi (ağ / GitHub sınırı)."
            ));
        }
        msg
    }

    /// Arka plandaki sürüm denetimini kontrol eder.
    ///
    /// Sonuç geldiğinde [`App::store_updates`] ve [`App::store_pm_updates`]
    /// doldurulur; yeni sürüm / PM güncellemesi sayı ile bildirilir.
    pub fn poll_store_check(&mut self) {
        let Some(job) = self.store_check_job.take() else {
            return;
        };
        match job.receiver.try_recv() {
            Ok(outcome) => {
                let mut updates = BTreeMap::new();
                let mut errors = BTreeMap::new();
                let mut newer = 0usize;
                for (id, result) in outcome.releases {
                    match result {
                        Ok(release) => {
                            let current = self
                                .store
                                .get_by_id(&id)
                                .and_then(|e| e.version.clone())
                                .unwrap_or_default();
                            if manifest::is_newer(&release.version, &current) {
                                newer += 1;
                            }
                            updates.insert(id, release);
                        }
                        Err(message) => {
                            errors.insert(id, message);
                        }
                    }
                }
                let pm_count = outcome.pm_updates.len();
                if let Some(store) = outcome.signed_catalog {
                    self.store = store;
                    self.forget_ways();
                    self.forget_found();
                    self.refresh_store_status();
                    self.sync_installed_store_apps_to_catalog();
                    // Seçim indekslerini güvenli aralığa çek.
                    let cats = STORE_CATEGORIES.len();
                    if cats > 0 {
                        self.store_category_index = self.store_category_index.min(cats - 1);
                    }
                    let apps = self.filtered_store_apps().len();
                    if apps > 0 {
                        self.store_app_index = self.store_app_index.min(apps - 1);
                    } else {
                        self.store_app_index = 0;
                    }
                }
                self.store_updates = updates;
                self.store_pm_updates = outcome.pm_updates;
                self.store_check_errors = errors;
                self.update_check_ran = true;
                if self.view == pages::View::Pages {
                    self.show_updates(&outcome.outdated);
                    return;
                }
                let _ = (newer, pm_count);
                let mut status = self.update_check_summary();
                if let Some(note) = outcome.catalog_note {
                    // Uzak katalog henüz yokken (404) gürültüyü kıs: yalnızca
                    // başarılı güncellemede veya açık hata dışı kısa not.
                    if note.contains("imzalı güncellendi") {
                        status = format!("{note} {status}");
                    }
                }
                self.status_message = status;
            }
            Err(TryRecvError::Empty) => {
                // Denetim hâlâ sürüyor.
                self.store_check_job = Some(job);
            }
            Err(TryRecvError::Disconnected) if self.view == pages::View::Pages => {
                let failed = self.say(crate::i18n::Msg::UpdatesFailed);
                self.notice(format!(
                    "{} {failed}",
                    self.say(crate::i18n::Msg::ErrorPrefix)
                ));
            }
            Err(TryRecvError::Disconnected) => {
                self.status_message = "Hata: sürüm denetimi beklenmedik şekilde sonlandı.".into();
            }
        }
    }

    /// Görünür Mağaza / Kurulu detayı için doğrulanmış GitHub deposu.
    ///
    /// Yalnızca `release.repo` veya `repository_url` (Kurulu’da özel `repo_url`).
    pub fn visible_detail_github_repo(&self) -> Option<crate::store::stars::VerifiedGithubRepo> {
        if self.tab == Tab::Store {
            let entry = self.selected_store_app()?;
            return crate::store::stars::verified_repo_for_store_entry(entry);
        }
        if matches!(self.tab, Tab::Settings | Tab::Commands) {
            return None;
        }
        let tool = self.selected_tool()?;
        let store = crate::store::sync::find_store_for_catalog_tool(
            self.store.entries(),
            &tool.id,
            &tool.executable,
            &tool.args,
        );
        crate::store::stars::verified_repo_for_tool(tool.repo_url.as_deref(), store)
    }

    /// Detay görünürken yıldız sayısını (gerekirse) arka planda ister.
    ///
    /// Taze sayı önbellekteyse, depo bu oturumda zaten sorulduysa ya da başka
    /// bir sorgu sürüyorsa ağa çıkılmaz. Süresi geçmiş sayı yenilenirken
    /// ekranda kalır. Aynı anda en fazla bir istek (hız sınırı dostu).
    pub fn ensure_github_stars_for_visible_detail(&mut self) {
        let Some(repo) = self.visible_detail_github_repo() else {
            return;
        };
        let key = repo.key();
        if !self
            .github_stars_cache
            .needs_fetch(&key, crate::store::manifest::now_secs())
        {
            return;
        }
        // Bir sorgu sürüyor (bu depo ya da başkası); bitmesini bekle (sıralı).
        if self.github_stars_job.is_some() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        let owner = repo.owner.clone();
        let name = repo.name.clone();
        let key_for_thread = key.clone();
        let fetch = self.github_stars_fetcher;
        std::thread::spawn(move || {
            let result = fetch(&owner, &name);
            let _ = tx.send(crate::store::stars::StarsFetchOutcome {
                key: key_for_thread,
                result,
            });
        });
        self.github_stars_job = Some(GithubStarsJob { key, receiver: rx });
    }

    /// Arka plan yıldız sorgusunu kontrol eder; sonucu önbelleğe (ve
    /// kalıcıysa diske) yazar.
    pub fn poll_github_stars(&mut self) {
        let Some(job) = self.github_stars_job.take() else {
            return;
        };
        let now = crate::store::manifest::now_secs();
        match job.receiver.try_recv() {
            Ok(outcome) => self.github_stars_cache.record(outcome, now),
            Err(TryRecvError::Empty) => {
                self.github_stars_job = Some(job);
            }
            Err(TryRecvError::Disconnected) => {
                // Sessiz: bilinen sayı kalır, yoksa detayda "Yıldız: —".
                self.github_stars_cache.record(
                    crate::store::stars::StarsFetchOutcome {
                        key: job.key,
                        result: Err("yıldız sorgusu sonlandı".into()),
                    },
                    now,
                );
            }
        }
    }

    /// Seçili mağaza uygulaması için bulunan yeni arşiv sürümü.
    pub fn store_update_for(&self, id: &str) -> Option<&ResolvedRelease> {
        self.store_updates.get(id)
    }

    /// `U` sonrası paket yöneticisi güncelleme planı.
    pub fn store_pm_update_for(&self, id: &str) -> Option<&PmUpdatePlan> {
        self.store_pm_updates.get(id)
    }

    /// Arşiv veya PM güncellemesi var mı (↑ işareti).
    pub fn store_has_pending_update(&self, id: &str) -> bool {
        if let Some(release) = self.store_update_for(id) {
            let current = self
                .store
                .get_by_id(id)
                .and_then(|e| e.version.clone())
                .unwrap_or_default();
            if manifest::is_newer(&release.version, &current) {
                return true;
            }
        }
        self.store_pm_updates.contains_key(id)
    }
}
