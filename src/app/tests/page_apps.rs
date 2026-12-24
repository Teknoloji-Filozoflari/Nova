//! Uygulamalarım ve aynı pencerede açma.

use super::pages::{page_app, press, selected, wait};
use super::*;
use crate::app::pages::{Action, PageId, Row, Tone};
use crate::config::LaunchKind;
use crossterm::event::KeyCode;
use std::cell::Cell;

/// Testin çalıştığı her makinede bulunan program.
fn any_program() -> PathBuf {
    std::env::current_exe().unwrap()
}

pub(super) fn install(app: &mut App, ids: &[&str]) {
    for entry in app.catalog.entries_mut() {
        let found = ids.contains(&entry.id.as_str());
        entry.status = if found {
            InstalledStatus::Installed
        } else {
            InstalledStatus::Missing
        };
        entry.resolved_path = found.then(any_program);
    }
    app.store_status.clear();
    for id in ids {
        app.store_status
            .insert((*id).into(), InstalledStatus::Installed);
    }
}

fn apps_with(ids: &[&str]) -> App {
    let mut app = page_app();
    install(&mut app, ids);
    app.nav.open(PageId::Apps);
    app
}

pub(super) fn names(app: &App) -> Vec<String> {
    let page = app.page();
    page.rows().iter().map(|row| row.title.clone()).collect()
}

pub(super) fn row_of(app: &App, name: &str) -> Row {
    let page = app.page();
    let rows = page.rows();
    let row = rows.iter().find(|row| row.title == name);
    Row::clone(row.unwrap_or_else(|| panic!("{name} yok: {:?}", names(app))))
}

fn action_of(app: &App, name: &str) -> Action {
    row_of(app, name).action
}

fn launch(id: &str) -> Action {
    Action::Launch {
        id: id.into(),
        way: None,
    }
}

thread_local! {
    static LAUNCHED: Cell<bool> = const { Cell::new(false) };
}

fn other_terminal(
    entry: &crate::catalog::CatalogEntry,
    home: &std::path::Path,
    _: &crate::launcher::LaunchOptions,
) -> Result<crate::launcher::LaunchOutcome, NovaError> {
    LAUNCHED.set(true);
    Ok(crate::launcher::LaunchOutcome {
        tool: entry.name.clone(),
        action: crate::launcher::LaunchAction::Program,
        terminal: "Kitty",
        working_directory: home.into(),
        emulator_pid: 1,
    })
}

#[test]
fn installed_apps_are_listed_in_plain_words() {
    let app = apps_with(&["lazygit", "btop"]);
    assert_eq!(names(&app)[..2], ["btop", "lazygit"]);
    let page = app.page();
    assert_eq!(
        page.rows()[0].note,
        "İşlemci, bellek ve diski canlı izler",
        "sade metin"
    );
    assert_eq!(
        page.rows()[0].info,
        Some(Action::Open(PageId::App("btop".into())))
    );
}

#[test]
fn an_app_from_the_system_package_manager_is_listed_too() {
    // htop açılabilir araçlar listesinde yoktur; Mağazada vardır.
    let app = apps_with(&["btop", "htop"]);
    assert_eq!(names(&app)[..2], ["btop", "htop"]);
    assert_eq!(action_of(&app, "htop"), launch("htop"));
}

#[test]
fn one_program_is_listed_once() {
    // İki Mağaza kaydı da `tldr` komutunu kurar; `curl` hem kendisi hem de
    // hız testinin programıdır.
    let app = apps_with(&["tldr", "tealdeer", "curl", "cloudflare-speed-test"]);
    let names = names(&app);
    assert_eq!(names.iter().filter(|name| *name == "tldr").count(), 1);
    assert!(!names.iter().any(|name| name == "tealdeer"), "{names:?}");
    assert!(names.iter().any(|name| name == "curl"));
    assert!(names.iter().any(|name| name == "Cloudflare Hız Testi"));
}

#[test]
fn kept_and_recent_apps_come_first() {
    let mut app = apps_with(&[
        "bat", "btop", "duf", "dust", "eza", "gdu", "glow", "lazygit", "procs", "yazi",
    ]);
    assert!(!format!("{:?}", app.page().items).contains("Sık"));
    app.run_action(Action::Pin("yazi".into()));
    app.state.record_attempt(
        "lazygit",
        "lazygit",
        1,
        crate::config::state::AttemptStatus::RequestSent,
    );
    app.state.record_attempt(
        "gdu",
        "gdu",
        2,
        crate::config::state::AttemptStatus::RequestSent,
    );
    let names = names(&app);
    assert_eq!(names[..5], ["yazi", "gdu", "lazygit", "bat", "btop"]);
    assert_eq!(names.iter().filter(|name| *name == "gdu").count(), 1);
    let items = format!("{:?}", app.page().items);
    assert!(items.contains("Sık kullandıkların") && items.contains("Diğerleri"));
    // Az uygulamada ara başlık yer kaplamaz.
    install(&mut app, &["bat", "gdu", "yazi"]);
    assert!(!format!("{:?}", app.page().items).contains("Diğerleri"));
}

#[test]
fn enter_opens_the_app_in_this_window() {
    LAUNCHED.set(false);
    let mut app = apps_with(&["btop", "lazygit"]);
    app.set_launcher(other_terminal);
    press(&mut app, KeyCode::Down);
    assert_eq!(selected(&app), "lazygit");
    press(&mut app, KeyCode::Enter);
    assert!(!LAUNCHED.get(), "başka terminal aranmaz");
    let run = app.pending_here.as_ref().expect("bu pencerede açılmalı");
    assert_eq!(run.name, "lazygit");
    assert_eq!(run.shown, "lazygit");
    assert_eq!(run.prepared.request.program, any_program());
    assert!(run.prepared.request.args.is_empty());
    assert_eq!(app.state.file.recents[0].id, "lazygit");
    // Son açılan başa geçer; seçim onunla gider.
    assert_eq!(names(&app)[0], "lazygit");
    assert_eq!(selected(&app), "lazygit");
}

#[test]
fn a_chosen_terminal_is_respected() {
    LAUNCHED.set(false);
    let mut app = apps_with(&["btop"]);
    app.set_launcher(other_terminal);
    app.state.file.prefs.preferred_terminal = Some("kitty".into());
    assert!(app.page().subtitle.contains("ayrı bir sekmede"));
    press(&mut app, KeyCode::Enter);
    assert!(LAUNCHED.get());
    assert!(app.pending_here.is_none());
    assert_eq!(app.status_message, "btop ayrı bir sekmede açılıyor.");
}

#[test]
fn a_tool_that_only_prints_opens_its_guide() {
    let app = apps_with(&["rg", "tldr", "delta"]);
    assert_eq!(
        action_of(&app, "ripgrep (rg)"),
        Action::Open(PageId::Command("rg".into()))
    );
    // Rehberde olmayanlar kendi sayfasını açar; metni orada okunur.
    for id in ["tldr", "delta"] {
        assert_eq!(action_of(&app, id), Action::Open(PageId::App(id.into())));
    }
    let mut app = app;
    app.nav.open(PageId::App("delta".into()));
    let entry = app.catalog.get_by_id("delta").unwrap();
    assert_eq!(entry.launch_kind, LaunchKind::ShellIntegrationInfo);
    let text = entry.info_text.clone().unwrap();
    let first = text.lines().next().unwrap().trim();
    assert!(format!("{:?}", app.page().text).contains(first));
    assert!(!names(&app).contains(&"Aç".to_string()), "açılmaz");
}

#[test]
fn an_app_with_several_ways_to_open_lists_them() {
    let mut app = apps_with(&["claude"]);
    // Enter düz açar; öteki yollar altta yazar ve → ile gelen sayfadadır.
    assert_eq!(action_of(&app, "Claude Code"), launch("claude"));
    let detail = format!("{:?}", app.page().rows()[0].detail);
    assert!(detail.contains("→ Kaldığın yerden sürdür"), "{detail}");
    press(&mut app, KeyCode::Right);
    assert_eq!(app.nav.current(), &PageId::App("claude".into()));
    let page = app.page();
    let rows = page.rows();
    assert_eq!(rows[0].title, "Aç");
    assert_eq!(rows[1].title, "Kaldığın yerden sürdür");
    assert_eq!(rows[1].note, "claude --resume");
    assert_eq!(rows[1].note_tone, Tone::Code);
    app.run_action(rows[1].action.clone());
    let run = app.pending_here.as_ref().unwrap();
    assert_eq!(run.prepared.request.args, ["--resume"]);
    assert_eq!(run.shown, "claude --resume");
}

#[test]
fn an_app_without_a_plain_way_to_open_asks_which_one() {
    let mut app = apps_with(&["claude"]);
    let claude = app.catalog.entries_mut();
    let claude = claude.iter_mut().find(|tool| tool.id == "claude").unwrap();
    claude.actions.retain(|way| !way.args.is_empty());
    assert_eq!(
        action_of(&app, "Claude Code"),
        Action::Open(PageId::App("claude".into()))
    );
}

#[test]
fn an_empty_machine_points_to_the_store() {
    let app = apps_with(&[]);
    assert!(!app.page().text.is_empty());
    assert_eq!(
        app.page().rows()[0].action,
        Action::Open(PageId::Store),
        "ilk satır işe yarar"
    );
}

#[test]
fn the_update_row_says_what_it_knows() {
    let mut app = apps_with(&["btop"]);
    let note = |app: &App| {
        let page = app.page();
        let rows = page.rows();
        rows.iter()
            .find(|row| row.title == "Hepsini güncelle")
            .map(|row| (row.note.clone(), row.note_tone))
            .unwrap()
    };
    assert_eq!(note(&app).0, "yenisi çıkanları ara");
    app.update_check_ran = true;
    assert_eq!(note(&app).0, "hepsi güncel");
    app.store_pm_updates.insert(
        "btop".into(),
        crate::store::host::PmUpdatePlan {
            method: crate::store::InstallMethod::Apt,
            argv: vec!["sudo".into(), "apt".into()],
            hint: "btop".into(),
        },
    );
    assert_eq!(note(&app), ("1 uygulamanın yenisi var".into(), Tone::Warn));
}

#[test]
fn enter_held_down_does_not_confirm_a_question() {
    let mut app = apps_with(&["btop"]);
    app.modal = modal::Modal::Confirm {
        question: "Silinsin mi?".into(),
        action: modal::ConfirmAction::DeleteTool {
            id: "btop".into(),
            name: "btop".into(),
        },
    };
    assert!(app.settled());
    press(&mut app, KeyCode::Enter);
    assert!(app.modal.is_open(), "aynı basış onaylamaz");
    wait(400);
    press(&mut app, KeyCode::Enter);
    assert!(!app.modal.is_open());
}
