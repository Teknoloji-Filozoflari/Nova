//! Sayfa görünümünde tuş ve fare.

use super::*;
use crate::app::pages::{Action, Kind, PageId, View};
use crate::app::work::World;
use crate::clipboard::Copied;
use crate::i18n::Msg;
use crate::machine::{Machine, Role, System};
use crate::settings::choices::{Choices, Known};
use crate::store::host::HostTools;
use crate::store::way::InstallHost;
use crate::store::CpuArch;
use crate::ui::pages::{hit, Hit};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseEvent, MouseEventKind};
use ratatui::layout::Rect;
use std::cell::{Cell, RefCell};
use std::time::Instant;

thread_local! {
    /// Testin saati: yalnız `wait` ilerletir. Yavaş bir makinede iki basışın
    /// arası uzayınca sonuç değişmez.
    static NOW: Cell<Instant> = Cell::new(Instant::now());
    static COPIED: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

fn clock() -> Instant {
    NOW.get()
}

pub(super) fn wait(milliseconds: u64) {
    NOW.set(NOW.get() + Duration::from_millis(milliseconds));
}

fn remember(text: &str) -> Copied {
    COPIED.with_borrow_mut(|copied| copied.push(text.into()));
    Copied::Sure
}

/// Bu testte panoya gidenler.
pub(super) fn copied() -> Vec<String> {
    COPIED.with_borrow(Clone::clone)
}

/// apt ve sudo'dan başka aracı olmayan yeni makine.
pub(super) fn new_machine(system: System) -> InstallHost {
    InstallHost {
        system,
        tools: HostTools {
            apt: true,
            ..HostTools::default()
        },
        arch: Some(CpuArch::X86_64),
        root: false,
        sudo: true,
        old_lists: false,
        npm_prefix: None,
        no_brew: false,
    }
}

/// Hiçbir sistemde yazılamayan dosya: üstü klasör değil, testin programı.
pub(super) fn unwritable() -> PathBuf {
    std::env::current_exe().unwrap().join("nova/state.toml")
}

/// Debian sunucuda sayfa görünümü; pano, saat ve çalışacak komutlar test
/// içinde kalır.
pub(super) fn page_app() -> App {
    let mut app = sample_app();
    app.world = World {
        run: Arc::new(|step, _, _| panic!("testte gerçek komut çalışmaz: {step:?}")),
        unlocked: || true,
        find: |_| None,
        detect: nothing_installed,
        ask: |_| None,
        host: new_machine,
        renew: |_, _| panic!("testte liste indirilmez"),
        programs: Vec::new,
        install_nova: |_| panic!("testte Nova kurulmaz"),
        other_nova: || None,
        look: Arc::new(|_, _| {}),
        choices: |_| Choices::default(),
        known: |_, _, _| Known::default(),
        desktop: Arc::new(|_, _| Vec::new()),
        startup: Arc::new(|_, _| Default::default()),
        held: Arc::new(|_| Default::default()),
        unit: |_| None,
        reach: |_| crate::app::pages::Reach::Ready,
        visit: |url| panic!("testte tarayıcı açılmaz: {url}"),
    };
    app.machine = Machine {
        system: System::Debian,
        name: "Debian 13".into(),
        role: Role::Server,
    };
    app.now = clock;
    app.copier = remember;
    app.terminal_size = Some((80, 24));
    app.show_pages();
    // Testin çalıştığı makinede kurulu olanlar sonucu değiştirmesin.
    super::page_apps::install(&mut app, &[]);
    app
}

pub(super) fn press(app: &mut App, code: KeyCode) {
    app.handle_key(KeyEvent::new(code, KeyModifiers::empty()))
        .unwrap();
}

fn press_with(app: &mut App, code: KeyCode, modifiers: KeyModifiers) {
    app.handle_key(KeyEvent::new(code, modifiers)).unwrap();
}

pub(super) fn type_text(app: &mut App, text: &str) {
    for c in text.chars() {
        press(app, KeyCode::Char(c));
    }
}

/// Seçili satırın adı.
pub(super) fn selected(app: &App) -> String {
    let page = app.page();
    let rows = page.rows();
    rows[app.nav.cursor(&rows)].title.clone()
}

/// Sayfanın bu sıradaki satırının ekrandaki yeri.
fn place(app: &App, row: usize) -> (u16, u16) {
    let (width, height) = app.terminal_size.unwrap();
    let area = Rect::new(0, 0, width, height);
    (0..height)
        .map(|y| (6, y))
        .find(|(x, y)| hit(app, area, *x, *y) == Some(Hit::Row(row)))
        .unwrap_or_else(|| panic!("{row}. satır ekranda yok"))
}

pub(super) fn mouse(app: &mut App, kind: MouseEventKind, (column, row): (u16, u16)) {
    app.handle_mouse(MouseEvent {
        kind,
        column,
        row,
        modifiers: KeyModifiers::empty(),
    })
    .unwrap();
}

fn click(app: &mut App, at: (u16, u16)) {
    let down = mouse_down(at.0, at.1);
    app.handle_mouse(down).unwrap();
}

#[test]
fn a_new_app_keeps_the_classic_view() {
    assert_eq!(sample_app().view, View::Classic);
}

#[test]
fn arrows_move_the_selection_and_wrap() {
    let mut app = page_app();
    let last = app.page().rows().len() - 1;
    let title = |i: usize| page_app().page().rows()[i].title.clone();
    assert_eq!(selected(&app), title(0));
    press(&mut app, KeyCode::Up);
    assert_eq!(selected(&app), title(last));
    press(&mut app, KeyCode::Down);
    assert_eq!(selected(&app), title(0));
    press(&mut app, KeyCode::End);
    assert_eq!(selected(&app), title(last));
    press(&mut app, KeyCode::Home);
    assert_eq!(selected(&app), title(0));
}

#[test]
fn enter_opens_and_esc_comes_back_to_the_same_row() {
    let mut app = page_app();
    press(&mut app, KeyCode::Down);
    let row = selected(&app);
    press(&mut app, KeyCode::Enter);
    assert_ne!(app.nav.current(), &PageId::Home);
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.nav.current(), &PageId::Home);
    assert_eq!(selected(&app), row);
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Left);
    assert_eq!(app.nav.current(), &PageId::Home);
}

#[test]
fn any_letter_starts_the_search() {
    let mut app = page_app();
    type_text(&mut app, "ağ");
    assert_eq!(app.nav.query, "ağ");
    assert!(app.page().results.is_some());
    press(&mut app, KeyCode::Char(' '));
    type_text(&mut app, "q?");
    assert_eq!(app.nav.query, "ağ q?", "q ve ? aramada harftir");
    assert!(app.running);
}

#[test]
fn a_leading_space_does_not_start_a_search() {
    let mut app = page_app();
    press(&mut app, KeyCode::Char(' '));
    assert_eq!(app.nav.query, "");
}

#[test]
fn backspace_deletes_a_letter_and_then_goes_back() {
    let mut app = page_app();
    app.nav.open(PageId::Help);
    type_text(&mut app, "ş");
    press(&mut app, KeyCode::Backspace);
    assert_eq!(app.nav.query, "");
    assert_eq!(app.nav.current(), &PageId::Help);
    wait(500);
    press(&mut app, KeyCode::Backspace);
    assert_eq!(app.nav.current(), &PageId::Home);
    press(&mut app, KeyCode::Backspace);
    assert!(app.running, "ana ekranda silme tuşu çıkmaz");
}

#[test]
fn shell_habits_edit_the_query() {
    let mut app = page_app();
    type_text(&mut app, "disk dolu");
    press_with(&mut app, KeyCode::Char('w'), KeyModifiers::CONTROL);
    assert_eq!(app.nav.query, "disk ");
    press_with(&mut app, KeyCode::Char('w'), KeyModifiers::CONTROL);
    assert_eq!(app.nav.query, "");
    type_text(&mut app, "disk dolu");
    press_with(&mut app, KeyCode::Char('u'), KeyModifiers::CONTROL);
    assert_eq!(app.nav.query, "");
    // Başka kısayollar harf sayılmaz; AltGr ile yazılan harf sayılır.
    press_with(&mut app, KeyCode::Char('p'), KeyModifiers::CONTROL);
    press_with(&mut app, KeyCode::Char('x'), KeyModifiers::ALT);
    assert_eq!(app.nav.query, "");
    assert!(!app.modal.is_open());
    let alt_gr = KeyModifiers::CONTROL | KeyModifiers::ALT;
    press_with(&mut app, KeyCode::Char('#'), alt_gr);
    assert_eq!(app.nav.query, "#");
}

#[test]
fn esc_undoes_one_thing_at_a_time() {
    let mut app = page_app();
    app.nav.viewing = Some(System::Windows);
    app.nav.open(PageId::Help);
    type_text(&mut app, "disk");
    app.nav.group = Some(Kind::Command);

    press(&mut app, KeyCode::Esc);
    assert_eq!(app.nav.group, None);
    assert_eq!(app.nav.query, "disk");
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.nav.query, "");
    assert_eq!(app.nav.current(), &PageId::Help);
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.nav.current(), &PageId::Home);
    assert!(app.is_foreign());
    press(&mut app, KeyCode::Esc);
    assert!(!app.is_foreign(), "bu makineye döner");
    press(&mut app, KeyCode::Esc);
    assert!(app.running, "ilk Esc yalnızca sorar");
    assert_eq!(app.status_message, app.ui_lang().t(Msg::PageQuitHint));
    press(&mut app, KeyCode::Esc);
    assert!(!app.running);
}

#[test]
fn another_key_cancels_the_quit() {
    let mut app = page_app();
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Esc);
    assert!(app.running);
}

#[test]
fn an_old_quit_question_is_asked_again() {
    let mut app = page_app();
    press(&mut app, KeyCode::Esc);
    app.page_tick();
    wait(7_000);
    app.page_tick();
    press(&mut app, KeyCode::Esc);
    assert!(app.running);
}

#[test]
fn question_mark_opens_the_help_once() {
    let mut app = page_app();
    press(&mut app, KeyCode::Char('?'));
    press(&mut app, KeyCode::Char('?'));
    assert_eq!(app.nav.current(), &PageId::Help);
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.nav.current(), &PageId::Home);
}

#[test]
fn ctrl_c_quits() {
    let mut app = page_app();
    press_with(&mut app, KeyCode::Char('c'), KeyModifiers::CONTROL);
    assert!(!app.running);
}

#[test]
fn a_held_enter_does_not_start_work() {
    let mut app = page_app();
    assert!(app.settled(), "ilk basış");
    wait(30);
    assert!(!app.settled(), "basılı tutulan tuş");
    wait(200);
    assert!(!app.settled(), "ikinci tık");
    wait(400);
    assert!(app.settled());
}

#[test]
fn an_open_window_gets_the_keys() {
    let mut app = page_app();
    app.open_quick_access();
    press(&mut app, KeyCode::Char('a'));
    assert_eq!(app.nav.query, "");
    press(&mut app, KeyCode::Esc);
    assert!(!app.modal.is_open());
    assert_eq!(app.nav.current(), &PageId::Home);
}

#[test]
fn a_click_opens_the_row() {
    let mut app = page_app();
    let at = place(&app, 1);
    let Action::Open(target) = app.page().rows()[1].action.clone() else {
        panic!("sayfa açan satır bekleniyordu");
    };
    click(&mut app, at);
    assert_eq!(app.nav.current(), &target);
}

#[test]
fn a_narrow_window_selects_first_and_opens_on_the_second_tap() {
    let mut app = page_app();
    app.terminal_size = Some((44, 34));
    let at = place(&app, 2);
    click(&mut app, at);
    assert_eq!(app.nav.current(), &PageId::Home);
    let page = app.page();
    assert_eq!(app.nav.cursor(&page.rows()), 2);
    click(&mut app, at);
    assert_ne!(app.nav.current(), &PageId::Home);
}

#[test]
fn the_machine_name_opens_the_system_page() {
    let mut app = page_app();
    click(&mut app, (4, 0));
    assert_eq!(app.nav.current(), &PageId::System);
    click(&mut app, (4, 0));
    press(&mut app, KeyCode::Esc);
    assert_eq!(
        app.nav.current(),
        &PageId::Home,
        "ikinci tık üst üste açmaz"
    );
}

#[test]
fn the_wheel_moves_the_selection_and_stops_at_the_ends() {
    let mut app = page_app();
    let last = app.page().rows().len() - 1;
    mouse(&mut app, MouseEventKind::ScrollUp, (10, 10));
    let at = |app: &App| {
        let page = app.page();
        app.nav.cursor(&page.rows())
    };
    assert_eq!(at(&app), 0);
    for _ in 0..last + 3 {
        mouse(&mut app, MouseEventKind::ScrollDown, (10, 10));
    }
    assert_eq!(at(&app), last);
}

#[test]
fn a_long_text_scrolls_with_page_keys_and_the_wheel() {
    let mut app = page_app();
    app.nav.scroll_max.set(12);
    press(&mut app, KeyCode::PageDown);
    assert_eq!(app.nav.scroll, 5);
    press(&mut app, KeyCode::PageDown);
    press(&mut app, KeyCode::PageDown);
    assert_eq!(app.nav.scroll, 12, "sonunda durur");
    press(&mut app, KeyCode::PageUp);
    assert_eq!(app.nav.scroll, 7);
    mouse(&mut app, MouseEventKind::ScrollDown, (10, 10));
    assert_eq!(app.nav.scroll, 8);
}

#[test]
fn page_keys_jump_through_long_lists() {
    let mut app = page_app();
    let last = app.page().rows().len() - 1;
    press(&mut app, KeyCode::PageDown);
    let page = app.page();
    assert_eq!(app.nav.cursor(&page.rows()), last);
    press(&mut app, KeyCode::PageUp);
    assert_eq!(app.nav.cursor(&page.rows()), 0);
}

#[test]
fn copying_says_what_was_copied() {
    let mut app = page_app();
    app.run_action(Action::Copy(vec!["sudo apt update".into()]));
    assert_eq!(app.status_message, "✓ Kopyalandı: sudo apt update");
    app.run_action(Action::Copy(vec!["bir".into(), "iki".into()]));
    assert_eq!(app.status_message, "✓ Kopyalandı: bir ve 1 satır daha");
    COPIED.with_borrow(|copied| assert_eq!(copied, &["sudo apt update", "bir\niki"]));
}

#[test]
fn an_unconfirmed_copy_is_not_called_done() {
    let mut app = page_app();
    app.copier = |_| Copied::Sent;
    app.run_action(Action::Copy(vec!["ls".into()]));
    assert!(app.status_message.starts_with("Panoya gönderildi: ls."));
}

#[test]
fn a_notice_goes_away_and_an_error_waits_for_a_key() {
    let mut app = page_app();
    app.notice("Bu makineye döndün.");
    app.page_tick();
    wait(5_000);
    app.page_tick();
    assert_ne!(app.status_message, "");
    wait(2_000);
    app.page_tick();
    assert_eq!(app.status_message, "");

    app.notice("Hata: açılamadı");
    app.page_tick();
    wait(60_000);
    app.page_tick();
    assert_eq!(app.status_message, "Hata: açılamadı");
    press(&mut app, KeyCode::Down);
    assert_eq!(app.status_message, "");
}

#[test]
fn a_new_notice_starts_its_own_time() {
    let mut app = page_app();
    app.notice("bir");
    app.page_tick();
    wait(5_000);
    app.notice("iki");
    app.page_tick();
    wait(5_000);
    app.page_tick();
    assert_eq!(app.status_message, "iki");
}

/// Yapıştırılan yazının sonundaki satır sonu Enter değildir.
#[test]
fn pasted_text_is_typed_not_entered() {
    let mut app = page_app();
    app.handle_paste("  güvenlik\nduvarı\r\n").unwrap();
    assert_eq!(app.nav.query, "güvenlik duvarı ");
    assert_eq!(app.nav.current(), &PageId::Home, "hiçbir satır açılmaz");
    assert!(app.page().results.is_some());
    // Yazılanın sonuna eklenir.
    app.handle_paste("aç").unwrap();
    assert_eq!(app.nav.query, "güvenlik duvarı aç");
}

/// Yanlış yere yapıştırılan gizli anahtar ekranda durmaz.
#[test]
fn a_private_key_is_never_shown() {
    let header = "-----BEGIN OPENSSH PRIVATE KEY-----";
    let mut app = page_app();
    app.handle_paste(&format!("{header}\nb3BlbnNzaC1rZXk\n-----END"))
        .unwrap();
    assert_eq!(app.nav.query, header);
    // Tek parça gelmeyen yapıştırma harf harf yazılır.
    type_text(&mut app, "b3Bl");
    assert_eq!(app.nav.query, header);
}

#[test]
fn a_huge_paste_is_cut() {
    let mut app = page_app();
    app.handle_paste(&"a".repeat(1_000_000)).unwrap();
    let kept = app.nav.query.chars().count();
    assert!((4096..=16384).contains(&kept), "{kept}");
}

/// Eski ekranda yapıştırma eskisi gibi tuşlara basmaktır.
#[test]
fn the_classic_view_takes_a_paste_as_keys() {
    let (mut pasted, mut typed) = (sample_app(), sample_app());
    for app in [&mut pasted, &mut typed] {
        press(app, KeyCode::Char('/'));
    }
    pasted.handle_paste("ht\top\r\n").unwrap();
    type_text(&mut typed, "ht");
    press(&mut typed, KeyCode::Tab);
    type_text(&mut typed, "op");
    press(&mut typed, KeyCode::Enter);
    assert_eq!(pasted.search_query, typed.search_query);
    assert_eq!(pasted.focus, typed.focus);
    assert!(
        pasted.search_query.contains("ht"),
        "{}",
        pasted.search_query
    );
}
