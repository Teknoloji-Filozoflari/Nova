//! Ayarlar sekmesi: eylem listesi, tema ve dil seçicileri, Nova güncelleme denetimi,
//! katalog/banka yenileme ve gelişmiş ayarlar.

use super::*;

impl App {
    /// Ayarlar sekmesi fare tıklaması (tema/dil paneli açık/kapalı, geniş/dar).
    pub(super) fn handle_settings_mouse_click(
        &mut self,
        x: u16,
        y: u16,
        areas: crate::ui::ClickAreas,
    ) {
        use crate::ui::list_index_at_y;

        let panel_top = areas.content_top;
        let panel_h = areas.content_height;
        const SETTINGS_ACTIONS: usize = 7;

        // Alanlar `draw_content` ile aynı: geniş ekranda seçici eylemlerin
        // sağında, dar ekranda alt yarıda. `picker_hit`: (seçici, üst, yükseklik).
        let (actions_h, picker_hit) = match self.settings_picker {
            Some(picker) if areas.wide => {
                let side_start = areas.category_end_x.saturating_add(areas.secondary_width);
                let hit = x >= side_start;
                (panel_h, hit.then_some((picker, panel_top, panel_h)))
            }
            Some(picker) => {
                let half = (panel_h / 2).max(3);
                let picker_top = panel_top.saturating_add(half);
                let hit = y >= picker_top;
                (
                    half,
                    hit.then_some((picker, picker_top, panel_h.saturating_sub(half))),
                )
            }
            None => (panel_h, None),
        };

        if let Some((picker, top, height)) = picker_hit {
            self.click_settings_picker(picker, y, top, height);
        } else if let Some(row) = list_index_at_y(
            y,
            panel_top,
            actions_h,
            self.settings_action_index,
            SETTINGS_ACTIONS,
        ) {
            self.apply_settings_action_click(row);
        }
    }

    /// Ayarlar seçicisinde tıklanan satırı seçer ve odağı seçiciye verir.
    pub(super) fn click_settings_picker(
        &mut self,
        picker: SettingsPicker,
        y: u16,
        top: u16,
        height: u16,
    ) {
        let (index, len, focus) = match picker {
            SettingsPicker::Theme => (
                &mut self.theme_picker_index,
                crate::ui::UiTheme::all().len(),
                PanelFocus::ThemePicker,
            ),
            SettingsPicker::Language => (
                &mut self.language_picker_index,
                crate::i18n::Language::all().len(),
                PanelFocus::LanguagePicker,
            ),
        };
        if let Some(row) = crate::ui::list_index_at_y(y, top, height, *index, len) {
            *index = row;
            self.focus = focus;
        }
    }

    /// Ayarlar listesinde tıklanan eylemi uygular (Tema / Dil → paneli aç).
    pub(super) fn apply_settings_action_click(&mut self, index: usize) {
        self.settings_action_index = index.min(6);
        self.focus = PanelFocus::Tool;
        match self.settings_action_index {
            4 => self.open_theme_picker(),
            5 => self.open_language_picker(),
            3 => {
                self.settings_picker = None;
                self.modal = modal::Modal::ToolForm(Box::default());
            }
            6 => {
                self.settings_picker = None;
                let _ = self.toggle_hide_command_drafts();
            }
            _ => {
                self.settings_picker = None;
            }
        }
    }

    /// Ayarlar sekmesine geçer (Mağaza'nın altı).
    pub fn select_settings_tab(&mut self) {
        self.set_tab(Tab::Settings);
        self.settings_picker = None;
        self.settings_action_index = 0;
        self.focus = PanelFocus::Tool;
        self.status_message = "Ayarlar: Nova güncelle / Mağaza kataloğu / Komut bankası / Özel araç / Tema / Dil. Enter uygular."
            .into();
    }

    /// Ayarlar yan paneli (tema veya dil) açık mı?
    pub fn settings_side_picker_open(&self) -> bool {
        self.settings_picker.is_some()
    }

    /// Etkin UI teması (`prefs.theme`).
    pub fn ui_theme(&self) -> crate::ui::UiTheme {
        crate::ui::UiTheme::parse(self.state.file.prefs.theme.as_deref().unwrap_or(""))
    }

    /// Etkin arayüz dili (`prefs.language`).
    pub fn ui_lang(&self) -> crate::i18n::Language {
        crate::i18n::Language::parse(self.state.file.prefs.language.as_deref().unwrap_or(""))
    }

    /// Temayı bir sonraki değere alır ve state.toml'a yazar (geriye dönük).
    pub fn cycle_theme(&mut self) -> Result<crate::ui::UiTheme, String> {
        self.set_theme(self.ui_theme().next())
    }

    /// Seçilen temayı uygular ve kalıcılaştırır.
    pub fn set_theme(&mut self, theme: crate::ui::UiTheme) -> Result<crate::ui::UiTheme, String> {
        self.state.file.prefs.theme = Some(theme.id().to_string());
        self.persist_state()
            .map_err(|e| format!("Tema kaydedilemedi: {e}"))?;
        Ok(theme)
    }

    /// Seçilen dili uygular ve kalıcılaştırır.
    pub fn set_language(
        &mut self,
        language: crate::i18n::Language,
    ) -> Result<crate::i18n::Language, String> {
        self.state.file.prefs.language = Some(language.id().to_string());
        self.persist_state()
            .map_err(|e| format!("Dil kaydedilemedi: {e}"))?;
        Ok(language)
    }

    /// Tema seçici yan panelini açar.
    pub fn open_theme_picker(&mut self) {
        self.settings_picker = Some(SettingsPicker::Theme);
        self.theme_picker_index = self.ui_theme().index();
        self.settings_action_index = 4;
        self.focus = PanelFocus::ThemePicker;
        self.status_message = self.ui_lang().t(crate::i18n::Msg::ThemePickHint).into();
    }

    /// Dil seçici yan panelini açar.
    pub fn open_language_picker(&mut self) {
        self.settings_picker = Some(SettingsPicker::Language);
        self.language_picker_index = self.ui_lang().index();
        self.settings_action_index = 5;
        self.focus = PanelFocus::LanguagePicker;
        self.status_message = self.ui_lang().t(crate::i18n::Msg::LanguagePickHint).into();
    }

    /// Açık tema/dil seçicisini kapatır (Ayarlar listesine döner).
    pub fn close_settings_picker(&mut self) {
        let Some(picker) = self.settings_picker.take() else {
            return;
        };
        let (picker_focus, closed) = match picker {
            SettingsPicker::Theme => (PanelFocus::ThemePicker, crate::i18n::Msg::ThemeClosed),
            SettingsPicker::Language => {
                (PanelFocus::LanguagePicker, crate::i18n::Msg::LanguageClosed)
            }
        };
        if self.focus == picker_focus {
            self.focus = PanelFocus::Tool;
        }
        self.status_message = self.ui_lang().t(closed).into();
    }

    /// Seçici satırındaki temayı uygular.
    pub fn apply_theme_at_picker_index(&mut self) -> Result<crate::ui::UiTheme, String> {
        let themes = crate::ui::UiTheme::all();
        let theme = themes
            .get(self.theme_picker_index.min(themes.len().saturating_sub(1)))
            .copied()
            .unwrap_or_default();
        match self.set_theme(theme) {
            Ok(theme) => {
                let lang = self.ui_lang();
                self.status_message = format!(
                    "{}: {} ({})",
                    lang.t(crate::i18n::Msg::ThemeSaved),
                    theme.label_for(lang),
                    theme.id()
                );
                Ok(theme)
            }
            Err(e) => {
                self.status_message =
                    format!("{} {e}", self.ui_lang().t(crate::i18n::Msg::ErrorPrefix));
                Err(e)
            }
        }
    }

    /// Seçici satırındaki dili uygular.
    pub fn apply_language_at_picker_index(&mut self) -> Result<crate::i18n::Language, String> {
        let languages = crate::i18n::Language::all();
        let language = languages
            .get(
                self.language_picker_index
                    .min(languages.len().saturating_sub(1)),
            )
            .copied()
            .unwrap_or_default();
        match self.set_language(language) {
            Ok(language) => {
                self.status_message = format!(
                    "{}: {} ({})",
                    language.t(crate::i18n::Msg::LanguageSaved),
                    language.native_name(),
                    language.id()
                );
                Ok(language)
            }
            Err(e) => {
                self.status_message =
                    format!("{} {e}", self.ui_lang().t(crate::i18n::Msg::ErrorPrefix));
                Err(e)
            }
        }
    }

    /// Nova güncelleme modalını açar ve denetimi hemen çalıştırır (Ayarlar / `U`).
    pub fn start_nova_update_check(&mut self) {
        self.modal = modal::Modal::UpdateCheck {
            status: modal::UpdateStatus::Idle,
            check: None,
            error: None,
        };
        self.run_nova_update_check();
    }

    /// GitHub Releases üzerinden Nova ikili self-update denetimini çalıştırır.
    ///
    /// Bu yol `cargo build` / kaynak güncellemesi değildir; yalnızca yayınlanmış
    /// ikili varsa `~/.local/bin/nova` kurulumunu önerir. Sonuç hem modalda hem
    /// durum satırında görünür (sessiz no-op yok).
    pub fn run_nova_update_check(&mut self) {
        if !matches!(self.modal, modal::Modal::UpdateCheck { .. }) {
            self.modal = modal::Modal::UpdateCheck {
                status: modal::UpdateStatus::Checking,
                check: None,
                error: None,
            };
        }
        if let modal::Modal::UpdateCheck {
            status,
            check,
            error,
        } = &mut self.modal
        {
            *status = modal::UpdateStatus::Checking;
            *check = None;
            *error = None;
        }
        self.status_message =
            "Nova güncellemesi: GitHub Releases denetleniyor (repo main için G)…".into();

        let provider = self.update_provider.as_ref();
        let current = provider.current_version();
        let fetched = provider.fetch_latest_release();

        let (result, status_msg) = match fetched {
            Ok(Some(release)) => {
                let latest = release.version.clone();
                if release.version > current {
                    let msg = format!(
                        "Yeni Nova sürümü: v{latest} (şu an v{current}). Enter ile kurulum onayı."
                    );
                    (
                        UpdateCheck::UpdateAvailable {
                            current,
                            latest,
                            release: Box::new(release),
                        },
                        msg,
                    )
                } else {
                    (
                        UpdateCheck::UpToDate { current: current.clone() },
                        format!(
                            "Nova Releases’a göre güncel (v{current}). Repo main için G: cargo install --git."
                        ),
                    )
                }
            }
            Ok(None) => (
                UpdateCheck::NoPublishedRelease {
                    current: current.clone(),
                },
                format!(
                    "GitHub’da Nova ikili yayını yok (v{current}). G: repo main’den cargo install --git (ağ+derleme)."
                ),
            ),
            Err(e) => {
                let msg = format!("Güncelleme denetimi başarısız: {e}");
                (UpdateCheck::Error(e), msg)
            }
        };

        if let modal::Modal::UpdateCheck {
            status,
            check,
            error,
        } = &mut self.modal
        {
            match &result {
                UpdateCheck::Error(e) => {
                    *error = Some(e.clone());
                    *check = Some(result);
                }
                other => {
                    *error = None;
                    *check = Some(other.clone());
                }
            }
            *status = modal::UpdateStatus::Done;
        }
        self.status_message = status_msg;
    }

    /// Ayarlar sekmesindeki seçili eylemi uygular.
    pub fn activate_settings_action(&mut self) {
        match self.settings_action_index {
            0 => self.start_nova_update_check(),
            1 => self.start_store_catalog_refresh(),
            2 => self.start_commands_bank_refresh(),
            3 => {
                self.modal = modal::Modal::ToolForm(Box::default());
                self.status_message =
                    "Özel araç: ad, program, kategori… Esc iptal, Enter gözden geçir.".into();
            }
            4 => self.open_theme_picker(),
            5 => self.open_language_picker(),
            _ => {
                let _ = self.toggle_hide_command_drafts();
            }
        }
    }

    /// Mağaza kataloğunu yeniler: önce imzalı Releases; imzasız Nova-Store
    /// `main` yalnızca yedek ([`crate::store::channel::signed_first`]).
    pub fn start_store_catalog_refresh(&mut self) {
        self.status_message = "Mağaza kataloğu yenileniyor (imzalı Releases)…".into();
        let (store, note) = crate::store::repo_sync::refresh_signed_then_repo(&self.store);
        self.store = store;
        self.forget_ways();
        self.refresh_store_status();
        self.status_message = note;
    }

    /// Komut bankasını yeniler: önce imzalı Releases; imzasız Nova-Commands
    /// `main` yalnızca yedek ([`crate::store::channel::signed_first`]).
    ///
    /// Mağaza kataloğundan ayrıdır; `kind: nova-commands-bank` korunur.
    /// Durum satırı hangi yolun kullanıldığını söyler.
    pub fn start_commands_bank_refresh(&mut self) {
        self.status_message = "Komut bankası yenileniyor (imzalı Releases)…".into();
        let current_sha = self
            .commands_bank
            .content_sha256
            .clone()
            .or_else(commands::loader::embedded_content_sha256);
        let (fetched, note) = commands::refresh_signed_then_repo(current_sha.as_deref());
        if let Some(fetched) = fetched {
            self.commands_bank = fetched.bank;
            self.commands_search_index = fetched.search_index;
            self.commands_category_index = 0;
            self.commands_entry_index = 0;
            self.refresh_local_commands_stub();
        }
        self.status_message = note;
    }

    /// Gelişmiş ayarlar modalını açar (terminal, medya varsayılanları…).
    pub fn open_advanced_settings_modal(&mut self) {
        self.modal = modal::Modal::Settings {
            preferred_terminal: self
                .state
                .file
                .prefs
                .preferred_terminal
                .clone()
                .unwrap_or_default(),
            default_working_dir: self
                .state
                .file
                .prefs
                .default_working_dir
                .clone()
                .unwrap_or_default(),
            theme: self.state.file.prefs.theme.clone().unwrap_or_default(),
            default_ai_tool: self
                .state
                .file
                .prefs
                .default_ai_tool
                .clone()
                .unwrap_or_default(),
            default_image_app: self
                .state
                .file
                .prefs
                .default_image_app
                .clone()
                .unwrap_or_default(),
            default_video_app: self
                .state
                .file
                .prefs
                .default_video_app
                .clone()
                .unwrap_or_default(),
            language: self.ui_lang().id().to_string(),
            focus: 0,
            error: None,
        };
    }

    /// Tercihleri doğrular, kaydeder ve yazma başarısız olursa belleği geri
    /// alır. Eksik çalışma dizinini oluşturmaz.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn save_settings(
        &mut self,
        preferred_terminal: &str,
        default_working_dir: &str,
        theme: &str,
        default_ai_tool: &str,
        default_image_app: &str,
        default_video_app: &str,
        language: &str,
    ) -> Result<(), String> {
        let terminal = preferred_terminal.trim();
        let preferred_terminal = if terminal.is_empty() {
            None
        } else if let Some(adapter) = crate::launcher::find_adapter_by_name(terminal) {
            Some(adapter.executable().to_string())
        } else {
            return Err(format!(
                "Desteklenmeyen terminal '{terminal}' (desteklenen: {}; boş = otomatik).",
                crate::launcher::supported_executables_list()
            ));
        };

        let default_working_dir = if default_working_dir.trim().is_empty() {
            None
        } else {
            let path = state::normalize_project_path(default_working_dir)?;
            let metadata = std::fs::metadata(&path)
                .map_err(|e| format!("Varsayılan dizin '{}' okunamadı: {e}", path.display()))?;
            if !metadata.is_dir() {
                return Err(format!(
                    "Varsayılan çalışma yolu bir dizin değil: '{}'.",
                    path.display()
                ));
            }
            Some(path.to_string_lossy().into_owned())
        };

        // Varsayılan AI aracı: boş (seçim yok) veya kurulu bir AI kategorisindeki
        // araç olmalıdır.
        let default_ai_tool = if default_ai_tool.trim().is_empty() {
            None
        } else {
            let id = default_ai_tool.trim().to_string();
            let entry = self
                .catalog
                .get_by_id(&id)
                .ok_or_else(|| format!("'{id}' katalogda bulunamadı."))?;
            if entry.category != "AI ve Kodlama" {
                return Err(format!(
                    "'{id}' AI kategorisinde değil; yalnızca AI araçları varsayılan AI seçilebilir."
                ));
            }
            use crate::detection::InstalledStatus;
            if entry.status != InstalledStatus::Installed {
                return Err(format!(
                    "'{id}' kurulu değil; varsayılan AI olarak ayarlanamadı."
                ));
            }
            Some(id)
        };

        // Resim/video varsayılanları: boş (seçim yok) veya katalogda bulunan bir uygulama.
        let validate_app = |id: &str, kind: &str| -> Result<Option<String>, String> {
            if id.trim().is_empty() {
                return Ok(None);
            }
            let id = id.trim().to_string();
            let entry = self
                .catalog
                .get_by_id(&id)
                .ok_or_else(|| format!("'{id}' katalogda bulunamadı."))?;
            use crate::detection::InstalledStatus;
            if entry.status != InstalledStatus::Installed {
                return Err(format!(
                    "'{id}' kurulu değil; varsayılan {kind} uygulaması olarak ayarlanamadı."
                ));
            }
            Ok(Some(id))
        };
        let default_image_app = validate_app(default_image_app, "resim")?;
        let default_video_app = validate_app(default_video_app, "video")?;

        let language = crate::i18n::Language::parse(language).id().to_string();

        let old = self.state.file.prefs.clone();
        self.state.file.prefs.preferred_terminal = preferred_terminal;
        self.state.file.prefs.default_working_dir = default_working_dir;
        self.state.file.prefs.theme = Some(theme.trim().to_string());
        self.state.file.prefs.default_ai_tool = default_ai_tool;
        self.state.file.prefs.default_image_app = default_image_app;
        self.state.file.prefs.default_video_app = default_video_app;
        self.state.file.prefs.language = Some(language);
        if let Err(error) = self.persist_state() {
            self.state.file.prefs = old;
            return Err(format!("Ayarlar kaydedilemedi: {error}"));
        }
        Ok(())
    }
}
