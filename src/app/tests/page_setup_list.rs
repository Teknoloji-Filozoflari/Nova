//! Kurulum listesi, atlanan adımlar ve ana ekrandaki öneriler.

use super::page_commands::text_of;
use super::page_setup::{finish, fresh, person, server_app, settle, start, Shared};
use super::pages::{page_app, press, selected, type_text, wait};
use super::*;
use crate::app::pages::{Action, Block, Item, Mark, Page, PageId, Row, Tone};
use crate::app::work::Goal;
use crate::content;
use crate::i18n::{Language, Msg};
use crate::machine::{Role, System};
use crate::settings::seen::{Daemon, Hardened, Ssh, Updates, Wall};
use crate::settings::Seen;
use crossterm::event::KeyCode;
use ratatui::{backend::TestBackend, Terminal};

fn setting(id: &str) -> PageId {
    PageId::Setting(id.into())
}

fn titles(page: &Page) -> Vec<String> {
    page.rows().iter().map(|row| row.title.clone()).collect()
}

fn headings(page: &Page) -> Vec<String> {
    let heading = |item: &Item| match item {
        Item::Heading(text) => Some(text.clone()),
        Item::Row(_) => None,
    };
    page.items.iter().filter_map(heading).collect()
}

fn row(page: &Page, title: &str) -> Row {
    let rows = page.rows();
    let row = rows.iter().find(|row| row.title == title);
    (*row.unwrap_or_else(|| panic!("{title} yok: {:?}", titles(page)))).clone()
}

/// Kurulum listesi açık olan sunucu.
fn on_list(seen: Seen) -> (App, Shared) {
    let (mut app, server) = server_app(seen);
    app.run_action(Action::Open(PageId::Setup));
    (app, server)
}

/// Listeden açılmış adım.
fn on_step(seen: Seen, id: &str) -> (App, Shared) {
    let (mut app, server) = on_list(seen);
    app.run_action(Action::Open(setting(id)));
    (app, server)
}

/// Adımların satırları; en sondaki güvenlik kontrolü olmadan.
fn steps(page: &Page) -> Vec<&Row> {
    let mut rows = page.rows();
    assert_eq!(rows.pop().unwrap().title, "Güvenlik kontrolü yap");
    rows
}

/// Testin kendi klasörü.
fn scratch_dir(name: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("nova-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    folder
}

/// Bütün adımları bitmiş sunucu.
fn finished() -> Seen {
    let mut seen = fresh();
    seen.updates = Some(Updates {
        all: 0,
        security: 0,
    });
    seen.ssh.password = Some(false);
    seen.wall = Some(Wall::Ufw);
    seen.auto_update = Some(true);
    seen.fail2ban = Some(Daemon::Running);
    seen.hardened = Some(Hardened::Yes);
    seen.zone = Some("Europe/Istanbul".into());
    seen.monitor = Some("btop");
    seen
}

fn with_backup(app: &mut App) {
    app.state.file.backup = Some(crate::config::state::Backup {
        place: "/mnt/yedek".into(),
        at: super::super::now_secs(),
    });
}

/// Yalnızca root'u olan, anahtarı barındırıcının koyduğu makine.
fn rented() -> Seen {
    let mut seen = fresh();
    seen.root = true;
    seen.me = "root".into();
    seen.user = None;
    seen.people = Vec::new();
    seen.root_keys = vec!["ssh-ed25519 AAAAkok ev".into()];
    seen
}

fn screen(app: &App, width: u16, height: u16) -> String {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    terminal.draw(|f| crate::ui::draw(f, app)).unwrap();
    let buffer = terminal.backend().buffer();
    let line = |y| -> String { (0..width).map(|x| buffer[(x, y)].symbol()).collect() };
    let lines: Vec<String> = (0..height).map(|y| line(y).trim_end().into()).collect();
    lines.join("\n")
}

// ------------------------------------------------------------------- Liste

#[test]
fn the_steps_are_numbered_and_tell_how_they_are_now() {
    let mut seen = fresh();
    seen.zone = Some("UTC".into());
    seen.auto_update = Some(false);
    seen.fail2ban = Some(Daemon::Missing);
    seen.hardened = Some(Hardened::No);
    let (app, _) = on_list(seen);
    let page = app.page();
    assert_eq!(page.path, "sunucu");
    assert_eq!(page.title, "Sunucumu kur ve koru");
    assert_eq!(
        page.subtitle,
        "Sırayla git. Her adımı önce anlatır, sen onaylayınca yapar."
    );
    assert!(page.numbered);
    assert_eq!(page.progress, Some((2, 11)));
    let said: Vec<(Mark, &str, &str, Tone)> = steps(&page)
        .iter()
        .map(|row| (row.mark.unwrap(), &*row.title, &*row.note, row.note_tone))
        .collect();
    let (good, warn, dim) = (Tone::Good, Tone::Warn, Tone::Dim);
    assert_eq!(
        said,
        [
            (
                Mark::Urgent(1),
                "Sistemi güncelle",
                "14 güncelleme, 13 tanesi güvenlik",
                warn
            ),
            (
                Mark::Done,
                "Kendi kullanıcını aç",
                "ayse hesabı var, yetkili",
                good
            ),
            (Mark::Done, "SSH anahtarını ekle", "1 anahtar tanımlı", good),
            (
                Mark::Urgent(4),
                "Parolayla girişi kapat",
                "Parolayla girilebiliyor",
                warn
            ),
            (Mark::Urgent(5), "Güvenlik duvarını aç", "Kapalı", warn),
            (Mark::Number(6), "Otomatik güncellemeyi aç", "Kapalı", dim),
            (
                Mark::Number(7),
                "Deneme saldırılarını engelle",
                "Kurulu değil",
                dim
            ),
            (
                Mark::Number(8),
                "Çekirdek ayarlarını sıkılaştır",
                "Varsayılan ayarlarda",
                dim
            ),
            (
                Mark::Number(9),
                "Saat dilimi ve makine adı",
                "UTC, debian",
                dim
            ),
            (
                Mark::Number(10),
                "Yedek al, geri yüklemeyi dene",
                "Kayıtlı yedek yok",
                dim
            ),
            (Mark::Number(11), "Sunucunu izle", "İzleme aracı yok", dim),
        ]
    );
    // Seçili adımın altında neden gerektiği yazar.
    let first = row(&page, "Sistemi güncelle");
    assert!(text_of(&first.detail).starts_with("Yeni kurulan sistemde bile"));
    assert_eq!(first.action, Action::Open(setting("update")));
}

#[test]
fn numbers_stand_under_each_other_and_the_line_shows_the_progress() {
    let (app, _) = on_list(fresh());
    let screen = screen(&app, 80, 24);
    let line = |wanted: &str| {
        let mut lines = screen.lines();
        lines.find(|line| line.contains(wanted)).unwrap()
    };
    let place = |title: &str| {
        let line = line(title);
        line.char_indices()
            .position(|(at, _)| line[at..].starts_with(title))
    };
    assert!(line("Sistemi güncelle").starts_with("  ▌  1 "), "{screen}");
    assert!(line("Sunucunu izle").starts_with("    11 "), "{screen}");
    assert_eq!(place("Sistemi güncelle"), place("Sunucunu izle"));
    assert!(line("━").trim_end().ends_with("2/11"), "{screen}");
}

#[test]
fn an_urgent_step_has_a_yellow_number() {
    let (app, _) = on_list(fresh());
    let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
    terminal.draw(|f| crate::ui::draw(f, &app)).unwrap();
    let buffer = terminal.backend().buffer();
    let color = |title: &str| {
        let line = |y: u16| -> String { (0..80).map(|x| buffer[(x, y)].symbol()).collect() };
        let y = (0..24).find(|y| line(*y).contains(title)).unwrap();
        let x = (4..7)
            .rev()
            .find(|x| buffer[(*x, y)].symbol() != " ")
            .unwrap();
        buffer[(x, y)].fg
    };
    assert_ne!(color("Güvenlik duvarını aç"), color("Sunucunu izle"));
    assert_ne!(color("Güvenlik duvarını aç"), color("SSH anahtarını ekle"));
}

#[test]
fn the_list_opens_on_the_next_step() {
    let mut seen = fresh();
    seen.updates = Some(Updates::default());
    let (mut app, _) = on_list(seen);
    assert_eq!(selected(&app), "Parolayla girişi kapat", "ilk üçü tamam");
    // Yalnızca bakıp dönen kaldığı satıra gelir.
    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.nav.current(), &setting("firewall"));
    press(&mut app, KeyCode::Esc);
    assert_eq!(selected(&app), "Güvenlik duvarını aç");
}

/// Makineye bakılırken açılan liste, bilgiler geldikçe sıradaki adımı seçer.
#[test]
fn an_untouched_list_follows_the_look() {
    let (mut app, server) = on_list(fresh());
    assert_eq!(selected(&app), "Sistemi güncelle");
    server.lock().unwrap().seen.updates = Some(Updates::default());
    wait(30_000);
    app.look_around();
    settle(&mut app);
    assert_eq!(selected(&app), "Parolayla girişi kapat");
    // Kullanıcı gezindiyse seçimi yerinden oynamaz.
    press(&mut app, KeyCode::Down);
    server.lock().unwrap().seen = finished();
    wait(30_000);
    app.look_around();
    settle(&mut app);
    assert_eq!(selected(&app), "Güvenlik duvarını aç");
}

/// Durum yazan sayfalara girilince makineye yeniden bakılır.
#[test]
fn the_list_looks_at_the_machine_when_it_is_opened() {
    let (mut app, server) = server_app(fresh());
    app.page_tick();
    wait(30_000);
    let looks = server.lock().unwrap().looks;
    app.run_action(Action::Open(PageId::Setup));
    app.page_tick();
    settle(&mut app);
    assert_eq!(server.lock().unwrap().looks, looks + 1);
}

#[test]
fn before_the_first_look_nothing_is_called_done() {
    let mut app = page_app();
    app.run_action(Action::Open(PageId::Setup));
    let page = app.page();
    assert_eq!(steps(&page).len(), 11);
    assert_eq!(page.progress, None);
    assert_eq!(selected(&app), "Sistemi güncelle");
    assert_eq!(row(&page, "Güvenlik duvarını aç").note, "");
}

#[test]
fn when_everything_is_done_the_list_says_so() {
    let (mut app, _) = on_list(finished());
    with_backup(&mut app);
    let page = app.page();
    assert_eq!(page.progress, Some((11, 11)));
    assert!(steps(&page).iter().all(|row| row.mark == Some(Mark::Done)));
    assert_eq!(selected(&app), "Güvenlik kontrolü yap");
    app.nav.home();
    let home = row(&app.page(), "Sunucumu kur ve koru");
    assert_eq!(home.note, "hepsi tamam");
}

#[test]
fn a_computer_has_its_own_list() {
    let (mut app, _) = server_app(fresh());
    app.machine.role = Role::Desktop;
    let home = row(&app.page(), "Bilgisayarımı hazırla");
    assert!(text_of(&home.detail).starts_with("Yeni bilgisayarda sırayla yapılacak 6 iş."));
    app.run_action(home.action);
    let page = app.page();
    assert_eq!(page.path, "hazırlık");
    assert_eq!(page.title, "Bilgisayarımı hazırla");
    assert_eq!(
        titles(&page),
        [
            "Sistemi güncelle",
            "Güvenlik duvarını aç",
            "Otomatik güncellemeyi aç",
            "Flathub mağazasını ekle",
            "Yedek al, geri yüklemeyi dene",
            "SSD bakımını aç",
        ]
    );
}

#[test]
fn other_systems_have_their_own_list() {
    for (system, title, count) in [
        (System::Windows, "Bilgisayarımı hazırla", 3),
        (System::MacOs, "Bilgisayarımı hazırla", 5),
        (System::Android, "Termux’u hazırla", 3),
    ] {
        let mut seen = Seen::default();
        seen.present.extend(["winget".into(), "brew".into()]);
        let (mut app, _) = server_app(seen);
        app.machine.system = system;
        app.machine.role = Role::Desktop;
        app.show_pages();
        let home = row(&app.page(), title);
        assert_eq!(home.note, format!("{count} adım"), "{system:?}");
        app.run_action(home.action);
        assert_eq!(app.page().title, title);
    }
}

/// Paket yöneticisi bilinmeyen Linux'ta sırayla yapılacak liste yoktur.
#[test]
fn unknown_linux_has_no_list() {
    for system in [System::OpenSuse, System::Linux] {
        let (mut app, _) = server_app(fresh());
        app.machine.system = system;
        app.show_pages();
        let titles = titles(&app.page());
        assert!(titles.contains(&"Ayar değiştir".into()), "{system:?}");
        for missing in ["Sunucumu kur ve koru", "Bilgisayarımı hazırla"] {
            assert!(!titles.contains(&missing.into()), "{system:?}");
        }
        assert!(headings(&app.page()).is_empty(), "{system:?}");
    }
}

/// Başka bir sistemin adımlarına bakılır; bu makinenin durumu ona yazılmaz.
#[test]
fn another_systems_steps_are_only_shown() {
    let (mut app, _) = server_app(fresh());
    app.machine.role = Role::Desktop;
    app.nav.viewing = Some(System::Fedora);
    let home = app.page();
    assert!(headings(&home).is_empty(), "başka sistem için öneri yok");
    assert_eq!(row(&home, "Sunucumu kur ve koru").note, "11 adım");
    app.run_action(Action::Open(PageId::Setup));
    let page = app.page();
    assert_eq!(page.progress, None);
    // Burada onaylanacak bir şey yoktur.
    assert_eq!(
        page.subtitle,
        "Bu makine Debian 13. Komutu kopyala, Fedora üzerinde çalıştır."
    );
    for (at, row) in steps(&page).iter().enumerate() {
        assert_eq!(row.mark, Some(Mark::Number(at + 1)), "{}", row.title);
        assert_eq!(row.note, "", "{}", row.title);
    }
    assert_eq!(selected(&app), "Sistemi güncelle");
    app.run_action(Action::Open(setting("firewall")));
    let page = app.page();
    assert_eq!(page.progress, None);
    assert_eq!(titles(&page), ["Komutları kopyala"]);
}

// ------------------------------------------------------------------ Atlama

#[test]
fn a_step_can_be_skipped_and_taken_back() {
    let (mut app, _) = on_step(fresh(), "firewall");
    let page = app.page();
    assert_eq!(page.progress, Some((2, 11)), "adımda da görünür");
    assert_eq!(
        titles(&page),
        ["Uygula", "Komutları kopyala", "Bu adımı atla"]
    );
    let skip = row(&page, "Bu adımı atla");
    assert_eq!(skip.verb, Msg::PageKeySkip);
    app.run_action(skip.action);

    // Listeye dönülür; atlanan adım geçilmiş sayılır.
    assert_eq!(app.nav.current(), &PageId::Setup);
    let page = app.page();
    let skipped = row(&page, "Güvenlik duvarını aç");
    assert_eq!(skipped.note, "atlandı");
    assert_eq!(
        (skipped.note_tone, skipped.mark),
        (Tone::Dim, Some(Mark::Number(5)))
    );
    assert_eq!(page.progress, Some((3, 11)));
    assert!(!app.passed("update") && app.passed("firewall"));

    app.run_action(skipped.action);
    let page = app.page();
    assert_eq!(
        titles(&page),
        ["Uygula", "Komutları kopyala", "Atlamayı geri al"]
    );
    app.run_action(row(&page, "Atlamayı geri al").action);
    assert_eq!(app.nav.current(), &setting("firewall"), "sayfada kalınır");
    assert!(titles(&app.page()).contains(&"Bu adımı atla".into()));
    assert_eq!(app.page().progress, Some((2, 11)));
}

#[test]
fn skipping_selects_the_step_after_it() {
    let (mut app, _) = on_list(fresh());
    for (step, after) in [
        ("Sistemi güncelle", "Parolayla girişi kapat"),
        ("Parolayla girişi kapat", "Güvenlik duvarını aç"),
    ] {
        assert_eq!(selected(&app), step);
        // Kullanıcının elle seçtiği satır da geride kalır.
        press(&mut app, KeyCode::Down);
        press(&mut app, KeyCode::Up);
        wait(500);
        press(&mut app, KeyCode::Enter);
        app.run_action(row(&app.page(), "Bu adımı atla").action);
        assert_eq!(selected(&app), after);
    }
}

#[test]
fn skipped_steps_are_remembered() {
    let folder = scratch_dir("atlanan");
    let file = folder.join("state.toml");
    let (mut app, _) = on_step(fresh(), "backup");
    app.state.path = Some(file.clone());
    app.run_action(Action::Skip("backup".into()));
    let saved = crate::config::state::load_state(&file);
    assert!(saved.warning.is_none());
    assert!(saved.state.skipped_steps.contains("backup"));
    app.run_action(Action::Unskip("backup".into()));
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(!text.contains("skipped_steps"), "{text}");
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn a_skip_that_cannot_be_saved_is_told() {
    let folder = scratch_dir("atlanan-yazilmaz");
    let (mut app, _) = on_step(fresh(), "backup");
    // Durum dosyasının yerinde klasör var.
    app.state.path = Some(folder.clone());
    app.run_action(Action::Skip("backup".into()));
    assert!(Language::is_error_message(&app.status_message));
    assert!(app.passed("backup"), "bu oturumda geçerlidir");
    std::fs::remove_dir_all(folder).unwrap();
}

/// Sonradan yapılan iş artık atlanmış değildir: güncellemeyi bir kez atlayan,
/// ileride çıkan güvenlik güncellemesinden de haberdar olur.
#[test]
fn a_skip_ends_when_the_step_gets_done() {
    let (mut app, server) = on_step(fresh(), "update");
    app.run_action(Action::Skip("update".into()));
    assert!(app.passed("update"));
    let look = |app: &mut App, updates| {
        server.lock().unwrap().seen.updates = Some(updates);
        wait(30_000);
        app.look_around();
        settle(app);
    };
    look(&mut app, Updates::default());
    assert!(app.passed("update"));
    let new = Updates {
        all: 2,
        security: 1,
    };
    look(&mut app, new);
    assert!(!app.passed("update"));
    assert!(app.state.file.skipped_steps.is_empty());
}

#[test]
fn a_held_enter_skips_nothing() {
    let (mut app, _) = on_step(fresh(), "firewall");
    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Down);
    assert_eq!(selected(&app), "Bu adımı atla");
    wait(500);
    press(&mut app, KeyCode::Enter);
    assert!(app.passed("firewall"));
    // Aynı basış listede açılan sayfadaki işi başlatmaz.
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Enter);
    assert!(app.work.is_none());
}

/// Ayarlardan açılan sayfa bir adım değil, ayardır.
#[test]
fn only_a_step_of_the_list_can_be_skipped() {
    let (mut app, _) = server_app(fresh());
    app.nav.open(PageId::SettingKind("network".into()));
    app.run_action(Action::Open(setting("firewall")));
    let page = app.page();
    assert_eq!(page.progress, None);
    assert_eq!(titles(&page), ["Uygula", "Komutları kopyala"]);
    // Adımın önce istediği iş listede yoksa atlanamaz.
    let mut seen = fresh();
    seen.ssh = Ssh::default();
    let (mut app, _) = on_step(seen, "ssh-key");
    app.run_action(Action::Open(setting("ssh-server")));
    let page = app.page();
    assert!(!titles(&page).contains(&"Bu adımı atla".into()));
    assert!(page.progress.is_some());
    // Biten adım da atlanmaz.
    let (app, _) = on_step(fresh(), "user");
    assert!(!titles(&app.page()).contains(&"Bu adımı atla".into()));
}

/// Listedeyken aranıp bulunan ayar, listeden değil sonuçlardan açılır.
#[test]
fn a_setting_found_from_the_list_is_a_result() {
    let (mut app, _) = on_list(fresh());
    type_text(&mut app, "güvenlik duvarı");
    assert_eq!(selected(&app), "Güvenlik duvarını aç");
    press(&mut app, KeyCode::Enter);
    let page = app.page();
    assert_eq!(page.progress, None);
    assert_eq!(titles(&page), ["Uygula", "Komutları kopyala"]);
    press(&mut app, KeyCode::Esc);
    assert!(app.nav.searching(), "sonuçlara dönülür");
}

// ------------------------------------------------------------ Sıradaki adım

#[test]
fn after_a_step_the_next_one_comes_first() {
    let mut seen = fresh();
    seen.ssh.password = Some(false);
    let (mut app, server) = on_step(seen, "monitor");
    server.lock().unwrap().seen.monitor = Some("btop");
    app.run_action(start(Goal::Apply, "monitor"));
    finish(&mut app);
    let page = app.page();
    assert_eq!(page.path, "sunucu");
    assert_eq!(
        page.progress,
        Some((4, 11)),
        "komutları değil adımları sayar"
    );
    assert_eq!(titles(&page), ["Sıradaki adım", "Geri al", "Listeye dön"]);
    let next = row(&page, "Sıradaki adım");
    // Son adımdan sonra baştaki yapılmamış adıma dönülür.
    assert_eq!(next.note, "Sistemi güncelle");
    assert_eq!(next.verb, Msg::PageKeyOpen);
    app.run_action(next.action);
    assert_eq!(app.nav.current(), &setting("update"));
    // Geri dönünce sonuç değil liste gelir.
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.nav.current(), &PageId::Setup);
}

#[test]
fn after_the_firewall_you_try_to_log_in_before_going_on() {
    let mut seen = fresh();
    seen.updates = Some(Updates::default());
    let (mut app, _) = on_step(seen, "ssh-password");
    app.run_action(start(Goal::Apply, "ssh-password"));
    finish(&mut app);
    let page = app.page();
    assert_eq!(titles(&page), ["Girebildim", "Giremedim, geri al"]);
    let fine = row(&page, "Girebildim");
    assert_eq!(fine.note, "sıradaki: güvenlik duvarını aç");
    assert_eq!(fine.verb, Msg::PageKeyNext);
    app.run_action(fine.action);
    assert_eq!(app.nav.current(), &setting("firewall"));

    // Yapılacak adım kalmadıysa listeye dönülür.
    let mut seen = finished();
    seen.wall = Some(Wall::Off);
    let (mut app, _) = on_step(seen, "firewall");
    with_backup(&mut app);
    app.run_action(start(Goal::Apply, "firewall"));
    finish(&mut app);
    let fine = row(&app.page(), "Girebildim");
    assert_eq!(fine.note, "listeye dön");
    app.run_action(fine.action);
    assert_eq!(app.nav.current(), &PageId::Setup);
    assert_eq!(app.page().progress, Some((11, 11)));
}

/// Dışarıda bırakabilecek iş arkada biterken de girmeyi denemesi istenir.
#[test]
fn a_risky_step_that_ends_elsewhere_still_asks_to_try() {
    let (mut app, _) = on_step(fresh(), "firewall");
    app.run_action(start(Goal::Apply, "firewall"));
    app.run_action(Action::List);
    finish(&mut app);
    assert_eq!(app.nav.current(), &PageId::Setup);
    assert_eq!(
        app.status_message,
        "✓ Güvenlik duvarını aç: Açık. Bu pencereyi kapatma. Yeni bir pencereden ssh ile girmeyi dene."
    );
    app.nav.home();
    assert!(titles(&app.page())[0].contains("Güvenlik duvarını aç"));
}

/// Biten adımdan sonra listeye dönen, sıradaki adımı seçili bulur.
#[test]
fn the_list_moves_on_after_a_step_is_done() {
    let (mut app, _) = on_list(fresh());
    for _ in 0..4 {
        press(&mut app, KeyCode::Down);
    }
    wait(500);
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.nav.current(), &setting("firewall"));
    wait(500);
    press(&mut app, KeyCode::Enter);
    finish(&mut app);
    app.run_action(Action::List);
    assert_eq!(app.nav.current(), &PageId::Setup);
    assert_eq!(selected(&app), "Sistemi güncelle");
    // Olmayan adım yerinde bekler.
    let (mut app, server) = on_list(fresh());
    press(&mut app, KeyCode::End);
    press(&mut app, KeyCode::Up);
    press(&mut app, KeyCode::Enter);
    server.lock().unwrap().fail = "btop";
    app.run_action(start(Goal::Apply, "monitor"));
    finish(&mut app);
    assert!(!titles(&app.page()).contains(&"Sıradaki adım".into()));
    app.run_action(Action::List);
    assert_eq!(selected(&app), "Sunucunu izle");
}

/// Komutları hatasız biten ama olmayan adım bitmiş sayılmaz.
#[test]
fn a_step_that_changed_nothing_does_not_lead_on() {
    let (mut app, server) = on_step(fresh(), "firewall");
    server.lock().unwrap().deaf = true;
    app.run_action(start(Goal::Apply, "firewall"));
    finish(&mut app);
    assert!(!app.setting_outcome().1);
    assert_eq!(row(&app.page(), "Girebildim").note, "listeye dön");
    let (mut app, _) = on_step(fresh(), "monitor");
    app.run_action(start(Goal::Apply, "monitor"));
    finish(&mut app);
    assert!(!app.setting_outcome().1);
    assert_eq!(
        titles(&app.page()),
        ["Listeye dön", "Yeniden dene", "Geri al"]
    );
}

/// Saatini UTC bırakan, bitirdiği adıma yeniden yollanmaz.
#[test]
fn a_step_does_not_lead_to_itself() {
    let mut seen = finished();
    seen.zone = Some("UTC".into());
    let (mut app, _) = on_step(seen, "clock");
    with_backup(&mut app);
    app.run_action(Action::Open(setting("zone")));
    app.setup.answers.insert("zone".into(), "UTC".into());
    app.run_action(start(Goal::Apply, "zone"));
    finish(&mut app);
    assert!(app.setting_outcome().1, "istediği oldu");
    assert_eq!(titles(&app.page()), ["Listeye dön"]);
}

/// Önce yapılması gereken iş bitince onu isteyen adıma dönülür.
#[test]
fn after_what_had_to_be_first_you_go_back_to_the_step() {
    let mut seen = fresh();
    seen.ssh = Ssh::default();
    seen.people = vec![crate::settings::seen::Person {
        keys: Some(0),
        ..person("ayse")
    }];
    let (mut app, server) = on_step(seen, "ssh-key");
    let first = row(&app.page(), "Önce: SSH ile girişi aç");
    app.run_action(first.action);
    assert_eq!(app.nav.current(), &setting("ssh-server"));
    server.lock().unwrap().seen.ssh = fresh().ssh;
    app.run_action(start(Goal::Apply, "ssh-server"));
    finish(&mut app);
    let next = row(&app.page(), "Sıradaki adım");
    assert_eq!(next.note, "SSH anahtarını ekle");
    app.run_action(next.action);
    assert_eq!(app.nav.current(), &setting("ssh-key"));
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.nav.current(), &PageId::Setup);
}

/// Saat dilimi ve makine adı tek adımın iki parçasıdır.
#[test]
fn a_step_with_two_parts_goes_to_its_other_part_first() {
    let mut seen = fresh();
    seen.zone = Some("UTC".into());
    seen.name = Some("localhost".into());
    let (mut app, server) = on_step(seen, "clock");
    let page = app.page();
    assert!(titles(&page).contains(&"Bu adımı atla".into()), "{page:?}");
    let answer = |app: &mut App, task: &str, value: &str| {
        app.run_action(Action::Open(PageId::Answer(task.into())));
        let (task, value) = (task.into(), value.into());
        app.run_action(Action::Answer { task, value });
    };
    app.run_action(Action::Open(setting("zone")));
    answer(&mut app, "zone", "Europe/Istanbul");
    server.lock().unwrap().seen.zone = Some("Europe/Istanbul".into());
    app.run_action(start(Goal::Apply, "zone"));
    finish(&mut app);
    let next = row(&app.page(), "Sıradaki adım");
    assert_eq!(next.action, Action::Step("name".into()));
    app.run_action(next.action);

    answer(&mut app, "name", "ev");
    server.lock().unwrap().seen.name = Some("ev".into());
    app.run_action(start(Goal::Apply, "name"));
    finish(&mut app);
    let next = row(&app.page(), "Sıradaki adım");
    assert_eq!(next.action, Action::Step("backup".into()));
}

/// Ayarlardan uygulanan işin sonunda sıradaki adım gösterilmez.
#[test]
fn the_next_step_belongs_to_the_list() {
    let (mut app, server) = server_app(fresh());
    app.nav.open(PageId::SettingKind("services".into()));
    app.run_action(Action::Open(setting("monitor")));
    server.lock().unwrap().seen.monitor = Some("btop");
    app.run_action(start(Goal::Apply, "monitor"));
    finish(&mut app);
    let page = app.page();
    assert_eq!(titles(&page), ["Listeye dön", "Geri al"]);
    assert_ne!(page.progress, Some((3, 11)));
}

/// Listeden aranıp kurulan uygulama bir adım değildir.
#[test]
fn an_app_installed_from_the_list_keeps_its_own_progress() {
    let (mut app, _) = on_list(fresh());
    type_text(&mut app, "ncdu");
    assert!(app.nav.searching());
    let page = app.page();
    let found = page.rows();
    let found = found
        .iter()
        .find(|row| matches!(row.action, Action::Open(PageId::App(_))))
        .unwrap();
    app.run_action(found.action.clone());
    assert_eq!(app.page().progress, None);
    assert!(!titles(&app.page()).contains(&"Bu adımı atla".into()));
}

// -------------------------------------------------------------- Ana ekran

#[test]
fn home_suggests_at_most_two_urgent_steps() {
    let (app, _) = server_app(fresh());
    let page = app.page();
    assert_eq!(
        headings(&page),
        ["Nova’nın önerisi, önce bunları yap", "Kendin seç"]
    );
    assert_eq!(
        titles(&page)[..3],
        [
            "Sistemi güncelle",
            "Parolayla girişi kapat",
            "Sunucumu kur ve koru"
        ]
    );
    let first = row(&page, "Sistemi güncelle");
    assert_eq!(first.note, "5 dakika");
    assert_eq!((first.note_tone, first.mark), (Tone::Dim, Some(Mark::Warn)));
    assert!(text_of(&first.detail).starts_with("Yeni kurulan sistemde bile"));
    assert_eq!(first.action, Action::Open(setting("update")));
    assert_eq!(selected(&app), "Sistemi güncelle");
    let list = row(&page, "Sunucumu kur ve koru");
    assert_eq!(list.note, "11 adım, 2 tanesi tamam");
    assert_eq!(
        text_of(&list.detail),
        "Yeni sunucuda sırayla yapılacak 11 iş. Yarıda bırakırsan kaldığın yerden sürer."
    );
}

#[test]
fn one_suggestion_is_told_as_one() {
    let mut seen = finished();
    seen.wall = Some(Wall::Off);
    let (app, _) = server_app(seen);
    let page = app.page();
    assert_eq!(
        headings(&page),
        ["Nova’nın önerisi, önce bunu yap", "Kendin seç"]
    );
    assert_eq!(titles(&page)[0], "Güvenlik duvarını aç");
}

#[test]
fn without_a_suggestion_there_are_no_headings() {
    let (app, _) = server_app(finished());
    let page = app.page();
    assert!(headings(&page).is_empty());
    assert_eq!(titles(&page)[0], "Sunucumu kur ve koru");
    // Acil olmayan adım önerilmez, listede bekler.
    assert_eq!(
        row(&page, "Sunucumu kur ve koru").note,
        "11 adım, 10 tanesi tamam"
    );
}

/// Parolayla giriş, anahtar eklenmeden kapatılamaz: önce anahtar önerilir.
#[test]
fn what_has_to_be_first_is_suggested_first() {
    let mut seen = fresh();
    seen.people[0].keys = Some(0);
    seen.updates = Some(Updates::default());
    seen.wall = Some(Wall::Ufw);
    let (app, _) = server_app(seen);
    assert_eq!(titles(&app.page())[0], "SSH anahtarını ekle");

    let (app, _) = server_app(rented());
    assert_eq!(
        titles(&app.page())[..2],
        ["Sistemi güncelle", "Kendi kullanıcını aç"]
    );
}

#[test]
fn a_suggestion_waits_for_the_whole_look() {
    let mut app = page_app();
    let mut seen = fresh();
    seen.whole = false;
    app.world.look = Arc::new(move |_, tell| tell(seen.clone()));
    app.look_around();
    settle(&mut app);
    let page = app.page();
    assert!(headings(&page).is_empty());
    assert_eq!(row(&page, "Sunucumu kur ve koru").note, "11 adım");
}

/// İstenmeyen öneri kapatılabilir; onun yüzünden önerilen de gelmez.
#[test]
fn a_suggestion_can_be_turned_down() {
    let mut seen = finished();
    seen.people[0].keys = Some(0);
    seen.ssh.password = Some(true);
    let (mut app, _) = server_app(seen);
    assert_eq!(selected(&app), "SSH anahtarını ekle");
    press(&mut app, KeyCode::Enter);
    let page = app.page();
    assert_eq!(page.progress, None, "listeden açılmadı");
    let last = page.rows().last().map(|row| (*row).clone()).unwrap();
    assert_eq!(last.title, "Bunu bir daha önerme");
    assert_eq!(last.action, Action::Skip("ssh-key".into()));
    app.run_action(last.action);
    assert_eq!(app.nav.current(), &PageId::Home);
    let page = app.page();
    assert!(headings(&page).is_empty(), "{:?}", titles(&page));
    // Listede hâlâ duruyor.
    app.run_action(Action::Open(PageId::Setup));
    assert_eq!(row(&app.page(), "SSH anahtarını ekle").note, "atlandı");
    assert_eq!(selected(&app), "Parolayla girişi kapat");
}

#[test]
fn a_step_being_done_is_not_suggested_again() {
    let (mut app, server) = server_app(fresh());
    let (sender, receiver) = std::sync::mpsc::channel::<()>();
    let gate = std::sync::Mutex::new(receiver);
    app.world.run = Arc::new(move |_, _, _| {
        let _ = gate.lock().unwrap().recv();
        Ok(None)
    });
    app.run_action(start(Goal::Apply, "update"));
    app.run_action(Action::Home);
    assert_eq!(titles(&app.page())[1], "Parolayla girişi kapat");
    assert_eq!(headings(&app.page()).len(), 2);
    drop(sender);
    server.lock().unwrap().seen.updates = Some(Updates::default());
    finish(&mut app);
}

/// Atlanan adımlar da geçilmiş sayılır ama "tamam" denmez.
#[test]
fn skipped_steps_are_not_called_done() {
    let (mut app, _) = server_app(finished());
    app.run_action(Action::Skip("backup".into()));
    assert_eq!(
        row(&app.page(), "Sunucumu kur ve koru").note,
        "bitti, 1 adım atlandı"
    );
}

// ------------------------------------------------------------------ Arama

#[test]
fn the_list_is_found_by_what_people_type() {
    for wanted in [
        "sunucu kur",
        "ilk adımlar",
        "sunucu güvenliği",
        "server setup",
    ] {
        let (mut app, _) = server_app(fresh());
        type_text(&mut app, wanted);
        // Ayarların başında; ondan önce en çok bir türün sonuçları vardır.
        let page = app.page();
        let rows = page.rows();
        let found = rows
            .iter()
            .position(|row| row.action == Action::Open(PageId::Setup));
        assert!(
            found.is_some_and(|at| at < 4),
            "{wanted}: {:?}",
            titles(&page)
        );
        let settings = rows.iter().find(|row| is_setting(row));
        assert_eq!(
            settings.unwrap().action,
            Action::Open(PageId::Setup),
            "{wanted}"
        );
    }
}

fn is_setting(row: &Row) -> bool {
    let Action::Open(page) = &row.action else {
        return false;
    };
    matches!(
        page,
        PageId::Setup | PageId::Setting(_) | PageId::SettingKind(_)
    )
}

/// Aramadan çıkan ayar satırında adım numarası yazmaz.
#[test]
fn found_settings_have_no_step_number() {
    let (mut app, _) = on_list(fresh());
    type_text(&mut app, "güvenlik duvarı");
    let page = app.page();
    let wall = row(&page, "Güvenlik duvarını aç");
    assert_eq!(wall.mark, Some(Mark::Warn));
}

/// Listenin bütün adımları kurulum içeriğindendir ve hepsi açılır.
#[test]
fn every_step_opens() {
    for list in [&content::settings().setup, &content::settings().desktop] {
        for id in list {
            let (mut app, _) = server_app(fresh());
            if list == &content::settings().desktop {
                app.machine.role = Role::Desktop;
            }
            app.run_action(Action::Open(PageId::Setup));
            app.run_action(Action::Open(setting(id)));
            let page = app.page();
            assert!(!page.rows().is_empty(), "{id}");
            assert!(page.progress.is_some(), "{id}");
            assert!(matches!(page.text[0], Block::Title(_)), "{id}");
        }
    }
}
