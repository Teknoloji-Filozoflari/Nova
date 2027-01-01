//! Masaüstü uygulamaları: kur, kurulu olanları gör, kaldır.

use super::page_apps::{names, row_of};
use super::page_work::finish;
use super::pages::{page_app, press, type_text};
use super::*;
use crate::app::pages::{Action, Block, Item, Mark, PageId};
use crate::app::work::{Goal, Problem, Step};
use crate::desktop::{Program, Source};
use crate::i18n::Msg;
use crate::machine::{Role, System};
use crate::store::way::InstallHost;
use crossterm::event::KeyCode;
use std::sync::Mutex;

pub(super) type Shared<T> = Arc<Mutex<T>>;

fn program(name: &str, source: Source, package: &str, app: Option<&str>) -> Program {
    Program {
        name: name.into(),
        source,
        package: package.into(),
        app: app.map(String::from),
    }
}

pub(super) fn vlc() -> Program {
    program("VLC", Source::Apt, "vlc", Some("vlc"))
}

fn scanner() -> Program {
    program("Belge Tarayıcı", Source::Apt, "simple-scan", None)
}

/// Debian masaüstü; kurulu olanlar ve çalışan komutlar testin elindedir.
pub(super) fn desk(installed: Vec<Program>) -> (App, Shared<Vec<Program>>, Shared<Vec<String>>) {
    let mut app = page_app();
    app.machine.role = Role::Desktop;
    let here = Arc::new(Mutex::new(installed));
    let log = Shared::<Vec<String>>::default();
    let (seen, said) = (Arc::clone(&here), Arc::clone(&log));
    app.world.desktop = Arc::new(move |_, _| seen.lock().unwrap().clone());
    app.world.run = Arc::new(move |step: &Step, _, _| {
        said.lock().unwrap().push(match step {
            Step::Fetch(download) => format!("indir {}", download.file),
            Step::Clear(_) => "temizle".into(),
            step => step.shown().unwrap_or_default(),
        });
        Ok(None)
    });
    (app, here, log)
}

/// Sayfayı açar ve kurulu olanların bulunmasını bekler.
pub(super) fn open(app: &mut App, page: PageId) {
    app.run_action(Action::Open(page));
    app.page_tick();
    settle(app);
}

fn settle(app: &mut App) {
    let started = std::time::Instant::now();
    while app.looking_for_programs() {
        assert!(started.elapsed().as_secs() < 20, "bakış bitmedi");
        app.poll_work();
        std::thread::sleep(Duration::from_millis(1));
    }
}

fn text_on(app: &App) -> String {
    format!("{:?}", app.page().text)
}

fn commands_on(app: &App) -> Vec<String> {
    let page = app.page();
    let commands = page.text.iter().filter_map(|block| match block {
        Block::Command(text) => Some(text.clone()),
        _ => None,
    });
    commands.collect()
}

fn app_page(id: &str) -> PageId {
    PageId::DesktopApp(id.into())
}

fn confirm(goal: Goal, id: &str) -> Action {
    Action::Open(PageId::Confirm {
        goal,
        ids: vec![id.into()],
    })
}

#[test]
fn the_store_leads_to_apps_with_windows() {
    let (mut app, ..) = desk(vec![vlc(), scanner()]);
    open(&mut app, PageId::Store);
    let ours = row_of(&app, "Teknoloji Filozofları");
    assert!(ours.note.contains("Dilhane, İzlek"), "{}", ours.note);
    let row = row_of(&app, app.say(Msg::DeskTitle));
    assert_eq!(row.action, Action::Open(PageId::Desktop));

    open(&mut app, PageId::Desktop);
    let here = row_of(&app, app.say(Msg::DeskHere));
    assert_eq!(here.count, Some(2));
    // Bizim uygulamalarımız ilk türdür.
    let kinds = &names(&app)[1..];
    assert_eq!(kinds[..2], ["Teknoloji Filozofları", "Tarayıcılar"]);

    // Uygulamalarım sayfasından da gidilir.
    app.nav.open(PageId::Apps);
    let row = row_of(&app, app.say(Msg::DeskHere));
    assert_eq!(row.action, Action::Open(PageId::Programs));
}

#[test]
fn our_apps_are_listed_with_what_runs_on_a_server() {
    let (mut app, ..) = desk(Vec::new());
    app.saw(crate::settings::Seen::default());
    open(&mut app, PageId::DesktopKind("ours".into()));
    let found = names(&app);
    let ours = [
        "Dilhane",
        "İzlek",
        "Piksel Atölyesi",
        "Piksel Nonogram",
        "Veri Ufku",
        "SQL Atlası",
    ];
    assert_eq!(found[..6], ours);
    assert!(app
        .page()
        .items
        .contains(&Item::Heading(app.say(Msg::DeskServer).into())));
    for task in ["dilhane", "izlek", "sahife"] {
        let page = PageId::Setting(format!("server-{task}"));
        let page = Action::Open(page);
        assert!(app.page().rows().iter().any(|row| row.action == page));
    }
    // Uygulamanın kendi sayfasından da sunucuya kurulur.
    app.nav.open(app_page("izlek"));
    row_of(&app, "İzlek’i sunucuna kur");

    // Sunucuda pencereli uygulama yoktur, sunucu uygulamaları vardır.
    app.machine.role = Role::Server;
    app.nav.open(PageId::Store);
    assert!(!names(&app).contains(&app.say(Msg::DeskTitle).to_string()));
    let ours = row_of(&app, "Teknoloji Filozofları");
    assert_eq!(
        ours.action,
        Action::Open(PageId::DesktopKind("ours".into()))
    );
    app.nav.open(PageId::DesktopKind("ours".into()));
    assert_eq!(app.page().rows().len(), 3, "{:?}", names(&app));
}

#[test]
fn a_preview_says_so() {
    let (mut app, ..) = desk(Vec::new());
    open(&mut app, PageId::DesktopKind("ours".into()));
    let word = app.say(Msg::DeskPreview);
    assert!(row_of(&app, "Veri Ufku").note.contains(word));
    assert!(!row_of(&app, "Dilhane").note.contains(word));
    open(&mut app, app_page("veri-ufku"));
    let text = text_on(&app);
    assert!(text.contains(app.say(Msg::DeskPreviewNote)), "{text}");
}

#[test]
fn a_web_page_is_opened_and_never_installed() {
    let (mut app, ..) = desk(Vec::new());
    app.world.visit = |url| {
        assert_eq!(url, "https://teknoloji-filozoflari.github.io/SQL-Atlasi");
        Ok(())
    };
    open(&mut app, app_page("sql-atlasi"));
    assert_eq!(names(&app), [app.say(Msg::DeskVisit)]);
    let visit = row_of(&app, app.say(Msg::DeskVisit));
    app.run_action(visit.action);
    let site = "teknoloji-filozoflari.github.io/SQL-Atlasi";
    let told = app.say_with(Msg::DeskVisited, &[("site", site)]);
    assert_eq!(app.status_message, told);

    // Tarayıcı açılmadıysa nedeni söylenir.
    app.world.visit = |_| Err("xdg-open yok".into());
    let visit = row_of(&app, app.say(Msg::DeskVisit));
    app.run_action(visit.action);
    let told = app.status_message.clone();
    assert!(told.contains("xdg-open yok"), "{told}");
}

#[test]
fn an_appimage_is_installed_and_removed_without_a_password() {
    let (mut app, here, log) = desk(Vec::new());
    app.machine.system = System::Arch;
    app.install_host = InstallHost::elsewhere(System::Arch);
    open(&mut app, app_page("veri-ufku"));
    assert!(commands_on(&app).is_empty());
    let text = text_on(&app);
    assert!(text.contains(app.say(Msg::DeskImageNote)), "{text}");
    let install = row_of(&app, app.say(Msg::AppInstall));
    assert_eq!(install.note, app.say(Msg::StoreNoPassword));
    here.lock().unwrap().push(program(
        "Veri_Ufku",
        Source::AppImage,
        "veri-ufku",
        Some("veri-ufku"),
    ));
    app.run_action(install.action);
    finish(&mut app);
    settle(&mut app);
    assert_eq!(log.lock().unwrap()[0], "indir Veri_Ufku-x86_64.AppImage");

    app.nav.open(app_page("veri-ufku"));
    let text = text_on(&app);
    assert!(text.contains("AppImage"), "{text}");
    app.run_action(row_of(&app, app.say(Msg::AppUninstall)).action);
    let text = text_on(&app);
    let deletes = app.say_with(Msg::ConfirmDiscard, &[("names", "Veri_Ufku")]);
    assert!(text.contains(&deletes), "{text}");
}

/// Oyunun kendi Arch tarifi pacman paketi kurar. Nova'nın "Güncelle"si onun
/// yanına bir de AppImage koyardı.
#[test]
fn a_copy_from_another_package_is_known_but_not_updated() {
    let (mut app, here, _) = desk(Vec::new());
    app.machine.system = System::Arch;
    app.install_host = InstallHost::elsewhere(System::Arch);
    let update = app.say(Msg::AppUpdate).to_string();
    let copy = |source, package: &str| {
        let game = crate::content::desktop().app("piksel-atolyesi").unwrap();
        let known = source == Source::AppImage || game.is_package(package);
        assert!(known, "{package}");
        program("Piksel Atölyesi", source, package, Some("piksel-atolyesi"))
    };
    *here.lock().unwrap() = vec![copy(Source::Pacman, "piksel-atolyesi-bin")];
    open(&mut app, app_page("piksel-atolyesi"));
    assert!(names(&app).contains(&app.say(Msg::AppUninstall).to_string()));
    assert!(!names(&app).contains(&update), "{:?}", names(&app));

    let (mut app, here, _) = desk(Vec::new());
    app.machine.system = System::Arch;
    app.install_host = InstallHost::elsewhere(System::Arch);
    *here.lock().unwrap() = vec![copy(Source::AppImage, "piksel-atolyesi")];
    open(&mut app, app_page("piksel-atolyesi"));
    assert!(names(&app).contains(&update), "{:?}", names(&app));
}

#[test]
fn an_app_is_installed_with_the_command_on_its_page() {
    let (mut app, here, log) = desk(Vec::new());
    open(&mut app, app_page("vlc"));
    assert_eq!(commands_on(&app), ["sudo apt install -y vlc"]);
    let install = row_of(&app, app.say(Msg::AppInstall));
    here.lock().unwrap().push(vlc());
    app.run_action(install.action);
    finish(&mut app);
    settle(&mut app);
    assert_eq!(*log.lock().unwrap(), ["sudo apt install -y vlc"]);
    let text = text_on(&app);
    assert!(text.contains("VLC kuruldu"), "{text}");
    assert!(text.contains(app.say(Msg::DeskFindLinux)), "{text}");

    // Makineye yeniden bakıldı: sayfası artık kaldırmayı gösterir.
    app.nav.open(app_page("vlc"));
    assert!(text_on(&app).contains(app.say(Msg::FactInstalled)));
    let remove = row_of(&app, app.say(Msg::AppUninstall));
    assert_eq!(remove.action, confirm(Goal::Remove, "apt:vlc"));
    assert!(!names(&app).contains(&app.say(Msg::AppInstall).to_string()));
}

#[test]
fn our_app_is_downloaded_first_and_can_be_renewed() {
    let (mut app, here, log) = desk(Vec::new());
    open(&mut app, app_page("dilhane"));
    let install = row_of(&app, app.say(Msg::AppInstall));
    app.run_action(install.action);
    finish(&mut app);
    settle(&mut app);
    let ran = std::mem::take(&mut *log.lock().unwrap());
    assert_eq!(ran.len(), 3, "{ran:?}");
    assert_eq!(
        (&*ran[0], &*ran[2]),
        ("indir Dilhane-Debian-Ubuntu.deb", "temizle")
    );
    assert!(ran[1].contains("apt install -y"), "{ran:?}");

    // Depoda olmadığından sistem güncellemesiyle yenilenmez.
    let program = program("Dilhane", Source::Apt, "english-desk", Some("dilhane"));
    here.lock().unwrap().push(program);
    app.look_at_programs_again();
    open(&mut app, app_page("dilhane"));
    let update = row_of(&app, app.say(Msg::AppUpdate));
    assert_eq!(update.action, confirm(Goal::Update, "desktop:dilhane"));
    app.run_action(update.action);
    let text = text_on(&app);
    assert!(text.contains("Nova indirip doğrular: Dilhane"), "{text}");
}

/// İndirilen dosya, kurulum olmasa da diskte kalmaz.
#[test]
fn a_failed_install_leaves_no_file_behind() {
    let (mut app, _, log) = desk(Vec::new());
    let run = Arc::clone(&app.world.run);
    app.world.run = Arc::new(move |step, line, stop| {
        run(step, line, stop)?;
        match step.shown() {
            Some(_) => Err(Problem::Exit(Some(100))),
            None => Ok(None),
        }
    });
    let id = "desktop:dilhane".to_string();
    app.run_action(Action::Start {
        goal: Goal::Install,
        ids: vec![id],
    });
    finish(&mut app);
    assert!(text_on(&app).contains("Dilhane kurulamadı"));
    assert_eq!(log.lock().unwrap().last().unwrap(), "temizle");
    // Silinmiş dosyayı kuran komut kopyalatılmaz.
    assert!(!names(&app).contains(&app.say(Msg::AppCopyCommand).to_string()));
}

#[test]
fn anything_installed_can_be_removed_after_a_question() {
    let (mut app, here, log) = desk(vec![vlc(), scanner()]);
    app.world.ask = |question| {
        (question.last() == Some(&"simple-scan"))
            .then(|| "Remv simple-scan [1]\nRemv task-desktop [2]\n".into())
    };
    open(&mut app, PageId::Programs);
    assert_eq!(names(&app)[..2], ["VLC", "Belge Tarayıcı"]);
    // Tanınan uygulamanın kendi sayfası vardır.
    assert_eq!(row_of(&app, "VLC").action, Action::Open(app_page("vlc")));
    app.run_action(row_of(&app, "Belge Tarayıcı").action);
    let remove = row_of(&app, app.say(Msg::AppUninstall));
    assert_eq!(remove.action, confirm(Goal::Remove, "apt:simple-scan"));

    app.run_action(remove.action);
    let text = text_on(&app);
    assert!(text.contains("Belge Tarayıcı kaldırılsın mı?"), "{text}");
    assert!(text.contains("task-desktop"), "birlikte gidecekler: {text}");
    assert_eq!(commands_on(&app), ["sudo apt remove -y simple-scan"]);
    // Silen satır seçili gelmez.
    assert_eq!(names(&app)[0], app.say(Msg::WorkCancel));
    let yes = row_of(&app, app.say(Msg::AppUninstall));
    here.lock().unwrap().retain(|p| p.package != "simple-scan");
    app.run_action(yes.action);
    finish(&mut app);
    settle(&mut app);
    assert_eq!(*log.lock().unwrap(), ["sudo apt remove -y simple-scan"]);
    assert!(text_on(&app).contains("Belge Tarayıcı kaldırıldı"));
    app.nav.open(PageId::Programs);
    assert_eq!(names(&app)[..1], ["VLC"]);
    assert!(!names(&app).contains(&"Belge Tarayıcı".to_string()));
}

#[test]
fn an_app_installed_twice_is_removed_one_at_a_time() {
    let flatpak = program("VLC", Source::Flatpak, "org.videolan.VLC", Some("vlc"));
    let (mut app, ..) = desk(vec![vlc(), flatpak]);
    open(&mut app, app_page("vlc"));
    let page = app.page();
    let removes = page.rows().into_iter().filter_map(|row| match &row.action {
        Action::Open(PageId::Confirm { ids, .. }) => Some((ids[0].clone(), row.note.clone())),
        _ => None,
    });
    let removes: Vec<_> = removes.collect();
    assert_eq!(removes[0].0, "apt:vlc");
    assert_eq!(removes[1].0, "flatpak:org.videolan.VLC");
    assert_ne!(removes[0].1, removes[1].1, "hangisi olduğu yazmıyor");
}

#[test]
fn apps_with_windows_are_found_by_typing() {
    let (mut app, ..) = desk(vec![scanner(), vlc()]);
    open(&mut app, PageId::Store);
    app.nav.home();
    type_text(&mut app, "dilhane");
    assert_eq!(app.page().rows()[0].title, "Dilhane");
    app.nav.home();
    type_text(&mut app, "tarayıcı");
    let found = names(&app);
    assert!(found.contains(&"Belge Tarayıcı".to_string()), "{found:?}");
    app.nav.home();
    type_text(&mut app, "vlc");
    let row = row_of(&app, "VLC");
    assert_eq!(row.mark, Some(Mark::Done));
    press(&mut app, KeyCode::Enter);
    app.nav.home();
    for query in ["program kaldır", "uygulama sil", "kurulu programlar"] {
        app.nav.home();
        type_text(&mut app, query);
        assert_eq!(
            app.page().rows()[0].title,
            app.say(Msg::DeskHere),
            "{query}"
        );
    }
}

#[test]
fn another_system_is_only_looked_at() {
    let (mut app, ..) = desk(vec![vlc()]);
    open(&mut app, PageId::Store);
    app.nav.viewing = Some(System::Windows);
    app.nav.open(PageId::Desktop);
    assert!(!names(&app).contains(&app.say(Msg::DeskHere).to_string()));
    app.nav.open(app_page("vlc"));
    let command = "winget install -e --id VideoLAN.VLC -s winget";
    assert_eq!(commands_on(&app), [command]);
    let found = names(&app);
    assert!(!found.contains(&app.say(Msg::AppInstall).to_string()));
    assert!(!found.contains(&app.say(Msg::AppUninstall).to_string()));
    app.nav.viewing = Some(System::Android);
    app.nav.open(PageId::Store);
    assert!(!names(&app).contains(&app.say(Msg::DeskTitle).to_string()));
    assert!(!names(&app).contains(&"Teknoloji Filozofları".to_string()));
}

#[test]
fn a_mac_without_homebrew_is_told_so() {
    let (mut app, _, log) = desk(Vec::new());
    app.machine.system = System::MacOs;
    app.install_host = crate::store::way::InstallHost::elsewhere(System::MacOs);
    app.install_host.no_brew = true;
    app.nav.open(app_page("vlc"));
    assert!(text_on(&app).contains(app.say(Msg::StoreNeedsBrew)));
    app.run_action(row_of(&app, app.say(Msg::AppInstall)).action);
    assert_eq!(app.nav.current(), &PageId::Setting("homebrew".into()));
    assert!(log.lock().unwrap().is_empty());
}

#[test]
fn an_empty_list_says_whether_it_is_still_looking() {
    let (mut app, ..) = desk(Vec::new());
    app.nav.open(PageId::Programs);
    app.page_tick();
    assert!(text_on(&app).contains(app.say(Msg::DeskLooking)));
    settle(&mut app);
    assert!(text_on(&app).contains(app.say(Msg::DeskNone)));
}
