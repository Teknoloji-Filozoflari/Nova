//! Yedi dilde sayfalar, uyarılar ve hatalar.

use super::page_apps::{install, names, row_of};
use super::page_nova::{add_tool, release};
use super::page_setup::{finish, fresh, person, server_app, start};
use super::page_setup_root::no_sudo;
use super::pages::page_app;
use super::*;
use crate::app::fetch::NovaCheck;
use crate::app::pages::{Action, Block, PageId, Setting};
use crate::app::work::Goal;
use crate::config::state::StateWarning;
use crate::content;
use crate::content::settings::Ask;
use crate::desktop::{Program, Source};
use crate::i18n::Language;
use crate::machine::Role;
use crate::settings::seen::{Clock, Daemon, Door, Hardened, Person, Trim, Updates, Wall};
use crate::settings::Seen;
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
                | Block::Sweep(_)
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
    // Pencereli uygulamaların sayfaları da gezilsin.
    app.machine.role = Role::Desktop;
    app.world.desktop = Arc::new(|_, _| {
        let program = |source, package: &str, app: Option<&str>| Program {
            name: package.into(),
            source,
            package: package.into(),
            app: app.map(String::from),
        };
        vec![
            program(Source::Apt, "vlc", Some("vlc")),
            program(Source::Flatpak, "org.videolan.VLC", Some("vlc")),
            program(Source::Apt, "simple-scan", None),
        ]
    });
    app.world.startup = Arc::new(|_, _| super::page_startup::computer());
    app.look_at_startup();
    super::page_startup::settle(app);
    app.look_for_programs();
    while app.looking_for_programs() {
        app.poll_programs();
        std::thread::sleep(Duration::from_millis(1));
    }
}

/// Yalnızca Türkçede (ve ona yakın dillerde) bulunan harfler. Bizim
/// uygulamaların adları her dilde aynıdır.
fn turkish(text: &str) -> bool {
    let own = ["İzlek", "SQL Atlası", "Teknoloji Filozofları"];
    let text = own
        .iter()
        .fold(text.to_string(), |text, name| text.replace(name, ""));
    text.contains(['ğ', 'Ğ', 'ş', 'Ş', 'ı', 'İ'])
}

fn lines(app: &App, width: u16, height: u16) -> Vec<String> {
    let screen: Vec<char> = screen(app, width, height).chars().collect();
    let lines = screen.chunks(width.into());
    lines.map(|line| line.iter().collect()).collect()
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

/// Yolunda giden, eksiği ve hatası olan sunucular.
fn machines() -> [Seen; 3] {
    let names = |names: &[&str]| {
        names
            .iter()
            .map(|name| name.to_string())
            .collect::<Vec<_>>()
    };
    let mut good = fresh();
    good.updates = Some(Updates::default());
    good.ssh.password = Some(false);
    good.wall = Some(Wall::Ufw);
    good.doors = vec![Door {
        port: 443,
        udp: false,
    }];
    good.auto_update = Some(true);
    good.fail2ban = Some(Daemon::Running);
    good.hardened = Some(Hardened::Yes);
    good.zone = Some("Europe/Istanbul".into());
    good.clock = Some(Clock::Synced);
    good.failed = Some(Vec::new());
    good.disk = Some(31);
    good.unused = Some(Vec::new());
    good.sizes.insert("package-cache", 0);
    good.sizes.insert("old-logs", 0);
    good.trim = Some(Trim::On);
    good.monitor = Some("btop");
    good.flathub = true;
    good.dns = Some(names(&["1.1.1.1", "9.9.9.9"]));
    let mut bad = fresh();
    bad.people.push(Person {
        admin: false,
        keys: None,
        ..person("misafir")
    });
    bad.rulers = names(&["toor"]);
    bad.root_keys = names(&["ssh-ed25519 AAAAkok ev"]);
    bad.people[0].keys = Some(0);
    bad.reboot = true;
    bad.doors = good.doors.clone();
    bad.auto_update = Some(false);
    bad.fail2ban = Some(Daemon::Running);
    bad.guarded = Some(vec![(80, 80)]);
    bad.hardened = Some(Hardened::Partly);
    bad.zone = Some("UTC".into());
    bad.name = Some("localhost".into());
    bad.clock = Some(Clock::ByHand);
    bad.failed = Some(names(&["nginx.service"]));
    bad.disk = Some(97);
    bad.unused = Some((0..20).map(|n| format!("libeski{n}")).collect());
    bad.sizes.insert("package-cache", 3 << 30);
    bad.sizes.insert("old-logs", 2 << 30);
    bad.trim = Some(Trim::Off);
    bad.docker = true;
    bad.web = vec!["nginx"];
    bad.dns = Some(Vec::new());
    // sudo'su olmayan makine; yarısına daha bakılmadı.
    let mut bare = no_sudo();
    bare.whole = false;
    [good, bad, bare]
}

/// Sunucuyu ve bilgisayarı anlatan her sayfayı bu dilde gösterir. İşler
/// bitmiş ve bitememiş hâlleriyle de açılır.
fn around_the_machine(language: &str, mut look: impl FnMut(&App, &str)) {
    for (at, seen) in machines().into_iter().enumerate() {
        // Bilgisayarın farkı listelerindedir; bir makinede görülür.
        let roles = [Role::Server, Role::Desktop];
        for role in roles.into_iter().take(2 - at.min(1)) {
            let (mut app, server) = server_app(seen.clone());
            app.state.file.prefs.language = Some(language.into());
            app.machine.role = role;
            let mut pages = vec![PageId::Home, PageId::Setup, PageId::Checks, PageId::Repairs];
            pages.push(PageId::Settings);
            for folder in &content::settings().folders {
                pages.push(PageId::SettingKind(folder.id.clone()));
            }
            for page in pages {
                app.nav.home();
                app.run_action(Action::Open(page.clone()));
                look(&app, &format!("{at} {role:?} {page:?}"));
            }
            for task in content::settings().tasks() {
                app.nav.home();
                app.run_action(Action::Open(PageId::Setting(task.id.clone())));
                look(&app, &format!("{at} {role:?} {}", task.id));
                if let Some(ask) = task.ask {
                    app.run_action(Action::Open(PageId::Answer(task.id.clone())));
                    look(&app, &format!("{at} {role:?} {} sorusu", task.id));
                    let answer = match ask {
                        Ask::User => "deniz",
                        Ask::Person => "misafir",
                        Ask::Zone => "Asia/Baku",
                        Ask::Name => "ev",
                        Ask::Port => "8080/tcp",
                        Ask::Service => "nginx.service",
                        Ask::Place => "/mnt/yedek",
                        Ask::Away => "yedek@203.0.113.7:2222",
                        Ask::Dns => "Quad9",
                        Ask::Site => "ornek.com 3000",
                        Ask::Host => "203.0.113.7",
                        Ask::Device => "tablet",
                        Ask::Phone => "nova-0123456789abcdef",
                        Ask::Key => "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIGFh ev",
                    };
                    app.run_action(Action::Answer {
                        task: task.id.clone(),
                        value: answer.into(),
                    });
                    look(&app, &format!("{at} {role:?} {} yanıtlı", task.id));
                }
                for fail in ["", " "] {
                    server.lock().unwrap().fail = fail;
                    let goal = match task.looks_only() {
                        true => Goal::Look,
                        false => Goal::Apply,
                    };
                    app.run_action(start(goal, &task.id));
                    if app.work.is_some() {
                        finish(&mut app);
                        let how = if fail.is_empty() { "bitti" } else { "olmadı" };
                        look(&app, &format!("{at} {role:?} {} {how}", task.id));
                    }
                    app.run_action(Action::List);
                }
            }
        }
    }
}

#[test]
fn an_english_reader_meets_no_turkish_on_the_machines_pages() {
    let mut left = HashSet::new();
    let mut pages = 0;
    around_the_machine("en", |app, at| {
        pages += 1;
        // Komutların çıktısı ve servisin kendi adı makinenin dilindedir.
        let own = |text: &str| text.contains("çıktı: ") || text == "Zamanlanmış işler";
        let words = words(app)
            .into_iter()
            .filter(|text| turkish(text) && !own(text));
        left.extend(words.map(|text| format!("{at}: {text}")));
    });
    assert!(pages > 400, "yalnızca {pages} sayfa gezildi");
    let left: Vec<String> = left.into_iter().take(40).collect();
    assert!(left.is_empty(), "{}", left.join("\n"));
}

/// Kesilen ad ve başlık, o dilde satıra sığmıyor demektir.
#[test]
fn the_machines_pages_fit_in_every_language() {
    let mut cut = HashSet::new();
    for language in Language::all() {
        around_the_machine(language.id(), |app, at| {
            let page = app.page();
            for (width, height) in [(80, 24), (44, 34)] {
                let screen = lines(app, width, height);
                let whole = |text: &str| screen.iter().any(|line| line.contains(text));
                let mut names = vec![&page.title];
                names.extend(page.rows().iter().map(|row| &row.title));
                let shown = |name: &str| {
                    let start: String = name.chars().take(6).collect();
                    screen
                        .iter()
                        .any(|line| line.contains(&start) && line.contains('…'))
                };
                for name in names {
                    if !whole(name) && shown(name) {
                        cut.insert(format!("{} {width}: {name} ({at})", language.id()));
                    }
                }
            }
        });
    }
    let mut cut: Vec<String> = cut.into_iter().collect();
    cut.sort();
    assert!(cut.is_empty(), "{} yazı:\n{}", cut.len(), cut.join("\n"));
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

    app.world.other_nova = || Some("/usr/bin/nova".into());
    let notes = app.starting_notes(None);
    assert!(notes[0].contains("/usr/bin/nova"), "{notes:?}");
    app.world.other_nova = || None;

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
