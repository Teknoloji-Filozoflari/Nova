//! `sudo` olmayan ya da kullanıcının yönetici olmadığı makine: Nova root
//! olarak açılır.

use super::page_setup::{fresh, server_app, settle, start, Shared};
use super::pages::{copied, page_app, press, selected, wait};
use super::*;
use crate::app::open_here::HereRun;
use crate::app::pages::{Action, Block, Page, PageId, Row, Tone};
use crate::app::work::Goal;
use crate::i18n::Msg;
use crate::machine::{Role, System};
use crate::settings::Seen;
use crossterm::event::KeyCode;
use std::collections::BTreeMap;
use std::ffi::OsString;

fn setting(id: &str) -> PageId {
    PageId::Setting(id.into())
}

fn titles(page: &Page) -> Vec<String> {
    page.rows().iter().map(|row| row.title.clone()).collect()
}

fn row(page: &Page, title: &str) -> Row {
    let rows = page.rows();
    let row = rows.iter().find(|row| row.title == title);
    (*row.unwrap_or_else(|| panic!("{title} yok: {:?}", titles(page)))).clone()
}

fn fact(page: &Page, wanted: &str) -> Option<String> {
    page.text.iter().find_map(|block| match block {
        Block::Fact { label, value, .. } if label == wanted => Some(value.clone()),
        _ => None,
    })
}

fn commands(page: &Page) -> Vec<String> {
    let commands = page.text.iter().filter_map(|block| match block {
        Block::Command(text) => Some(text.clone()),
        _ => None,
    });
    commands.collect()
}

/// Debian kurulurken root parolası verildi: `sudo` yok, ayse yönetici değil.
pub(super) fn no_sudo() -> Seen {
    let mut seen = fresh();
    seen.can_sudo = false;
    seen.people[0].admin = false;
    seen.present.remove("sudo");
    seen.present.insert("su".into());
    seen
}

/// `sudo` var ama ayse onu kullanamaz.
pub(super) fn not_admin() -> Seen {
    let mut seen = no_sudo();
    seen.present.insert("sudo".into());
    seen
}

fn on(seen: Seen, id: &str) -> (App, Shared) {
    let (mut app, server) = server_app(seen);
    app.run_action(Action::Open(PageId::SettingKind("updates".into())));
    app.run_action(Action::Open(setting(id)));
    (app, server)
}

fn nova() -> String {
    std::env::current_exe().unwrap().display().to_string()
}

const AS_ROOT: &str = "Nova’yı root olarak aç";

#[test]
fn without_sudo_nova_is_opened_as_root_instead() {
    let (mut app, _) = on(no_sudo(), "update");
    let page = app.page();
    // root'un çalıştıracağı komutta sudo yazmaz; kopyalanan da çalışır.
    assert_eq!(
        commands(&page),
        [
            "apt update",
            "apt upgrade -y -o Dpkg::Options::=--force-confold"
        ]
    );
    assert_eq!(
        fact(&page, "yetki").as_deref(),
        Some("Bu makinede sudo yok, yönetici işini root yapar. Parolasını su sorar, Nova görmez.")
    );
    assert_eq!(titles(&page), [AS_ROOT, "Komutları kopyala"]);
    let as_root = row(&page, AS_ROOT);
    assert_eq!(as_root.action, Action::AsRoot);
    assert_eq!(as_root.note, format!("su --shell {} root", nova()));
    assert_eq!(as_root.note_tone, Tone::Code);
    app.run_action(row(&page, "Komutları kopyala").action);
    assert!(copied()
        .last()
        .unwrap()
        .starts_with("apt update\napt upgrade"));
}

#[test]
fn a_setting_never_ends_with_sudo_not_found() {
    let (mut app, server) = on(no_sudo(), "update");
    app.run_action(start(Goal::Apply, "update"));
    assert!(app.work.is_none());
    assert_eq!(app.status_message, app.say(Msg::WorkNeedsRoot));
    app.run_action(start(Goal::Undo, "monitor"));
    app.run_action(start(Goal::Look, "ports"));
    assert!(app.work.is_none());
    assert!(server.lock().unwrap().log.is_empty());
    // Dosya yazan ayar da root ister.
    for id in crate::content::settings()
        .tasks()
        .iter()
        .map(|task| &task.id)
    {
        app.run_action(Action::Open(setting(id)));
        for row in app.page().rows() {
            if let Action::Start { goal, ids } = &row.action {
                let (_, items) = app.setting_work(*goal, ids).unwrap();
                let steps = items.iter().flat_map(|item| &item.steps);
                for (step, _) in steps {
                    assert!(!step.needs_root(), "{id}: {step:?}");
                }
            }
        }
    }
}

#[test]
fn undoing_and_looking_need_the_same_rights() {
    let mut seen = no_sudo();
    seen.monitor = Some("btop");
    let (mut app, _) = on(seen, "monitor");
    assert_eq!(titles(&app.page()), [AS_ROOT, "Komutu kopyala"]);
    app.run_action(Action::Open(setting("ports")));
    assert_eq!(titles(&app.page())[0], AS_ROOT);
    assert!(!titles(&app.page()).contains(&"Çalıştır".into()));
    // root gerekmeyen iş olduğu gibi çalışır.
    for id in ["disk", "address"] {
        app.run_action(Action::Open(setting(id)));
        let page = app.page();
        assert_eq!(titles(&page)[0], "Çalıştır", "{id}");
        assert_eq!(fact(&page, "yetki"), None, "{id}");
    }
}

/// `sudo`'nun kuralı gruba değil hesaba yazılmış olabilir: deneyebilir.
#[test]
fn someone_who_is_not_an_admin_can_still_try() {
    let (app, _) = on(not_admin(), "update");
    let page = app.page();
    assert_eq!(titles(&page), [AS_ROOT, "Uygula", "Komutları kopyala"]);
    assert_eq!(commands(&page)[0], "sudo apt update");
    assert_eq!(
        fact(&page, "yetki").as_deref(),
        Some("ayse yönetici değil, sudo onu geri çevirebilir. Root parolasını biliyorsan Nova’yı root olarak aç.")
    );
}

#[test]
fn new_rights_start_at_the_next_login() {
    let mut seen = not_admin();
    seen.people[0].admin = true;
    seen.sudo_after_login = true;
    let (mut app, _) = on(seen, "update");
    let page = app.page();
    assert_eq!(titles(&page), [AS_ROOT, "Komutları kopyala"]);
    assert_eq!(
        fact(&page, "yetki").as_deref(),
        Some("Yönetici yetkin bir sonraki girişte başlar. Çıkıp yeniden gir ya da Nova’yı root olarak aç.")
    );
    app.run_action(start(Goal::Apply, "update"));
    assert!(app.work.is_none());
}

/// `su` da yoksa root olarak girmesi söylenir.
#[test]
fn without_su_the_person_has_to_log_in_as_root() {
    let mut seen = no_sudo();
    seen.present.remove("su");
    let (mut app, _) = on(seen, "update");
    let page = app.page();
    assert_eq!(titles(&page), ["Komutları kopyala"]);
    assert_eq!(
        fact(&page, "yetki").as_deref(),
        Some(app.say(Msg::WorkNeedsRoot))
    );
    app.run_action(Action::AsRoot);
    assert!(app.pending_here.is_none());
}

#[test]
fn an_admin_and_root_see_nothing_of_this() {
    let mut root = no_sudo();
    root.root = true;
    root.can_sudo = true;
    for (seen, first) in [(fresh(), "sudo apt update"), (root, "apt update")] {
        let (app, _) = on(seen, "update");
        let page = app.page();
        assert_eq!(titles(&page), ["Uygula", "Komutları kopyala"]);
        assert_eq!(commands(&page)[0], first);
        assert_eq!(fact(&page, "yetki"), None);
    }
}

/// Başka bir sisteme bakarken bu makinenin eksiği anlatılmaz.
#[test]
fn another_systems_commands_keep_their_sudo() {
    let (mut app, _) = on(no_sudo(), "update");
    app.nav.viewing = Some(crate::machine::System::Fedora);
    let page = app.page();
    assert_eq!(commands(&page), ["sudo dnf upgrade --refresh -y"]);
    assert_eq!(fact(&page, "yetki"), None);
    assert_eq!(titles(&page), ["Komutu kopyala"]);
}

/// `sudo` çalıştıysa hesabın yetkisi vardır; bir daha şüphe edilmez.
#[test]
fn sudo_that_worked_is_trusted_from_then_on() {
    let (mut app, _) = on(not_admin(), "update");
    app.run_action(start(Goal::Apply, "update"));
    super::page_setup::finish(&mut app);
    app.run_action(Action::Open(setting("firewall")));
    let page = app.page();
    assert_eq!(titles(&page), ["Uygula", "Komutları kopyala"]);
    assert_eq!(fact(&page, "yetki"), None);
    assert_eq!(app.task_state("user").unwrap().key, "good");
    // Komutu çalışmayanın yetkisi olduğu söylenemez.
    let (mut app, server) = on(not_admin(), "update");
    server.lock().unwrap().fail = "apt";
    app.run_action(start(Goal::Apply, "update"));
    super::page_setup::finish(&mut app);
    app.run_action(Action::Open(setting("firewall")));
    assert_eq!(titles(&app.page())[0], AS_ROOT);
}

#[test]
fn a_store_app_is_installed_as_root_where_sudo_is_missing() {
    let (mut app, _) = server_app(no_sudo());
    app.install_host.sudo = false;
    app.nav.open(PageId::App("htop".into()));
    let page = app.page();
    assert_eq!(titles(&page)[..2], [AS_ROOT, "Komutu kopyala"]);
    assert_eq!(commands(&page), ["apt install -y htop"]);
    assert!(!titles(&page).contains(&"Kur".into()));
    app.run_action(row(&page, "Komutu kopyala").action);
    assert_eq!(copied().last().unwrap(), "apt install -y htop");
}

/// Mağaza da ayarlarla aynı yetkiye bakar.
#[test]
fn a_store_app_needs_the_same_rights_as_a_setting() {
    let (mut app, _) = server_app(not_admin());
    app.nav.open(PageId::App("htop".into()));
    let page = app.page();
    assert_eq!(titles(&page)[..3], [AS_ROOT, "Kur", "Komutu kopyala"]);
    assert_eq!(commands(&page), ["sudo apt install -y htop"]);

    let mut seen = not_admin();
    seen.people[0].admin = true;
    seen.sudo_after_login = true;
    let (mut app, _) = server_app(seen);
    app.nav.open(PageId::App("htop".into()));
    assert_eq!(titles(&app.page())[..2], [AS_ROOT, "Komutu kopyala"]);
    app.run_action(start(Goal::Install, "htop"));
    assert!(app.work.is_none());
    // `sudo` vardır; eksik olan yeni bir giriştir.
    assert_eq!(app.status_message, app.say(Msg::RootNextLogin));
}

/// Listede de çalışacak komut yazar; başka sisteme bakarken oranınki.
#[test]
fn the_store_list_shows_the_command_that_works() {
    let command = |seen: Seen, viewing: Option<System>| {
        let (mut app, _) = server_app(seen);
        app.install_host.sudo = app.seen().unwrap().has("sudo");
        app.nav.viewing = viewing;
        app.nav.open(PageId::StoreKind("Sistem".into()));
        let page = app.page();
        let htop = Action::Open(PageId::App("htop".into()));
        let row = page.rows().into_iter().find(|row| row.action == htop);
        super::page_commands::text_of(&row.unwrap().detail)
    };
    assert!(command(no_sudo(), None).starts_with("apt install -y htop"));
    assert!(command(fresh(), None).starts_with("sudo apt install -y htop"));
    let away = command(no_sudo(), Some(System::Fedora));
    assert!(away.starts_with("sudo dnf install -y htop"), "{away}");
}

/// Orada kurulacak uygulamaya bu makinenin eksiği yazılmaz.
#[test]
fn another_systems_app_keeps_its_sudo() {
    let (mut app, _) = server_app(no_sudo());
    app.install_host.sudo = false;
    app.nav.viewing = Some(System::Fedora);
    app.nav.open(PageId::App("htop".into()));
    let page = app.page();
    assert_eq!(commands(&page), ["sudo dnf install -y htop"]);
    assert_eq!(fact(&page, "yetki"), None);
    assert!(!titles(&page).contains(&AS_ROOT.into()));
}

/// Sistem paketi olmayan uygulama root istemez.
#[test]
fn an_app_of_your_own_needs_no_root() {
    let (mut app, _) = server_app(no_sudo());
    app.install_host.sudo = false;
    app.nav.open(PageId::App("aichat".into()));
    app.install_host.tools.cargo = true;
    let page = app.page();
    assert_eq!(titles(&page)[0], "Kur");
    assert_eq!(fact(&page, "yetki"), None);
}

/// Kaldırma ve güncelleme sorusu da "sudo bulunamadı" ile bitmez.
#[test]
fn removing_an_app_asks_for_the_same_rights() {
    let confirm = |seen: Seen| {
        let (mut app, _) = server_app(seen);
        app.install_host.sudo = app.seen().unwrap().has("sudo");
        app.world.find = |_| Some("/usr/bin/htop".into());
        app.nav.open(PageId::Confirm {
            goal: Goal::Remove,
            ids: vec!["htop".into()],
        });
        app.page()
    };
    let page = confirm(no_sudo());
    assert_eq!(titles(&page), [AS_ROOT, "Vazgeç"]);
    assert_eq!(commands(&page), ["apt remove -y htop"]);
    assert!(fact(&page, "yetki").unwrap().contains("sudo yok"));
    // Parolayı `sudo`nun soracağı yazmaz: `sudo` yok.
    let said = super::page_commands::text_of(&page.text);
    assert!(!said.contains("Parolanı sudo sorar"), "{said}");

    let page = confirm(not_admin());
    assert_eq!(titles(&page), [AS_ROOT, "Vazgeç", "Kaldır"]);
    assert_eq!(commands(&page), ["sudo apt remove -y htop"]);
    let page = confirm(fresh());
    assert_eq!(titles(&page), ["Vazgeç", "Kaldır"]);
    assert_eq!(fact(&page, "yetki"), None);
}

// --------------------------------------------------------- root olarak açma

fn asked(app: &mut App) -> HereRun {
    app.run_action(Action::AsRoot);
    app.pending_here.take().expect("root olarak açılmalı")
}

#[test]
fn su_starts_nova_without_a_shell() {
    let (mut app, _) = on(no_sudo(), "update");
    let run = asked(&mut app);
    assert!(run.as_root);
    assert_eq!(run.shown, format!("su --shell {} root", nova()));
    let request = &run.prepared.request;
    assert!(request.program.ends_with("su"), "{request:?}");
    let args: Vec<OsString> = ["--shell", &nova(), "root"].map(OsString::from).into();
    assert_eq!(request.args, args);
}

/// Bekleyenin ortamında değişenler: yeni değerler, silinenler için `None`.
fn changes<'a>(
    app: &App,
    run: &HereRun,
    names: impl IntoIterator<Item = &'a &'a str>,
) -> BTreeMap<String, Option<String>> {
    let names = names.into_iter().map(OsString::from);
    let command = app.here_command(run, names);
    let changes = command.get_envs().map(|(name, value)| {
        let value = value.map(|value| value.to_string_lossy().into_owned());
        (name.to_string_lossy().into_owned(), value)
    });
    changes.collect()
}

/// root'un açtığı Nova kullanıcının dosyalarına yazmaz, onun klasörlerindeki
/// programları çalıştırmaz.
#[cfg(unix)]
#[test]
fn the_users_folders_are_not_handed_to_root() {
    let (mut app, _) = on(no_sudo(), "update");
    app.state.file.prefs.language = Some("en".into());
    app.state.file.prefs.theme = Some("orman".into());
    let run = asked(&mut app);
    let mine = [
        "XDG_CONFIG_HOME",
        "XDG_DATA_HOME",
        "XDG_RUNTIME_DIR",
        "NOVA_STATE",
        "NOVA_STORE_DIR",
        "NOVA_COMMANDS_DIR",
        "CARGO_HOME",
        "npm_config_prefix",
        "NPM_CONFIG_PREFIX",
        "SSH_AUTH_SOCK",
        "DBUS_SESSION_BUS_ADDRESS",
        "NOVA_DESKTOP_SOCKET",
        "HISTFILE",
    ];
    let kept = [
        "TERM",
        "LANG",
        "LC_CTYPE",
        "COLORTERM",
        "NOVA_SAFE_GLYPHS",
        "SSH_TTY",
        "https_proxy",
        "HTTP_PROXY",
        "NO_PROXY",
    ];
    let changes = changes(&app, &run, mine.iter().chain(&kept));
    for name in mine {
        assert_eq!(changes.get(name), Some(&None), "{name}");
    }
    for name in kept {
        assert_eq!(changes.get(name), None, "{name}");
    }
    let path = changes["PATH"].clone().unwrap();
    assert!(
        !path.contains("home") && path.contains("/usr/sbin"),
        "{path}"
    );
    assert_eq!(changes["USER"].as_deref(), Some("root"));
    assert_eq!(changes["LOGNAME"].as_deref(), Some("root"));
    // root'un Nova'sı kimin hesabı için çalıştığını bilir.
    assert_eq!(changes["SUDO_USER"].as_deref(), Some("ayse"));
    // Görünüşü değişmez.
    assert_eq!(changes["NOVA_LANGUAGE"].as_deref(), Some("en"));
    assert_eq!(changes["NOVA_THEME"].as_deref(), Some("orman"));
}

/// Kendi parolasını yazıp "yanlış parola" ile dönmesin.
#[test]
fn the_person_is_told_whose_password_is_asked() {
    let (mut app, _) = on(no_sudo(), "update");
    let run = asked(&mut app);
    let told = app.here_introduction(&run);
    let (why, command) = told.split_once("$ su --shell ").unwrap();
    assert!(
        why.contains("root’un parolasını yaz, kendi parolanı değil"),
        "{told}"
    );
    assert!(command.starts_with(&nova()));
    // Uygulama açılırken yalnızca komutu yazar.
    super::page_apps::install(&mut app, &["btop"]);
    app.run_action(Action::Launch {
        id: "btop".into(),
        way: None,
    });
    let run = app.pending_here.take().unwrap();
    assert!(app.here_introduction(&run).starts_with("\n$ btop\n"));
}

/// Uygulamalar kullanıcının ortamıyla açılır.
#[test]
fn an_app_keeps_the_environment() {
    let mut app = page_app();
    super::page_apps::install(&mut app, &["btop"]);
    app.run_action(Action::Launch {
        id: "btop".into(),
        way: None,
    });
    let run = app.pending_here.take().unwrap();
    assert!(!run.as_root);
    let names = ["XDG_CONFIG_HOME", "NOVA_STATE"].map(OsString::from);
    assert_eq!(app.here_command(&run, names).get_envs().count(), 0);
}

#[test]
fn opened_as_root_nova_looks_the_same_and_says_so() {
    let given = |name: &str| match name {
        "NOVA_LANGUAGE" => Some("en".to_string()),
        "NOVA_THEME" => Some("orman".to_string()),
        _ => None,
    };
    let mut app = page_app();
    app.install_host.root = true;
    assert!(app.opened_as_root(given));
    assert_eq!(app.ui_lang().id(), "en");
    assert_eq!(app.ui_theme().id(), "orman");
    assert_eq!(
        app.page().foot[0],
        "Nova is open as root. When you finish, press Esc to go back to your own account."
    );
    // root olarak giren kişinin açtığı Nova her zamanki gibidir; sıradan
    // hesabın verdiği değişkenlere de bakılmaz.
    for root in [true, false] {
        let mut app = page_app();
        app.install_host.root = root;
        assert!(!app.opened_as_root(|name| given(name).filter(|_| !root)));
        assert_eq!(app.ui_lang().id(), "tr");
        assert_eq!(
            app.page().foot[0],
            app.say_with(Msg::HomeMachine, &[("machine", "Debian 13 sunucu")])
        );
    }
}

/// Parolasını yazan, kaldığı sayfayı yeniden aramaz.
#[test]
fn root_goes_on_where_you_were() {
    let opened = |app: &mut App| {
        let run = asked(app);
        let given = changes(app, &run, []);
        let mut seen = no_sudo();
        (seen.root, seen.can_sudo) = (true, true);
        let (mut root, _) = server_app(seen);
        root.install_host.root = true;
        assert!(root.opened_as_root(|name| given.get(name).cloned().flatten()));
        root
    };
    let step = || PageId::Setting("update".into());
    let (mut app, _) = server_app(no_sudo());
    app.run_action(Action::Open(PageId::Setup));
    app.run_action(Action::Open(step()));
    let mut root = opened(&mut app);
    assert_eq!(root.nav.current(), &step());
    assert_eq!(titles(&root.page())[0], "Uygula");
    // Kurulum listesinden açılmış gibidir.
    assert_eq!(root.page().progress, Some((1, 10)));
    press(&mut root, KeyCode::Esc);
    assert_eq!(root.nav.current(), &PageId::Setup);
    press(&mut root, KeyCode::Esc);
    assert_eq!(root.nav.current(), &PageId::Home);

    // Kaldırma sorusu da sorulduğu gibi gelir; kendiliğinden kaldırmaz.
    let (mut app, _) = server_app(no_sudo());
    let remove = PageId::Confirm {
        goal: Goal::Remove,
        ids: vec!["htop".into()],
    };
    app.run_action(Action::Open(PageId::App("htop".into())));
    app.run_action(Action::Open(remove.clone()));
    let root = opened(&mut app);
    assert_eq!(root.nav.current(), &remove);
    assert_eq!(selected(&root), "Vazgeç");
    assert!(root.work.is_none());

    // Biten işin sayfası root'un Nova'sında yoktur, altındakiler vardır.
    let (mut app, _) = server_app(no_sudo());
    app.run_action(Action::Open(PageId::Setup));
    app.nav.open(PageId::Work);
    app.nav.open(step());
    let mut root = opened(&mut app);
    press(&mut root, KeyCode::Esc);
    assert_eq!(root.nav.current(), &PageId::Setup);
}

/// Anlaşılmayan sayfa adı yüzünden Nova açılmaz kalmaz.
#[test]
fn unknown_pages_are_ignored() {
    for pages in ["", "Setup", "[\"Nowhere\"]", "[{\"Setting\":7}]"] {
        let given = |name: &str| match name {
            "NOVA_LANGUAGE" => Some("tr".to_string()),
            "NOVA_THEME" => Some("varsayilan".to_string()),
            "NOVA_PAGES" => Some(pages.to_string()),
            _ => None,
        };
        let mut app = page_app();
        app.install_host.root = true;
        assert!(app.opened_as_root(given), "{pages}");
        assert_eq!(app.nav.current(), &PageId::Home, "{pages}");
    }
}

/// İstem satırı kiminle çalışıldığını kabuktaki gibi söyler.
#[test]
fn the_prompt_says_when_nova_is_root() {
    let mut app = page_app();
    let first = |app: &App| {
        let screen = super::page_setting::screen(app, 80, 24);
        screen.lines().next().unwrap().to_string()
    };
    assert!(first(&app).starts_with("  nova@debian"), "{}", first(&app));
    app.install_host.root = true;
    assert!(first(&app).starts_with("  root@debian"), "{}", first(&app));
}

#[test]
fn after_root_the_machine_is_looked_at_again() {
    let (mut app, server) = on(no_sudo(), "update");
    let looks = server.lock().unwrap().looks;
    server.lock().unwrap().seen = {
        let mut seen = not_admin();
        seen.people[0].admin = true;
        seen.sudo_after_login = true;
        seen
    };
    wait(1_000);
    app.back_from_root();
    settle(&mut app);
    assert_eq!(server.lock().unwrap().looks, looks + 1);
    assert!(fact(&app.page(), "yetki")
        .unwrap()
        .contains("bir sonraki girişte"));
}

#[test]
fn nova_is_not_opened_as_root_during_a_work() {
    let (mut app, _) = on(not_admin(), "update");
    let (sender, receiver) = std::sync::mpsc::channel::<()>();
    let gate = std::sync::Mutex::new(receiver);
    app.world.run = Arc::new(move |_, _, _| {
        let _ = gate.lock().unwrap().recv();
        Ok(None)
    });
    app.run_action(start(Goal::Apply, "update"));
    assert!(app.work_running());
    app.run_action(Action::AsRoot);
    assert!(app.pending_here.is_none());
    assert!(!app.status_message.is_empty());
    drop(sender);
    super::page_setup::finish(&mut app);
}

/// Yönetici değilken kurulum listesi de çalışır: iş root olarak açınca yapılır.
#[test]
fn the_list_is_there_without_rights_too() {
    let (mut app, _) = server_app(no_sudo());
    assert_eq!(app.role(), Role::Server);
    app.run_action(Action::Open(PageId::Setup));
    app.run_action(Action::Open(setting("user")));
    let page = app.page();
    // Önce sudo kurulur, sonra kullanıcı yetki alır.
    assert_eq!(
        commands(&page),
        ["apt install -y sudo", "usermod -aG sudo ayse"]
    );
    assert_eq!(
        titles(&page),
        [AS_ROOT, "Komutları kopyala", "Bu adımı atla"]
    );
}

// ----------------------------------------------- Windows ve macOS

const AS_ADMIN: &str = "Nova’yı yönetici olarak aç";

/// ayse'nin sıradan bir pencerede açtığı Nova, bu işin sayfasında.
fn another(system: System, id: &str) -> App {
    let mut seen = no_sudo();
    seen.present.insert("sudo".into());
    seen.switches.insert("system-firewall", false);
    let (mut app, _) = on(seen, id);
    app.machine.system = system;
    app.nav.open(setting(id));
    app
}

#[test]
fn windows_asks_before_nova_is_an_administrator() {
    let mut app = another(System::Windows, "system-firewall");
    let page = app.page();
    assert_eq!(titles(&page), [AS_ADMIN, "Komutu kopyala"]);
    assert_eq!(
        commands(&page),
        ["netsh advfirewall set allprofiles state on"],
        "Windows'ta sudo yazmaz"
    );
    assert_eq!(
        fact(&page, "yetki").as_deref(),
        Some(app.say(Msg::RootWindows))
    );
    let command = format!(
        "powershell -NoProfile -Command \"Start-Process -Verb RunAs -FilePath '{}'\"",
        nova()
    );
    assert_eq!(row(&page, AS_ADMIN).note, command);

    let run = asked(&mut app);
    assert_eq!(run.shown, command);
    let request = &run.prepared.request;
    assert_eq!(request.program, std::path::PathBuf::from("powershell"));
    assert_eq!(request.args.len(), 3);
    // Yeni pencereyi Windows açar; bu pencerenin ortamına dokunulmaz.
    assert!(changes(&app, &run, &["PATH", "USERNAME"]).is_empty());
    let said = app.here_introduction(&run).replace('\n', " ");
    assert!(said.contains("Windows şimdi izin soracak."), "{said}");
}

#[test]
fn a_task_for_the_administrator_does_not_start_without_permission() {
    let mut app = another(System::Windows, "system-firewall");
    app.run_action(start(Goal::Apply, "system-firewall"));
    assert!(app.work.is_none());
    assert_eq!(app.status_message, app.say(Msg::RootWindows));
    // Herkesin değiştirebildiği ayar izin istemez.
    app.nav.open(setting("file-extensions"));
    assert_eq!(titles(&app.page())[0], "Uygula");
    assert_eq!(fact(&app.page(), "yetki"), None);
}

#[test]
fn an_elevated_nova_applies_the_setting_itself() {
    let mut app = another(System::Windows, "system-firewall");
    let mut seen = app.seen().unwrap().clone();
    (seen.root, seen.can_sudo) = (true, true);
    app.saw(seen);
    assert_eq!(titles(&app.page())[0], "Uygula");
}

/// Mac'te root hesabı kapalıdır; `su` onu açmaz.
#[test]
fn a_mac_is_never_opened_as_root() {
    let app = another(System::MacOs, "system-firewall");
    let page = app.page();
    assert!(
        !titles(&page).contains(&AS_ROOT.into()),
        "{:?}",
        titles(&page)
    );
    let why = fact(&page, "yetki").unwrap();
    assert!(why.contains("ayse yönetici değil"), "{why}");
    assert!(!why.contains("root"), "{why}");
}

#[test]
fn a_quote_in_the_path_stays_in_the_path() {
    use crate::app::open_here::elevation;
    assert_eq!(
        elevation("C:\\Users\\O'Neil\\nova.exe"),
        "Start-Process -Verb RunAs -FilePath 'C:\\Users\\O''Neil\\nova.exe'"
    );
    // PowerShell eğik kesme işaretini de tırnak sayar.
    assert!(elevation("C:\\Ali’nin\\nova.exe").contains("Ali’’nin"));
}
