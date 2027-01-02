//! Uygulama listeni taşı.

use super::page_apps::{install, names, row_of};
use super::page_desktop::{desk, open, vlc};
use super::page_work::finish;
use crate::app::pages::{Action, ListDeed, PageId};
use crate::app::work::Goal;
use crate::app::App;
use crate::config::state::StateFile;
use crate::config::transfer::parse_export;
use crate::i18n::Msg;
use crate::machine::Role;
use crate::store::held::Held;
use crate::store::InstallMethod;
use std::path::{Path, PathBuf};
use std::sync::Arc;

const PAGE: &str = "Uygulama listeni taşı";

/// Kendi ev dizini olan masaüstü; diske yazılanlar orada kalır.
fn at_home(tag: &str, mut app: App) -> (App, PathBuf) {
    let home = std::env::temp_dir().join(format!("nova-tasi-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&home);
    std::fs::create_dir_all(home.join("Belgeler")).unwrap();
    app.home_dir = home.clone();
    app.state.path = Some(home.join("state.toml"));
    (app, home)
}

fn written(home: &Path) -> Vec<PathBuf> {
    let files = std::fs::read_dir(home.join("Belgeler")).unwrap();
    files.map(|file| file.unwrap().path()).collect()
}

/// Makineye bakılmasını ve dosyanın yazılmasını bekler.
fn save(app: &mut App) {
    let action = row_of(app, "Listeyi dosyaya yaz").action;
    app.run_action(action);
    let started = std::time::Instant::now();
    while app.looking_for_programs() || app.looks_at_held() {
        assert!(started.elapsed().as_secs() < 20, "bakış bitmedi");
        app.poll_work();
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    app.poll_work();
}

fn saved_state(home: &Path) -> StateFile {
    let text = std::fs::read_to_string(home.join("state.toml")).unwrap();
    toml::from_str(&text).unwrap()
}

#[test]
fn apps_move_to_a_new_machine_with_one_question() {
    // Eski makine: bir Mağaza uygulaması, bir pencereli uygulama.
    let (old, _, _) = desk(vec![vlc()]);
    let (mut old, old_home) = at_home("eski", old);
    install(&mut old, &["btop", "htop"]);
    old.world.find = |name| Some(PathBuf::from("/usr/bin").join(name));
    old.world.held = Arc::new(|_| Held::with(InstallMethod::Apt, &["btop"]));
    open(&mut old, PageId::MoveApps);
    save(&mut old);
    let files = written(&old_home);
    assert_eq!(files.len(), 1, "{files:?}");
    let name = files[0].file_name().unwrap().to_str().unwrap().to_string();
    assert!(
        name.starts_with("nova-") && name.ends_with(".toml"),
        "{name}"
    );
    assert!(old.status_message.contains(&name), "{}", old.status_message);
    let mut export = parse_export(&std::fs::read_to_string(&files[0]).unwrap()).unwrap();
    let list = export.app_list();
    assert_eq!(list.apps, ["btop", "desktop:vlc", "htop"]);
    assert_eq!(list.held, ["btop"]);

    // Yeni makine: dosya İndirilenler'de, htop zaten kurulu.
    let (new, _, log) = desk(Vec::new());
    let (mut new, home) = at_home("yeni", new);
    install(&mut new, &["htop"]);
    new.world.find = |name| Some(PathBuf::from("/usr/bin").join(name));
    new.world.held = Arc::new(|_| Held::with(InstallMethod::Apt, &[]));
    std::fs::create_dir(home.join("İndirilenler")).unwrap();
    std::fs::copy(&files[0], home.join("İndirilenler").join(&name)).unwrap();
    open(&mut new, PageId::Apps);
    assert_eq!(row_of(&new, PAGE).note, new.say(Msg::MoveNote));
    open(&mut new, PageId::MoveApps);
    let take = names(&new);
    let take = take.iter().find(|row| row.ends_with("içindeki listeyi al"));
    let take = row_of(&new, take.expect("dosya bulunmadı"));
    assert_eq!(take.note, "burada olmayan 2 uygulama");
    new.run_action(take.action);
    assert_eq!(
        saved_state(&home).waiting_apps,
        ["btop", "desktop:vlc", "htop"]
    );
    // Alınan dosya bir daha önerilmez; kurulum hiçbir şey sormadan başlamaz.
    assert!(!names(&new).iter().any(|row| row.ends_with("listeyi al")));
    assert!(log.lock().unwrap().is_empty());

    let ask = row_of(&new, "Eksik 2 uygulamayı kur").action;
    let Action::Open(PageId::Confirm { goal, ids }) = &ask else {
        panic!("{ask:?}");
    };
    assert_eq!((*goal, ids.len()), (Goal::Install, 2));
    let ids = ids.clone();
    open(
        &mut new,
        PageId::Confirm {
            goal: Goal::Install,
            ids: ids.clone(),
        },
    );
    let text = format!("{:?}", new.page().text);
    assert!(text.contains("btop") && text.contains("VLC"), "{text}");
    new.run_action(Action::Start {
        goal: Goal::Install,
        ids,
    });
    finish(&mut new);
    assert!(!log.lock().unwrap().is_empty());
    // Kurulanlar artık beklenmez; sonradan kaldırılırsa yeniden önerilmez.
    assert_eq!(saved_state(&home).waiting_apps, ["htop"]);

    // btop kuruldu: eskisi gibi sabitlenebilir.
    install(&mut new, &["htop", "btop"]);
    new.nav.home();
    open(&mut new, PageId::MoveApps);
    save(&mut new);
    let hold = row_of(&new, "Eskisi gibi 1 sürümü sabitle").action;
    let wanted = PageId::Confirm {
        goal: Goal::Hold,
        ids: vec!["btop".into()],
    };
    assert_eq!(hold, Action::Open(wanted));
    std::fs::remove_dir_all(old_home).unwrap();
    std::fs::remove_dir_all(home).unwrap();
}

#[test]
fn what_cannot_be_installed_here_is_named_and_the_list_can_be_dropped() {
    let (app, _, _) = desk(Vec::new());
    let (mut app, home) = at_home("yok", app);
    app.machine.role = Role::Server;
    app.state.file.waiting_apps = vec!["desktop:vlc".into(), "boyle-bir-sey-yok".into()];
    open(&mut app, PageId::Apps);
    // Kurulamayanlar için sayı gösterip kullanıcıyı çağırmaz.
    assert_eq!(row_of(&app, PAGE).note, app.say(Msg::MoveNote));
    open(&mut app, PageId::MoveApps);
    let text = format!("{:?}", app.page().text);
    assert!(
        text.contains("VLC") && text.contains("boyle-bir-sey-yok"),
        "{text}"
    );
    assert!(!names(&app).iter().any(|row| row.starts_with("Eksik")));
    app.run_action(row_of(&app, "Listeyi bırak").action);
    assert!(saved_state(&home).waiting_apps.is_empty());
    assert!(!names(&app).iter().any(|row| row == "Listeyi bırak"));
    std::fs::remove_dir_all(home).unwrap();
}

#[test]
fn only_novas_own_lists_are_offered() {
    let (app, _, _) = desk(Vec::new());
    let (mut app, home) = at_home("dosya", app);
    let put = |name: &str, text: &str| std::fs::write(home.join(name), text).unwrap();
    put("nova.toml", "bu bir liste değil");
    put("nova-ayar.toml", "baslik = 'başka program'");
    put("liste.toml", "format = 1\napps = ['btop']");
    put("nova-yeni.toml", "format = 99\napps = ['btop']");
    put("nova-bos.toml", "format = 1");
    open(&mut app, PageId::MoveApps);
    assert!(names(&app).is_empty(), "{:?}", names(&app));
    // Kimliğe benzemeyenler alınmaz, tekrarlar bir kez yazılır.
    put(
        "nova-2027.toml",
        "format = 1\napps = ['btop', 'btop', '$(rm -rf ~)', '../x', '']",
    );
    open(&mut app, PageId::MoveApps);
    app.run_action(Action::AppList(ListDeed::Take(home.join("nova-2027.toml"))));
    assert_eq!(app.state.file.waiting_apps, ["btop"]);
    std::fs::remove_dir_all(home).unwrap();
}

#[test]
fn an_unsaved_list_is_not_taken() {
    let (app, _, _) = desk(Vec::new());
    let (mut app, home) = at_home("yazilmaz", app);
    std::fs::write(home.join("nova.toml"), "format = 1\napps = ['btop']").unwrap();
    // Durum dosyasının yerinde bir klasör var.
    std::fs::create_dir_all(home.join("state.toml/dolu")).unwrap();
    open(&mut app, PageId::MoveApps);
    app.run_action(Action::AppList(ListDeed::Take(home.join("nova.toml"))));
    assert!(app.state.file.waiting_apps.is_empty());
    assert!(
        app.status_message.contains("state.toml"),
        "{}",
        app.status_message
    );
    std::fs::remove_dir_all(home).unwrap();
}
