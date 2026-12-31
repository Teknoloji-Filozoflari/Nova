//! Arka plan kurulum işleri: Mağaza kur / güncelle / kaldır, profil kuyruğu, Nova
//! güncellemesi ve terminal isteyen paket yöneticisi komutları.

use super::*;
use crate::config::state::Deed;

impl App {
    /// Kuyruktaki bir sonraki işi (kurulum ya da güncelleme), önceki iş
    /// bitince başlatır.
    pub fn advance_store_install_queue(&mut self) {
        if self.store_queue.is_empty()
            || self.install_job.is_some()
            || self.pending_tty_pm.is_some()
        {
            return;
        }
        match &self.modal {
            modal::Modal::None => {}
            modal::Modal::JobProgress {
                done: Some(result),
                title,
                ..
            } => {
                if result.is_err() {
                    self.store_queue_failed.push(title.clone());
                }
            }
            // Kullanıcı başka bir pencere açtıysa onu bölme.
            _ => return,
        }
        let Some(item) = self.store_queue.pop_front() else {
            return;
        };
        let left = self.store_queue.len();
        match &item {
            StoreQueueItem::Install(id) => self.start_store_install(id),
            StoreQueueItem::Update(id) => self.start_store_update(id),
        }
        let id = item.id().to_string();
        if self.install_job.is_none() && self.pending_tty_pm.is_none() {
            // Başlayamadı (ör. desteklenmeyen mimari): adı kaydet, sıradakine geç.
            let name = self
                .store
                .get_by_id(&id)
                .map(|e| e.name.clone())
                .unwrap_or(id);
            self.store_queue_failed.push(name);
            if matches!(self.modal, modal::Modal::StoreManualMenu { .. }) {
                self.modal = modal::Modal::None;
            }
        } else if left > 0 {
            self.status_message = format!("{} — sırada {left} iş daha var.", self.status_message);
        }
        if self.store_queue.is_empty() && !self.store_queue_failed.is_empty() {
            let failed = std::mem::take(&mut self.store_queue_failed);
            self.status_message = format!(
                "{} · {}: {}",
                self.status_message,
                self.store_queue_failed_label,
                failed.join(", ")
            );
        }
    }

    /// İlerleme modalını açar ve arka plan işi kaydını hazırlar.
    pub(super) fn begin_job(
        &mut self,
        kind: crate::progress::JobKind,
        title: String,
        command: String,
        app_id: String,
        app_name: String,
        is_uninstall: bool,
    ) -> (
        mpsc::Sender<JobResult>,
        mpsc::Sender<crate::progress::ProgressEvent>,
    ) {
        let (result_tx, result_rx) = mpsc::channel();
        let (progress_tx, progress_rx) = crate::progress::progress_channel();
        self.modal = modal::Modal::JobProgress {
            kind,
            title: title.clone(),
            command: command.clone(),
            phase: "Başlıyor".into(),
            status_line: "hazırlanıyor…".into(),
            log: vec![format!("$ {command}")],
            log_scroll: 0,
            spinner: 0,
            done: None,
        };
        self.status_message = format!("{title}…");
        self.install_job = Some(InstallJob {
            kind,
            app_id,
            app_name,
            command,
            is_uninstall,
            receiver: result_rx,
            progress_rx,
        });
        (result_tx, progress_tx)
    }

    /// Mağazadaki bir uygulamanın kurulumunu başlatır.
    ///
    /// Kurulum arka planda yürütülür: indirme, SHA-256 doğrulama ve arşiv
    /// çıkarma ana döngüyü kilitlemez. Sonuç
    /// [`App::poll_install`] ile alınır.
    ///
    /// `download_archive` ve paket yöneticisi (`pipx`/`npm`/`cargo`/`brew`/
    /// `apt`/`dnf`/`uv`) kayıtları kurulabilir; `manual` kayıtlarda resmî
    /// talimat gösterilir. sudo parola isteyen apt/dnf planları
    /// [`App::run_pending_tty_pm`] ile TUI askıda çalışır.
    /// Kurulum her zaman önce onay modalından geçer.
    pub fn start_store_install(&mut self, id: &str) {
        if self.install_job.is_some() || self.pending_tty_pm.is_some() {
            self.status_message = "Zaten süren bir kurulum var; önce onun bitmesini bekle.".into();
            return;
        }
        let Some(entry) = self.store.get_by_id(id).cloned() else {
            self.status_message = format!("Mağazada '{}' bulunamadı.", id);
            return;
        };
        if !entry.install_method.is_installable() {
            self.open_store_manual_menu(&entry);
            return;
        }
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

        let app_name = entry.name.clone();

        if entry.install_method.is_package_manager() {
            if let Some(aur) = crate::store::install::entry_aur_only(&entry) {
                self.status_message = crate::store::host::aur_only_message(&app_name, &aur);
                return;
            }
            let plan = crate::store::install::resolve_entry_install_plan(&entry).unwrap_or(
                crate::store::host::InstallPlan {
                    method: entry.install_method,
                    argv: entry.install_command.clone().unwrap_or_default(),
                },
            );
            let cmd = plan.rendered();
            let method_label = plan.method.short_label().to_string();
            if plan.needs_tty_suspend() {
                self.pending_tty_pm = Some(PendingTtyPm {
                    entry,
                    plan,
                    operation: crate::store::install::PmOperation::Install,
                });
                self.status_message =
                    format!("'{app_name}' kuruluyor ({method_label}, sudo TTY): {cmd}...");
                return;
            }
            let plan_bg = plan.clone();
            let (tx, progress_tx) = self.begin_job(
                crate::progress::JobKind::StoreInstall,
                format!("'{app_name}' kuruluyor"),
                cmd,
                id.to_string(),
                app_name,
                false,
            );
            std::thread::spawn(move || {
                let _ = progress_tx.send(crate::progress::ProgressEvent::Phase(format!(
                    "{method_label} çalışıyor"
                )));
                let mut on_line = |line: &str| crate::progress::emit_line(&progress_tx, line);
                let result = crate::store::install::run_package_manager_argv_with_progress(
                    &entry,
                    &plan_bg,
                    crate::store::install::PmOperation::Install,
                    crate::store::install::PmIoMode::Captured,
                    &mut on_line,
                )
                .map_err(|e| e.to_string());
                let _ = tx.send(JobResult::Store(result));
            });
            return;
        }

        let Some(dest_dir) = crate::store::store_app_dir(&entry.id) else {
            self.status_message = "Kurulum dizini belirlenemedi ($HOME bulunamadı).".into();
            return;
        };

        let (tx, progress_tx) = self.begin_job(
            crate::progress::JobKind::StoreInstall,
            format!("'{app_name}' kuruluyor"),
            format!("archive → {}", dest_dir.display()),
            id.to_string(),
            app_name,
            false,
        );
        std::thread::spawn(move || {
            let _ = progress_tx.send(crate::progress::ProgressEvent::Phase("İndiriliyor".into()));
            let _ = progress_tx.send(crate::progress::ProgressEvent::Status(
                "SHA-256 doğrulamasıyla arşiv kurulumu…".into(),
            ));
            let downloader = crate::store::http::HttpDownloader::new();
            let result = crate::store::install::install_app(&entry, &dest_dir, &downloader)
                .map_err(|e| e.to_string());
            let _ = tx.send(JobResult::Store(result));
        });
    }

    /// Mağazadaki bir uygulamanın **yeni sürümle** güncellenmesini başlatır.
    ///
    /// İki yol:
    /// 1. Arşiv / GitHub Releases: canlı denetimde çözülen adres + SHA-256.
    /// 2. Paket yöneticisi: `U` ile bulunan upgrade argv
    ///    (pipx/npm/brew/apt/dnf/pacman/uv/cargo).
    pub fn start_store_update(&mut self, id: &str) {
        if self.install_job.is_some() || self.pending_tty_pm.is_some() {
            self.status_message = "Zaten süren bir kurulum var; önce onun bitmesini bekle.".into();
            return;
        }
        let Some(entry) = self.store.get_by_id(id).cloned() else {
            self.status_message = format!("Mağazada '{}' bulunamadı.", id);
            return;
        };

        // Önce bekleyen PM planı; yoksa paket-kapsamlı upgrade argv üret
        // (outdated probe yok — Kurulu detay / onaylı Güncelle yolu).
        let pm = self.store_pm_updates.get(id).cloned().or_else(|| {
            if !entry.install_method.is_package_manager() {
                return None;
            }
            let host = self
                .store_host_tools_override
                .unwrap_or_else(host::HostTools::detect);
            let os = host::detect_host_os();
            host::resolve_upgrade_plan(&entry, &host, os)
        });
        if let Some(pm) = pm {
            let app_name = entry.name.clone();
            let cmd = pm.rendered();
            let method_label = pm.method.short_label().to_string();
            let plan = pm.as_install_plan();
            if plan.needs_tty_suspend() {
                self.pending_tty_pm = Some(PendingTtyPm {
                    entry,
                    plan,
                    operation: crate::store::install::PmOperation::Upgrade,
                });
                self.status_message =
                    format!("'{app_name}' güncelleniyor ({method_label}, sudo TTY): {cmd}...");
                return;
            }
            let (tx, progress_tx) = self.begin_job(
                crate::progress::JobKind::StoreUpdate,
                format!("'{app_name}' güncelleniyor"),
                cmd,
                id.to_string(),
                app_name,
                false,
            );
            std::thread::spawn(move || {
                let _ = progress_tx.send(crate::progress::ProgressEvent::Phase(format!(
                    "{method_label} güncellemesi"
                )));
                let mut on_line = |line: &str| crate::progress::emit_line(&progress_tx, line);
                let result = crate::store::install::run_package_manager_argv_with_progress(
                    &entry,
                    &plan,
                    crate::store::install::PmOperation::Upgrade,
                    crate::store::install::PmIoMode::Captured,
                    &mut on_line,
                )
                .map_err(|e| e.to_string());
                let _ = tx.send(JobResult::Store(result));
            });
            return;
        }

        let Some(release) = self.store_updates.get(id).cloned() else {
            self.status_message = format!(
                "'{}' için çözülmüş bir sürüm yok; önce Mağaza’da U ile sürümleri denetle.",
                entry.name
            );
            return;
        };
        let Some(dest_dir) = crate::store::store_app_dir(&entry.id) else {
            self.status_message = "Kurulum dizini belirlenemedi ($HOME bulunamadı).".into();
            return;
        };

        let app_name = entry.name.clone();
        let version = release.version.clone();
        let (tx, progress_tx) = self.begin_job(
            crate::progress::JobKind::StoreUpdate,
            format!("'{app_name}' → {version}"),
            format!("release → {}", dest_dir.display()),
            id.to_string(),
            app_name,
            false,
        );
        std::thread::spawn(move || {
            let _ = progress_tx.send(crate::progress::ProgressEvent::Phase("İndiriliyor".into()));
            let _ = progress_tx.send(crate::progress::ProgressEvent::Status(format!(
                "{version} sürümü SHA-256 ile kuruluyor…"
            )));
            let downloader = crate::store::http::HttpDownloader::new();
            let result =
                crate::store::install::install_release(&entry, &dest_dir, &release, &downloader)
                    .map_err(|e| e.to_string());
            let _ = tx.send(JobResult::Store(result));
        });
    }

    /// Nova self-update başarısını işler: ikiliyi doğrular, durumu kaydeder,
    /// geçerliyse temiz çıkış + yeniden başlatmayı planlar.
    ///
    /// Doğrulama başarısızsa TUI açık kalır; kullanıcı elle yeniden açabilir.
    pub(super) fn apply_nova_update_success(&mut self, outcome: crate::update::UpdateOutcome) {
        let summary = outcome.summary.clone();
        match crate::update::validate_restart_binary(&outcome.binary_path) {
            Ok(binary) => {
                let _ = self.persist_state();
                let restart_msg = format!("{summary} Yeniden başlatılıyor…");
                self.status_message = format!("✓ {restart_msg}");
                if let modal::Modal::JobProgress {
                    phase,
                    status_line,
                    done,
                    ..
                } = &mut self.modal
                {
                    *phase = "Yeniden başlatılıyor".into();
                    *status_line = restart_msg.clone();
                    *done = Some(Ok(restart_msg));
                }
                self.pending_self_restart = Some(binary);
                self.running = false;
            }
            Err(err) => {
                let msg = format!("{summary} Otomatik yeniden başlatma yapılamadı: {err}");
                self.status_message = format!("✓ {msg}");
                if let modal::Modal::JobProgress {
                    phase,
                    status_line,
                    done,
                    ..
                } = &mut self.modal
                {
                    *phase = "Tamamlandı".into();
                    *status_line = msg.clone();
                    *done = Some(Ok(msg));
                }
                self.pending_self_restart = None;
            }
        }
    }

    /// Arka plandaki kurulum işinin durumunu kontrol eder.
    ///
    /// İş tamamlandıysa sonucu durum satırına yazar ve katalogdaki tespit
    /// durumlarını tazeler (kurulan uygulama artık "kurulu" görünür).
    pub fn poll_install(&mut self) {
        let Some(job) = self.install_job.take() else {
            return;
        };

        // Canlı ilerleme olaylarını modağa aktar.
        while let Ok(ev) = job.progress_rx.try_recv() {
            if let modal::Modal::JobProgress {
                phase,
                status_line,
                log,
                spinner,
                ..
            } = &mut self.modal
            {
                match ev {
                    crate::progress::ProgressEvent::Phase(p) => *phase = p,
                    crate::progress::ProgressEvent::Status(s) => *status_line = s,
                    crate::progress::ProgressEvent::Log(line) => {
                        log.push(line);
                        if log.len() > crate::progress::JOB_LOG_CAP {
                            let drop_n = log.len() - crate::progress::JOB_LOG_CAP;
                            log.drain(0..drop_n);
                        }
                    }
                }
                *spinner = spinner.wrapping_add(1);
            }
        }

        // Spinner tick (olay olmasa da).
        if let modal::Modal::JobProgress {
            spinner,
            done: None,
            ..
        } = &mut self.modal
        {
            *spinner = spinner.wrapping_add(1);
        }

        match job.receiver.try_recv() {
            Ok(JobResult::Store(Ok(outcome))) => {
                let summary = outcome.summary.clone();
                if job.is_uninstall {
                    self.apply_uninstall_outcome(outcome);
                } else {
                    self.apply_install_outcome(outcome);
                }
                if let modal::Modal::JobProgress {
                    phase,
                    status_line,
                    done,
                    ..
                } = &mut self.modal
                {
                    *phase = "Tamamlandı".into();
                    *status_line = summary.clone();
                    *done = Some(Ok(summary));
                }
            }
            Ok(JobResult::Store(Err(message))) => {
                self.status_message = format!("Hata: {message}");
                if let modal::Modal::JobProgress {
                    phase,
                    status_line,
                    done,
                    ..
                } = &mut self.modal
                {
                    *phase = "Hata".into();
                    *status_line = message.clone();
                    *done = Some(Err(message));
                }
            }
            Ok(JobResult::Nova(Ok(outcome))) => {
                crate::store::path::ensure_local_bin_on_process_path();
                self.apply_nova_update_success(outcome);
            }
            Ok(JobResult::Nova(Err(message))) => {
                self.status_message = format!("Hata: {message}");
                if let modal::Modal::JobProgress {
                    phase,
                    status_line,
                    done,
                    ..
                } = &mut self.modal
                {
                    *phase = "Hata".into();
                    *status_line = message.clone();
                    *done = Some(Err(message));
                }
            }
            Err(TryRecvError::Empty) => {
                // İş hâlâ sürüyor.
                self.install_job.replace(job);
            }
            Err(TryRecvError::Disconnected) => {
                self.status_message = "Hata: kurulum işi beklenmedik şekilde sonlandı.".into();
                if let modal::Modal::JobProgress {
                    phase,
                    status_line,
                    done,
                    ..
                } = &mut self.modal
                {
                    *phase = "Hata".into();
                    *status_line = "iş beklenmedik şekilde sonlandı".into();
                    *done = Some(Err("iş beklenmedik şekilde sonlandı".into()));
                }
            }
        }
    }

    pub fn start_store_uninstall(&mut self, id: &str) {
        if self.install_job.is_some() || self.pending_tty_pm.is_some() {
            self.status_message = "Zaten süren bir işlem var; önce onun bitmesini bekle.".into();
            return;
        }
        let Some(entry) = self.store.get_by_id(id).cloned() else {
            self.status_message = format!("Mağazada '{}' bulunamadı.", id);
            return;
        };
        let app_name = entry.name.clone();

        if entry.install_method.is_archive() {
            let (tx, progress_tx) = self.begin_job(
                crate::progress::JobKind::StoreUninstall,
                format!("'{app_name}' kaldırılıyor"),
                format!("archive uninstall → {id}"),
                id.to_string(),
                app_name.clone(),
                true,
            );
            std::thread::spawn(move || {
                let _ =
                    progress_tx.send(crate::progress::ProgressEvent::Phase("Kaldırılıyor".into()));
                let result =
                    crate::store::install::uninstall_archive_app(&entry).map_err(|e| e.to_string());
                let _ = tx.send(JobResult::Store(result));
            });
            return;
        }

        if entry.install_method.is_package_manager() {
            let host = self
                .store_host_tools_override
                .unwrap_or_else(host::HostTools::detect);
            let os = host::detect_host_os();
            let Some(plan) = host::resolve_uninstall_plan(&entry, &host, os) else {
                self.status_message =
                    format!("'{app_name}' için kaldırma komutu üretilemedi; elle kaldırın.");
                return;
            };
            let cmd = plan.rendered();
            let method_label = plan.method.short_label().to_string();
            if plan.needs_tty_suspend() {
                self.pending_tty_pm = Some(PendingTtyPm {
                    entry,
                    plan,
                    operation: crate::store::install::PmOperation::Uninstall,
                });
                self.status_message =
                    format!("'{app_name}' kaldırılıyor ({method_label}, sudo TTY): {cmd}...");
                return;
            }
            let plan_bg = plan.clone();
            let (tx, progress_tx) = self.begin_job(
                crate::progress::JobKind::StoreUninstall,
                format!("'{app_name}' kaldırılıyor"),
                cmd.clone(),
                id.to_string(),
                app_name,
                true,
            );
            std::thread::spawn(move || {
                let _ = progress_tx.send(crate::progress::ProgressEvent::Phase(format!(
                    "{method_label} kaldırma"
                )));
                let mut on_line = |line: &str| crate::progress::emit_line(&progress_tx, line);
                let result = crate::store::install::run_package_manager_argv_with_progress(
                    &entry,
                    &plan_bg,
                    crate::store::install::PmOperation::Uninstall,
                    crate::store::install::PmIoMode::Captured,
                    &mut on_line,
                )
                .map_err(|e| e.to_string());
                let _ = tx.send(JobResult::Store(result));
            });
            return;
        }

        self.status_message =
            format!("'{app_name}' Nova ile kaldırılamaz (manual kayıt); resmi yönergeyi izleyin.");
    }

    /// Kurulum/güncelleme sonucunu mağaza durumuna işler.
    pub(super) fn apply_install_outcome(&mut self, outcome: crate::store::install::InstallOutcome) {
        self.record_installed(&outcome.app_id, Some(&outcome.version));
        self.remember_outcome(Deed::Installed, &outcome.app_id);
        self.status_message = format!("✓ {}", outcome.summary);
        self.refresh_detection();
    }

    /// Kurulan ya da güncellenen uygulamayı Mağazaya ve kataloğa işler.
    /// `version` yalnızca Nova'nın açtığı arşivde bilinir.
    pub(super) fn record_installed(&mut self, id: &str, version: Option<&str>) {
        let resolved = self.store_updates.get(id).cloned();
        let current = self.store.get_by_id(id).cloned();
        let checksum = resolved
            .as_ref()
            .map(|r| r.checksum.clone())
            .or_else(|| current.as_ref().and_then(|e| e.checksum.clone()))
            .unwrap_or_default();
        let download_url = resolved
            .as_ref()
            .map(|r| r.download_url.clone())
            .or_else(|| current.as_ref().and_then(|e| e.download_url.clone()))
            .unwrap_or_default();
        if let Some(version) = version {
            self.store
                .mark_installed(id, version, &checksum, &download_url);
        }
        self.store_pm_updates.remove(id);
        self.forget_update(id);
        // Mağaza ✓ → ana katalog (eşleşen araç veya otomatik ekleme).
        self.sync_store_app_to_catalog(id);
    }

    /// Kaldırma sonucunu mağaza / katalog durumuna işler.
    pub(super) fn apply_uninstall_outcome(
        &mut self,
        outcome: crate::store::install::InstallOutcome,
    ) {
        self.record_removed(&outcome.app_id);
        self.remember_outcome(Deed::Removed, &outcome.app_id);
        self.status_message = format!("✓ {}", outcome.summary);
        self.refresh_detection();
    }

    /// Kaldırılan uygulamanın kayıtlarını siler.
    pub(super) fn record_removed(&mut self, id: &str) {
        self.store_updates.remove(id);
        self.store_pm_updates.remove(id);
        self.store_check_errors.remove(id);
        self.forget_update(id);
        // Mağazadan senkron eklenen özel araç kaydını temizle.
        let was_custom = self.state.file.custom_tools.iter().any(|t| t.id == id);
        if was_custom {
            self.state.file.custom_tools.retain(|t| t.id != id);
            let _ = self.catalog.remove_entry(id);
            let _ = self.persist_state();
        }
    }

    /// sudo parola isteyen apt/dnf planını TUI askıda çalıştırır.
    ///
    /// Ham mod ve alt ekran bırakılır; komut `/dev/tty` ile çalışır; ardından
    /// TUI geri kurulur. Parola önbellekteyse bu yol seçilmez (arka plan).
    pub fn run_pending_tty_pm(
        &mut self,
        terminal: &mut Terminal<CrosstermBackend<Stdout>>,
    ) -> Result<(), NovaError> {
        let Some(pending) = self.pending_tty_pm.take() else {
            return Ok(());
        };
        let cmd = pending.plan.rendered();
        let name = pending.entry.name.clone();
        let verb = match pending.operation {
            crate::store::install::PmOperation::Upgrade => "güncelleniyor",
            crate::store::install::PmOperation::Uninstall => "kaldırılıyor",
            crate::store::install::PmOperation::Install => "kuruluyor",
        };

        crate::terminal_guard::suspend_tui()?;
        println!();
        println!("Nova — '{name}' {verb}");
        println!("Komut: {cmd}");
        println!("sudo parola sorulursa bu terminalde yanıtlayın.");
        println!();

        let result = crate::store::install::run_package_manager_argv(
            &pending.entry,
            &pending.plan,
            pending.operation,
            crate::store::install::PmIoMode::Inherited,
        );

        println!();
        match &result {
            Ok(outcome) => println!("✓ {}", outcome.summary),
            Err(err) => println!("Hata: {err}"),
        }
        println!("Devam etmek için Enter…");
        let _ = std::io::Write::flush(&mut std::io::stdout());
        let mut line = String::new();
        let _ = std::io::BufRead::read_line(&mut std::io::stdin().lock(), &mut line);

        crate::terminal_guard::resume_tui()?;
        terminal.clear()?;

        match result {
            Ok(outcome) => {
                if pending.operation == crate::store::install::PmOperation::Uninstall {
                    self.apply_uninstall_outcome(outcome);
                } else {
                    self.apply_install_outcome(outcome);
                }
            }
            Err(err) => self.status_message = format!("Hata: {err}"),
        }
        Ok(())
    }
}
