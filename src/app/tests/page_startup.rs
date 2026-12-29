//! Açılışta başlayanlar: gör, aç, kapat.

use super::page_apps::{names, row_of};
use super::page_work::finish;
use super::pages::{page_app, press, type_text, wait};
use super::*;
use crate::app::pages::{Action, Block, Item, PageId, Tone};
use crate::app::work::{Problem, Step};
use crate::i18n::Msg;
use crate::machine::{Role, System};
use crate::startup::{Starter, Startup, State, Switch};
use crossterm::event::KeyCode;
use std::sync::Mutex;

type Shared<T> = Arc<Mutex<T>>;

fn program(name: &str, on: bool) -> Starter {
    Starter {
        id: format!("desktop:{}", name.to_lowercase()),
        name: name.into(),
        on,
        state: None,
        about: format!("/usr/bin/{}", name.to_lowercase()),
        switch: Switch::Desktop {
            path: format!("/home/ayse/.config/autostart/{name}.desktop"),
            from: None,
        },
    }
}

fn service(name: &str, on: bool, state: State) -> Starter {
    let unit = format!("{name}.service");
    Starter {
        id: format!("service:{name}"),
        name: name.into(),
        on,
        state: Some(state),
        about: "web sunucusu".into(),
        switch: Switch::Units {
            on: vec![unit.clone()],
            off: if on { vec![unit] } else { Vec::new() },
        },
    }
}

fn server() -> Startup {
    Startup {
        services: vec![
            service("apache2", false, State::Stopped),
            service("fail2ban", true, State::Failed),
            service("nginx", true, State::Running),
        ],
        parts: vec!["cron".into(), "ssh".into()],
        ..Startup::default()
    }
}

pub(super) fn computer() -> Startup {
    Startup {
        programs: vec![
            program("Discord", true),
            program("Dropbox", true),
            program("Steam", false),
        ],
        ..server()
    }
}

/// Adımlar gerçekten uygulanmış gibi olur; ne çalıştığı `log`dadır.
fn starting(found: Startup, role: Role) -> (App, Shared<Vec<String>>, Shared<Startup>) {
    let mut app = page_app();
    app.machine.role = role;
    let here = Arc::new(Mutex::new(found));
    let log = Shared::<Vec<String>>::default();
    let (seen, said, changed) = (Arc::clone(&here), Arc::clone(&log), Arc::clone(&here));
    app.world.startup = Arc::new(move |_, _| seen.lock().unwrap().clone());
    app.world.run = Arc::new(move |step: &Step, _, _| {
        let mut here = changed.lock().unwrap();
        let mut set = |name: &str, on: bool| {
            let Startup {
                programs, services, ..
            } = &mut *here;
            for one in programs.iter_mut().chain(services) {
                if one.name.eq_ignore_ascii_case(name) {
                    one.on = on;
                }
            }
        };
        said.lock().unwrap().push(match step {
            Step::Autostart(file) => {
                let name = file.path.rsplit('/').next().unwrap();
                set(name.trim_end_matches(".desktop"), file.on);
                format!("{} {}", file.path, file.on)
            }
            step => {
                let command = step.shown().unwrap_or_default();
                let unit = command.rsplit(' ').next().unwrap();
                set(
                    unit.trim_end_matches(".service"),
                    command.contains(" enable "),
                );
                command
            }
        });
        Ok(None)
    });
    app.run_action(Action::Open(PageId::Startup));
    app.page_tick();
    settle(&mut app);
    (app, log, here)
}

pub(super) fn settle(app: &mut App) {
    let started = std::time::Instant::now();
    while app.looking_at_startup() {
        assert!(started.elapsed().as_secs() < 20, "bakış bitmedi");
        app.poll_work();
        std::thread::sleep(Duration::from_millis(1));
    }
}

/// Başlıklar "# " ile, satırlar adıyla.
fn outline(app: &App) -> Vec<String> {
    let items = app.page().items.into_iter().map(|item| match item {
        Item::Heading(text) => format!("# {text}"),
        Item::Row(row) => row.title,
    });
    items.collect()
}

fn select(app: &mut App, title: &str) {
    let page = app.page();
    let rows = page.rows();
    let at = rows.iter().position(|row| row.title == title);
    app.nav
        .select(at.unwrap_or_else(|| panic!("{title}")), &rows);
}

/// Liste değişir değişmez basılan Enter sayılmaz; insan gibi biraz bekler.
fn enter(app: &mut App) {
    wait(1000);
    press(app, KeyCode::Enter);
}

fn selected(app: &App) -> String {
    let page = app.page();
    let rows = page.rows();
    rows[app.nav.cursor(&rows)].title.clone()
}

fn detail(app: &App, title: &str) -> String {
    format!("{:?}", row_of(app, title).detail)
}

#[test]
fn a_computer_shows_programs_first_then_services() {
    let (app, ..) = starting(computer(), Role::Desktop);
    assert_eq!(
        outline(&app),
        [
            "# Başlıyor",
            "Discord",
            "Dropbox",
            "# Kapalı",
            "Steam",
            "# Servisler",
            "fail2ban",
            "nginx",
            "# Kapalı",
            "apache2",
            "# Sistemin parçaları",
            "Bunlara dokunma"
        ]
    );
    let page = app.page();
    assert!(page.subtitle.starts_with("2 program"), "{}", page.subtitle);
    assert_eq!(page.path, "ayar/açılış");
    assert_eq!(row_of(&app, "Steam").title_tone, Tone::Dim);
    assert_eq!(row_of(&app, "Discord").verb, Msg::PageKeyTurnOff);
    assert_eq!(row_of(&app, "Steam").verb, Msg::PageKeyTurnOn);
    assert!(detail(&app, "Dropbox").contains("eşitlenmez"));
    assert!(detail(&app, "Discord").contains("/usr/bin/discord"));
}

#[test]
fn a_server_shows_what_you_installed_and_how_it_is() {
    let (app, ..) = starting(server(), Role::Server);
    assert_eq!(
        outline(&app),
        [
            "# Senin kurdukların",
            "fail2ban",
            "nginx",
            "# Kapalı",
            "apache2",
            "# Sistemin parçaları",
            "Bunlara dokunma"
        ]
    );
    let amount = |name| row_of(&app, name).amount.unwrap();
    assert_eq!(amount("nginx"), ("çalışıyor".into(), Tone::Good));
    assert_eq!(amount("fail2ban"), ("hata verdi".into(), Tone::Warn));
    assert_eq!(amount("apache2"), ("duruyor".into(), Tone::Dim));
    assert_eq!(row_of(&app, "nginx").note, "web sunucusu");
    assert_eq!(row_of(&app, "Bunlara dokunma").count, Some(2));
    assert!(detail(&app, "nginx").contains("sudo systemctl disable nginx.service"));
    assert!(app.page().subtitle.contains("Sunucu"));
}

#[test]
fn enter_turns_a_program_off_and_on_in_place() {
    let (mut app, log, _) = starting(computer(), Role::Desktop);
    select(&mut app, "Discord");
    enter(&mut app);
    assert_eq!(app.nav.current(), &PageId::Startup);
    assert!(app.status_message.contains("Discord"));
    assert!(
        app.status_message.starts_with('✓'),
        "{}",
        app.status_message
    );
    // Yeni bakış gelmeden de öbür bölümdedir; seçim onu izler.
    let place = |app: &App| {
        let outline = outline(app);
        let at = |text: &str| outline.iter().position(|one| one == text).unwrap();
        at("Discord") < at("# Kapalı")
    };
    assert!(!place(&app));
    assert_eq!(selected(&app), "Discord");
    settle(&mut app);
    assert!(!place(&app));
    enter(&mut app);
    settle(&mut app);
    assert!(place(&app));
    let path = "/home/ayse/.config/autostart/Discord.desktop";
    assert_eq!(
        *log.lock().unwrap(),
        [format!("{path} false"), format!("{path} true")]
    );
}

#[test]
fn a_program_that_could_not_be_changed_stays_as_it_was() {
    let (mut app, ..) = starting(computer(), Role::Desktop);
    app.world.run = Arc::new(|_, _, _| Err(Problem::Other("Permission denied".into())));
    select(&mut app, "Discord");
    enter(&mut app);
    settle(&mut app);
    assert!(app.status_message.contains("Discord değiştirilemedi"));
    assert_eq!(outline(&app)[1], "Discord");
    assert_eq!(outline(&app)[0], "# Başlıyor");
}

#[test]
fn a_service_goes_through_the_work_page_and_comes_back_changed() {
    let (mut app, log, here) = starting(server(), Role::Server);
    select(&mut app, "nginx");
    enter(&mut app);
    assert_eq!(app.nav.current(), &PageId::Work);
    finish(&mut app);
    settle(&mut app);
    assert_eq!(
        *log.lock().unwrap(),
        ["sudo systemctl disable nginx.service"]
    );
    let text = format!("{:?}", app.page().text);
    assert!(text.contains("nginx artık açılışta başlamayacak"), "{text}");
    assert!(text.contains("Şu anda çalışmaya devam ediyor"), "{text}");
    assert_eq!(names(&app), ["Listeye dön"]);
    enter(&mut app);
    assert_eq!(app.nav.current(), &PageId::Startup);
    assert_eq!(outline(&app)[3..5], ["apache2", "nginx"]);

    // Açmak şimdi başlatmaz.
    here.lock().unwrap().services[2].state = Some(State::Stopped);
    app.nav.back();
    app.run_action(Action::Open(PageId::Startup));
    app.setup.page = None;
    app.page_tick();
    settle(&mut app);
    select(&mut app, "nginx");
    enter(&mut app);
    finish(&mut app);
    let text = format!("{:?}", app.page().text);
    assert!(text.contains("nginx artık açılışta başlayacak"), "{text}");
    assert!(text.contains("Şu anda başlatılmadı"), "{text}");
}

#[test]
fn a_service_that_could_not_be_changed_can_be_tried_again() {
    let (mut app, ..) = starting(server(), Role::Server);
    app.world.run = Arc::new(|_, line, _| {
        line("Failed to disable unit: Access denied");
        Err(Problem::Exit(Some(1)))
    });
    select(&mut app, "nginx");
    enter(&mut app);
    finish(&mut app);
    let text = format!("{:?}", app.page().text);
    assert!(text.contains("nginx değiştirilemedi"), "{text}");
    assert_eq!(names(&app)[0], "Yeniden dene");
    assert!(!text.contains("devam ediyor"));
}

#[test]
fn the_parts_of_the_system_are_named_but_not_changed() {
    let (mut app, ..) = starting(server(), Role::Server);
    app.run_action(row_of(&app, "Bunlara dokunma").action);
    assert_eq!(app.nav.current(), &PageId::StartupParts);
    let page = app.page();
    let text = format!("{:?}", page.text);
    assert!(text.contains("cron, ssh"), "{text}");
    assert!(page.title.is_empty() && text.contains("Sistemin parçaları"));
    assert!(page
        .rows()
        .iter()
        .all(|row| !matches!(row.action, Action::Switch(_))));
}

#[test]
fn windows_and_mac_lead_to_their_own_settings() {
    for (system, address) in [
        (
            System::Windows,
            "rundll32 url.dll,FileProtocolHandler ms-settings:startupapps",
        ),
        (
            System::MacOs,
            "open x-apple.systempreferences:com.apple.LoginItems-Settings.extension",
        ),
    ] {
        let mut found = Startup {
            programs: vec![program("Steam", true)],
            guards: vec!["Windows Security".into()],
            ..Startup::default()
        };
        found.programs[0].switch = Switch::Registry {
            key: "HKLM\\Run".into(),
            name: "Steam".into(),
        };
        let (mut app, log, _) = starting(found, Role::Desktop);
        app.machine.system = system;
        app.run_action(Action::Open(PageId::Startup));
        let row = row_of(&app, app.say(Msg::StartElsewhereRow));
        app.run_action(row.action);
        assert_eq!(*log.lock().unwrap(), [address]);
        assert!(app
            .page()
            .foot
            .iter()
            .all(|text| text.contains("Windows Security")));
    }
    let (app, ..) = starting(computer(), Role::Desktop);
    assert!(!names(&app).contains(&app.say(Msg::StartElsewhereRow).to_string()));
}

#[test]
fn the_page_is_found_in_the_settings_and_by_searching() {
    let (mut app, ..) = starting(computer(), Role::Desktop);
    app.nav.home();
    app.run_action(Action::Open(PageId::Settings));
    let title = app.say(Msg::StartTitle);
    assert_eq!(row_of(&app, title).action, Action::Open(PageId::Startup));
    for words in ["açılış", "başlangıç programları", "autostart", "startup"] {
        app.nav.home();
        type_text(&mut app, words);
        assert_eq!(names(&app)[0], title, "{words}");
        press(&mut app, KeyCode::Esc);
    }
    // Telefonda ve başka bir sisteme bakarken yoktur.
    app.nav.home();
    app.run_action(Action::Open(PageId::Settings));
    app.nav.viewing = Some(System::Windows);
    assert!(!names(&app).contains(&title.to_string()));
    app.nav.viewing = None;
    app.machine.system = System::Android;
    assert!(!names(&app).contains(&title.to_string()));
}

#[test]
fn an_empty_or_unfinished_look_is_said() {
    let (mut app, ..) = starting(Startup::default(), Role::Server);
    let text = |app: &App| match &app.page().text[..] {
        [Block::Para(text, _)] => text.clone(),
        other => panic!("{other:?}"),
    };
    assert_eq!(text(&app), app.say(Msg::StartNone));
    app.nav.home();
    app.startup = Default::default();
    let (_open, gate) = std::sync::mpsc::channel::<()>();
    let gate = Mutex::new(gate);
    app.world.startup = Arc::new(move |_, _| {
        let _ = gate.lock().unwrap().recv();
        Startup::default()
    });
    app.run_action(Action::Open(PageId::Startup));
    app.page_tick();
    assert_eq!(text(&app), app.say(Msg::StartLooking));
}

#[test]
fn a_new_language_brings_new_words() {
    let (mut app, ..) = starting(server(), Role::Server);
    app.world.startup = Arc::new(|_, language| Startup {
        services: vec![Starter {
            about: language.into(),
            ..service("nginx", true, State::Running)
        }],
        ..Startup::default()
    });
    app.state.file.prefs.language = Some("en".into());
    app.setup.page = None;
    app.page_tick();
    // Eski dilin yazıları gösterilmez.
    assert_eq!(names(&app), Vec::<String>::new());
    settle(&mut app);
    assert_eq!(row_of(&app, "nginx").note, "en");
}
