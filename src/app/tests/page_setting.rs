//! Ayar klasörleri, ayarın sayfası ve uygulandıktan sonraki seçenekler.

use super::page_commands::text_of;
use super::page_setup::{finish, fresh, person, server_app, settle, start, Shared};
use super::pages::{copied, page_app, press, selected, type_text, wait};
use super::*;
use crate::app::pages::{Action, Block, Item, Kind, Mark, Page, PageId, Row, Tone};
use crate::app::work::{Goal, Problem, Step};
use crate::content;
use crate::i18n::Msg;
use crate::machine::{Role, System};
use crate::settings::seen::{Daemon, Door, Second, Shell, Ssh, Updates, Wall, Wrote};
use crate::settings::Seen;
use crossterm::event::KeyCode;
use ratatui::{backend::TestBackend, Terminal};

pub(super) fn setting(id: &str) -> PageId {
    PageId::Setting(id.into())
}

fn folder(id: &str) -> PageId {
    PageId::SettingKind(id.into())
}

/// Ayarın sayfası, kendi klasöründen açılmış olarak.
pub(super) fn open(app: &mut App, id: &str) -> Page {
    let folders = &content::settings().folders;
    let holds = |id: &str| folders.iter().find(|f| f.all().any(|task| task == id));
    app.nav.home();
    if let Some(home) = holds(id) {
        app.nav.open(folder(&home.id));
    }
    app.run_action(Action::Open(setting(id)));
    app.page()
}

pub(super) fn titles(page: &Page) -> Vec<String> {
    page.rows().iter().map(|row| row.title.clone()).collect()
}

pub(super) fn row(page: &Page, title: &str) -> Row {
    let rows = page.rows();
    let row = rows.iter().find(|row| row.title == title);
    (*row.unwrap_or_else(|| panic!("{title} yok: {:?}", titles(page)))).clone()
}

/// Sayfadaki bilginin değeri; yoksa yoktur.
pub(super) fn fact(page: &Page, wanted: &str) -> Option<String> {
    let found = page.text.iter().find_map(|block| match block {
        Block::Fact { label, value, .. } if label == wanted => Some(value.clone()),
        Block::Colored { label, parts } if label == wanted => {
            Some(parts.iter().map(|(text, _)| text.as_str()).collect())
        }
        _ => None,
    });
    found
}

pub(super) fn commands(page: &Page) -> Vec<String> {
    let commands = page.text.iter().filter_map(|block| match block {
        Block::Command(text) => Some(text.clone()),
        Block::File(path) => Some(format!("+ {path}")),
        Block::Sweep(path) => Some(format!("- {path}")),
        _ => None,
    });
    commands.collect()
}

/// Sunucuya başka bir sistemdeymiş gibi bakar.
pub(super) fn on(system: System, seen: Seen) -> (App, Shared) {
    let (mut app, server) = server_app(seen);
    app.machine.system = system;
    app.machine.name = system.name().into();
    app.show_pages();
    (app, server)
}

pub(super) fn screen(app: &App, width: u16, height: u16) -> String {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    terminal.draw(|f| crate::ui::draw(f, app)).unwrap();
    let buffer = terminal.backend().buffer();
    let line = |y| -> String { (0..width).map(|x| buffer[(x, y)].symbol()).collect() };
    let lines: Vec<String> = (0..height).map(|y| line(y).trim_end().into()).collect();
    lines.join("\n")
}

/// Yalnızca root'u olan, anahtarı barındırıcının koyduğu makine.
pub(super) fn rented() -> Seen {
    let mut seen = fresh();
    seen.root = true;
    seen.me = "root".into();
    seen.user = None;
    seen.people = Vec::new();
    seen.root_keys = vec!["ssh-ed25519 AAAAkok ev".into()];
    seen
}

fn without_a_key() -> Seen {
    let mut seen = fresh();
    seen.people[0].keys = Some(0);
    seen
}

// --------------------------------------------------------------- Klasörler

#[test]
fn settings_are_listed_by_subject() {
    let (mut app, _) = server_app(fresh());
    app.nav.open(PageId::Settings);
    let page = app.page();
    assert_eq!(page.path, "ayar");
    assert_eq!(page.subtitle, app.say(Msg::SettingsText));
    let mut first: Vec<&str> = content::settings()
        .folders
        .iter()
        .map(|folder| folder.title.tr.as_deref().unwrap())
        .collect();
    // Masaüstü klasörü sunucuda yoktur.
    let space = first.iter().position(|title| *title == "Yer aç").unwrap();
    first.insert(space + 1, app.say(Msg::StartTitle));
    first.insert(9, app.say(Msg::ChangesTitle));
    assert_eq!(titles(&page)[..10], first[..10]);
    // Nova'nın kendi ayarları en altta, kendi başlığıyla durur.
    let Item::Heading(own) = &page.items[10] else {
        panic!("{:?}", page.items[10]);
    };
    assert_eq!(own, app.say(Msg::SettingsNova));
    assert!(titles(&page).contains(&"Sistem değiştir".to_string()));

    let updates = row(&page, "Güncelleme");
    let look = row(&page, "Saat, ad ve sistem");
    assert_eq!(look.note, "Saat dilimi, makinenin adı, bellek.");
    assert_eq!(updates.action, Action::Open(folder("updates")));
    assert_eq!(
        text_of(&updates.detail),
        "İçinde: sistemi güncelle, otomatik güncellemeyi aç."
    );
    let space = row(&page, "Yer aç");
    assert_eq!(
        text_of(&space.detail),
        "İçinde: güvenli olanların hepsini temizle, paket önbelleğini boşalt, eski günlükleri sil ve 2 iş daha."
    );
    // Kısaltmanın harfleri küçülmez.
    let people = row(&page, "Kullanıcılar ve SSH");
    assert!(
        text_of(&people.detail).starts_with("İçinde: kendi kullanıcını aç, yönetici yetkisi ver"),
        "{people:?}"
    );
    // Addaki virgül yola taşmaz: "ayar/saat".
    for (language, wanted) in [("tr", "ayar/saat"), ("en", "settings/clock")] {
        app.state.file.prefs.language = Some(language.into());
        app.nav.open(folder("machine"));
        assert_eq!(app.page().path, wanted);
    }
}

#[test]
fn each_setting_shows_how_it_is_now() {
    let mut seen = fresh();
    seen.auto_update = Some(true);
    seen.unused = Some(Vec::new());
    let (mut app, _) = server_app(seen);
    app.nav.open(folder("updates"));
    let page = app.page();
    assert_eq!(page.path, "ayar/güncelleme");
    assert_eq!(page.title, "Güncelleme");
    assert_eq!(page.subtitle, "Sistemin ve uygulamaların güncel kalsın.");
    let update = row(&page, "Sistemi güncelle");
    assert_eq!(update.note, "14 güncelleme, 13 tanesi güvenlik");
    assert_eq!(
        (update.note_tone, update.mark),
        (Tone::Warn, Some(Mark::Warn))
    );
    assert_eq!(update.action, Action::Open(setting("update")));
    assert!(text_of(&update.detail).starts_with("Yeni kurulan sistemde bile"));
    let automatic = row(&page, "Otomatik güncellemeyi aç");
    assert_eq!(automatic.note, "Açık, her gün denetleniyor");
    assert_eq!(
        (automatic.note_tone, automatic.mark),
        (Tone::Good, Some(Mark::Done))
    );
    // Açık duran ama acil olmayan ayar işaretsizdir.
    app.nav.open(folder("services"));
    let monitor = row(&app.page(), "Sunucunu izle");
    assert_eq!(monitor.note, "İzleme aracı yok");
    assert_eq!((monitor.note_tone, monitor.mark), (Tone::Dim, None));
    let services = row(&app.page(), "Çalışan servisler");
    assert_eq!(services.note, "yalnızca bakar");
}

#[test]
fn what_is_not_known_yet_is_not_guessed() {
    let mut app = page_app();
    let (sender, receiver) = std::sync::mpsc::channel::<()>();
    let gate = std::sync::Mutex::new(receiver);
    app.world.look = Arc::new(move |_, _| {
        let _ = gate.lock().unwrap().recv();
    });
    app.look_around();
    app.nav.open(folder("updates"));
    assert_eq!(row(&app.page(), "Sistemi güncelle").note, "bakılıyor");
    let page = open(&mut app, "update");
    assert_eq!(fact(&page, "şimdi").as_deref(), Some("bakılıyor"));
    drop(sender);
    super::page_setup::settle(&mut app);
    // Bakış bitti ama okunamadı: bir şey uydurulmaz.
    let page = open(&mut app, "update");
    assert_eq!(fact(&page, "şimdi"), None);
    app.nav.back();
    assert_eq!(row(&app.page(), "Sistemi güncelle").note, "");
}

/// Her sistemin ayarları kendi konularında durur; kurulu olmayan programa
/// dayanan iş gösterilmez.
#[test]
fn other_systems_have_their_own_settings() {
    for (system, wanted) in [
        (System::Windows, "Hazırda bekletmeyi kapat"),
        (System::MacOs, "Dock kendiliğinden gizlensin"),
        (System::Android, "Telefonunun dosyalarına eriş"),
    ] {
        let (mut app, _) = on(system, Seen::default());
        app.machine.role = Role::Desktop;
        app.nav.open(PageId::Settings);
        let page = app.page();
        assert_eq!(page.subtitle, app.say(Msg::SettingsText), "{system:?}");
        let folders: Vec<Row> = page
            .rows()
            .into_iter()
            .filter(|row| matches!(row.action, Action::Open(PageId::SettingKind(_))))
            .cloned()
            .collect();
        assert!(folders.len() >= 3, "{system:?}: {folders:?}");
        let inside = folders.iter().flat_map(|folder| {
            app.nav.home();
            app.run_action(folder.action.clone());
            titles(&app.page())
        });
        let inside: Vec<String> = inside.collect();
        assert!(inside.contains(&wanted.into()), "{system:?}: {inside:?}");
        assert!(!inside.contains(&"Sistemi güncelle".into()), "{system:?}");
        let updates = inside.contains(&"Uygulamaları güncelle".into());
        assert_eq!(
            updates,
            system == System::Android,
            "{system:?}: winget, brew yok"
        );
        app.nav.home();
        let home = row(&app.page(), "Ayar değiştir");
        assert_eq!(home.note, "güncelleme, ağ, disk, görünüm");
    }
    let (mut app, _) = server_app(fresh());
    assert_eq!(
        row(&app.page(), "Ayar değiştir").note,
        "güncelleme, SSH, güvenlik, disk"
    );
    app.machine.role = Role::Desktop;

    assert_eq!(
        row(&app.page(), "Ayar değiştir").note,
        "güncelleme, ağ, disk, görünüm"
    );
}

/// Paket yöneticisi bilinmeyen Linux'ta yalnızca her yerde aynı olan işler
/// vardır; kapta servis yöneticisi yoktur.
#[test]
fn only_what_can_be_done_here_is_listed() {
    let ids = |app: &App| -> Vec<String> {
        let tasks = content::settings().tasks().iter();
        let here = tasks.filter(|task| app.has_task(task));
        here.map(|task| task.id.clone()).collect()
    };
    let (debian, _) = server_app(fresh());
    let all = ids(&debian);
    assert!(all.contains(&"firewall".into()) && all.contains(&"live-log".into()));
    // Masaüstü uygulamalarının mağazası sunucuda gösterilmez.
    assert!(!all.contains(&"flathub".into()));

    let common = ["disk", "live-log", "zone", "ssh-key", "ports"];
    let named = ["firewall", "update", "fail2ban", "kernel", "monitor"];
    let (other, _) = on(System::Linux, fresh());
    let other = ids(&other);
    assert!(named.iter().all(|id| !other.contains(&id.to_string())));
    assert!(common.iter().all(|id| other.contains(&id.to_string())));

    let (arch, _) = on(System::Arch, fresh());
    let arch = ids(&arch);
    let servers = ["server-dilhane", "server-izlek", "server-sahife"];
    for there in common.iter().chain(&named).chain(&servers) {
        assert!(arch.contains(&there.to_string()), "{there}");
    }
    assert!(!arch.contains(&"auto-update".into()));

    let (suse, _) = on(System::OpenSuse, fresh());
    let suse = ids(&suse);
    let more = ["user", "admin", "auto-update", "ssh-password"];
    for there in common.iter().chain(&named).chain(&servers).chain(&more) {
        assert!(suse.contains(&there.to_string()), "{there}");
    }

    let mut seen = fresh();
    seen.systemd = false;
    let (container, _) = server_app(seen);
    let container = ids(&container);
    for missing in [
        "live-log",
        "restart-service",
        "zone",
        "fail2ban",
        "kernel",
        "ssh-password",
        "reboot",
    ] {
        assert!(!container.contains(&missing.into()), "{missing}");
    }
    for there in ["disk", "update", "user", "ports"] {
        assert!(container.contains(&there.into()), "{there}");
    }
}

#[test]
fn an_empty_subject_is_not_shown() {
    for system in [System::Arch, System::OpenSuse, System::Linux] {
        let (mut app, _) = on(system, fresh());
        app.nav.open(PageId::Settings);
        let page = app.page();
        for row in page.rows() {
            if let Action::Open(PageId::SettingKind(id)) = &row.action {
                app.nav.open(folder(id));
                assert!(!app.page().rows().is_empty(), "{id}");
                app.nav.back();
            }
        }
        assert!(page.rows().len() > 6);
    }
}

// ----------------------------------------------------------- Ayarın sayfası

#[test]
fn the_page_tells_everything_before_you_press_enter() {
    let mut seen = fresh();
    seen.ssh.ports = vec![2222];
    let (mut app, _) = server_app(seen);
    let page = open(&mut app, "firewall");
    assert_eq!(page.path, "ayar/ağ");
    assert_eq!(
        page.text[..3],
        [
            Block::Title("Güvenlik duvarını aç".into()),
            Block::Para(
                "Sunucuna yalnızca izin verdiğin kapılardan girilsin.".into(),
                Tone::Text
            ),
            Block::Gap,
        ]
    );
    let labels: Vec<&str> = page
        .text
        .iter()
        .filter_map(|block| match block {
            Block::Fact { label, .. } | Block::Colored { label, .. } => Some(label.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(labels, ["şimdi", "süre", "geri al", "port", "dikkat"]);
    assert_eq!(fact(&page, "şimdi").as_deref(), Some("Kapalı"));
    let cost = Block::Colored {
        label: "süre".into(),
        parts: vec![
            ("1 dakika, ".into(), Tone::Text),
            ("risk orta".into(), Tone::Warn),
        ],
    };
    assert!(page.text.contains(&cost), "{:?}", page.text);
    assert_eq!(fact(&page, "geri al").as_deref(), Some("sudo ufw disable"));
    assert_eq!(
        fact(&page, "dikkat").as_deref(),
        Some("Dışarıda kalmaman için önce SSH kapına (2222) izin verilir.")
    );
    let now = page
        .text
        .iter()
        .find(|block| matches!(block, Block::Fact { label, .. } if label == "şimdi"));
    assert!(
        matches!(
            now,
            Some(Block::Fact {
                mark: Some(Mark::Warn),
                tone: Tone::Warn,
                ..
            })
        ),
        "{now:?}"
    );
    assert_eq!(
        commands(&page),
        [
            "sudo apt install -y ufw",
            "sudo ufw allow 2222/tcp",
            "sudo ufw --force enable",
        ]
    );
    assert_eq!(titles(&page), ["Uygula", "Komutları kopyala"]);
    let apply = row(&page, "Uygula");
    assert_eq!(apply.note, "parolanı sudo sorar, Nova görmez");
    assert_eq!(apply.action, start(Goal::Apply, "firewall"));
    assert_eq!(apply.verb, Msg::PageKeyApply);
}

#[test]
fn a_file_is_shown_with_its_lines() {
    let (mut app, _) = server_app(fresh());
    let page = open(&mut app, "ssh-password");
    let at = page
        .text
        .iter()
        .position(|block| *block == Block::File("/etc/ssh/sshd_config.d/00-nova.conf".into()))
        .unwrap();
    let line = |text: &str| Block::Raw(format!("  {text}"), Tone::Dim);
    assert_eq!(
        page.text[at + 1..at + 5],
        [
            line("PasswordAuthentication no"),
            line("KbdInteractiveAuthentication no"),
            line("PermitRootLogin no"),
            Block::Command("sudo sshd -t".into()),
        ]
    );
    // Birden çok komutla geri alınan iş, uygulanınca tek satırla geri alınır.
    assert_eq!(
        fact(&page, "geri al").as_deref(),
        Some("Uyguladıktan sonra burada tek satırla")
    );
}

/// Kopyalanan yazı bir terminale yapıştırılınca aynı işi yapar.
#[test]
fn a_file_is_copied_as_a_command() {
    let (mut app, _) = server_app(fresh());
    open(&mut app, "ssh-password");
    app.run_action(row(&app.page(), "Komutları kopyala").action);
    assert_eq!(
        copied().last().unwrap(),
        "sudo tee /etc/ssh/sshd_config.d/00-nova.conf >/dev/null <<'EOF'\n\
         PasswordAuthentication no\n\
         KbdInteractiveAuthentication no\n\
         PermitRootLogin no\n\
         EOF\n\
         sudo sshd -t\n\
         sudo systemctl try-reload-or-restart ssh"
    );
    // Paketinden önce yazılan dosyanın klasörü daha yoktur.
    open(&mut app, "fail2ban");
    app.run_action(row(&app.page(), "Komutları kopyala").action);
    assert!(copied().last().unwrap().starts_with(
        "sudo mkdir -p /etc/fail2ban/jail.d\nsudo tee /etc/fail2ban/jail.d/nova.local"
    ));
    // root'un komutlarında sudo yazmaz.
    let mut seen = fresh();
    seen.root = true;
    let (mut app, _) = server_app(seen);
    open(&mut app, "ssh-password");
    app.run_action(row(&app.page(), "Komutları kopyala").action);
    assert!(copied().last().unwrap().starts_with("tee /etc/ssh"));
    // `/etc/hosts`'un yalnızca bir satırı değişir.
    app.setup.answers.insert("name".into(), "evsunucu".into());
    open(&mut app, "name");
    app.setup.answers.insert("name".into(), "evsunucu".into());
    app.run_action(row(&app.page(), "Komutları kopyala").action);
    assert_eq!(
        copied().last().unwrap(),
        "hostnamectl set-hostname evsunucu\n\
         sed -i -e '$a 127.0.1.1 evsunucu' -e '/^127\\.0\\.1\\.1[[:space:]]/d' /etc/hosts"
    );
}

#[test]
fn a_finished_setting_can_be_taken_back() {
    let mut seen = fresh();
    seen.wall = Some(Wall::Ufw);
    seen.present.insert("ufw".into());
    seen.ssh.password = Some(false);
    let (mut app, _) = server_app(seen);
    let page = open(&mut app, "firewall");
    assert_eq!(fact(&page, "şimdi").as_deref(), Some("Açık"));
    // İlk satır zararsızdır: alışkanlıkla basılan Enter duvarı kapatmaz.
    assert_eq!(titles(&page), ["Port aç", "Komutları kopyala", "Geri al"]);
    let undo = row(&page, "Geri al");
    assert_eq!(undo.action, start(Goal::Undo, "firewall"));
    assert_eq!(
        (undo.note.as_str(), undo.note_tone),
        ("sudo ufw disable", Tone::Code)
    );
    assert_eq!(undo.verb, Msg::PageKeyUndo);
    // Birden çok komut, çalışmadan önce sayfada tek tek yazar.
    let page = open(&mut app, "ssh-password");
    let text = text_of(&page.text);
    assert!(
        text.contains("geri al: sudo rm -f /etc/ssh/sshd_config.d/00-nova.conf"),
        "{text}"
    );
    assert!(
        text.contains(": sudo systemctl try-reload-or-restart ssh"),
        "{text}"
    );
    assert!(!text.contains("Uyguladıktan sonra"), "{text}");
}

/// Kendisi açılmamış şey geri alınmaz: elle yazılmış duvar, bakıma gerek
/// duymayan disk, Nova'nın kurmadığı izleme aracı.
#[test]
fn only_what_nova_would_do_can_be_taken_back() {
    let mut seen = fresh();
    seen.wall = Some(Wall::Other);
    seen.trim = Some(crate::settings::seen::Trim::Unneeded);
    seen.monitor = Some("htop");
    seen.ssh = Ssh::default();
    let (mut app, _) = server_app(seen);
    for id in ["firewall", "trim", "monitor", "ssh-password", "admin"] {
        let page = open(&mut app, id);
        assert!(app.task_state(id).unwrap().is_good(), "{id}");
        assert!(
            !titles(&page).contains(&"Geri al".into()),
            "{id}: {:?}",
            titles(&page)
        );
        assert!(!titles(&page).contains(&"Uygula".into()), "{id}");
        if id != "admin" {
            assert_eq!(fact(&page, "geri al"), None, "{id}");
        }
    }
}

#[test]
fn a_finished_setting_can_be_done_again_when_that_makes_sense() {
    let mut seen = fresh();
    seen.updates = Some(Updates::default());
    let (mut app, _) = server_app(seen);
    let page = open(&mut app, "update");
    let again = row(&page, "Yeniden denetle ve güncelle");
    assert_eq!(again.action, start(Goal::Apply, "update"));
    assert_eq!(page.rows()[0].title, again.title);
    // Yeniden başlatma gerekiyorsa buradan gidilir, gerekmiyorsa yazmaz.
    assert!(!titles(&page).contains(&"Makineyi yeniden başlat".into()));
    let mut seen = fresh();
    seen.updates = Some(Updates::default());
    seen.reboot = true;
    let (mut app, _) = server_app(seen);
    let page = open(&mut app, "update");
    assert_eq!(
        row(&page, "Makineyi yeniden başlat").note,
        "Bir güncelleme bunu bekliyor"
    );
}

/// Anahtarı olmayan kişi parolayla girişi kapatırsa sunucusuna bir daha
/// giremez.
#[test]
fn what_must_come_first_is_told_first() {
    let (mut app, _) = server_app(without_a_key());
    let page = open(&mut app, "ssh-password");
    assert_eq!(
        titles(&page),
        ["Önce: SSH anahtarını ekle", "Komutları kopyala"]
    );
    let first = row(&page, "Önce: SSH anahtarını ekle");
    assert_eq!(first.note, "yoksa sunucuna bir daha giremezsin");
    assert_eq!(first.note_tone, Tone::Warn);
    assert_eq!(first.action, Action::Open(setting("ssh-key")));

    // Barındırıcının makinesinde anahtar yalnızca root'tadır.
    let (mut app, _) = server_app(rented());
    let page = open(&mut app, "ssh-password");
    let first = row(&page, "Önce: Kendi kullanıcını aç");
    assert_eq!(first.note, "anahtar bir hesaba eklenir");
    assert_eq!(first.action, Action::Open(setting("user")));

    // Durumu okunamayan şey de tamam sayılmaz.
    let mut seen = fresh();
    seen.people[0].keys = None;
    let (mut app, _) = server_app(seen);
    let page = open(&mut app, "ssh-password");
    assert!(
        !titles(&page).contains(&"Uygula".into()),
        "{:?}",
        titles(&page)
    );

    // İş bittiyse önce ne yapılacağı artık önemli değildir.
    let mut seen = without_a_key();
    seen.ssh.password = Some(false);
    let (mut app, _) = server_app(seen);
    let page = open(&mut app, "ssh-password");
    assert!(titles(&page).contains(&"Geri al".into()));
    assert!(!titles(&page)[0].starts_with("Önce"), "{:?}", titles(&page));
}

/// Üzerinde site çalışan makinede duvar açılınca siteye ulaşılamaz; bu
/// uygulamadan önce yazar.
#[test]
fn the_ports_that_will_close_are_named() {
    let mut seen = fresh();
    let door = |port, udp| Door { port, udp };
    seen.doors = vec![
        door(22, false),
        door(80, false),
        door(443, false),
        door(51820, true),
    ];
    let (mut app, _) = server_app(seen.clone());
    let text = text_of(&open(&mut app, "firewall").text);
    assert!(
        text.contains("Şu an kullanılan 80, 443, 51820/udp dışarıya kapanır."),
        "{text}"
    );
    assert!(text.contains("“Port aç”"), "{text}");
    // Duvar açıkken kapanacak bir şey yoktur.
    seen.wall = Some(Wall::Ufw);
    let (mut app, _) = server_app(seen.clone());
    let text = text_of(&open(&mut app, "firewall").text);
    assert!(!text.contains("kapanır"), "{text}");
    // Yalnızca SSH dinleyen makinede de.
    seen.wall = Some(Wall::Off);
    seen.doors = vec![door(22, false)];
    let (mut app, _) = server_app(seen.clone());
    let text = text_of(&open(&mut app, "firewall").text);
    assert!(!text.contains("kapanır"), "{text}");
    // firewalld, Cockpit'in kapısını kendisi açık tutar.
    seen.doors = vec![door(9090, false)];
    let (mut app, _) = on(System::Fedora, seen);
    let text = text_of(&open(&mut app, "firewall").text);
    assert!(!text.contains("kapanır"), "{text}");
}

#[test]
fn looking_is_run_not_applied() {
    let (mut app, _) = server_app(fresh());
    let page = open(&mut app, "ports");
    assert_eq!(
        fact(&page, "etkisi").as_deref(),
        Some("Yalnızca bakar, bir şeyi değiştirmez")
    );
    assert_eq!(fact(&page, "süre"), None);
    let run = row(&page, "Çalıştır");
    assert_eq!(run.action, start(Goal::Look, "ports"));
    assert_eq!(run.verb, Msg::PageKeyRun);
    assert_eq!(run.note, "parolanı sudo sorar, Nova görmez");
    let page = open(&mut app, "disk");
    assert_eq!(row(&page, "Çalıştır").note, "yönetici parolası gerekmez");
}

/// Ekranı kaplayan programdan nasıl çıkılacağı, açılmadan önce okunur.
#[test]
fn the_way_out_is_told_before_the_screen_is_taken() {
    let (mut app, _) = server_app(fresh());
    let page = open(&mut app, "big-files");
    let read = fact(&page, "okunuşu").unwrap();
    assert!(read.contains("q ile çık"), "{read}");
    assert_eq!(fact(&open(&mut app, "ports"), "okunuşu"), None);
}

#[test]
fn a_known_problem_leads_to_its_fixes() {
    let mut seen = fresh();
    seen.disk = Some(95);
    seen.unused = Some(vec!["libeski".into()]);
    seen.sizes.insert("package-cache", 0);
    seen.sizes.insert("unused-packages", 300_000_000);
    let (mut app, _) = server_app(seen.clone());
    let page = open(&mut app, "disk");
    let rows = titles(&page);
    assert_eq!(rows[0], "Çalıştır");
    assert!(rows.contains(&"En çok ne yer kaplıyor?".into()), "{rows:?}");
    let clean = row(&page, "Güvenli olanların hepsini temizle");
    assert_eq!(clean.note, "300 MB yer açılır");
    seen.disk = Some(20);
    let (mut app, _) = server_app(seen);
    assert_eq!(
        titles(&open(&mut app, "disk")),
        ["Çalıştır", "Komutu kopyala"]
    );
}

#[test]
fn what_is_done_on_your_own_computer_is_only_copied() {
    let mut seen = without_a_key();
    seen.address = Some("192.168.1.20".into());
    let (mut app, _) = server_app(seen);
    let page = open(&mut app, "ssh-key");
    assert_eq!(
        fact(&page, "nerede").as_deref(),
        Some("Kendi bilgisayarında")
    );
    assert_eq!(
        commands(&page)[..2],
        ["ssh-keygen -t ed25519", "ssh-copy-id ayse@192.168.1.20"]
    );
    let text = text_of(&page.text);
    assert!(
        text.contains("Linux, macOS") && text.contains("Windows"),
        "{text}"
    );
    let unix = row(&page, "Linux, macOS için kopyala");
    assert_eq!(unix.note, "kendi bilgisayarında çalıştır");
    app.run_action(unix.action);
    assert_eq!(
        copied().last().unwrap(),
        "ssh-keygen -t ed25519\nssh-copy-id ayse@192.168.1.20"
    );
    app.run_action(row(&page, "Windows için kopyala").action);
    assert!(copied().last().unwrap().contains("$env:USERPROFILE"));
    assert!(!titles(&page).contains(&"Uygula".into()));

    let page = open(&mut app, "ssh-fails");
    assert_eq!(commands(&page), ["ssh -v ayse@192.168.1.20"]);
    assert!(fact(&page, "okunuşu").unwrap().contains("refused"));
    assert_eq!(
        titles(&page),
        ["Komutu kopyala", "SSH anahtarını ekle"],
        "SSH açık, anahtar yok"
    );
}

#[test]
fn a_setting_of_parts_opens_them() {
    let mut seen = fresh();
    seen.zone = Some("UTC".into());
    let (mut app, _) = server_app(seen);
    let page = open(&mut app, "clock");
    assert_eq!(fact(&page, "şimdi").as_deref(), Some("UTC, debian"));
    assert_eq!(titles(&page), ["Saat dilimini seç", "Makine adını ver"]);
    assert_eq!(row(&page, "Saat dilimini seç").note, "UTC, dünya saati");
    assert_eq!(row(&page, "Makine adını ver").mark, Some(Mark::Done));
}

#[test]
fn another_system_is_only_copied() {
    let (mut app, _) = server_app(fresh());
    app.nav.viewing = Some(System::Fedora);
    app.nav.open(folder("network"));
    let wall = row(&app.page(), "Güvenlik duvarını aç");
    assert_eq!((wall.note.as_str(), wall.mark), ("", None));
    let page = open(&mut app, "firewall");
    let text = text_of(&page.text);
    assert!(
        text.contains("Bu makine Debian 13. Komutu kopyala, Fedora üzerinde çalıştır."),
        "{text}"
    );
    assert_eq!(fact(&page, "şimdi"), None);
    assert_eq!(
        commands(&page),
        [
            "sudo dnf install -y firewalld",
            "sudo firewall-offline-cmd --add-port=22/tcp",
            "sudo systemctl enable --now firewalld",
        ]
    );
    assert_eq!(titles(&page), ["Komutları kopyala"]);
    // Bu makinede süren iş ve bu makinenin düzeltmeleri orada gösterilmez.
    let page = open(&mut app, "ssh-fails");
    assert_eq!(titles(&page), ["Komutu kopyala"]);
    app.nav.viewing = None;
    app.run_action(start(Goal::Apply, "firewall"));
    app.nav.viewing = Some(System::Fedora);
    let page = open(&mut app, "firewall");
    assert_eq!(titles(&page), ["Komutları kopyala"]);
    finish(&mut app);
}

/// Kabuğun dosyasını Nova'nın kendisi yazar; ne yazacağı ve neyi sileceği
/// yine görünür.
#[test]
fn a_shell_file_is_shown_copied_and_taken_back() {
    let with = |wrote| {
        let mut seen = fresh();
        seen.shells = vec![Shell {
            file: "/home/ayse/.bashrc".into(),
            lines: content::settings().shell("bash"),
            wrote,
        }];
        seen
    };
    let (mut app, _) = server_app(with(Wrote::Nothing));
    let page = open(&mut app, "shell");
    let file = Block::File("/home/ayse/.bashrc".into());
    let at = page.text.iter().position(|block| *block == file).unwrap();
    let line = |text: &str| Block::Raw(format!("  {text}"), Tone::Dim);
    assert_eq!(page.text[at + 1], line("HISTSIZE=50000"));
    assert_eq!(titles(&page), ["Uygula", "Komutu kopyala"]);
    app.run_action(row(&page, "Komutu kopyala").action);
    let text = copied().last().unwrap().clone();
    assert!(text.starts_with("cat >> /home/ayse/.bashrc <<'EOF'\n\n# >>> nova >>>\nHISTSIZE"));
    assert!(text.ends_with("\n# <<< nova <<<\nEOF"), "{text}");

    let (mut app, _) = server_app(with(Wrote::Same));
    let page = open(&mut app, "shell");
    assert_eq!(titles(&page), ["Komutu kopyala", "Geri al"]);
    assert_eq!(
        fact(&page, "geri al").as_deref(),
        Some("+ /home/ayse/.bashrc")
    );
    let told: Vec<&str> = page
        .text
        .iter()
        .filter_map(|block| match block {
            Block::Fact { value, .. } => Some(value.as_str()),
            _ => None,
        })
        .collect();
    assert!(
        told.contains(&"- # >>> nova >>> … # <<< nova <<<"),
        "{told:?}"
    );
}

/// Bakış bitince satırlar değişir. Tam o sırada basılan Enter, görülmemiş
/// satırı çalıştırmaz.
#[test]
fn a_page_that_changes_under_your_finger_starts_nothing() {
    let mut app = page_app();
    let (sender, receiver) = std::sync::mpsc::channel::<Seen>();
    let gate = std::sync::Mutex::new(receiver);
    app.world.look = Arc::new(move |_, tell| {
        if let Ok(seen) = gate.lock().unwrap().recv() {
            tell(seen);
        }
    });
    let log = Arc::new(std::sync::Mutex::new(Vec::new()));
    let ran = Arc::clone(&log);
    app.world.run = Arc::new(move |step: &Step, _, _| {
        ran.lock().unwrap().push(step.shown());
        Ok(None)
    });
    app.look_around();
    let page = open(&mut app, "firewall");
    assert_eq!(titles(&page), ["Komutları kopyala"]);
    wait(500);
    sender.send(fresh()).unwrap();
    drop(sender);
    super::page_setup::settle(&mut app);
    assert_eq!(selected(&app), "Uygula");
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.nav.current(), &setting("firewall"));
    wait(500);
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.nav.current(), &PageId::Work);
    finish(&mut app);
    assert!(!log.lock().unwrap().is_empty());
}

/// Bakış bir şeyi değiştirmediyse basılan Enter boşa gitmez.
#[test]
fn a_page_that_stays_the_same_listens_at_once() {
    let (mut app, _) = server_app(fresh());
    open(&mut app, "firewall");
    wait(60_000);
    app.look_around();
    assert!(app.looking());
    super::page_setup::settle(&mut app);
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.nav.current(), &PageId::Work);
    finish(&mut app);
}

#[test]
fn a_running_setting_is_not_started_twice() {
    let (mut app, _) = server_app(fresh());
    let (sender, receiver) = std::sync::mpsc::channel::<()>();
    let gate = std::sync::Mutex::new(receiver);
    app.world.run = Arc::new(move |_, _, _| {
        let _ = gate.lock().unwrap().recv();
        Ok(None)
    });
    open(&mut app, "firewall");
    app.run_action(start(Goal::Apply, "firewall"));
    app.nav.back();
    let page = app.page();
    assert_eq!(page.rows()[0].action, Action::Open(PageId::Work));
    assert_eq!(titles(&page).len(), 2, "{:?}", titles(&page));
    // Öbür ayarın sayfası bundan etkilenmez.
    let page = open(&mut app, "update");
    assert_eq!(page.rows()[0].title, "Uygula");
    drop(sender);
    finish(&mut app);
}

/// Her klasör ve her iş, her Linux'ta ve iki dilde: boş metin, dolmamış yer
/// yok; seçilecek en az bir satır var.
#[test]
fn every_setting_has_a_whole_page() {
    let everything_open = |mut seen: Seen| {
        seen.doors = vec![Door {
            port: 80,
            udp: false,
        }];
        seen.disk = Some(95);
        seen.reboot = true;
        seen
    };
    let machines = [fresh(), without_a_key(), rented(), Seen::default()];
    for system in [
        System::Debian,
        System::Ubuntu,
        System::Fedora,
        System::Arch,
        System::Linux,
    ] {
        for (i, seen) in machines.iter().enumerate() {
            for viewed in [None, Some(System::Fedora), Some(System::Debian)] {
                let (mut app, _) = on(system, everything_open(seen.clone()));
                app.nav.viewing = viewed;
                for language in ["tr", "en"] {
                    app.state.file.prefs.language = Some(language.into());
                    let here = content::settings().tasks().iter();
                    let here: Vec<_> = here.filter(|task| app.has_task(task)).collect();
                    assert!(here.len() > 5);
                    for task in here {
                        let page = open(&mut app, &task.id);
                        let what = format!(
                            "{} {system:?} {i} {viewed:?} {language}:\n{}\n{:?}",
                            task.id,
                            text_of(&page.text),
                            titles(&page)
                        );
                        let text = text_of(&page.text).replace("{{", "");
                        for part in text.split('{').skip(1) {
                            let name = part.split('}').next().unwrap();
                            let place = name.chars().all(|c| c.is_ascii_lowercase() || c == '_');
                            assert!(!place || name.is_empty(), "dolmamış {{{name}}}: {what}");
                        }
                        for block in &page.text {
                            let empty = match block {
                                Block::Fact { value, .. } => value.trim().is_empty(),
                                Block::Para(text, _) | Block::Title(text) => text.trim().is_empty(),
                                Block::Command(text) => text.trim().is_empty(),
                                _ => false,
                            };
                            assert!(!empty, "boş metin: {what}");
                        }
                        assert!(!page.rows().is_empty(), "satır yok: {what}");
                        for row in page.rows() {
                            assert!(!row.title.trim().is_empty(), "{what}");
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn it_fits_an_ordinary_window() {
    let (mut app, _) = server_app(fresh());
    open(&mut app, "firewall");
    let screen = screen(&app, 80, 24);
    for wanted in [
        "nova@debian:ayar/ağ",
        "şimdi     ! Kapalı",
        "süre      1 dakika, risk orta",
        "$ sudo ufw --force enable",
        "▌ Uygula",
        "Komutları kopyala",
        "enter uygula",
    ] {
        assert!(screen.contains(wanted), "{wanted} yok:\n{screen}");
    }
}

// -------------------------------------------------------- Uygulandıktan sonra

#[test]
fn after_a_risky_setting_nova_asks_if_you_can_still_get_in() {
    let (mut app, server) = server_app(fresh());
    open(&mut app, "firewall");
    wait(500);
    press(&mut app, KeyCode::Enter);
    finish(&mut app);
    let page = app.page();
    assert_eq!(
        titles(&page),
        ["Girebildim", "Giremedim, geri al", "Port aç"]
    );
    let good = row(&page, "Girebildim");
    assert_eq!(
        (good.note.as_str(), good.verb),
        ("listeye dön", Msg::PageKeyNext)
    );
    let undo = row(&page, "Giremedim, geri al");
    assert_eq!(
        (undo.note.as_str(), undo.note_tone),
        ("sudo ufw disable", Tone::Code)
    );
    assert_eq!(undo.action, start(Goal::Undo, "firewall"));

    // Girebildim, açıldığı listeye döner.
    wait(1000);
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.nav.current(), &folder("network"));
    assert_eq!(row(&app.page(), "Güvenlik duvarını aç").note, "Açık");

    // Geri alınınca soracak bir şey kalmaz.
    app.run_action(start(Goal::Undo, "firewall"));
    finish(&mut app);
    assert_eq!(titles(&app.page()), ["Listeye dön"]);
    assert_eq!(server.lock().unwrap().seen.wall, Some(Wall::Off));
}

#[test]
fn several_undo_commands_are_written_before_they_run() {
    let (mut app, _) = server_app(fresh());
    app.run_action(start(Goal::Apply, "ssh-password"));
    finish(&mut app);
    let page = app.page();
    let text = text_of(&page.text);
    assert!(
        text.contains("geri al: sudo rm -f /etc/ssh/sshd_config.d/00-nova.conf"),
        "{text}"
    );
    assert!(
        text.contains(": sudo systemctl try-reload-or-restart ssh"),
        "{text}"
    );
    assert_eq!(titles(&page), ["Girebildim", "Giremedim, geri al"]);
}

#[test]
fn an_ordinary_setting_ends_with_the_list() {
    let (mut app, _) = server_app(fresh());
    app.world.run = Arc::new(|_, _, _| Ok(None));
    let seen = app.seen().cloned().map(|mut seen| {
        seen.auto_update = Some(true);
        seen
    });
    let seen = seen.unwrap();
    app.world.look = Arc::new(move |_, tell| tell(seen.clone()));
    app.run_action(start(Goal::Apply, "auto-update"));
    finish(&mut app);
    let page = app.page();
    // Alışkanlıkla basılan Enter, yapılanı geri almaz.
    assert_eq!(titles(&page), ["Listeye dön", "Geri al"]);
    let text = text_of(&page.text);
    assert!(
        text.contains("geri al: + /etc/apt/apt.conf.d/20auto-upgrades"),
        "{text}"
    );
    assert!(
        text.contains("APT::Periodic::Unattended-Upgrade \"0\";"),
        "{text}"
    );
}

#[test]
fn a_setting_that_failed_can_be_tried_again() {
    let (mut app, server) = server_app(fresh());
    server.lock().unwrap().fail = "ufw allow";
    app.run_action(start(Goal::Apply, "firewall"));
    finish(&mut app);
    let page = app.page();
    assert_eq!(
        titles(&page),
        ["Yeniden dene", "Komutları kopyala", "Listeye dön"]
    );
    assert_eq!(
        row(&page, "Yeniden dene").action,
        start(Goal::Apply, "firewall")
    );
    assert_eq!(row(&page, "Yeniden dene").verb, Msg::PageKeyApply);
    app.run_action(row(&page, "Komutları kopyala").action);
    assert_eq!(
        copied().last().unwrap(),
        "sudo ufw allow 22/tcp\nsudo ufw --force enable",
        "biten komut yinelenmez"
    );
}

/// Komutlar bitti ama iş tamam değil. Makinede yine de bir şey değişmiş
/// olabilir: dışarıda bırakabilecek ayarda girebildiği sorulur.
#[test]
fn a_setting_that_did_not_take_hold_can_be_tried_again() {
    let mut seen = fresh();
    seen.auto_update = Some(false);
    let (mut app, server) = server_app(seen);
    server.lock().unwrap().deaf = true;
    app.run_action(start(Goal::Apply, "firewall"));
    finish(&mut app);
    assert_eq!(
        titles(&app.page()),
        ["Girebildim", "Giremedim, geri al", "Yeniden dene"]
    );
    app.run_action(start(Goal::Apply, "auto-update"));
    finish(&mut app);
    assert_eq!(
        titles(&app.page()),
        ["Listeye dön", "Yeniden dene", "Geri al"]
    );
}

/// Nova geri alamadıysa komutları kullanıcı çalıştırır.
#[test]
fn a_rescue_that_failed_can_be_copied() {
    let (mut app, _) = server_app(fresh());
    app.world.run = Arc::new(|step, _, _| match step {
        Step::Place(_) => Ok(None),
        _ => Err(Problem::Exit(Some(1))),
    });
    app.run_action(start(Goal::Apply, "ssh-password"));
    finish(&mut app);
    let page = app.page();
    assert_eq!(titles(&page)[0], "Geri alma komutlarını kopyala");
    app.run_action(page.rows()[0].action.clone());
    assert_eq!(
        copied().last().unwrap(),
        "sudo rm -f /etc/ssh/sshd_config.d/00-nova.conf\nsudo systemctl try-reload-or-restart ssh"
    );
}

#[test]
fn a_failed_undo_can_be_tried_again() {
    let (mut app, server) = server_app(fresh());
    app.run_action(start(Goal::Apply, "firewall"));
    finish(&mut app);
    server.lock().unwrap().fail = "disable";
    app.run_action(start(Goal::Undo, "firewall"));
    finish(&mut app);
    let page = app.page();
    assert_eq!(
        titles(&page),
        ["Yeniden dene", "Komutu kopyala", "Listeye dön"]
    );
    assert_eq!(
        row(&page, "Yeniden dene").action,
        start(Goal::Undo, "firewall")
    );
    server.lock().unwrap().fail = "";
    app.run_action(row(&page, "Yeniden dene").action);
    finish(&mut app);
    assert!(app.work_result().1);
}

/// Uygularken hazır bir sonuç yazısı olan işin geri alması da makineye bakılıp
/// söylenir.
#[test]
fn undoing_waits_to_see_the_machine() {
    let mut seen = fresh();
    seen.printing = Some(Daemon::Running);
    let (mut app, server) = server_app(seen);
    app.machine.role = Role::Desktop;
    app.run_action(start(Goal::Undo, "printer"));
    finish(&mut app);
    let undone = "Yazdırmayı aç: Eski hâline döndü".to_string();
    assert_eq!(app.work_result(), (undone, true));

    server.lock().unwrap().deaf = true;
    server.lock().unwrap().seen.printing = Some(Daemon::Running);
    app.forget_look();
    app.look_around();
    settle(&mut app);
    app.run_action(start(Goal::Undo, "printer"));
    finish(&mut app);
    assert!(!app.work_result().1);
}

#[test]
fn after_a_look_come_the_fixes() {
    let (mut app, _) = server_app(without_a_key());
    app.run_action(start(Goal::Look, "ports"));
    finish(&mut app);
    assert_eq!(titles(&app.page()), ["Listeye dön", "Yeniden bak"]);
    assert_eq!(
        row(&app.page(), "Yeniden bak").action,
        start(Goal::Look, "ports")
    );
    app.run_action(start(Goal::Look, "check-ssh"));
    finish(&mut app);
    let page = app.page();
    assert_eq!(
        titles(&page),
        [
            "Parolayla girişi kapat",
            "SSH anahtarını ekle",
            "Deneme saldırılarını engelle",
            "SSH’ye ikinci adım",
            "Listeye dön",
            "Yeniden bak"
        ]
    );
    assert_eq!(
        row(&page, "Parolayla girişi kapat").note,
        "Parolayla girilebiliyor"
    );
}

/// Mağazadaki fail2ban'in "Aç" satırı ayarın sonucunda çıkmaz.
#[test]
fn a_setting_never_offers_to_open_an_app() {
    let (mut app, _) = server_app(fresh());
    super::page_apps::install(&mut app, &["fail2ban"]);
    app.run_action(start(Goal::Apply, "fail2ban"));
    finish(&mut app);
    let page = app.page();
    assert!(
        page.rows()
            .iter()
            .all(|row| !matches!(row.action, Action::Launch { .. })),
        "{:?}",
        titles(&page)
    );
}

// ------------------------------------------------------------------- Arama

#[test]
fn a_setting_is_found_by_what_it_does() {
    let (mut app, _) = server_app(fresh());
    let mut first = |query: &str| {
        app.nav.home();
        type_text(&mut app, query);
        let page = app.page();
        let Item::Heading(group) = &page.items[0] else {
            panic!("{query}: {:?}", page.items);
        };
        assert_eq!(group, app.say(Msg::HomeSettings), "{query}");
        page.rows()[0].title.clone()
    };
    assert_eq!(first("güvenlik duvarı"), "Güvenlik duvarını aç");
    assert_eq!(first("firewall"), "Güvenlik duvarını aç");
    assert_eq!(first("ssh anahtarı"), "SSH anahtarını ekle");
    assert!(first("saat dilimi").starts_with("Saat dilimi"));
    assert_eq!(first("kullanıcı ekle"), "Kendi kullanıcını aç");
    assert_eq!(first("port aç"), "Port aç");
    assert_eq!(first("servisi yeniden başlat"), "Servisi yeniden başlat");
    assert_eq!(first("makineyi yeniden başlat"), "Makineyi yeniden başlat");
    assert_eq!(first("sunucuyu yeniden başlat"), "Makineyi yeniden başlat");
    assert_eq!(first("disk doldu"), "Disk ne kadar dolu?");
    assert_eq!(first("internet yok"), "İnternet yok");
    assert_eq!(first("ssh ile giremiyorum"), "SSH ile giremiyorum");
    assert_eq!(first("servis açılmıyor"), "Servis açılmıyor");
    assert_eq!(first("yedek al"), "Yedek al, geri yüklemeyi dene");
    let page = app.page();
    assert_eq!(page.rows()[0].note, "Kayıtlı yedek yok");
    wait(1000);
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.nav.current(), &setting("backup"));
    assert_eq!(selected(&app), app.page().rows()[0].title);
}

/// Ayarı değiştiren, yalnızca bakan kontrolden önce gelir.
#[test]
fn what_changes_a_setting_comes_before_what_checks_it() {
    let (mut app, _) = server_app(fresh());
    for (query, setting, check) in [
        (
            "güvenlik duvarı",
            "Güvenlik duvarını aç",
            "Güvenlik duvarı ve portlar",
        ),
        ("güncelle", "Sistemi güncelle", "Güncellemeler"),
        (
            "yedek",
            "Yedek al, geri yüklemeyi dene",
            "Yedek ve geri yükleme",
        ),
    ] {
        app.nav.home();
        type_text(&mut app, query);
        app.nav.show_group(Some(Kind::Setting));
        let found = titles(&app.page());
        let at = |name: &str| found.iter().position(|title| title == name);
        assert!(at(setting).unwrap() < at(check).unwrap(), "{found:?}");
    }
}

/// "konteyner" yazan bir program ya da ders arıyor; Docker kontrolü onların
/// önüne geçmez.
#[test]
fn a_check_does_not_push_the_programs_down() {
    let (mut app, _) = server_app(fresh());
    for query in ["konteyner", "nginx", "wireguard", "docker"] {
        app.nav.home();
        type_text(&mut app, query);
        let page = app.page();
        let settings = Item::Heading(app.say(Msg::HomeSettings).into());
        assert_ne!(page.items[0], settings, "{query}");
        assert!(page.items.contains(&settings), "{query}");
    }
}

/// "dil" yazan saat dilimini aramıyor; "fail2ban" yazan da İngilizcesinde
/// "fail" geçen ayarları.
#[test]
fn what_only_looks_alike_does_not_come_first() {
    let (mut app, _) = server_app(fresh());
    for (query, wanted) in [("dil", "Nova’nın dili"), ("tema", "Nova’nın teması")] {
        app.nav.home();
        type_text(&mut app, query);
        assert_eq!(app.page().rows()[0].title, wanted, "{query}");
    }
    app.nav.home();
    type_text(&mut app, "fail2ban");
    app.nav.show_group(Some(Kind::Setting));
    assert_eq!(titles(&app.page()), ["Deneme saldırılarını engelle"]);
}

#[test]
fn settings_are_found_in_english_too() {
    let (mut app, _) = server_app(fresh());
    app.state.file.prefs.language = Some("en".into());
    type_text(&mut app, "turn on the firewall");
    assert_eq!(app.page().rows()[0].title, "Turn on the firewall");
}

#[test]
fn settings_of_the_system_you_look_at_are_found() {
    let (mut app, _) = server_app(fresh());
    app.nav.viewing = Some(System::Windows);
    type_text(&mut app, "güvenlik duvarını aç");
    let page = app.page();
    let found = page.rows();
    let found = found
        .iter()
        .filter(|row| matches!(row.action, Action::Open(PageId::Setting(_))));
    let found: Vec<&Action> = found.map(|row| &row.action).collect();
    assert_eq!(found[0], &Action::Open(setting("system-firewall")));
    assert!(!found.contains(&&Action::Open(setting("firewall"))));
}

#[test]
fn an_answer_changes_the_commands() {
    let mut seen = fresh();
    seen.wall = Some(Wall::Ufw);
    seen.people.push(person("mehmet"));
    let (mut app, _) = server_app(seen);
    open(&mut app, "open-port");
    assert!(
        !titles(&app.page()).contains(&"Uygula".into()),
        "port daha seçilmedi"
    );
    app.setup
        .answers
        .insert("open-port".into(), "443/tcp".into());
    let page = app.page();
    assert_eq!(commands(&page), ["sudo ufw allow 443/tcp"]);
    assert!(titles(&page).contains(&"Uygula".into()));
}

/// Konunun yanında, içine girmeden durum yazar; bilinmiyorsa ne işe yaradığı.
#[test]
fn a_subject_says_what_is_going_on() {
    let note = |app: &App, id: &str| {
        let action = Action::Open(PageId::SettingKind(id.into()));
        let page = app.page();
        let row = page.rows().into_iter().find(|row| row.action == action);
        row.map(|row| (row.note.clone(), row.note_tone)).unwrap()
    };
    let mut seen = fresh();
    seen.wall = Some(Wall::Off);
    seen.updates = Some(Updates {
        all: 42,
        security: 0,
    });
    seen.sizes.insert("package-cache", 3 << 30);
    seen.disk = Some(44);
    seen.whole = true;
    let (mut app, _) = server_app(seen);
    app.nav.open(PageId::Settings);
    let said = |app: &App, id: &str, text: &str, tone: Tone| {
        assert_eq!(note(app, id), (text.into(), tone), "{id}");
    };
    said(&app, "updates", "42 güncelleme bekliyor", Tone::Dim);
    said(&app, "network", "güvenlik duvarı kapalı", Tone::Warn);
    said(&app, "disk", "%44 dolu", Tone::Dim);
    let (space, _) = note(&app, "space");
    assert!(space.ends_with(" GB açılabilir"), "{space}");

    // Başka bir sisteme bakarken bu makinenin durumu yazmaz.
    app.nav.viewing = Some(System::Fedora);
    said(
        &app,
        "updates",
        "Sistemin ve uygulamaların güncel kalsın.",
        Tone::Dim,
    );
}

/// Onaylanmayan ikinci adımda iş tektir: girebildiysen onayla, yoksa geri al.
#[test]
fn a_second_step_waits_for_one_answer() {
    let mut seen = fresh();
    seen.ssh.password = Some(false);
    let titled = |second: Second| {
        let mut seen = seen.clone();
        seen.second = Some(second);
        let (mut app, _) = server_app(seen);
        titles(&open(&mut app, "ssh-second"))
    };
    let keep = &content::settings().task("ssh-second-keep").unwrap().title;
    let count = |titles: &[String]| {
        titles
            .iter()
            .filter(|title| *title == keep.pick("tr"))
            .count()
    };
    assert_eq!(count(&titled(Second::Trying)), 1);
    assert_eq!(count(&titled(Second::Off)), 0);
    assert_eq!(count(&titled(Second::On)), 0);
    let undo = |second| titled(second).iter().any(|title| title == "Geri al");
    assert!(undo(Second::On) && undo(Second::Trying) && !undo(Second::Off));
}

/// Docker'ı ya da ufw'si olmayan makinede Docker'ın işi görünmez.
#[test]
fn closing_docker_ports_is_only_for_docker_behind_ufw() {
    let shown = |seen: Seen| {
        let (mut app, _) = server_app(seen);
        app.nav.home();
        let folders = &content::settings().folders;
        let home = folders
            .iter()
            .find(|f| f.all().any(|id| id == "docker-wall"));
        app.nav.open(folder(&home.unwrap().id));
        titles(&app.page())
            .iter()
            .any(|title| title.contains("Docker"))
    };
    assert!(!shown(fresh()));
    let mut seen = fresh();
    seen.switches.insert("docker-wall", false);
    assert!(shown(seen));
}
