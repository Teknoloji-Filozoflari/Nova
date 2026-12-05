//! Mağaza: popülerlik satırı, benzer araçlar ve hazır araç takımları.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use nova::app::App;
use nova::catalog::Catalog;
use ratatui::{backend::TestBackend, Terminal};

fn app() -> App {
    let entries = nova::catalog::loader::builtin_catalog().expect("gömülü katalog");
    let mut app = App::new(Catalog::from_entries(entries).expect("katalog"));
    app.select_store_tab();
    app
}

fn render(app: &App, width: u16, height: u16) -> String {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    terminal.draw(|f| nova::ui::draw(f, app)).unwrap();
    let buffer = terminal.backend().buffer();
    let text = (0..height)
        .map(|y| {
            (0..width)
                .map(|x| buffer[(x, y)].symbol())
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("\n");
    if std::env::var_os("NOVA_PRINT_SCREEN").is_some() {
        println!("{text}");
    }
    text
}

fn press(app: &mut App, code: KeyCode) {
    app.handle_key(KeyEvent::new(code, KeyModifiers::NONE))
        .unwrap();
}

#[test]
fn store_detail_shows_popularity_and_similar_tools() {
    let mut app = app();
    let id = app
        .selected_store_app()
        .expect("seçili uygulama")
        .id
        .clone();
    for e in app.store.entries_mut() {
        if e.id == id {
            e.repository_url = None;
            e.release = None;
            e.stars = Some(12_345);
            e.installs = Some(48_000);
        }
    }
    let text = render(&app, 140, 40);
    assert!(
        text.contains("★ 12,3 bin yıldız · yılda 48 bin kurulum (Homebrew)"),
        "{text}"
    );
    assert!(text.contains("Benzer:"), "{text}");
}

#[test]
fn store_profiles_window_lists_bundles() {
    let mut app = app();
    press(&mut app, KeyCode::Char('t'));
    let text = render(&app, 140, 40);
    assert!(text.contains("Hazır araç takımları"), "{text}");
    assert!(text.contains("Web geliştirici"), "{text}");
    assert!(text.contains("Enter eksikleri kur"), "{text}");
}
