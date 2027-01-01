//! Ayarın sorusu: yanıt seçilir ya da yazılır, komutlar ona göre dolar.

use super::page_commands::text_of;
use super::page_setting::{commands, fact, on, open, rented, row, setting, titles};
use super::page_setup::{finish, fresh, log, person, server_app, start};
use super::pages::{copied, press, selected, type_text, wait};
use super::*;
use crate::app::pages::{Action, Block, Mark, Page, PageId, Tone};
use crate::app::work::Goal;
use crate::config::state::Backup;
use crate::content;
use crate::content::settings::Ask;
use crate::i18n::Msg;
use crate::machine::System;
use crate::settings::choices::{Choices, Known, Mount, Program, Service, ServiceState};
use crate::settings::seen::{Door, Net, Second, Site, Wall};
use crate::settings::Seen;
use crossterm::event::KeyCode;

const LAPTOP: &str = "ssh-ed25519 \
    AAAAC3NzaC1lZDI1NTE5AAAAIAcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcH ayse@laptop";
const PHONE: &str = "ssh-ed25519 \
    AAAAC3NzaC1lZDI1NTE5AAAAIAkJCQkJCQkJCQkJCQkJCQkJCQkJCQkJCQkJCQkJCQkJ telefon";

fn question(id: &str) -> PageId {
    PageId::Answer(id.into())
}

/// Ayarın sorusu, ayarın sayfasından açılmış olarak.
fn ask(app: &mut App, id: &str) -> Page {
    open(app, id);
    app.run_action(Action::Open(question(id)));
    app.page()
}

fn give(id: &str, value: &str) -> Action {
    Action::Answer {
        task: id.into(),
        value: value.into(),
    }
}

/// Ayarın sayfası, sorusu yanıtlanmış olarak.
fn answer(app: &mut App, id: &str, value: &str) -> Page {
    ask(app, id);
    app.run_action(give(id, value));
    assert_eq!(app.nav.current(), &setting(id));
    app.page()
}

/// Yazılınca çıkan satırlar: adı, notu ve verdiği yanıt.
fn typed(app: &mut App, id: &str, text: &str) -> Vec<(String, String, String)> {
    ask(app, id);
    app.nav.search(String::new());
    type_text(app, text);
    choices(app)
}

fn choices(app: &App) -> Vec<(String, String, String)> {
    let page = app.page();
    let rows = page.rows();
    let value = |action: &Action| match action {
        Action::Answer { value, .. } => value.clone(),
        other => format!("{other:?}"),
    };
    rows.iter()
        .map(|row| (row.title.clone(), row.note.clone(), value(&row.action)))
        .collect()
}

fn values(app: &App) -> Vec<String> {
    choices(app)
        .into_iter()
        .map(|(_, _, value)| value)
        .collect()
}

fn walled() -> Seen {
    let mut seen = fresh();
    seen.wall = Some(Wall::Ufw);
    seen
}

fn door(port: u16, udp: bool) -> Door {
    Door { port, udp }
}

/// Uyarı olarak yazanlar.
fn warnings(page: &Page) -> Vec<String> {
    let warnings = page.text.iter().filter_map(|block| match block {
        Block::Para(text, Tone::Warn) => Some(text.clone()),
        _ => None,
    });
    warnings.collect()
}

// ------------------------------------------------------- Soru ve yanıt

/// Örnek komut çalıştırılmaz, kopyalanmaz.
#[test]
fn nothing_starts_before_the_question_is_answered() {
    let mut seen = fresh();
    seen.zone = Some("UTC".into());
    let (mut app, _) = server_app(seen);
    let page = open(&mut app, "zone");
    assert_eq!(titles(&page), ["Hangi şehrin saati?"]);
    let asked = row(&page, "Hangi şehrin saati?");
    assert_eq!(asked.action, Action::Open(question("zone")));
    assert_eq!((asked.note.as_str(), asked.verb), ("", Msg::PageKeyAnswer));
    let text = text_of(&page.text);
    assert!(text.contains("Komutlar, örnek değerlerle:"), "{text}");
    assert_eq!(
        commands(&page),
        ["sudo timedatectl set-timezone Europe/Istanbul"]
    );
}

#[test]
fn an_answer_fills_the_commands() {
    let (mut app, server) = server_app(fresh());
    open(&mut app, "zone");
    wait(500);
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.nav.current(), &question("zone"));
    let page = app.page();
    assert_eq!(page.title, "Hangi şehrin saati?");
    assert!(page.subtitle.starts_with("Şehrini yaz"), "{page:?}");
    assert_eq!(page.path, "ayar/saat");
    type_text(&mut app, "berl");
    assert_eq!(values(&app), ["Europe/Berlin"]);
    wait(500);
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.nav.current(), &setting("zone"));
    assert_eq!(selected(&app), "Uygula");
    // İkinci kez basılan Enter, görülmemiş işi başlatmaz.
    press(&mut app, KeyCode::Enter);
    assert!(app.work.is_none());

    let page = app.page();
    let text = text_of(&page.text);
    assert!(!text.contains("örnek"), "{text}");
    assert_eq!(
        commands(&page),
        ["sudo timedatectl set-timezone Europe/Berlin"]
    );
    assert_eq!(
        titles(&page),
        ["Uygula", "Hangi şehrin saati?", "Komutu kopyala"]
    );
    let asked = row(&page, "Hangi şehrin saati?");
    assert_eq!(
        (asked.note.as_str(), asked.verb),
        ("Europe/Berlin", Msg::PageKeyChange)
    );
    wait(500);
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.nav.current(), &PageId::Work);
    finish(&mut app);
    assert_eq!(
        log(&server),
        ["sudo timedatectl set-timezone Europe/Berlin"]
    );
    assert_eq!(app.work_result().0, "Saat dilimini seç: Europe/Berlin");
}

/// Çift tıklanan soru, altında kalan ilk seçeneği seçmez.
#[test]
fn a_choice_is_not_made_before_it_is_seen() {
    let (mut app, _) = server_app(fresh());
    open(&mut app, "zone");
    wait(500);
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.nav.current(), &question("zone"));
    wait(500);
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.nav.current(), &setting("zone"));
}

#[test]
fn a_wrong_answer_says_why_and_does_nothing() {
    let mut seen = walled();
    seen.taken = ["ayse", "sudo"].map(str::to_string).into();
    seen.people.push(person("mehmet"));
    seen.people[1].admin = false;
    let (mut app, _) = server_app(seen);
    for (id, texts) in [
        ("user", &["9x", "ayse", "Ayşe", "sudo", "a b"][..]),
        ("name", &["-x", "10.0.0.5"]),
        ("open-port", &["70000", "8000-9000", "web"]),
        ("zone", &["xyzq"]),
        ("restart-service", &["yokboyle"]),
        ("backup", &["yedek", "~/yedek"]),
        ("admin", &["kimse"]),
        ("ssh-key", &["merhaba", "ssh-ed25519 AAAA"]),
    ] {
        let asks = content::settings().task(id).unwrap().ask.unwrap();
        let wrong = content::settings().question(asks).unwrap().wrong.pick("tr");
        for text in texts {
            assert!(typed(&mut app, id, text).is_empty(), "{id}: {text}");
            assert_eq!(warnings(&app.page()), [wrong], "{id}: {text}");
            wait(500);
            press(&mut app, KeyCode::Enter);
            assert_eq!(app.nav.current(), &question(id), "{id}: {text}");
        }
        assert!(!app.setup.answers.contains_key(id), "{id}");
    }
    // Yolun ilk işareti daha yanlış değildir.
    assert!(typed(&mut app, "backup", "/").is_empty());
    assert!(warnings(&app.page()).is_empty());
}

/// Yazılan ad komuta küçük ve yalın harflerle girer; satırda öyle görünür.
#[test]
fn a_name_is_shown_as_it_will_be_written() {
    let mut seen = fresh();
    seen.name = Some("evsunucu".into());
    let (mut app, _) = server_app(seen);
    let one = |title: &str, note: &str, value: &str| {
        vec![(title.to_string(), note.to_string(), value.to_string())]
    };
    assert_eq!(typed(&mut app, "user", "Şule"), one("sule", "", "sule"));
    assert_eq!(app.page().rows()[0].verb, Msg::PageKeySelect);
    assert_eq!(
        typed(&mut app, "name", "Mutfak"),
        one("mutfak", "", "mutfak")
    );
    typed(&mut app, "name", "EvSunucu");
    assert_eq!(app.page().rows()[0].mark, Some(Mark::Done), "adı zaten bu");
}

/// Yazılmış ad düzeltilmek için yerinde durur; listeden seçilen baştan
/// aranır.
#[test]
fn a_typed_name_can_be_corrected() {
    let (mut app, _) = server_app(walled());
    for (id, value, kept) in [
        ("user", "mehmet", "mehmet"),
        ("name", "mutfak", "mutfak"),
        ("open-port", "8080/tcp", ""),
        ("backup", "/mnt/yedek", ""),
        ("zone", "Europe/Berlin", ""),
        ("restart-service", "nginx", ""),
        ("ssh-key", LAPTOP, ""),
    ] {
        answer(&mut app, id, value);
        app.run_action(Action::Open(question(id)));
        assert_eq!(app.nav.query, kept, "{id}");
        if !kept.is_empty() {
            assert_eq!(values(&app), [value], "{id}");
        }
    }
}

/// Dünkü portun komutu bugün "Uygula" diye beklemez.
#[test]
fn an_answer_is_forgotten_when_the_setting_is_opened_again() {
    let (mut app, _) = server_app(walled());
    let page = answer(&mut app, "open-port", "443/tcp");
    assert!(titles(&page).contains(&"Uygula".into()));
    // Soruya bakıp dönmek yanıtı silmez.
    app.run_action(Action::Open(question("open-port")));
    press(&mut app, KeyCode::Esc);
    assert!(titles(&app.page()).contains(&"Uygula".into()));
    let page = open(&mut app, "open-port");
    assert_eq!(titles(&page), ["Hangi kapı açılsın?"]);
    // Öbür ayarın yanıtı yerindedir.
    answer(&mut app, "zone", "Europe/Berlin");
    open(&mut app, "open-port");
    assert!(app.setup.answers.contains_key("zone"));
}

/// Olmayan iş, sayfası yeniden açılsa da aynı yanıtla yeniden denenir.
#[test]
fn a_failed_setting_can_be_tried_again() {
    let (mut app, server) = server_app(walled());
    server.lock().unwrap().fail = "443";
    answer(&mut app, "open-port", "443/tcp");
    app.run_action(start(Goal::Apply, "open-port"));
    finish(&mut app);
    assert!(!app.work_result().1);
    let page = open(&mut app, "open-port");
    assert!(titles(&page).contains(&"Uygula".into()), "{page:?}");
    server.lock().unwrap().fail = "";
    app.run_action(start(Goal::Apply, "open-port"));
    finish(&mut app);
    assert!(app.work_result().1);
    let page = open(&mut app, "open-port");
    assert_eq!(titles(&page), ["Hangi kapı açılsın?"]);
}

/// Bitmiş ayarda soru "bir daha" diye sorulur.
#[test]
fn a_finished_setting_asks_for_another() {
    let mut seen = fresh();
    seen.zone = Some("Europe/Istanbul".into());
    let (mut app, _) = server_app(seen);
    for (id, title) in [
        ("zone", "Başka bir şehir seç"),
        ("name", "Adını değiştir"),
        ("user", "Başka bir kullanıcı ekle"),
        ("admin", "Başka birine yetki ver"),
    ] {
        let page = open(&mut app, id);
        assert_eq!(titles(&page), [title], "{id}");
        let text = text_of(&page.text);
        assert!(text.contains("örnek değerlerle"), "{id}: {text}");
    }
    // Seçilen zaten öyleyse uygulanacak bir şey yoktur.
    let page = answer(&mut app, "zone", "Europe/Istanbul");
    assert_eq!(titles(&page), ["Başka bir şehir seç", "Komutu kopyala"]);
    let page = answer(&mut app, "zone", "Asia/Tokyo");
    assert_eq!(titles(&page)[0], "Uygula");
    let page = answer(&mut app, "name", "debian");
    assert_eq!(titles(&page)[0], "Adını değiştir");
}

/// root olarak açılacak Nova yanıtı bilmez; soru orada sorulur.
#[test]
fn a_question_waits_for_enough_rights() {
    let mut seen = without_a_key();
    seen.can_sudo = false;
    seen.sudo_after_login = true;
    seen.present.insert("su".into());
    let (mut app, _) = server_app(seen.clone());
    let page = open(&mut app, "zone");
    assert_eq!(titles(&page), ["Nova’yı root olarak aç"]);
    assert!(fact(&page, "yetki").is_some());
    // Kendi hesabına yazılan anahtar yetki istemez.
    let page = open(&mut app, "ssh-key");
    assert!(titles(&page).contains(&"Açık anahtarını yapıştır".into()));
    // root olunamıyorsa komutların hazırlanması için yine sorulur.
    seen.present.remove("su");
    let (mut app, _) = server_app(seen);
    let page = open(&mut app, "zone");
    assert_eq!(titles(&page), ["Hangi şehrin saati?"]);
    let page = answer(&mut app, "zone", "Asia/Tokyo");
    assert_eq!(titles(&page), ["Hangi şehrin saati?", "Komutu kopyala"]);
}

#[test]
fn another_system_is_asked_too_but_only_copied() {
    let (mut app, _) = server_app(fresh());
    app.nav.viewing = Some(System::Fedora);
    let page = open(&mut app, "zone");
    assert_eq!(titles(&page), ["Hangi şehrin saati?"]);
    let page = answer(&mut app, "zone", "Europe/Berlin");
    assert_eq!(titles(&page), ["Hangi şehrin saati?", "Komutu kopyala"]);
    app.run_action(row(&page, "Komutu kopyala").action);
    assert_eq!(
        copied().last().unwrap(),
        "sudo timedatectl set-timezone Europe/Berlin"
    );
    // Bu makinenin hesapları, servisleri ve diskleri orada geçmez.
    assert_eq!(typed(&mut app, "user", "ayse").len(), 1);
    assert_eq!(typed(&mut app, "admin", "mehmet")[0].2, "mehmet");
    assert_eq!(typed(&mut app, "restart-service", "nginx")[0].2, "nginx");
    ask(&mut app, "backup");
    assert!(choices(&app).is_empty());
}

// --------------------------------------------------- Her soru, ayrı ayrı

#[test]
fn the_likely_city_comes_first() {
    let mut seen = fresh();
    seen.zone = Some("Europe/Berlin".into());
    let (mut app, _) = server_app(seen);
    ask(&mut app, "zone");
    let shown = |app: &App| -> Vec<(String, String, Option<Mark>)> {
        let page = app.page();
        let rows = page.rows();
        rows.iter()
            .map(|row| (row.title.clone(), row.note.clone(), row.mark))
            .collect()
    };
    let line = |title: &str, note: &str, mark| (title.to_string(), note.to_string(), mark);
    assert_eq!(
        shown(&app),
        [
            line("Istanbul", "Europe/Istanbul", None),
            line("Berlin", "Europe/Berlin", Some(Mark::Done)),
            line("UTC", "dünya saati", None),
        ]
    );
    for (language, first) in [
        ("ru", "Moscow"),
        ("az", "Baku"),
        ("uz", "Tashkent"),
        ("kk", "Almaty"),
        ("tk", "Ashgabat"),
        ("en", "Berlin"),
    ] {
        app.state.file.prefs.language = Some(language.into());
        assert_eq!(shown(&app)[0].0, first, "{language}");
    }
    app.state.file.prefs.language = None;
    assert_eq!(typed(&mut app, "zone", "amerika")[0].0, "Chicago");
    assert_eq!(
        typed(&mut app, "zone", "new york")[0],
        (
            "New York".into(),
            "America/New_York".into(),
            "America/New_York".into()
        )
    );
}

/// Saat dilimi dosyaları olmayan makinede bilinmeyen şehir de yazılabilir.
#[test]
fn a_likely_city_is_listed_once() {
    let mut seen = fresh();
    seen.zone = Some("Europe/Istanbul".into());
    let (mut app, _) = server_app(seen);
    ask(&mut app, "zone");
    assert_eq!(values(&app), ["Europe/Istanbul", "UTC"]);
}

/// Adı yazılanla başlayan servis, adında geçenden önce gelir.
#[test]
fn a_service_beginning_with_the_word_comes_first() {
    let (mut app, _) = server_app(fresh());
    app.world.choices = |_| Choices {
        services: Some(
            ["apt-daily", "daily-report"]
                .map(|name| Service {
                    name: name.into(),
                    about: String::new(),
                    state: ServiceState::Running,
                    at_boot: Some(true),
                })
                .into(),
        ),
        ..Choices::default()
    };
    let found = typed(&mut app, "restart-service", "daily");
    let names: Vec<&str> = found.iter().map(|row| row.2.as_str()).collect();
    assert_eq!(names, ["daily-report", "apt-daily"]);
}

#[test]
fn a_zone_can_be_typed_where_there_is_no_list() {
    let (mut app, _) = server_app(fresh());
    assert!(typed(&mut app, "zone", "Asia/Hovd").is_empty());
    app.world.choices = |_| Choices::default();
    assert_eq!(typed(&mut app, "zone", "Asia/Hovd")[0].2, "Asia/Hovd");
    assert_eq!(typed(&mut app, "zone", "ankara")[0].2, "Europe/Istanbul");
    assert!(typed(&mut app, "zone", "hovd").is_empty());
}

#[test]
fn ports_in_use_are_offered() {
    let mut seen = walled();
    seen.doors = vec![
        door(22, false),
        door(53, true),
        door(80, false),
        door(323, true),
        door(3000, false),
        door(5355, false),
        door(5355, true),
        door(51820, true),
    ];
    let (mut app, _) = server_app(seen);
    ask(&mut app, "open-port");
    let line = |title: &str, note: &str| (title.to_string(), note.to_string(), title.to_string());
    let now = "şu anda dinleniyor";
    assert_eq!(
        choices(&app),
        [
            line("80/tcp, 443/tcp", "web sitesi"),
            line("53/udp", now),
            line("3000/tcp", now),
            line("51820/udp", now),
        ]
    );
    // Yazılan numaranın iki türü de sorulur; dinlenen ya da yaygın olan önce.
    assert_eq!(
        typed(&mut app, "open-port", "8080"),
        [
            line("8080/tcp", "çoğu program"),
            line("8080/udp", "VPN, oyun, sesli görüşme"),
        ]
    );
    assert_eq!(
        typed(&mut app, "open-port", "51820"),
        [line("51820/udp", now), line("51820/tcp", "çoğu program"),]
    );
    assert_eq!(
        typed(&mut app, "open-port", "80 ve 443"),
        [
            line("80/tcp, 443/tcp", "web sitesi"),
            line("80/udp, 443/udp", "VPN, oyun, sesli görüşme"),
        ]
    );
    assert_eq!(
        typed(&mut app, "open-port", "53/udp"),
        [line("53/udp", now)]
    );
    assert_eq!(
        typed(&mut app, "open-port", "25/tcp, 53/udp"),
        [line("25/tcp, 53/udp", "")]
    );
}

/// Cockpit'in kapısını firewalld kendisi açar; Debian'da açılması gerekir.
#[test]
fn a_ports_note_is_about_all_of_it() {
    let mut seen = walled();
    seen.doors = vec![door(443, true), door(8443, false), door(8443, true)];
    // SSH'a verilmiş numarada çalışan VPN başka kapıdır.
    seen.ssh.ports = vec![443];
    let (mut app, _) = server_app(seen);
    ask(&mut app, "open-port");
    assert!(values(&app).contains(&"443/udp".to_string()));
    // Biri web sitesininki diye ikisi de öyle sayılmaz.
    let found = typed(&mut app, "open-port", "80, 8080");
    assert_eq!(found[0].2, "80/tcp, 8080/tcp");
    assert_ne!(found[0].1, "web sitesi");
    // İki türü de dinlenen kapının sık kullanılanı önde durur.
    let found = typed(&mut app, "open-port", "8443");
    assert_eq!(found[0].2, "8443/tcp");
}

#[test]
fn a_port_that_is_open_anyway_is_not_offered() {
    for (system, offered) in [(System::Debian, true), (System::Fedora, false)] {
        let mut seen = walled();
        seen.doors = vec![door(9090, false)];
        let (mut app, _) = on(system, seen);
        ask(&mut app, "open-port");
        let found = values(&app).contains(&"9090/tcp".to_string());
        assert_eq!(found, offered, "{system:?}");
    }
}

#[test]
fn several_ports_are_opened_together() {
    let (mut app, server) = server_app(walled());
    let page = answer(&mut app, "open-port", "80/tcp, 443/tcp");
    let open = ["sudo ufw allow 80/tcp", "sudo ufw allow 443/tcp"];
    assert_eq!(commands(&page), open);
    // Önceden açılmış kapı da buradan kapatılır.
    assert!(titles(&page).contains(&"Geri al".into()));
    app.run_action(start(Goal::Apply, "open-port"));
    finish(&mut app);
    assert_eq!(log(&server), open);
    assert_eq!(app.work_result(), ("Port aç: Port açıldı.".into(), true));
    app.run_action(start(Goal::Undo, "open-port"));
    finish(&mut app);
    assert_eq!(
        log(&server),
        [
            "sudo ufw delete allow 80/tcp",
            "sudo ufw delete allow 443/tcp"
        ]
    );
}

#[test]
fn failed_services_come_first() {
    let (mut app, _) = server_app(fresh());
    let page = ask(&mut app, "restart-service");
    let line = |title: &str, note: &str| (title.to_string(), note.to_string(), title.to_string());
    assert_eq!(
        choices(&app),
        [
            line("bozuk", "hata verdi"),
            line("cron", "çalışıyor"),
            line("ssh", "çalışıyor"),
            line("nginx", "kapalı"),
        ],
        "ayarlanamayan servisler yazılınca çıkar"
    );
    let failed = row(&page, "bozuk");
    assert_eq!(
        (failed.mark, failed.note_tone),
        (Some(Mark::Warn), Tone::Warn)
    );
    assert_eq!(text_of(&failed.detail), "Bozuk deneme servisi");
    assert_eq!(
        typed(&mut app, "restart-service", "user@")[0].0,
        "user@1000"
    );
    // Adının başında, içinde ya da açıklamasında geçen; bu sırayla.
    let names: Vec<String> = typed(&mut app, "restart-service", "s")
        .into_iter()
        .map(|(name, _, _)| name)
        .collect();
    assert_eq!(names, ["ssh", "user@1000", "bozuk"]);
    assert_eq!(typed(&mut app, "restart-service", "Secure")[0].0, "ssh");

    // İşini yapıp kapanan serviste "çalışıyor mu?" diye bakılmaz.
    app.world.known = |_, _, service| Known {
        once: service == "nginx",
        ..Known::default()
    };
    let page = answer(&mut app, "restart-service", "ssh");
    assert_eq!(commands(&page).len(), 2);
    let page = answer(&mut app, "restart-service", "nginx");
    assert_eq!(commands(&page), ["sudo systemctl restart nginx"]);
    let page = answer(&mut app, "service-fails", "bozuk");
    assert_eq!(
        commands(&page),
        [
            "systemctl status bozuk -n 0",
            "sudo journalctl -u bozuk -n 50"
        ]
    );
    assert_eq!(titles(&page)[0], "Çalıştır");
}

/// Açılmayan servisin nedenine bakmak, düzeltince yeniden başlatmak için ad
/// bir daha seçilmez. Neden, yalnızca olmayınca önerilir.
#[test]
fn a_service_is_not_chosen_again_for_the_other_setting() {
    let (mut app, server) = server_app(fresh());
    answer(&mut app, "restart-service", "bozuk");
    server.lock().unwrap().fail = "restart bozuk";
    app.run_action(start(Goal::Apply, "restart-service"));
    app.begin_work();
    finish(&mut app);
    let page = app.page();
    let after = [
        "Servis açılmıyor",
        "Yeniden dene",
        "Komutları kopyala",
        "Listeye dön",
    ];
    assert_eq!(titles(&page), after);
    let look = row(&page, "Servis açılmıyor");
    assert_eq!(look.note, "bozuk");
    app.run_action(look.action.clone());
    let look = PageId::Setting("service-fails".into());
    assert_eq!(app.nav.current(), &look);
    let shown = commands(&app.page());
    assert_eq!(shown[0], "systemctl status bozuk -n 0");

    app.run_action(start(Goal::Look, "service-fails"));
    app.begin_work();
    finish(&mut app);
    let page = app.page();
    let again = row(&page, "Servisi yeniden başlat");
    assert_eq!(again.note, "bozuk");
    app.run_action(again.action.clone());
    let restart = PageId::Setting("restart-service".into());
    assert_eq!(app.nav.current(), &restart);
    let shown = commands(&app.page());
    assert_eq!(shown[0], "sudo systemctl restart bozuk");

    server.lock().unwrap().fail = "";
    app.run_action(start(Goal::Apply, "restart-service"));
    app.begin_work();
    finish(&mut app);
    assert_eq!(titles(&app.page()), ["Listeye dön"]);
}

/// Yanıtı değiştirince seçim "Uygula"ya döner; iki kez basılan Enter ise
/// onu başlatmaz.
#[test]
fn a_changed_answer_goes_back_to_the_first_row_but_starts_nothing() {
    let mut seen = fresh();
    seen.zone = Some("UTC".into());
    let (mut app, server) = server_app(seen);
    answer(&mut app, "zone", "Europe/Berlin");
    press(&mut app, KeyCode::Down);
    assert_eq!(selected(&app), "Hangi şehrin saati?");
    wait(500);
    press(&mut app, KeyCode::Enter);
    wait(500);
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.nav.current(), &setting("zone"));
    assert_eq!(selected(&app), "Uygula");
    assert!(app.work.is_none() && log(&server).is_empty());
}

/// Vazgeçilen klasörde yedek bulunmuş olması sonraki örneği değiştirmez.
#[test]
fn what_was_known_about_an_answer_goes_with_it() {
    let (mut app, _) = server_app(fresh());
    app.world.known = |_, _, _| Known {
        repository: true,
        ..Known::default()
    };
    let init = |page: &Page| commands(page).iter().any(|line| line.ends_with(" init"));
    assert!(!init(&answer(&mut app, "backup", "/mnt/usb/yedek")));
    assert!(init(&open(&mut app, "backup")));
}

/// İş sürerken ayarına yeniden bakan, neyle sürdüğünü görür.
#[test]
fn a_running_jobs_answer_stays() {
    // root'un işi terminal beklemez, arka planda sürer.
    let mut seen = walled();
    seen.root = true;
    let (mut app, _) = server_app(seen);
    answer(&mut app, "open-port", "8080/tcp");
    app.run_action(start(Goal::Apply, "open-port"));
    assert!(app.work_running());
    let before = commands(&open(&mut app, "open-port"));
    assert!(
        before.iter().any(|line| line.contains("8080")),
        "{before:?}"
    );
}

/// Yazmadan gezilen listede her servis vardır.
#[test]
fn every_service_can_be_reached_by_the_arrows() {
    let (mut app, _) = server_app(fresh());
    app.world.choices = |_| Choices {
        services: Some(
            (0..90)
                .map(|n| Service {
                    name: format!("servis{n}"),
                    about: String::new(),
                    state: ServiceState::Running,
                    at_boot: Some(true),
                })
                .collect(),
        ),
        ..Choices::default()
    };
    ask(&mut app, "restart-service");
    assert_eq!(choices(&app).len(), 90);
}

/// Tek harf yazınca yüzlerce şehir gelmez.
#[test]
fn a_short_word_does_not_list_the_whole_world() {
    let (mut app, _) = server_app(fresh());
    app.world.choices = |_| Choices {
        zones: (0..400).map(|n| format!("Asia/Kent{n}")).collect(),
        ..Choices::default()
    };
    let found = typed(&mut app, "zone", "kent");
    assert!((10..=40).contains(&found.len()), "{}", found.len());
}

#[test]
fn a_service_that_already_starts_at_boot_is_ticked() {
    let (mut app, _) = server_app(fresh());
    let page = ask(&mut app, "start-service");
    // Açılışta başlamayanlar önce: yapılacak iş onlardadır.
    assert_eq!(titles(&page), ["bozuk", "nginx", "cron", "ssh"]);
    let ssh = row(&page, "ssh");
    assert_eq!(
        (ssh.mark, ssh.note.as_str()),
        (Some(Mark::Done), "açılışta başlıyor")
    );
    assert_eq!(row(&page, "nginx").note, "kapalı");
    assert!(typed(&mut app, "start-service", "user@").is_empty());
}

#[test]
fn a_service_can_be_typed_where_there_is_no_list() {
    let (mut app, _) = server_app(fresh());
    app.world.choices = |_| Choices::default();
    ask(&mut app, "restart-service");
    assert!(choices(&app).is_empty());
    assert!(warnings(&app.page()).is_empty());
    assert_eq!(
        typed(&mut app, "restart-service", "nginx.service")[0].2,
        "nginx"
    );
    assert!(typed(&mut app, "restart-service", "a b").is_empty());
}

#[test]
fn a_backup_is_offered_another_disk() {
    let (mut app, _) = server_app(fresh());
    ask(&mut app, "backup");
    let usb = "/mnt/usb/yedek";
    assert_eq!(
        choices(&app),
        [
            (usb.into(), "900 GB boş".into(), usb.into()),
            ("/mnt/nas/yedek".into(), "".into(), "/mnt/nas/yedek".into()),
        ]
    );
    let page = answer(&mut app, "backup", usb);
    assert!(warnings(&page).is_empty());
    let written = commands(&page).join("\n");
    assert!(written.contains("--repo /mnt/usb/yedek init"), "{written}");

    // Aynı diskteki yer de olur ama tehlikesi söylenir.
    let care = "Bu klasör dosyalarınla aynı diskte. Disk bozulursa yedek de gider.";
    app.world.known = |choices, _, place| Known {
        same_disk: choices.is_apart(place) == Some(false),
        ..Known::default()
    };
    let warned = |page: &Page| text_of(&page.text).contains(care);
    assert!(!warned(&page));
    let near = typed(&mut app, "backup", "/yedek/");
    assert_eq!(
        near,
        [("/yedek".into(), "20 GB boş".into(), "/yedek".into())]
    );
    assert_eq!(warnings(&app.page()), [care]);
    let page = answer(&mut app, "backup", "/yedek");
    assert!(warned(&page));
    assert_eq!(titles(&page)[0], "Uygula");
    app.nav.viewing = Some(System::Fedora);
    assert!(!warned(&app.page()));
}

/// Son yedeğin yeri listenin başında işaretlidir.
#[test]
fn the_last_place_is_ticked() {
    let (mut app, _) = server_app(fresh());
    let places = |app: &App| -> Vec<(String, bool)> {
        let page = app.page();
        let rows = page.rows();
        rows.iter()
            .map(|row| (row.title.clone(), row.mark == Some(Mark::Done)))
            .collect()
    };
    let place = |name: &str, ticked| (name.to_string(), ticked);
    app.state.file.backup = Some(Backup {
        place: "/mnt/usb/yedek".into(),
        at: now_secs(),
    });
    ask(&mut app, "backup");
    let (usb, nas) = ("/mnt/usb/yedek", "/mnt/nas/yedek");
    assert_eq!(places(&app), [place(usb, true), place(nas, false)]);
    // Bu kez verilen yanıt, son yedeğin yerinden önce gelir.
    app.run_action(give("backup", "/srv/yedek"));
    app.run_action(Action::Open(question("backup")));
    assert_eq!(
        places(&app),
        [
            place("/srv/yedek", true),
            place(usb, false),
            place(nas, false)
        ]
    );
}

/// Hangi diskte olduğu okunamayan yer için uyarı uydurulmaz.
#[test]
fn an_unknown_disk_is_not_called_the_same() {
    let (mut app, _) = server_app(fresh());
    app.world.choices = |_| Choices {
        mounts: vec![Mount {
            at: "/media/depo".into(),
            free: None,
            apart: None,
        }],
        ..Choices::default()
    };
    typed(&mut app, "backup", "/media/depo/yedek");
    assert!(warnings(&app.page()).is_empty());
}

#[test]
fn a_machine_with_one_disk_says_so() {
    let (mut app, _) = server_app(fresh());
    app.world.choices = |ask| {
        let mut choices = super::page_setup::choices(ask);
        choices.mounts.retain(|mount| mount.at == "/");
        choices
    };
    let page = ask(&mut app, "backup");
    assert!(page.rows().is_empty());
    assert!(text_of(&page.text).contains("Başka bir disk bağlı değil."));
}

/// Klasörde yedek varsa parolası yeniden belirlenmez.
#[test]
fn an_old_backup_is_continued() {
    let (mut app, _) = server_app(fresh());
    let inits = |page: &Page| commands(page).iter().any(|line| line.ends_with(" init"));
    let page = answer(&mut app, "backup", "/mnt/usb/yedek");
    assert!(inits(&page));
    app.world.known = |_, _, place| Known {
        repository: place == "/mnt/usb/yedek",
        ..Known::default()
    };
    let page = answer(&mut app, "backup", "/mnt/usb/yedek");
    assert!(!inits(&page));
    let page = answer(&mut app, "backup", "/mnt/nas/yedek");
    assert!(inits(&page));
    // Başka sisteme bakarken bu makinenin klasörü bir şey söylemez.
    answer(&mut app, "backup", "/mnt/usb/yedek");
    app.nav.viewing = Some(System::Fedora);
    assert!(inits(&app.page()));
}

#[test]
fn a_known_place_needs_no_answer() {
    let (mut app, _) = server_app(fresh());
    app.state.file.backup = Some(Backup {
        place: "/mnt/usb/yedek".into(),
        at: now_secs(),
    });
    let page = open(&mut app, "backup");
    assert_eq!(
        titles(&page),
        [
            "Yeni yedek al",
            "Yedek nereye yazılsın?",
            "Kendiliğinden yedek",
            "Yedeği başka yere al",
            "Komutları kopyala"
        ]
    );
    let place = row(&page, "Yedek nereye yazılsın?");
    assert_eq!(
        (place.note.as_str(), place.verb),
        ("/mnt/usb/yedek", Msg::PageKeyChange)
    );
}

#[test]
fn rights_are_given_to_a_known_account() {
    let mut seen = fresh();
    seen.people.push(person("mehmet"));
    seen.people.push(person("zeynep"));
    seen.people[1].admin = false;
    seen.people[2].admin = false;
    let (mut app, server) = server_app(seen);
    let page = ask(&mut app, "admin");
    assert_eq!(titles(&page), ["mehmet", "zeynep"]);
    let text = text_of(&page.text);
    assert!(text.contains("Yetkili: ayse"), "{text}");
    assert_eq!(typed(&mut app, "admin", "Zey").len(), 1);
    // Yönetici olan için "bu adla hesap yok" denmez.
    assert!(typed(&mut app, "admin", "ays").is_empty());
    assert!(warnings(&app.page()).is_empty());

    let page = answer(&mut app, "admin", "mehmet");
    assert_eq!(commands(&page), ["sudo usermod -aG sudo mehmet"]);
    assert_eq!(
        titles(&page),
        ["Uygula", "Kime yetki verilsin?", "Komutu kopyala"]
    );
    app.run_action(start(Goal::Apply, "admin"));
    finish(&mut app);
    assert_eq!(log(&server), ["sudo usermod -aG sudo mehmet"]);
    assert!(app.work_result().1);
    // Verilen yetki aynı sayfadan geri alınır; yanlış kişiden alınmaz.
    app.run_action(Action::Open(setting("admin")));
    let page = answer(&mut app, "admin", "mehmet");
    assert_eq!(row(&page, "Geri al").note, "sudo gpasswd -d mehmet sudo");
    assert_eq!(
        titles(&page)[..2],
        ["Başka birine yetki ver", "Komutu kopyala"]
    );
    let page = answer(&mut app, "admin", "zeynep");
    assert!(!titles(&page).contains(&"Geri al".into()));
}

/// Başkaları yönetici olsa da seçilen kişi olmadıysa iş olmamıştır; saat ve
/// ad da öyle.
#[test]
fn only_the_wanted_result_is_good() {
    let mut seen = fresh();
    seen.people.push(person("mehmet"));
    seen.people[1].admin = false;
    seen.zone = Some("Europe/Istanbul".into());
    for (id, value, now) in [
        ("admin", "mehmet", "Yetkili: ayse"),
        ("zone", "Asia/Tokyo", "Europe/Istanbul"),
        ("name", "mutfak", "debian"),
    ] {
        let (mut app, server) = server_app(seen.clone());
        server.lock().unwrap().deaf = true;
        answer(&mut app, id, value);
        app.run_action(start(Goal::Apply, id));
        finish(&mut app);
        let (text, good) = app.work_result();
        assert!(!good && text.ends_with(now), "{id}: {text}");
    }
}

/// UTC istenince UTC olması iyidir, listede "dünya saati" diye dursa da.
#[test]
fn the_wanted_zone_is_a_good_result() {
    let mut seen = fresh();
    seen.zone = Some("Europe/Istanbul".into());
    let (mut app, _) = server_app(seen);
    answer(&mut app, "zone", "UTC");
    app.run_action(start(Goal::Apply, "zone"));
    finish(&mut app);
    assert!(app.work_result().1, "{:?}", app.work_result());
    app.run_action(Action::Back);
    let page = app.page();
    assert_eq!(titles(&page)[0], "Başka bir şehir seç", "istenen oldu");
}

#[test]
fn nobody_is_left_to_give_rights_to() {
    let (mut app, _) = server_app(fresh());
    let page = ask(&mut app, "admin");
    let text = text_of(&page.text);
    assert!(text.contains("Bütün hesaplar zaten yönetici."), "{text}");
    assert_eq!(titles(&page), ["Başka bir kullanıcı ekle"]);
    app.run_action(page.rows()[0].action.clone());
    assert_eq!(app.nav.current(), &setting("user"));
}

// --------------------------------------------------------- SSH anahtarı

fn without_a_key() -> Seen {
    let mut seen = fresh();
    seen.people[0].keys = Some(0);
    seen
}

#[test]
fn a_pasted_key_is_added_to_the_account() {
    let (mut app, server) = server_app(without_a_key());
    let page = open(&mut app, "ssh-key");
    assert_eq!(
        titles(&page),
        [
            "Linux, macOS için kopyala",
            "Windows için kopyala",
            "Açık anahtarını yapıştır"
        ]
    );
    app.run_action(Action::Open(question("ssh-key")));
    // Dar pencereden kopyalanan anahtarın ortasında satır sonu olur.
    let (first, rest) = LAPTOP.split_at(40);
    app.handle_paste(&format!("{first}\n{rest}\n")).unwrap();
    assert_eq!(
        choices(&app),
        [(
            "ssh-ed25519 ayse@laptop".into(),
            String::new(),
            LAPTOP.into()
        )]
    );
    wait(500);
    press(&mut app, KeyCode::Enter);
    let page = app.page();
    assert_eq!(titles(&page), ["Uygula", "Açık anahtarını yapıştır"]);
    assert_eq!(
        row(&page, "Açık anahtarını yapıştır").note,
        "ssh-ed25519 ayse@laptop"
    );
    assert_eq!(commands(&page), ["+ /home/ayse/.ssh/authorized_keys"]);
    assert!(text_of(&page.text).contains(LAPTOP));
    // Artık kendi bilgisayarında yapılacak bir şey yoktur.
    assert_eq!(fact(&page, "nerede"), None);
    assert_eq!(fact(&page, "dikkat"), None);
    wait(500);
    press(&mut app, KeyCode::Enter);
    finish(&mut app);
    assert_eq!(log(&server), ["+ /home/ayse/.ssh/authorized_keys"]);
    let result = ("SSH anahtarını ekle: 1 anahtar tanımlı".into(), true);
    assert_eq!(app.work_result(), result);
}

#[test]
fn a_private_key_is_refused_out_loud() {
    let (mut app, _) = server_app(without_a_key());
    ask(&mut app, "ssh-key");
    let header = "-----BEGIN OPENSSH PRIVATE KEY-----";
    app.handle_paste(&format!("{header}\nb3BlbnNzaC1rZXktdjEAAAAA\n"))
        .unwrap();
    let page = app.page();
    assert!(page.rows().is_empty());
    assert_eq!(app.nav.query, header, "anahtarın kendisi tutulmaz");
    let warned = warnings(&page);
    assert!(
        warned[0].starts_with("Bu senin gizli anahtarın, kimseye verme."),
        "{warned:?}"
    );
}

/// Barındırıcının root'a koyduğu anahtar yeni hesaba da konur; parolayla
/// giriş kapanınca kapıda kalınmaz.
#[test]
fn the_keys_of_root_are_shared() {
    let mut seen = rented();
    seen.user = Some("ayse".into());
    seen.people = vec![person("ayse")];
    seen.people[0].keys = Some(0);
    seen.root_keys = vec![
        format!("command=\"echo root yasak\" {LAPTOP}"),
        PHONE.into(),
        LAPTOP.into(),
    ];
    let (mut app, server) = server_app(seen.clone());
    let page = open(&mut app, "ssh-key");
    let share = "root’un anahtarını ayse için de kullan";
    assert_eq!(titles(&page)[0], share);
    app.run_action(page.rows()[0].action.clone());
    let page = app.page();
    assert_eq!(titles(&page)[0], "Uygula");
    assert_eq!(row(&page, "Açık anahtarını yapıştır").note, "2 anahtar");
    let text = text_of(&page.text);
    assert!(text.contains(LAPTOP) && text.contains(PHONE), "{text}");
    assert!(!text.contains("command="), "{text}");
    wait(500);
    press(&mut app, KeyCode::Enter);
    finish(&mut app);
    assert_eq!(log(&server), ["+ /home/ayse/.ssh/authorized_keys"]);
    assert!(app.work_result().1);

    // Kendi anahtarı olana, root olmayana ya da anahtarı olmayan root'a
    // önerilmez.
    type Change = fn(&mut Seen);
    let changes: [Change; 3] = [
        |seen| seen.people[0].keys = Some(1),
        |seen| seen.root = false,
        |seen| seen.root_keys.truncate(1),
    ];
    for change in changes {
        let mut seen = seen.clone();
        change(&mut seen);
        let (mut app, _) = server_app(seen);
        let page = open(&mut app, "ssh-key");
        assert!(!titles(&page).contains(&share.into()), "{page:?}");
    }
}

// ------------------------------------------------------------ Yeni hesap

/// Yeni hesabın sayfasında onun durumu yazar, Nova'yı açanınki değil.
#[test]
fn a_new_account_is_followed_by_its_own_name() {
    let (mut app, server) = server_app(fresh());
    let page = answer(&mut app, "user", "mehmet");
    assert_eq!(fact(&page, "şimdi"), None, "daha yok");
    assert_eq!(titles(&page)[..2], ["Uygula", "Kullanıcı adın ne olsun?"]);
    let written = commands(&page).join("\n");
    assert!(written.contains("useradd -m -s /bin/bash -G sudo mehmet"));
    server.lock().unwrap().seen.people.push(person("mehmet"));
    app.look_after_change();
    super::page_setup::settle(&mut app);
    let page = app.page();
    assert_eq!(
        fact(&page, "şimdi").as_deref(),
        Some("mehmet hesabı var, yetkili")
    );
    assert!(!titles(&page).contains(&"Uygula".into()));
}

/// Parolası olmayan hesapta önce o tamamlanır.
#[test]
fn an_unfinished_account_comes_before_a_new_one() {
    let mut seen = fresh();
    seen.root = true;
    seen.me = "root".into();
    seen.people[0].no_password = true;
    let (mut app, _) = server_app(seen);
    let page = open(&mut app, "user");
    assert_eq!(
        titles(&page)[..2],
        ["Uygula", "Başka bir kullanıcı ekle"],
        "{page:?}"
    );
    let text = text_of(&page.text);
    assert!(!text.contains("örnek değerlerle"), "{text}");
    assert!(commands(&page).contains(&"passwd ayse".into()));
}

/// Bitmiş hesabın sayfasında yeni bir hesabın komutları görünür.
#[test]
fn the_example_is_a_new_account() {
    let mut seen = fresh();
    seen.people[0].name = "mehmet".into();
    (seen.me, seen.user) = ("mehmet".into(), Some("mehmet".into()));
    for name in ["mehmet", "ayse"] {
        seen.people[0].name = name.into();
        (seen.me, seen.user) = (name.into(), Some(name.into()));
        let (mut app, _) = server_app(seen.clone());
        let page = open(&mut app, "user");
        assert_eq!(
            commands(&page),
            [
                "sudo useradd -m -s /bin/bash -G sudo ayse",
                "sudo passwd ayse"
            ],
            "{name}"
        );
    }
}

/// Kurulum listesinden gelindiyse ilerleme soruda da görünür.
#[test]
fn the_way_goes_through_the_question() {
    let (mut app, _) = server_app(without_a_key());
    app.nav.open(PageId::Setup);
    app.run_action(Action::Open(setting("backup")));
    app.run_action(Action::Open(question("backup")));
    let page = app.page();
    assert_eq!(page.path, "sunucu");
    assert_eq!(page.progress, Some((1, 11)));
    app.run_action(give("backup", "/mnt/usb/yedek"));
    assert_eq!(titles(&app.page())[0], "Uygula");
    assert!(titles(&app.page()).contains(&"Bu adımı atla".into()));
}

/// Her sorunun sayfası yedi dilde de başlıklıdır ve boş satır taşımaz.
#[test]
fn every_question_has_a_whole_page() {
    for language in crate::i18n::Language::all() {
        let (mut app, _) = server_app(fresh());
        app.state.file.prefs.language = Some(language.id().into());
        let tasks = content::settings().tasks().iter();
        let asking: Vec<(&str, Ask)> = tasks
            .filter_map(|task| Some((task.id.as_str(), task.ask?)))
            .collect();
        assert_eq!(asking.len(), 16);
        for (id, asks) in asking {
            let page = ask(&mut app, id);
            assert_eq!(app.nav.current(), &question(id));
            assert!(!page.title.is_empty() && !page.subtitle.is_empty(), "{id}");
            assert!(page.rows().iter().all(|row| !row.title.is_empty()), "{id}");
            let typed = matches!(
                asks,
                Ask::User
                    | Ask::Name
                    | Ask::Key
                    | Ask::Away
                    | Ask::Phone
                    | Ask::Site
                    | Ask::Host
                    | Ask::Device
            );
            assert_eq!(page.rows().is_empty(), typed, "{id}: {:?}", titles(&page));
        }
    }
}

/// Hazır konu yalnızca yanıt yazılmamışken önerilir.
#[test]
fn a_phone_is_offered_a_topic_nobody_can_guess() {
    let (mut app, _) = server_app(fresh());
    app.setup.choices.topic = Some("nova-0123456789abcdef".into());
    ask(&mut app, "tell-phone");
    app.setup.choices.topic = Some("nova-0123456789abcdef".into());
    assert_eq!(values(&app), ["https://ntfy.sh/nova-0123456789abcdef"]);
    type_text(&mut app, "https://ntfy.ornek.com/ev");
    assert_eq!(values(&app), ["https://ntfy.ornek.com/ev"]);
}

#[test]
fn another_server_fills_the_backup_commands() {
    let mut seen = fresh();
    seen.present.insert("restic".into());
    let (mut app, _) = server_app(seen);
    let page = answer(&mut app, "backup-away", "yedek@ornek.com:23");
    let text = text_of(&page.text);
    for line in ["HostName ornek.com", "Port 23", "User yedek"] {
        assert!(text.contains(line), "{line}: {text}");
    }
    assert!(!text.contains("{away"), "{text}");
}

// ------------------------------------------------- Site ve özel ağ

fn listening(app: &mut App) {
    let program = |port, name: &str| Program {
        port,
        name: name.into(),
    };
    app.setup.choices.programs = vec![
        program(22, "sshd"),
        program(443, "caddy"),
        program(3000, "node"),
        program(8080, ""),
    ];
}

/// Alan adı yazılınca önüne konabilecek programlar sunulur; kapısını da yazan
/// yalnızca onu görür.
#[test]
fn a_domain_is_offered_the_programs_of_the_machine() {
    let (mut app, _) = server_app(fresh());
    ask(&mut app, "site");
    listening(&mut app);
    assert_eq!(values(&app), Vec::<String>::new());
    type_text(&mut app, "ornek.com");
    let row = |port: &str, note: &str| {
        let value = format!("ornek.com {port}");
        (value.clone(), note.to_string(), value)
    };
    let heard = "şu anda dinleniyor";
    assert_eq!(choices(&app), [row("3000", "node"), row("8080", heard)]);
    app.nav.search(String::new());
    type_text(&mut app, "https://ornek.com:3000");
    assert_eq!(choices(&app), [row("3000", "node")]);

    let page = answer(&mut app, "site", "ornek.com 3000");
    assert_eq!(page.rows()[0].action, start(Goal::Apply, "site"));
    let commands = commands(&page);
    for command in [
        "sudo sh /etc/nova/site name ornek.com",
        "sudo sh /etc/nova/site on ornek.com 3000",
        "sudo sh /etc/nova/site wait ornek.com",
    ] {
        assert!(commands.contains(&command.to_string()), "{commands:?}");
    }
}

#[test]
fn a_published_site_is_ticked_and_can_be_taken_down() {
    let mut seen = fresh();
    let host = "ornek.com".into();
    let port = "3000".into();
    seen.sites = vec![Site { host, port }];
    let (mut app, _) = server_app(seen);
    let page = ask(&mut app, "site");
    let published = row(&page, "ornek.com 3000");
    assert_eq!(published.mark, Some(Mark::Done));
    let page = answer(&mut app, "site", "ornek.com 3000");
    assert!(
        titles(&page).contains(&"Geri al".into()),
        "{:?}",
        titles(&page)
    );
    let page = answer(&mut app, "site", "ornek.com 8080");
    assert_ne!(page.rows()[0].title, "Geri al");
}

fn netted(ssh: Second) -> Seen {
    let mut seen = walled();
    let device = |name: &str, at: &str| (name.to_string(), at.to_string());
    seen.net = Some(Net {
        host: "203.0.113.7".into(),
        devices: vec![
            device("telefon", "10.86.77.2"),
            device("tablet", "10.86.77.3"),
        ],
        running: true,
        ssh,
    });
    seen
}

/// Evdeki sunucunun adresi internetten ulaşılmaz; o adresin yanında yazar.
#[test]
fn the_servers_own_address_is_offered() {
    let mut seen = fresh();
    seen.address = Some("192.168.1.20".into());
    let (mut app, _) = server_app(seen);
    ask(&mut app, "private-net");
    let inside = "yalnızca bu ağın içinden".to_string();
    let own = "192.168.1.20".to_string();
    assert_eq!(choices(&app), [(own.clone(), inside, own)]);
    type_text(&mut app, "ev.ornek.com");
    assert_eq!(values(&app), ["ev.ornek.com"]);
}

#[test]
fn devices_come_and_go_by_their_names() {
    let (mut app, _) = server_app(netted(Second::Off));
    ask(&mut app, "net-device");
    let known = |name: &str, at: &str| (name.to_string(), at.to_string(), name.to_string());
    let both = [
        known("telefon", "10.86.77.2"),
        known("tablet", "10.86.77.3"),
    ];
    assert_eq!(choices(&app), both);
    type_text(&mut app, "Laptop");
    assert_eq!(values(&app), ["laptop"]);
    app.nav.search(String::new());
    type_text(&mut app, "tablet");
    assert_eq!(values(&app), ["tablet"], "aynı ad iki kez yazmaz");

    let page = answer(&mut app, "net-device", "laptop");
    assert_eq!(
        commands(&page),
        ["sudo sh /etc/nova/private-net add laptop"]
    );
    let page = answer(&mut app, "net-device", "tablet");
    assert!(titles(&page).contains(&"Geri al".into()));
}

/// Ağ kurulmadan SSH'yi ağa kapatmak ve cihaz eklemek gösterilmez; onay
/// yalnızca beklerken sorulur.
#[test]
fn closing_ssh_waits_for_the_network() {
    let shown = |seen: Seen| {
        let (mut app, _) = server_app(seen);
        app.run_action(Action::Open(PageId::SettingKind("network".into())));
        let found = titles(&app.page());
        let title = |id: &&&str| {
            let task = content::settings().task(id).unwrap();
            found.contains(&task.title.pick("tr").to_string())
        };
        let all = ["net-device", "ssh-private", "ssh-private-keep"];
        all.iter().filter(title).copied().collect::<Vec<_>>()
    };
    assert_eq!(shown(fresh()), Vec::<&str>::new());
    assert_eq!(shown(netted(Second::Off)), ["net-device", "ssh-private"]);
    assert_eq!(
        shown(netted(Second::Trying)),
        ["net-device", "ssh-private", "ssh-private-keep"]
    );

    let (mut app, _) = server_app(netted(Second::Off));
    let page = open(&mut app, "ssh-private");
    let steps = commands(&page);
    let at = |wanted: &str| steps.iter().position(|step| step.contains(wanted)).unwrap();
    assert!(at("ready") < at("nova-ssh-back.service"));
    assert!(
        at("enable --now nova-ssh-back.timer") < at("close"),
        "önce geri dönüş kurulur"
    );
    assert_eq!(at("close"), steps.len() - 1);
}
