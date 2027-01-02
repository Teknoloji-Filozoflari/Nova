//! Sayfa yığını: neredeyiz, hangi satır seçili, ne arıyoruz?

use serde::{Deserialize, Serialize};
use std::cell::Cell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::time::Instant;

use super::{Action, Kind, Row};
use crate::app::work::Goal;
use crate::content::drills::Field;
use crate::machine::System;
use crate::settings::answer::without_secret;

/// Bir sayfanın kimliği. İçeriği [`crate::app::App::page`] kurar.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PageId {
    Home,
    Help,
    /// Uygulamalarım.
    Apps,
    /// Yenisi çıkan uygulamalar.
    Updates,
    /// Uygulama listesini taşı.
    MoveApps,
    /// Tek uygulama: Mağaza kimliği, Mağazada yoksa araç kimliği.
    App(String),
    /// Süren ya da son biten iş.
    Work,
    /// Uygulamalarda yapılacak işin onayı.
    Confirm {
        goal: Goal,
        ids: Vec<String>,
    },
    /// Yeni sunucuda ya da bilgisayarda sırayla yapılacaklar.
    Setup,
    /// Kurulumdan sonraki güvenlik kontrolü.
    Checks,
    /// Bir şey bozuldu.
    Repairs,
    /// Ayarlar.
    Settings,
    /// Aynı konudaki makine ayarları: içerikteki klasörün kimliği.
    SettingKind(String),
    /// Bilgisayarla birlikte başlayan programlar ve servisler.
    Startup,
    /// Nova'nın bu makinede değiştirdikleri.
    Changes,
    /// Sistemin başlattıkları.
    StartupParts,
    /// Tek ayar, onarım ya da kontrol: içerikteki işin kimliği.
    Setting(String),
    /// Bu ayarın sorusu.
    Answer(String),
    /// Mağaza.
    Store,
    /// Mağazada bir tür: katalogdaki adı.
    StoreKind(String),
    /// Nova'nın bu makine için seçtikleri.
    StoreSuggested,
    /// En çok kurulanlar.
    StoreTop,
    /// Hazır setler.
    StoreSets,
    StoreSet(String),
    /// Bu uygulamayla aynı işi yapanlar.
    Similar(String),
    /// Masaüstü uygulamaları.
    Desktop,
    /// Bir türü: içerikteki kimliği.
    DesktopKind(String),
    /// Listedeki masaüstü uygulaması.
    DesktopApp(String),
    /// Bu bilgisayarda kurulu masaüstü uygulamaları.
    Programs,
    /// Listede olmayan kurulu uygulama.
    Program(String),
    /// Komutlar.
    Commands,
    /// Sıfırdan dersler.
    Lessons,
    /// Tek ders: anlattığı konunun kimliği.
    Lesson(String),
    /// Servis ya da Docker ile yapılan denetimli alıştırmalar.
    Drills(Field),
    /// Tek denetimli alıştırma.
    Drill(String),
    /// Güvenli klasörde denenebilen komutlar.
    Practice,
    /// Bu komutun açık alıştırması.
    Exercise(String),
    /// Rehberin konuları.
    Topics,
    Topic(String),
    /// Konunun örnekleri ve komutları.
    TopicExamples(String),
    /// Yapılmak istenene göre komutlar.
    Jobs,
    Job(String),
    /// Bütün komutlar, türüne göre.
    AllCommands,
    /// Bir komut türü: rehberdeki kategorisi.
    CommandKind(String),
    /// Hazır listeler.
    CommandLists,
    CommandList(String),
    /// Tek komut: rehberdeki kimliği.
    Command(String),
    /// Komutun ayrıntılı anlatımı.
    CommandDetail(String),
    /// Kopya kâğıdı.
    CheatSheet,
    /// Makineyi düzelt ya da başka sistemin listelerine bak.
    System,
    NovaTheme,
    NovaLanguage,
    /// Uygulamaların açılacağı terminal.
    NovaTerminal,
    /// Uygulamaların açılacağı klasör.
    NovaFolder,
    /// Nova'nın yeni sürümü.
    NovaUpdate,
    /// Kullanıcının eklediği araç listeden çıksın mı?
    Forget(String),
    /// Listeye eklenecek komutun yazıldığı sayfa.
    AddTool,
    /// Eklenecek aracın bilgileri.
    OwnTool,
    OwnName,
    OwnNote,
    OwnFolder,
    /// Uygulamanın açılacağı klasör yok; oluşturulsun mu?
    NoFolder {
        id: String,
        way: Option<usize>,
        folder: PathBuf,
    },
}

impl PageId {
    /// Sayfanın bölümü; oradan yapılan aramada bu türün sonuçları başa gelir.
    pub(super) fn section(&self) -> Option<Kind> {
        match self {
            Self::Home | Self::Help => None,
            Self::Apps
            | Self::Updates
            | Self::MoveApps
            | Self::App(_)
            | Self::Work
            | Self::Confirm { .. }
            | Self::Forget(_)
            | Self::AddTool
            | Self::OwnTool
            | Self::OwnName
            | Self::OwnNote
            | Self::OwnFolder
            | Self::NoFolder { .. }
            | Self::Store
            | Self::StoreKind(_)
            | Self::StoreSuggested
            | Self::StoreTop
            | Self::StoreSets
            | Self::StoreSet(_)
            | Self::Similar(_)
            | Self::Desktop
            | Self::DesktopKind(_)
            | Self::DesktopApp(_)
            | Self::Programs
            | Self::Program(_) => Some(Kind::App),
            Self::Commands
            | Self::Practice
            | Self::Exercise(_)
            | Self::Jobs
            | Self::Job(_)
            | Self::AllCommands
            | Self::CommandKind(_)
            | Self::CommandLists
            | Self::CommandList(_)
            | Self::Command(_)
            | Self::CommandDetail(_)
            | Self::CheatSheet => Some(Kind::Command),
            Self::Lessons
            | Self::Lesson(_)
            | Self::Drills(_)
            | Self::Drill(_)
            | Self::Topics
            | Self::Topic(_)
            | Self::TopicExamples(_) => Some(Kind::Topic),
            Self::Setup
            | Self::Checks
            | Self::Repairs
            | Self::Settings
            | Self::SettingKind(_)
            | Self::Startup
            | Self::StartupParts
            | Self::Changes
            | Self::Setting(_)
            | Self::Answer(_) => Some(Kind::Setting),
            Self::System
            | Self::NovaTheme
            | Self::NovaLanguage
            | Self::NovaTerminal
            | Self::NovaFolder
            | Self::NovaUpdate => Some(Kind::Nova),
        }
    }

    /// Bir soru soran sayfa mı? Orada yazılan aranmaz, sorunun yanıtıdır.
    pub fn asks(&self) -> bool {
        matches!(
            self,
            Self::AddTool
                | Self::OwnName
                | Self::OwnNote
                | Self::OwnFolder
                | Self::NovaFolder
                | Self::Answer(_)
        )
    }

    /// Kurulu masaüstü uygulamalarından bir şey yazan sayfa mı?
    pub(super) fn shows_programs(&self) -> bool {
        matches!(
            self,
            Self::Apps
                | Self::MoveApps
                | Self::Store
                | Self::Desktop
                | Self::DesktopKind(_)
                | Self::DesktopApp(_)
                | Self::Programs
                | Self::Program(_)
        )
    }

    /// Makinenin durumundan bir şey yazan sayfa mı?
    pub(super) fn shows_the_machine(&self) -> bool {
        matches!(
            self,
            Self::Home
                | Self::Setup
                | Self::Checks
                | Self::Settings
                | Self::SettingKind(_)
                | Self::Setting(_)
                | Self::Answer(_)
                | Self::Changes
                | Self::DesktopKind(_)
                | Self::DesktopApp(_)
        )
    }

    /// Liste değil, tek bir şeyin sayfası mı?
    pub(super) fn is_about_one(&self) -> bool {
        matches!(
            self,
            Self::App(_)
                | Self::DesktopApp(_)
                | Self::Program(_)
                | Self::Setting(_)
                | Self::Answer(_)
                | Self::Command(_)
                | Self::CommandDetail(_)
                | Self::Work
                | Self::Confirm { .. }
                | Self::NoFolder { .. }
                | Self::Forget(_)
        )
    }
}

/// Bir sayfada kalınan yer. Eylem de saklanır: liste yeniden sıralanırsa
/// (son açılan uygulama başa geçer) seçim aynı satırda kalır.
#[derive(Debug, Clone, Default)]
struct Cursor {
    index: usize,
    action: Option<Action>,
}

/// Sonuçtan bir sayfa açılınca yarım kalan arama ya da yanıt.
#[derive(Debug)]
struct Search {
    /// Yapıldığı sayfanın yığındaki yeri.
    depth: usize,
    query: String,
    group: Option<Kind>,
    place: Cursor,
}

/// Sayfalar arasındaki yer.
#[derive(Debug, Default)]
pub struct Nav {
    /// Ana ekranın üstüne açılan sayfalar; boşsa ana ekrandayız.
    stack: Vec<PageId>,
    /// Bu sayfaların açıldığı aramalar; geri dönünce sonuçlar yerindedir.
    searches: Vec<Search>,
    cursors: HashMap<PageId, Cursor>,
    results: Cursor,
    /// Aranan yazı ya da sayfanın sorusuna yazılan yanıt.
    pub query: String,
    /// Sonuçlar tek türe daraltıldıysa o tür.
    pub group: Option<Kind>,
    /// Metin sayfasında kaydırma (satır).
    pub scroll: usize,
    /// Son çizimde ölçülen en büyük kaydırma.
    pub scroll_max: Cell<usize>,
    /// Başka bir sistemin listelerine bakılıyorsa o sistem.
    pub viewing: Option<System>,
    /// Son Enter ya da tıklama.
    pub(super) pressed: Option<Instant>,
    /// Yazıdan son harf silme.
    pub(super) erased: Option<Instant>,
    /// Ekrandaki ileti ve göründüğü an.
    pub(super) shown: Option<(String, Instant)>,
}

static HOME: PageId = PageId::Home;

impl Nav {
    pub fn current(&self) -> &PageId {
        self.stack.last().unwrap_or(&HOME)
    }

    /// Bu sayfa açık mı, altta kalmış olsa da?
    pub fn has(&self, page: &PageId) -> bool {
        self.stack.contains(page)
    }

    /// Bu sayfanın açıldığı sayfa.
    pub fn previous(&self) -> Option<&PageId> {
        let below = self.stack.len().checked_sub(1)?;
        Some(below.checked_sub(1).map_or(&HOME, |i| &self.stack[i]))
    }

    /// Tek uygulamanın ya da işin sayfasından önceki liste.
    pub fn list(&self) -> &PageId {
        let below = self.stack.iter().rev().skip(1);
        below
            .into_iter()
            .find(|page| !page.is_about_one())
            .unwrap_or(&HOME)
    }

    /// Geniş pencerede solda duran liste: tek bir şeyi anlatan sayfalar
    /// atlanır. Bölümün ilk sayfasında ve aramadan gelindiyse yoktur.
    pub fn parent_list(&self) -> Option<&PageId> {
        if self.searching() {
            return None;
        }
        let here = self.stack.len().checked_sub(1)?;
        let at = (0..here).rfind(|&at| !self.stack[at].is_about_one())?;
        let searched = self.searches.iter().any(|search| search.depth > at);
        (!searched).then(|| &self.stack[at])
    }

    /// Bulunulan sayfa bu listeden mi açıldı? Arama sonucundan açılan sayfa,
    /// listeden açılmış sayılmaz.
    pub fn is_from(&self, list: &PageId) -> bool {
        let depth = self
            .stack
            .len()
            .saturating_sub(1 + self.above_the_list().count());
        self.list() == list && self.searches.iter().all(|search| search.depth < depth)
    }

    /// Listeyle bulunulan sayfa arasında bekleyen ayarlar, en yakını başta.
    pub fn settings_below(&self) -> impl Iterator<Item = &str> {
        self.above_the_list().filter_map(|page| match page {
            PageId::Setting(id) => Some(id.as_str()),
            _ => None,
        })
    }

    /// Bulunulan sayfanın altındaki, tek bir şeyi anlatan sayfalar.
    fn above_the_list(&self) -> impl Iterator<Item = &PageId> {
        let below = self.stack.iter().rev().skip(1);
        below.take_while(|page| page.is_about_one())
    }

    /// Ana ekrandan buraya kadar açılan sayfalar; yeni açılacak Nova aynı
    /// yerden sürsün diye. Süren ya da biten iş ona geçmez.
    pub fn way_here(&self) -> Vec<&PageId> {
        let pages = self.stack.iter();
        pages.filter(|page| **page != PageId::Work).collect()
    }

    /// Uygulamanın, onayın ve işin sayfalarını kapatır; bir aramadan
    /// açıldılarsa sonuçlara döner.
    pub fn back_to_list(&mut self) {
        self.leave();
        while !self.searching() && self.stack.last().is_some_and(PageId::is_about_one) {
            self.back();
        }
    }

    pub fn searching(&self) -> bool {
        !self.query.trim().is_empty() && !self.current().asks()
    }

    pub fn open(&mut self, page: PageId) {
        if !self.query.trim().is_empty() {
            self.searches.push(Search {
                depth: self.stack.len(),
                query: self.query.clone(),
                group: self.group,
                place: self.results.clone(),
            });
        }
        self.leave();
        self.cursors.remove(&page);
        self.stack.push(page);
    }

    /// Satırları kendiliğinden değişen sayfada seçim ilk satıra döner. O anda
    /// basılan Enter eski satır içindi; yenisini çalıştırmaz.
    pub fn restart(&mut self, page: &PageId, now: Instant) {
        self.cursors.remove(page);
        if self.current() == page {
            self.scroll = 0;
            self.pressed = Some(now);
        }
    }

    /// Bir önceki sayfaya, sonuçtan açıldıysa sonuçlara döner; ana
    /// ekrandaysa `false`.
    pub fn back(&mut self) -> bool {
        self.leave();
        let went = self.stack.pop().is_some();
        let depth = self.stack.len();
        if let Some(search) = self.searches.pop_if(|search| went && search.depth == depth) {
            self.query = search.query;
            self.group = search.group;
            self.results = search.place;
        }
        went
    }

    pub fn home(&mut self) {
        self.leave();
        self.stack.clear();
        self.searches.clear();
    }

    /// Yazılanı değiştirir; seçim ilk satıra döner. Yanlışlıkla yapıştırılan
    /// gizli anahtar tutulmaz.
    pub fn search(&mut self, query: String) {
        if self.current().asks() {
            self.cursors.remove(&self.current().clone());
        }
        self.query = without_secret(&query).into();
        self.show_group(None);
    }

    /// Sonuçları tek türe daraltır ya da hepsine döner.
    pub fn show_group(&mut self, group: Option<Kind>) {
        self.group = group;
        self.results = Cursor::default();
        self.scroll = 0;
        self.scroll_max.set(0);
    }

    /// Sayfadan ayrılırken arama ve kaydırma biter.
    fn leave(&mut self) {
        self.query.clear();
        self.show_group(None);
    }

    /// Seçili satırın sırası.
    pub fn cursor(&self, rows: &[&Row]) -> usize {
        Self::row_at(self.place(), rows)
    }

    /// Altta kalmış bir sayfanın seçili satırı.
    pub fn cursor_on(&self, page: &PageId, rows: &[&Row]) -> usize {
        Self::row_at(self.cursors.get(page), rows)
    }

    /// Bu sayfa en üste gelene kadar geri döner.
    pub fn back_to(&mut self, page: &PageId) {
        while self.has(page) && self.current() != page {
            self.back();
        }
        self.leave();
    }

    fn row_at(place: Option<&Cursor>, rows: &[&Row]) -> usize {
        let Some(place) = place else {
            return rows.iter().position(|row| row.start).unwrap_or(0);
        };
        let same = |row: &&Row| place.action.as_ref() == Some(&row.action);
        if !rows.get(place.index).is_some_and(same) {
            if let Some(moved) = rows.iter().position(same) {
                return moved;
            }
        }
        place.index.min(rows.len().saturating_sub(1))
    }

    pub fn select(&mut self, index: usize, rows: &[&Row]) {
        let place = Cursor {
            index,
            action: rows.get(index).map(|row| row.action.clone()),
        };
        if self.searching() {
            self.results = place;
        } else {
            self.cursors.insert(self.current().clone(), place);
        }
    }

    /// Bir satır gezerken uçtan öbür uca geçer; sayfa sayfa gezerken uçta durur.
    pub fn move_by(&mut self, delta: isize, rows: &[&Row]) {
        let Some(last) = rows.len().checked_sub(1) else {
            return;
        };
        let at = self.cursor(rows);
        let to = match delta {
            1 if at == last => 0,
            -1 if at == 0 => last,
            _ => at.saturating_add_signed(delta).min(last),
        };
        self.select(to, rows);
    }

    fn place(&self) -> Option<&Cursor> {
        if self.searching() {
            Some(&self.results)
        } else {
            self.cursors.get(self.current())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows(pages: &[PageId]) -> Vec<Row> {
        pages
            .iter()
            .map(|page| Row::new("satır", Action::Open(page.clone())))
            .collect()
    }

    fn refs(rows: &[Row]) -> Vec<&Row> {
        rows.iter().collect()
    }

    fn three() -> Vec<Row> {
        rows(&[PageId::Apps, PageId::Store, PageId::Commands])
    }

    #[test]
    fn it_starts_at_home_and_comes_back_there() {
        let mut nav = Nav::default();
        assert_eq!(nav.current(), &PageId::Home);
        assert_eq!(nav.previous(), None);
        nav.open(PageId::Store);
        nav.open(PageId::System);
        assert_eq!(nav.current(), &PageId::System);
        assert_eq!(nav.previous(), Some(&PageId::Store));
        assert!(nav.back());
        assert_eq!(nav.current(), &PageId::Store);
        assert_eq!(nav.previous(), Some(&PageId::Home));
        nav.open(PageId::Help);
        nav.home();
        assert_eq!(nav.current(), &PageId::Home);
        assert!(!nav.back());
    }

    #[test]
    fn arrows_wrap_and_pages_stop_at_the_ends() {
        let list = three();
        let rows = refs(&list);
        let mut nav = Nav::default();
        nav.move_by(-1, &rows);
        assert_eq!(nav.cursor(&rows), 2);
        nav.move_by(1, &rows);
        assert_eq!(nav.cursor(&rows), 0);
        nav.move_by(10, &rows);
        assert_eq!(nav.cursor(&rows), 2);
        nav.move_by(-10, &rows);
        assert_eq!(nav.cursor(&rows), 0);
    }

    #[test]
    fn an_empty_page_has_no_selection_to_move() {
        let mut nav = Nav::default();
        nav.move_by(1, &[]);
        nav.move_by(-10, &[]);
        assert_eq!(nav.cursor(&[]), 0);
    }

    #[test]
    fn each_page_remembers_its_row_until_it_is_opened_again() {
        let list = three();
        let rows = refs(&list);
        let mut nav = Nav::default();
        nav.select(1, &rows);
        nav.open(PageId::Store);
        assert_eq!(nav.cursor(&rows), 0);
        nav.select(2, &rows);
        nav.back();
        assert_eq!(nav.cursor(&rows), 1);
        nav.open(PageId::Store);
        assert_eq!(nav.cursor(&rows), 0, "yeniden açılan sayfa başından başlar");
    }

    #[test]
    fn the_selection_follows_its_row_when_the_order_changes() {
        let before = rows(&[PageId::Apps, PageId::Store, PageId::Commands]);
        let after = rows(&[PageId::Commands, PageId::Apps, PageId::Store]);
        let mut nav = Nav::default();
        nav.select(2, &refs(&before));
        assert_eq!(nav.cursor(&refs(&after)), 0);
        // Satır kaybolduysa yerinde kalır, liste kısaldıysa sona gelir.
        let gone = rows(&[PageId::Apps]);
        assert_eq!(nav.cursor(&refs(&gone)), 0);
    }

    #[test]
    fn an_untouched_page_starts_at_its_start_row() {
        let mut list = three();
        list[1].start = true;
        let rows = refs(&list);
        let mut nav = Nav::default();
        assert_eq!(nav.cursor(&rows), 1);
        nav.move_by(1, &rows);
        assert_eq!(nav.cursor(&rows), 2, "oradan gezilir");
        nav.restart(&PageId::Home, Instant::now());
        assert_eq!(nav.cursor(&rows), 1);
        nav.search("ağ".into());
        assert_eq!(nav.cursor(&rows), 0, "aramada en iyi sonuç seçilidir");
    }

    #[test]
    fn a_page_knows_the_list_it_was_opened_from() {
        let lists = |nav: &Nav| [PageId::Home, PageId::Store].map(|list| nav.is_from(&list));
        let app = || PageId::App("htop".into());
        let mut nav = Nav::default();
        nav.open(app());
        nav.open(PageId::Work);
        assert_eq!(lists(&nav), [true, false]);
        nav.home();
        nav.open(PageId::Store);
        nav.open(app());
        assert_eq!(lists(&nav), [false, true]);
        // Sonuçlardan açılan, listeden açılmış sayılmaz.
        nav.back();
        nav.search("htop".into());
        nav.open(app());
        nav.open(PageId::Work);
        assert_eq!(lists(&nav), [false, false]);
        // Listenin kendisi aramayla bulunmuş olabilir.
        nav.home();
        nav.search("mağaza".into());
        nav.open(PageId::Store);
        nav.open(app());
        assert_eq!(lists(&nav), [false, true]);
    }

    #[test]
    fn the_settings_waiting_below_are_known() {
        let setting = |id: &str| PageId::Setting(id.into());
        let mut nav = Nav::default();
        for page in [
            setting("firewall"),
            PageId::Setup,
            setting("ssh-key"),
            setting("ssh-server"),
            PageId::Work,
        ] {
            nav.open(page);
        }
        let below: Vec<&str> = nav.settings_below().collect();
        assert_eq!(below, ["ssh-server", "ssh-key"], "listenin altına inilmez");
    }

    #[test]
    fn searching_has_its_own_selection() {
        let list = three();
        let rows = refs(&list);
        let mut nav = Nav::default();
        nav.select(1, &rows);
        nav.query = "ağ".into();
        assert!(nav.searching());
        assert_eq!(nav.cursor(&rows), 0);
        nav.select(2, &rows);
        nav.query.clear();
        assert!(!nav.searching());
        assert_eq!(nav.cursor(&rows), 1);
        nav.query = "   ".into();
        assert!(!nav.searching(), "yalnızca boşluk arama sayılmaz");
    }

    #[test]
    fn going_back_from_a_result_returns_to_the_results() {
        let list = three();
        let rows = refs(&list);
        let mut nav = Nav::default();
        nav.open(PageId::Store);
        nav.search("disk".into());
        nav.show_group(Some(Kind::App));
        nav.select(2, &rows);
        nav.open(PageId::App("duf".into()));
        assert!(!nav.searching());
        nav.open(PageId::Work);
        assert!(nav.back());
        assert_eq!(nav.current(), &PageId::App("duf".into()));
        assert!(!nav.searching());

        assert!(nav.back());
        assert_eq!(nav.current(), &PageId::Store);
        assert_eq!((nav.query.as_str(), nav.group), ("disk", Some(Kind::App)));
        assert_eq!(nav.cursor(&rows), 2);
        nav.search(String::new());
        assert!(nav.back());
        assert!(!nav.searching(), "bir kez geri gelir");
    }

    #[test]
    fn the_list_of_a_finished_job_can_be_the_results() {
        let mut nav = Nav::default();
        nav.search("htop".into());
        nav.open(PageId::App("htop".into()));
        nav.open(PageId::Work);
        nav.back_to_list();
        assert_eq!(nav.current(), &PageId::Home);
        assert_eq!(nav.query, "htop");
        // Ana ekrana dönmek aramayı da bitirir.
        nav.open(PageId::App("htop".into()));
        nav.home();
        nav.open(PageId::Store);
        nav.back();
        assert_eq!(nav.query, "");
    }

    #[test]
    fn opening_a_page_ends_the_search_and_the_scrolling() {
        let mut nav = Nav {
            query: "disk".into(),
            group: Some(Kind::Command),
            scroll: 7,
            ..Nav::default()
        };
        nav.open(PageId::Store);
        assert_eq!(nav.query, "");
        assert_eq!(nav.group, None);
        assert_eq!(nav.scroll, 0);
    }
}
