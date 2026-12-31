//! "Bir şey bozuldu" ve kurulumdan sonraki güvenlik kontrolü.

use super::page_commands::text_of;
use super::page_setting::{commands, on, open, row, setting, titles};
use super::page_setup::{finish, fresh, log, server_app, start};
use super::pages::{page_app, press, selected, type_text, wait};
use super::*;
use crate::app::pages::{Action, Block, Item, Mark, Page, PageId, Tone};
use crate::app::work::Goal;
use crate::content;
use crate::i18n::Msg;
use crate::machine::{Role, System};
use crate::settings::seen::{Clock, Door, Person, Wall};
use crossterm::event::KeyCode;

fn headings(page: &Page) -> Vec<String> {
    let heading = |item: &Item| match item {
        Item::Heading(text) => Some(text.clone()),
        Item::Row(_) => None,
    };
    page.items.iter().filter_map(heading).collect()
}

fn show(app: &mut App, page: PageId) -> Page {
    app.run_action(Action::Home);
    app.run_action(Action::Open(page));
    app.page()
}

fn outcome(page: &Page) -> (String, bool) {
    let mut found = page.text.iter().filter_map(|block| match block {
        Block::Outcome(text, good) => Some((text.clone(), *good)),
        _ => None,
    });
    found.next().expect("sonuç yazmalı")
}

// ------------------------------------------------------- Bir şey bozuldu

#[test]
fn a_problem_is_chosen_by_its_name() {
    let mut seen = fresh();
    seen.clock = Some(Clock::Synced);
    seen.disk = Some(40);
    let (mut app, _) = server_app(seen);
    let page = show(&mut app, PageId::Repairs);
    assert_eq!(page.path, "onarım");
    assert_eq!(page.title, "Bir şey bozuldu");
    assert_eq!(
        page.subtitle,
        "Sorununu seç. Nova neye bakılacağını sırayla gösterir, çıkan yazıyı açıklar."
    );
    let problems = [
        "İnternet yok",
        "Makine neden kapandı?",
        "SSH ile giremiyorum",
        "Servis açılmıyor",
        "Disk ne kadar dolu?",
        "Paket kurulumu yarım kaldı",
        "Saat yanlış",
    ];
    assert_eq!(titles(&page), problems);
    let repairs = content::settings().repairs.iter();
    let here = repairs.filter(|id| app.has_task(content::settings().task(id).unwrap()));
    for (row, id) in page.rows().iter().zip(here) {
        // Sorununu arayan için makinenin durumu gürültüdür.
        assert_eq!((row.note.as_str(), row.mark), ("", None), "{id}");
        assert_eq!(row.action, Action::Open(setting(id)));
        let why = content::settings().task(id).unwrap().why.pick("tr");
        assert_eq!(text_of(&row.detail), why, "{id}");
    }
}

#[test]
fn the_home_screen_ends_with_what_is_broken() {
    let (app, _) = server_app(fresh());
    let page = app.page();
    let last = *page.rows().last().unwrap();
    assert_eq!(last.title, "Bir şey bozuldu");
    assert_eq!(last.note, "sorununu seç, neye bakacağını gör");
    assert_eq!(last.action, Action::Open(PageId::Repairs));
    assert_eq!(
        text_of(&last.detail),
        "İnternet yok, servis açılmıyor, disk doldu gibi durumlar için sırayla bakılacak yerler."
    );
}

#[test]
fn every_system_has_its_own_problems() {
    let (mut app, _) = server_app(fresh());
    for (system, problems) in [
        (
            System::Windows,
            &[
                "İnternet yok",
                "Makine neden kapandı?",
                "Bir site açılmıyor",
                "Ağ ayarlarını sıfırla",
                "Disk ne kadar dolu?",
                "Windows dosyaları bozuk",
                "Windows Update çalışmıyor",
                "winget çalışmıyor",
            ][..],
        ),
        (
            System::MacOs,
            &[
                "İnternet yok",
                "Makine neden kapandı?",
                "Bir site açılmıyor",
                "Disk ne kadar dolu?",
            ],
        ),
        (
            System::Android,
            &["İnternet yok", "Disk ne kadar dolu?", "Paketler inmiyor"],
        ),
    ] {
        app.run_action(Action::View(system));
        assert_eq!(titles(&show(&mut app, PageId::Repairs)), problems);
    }
}

#[test]
fn the_first_command_that_fails_names_the_problem() {
    let run = |fail| {
        let (mut app, server) = server_app(fresh());
        show(&mut app, PageId::Repairs);
        assert_eq!(selected(&app), "İnternet yok");
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.page().path, "onarım");
        assert_eq!(titles(&app.page())[0], "Çalıştır");
        server.lock().unwrap().fail = fail;
        wait(500);
        press(&mut app, KeyCode::Enter);
        finish(&mut app);
        assert_eq!(log(&server).len(), 4, "hepsine bakılır");
        (outcome(&app.page()), titles(&app.page()))
    };
    let (said, rows) = run("getent");
    assert!(!said.1 && said.0.contains("sorun DNS’te"), "{said:?}");
    assert_eq!(rows, ["Listeye dön", "Yeniden bak"]);
    let (said, _) = run("ip route");
    assert!(!said.1 && said.0.starts_with("Ağa bağlı değilsin."));
    let (said, _) = run("yok");
    assert!(said.1 && said.0.starts_with("İnternet çalışıyor."));
}

#[test]
fn the_list_of_problems_is_what_the_result_goes_back_to() {
    let (mut app, _) = server_app(fresh());
    show(&mut app, PageId::Repairs);
    app.run_action(Action::Open(setting("no-internet")));
    app.run_action(start(Goal::Look, "no-internet"));
    finish(&mut app);
    app.run_action(row(&app.page(), "Listeye dön").action);
    assert_eq!(app.nav.current(), &PageId::Repairs);
}

/// Giremeyen kişi komutu kendi bilgisayarında çalıştırır.
#[test]
fn a_login_problem_is_looked_at_from_the_other_computer() {
    let (mut app, _) = server_app(fresh());
    show(&mut app, PageId::Repairs);
    app.run_action(Action::Open(setting("ssh-fails")));
    let page = app.page();
    assert_eq!(titles(&page)[0], "Komutu kopyala");
    let starts = |row: &&crate::app::pages::Row| matches!(row.action, Action::Start { .. });
    assert!(!page.rows().iter().any(starts));
    assert_eq!(commands(&page), ["ssh -v ayse@sunucu-adresi"]);
}

#[test]
fn a_service_problem_asks_which_service_first() {
    let (mut app, _) = server_app(fresh());
    show(&mut app, PageId::Repairs);
    app.run_action(Action::Open(setting("service-fails")));
    assert_eq!(titles(&app.page()), ["Hangi servis?"]);
}

/// Başka sistemin komutları kopyalanır; o makineye bakılmamıştır.
#[test]
fn another_systems_problems_are_only_read() {
    let (mut app, _) = server_app(fresh());
    app.run_action(Action::View(System::Fedora));
    let page = show(&mut app, PageId::Repairs);
    assert_eq!(titles(&page).len(), 7);
    let warning = "Bu makine Debian 13. Komutu kopyala, Fedora üzerinde çalıştır.";
    assert_eq!(page.subtitle, warning);
    let page = show(&mut app, PageId::Checks);
    assert_eq!(page.subtitle, warning);
    assert!(page
        .rows()
        .iter()
        .all(|row| row.note.is_empty() && row.mark.is_none()));
}

// ---------------------------------------------------- Güvenlik kontrolü

#[test]
fn the_setup_ends_with_the_security_check() {
    let (mut app, _) = server_app(fresh());
    let page = show(&mut app, PageId::Setup);
    assert_eq!(headings(&page), ["Kurulum bitince"]);
    let last = *page.rows().last().unwrap();
    assert_eq!(last.title, "Güvenlik kontrolü yap");
    assert_eq!(last.note, "10 kontrol, yalnızca bakar");
    assert_eq!(last.action, Action::Open(PageId::Checks));
    assert_eq!(
        text_of(&last.detail),
        "Hesaplar, SSH, portlar, günlükler ve yedek. Hiçbir şeyi değiştirmez."
    );
    // Mac'te kendi denetimleri var, Linux masaüstünün listesinde yok.
    app.run_action(Action::View(System::MacOs));
    let page = show(&mut app, PageId::Setup);
    let last = *page.rows().last().unwrap();
    assert_eq!(last.note, "3 kontrol, yalnızca bakar");
    assert_eq!(
        text_of(&last.detail),
        "Güvenlik duvarı, disk şifresi ve yedek. Hiçbir şeyi değiştirmez."
    );
    let page = show(&mut app, PageId::Checks);
    assert_eq!(
        titles(&page),
        [
            "Güvenlik duvarı ve portlar",
            "Disk şifresi",
            "Yedek ve geri yükleme"
        ]
    );
    // Bilgisayarın listesinde sunucu denetlenmez.
    let mut desktop = page_app();
    desktop.machine.role = Role::Desktop;
    let page = show(&mut desktop, PageId::Setup);
    assert!(!page.rows().is_empty() && headings(&page).is_empty());
}

#[test]
fn every_check_tells_what_nova_sees() {
    let mut seen = fresh();
    seen.wall = Some(Wall::Off);
    let (mut app, _) = server_app(seen);
    show(&mut app, PageId::Checks);
    app.page_tick();
    let page = app.page();
    assert_eq!(page.path, "sunucu/kontrol");
    assert_eq!(page.title, "Güvenlik kontrolü");
    assert_eq!(page.rows().len(), 11);
    for row in page.rows() {
        assert!(!row.note.is_empty(), "{}", row.title);
    }
    let wall = row(&page, "Güvenlik duvarı ve portlar");
    assert_eq!(
        (wall.note.as_str(), wall.mark),
        ("Kapalı", Some(Mark::Warn))
    );
    assert_eq!(wall.note_tone, Tone::Warn);
    let docker = row(&page, "Docker kapları");
    assert_eq!(docker.mark, Some(Mark::Done));
}

#[test]
fn a_bad_check_leads_to_its_setting() {
    let mut seen = fresh();
    seen.wall = Some(Wall::Off);
    let (mut app, _) = server_app(seen);
    show(&mut app, PageId::Checks);
    app.run_action(Action::Open(setting("check-firewall")));
    let page = app.page();
    assert_eq!(titles(&page)[0], "Çalıştır");
    let wall = row(&page, "Güvenlik duvarını aç");
    app.run_action(wall.action.clone());
    assert_eq!(app.nav.current(), &setting("firewall"));
    // Buraya listeden gelinmedi: atlama ve ilerleme çizgisi yoktur.
    let page = app.page();
    assert_eq!(page.progress, None);
    assert!(!titles(&page).contains(&"Bu adımı atla".to_string()));
}

/// Çalışacak komutu olmayan kontrol, düğmesiz ve doğru sözle durur.
#[test]
fn a_check_with_nothing_to_look_at_has_nothing_to_run() {
    let (mut app, _) = server_app(fresh());
    for id in ["check-docker", "check-web", "check-backup"] {
        show(&mut app, PageId::Checks);
        app.run_action(Action::Open(setting(id)));
        let rows = titles(&app.page());
        assert!(!rows.is_empty(), "{id}");
        assert!(!rows.contains(&"Çalıştır".to_string()), "{id}: {rows:?}");
    }
}

/// İlk giriş yalnızca bakar; sonra açılan kapı ve eklenen hesap, kullanıcı
/// "biliyorum" diyene kadar söylenir.
#[test]
fn new_doors_and_accounts_are_told_until_they_are_known() {
    let (mut app, _) = server_app(fresh());
    assert_eq!(app.state.file.known, None);
    show(&mut app, PageId::Setup);
    app.page_tick();
    assert_eq!(app.state.file.known, None, "yalnızca kontrol sayfası yazar");
    show(&mut app, PageId::Checks);
    app.page_tick();
    assert!(app.state.file.known.is_some());
    assert_eq!(headings(&app.page()), ["Rapor"]);

    let mut later = fresh();
    for port in [8080, 443] {
        later.doors.push(Door { port, udp: false });
    }
    later.people.push(Person {
        name: "deniz".into(),
        admin: true,
        ..Person::default()
    });
    app.saw(later.clone());
    let page = app.page();
    let heading = "Geçen seferden beri yeni (az önce)";
    assert_eq!(headings(&page), [heading, "Güvenlik kontrolü", "Rapor"]);
    let port = row(&page, "Dışarıya açılan kapı: 443, 8080");
    assert_eq!(port.action, Action::Open(setting("ports")));
    row(&page, "Eklenen hesap: deniz");
    row(&page, "Yönetici olan hesap: deniz");

    let known = row(&page, "Bunları biliyorum").action.clone();
    app.run_action(known);
    assert_eq!(headings(&app.page()), ["Rapor"]);
    // Kapanan kapı söylenmez.
    app.saw(fresh());
    assert_eq!(headings(&app.page()), ["Rapor"]);
    // Eskiyen hâlde yeni bir şey olmadığı da söylenir.
    app.state.file.known.as_mut().unwrap().at -= 3 * 24 * 60 * 60;
    let none = "Geçen seferden beri yeni kapı ya da hesap yok (3 gün önce)";
    assert_eq!(headings(&app.page()), [none, "Rapor"]);
}

/// Rapor kontrollerin hepsini, açık kapıları ve düzeltmeyi yazar; makinenin
/// adını yazmaz. Dosyayı yalnızca sahibi okur.
#[test]
fn the_report_is_written_for_the_owner_alone() {
    let mut seen = fresh();
    seen.wall = Some(Wall::Off);
    seen.name = Some("gizli-makine".into());
    seen.doors = vec![
        Door {
            port: 53,
            udp: true,
        },
        Door {
            port: 22,
            udp: false,
        },
    ];
    let (mut app, _) = server_app(seen);
    let home = std::env::temp_dir().join(format!("nova-rapor-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&home);
    std::fs::create_dir_all(&home).unwrap();
    app.home_dir = home.clone();
    show(&mut app, PageId::Checks);
    app.page_tick();
    let save = row(&app.page(), "Raporu dosyaya yaz").action.clone();
    app.run_action(save);
    let said = app.status_message.replace('\\', "/");
    assert!(
        said.starts_with("Kaydedildi: ~/nova-guvenlik-raporu-"),
        "{said}"
    );
    let files: Vec<_> = std::fs::read_dir(&home).unwrap().flatten().collect();
    assert_eq!(files.len(), 1);
    let text = std::fs::read_to_string(files[0].path()).unwrap();
    for wanted in [
        "# Güvenlik raporu",
        "! Güvenlik duvarı ve portlar: Kapalı",
        "Nova’daki düzeltmesi: Güvenlik duvarını aç",
        "## Dışarıya açık kapılar\n\n22, 53/udp",
    ] {
        assert!(text.contains(wanted), "{wanted}: {text}");
    }
    assert_eq!(
        text.lines().filter(|line| line.starts_with("- ")).count(),
        10
    );
    assert!(!text.contains("gizli-makine"), "{text}");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = files[0].metadata().unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }
    std::fs::remove_dir_all(&home).unwrap();
}

#[test]
fn problems_and_checks_are_found_by_everyday_words() {
    for (typed, wanted) in [
        ("bozuldu", "Bir şey bozuldu"),
        ("çalışmıyor", "Bir şey bozuldu"),
        ("güvenlik kontrolü", "Güvenlik kontrolü yap"),
        ("sunucuyu denetle", "Güvenlik kontrolü yap"),
        ("internet yok", "İnternet yok"),
        ("güvenlik raporu", "Güvenlik kontrolü yap"),
    ] {
        let (mut app, _) = server_app(fresh());
        type_text(&mut app, typed);
        let rows = titles(&app.page());
        let first: Vec<&String> = rows.iter().take(3).collect();
        assert!(first.contains(&&wanted.to_string()), "{typed}: {rows:?}");
    }
}

// ------------------------------------------------------- Silinecekler

/// Neyin silineceği onaydan önce yazar.
#[test]
fn unused_packages_are_named_before_they_go() {
    let mut seen = fresh();
    let names = |count: usize| (0..count).map(|n| format!("libeski{n}")).collect();
    seen.unused = Some(names(3));
    let (mut app, _) = on(System::Debian, seen.clone());
    let text = text_of(&open(&mut app, "unused-packages").text);
    assert!(text.contains("libeski0, libeski1, libeski2"), "{text}");
    let other = text_of(&open(&mut app, "disk").text);
    assert!(!other.contains("libeski"), "{other}");
    app.nav.viewing = Some(System::Fedora);
    let foreign = text_of(&open(&mut app, "unused-packages").text);
    assert!(!foreign.contains("libeski"), "{foreign}");
    // Tek bir adı gizleyen yazı, o addan kısa olmaz.
    seen.unused = Some(names(9));
    let (mut app, _) = on(System::Debian, seen.clone());
    let text = text_of(&open(&mut app, "unused-packages").text);
    assert!(text.contains("libeski7, libeski8"), "{text}");
    seen.unused = Some(names(20));
    let (mut app, _) = on(System::Debian, seen.clone());
    let text = text_of(&open(&mut app, "unused-packages").text);
    assert!(text.contains("libeski7 ve 12 paket daha"), "{text}");
    assert!(!text.contains("libeski8"), "{text}");
    seen.unused = Some(Vec::new());
    let (mut app, _) = on(System::Debian, seen);
    let page = open(&mut app, "unused-packages");
    let label = app.say(Msg::SetRemoves);
    let listed = |block: &Block| matches!(block, Block::Fact { label: own, .. } if own == label);
    assert!(!page.text.iter().any(listed), "{:?}", page.text);
}

/// Komutun neden olmadığı biliniyorsa genel söz yerine o yazar.
#[test]
fn a_repair_that_failed_says_what_to_do() {
    let (mut app, server) = server_app(fresh());
    app.machine.system = System::Arch;
    server.lock().unwrap().fail = "pacman -Dk";
    app.run_action(start(Goal::Apply, "broken-packages"));
    finish(&mut app);
    let (text, good) = outcome(&app.page());
    assert!(!good && text.contains("sudo pacman -S ile kur"), "{text}");
}
