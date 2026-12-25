//! Yazı ya da seçim isteyen sayfalar: alıştırma, kendi aracını ekleme, klasör
//! seçme. Eskiden pencere açan bu işler de düz birer sayfadır.

use super::page_apps::{install, names, row_of};
use super::page_commands::text_of;
use super::pages::{page_app, press, selected, type_text, unwritable, wait};
use super::*;
use crate::app::pages::{Action, Block, Deed, Mark, Own, PageId, Row, Setting};
use crate::i18n::Language;
use crossterm::event::KeyCode;
use std::path::{Path, PathBuf};

fn open(app: &mut App, page: PageId) {
    app.nav.home();
    app.run_action(Action::Open(page));
}

/// Satırı seçip açar.
fn choose(app: &mut App, name: &str) {
    let page = app.page();
    let rows = page.rows();
    let at = rows.iter().position(|row| row.title == name);
    let at = at.unwrap_or_else(|| panic!("{name} yok: {:?}", names(app)));
    app.nav.select(at, &rows);
    app.run_action(rows[at].action.clone());
}

/// Seçili satırda Enter; bir önceki basıştan yeterince sonra.
fn enter(app: &mut App) {
    wait(500);
    press(app, KeyCode::Enter);
}

fn page_text(app: &App) -> String {
    let page = app.page();
    format!("{}\n{}\n{}", page.title, page.subtitle, text_of(&page.text))
}

/// Yol, testin çalıştığı sistemde yazıldığı gibi.
fn here(path: &str) -> String {
    path.replace('/', std::path::MAIN_SEPARATOR_STR)
}

/// Test bitince silinen klasör.
struct Home(PathBuf);

impl Home {
    fn new(name: &str) -> Self {
        let name = format!("nova-ev-{name}-{}", std::process::id());
        let home = std::env::temp_dir().join(name);
        let _ = std::fs::remove_dir_all(&home);
        for folder in ["projeler/nova", "Belgeler", "müzik", ".gizli"] {
            std::fs::create_dir_all(home.join(folder)).unwrap();
        }
        std::fs::write(home.join("dosya.txt"), "").unwrap();
        Self(home)
    }

    fn app(&self) -> App {
        let mut app = page_app();
        app.home_dir = self.0.clone();
        app
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

// ------------------------------------------------------------------ Alıştırma

/// Bu komutun alıştırmasını açar; deneme klasörünü döner.
fn practise(app: &mut App, command: &str) -> PathBuf {
    app.run_action(Action::Practice(command.into()));
    assert_eq!(app.nav.current(), &PageId::Exercise(command.into()));
    sandbox(app).to_path_buf()
}

fn sandbox(app: &App) -> &Path {
    let exercise = app.practice.as_ref().expect("alıştırma sürmeli");
    &exercise.session.sandbox
}

/// Kabukta `work` yapılmış gibi Nova'ya döner.
fn in_the_shell(app: &mut App, work: impl FnOnce(&Path)) {
    app.run_action(Action::Exercise(Deed::Shell));
    let session = app.pending_practice_shell.take().expect("kabuk açılmalı");
    work(&session.sandbox);
    app.back_from_practice(session);
}

#[test]
fn an_exercise_is_a_page_not_a_window() {
    let mut app = page_app();
    open(&mut app, PageId::Practice);
    choose(&mut app, "grep");
    assert_eq!(app.nav.current(), &PageId::Exercise("grep".into()));
    assert!(!app.modal.is_open());
    assert!(sandbox(&app).join("app.log").is_file());
    let page = app.page();
    assert_eq!(page.path, "komut/dene");
    assert_eq!(page.progress, Some((0, 2)));
    assert!(
        page_text(&app).contains("app.log içindeki ERROR satırlarını"),
        "{}",
        page_text(&app)
    );
    assert_eq!(
        names(&app),
        ["Denemeye başla", "Cevabı göster", "Sonraki alıştırma"]
    );
}

#[test]
fn the_hint_and_the_answer_are_shown_when_asked() {
    let mut app = page_app();
    practise(&mut app, "cp");
    // İlk alıştırmanın ipucu yok, ikincinin var.
    assert!(!names(&app).contains(&"İpucu göster".to_string()));
    choose(&mut app, "Sonraki alıştırma");
    assert!(!page_text(&app).contains("-r gerekir"));
    choose(&mut app, "İpucu göster");
    assert!(page_text(&app).contains("Klasör kopyalamak için -r gerekir."));
    assert!(!page_text(&app).contains("cp -r proje proje-kopya"));
    choose(&mut app, "Cevabı göster");
    assert!(page_text(&app).contains("cp -r proje proje-kopya"));
    let rows = names(&app);
    assert_eq!(rows, ["Denemeye başla", "Sonraki alıştırma"]);
    // Sonraki alıştırmada ikisi de yeniden kapalıdır.
    choose(&mut app, "Sonraki alıştırma");
    assert!(!page_text(&app).contains("cp notlar.txt"));
}

#[test]
fn the_result_is_told_after_the_shell_closes() {
    let mut app = page_app();
    practise(&mut app, "grep");
    in_the_shell(&mut app, |folder| {
        std::fs::remove_file(folder.join("b.txt")).unwrap();
    });
    assert!(page_text(&app).contains("Henüz olmadı"));
    assert_eq!(selected(&app), "Bir daha dene");
    // Silinen dosya geri gelir.
    choose(&mut app, "Dosyaları ilk hâline döndür");
    assert!(sandbox(&app).join("b.txt").is_file());
    assert!(!page_text(&app).contains("Henüz olmadı"));

    in_the_shell(&mut app, |folder| {
        std::fs::write(folder.join("hatalar.txt"), "ERROR zaman aşımı\n").unwrap();
    });
    assert!(page_text(&app).contains("Doğru yaptın"));
    assert_eq!(app.page().progress, Some((1, 2)));
    // Yapılan alıştırmadan sonra Enter sıradakine geçer.
    assert_eq!(selected(&app), "Sonraki alıştırma");
    enter(&mut app);
    assert!(page_text(&app).contains("'fn' geçen dosyaların"));
    assert!(!sandbox(&app).join("hatalar.txt").exists());

    in_the_shell(&mut app, |folder| {
        std::fs::write(folder.join("dosyalar.txt"), "proje/src/main.rs\n").unwrap();
    });
    assert_eq!(app.page().progress, Some((2, 2)));
    assert_eq!(selected(&app), "Başka bir komut dene");
    enter(&mut app);
    assert_eq!(app.nav.current(), &PageId::Practice);
}

#[test]
fn a_held_enter_does_not_open_the_practice_shell() {
    let mut app = page_app();
    open(&mut app, PageId::Practice);
    press(&mut app, KeyCode::Enter);
    assert!(matches!(app.nav.current(), PageId::Exercise(_)));
    press(&mut app, KeyCode::Enter);
    assert!(app.pending_practice_shell.is_none(), "basılı tutulan Enter");
    enter(&mut app);
    assert!(app.pending_practice_shell.is_some());
}

#[test]
fn leaving_an_exercise_removes_its_folder() {
    let mut app = page_app();
    open(&mut app, PageId::Practice);
    let folder = practise(&mut app, "grep");
    // Aramaya ya da başka bir sayfaya bakıp dönmek alıştırmayı bitirmez.
    type_text(&mut app, "tar");
    press(&mut app, KeyCode::Enter);
    assert!(folder.is_dir());
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.nav.current(), &PageId::Exercise("grep".into()));
    assert!(folder.is_dir());

    press(&mut app, KeyCode::Esc);
    assert_eq!(app.nav.current(), &PageId::Practice);
    assert!(!folder.exists(), "deneme klasörü silinir");
    assert!(app.practice.is_none());

    // Yeni alıştırma eskisinin klasörünü bırakmaz.
    let first = practise(&mut app, "grep");
    let second = practise(&mut app, "cp");
    assert!(!first.exists());
    // Nova kapanınca da klasör kalmaz.
    drop(app);
    assert!(!second.exists());
}

#[test]
fn going_back_to_an_older_exercise_is_not_an_empty_page() {
    let mut app = page_app();
    open(&mut app, PageId::Practice);
    practise(&mut app, "grep");
    practise(&mut app, "cp");
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.nav.current(), &PageId::Practice);
}

// ----------------------------------------------------------- Kendi aracını ekle

/// Kullanıcının PATH'inde bunlar varmış gibi.
fn programs() -> Vec<PathBuf> {
    [
        "/usr/bin/htop",
        "/usr/bin/ssh",
        "/usr/bin/ssh-keygen",
        "/usr/bin/sshfs",
        "/usr/local/bin/yedekle",
    ]
    .map(PathBuf::from)
    .into()
}

fn adding() -> App {
    let mut app = page_app();
    install(&mut app, &["btop", "htop"]);
    // Testin çalıştığı makinede kurulu olanlar da buraya eklenir.
    app.state.file.custom_tools.clear();
    app.world.programs = programs;
    open(&mut app, PageId::Apps);
    choose(&mut app, "Kendi aracını ekle");
    assert_eq!(app.nav.current(), &PageId::AddTool);
    assert!(!app.modal.is_open());
    app
}

#[test]
fn a_command_is_added_by_typing_it() {
    let mut app = adding();
    assert_eq!(app.page().path, "uygulamalarım/ekle");
    type_text(&mut app, "ssh");
    // Yazılan aranmaz; bu sayfanın sorusunun yanıtıdır.
    assert_eq!(app.page().results, None);
    assert_eq!(names(&app), ["ssh", "ssh-keygen", "sshfs"]);
    type_text(&mut app, " ayse@sunucum");
    assert_eq!(names(&app), ["ssh ayse@sunucum"]);
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.nav.current(), &PageId::OwnTool);
    assert!(page_text(&app).contains("ssh ayse@sunucum"));
    assert!(app.state.file.custom_tools.is_empty(), "önce sorar");
    // Basılı tutulan Enter eklemez.
    press(&mut app, KeyCode::Enter);
    assert!(app.state.file.custom_tools.is_empty());
    assert_eq!(selected(&app), "Listeme ekle");
    enter(&mut app);

    let tool = app.state.file.custom_tools.last().unwrap();
    assert_eq!(tool.executable, "ssh");
    assert_eq!(tool.args, ["ayse@sunucum"]);
    assert_eq!(tool.name, "ssh ayse@sunucum");
    assert_eq!(app.nav.current(), &PageId::Apps);
}

#[test]
fn the_new_tool_is_selected_in_the_list() {
    let mut app = adding();
    // Makinede gerçekten olan bir program; kurulu sayılması buna bağlı.
    app.world.programs = || vec!["/usr/bin/cargo".into()];
    app.run_action(Action::Own(Own::Command("cargo test".into())));
    app.run_action(Action::Own(Own::Add));
    assert_eq!(app.nav.current(), &PageId::Apps);
    assert_eq!(selected(&app), "cargo test");
    assert_eq!(app.status_message, "✓ cargo test eklendi.");
    // Yazdığı komutun tamamı görünür.
    let row = row_of(&app, "cargo test");
    assert_eq!(row.detail[0], Block::Command("cargo test".into()));
    app.run_action(row.info.expect("bilgi sayfası"));
    let page = app.page();
    let whole = |block: &Block| matches!(block, Block::Fact { value, .. } if value == "cargo test");
    assert!(page.text.iter().any(whole), "{:?}", page.text);
}

#[test]
fn the_details_of_the_tool_can_be_changed() {
    let home = Home::new("ayrinti");
    let mut app = adding();
    app.home_dir = home.0.clone();
    type_text(&mut app, "yedekle --hepsi");
    press(&mut app, KeyCode::Enter);
    assert_eq!(row_of(&app, "Listedeki adı").note, "yedekle --hepsi");
    assert_eq!(row_of(&app, "Ne işe yarar?").note, "yazılmadı");
    assert_eq!(row_of(&app, "Açıldığı klasör").note, "~");

    choose(&mut app, "Listedeki adı");
    assert_eq!(app.nav.query, "yedekle --hepsi", "şimdiki ad düzeltilir");
    for _ in 0..30 {
        press(&mut app, KeyCode::Backspace);
    }
    assert_eq!(
        app.nav.current(),
        &PageId::OwnName,
        "silerken sayfa kapanmaz"
    );
    type_text(&mut app, "Gece yedeği");
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.nav.current(), &PageId::OwnTool);
    assert_eq!(row_of(&app, "Listedeki adı").note, "Gece yedeği");
    assert_eq!(selected(&app), "Listedeki adı", "kaldığı satırda");

    // Esc yazılanı bırakır, olanı değiştirmez.
    choose(&mut app, "Listedeki adı");
    type_text(&mut app, " (eski)");
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.nav.current(), &PageId::OwnTool);
    assert_eq!(row_of(&app, "Listedeki adı").note, "Gece yedeği");

    choose(&mut app, "Ne işe yarar?");
    type_text(&mut app, "Her şeyi diske kopyalar");
    press(&mut app, KeyCode::Enter);
    choose(&mut app, "Açıldığı klasör");
    choose(&mut app, &here("~/projeler"));
    assert_eq!(row_of(&app, "Açıldığı klasör").note, here("~/projeler"));
    choose(&mut app, "Listeme ekle");

    let tool = app.state.file.custom_tools.last().unwrap();
    assert_eq!(tool.name, "Gece yedeği");
    assert_eq!(tool.description, "Her şeyi diske kopyalar");
    assert_eq!(tool.working_directory, "custom");
    let folder = home.0.join("projeler").display().to_string();
    assert_eq!(tool.working_dir_path.as_deref(), Some(folder.as_str()));
}

#[test]
fn a_program_that_is_not_here_is_not_offered() {
    let mut app = adding();
    type_text(&mut app, "boyle-bir-program-yok");
    assert!(names(&app).is_empty(), "{:?}", names(&app));
    assert!(
        page_text(&app).contains("boyle-bir-program-yok"),
        "{}",
        page_text(&app)
    );
    enter(&mut app);
    assert_eq!(app.nav.current(), &PageId::AddTool);
}

#[cfg(unix)]
#[test]
fn a_script_can_be_added_by_its_path() {
    use std::os::unix::fs::PermissionsExt;
    let home = Home::new("betik");
    let script = home.0.join("yedek.sh").display().to_string();
    std::fs::write(&script, "#!/bin/sh\n").unwrap();
    let mut app = adding();
    app.nav.search(format!("{script} --hepsi"));
    assert!(names(&app).is_empty(), "çalıştırma izni yok");
    assert!(page_text(&app).contains("izni yok"), "{}", page_text(&app));

    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
    app.nav.search(format!("{script}  --hepsi"));
    assert_eq!(names(&app), [format!("{script} --hepsi")]);
    enter(&mut app);
    app.run_action(Action::Own(Own::Add));
    let tool = app.state.file.custom_tools.last().unwrap();
    assert_eq!(tool.executable, script);
    assert_eq!(tool.args, ["--hepsi"]);
    assert_eq!(selected(&app), "yedek.sh --hepsi", "yol adın yerini tutmaz");
}

#[cfg(unix)]
#[test]
fn a_script_named_from_here_is_found_from_everywhere() {
    // Testler deponun kökünde çalışır; araç sonra başka klasörde açılır.
    let program = std::env::current_exe().unwrap();
    let here = std::env::current_dir().unwrap();
    let up = "../".repeat(here.components().count() - 1);
    let typed = format!(
        "./{up}{}",
        program.display().to_string().trim_start_matches('/')
    );
    let mut app = adding();
    app.nav.search(typed);
    enter(&mut app);
    app.run_action(Action::Own(Own::Add));
    let tool = app.state.file.custom_tools.last().unwrap();
    assert_eq!(tool.executable, program.display().to_string());

    // Nova yeniden açılınca da yerinde.
    let saved = toml::to_string(&app.state.file).unwrap();
    let state = crate::app::state::AppState {
        file: toml::from_str(&saved).unwrap(),
        ..Default::default()
    };
    let again = App::with_state(sample_app().catalog, state, false);
    assert_eq!(again.state.lost_tools, Vec::<String>::new());
    assert!(again.my_app(&tool.id).is_some());
}

#[test]
fn a_command_is_read_as_the_terminal_reads_it() {
    let home = Home::new("oku");
    let mut app = adding();
    app.home_dir = home.0.clone();
    type_text(&mut app, "ssh  sunucu \"df -h\" ~/not.txt ~");
    assert_eq!(names(&app), ["ssh sunucu 'df -h' ~/not.txt ~"]);
    enter(&mut app);
    app.run_action(Action::Own(Own::Add));
    let tool = app.state.file.custom_tools.last().unwrap();
    let note = home.0.join("not.txt").display().to_string();
    let folder = home.0.display().to_string();
    assert_eq!(tool.args, ["sunucu", "df -h", &note, &folder]);
}

#[test]
fn signs_of_the_shell_are_not_silently_passed_on() {
    let mut app = adding();
    type_text(&mut app, "ssh sunucu | sort");
    assert!(names(&app).is_empty(), "{:?}", names(&app));
    assert!(page_text(&app).contains("| işareti"), "{}", page_text(&app));
    app.nav.search("ssh sunucu 'df | sort'".into());
    assert_eq!(names(&app), ["ssh sunucu 'df | sort'"]);
    // Boş argüman kaydedilemez; bu, yazarken söylenir.
    app.nav.search("grep '' notlar.txt".into());
    assert!(names(&app).is_empty(), "{:?}", names(&app));
    assert!(
        page_text(&app).contains("'' işareti"),
        "{}",
        page_text(&app)
    );
}

#[test]
fn a_program_of_the_store_can_be_installed_from_here() {
    let mut app = adding();
    type_text(&mut app, "bat notlar.txt");
    assert!(
        page_text(&app).contains("bat bu bilgisayarda kurulu değil"),
        "{}",
        page_text(&app)
    );
    let row = row_of(&app, "bat");
    assert_eq!(row.action, Action::Open(PageId::App("bat".into())));
}

#[test]
fn a_command_of_the_guide_leads_to_its_page() {
    let mut app = adding();
    type_text(&mut app, "traceroute debian.org");
    assert!(
        page_text(&app).contains("traceroute diye bir program yok"),
        "{}",
        page_text(&app)
    );
    let row = row_of(&app, "traceroute");
    let page = PageId::Command("traceroute".into());
    assert_eq!(row.action, Action::Open(page));
}

#[test]
fn a_program_already_in_the_list_opens_its_page() {
    let mut app = adding();
    type_text(&mut app, "htop");
    let row = row_of(&app, "htop");
    assert_eq!(row.note, "listende var");
    assert_eq!(row.action, Action::Open(PageId::App("htop".into())));
    // Seçenekle yazılan komut yenidir.
    type_text(&mut app, " -u root");
    let row = row_of(&app, "htop -u root");
    assert_eq!(row.action, Action::Own(Own::Command("htop -u root".into())));
}

#[test]
fn programs_the_user_installed_are_offered_first() {
    let mut app = adding();
    assert_eq!(names(&app), ["yedekle"]);
    app.home_dir = "/usr".into();
    assert_eq!(names(&app).len(), 4, "htop zaten listede");
}

#[test]
fn an_answer_is_not_a_search() {
    let mut app = adding();
    press(&mut app, KeyCode::Char('?'));
    assert_eq!(app.nav.current(), &PageId::AddTool);
    assert_eq!(app.nav.query, "?");
    press(&mut app, KeyCode::Backspace);
    type_text(&mut app, "ssh");
    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.nav.current(), &PageId::OwnTool);
    // Geri dönünce yazılan ve seçilen yerindedir.
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.nav.current(), &PageId::AddTool);
    assert_eq!(app.nav.query, "ssh");
    assert_eq!(selected(&app), "ssh-keygen");
    // Harf eklenince seçim ilk satıra döner.
    type_text(&mut app, "f");
    assert_eq!(selected(&app), "sshfs");
    // Esc soruyu bırakır.
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.nav.current(), &PageId::Apps);
    assert_eq!(app.nav.query, "");
}

#[test]
fn a_tool_that_cannot_be_saved_says_so() {
    let mut app = adding();
    app.state.path = Some(unwritable());
    app.run_action(Action::Own(Own::Command("ssh ayse@sunucum".into())));
    app.run_action(Action::Own(Own::Add));
    let message = &app.status_message;
    assert!(Language::is_error_message(message), "{message}");
    assert!(app.state.file.custom_tools.is_empty());
    assert_eq!(app.nav.current(), &PageId::OwnTool, "yeniden denenebilir");
}

// ---------------------------------------------------------------- Klasör seçme

#[test]
fn the_folder_apps_open_in_is_chosen_by_walking() {
    let home = Home::new("gez");
    let mut app = home.app();
    open(&mut app, PageId::Settings);
    let row = "Uygulamaların açıldığı klasör";
    assert_eq!(row_of(&app, row).note, "~");
    choose(&mut app, row);
    assert_eq!(app.nav.current(), &PageId::NovaFolder);
    assert_eq!(app.page().path, "ayar/klasör");
    // Gizli klasör ve dosya listelenmez.
    assert_eq!(
        names(&app),
        [
            here("~"),
            here("~/Belgeler"),
            here("~/müzik"),
            here("~/projeler")
        ]
    );
    assert_eq!(row_of(&app, "~").mark, Some(Mark::Done));

    app.nav.move_by(-1, &app.page().rows());
    assert_eq!(selected(&app), here("~/projeler"));
    press(&mut app, KeyCode::Right);
    assert_eq!(names(&app), [here("~/projeler"), here("~/projeler/nova")]);
    press(&mut app, KeyCode::Left);
    assert_eq!(names(&app).len(), 4);
    app.run_action(Action::Type("~/projeler/".into()));
    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Enter);

    assert_eq!(app.nav.current(), &PageId::Settings);
    assert_eq!(row_of(&app, row).note, here("~/projeler/nova"));
    let folder = home.0.join(here("projeler/nova"));
    let saved = app.state.file.prefs.default_working_dir.clone();
    assert_eq!(saved, Some(folder.display().to_string()));
    assert_eq!(app.launch_options().default_working_dir, Some(folder));
    assert!(
        app.status_message.contains(&here("~/projeler/nova")),
        "{}",
        app.status_message
    );

    // Yeniden açılınca seçili klasör görünür.
    choose(&mut app, row);
    assert_eq!(selected(&app), here("~/projeler/nova"));
    assert_eq!(
        row_of(&app, &here("~/projeler/nova")).mark,
        Some(Mark::Done)
    );
    app.nav.search(String::new());
    // Ev klasörü seçilirse kayıt kalkar.
    choose(&mut app, "~");
    assert_eq!(app.state.file.prefs.default_working_dir, None);
}

#[test]
fn typing_a_path_narrows_the_folders() {
    let home = Home::new("yaz");
    let mut app = home.app();
    open(&mut app, PageId::NovaFolder);
    type_text(&mut app, "PRO");
    assert_eq!(names(&app), [here("~/projeler")]);
    app.nav.search(String::new());
    type_text(&mut app, "~/projeler/n");
    assert_eq!(names(&app), [here("~/projeler/nova")]);
    app.nav.search(String::new());
    type_text(&mut app, ".g");
    assert_eq!(names(&app), [here("~/.gizli")]);
    app.nav.search(format!("{}/Bel", home.0.display()));
    assert_eq!(names(&app), [here("~/Belgeler")]);
    app.nav.search("yok/böyle/yer".into());
    assert!(names(&app).is_empty(), "{:?}", names(&app));
    assert!(
        page_text(&app).contains("klasör yok"),
        "{}",
        page_text(&app)
    );
    if cfg!(unix) {
        app.nav.search("/".into());
        assert_eq!(names(&app)[0], "/");
    }
}

#[test]
fn a_folder_that_is_gone_is_told_and_not_used() {
    let home = Home::new("gitti");
    let mut app = home.app();
    let folder = home.0.join("projeler");
    let chosen = Some(folder.display().to_string());
    app.state.file.prefs.default_working_dir = chosen.clone();
    assert_eq!(app.forget_missing_folder(), None);
    assert_eq!(app.state.file.prefs.default_working_dir, chosen);
    std::fs::remove_dir_all(&folder).unwrap();
    let told = app.forget_missing_folder().expect("söylenmeli");
    assert!(told.contains(&here("~/projeler")), "{told}");
    assert_eq!(app.state.file.prefs.default_working_dir, None);
}

#[test]
fn a_folder_that_cannot_be_saved_says_so() {
    let mut app = page_app();
    app.state.path = Some(unwritable());
    app.run_action(Action::Set(Setting::Folder(Some("/".into()))));
    let message = &app.status_message;
    assert!(Language::is_error_message(message), "{message}");
}

#[test]
fn a_missing_folder_is_asked_on_a_page() {
    let home = Home::new("eksik");
    let mut app = home.app();
    let folder = home.0.join(here("yeni/klasör"));
    install(&mut app, &["btop"]);
    let tool = app.catalog.entries_mut().iter_mut();
    let tool = tool.into_iter().find(|tool| tool.id == "btop").unwrap();
    tool.working_directory = crate::catalog::WorkingDirectory::Custom(folder.clone());
    open(&mut app, PageId::Apps);
    choose(&mut app, "btop");
    assert!(!app.modal.is_open());
    assert_eq!(app.status_message, "");
    let title = app.page().title;
    assert!(title.contains(&here("~/yeni/klasör")), "{title}");
    assert!(!folder.exists(), "önce sorar");

    choose(&mut app, "Vazgeç");
    assert_eq!(app.nav.current(), &PageId::Apps);
    choose(&mut app, "btop");
    choose(&mut app, "Oluştur ve aç");
    assert!(folder.is_dir());
    assert!(app.pending_here.is_some());
    assert_eq!(app.nav.current(), &PageId::Apps);
}

// ------------------------------------------------------------------ Hepsi birden

#[test]
fn a_held_backspace_does_not_leave_the_page() {
    let mut app = page_app();
    open(&mut app, PageId::Store);
    type_text(&mut app, "ab");
    for _ in 0..10 {
        wait(40);
        press(&mut app, KeyCode::Backspace);
    }
    assert_eq!(app.nav.query, "");
    assert_eq!(app.nav.current(), &PageId::Store);
    // Bilerek yeniden basınca geri gider.
    wait(700);
    press(&mut app, KeyCode::Backspace);
    assert_eq!(app.nav.current(), &PageId::Home);
}

/// Bir sayfanın bütün satırları, başka sayfa açanlar dışında.
fn deeds(app: &App) -> Vec<Row> {
    let page = app.page();
    let rows = page.rows().into_iter().cloned();
    rows.filter(|row| !matches!(row.action, Action::Open(_)))
        .collect()
}

#[test]
fn no_row_opens_an_old_window() {
    let home = Home::new("pencere");
    let pages = [
        PageId::Home,
        PageId::Apps,
        PageId::AddTool,
        PageId::Settings,
        PageId::NovaFolder,
        PageId::Commands,
        PageId::Practice,
        PageId::App("btop".into()),
        PageId::Command("grep".into()),
        PageId::Exercise("grep".into()),
        PageId::OwnTool,
    ];
    for page in pages {
        let fresh = || {
            let mut app = home.app();
            install(&mut app, &["btop"]);
            app.world.renew = |_, _| crate::app::fetch::Lists {
                store: Err(crate::store::channel::SignedRefreshError::Unreachable(
                    String::new(),
                )),
                commands: Ok(None),
            };
            match page {
                PageId::Exercise(_) => app.run_action(Action::Practice("grep".into())),
                PageId::OwnTool => app.run_action(Action::Own(Own::Command("ssh a@b".into()))),
                _ => open(&mut app, page.clone()),
            }
            app
        };
        for row in deeds(&fresh()) {
            let mut app = fresh();
            // Eski ekrana geçen satır pencere değil, eski ekranı açar.
            app.run_action(row.action);
            assert!(!app.modal.is_open(), "{page:?}: {}", row.title);
        }
    }
}

#[test]
fn asking_pages_draw_at_every_size_in_every_language() {
    use ratatui::{backend::TestBackend, Terminal};
    let home = Home::new("boy");
    for language in Language::all() {
        for page in [
            PageId::Exercise("grep".into()),
            PageId::AddTool,
            PageId::OwnTool,
            PageId::OwnName,
            PageId::OwnNote,
            PageId::OwnFolder,
            PageId::NovaFolder,
            PageId::NoFolder {
                id: "btop".into(),
                way: None,
                folder: home.0.join("yok"),
            },
        ] {
            let mut app = home.app();
            app.world.programs = programs;
            app.state.file.prefs.language = Some(language.id().into());
            match page {
                PageId::Exercise(_) => {
                    app.run_action(Action::Practice("cp".into()));
                    app.run_action(Action::Exercise(Deed::Answer));
                }
                PageId::AddTool | PageId::NovaFolder => open(&mut app, page.clone()),
                _ => {
                    app.run_action(Action::Own(Own::Command("ssh ayse@sunucum".into())));
                    app.run_action(Action::Open(page.clone()));
                }
            }
            assert!(!app.page().rows().is_empty(), "{page:?}");
            for (width, height) in [(1, 1), (20, 5), (50, 24), (80, 24), (120, 40)] {
                let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
                terminal.draw(|f| crate::ui::draw(f, &app)).unwrap();
                let buffer = terminal.backend().buffer().content().iter();
                let screen: String = buffer.map(|cell| cell.symbol()).collect();
                assert!(!screen.contains(['┌', '╭', '█', '🗀']), "{page:?}: kutu");
            }
        }
    }
}
