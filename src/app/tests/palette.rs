//! Komut paleti (`:` ve `Ctrl+P`): araçlar, Mağaza kayıtları, banka
//! komutları ve Nova eylemleri tek aramada.

use super::*;
use crate::app::palette::{PaletteAction, PaletteKind, PaletteTarget};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

fn ctrl(c: char) -> KeyEvent {
    KeyEvent::new(KeyCode::Char(c), KeyModifiers::CONTROL)
}

fn type_text(app: &mut App, text: &str) {
    for c in text.chars() {
        app.handle_key(typed(c)).expect("tuş işlenmeli");
    }
}

fn palette_query(app: &App) -> Option<(String, usize)> {
    match &app.modal {
        modal::Modal::Palette { query, index } => Some((query.clone(), *index)),
        _ => None,
    }
}

/// Bu makinenin mimarisinde gösterilen ilk Mağaza kaydı.
fn first_visible_store_entry(app: &App) -> crate::store::StoreEntry {
    let host = crate::store::CpuArch::host();
    app.store
        .entries()
        .iter()
        .find(|e| host.is_none_or(|arch| e.supports_arch(arch)))
        .cloned()
        .expect("en az bir mağaza kaydı olmalı")
}

#[test]
fn colon_opens_palette_with_empty_query() {
    let mut app = sample_app();
    app.handle_key(typed(':')).unwrap();
    assert_eq!(palette_query(&app), Some((String::new(), 0)));
}

#[test]
fn ctrl_p_opens_palette_instead_of_project_picker() {
    let mut app = sample_app();
    app.handle_key(ctrl('p')).unwrap();
    assert!(palette_query(&app).is_some(), "{:?}", app.modal);
}

#[test]
fn ctrl_p_ends_search_and_opens_palette() {
    let mut app = sample_app();
    app.handle_key(typed('/')).unwrap();
    type_text(&mut app, "zz");
    app.handle_key(ctrl('p')).unwrap();
    assert!(!app.search_active);
    assert!(app.search_query.is_empty());
    assert!(palette_query(&app).is_some());
}

#[test]
fn plain_p_still_opens_project_picker() {
    let mut app = sample_app();
    app.handle_key(typed('p')).unwrap();
    assert!(matches!(app.modal, modal::Modal::ProjectPicker { .. }));
}

#[test]
fn empty_query_lists_nova_actions_only() {
    let app = sample_app();
    let items = app.palette_items("");
    assert!(!items.is_empty());
    assert!(items.iter().all(|i| i.kind == PaletteKind::Action));
    assert!(items
        .iter()
        .any(|i| i.target == PaletteTarget::Action(PaletteAction::UpdateCenter)));
}

#[test]
fn letters_go_to_query_not_navigation() {
    let mut app = sample_app();
    app.handle_key(typed(':')).unwrap();
    type_text(&mut app, "jkq");
    assert_eq!(palette_query(&app), Some(("jkq".into(), 0)));
    assert!(app.running, "q palette içinde çıkış değildir");
}

#[test]
fn backspace_edits_query_and_resets_selection() {
    let mut app = sample_app();
    app.handle_key(typed(':')).unwrap();
    app.handle_key(key(KeyCode::Down)).unwrap();
    type_text(&mut app, "ab");
    app.handle_key(key(KeyCode::Backspace)).unwrap();
    assert_eq!(palette_query(&app), Some(("a".into(), 0)));
}

#[test]
fn arrows_move_selection_within_results() {
    let mut app = sample_app();
    app.handle_key(typed(':')).unwrap();
    let count = app.palette_items("").len();
    app.handle_key(key(KeyCode::Down)).unwrap();
    assert_eq!(palette_query(&app).unwrap().1, 1);
    app.handle_key(key(KeyCode::Up)).unwrap();
    app.handle_key(key(KeyCode::Up)).unwrap();
    assert_eq!(palette_query(&app).unwrap().1, 0);
    for _ in 0..count + 3 {
        app.handle_key(key(KeyCode::Down)).unwrap();
    }
    assert_eq!(palette_query(&app).unwrap().1, count - 1);
}

#[test]
fn esc_closes_palette_without_side_effects() {
    let mut app = sample_app();
    let tab = app.tab;
    app.handle_key(typed(':')).unwrap();
    type_text(&mut app, "git");
    app.handle_key(key(KeyCode::Esc)).unwrap();
    assert!(matches!(app.modal, modal::Modal::None));
    assert_eq!(app.tab, tab);
    assert!(app.running);
}

#[test]
fn query_ranks_name_matches_first_and_spans_kinds() {
    let mut app = sample_app();
    mark_all_installed(&mut app);
    let tool = app
        .catalog
        .entries()
        .iter()
        .find(|e| !app.hidden_tools().contains(&e.id))
        .cloned()
        .expect("katalogda araç olmalı");
    let items = app.palette_items(&tool.name);
    let first = items.first().expect("sonuç olmalı");
    assert!(
        crate::search::normalize(&first.name) == crate::search::normalize(&tool.name),
        "ilk sonuç ad eşleşmesi olmalı: {:?}",
        first
    );
    assert!(items
        .iter()
        .any(|i| i.target == PaletteTarget::Tool(tool.id.clone())));
}

#[test]
fn query_finds_store_entries_and_bank_commands() {
    let app = sample_app();
    let store = first_visible_store_entry(&app);
    let items = app.palette_items(&store.name);
    assert!(
        items
            .iter()
            .any(|i| i.target == PaletteTarget::StoreApp(store.id.clone())),
        "mağaza kaydı bulunmalı"
    );

    let command = app
        .commands_bank
        .commands
        .first()
        .cloned()
        .expect("bankada komut olmalı");
    let items = app.palette_items(&command.name);
    assert!(items
        .iter()
        .any(|i| i.target == PaletteTarget::Command(command.id.clone())));
}

#[test]
fn query_finds_actions_by_label() {
    let app = sample_app();
    let label = app.ui_lang().t(crate::i18n::Msg::HelpUpdates);
    let items = app.palette_items(label);
    assert_eq!(
        items.first().map(|i| i.target.clone()),
        Some(PaletteTarget::Action(PaletteAction::UpdateCenter))
    );
}

#[test]
fn uninstalled_and_hidden_tools_are_not_offered() {
    let mut app = sample_app();
    for e in app.catalog.entries_mut() {
        e.status = crate::detection::InstalledStatus::Missing;
    }
    let tool = app.catalog.entries()[0].clone();
    assert!(!app
        .palette_items(&tool.name)
        .iter()
        .any(|i| i.target == PaletteTarget::Tool(tool.id.clone())));

    mark_all_installed(&mut app);
    app.hidden.insert(tool.id.clone());
    assert!(!app
        .palette_items(&tool.name)
        .iter()
        .any(|i| i.target == PaletteTarget::Tool(tool.id.clone())));
}

#[test]
fn results_are_capped() {
    let mut app = sample_app();
    mark_all_installed(&mut app);
    // Tek harf hemen her kayıtta geçer.
    assert!(app.palette_items("e").len() <= crate::app::palette::PALETTE_LIMIT);
}

#[test]
fn enter_on_tool_selects_it_in_tools_tab_without_launching() {
    let mut app = sample_app();
    mark_all_installed(&mut app);
    app.select_store_tab();
    let tool = app
        .catalog
        .entries()
        .iter()
        .find(|e| !app.hidden_tools().contains(&e.id))
        .cloned()
        .unwrap();
    app.handle_key(typed(':')).unwrap();
    type_text(&mut app, &tool.name);
    let pos = app
        .palette_items(&tool.name)
        .iter()
        .position(|i| i.target == PaletteTarget::Tool(tool.id.clone()))
        .unwrap();
    for _ in 0..pos {
        app.handle_key(key(KeyCode::Down)).unwrap();
    }
    app.handle_key(key(KeyCode::Enter)).unwrap();
    assert!(matches!(app.modal, modal::Modal::None), "{:?}", app.modal);
    assert_eq!(app.tab, Tab::Tools);
    assert_eq!(app.selected_tool().map(|e| e.id.clone()), Some(tool.id));
}

#[test]
fn enter_on_store_entry_selects_it_in_store_tab() {
    let mut app = sample_app();
    let store = first_visible_store_entry(&app);
    app.activate_palette_target(PaletteTarget::StoreApp(store.id.clone()));
    assert_eq!(app.tab, Tab::Store);
    assert_eq!(app.focus, PanelFocus::StoreApp);
    assert_eq!(
        app.selected_store_app().map(|e| e.id.clone()),
        Some(store.id)
    );
}

#[test]
fn enter_on_command_opens_its_card() {
    let mut app = sample_app();
    let command = app.commands_bank.commands[0].clone();
    app.activate_palette_target(PaletteTarget::Command(command.id.clone()));
    assert_eq!(app.tab, Tab::Commands);
}

#[test]
fn enter_on_action_runs_it_and_keeps_the_modal_it_opens() {
    let mut app = sample_app();
    app.handle_key(typed(':')).unwrap();
    let label = app.ui_lang().t(crate::i18n::Msg::HelpUpdates).to_string();
    type_text(&mut app, &label);
    app.handle_key(key(KeyCode::Enter)).unwrap();
    assert!(
        matches!(app.modal, modal::Modal::Updates { .. }),
        "{:?}",
        app.modal
    );
}

#[test]
fn enter_on_tab_action_switches_tab_and_closes_palette() {
    let mut app = sample_app();
    app.activate_palette_target(PaletteTarget::Action(PaletteAction::StoreTab));
    assert_eq!(app.tab, Tab::Store);
    assert!(matches!(app.modal, modal::Modal::None));
}

#[test]
fn enter_with_no_results_keeps_palette_open() {
    let mut app = sample_app();
    app.handle_key(typed(':')).unwrap();
    type_text(&mut app, "zzzqqqxxx-yok");
    app.handle_key(key(KeyCode::Enter)).unwrap();
    assert!(palette_query(&app).is_some());
}

#[test]
fn wheel_moves_palette_selection() {
    let mut app = sample_app();
    app.handle_key(typed(':')).unwrap();
    assert!(app.modal.wheel_navigates());
}
