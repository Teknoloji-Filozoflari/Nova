//! Mağaza sayfaları: türler, listeler, hazır setler, benzerler, güncellemeler.

use super::page_apps::{install, names, row_of};
use super::page_work::finish;
use super::pages::{new_machine, page_app, press, wait};
use super::*;
use crate::app::pages::{Action, Block, Mark, PageId, Row};
use crate::app::work::{Goal, Step};
use crate::i18n::Msg;
use crate::machine::{Role, System};
use crate::settings::Seen;
use crate::store::held::Held;
use crate::store::host::OutdatedPackages;
use crate::store::way::{InstallHost, InstallWay};
use crate::store::InstallMethod;
use crossterm::event::KeyCode;
use std::sync::{Arc, Mutex};

fn open(app: &mut App, page: PageId) {
    app.nav.home();
    app.nav.open(page);
}

fn rows(app: &App) -> Vec<Row> {
    app.page().rows().into_iter().cloned().collect()
}

fn kind_rows(app: &App) -> Vec<Row> {
    rows(app)
        .into_iter()
        .filter(|row| matches!(row.action, Action::Open(PageId::StoreKind(_))))
        .collect()
}

fn installs(app: &App, name: &str) -> u64 {
    let entries = app.store.entries();
    let entry = entries.iter().find(|entry| entry.name == name).unwrap();
    entry.installs.unwrap_or(0)
}

#[test]
fn every_app_can_be_reached_through_its_kind() {
    let mut app = page_app();
    open(&mut app, PageId::Store);
    let kinds = kind_rows(&app);
    let total: usize = kinds.iter().map(|row| row.count.unwrap()).sum();
    assert_eq!(total, app.store.entries().len());
    assert_eq!(kinds.len(), 21);
    // Sunucuda sistem araçları, masaüstünde günlük işler başta.
    assert_eq!(kinds[0].title, "Sistem");
    assert_eq!(kinds[0].note, "işlemci, bellek, disk sağlığı");
    app.machine.role = Role::Desktop;
    assert_eq!(kind_rows(&app)[0].title, "Günlük");

    app.run_action(kinds[0].action.clone());
    let page = app.page();
    assert_eq!(page.path, "mağaza/sistem");
    assert_eq!(page.rows().len(), kinds[0].count.unwrap());
    assert!(page.subtitle.contains(&page.rows().len().to_string()));
}

#[test]
fn a_new_kind_in_a_refreshed_catalogue_is_not_lost() {
    let mut app = page_app();
    app.store.entries_mut()[0].category = "Yepyeni".into();
    app.forget_ways();
    open(&mut app, PageId::Store);
    let kinds = kind_rows(&app);
    assert_eq!(kinds.len(), 22);
    assert_eq!(kinds[21].title, "Yepyeni");
}

#[test]
fn a_kind_starts_with_what_most_people_install() {
    let mut app = page_app();
    install(&mut app, &["htop"]);
    open(&mut app, PageId::StoreKind("Sistem".into()));
    let rows = rows(&app);
    let by_hand: Vec<bool> = rows
        .iter()
        .map(|row| {
            let entry = app.store.entries().iter().find(|e| e.name == row.title);
            app.way_of(entry.unwrap()) == InstallWay::Manual
        })
        .collect();
    let first = by_hand.iter().position(|manual| *manual).unwrap();
    assert!(first > 20, "{first}");
    assert!(by_hand[first..].iter().all(|manual| *manual), "sonda durur");
    let counts: Vec<u64> = rows[..first]
        .iter()
        .map(|row| installs(&app, &row.title))
        .collect();
    assert!(counts.is_sorted_by(|a, b| a >= b), "{counts:?}");

    // Listede ne işe yaradığı, altta komutu yazar.
    let htop = row_of(&app, "htop");
    assert_eq!(htop.mark, Some(Mark::Done));
    assert_eq!(htop.note, "Çalışan programları izle, durdur");
    assert_eq!(htop.action, Action::Open(PageId::App("htop".into())));
    let btop = row_of(&app, "btop");
    assert_eq!(btop.mark, None);
    assert_eq!(
        btop.detail[0],
        Block::Command("sudo apt install -y btop".into())
    );
    let manual = format!("{:?}", rows[first].detail);
    assert!(manual.contains("Nova kurmaz"), "{manual}");
}

#[test]
fn highlights_stand_before_the_kinds() {
    let mut app = page_app();
    install(&mut app, &["ncdu"]);
    open(&mut app, PageId::Store);
    assert_eq!(
        names(&app)[..3],
        ["Sunucu için önerilen", "En çok kurulanlar", "Hazır setler"]
    );
    let suggested = row_of(&app, "Sunucu için önerilen");
    assert_eq!(suggested.count, Some(5), "kurulu olan sayılmaz");
    assert!(suggested.note.contains("restic") && !suggested.note.contains("ncdu"));
    app.run_action(suggested.action);
    assert_eq!(names(&app).len(), 6);
    assert_eq!(row_of(&app, "ncdu").mark, Some(Mark::Done));

    open(&mut app, PageId::StoreTop);
    let top = rows(&app);
    assert_eq!(top.len(), 20);
    assert_eq!(top[0].mark, Some(Mark::Number(1)));
    let counts: Vec<u64> = top.iter().map(|row| installs(&app, &row.title)).collect();
    assert!(counts.is_sorted_by(|a, b| a >= b));
    app.machine.role = Role::Desktop;
    open(&mut app, PageId::Store);
    assert_eq!(names(&app)[0], "Önerilen");
}

#[test]
fn a_set_installs_only_what_is_missing() {
    let mut app = page_app();
    open(&mut app, PageId::StoreSets);
    let sets = rows(&app);
    assert_eq!(sets.len(), app.store.profiles().len());
    assert_eq!(sets[0].title, "Sistem yöneticisi");
    app.run_action(sets[0].action.clone());

    let set = app.store.profiles().iter().find(|set| set.id == "sistem");
    let members = set.unwrap().apps.clone();
    let can = |app: &App| -> Vec<String> {
        let ids = members.iter().filter(|id| {
            let entry = app.store.get_by_id(id).unwrap();
            app.store_status(id) != InstalledStatus::Installed
                && app.way_of(entry) != InstallWay::Manual
        });
        ids.cloned().collect()
    };
    let missing = can(&app);
    assert_eq!(rows(&app).len(), members.len() + 1);
    assert_eq!(app.page().subtitle, "Sunucuyu izle, diski ve ağı yönet.");
    let first = &rows(&app)[0];
    assert!(first.title.contains(&missing.len().to_string()));
    let named = &app.store.get_by_id(&missing[0]).unwrap().name;
    assert!(format!("{:?}", first.detail).contains(named.as_str()));
    let ask = PageId::Confirm {
        goal: Goal::Install,
        ids: missing.clone(),
    };
    assert_eq!(first.action, Action::Open(ask), "önce sorulur");

    install(&mut app, &[missing[0].as_str()]);
    let first = &rows(&app)[0];
    assert!(first.title.contains(&(missing.len() - 1).to_string()));
    app.run_action(first.action.clone());
    let text = format!("{:?}", app.page().text);
    for id in can(&app) {
        let name = &app.store.get_by_id(&id).unwrap().name;
        assert!(text.contains(name.as_str()), "{name} yok: {text}");
    }

    let all: Vec<&str> = members.iter().map(String::as_str).collect();
    install(&mut app, &all);
    app.nav.back();
    assert_eq!(rows(&app).len(), members.len(), "eksik yok, satır da yok");
}

#[test]
fn similar_apps_do_the_same_job_and_can_be_installed() {
    let mut app = page_app();
    open(&mut app, PageId::App("btop".into()));
    let row = row_of(&app, "Benzerlerine bak");
    assert!(row.note.contains("htop"), "{}", row.note);
    app.run_action(row.action);
    let similar = rows(&app);
    assert_eq!(similar.len(), 3);
    for row in similar {
        let entries = app.store.entries();
        let entry = entries.iter().find(|entry| entry.name == row.title);
        let entry = entry.unwrap();
        assert_eq!(entry.category, "Sistem");
        assert_ne!(entry.id, "btop");
        assert_ne!(app.way_of(entry), InstallWay::Manual);
    }
}

#[test]
fn compiling_is_announced() {
    let mut app = page_app();
    let says = |app: &App| format!("{:?}", app.page().text).contains(app.say(Msg::StoreCompiles));
    open(&mut app, PageId::App("aichat".into()));
    assert!(says(&app), "cargo derler");
    open(&mut app, PageId::App("htop".into()));
    assert!(!says(&app));
    let ids = vec!["htop".to_string(), "aichat".to_string()];
    let goal = Goal::Install;
    open(&mut app, PageId::Confirm { goal, ids });
    assert!(says(&app), "topluca kurarken de");
}

#[test]
fn the_list_follows_the_system_looked_at() {
    let mut app = page_app();
    install(&mut app, &["btop"]);
    app.nav.viewing = Some(System::Fedora);
    open(&mut app, PageId::StoreKind("Sistem".into()));
    let btop = row_of(&app, "btop");
    assert_eq!(btop.mark, None, "kurulu olması başka makineyi anlatır");
    assert_eq!(
        btop.detail[0],
        Block::Command("sudo dnf install -y btop".into())
    );
    open(&mut app, PageId::StoreSet("sistem".into()));
    assert!(!names(&app)[0].contains("Eksik"), "başka makineye kurulmaz");
    // Arch'ta yalnızca AUR'da olanın komutu yazar; Nova onu kurmaz.
    app.nav.viewing = Some(System::Arch);
    let aur = app.store.entries().iter().find(|entry| {
        let notes = entry.install_notes.as_deref().unwrap_or_default();
        notes.contains("AUR:") && app.way_of(entry) == InstallWay::Manual
    });
    let id = aur.expect("AUR kaydı").id.clone();
    open(&mut app, PageId::App(id));
    let text = format!("{:?}", app.page().text);
    assert!(text.contains("paru -S "), "{text}");
    let copy = row_of(&app, "Komutu kopyala").action;
    assert!(matches!(copy, Action::Copy(lines) if lines[0].starts_with("paru -S ")));
}

#[test]
fn windows_and_android_have_their_own_store() {
    for (system, command, source) in [
        (
            System::Windows,
            "winget install -e --id sharkdp.bat",
            "winget",
        ),
        (System::Android, "pkg install -y bat", "Termux"),
    ] {
        let mut app = page_app();
        app.nav.home();
        app.nav.viewing = Some(system);
        assert!(names(&app).iter().any(|name| name.contains("Mağaza")));
        // Yalnızca bu sistemde kurulabilenler listelenir.
        assert!(app.store_kinds().iter().all(|(_, apps)| apps
            .iter()
            .all(|entry| app.way_of(entry) != InstallWay::Manual)));
        open(&mut app, PageId::App("bat".into()));
        let page = format!("{:?}", app.page());
        assert!(page.contains(command), "{page}");
        assert!(page.contains(source), "{page}");
    }
}

/// Yeni alınmış Mac: önce Homebrew'un sayfası açılır, hatayla karşılaşılmaz.
#[test]
fn a_mac_without_homebrew_is_led_to_it() {
    let mut app = page_app();
    app.machine.system = System::MacOs;
    app.saw(Seen::default());
    app.install_host = InstallHost {
        no_brew: true,
        ..InstallHost::elsewhere(System::MacOs)
    };
    open(&mut app, PageId::App("bat".into()));
    let page = format!("{:?}", app.page());
    assert!(page.contains("brew install bat"), "{page}");
    assert!(page.contains("önce Homebrew gerekir"), "{page}");
    app.run_action(Action::Start {
        goal: Goal::Install,
        ids: vec!["bat".into()],
    });
    assert_eq!(app.nav.current(), &PageId::Setting("homebrew".into()));
    assert!(app.work.is_none());
    assert_eq!(rows(&app)[0].title, "Çalıştır");
}

#[test]
fn the_store_speaks_the_language_of_nova() {
    let mut app = page_app();
    app.state.file.prefs.language = Some("en".into());
    open(&mut app, PageId::Store);
    let kinds = kind_rows(&app);
    assert_eq!(kinds[0].title, "System");
    assert_eq!(kinds[0].note, "CPU, memory and disk health");
    app.run_action(kinds[1].action.clone());
    assert_eq!(app.page().path, "store/files");
    open(&mut app, PageId::StoreSets);
    assert_eq!(names(&app)[0], "System administrator");
}

// ---------- güncellemeler ----------

fn outdated(apt: &[&str]) -> OutdatedPackages {
    OutdatedPackages {
        apt: apt.iter().map(|name| name.to_string()).collect(),
        ..OutdatedPackages::empty()
    }
}

/// Programların durduğu yerler; paketin sahibi yoldan anlaşılır.
fn installed_paths(program: &str) -> Option<std::path::PathBuf> {
    let path = match program {
        "htop" | "btop" | "ncdu" => format!("/usr/bin/{program}"),
        "aichat" => "/home/x/.cargo/bin/aichat".into(),
        "mosh" => "/usr/local/bin/mosh".into(),
        _ => return None,
    };
    Some(path.into())
}

fn app_with_updates() -> App {
    let mut app = page_app();
    app.world.find = installed_paths;
    app.world.host = |system| {
        let mut host = new_machine(system);
        host.tools.cargo = true;
        host
    };
    app.show_pages();
    install(&mut app, &["htop", "btop", "aichat", "mosh"]);
    app.show_updates(&outdated(&["btop"]));
    app
}

#[test]
fn updates_tell_known_from_unknown() {
    let mut app = app_with_updates();
    open(&mut app, PageId::Updates);
    let page = app.page();
    let titles = names(&app);
    assert_eq!(titles[0], "Hepsini güncelle");
    // apt'ın bildirdiği; cargo sormadan bilemez; elle kurulana dokunulmaz.
    assert_eq!(titles[1..3], ["btop", "aichat"]);
    assert!(!titles.iter().any(|name| name == "htop" || name == "mosh"));
    assert!(page.subtitle.contains('1'), "{}", page.subtitle);
    let ask = |ids: &[&str]| {
        Action::Open(PageId::Confirm {
            goal: Goal::Update,
            ids: ids.iter().map(|id| id.to_string()).collect(),
        })
    };
    assert_eq!(
        row_of(&app, "Hepsini güncelle").action,
        ask(&["btop", "aichat"])
    );
    assert_eq!(row_of(&app, "btop").action, ask(&["btop"]));

    // Uygulamalarım sayfasındaki satır aynı sayıyı yazar.
    open(&mut app, PageId::Apps);
    assert!(row_of(&app, "Güncellemeler").note.contains('1'));
}

#[test]
fn an_updated_app_leaves_the_list() {
    let mut app = app_with_updates();
    app.world.run = Arc::new(|_, _, _| Ok(None));
    app.run_action(Action::Start {
        goal: Goal::Update,
        ids: vec!["btop".into(), "aichat".into()],
    });
    while app.work_running() {
        app.poll_work();
        std::thread::sleep(Duration::from_millis(1));
    }
    install(&mut app, &["htop", "btop", "aichat", "mosh"]);
    open(&mut app, PageId::Updates);
    assert_eq!(app.page().subtitle, app.say(Msg::UpdatesNone));
    assert!(!names(&app)
        .iter()
        .any(|name| name == "btop" || name == "aichat"));
}

#[test]
fn old_package_lists_do_not_claim_that_all_is_new() {
    let mut app = app_with_updates();
    app.install_host.old_lists = true;
    app.show_updates(&outdated(&[]));
    open(&mut app, PageId::Updates);
    // Liste eskiyse apt'ın "yenisi yok" demesi bir şey söylemez.
    assert!(names(&app).iter().any(|name| name == "htop"));
    assert_ne!(app.page().subtitle, app.say(Msg::UpdatesNone));
}

/// apt'ın sabit listesi `held`dadır; komut çalışınca değişir.
fn app_that_holds(held: &[&str]) -> (App, Arc<Mutex<Vec<String>>>) {
    let mut app = app_with_updates();
    let held: Vec<String> = held.iter().map(|name| name.to_string()).collect();
    let held = Arc::new(Mutex::new(held));
    let (seen, kept) = (Arc::clone(&held), Arc::clone(&held));
    app.world.held = Arc::new(move |_| {
        let names = seen.lock().unwrap();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        Held::with(InstallMethod::Apt, &names)
    });
    app.world.run = Arc::new(move |step, _, _| {
        let Step::Run(plan) = step else {
            panic!("{step:?}");
        };
        match plan.rendered().as_str() {
            "sudo apt-mark hold btop" => kept.lock().unwrap().push("btop".into()),
            "sudo apt-mark unhold btop" => kept.lock().unwrap().clear(),
            other => panic!("beklenmeyen komut: {other}"),
        }
        Ok(None)
    });
    (app, held)
}

fn choose(app: &mut App, name: &str) {
    let action = row_of(app, name).action;
    app.run_action(action);
}

/// Sayfa değişir değişmez basılan Enter sayılmaz.
fn enter(app: &mut App) {
    wait(1000);
    press(app, KeyCode::Enter);
}

/// Sayfa açılınca sorulan yanıtın gelmesini bekler.
fn answer_held(app: &mut App) {
    let started = std::time::Instant::now();
    app.page_tick();
    while app.looks_at_held() {
        assert!(started.elapsed().as_secs() < 20, "yanıt gelmedi");
        app.poll_work();
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
}

#[test]
fn a_package_is_held_and_released_on_its_page() {
    let (mut app, held) = app_that_holds(&[]);
    open(&mut app, PageId::App("btop".into()));
    // Yanıt gelene kadar satır görünmez: ne denecekse bilinerek denir.
    let (hold, free) = ("Sürümünü sabitle", "Sürümü serbest bırak");
    assert!(!names(&app).iter().any(|name| name == hold || name == free));
    answer_held(&mut app);
    let titles = names(&app);
    assert!(titles.iter().any(|name| name == "Güncelle"), "{titles:?}");
    choose(&mut app, hold);
    let text = format!("{:?}", app.page().text);
    assert!(text.contains("btop bu sürümde kalsın mı?"), "{text}");
    assert!(text.contains("güvenlik düzeltmesi"), "{text}");
    assert!(text.contains("sudo apt-mark hold btop"), "{text}");
    enter(&mut app);
    finish(&mut app);
    assert_eq!(*held.lock().unwrap(), ["btop"]);
    assert_eq!(app.work_result(), ("btop bu sürümde kalacak".into(), true));
    // Güncellemelerden hemen düşer.
    open(&mut app, PageId::Updates);
    assert!(!names(&app).iter().any(|name| name == "btop"));

    // İş bitince kurulu programlara yeniden bakıldı.
    install(&mut app, &["btop"]);
    open(&mut app, PageId::App("btop".into()));
    answer_held(&mut app);
    let titles = names(&app);
    assert!(!titles.iter().any(|name| name == "Güncelle" || name == hold));
    choose(&mut app, free);
    enter(&mut app);
    finish(&mut app);
    assert!(held.lock().unwrap().is_empty());
    assert_eq!(app.work_result(), ("btop yine güncellenecek".into(), true));
}

#[test]
fn only_a_package_whose_manager_can_hold_is_offered() {
    let (mut app, _) = app_that_holds(&[]);
    // cargo sürüm tutamaz, elle kurulanın sahibi bilinmez.
    for id in ["aichat", "mosh"] {
        open(&mut app, PageId::App(id.into()));
        answer_held(&mut app);
        let titles = names(&app);
        assert!(!titles.iter().any(|name| name.contains("sabitle")), "{id}");
    }
    // Yönetici yanıt vermediyse de önerilmez.
    app.world.held = Arc::new(|_| Held::default());
    open(&mut app, PageId::App("btop".into()));
    answer_held(&mut app);
    assert!(!names(&app).iter().any(|name| name.contains("sabitle")));
}

#[test]
fn a_held_package_has_no_update() {
    let mut old = outdated(&["btop", "htop"]);
    old.held = Held::with(InstallMethod::Apt, &["btop"]);
    let mut app = app_with_updates();
    app.show_updates(&old);
    open(&mut app, PageId::Updates);
    let titles = names(&app);
    assert!(titles.iter().any(|name| name == "htop"));
    assert!(!titles.iter().any(|name| name == "btop"), "{titles:?}");
}
