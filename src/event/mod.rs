//! Klavye ve terminal olayları modülü.
//! Crossterm üzerinden terminal olaylarını okur ve Nova'nın kendi
//! `Event` türüne dönüştürür.

use std::time::Duration;

/// Nova tarafından işlenen terminal olayı türleri.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// Klavyeden bir tuş basıldı.
    Key(crossterm::event::KeyEvent),
    /// Fare ile etkileşim (tıklama / kaydırma).
    Mouse(crossterm::event::MouseEvent),
    /// Terminale yapıştırılan yazı, tek parça.
    Paste(String),
    /// Terminal yeniden boyutlandırıldı.
    Resize(u16, u16),
    /// Uygulamanın çıkması isteniyor.
    Quit,
    /// Desteklenmeyen / yoksayılan olay.
    Ignored,
}

/// Terminal olaylarını okur ve Nova olaylarına dönüştürür.
pub struct EventReader;

impl EventReader {
    /// Belirtilen süre içinde bir olay varsa okur, yoksa `None` döner.
    pub fn next_event(timeout: Duration) -> Result<Option<Event>, crate::error::NovaError> {
        match crossterm::event::poll(timeout)? {
            true => Ok(Some(crossterm::event::read()?.into())),
            false => Ok(None),
        }
    }
}

impl From<crossterm::event::Event> for Event {
    fn from(event: crossterm::event::Event) -> Self {
        use crossterm::event::{Event as Read, KeyEventKind};
        match event {
            Read::Key(key) if key.kind == KeyEventKind::Press => Self::Key(key),
            Read::Mouse(mouse) => Self::Mouse(mouse),
            Read::Paste(text) => Self::Paste(text),
            Read::Resize(width, height) => Self::Resize(width, height),
            _ => Self::Ignored,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn event_is_debug_printable() {
        let ev = Event::Quit;
        let _ = format!("{ev:?}");
    }

    #[test]
    fn a_key_counts_once_and_pasted_text_stays_whole() {
        use crossterm::event::{Event as Read, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
        let key = |kind| KeyEvent::new_with_kind(KeyCode::Char('a'), KeyModifiers::NONE, kind);
        let press = key(KeyEventKind::Press);
        assert_eq!(Event::from(Read::Key(press)), Event::Key(press));
        let release = Read::Key(key(KeyEventKind::Release));
        assert_eq!(Event::from(release), Event::Ignored);
        let text = "ssh-ed25519 AAAA ev\n";
        assert_eq!(
            Event::from(Read::Paste(text.into())),
            Event::Paste(text.into())
        );
    }
}
