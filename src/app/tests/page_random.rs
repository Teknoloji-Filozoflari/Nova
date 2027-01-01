//! Rastgele tuş, fare ve pencere boyutu: Nova kapanmaz, takılmaz, seçili
//! satırı kaybetmez.

use super::page_setup::{fresh, settle};
use super::page_setup_root::{no_sudo, not_admin};
use super::page_work::finish;
use super::pages::{mouse, wait};
use super::*;
use crate::app::fetch::Lists;
use crate::app::modal::Modal;
use crate::app::pages::{Action, PageId, View};
use crate::app::work::World;
use crate::settings::Seen;
use crate::store::channel::SignedRefreshError;
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEventKind};
use ratatui::backend::TestBackend;
use ratatui::Terminal;

/// Aynı tohum hep aynı tuşları verir.
struct Dice(u64);

impl Dice {
    fn roll(&mut self, sides: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % sides
    }
}

/// Her programı bulan, hiçbir şeye dokunmayan Nova; makinesine bakılmış.
fn page_app(seen: Seen) -> App {
    let (mut app, _) = super::page_setup::server_app(seen);
    app.world = World {
        run: Arc::new(|_, line, _| {
            line("Reading package lists...");
            Ok(None)
        }),
        find: |name| (name.len() % 2 == 0).then(|| format!("/usr/bin/{name}").into()),
        renew: |_, _| Lists {
            store: Err(SignedRefreshError::Unreachable("deneme".into())),
            commands: Err(SignedRefreshError::Unreachable("deneme".into())),
        },
        startup: Arc::new(|_, _| super::page_startup::computer()),
        visit: |_| Ok(()),
        ..app.world
    };
    app.set_launcher(|_, _, _| Err(crate::error::NovaError::Launcher("deneme".into())));
    super::page_apps::install(&mut app, &["btop", "bat", "lazygit"]);
    app.updates = Some(Vec::new());
    app
}

/// Diske yazan ya da ağa çıkan satırlar seçiliyken Enter'a basılmaz.
fn leaves_the_test(app: &App) -> bool {
    let page = app.page();
    let rows = page.rows();
    let row = rows.get(app.nav.cursor(&rows));
    row.is_some_and(|row| {
        matches!(
            row.action,
            Action::LookForUpdates
                | Action::SaveSheet { .. }
                | Action::SaveReport
                | Action::MakeFolder { .. }
        )
    })
}

fn random_key(dice: &mut Dice) -> KeyEvent {
    const LETTERS: &str = "aeiıoöuüçğşnrltkmbdyzAĞŞİ -/~'\"\\$.0日本語Жщёя😀\u{301}";
    let control = |c| KeyEvent::new(KeyCode::Char(c), KeyModifiers::CONTROL);
    let code = match dice.roll(100) {
        0..=27 => KeyCode::Down,
        28..=35 => KeyCode::Up,
        36..=57 => KeyCode::Enter,
        58..=62 => KeyCode::Esc,
        63..=67 => KeyCode::Right,
        68..=70 => KeyCode::Left,
        71..=74 => KeyCode::Backspace,
        75 => KeyCode::PageUp,
        76..=77 => KeyCode::PageDown,
        78 => KeyCode::Home,
        79 => KeyCode::End,
        80 => KeyCode::Char('?'),
        81 => return control('u'),
        82 => return control('w'),
        83 => return control('c'),
        _ => {
            let letters: Vec<char> = LETTERS.chars().collect();
            KeyCode::Char(letters[dice.roll(letters.len() as u64) as usize])
        }
    };
    KeyEvent::new(code, KeyModifiers::empty())
}

/// Ekranı çizer; seçili satır görünüyor olmalı.
fn draw(app: &App, (width, height): (u16, u16), what: &str) {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    terminal.draw(|f| crate::ui::draw(f, app)).unwrap();
    let page = app.page();
    let rows = page.rows();
    assert!(
        rows.is_empty() || app.nav.cursor(&rows) < rows.len(),
        "{what}: seçim listenin dışında"
    );
    if width < 12 || height < 8 || rows.is_empty() {
        return;
    }
    let buffer = terminal.backend().buffer();
    // Üç sütunda soldaki listenin geride kalan satırı da soluk işaretlidir.
    let accent = app.ui_theme().page_colors().accent;
    let marks = buffer.content().iter();
    let marks = marks.filter(|cell| cell.symbol() == "▌" && cell.fg == accent);
    assert_eq!(
        marks.count(),
        1,
        "{what}: seçili satır görünmüyor\n{}",
        terminal.backend()
    );
}

fn play(seed: u64, keys: usize, seen: Seen) {
    let mut app = page_app(seen);
    let mut dice = Dice(seed);
    let mut size = (80, 24);
    let mut seen = std::collections::HashSet::new();
    for turn in 0..keys {
        if dice.roll(12) == 0 {
            size = (1 + dice.roll(200) as u16, 1 + dice.roll(60) as u16);
            app.apply_resize(size.0, size.1);
        }
        if dice.roll(2) == 0 {
            wait(600);
        }
        let place = app.nav.current().clone();
        let at = (
            dice.roll(u64::from(size.0)) as u16,
            dice.roll(u64::from(size.1)) as u16,
        );
        let key = random_key(&mut dice);
        match dice.roll(25) {
            0 if !leaves_the_test(&app) => {
                mouse(&mut app, MouseEventKind::Down(MouseButton::Left), at);
            }
            1 => mouse(&mut app, MouseEventKind::ScrollDown, at),
            _ if key.code == KeyCode::Enter && leaves_the_test(&app) => {}
            _ => app.handle_key(key).unwrap(),
        }
        let what = format!("tohum {seed}, tuş {turn}, {place:?}, {key:?}, {size:?}");
        // Bunları ana döngü yapar; burada program açılmaz, Nova kapanmaz.
        app.pending_here = None;
        app.pending_practice_shell = None;
        app.pending_drill = None;
        app.pending_self_restart = None;
        app.running = true;
        app.poll_fetch();
        app.poll_work();
        app.poll_look();
        if app.view == View::Classic {
            app.show_pages();
        }
        assert!(matches!(app.modal, Modal::None), "{what}: pencere açıldı");
        draw(&app, size, &what);
        seen.insert(std::mem::discriminant(app.nav.current()));
        if turn % 250 == 249 {
            finish(&mut app);
            settle(&mut app);
            for _ in 0..80 {
                if app.nav.current() == &PageId::Home && app.nav.query.is_empty() {
                    break;
                }
                wait(600);
                app.handle_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::empty()))
                    .unwrap();
            }
            assert_eq!(app.nav.current(), &PageId::Home, "{what}: Esc dönmüyor");
            assert!(app.running);
            app.esc_quit_armed = false;
        }
    }
    assert!(seen.len() >= 12, "az sayfa gezildi: {}", seen.len());
}

#[test]
fn random_keys_do_not_break_nova_1() {
    play(0x5eed_0001, 5000, fresh());
}

#[test]
fn random_keys_do_not_break_nova_2() {
    play(0x5eed_0002, 5000, no_sudo());
}

#[test]
fn random_keys_do_not_break_nova_3() {
    play(0x5eed_0003, 5000, not_admin());
}

/// Daha hiçbir şey bilinmeyen makine.
#[test]
fn random_keys_do_not_break_nova_4() {
    play(0x5eed_0004, 5000, Seen::default());
}
