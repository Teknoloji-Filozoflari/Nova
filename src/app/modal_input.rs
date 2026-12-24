//! Pencere (modal) tuşları ve faresi: açık modalın tuş ve fare olaylarını işler,
//! onaylanan eylemleri uygular.

use super::*;

impl App {
    /// Etkin proje dizininin listedeki satırı (yoksa 0).
    pub(super) fn project_cursor(&self) -> usize {
        let active = self.state.active_project.clone();
        active
            .and_then(|a| self.state.project_dirs().iter().position(|p| p == &a))
            .unwrap_or(0)
    }

    /// Modal açıkken gelen tuşları dağıtır.
    ///
    /// Yalnızca tuş kodu alınır: imzada `key.code` deseydik, `current`
    /// (modal) ödünçlüyken `self`i ödünç alan çağrılar
    /// (`state.add_project_dir` gibi) derlenemezdi.
    #[allow(unused_variables)]
    pub fn handle_modal_key(&mut self, code: crossterm::event::KeyCode) -> Result<(), NovaError> {
        match self.apply_modal_key(code) {
            Ok(Some(next)) => self.modal = next,
            Ok(None) => {}
            Err(e) => return Err(e),
        }
        Ok(())
    }

    /// Pencere açıkken gelen fare olayı.
    ///
    /// Tekerlek, listelerde ve iş günlüğünde ↑/↓ tuşudur. Sol tık liste
    /// satırını seçer; zaten seçili satıra tık Enter'dır (tıkla seç, yeniden
    /// tıkla aç). Formlarda tık yalnızca alana odaklanır. Kutunun dışına,
    /// başlık ve ipucu satırlarına tık yoksayılır: pencere kapanmaz, yazılan
    /// metin kaybolmaz. Onay penceresi fareyle onaylanmaz; önceki penceredeki
    /// çift tık yanlışlıkla bir kaldırmayı onaylayamaz.
    pub(super) fn handle_modal_mouse(
        &mut self,
        mouse: crossterm::event::MouseEvent,
    ) -> Result<(), NovaError> {
        use crossterm::event::{KeyCode, MouseButton, MouseEventKind};

        match mouse.kind {
            MouseEventKind::ScrollUp if self.modal.wheel_navigates() => {
                self.handle_modal_key(KeyCode::Up)
            }
            MouseEventKind::ScrollDown if self.modal.wheel_navigates() => {
                self.handle_modal_key(KeyCode::Down)
            }
            MouseEventKind::Down(MouseButton::Left) => {
                self.click_modal_row(mouse.column, mouse.row)
            }
            _ => Ok(()),
        }
    }

    /// Pencerede tıklanan satırı seçer; zaten seçiliyse açar.
    fn click_modal_row(&mut self, x: u16, y: u16) -> Result<(), NovaError> {
        use crossterm::event::KeyCode;

        let Some((w, h)) = self.terminal_size else {
            return Ok(());
        };
        let screen = ratatui::layout::Rect::new(0, 0, w, h);
        let Some(hit) = crate::ui::modal::row_at(self, screen, x, y) else {
            return Ok(());
        };
        let opens = hit.selected == Some(hit.item) && self.modal.click_opens_selected();
        self.select_modal_item(hit.item);
        if !opens {
            return Ok(());
        }
        // Dosya seçicide Enter yalnızca dosya açar; klasöre tık içine girer (→).
        let key = match &self.modal {
            modal::Modal::FilePicker { state } if state.selected_is_dir() => KeyCode::Right,
            _ => KeyCode::Enter,
        };
        self.handle_modal_key(key)
    }

    /// Fareyle tıklanan öğeyi pencerede seçer: liste satırı ya da form alanı.
    fn select_modal_item(&mut self, item: usize) {
        match &mut self.modal {
            modal::Modal::ProjectPicker { index }
            | modal::Modal::ChecklistTargetPicker { index }
            | modal::Modal::Updates { index }
            | modal::Modal::StoreProfiles { index }
            | modal::Modal::StoreInstalledMenu { index, .. }
            | modal::Modal::StoreManualMenu { index, .. }
            | modal::Modal::ToolActionsMenu { index, .. }
            | modal::Modal::Onboarding { index }
            | modal::Modal::Palette { index, .. } => *index = item,
            modal::Modal::History => self.quick_access_index = item,
            modal::Modal::ToolForm(form) => form.focus = item,
            modal::Modal::Settings { focus, .. } => *focus = item,
            modal::Modal::FilePicker { state } => state.selected = item,
            _ => {}
        }
    }

    /// `handle_modal_key`ün gövdesi: sonucu döndürür, `self.modal`e yazmaz.
    ///
    /// Modal, düğümlerini yerinde güncelleyebilmek için `self`ten dışarı
    /// alınır (`None` bırakılır). Çağıran yazımı tek noktada yaptığı için
    /// yürütme sırasında `self.modal`in ara değeri (alınma anındaki `None`
    /// dahil) hiçbir yoldan gözlenmez.
    pub(super) fn apply_modal_key(
        &mut self,
        code: crossterm::event::KeyCode,
    ) -> Result<Option<modal::Modal>, NovaError> {
        use crossterm::event::KeyCode;

        let mut next = std::mem::replace(&mut self.modal, modal::Modal::None);
        // Dal içinden modal değiştirilirse (Esc, Enter, 'a' gibi) buraya yazılır.
        let mut decided: Option<modal::Modal> = None;
        let mut take = |m: modal::Modal| decided = Some(m);
        match &mut next {
            modal::Modal::None => {}
            modal::Modal::Confirm { action, .. } => match code {
                KeyCode::Enter => {
                    let action = action.clone();
                    self.confirm_action(action);
                    // `begin_job` ilerleme modalını `self.modal`e yazar; onu koru.
                    if matches!(self.modal, modal::Modal::JobProgress { .. }) {
                        take(std::mem::replace(&mut self.modal, modal::Modal::None));
                    } else {
                        take(modal::Modal::None);
                    }
                }
                KeyCode::Esc | KeyCode::Char('n') | KeyCode::Char('N') => {
                    self.status_message = "İşlem iptal edildi.".into();
                    take(modal::Modal::None);
                }
                _ => {
                    // Onay ekranında bilinmeyen tuş hiçbir şey yapmaz
                    // (yanlışlıkla onay oluşmasın).
                }
            },
            modal::Modal::ToolForm(form) => {
                // Form düğümü yerinde tutulur: doğrulama başarısız olursa
                // düzeltilmiş form geri konur, başarılıysa form zaten
                // `ToolReview` içine taşınmıştır.
                let mut taken = std::mem::replace(form, Box::new(form::ToolForm::default()));
                match self.handle_form_key(&mut taken, code) {
                    // Esc formu kapatır, Enter inceleme ekranını açar.
                    FormOutcome::Closed => take(modal::Modal::None),
                    FormOutcome::Review(review) => take(review),
                    FormOutcome::Editing => next = modal::Modal::ToolForm(taken),
                }
            }
            modal::Modal::ToolReview { form, valid } => match code {
                KeyCode::Enter => {
                    let valid = (**valid).clone();
                    let form = (**form).clone();
                    // Kayıt sonucu dönüş değerinden okunur; modal alınmışken
                    // `self.modal`e bakılmaz.
                    let persisted = self.save_new_tool(&form, &valid);
                    let review = modal::Modal::ToolReview {
                        form: Box::new(form),
                        valid: Box::new(valid),
                    };
                    if persisted {
                        self.tell_tool_added();
                        take(modal::Modal::None);
                    } else {
                        // Kayıt kalıcı olmadı: inceleme ekranı açık kalır,
                        // kullanıcı hata mesajını görüp yeniden deneyebilir.
                        take(review);
                    }
                }
                KeyCode::Esc => take(modal::Modal::ToolForm(form.clone())),
                _ => {}
            },
            modal::Modal::ProjectPicker { index } => match code {
                KeyCode::Esc => take(modal::Modal::None),
                KeyCode::Up | KeyCode::Char('k') => *index = index.saturating_sub(1),
                KeyCode::Down | KeyCode::Char('j') => {
                    let max = self.state.project_dirs().len().saturating_sub(1);
                    *index = (*index + 1).min(max);
                }
                KeyCode::Enter => {
                    let dirs = self.state.project_dirs();
                    if let Some(path) = dirs.get(*index) {
                        let path = path.clone();
                        self.state.set_active_project(Some(path.clone()));
                        self.status_message = format!(
                            "Etkin proje dizini: {} (yalnızca bu oturum).",
                            path.display()
                        );
                        // Tercih kalıcı değil; her açılışta varsayılan
                        // çalışma dizinine dönülür.
                    } else {
                        self.status_message = "Proje dizini listesi boş; 'A' ile ekle.".into();
                    }
                }
                KeyCode::Char('a') | KeyCode::Char('A') => take(modal::Modal::ProjectAdd {
                    input: String::new(),
                    error: None,
                }),
                KeyCode::Char('d') | KeyCode::Char('D') => {
                    let dirs = self.state.project_dirs();
                    if let Some(path) = dirs.get(*index) {
                        take(modal::Modal::Confirm {
                            question: format!(
                                "'{}' listeden çıkarılsın mı? Dizin diskten silinmez.",
                                path.display()
                            ),
                            action: modal::ConfirmAction::RemoveProject { path: path.clone() },
                        });
                    }
                }
                _ => {}
            },
            modal::Modal::Palette { query, index } => match code {
                KeyCode::Esc => take(modal::Modal::None),
                KeyCode::Up => *index = index.saturating_sub(1),
                KeyCode::Down => {
                    let max = self.palette_items(query).len().saturating_sub(1);
                    *index = (*index + 1).min(max);
                }
                KeyCode::Backspace => {
                    query.pop();
                    *index = 0;
                }
                KeyCode::Enter => {
                    if let Some(item) = self.palette_items(query).into_iter().nth(*index) {
                        self.activate_palette_target(item.target);
                        // Eylem kendi penceresini açtıysa (ör. güncelleme
                        // merkezi) o kalır; açmadıysa palet kapanır.
                        take(std::mem::replace(&mut self.modal, modal::Modal::None));
                    }
                }
                KeyCode::Char(c) if !c.is_control() => {
                    query.push(c);
                    *index = 0;
                }
                _ => {}
            },
            modal::Modal::ProjectAdd { input, error } => match code {
                KeyCode::Esc => take(modal::Modal::ProjectPicker { index: 0 }),
                KeyCode::Backspace => {
                    input.pop();
                    *error = None;
                }
                KeyCode::Enter => {
                    let dir = input.clone();
                    match self.state.add_project_dir(&dir) {
                        Ok(path) => {
                            self.status_message = format!(
                                "'{}' proje listesine eklendi (yeni dizin oluşturulmadı).",
                                path.display()
                            );
                            let index = self.project_cursor();
                            self.status_message
                                .push_str(" Enter ile etkin yapabilirsin.");
                            take(modal::Modal::ProjectPicker { index });
                        }
                        Err(e) => *error = Some(e),
                    }
                }
                KeyCode::Char(c) if !c.is_control() => input.push(c),
                _ => {}
            },
            modal::Modal::ChecklistTargetPicker { index } => match code {
                KeyCode::Esc => take(modal::Modal::None),
                KeyCode::Up | KeyCode::Char('k') => *index = index.saturating_sub(1),
                KeyCode::Down | KeyCode::Char('j') => {
                    let max = self.state.checklist_targets().len().saturating_sub(1);
                    *index = (*index + 1).min(max);
                }
                KeyCode::Enter => {
                    let i = *index;
                    self.activate_checklist_target_at(i);
                    take(modal::Modal::None);
                }
                KeyCode::Char('a') | KeyCode::Char('A') => take(modal::Modal::ChecklistTargetAdd {
                    input: String::new(),
                    error: None,
                }),
                KeyCode::Char('d') | KeyCode::Char('D') => {
                    let targets = self.state.checklist_targets();
                    if let Some(t) = targets.get(*index) {
                        if t.id == commands::CHECKLIST_DEFAULT_TARGET {
                            self.status_message = self
                                .ui_lang()
                                .t(crate::i18n::Msg::CommandsChecklistTargetKeepDefault)
                                .to_string();
                        } else {
                            take(modal::Modal::Confirm {
                                question: format!(
                                    "'{}' listeden çıkarılsın mı? İlerleme kayıtları silinmez.",
                                    t.name
                                ),
                                action: modal::ConfirmAction::RemoveChecklistTarget {
                                    id: t.id.clone(),
                                    name: t.name.clone(),
                                },
                            });
                        }
                    }
                }
                _ => {}
            },
            modal::Modal::ChecklistTargetAdd { input, error } => match code {
                KeyCode::Esc => take(modal::Modal::ChecklistTargetPicker {
                    index: self.checklist_target_cursor(),
                }),
                KeyCode::Backspace => {
                    input.pop();
                    *error = None;
                }
                KeyCode::Enter => {
                    let name = input.clone();
                    match self.state.add_checklist_target(&name) {
                        Ok(entry) => {
                            let _ = self.persist_state();
                            self.status_message =
                                format!("'{}' eklendi — Enter ile etkin yap.", entry.name);
                            let index = self
                                .state
                                .checklist_targets()
                                .iter()
                                .position(|t| t.id == entry.id)
                                .unwrap_or(0);
                            take(modal::Modal::ChecklistTargetPicker { index });
                        }
                        Err(e) => *error = Some(e),
                    }
                }
                KeyCode::Char(c) if !c.is_control() => input.push(c),
                _ => {}
            },
            modal::Modal::History => match code {
                KeyCode::Esc => take(modal::Modal::None),
                KeyCode::Up | KeyCode::Char('k') => {
                    self.quick_access_index = self.quick_access_index.saturating_sub(1);
                }
                KeyCode::Down | KeyCode::Char('j') => {
                    let max = self.quick_access_items().len().saturating_sub(1);
                    self.quick_access_index = (self.quick_access_index + 1).min(max);
                }
                KeyCode::Enter => {
                    self.activate_quick_access();
                    return Ok(Some(std::mem::replace(&mut self.modal, modal::Modal::None)));
                }
                KeyCode::Char('x') | KeyCode::Char('X') => take(modal::Modal::Confirm {
                    question: "Tüm başlatma geçmişi silinsin mi?".into(),
                    action: modal::ConfirmAction::ClearRecents,
                }),
                _ => {}
            },
            modal::Modal::Settings {
                preferred_terminal,
                default_working_dir,
                theme,
                default_ai_tool,
                default_image_app,
                default_video_app,
                language,
                focus,
                error,
            } => match code {
                KeyCode::Esc => {
                    self.status_message =
                        self.ui_lang().t(crate::i18n::Msg::SettingsUnchanged).into();
                    take(modal::Modal::None);
                }
                KeyCode::Tab | KeyCode::Down => *focus = (*focus + 1) % 7,
                KeyCode::BackTab | KeyCode::Up => *focus = (*focus + 6) % 7,
                KeyCode::Left if *focus == 6 => {
                    *language = crate::i18n::Language::parse(language).prev().id().into();
                    *error = None;
                }
                KeyCode::Right if *focus == 6 => {
                    *language = crate::i18n::Language::parse(language).next().id().into();
                    *error = None;
                }
                KeyCode::Backspace => {
                    match *focus {
                        0 => {
                            preferred_terminal.pop();
                        }
                        1 => {
                            default_working_dir.pop();
                        }
                        2 => {
                            theme.pop();
                        }
                        3 => {
                            default_ai_tool.pop();
                        }
                        4 => {
                            default_image_app.pop();
                        }
                        5 => {
                            default_video_app.pop();
                        }
                        6 => {
                            language.pop();
                        }
                        _ => {}
                    }
                    *error = None;
                }
                KeyCode::Enter => match self.save_settings(
                    preferred_terminal,
                    default_working_dir,
                    theme,
                    default_ai_tool,
                    default_image_app,
                    default_video_app,
                    language,
                ) {
                    Ok(()) => {
                        self.status_message =
                            self.ui_lang().t(crate::i18n::Msg::SettingsSaved).into();
                        take(modal::Modal::None);
                    }
                    Err(message) => {
                        self.status_message = format!(
                            "{} {message}",
                            self.ui_lang().t(crate::i18n::Msg::ErrorPrefix)
                        );
                        *error = Some(message);
                    }
                },
                KeyCode::Char(c) if !c.is_control() => {
                    match *focus {
                        0 => preferred_terminal.push(c),
                        1 => default_working_dir.push(c),
                        2 => theme.push(c),
                        3 => default_ai_tool.push(c),
                        4 => default_image_app.push(c),
                        5 => default_video_app.push(c),
                        6 => language.push(c),
                        _ => {}
                    }
                    *error = None;
                }
                _ => {}
            },
            modal::Modal::UpdateCheck { check, .. } => match code {
                KeyCode::Esc => {
                    self.status_message = "Güncelleme denetimi kapatıldı.".into();
                    take(modal::Modal::None);
                }
                KeyCode::Enter => {
                    // `next` alınmış durumda; sonucu `check` üzerinden oku
                    // (`self.modal` şu an None).
                    let available = match check {
                        Some(UpdateCheck::UpdateAvailable {
                            current,
                            latest,
                            release,
                        }) => Some((current.clone(), latest.clone(), release.as_ref().clone())),
                        _ => None,
                    };
                    if let Some((current, latest, release)) = available {
                        take(modal::Modal::UpdateConfirm {
                            current,
                            latest,
                            release,
                        });
                    } else {
                        // Idle / güncel / yayın yok / hata: Enter yeniden denetler.
                        self.run_nova_update_check();
                        take(std::mem::replace(&mut self.modal, modal::Modal::None));
                    }
                }
                KeyCode::Char('g') | KeyCode::Char('G') => {
                    let plan = crate::update::RepoUpdatePlan::for_nova_main();
                    take(modal::Modal::Confirm {
                        question: format!(
                            "Nova kaynak güncellemesi (repo {})?\n{}\nAğ + derleme gerekir. Enter onay, Esc vazgeç.",
                            plan.branch, plan.command_display
                        ),
                        action: modal::ConfirmAction::InstallRepoUpdate { plan },
                    });
                }
                KeyCode::Char('u') | KeyCode::Char('U') => {
                    self.run_nova_update_check();
                    take(std::mem::replace(&mut self.modal, modal::Modal::None));
                }
                _ => {}
            },
            modal::Modal::UpdateConfirm {
                current,
                latest,
                release,
            } => match code {
                KeyCode::Esc => take(modal::Modal::None),
                KeyCode::Enter => {
                    take(modal::Modal::Confirm {
                        question: format!(
                            "Nova v{} → v{} güncellensin mi? Enter onaylar, Esc vazgeçer.",
                            current, latest
                        ),
                        action: modal::ConfirmAction::InstallUpdate {
                            version: latest.to_string(),
                            release: Box::new(release.clone()),
                        },
                    });
                }
                _ => {}
            },
            modal::Modal::FilePicker { state } => match code {
                KeyCode::Esc => take(modal::Modal::None),
                KeyCode::Char('j') | KeyCode::Down => state.move_down(),
                KeyCode::Char('k') | KeyCode::Up => state.move_up(),
                KeyCode::Char('h') | KeyCode::Left => state.navigate_up(),
                KeyCode::Char('l') | KeyCode::Right => state.enter_dir(),
                KeyCode::Enter => {
                    if let Some(path) = state.confirm_selection() {
                        match self.media_launcher.launch_media(&path) {
                            Ok(pid) => {
                                self.status_message = format!(
                                    "'{}' PID {} ile açılıyor.",
                                    path.file_name().unwrap_or_default().to_string_lossy(),
                                    pid
                                );
                                take(modal::Modal::None);
                            }
                            Err(e) => {
                                self.status_message = format!("Hata: {e}");
                            }
                        }
                    }
                }
                _ => {}
            },
            modal::Modal::StoreInstalledMenu { id, name, index } => match code {
                KeyCode::Esc => take(modal::Modal::None),
                KeyCode::Up | KeyCode::Char('k') => *index = index.saturating_sub(1),
                KeyCode::Down | KeyCode::Char('j') => *index = (*index + 1).min(1),
                KeyCode::Enter => {
                    if *index == 0 {
                        take(modal::Modal::Confirm {
                            question: self.uninstall_question(id, name),
                            action: modal::ConfirmAction::UninstallStoreApp {
                                id: id.clone(),
                                name: name.clone(),
                            },
                        });
                    } else {
                        take(modal::Modal::None);
                        self.check_store_updates();
                    }
                }
                _ => {}
            },
            modal::Modal::StoreManualMenu {
                id,
                name,
                index,
                options,
            } => {
                let max = options.len().saturating_sub(1);
                match code {
                    KeyCode::Esc => take(modal::Modal::None),
                    KeyCode::Up | KeyCode::Char('k') => *index = index.saturating_sub(1),
                    KeyCode::Down | KeyCode::Char('j') => *index = (*index + 1).min(max),
                    KeyCode::Enter => {
                        if options.is_empty() {
                            take(modal::Modal::None);
                        } else {
                            let idx = (*index).min(max);
                            let opt = options[idx].clone();
                            let app_id = id.clone();
                            let app_name = name.clone();
                            match opt.kind {
                                crate::store::manual_options::ManualInstallKind::OpenUrl => {
                                    take(modal::Modal::None);
                                    match crate::browser::open_https_url(&opt.detail) {
                                        Ok(()) => {
                                            self.status_message = format!(
                                                "{} tarayıcıda açılıyor: {}",
                                                app_name, opt.detail
                                            );
                                        }
                                        Err(e) => {
                                            self.status_message =
                                                format!("'{app_name}' kaynağı açılamadı: {e}");
                                        }
                                    }
                                }
                                crate::store::manual_options::ManualInstallKind::Command => {
                                    let source_url = options
                                        .iter()
                                        .find(|o| {
                                            o.kind
                                                == crate::store::manual_options::ManualInstallKind::OpenUrl
                                        })
                                        .map(|o| o.detail.clone())
                                        .or_else(|| {
                                            self.store.get_by_id(&app_id).and_then(|e| {
                                                let s = e.source.trim();
                                                s.starts_with("https://").then(|| s.to_string())
                                            })
                                        });
                                    take(modal::Modal::StoreManualCommand {
                                        id: app_id,
                                        name: app_name,
                                        label: opt.label,
                                        command: opt.detail,
                                        source_url,
                                    });
                                }
                            }
                        }
                    }
                    _ => {}
                }
            }
            modal::Modal::StoreManualCommand {
                id,
                name,
                source_url,
                ..
            } => match code {
                KeyCode::Esc => {
                    // Menüye geri dön (seçenekler yeniden üretilir).
                    // `open_store_manual_menu` `self.modal` yazar; JobProgress
                    // yolundaki gibi `take` ile korunur.
                    let app_id = id.clone();
                    if let Some(entry) = self.store.get_by_id(&app_id).cloned() {
                        self.open_store_manual_menu(&entry);
                        take(std::mem::replace(&mut self.modal, modal::Modal::None));
                    } else {
                        take(modal::Modal::None);
                    }
                }
                KeyCode::Enter => {
                    if let Some(url) = source_url.clone() {
                        let app_name = name.clone();
                        take(modal::Modal::None);
                        match crate::browser::open_https_url(&url) {
                            Ok(()) => {
                                self.status_message =
                                    format!("{} tarayıcıda açılıyor: {url}", app_name);
                            }
                            Err(e) => {
                                self.status_message =
                                    format!("'{app_name}' kaynağı açılamadı: {e}");
                            }
                        }
                    } else {
                        take(modal::Modal::None);
                        self.status_message = self
                            .ui_lang()
                            .t(crate::i18n::Msg::StoreManualNovaDoesNotInstall)
                            .to_string();
                    }
                }
                _ => {}
            },
            modal::Modal::ToolActionsMenu { tool_id, index, .. } => {
                let max = self
                    .catalog
                    .get_by_id(tool_id)
                    .map(|e| e.actions.len().saturating_sub(1))
                    .unwrap_or(0);
                match code {
                    KeyCode::Esc => take(modal::Modal::None),
                    KeyCode::Up | KeyCode::Char('k') => *index = index.saturating_sub(1),
                    KeyCode::Down | KeyCode::Char('j') => *index = (*index + 1).min(max),
                    KeyCode::Enter => {
                        let id = tool_id.clone();
                        let idx = *index;
                        take(modal::Modal::None);
                        self.launch_tool_action_by_id(&id, idx);
                    }
                    _ => {}
                }
            }
            modal::Modal::Practice(session) => {
                if let Some(m) = self.practice_key(session, code) {
                    take(m);
                }
            }
            modal::Modal::CheatSheet { message } => {
                if let Some(m) = self.cheat_sheet_key(message, code) {
                    take(m);
                }
            }
            modal::Modal::Onboarding { index } => match code {
                KeyCode::Esc => {
                    self.finish_onboarding(None);
                    return Ok(None);
                }
                KeyCode::Up | KeyCode::Char('k') => *index = index.saturating_sub(1),
                KeyCode::Down | KeyCode::Char('j') => *index = (*index + 1).min(2),
                KeyCode::Char(c @ '1'..='3') => {
                    let i = (c as u8 - b'1') as usize;
                    self.finish_onboarding(Some(i));
                    return Ok(None);
                }
                KeyCode::Enter => {
                    let i = *index;
                    self.finish_onboarding(Some(i));
                    return Ok(None);
                }
                _ => {}
            },
            modal::Modal::StoreProfiles { index } => match code {
                KeyCode::Esc => take(modal::Modal::None),
                KeyCode::Up | KeyCode::Char('k') => *index = index.saturating_sub(1),
                KeyCode::Down | KeyCode::Char('j') => {
                    let max = self.store.profiles().len().saturating_sub(1);
                    *index = (*index + 1).min(max);
                }
                KeyCode::Enter => {
                    let i = *index;
                    self.confirm_store_profile(i);
                    return Ok(None);
                }
                _ => {}
            },
            modal::Modal::Updates { index } => match code {
                KeyCode::Esc => take(modal::Modal::None),
                KeyCode::Up | KeyCode::Char('k') => *index = index.saturating_sub(1),
                KeyCode::Down | KeyCode::Char('j') => {
                    let max = self.update_center_items().len().saturating_sub(1);
                    *index = (*index + 1).min(max);
                }
                KeyCode::Char('u') | KeyCode::Char('U') => {
                    self.check_store_updates();
                }
                KeyCode::Char('a') | KeyCode::Char('A') => {
                    if self.confirm_update_all() {
                        return Ok(Some(std::mem::replace(&mut self.modal, modal::Modal::None)));
                    }
                }
                KeyCode::Enter => {
                    let i = *index;
                    if !self.update_center_items().is_empty() {
                        self.confirm_update_center_item(i);
                        return Ok(Some(std::mem::replace(&mut self.modal, modal::Modal::None)));
                    }
                }
                _ => {}
            },
            modal::Modal::JobProgress {
                log_scroll,
                done,
                log,
                ..
            } => match code {
                KeyCode::Esc | KeyCode::Enter if done.is_some() => {
                    take(modal::Modal::None);
                }
                KeyCode::Esc if done.is_none() => {
                    // İş sürerken Esc paneli gizlemez; durum satırında sürer.
                    self.status_message =
                        "Güncelleme arka planda sürüyor — bitince durum satırına yazar.".into();
                }
                KeyCode::Up | KeyCode::Char('k') => {
                    let max = log.len().saturating_sub(1) as u16;
                    *log_scroll = (*log_scroll + 1).min(max);
                }
                KeyCode::Down | KeyCode::Char('j') => {
                    *log_scroll = log_scroll.saturating_sub(1);
                }
                KeyCode::PageUp => {
                    let max = log.len().saturating_sub(1) as u16;
                    *log_scroll = (*log_scroll + 8).min(max);
                }
                KeyCode::PageDown => {
                    *log_scroll = log_scroll.saturating_sub(8);
                }
                _ => {}
            },
        }
        // Dal modal değiştirmediyse, yerinde güncellenmiş düğüm geri konur.
        Ok(decided.or(Some(next)))
    }

    /// Form tuşları.
    ///
    /// Formu (`form`) yerinde günceller ve ne olacağını döndürür; modala
    /// kendisi yazmaz.
    pub(super) fn handle_form_key(
        &mut self,
        form: &mut form::ToolForm,
        code: crossterm::event::KeyCode,
    ) -> FormOutcome {
        use crossterm::event::KeyCode;

        match code {
            KeyCode::Esc => {
                self.status_message = "Yeni araç ekleme iptal edildi.".into();
                FormOutcome::Closed
            }
            KeyCode::Tab | KeyCode::Down => {
                form.next_field();
                FormOutcome::Editing
            }
            KeyCode::BackTab | KeyCode::Up => {
                form.prev_field();
                FormOutcome::Editing
            }
            KeyCode::Enter => {
                let mut validated = form.clone();
                match validated.validate() {
                    Ok(valid) => FormOutcome::Review(modal::Modal::ToolReview {
                        form: Box::new(validated),
                        valid: Box::new(valid),
                    }),
                    Err(errors) => {
                        // İlk hataya odaklan; kullanıcı nereyi düzelteceğini görsün.
                        if let Some(pos) = validated.errors.iter().position(|e| e.is_some()) {
                            validated.focus = pos;
                        }
                        self.status_message = format!(
                            "Hata: {} — kaydedilmedi.",
                            errors.first().cloned().unwrap_or_default()
                        );
                        *form = validated;
                        FormOutcome::Editing
                    }
                }
            }
            KeyCode::Left | KeyCode::Right => {
                match form.focused_field() {
                    form::Field::Category => form.cycle_category(code == KeyCode::Right),
                    form::Field::LaunchKind => form.cycle_launch_kind(),
                    _ => {}
                }
                FormOutcome::Editing
            }
            KeyCode::Char(' ')
                if matches!(
                    form.focused_field(),
                    form::Field::Category | form::Field::LaunchKind
                ) =>
            {
                match form.focused_field() {
                    form::Field::Category => form.cycle_category(true),
                    form::Field::LaunchKind => form.cycle_launch_kind(),
                    _ => unreachable!(),
                }
                FormOutcome::Editing
            }
            KeyCode::Backspace => {
                if let Some(text) = form.focused_text_mut() {
                    text.pop();
                    form.errors[form.focus] = None;
                }
                FormOutcome::Editing
            }
            KeyCode::Char(c) if !c.is_control() => {
                if let Some(text) = form.focused_text_mut() {
                    text.push(c);
                    // Hata metni yazmaya başlayınca kalkar; eski hata yeni
                    // girdiyle birlikte yanıltmasın.
                    form.errors[form.focus] = None;
                }
                FormOutcome::Editing
            }
            _ => FormOutcome::Editing,
        }
    }

    /// Onaylanmış eylemi uygular.
    pub(super) fn confirm_action(&mut self, action: modal::ConfirmAction) {
        match action {
            modal::ConfirmAction::DeleteTool { id, name } => {
                let from_config = self.config_tool_ids.contains(&id);
                match self.remove_tool(&id) {
                    Ok(_) => {
                        self.catalog.remove_entry(&id);
                        self.status_message = if from_config {
                            format!(
                                "✓ '{}' Nova'da gizlendi; tanım config.toml'da duruyor.",
                                name
                            )
                        } else {
                            format!("✓ '{}' silindi.", name)
                        };
                        let hidden = self.hidden_tools();
                        if hidden.contains(&id) {
                            self.status_message.push_str(
                                " (Geri almak için state.toml'dan 'hidden_tools' kaydını sil.)",
                            );
                        }
                    }
                    Err(e) => {
                        // Kalıcı yazma başarısız olduysa bellekteki gizleme
                        // geri alınır; kullanıcı yeniden başlatınca aracın
                        // sessizce geri gelmesi yanıltıcı olurdu.
                        self.hidden.remove(&id);
                        self.status_message = format!("Hata: araç silinemedi: {e}");
                    }
                }
            }
            modal::ConfirmAction::ClearRecents => {
                let n = self.state.clear_recents();
                self.status_message = match self.persist_state() {
                    Ok(()) => format!("✓ Geçmiş temizlendi ({n} kayıt silindi)."),
                    Err(e) => format!("Hata: geçmiş temizlendi ama kaydedilemedi: {e}"),
                };
            }
            modal::ConfirmAction::RemoveProject { path } => {
                let dirs = self.state.project_dirs();
                if let Some(pos) = dirs.iter().position(|p| p == &path) {
                    self.state.remove_project_dir(pos);
                    self.status_message = match self.persist_state() {
                        Ok(()) => format!(
                            "✓ '{}' proje listesinden çıkarıldı (dizin diskte duruyor).",
                            path.display()
                        ),
                        Err(e) => format!("Hata: liste kaydedilemedi: {e}"),
                    };
                }
            }
            modal::ConfirmAction::RemoveChecklistTarget { id, name } => {
                if let Some(pos) = self
                    .state
                    .checklist_targets()
                    .iter()
                    .position(|t| t.id == id)
                {
                    match self.state.remove_checklist_target(pos) {
                        Ok(_) => {
                            if self.checklist_target == id {
                                self.checklist_target =
                                    commands::CHECKLIST_DEFAULT_TARGET.to_string();
                                self.state
                                    .set_prefs_checklist_target(commands::CHECKLIST_DEFAULT_TARGET);
                            }
                            self.status_message = match self.persist_state() {
                                Ok(()) => format!(
                                    "✓ '{name}' listeden çıkarıldı (ilerleme kayıtları duruyor)."
                                ),
                                Err(e) => format!("Hata: liste kaydedilemedi: {e}"),
                            };
                        }
                        Err(e) => self.status_message = e,
                    }
                }
            }
            modal::ConfirmAction::CreateDir { path, tool_id } => {
                match std::fs::create_dir_all(&path) {
                    Ok(()) => {
                        self.status_message = format!("✓ '{}' oluşturuldu.", path.display());
                        if self.view == pages::View::Pages {
                            self.open_app(&tool_id, None);
                            return;
                        }
                        // Aynı aracı yeniden dene (kullanıcının onayı bu
                        // adımı kapsar).
                        let tools = self.filtered_tools();
                        if let Some(pos) = tools.iter().position(|e| e.id == tool_id) {
                            self.tool_index = pos;
                            self.focus = PanelFocus::Tool;
                            self.select_tool();
                        }
                    }
                    Err(e) => {
                        self.status_message =
                            format!("Hata: '{}' oluşturulamadı: {e}", path.display());
                    }
                }
            }
            modal::ConfirmAction::InstallStoreApp { id, name } => {
                // Kurulumu başlat: indirme, SHA-256 doğrulama ve çıkarma
                // arka planda yürür, ana döngü kilitlenmez.
                self.status_message = format!("'{}' kurulumu başlatılıyor...", name);
                self.start_store_install(&id);
            }
            modal::ConfirmAction::UpdateStoreApp { id, name, version } => {
                self.status_message = format!("'{}' {} sürümüne güncelleniyor...", name, version);
                self.start_store_update(&id);
            }
            modal::ConfirmAction::InstallStoreProfile { name, apps } => {
                self.store_queue_failed.clear();
                self.store_queue_failed_label = "Takımda kurulamayanlar";
                self.store_queue = apps.into_iter().map(StoreQueueItem::Install).collect();
                self.status_message = format!("'{name}' takımı kuruluyor...");
                self.advance_store_install_queue();
            }
            modal::ConfirmAction::UpdateAllStoreApps { ids } => {
                self.store_queue_failed.clear();
                self.store_queue_failed_label = "Güncellenemeyenler";
                let count = ids.len();
                self.store_queue = ids.into_iter().map(StoreQueueItem::Update).collect();
                self.status_message = format!("{count} uygulama sırayla güncelleniyor...");
                self.advance_store_install_queue();
            }
            modal::ConfirmAction::TryStoreApp { id, name, argv } => {
                self.launch_store_try(&id, &name, argv);
            }
            modal::ConfirmAction::UninstallStoreApp { id, name } => {
                self.status_message = format!("'{name}' kaldırılıyor...");
                self.start_store_uninstall(&id);
            }
            modal::ConfirmAction::InstallUpdate { version, release } => {
                match (
                    release.download_url.as_deref(),
                    release.asset_name.as_deref(),
                ) {
                    (Some(url), Some(asset)) => {
                        if self.install_job.is_some() || self.pending_tty_pm.is_some() {
                            self.status_message =
                                "Zaten süren bir kurulum var; önce onun bitmesini bekle.".into();
                            return;
                        }
                        let url = url.to_string();
                        let asset = asset.to_string();
                        let release = release.clone();
                        let (tx, progress_tx) = self.begin_job(
                            crate::progress::JobKind::NovaRelease,
                            format!("Nova v{version} kuruluyor"),
                            format!("download {asset}"),
                            "nova".into(),
                            "Nova".into(),
                            false,
                        );
                        std::thread::spawn(move || {
                            let _ = progress_tx
                                .send(crate::progress::ProgressEvent::Phase("İndiriliyor".into()));
                            let _ = progress_tx.send(crate::progress::ProgressEvent::Log(format!(
                                "İndiriliyor ve SHA256SUMS.txt ile doğrulanıyor: {url}"
                            )));
                            let result = crate::update::install_nova_release(&release);
                            let _ = tx.send(JobResult::Nova(result));
                        });
                    }
                    _ => {
                        self.status_message = format!(
                            "Hata: Nova v{version} yayında indirilebilir Linux ikilisi yok.                              G ile repo main’den cargo install deneyin."
                        );
                    }
                }
            }
            modal::ConfirmAction::InstallRepoUpdate { plan } => {
                if self.install_job.is_some() || self.pending_tty_pm.is_some() {
                    self.status_message =
                        "Zaten süren bir kurulum var; önce onun bitmesini bekle.".into();
                    return;
                }
                let cmd = plan.command_display.clone();
                let (tx, progress_tx) = self.begin_job(
                    crate::progress::JobKind::NovaRepo,
                    "Nova kaynak güncellemesi".into(),
                    cmd,
                    "nova".into(),
                    "Nova".into(),
                    false,
                );
                std::thread::spawn(move || {
                    let _ = progress_tx.send(crate::progress::ProgressEvent::Phase(
                        "Kaynak alınıyor".into(),
                    ));
                    let mut on_line = |line: &str| crate::progress::emit_line(&progress_tx, line);
                    let result =
                        crate::update::install_nova_from_git_with_progress(&plan, &mut on_line);
                    let _ = tx.send(JobResult::Nova(result));
                });
            }
        }
    }
}
