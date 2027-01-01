//! Ortak arama: yazınca ayarlar, uygulamalar, komutlar ve konular birlikte
//! gelir.

use super::page_apps::{install, row_of};
use super::page_commands::text_of;
use super::pages::{press, selected, type_text, wait};
use super::*;
use crate::app::pages::{Action, Item, Mark, PageId, Row};
use crate::machine::{Role, System};
use crossterm::event::KeyCode;
use ratatui::backend::TestBackend;
use ratatui::Terminal;

const APPS: &str = "Uygulamalar";
const COMMANDS: &str = "Komutlar";
const TOPICS: &str = "Konular";
const ELSEWHERE: &str = "Başka sistemin komutları";

/// Bir başlık ve altındaki satırlar.
type Group = (String, Vec<Row>);

fn page_app() -> App {
    let mut app = super::pages::page_app();
    app.world.find = |_| Some("/usr/bin/x".into());
    app
}

fn groups(app: &App) -> Vec<Group> {
    let mut groups: Vec<Group> = Vec::new();
    for item in app.page().items {
        match item {
            Item::Heading(text) => groups.push((text, Vec::new())),
            Item::Row(row) => {
                let group = groups.last_mut().expect("sonuç bir başlığın altında durur");
                group.1.push(*row);
            }
        }
    }
    groups
}

fn search(app: &mut App, query: &str) -> Vec<Group> {
    app.nav.search(query.into());
    groups(app)
}

/// Başlığın altındaki satırların adları; başlık yoksa boş.
fn under(groups: &[Group], heading: &str) -> Vec<String> {
    let group = groups.iter().find(|(name, _)| name == heading);
    let rows = group.into_iter().flat_map(|(_, rows)| rows);
    rows.map(|row| row.title.clone()).collect()
}

fn titles(groups: &[Group]) -> Vec<Vec<String>> {
    let names = |rows: &Vec<Row>| rows.iter().map(|row| row.title.clone()).collect();
    groups.iter().map(|(_, rows)| names(rows)).collect()
}

#[test]
fn everyday_words_find_the_command() {
    let mut app = page_app();
    for (query, wanted) in [
        ("disk dolu", "df"),
        ("güvenlik duvarı", "ufw"),
        ("dosya bul", "find"),
        ("şifre değiştir", "passwd"),
        ("klasör boyutu", "du"),
        ("açık portlar", "ss"),
        ("ip adresim ne", "ip"),
        ("servisi yeniden başlat", "systemctl"),
        ("süreci öldür", "kill"),
        ("dosya sil", "rm"),
        ("arşiv aç", "tar"),
        ("sunucuyu kapat", "shutdown"),
        ("kullanıcı ekle", "useradd"),
        // Örneklerin adları da aranır.
        ("makinenin adını değiştir", "hostnamectl"),
        ("saat doğru mu", "timedatectl"),
        ("kullanıcıyı yönetici yap", "usermod"),
        ("web sitesine izin ver", "ufw"),
        ("çöken servisler", "systemctl"),
        ("açılışı ne yavaşlatıyor", "systemd-analyze"),
        ("izin değiştir", "chmod"),
        ("internet çalışıyor mu", "ping"),
        ("günlüklere bak", "journalctl"),
        ("dosyanın adını değiştir", "mv"),
        ("klasörü kopyala", "cp"),
        ("dosyada kelime ara", "grep"),
        ("sunucuya bağlan", "ssh"),
        ("paket kur", "apt"),
    ] {
        let found = search(&mut app, query);
        let commands = under(&found, COMMANDS);
        assert!(
            commands.iter().take(3).any(|name| name == wanted),
            "{query}: {wanted} ilk üçte yok: {commands:?}"
        );
    }
}

#[test]
fn a_firewall_search_starts_with_the_easy_tool() {
    let mut app = page_app();
    let found = search(&mut app, "güvenlik duvarı");
    assert_eq!(under(&found, COMMANDS)[0], "ufw");
    let all = titles(&found).concat();
    assert!(!all.contains(&"shred".to_string()), "{all:?}");
}

#[test]
fn everyday_words_find_the_app() {
    let mut app = page_app();
    for (query, wanted) in [
        ("htop", "htop"),
        ("sistem izle", "bottom"),
        ("parola yöneticisi", "pass"),
        ("dosya yöneticisi", "yazi"),
        ("trafik", "iftop"),
        ("video indir", "yt-dlp"),
        ("not al", "nb"),
        ("hava durumu", "wego"),
        ("yazım yanlışı", "codespell"),
        ("internet hızı", "speedtest-cli"),
        ("wi-fi", "nmcli (NetworkManager)"),
        ("pil", "TLP"),
        ("satranç", "chess-tui"),
        ("takvim", "calcurse"),
    ] {
        let found = search(&mut app, query);
        let apps = under(&found, APPS);
        assert!(
            apps.iter().take(4).any(|name| name == wanted),
            "{query}: {wanted} yok: {apps:?}"
        );
    }
}

#[test]
fn the_name_of_an_app_brings_the_app_first() {
    let mut app = page_app();
    for name in ["htop", "tmux", "fzf"] {
        let found = search(&mut app, name);
        assert_eq!(found[0].0, APPS, "{name}");
        assert_eq!(under(&found, APPS)[0], name);
        assert_eq!(under(&found, COMMANDS)[0], name, "komutu da gelir");
    }
}

#[test]
fn letters_and_case_do_not_matter() {
    let mut app = page_app();
    let mut same = |a: &str, b: &str| {
        let (a, b) = (search(&mut app, a), search(&mut app, b));
        assert!(!a.is_empty());
        assert_eq!(a, b);
    };
    same("sistem", "SİSTEM");
    same("güvenlik duvarı", "guvenlik duvari");
    same("güvenlik duvarı", "GÜVENLİK DUVARI");
    same("ağ", "AĞ");
    same("disk", "  disk ");
}

#[test]
fn words_with_the_same_meaning_find_the_same() {
    let mut app = page_app();
    let mut same = |a: &str, b: &str| {
        let (a, b) = (search(&mut app, a), search(&mut app, b));
        assert!(!a.is_empty());
        assert_eq!(titles(&a), titles(&b));
    };
    same("şifre", "parola");
    same("şifre", "password");
    same("güvenlik duvarı", "firewall");
    same("servis", "hizmet");
}

#[test]
fn small_words_are_not_searched() {
    let mut app = page_app();
    let plain = search(&mut app, "disk dolu");
    assert_eq!(search(&mut app, "disk nasıl dolu"), plain);
    assert_eq!(search(&mut app, "disk dolu mu"), plain);
    // Yazılan tek söz küçükse yine aranır: "ne" ile "neovim" yazılıyordur.
    let found = search(&mut app, "ne");
    assert!(!found.is_empty());
}

#[test]
fn a_word_that_means_nothing_does_not_hide_the_rest() {
    let mut app = page_app();
    let plain = search(&mut app, "disk dolu");
    assert_eq!(search(&mut app, "disk dolu eyvah"), plain);
}

#[test]
fn nothing_found_is_said_plainly() {
    let mut app = page_app();
    app.nav.search("qwxqwx".into());
    let page = app.page();
    assert_eq!(page.results, Some(0));
    assert!(page.items.is_empty());
    assert_eq!(
        text_of(&page.text),
        "Bununla eşleşen bir şey yok. Daha kısa yazmayı dene."
    );
}

#[test]
fn each_kind_shows_three_and_opens_the_rest() {
    let mut app = page_app();
    type_text(&mut app, "dosya");
    let found = groups(&app);
    let total = app.page().results.unwrap();
    let mut hidden = 0;
    for (heading, rows) in &found {
        let more = rows.last().unwrap();
        if let Some(n) = more.title.strip_suffix(" sonuç daha") {
            assert_eq!(rows.len(), 4, "{heading}");
            let n: usize = n.parse().unwrap();
            assert!(n > 1, "tek sonuç gizlenmez");
            hidden += n;
        } else {
            assert!(rows.len() <= 4, "{heading}");
        }
    }
    let shown: usize = found.iter().map(|(_, rows)| rows.len()).sum();
    let mores = found.iter().filter(|(_, rows)| {
        let more = rows.last().unwrap();
        more.title.ends_with("sonuç daha")
    });
    assert_eq!(total, shown - mores.count() + hidden);

    // Enter o türün hepsini açar, Esc geri getirir.
    let more = |rows: &Vec<Row>| rows.last().unwrap().title.ends_with("sonuç daha");
    let (heading, rows) = found.iter().find(|(_, rows)| more(rows)).unwrap();
    let more = rows.last().unwrap().clone();
    let n: usize = more.title.split(' ').next().unwrap().parse().unwrap();
    app.run_action(more.action);
    let opened = groups(&app);
    assert_eq!(opened.len(), 1);
    assert_eq!(&opened[0].0, heading);
    assert_eq!(opened[0].1.len(), 3 + n);
    assert_eq!(app.nav.query, "dosya");
    press(&mut app, KeyCode::Esc);
    assert_eq!(groups(&app), found);
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.nav.query, "");
}

#[test]
fn results_carry_no_lesson_numbers_or_counts() {
    let mut app = page_app();
    for query in ["paket", "ders", "sunucu", "program kur"] {
        for (_, rows) in search(&mut app, query) {
            for row in rows {
                assert!(!matches!(row.mark, Some(Mark::Number(_))), "{}", row.title);
                assert_eq!(row.count, None, "{}", row.title);
            }
        }
    }
}

#[test]
fn a_command_of_another_system_says_whose_it_is() {
    let mut app = page_app();
    let found = search(&mut app, "Get-Process");
    let (heading, rows) = found.last().unwrap();
    assert_eq!(heading, ELSEWHERE);
    assert_eq!(rows[0].title, "Get-Process");
    assert!(rows[0].note.starts_with("Windows: "), "{}", rows[0].note);
    app.run_action(rows[0].action.clone());
    let page = app.page();
    let text = text_of(&page.text);
    assert!(text.contains("Windows"), "{text}");
    // Listeleri de bir satır ötede.
    let look = row_of(&app, "Windows için bak");
    assert_eq!(look.action, Action::View(System::Windows));

    // Her dağıtımda olan komut Debian'ın değil, Linux'undur.
    app.run_action(Action::View(System::Windows));
    let found = search(&mut app, "chmod");
    let row = &found.last().unwrap().1[0];
    assert!(row.note.starts_with("Linux: "), "{}", row.note);
    app.run_action(row.action.clone());
    let look = row_of(&app, "Debian için bak");
    assert_eq!(look.action, Action::View(System::Debian));
    app.run_action(look.action);

    // Tam adı yazılmadıkça buradaki komutlara karışmaz.
    let found = search(&mut app, "paket kur");
    assert!(under(&found, ELSEWHERE).is_empty());
    let found = search(&mut app, "dnf");
    let rows = &found.iter().find(|(name, _)| name == ELSEWHERE).unwrap().1;
    assert_eq!(rows[0].title, "dnf");
    assert!(rows[0].note.starts_with("Fedora: "), "{}", rows[0].note);
}

#[test]
fn the_page_you_are_on_comes_first() {
    let mut app = page_app();
    let from = |app: &mut App, page: PageId| {
        app.nav.home();
        app.nav.open(page);
        search(app, "disk")[0].0.clone()
    };
    assert_eq!(from(&mut app, PageId::Store), APPS);
    assert_eq!(from(&mut app, PageId::Apps), APPS);
    assert_eq!(from(&mut app, PageId::Commands), COMMANDS);
    assert_eq!(from(&mut app, PageId::Topics), TOPICS);
}

#[test]
fn an_installed_app_opens_with_enter() {
    let mut app = page_app();
    install(&mut app, &["htop"]);
    app.nav.search("htop".into());
    let row = row_of(&app, "htop");
    assert_eq!(row.mark, Some(Mark::Done));
    assert!(matches!(&row.action, Action::Launch { id, .. } if id == "htop"));
    assert_eq!(row.info, Some(Action::Open(PageId::App("htop".into()))));

    let row = row_of(search_page_of(&mut app, "tmux"), "tmux");
    assert_eq!(row.mark, None);
    assert_eq!(row.action, Action::Open(PageId::App("tmux".into())));
}

fn search_page_of<'a>(app: &'a mut App, query: &str) -> &'a App {
    app.nav.search(query.into());
    app
}

#[test]
fn nova_itself_is_found_by_everyday_words() {
    let mut app = page_app();
    for (query, wanted) in [
        ("tema", "Nova’nın teması"),
        ("renk", "Nova’nın teması"),
        ("koyu", "Nova’nın teması"),
        ("dil", "Nova’nın dili"),
        ("english", "English"),
        ("windows", "Windows için bak"),
        ("sistem değiştir", "Sistem değiştir"),
        ("nova güncelle", "Nova’yı güncelle"),
        ("masaüstü", "Masaüstü olarak kullan"),
        ("yardım", "Yardım"),
        ("çalışma klasörü", "Uygulamaların açıldığı klasör"),
    ] {
        let found = search(&mut app, query);
        let nova = under(&found, "Nova");
        assert_eq!(nova.first().map(String::as_str), Some(wanted), "{query}");
    }
    // Sayfalar da adıyla bulunur.
    install(&mut app, &["htop"]);
    for (query, heading, wanted) in [
        ("güncellemeler", APPS, "Güncellemeler"),
        ("hazır setler", APPS, "Hazır setler"),
        ("kendi aracım", APPS, "Kendi aracını ekle"),
        ("program ekle", APPS, "Kendi aracını ekle"),
        ("kopya kağıdı", TOPICS, "Kopya kâğıdım"),
        ("ders", TOPICS, "Derslere baştan başla"),
    ] {
        let found = search(&mut app, query);
        let rows = under(&found, heading);
        assert!(rows.contains(&wanted.to_string()), "{query}: {rows:?}");
    }
}

#[test]
fn choosing_a_result_does_what_the_row_does() {
    let mut app = page_app();
    type_text(&mut app, "english");
    assert_eq!(selected(&app), "English");
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.ui_lang().id(), "en");
    assert_eq!(app.nav.query, "english", "arama açık kalır");

    app.nav.home();
    type_text(&mut app, "free space");
    let found = groups(&app);
    assert_eq!(found[0].0, "Commands", "{:?}", titles(&found));
    assert_eq!(selected(&app), "df");
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.nav.current(), &PageId::Command("df".into()));
    assert_eq!(app.nav.query, "");
}

#[test]
fn a_renewed_list_is_searched_at_once() {
    let mut app = page_app();
    assert!(search(&mut app, "zumbara").is_empty());
    let mut entries = app.store.entries().to_vec();
    entries[0].name = "Zumbara".into();
    let store = crate::store::Store::from_entries(entries).unwrap();
    app.use_store(store);
    assert_eq!(under(&groups(&app), APPS), ["Zumbara"]);
}

#[test]
fn the_search_follows_the_system_and_its_job() {
    let mut app = page_app();
    app.nav.viewing = Some(System::Windows);
    let found = search(&mut app, "süreç");
    assert_eq!(under(&found, COMMANDS)[0], "Get-Process");
    let apps = under(&found, APPS);
    assert!(!apps.contains(&"htop".into()), "Windows'ta kurulamıyor");
    assert!(apps.contains(&"bottom".into()), "{apps:?}");
    app.nav.viewing = None;
    let found = search(&mut app, "süreç");
    assert!(under(&found, APPS).contains(&"htop".into()));
    assert!(!under(&found, COMMANDS).contains(&"Get-Process".into()));

    app.machine.system = System::Fedora;
    let found = search(&mut app, "güvenlik duvarı");
    assert_eq!(under(&found, COMMANDS)[0], "firewall-cmd");
    app.machine.role = Role::Desktop;
    assert_eq!(under(&groups(&app), COMMANDS)[0], "firewall-cmd");
}

#[test]
fn any_text_can_be_typed() {
    let mut app = page_app();
    let long = "a".repeat(400);
    for query in [
        "я",
        "файл",
        "диск",
        "пароль",
        "құпиясөз",
        "🚀",
        "ʻ",
        "oʻrnat",
        "--help",
        "C++",
        "c#",
        ".",
        "…",
        "\\",
        "İ",
        "ı",
        "中文",
        "{n}",
        "' OR 1=1",
        &long,
    ] {
        app.nav.search(query.into());
        for (width, height) in [(1, 1), (20, 6), (46, 30), (80, 24), (120, 32)] {
            let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
            terminal.draw(|f| crate::ui::draw(f, &app)).unwrap();
        }
    }
    // Yazılan harf harf de aranır.
    app.nav.search(String::new());
    for c in "güvenlik duvarı 🚀".chars() {
        type_text(&mut app, &c.to_string());
        app.page();
        wait(5);
    }
}

#[test]
fn a_search_takes_no_time() {
    let mut app = page_app();
    app.page();
    for query in ["d", "di", "disk", "güvenlik duvarı", "sunucu", "qwx zxc"] {
        let mut best = Duration::MAX;
        for _ in 0..3 {
            // Aynı sorgu yeniden hesaplanmaz; araya başkası girer.
            app.nav.search("başka bir şey".into());
            app.page();
            let start = std::time::Instant::now();
            app.nav.search(query.into());
            app.page();
            best = best.min(start.elapsed());
        }
        assert!(best < Duration::from_millis(50), "{query}: {best:?}");
    }
}

/// Bir programı diskte aramak ucuz değildir (Windows'ta her klasöre on iki
/// uzantıyla bakılır): arama açılırken bunu her komut ve iş için yapmaz,
/// her çizimde de yinelemez.
#[test]
fn the_first_search_hardly_looks_at_the_disk() {
    use std::cell::Cell;
    thread_local!(static LOOKS: Cell<usize> = const { Cell::new(0) });
    let mut app = page_app();
    app.world.find = |_| {
        LOOKS.set(LOOKS.get() + 1);
        None
    };
    assert!(!search(&mut app, "disk").is_empty());
    let commands = app.commands_bank.commands.len();
    let looks = LOOKS.get();
    assert!(looks < commands, "{commands} komut için {looks} bakış");
    search(&mut app, "disk dolu");
    search(&mut app, "ayarlar");
    let more = LOOKS.get();
    app.page();
    assert_eq!(LOOKS.get(), more, "aynı arama yeniden baktı");

    // Arama kapanınca unutulur: bu arada program kurulmuş olabilir.
    app.nav.search(String::new());
    app.page();
    app.world.find = |_| {
        LOOKS.set(0);
        Some("/usr/bin/x".into())
    };
    search(&mut app, "disk");
    assert_eq!(LOOKS.get(), 0, "yeni arama yeniden bakmadı");
}
