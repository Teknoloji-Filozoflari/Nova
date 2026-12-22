//! Klavye, fare ve yapıştırma olaylarının terminal bayt dizilerine çevrilmesi.

use alacritty_terminal::term::TermMode;
use eframe::egui::{Key, Modifiers};

/// xterm değiştirici kodu: 1 + shift(1) + alt(2) + ctrl(4).
fn modifier_code(m: Modifiers) -> u8 {
    1 + u8::from(m.shift) + 2 * u8::from(m.alt) + 4 * u8::from(m.ctrl)
}

/// Yazılabilir metin üretmeyen tuşlar. Harfler [`text`] ile gelir; `None`
/// dönen tuş için gönderilecek bir şey yoktur.
pub fn key(key: Key, m: Modifiers, mode: TermMode) -> Option<Vec<u8>> {
    let code = modifier_code(m);
    // `ESC [ A` ailesi: uygulama kipinde değiştiricisiz tuş `ESC O A` olur.
    let letter = |c: char, app: bool| {
        if code > 1 {
            format!("\x1b[1;{code}{c}")
        } else if app {
            format!("\x1bO{c}")
        } else {
            format!("\x1b[{c}")
        }
    };
    let tilde = |n: u8| {
        if code > 1 {
            format!("\x1b[{n};{code}~")
        } else {
            format!("\x1b[{n}~")
        }
    };
    let with_alt = |s: &str| format!("{}{s}", if m.alt { "\x1b" } else { "" });
    let app = mode.contains(TermMode::APP_CURSOR);
    let seq = match key {
        Key::ArrowUp => letter('A', app),
        Key::ArrowDown => letter('B', app),
        Key::ArrowRight => letter('C', app),
        Key::ArrowLeft => letter('D', app),
        Key::Home => letter('H', app),
        Key::End => letter('F', app),
        Key::F1 => letter('P', true),
        Key::F2 => letter('Q', true),
        Key::F3 => letter('R', true),
        Key::F4 => letter('S', true),
        Key::Insert => tilde(2),
        Key::Delete => tilde(3),
        Key::PageUp => tilde(5),
        Key::PageDown => tilde(6),
        Key::F5 => tilde(15),
        Key::F6 => tilde(17),
        Key::F7 => tilde(18),
        Key::F8 => tilde(19),
        Key::F9 => tilde(20),
        Key::F10 => tilde(21),
        Key::F11 => tilde(23),
        Key::F12 => tilde(24),
        Key::Enter => with_alt("\r"),
        Key::Escape => with_alt("\x1b"),
        Key::Backspace if m.ctrl => with_alt("\x08"),
        Key::Backspace => with_alt("\x7f"),
        Key::Tab if m.shift => "\x1b[Z".into(),
        Key::Tab => with_alt("\t"),
        _ if m.ctrl => with_alt(&char::from(control_byte(key)?).to_string()),
        _ => return None,
    };
    Some(seq.into_bytes())
}

/// Ctrl + harf/işaret → C0 denetim baytı.
fn control_byte(key: Key) -> Option<u8> {
    Some(match key {
        Key::Space => 0x00,
        Key::OpenBracket => 0x1b,
        Key::Backslash => 0x1c,
        Key::CloseBracket => 0x1d,
        Key::Minus | Key::Slash => 0x1f,
        _ => match key.name().as_bytes() {
            [c @ b'A'..=b'Z'] => c - b'A' + 1,
            _ => return None,
        },
    })
}

pub fn text(text: &str, alt: bool) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len() + 1);
    if alt {
        out.push(0x1b);
    }
    out.extend_from_slice(text.as_bytes());
    out
}

/// Yapıştırılan metin. Kaçış karakterleri atılır: metindeki bir `ESC[201~`
/// yapıştırmayı erken bitirip kalanını yazılmış komut gibi gösterebilirdi.
pub fn paste(text: &str, mode: TermMode) -> Vec<u8> {
    let clean: String = text
        .replace("\r\n", "\n")
        .chars()
        .filter(|c| !c.is_control() || matches!(c, '\n' | '\r' | '\t'))
        .collect();
    let clean = clean.replace('\n', "\r");
    if mode.contains(TermMode::BRACKETED_PASTE) {
        format!("\x1b[200~{clean}\x1b[201~").into_bytes()
    } else {
        clean.into_bytes()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mouse {
    /// 0 sol, 1 orta, 2 sağ.
    Press(u8),
    Release(u8),
    /// Basılı düğmeyle ya da düğmesiz hareket.
    Move(Option<u8>),
    WheelUp,
    WheelDown,
}

/// Fare raporu; uygulama bu olayı istemediyse `None`. Sütun ve satır 0'dan başlar.
pub fn mouse(
    event: Mouse,
    col: usize,
    row: usize,
    m: Modifiers,
    mode: TermMode,
) -> Option<Vec<u8>> {
    let wanted = match event {
        Mouse::Move(None) => mode.contains(TermMode::MOUSE_MOTION),
        Mouse::Move(Some(_)) => mode.intersects(TermMode::MOUSE_MOTION | TermMode::MOUSE_DRAG),
        _ => mode.intersects(TermMode::MOUSE_MODE),
    };
    if !wanted {
        return None;
    }
    let button = match event {
        Mouse::Press(b) | Mouse::Release(b) => b,
        Mouse::Move(b) => 32 + b.unwrap_or(3),
        Mouse::WheelUp => 64,
        Mouse::WheelDown => 65,
    } + 4 * u8::from(m.shift)
        + 8 * u8::from(m.alt)
        + 16 * u8::from(m.ctrl);
    let release = matches!(event, Mouse::Release(_));
    if mode.contains(TermMode::SGR_MOUSE) {
        let end = if release { 'm' } else { 'M' };
        return Some(format!("\x1b[<{button};{};{}{end}", col + 1, row + 1).into_bytes());
    }
    // Eski biçim tek bayta sığmayan konumu anlatamaz ve bırakılan düğmeyi söylemez.
    let coord = |v: usize| u8::try_from(v + 33).ok();
    let button = if release { button | 3 } else { button };
    Some(vec![
        0x1b,
        b'[',
        b'M',
        button + 32,
        coord(col)?,
        coord(row)?,
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    const NONE: Modifiers = Modifiers::NONE;
    const SHIFT: Modifiers = Modifiers::SHIFT;
    const ALT: Modifiers = Modifiers::ALT;
    const CTRL: Modifiers = Modifiers::CTRL;

    fn sent(k: Key, m: Modifiers, mode: TermMode) -> Option<String> {
        key(k, m, mode).map(|b| String::from_utf8(b).unwrap())
    }

    #[test]
    fn arrows_follow_the_application_cursor_mode() {
        let app = TermMode::APP_CURSOR;
        assert_eq!(sent(Key::ArrowUp, NONE, TermMode::NONE).unwrap(), "\x1b[A");
        assert_eq!(sent(Key::ArrowUp, NONE, app).unwrap(), "\x1bOA");
        assert_eq!(sent(Key::ArrowLeft, CTRL, app).unwrap(), "\x1b[1;5D");
        assert_eq!(sent(Key::End, SHIFT | ALT, app).unwrap(), "\x1b[1;4F");
    }

    #[test]
    fn editing_and_function_keys() {
        let k = |key, m| sent(key, m, TermMode::NONE).unwrap();
        assert_eq!(k(Key::Enter, NONE), "\r");
        assert_eq!(k(Key::Enter, ALT), "\x1b\r");
        assert_eq!(k(Key::Backspace, NONE), "\x7f");
        assert_eq!(k(Key::Tab, SHIFT), "\x1b[Z");
        assert_eq!(k(Key::Escape, NONE), "\x1b");
        assert_eq!(k(Key::PageDown, NONE), "\x1b[6~");
        assert_eq!(k(Key::Delete, CTRL), "\x1b[3;5~");
        assert_eq!(k(Key::F1, NONE), "\x1bOP");
        assert_eq!(k(Key::F5, SHIFT), "\x1b[15;2~");
    }

    #[test]
    fn control_letters_become_control_bytes() {
        let k = |key, m| sent(key, m, TermMode::NONE);
        assert_eq!(k(Key::A, CTRL).unwrap(), "\x01");
        assert_eq!(k(Key::P, CTRL).unwrap(), "\x10");
        assert_eq!(k(Key::Z, CTRL | ALT).unwrap(), "\x1b\x1a");
        assert_eq!(k(Key::Space, CTRL).unwrap(), "\0");
        assert_eq!(k(Key::A, NONE), None, "harf metin olayıyla gelir");
        assert_eq!(k(Key::Num1, CTRL), None);
    }

    #[test]
    fn turkish_text_is_sent_as_utf8() {
        assert_eq!(text("ğİı", false), "ğİı".as_bytes());
        assert_eq!(text("f", true), b"\x1bf");
    }

    #[test]
    fn a_paste_cannot_break_out_of_the_brackets() {
        let evil = "a\x1b[201~\nrm";
        assert_eq!(
            paste(evil, TermMode::BRACKETED_PASTE),
            b"\x1b[200~a[201~\rrm\x1b[201~"
        );
        assert_eq!(paste("bir\r\niki", TermMode::NONE), b"bir\riki");
    }

    #[test]
    fn mouse_reports_only_what_was_asked_for() {
        let click = TermMode::MOUSE_REPORT_CLICK | TermMode::SGR_MOUSE;
        let m = |e, mode| mouse(e, 4, 9, NONE, mode).map(|b| String::from_utf8(b).unwrap());
        assert_eq!(m(Mouse::Press(0), TermMode::SGR_MOUSE), None);
        assert_eq!(m(Mouse::Press(0), click).unwrap(), "\x1b[<0;5;10M");
        assert_eq!(m(Mouse::Release(2), click).unwrap(), "\x1b[<2;5;10m");
        assert_eq!(m(Mouse::WheelDown, click).unwrap(), "\x1b[<65;5;10M");
        assert_eq!(m(Mouse::Move(Some(0)), click), None);
        let drag = click | TermMode::MOUSE_DRAG;
        assert_eq!(m(Mouse::Move(Some(0)), drag).unwrap(), "\x1b[<32;5;10M");
        assert_eq!(m(Mouse::Move(None), drag), None);
        let motion = click | TermMode::MOUSE_MOTION;
        assert_eq!(m(Mouse::Move(None), motion).unwrap(), "\x1b[<35;5;10M");
    }

    #[test]
    fn the_old_mouse_format_drops_positions_it_cannot_express() {
        let mode = TermMode::MOUSE_REPORT_CLICK;
        assert_eq!(
            mouse(Mouse::Press(0), 0, 1, NONE, mode).unwrap(),
            b"\x1b[M !\""
        );
        assert_eq!(
            mouse(Mouse::Release(0), 0, 1, NONE, mode).unwrap(),
            b"\x1b[M#!\""
        );
        assert_eq!(mouse(Mouse::Press(0), 300, 1, NONE, mode), None);
    }
}
