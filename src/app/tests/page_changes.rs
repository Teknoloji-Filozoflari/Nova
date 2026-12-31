//! "Nova ne değiştirdi?": ne yazılır, seçilince nereye gidilir, geri alınır mı?

use super::page_setting::{fact, row, screen, titles};
use super::page_setup::{finish, fresh, log, server_app, start};
use super::pages::page_app;
use super::*;
use crate::app::pages::{Action, Block, Item, Page, PageId, Tone};
use crate::app::work::Goal;
use crate::config::state::{Change, Deed, StateFile, CHANGES_KEPT};
use crate::i18n::Msg;
use crate::settings::seen::Wall;

const DAY: u64 = 24 * 60 * 60;

fn change(deed: Deed, id: &str, answer: Option<&str>, age: u64) -> Change {
    Change {
        deed,
        id: id.into(),
        name: id.into(),
        answer: answer.map(str::to_string),
        at: now_secs() - age,
        partly: false,
    }
}

fn history(app: &mut App) -> Page {
    app.nav.home();
    app.run_action(Action::Open(PageId::Changes));
    app.page_tick();
    app.page()
}

fn deeds(app: &App) -> Vec<(Deed, &str, Option<&str>, bool)> {
    let changes = app.state.file.changes.iter();
    changes
        .map(|one| (one.deed, &*one.id, one.answer.as_deref(), one.partly))
        .collect()
}

#[test]
fn what_nova_changes_is_listed_and_undone_from_the_list() {
    let (mut app, server) = server_app(fresh());
    app.run_action(start(Goal::Apply, "firewall"));
    finish(&mut app);
    let page = history(&mut app);
    let title = "Güvenlik duvarını aç";
    assert_eq!(titles(&page), [title]);
    assert_eq!(page.items[0], Item::Heading("Son 24 saat".into()));
    let one = row(&page, title);
    assert_eq!(one.note, "uygulandı · az önce");
    let undo =
        |block: &Block| matches!(block, Block::Fact { value, .. } if value == "sudo ufw disable");
    assert!(one.detail.iter().any(undo), "{:?}", one.detail);

    // Satırdan ayarın sayfasına, oradan geri almaya gidilir.
    app.run_action(one.action);
    assert_eq!(app.nav.current(), &PageId::Setting("firewall".into()));
    log(&server);
    app.run_action(row(&app.page(), "Geri al").action);
    finish(&mut app);
    assert_eq!(log(&server), ["sudo ufw disable"]);
    let page = history(&mut app);
    assert_eq!(titles(&page), [title, title]);
    assert_eq!(page.rows()[0].note, "geri alındı · az önce");
    // Geri alınmış olanın yanında yeniden geri alma yazmaz.
    assert!(!page.rows()[0].detail.iter().any(undo));
}

/// Hesap artık kullanılıyor olabilir; eski kayıttan silinmesi önerilmez.
#[test]
fn an_account_is_not_deleted_from_an_old_record() {
    let (mut app, server) = server_app(fresh());
    app.run_action(Action::Answer {
        task: "user".into(),
        value: "mehmet".into(),
    });
    app.run_action(start(Goal::Apply, "user"));
    app.begin_work();
    finish(&mut app);
    assert_eq!(
        deeds(&app),
        [(Deed::Applied, "user", Some("mehmet"), false)]
    );
    // Nova kapanıp açılmış: verilen yanıt yalnızca kayıttadır.
    let changes = app.state.file.changes.clone();
    let seen = server.lock().unwrap().seen.clone();
    let (mut app, _) = server_app(seen);
    app.state.file.changes = changes;
    let page = history(&mut app);
    let one = page.rows()[0].clone();
    assert!(one.title.ends_with(": mehmet"), "{}", one.title);
    let detail = format!("{:?}", one.detail);
    assert!(
        detail.contains("geri al") && !detail.contains("userdel mehmet"),
        "{detail}"
    );
    app.run_action(one.action);
    app.page_tick();
    assert!(!titles(&app.page()).contains(&"Geri al".to_string()));
}

#[test]
fn an_open_port_is_closed_from_the_list() {
    let mut seen = fresh();
    seen.wall = Some(Wall::Ufw);
    let (mut app, server) = server_app(seen);
    let port = change(Deed::Applied, "open-port", Some("8080/tcp"), 3 * DAY);
    app.state.file.changes = vec![port];
    let page = history(&mut app);
    assert_eq!(page.items[0], Item::Heading("Son 7 gün".into()));
    assert!(page.rows()[0].note.ends_with("3 gün önce"));
    app.run_action(page.rows()[0].action.clone());
    let page = app.page();
    let undo = fact(&page, "geri al").unwrap_or_default();
    assert!(undo.contains("8080/tcp"), "{undo} {page:?}");
    app.run_action(row(&page, "Geri al").action);
    finish(&mut app);
    assert_eq!(log(&server), ["sudo ufw delete allow 8080/tcp"]);
    let undone = (Deed::Undone, "open-port", Some("8080/tcp"), false);
    assert_eq!(deeds(&app)[0], undone);
}

/// Komutun çıktısı ve anahtar kayda geçmez; bakmak bir şey değiştirmez.
#[test]
fn looks_are_not_changes_and_keys_are_not_kept() {
    let (mut app, _) = server_app(fresh());
    app.run_action(start(Goal::Look, "ports"));
    finish(&mut app);
    assert!(app.state.file.changes.is_empty());
    let key = "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIGFh ev";
    app.run_action(Action::Answer {
        task: "ssh-key".into(),
        value: key.into(),
    });
    app.run_action(start(Goal::Apply, "ssh-key"));
    finish(&mut app);
    assert_eq!(deeds(&app), [(Deed::Applied, "ssh-key", None, false)]);
    let kept = toml::to_string(&app.state.file).unwrap();
    assert!(!kept.contains("AAAAC3"), "{kept}");
    // Yanıtı yazılmayan ayarın satırı, soruyu yeniden soran sayfayı açar.
    let page = history(&mut app);
    let action = &page.rows()[0].action;
    assert_eq!(*action, Action::Open(PageId::Setting("ssh-key".into())));
}

#[test]
fn a_change_that_stopped_halfway_is_marked() {
    // Duvar: paket kuruldu, kapı açılamadı.
    let (mut app, server) = server_app(fresh());
    server.lock().unwrap().fail = "ufw allow";
    app.run_action(start(Goal::Apply, "firewall"));
    finish(&mut app);
    let undone = {
        let item = &app.work.as_ref().unwrap().items[0];
        !item.undo.is_empty()
            && item
                .undo
                .iter()
                .all(|(_, state)| *state == crate::app::work::State::Done)
    };
    match undone {
        true => assert!(deeds(&app).is_empty()),
        false => assert_eq!(deeds(&app), [(Deed::Applied, "firewall", None, true)]),
    }

    // Geri alması olmayan iş yarıda kaldıysa yazar.
    let (mut app, server) = server_app(fresh());
    server.lock().unwrap().fail = "upgrade";
    app.run_action(start(Goal::Apply, "update"));
    finish(&mut app);
    assert_eq!(deeds(&app), [(Deed::Applied, "update", None, true)]);
    let page = history(&mut app);
    assert!(page.rows()[0].note.starts_with("yarım kaldı"));
    assert_eq!(page.rows()[0].note_tone, Tone::Warn);

    // İlk adımı bile olmayan iş hiçbir şeyi değiştirmemiştir.
    let (mut app, server) = server_app(fresh());
    server.lock().unwrap().fail = " ";
    app.run_action(start(Goal::Apply, "firewall"));
    finish(&mut app);
    assert!(app.state.file.changes.is_empty());
}

/// Geri alma komutu olmayan değişikliğin de ne yapılacağı yazar.
#[test]
fn every_applied_setting_tells_how_it_is_undone() {
    let (mut app, _) = server_app(fresh());
    for task in crate::content::settings().tasks() {
        if task.looks_only() || !app.has_task(task) || task.ask.is_some() {
            continue;
        }
        app.state.file.changes = vec![change(Deed::Applied, &task.id, None, 0)];
        let page = history(&mut app);
        let facts = page.rows()[0].detail.iter();
        let facts: Vec<_> = facts
            .filter_map(|block| match block {
                Block::Fact { value, .. } => Some(value.as_str()),
                _ => None,
            })
            .collect();
        assert!(!facts.is_empty(), "{}: geri dönüşü yazmıyor", task.id);
    }
}

/// İçerikten kalkmış ayar, Mağazadan çıkmış uygulama, bilinmeyen kimlik.
#[test]
fn records_of_things_that_are_gone_still_open() {
    let (mut app, _) = server_app(fresh());
    app.state.file.changes = vec![
        change(Deed::Applied, "eski-ayar", None, 0),
        change(Deed::Undone, "eski-ayar", Some("x"), DAY),
        change(Deed::Installed, "olmayan-uygulama", None, 8 * DAY),
        change(Deed::Removed, "winget:Yok.Yok", None, 40 * DAY),
        change(Deed::Installed, "desktop:yok", None, 70 * DAY),
        change(Deed::TurnedOff, "service:yok", None, 400 * DAY),
        change(Deed::Applied, "open-port", None, 400 * DAY),
        change(Deed::Applied, "firewall", Some("gereksiz"), 400 * DAY),
    ];
    let page = history(&mut app);
    assert_eq!(page.rows().len(), 8);
    for at in 0..8 {
        let page = history(&mut app);
        app.run_action(page.rows()[at].action.clone());
        app.page_tick();
        let drawn = screen(&app, 80, 24);
        assert!(
            !app.page().items.is_empty() || !app.page().text.is_empty(),
            "{at}: {drawn}"
        );
        assert!(app.work.is_none(), "{at}: hiçbir şey çalışmaz");
    }
}

#[test]
fn installed_and_removed_apps_are_listed_only_when_done() {
    let mut app = page_app();
    app.world.run = Arc::new(|_, _, _| Ok(None));
    app.run_action(start(Goal::Install, "bat"));
    super::page_work::finish(&mut app);
    assert_eq!(deeds(&app), [(Deed::Installed, "bat", None, false)]);
    app.world.run = Arc::new(|_, line, _| {
        line("0 upgraded, 0 newly installed, 0 to remove");
        Ok(None)
    });
    app.run_action(start(Goal::Update, "bat"));
    super::page_work::finish(&mut app);
    assert_eq!(app.state.file.changes.len(), 1, "yeni sürüm yoktu");
    app.world.run = Arc::new(|_, _, _| Err(crate::app::work::Problem::Exit(Some(1))));
    app.run_action(start(Goal::Install, "fd"));
    super::page_work::finish(&mut app);
    assert_eq!(app.state.file.changes.len(), 1, "kurulamadı");
}

#[test]
fn the_list_is_short_and_old_files_still_load() {
    let old = "commands_level = 1\n";
    let mut file: StateFile = toml::from_str(old).unwrap();
    assert!(file.changes.is_empty());
    assert!(!toml::to_string(&file).unwrap().contains("changes"));
    for n in 0..CHANGES_KEPT + 5 {
        file.remember_change(change(Deed::Installed, &n.to_string(), None, 0));
    }
    assert_eq!(file.changes.len(), CHANGES_KEPT);
    assert_eq!(file.changes[0].id, (CHANGES_KEPT + 4).to_string());
    let back: StateFile = toml::from_str(&toml::to_string(&file).unwrap()).unwrap();
    assert_eq!(back.changes, file.changes);
}

#[test]
fn the_page_is_in_the_settings_of_this_machine_only() {
    let (mut app, _) = server_app(fresh());
    let open = Action::Open(PageId::Changes);
    app.run_action(Action::Open(PageId::Settings));
    let has = |app: &App| app.page().rows().iter().any(|row| row.action == open);
    assert!(has(&app));
    // Daha hiçbir şey değişmediyse listenin ne zaman başladığı yazar.
    let page = history(&mut app);
    assert!(page.items.is_empty());
    assert_eq!(
        page.text,
        [Block::Para(app.say(Msg::ChangesNone).into(), Tone::Text)]
    );
    app.nav.home();
    app.run_action(Action::View(crate::machine::System::Fedora));
    app.nav.home();
    app.run_action(Action::Open(PageId::Settings));
    assert!(!has(&app));
}
