//! Güncelleme merkezinde "hepsini güncelle" (`A`): bekleyen güncellemelerin
//! hepsi tek onayla, kaynağa göre gruplanmış sırayla çalışır.
//!
//! Testler hiçbir güncellemeyi gerçekten çalıştırmaz: kuyruk, var olmayan
//! kimliklerle ya da elle kurulmuş bekleyen işlerle sınanır.

use super::*;
use crate::app::StoreQueueItem;
use crossterm::event::KeyCode;

fn pm_plan(method: crate::store::InstallMethod, argv: &[&str]) -> host::PmUpdatePlan {
    host::PmUpdatePlan {
        method,
        argv: argv.iter().map(|s| s.to_string()).collect(),
        hint: argv.last().unwrap_or(&"").to_string(),
    }
}

/// Üç bekleyen güncelleme: biri GitHub sürümü, ikisi paket yöneticisi.
/// Kimlikler bilerek ad sırasıyla gruplama sırası farklı olacak biçimde
/// seçilir.
fn app_with_three_updates() -> (App, [String; 3]) {
    let mut app = sample_app();
    quiet_pm_probe(&mut app);
    app.update_check_ran = true;
    // Sürüm karşılaştırması için kurulu sürümü bilinen bir kayıt.
    let with_version = app
        .store
        .entries()
        .iter()
        .find(|e| e.version.is_some())
        .expect("sürümü bilinen kayıt olmalı")
        .id
        .clone();
    let others: Vec<String> = app
        .store
        .entries()
        .iter()
        .filter(|e| e.id != with_version)
        .take(2)
        .map(|e| e.id.clone())
        .collect();
    let ids = [others[0].clone(), with_version, others[1].clone()];
    for id in &ids {
        app.store_status
            .insert(id.clone(), crate::detection::InstalledStatus::Installed);
    }
    app.store_pm_updates.insert(
        ids[0].clone(),
        pm_plan(crate::store::InstallMethod::Brew, &["brew", "upgrade", "a"]),
    );
    app.store_updates
        .insert(ids[1].clone(), resolved("999.0.0"));
    app.store_pm_updates.insert(
        ids[2].clone(),
        pm_plan(
            crate::store::InstallMethod::Apt,
            &["sudo", "apt", "install", "--only-upgrade", "-y", "c"],
        ),
    );
    (app, [ids[0].clone(), ids[1].clone(), ids[2].clone()])
}

#[test]
fn a_in_update_center_asks_once_for_every_pending_update() {
    let (mut app, [brew, release, apt]) = app_with_three_updates();
    app.handle_key(typed('v')).unwrap();
    app.handle_key(typed('a')).unwrap();
    match &app.modal {
        modal::Modal::Confirm {
            question,
            action: modal::ConfirmAction::UpdateAllStoreApps { ids },
        } => {
            // Doğrudan indirmeler önce, sonra paket yöneticisi başına bir grup
            // (adına göre): aynı yöneticinin işleri art arda çalışır.
            assert_eq!(ids, &vec![release.clone(), apt.clone(), brew.clone()]);
            assert!(question.starts_with("3 uygulama"), "{question}");
            assert!(question.contains("apt"), "{question}");
            assert!(question.contains("brew"), "{question}");
            assert!(question.contains("999.0.0"), "{question}");
        }
        other => panic!("toplu güncelleme onayı beklenirdi: {other:?}"),
    }
}

#[test]
fn uppercase_a_also_updates_all() {
    let (mut app, _) = app_with_three_updates();
    app.open_update_center();
    app.handle_key(typed('A')).unwrap();
    assert!(matches!(
        app.modal,
        modal::Modal::Confirm {
            action: modal::ConfirmAction::UpdateAllStoreApps { .. },
            ..
        }
    ));
}

#[test]
fn update_all_warns_when_sudo_password_may_be_asked() {
    let (mut app, _) = app_with_three_updates();
    app.open_update_center();
    app.handle_key(typed('a')).unwrap();
    let modal::Modal::Confirm { question, .. } = &app.modal else {
        panic!("onay beklenirdi");
    };
    assert!(question.contains("sudo"), "{question}");
}

#[test]
fn update_all_with_nothing_pending_keeps_center_open() {
    let mut app = sample_app();
    quiet_pm_probe(&mut app);
    app.update_check_ran = true;
    app.open_update_center();
    app.handle_key(typed('a')).unwrap();
    assert!(matches!(app.modal, modal::Modal::Updates { .. }));
    assert!(
        app.status_message.contains("güncelleme yok"),
        "{}",
        app.status_message
    );
}

#[test]
fn escape_on_update_all_confirm_runs_nothing() {
    let (mut app, _) = app_with_three_updates();
    app.open_update_center();
    app.handle_key(typed('a')).unwrap();
    app.handle_key(key(KeyCode::Esc)).unwrap();
    assert!(app.store_queue.is_empty());
    assert!(app.install_job.is_none() && app.pending_tty_pm.is_none());
}

#[test]
fn confirmed_batch_runs_in_order_and_reports_failures_at_the_end() {
    let mut app = sample_app();
    // Mağazada olmayan kimlikler: hiçbiri başlayamaz, sırayla atlanır.
    app.confirm_action(modal::ConfirmAction::UpdateAllStoreApps {
        ids: vec!["yok-bir".into(), "yok-iki".into()],
    });
    // Ana döngü kuyruğu her turda bir adım ilerletir.
    while !app.store_queue.is_empty() {
        app.advance_store_install_queue();
    }
    assert!(
        app.status_message
            .contains("Güncellenemeyenler: yok-bir, yok-iki"),
        "{}",
        app.status_message
    );
}

#[test]
fn queue_waits_while_a_sudo_update_is_pending() {
    let mut app = sample_app();
    let entry = app.store.entries()[0].clone();
    app.pending_tty_pm = Some(PendingTtyPm {
        entry,
        plan: crate::store::host::InstallPlan {
            method: crate::store::InstallMethod::Apt,
            argv: vec!["sudo".into(), "apt".into(), "install".into()],
        },
        operation: crate::store::install::PmOperation::Upgrade,
    });
    app.store_queue
        .push_back(StoreQueueItem::Update("yok".into()));
    app.advance_store_install_queue();
    assert_eq!(app.store_queue.len(), 1, "sıradaki iş beklemeli");
}

#[test]
fn profile_install_failures_keep_their_own_summary() {
    let mut app = sample_app();
    app.confirm_action(modal::ConfirmAction::InstallStoreProfile {
        name: "Deneme".into(),
        apps: vec!["yok-uc".into()],
    });
    while !app.store_queue.is_empty() {
        app.advance_store_install_queue();
    }
    assert!(
        app.status_message
            .contains("Takımda kurulamayanlar: yok-uc"),
        "{}",
        app.status_message
    );
}

#[test]
fn update_center_hint_mentions_update_all() {
    let (mut app, _) = app_with_three_updates();
    app.terminal_size = Some((100, 30));
    app.open_update_center();
    let backend = ratatui::backend::TestBackend::new(100, 30);
    let mut terminal = ratatui::Terminal::new(backend).unwrap();
    terminal.draw(|f| crate::ui::modal::draw(f, &app)).unwrap();
    let text: String = terminal
        .backend()
        .buffer()
        .content()
        .iter()
        .map(|c| c.symbol())
        .collect();
    assert!(text.contains("A hepsini güncelle"), "{text}");
}

#[test]
fn long_batches_list_a_few_and_count_the_rest() {
    let mut app = sample_app();
    quiet_pm_probe(&mut app);
    app.update_check_ran = true;
    let ids: Vec<String> = app
        .store
        .entries()
        .iter()
        .take(20)
        .map(|e| e.id.clone())
        .collect();
    for id in &ids {
        app.store_status
            .insert(id.clone(), crate::detection::InstalledStatus::Installed);
        app.store_pm_updates.insert(
            id.clone(),
            pm_plan(crate::store::InstallMethod::Brew, &["brew", "upgrade", id]),
        );
    }
    app.open_update_center();
    app.handle_key(typed('a')).unwrap();
    let modal::Modal::Confirm {
        question,
        action: modal::ConfirmAction::UpdateAllStoreApps { ids: queued },
    } = &app.modal
    else {
        panic!("onay beklenirdi: {:?}", app.modal);
    };
    assert_eq!(queued.len(), 20, "listede kısaltılsa da hepsi güncellenir");
    assert!(question.contains("ve 8 uygulama daha"), "{question}");
}
