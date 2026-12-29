//! Sayfa görünümü: tuşla gezilir, ekranda ne yazdığı okunur.

use nova::app::pages::{Action, PageId};
use nova::app::App;
use nova::catalog::Catalog;
use nova::detection::InstalledStatus;
use nova::machine::{Machine, Role, System};
use nova::store::way::InstallHost;
use nova::ui::pages::{hit, Hit};
use ratatui::backend::TestBackend;
use ratatui::layout::Rect;
use ratatui::Terminal;

/// Gömülü kataloglarla, verilen makinede açılmış Nova. Kurulu araçlar da
/// verilir; testler çalıştığı makineye göre değişmez.
fn app_on(system: System, role: Role, installed: &[&str]) -> App {
    let entries = nova::catalog::loader::builtin_catalog().expect("gömülü katalog");
    let mut app = App::new(Catalog::from_entries(entries).expect("katalog"));
    for entry in app.catalog.entries_mut() {
        entry.status = if installed.contains(&entry.id.as_str()) {
            InstalledStatus::Installed
        } else {
            InstalledStatus::Missing
        };
    }
    for (id, status) in app.store_status.iter_mut() {
        *status = if installed.contains(&id.as_str()) {
            InstalledStatus::Installed
        } else {
            InstalledStatus::Missing
        };
    }
    app.machine = Machine {
        system,
        name: match system {
            System::Debian => "Debian 13",
            System::Fedora => "Fedora 43",
            System::Windows => "Windows",
            _ => "Linux",
        }
        .into(),
        role,
    };
    app.show_pages();
    app.install_host = InstallHost::elsewhere(system);
    app
}

fn server() -> App {
    app_on(System::Debian, Role::Server, &["btop", "lazygit", "bat"])
}

/// Ekranın satırları.
fn screen(app: &App, width: u16, height: u16) -> Vec<String> {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    terminal.draw(|f| nova::ui::draw(f, app)).unwrap();
    let buffer = terminal.backend().buffer();
    (0..height)
        .map(|y| {
            (0..width)
                .map(|x| buffer[(x, y)].symbol())
                .collect::<String>()
                .trim_end()
                .to_string()
        })
        .collect()
}

fn line_with<'a>(lines: &'a [String], text: &str) -> &'a str {
    lines
        .iter()
        .find(|line| line.contains(text))
        .unwrap_or_else(|| panic!("ekranda yok: {text}\n{}", lines.join("\n")))
}

#[test]
fn home_lists_what_can_be_done() {
    let lines = screen(&server(), 80, 24);
    assert!(lines[0].starts_with("  nova@debian"), "{}", lines[0]);
    assert!(lines[1].starts_with("  ─────"), "{}", lines[1]);
    line_with(&lines, "Ne yapmak istiyorsun?");
    assert!(line_with(&lines, "Uygulamalarımı aç").contains("3 uygulama kurulu"));
    assert!(line_with(&lines, "Mağazadan uygulama kur").contains("768 uygulama, 21 türde"));
    line_with(&lines, "Komut öğren ya da hatırla");
    line_with(&lines, "Ayar değiştir");
    let keys = lines.last().unwrap();
    assert!(keys.contains("↑↓ seç   enter aç   esc çık"), "{keys}");
    assert!(keys.ends_with("aradığını biliyorsan yaz"), "{keys}");
    line_with(
        &lines,
        "Bu makine Debian 13 sunucu. Yanlışsa Ayar değiştir’den düzelt.",
    );
}

#[test]
fn one_row_is_selected_and_explained() {
    let app = server();
    let lines = screen(&app, 80, 24);
    let marked: Vec<&String> = lines.iter().filter(|l| l.contains('▌')).collect();
    assert_eq!(marked.len(), 1);
    let first = &app.page().rows()[0].title.clone();
    assert!(marked[0].contains(first.as_str()), "{}", marked[0]);
}

#[test]
fn there_are_no_boxes_at_any_width() {
    for (width, height) in [(80, 24), (120, 32), (44, 34)] {
        let lines = screen(&server(), width, height);
        let all = lines.join("\n");
        for border in "┌┐└┘├┤┬┴┼╭╮╰╯║".chars() {
            assert!(!all.contains(border), "{width}×{height}: {border}");
        }
        let columns: std::collections::BTreeSet<usize> = lines
            .iter()
            .flat_map(|line| line.chars().enumerate())
            .filter(|(_, c)| *c == '│')
            .map(|(x, _)| x)
            .collect();
        assert_eq!(columns.len(), usize::from(width >= 104), "{width}×{height}");
    }
}

#[test]
fn a_narrow_window_keeps_the_names_and_explains_below() {
    let lines = screen(&server(), 44, 34);
    let row = line_with(&lines, "Uygulamalarımı aç");
    assert!(!row.contains("kurulu"), "{row}");
    assert!(lines.last().unwrap().ends_with("yaz: ara"));
    line_with(&lines, "Debian 13 sunucu. Yanlışsa ayardan seç.");
    // Seçili satırın notu altta okunur.
    let app = server();
    let first = app.page().rows()[0].note.clone();
    let below = lines
        .join(" ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    assert!(below.contains(&first), "{first}\n{below}");
}

#[test]
fn a_wide_window_explains_on_the_side() {
    let lines = screen(&server(), 120, 32);
    let rule = lines.iter().find(|l| l.contains('│')).unwrap();
    let (list, side) = rule.split_once('│').unwrap();
    assert!(list.chars().count() > 60);
    assert!(!side.trim().is_empty(), "{rule}");
}

#[test]
fn a_wide_window_shows_the_notes_of_the_first_page_whole() {
    let app = server();
    for width in [120, 160, 170, 180, 200] {
        for line in screen(&app, width, 32) {
            let list = line.split_once('│').map_or("", |(list, _)| list);
            assert!(!list.contains('…'), "{width}: {line}");
        }
    }
}

/// Sütunun başladığı yer: çizginin iki sağı.
fn starts(line: &str) -> Vec<usize> {
    let cells = line.chars().enumerate();
    cells.filter(|(_, c)| *c == '│').map(|(at, _)| at).collect()
}

#[test]
fn going_right_keeps_the_columns_in_their_place() {
    for width in [170, 200, 240] {
        let mut app = server();
        app.run_action(Action::Open(PageId::Settings));
        let before = screen(&app, width, 40);
        let at = starts(&before[10]);
        assert_eq!(at.len(), 2, "{width}: {}", before.join("\n"));
        app.run_action(app.page().rows()[0].action.clone());
        let after = screen(&app, width, 40);
        assert_eq!(starts(&after[10]), at, "{width}: {}", after.join("\n"));
        for line in &after {
            assert!(line.chars().count() <= usize::from(width), "{line}");
        }
    }
}

#[test]
fn a_console_without_the_marks_still_shows_the_selected_row() {
    let mut app = server();
    app.safe_marks = Some(nova::ui::glyphs::console_safe);
    let all = screen(&app, 80, 24).join("\n");
    assert!(all.contains("█ "), "{all}");
    assert!(!all.contains('▌'), "{all}");
}

#[test]
fn a_plain_choice_leaves_no_empty_side() {
    let mut app = server();
    app.run_action(Action::Open(PageId::NovaTheme));
    let all = screen(&app, 120, 32).join("\n");
    assert!(all.contains("✓ Varsayılan"), "{all}");
    assert!(!all.contains('│'), "{all}");
    app.run_action(Action::Open(PageId::NovaTerminal));
    assert!(screen(&app, 120, 32).join("\n").contains('│'));
}

#[test]
fn clicking_a_row_finds_the_row_that_is_drawn_there() {
    for (width, height) in [(80, 24), (120, 32), (44, 34), (80, 12), (200, 40)] {
        let app = server();
        let lines = screen(&app, width, height);
        let page = app.page();
        let rows = page.rows();
        let area = Rect::new(0, 0, width, height);
        let mut seen = 0;
        for (y, line) in lines.iter().enumerate() {
            match hit(&app, area, 6, y as u16) {
                Some(Hit::Row(i)) => {
                    assert!(line.contains(&rows[i].title), "{y}: {line}");
                    seen += 1;
                }
                Some(Hit::System) => assert_eq!(y, usize::from(height > 26)),
                Some(Hit::Parent(_) | Hit::Next(_)) => panic!("{y}: solda başka liste yok"),
                None => {}
            }
        }
        assert!(seen >= 3, "{width}×{height}: {seen}");
        assert_eq!(hit(&app, area, width + 5, height + 5), None);
    }
}

#[test]
fn every_window_size_draws_and_keeps_the_selection_visible() {
    let mut app = server();
    let count = app.page().rows().len();
    for selected in [0, count / 2, count - 1] {
        let page = app.page();
        app.nav.select(selected, &page.rows());
        for height in [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 12, 16, 24, 40, 60] {
            for width in [1, 2, 3, 5, 8, 12, 20, 30, 43, 63, 64, 80, 103, 104, 200] {
                let lines = screen(&app, width, height);
                if width >= 8 {
                    let marks = lines.iter().filter(|l| l.contains('▌')).count();
                    assert_eq!(marks, 1, "{width}×{height}, satır {selected}");
                }
            }
        }
    }
}

#[test]
fn help_explains_the_four_keys() {
    let mut app = server();
    app.nav.open(PageId::Help);
    let lines = screen(&app, 80, 24);
    assert!(lines[0].starts_with("  nova@debian:yardım"), "{}", lines[0]);
    line_with(&lines, "Dört şey yeter");
    assert!(line_with(&lines, "Satırlar arasında gez.").contains("↑ ↓"));
    line_with(&lines, "Başa dön");
}

#[test]
fn another_language_draws_the_same_page() {
    let mut app = server();
    app.state.file.prefs.language = Some("en".into());
    let lines = screen(&app, 80, 24);
    line_with(&lines, "What do you want to do?");
    line_with(&lines, "This machine is Debian 13 server.");
}

#[test]
fn a_message_never_hides_the_selected_row() {
    let mut app = server();
    app.status_message = "Bu makinede yalnızca Debian 13 sunucu listeleri gösterilir.".into();
    for height in 9..20 {
        let lines = screen(&app, 16, height);
        let marked = lines.iter().filter(|line| line.contains('▌')).count();
        assert_eq!(marked, 1, "16×{height}\n{}", lines.join("\n"));
    }
}

#[test]
fn a_long_message_can_be_read_to_the_end() {
    let mut app = server();
    app.status_message = "Hata: terminal açılamadı, çünkü bu sunucuda masaüstü yok. Ayarlardan \
                          başka bir terminal seçebilir ya da uygulamayı doğrudan komut satırından \
                          başlatabilirsin."
        .into();
    let lines = screen(&app, 80, 24);
    let all = lines.join(" ");
    let all: Vec<&str> = all.split_whitespace().collect();
    for word in app.status_message.split_whitespace() {
        assert!(all.contains(&word), "{word}\n{}", lines.join("\n"));
    }
    assert!(lines.last().unwrap().contains("enter aç"));
    // Kısa pencerede tuşların yerine geçer ama yine görünür.
    app.status_message = "✓ Kopyalandı: ls".into();
    let small = screen(&app, 40, 6);
    assert!(small.last().unwrap().contains("✓ Kopyalandı: ls"));
}
