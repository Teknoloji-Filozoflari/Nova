//! Konsol yazı tipinde olmayan simgeler için güvenli karşılıklar.
//!
//! Klasik Windows konsolu (conhost, Consolas/Lucida) yazı tipinde ✓ ★ ⏎ ↗ ◆
//! gibi simgeler yoktur ve kutu (□) olarak görünür. Çizim bittikten sonra
//! ekran tamponundaki bu simgeler, konsolun bildiği karakterlerle (WGL4
//! kümesi: √ * ♦ → ► ▼ …) değiştirilir. Genişlik korunur, yerleşim bozulmaz.
//!
//! Sunucunun kendi ekranındaki (Linux konsolu, `TERM=linux`) yazı tipi daha
//! da dardır: Debian'ınkinde ▌ ve √ bile yoktur, hepsi aynı ♦ olarak görünür.
//!
//! Bu iki konsolda varsayılan açıktır. `NOVA_SAFE_GLYPHS=0` kapatır (ör.
//! Windows Terminal + Cascadia ile her şey görünüyorsa),
//! `NOVA_SAFE_GLYPHS=1` diğer terminallerde de açar.

use ratatui::buffer::Buffer;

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

/// Bir simgenin o konsoldaki karşılığı.
pub type Twin = fn(&str) -> Option<&'static str>;

/// Linux konsolunun her yazı tipinde bulunan karşılık.
pub fn console_safe(symbol: &str) -> Option<&'static str> {
    Some(match symbol {
        "▌" | "▍" | "▎" | "▏" => "█",
        "✓" | "✔" | "√" => "*",
        "▶" | "▸" | "►" | "›" => ">",
        "◀" | "◂" | "◄" => "<",
        "◆" | "◇" | "♦" | "●" | "▪" => "•",
        "○" => "o",
        "↔" => "-",
        "⇒" => "→",
        "━" => "─",
        _ => return windows_safe(symbol),
    })
}

/// Bu terminalde hangi karşılıklar kullanılacak?
fn choose(wish: Option<&str>, term: Option<&str>) -> Option<Twin> {
    let twins = match term {
        Some("linux") => Some(console_safe as Twin),
        _ if cfg!(windows) => Some(windows_safe as Twin),
        _ => None,
    };
    match wish.map(str::trim) {
        Some("0") | Some("false") | Some("no") => None,
        Some("1") | Some("true") | Some("yes") => Some(twins.unwrap_or(windows_safe)),
        _ => twins,
    }
}

/// Tampondaki simgeleri karşılıklarıyla değiştirir.
pub fn replace(buf: &mut Buffer, twin: Twin) {
    for cell in buf.content.iter_mut() {
        if let Some(safe) = twin(cell.symbol()) {
            cell.set_symbol(safe);
        }
    }
}

/// Nova'nın açıldığı terminalde gereken karşılıklar; açılışta bir kez sorulur.
pub fn for_this_terminal() -> Option<Twin> {
    let wish = std::env::var("NOVA_SAFE_GLYPHS").ok();
    let term = std::env::var("TERM").ok();
    choose(wish.as_deref(), term.as_deref())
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
    fn a_new_servers_own_screen_shows_every_mark() {
        // Seçili satırın işareti, tamam ve arama; Debian'ın konsol yazı
        // tipinde (Lat15-Fixed16) hiçbiri yoktur.
        for (mark, twin) in [("▌", "█"), ("✓", "*"), ("❯", ">"), ("✗", "x")] {
            assert_eq!(console_safe(mark), Some(twin));
        }
        // O yazı tipinde olan, ASCII dışındaki işaretlerden kullanılanlar.
        const KNOWN: &str = "§«»·×°±−≠≥≤–—‘’“”•…₺←↑→↓─│┌┐└┘├┤┬┴┼═║╭╮╯╰█░▒▲▼";
        let texts = [
            include_str!("pages.rs"),
            include_str!("../../assets/i18n/tr.toml"),
            include_str!("../../assets/i18n/en.toml"),
            include_str!("../../assets/content/store.toml"),
            include_str!("../../assets/content/commands.toml"),
            include_str!("../../assets/content/lessons.toml"),
            include_str!("../../assets/content/tools.toml"),
            include_str!("../../assets/commands/catalog.json"),
        ];
        let marks: std::collections::BTreeSet<char> = texts
            .iter()
            .flat_map(|text| text.chars())
            .filter(|c| !c.is_ascii() && !c.is_alphanumeric())
            .collect();
        for mark in marks {
            let mark = mark.to_string();
            let shown = console_safe(&mark).unwrap_or(&mark);
            assert!(
                shown.is_ascii() || KNOWN.contains(shown),
                "{mark} → {shown}"
            );
        }
    }

    #[test]
    fn the_console_is_told_by_its_name() {
        let twins = |wish, term| choose(wish, term).map(|twin| twin("✓"));
        assert_eq!(twins(None, Some("linux")), Some(Some("*")));
        assert_eq!(twins(Some("1"), Some("linux")), Some(Some("*")));
        assert_eq!(twins(Some("0"), Some("linux")), None);
        assert_eq!(twins(Some("1"), Some("xterm-256color")), Some(Some("√")));
        assert_eq!(twins(None, Some("xterm-256color")).is_some(), cfg!(windows));
    }

    #[test]
    fn letters_and_box_drawing_stay() {
        for s in ["a", "ğ", "İ", "ş", "─", "│", "→", "·", " ", "…", "█"] {
            assert_eq!(windows_safe(s), None, "{s}");
        }
    }

    #[test]
    fn replacing_rewrites_buffer_cells() {
        use ratatui::layout::Rect;
        let mut buf = Buffer::empty(Rect::new(0, 0, 4, 1));
        buf.set_string(0, 0, "✓★a", ratatui::style::Style::default());
        replace(&mut buf, windows_safe);
        assert_eq!(buf[(0, 0)].symbol(), "√");
        assert_eq!(buf[(1, 0)].symbol(), "*");
        assert_eq!(buf[(2, 0)].symbol(), "a");
    }
}
