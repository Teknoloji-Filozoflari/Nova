//! "Yer aç": hepsini birden ya da tek tek temizlemek.

use super::page_setting::{commands, fact, on, open, row, screen, titles};
use super::page_setup::{finish, fresh, server_app, start, Shared};
use super::*;
use crate::app::pages::{Action, Block, Item, Page, PageId};
use crate::app::work::Goal;
use crate::machine::{Role, System};
use crate::settings::Seen;

const MB: u64 = 1_000_000;

fn space() -> PageId {
    PageId::SettingKind("space".into())
}

/// Flatpak ve Docker'lı, dolmuş bir masaüstü.
fn full() -> Seen {
    let mut seen = fresh();
    seen.present.extend(["flatpak", "docker"].map(String::from));
    seen.unused = Some(vec!["libeski".into(), "libdaha".into()]);
    seen.sizes = [
        ("package-cache", 3200 * MB),
        ("flatpak-unused", 2600 * MB),
        ("old-logs", 0),
        ("unused-packages", 410 * MB),
        ("thumbnails", 290 * MB),
        ("trash", 2100 * MB),
        ("docker-unused", 1400 * MB),
    ]
    .into();
    seen
}

fn desktop(seen: Seen) -> (App, Shared) {
    let (mut app, server) = server_app(seen);
    app.machine.role = Role::Desktop;
    (app, server)
}

fn show(app: &mut App) -> Page {
    app.nav.home();
    app.nav.open(space());
    app.page()
}

/// Sayfanın satırları: ara başlıklar "# …", boyutlar adın yanında.
fn list(page: &Page) -> Vec<String> {
    let line = |item: &Item| match item {
        Item::Heading(text) => format!("# {text}"),
        Item::Row(row) => match &row.amount {
            Some((amount, _)) => format!("{} | {amount}", row.title),
            None => row.title.clone(),
        },
    };
    page.items.iter().map(line).collect()
}

fn result(app: &App) -> (String, bool) {
    let page = app.page();
    let found = page.text.iter().rev().find_map(|block| match block {
        Block::Outcome(text, good) => Some((text.clone(), *good)),
        _ => None,
    });
    found.unwrap_or_else(|| panic!("{:?}", page.text))
}

#[test]
fn what_is_safe_stands_apart_from_what_does_not_come_back() {
    let (mut app, _) = desktop(full());
    let page = show(&mut app);
    assert_eq!(page.path, "ayar/yer");
    assert_eq!(page.title, "Yer aç");
    assert_eq!(
        page.subtitle,
        "10 GB boşaltabilirsin. Belgelerine, fotoğraflarına, indirdiklerine dokunulmaz."
    );
    assert_eq!(
        list(&page),
        [
            "Güvenli olanların hepsi | 6,5 GB",
            "# Tek tek",
            "Paket önbelleği | 3,2 GB",
            "Flatpak artıkları | 2,6 GB",
            "Eski günlükler | temiz",
            "Kullanılmayan paketler | 410 MB",
            "Küçük resimler | 290 MB",
            "# Önce bir bak",
            "Çöp kutusu | 2,1 GB",
            "Docker’ın kullanmadıkları | 1,4 GB",
            "En çok ne yer kaplıyor?",
        ]
    );
    let trash = row(&page, "Çöp kutusu");
    assert_eq!(trash.note, "boşaltınca geri gelmez");
    assert_eq!(trash.action, Action::Open(PageId::Setting("trash".into())));
}

/// Yarısı ölçülmüş toplam yanlış toplamdır.
#[test]
fn the_sum_waits_for_the_whole_look() {
    let mut seen = full();
    seen.whole = false;
    seen.sizes.retain(|id, _| *id == "package-cache");
    let (mut app, _) = desktop(seen);
    let page = show(&mut app);
    assert_eq!(page.subtitle, "Neyi silmek güvenli, ne kadar yer açar?");
    assert_eq!(row(&page, "Güvenli olanların hepsi").amount, None);
    assert!(row(&page, "Paket önbelleği").amount.is_some());

    let mut clean = full();
    clean.sizes.values_mut().for_each(|size| *size = 0);
    clean.unused = Some(Vec::new());
    let (mut app, _) = desktop(clean);
    let page = show(&mut app);
    assert_eq!(
        page.subtitle,
        "Temiz görünüyor. Belgelerine, fotoğraflarına, indirdiklerine dokunulmaz."
    );
}

#[test]
fn a_server_has_no_trash_and_a_tool_that_is_not_there_is_not_cleaned() {
    let (mut app, _) = server_app(fresh());
    let rows = titles(&show(&mut app));
    assert_eq!(
        rows,
        [
            "Güvenli olanların hepsi",
            "Paket önbelleği",
            "Eski günlükler",
            "Kullanılmayan paketler",
            "En çok ne yer kaplıyor?"
        ]
    );
}

/// "İçinde: a, b ve c?." olmaz.
#[test]
fn a_question_inside_a_sentence_loses_its_mark() {
    let (mut app, _) = server_app(fresh());
    app.nav.open(PageId::Settings);
    for row in app.page().rows() {
        assert!(!format!("{:?}", row.detail).contains("?."), "{row:?}");
    }
}

#[test]
fn what_most_people_do_not_have_is_shown_only_when_found() {
    let mut seen = Seen {
        whole: true,
        ..Seen::default()
    };
    let has = |seen: &Seen| {
        let (mut app, _) = on(System::MacOs, seen.clone());
        titles(&show(&mut app)).contains(&"Xcode artıkları".to_string())
    };
    assert!(!has(&seen));
    seen.sizes.insert("xcode-leftovers", 0);
    assert!(!has(&seen));
    seen.sizes.insert("xcode-leftovers", 9000 * MB);
    assert!(has(&seen));
}

#[test]
fn everything_that_will_run_is_written_first() {
    let (mut app, server) = desktop(full());
    let page = open(&mut app, "clean-all");
    assert_eq!(
        commands(&page),
        [
            "sudo apt clean",
            "flatpak uninstall --user --unused -y",
            "sudo apt autoremove --purge -y",
            "rm -rf /home/ayse/.cache/thumbnails",
        ],
        "boş olana komut çalışmaz"
    );
    assert_eq!(fact(&page, "şimdi").as_deref(), Some("6,5 GB yer açılır"));
    assert_eq!(
        fact(&page, "dokunulmaz").as_deref(),
        Some("Çöp kutusu, Docker, belgelerin, indirdiklerin, tarayıcı geçmişin ve parolaların")
    );
    assert_eq!(
        fact(&page, "silinecek").as_deref(),
        Some("libeski, libdaha")
    );
    let rows = titles(&page);
    assert_eq!(rows[..2], ["Temizle", "Tek tek seç"]);
    assert_eq!(row(&page, "Tek tek seç").action, Action::Open(space()));
    assert!(server.lock().unwrap().log.is_empty());
}

#[test]
fn cleaning_tells_how_much_was_freed() {
    let (mut app, server) = desktop(full());
    open(&mut app, "clean-all");
    app.run_action(start(Goal::Apply, "clean-all"));
    finish(&mut app);
    assert_eq!(result(&app), ("6,5 GB boşaldı.".into(), true));
    assert_eq!(server.lock().unwrap().log.len(), 4);
    let rows = titles(&app.page());
    assert!(rows.contains(&"Çöp kutusunu boşalt".into()), "{rows:?}");
    // Bitince yapacak bir şey kalmaz.
    let page = open(&mut app, "clean-all");
    assert_eq!(fact(&page, "şimdi").as_deref(), Some("Temiz"));
    assert!(commands(&page).is_empty(), "{:?}", commands(&page));
}

/// Biri olmazsa öbürleri sürer; sonuç yalnızca olanı söyler.
#[test]
fn one_failure_does_not_stop_the_others() {
    let (mut app, server) = desktop(full());
    server.lock().unwrap().fail = "flatpak";
    open(&mut app, "clean-all");
    app.run_action(start(Goal::Apply, "clean-all"));
    finish(&mut app);
    assert_eq!(server.lock().unwrap().log.len(), 4);
    let (text, good) = result(&app);
    assert!(!good);
    assert!(
        text.starts_with("3,9 GB boşaldı ama olmayan var: Flatpak artıklarını sil. "),
        "{text}"
    );
    let retry = row(&app.page(), "Yeniden dene");
    server.lock().unwrap().fail = "";
    app.run_action(retry.action);
    finish(&mut app);
    assert_eq!(server.lock().unwrap().log.len(), 5, "olanlar yinelenmez");
    assert_eq!(result(&app), ("2,6 GB boşaldı.".into(), true));
}

#[test]
fn when_nothing_worked_nothing_is_promised() {
    let (mut app, server) = desktop(full());
    server.lock().unwrap().fail = " ";
    open(&mut app, "clean-all");
    app.run_action(start(Goal::Apply, "clean-all"));
    finish(&mut app);
    let (text, good) = result(&app);
    assert!(!good && !text.contains("GB"), "{text}");
}

#[test]
fn one_job_tells_it_too() {
    let (mut app, _) = desktop(full());
    open(&mut app, "trash");
    app.run_action(start(Goal::Apply, "trash"));
    finish(&mut app);
    assert_eq!(result(&app), ("2,1 GB boşaldı.".into(), true));
    // Boyutu bilinmeyenin sonucu eskisi gibi söylenir.
    let mut seen = full();
    seen.sizes.remove("docker-unused");
    let (mut app, _) = desktop(seen);
    open(&mut app, "docker-unused");
    app.run_action(start(Goal::Apply, "docker-unused"));
    finish(&mut app);
    assert_eq!(
        result(&app),
        ("Docker’ın kullanmadıkları silindi.".into(), true)
    );
}

/// sudo'su olmayan makinede yalnızca kişinin kendi dosyaları temizlenir.
#[test]
fn without_rights_only_your_own_files_are_cleaned() {
    let mut seen = full();
    seen.can_sudo = false;
    seen.present.remove("sudo");
    let (mut app, _) = desktop(seen);
    let page = open(&mut app, "clean-all");
    assert_eq!(
        commands(&page),
        [
            "flatpak uninstall --user --unused -y",
            "rm -rf /home/ayse/.cache/thumbnails",
        ]
    );
    assert_eq!(
        fact(&page, "atlanacak").as_deref(),
        Some("Yetki gerekiyor: Paket önbelleği, Kullanılmayan paketler")
    );
    assert_eq!(fact(&page, "şimdi").as_deref(), Some("2,8 GB yer açılır"));
}

#[test]
fn windows_folders_are_emptied_by_nova() {
    let mut seen = Seen {
        whole: true,
        user: Some("ayse".into()),
        ..Seen::default()
    };
    seen.places = [
        ("temp", r"C:\T".to_string()),
        ("local", r"C:\L".to_string()),
    ]
    .into();
    seen.sizes = [("temp-files", 900 * MB), ("error-reports", 0)].into();
    let (mut app, server) = on(System::Windows, seen);
    let page = open(&mut app, "clean-all");
    assert_eq!(commands(&page), [r"- C:\T\*"]);
    assert!(!titles(&page).iter().any(|title| title.contains("kopyala")));
    app.run_action(start(Goal::Apply, "clean-all"));
    finish(&mut app);
    assert_eq!(server.lock().unwrap().log, [r"- C:\T\*"]);
    assert_eq!(result(&app), ("900 MB boşaldı.".into(), true));
}

#[test]
fn a_full_disk_leads_here() {
    let mut seen = full();
    seen.disk = Some(95);
    let (mut app, _) = desktop(seen);
    let rows = titles(&open(&mut app, "disk"));
    assert!(
        rows.contains(&"Güvenli olanların hepsini temizle".into()),
        "{rows:?}"
    );
}

#[test]
fn another_system_is_only_shown() {
    let (mut app, _) = desktop(full());
    app.run_action(Action::View(System::Fedora));
    let page = open(&mut app, "clean-all");
    assert!(commands(&page).contains(&"sudo dnf clean packages".into()));
    assert!(!titles(&page).contains(&"Temizle".into()));
}

#[test]
fn the_page_fits_an_ordinary_window() {
    let (mut app, _) = desktop(full());
    show(&mut app);
    let shown = screen(&app, 80, 24);
    assert!(shown.contains("Paket önbelleği"), "{shown}");
    assert!(shown.contains("3,2 GB   indirilmiş kurulum"), "{shown}");
    let narrow = screen(&app, 44, 24);
    assert!(narrow.contains("3,2 GB"), "{narrow}");
}
