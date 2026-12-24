//! Nova'nın kendi ayarları ve başka bir sistemin listeleri.

use super::page_apps::{install, names, row_of};
use super::pages::{page_app, press, selected, wait};
use super::*;
use crate::app::fetch::{Lists, NovaCheck};
use crate::app::pages::{Action, Block, Mark, Own, Page, PageId, Setting, View};
use crate::app::work::Goal;
use crate::i18n::{Language, Msg};
use crate::machine::{Machine, Role, System};
use crate::store::channel::SignedRefreshError;
use crate::ui::UiTheme;
use crate::update::{GitHubRelease, Version};
use crossterm::event::KeyCode;

fn open(app: &mut App, page: PageId) {
    app.nav.home();
    app.run_action(Action::Open(page));
}

fn choose(app: &mut App, row: &str) {
    let row = row_of(app, row);
    app.run_action(row.action);
}

fn ticked(page: &Page) -> Vec<String> {
    let rows = page.rows().into_iter();
    let ticked = rows.filter(|row| row.mark == Some(Mark::Done));
    ticked.map(|row| row.title.clone()).collect()
}

fn text_of(page: &Page) -> String {
    let mut text = page.subtitle.clone();
    for block in &page.text {
        match block {
            Block::Title(line) | Block::Para(line, _) => text += &format!("\n{line}"),
            Block::Fact { label, value, .. } => text += &format!("\n{label} {value}"),
            _ => {}
        }
    }
    text
}

fn on(system: System) -> App {
    let mut app = page_app();
    app.machine = Machine {
        system,
        name: system.name().into(),
        role: Role::Desktop,
    };
    app
}

/// Arka plandaki işin sonucunu bekler.
fn fetched(app: &mut App) {
    for _ in 0..200 {
        app.poll_fetch();
        if !app.renewing_lists() && !app.looking_for_nova() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    panic!("arka plan işi bitmedi");
}

/// Nova'nın kurulmasını bekler.
fn installed(app: &mut App) {
    for _ in 0..200 {
        app.poll_fetch();
        if !app.installing_nova() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    panic!("kurulum bitmedi");
}

#[test]
fn nova_settings_show_what_is_chosen() {
    let mut app = page_app();
    open(&mut app, PageId::Settings);
    assert_eq!(app.page().title, "Ayar değiştir");
    assert_eq!(app.page().path, "ayar");
    // Makinenin ayarlarından sonra Nova'nınkiler gelir.
    let names = names(&app);
    let own = names.iter().position(|name| name == "Sistem değiştir");
    assert_eq!(
        names[own.unwrap()..],
        [
            "Sistem değiştir",
            "Nova’nın teması",
            "Nova’nın dili",
            "Uygulamaların açıldığı klasör",
            "Nova’yı güncelle",
            "Listeleri yenile",
            "Eski görünüm",
        ]
    );
    let note = |name: &str| row_of(&app, name).note;
    assert_eq!(note("Sistem değiştir"), "şimdi Debian 13 sunucu");
    assert_eq!(
        note("Nova’nın teması"),
        UiTheme::Default.label_for(Language::TR)
    );
    assert_eq!(note("Nova’nın dili"), "Türkçe");
    let version = env!("CARGO_PKG_VERSION");
    assert_eq!(note("Nova’yı güncelle"), format!("şimdi {version}"));
}

#[test]
fn a_theme_is_applied_at_once_and_ticked() {
    let mut app = page_app();
    open(&mut app, PageId::NovaTheme);
    assert_eq!(names(&app).len(), UiTheme::all().len());
    let label = |theme: UiTheme| theme.label_for(Language::TR).to_string();
    assert_eq!(ticked(&app.page()), [label(UiTheme::Default)]);
    press(&mut app, KeyCode::Down);
    let chosen = selected(&app);
    press(&mut app, KeyCode::Enter);
    let theme = app.ui_theme();
    assert_ne!(theme, UiTheme::Default);
    assert_eq!(chosen, label(theme));
    assert_eq!(ticked(&app.page()), [label(theme)]);
    assert_eq!(app.state.file.prefs.theme.as_deref(), Some(theme.id()));
    assert_eq!(selected(&app), chosen, "seçim yerinde kalmalı");
    assert!(
        app.status_message.contains(&chosen),
        "{}",
        app.status_message
    );
}

#[test]
fn a_language_changes_every_word_at_once() {
    let mut app = page_app();
    open(&mut app, PageId::NovaLanguage);
    assert_eq!(names(&app).len(), Language::all().len());
    assert_eq!(ticked(&app.page()), ["Türkçe"]);
    choose(&mut app, "English");
    assert_eq!(ticked(&app.page()), ["English"]);
    assert_eq!(app.page().title, "Nova’s language");
    assert_eq!(app.state.file.prefs.language.as_deref(), Some("en"));
    // Dil adları kendi dilinde yazılır; yanlış seçen geri bulur.
    assert!(names(&app).contains(&"Türkçe".to_string()));
}

#[test]
fn a_setting_that_cannot_be_saved_says_so() {
    let mut app = page_app();
    app.state.path = Some("/proc/nova/state.toml".into());
    app.run_action(Action::Set(Setting::Theme(UiTheme::Forest)));
    let message = &app.status_message;
    assert!(Language::is_error_message(message), "{message}");
}

#[test]
fn another_system_brings_its_own_lists() {
    let mut app = page_app();
    open(&mut app, PageId::System);
    assert!(app.page().subtitle.contains("Debian 13 sunucu"));
    let offered = names(&app);
    assert!(
        offered.contains(&"Windows için bak".to_string()),
        "{offered:?}"
    );
    assert!(
        !offered.contains(&"Linux için bak".to_string()),
        "{offered:?}"
    );

    choose(&mut app, "Windows için bak");
    assert_eq!(app.system(), System::Windows);
    assert_eq!(app.nav.current(), &PageId::Home);
    assert!(
        app.status_message.contains("Windows"),
        "{}",
        app.status_message
    );
    assert!(!names(&app).contains(&"Uygulamalarımı aç".to_string()));

    open(&mut app, PageId::CommandKind("packages".into()));
    assert!(
        names(&app).contains(&"winget".to_string()),
        "{:?}",
        names(&app)
    );

    // Kurma yerine komutu kopyalama gelir.
    app.nav.viewing = Some(System::Fedora);
    open(&mut app, PageId::App("btop".into()));
    let actions: Vec<Action> = app.page().rows().iter().map(|r| r.action.clone()).collect();
    assert!(
        actions.iter().any(|a| matches!(a, Action::Copy(_))),
        "{actions:?}"
    );
    assert!(
        !actions.iter().any(|a| matches!(a, Action::Start { .. })),
        "{actions:?}"
    );

    // Sistem sayfası nerede olunduğunu gösterir ve geri götürür.
    open(&mut app, PageId::System);
    assert_eq!(ticked(&app.page()), ["Fedora için bak"]);
    let back = row_of(&app, "Bu makineye dön");
    assert_eq!(back.note, "Debian 13 sunucu");
    app.run_action(back.action);
    assert!(!app.is_foreign());
}

#[test]
fn a_server_can_be_a_desktop() {
    let mut app = page_app();
    let kinds = |app: &App| -> Vec<String> {
        app.store_kinds()
            .iter()
            .map(|(kind, _)| kind.to_string())
            .collect()
    };
    let as_server = kinds(&app);
    open(&mut app, PageId::System);
    assert_eq!(ticked(&app.page())[0], "Sunucu olarak kullan");
    choose(&mut app, "Masaüstü olarak kullan");
    assert_eq!(app.role(), Role::Desktop);
    assert_ne!(kinds(&app), as_server);
    assert_eq!(
        app.state.file.prefs.machine_role.as_deref(),
        Some("desktop")
    );
    assert_eq!(app.machine_name(), "Debian 13 masaüstü");
    assert_eq!(ticked(&app.page())[0], "Masaüstü olarak kullan");
    // Nova'nın kendi bulduğuna dönülürse kayıt kalkar.
    choose(&mut app, "Sunucu olarak kullan");
    assert_eq!(app.state.file.prefs.machine_role, None);
    assert_eq!(app.role(), Role::Server);
}

#[test]
fn a_saved_role_that_means_nothing_is_ignored() {
    let mut app = page_app();
    app.state.file.prefs.machine_role = Some("buzdolabı".into());
    assert_eq!(app.role(), Role::Server);
    for system in [System::Windows, System::MacOs, System::Android] {
        let mut app = on(system);
        open(&mut app, PageId::System);
        let rows = names(&app);
        assert!(
            !rows.iter().any(|row| row.contains("olarak kullan")),
            "{rows:?}"
        );
        // Ayar dosyası Linux'tan taşındıysa seçimi burada geçmez.
        let found = app.machine.role;
        let other = Role::ALL.into_iter().find(|role| *role != found).unwrap();
        app.state.file.prefs.machine_role = Some(other.id().into());
        assert_eq!(app.role(), found, "{system:?}");
    }
}

#[test]
fn a_terminal_can_be_chosen_when_there_is_one() {
    let row = "Uygulamalar nerede açılsın?";
    let mut app = page_app();
    open(&mut app, PageId::Settings);
    assert!(
        !names(&app).contains(&row.to_string()),
        "seçecek terminal yok"
    );

    app.world.find = |name| (name == "kitty").then(|| "/usr/bin/kitty".into());
    assert_eq!(row_of(&app, row).note, "bu pencerede");
    open(&mut app, PageId::NovaTerminal);
    assert_eq!(names(&app), ["Bu pencerede", "Kitty"]);
    assert_eq!(ticked(&app.page()), ["Bu pencerede"]);
    choose(&mut app, "Kitty");
    assert_eq!(ticked(&app.page()), ["Kitty"]);
    assert_eq!(
        app.state.file.prefs.preferred_terminal.as_deref(),
        Some("kitty")
    );
    assert!(!app.opens_here());
    // Seçilen terminal sonradan kaldırılsa da satır kaybolmaz.
    app.world.find = |_| None;
    assert_eq!(ticked(&app.page()), ["Kitty"]);
    choose(&mut app, "Bu pencerede");
    assert!(app.opens_here());
    assert_eq!(app.state.file.prefs.preferred_terminal, None);
}

#[test]
fn the_old_view_is_remembered_and_leads_back() {
    let mut app = page_app();
    app.run_action(Action::OldView);
    assert_eq!(app.view, View::Classic);
    assert!(app.state.file.prefs.classic_view);
    // Dönüş yolu eski ekranın Ayarlar sekmesinde.
    app.select_settings_tab();
    for _ in 0..20 {
        press(&mut app, KeyCode::Down);
    }
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.view, View::Pages);
    assert!(!app.state.file.prefs.classic_view);
    assert_eq!(app.nav.current(), &PageId::Home);
}

#[test]
fn the_view_stays_while_something_is_being_installed() {
    let mut app = page_app();
    let (sender, receiver) = std::sync::mpsc::channel::<()>();
    let gate = std::sync::Mutex::new(receiver);
    app.world.run = Arc::new(move |_, _, _| {
        let _ = gate.lock().unwrap().recv();
        Ok(None)
    });
    app.run_action(Action::Start {
        goal: Goal::Install,
        ids: vec!["btop".into()],
    });
    assert!(app.work_running());
    app.run_action(Action::OldView);
    assert_eq!(app.view, View::Pages);
    assert!(!app.state.file.prefs.classic_view);
    assert_eq!(app.status_message, app.say(Msg::WorkBusy));
    // Nova'nın kendisi de o sırada yenilenmez.
    app.fetch.nova = Some(NovaCheck::New(Box::new(release("99.1.0", true))));
    app.run_action(Action::UpdateNova);
    assert!(!app.installing_nova());
    drop(sender);
    super::page_work::finish(&mut app);
}

#[test]
fn lists_are_renewed_in_the_background() {
    let mut app = page_app();
    app.world.renew = |store, _| Lists {
        store: Store::from_entries(store.entries()[..40].to_vec())
            .map_err(SignedRefreshError::Rejected),
        commands: Err(SignedRefreshError::Rejected("imza tutmuyor".into())),
    };
    open(&mut app, PageId::Settings);
    choose(&mut app, "Listeleri yenile");
    assert_eq!(row_of(&app, "Listeleri yenile").note, "indiriliyor…");
    // İkinci basış ikinci bir indirme başlatmaz.
    choose(&mut app, "Listeleri yenile");
    fetched(&mut app);
    // Yenilenebilen yenilenir, yenilenemeyenin nedeni yazılır.
    assert_eq!(app.store.entries().len(), 40);
    let message = &app.status_message;
    assert!(Language::is_error_message(message), "{message}");
    assert!(message.contains("Mağaza yenilendi"), "{message}");
    assert!(message.contains("doğrulanamadı"), "{message}");

    app.world.renew = |store, _| Lists {
        store: Ok(store.clone()),
        commands: Ok(None),
    };
    choose(&mut app, "Listeleri yenile");
    fetched(&mut app);
    assert!(
        app.status_message.contains("40 uygulama"),
        "{}",
        app.status_message
    );

    // İnternet yoksa eldekiler durur, teknik özet yerine düz bir cümle gelir.
    app.world.renew = |_, _| Lists {
        store: Err(SignedRefreshError::Unreachable("curl: (6)".into())),
        commands: Err(SignedRefreshError::Unreachable("curl: (6)".into())),
    };
    choose(&mut app, "Listeleri yenile");
    fetched(&mut app);
    let message = &app.status_message;
    assert!(message.contains("sunucuya ulaşılamadı"), "{message}");
    assert!(!message.contains("curl"), "{message}");
    assert_eq!(app.store.entries().len(), 40);
}

pub(super) fn release(version: &str, file: bool) -> GitHubRelease {
    let page = "https://github.com/Teknoloji-Filozoflari/Nova/releases";
    GitHubRelease {
        tag_name: format!("v{version}"),
        version: Version::parse(version).unwrap(),
        body: String::new(),
        html_url: format!("{page}/tag/v{version}"),
        draft: false,
        prerelease: false,
        asset_name: file.then(|| "nova.tar.gz".into()),
        download_url: file.then(|| format!("{page}/download/v{version}/nova.tar.gz")),
        checksums_url: None,
    }
}

/// Yayında bu varmış gibi.
fn newest(app: &mut App, latest: Result<Option<GitHubRelease>, String>) {
    app.update_provider = Arc::new(FakeNovaUpdateProvider {
        current: Version::parse(env!("CARGO_PKG_VERSION")).unwrap(),
        latest,
    });
}

#[test]
fn a_new_nova_is_offered_not_installed() {
    let mut app = page_app();
    newest(&mut app, Ok(Some(release("99.1.0", true))));
    app.run_action(Action::Open(PageId::NovaUpdate));
    assert!(
        text_of(&app.page()).contains("Bakılıyor"),
        "{}",
        text_of(&app.page())
    );
    fetched(&mut app);
    let page = app.page();
    assert!(text_of(&page).contains("99.1.0"), "{}", text_of(&page));
    assert_eq!(page.rows()[0].title, "99.1.0 sürümünü kur");
    assert_eq!(page.rows()[0].action, Action::UpdateNova);
    assert!(!app.installing_nova());
    open(&mut app, PageId::Settings);
    assert_eq!(row_of(&app, "Nova’yı güncelle").note, "99.1.0 çıktı");

    // Bu makineye uygun dosyası yoksa kurmayı önermez, sitesini verir.
    newest(&mut app, Ok(Some(release("99.2.0", false))));
    app.run_action(Action::LookForNova);
    fetched(&mut app);
    app.run_action(Action::Open(PageId::NovaUpdate));
    let page = app.page();
    assert!(
        text_of(&page).contains("hazır dosyası yok"),
        "{}",
        text_of(&page)
    );
    assert!(matches!(page.rows()[0].action, Action::Copy(_)));
}

/// Yeni sürümü kurar ve bitmesini bekler.
fn install_nova(app: &mut App) {
    newest(app, Ok(Some(release("99.1.0", true))));
    app.run_action(Action::Open(PageId::NovaUpdate));
    fetched(app);
    choose(app, "99.1.0 sürümünü kur");
}

#[test]
fn the_new_nova_is_installed_on_its_own_page() {
    let mut app = page_app();
    app.world.install_nova = |release| {
        Ok(crate::update::UpdateOutcome {
            version: release.version.clone(),
            install_dir: "/tmp".into(),
            binary_path: std::env::current_exe().unwrap(),
            summary: "kuruldu".into(),
        })
    };
    install_nova(&mut app);
    assert!(!app.modal.is_open());
    let page = app.page();
    assert!(text_of(&page).contains("Kuruluyor"), "{}", text_of(&page));
    assert!(page.rows().is_empty(), "kurarken basılacak bir şey yok");
    // Nova birazdan yeniden açılacak: eski ekrana geçilmez, başka iş başlamaz.
    app.run_action(Action::OldView);
    assert_eq!(app.view, View::Pages);
    app.run_action(Action::Start {
        goal: Goal::Install,
        ids: vec!["btop".into()],
    });
    assert!(app.work.is_none());
    installed(&mut app);
    assert!(!app.running, "yeni Nova açılmak üzere");
    let restart = app.pending_self_restart.clone();
    assert_eq!(restart, Some(std::env::current_exe().unwrap()));
}

#[test]
fn a_nova_that_could_not_be_installed_says_why() {
    let mut app = page_app();
    app.world.install_nova = |_| Err("imza tutmuyor".into());
    install_nova(&mut app);
    installed(&mut app);
    assert!(app.running);
    let page = app.page();
    let text = text_of(&page);
    assert!(text.contains("Kurulamadı"), "{text}");
    assert!(text.contains("imza tutmuyor"), "{text}");
    assert_eq!(page.rows()[0].action, Action::UpdateNova, "yeniden denenir");
}

#[test]
fn a_nova_that_cannot_restart_itself_asks_for_it() {
    let mut app = page_app();
    app.world.install_nova = |release| {
        Ok(crate::update::UpdateOutcome {
            version: release.version.clone(),
            install_dir: "/tmp".into(),
            binary_path: "/boyle/bir/dosya/yok".into(),
            summary: "kuruldu".into(),
        })
    };
    install_nova(&mut app);
    installed(&mut app);
    assert!(app.running);
    let page = app.page();
    let text = text_of(&page);
    assert!(text.contains("kapatıp yeniden aç"), "{text}");
    assert!(!page.rows().iter().any(|r| r.action == Action::UpdateNova));
}

#[test]
fn the_newest_nova_has_nothing_to_install() {
    let same = release(env!("CARGO_PKG_VERSION"), true);
    for (latest, says) in [
        (Ok(Some(same)), "Nova güncel"),
        (Ok(None), "Nova güncel"),
        (Err("ağ yok".to_string()), "ağ yok"),
    ] {
        let mut app = page_app();
        newest(&mut app, latest);
        app.run_action(Action::Open(PageId::NovaUpdate));
        fetched(&mut app);
        let page = app.page();
        assert!(text_of(&page).contains(says), "{}", text_of(&page));
        let rows = page.rows();
        assert!(!rows.iter().any(|row| row.action == Action::UpdateNova));
        assert_eq!(rows[0].action, Action::LookForNova);
    }
}

/// Yazdığı komutu verdiği adla listeye ekler.
pub(super) fn add_tool(app: &mut App, name: &str, command: &str) {
    app.run_action(Action::Own(Own::Command(command.into())));
    app.run_action(Action::Own(Own::Name(name.into())));
    app.run_action(Action::Own(Own::Add));
}

#[test]
fn an_own_tool_can_be_added_and_taken_out() {
    let mut app = page_app();
    install(&mut app, &["btop"]);
    open(&mut app, PageId::Apps);
    add_tool(&mut app, "Benim aracım", "cargo");
    assert_eq!(app.status_message, "✓ Benim aracım eklendi.");
    let id = app.state.file.custom_tools.last().unwrap().id.clone();
    assert!(names(&app).contains(&"Benim aracım".to_string()));

    // Yalnızca kullanıcının eklediği çıkarılır. Mağazadan kurulan araçlar da
    // aynı dosyada durur ama kullanıcı eklemiş sayılmaz.
    let take_out = "Listeden çıkar".to_string();
    install(&mut app, &["btop", "eslint", &id]);
    app.sync_store_app_to_catalog("eslint");
    let synced = app.catalog.get_by_id("eslint").unwrap();
    assert_eq!(synced.origin, crate::config::EntryOrigin::User);
    for own in ["btop", "eslint"] {
        open(&mut app, PageId::App(own.into()));
        assert!(!names(&app).contains(&take_out), "{own}");
    }
    open(&mut app, PageId::Apps);
    let info = row_of(&app, "Benim aracım").info.unwrap();
    app.run_action(info);
    choose(&mut app, &take_out);
    // Önce sorar.
    assert!(app.catalog.get_by_id(&id).is_some());
    let page = app.page();
    assert!(page.title.contains("Benim aracım"), "{}", page.title);
    wait(500);
    press(&mut app, KeyCode::Enter);
    assert!(app.catalog.get_by_id(&id).is_none());
    assert!(app.state.file.custom_tools.iter().all(|tool| tool.id != id));
    assert_eq!(app.nav.current(), &PageId::Apps);
    assert!(app.status_message.contains("listeden çıktı"));
}

#[test]
fn an_own_tool_without_its_program_says_so() {
    let mut app = page_app();
    add_tool(&mut app, "Yok", "boyle-bir-program-yok");
    let message = &app.status_message;
    assert!(message.contains("programı bu makinede yok"), "{message}");
    assert!(!names(&app).contains(&"Yok".to_string()));
}

#[test]
fn nova_pages_draw_at_every_size_in_every_language() {
    use ratatui::{backend::TestBackend, Terminal};
    for language in Language::all() {
        let mut app = page_app();
        app.world.find = |_| Some("/usr/bin/x".into());
        app.state.file.prefs.language = Some(language.id().into());
        for page in [
            PageId::Settings,
            PageId::System,
            PageId::NovaTheme,
            PageId::NovaLanguage,
            PageId::NovaTerminal,
        ] {
            open(&mut app, page.clone());
            assert!(!app.page().rows().is_empty(), "{page:?}");
            assert!(!app.page().path.is_empty(), "{page:?}");
            for (width, height) in [(1, 1), (20, 5), (50, 24), (80, 24), (120, 40)] {
                let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
                terminal.draw(|f| crate::ui::draw(f, &app)).unwrap();
            }
        }
    }
}
