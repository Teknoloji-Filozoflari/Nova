//! Geniş pencerede yan yana duran sayfalar.

use super::pages::{mouse, page_app, press, selected, type_text, wait};
use super::*;
use crate::app::pages::{Action, PageId};
use crate::ui::pages::{hit, Hit, COLUMNS_FROM};
use crossterm::event::{KeyCode, MouseButton, MouseEventKind};
use ratatui::layout::Rect;

fn wide_app() -> App {
    let mut app = page_app();
    app.terminal_size = Some((200, 40));
    app
}

/// Ana ekrandan ayarların bu klasörüne.
fn in_folder(app: &mut App, id: &str) {
    app.run_action(Action::Open(PageId::Settings));
    app.select_row(|row| row.action == Action::Open(PageId::SettingKind(id.into())));
    app.run_action(Action::Open(PageId::SettingKind(id.into())));
}

fn titles(app: &App) -> (Option<String>, Option<String>) {
    let columns = app.columns(&app.page());
    let title = |side: Option<crate::app::pages::SideList>| side.map(|side| side.page.title);
    (title(columns.parent), title(columns.next))
}

#[test]
fn the_first_page_of_a_section_shows_what_opens_next() {
    let mut app = wide_app();
    let (parent, next) = titles(&app);
    assert_eq!(parent, None);
    assert!(next.is_some(), "ana ekranda ilk satırın sayfası");
    app.run_action(Action::Open(PageId::Settings));
    app.select_row(|row| row.action == Action::Open(PageId::SettingKind("network".into())));
    let (parent, next) = titles(&app);
    assert_eq!(parent, None, "ana ekran solda yinelenmez");
    assert_eq!(next.as_deref(), Some("Ağ ve güvenlik duvarı"));
    // Sağda, ortadaki listenin ilk satırı anlatılır.
    let detail = format!("{:?}", app.columns(&app.page()).detail);
    let child = app.columns(&app.page()).next.unwrap();
    let first = child.page.rows()[child.selected].title.clone();
    assert!(detail.contains(&first), "{first}: {detail}");
    press(&mut app, KeyCode::Right);
    assert_eq!(selected(&app), first, "açılınca seçili gelen satır");
}

#[test]
fn deeper_pages_keep_the_list_they_came_from() {
    let mut app = wide_app();
    in_folder(&mut app, "network");
    let columns = app.columns(&app.page());
    let parent = columns.parent.unwrap();
    assert_eq!(parent.page.title, "Ayar değiştir");
    let row = parent.page.rows()[parent.selected];
    assert_eq!(row.title, "Ağ ve güvenlik duvarı", "gelinen satır");
    assert!(columns.next.is_none());

    // Ayarın kendi sayfası ve sorusu aynı listenin yanında kalır.
    app.run_action(Action::Open(PageId::Setting("open-port".into())));
    assert_eq!(titles(&app).0.as_deref(), Some("Ağ ve güvenlik duvarı"));
    app.run_action(Action::Open(PageId::Answer("open-port".into())));
    assert_eq!(titles(&app).0.as_deref(), Some("Ağ ve güvenlik duvarı"));
}

#[test]
fn a_page_opened_from_a_search_has_no_list_beside_it() {
    let mut app = wide_app();
    in_folder(&mut app, "network");
    type_text(&mut app, "htop");
    assert_eq!(titles(&app).0, None, "sonuçların solunda liste yok");
    press(&mut app, KeyCode::Enter);
    assert!(!app.nav.searching());
    assert_eq!(titles(&app).0, None, "bu listeden gelinmedi");
}

#[test]
fn right_opens_the_page_but_never_starts_work() {
    let mut app = wide_app();
    app.run_action(Action::Open(PageId::Settings));
    app.select_row(|row| row.action == Action::Open(PageId::SettingKind("network".into())));
    press(&mut app, KeyCode::Right);
    assert_eq!(app.nav.current(), &PageId::SettingKind("network".into()));
    press(&mut app, KeyCode::Left);
    assert_eq!(app.nav.current(), &PageId::Settings);
    assert_eq!(selected(&app), "Ağ ve güvenlik duvarı");
    // Eski görünüme geçmek bir iştir; ok onu yapmaz.
    app.select_row(|row| row.action == Action::OldView);
    wait(1000);
    press(&mut app, KeyCode::Right);
    assert_eq!(app.view, crate::app::pages::View::Pages);
    assert_eq!(app.nav.current(), &PageId::Settings);
}

/// Bu satırın ekrandaki yeri.
fn place(app: &App, wanted: Hit) -> (u16, u16) {
    let (width, height) = app.terminal_size.unwrap();
    let area = Rect::new(0, 0, width, height);
    area.positions()
        .map(|at| (at.x, at.y))
        .find(|(x, y)| hit(app, area, *x, *y) == Some(wanted))
        .unwrap_or_else(|| panic!("{wanted:?} ekranda yok"))
}

#[test]
fn clicking_beside_the_list_moves_there() {
    let click = MouseEventKind::Down(MouseButton::Left);
    let mut app = wide_app();
    in_folder(&mut app, "network");
    // Soldaki listede başka bir konu.
    let columns = app.columns(&app.page());
    let parent = columns.parent.unwrap().page;
    let disk = Action::Open(PageId::SettingKind("disk".into()));
    let row = parent.rows().iter().position(|row| row.action == disk);
    let at = place(&app, Hit::Parent(row.unwrap()));
    mouse(&mut app, click, at);
    assert_eq!(app.nav.current(), &PageId::SettingKind("disk".into()));
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.nav.current(), &PageId::Settings);

    // Ortadaki önizleme: sayfa açılır, satır seçilir, iş başlamaz.
    let at = place(&app, Hit::Next(1));
    let title = app.columns(&app.page()).next.unwrap().page.rows()[1]
        .title
        .clone();
    mouse(&mut app, click, at);
    assert_eq!(app.nav.current(), &PageId::SettingKind("disk".into()));
    assert_eq!(selected(&app), title);
}

#[test]
fn a_narrower_window_has_no_columns() {
    let mut app = wide_app();
    in_folder(&mut app, "network");
    let beside = |app: &App, width: u16| {
        let area = Rect::new(0, 0, width, 40);
        area.positions()
            .any(|at| matches!(hit(app, area, at.x, at.y), Some(Hit::Parent(_))))
    };
    assert!(beside(&app, COLUMNS_FROM));
    assert!(!beside(&app, COLUMNS_FROM - 1));
}
