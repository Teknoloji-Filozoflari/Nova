//! Windows konsol fontunda olmayan simgeler için güvenli karşılıklar.
//!
//! Klasik Windows konsolu (conhost, Consolas/Lucida) yazı tipinde ✓ ★ ⏎ ↗ ◆
//! gibi simgeler yoktur ve kutu (□) olarak görünür. Çizim bittikten sonra
//! ekran tamponundaki bu simgeler, konsolun bildiği karakterlerle (WGL4
//! kümesi: √ * ♦ → ► ▼ …) değiştirilir. Genişlik korunur, yerleşim bozulmaz.
//!
//! Windows'ta varsayılan açıktır. `NOVA_SAFE_GLYPHS=0` kapatır (ör. Windows
//! Terminal + Cascadia ile her şey görünüyorsa), `NOVA_SAFE_GLYPHS=1` diğer
//! sistemlerde de açar.

use ratatui::buffer::Buffer;

/// Bu oturumda değişim uygulanacak mı?
pub fn enabled() -> bool {
    match std::env::var("NOVA_SAFE_GLYPHS")
        .ok()
        .as_deref()
        .map(str::trim)
    {
        Some("0") | Some("false") | Some("no") => false,
        Some("1") | Some("true") | Some("yes") => true,
        _ => cfg!(windows),
    }
}

/// Tek bir hücre simgesinin güvenli karşılığı (değişmesi gerekmiyorsa `None`).
pub fn windows_safe(symbol: &str) -> Option<&'static str> {
    let mut chars = symbol.chars();
    let c = chars.next()?;
    if chars.next().is_some() {
        return None;
    }
    Some(match c {
        '✓' | '✔' => "√",
        '✗' | '✘' | '✕' => "x",
        '★' => "*",
        '☆' => "·",
        '◆' | '◇' => "♦",
        '⏎' | '↵' => "»",
        '❯' => ">",
        '━' => "═",
        '↗' => "→",
        '⟳' | '↻' => "~",
        '▶' | '▸' => "►",
        '◀' | '◂' => "◄",
        '▾' => "▼",
        '▴' => "▲",
        '▍' | '▎' | '▏' => "▌",
        '…' => return None,
        '📁' => "+",
        '📄' => "-",
        '🔍' => "?",
        '⚠' => "!",
        '⏳' => "~",
        '⠋' | '⠸' => "|",
        '⠙' | '⠼' => "/",
        '⠹' | '⠴' => "-",
        '⠦' | '⠧' | '⠇' | '⠏' => "\\",
        c if ('\u{2800}'..='\u{28FF}').contains(&c) => "·",
        _ => return None,
    })
}

/// Tampondaki tüm hücrelere [`windows_safe`] uygular.
pub fn apply(buf: &mut Buffer) {
    for cell in buf.content.iter_mut() {
        if let Some(safe) = windows_safe(cell.symbol()) {
            cell.set_symbol(safe);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_console_glyphs_get_safe_twins() {
        assert_eq!(windows_safe("✓"), Some("√"));
        assert_eq!(windows_safe("★"), Some("*"));
        assert_eq!(windows_safe("◆"), Some("♦"));
        assert_eq!(windows_safe("↗"), Some("→"));
        assert_eq!(windows_safe("⠋"), Some("|"));
        assert_eq!(windows_safe("📁"), Some("+"));
        assert_eq!(windows_safe("❯"), Some(">"));
        assert_eq!(windows_safe("━"), Some("═"));
    }

    #[test]
    fn letters_and_box_drawing_stay() {
        for s in ["a", "ğ", "İ", "ş", "─", "│", "→", "·", " ", "…", "█"] {
            assert_eq!(windows_safe(s), None, "{s}");
        }
    }

    #[test]
    fn apply_rewrites_buffer_cells() {
        use ratatui::layout::Rect;
        let mut buf = Buffer::empty(Rect::new(0, 0, 4, 1));
        buf.set_string(0, 0, "✓★a", ratatui::style::Style::default());
        apply(&mut buf);
        assert_eq!(buf[(0, 0)].symbol(), "√");
        assert_eq!(buf[(1, 0)].symbol(), "*");
        assert_eq!(buf[(2, 0)].symbol(), "a");
    }
}
