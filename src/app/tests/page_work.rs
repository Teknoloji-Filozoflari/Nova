//! Kurma, güncelleme ve kaldırma: ekranda ne yazıyorsa o çalışır.

use super::page_apps::{install, names, row_of};
use super::pages::{page_app, press, wait};
use super::*;
use crate::app::pages::{Action, Block, PageId};
use crate::app::work::{Goal, Problem, State, Step};
use crate::i18n::Msg;
use crate::machine::System;
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use std::sync::atomic::Ordering;
use std::sync::Mutex;

type Log = Arc<Mutex<Vec<String>>>;

/// Komutları çalıştırmaz, yazar; içinde `fail` geçen komut hata verir.
fn store_app(log: &Log, fail: &'static str) -> App {
    let mut app = page_app();
    let log = Arc::clone(log);
    app.world.run = Arc::new(move |step: &Step, line, _stop| {
        let Some(shown) = step.shown() else {
            return Ok(None);
        };
        log.lock().unwrap().push(shown.clone());
        line("Reading package lists...");
        if !fail.is_empty() && shown.contains(fail) {
            line("E: Unable to locate package htop");
            return Err(Problem::Exit(Some(100)));
        }
        Ok(None)
    });
    app
}

pub(super) fn finish(app: &mut App) {
    let started = std::time::Instant::now();
    while app.work_running() {
        assert!(started.elapsed().as_secs() < 20, "iş bitmedi");
        app.poll_work();
        std::thread::sleep(Duration::from_millis(1));
    }
}

fn commands_on(app: &App) -> Vec<String> {
    let page = app.page();
    let commands = page.text.iter().filter_map(|block| match block {
        Block::Command(text) | Block::Done(text) | Block::Failed(text) => Some(text.clone()),
        _ => None,
    });
    commands.collect()
}

fn text_on(app: &App) -> String {
    format!("{:?}", app.page().text)
}

fn start(goal: Goal, ids: &[&str]) -> Action {
    Action::Start {
        goal,
        ids: ids.iter().map(|id| id.to_string()).collect(),
    }
}

#[test]
fn exactly_the_commands_shown_are_run() {
    let log = Log::default();
    let mut app = store_app(&log, "");
    app.nav.open(PageId::App("aichat".into()));
    let shown = commands_on(&app);
    assert_eq!(shown, ["sudo apt install -y cargo", "cargo install aichat"]);
    assert_eq!(
        row_of(&app, "Kur").action,
        start(Goal::Install, &["aichat"])
    );

    wait(1000);
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.nav.current(), &PageId::Work);
    finish(&mut app);
    assert_eq!(*log.lock().unwrap(), shown);
    assert_eq!(commands_on(&app), shown, "sayfada da aynı komutlar yazar");
    assert!(
        text_on(&app).contains("aichat kuruldu"),
        "{}",
        text_on(&app)
    );
}

#[test]
fn enter_held_down_does_not_install() {
    let log = Log::default();
    let mut app = store_app(&log, "");
    app.nav.open(PageId::App("htop".into()));
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Enter);
    finish(&mut app);
    // İlk basış kurar; hemen ardından gelen ikincisi yeni bir iş başlatmaz.
    assert_eq!(log.lock().unwrap().len(), 1);
}

#[test]
fn a_failed_command_stops_there_and_says_why() {
    let log = Log::default();
    let mut app = store_app(&log, "apt");
    app.run_action(start(Goal::Install, &["aichat"]));
    finish(&mut app);
    assert_eq!(*log.lock().unwrap(), ["sudo apt install -y cargo"]);
    let text = text_on(&app);
    assert!(text.contains("aichat kurulamadı"), "{text}");
    assert!(text.contains(app.say(Msg::WhyNoPackage)), "{text}");
    assert!(text.contains("Unable to locate package"), "çıktı da okunur");
    assert_eq!(
        row_of(&app, "Yeniden dene").action,
        start(Goal::Install, &["aichat"])
    );
}

#[test]
fn a_set_goes_on_after_a_failure() {
    let log = Log::default();
    let mut app = store_app(&log, "htop");
    app.run_action(start(Goal::Install, &["btop", "htop", "ncdu"]));
    finish(&mut app);
    let work = app.work.as_ref().unwrap();
    let states: Vec<bool> = work
        .items
        .iter()
        .map(|item| item.state == State::Done)
        .collect();
    assert_eq!(states, [true, false, true]);
    // Yalnızca olmayan yeniden denenir.
    assert_eq!(
        row_of(&app, "Yeniden dene").action,
        start(Goal::Install, &["htop"])
    );
}

#[test]
fn a_set_that_failed_in_part_leads_to_the_reason() {
    let mut app = store_app(&Log::default(), "htop");
    let set = PageId::StoreSet("sistem".into());
    app.nav.home();
    app.nav.open(set.clone());
    app.run_action(start(Goal::Install, &["btop", "htop", "ncdu"]));
    app.nav.back();
    // Sürerken yeni bir kurulum önerilmez, işe gidilir.
    let row = app.page().rows()[0].clone();
    assert_eq!(row.title, "3 uygulama kuruluyor");
    assert!(!names(&app).iter().any(|name| name.starts_with("Eksik")));
    finish(&mut app);
    assert_eq!(
        app.status_message,
        "Hata: htop kurulamadı. 2 uygulama kuruldu."
    );
    let row = app.page().rows()[0].clone();
    assert_eq!(row.title, "htop kurulamadı. 2 uygulama kuruldu");
    assert_eq!(row.action, Action::Open(PageId::Work));
    assert!(names(&app).iter().any(|name| name.starts_with("Eksik")));
    // Kurulmuş olan uygulamanın sayfasına başkasının hatası yazılmaz.
    app.nav.open(PageId::App("btop".into()));
    assert!(!names(&app).iter().any(|name| name.contains("kurulamadı")));
    app.nav.back();
    // Bakılan sonuç bir daha söylenmez.
    press(&mut app, KeyCode::Enter);
    app.look_at_work();
    app.nav.back();
    assert_eq!(app.nav.current(), &set);
    assert!(app.page().rows()[0].title.starts_with("Eksik"));
}

#[test]
fn an_unknown_failure_in_a_set_shows_its_output() {
    let mut app = store_app(&Log::default(), "");
    app.world.run =
        Arc::new(
            |step, line, _| match step.shown().filter(|command| command.contains("htop")) {
                Some(_) => {
                    line("bozuk bir şey");
                    Err(Problem::Exit(Some(7)))
                }
                None => Ok(None),
            },
        );
    app.run_action(start(Goal::Install, &["btop", "htop"]));
    finish(&mut app);
    let text = text_on(&app);
    assert!(text.contains("htop: Komut 7 koduyla durdu"), "{text}");
    assert!(text.contains("bozuk bir şey"), "{text}");
    assert_eq!(commands_on(&app), ["sudo apt install -y htop"]);
}

#[test]
fn an_app_that_failed_in_the_background_leads_to_the_reason() {
    let mut app = store_app(&Log::default(), "htop");
    app.nav.home();
    app.nav.open(PageId::App("htop".into()));
    app.run_action(start(Goal::Install, &["htop"]));
    app.nav.back();
    finish(&mut app);
    assert_eq!(names(&app)[..2], ["htop kurulamadı", "Kur"]);
}

#[test]
fn what_two_apps_need_is_done_once() {
    let log = Log::default();
    let mut app = store_app(&log, "");
    app.install_host.old_lists = true;
    app.run_action(start(Goal::Install, &["htop", "aichat", "sd", "gobang"]));
    finish(&mut app);
    assert_eq!(
        *log.lock().unwrap(),
        [
            "sudo apt update",
            "sudo apt install -y htop",
            "sudo apt install -y cargo",
            "cargo install aichat",
            "sudo apt install -y sd",
            "cargo install --locked gobang",
        ]
    );
}

#[test]
fn a_shared_command_that_failed_is_not_tried_again() {
    let log = Log::default();
    let mut app = store_app(&log, "install -y cargo");
    app.run_action(start(Goal::Install, &["aichat", "gobang", "htop"]));
    finish(&mut app);
    assert_eq!(
        *log.lock().unwrap(),
        ["sudo apt install -y cargo", "sudo apt install -y htop"]
    );
    let work = app.work.as_ref().unwrap();
    assert_eq!(work.items[1].state, State::Failed);
    assert_eq!(work.items[2].state, State::Done);
}

#[test]
fn an_unreachable_package_list_does_not_stop_the_install() {
    // Başka bir deponun bozuk olması `apt update`i hatayla bitirir; uygulama
    // eldeki listeyle yine de kurulabilir.
    let log = Log::default();
    let mut app = store_app(&log, "apt update");
    app.install_host.old_lists = true;
    app.run_action(start(Goal::Install, &["htop"]));
    finish(&mut app);
    assert_eq!(app.work.as_ref().unwrap().items[0].state, State::Done);
    assert_eq!(
        *log.lock().unwrap(),
        ["sudo apt update", "sudo apt install -y htop"]
    );
}

#[test]
fn an_outdated_list_is_renewed_on_the_next_try() {
    let mut app = page_app();
    app.world.run = Arc::new(|step, line, _| match step {
        Step::Run(_) => {
            line("E: Failed to fetch http://deb.debian.org/htop_3.4.0.deb  404  Not Found");
            Err(Problem::Exit(Some(100)))
        }
        _ => Ok(None),
    });
    app.run_action(start(Goal::Install, &["htop"]));
    finish(&mut app);
    assert!(text_on(&app).contains(app.say(Msg::WhyOldLists)));
    app.nav.open(PageId::App("htop".into()));
    assert_eq!(
        commands_on(&app),
        ["sudo apt update", "sudo apt install -y htop"]
    );
}

#[test]
fn a_second_work_waits_for_the_first() {
    let log = Log::default();
    let mut app = store_app(&log, "");
    let (sender, receiver) = std::sync::mpsc::channel::<()>();
    let gate = Mutex::new(receiver);
    app.world.run = Arc::new(move |_, _, _| {
        let _ = gate.lock().unwrap().recv();
        Ok(None)
    });
    app.run_action(start(Goal::Install, &["htop"]));
    app.nav.home();
    assert_eq!(names(&app)[0], "htop kuruluyor", "ana ekrandan dönülür");
    app.run_action(start(Goal::Install, &["btop"]));
    assert!(
        app.status_message.contains("htop"),
        "{}",
        app.status_message
    );
    assert_eq!(app.work.as_ref().unwrap().items[0].id, "htop");

    // İş sürerken çıkış ayrıca sorulur.
    let quit = KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL);
    app.handle_key(quit).unwrap();
    assert!(app.running);
    assert!(
        app.status_message.contains("htop"),
        "{}",
        app.status_message
    );
    drop(sender);
    finish(&mut app);
    assert!(
        app.status_message.starts_with('✓'),
        "{}",
        app.status_message
    );
    // Sonuç görülene kadar ana ekranda durur.
    assert_eq!(names(&app)[0], "htop kuruldu");
    app.run_action(row_of(&app, "htop kuruldu").action);
    assert_eq!(app.nav.current(), &PageId::Work);
    app.nav.back();
    assert_ne!(names(&app)[0], "htop kuruldu");
    app.handle_key(quit).unwrap();
    assert!(!app.running);
}

#[test]
fn quitting_during_a_work_waits_for_the_running_command() {
    let log = Log::default();
    let mut app = store_app(&log, "");
    let (sender, receiver) = std::sync::mpsc::channel::<()>();
    let gate = Mutex::new(receiver);
    let seen = Arc::clone(&log);
    app.world.run = Arc::new(move |step, _, _| {
        if let Some(shown) = step.shown() {
            seen.lock().unwrap().push(shown);
            let _ = gate.lock().unwrap().recv();
        }
        Ok(None)
    });
    app.run_action(start(Goal::Install, &["htop", "btop"]));
    while log.lock().unwrap().is_empty() {
        std::thread::sleep(Duration::from_millis(1));
    }
    let quit = KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL);
    app.handle_key(quit).unwrap();
    // Uzun süre sonraki basış ilk uyarının yanıtı değildir.
    wait(60_000);
    app.handle_key(quit).unwrap();
    assert!(!app.work.as_ref().unwrap().leaving());
    app.handle_key(quit).unwrap();
    assert!(app.work.as_ref().unwrap().leaving());
    assert!(app.running, "çalışan komut yarıda bırakılmaz");
    drop(sender);
    finish(&mut app);
    assert!(!app.running);
    assert_eq!(log.lock().unwrap().len(), 1, "sıradaki başlamaz");
}

#[test]
fn an_app_being_installed_leads_to_its_work() {
    let mut app = store_app(&Log::default(), "");
    let (sender, receiver) = std::sync::mpsc::channel::<()>();
    let gate = Mutex::new(receiver);
    app.world.run = Arc::new(move |_, _, _| {
        let _ = gate.lock().unwrap().recv();
        Ok(None)
    });
    app.run_action(start(Goal::Install, &["htop"]));
    app.nav.home();
    app.nav.open(PageId::App("htop".into()));
    let row = &app.page().rows()[0].clone();
    assert_eq!(row.title, "htop kuruluyor");
    assert_eq!(row.action, Action::Open(PageId::Work));
    assert!(!names(&app).contains(&"Kur".to_string()));
    // Başka uygulamanın sayfasında kurma satırı durur.
    app.nav.open(PageId::App("btop".into()));
    assert!(names(&app).contains(&"Kur".to_string()));
    drop(sender);
    finish(&mut app);
}

#[test]
fn a_locked_sudo_asks_before_anything_runs() {
    let log = Log::default();
    let mut app = store_app(&log, "");
    app.world.unlocked = || false;
    app.run_action(start(Goal::Install, &["htop"]));
    assert!(app.waits_for_terminal());
    assert!(log.lock().unwrap().is_empty());
    assert_eq!(commands_on(&app), ["sudo apt install -y htop"]);
    // Yönetici istemeyen iş sormaz.
    let mut app = store_app(&log, "");
    app.world.unlocked = || false;
    app.install_host.tools.cargo = true;
    app.run_action(start(Goal::Install, &["aichat"]));
    assert!(!app.waits_for_terminal());
    finish(&mut app);
}

#[test]
fn without_sudo_nova_explains_instead_of_failing() {
    let log = Log::default();
    let mut app = store_app(&log, "");
    app.install_host.sudo = false;
    app.nav.open(PageId::App("htop".into()));
    // Çalışmayacak iş önerilmez; nedeni ve root'un yazacağı komut durur.
    assert!(!names(&app).contains(&"Kur".into()), "{:?}", names(&app));
    let told = super::page_commands::text_of(&app.page().text);
    assert!(told.contains(app.say(Msg::WorkNeedsRoot)), "{told}");
    let copy = row_of(&app, "Komutu kopyala").action;
    assert_eq!(copy, Action::Copy(vec!["apt install -y htop".into()]));
    app.run_action(start(Goal::Install, &["htop"]));
    assert!(app.work.is_none());
    assert_eq!(app.status_message, app.say(Msg::WorkNeedsRoot));
}

#[test]
fn stopping_skips_what_has_not_started() {
    let log = Log::default();
    let mut app = store_app(&log, "");
    let seen = Arc::clone(&log);
    app.world.run = Arc::new(move |step, _, stop| {
        if step.shown().is_some() {
            seen.lock().unwrap().push(step.shown().unwrap());
            while !stop.load(Ordering::Relaxed) {
                std::thread::sleep(Duration::from_millis(1));
            }
        }
        Ok(None)
    });
    app.run_action(start(Goal::Install, &["aichat", "btop"]));
    app.run_action(Action::Stop);
    finish(&mut app);
    assert!(
        log.lock().unwrap().len() <= 1,
        "cargo kurulsa da derleme başlamaz"
    );
    let work = app.work.as_ref().unwrap();
    assert_ne!(work.items[0].state, State::Done);
    assert_eq!(work.items[1].state, State::Waiting);
    // Kalanların hepsi yeniden denenebilir.
    assert_eq!(
        row_of(&app, "Yeniden dene").action,
        start(Goal::Install, &["aichat", "btop"])
    );
}

#[test]
fn an_installed_app_is_updated_and_removed_by_its_owner() {
    let log = Log::default();
    let mut app = store_app(&log, "");
    install(&mut app, &["htop"]);
    app.world.find = |_| Some("/usr/bin/htop".into());
    app.nav.open(PageId::App("htop".into()));
    let ask = |goal| {
        Action::Open(PageId::Confirm {
            goal,
            ids: vec!["htop".into()],
        })
    };
    assert_eq!(row_of(&app, "Güncelle").action, ask(Goal::Update));
    assert_eq!(row_of(&app, "Kaldır").action, ask(Goal::Remove));
    app.run_action(ask(Goal::Remove));
    assert_eq!(commands_on(&app), ["sudo apt remove -y htop"]);
    assert_eq!(names(&app)[0], "Vazgeç", "kaldırma yanlışlıkla seçilmez");
    app.run_action(row_of(&app, "Kaldır").action);
    finish(&mut app);
    assert_eq!(*log.lock().unwrap(), ["sudo apt remove -y htop"]);
    assert!(text_on(&app).contains("htop kaldırıldı"));

    // Elle kurulan programa Nova dokunmaz.
    install(&mut app, &["htop"]);
    app.world.find = |_| Some("/usr/local/bin/htop".into());
    app.nav.open(PageId::App("htop".into()));
    assert!(!names(&app).iter().any(|name| name == "Kaldır"));
    assert!(text_on(&app).contains("/usr/local/bin/htop"));
}

#[test]
fn removing_tells_what_else_would_go() {
    let log = Log::default();
    let mut app = store_app(&log, "");
    install(&mut app, &["curl"]);
    app.world.find = |_| Some("/usr/bin/curl".into());
    app.world.ask = |argv| {
        assert_eq!(argv, ["apt-get", "-s", "remove", "curl"]);
        Some("Remv git-remote-hg [1.0]\nRemv curl [8.14.1-2]\n".into())
    };
    app.run_action(Action::Open(PageId::Confirm {
        goal: Goal::Remove,
        ids: vec!["curl".into()],
    }));
    assert!(text_on(&app).contains("git-remote-hg"), "{}", text_on(&app));
}

#[test]
fn another_system_is_only_read_and_copied() {
    let log = Log::default();
    let mut app = store_app(&log, "");
    app.nav.viewing = Some(System::Fedora);
    app.nav.open(PageId::App("htop".into()));
    assert_eq!(commands_on(&app), ["sudo dnf install -y htop"]);
    let names = names(&app);
    assert!(!names.iter().any(|name| name == "Kur"), "{names:?}");
    assert_eq!(
        row_of(&app, "Komutu kopyala").action,
        Action::Copy(vec!["sudo dnf install -y htop".into()])
    );
}

#[test]
fn an_archive_app_needs_no_password() {
    let log = Log::default();
    let mut app = store_app(&log, "");
    app.world.unlocked = || false;
    app.nav.open(PageId::App("lazygit".into()));
    assert!(commands_on(&app).is_empty());
    assert!(text_on(&app).contains("github.com"), "{}", text_on(&app));
    app.run_action(start(Goal::Install, &["lazygit"]));
    assert!(!app.waits_for_terminal());
    finish(&mut app);
    assert_eq!(app.work.as_ref().unwrap().items[0].state, State::Done);
}

#[test]
fn a_program_just_installed_is_known_at_once() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static LOOKED: AtomicUsize = AtomicUsize::new(0);
    let log = Log::default();
    let mut app = store_app(&log, "");
    app.world.programs = || {
        LOOKED.fetch_add(1, Ordering::Relaxed);
        Vec::new()
    };
    app.run_action(Action::Open(PageId::AddTool));
    app.nav.search("htop".into());
    app.page();
    app.page();
    assert_eq!(LOOKED.load(Ordering::Relaxed), 1);
    app.run_action(start(Goal::Install, &["htop"]));
    finish(&mut app);
    app.nav.back();
    assert_eq!(app.nav.current(), &PageId::AddTool);
    app.page();
    assert_eq!(LOOKED.load(Ordering::Relaxed), 2);
}

#[test]
fn an_update_that_found_nothing_newer_says_so() {
    for (answer, title) in [
        (
            "0 upgraded, 0 newly installed, 0 to remove.",
            "htop zaten güncel",
        ),
        ("Nothing to do.", "htop zaten güncel"),
        ("htop is already at latest version 3.4", "htop zaten güncel"),
        (
            "1 upgraded, 0 newly installed, 0 to remove.",
            "htop güncellendi",
        ),
        // Birlikte yenilenen on paket "0 upgraded" sayılmasın.
        (
            "10 upgraded, 0 newly installed, 0 to remove.",
            "htop güncellendi",
        ),
    ] {
        let mut app = page_app();
        install(&mut app, &["htop"]);
        app.world.find = |_| Some("/usr/bin/htop".into());
        app.world.run = Arc::new(move |step: &Step, line, _stop| {
            if step.shown().is_some() {
                line(answer);
            }
            Ok(None)
        });
        app.run_action(start(Goal::Update, &["htop"]));
        finish(&mut app);
        let shown = text_on(&app);
        assert!(shown.contains(title), "{answer}\n{shown}");
    }
}
