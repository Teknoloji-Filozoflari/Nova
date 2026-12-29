//! Geniş pencerede bulunulan listenin yanında duranlar: solda gelinen liste,
//! sağda seçili satırın açacağı liste ve onun açıklaması.

use super::{Action, App, Block, Page, PageId};

/// Yanda duran liste ve işaretli satırı.
#[derive(Debug)]
pub struct SideList {
    pub page: Page,
    pub selected: usize,
}

#[derive(Debug)]
pub struct Columns {
    /// Buraya gelinen liste; bölümün ilk sayfasında ve aramada yoktur.
    pub parent: Option<SideList>,
    /// Seçili satırın açacağı liste; yalnızca bölümün ilk sayfasında.
    pub next: Option<SideList>,
    /// En sağdaki açıklama.
    pub detail: Vec<Block>,
}

impl App {
    /// `page` bulunulan sayfadır.
    pub fn columns(&self, page: &Page) -> Columns {
        let rows = page.rows();
        let selected = rows.get(self.nav.cursor(&rows)).copied();
        let mut columns = Columns {
            parent: self.nav.parent_list().and_then(|id| self.side_list(id)),
            next: None,
            detail: Vec::new(),
        };
        let Some(selected) = selected else {
            return columns;
        };
        // Metin sayfasının satırları altındadır; yanında açıklama durmaz.
        if !page.text.is_empty() {
            return columns;
        }
        if columns.parent.is_none() {
            columns.next = match &selected.action {
                Action::Open(id) if !id.asks() => self.next_list(id),
                _ => None,
            };
        }
        let next = columns.next.as_ref();
        let row = next.and_then(|next| next.page.rows().get(next.selected).copied());
        columns.detail = self.preview(row.unwrap_or(selected));
        columns
    }

    fn side_list(&self, id: &PageId) -> Option<SideList> {
        let page = self.page_of(id);
        let selected = self.nav.cursor_on(id, &page.rows());
        page.is_list().then_some(SideList { page, selected })
    }

    /// Açılınca hangi satır seçili gelecekse o işaretlenir.
    fn next_list(&self, id: &PageId) -> Option<SideList> {
        let page = self.page_of(id);
        let selected = page.rows().iter().position(|row| row.start).unwrap_or(0);
        page.is_list().then_some(SideList { page, selected })
    }
}

impl Page {
    /// Okunacak metni olmayan, satırları olan sayfa mı?
    fn is_list(&self) -> bool {
        self.text.is_empty() && !self.rows().is_empty()
    }
}
