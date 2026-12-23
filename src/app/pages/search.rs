//! Ortak arama: yazılan her şey ayarlarda, Mağazada ve komutlarda aranır.

use super::{App, Block, Page, Tone};
use crate::i18n::Msg;

impl App {
    /// Aranan yazının sonuçları.
    pub(super) fn search_page(&self) -> Page {
        let mut page = self.page_of(self.nav.current());
        page = Page::new(page.path, "");
        page.results = Some(0);
        page.text = vec![Block::Para(self.say(Msg::PageNoMatch).into(), Tone::Text)];
        page
    }
}
