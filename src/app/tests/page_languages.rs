//! Yedi dilde sayfalar, uyarılar ve hatalar.

use super::page_apps::{install, names, row_of};
use super::page_nova::{add_tool, release};
use super::pages::page_app;
use super::*;
use crate::app::fetch::NovaCheck;
use crate::app::pages::{Action, Block, PageId, Setting};
use crate::config::state::StateWarning;
use crate::i18n::Language;
use crate::ui::UiTheme;
use ratatui::{backend::TestBackend, Terminal};
use std::collections::HashSet;

fn in_language(id: &str) -> App {
    let mut app = page_app();
    app.state.file.prefs.language = Some(id.into());
    app
}

/// Sayfanın bütün yazıları; satırların ayrıntısı da.
fn words(app: &App) -> Vec<String> {
    fn of(blocks: &[Block], all: &mut Vec<String>) {
        for block in blocks {
            match block {
                Block::Title(text)
                | Block::Para(text, _)
                | Block::Outcome(text, _)
                | Block::Raw(text, _) => {
                    all.push(text.clone());
                }
                Block::Fact { label, value, .. } => all.extend([label.clone(), value.clone()]),
                Block::Rich { parts, .. } => {
                    all.push(parts.iter().map(|(text, _)| text.as_str()).collect());
                }
                Block::Colored { label, parts } => {
                    all.push(label.clone());
                    all.push(parts.iter().map(|(text, _)| text.as_str()).collect());
                }
                Block::Pair { name, note, .. } => all.extend([name.clone(), note.clone()]),
                Block::Table { head, rows } => {
                    all.extend(head.iter().cloned());
                    let cells = rows.iter().flatten();
                    all.extend(cells.map(|parts| parts.iter().map(|(text, _)| &**text).collect()));
                }
                Block::Command(_)
                | Block::Done(_)
                | Block::Failed(_)
                | Block::File(_)
                | Block::Output(_)
                | Block::Gap => {}
            }
        }
    }
    let page = app.page();
    let mut all = vec![page.path.clone(), page.title.clone(), page.subtitle.clone()];
    of(&page.text, &mut all);
    for row in page.rows() {
        all.extend([row.title.clone(), row.note.clone()]);
        of(&row.detail, &mut all);
    }
    all.retain(|text| !text.is_empty());
    all
}

/// Ana sayfadan satırları izleyerek varılan sayfalar. `all` yanlışsa her
/// türden birine girilir.
fn walk(app: &mut App, all: bool, mut look: impl FnMut(&App, &PageId)) -> usize {
    let mut seen = HashSet::new();
    let mut waiting = vec![PageId::Help, PageId::Home];
    while let Some(id) = waiting.pop() {
        let whole = format!("{id:?}");
        let kind = whole.split(['(', ' ']).next().unwrap_or_default();
        if !seen.insert(if all { whole.clone() } else { kind.into() }) {
            continue;
        }
        app.nav.home();
        if id != PageId::Home {
            app.nav.open(id.clone());
        }
        look(app, &id);
        for row in app.page().rows() {
            for action in [Some(&row.action), row.info.as_ref()].into_iter().flatten() {
                if let Action::Open(next) = action {
                    waiting.push(next.clone());
                }
            }
        }
    }
    seen.len()
}

fn everything_installed(app: &mut App) {
    let ids: Vec<String> = app.catalog.entries().iter().map(|e| e.id.clone()).collect();
    let ids: Vec<&str> = ids.iter().map(String::as_str).collect();
    install(app, &ids);
}

/// Yalnızca Türkçede (ve ona yakın dillerde) bulunan harfler.
fn turkish(text: &str) -> bool {
    text.contains(['ğ', 'Ğ', 'ş', 'Ş', 'ı', 'İ'])
}

fn screen(app: &App, width: u16, height: u16) -> String {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    terminal.draw(|frame| crate::ui::draw(frame, app)).unwrap();
    let buffer = terminal.backend().buffer();
    buffer.content.iter().map(|cell| cell.symbol()).collect()
}

/// Rehberdeki örnek komutların ve çıktılarının satırları. Örnekte geçen
/// dosyanın içeriği ("Ayşe") her dilde aynıdır.
fn samples(value: &serde_json::Value, lines: &mut HashSet<String>) {
    match value {
        serde_json::Value::Object(fields) => {
            for (name, value) in fields {
                match value.as_str() {
                    Some(text) if ["command", "output"].contains(&name.as_str()) => {
                        lines.extend(text.lines().map(String::from));
                    }
                    _ => samples(value, lines),
                }
            }
        }
        serde_json::Value::Array(items) => items.iter().for_each(|item| samples(item, lines)),
        _ => {}
    }
}

#[test]
fn an_english_reader_meets_no_turkish() {
    let mut app = in_language("en");
    everything_installed(&mut app);
    let guide = include_str!("../../../assets/commands/catalog.json");
    let mut same = HashSet::new();
    samples(&serde_json::from_str(guide).unwrap(), &mut same);
    let mut left = Vec::new();
    let pages = walk(&mut app, true, |app, id| {
        // Dil listesi her dili kendi adıyla yazar.
        if *id != PageId::NovaLanguage {
            left.extend(
                words(app)
                    .into_iter()
                    .filter(|text| turkish(text) && !same.contains(text.trim_end()))
                    .map(|text| format!("{id:?}: {text}")),
            );
        }
    });
    assert!(pages > 1200, "yalnızca {pages} sayfa gezildi");
    assert!(
        left.is_empty(),
        "{} metin:\n{}",
        left.len(),
        left[..left.len().min(40)].join("\n")
    );
}

#[test]
fn every_kind_of_page_is_drawn_in_every_language() {
    for language in Language::all() {
        let mut app = in_language(language.id());
        everything_installed(&mut app);
        let mut left = Vec::new();
        let kinds = walk(&mut app, false, |app, id| {
            for (width, height) in [(80, 24), (120, 40), (46, 20)] {
                let screen = screen(app, width, height);
                // Rusça ve Kazakça Kiril harfiyle, İngilizce Latin harfiyle
                // yazılır; bu harfler orada çevrilmemiş metindir.
                if ["en", "ru", "kk"].contains(&language.id())
                    && *id != PageId::NovaLanguage
                    && turkish(&screen)
                {
                    left.push(format!("{}: {id:?}\n{screen}", language.id()));
                }
            }
        });
        assert!(kinds > 30, "{}: yalnızca {kinds} tür", language.id());
        assert!(left.is_empty(), "{}", left.join("\n"));
    }
}

/// Yazılamayan bir ayar dosyası.
fn cannot_save(app: &mut App) {
    let file = std::env::current_exe().unwrap();
    app.state.path = Some(file.join("nova").join("state.toml"));
}

#[test]
fn a_setting_that_cannot_be_saved_is_told_plainly() {
    for language in ["en", "ru", "kk"] {
        let mut app = in_language(language);
        cannot_save(&mut app);
        for setting in [
            Setting::Theme(UiTheme::all()[1]),
            Setting::Language(Language::parse(language)),
            Setting::Terminal(Some("kitty".into())),
            Setting::Folder(None),
        ] {
            app.status_message.clear();
            app.run_action(Action::Set(setting));
            let told = app.status_message.clone();
            assert!(told.contains("state.toml"), "{told}");
            assert!(!turkish(&told), "{told}");
        }
    }
}

#[test]
fn nothing_is_lost_when_it_cannot_be_saved() {
    let mut app = in_language("en");
    add_tool(&mut app, "yedek", "cargo");
    let id = app.state.file.custom_tools.last().unwrap().id.clone();
    app.run_action(Action::Pin(id.clone()));
    cannot_save(&mut app);
    let actions = [
        Action::Forget(id.clone()),
        Action::Pin("htop".into()),
        Action::ToggleSheet("ls".into()),
        Action::OldView,
    ];
    for action in actions {
        app.status_message.clear();
        app.run_action(action.clone());
        let told = app.status_message.clone();
        assert!(told.contains("state.toml"), "{action:?}: {told}");
        assert!(!turkish(&told), "{action:?}: {told}");
    }
    let file = &app.state.file;
    assert!(file.custom_tools.iter().any(|tool| tool.id == id));
    assert!(file.favorites.contains(&id));
    assert!(app.my_app(&id).is_some());
    // `config.toml` içindeki araç silinmez, gizlenir; o da geri gelir.
    app.state.file.custom_tools.clear();
    app.run_action(Action::Forget(id.clone()));
    assert!(app.state.file.hidden_tools.is_empty());
    assert!(app.my_app(&id).is_some());
}

#[test]
fn own_tools_are_named_and_explained_in_the_language() {
    let mut app = in_language("en");
    install(&mut app, &["cloudflare-speed-test", "gh"]);
    app.nav.open(PageId::Apps);
    let row = row_of(&app, "Cloudflare speed test");
    assert_eq!(row.note, "Measures how fast your internet is");
    app.nav.open(PageId::App("gh".into()));
    assert!(names(&app).contains(&"Open pull requests".to_string()));
}

#[test]
fn a_program_that_is_gone_is_told_plainly() {
    let mut app = in_language("en");
    install(&mut app, &["htop"]);
    // Nova açıkken başka yerden kaldırıldı.
    install(&mut app, &[]);
    app.open_app("htop", None);
    assert_eq!(
        app.status_message,
        "Error: htop was not found. It may have been removed or moved."
    );
}

#[test]
fn looking_for_a_new_nova_says_what_went_wrong() {
    for (why, wanted) in [
        ("io: failed to lookup address information", "internet"),
        ("GitHub yayınları okunamadı (x): host not found", "internet"),
        (
            "GitHub yayınları okunamadı (x): timeout: global",
            "internet",
        ),
        ("GitHub yayınları okunamadı (x): HTTP 403", "not answering"),
        ("GitHub yayınları okunamadı (x): HTTP 502", "not answering"),
        (
            "checksum uyuşmazlığı: beklenen a, bulunan b",
            "not the expected",
        ),
        (
            "ikili yerine konamadı: No space left on device",
            "disk is full",
        ),
    ] {
        for check in [
            NovaCheck::Failed(why.into()),
            NovaCheck::NotInstalled(Box::new(release("9.9.9", true)), why.into()),
        ] {
            let mut app = in_language("en");
            app.fetch.nova = Some(check);
            app.nav.open(PageId::NovaUpdate);
            let text = words(&app).join("\n");
            assert!(text.contains(wanted), "{why}:\n{text}");
            assert!(!turkish(&text), "{text}");
        }
    }
    let mut app = in_language("en");
    app.fetch.nova = Some(NovaCheck::Failed("something odd".into()));
    app.nav.open(PageId::NovaUpdate);
    assert!(words(&app).contains(&"something odd".to_string()));
}

#[test]
fn starting_notes_are_told_in_the_language() {
    let mut app = in_language("en");
    let backup = app.home_dir.join(".config/nova/state.toml.bozuk-1");
    let notes = app.starting_notes(Some(StateWarning::Broken(backup)));
    let file = std::path::Path::new("~").join(".config/nova/state.toml.bozuk-1");
    assert_eq!(notes.len(), 1);
    assert!(notes[0].contains(&file.display().to_string()), "{notes:?}");
    assert!(!turkish(&notes[0]), "{notes:?}");

    let notes = app.starting_notes(Some(StateWarning::NoHome));
    assert!(
        notes[0].contains("HOME") && !turkish(&notes[0]),
        "{notes:?}"
    );

    app.state.lost_tools = vec!["yedek".into()];
    app.state.file.prefs.default_working_dir = Some("/yok/boyle/yer".into());
    let notes = app.starting_notes(None);
    assert_eq!(notes.len(), 2, "{notes:?}");
    assert!(notes[0].contains("yedek"));
    assert!(notes[1].contains("yer"));
    assert!(
        app.starting_notes(None).len() == 1,
        "klasör bir kez söylenir"
    );
}
