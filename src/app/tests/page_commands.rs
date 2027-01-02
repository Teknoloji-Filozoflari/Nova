//! Komut sayfaları: dersler, konular, işler, türler, listeler, kopya kâğıdı.

use super::page_apps::{install, names, row_of};
use super::pages::{copied, press};
use super::*;
use crate::app::pages::{Action, Block, Mark, Page, PageId, Row, Tone};
use crate::i18n::Msg;
use crate::machine::System;
use crossterm::event::KeyCode;
use ratatui::backend::TestBackend;
use ratatui::Terminal;

/// Rehberdeki bütün programları kurulu olan Debian sunucu.
fn page_app() -> App {
    let mut app = super::pages::page_app();
    app.world.find = |_| Some("/usr/bin/x".into());
    app.host_distro = Some("debian".into());
    app
}

fn on(system: System) -> App {
    let mut app = page_app();
    app.machine.system = system;
    app.machine.name = system.name().into();
    app.show_pages();
    app
}

/// Başka bir makinede, bu sistemin listelerine bakan Nova.
fn viewing(system: System) -> App {
    let mut app = page_app();
    app.nav.viewing = Some(system);
    app
}

fn open(app: &mut App, page: PageId) {
    app.nav.home();
    app.nav.open(page);
}

fn rows(app: &App) -> Vec<Row> {
    app.page().rows().into_iter().cloned().collect()
}

fn command_page(app: &mut App, id: &str) -> Page {
    open(app, PageId::Command(id.into()));
    app.page()
}

/// Bütün türlerdeki komutların kimlikleri, sayfada göründükleri sırayla.
fn listed(app: &mut App) -> Vec<String> {
    open(app, PageId::AllCommands);
    let kinds: Vec<Row> = rows(app)
        .into_iter()
        .filter(|row| matches!(row.action, Action::Open(PageId::CommandKind(_))))
        .collect();
    let mut ids = Vec::new();
    for kind in kinds {
        app.run_action(kind.action.clone());
        let commands = rows(app);
        assert_eq!(Some(commands.len()), kind.count, "{}", kind.title);
        ids.extend(commands.into_iter().map(|row| match row.action {
            Action::Open(PageId::Command(id)) => id,
            other => panic!("komut bekleniyordu: {other:?}"),
        }));
        app.nav.back();
    }
    ids
}

/// Bloklardaki yazı, satır satır.
pub(super) fn text_of(blocks: &[Block]) -> String {
    let parts = |parts: &Vec<(String, Tone)>| -> String {
        parts.iter().map(|(text, _)| text.as_str()).collect()
    };
    let lines = blocks.iter().map(|block| match block {
        Block::Title(text)
        | Block::Para(text, _)
        | Block::Command(text)
        | Block::Done(text)
        | Block::Failed(text)
        | Block::File(text)
        | Block::Sweep(text)
        | Block::Outcome(text, _)
        | Block::Output(text)
        | Block::Raw(text, _) => text.clone(),
        Block::Fact { label, value, .. } => format!("{label}: {value}"),
        Block::Colored { label, parts: text } => format!("{label}: {}", parts(text)),
        Block::Pair { name, note, .. } => format!("{name}  {note}"),
        Block::Rich { lead, parts: text } => format!("{lead}{}", parts(text)),
        Block::Table { head, rows } => {
            let rows = rows
                .iter()
                .map(|row| row.iter().map(parts).collect::<Vec<_>>().join("  "));
            let mut lines = vec![head.join("  ")];
            lines.extend(rows);
            lines.join("\n")
        }
        Block::Gap => String::new(),
    });
    lines.collect::<Vec<_>>().join("\n")
}

pub(super) fn screen(app: &App, width: u16, height: u16) -> String {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    terminal.draw(|f| crate::ui::draw(f, app)).unwrap();
    let buffer = terminal.backend().buffer();
    let line = |y| -> String { (0..width).map(|x| buffer[(x, y)].symbol()).collect() };
    let lines: Vec<String> = (0..height).map(|y| line(y).trim_end().into()).collect();
    lines.join("\n")
}

#[test]
fn the_first_page_teaches_and_reminds() {
    let mut app = page_app();
    app.terminal_size = Some((100, 40));
    app.run_action(row_of(&app, "Komut öğren ya da hatırla").action);
    let page = app.page();
    assert_eq!(page.path, "komut");
    assert_eq!(page.title, "Komut öğren ya da hatırla");
    assert_eq!(
        names(&app),
        [
            "Derslere baştan başla",
            "Güvenli klasörde dene",
            "Konular",
            "Dosya bul",
            "Dosyanın içinde ara",
            "Arşiv aç, arşiv yap",
            "Dosya iznini değiştir",
            "Başka bilgisayara dosya gönder",
            "Bütün işler",
            "Bütün komutlar",
            "Hazır listeler",
            "Kopya kâğıdım",
        ]
    );
    let rows = page.rows();
    assert_eq!(rows[0].note, "9 kısa ders");
    assert_eq!(rows[1].note, "25 komutla alıştırma");
    // Sık işin yanında komutun adı durur ve sayfasını açar.
    assert_eq!(
        (rows[3].note.as_str(), rows[3].note_tone),
        ("find", Tone::Code)
    );
    assert_eq!(rows[3].action, Action::Open(PageId::Command("find".into())));
}

#[test]
fn the_first_page_fits_a_small_window() {
    let mut app = page_app();
    open(&mut app, PageId::Commands);
    let shown = screen(&app, 80, 24);
    for name in names(&app) {
        assert!(shown.contains(&name), "{name} görünmüyor:\n{shown}");
    }
    let more = (1..30).any(|n| shown.contains(&format!("↓ {n}")));
    assert!(!more, "hepsi sığmadı:\n{shown}");
}

#[test]
fn the_home_row_counts_the_commands_of_this_system() {
    let mut app = page_app();
    let all = listed(&mut app).len();
    assert!(all < app.commands_bank.commands.len());
    app.nav.home();
    let note = row_of(&app, "Komut öğren ya da hatırla").note;
    assert_eq!(note, format!("{all} komut, sıfırdan dersler"));
}

#[test]
fn commands_of_another_distribution_are_not_listed() {
    let debian = listed(&mut page_app());
    let fedora = listed(&mut on(System::Fedora));
    let has = |list: &[String], id: &str| list.iter().any(|x| x == id);
    for (id, on_debian, on_fedora) in [
        ("apt", true, false),
        ("dnf", false, true),
        ("ufw", true, false),
        ("firewall-cmd", false, true),
        ("pacman", false, false),
        ("ls", true, true),
        ("winget", false, false),
    ] {
        assert_eq!(has(&debian, id), on_debian, "Debian: {id}");
        assert_eq!(has(&fedora, id), on_fedora, "Fedora: {id}");
    }
}

#[test]
fn every_command_of_a_system_is_in_exactly_one_kind() {
    for system in System::ALL {
        let mut app = on(system);
        let mut found = listed(&mut app);
        let bank = &app.commands_bank.commands;
        let fits = |c: &&crate::commands::CommandEntry| crate::content::commands().fits(c, system);
        let mut expected: Vec<String> = bank.iter().filter(fits).map(|c| c.id.clone()).collect();
        open(&mut app, PageId::AllCommands);
        let count = expected.len().to_string();
        assert!(app.page().subtitle.contains(&count), "{system:?}");
        found.sort();
        expected.sort();
        assert_eq!(found, expected, "{system:?}");
    }
}

#[test]
fn a_new_category_in_a_refreshed_guide_is_not_lost() {
    let mut app = page_app();
    let ls = app.commands_bank.commands.iter_mut().find(|c| c.id == "ls");
    ls.unwrap().category = "yepyeni".into();
    assert!(listed(&mut app).iter().any(|id| id == "ls"));
}

#[test]
fn a_kind_starts_with_what_people_need_most() {
    let mut app = page_app();
    open(&mut app, PageId::CommandKind("filesystem".into()));
    let page = app.page();
    assert_eq!(page.path, "komut/dosya");
    let first: Vec<String> = names(&app).into_iter().take(3).collect();
    assert_eq!(first, ["ls", "cp", "mv"]);
    assert_eq!(page.rows()[0].note, "Klasörün içinde ne var?");
    assert!(page.subtitle.contains(&page.rows().len().to_string()));
}

#[test]
fn an_example_is_copied_with_enter() {
    let mut app = page_app();
    let page = command_page(&mut app, "df");
    let row = page.rows()[0].clone();
    assert_eq!(row.verb, Msg::PageKeyCopy);
    assert_eq!(row.note_tone, Tone::Code);
    assert_eq!(row.action, Action::Copy(vec![row.note.clone()]));
    press(&mut app, KeyCode::Enter);
    assert_eq!(copied(), std::slice::from_ref(&row.note));
    assert!(text_of(&row.detail).starts_with(&row.note));
}

#[test]
fn a_narrow_window_does_not_say_things_twice() {
    let mut app = page_app();
    open(&mut app, PageId::Command("df".into()));
    let shown = screen(&app, 50, 30);
    assert_eq!(shown.matches("df -h").count(), 1, "{shown}");
    open(&mut app, PageId::CommandLists);
    for width in [50, 80] {
        let shown = screen(&app, width, 30);
        let note = "Güncelleme, servis, güvenlik duvarı";
        assert_eq!(shown.matches(note).count(), 1, "{shown}");
    }
}

#[test]
fn a_preview_keeps_no_room_for_names_that_are_not_shown() {
    let mut app = page_app();
    open(&mut app, PageId::CommandLists);
    // Listede daha uzun adlar da var ama önizlemenin boyunun dışında kalırlar.
    let shown = screen(&app, 120, 30);
    let side: Vec<&str> = shown
        .lines()
        .filter_map(|line| Some(line.split_once('│')?.1.trim()))
        .collect();
    assert!(
        side.contains(&"df           Diskte ne kadar yer kaldı?"),
        "{shown}"
    );
}

#[test]
fn the_easiest_example_comes_first() {
    let mut app = page_app();
    let page = command_page(&mut app, "ssh");
    let bank = app.commands_bank.commands.iter();
    let ssh = bank.clone().find(|c| c.id == "ssh").unwrap();
    let level = |command: &str| {
        let example = ssh.examples.iter().find(|e| e.command == command);
        example
            .unwrap()
            .difficulty
            .map_or(1, |level| level.sort_key())
    };
    let examples = page.rows().into_iter().filter_map(|row| match &row.action {
        Action::Copy(lines) => Some(level(&lines[0])),
        _ => None,
    });
    let levels: Vec<u8> = examples.collect();
    assert!(levels.len() > 2);
    assert!(levels.is_sorted(), "{levels:?}");
}

#[test]
fn examples_are_named_in_plain_words() {
    let mut app = page_app();
    let name = |app: &mut App, id: &str, command: &str| {
        let page = command_page(app, id);
        let copies = |row: &&Row| row.action == Action::Copy(vec![command.into()]);
        let row = page.rows().into_iter().find(copies).cloned();
        row.unwrap_or_else(|| panic!("{id}: {command}")).title
    };
    // Bankada "Çıkar gzip", "Oktal" ve "Pod’lar" yazar.
    for (id, command, title) in [
        ("tar", "tar -xzf project.tar.gz", "Arşivi aç"),
        ("chmod", "chmod 600 id_rsa", "Yalnızca ben okuyayım"),
        (
            "watch",
            "watch -n 1 'ss -tulpn | head'",
            "Açık portları izle",
        ),
    ] {
        assert_eq!(name(&mut app, id, command), title);
    }
    open(&mut app, PageId::CommandKind("archives".into()));
    let wide = screen(&app, 120, 32);
    assert!(wide.contains("Arşivi aç"), "{wide}");
    app.state.file.prefs.language = Some("en".into());
    assert_eq!(
        name(&mut app, "tar", "tar -xzf project.tar.gz"),
        "Open the archive"
    );
}

/// Komutun sayfasından kopyalanabilen satırlar.
fn to_copy(app: &mut App, id: &str) -> Vec<String> {
    let page = command_page(app, id);
    let copies = page.rows().into_iter().filter_map(|row| match &row.action {
        Action::Copy(lines) => Some(lines[0].clone()),
        _ => None,
    });
    copies.collect()
}

#[test]
fn an_example_of_another_distribution_is_not_offered() {
    // Bankadaki örnek yalnızca `sudo pacman -Syu` ve `sudo -l`.
    for (system, update) in [
        (System::Debian, "sudo apt update"),
        (System::Fedora, "sudo dnf upgrade"),
        (System::Arch, "sudo pacman -Syu"),
    ] {
        assert_eq!(to_copy(&mut on(system), "sudo"), [update, "sudo -l"]);
    }
}

#[test]
fn the_firewall_pages_open_and_close_a_port() {
    let has = |app: &mut App, id: &str, command: &str| {
        let page = command_page(app, id);
        let found = page.rows().iter().any(|row| row.note == command);
        assert!(found, "{id}: {command}");
    };
    let mut app = page_app();
    has(&mut app, "ufw", "sudo ufw allow OpenSSH");
    has(&mut app, "ufw", "sudo ufw enable");
    let mut app = on(System::Fedora);
    let open_web = "sudo firewall-cmd --permanent --add-service=http";
    has(&mut app, "firewall-cmd", open_web);
}

#[test]
fn a_dangerous_command_says_so() {
    let mut app = page_app();
    let warnings = |page: &Page| {
        let warns = |block: &&Block| {
            matches!(
                block,
                Block::Fact {
                    mark: Some(Mark::Warn),
                    tone: Tone::Warn,
                    ..
                }
            )
        };
        page.text.iter().filter(warns).count()
    };
    assert_eq!(warnings(&command_page(&mut app, "ls")), 0);
    let page = command_page(&mut app, "dd");
    assert_eq!(warnings(&page), 1);
    assert!(text_of(&page.text).contains("Geri alınamaz"), "{page:?}");
    let page = command_page(&mut app, "kill");
    assert_eq!(warnings(&page), 1);
}

#[test]
fn a_command_page_explains_and_leads_on() {
    let mut app = page_app();
    let page = command_page(&mut app, "ls");
    assert_eq!(page.path, "komut/ls");
    assert_eq!(page.title, "ls");
    assert_eq!(page.subtitle, "Klasörün içinde ne var?");
    let titles = names(&app);
    for title in [
        "Güvenli klasörde dene",
        "Ayrıntılı anlatım",
        "Kopya kâğıdıma ekle",
    ] {
        assert!(titles.iter().any(|t| t == title), "{title}: {titles:?}");
    }
    assert!(titles.iter().any(|t| t.starts_with("Benzer komut: ")));
}

#[test]
fn a_similar_command_works_on_this_system() {
    let mut debian = page_app();
    let mut fedora = on(System::Fedora);
    for app in [&mut debian, &mut fedora] {
        for id in listed(app) {
            let system = app.system();
            for row in command_page(app, &id).rows() {
                if let Action::Open(PageId::Command(other)) = &row.action {
                    let mut bank = app.commands_bank.commands.iter();
                    let other = bank.find(|c| &c.id == other).unwrap();
                    assert!(crate::content::commands().fits(other, system), "{id}");
                }
            }
        }
    }
}

#[test]
fn every_command_has_an_example_to_copy() {
    for system in System::ALL {
        let mut app = on(system);
        for id in listed(&mut app) {
            let page = command_page(&mut app, &id);
            let copies = |row: &&Row| matches!(row.action, Action::Copy(_));
            assert!(
                page.rows().into_iter().any(|r| copies(&r)),
                "{id} {system:?}"
            );
        }
    }
}

#[test]
fn the_long_version_lists_the_options() {
    let mut app = page_app();
    command_page(&mut app, "ls");
    app.run_action(row_of(&app, "Ayrıntılı anlatım").action);
    let page = app.page();
    assert!(page.reading);
    let text = text_of(&page.text);
    assert!(text.contains("Seçenekler"), "{text}");
    assert!(text.contains("--all"), "{text}");
    assert!(!text.contains('`'), "{text}");
}

#[test]
fn a_command_that_is_not_here_can_be_installed() {
    let mut app = page_app();
    let here = app.world.find;
    app.world.find = |_| None;
    // Mağazada olan program oradan kurulur.
    let row = command_page(&mut app, "htop").rows()[0].clone();
    assert_eq!(
        (row.title.as_str(), row.note.as_str()),
        ("Kur", "bu makinede yok")
    );
    assert_eq!(row.action, Action::Open(PageId::App("htop".into())));
    // Mağazada olmayanın kurma komutu kopyalanır.
    let row = command_page(&mut app, "traceroute").rows()[0].clone();
    assert_eq!(row.title, "Kurma komutunu kopyala");
    let line = "sudo apt install traceroute".to_string();
    assert_eq!(row.action, Action::Copy(vec![line]));

    let missing = |page: Page| page.rows().iter().any(|row| row.note == "bu makinede yok");
    assert!(missing(command_page(&mut app, "htop")));
    assert!(
        !missing(command_page(&mut app, "cd")),
        "kabuğun kendi komutu"
    );
    app.world.find = here;
    assert!(!missing(command_page(&mut app, "htop")));
    // Başka bir sisteme bakarken bu makinede olup olmadığı önemsizdir.
    let mut app = viewing(System::Fedora);
    app.world.find = |_| None;
    assert!(!missing(command_page(&mut app, "htop")));
}

#[test]
fn root_without_sudo_gets_commands_that_run() {
    // Parola verilen root ile kurulan Debian'da sudo yoktur.
    let mut app = page_app();
    app.install_host.root = true;
    app.install_host.sudo = false;
    open(&mut app, PageId::Job("update-system".into()));
    let row = app.page().rows()[0].clone();
    assert_eq!(row.title, "apt update && apt upgrade");
    assert_eq!(row.action, Action::Copy(vec![row.title.clone()]));
    app.install_host.sudo = true;
    assert_eq!(
        app.page().rows()[0].title,
        "sudo apt update && sudo apt upgrade"
    );
    // Başka bir sistemin komutu olduğu gibi durur.
    app.install_host.sudo = false;
    app.nav.viewing = Some(System::Fedora);
    assert_eq!(app.page().rows()[0].title, "sudo dnf upgrade");
}

#[test]
fn sudo_stays_where_the_command_means_nothing_without_it() {
    let mut app = page_app();
    app.install_host.root = true;
    app.install_host.sudo = false;
    // sudo'yu anlatan sayfa onu örneklerinden çıkarmaz.
    let examples = ["sudo apt update", "sudo -l"];
    assert!(to_copy(&mut app, "sudo").ends_with(&examples.map(String::from)));
    let mut bank = app.commands_bank.commands.iter();
    let kind = bank.find(|c| c.id == "sudo").unwrap().category.clone();
    open(&mut app, PageId::CommandKind(kind));
    let row = row_of(&app, "sudo");
    assert_eq!(row.detail[0], Block::Command("sudo apt update".into()));

    // Başka bir kullanıcı adına çalışan komut da "-u postgres" olmaz.
    let ls = app.commands_bank.commands.iter_mut().find(|c| c.id == "ls");
    ls.unwrap().examples[0].command = "sudo -u postgres ls && sudo ls".into();
    let shown = to_copy(&mut app, "ls");
    assert!(
        shown.contains(&"sudo -u postgres ls && ls".to_string()),
        "{shown:?}"
    );
}

#[test]
fn nine_lessons_are_read_in_order() {
    let mut app = page_app();
    open(&mut app, PageId::Lessons);
    let page = app.page();
    assert_eq!(page.path, "komut/ders");
    assert!(page.numbered);
    let rows = page.rows();
    // Sonraki ikisi denetimli alıştırmalar.
    assert_eq!(rows.len(), 9 + 2);
    assert_eq!(rows[0].mark, Some(Mark::Number(1)));
    assert_eq!(rows[0].title, "Terminal temelleri");
    assert_eq!(rows[0].note, "Komut nedir, nasıl yazılır?");

    // Bir dersin sonundaki satır sıradakini açar.
    press(&mut app, KeyCode::Enter);
    let mut seen = Vec::new();
    loop {
        let page = app.page();
        assert!(page.reading);
        seen.push(page.progress.unwrap());
        let next = page.rows()[0].clone();
        match next.action {
            Action::Open(PageId::Lesson(_)) => app.run_action(next.action),
            _ => break,
        }
    }
    let expected: Vec<(usize, usize)> = (1..=9).map(|i| (i, 9)).collect();
    assert_eq!(seen, expected);
}

#[test]
fn a_lesson_can_be_tried_and_read_deeper() {
    let mut app = page_app();
    open(&mut app, PageId::Lesson("permissions".into()));
    let page = app.page();
    assert_eq!(page.path, "komut/ders");
    let text = text_of(&page.text);
    assert!(text.starts_with("Kim neyi açabilir?"), "{text}");
    assert!(text.contains("chmod 600"), "{text}");
    assert!(!text.contains('`'), "{text}");
    let actions: Vec<Action> = rows(&app).into_iter().map(|row| row.action).collect();
    assert!(actions.contains(&Action::Practice("chmod".into())));
    assert!(actions.contains(&Action::Open(PageId::Topic("permissions".into()))));
}

#[test]
fn lessons_of_another_system_have_no_practice_here() {
    let mut app = viewing(System::Fedora);
    open(&mut app, PageId::Lesson("package-managers".into()));
    assert!(text_of(&app.page().text).contains("sudo dnf install htop"));
    open(&mut app, PageId::Lesson("permissions".into()));
    let practice = |row: &Row| matches!(row.action, Action::Practice(_));
    assert!(!rows(&app).iter().any(practice));
    open(&mut app, PageId::Commands);
    assert!(!names(&app).iter().any(|n| n == "Güvenli klasörde dene"));
}

#[test]
fn windows_lessons_teach_powershell() {
    let mut app = on(System::Windows);
    open(&mut app, PageId::Commands);
    let row = row_of(&app, "Derslere baştan başla");
    assert_eq!(row.note, "9 kısa ders");
    app.run_action(row.action);
    let listed = rows(&app);
    assert_eq!(listed.len(), 9);
    assert_eq!(listed[0].title, "Terminal temelleri");
    assert_eq!(listed[1].title, "Windows klasörleri");

    for (i, row) in listed.iter().enumerate() {
        app.run_action(row.action.clone());
        assert_eq!(app.page().progress, Some((i + 1, 9)));
        // Bankadaki uzun konu Linux'u anlatır; sıradaki ders yeter.
        let next: Vec<String> = names(&app);
        match listed.get(i + 1) {
            Some(after) => assert_eq!(next, [format!("Sıradaki ders: {}", after.title)]),
            None => assert!(next.is_empty(), "{next:?}"),
        }
    }
    app.run_action(listed[0].action.clone());
    let text = text_of(&app.page().text);
    assert!(text.contains("PS C:\\Users"), "{text}");
}

/// `$` Linux ve macOS'un istemidir; Windows'ta satır `>` ile biter.
#[test]
fn a_command_stands_after_the_prompt_of_its_system() {
    for (system, lesson, shown) in [
        (System::Windows, "windows-folders", "> cd .."),
        (System::Debian, "linux-directory-structure", "$ cd .."),
        (System::MacOs, "linux-directory-structure", "$ cd .."),
    ] {
        let mut app = viewing(system);
        open(&mut app, PageId::Lesson(lesson.into()));
        let screen = screen(&app, 100, 72);
        assert!(screen.contains(shown), "{system:?}: {screen}");
    }
}

#[test]
fn a_long_text_scrolls_with_the_page_keys() {
    let mut app = page_app();
    open(&mut app, PageId::Lesson("terminal-basics".into()));
    let top = screen(&app, 80, 24);
    assert!(top.contains("Komut nedir, nasıl yazılır?"));
    assert!(app.nav.scroll_max.get() > 0);
    press(&mut app, KeyCode::PageDown);
    assert!(!screen(&app, 80, 24).contains("Komut nedir, nasıl yazılır?"));
    // Sıradaki dersin satırı metnin uzunluğundan etkilenmez.
    assert!(screen(&app, 80, 24).contains("Sıradaki ders: Linux klasörleri"));
}

#[test]
fn topics_are_grouped_and_none_is_lost() {
    for system in System::ALL {
        let mut app = on(system);
        open(&mut app, PageId::Topics);
        let shown: Vec<Row> = rows(&app);
        let here = |c: &&crate::commands::ConceptEntry| {
            c.platforms.iter().any(|os| os == system.bank_os())
        };
        let expected = app.commands_bank.concepts.iter().filter(here).count();
        assert_eq!(shown.len(), expected, "{system:?}");
    }
    let mut app = page_app();
    app.commands_bank.concepts[0].id = "yepyeni".into();
    open(&mut app, PageId::Topics);
    let count = app.commands_bank.concepts.len();
    let last = rows(&app).pop().unwrap();
    assert_eq!(rows(&app).len(), count);
    assert_eq!(last.action, Action::Open(PageId::Topic("yepyeni".into())));
}

#[test]
fn a_topic_page_is_clean_text() {
    for language in ["tr", "en"] {
        let mut app = page_app();
        app.state.file.prefs.language = Some(language.into());
        open(&mut app, PageId::Topics);
        for row in rows(&app) {
            app.run_action(row.action);
            let page = app.page();
            let text = text_of(&page.text);
            assert!(text.lines().count() > 5, "{}: {text}", row.title);
            for bad in [
                ".md", "`", "**", "##", "|--", "banka", "Nova", "draft", "verified", "curated",
            ] {
                assert!(
                    !text.contains(bad),
                    "{} ({language}) {bad}: {text}",
                    row.title
                );
            }
            let gaps = |pair: &[Block]| pair[0] == Block::Gap && pair[1] == Block::Gap;
            assert!(
                !page.text.windows(2).any(gaps),
                "{}: iki boş satır",
                row.title
            );
            app.nav.back();
        }
    }
}

#[test]
fn a_topic_leads_to_its_examples_and_commands() {
    let mut app = page_app();
    open(&mut app, PageId::Topic("permissions".into()));
    let page = app.page();
    assert_eq!(page.path, "komut/konu");
    let row = page.rows()[0].clone();
    assert_eq!(row.title, "Örnekler ve komutlar");
    app.run_action(row.action);
    let actions: Vec<Action> = rows(&app).into_iter().map(|row| row.action).collect();
    assert!(actions.iter().any(|a| matches!(a, Action::Copy(_))));
    assert!(actions.contains(&Action::Open(PageId::Command("chmod".into()))));
}

#[test]
fn every_command_with_an_exercise_is_listed() {
    let mut app = page_app();
    open(&mut app, PageId::Practice);
    assert_eq!(app.page().path, "komut/dene");
    assert_eq!(rows(&app).len(), 25);
}

#[test]
fn jobs_show_the_command_of_this_system() {
    for (system, updates, wall) in [
        (System::Debian, "apt", "ufw"),
        (System::Fedora, "dnf", "firewall-cmd"),
    ] {
        let mut app = on(system);
        open(&mut app, PageId::Jobs);
        assert_eq!(app.page().path, "komut/iş");
        assert_eq!(app.page().title, "Ne yapmak istiyorsun?");
        let note = |name: &str| row_of(&app, name).note;
        assert!(note("Sistemi güncelle").contains(updates), "{system:?}");
        assert!(
            note("Güvenlik duvarı açık mı?").contains(wall),
            "{system:?}"
        );
        for row in rows(&app) {
            assert!(!row.note.is_empty(), "{}", row.title);
            assert_eq!(row.note_tone, Tone::Code);
        }
    }
}

#[test]
fn a_job_copies_its_own_command() {
    let mut app = page_app();
    open(&mut app, PageId::Jobs);
    for row in rows(&app) {
        app.run_action(row.action.clone());
        let page = app.page();
        assert_eq!(page.title, row.title);
        let first = page.rows()[0].clone();
        assert_eq!(
            first.action,
            Action::Copy(vec![row.note.clone()]),
            "{}",
            row.title
        );
        assert!(!first.detail.is_empty(), "{}", row.title);
        // Komutların kendi sayfası da buradan açılır.
        let opens = |row: &&Row| matches!(row.action, Action::Open(PageId::Command(_)));
        assert!(page.rows().into_iter().any(|r| opens(&r)), "{}", row.title);
        app.nav.back();
    }
}

#[test]
fn a_job_starts_with_what_its_name_says() {
    let mut app = page_app();
    open(&mut app, PageId::Jobs);
    let command = |app: &App, name: &str| row_of(app, name).note;
    assert!(command(&app, "Hangi klasör yer kaplıyor?").starts_with("du -sh"));
    assert!(command(&app, "GitHub’dan proje indir").starts_with("git clone"));
    // Bankada bu örnekte bir başkasının açıklaması durur.
    let disk = text_of(&row_of(&app, "Hangi klasör yer kaplıyor?").detail);
    assert!(disk.contains("en büyüğü en altta"), "{disk}");
    let mut arch = on(System::Arch);
    open(&mut arch, PageId::Jobs);
    assert_eq!(command(&arch, "Program kur"), "sudo pacman -S package-name");
    // Kurulu olan araç başta gelir: ufw yoksa nft.
    app.world.find = |name| (name == "nft").then(|| "/usr/sbin/nft".into());
    assert_eq!(
        command(&app, "Güvenlik duvarı açık mı?"),
        "sudo nft list ruleset"
    );
}

#[test]
fn ready_lists_belong_to_the_system() {
    let lists = |system| {
        let mut app = on(system);
        open(&mut app, PageId::CommandLists);
        rows(&app)
    };
    let debian = lists(System::Debian);
    assert_eq!(debian[0].title, "Debian ve Ubuntu sunucu");
    let has = |rows: &[Row], title: &str| rows.iter().any(|row| row.title == title);
    assert!(has(&debian, "Docker sunucusu"));
    assert!(!has(&debian, "Fedora sunucu"));
    assert!(!has(&debian, "Arch sunucu"));
    assert!(!has(&debian, "Windows yönetimi"));
    assert_eq!(lists(System::Fedora)[0].title, "Fedora sunucu");
    assert_eq!(lists(System::Windows)[0].title, "Windows yönetimi");

    let mut app = page_app();
    open(&mut app, PageId::CommandLists);
    press(&mut app, KeyCode::Enter);
    let page = app.page();
    assert_eq!(page.title, "Debian ve Ubuntu sunucu");
    assert_eq!(Some(page.rows().len()), debian[0].count);

    let mut app = on(System::MacOs);
    open(&mut app, PageId::Commands);
    assert!(
        !names(&app).iter().any(|n| n == "Hazır listeler"),
        "boş liste"
    );
}

#[test]
fn the_cheat_sheet_row_changes_with_its_state() {
    let mut app = page_app();
    command_page(&mut app, "tar");
    let add = row_of(&app, "Kopya kâğıdıma ekle");
    app.run_action(add.action);
    assert_eq!(app.status_message, "tar kopya kâğıdına eklendi.");
    assert!(app.in_cheat_sheet("tar"));
    let remove = row_of(&app, "Kopya kâğıdımdan çıkar");
    app.run_action(remove.action);
    assert!(!app.in_cheat_sheet("tar"));
    row_of(&app, "Kopya kâğıdıma ekle");
}

#[test]
fn the_cheat_sheet_is_saved_to_a_file() {
    let mut app = page_app();
    let home = std::env::temp_dir().join(format!("nova-kopya-{}", std::process::id()));
    std::fs::create_dir_all(&home).unwrap();
    app.home_dir = home.clone();
    open(&mut app, PageId::CheatSheet);
    let empty = app.page();
    assert_eq!(empty.path, "komut/kopya");
    assert!(text_of(&empty.text).contains("Kopya kâğıdıma ekle"));
    assert_eq!(
        empty.rows().len(),
        1,
        "yalnızca bütün komutlara giden satır"
    );

    app.run_action(Action::ToggleSheet("tar".into()));
    app.run_action(Action::ToggleSheet("ls".into()));
    assert_eq!(names(&app)[2..], ["tar", "ls"]);
    for (row, file) in [
        ("PDF olarak kaydet", "nova-kopya-kagidi.pdf"),
        ("Yazı olarak kaydet", "nova-kopya-kagidi.md"),
    ] {
        app.run_action(row_of(&app, row).action);
        assert!(home.join(file).is_file(), "{file}");
        let shown = std::path::Path::new("~").join(file).display().to_string();
        assert_eq!(app.status_message, format!("Kaydedildi: {shown}"));
    }

    std::fs::remove_dir_all(&home).unwrap();
    app.run_action(row_of(&app, "PDF olarak kaydet").action);
    assert!(
        app.status_message.contains("yazılamadı"),
        "{}",
        app.status_message
    );
}

#[test]
fn another_system_is_one_row_away() {
    let mut app = page_app();
    open(&mut app, PageId::AllCommands);
    let row = row_of(&app, "Başka bir sistemin komutları");
    assert_eq!(row.action, Action::Open(PageId::System));

    let mut app = viewing(System::Windows);
    open(&mut app, PageId::Commands);
    let titles = names(&app);
    assert!(!titles.iter().any(|t| t == "Güvenli klasörde dene"));
    let page = command_page(&mut app, "get-process");
    let first = page.rows()[0].clone();
    assert!(matches!(first.action, Action::Copy(_)));
}

#[test]
fn a_program_is_opened_or_explained_from_its_app_page() {
    let mut app = page_app();
    install(&mut app, &["htop"]);
    open(&mut app, PageId::App("htop".into()));
    let guide = row_of(&app, "Nasıl kullanılır?");
    assert_eq!(guide.action, Action::Open(PageId::Command("htop".into())));
    app.run_action(guide.action);
    assert_eq!(app.page().title, "htop");
}

#[test]
fn every_command_page_draws_at_every_size() {
    let mut app = page_app();
    for page in [
        PageId::Commands,
        PageId::Lessons,
        PageId::Lesson("linux-directory-structure".into()),
        PageId::Practice,
        PageId::Topics,
        PageId::Topic("package-managers-comparison".into()),
        PageId::TopicExamples("permissions".into()),
        PageId::Jobs,
        PageId::Job("check-open-ports".into()),
        PageId::AllCommands,
        PageId::CommandKind("network".into()),
        PageId::CommandLists,
        PageId::CommandList("homelab".into()),
        PageId::Command("find".into()),
        PageId::CommandDetail("find".into()),
        PageId::CheatSheet,
    ] {
        open(&mut app, page.clone());
        assert!(
            !app.page().title.is_empty() || !app.page().text.is_empty(),
            "{page:?}"
        );
        assert!(!app.page().path.is_empty(), "{page:?}");
        for (width, height) in [(1, 1), (20, 6), (44, 20), (80, 24), (120, 32), (200, 60)] {
            app.terminal_size = Some((width, height));
            screen(&app, width, height);
        }
    }
}

#[test]
fn a_command_that_left_the_guide_does_not_crash() {
    let mut app = page_app();
    for page in [
        PageId::Command("yok".into()),
        PageId::CommandDetail("yok".into()),
        PageId::CommandKind("yok".into()),
        PageId::CommandList("yok".into()),
        PageId::Lesson("yok".into()),
        PageId::Topic("yok".into()),
        PageId::TopicExamples("yok".into()),
        PageId::Job("yok".into()),
    ] {
        open(&mut app, page);
        screen(&app, 80, 24);
        press(&mut app, KeyCode::Enter);
    }
    app.run_action(Action::Practice("yok".into()));
    assert!(!app.modal.is_open());
}

#[test]
fn an_example_shows_what_you_will_see() {
    let mut app = page_app();
    let page = command_page(&mut app, "df");
    let detail = text_of(&page.rows()[0].detail);
    assert!(
        detail.contains("Şuna benzer bir çıktı görürsün:"),
        "{detail}"
    );
    assert!(detail.contains("/dev/"), "{detail}");
}

#[test]
fn no_room_is_kept_for_an_explanation_that_nobody_needs() {
    let mut app = page_app();
    command_page(&mut app, "tar");
    app.terminal_size = Some((100, 26));
    let tar = screen(&app, 100, 26);
    assert!(tar.contains("Kopya kâğıdıma ekle"), "{tar}");
    // Örnek çıktısı olan sayfada yer ayrılır; liste seçimle oynamaz.
    command_page(&mut app, "df");
    let titles: Vec<String> = app.page().rows().iter().map(|r| r.title.clone()).collect();
    let shown = |app: &App| -> Vec<String> {
        let text = screen(app, 100, 26);
        let seen = |title: &&String| text.contains(&format!(" {title} "));
        titles.iter().filter(seen).cloned().collect()
    };
    let first = shown(&app);
    press(&mut app, KeyCode::Down);
    assert_eq!(shown(&app), first);
}

#[test]
fn no_command_page_shows_markup() {
    for language in ["tr", "en"] {
        let mut app = page_app();
        app.state.file.prefs.language = Some(language.into());
        for id in listed(&mut app) {
            let page = command_page(&mut app, &id);
            let mut text = format!("{}\n{}", page.subtitle, text_of(&page.text));
            for row in page.rows() {
                text += &format!("\n{}", row.title);
            }
            open(&mut app, PageId::CommandDetail(id.clone()));
            let blocks = app.page().text;
            // Komutun kendisinde ters tırnak olabilir, anlatımda olmaz.
            text += &text_of(&blocks);
            for bad in ["**", "##", "banka", "Nova-Commands", "draft"] {
                assert!(!text.contains(bad), "{id} ({language}) {bad}: {text}");
            }
        }
    }
}

#[test]
fn a_wide_window_shows_the_examples_beside_the_command() {
    let mut app = page_app();
    app.terminal_size = Some((120, 32));
    open(&mut app, PageId::CommandKind("disks".into()));
    let shown = screen(&app, 120, 32);
    assert!(shown.contains("$ df -h"), "{shown}");
    assert!(shown.contains("Güvenli, yalnızca gösterir"), "{shown}");
}

#[test]
fn a_system_without_topics_has_no_empty_row() {
    let mut app = page_app();
    app.commands_bank.concepts.clear();
    app.nav.viewing = Some(System::Windows);
    open(&mut app, PageId::Commands);
    assert_eq!(names(&app)[0], "Derslere baştan başla");
    assert!(!rows(&app).iter().any(|row| row.note.starts_with("0 ")));
}

/// `nova pick`: kopyalanacak komut kabuğun satırı için alınır, çalışmaz.
#[test]
fn a_command_is_picked_for_the_shell() {
    let mut app = page_app();
    app.copier = |_| panic!("panoya yazılmaz");
    app.pick_a_command();
    assert_eq!(app.nav.current(), &PageId::Commands);
    for letter in "tar".chars() {
        press(&mut app, KeyCode::Char(letter));
    }
    // Uygulamalar değil, komutlar başta.
    let first = app.page().rows()[0].action.clone();
    assert_eq!(first, Action::Open(PageId::Command("tar".into())));
    press(&mut app, KeyCode::Enter);
    let page = app.page();
    let rows = page.rows();
    let Action::Copy(lines) = &rows[0].action else {
        panic!("{:?}", rows[0].action);
    };
    assert_eq!(app.verb_of(rows[0]), app.say(Msg::PageKeyPut));
    let wanted = lines.join("\n");
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.picked, Some(Some(wanted)));
    assert!(!app.running);
}

#[test]
fn leaving_without_picking_gives_nothing() {
    let mut app = page_app();
    app.pick_a_command();
    press(&mut app, KeyCode::Char('t'));
    press(&mut app, KeyCode::Esc);
    assert!(app.running);
    press(&mut app, KeyCode::Esc);
    assert!(!app.running);
    assert_eq!(app.picked, Some(None));
}
