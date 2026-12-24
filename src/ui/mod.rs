//! Kullanıcı arayüzü modülü.
//! Ratatui tabanlı terminal arayüzünün çizim işlevlerini içerir.
//!
//! Düzen terminal boyutuna göre üç kademede uyarlanır:
//! - **Geniş (≥ 70 sütun):** kategori paneli solda, araç listesi ortada.
//!   Yeterince genişken (`≥ TOOL_DETAIL_SIDE_MIN_WIDTH`) Detay sağda —
//!   Mağaza yan-detay düzeniyle aynı. AI aracı Enter ile Mağaza onay
//!   modalı boyutunda ortalanmış **aksiyon popup** açar (alt şerit yok).
//! - **Orta (45–69 sütun):** tek sütun; kategori başlık satırında gösterilir,
//!   araç listesi ve alt detay alanı görünür; AI aksiyonları yine modal.
//! - **Dar (< 45 sütun):** yalnızca araç listesi; detay ve büyük yardım
//!   paneli gizlenir, tek satırlık kısa yardım gösterilir.
//!
//! Hiçbir metin bayt indeksiyle kesilmez; `truncate` karakter sayarak çalıştığı
//! için Türkçe karakterlerde panik oluşmaz.

pub mod glyphs;
pub mod guide_detail;
pub mod modal;
pub mod pages;
pub mod quick_reference;
pub mod syntax;
pub mod theme;

pub use syntax::{
    highlight_command_line, highlight_output_line, highlight_prompt_line, highlight_shell,
    highlight_shell_prefixed, highlight_tip_text,
};
pub use theme::{heading_caps, ThemePalette, UiTheme};

use crate::app::{App, PanelFocus, SettingsPicker, Tab};
use crate::catalog::CATEGORIES;
use crate::commands::CommandsBrowseMode;
use crate::detection::InstalledStatus;
use crate::i18n::Msg;
use crate::store::STORE_CATEGORIES;
use ratatui::layout::{Alignment, Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Clear, List, ListItem, ListState, Paragraph, Wrap};
use ratatui::Frame;

/// Uygulamanın etkin tema paleti.
fn palette(app: &App) -> ThemePalette {
    app.ui_theme().palette()
}

/// Bu genişliğin altında iki panel yan yana sığmaz.
pub const WIDE_MIN_WIDTH: u16 = 70;
/// Bu genişliğin altında detay alanı gizlenir.
pub const MEDIUM_MIN_WIDTH: u16 = 45;
/// Bu yüksekliğin altında yardım paneli tek satıra iner.
pub const TALL_MIN_HEIGHT: u16 = 14;
/// Bu genişliğin altında uzun yardım ipuçları sığmaz.
const TIGHT_HINT_WIDTH: u16 = 52;
/// Yardım açıkken araç listesine bırakılan en az satır.
pub const CONTENT_MIN_HEIGHT: u16 = 5;
/// Yardım panelinin tam tuş tablosu için ayırabileceği en fazla satır.
pub const HELP_HELP_MAX_HEIGHT: u16 = 10;
/// Sol sekme listesi varsayılan genişliği (Mağaza / Komut Rehberi).
///
/// Odaklı panelde `-` / `+` ile ekran başına ayarlanır (`prefs.pane_sizes`).
pub const CATEGORY_PANEL_WIDTH: u16 = 26;
/// Sekme / sol sütun alt sınırı.
pub const TABS_PANEL_WIDTH_MIN: u16 = 16;
/// Sekme / sol sütun üst sınırı.
pub const TABS_PANEL_WIDTH_MAX: u16 = 48;
/// İkincil sütun varsayılanı (Mağaza kategorileri, Komut kaynak/banka,
/// Ayarlar ayar paneli). Kurulu / Ayarlar sol sütunu `tabs` alanındadır.
pub const SECONDARY_PANEL_WIDTH_DEFAULT: u16 = 28;
/// İkincil sütun alt sınırı.
pub const SECONDARY_PANEL_WIDTH_MIN: u16 = 16;
/// İkincil sütun üst sınırı.
pub const SECONDARY_PANEL_WIDTH_MAX: u16 = 48;
/// Geriye dönük ad: ikincil sütun varsayılanı (`SECONDARY_PANEL_WIDTH_DEFAULT`).
pub const STORE_CATEGORY_PANEL_WIDTH: u16 = SECONDARY_PANEL_WIDTH_DEFAULT;
/// Liste sütunu tercih edilen genişlik (yan detaylı düzenler).
/// Odaklı listede `-` / `+`; fazla genişlik detaya gidebilir.
pub const LIST_PANEL_WIDTH_DEFAULT: u16 = 32;
/// Liste sütunu üst sınırı (tercih).
pub const LIST_PANEL_WIDTH_MAX: u16 = 64;
/// Mağaza sağ detay panelinin en az / varsayılan genişliği (geniş terminalde).
pub const STORE_DETAIL_PANEL_WIDTH: u16 = 72;
/// Liste tercih genişliğine ulaşsın diye yan detayın inebileceği en dar değer.
pub const DETAIL_PANEL_SOFT_MIN: u16 = 48;
/// Yan detay genişliği üst sınırı.
pub const DETAIL_PANEL_WIDTH_MAX: u16 = 120;
/// Uygulama / araç listesinin dört sütunlu düzende bırakacağı en az genişlik.
pub const LIST_PANEL_MIN_WIDTH: u16 = 14;
/// Liste sütunu alt sınırı (= [`LIST_PANEL_MIN_WIDTH`]).
pub const LIST_PANEL_WIDTH_MIN: u16 = LIST_PANEL_MIN_WIDTH;
/// Tek ikincil sütunlu yan-detay düzeni (Mağaza / yerel Komut) için en az
/// genişlik — varsayılan ikincil genişlikle.
pub const STORE_DETAIL_SIDE_MIN_WIDTH: u16 = CATEGORY_PANEL_WIDTH
    + SECONDARY_PANEL_WIDTH_DEFAULT
    + LIST_PANEL_MIN_WIDTH
    + STORE_DETAIL_PANEL_WIDTH;
/// Araç detay panelinin satır sayısı (üst kenarlık dâhil; varsayılan).
pub const DETAIL_ROWS: u16 = 10;
/// Alt detay şeridi minimum yüksekliği.
pub const DETAIL_HEIGHT_MIN: u16 = 4;
/// Alt detay şeridi maksimum yüksekliği.
pub const DETAIL_HEIGHT_MAX: u16 = 24;
/// AI aksiyon paneli kenarlık satırları (üst+alt Borders::ALL).
pub const ACTIONS_PANEL_BORDER_ROWS: u16 = 2;
/// Geriye dönük ad: varsayılan 3 satırlık aksiyon paneli (1 seçenek + kenarlık).
pub const ACTIONS_STRIP_ROWS: u16 = ACTIONS_PANEL_BORDER_ROWS + 1;
/// AI aksiyon paneli maksimum yüksekliği.
pub const ACTIONS_HEIGHT_MAX: u16 = 16;
/// Araç detay paneli genişliği (mağaza detayıyla aynı).
pub const TOOL_DETAIL_PANEL_WIDTH: u16 = 72;
/// Kurulu araçlar: sekme | liste | yan detay için en az genişlik
/// (sol sütun varsayılanı + `LIST_MIN` + `TOOL_DETAIL`).
pub const TOOL_DETAIL_SIDE_MIN_WIDTH: u16 =
    SECONDARY_PANEL_WIDTH_DEFAULT + LIST_PANEL_MIN_WIDTH + TOOL_DETAIL_PANEL_WIDTH;
/// Mağaza detay panelinin satır sayısı (üst kenarlık dâhil; dar/orta düzen).
///
/// Geniş terminalde detay sağ panele taşınır; bu yükseklik yalnızca
/// dar/orta düzende alt şerit için kullanılır.
pub const STORE_DETAIL_ROWS: u16 = 16;
/// Hızlı referans kart şeridi — SÖZDİZİMİ + SEÇENEKLER + ilk ÖRNEK sığsın.
pub const QUICK_CARD_DETAIL_ROWS: u16 = 22;
/// Dar Mağaza üst kategori paneli varsayılan / min / max yüksekliği.
pub const STORE_CAT_HEIGHT_DEFAULT: u16 = 8;
/// Dar Mağaza kategori paneli alt sınırı.
pub const STORE_CAT_HEIGHT_MIN: u16 = 3;
/// Dar Mağaza kategori paneli üst sınırı.
pub const STORE_CAT_HEIGHT_MAX: u16 = 20;

/// Tek ekranın çözülmüş sütun / yükseklik tercihleri.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PaneWidths {
    /// Sol sekme / kategori sütunu.
    pub tabs: u16,
    /// İkincil sütun (Mağaza kategori / Komut kaynak…).
    pub secondary: u16,
    /// Liste sütunu tercihi.
    pub list: u16,
    /// Yan detay tercih genişliği.
    pub detail_width: u16,
    /// Alt detay şeridi yüksekliği.
    pub detail_height: u16,
    /// AI aksiyon paneli tercih yüksekliği (`None` çözümde 0 = içerik kadar).
    pub actions_height: u16,
    /// Dar Mağaza üst kategori yüksekliği.
    pub secondary_height: u16,
    /// Liste genişliğini kullanıcı ayarlamadı mı? (`true` = boş alan listeye
    /// verilebilir; `-` / `=` ile ayarlanınca tercih aynen korunur.)
    pub list_auto: bool,
}

impl Default for PaneWidths {
    fn default() -> Self {
        // Kurulu varsayılanı: sol sütun ikincil genişlikte.
        // Mağaza/Komut `for_screen` ile `tabs = CATEGORY_PANEL_WIDTH` alır.
        Self {
            tabs: SECONDARY_PANEL_WIDTH_DEFAULT,
            secondary: SECONDARY_PANEL_WIDTH_DEFAULT,
            list: LIST_PANEL_WIDTH_DEFAULT,
            detail_width: STORE_DETAIL_PANEL_WIDTH,
            detail_height: DETAIL_ROWS,
            actions_height: 0,
            secondary_height: STORE_CAT_HEIGHT_DEFAULT,
            list_auto: true,
        }
    }
}

impl PaneWidths {
    /// Eski paylaşımlı tercihler (yalnızca geriye dönük testler).
    pub fn from_prefs(prefs: &crate::config::state::Prefs) -> Self {
        Self::for_screen(crate::config::state::UiScreen::Tools, prefs)
    }

    /// Ekrana özel boyutlar; eski global alanlar yalnızca o ekranda yedek.
    pub fn for_screen(
        screen: crate::config::state::UiScreen,
        prefs: &crate::config::state::Prefs,
    ) -> Self {
        use crate::config::state::UiScreen;
        let s = prefs.pane_sizes.get(screen);
        let legacy_sec = prefs.pane_secondary_width;
        let legacy_list = prefs.pane_list_width;
        let default_tabs = match screen {
            UiScreen::Tools | UiScreen::Settings => SECONDARY_PANEL_WIDTH_DEFAULT,
            UiScreen::Store | UiScreen::Commands => CATEGORY_PANEL_WIDTH,
        };
        let default_detail_h = match screen {
            UiScreen::Store | UiScreen::Commands => STORE_DETAIL_ROWS,
            _ => DETAIL_ROWS,
        };
        let default_detail_w = match screen {
            UiScreen::Tools => TOOL_DETAIL_PANEL_WIDTH,
            _ => STORE_DETAIL_PANEL_WIDTH,
        };
        // Kurulu / Ayarlar sol sütunu eskiden `pane_secondary_width` idi.
        let tabs_raw = s.tabs.or(match screen {
            UiScreen::Tools | UiScreen::Settings => legacy_sec,
            UiScreen::Store | UiScreen::Commands => None,
        });
        let secondary_raw = s.secondary.or(match screen {
            UiScreen::Store | UiScreen::Commands => legacy_sec,
            UiScreen::Tools | UiScreen::Settings => None,
        });
        Self {
            tabs: clamp_tabs_width(tabs_raw.unwrap_or(default_tabs)),
            secondary: clamp_secondary_width(
                secondary_raw.unwrap_or(SECONDARY_PANEL_WIDTH_DEFAULT),
            ),
            list: clamp_list_width(s.list.or(legacy_list).unwrap_or(LIST_PANEL_WIDTH_DEFAULT)),
            detail_width: clamp_detail_width(s.detail_width.unwrap_or(default_detail_w)),
            detail_height: clamp_detail_height(s.detail_height.unwrap_or(default_detail_h)),
            actions_height: s.actions_height.unwrap_or(0),
            secondary_height: clamp_secondary_height(
                s.secondary_height.unwrap_or(STORE_CAT_HEIGHT_DEFAULT),
            ),
            list_auto: s.list.or(legacy_list).is_none(),
        }
    }
}

/// Sekme / sol sütun genişliğini min/max aralığına kırpar.
pub fn clamp_tabs_width(w: u16) -> u16 {
    w.clamp(TABS_PANEL_WIDTH_MIN, TABS_PANEL_WIDTH_MAX)
}

/// İkincil sütun genişliğini min/max aralığına kırpar.
pub fn clamp_secondary_width(w: u16) -> u16 {
    w.clamp(SECONDARY_PANEL_WIDTH_MIN, SECONDARY_PANEL_WIDTH_MAX)
}

/// Liste sütunu tercih genişliğini min/max aralığına kırpar.
pub fn clamp_list_width(w: u16) -> u16 {
    w.clamp(LIST_PANEL_WIDTH_MIN, LIST_PANEL_WIDTH_MAX)
}

/// Yan detay genişliğini min/max aralığına kırpar.
pub fn clamp_detail_width(w: u16) -> u16 {
    w.clamp(
        STORE_DETAIL_PANEL_WIDTH.min(TOOL_DETAIL_PANEL_WIDTH),
        DETAIL_PANEL_WIDTH_MAX,
    )
    .max(LIST_PANEL_MIN_WIDTH)
}

/// Alt detay yüksekliğini min/max aralığına kırpar.
pub fn clamp_detail_height(h: u16) -> u16 {
    h.clamp(DETAIL_HEIGHT_MIN, DETAIL_HEIGHT_MAX)
}

/// Hızlı referans kart şeridi yüksekliği — örnek satırı kırpılmasın.
fn quick_card_detail_height(preferred: u16, terminal_h: u16, actions_h: u16) -> u16 {
    let avail = terminal_h.saturating_sub(CONTENT_MIN_HEIGHT + 3 + actions_h);
    preferred
        .clamp(QUICK_CARD_DETAIL_ROWS, DETAIL_HEIGHT_MAX)
        .min(avail)
        .max(DETAIL_HEIGHT_MIN.min(avail))
}

/// Dar Mağaza kategori yüksekliğini kırpar.
pub fn clamp_secondary_height(h: u16) -> u16 {
    h.clamp(STORE_CAT_HEIGHT_MIN, STORE_CAT_HEIGHT_MAX)
}

/// Yan detay düzeninin açılabileceği en az terminal genişliği.
///
/// `tabs`: sol sekme sütunu. `secondary_cols`: Mağaza / yerel Komut = 1;
/// banka Komut Rehberi = 2 (kaynak + banka kategori).
pub fn detail_side_min_width(tabs: u16, secondary: u16, secondary_cols: u16) -> u16 {
    tabs.saturating_add(secondary.saturating_mul(secondary_cols.max(1)))
        .saturating_add(LIST_PANEL_MIN_WIDTH)
        .saturating_add(STORE_DETAIL_PANEL_WIDTH)
}

/// Komut Rehberi listesinin yan detayla birlikteyken en az genişliği
/// (ad + kısa açıklama okunabilsin).
pub const COMMANDS_LIST_MIN: u16 = 38;

/// Geniş Komut Rehberi sütunları: [grup] | liste | [yan detay].
///
/// Sol “Kategoriler” ve “Gezinme” sütunları yoktur: rotalar başlığın altındaki
/// tek satırda durur. Çizim, fare eşlemesi ve odak aynı hesabı kullanır.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CommandsCols {
    /// Grup sütunu genişliği (gruplu rotalarda; yoksa 0).
    pub group_w: u16,
    /// Liste sütunu genişliği.
    pub list_w: u16,
    /// Detay sağda mı? (değilse alt şerit).
    pub detail_side: bool,
}

/// Geniş Komut Rehberi sütun hesabı (`width` = içerik genişliği).
pub fn commands_wide_cols(
    width: u16,
    panes: &PaneWidths,
    grouped: bool,
    quick: bool,
) -> CommandsCols {
    if quick {
        return CommandsCols {
            group_w: 0,
            list_w: width,
            detail_side: false,
        };
    }
    let group_w = if grouped {
        panes.secondary.min(width / 3)
    } else {
        0
    };
    let after = width.saturating_sub(group_w);
    let detail_side = width >= WIDE_MIN_WIDTH && after >= COMMANDS_LIST_MIN + DETAIL_PANEL_SOFT_MIN;
    let list_w = if detail_side {
        clamp_list_width(panes.list)
            .max(COMMANDS_LIST_MIN)
            .min(after.saturating_sub(DETAIL_PANEL_SOFT_MIN))
    } else {
        after
    };
    CommandsCols {
        group_w,
        list_w,
        detail_side,
    }
}

/// Liste + detaya kalan alandan etkin liste genişliğini seçer.
///
/// Tercih edilen liste genişliği kullanılır; detay için en az
/// [`STORE_DETAIL_PANEL_WIDTH`] bırakılır.
pub fn fit_list_width(available_for_list_and_detail: u16, list_pref: u16) -> u16 {
    // Detay [`DETAIL_PANEL_SOFT_MIN`] sütuna kadar daralabilir; böylece liste
    // adları kesmeden gösterir (tercih edilen liste genişliği korunur).
    let max_list = available_for_list_and_detail.saturating_sub(DETAIL_PANEL_SOFT_MIN);
    if max_list == 0 {
        return LIST_PANEL_MIN_WIDTH;
    }
    clamp_list_width(list_pref)
        .min(max_list)
        .max(LIST_PANEL_MIN_WIDTH.min(max_list))
}

/// Mağaza yan-detay düzeninde detayın kısa kart için yeterli genişliği.
///
/// Kısa kart (ad, durum, Kur/Kaynak, kaynak bağlantısı) ~56 sütuna sığar;
/// bundan fazlası boş kalır. `i` ayrıntıları uzun satırları sarar.
pub const STORE_DETAIL_COMPACT_WIDTH: u16 = 60;

/// Mağaza yan-detay düzeninde uygulama listesi genişliği.
///
/// Tercih genişliğinden başlar; liste genişliği elle ayarlanmadıysa detayın
/// [`STORE_DETAIL_COMPACT_WIDTH`] üstündeki boş alanı listeye verilir
/// (en çok [`LIST_PANEL_WIDTH_MAX`]): açıklamalar kesilmeden okunur.
pub fn store_list_width(after_fixed: u16, panes: &PaneWidths) -> u16 {
    let base = fit_list_width(after_fixed, panes.list);
    if !panes.list_auto {
        return base;
    }
    let detail_target = STORE_DETAIL_COMPACT_WIDTH.min(panes.detail_width);
    let spare = after_fixed
        .saturating_sub(base)
        .saturating_sub(detail_target);
    base.saturating_add(spare)
        .min(LIST_PANEL_WIDTH_MAX.max(base))
}

/// Yan detay yokken liste sütunu genişliği (`-` / `=` görünür etki).
///
/// Kalan alan `Min(0)` boşluğa gider; tercihin altında/üstünde kırpılır.
pub fn fit_list_width_alone(available: u16, list_pref: u16) -> u16 {
    if available == 0 {
        return 0;
    }
    clamp_list_width(list_pref)
        .min(available)
        .max(LIST_PANEL_MIN_WIDTH.min(available))
}

/// AI aksiyon paneli yüksekliği (kenarlık + seçenek satırları).
pub fn actions_panel_rows(action_count: usize) -> u16 {
    if action_count == 0 {
        0
    } else {
        ACTIONS_PANEL_BORDER_ROWS.saturating_add(action_count as u16)
    }
}

/// Liste panellerindeki `Borders::ALL` üst/alt kenarlık kalınlığı (satır).
pub const LIST_BORDER: u16 = 1;

/// Fare tıklama testi için hesaplanan düzen alanları. `ui::draw` ile aynı
/// eşikleri kullandığı iki kod yolu senkron kalır.
#[derive(Debug, Clone, Copy, Default)]
pub struct ClickAreas {
    /// İçerik alanının ilk satırı (başlık + arama satırından sonra).
    pub content_top: u16,
    /// İçerik alanının yüksekliği (satır).
    pub content_height: u16,
    /// Geniş mod (iki panel) mı?
    pub wide: bool,
    /// Kategori panelinin bitiş sütunu (hariç); dar modda tüm genişlik.
    pub category_end_x: u16,
    /// Paylaşılan ikincil sütun genişliği (Mağaza kategori / Komut kaynak…).
    pub secondary_width: u16,
    /// Liste sütunu etkin/tercih genişliği (yan detay hesaplarında).
    pub list_width: u16,
    /// Mağaza kategori panelinin bitiş sütunu (hariç). Yalnızca mağaza
    /// sekmesinde ve geniş modda anlamlıdır.
    pub store_category_end_x: u16,
    /// Mağaza uygulama listesinin bitiş sütunu (hariç). Sağ detay paneli
    /// açıkken uygulamalar bu sütuna kadar uzar; aksi hâlde ekran sonudur.
    pub store_apps_end_x: u16,
    /// Araç listesinin bitiş sütunu (hariç). AI detay sağdayken liste bu
    /// sütuna kadar uzar; aksi hâlde ekran sonudur.
    pub tools_end_x: u16,
    /// Mağaza kategori panelinin bittiği satır (hariç). Yalnızca mağaza
    /// sekmesinde ve dar modda anlamlıdır (kategoriler üstte).
    pub store_category_end_y: u16,
    /// Geniş mağazada detay sağda mı? (değilse alt şeritte veya gizli).
    pub store_detail_side: bool,
    /// Geniş Komut Rehberi'nde detay sağda mı?
    pub commands_detail_side: bool,
    /// Komut listesinin bitiş sütunu (hariç); yan detay açıkken daralır.
    pub commands_list_end_x: u16,
    /// Geniş Komut Rehberi grup sütunu genişliği (gruplu rota değilse 0).
    pub commands_group_w: u16,
    /// Geniş Kurulu sekmesinde detay sağda mı? (Mağaza yan-detay düzeni).
    pub tool_detail_side: bool,
    /// AI aksiyon şeridinin üst satırı (yoksa `u16::MAX`).
    pub actions_top: u16,
    /// AI aksiyon şeridi yüksekliği (yoksa 0).
    pub actions_height: u16,
    /// Hızlı referans tablosunun ilk satırı (fare eşlemesi).
    pub commands_quick_top: u16,
    /// Hızlı referans tablosunun yüksekliği (fare eşlemesi).
    pub commands_quick_height: u16,
}

/// Kurulu araçlarda Mağaza ile aynı yan-detay düzeni açılsın mı?
///
/// Geniş terminalde detay sağ sütunda; eşik canlı sol sütun (`tabs`)
/// genişliğine bağlıdır. AI aksiyonları Enter ile modal popup'ta.
/// Dar/orta düzende detay alt şeritte kalır.
pub fn tool_detail_side_layout(wide: bool, width: u16, tabs: u16) -> bool {
    wide && width
        >= tabs
            .saturating_add(LIST_PANEL_MIN_WIDTH)
            .saturating_add(TOOL_DETAIL_PANEL_WIDTH)
}

/// Kurulu araç listesinde görünen satır (yalnızca araç; aksiyonlar şeritte).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolListHit {
    /// `filtered_tools` indeksi.
    Tool(usize),
}

/// Araç listesi görsel satırları (aksiyonlar artık şeritte; iç içe yok).
pub fn tool_list_hits(app: &App) -> Vec<ToolListHit> {
    (0..app.filtered_tools().len())
        .map(ToolListHit::Tool)
        .collect()
}

/// Odak ve seçime göre vurgulanacak görsel satır indeksi.
pub fn tool_list_selected_visual(app: &App) -> Option<usize> {
    let hits = tool_list_hits(app);
    if hits.is_empty() {
        return None;
    }
    Some(app.tool_index.min(hits.len() - 1))
}

/// Dikey aksiyon panelinde `y` satırına denk gelen aksiyon indeksi.
pub fn action_index_at_y(app: &App, y: u16, panel: Rect) -> Option<usize> {
    let entry = app.selected_tool()?;
    if !entry.has_actions() || panel.height == 0 {
        return None;
    }
    list_index_at_y(
        y,
        panel.y,
        panel.height,
        app.tool_action_index,
        entry.actions.len(),
    )
}

/// `click_areas_ex` girdi parametreleri (clippy `too_many_arguments` kaçınır).
#[derive(Debug, Clone, Copy)]
pub struct ClickAreasInput {
    /// Terminal boyutu `(genişlik, yükseklik)`.
    pub size: (u16, u16),
    /// Yardım paneli açık mı?
    pub show_help: bool,
    /// Mağaza sekmesi mi?
    pub store_tab: bool,
    /// Komut Rehberi sekmesi mi?
    pub commands_tab: bool,
    /// Kurulu yan-detay düzeni (geniş terminal).
    pub tool_detail_side: bool,
    /// Seçili AI aracının aksiyon sayısı (0 = panel yok).
    pub actions_count: usize,
    /// Çözülmüş sütun genişlikleri.
    pub panes: PaneWidths,
    /// Yan-detay eşiği için ikincil sütun sayısı (Mağaza/yerel=1, banka=2).
    pub secondary_cols: u16,
    /// Komut Rehberi hızlı referans modunda mı? (yan detay açılmaz).
    pub commands_quick: bool,
    /// Hızlı referans kart şeridi açık mı?
    pub commands_quick_card: bool,
    /// Komut Rehberi rotası grup sütunu kullanıyor mu?
    pub commands_grouped: bool,
}

/// Terminal boyutuna göre fare tıklama alanlarını hesaplar.
pub fn click_areas(
    size: (u16, u16),
    show_help: bool,
    store_tab: bool,
    tool_detail_side: bool,
) -> ClickAreas {
    click_areas_ex(ClickAreasInput {
        size,
        show_help,
        store_tab,
        commands_tab: false,
        tool_detail_side,
        actions_count: 0,
        panes: PaneWidths::default(),
        secondary_cols: 1,
        commands_quick: false,
        commands_quick_card: false,
        commands_grouped: false,
    })
}

/// Genişletilmiş tıklama alanı hesabı (Mağaza / Komut / AI panel / sütun prefs).
pub fn click_areas_ex(input: ClickAreasInput) -> ClickAreas {
    let ClickAreasInput {
        size,
        show_help,
        store_tab,
        commands_tab,
        tool_detail_side,
        actions_count,
        panes,
        secondary_cols,
        commands_quick,
        commands_quick_card,
        commands_grouped,
    } = input;
    let (w, h) = size;
    let wide = w >= WIDE_MIN_WIDTH;
    let secondary_cols = secondary_cols.max(1);
    let store_detail_side =
        store_tab && wide && w >= detail_side_min_width(panes.tabs, panes.secondary, 1);
    // secondary_cols==2 ⇒ Mod+Grup; yan detay max-3 kuralını bozar.
    // Hızlı referansta yan detay hiç açılmaz (tablo birincil görünüm).
    let _ = secondary_cols;
    let cmd_cols = commands_wide_cols(w, &panes, commands_grouped, commands_quick);
    let commands_detail_side = commands_tab && wide && cmd_cols.detail_side;
    let show_detail = w >= MEDIUM_MIN_WIDTH && h >= 10;
    let tall = h >= TALL_MIN_HEIGHT;
    // AI aksiyonları modal popup; alt panel yüksekliği her zaman 0.
    let _ = (actions_count, panes.actions_height);
    let actions_h = 0u16;
    // Geniş mağaza / Komut Rehberi: detay sağ panel; araçta alt şerit.
    let detail_h = if show_detail {
        if store_tab {
            if store_detail_side {
                0
            } else {
                panes
                    .detail_height
                    .min(h.saturating_sub(CONTENT_MIN_HEIGHT + 3 + actions_h))
            }
        } else if commands_tab {
            if commands_detail_side {
                0
            } else if commands_quick && !commands_quick_card {
                // Kart kapalı: tablo tüm alanı kaplar.
                0
            } else if commands_quick_card {
                quick_card_detail_height(panes.detail_height, h, actions_h)
            } else {
                panes
                    .detail_height
                    .min(h.saturating_sub(CONTENT_MIN_HEIGHT + 3 + actions_h))
            }
        } else if tool_detail_side {
            0
        } else {
            panes.detail_height
        }
    } else {
        0
    };
    let help_height = if show_help {
        let reserved = 1 + 1 + CONTENT_MIN_HEIGHT + if show_detail { 2 } else { 0 } + 1;
        let reserved = if store_tab || commands_tab || tool_detail_side || actions_h > 0 {
            1 + 1 + CONTENT_MIN_HEIGHT + actions_h + detail_h + 1
        } else {
            reserved
        };
        h.saturating_sub(reserved).clamp(1, HELP_HELP_MAX_HEIGHT)
    } else if tall {
        3
    } else {
        1
    };
    let content_top = 2; // başlık(1) + arama(1)
    let content_bottom = h.saturating_sub(actions_h + detail_h + 1 + help_height);
    let content_height = content_bottom.saturating_sub(content_top);
    let actions_top = if actions_h > 0 {
        content_top.saturating_add(content_height)
    } else {
        u16::MAX
    };
    // Tüm sekmelerde sol sütun `panes.tabs` (ekran başına kalıcı).
    let tabs_w = panes.tabs;
    // Komut Rehberi'nde sol kategori sütunu yok.
    let category_end_x = if commands_tab && wide {
        0
    } else if wide {
        tabs_w
    } else {
        w
    };
    let store_category_end_x = tabs_w.saturating_add(panes.secondary);
    let store_list_w = if store_detail_side {
        store_list_width(
            w.saturating_sub(tabs_w).saturating_sub(panes.secondary),
            &panes,
        )
    } else {
        panes.list
    };
    let store_apps_end_x = if store_detail_side {
        store_category_end_x.saturating_add(store_list_w)
    } else {
        w
    };
    let commands_list_w = cmd_cols.list_w;
    let commands_list_end_x = if commands_detail_side {
        cmd_cols.group_w.saturating_add(cmd_cols.list_w)
    } else {
        w
    };
    // Kurulu sol sütun `panes.tabs`; liste tercihi yan detayda Length.
    let tools_list_w = if tool_detail_side {
        fit_list_width(w.saturating_sub(tabs_w), panes.list)
    } else if wide && !store_tab && !commands_tab {
        fit_list_width_alone(w.saturating_sub(tabs_w), panes.list)
    } else {
        panes.list
    };
    let tools_end_x = if tool_detail_side || (wide && !store_tab && !commands_tab) {
        tabs_w.saturating_add(tools_list_w)
    } else {
        w
    };
    // Dar modda mağaza kategorileri içerik alanının üstünde durur (+2 kenarlık).
    // `draw_store_content` ile aynı: uygulama listesine en az 3 satır bırak.
    let store_category_rows = panes
        .secondary_height
        .min(content_height.saturating_sub(3))
        .max(STORE_CAT_HEIGHT_MIN);
    // Hızlı referans tablosunun ekran yerleşimi — çizimle aynı hesap.
    let quick_layout = quick_reference::table_layout(content_top, content_height, &panes, wide);
    ClickAreas {
        content_top,
        content_height,
        wide,
        category_end_x,
        secondary_width: panes.secondary,
        list_width: if store_detail_side {
            store_list_w
        } else if commands_detail_side {
            commands_list_w
        } else if tool_detail_side || (wide && !store_tab && !commands_tab) {
            tools_list_w
        } else {
            panes.list
        },
        store_category_end_x,
        store_apps_end_x,
        tools_end_x,
        store_category_end_y: content_top + store_category_rows,
        store_detail_side,
        commands_detail_side,
        commands_list_end_x,
        commands_group_w: if commands_tab && wide {
            cmd_cols.group_w
        } else {
            0
        },
        tool_detail_side,
        actions_top,
        actions_height: actions_h,
        commands_quick_top: quick_layout.top,
        commands_quick_height: quick_layout.height,
    }
}

/// Nova her karede `ListState`i `offset = 0` ile yeniden kurar; ratatui
/// tek satırlık öğelerde seçili satırı görünür tutmak için kaydırmayı
/// şöyle seçer. Fare isabet hesabı aynı formülü kullanmalıdır.
pub fn list_scroll_offset(selected: usize, inner_height: u16, len: usize) -> usize {
    let h = inner_height as usize;
    if h == 0 || len == 0 {
        return 0;
    }
    let max_off = len.saturating_sub(h);
    if selected >= h {
        (selected + 1).saturating_sub(h).min(max_off)
    } else {
        0
    }
}

/// Kenarlıklı liste panelinde tıklanan satırın öğe indeksini döner.
///
/// Üst/alt kenarlık ve listenin seçime göre kaydırılmış penceresi hesaba
/// katılır. Kenarlığa veya boş satıra tıklanınca `None`.
pub fn list_index_at_y(
    y: u16,
    panel_top: u16,
    panel_height: u16,
    selected: usize,
    len: usize,
) -> Option<usize> {
    if panel_height <= 2 || len == 0 {
        return None;
    }
    let inner_top = panel_top.saturating_add(LIST_BORDER);
    let inner_h = panel_height.saturating_sub(2 * LIST_BORDER);
    if y < inner_top || y >= inner_top.saturating_add(inner_h) {
        return None;
    }
    let visual = (y - inner_top) as usize;
    let offset = list_scroll_offset(selected, inner_h, len);
    let idx = offset + visual;
    (idx < len).then_some(idx)
}

// Düzen eşikleri birbirini mantıksal olarak izlemeli; ihlal derleme hatasıdır.
const _: () = assert!(WIDE_MIN_WIDTH > MEDIUM_MIN_WIDTH);
const _: () = assert!(TIGHT_HINT_WIDTH < WIDE_MIN_WIDTH);
const _: () = assert!(TIGHT_HINT_WIDTH > 20);
const _: () = assert!(TOOL_DETAIL_SIDE_MIN_WIDTH >= WIDE_MIN_WIDTH);
const _: () = assert!(
    TOOL_DETAIL_SIDE_MIN_WIDTH
        == SECONDARY_PANEL_WIDTH_DEFAULT + LIST_PANEL_MIN_WIDTH + TOOL_DETAIL_PANEL_WIDTH
);
const _: () = assert!(
    STORE_DETAIL_SIDE_MIN_WIDTH
        == CATEGORY_PANEL_WIDTH
            + SECONDARY_PANEL_WIDTH_DEFAULT
            + LIST_PANEL_MIN_WIDTH
            + STORE_DETAIL_PANEL_WIDTH
);
const _: () = assert!(STORE_CATEGORY_PANEL_WIDTH == SECONDARY_PANEL_WIDTH_DEFAULT);
const _: () = assert!(STORE_DETAIL_PANEL_WIDTH == TOOL_DETAIL_PANEL_WIDTH);
const _: () = assert!(SECONDARY_PANEL_WIDTH_DEFAULT > SECONDARY_PANEL_WIDTH_MIN);
const _: () = assert!(LIST_PANEL_WIDTH_DEFAULT >= LIST_PANEL_WIDTH_MIN);

/// Metni en fazla `max` karakter olacak şekilde keser (UTF-8 güvenli).
///
/// `max == 0` → boş metin (sütun genişliği sıfırsa hücre boş kalır).
pub fn truncate(text: &str, max: usize) -> String {
    if max == 0 {
        return String::new();
    }
    if text.chars().count() <= max {
        return text.to_string();
    }
    let kept: String = text.chars().take(max.saturating_sub(1)).collect();
    format!("{kept}…")
}

/// Metni kelime sınırlarında `width` sütuna sarar (UTF-8 güvenli).
///
/// Detay panelinde açıklamaların tek satıra sıkışıp `…` ile kaybolmasını
/// önlemek için kullanılır. Boş metinde boş vektör döner.
pub fn wrap_text(text: &str, width: usize) -> Vec<String> {
    if width == 0 {
        return Vec::new();
    }
    let text = text.trim();
    if text.is_empty() {
        return Vec::new();
    }
    let mut lines = Vec::new();
    let mut current = String::new();
    for word in text.split_whitespace() {
        if word.chars().count() > width {
            if !current.is_empty() {
                lines.push(std::mem::take(&mut current));
            }
            let mut chunk = String::new();
            for ch in word.chars() {
                if chunk.chars().count() >= width {
                    lines.push(std::mem::take(&mut chunk));
                }
                chunk.push(ch);
            }
            if !chunk.is_empty() {
                current = chunk;
            }
            continue;
        }
        if current.is_empty() {
            current = word.to_string();
        } else if current.chars().count() + 1 + word.chars().count() <= width {
            current.push(' ');
            current.push_str(word);
        } else {
            lines.push(std::mem::take(&mut current));
            current = word.to_string();
        }
    }
    if !current.is_empty() {
        lines.push(current);
    }
    lines
}

/// Mağaza detayındaki tıklanabilir / Enter ile açılan bağlantı.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoreDetailLink {
    /// Kısa etiket (`Kaynak` / `Depo`).
    pub label: &'static str,
    /// Açılacak `https://` URL.
    pub url: String,
}

/// Seçili mağaza uygulaması için tarayıcıda açılabilir bağlantılar.
///
/// Sıra: önce proje kaynağı, varsa canlı takip deposu.
pub fn store_detail_links(app: &App) -> Vec<StoreDetailLink> {
    let Some(entry) = app.selected_store_app() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let source = entry.source.trim();
    if source.starts_with("https://") {
        out.push(StoreDetailLink {
            label: "Kaynak",
            url: source.to_string(),
        });
    }
    if let Some(repo) = crate::store::stars::verified_repo_for_store_entry(entry) {
        let url = repo.https_url();
        if out.iter().all(|l| l.url != url) {
            out.push(StoreDetailLink { label: "Depo", url });
        }
    }
    out
}

/// Kurulu araç detayındaki tıklanabilir / Enter ile açılan bağlantılar.
///
/// Özel araç `project_url`/`repo_url` veya güvenilir Mağaza eşleşmesi;
/// adres uydurulmaz.
pub fn tool_detail_links(app: &App) -> Vec<StoreDetailLink> {
    let Some(entry) = app.selected_tool() else {
        return Vec::new();
    };
    let store = crate::store::sync::find_store_for_catalog_tool(
        app.store.entries(),
        &entry.id,
        &entry.executable,
        &entry.args,
    );
    crate::store::sync::tool_project_links(
        entry.project_url.as_deref(),
        entry.repo_url.as_deref(),
        store,
    )
    .into_iter()
    .map(|l| StoreDetailLink {
        label: l.label,
        url: l.url,
    })
    .collect()
}

/// Durum satırındaki mesajın rengi.
///
/// (Genel API: entegrasyon testleri renk ayrımını doğrudan sınar.)
///
/// Nova'nın ürettiği mesajlar sabit biçimdedir: başarı `✓ ` ile, hata
/// `Hata: ` ile başlar. Diğer her şey (nötr bilgi, onay istemi) sarıdır.
pub fn message_color(message: &str) -> Color {
    if message.starts_with('✓') {
        Color::Green
    } else if crate::i18n::Language::is_error_message(message) {
        Color::Red
    } else {
        Color::Yellow
    }
}

/// Mesajın simgesi (varsa).
fn message_symbol(message: &str) -> Option<&'static str> {
    if message.starts_with('✓') {
        Some("✓")
    } else if crate::i18n::Language::is_error_message(message) {
        Some("✗")
    } else {
        None
    }
}

/// Kurulu durumuna göre renk.
fn status_color(status: InstalledStatus) -> Color {
    match status {
        InstalledStatus::Installed => Color::Green,
        InstalledStatus::Missing => Color::Red,
        InstalledStatus::Unknown => Color::Yellow,
    }
}

/// TUI ekranını çizer.
pub fn draw(f: &mut Frame, app: &App) {
    match app.view {
        crate::app::pages::View::Classic => draw_screen(f, app),
        crate::app::pages::View::Pages => pages::draw(f, app),
    }
    // Konsolun yazı tipinde olmayan simgeler karşılıklarına çevrilir.
    if let Some(twin) = app.safe_marks {
        glyphs::replace(f.buffer_mut(), twin);
    }
}

fn draw_screen(f: &mut Frame, app: &App) {
    let area = f.area();
    if area.width == 0 || area.height == 0 {
        return;
    }

    // Açık temada yüzey boyanır; aksi hâlde kategori etiketleri (siyah metin)
    // koyu emülatör arka planında kaybolur.
    let pal = palette(app);
    if let Some(bg) = pal.surface {
        f.render_widget(Clear, area);
        f.render_widget(
            Block::default().style(Style::default().bg(bg).fg(pal.text)),
            area,
        );
    }

    let wide = area.width >= WIDE_MIN_WIDTH;
    let panes = app.pane_widths();
    let store_detail_side = app.tab == Tab::Store
        && wide
        && area.width >= detail_side_min_width(panes.tabs, panes.secondary, 1);
    // secondary_cols==2 ⇒ Mod+Grup görünür; yan detay 4. panel olur → kapalı.
    let cmd_cols = app.pane_secondary_cols();
    // Hızlı referans: tablo birincil görünüm — yan detay açılmaz, kart
    // alt şeritte **açılınca** görünür (tablo tam yükseklikte kalır).
    let commands_quick = app.tab == Tab::Commands && app.commands_mode.is_quick_reference();
    let commands_quick_card = commands_quick && app.commands_quick_card;
    let _ = cmd_cols;
    let commands_detail_side = app.tab == Tab::Commands
        && wide
        && commands_wide_cols(
            area.width,
            &panes,
            app.commands_mode.needs_group_column(),
            commands_quick,
        )
        .detail_side;
    let tools_tab = app.tab == Tab::Tools;
    let tool_detail_side = tools_tab && tool_detail_side_layout(wide, area.width, panes.tabs);
    let show_detail = area.width >= MEDIUM_MIN_WIDTH && area.height >= 10;
    let tall = area.height >= TALL_MIN_HEIGHT;
    // AI aksiyonları artık Mağaza onay modalı gibi ortalanmış popup'ta;
    // alt şerit / satır içi panel yok.
    let actions_h = 0u16;

    // Detay: geniş mağaza / Komut Rehberi / Kurulu sağ sütun; dar/orta alt şerit.
    let detail_h = if show_detail {
        if app.tab == Tab::Store {
            if store_detail_side {
                0
            } else {
                panes.detail_height.min(
                    area.height
                        .saturating_sub(CONTENT_MIN_HEIGHT + 3 + actions_h),
                )
            }
        } else if app.tab == Tab::Commands {
            if commands_detail_side {
                0
            } else if commands_quick && !commands_quick_card {
                // Kart kapalı: tablo tüm alanı kaplar.
                0
            } else if commands_quick_card {
                quick_card_detail_height(panes.detail_height, area.height, actions_h)
            } else {
                panes.detail_height.min(
                    area.height
                        .saturating_sub(CONTENT_MIN_HEIGHT + 3 + actions_h),
                )
            }
        } else if app.tab == Tab::Settings || tool_detail_side {
            0
        } else {
            panes.detail_height
        }
    } else {
        0
    };

    // Yardım açıkken panel tuş tablosuna, dosya yollarına ve etkin çalışma
    // dizinine yer açar. Yükseklik ekranla birlikte büyür ama araç listesine
    // en az `CONTENT_MIN_HEIGHT` satır bırakır; küçük terminallerde ise
    // satırlar kırpılır (bkz. `draw_help`).
    let help_height = if app.show_help {
        let reserved = 1 + 1 + CONTENT_MIN_HEIGHT + if show_detail { 2 } else { 0 } + 1;
        let reserved =
            if matches!(app.tab, Tab::Store | Tab::Commands) || tool_detail_side || actions_h > 0 {
                1 + 1 + CONTENT_MIN_HEIGHT + actions_h + detail_h + 1
            } else {
                reserved
            };
        area.height
            .saturating_sub(reserved)
            .clamp(1, HELP_HELP_MAX_HEIGHT)
    } else if tall {
        3
    } else {
        1
    };

    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(1),           // başlık
            Constraint::Length(1),           // arama satırı
            Constraint::Min(3),              // içerik (kategori | liste)
            Constraint::Length(actions_h),   // (eski AI şerit yeri; artık 0)
            Constraint::Length(detail_h),    // detay
            Constraint::Length(1),           // durum
            Constraint::Length(help_height), // yardım
        ])
        .split(area);

    draw_header(f, app, chunks[0]);
    draw_search(f, app, chunks[1]);
    draw_content(f, app, chunks[2], wide);
    if show_detail {
        draw_detail(f, app, chunks[4]);
    }
    draw_status(f, app, chunks[5]);
    draw_help(f, app, chunks[6], tall);

    // Modal en son çizilir: altındaki içeriği örter, ana ekran tuşları da
    // modal açıkken işlenmez (bkz. `App::handle_key`).
    modal::draw(f, app);
}

fn draw_header(f: &mut Frame, app: &App, area: Rect) {
    let pal = palette(app);
    let tools_tab = app.tab == Tab::Tools;
    // Araçlarım'a dönüş tuşu Esc'dir; başka sekmedeyken bunu göster.
    let tools_key = if tools_tab { "" } else { "Esc" };
    let tabs: [(&str, &str, bool); 4] = [
        (tools_key, "Araçlarım", tools_tab),
        ("M", "Mağaza", app.tab == Tab::Store),
        ("G", "Komutlar", app.tab == Tab::Commands),
        ("S", "Ayarlar", app.tab == Tab::Settings),
    ];
    let mut spans = vec![Span::styled(
        " ◆ Nova ",
        Style::default().fg(pal.accent).add_modifier(Modifier::BOLD),
    )];
    for (key, label, active) in tabs {
        spans.push(Span::raw(" "));
        let text = if key.is_empty() {
            format!(" {label} ")
        } else {
            format!(" {key} {label} ")
        };
        let style = if active {
            Style::default()
                .fg(pal.accent_on)
                .bg(pal.accent)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(pal.muted)
        };
        spans.push(Span::styled(text, style));
    }
    f.render_widget(Paragraph::new(Line::from(spans)), area);
}

/// Rota satırında bir rotanın kısa etiketi (“1 Başlangıç”, “6 Bu bilgisayar”…).
fn route_chip_label(mode: CommandsBrowseMode, lang: crate::i18n::Language) -> String {
    use CommandsBrowseMode::*;
    let id = lang.id().to_ascii_lowercase();
    let short = if id.starts_with("tr") {
        Some(match mode {
            Start => "1 Başlangıç",
            ByTask => "2 Göreve göre",
            Context => "3 Bağlam",
            AllCommands => "4 Tüm komutlar",
            ServerSecurity => "5 Sunucu güvenliği",
            SystemPath => "6 Bu bilgisayarda",
            QuickReference => "7 Hızlı referans",
        })
    } else if id.starts_with("en") {
        Some(match mode {
            Start => "1 Start",
            ByTask => "2 By task",
            Context => "3 Context",
            AllCommands => "4 All commands",
            ServerSecurity => "5 Server security",
            SystemPath => "6 This computer",
            QuickReference => "7 Quick reference",
        })
    } else {
        None
    };
    match short {
        Some(s) => s.to_string(),
        None => crate::i18n::commands_mode_label(mode, lang)
            .split_whitespace()
            .take(2)
            .collect::<Vec<_>>()
            .join(" "),
    }
}

/// Rota satırındaki çiplerin `(rota, başlangıç x, bitiş x, metin)` listesi.
///
/// Tüm etiketler sığmazsa seçili olmayan rotalar yalnız numarayla gösterilir.
/// Çizim ve fare eşlemesi aynı listeyi kullanır.
fn route_chips(app: &App, width: u16) -> Vec<(usize, u16, u16, String)> {
    let lang = app.ui_lang();
    let full: Vec<String> = CommandsBrowseMode::ALL
        .iter()
        .map(|m| format!(" {} ", route_chip_label(*m, lang)))
        .collect();
    let total: usize = full.iter().map(|s| s.chars().count() + 1).sum();
    // Sağda arama / konum metnine en az 20 sütun kalsın.
    let budget = (width as usize).saturating_sub(20);
    let labels: Vec<String> = if total <= budget {
        full
    } else {
        CommandsBrowseMode::ALL
            .iter()
            .enumerate()
            .map(|(i, m)| {
                if *m == app.commands_mode {
                    format!(" {} ", route_chip_label(*m, lang))
                } else {
                    format!(" {} ", i + 1)
                }
            })
            .collect()
    };
    let mut x = 0u16;
    let mut out = Vec::with_capacity(labels.len());
    for (i, label) in labels.into_iter().enumerate() {
        let w = label.chars().count() as u16;
        out.push((i, x, x.saturating_add(w), label));
        x = x.saturating_add(w + 1);
    }
    out
}

/// Rota satırında `x` sütunundaki rota (yoksa `None`).
pub fn commands_route_at_x(app: &App, x: u16) -> Option<usize> {
    let width = app.terminal_size.map(|(w, _)| w).unwrap_or(0);
    route_chips(app, width)
        .into_iter()
        .find(|(_, start, end, _)| x >= *start && x < *end)
        .map(|(i, ..)| i)
}

/// Geniş Komut Rehberi: rota çipleri + sağda arama / konum metni.
fn draw_commands_route_row(f: &mut Frame, app: &App, area: Rect, tail: (String, Style)) {
    let pal = palette(app);
    let focused = app.focus == crate::app::PanelFocus::CommandsSource;
    let mut spans: Vec<Span<'static>> = Vec::new();
    let chips = route_chips(app, area.width);
    let mut used = 0u16;
    for (i, start, end, label) in chips {
        if start > used {
            spans.push(Span::raw(" ".repeat((start - used) as usize)));
        }
        let active = CommandsBrowseMode::ALL[i] == app.commands_mode;
        let style = if active {
            let st = Style::default()
                .fg(pal.accent_on)
                .bg(pal.accent)
                .add_modifier(Modifier::BOLD);
            if focused {
                st.add_modifier(Modifier::UNDERLINED)
            } else {
                st
            }
        } else {
            Style::default().fg(pal.muted).bg(pal.bg_panel)
        };
        spans.push(Span::styled(label, style));
        used = end;
    }
    let (text, style) = tail;
    let room = area.width.saturating_sub(used + 3) as usize;
    if room > 4 && !text.is_empty() {
        spans.push(Span::styled("  ", Style::default()));
        spans.push(Span::styled(truncate(&text, room), style));
    }
    f.render_widget(Paragraph::new(Line::from(spans)), area);
}

fn draw_search(f: &mut Frame, app: &App, area: Rect) {
    let lang = app.ui_lang();
    let pal = palette(app);
    let (text, style) = if app.search_active || !app.search_query.is_empty() {
        let prefix = if app.tab == Tab::Commands {
            crate::i18n::commands_search_prefix(app.commands_mode, lang)
        } else if app.tab == Tab::Store {
            "mağaza / "
        } else {
            "/ "
        };
        (
            format!("{prefix}{}", app.search_query),
            Style::default().fg(pal.search),
        )
    } else if app.tab == Tab::Commands {
        // Progressive breadcrumb when drilled; otherwise search hint.
        let text = if app.commands_guide_committed || app.commands_task_drill.is_some() {
            app.commands_breadcrumb()
        } else if area.width < TIGHT_HINT_WIDTH {
            lang.t(Msg::CommandsSearchHintTight).to_string()
        } else {
            lang.t(Msg::CommandsSearchHintWide).to_string()
        };
        (text, Style::default().fg(pal.muted))
    } else if area.width < TIGHT_HINT_WIDTH {
        (
            lang.t(Msg::SearchHintTight).to_string(),
            Style::default().fg(pal.muted),
        )
    } else {
        (
            lang.t(Msg::SearchHintWide).to_string(),
            Style::default().fg(pal.muted),
        )
    };
    if app.tab == Tab::Commands && area.width >= WIDE_MIN_WIDTH {
        draw_commands_route_row(f, app, area, (text, style));
        return;
    }
    let text = truncate(&text, area.width.saturating_sub(1) as usize);
    f.render_widget(Paragraph::new(Line::from(Span::styled(text, style))), area);
}

fn draw_content(f: &mut Frame, app: &App, area: Rect, wide: bool) {
    let panes = app.pane_widths();
    if app.tab == Tab::Commands {
        draw_commands_content(f, app, area, wide, panes);
    } else if app.tab == Tab::Store {
        draw_store_content(f, app, area, wide, panes);
    } else if app.tab == Tab::Settings {
        if wide {
            if let Some(picker) = app.settings_picker {
                // Sekme (`tabs`) + ayar (`secondary`) + seçici (`list`).
                let after_tabs = area
                    .width
                    .saturating_sub(panes.tabs.saturating_add(panes.secondary));
                let list_w = fit_list_width_alone(after_tabs, panes.list);
                let panels = Layout::default()
                    .direction(Direction::Horizontal)
                    .constraints([
                        Constraint::Length(panes.tabs),
                        Constraint::Length(panes.secondary),
                        Constraint::Length(list_w),
                        Constraint::Min(0),
                    ])
                    .split(area);
                draw_categories(f, app, panels[0]);
                draw_settings_panel(f, app, panels[1]);
                draw_settings_picker(f, app, picker, panels[2]);
            } else {
                // Sol sekme `tabs`; ayar paneli `list`.
                let list_w =
                    fit_list_width_alone(area.width.saturating_sub(panes.tabs), panes.list);
                let panels = Layout::default()
                    .direction(Direction::Horizontal)
                    .constraints([
                        Constraint::Length(panes.tabs),
                        Constraint::Length(list_w),
                        Constraint::Min(0),
                    ])
                    .split(area);
                draw_categories(f, app, panels[0]);
                draw_settings_panel(f, app, panels[1]);
            }
        } else if let Some(picker) = app.settings_picker {
            let half = (area.height / 2).max(3);
            let panels = Layout::default()
                .direction(Direction::Vertical)
                .constraints([Constraint::Length(half), Constraint::Min(3)])
                .split(area);
            draw_settings_panel(f, app, panels[0]);
            draw_settings_picker(f, app, picker, panels[1]);
        } else {
            draw_settings_panel(f, app, area);
        }
    } else if wide {
        // Kurulu yan-detay: sekme | liste | detay. Odaklı panelde `-`/`+`.
        // AI aksiyonları modal; alt şerit yok.
        if tool_detail_side_layout(true, area.width, panes.tabs) {
            let list_w = fit_list_width(area.width.saturating_sub(panes.tabs), panes.list);
            let panels = Layout::default()
                .direction(Direction::Horizontal)
                .constraints([
                    Constraint::Length(panes.tabs),
                    Constraint::Length(list_w),
                    Constraint::Min(
                        panes
                            .detail_width
                            .min(TOOL_DETAIL_PANEL_WIDTH)
                            .min(area.width.saturating_sub(panes.tabs).saturating_sub(list_w)),
                    ),
                ])
                .split(area);
            draw_categories(f, app, panels[0]);
            draw_tools(f, app, panels[1]);
            draw_tool_detail_info(f, app, panels[2], true);
        } else {
            let list_w = fit_list_width_alone(area.width.saturating_sub(panes.tabs), panes.list);
            let panels = Layout::default()
                .direction(Direction::Horizontal)
                .constraints([
                    Constraint::Length(panes.tabs),
                    Constraint::Length(list_w),
                    Constraint::Min(0),
                ])
                .split(area);
            draw_categories(f, app, panels[0]);
            draw_tools(f, app, panels[1]);
        }
    } else {
        // Tek sütun: kategori seçimi başlıkta özetlenir.
        draw_tools(f, app, area);
    }
}

/// Komut Rehberi içerik alanı.
///
/// Progressive yoğunluk: en fazla **3 içerik paneli** (sekme şeridi hariç).
/// Başlangıç/PATH: Mod + Liste + Detay. Gruplu: Mod+Grup+Liste, commit sonrası
/// Grup+Liste+Detay (breadcrumb + Esc). PATH ve katalog birleştirilmez.
fn draw_commands_content(f: &mut Frame, app: &App, area: Rect, wide: bool, panes: PaneWidths) {
    if wide {
        // Rotalar başlık altındaki satırda (`draw_search`); burada yalnızca
        // [grup] | liste | [detay] çizilir.
        let quick = app.commands_mode == CommandsBrowseMode::QuickReference;
        let grouped = app.commands_mode.needs_group_column();
        let cols = commands_wide_cols(area.width, &panes, grouped, quick);
        if quick {
            draw_commands_quick_reference(f, app, area);
            return;
        }
        let mut constraints = Vec::with_capacity(3);
        if cols.group_w > 0 {
            constraints.push(Constraint::Length(cols.group_w));
        }
        constraints.push(Constraint::Length(cols.list_w));
        constraints.push(Constraint::Min(0));
        let panels = Layout::default()
            .direction(Direction::Horizontal)
            .constraints(constraints)
            .split(area);
        let mut i = 0;
        if cols.group_w > 0 {
            draw_commands_group(f, app, panels[0]);
            i = 1;
        }
        draw_commands_list(f, app, panels[i]);
        if cols.detail_side {
            draw_commands_detail_panel(f, app, panels[i + 1]);
        }
    } else {
        let grouped = app.commands_mode.needs_group_column();
        let mode_visible = !grouped || !app.commands_guide_committed;
        // Kaynak (mod) paneli üstte; fare eşlemesiyle aynı yükseklik hesabı.
        let src_h = quick_reference::source_panel_height(&panes, area.height);
        let panels = Layout::default()
            .direction(Direction::Vertical)
            .constraints([Constraint::Length(src_h), Constraint::Min(3)])
            .split(area);
        if app.commands_mode == CommandsBrowseMode::QuickReference {
            // Dar terminalde de aynı tablo — mod paneli üstte, tablo altta.
            draw_commands_mode(f, app, panels[0]);
            draw_commands_quick_reference(f, app, panels[1]);
            return;
        }
        if mode_visible {
            draw_commands_mode(f, app, panels[0]);
        } else if grouped {
            draw_commands_group(f, app, panels[0]);
        } else {
            draw_commands_mode(f, app, panels[0]);
        }
        draw_commands_list(f, app, panels[1]);
    }
}

fn draw_commands_quick_reference(f: &mut Frame, app: &App, area: Rect) {
    if area.width == 0 || area.height == 0 {
        return;
    }
    let lines =
        quick_reference::quick_reference_lines(app, area.width as usize, area.height as usize);
    f.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), area);
}

fn draw_commands_mode(f: &mut Frame, app: &App, area: Rect) {
    use crate::commands::CommandsBrowseMode;
    let pal = palette(app);
    let lang = app.ui_lang();
    let fav_n = app.state.file.command_favorites.len();
    let items: Vec<ListItem> = CommandsBrowseMode::ALL
        .iter()
        .map(|mode| {
            let selected = app.commands_mode == *mode;
            let focused = selected && app.focus == PanelFocus::CommandsSource;
            let style = row_style(pal, selected, focused);
            let label = truncate(
                crate::i18n::commands_mode_label(*mode, lang),
                area.width.saturating_sub(6) as usize,
            );
            list_row(selected, label, style)
        })
        .collect();
    let border = pal.border_style(app.focus == PanelFocus::CommandsSource);
    let title = if fav_n > 0 {
        format!(" {} · ★{fav_n} ", lang.t(Msg::CommandsSourceTitle))
    } else {
        format!(" {} ", lang.t(Msg::CommandsSourceTitle))
    };
    let list = List::new(items)
        .block(
            Block::default()
                .borders(Borders::ALL)
                .border_style(border)
                .title(title),
        )
        .highlight_style(Style::default());
    let mut state = ListState::default().with_selected(Some(app.commands_mode.index()));
    f.render_stateful_widget(list, area, &mut state);
}

/// Bank doğrulama rozeti (liste satırları).
fn verification_badge(
    lang: crate::i18n::Language,
    status: crate::commands::VerificationStatus,
) -> &'static str {
    use crate::commands::VerificationStatus;
    match status {
        VerificationStatus::Verified => lang.t(Msg::BadgeVerified),
        VerificationStatus::Reviewed => lang.t(Msg::BadgeReviewed),
        VerificationStatus::Draft => lang.t(Msg::BadgeDraft),
    }
}

fn draw_commands_group(f: &mut Frame, app: &App, area: Rect) {
    use crate::commands::CommandsBrowseMode;

    let pal = palette(app);
    let lang = app.ui_lang();
    let lang_id = lang.id();
    let (title, items): (String, Vec<ListItem>) = match app.commands_mode {
        CommandsBrowseMode::ByTask => {
            let cats = app.commands_bank.task_categories();
            let items = cats
                .iter()
                .enumerate()
                .map(|(i, cat)| {
                    let count = app.commands_bank.tasks_in_category(cat).len();
                    let selected = i == app.commands_category_index;
                    let focused = selected && app.focus == PanelFocus::CommandsCategory;
                    let style = row_style(pal, selected, focused);
                    let label = truncate(
                        &format!("{} ({count})", lang.bank_category(cat)),
                        area.width.saturating_sub(6) as usize,
                    );
                    list_row(selected, label, style)
                })
                .collect();
            (format!(" {} ", lang.t(Msg::CommandsTaskGroups)), items)
        }
        CommandsBrowseMode::Context => {
            let items = app
                .commands_bank
                .profiles
                .iter()
                .enumerate()
                .map(|(i, p)| {
                    let selected = i == app.commands_category_index;
                    let focused = selected && app.focus == PanelFocus::CommandsCategory;
                    let style = row_style(pal, selected, focused);
                    let checked = if app.commands_selected_profiles.contains(&p.id) {
                        "[x]"
                    } else {
                        "[ ]"
                    };
                    let draft = format!(" {}", verification_badge(lang, p.verification.status));
                    let label = truncate(
                        &format!("{checked} {}{draft}", p.name.pick(lang_id)),
                        area.width.saturating_sub(6) as usize,
                    );
                    list_row(selected, label, style)
                })
                .collect();
            (format!(" {} ", lang.t(Msg::CommandsProfiles)), items)
        }
        CommandsBrowseMode::AllCommands => {
            let cats = app.commands_bank_categories();
            let items = cats
                .iter()
                .enumerate()
                .map(|(i, cat)| {
                    let all = app.commands_bank.by_category(cat);
                    let total = all.len();
                    // Süzgeçler (OS/distro/seviye…) listeyi daraltıyorsa sayı
                    // bunu söylesin: "(4/34)" — liste ile sayı çelişmesin.
                    let shown = all
                        .iter()
                        .filter(|c| app.bank_command_passes_filters(c))
                        .count();
                    let count = if shown == total {
                        total.to_string()
                    } else {
                        format!("{shown}/{total}")
                    };
                    let selected = i == app.commands_category_index;
                    let focused = selected && app.focus == PanelFocus::CommandsCategory;
                    let style = row_style(pal, selected, focused);
                    let label = truncate(
                        &format!("{} ({count})", lang.bank_category(cat)),
                        area.width.saturating_sub(6) as usize,
                    );
                    list_row(selected, label, style)
                })
                .collect();
            (format!(" {} ", lang.t(Msg::CommandsCategories)), items)
        }
        _ => (String::new(), Vec::new()),
    };
    let border = pal.border_style(app.focus == PanelFocus::CommandsCategory);
    let list = List::new(items)
        .block(
            Block::default()
                .borders(Borders::ALL)
                .border_style(border)
                .title(title),
        )
        .highlight_style(Style::default());
    let mut state = ListState::default().with_selected(Some(app.commands_category_index));
    f.render_stateful_widget(list, area, &mut state);
}

fn risk_color(pal: ThemePalette, risk: crate::commands::RiskLevel) -> Color {
    pal.risk_color(risk)
}

fn row_style(pal: ThemePalette, selected: bool, focused: bool) -> Style {
    if focused {
        pal.selection()
    } else if selected {
        pal.selected()
            .add_modifier(Modifier::BOLD | Modifier::UNDERLINED)
    } else {
        pal.body()
    }
}

/// Seçim satırı: dolu cyan çubuk tüm satırı (▸ + etiket) kaplar.
fn list_row(selected: bool, label: String, style: Style) -> ListItem<'static> {
    let mark = if selected { "▸ " } else { "  " };
    ListItem::new(Line::from(Span::styled(format!("{mark}{label}"), style)))
}

fn draw_commands_list(f: &mut Frame, app: &App, area: Rect) {
    use crate::commands::CommandsBrowseMode;
    let pal = palette(app);
    let lang = app.ui_lang();
    let lang_id = lang.id();
    let searching = !app.search_query.is_empty();
    let (title, items): (String, Vec<ListItem>) = if app.commands_mode
        == CommandsBrowseMode::ServerSecurity
    {
        let steps = app.filtered_checklist_steps();
        let items = if steps.is_empty() {
            vec![ListItem::new(Span::styled(
                lang.t(Msg::EmptyCommandsCategory),
                Style::default().fg(pal.muted),
            ))]
        } else {
            steps
                .iter()
                .enumerate()
                .map(|(i, step)| {
                    let selected = i == app.commands_entry_index;
                    let focused = selected && app.focus == PanelFocus::CommandsList;
                    let mut style = row_style(pal, selected, focused);
                    if !selected {
                        style = style.fg(risk_color(pal, step.risk));
                    }
                    let st = app.checklist_step_state(step);
                    let label = truncate(
                        &format!(
                            "{} {} · {}",
                            st.marker(),
                            step.title.pick(lang_id),
                            step.risk.label(lang_id)
                        ),
                        area.width.saturating_sub(6) as usize,
                    );
                    list_row(selected, label, style)
                })
                .collect()
        };
        let title = format!(
            " {} · {} ({}) ",
            lang.t(Msg::CommandsChecklistList),
            truncate(&app.checklist_target_display_name(), 18),
            steps.len()
        );
        (title, items)
    } else if app.commands_mode == CommandsBrowseMode::SystemPath {
        let ents = app.filtered_local_commands();
        let items = if ents.is_empty() {
            vec![ListItem::new(Span::styled(
                lang.t(Msg::EmptyLocalCommands),
                Style::default().fg(pal.muted),
            ))]
        } else {
            ents.iter()
                .enumerate()
                .map(|(i, ent)| {
                    let selected = i == app.commands_entry_index;
                    let focused = selected && app.focus == PanelFocus::CommandsList;
                    let style = row_style(pal, selected, focused);
                    let bank = if ent.bank_id.is_some() {
                        lang.t(Msg::CommandsCatalogMaybeMark)
                    } else {
                        lang.t(Msg::CommandsOnlyPathMark)
                    };
                    let label = truncate(
                        &format!("{}{bank}", ent.name),
                        area.width.saturating_sub(6) as usize,
                    );
                    list_row(selected, label, style)
                })
                .collect()
        };
        let title = if searching {
            format!(
                " {} /{} ({}) ",
                lang.t(Msg::CommandsLocalList),
                truncate(&app.search_query, 12),
                ents.len()
            )
        } else {
            format!(
                " {} · {}{} ({}) ",
                lang.t(Msg::CommandsLocalList),
                lang.t(Msg::CommandsLocalKind),
                if app.commands_local.stub { "…" } else { "" },
                ents.len()
            )
        };
        (title, items)
    } else if app.commands_list_shows_tasks() {
        let tasks = app.filtered_tasks();
        let items = if tasks.is_empty() {
            vec![ListItem::new(Span::styled(
                if searching {
                    lang.t(Msg::EmptyCommandsSearch)
                } else {
                    lang.t(Msg::CommandsEmptyTaskGroup)
                },
                Style::default().fg(pal.muted),
            ))]
        } else {
            tasks
                .iter()
                .enumerate()
                .map(|(i, task)| {
                    let selected = i == app.commands_entry_index;
                    let focused = selected && app.focus == PanelFocus::CommandsList;
                    let style = row_style(pal, selected, focused);
                    let draft = format!(" {}", verification_badge(lang, task.verification.status));
                    let label = truncate(
                        &format!("{}{draft}", task.name.pick(lang_id)),
                        area.width.saturating_sub(6) as usize,
                    );
                    list_row(selected, label, style)
                })
                .collect()
        };
        let title = if searching {
            format!(
                " {} /{} ({}) ",
                lang.t(Msg::CommandsTasksList),
                truncate(&app.search_query, 12),
                tasks.len()
            )
        } else {
            format!(" {} ({}) ", lang.t(Msg::CommandsTasksList), tasks.len())
        };
        (title, items)
    } else if app.commands_list_shows_concepts() {
        let concepts = app.filtered_concepts();
        let items = if concepts.is_empty() {
            vec![ListItem::new(Span::styled(
                lang.t(Msg::CommandsFilterNoMatch),
                Style::default().fg(pal.muted),
            ))]
        } else {
            concepts
                .iter()
                .enumerate()
                .map(|(i, concept)| {
                    let selected = i == app.commands_entry_index;
                    let focused = selected && app.focus == PanelFocus::CommandsList;
                    let style = row_style(pal, selected, focused);
                    let draft =
                        format!(" {}", verification_badge(lang, concept.verification.status));
                    let diff = concept
                        .difficulty
                        .as_deref()
                        .map(|d| format!(" [{d}]"))
                        .unwrap_or_default();
                    let label = truncate(
                        &format!("{}{diff}{draft}", concept.title.pick(lang_id)),
                        area.width.saturating_sub(6) as usize,
                    );
                    list_row(selected, label, style)
                })
                .collect()
        };
        let title = format!(" {} ({}) ", lang.t(Msg::CommandsTopicsList), concepts.len());
        (title, items)
    } else {
        let cmds = app.filtered_bank_commands();
        let items = if cmds.is_empty() {
            let empty = if searching {
                lang.t(Msg::EmptyCommandsSearch)
            } else if app.commands_filters.is_active() {
                lang.t(Msg::CommandsFilterNoMatch)
            } else if app.command_favorite_only {
                lang.t(Msg::EmptyCommandsFavorites)
            } else if app.commands_mode == CommandsBrowseMode::Context
                && app.commands_selected_profiles.is_empty()
            {
                lang.t(Msg::CommandsEmptySelectProfile)
            } else if app.commands_task_drill.is_some() {
                lang.t(Msg::CommandsEmptyTaskCommands)
            } else {
                lang.t(Msg::EmptyCommandsCategory)
            };
            vec![ListItem::new(Span::styled(
                empty,
                Style::default().fg(pal.muted),
            ))]
        } else {
            cmds.iter()
                .enumerate()
                .map(|(i, cmd)| {
                    // `▸ ● ad  kısa açıklama` — risk renkli nokta, etiket yok.
                    let selected = i == app.commands_entry_index;
                    let focused = selected && app.focus == PanelFocus::CommandsList;
                    let style = row_style(pal, selected, focused);
                    let fav = if app.is_command_favorite(&cmd.id) {
                        "★"
                    } else {
                        ""
                    };
                    let mark = if selected { "▸ " } else { "  " };
                    let sheet = if app.in_cheat_sheet(&cmd.id) {
                        "▪ "
                    } else {
                        ""
                    };
                    let name = format!("{fav}{sheet}{}", cmd.name);
                    let name_style = if selected {
                        style.add_modifier(Modifier::BOLD)
                    } else if matches!(
                        cmd.risk,
                        crate::commands::RiskLevel::Dangerous
                            | crate::commands::RiskLevel::Destructive
                    ) {
                        style.fg(pal.warn).add_modifier(Modifier::BOLD)
                    } else {
                        style.fg(pal.text).add_modifier(Modifier::BOLD)
                    };
                    let inner = area.width.saturating_sub(2) as usize;
                    let name = truncate(&name, inner.saturating_sub(6).clamp(4, 20));
                    let used = 2 + 2 + name.chars().count() + 2;
                    let summary = cmd
                        .summary
                        .pick(lang_id)
                        .trim()
                        .trim_end_matches('.')
                        .to_string();
                    let mut spans = vec![
                        Span::styled(mark.to_string(), style),
                        Span::styled("● ".to_string(), style.fg(pal.risk_color(cmd.risk))),
                        Span::styled(name, name_style),
                    ];
                    let room = inner.saturating_sub(used);
                    if room >= 6 && !summary.is_empty() {
                        let sum_style = if selected { style } else { style.fg(pal.muted) };
                        spans.push(Span::styled("  ".to_string(), style));
                        let shown = truncate(&summary, room);
                        let pad = room.saturating_sub(shown.chars().count());
                        spans.push(Span::styled(shown, sum_style));
                        if selected && pad > 0 {
                            spans.push(Span::styled(" ".repeat(pad), style));
                        }
                    }
                    ListItem::new(Line::from(spans))
                })
                .collect()
        };
        let list_title = match app.commands_mode {
            CommandsBrowseMode::Start => lang.t(Msg::CommandsLearningList),
            CommandsBrowseMode::Context => lang.t(Msg::CommandsContextList),
            CommandsBrowseMode::ByTask => lang.t(Msg::CommandsRelatedList),
            _ => lang.t(Msg::CommandsList),
        };
        let mut title = format!(" {list_title} ({}) ", cmds.len());
        if app.command_favorite_only {
            title = format!(" {list_title} ★ ");
        }
        if searching {
            title = format!(
                " {list_title} /{} ({}) ",
                truncate(&app.search_query, 12),
                cmds.len()
            );
        }
        (title, items)
    };
    let border = pal.border_style(app.focus == PanelFocus::CommandsList);
    let list = List::new(items)
        .block(
            Block::default()
                .borders(Borders::ALL)
                .border_style(border)
                .title(title),
        )
        .highlight_style(Style::default());
    let mut state = ListState::default().with_selected(Some(app.commands_entry_index));
    f.render_stateful_widget(list, area, &mut state);
}

/// Mağaza sekmesinin içerik alanı.
///
/// Yeterince geniş terminalde **dört sütun**: sekme listesi, mağaza
/// kategorileri, uygulamalar ve sağda zengin detay. Daha dar geniş
/// modda üç sütun (detay alt şeritte kalır). Dar terminalde yatay
/// sütunlar sığmaz; kategoriler üste, uygulamalar alta yerleşir.
///
/// İkincil (kategori) ve liste genişlikleri bu ekranın [`PaneWidths`] ile
/// ayarlanır; yan detayda fazla alan detaya gider.
fn draw_store_content(f: &mut Frame, app: &App, area: Rect, wide: bool, panes: PaneWidths) {
    let tabs = panes.tabs;
    let secondary = panes.secondary;
    if wide && area.width >= detail_side_min_width(tabs, secondary, 1) {
        // Detay kısa kart için yeterli genişlikte; boş alan önce listeye
        // (açıklamalar kesilmesin), sonra detaya (`Min`) gider.
        let after_fixed = area.width.saturating_sub(tabs).saturating_sub(secondary);
        let list_w = store_list_width(after_fixed, &panes);
        let panels = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([
                Constraint::Length(tabs),
                Constraint::Length(secondary),
                Constraint::Length(list_w),
                Constraint::Min(
                    panes
                        .detail_width
                        .min(STORE_DETAIL_PANEL_WIDTH)
                        .min(after_fixed.saturating_sub(list_w)),
                ),
            ])
            .split(area);
        draw_categories(f, app, panels[0]);
        draw_store_categories(f, app, panels[1]);
        draw_store_apps(f, app, panels[2]);
        draw_store_detail_panel(f, app, panels[3]);
    } else if wide {
        let after_fixed = area.width.saturating_sub(tabs).saturating_sub(secondary);
        let list_w = fit_list_width_alone(after_fixed, panes.list);
        let panels = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([
                Constraint::Length(tabs),
                Constraint::Length(secondary),
                Constraint::Length(list_w),
                Constraint::Min(0),
            ])
            .split(area);
        draw_categories(f, app, panels[0]);
        draw_store_categories(f, app, panels[1]);
        draw_store_apps(f, app, panels[2]);
    } else {
        // Uygulama listesine en az üç satır bırakılır.
        let cat_height = panes
            .secondary_height
            .min(area.height.saturating_sub(3))
            .max(STORE_CAT_HEIGHT_MIN);
        let panels = Layout::default()
            .direction(Direction::Vertical)
            .constraints([Constraint::Length(cat_height), Constraint::Min(3)])
            .split(area);
        draw_store_categories(f, app, panels[0]);
        draw_store_apps(f, app, panels[1]);
    }
}

fn draw_categories(f: &mut Frame, app: &App, area: Rect) {
    let pal = palette(app);
    // Yalnızca kurulu araç içeren kategoriler gösterilir (boşlar gizlenir).
    let mut items: Vec<ListItem> = app
        .visible_category_indices()
        .into_iter()
        .map(|i| {
            let cat = CATEGORIES[i];
            let count = app
                .catalog
                .by_category(cat)
                .into_iter()
                .filter(|e| {
                    e.status == InstalledStatus::Installed
                        && app.matches_search(e)
                        && (!app.favorite_only || e.favorite)
                })
                .count();
            let selected = i == app.category_index && app.tab == Tab::Tools;
            let focused = selected && app.focus == PanelFocus::Category;
            let style = if focused {
                Style::default()
                    .fg(pal.accent_on)
                    .bg(pal.accent)
                    .add_modifier(Modifier::BOLD)
            } else if selected {
                Style::default().fg(pal.accent)
            } else if count == 0 {
                Style::default().fg(pal.muted)
            } else {
                Style::default().fg(pal.text)
            };
            let prefix = if selected { "▸ " } else { "  " };
            let lang = app.ui_lang();
            let label = truncate(
                &format!("{} ({count})", lang.catalog_short(cat)),
                area.width.saturating_sub(6) as usize,
            );
            ListItem::new(Line::from(vec![
                Span::styled(prefix, Style::default().add_modifier(Modifier::BOLD)),
                Span::styled(label, style),
            ]))
        })
        .collect();

    // Komut Rehberi, ardından Mağaza, ardından Ayarlar.
    let lang = app.ui_lang();
    let commands_count = app.commands_bank.commands.len();
    let commands_selected = app.tab == Tab::Commands;
    let commands_focused = commands_selected && app.focus == PanelFocus::Category;
    let commands_style = if commands_focused {
        Style::default()
            .fg(pal.accent_on)
            .bg(pal.accent)
            .add_modifier(Modifier::BOLD)
    } else if commands_selected {
        Style::default().fg(pal.accent)
    } else if commands_count == 0 {
        Style::default().fg(pal.muted)
    } else {
        Style::default().fg(pal.text)
    };
    let commands_label = truncate(
        &format!("{} ({commands_count})", lang.t(Msg::CommandsGuide)),
        area.width.saturating_sub(6) as usize,
    );
    items.push(ListItem::new(Line::from(vec![
        Span::styled(
            if commands_selected { "▸ " } else { "  " },
            Style::default().add_modifier(Modifier::BOLD),
        ),
        Span::styled(commands_label, commands_style),
    ])));

    let store_count = app.store.entries().len();
    let store_selected = app.tab == Tab::Store;
    let store_focused = store_selected && app.focus == PanelFocus::Category;
    let store_style = if store_focused {
        Style::default()
            .fg(pal.accent_on)
            .bg(pal.accent)
            .add_modifier(Modifier::BOLD)
    } else if store_selected {
        Style::default().fg(pal.accent)
    } else if store_count == 0 {
        Style::default().fg(pal.muted)
    } else {
        Style::default().fg(pal.text)
    };
    let store_label = truncate(
        &format!("{} ({store_count})", lang.t(Msg::Store)),
        area.width.saturating_sub(6) as usize,
    );
    items.push(ListItem::new(Line::from(vec![
        Span::styled(
            if store_selected { "▸ " } else { "  " },
            Style::default().add_modifier(Modifier::BOLD),
        ),
        Span::styled(store_label, store_style),
    ])));

    let settings_selected = app.tab == Tab::Settings;
    let settings_focused = settings_selected && app.focus == PanelFocus::Category;
    let settings_style = if settings_focused {
        Style::default()
            .fg(pal.accent_on)
            .bg(pal.accent)
            .add_modifier(Modifier::BOLD)
    } else if settings_selected {
        Style::default().fg(pal.accent)
    } else {
        Style::default().fg(pal.text)
    };
    items.push(ListItem::new(Line::from(vec![
        Span::styled(
            if settings_selected { "▸ " } else { "  " },
            Style::default().add_modifier(Modifier::BOLD),
        ),
        Span::styled(
            truncate(lang.t(Msg::Settings), area.width.saturating_sub(6) as usize),
            settings_style,
        ),
    ])));

    let border = pal.border_style(app.focus == PanelFocus::Category);
    // Satır stilleri zaten seçimi gösteriyor; List’in varsayılan REVERSED
    // vurgusu açık temada kategori adlarını siler — kapatılır.
    let list = List::new(items)
        .block(
            Block::default()
                .borders(Borders::ALL)
                .border_style(border)
                .title(format!(" {} ", lang.t(Msg::Categories))),
        )
        .highlight_style(Style::default());
    let mut state = ListState::default().with_selected(Some(app.selected_tab_index()));
    f.render_stateful_widget(list, area, &mut state);
}

/// Ayarlar sekmesi: Güncelle + Tema + Dil + taslak gizle.
/// Ayarlar'ın açık yan panelini (tema ya da dil seçici) çizer.
fn draw_settings_picker(f: &mut Frame, app: &App, picker: SettingsPicker, area: Rect) {
    match picker {
        SettingsPicker::Theme => draw_theme_picker(f, app, area),
        SettingsPicker::Language => draw_language_picker(f, app, area),
    }
}

/// Eski ekranın Ayarlar sekmesindeki eylem sayısı.
pub const SETTINGS_ACTIONS: usize = 8;

fn draw_settings_panel(f: &mut Frame, app: &App, area: Rect) {
    let pal = palette(app);
    let lang = app.ui_lang();
    let theme = app.ui_theme();
    let theme_hint = if app.settings_picker == Some(SettingsPicker::Theme) {
        format!("{} — {}", theme.label_for(lang), lang.t(Msg::ThemeHintOpen))
    } else {
        format!(
            "{} ({}) — {}",
            theme.label_for(lang),
            theme.id(),
            lang.t(Msg::ThemeHintClosed)
        )
    };
    let language = app.ui_lang();
    let language_hint = if app.settings_picker == Some(SettingsPicker::Language) {
        format!(
            "{} — {}",
            language.native_name(),
            lang.t(Msg::LanguageHintOpen)
        )
    } else {
        format!(
            "{} ({}) — {}",
            language.native_name(),
            language.id(),
            lang.t(Msg::LanguageHintClosed)
        )
    };
    let hide_drafts_hint = if app.hide_command_drafts() {
        lang.t(Msg::HideCommandDraftsHintOn)
    } else {
        lang.t(Msg::HideCommandDraftsHintOff)
    };
    let actions: [_; SETTINGS_ACTIONS] = [
        (lang.t(Msg::Update), lang.t(Msg::UpdateHint)),
        (lang.t(Msg::UpdateCatalog), lang.t(Msg::UpdateCatalogHint)),
        (
            lang.t(Msg::UpdateCommandsBank),
            lang.t(Msg::UpdateCommandsBankHint),
        ),
        (lang.t(Msg::AddCustomTool), lang.t(Msg::AddCustomToolHint)),
        (lang.t(Msg::Theme), theme_hint.as_str()),
        (lang.t(Msg::Language), language_hint.as_str()),
        (lang.t(Msg::HideCommandDrafts), hide_drafts_hint),
        (lang.t(Msg::NewView), lang.t(Msg::NewViewHint)),
    ];
    let items: Vec<ListItem> = actions
        .iter()
        .enumerate()
        .map(|(i, (title, hint))| {
            let selected = i == app.settings_action_index;
            let focused = selected && app.focus == PanelFocus::Tool;
            let style = if focused {
                Style::default()
                    .fg(pal.accent_on)
                    .bg(pal.accent)
                    .add_modifier(Modifier::BOLD)
            } else if selected {
                Style::default().fg(pal.accent)
            } else {
                Style::default().fg(pal.text)
            };
            let prefix = if selected { "▸ " } else { "  " };
            ListItem::new(Line::from(vec![
                Span::styled(prefix, Style::default().add_modifier(Modifier::BOLD)),
                Span::styled(format!("[{title}]  "), style),
                Span::styled((*hint).to_string(), Style::default().fg(pal.muted)),
            ]))
        })
        .collect();
    let border = if app.focus == PanelFocus::Tool {
        Style::default().fg(pal.accent)
    } else {
        Style::default().fg(pal.muted)
    };
    let list = List::new(items)
        .block(
            Block::default()
                .borders(Borders::ALL)
                .border_style(border)
                .title(format!(" {} ", lang.t(Msg::Settings))),
        )
        .highlight_style(Style::default());
    let mut state = ListState::default().with_selected(Some(app.settings_action_index));
    f.render_stateful_widget(list, area, &mut state);
}

/// Tema seçici yan paneli (Ayarlar → Tema).
fn draw_theme_picker(f: &mut Frame, app: &App, area: Rect) {
    let pal = palette(app);
    let lang = app.ui_lang();
    let current = app.ui_theme();
    let items: Vec<ListItem> = UiTheme::all()
        .iter()
        .enumerate()
        .map(|(i, theme)| {
            let selected = i == app.theme_picker_index;
            let focused = selected && app.focus == PanelFocus::ThemePicker;
            let style = if focused {
                Style::default()
                    .fg(pal.accent_on)
                    .bg(pal.accent)
                    .add_modifier(Modifier::BOLD)
            } else if selected {
                Style::default().fg(pal.accent)
            } else {
                Style::default().fg(pal.text)
            };
            let mark = if *theme == current { "● " } else { "○ " };
            let prefix = if selected { "▸ " } else { "  " };
            ListItem::new(Line::from(vec![
                Span::styled(prefix, Style::default().add_modifier(Modifier::BOLD)),
                Span::styled(mark, Style::default().fg(pal.accent)),
                Span::styled(format!("{} ({})", theme.label_for(lang), theme.id()), style),
            ]))
        })
        .collect();
    let border = if app.focus == PanelFocus::ThemePicker {
        Style::default().fg(pal.accent)
    } else {
        Style::default().fg(pal.muted)
    };
    let list = List::new(items)
        .block(
            Block::default()
                .borders(Borders::ALL)
                .border_style(border)
                .title(format!(" {} ", lang.t(Msg::ThemePickTitle))),
        )
        .highlight_style(Style::default());
    let mut state = ListState::default().with_selected(Some(app.theme_picker_index));
    f.render_stateful_widget(list, area, &mut state);
}

/// Dil seçici yan paneli (Ayarlar → Dil).
fn draw_language_picker(f: &mut Frame, app: &App, area: Rect) {
    let pal = palette(app);
    let lang = app.ui_lang();
    let current = lang;
    let items: Vec<ListItem> = crate::i18n::Language::all()
        .iter()
        .enumerate()
        .map(|(i, language)| {
            let selected = i == app.language_picker_index;
            let focused = selected && app.focus == PanelFocus::LanguagePicker;
            let style = if focused {
                Style::default()
                    .fg(pal.accent_on)
                    .bg(pal.accent)
                    .add_modifier(Modifier::BOLD)
            } else if selected {
                Style::default().fg(pal.accent)
            } else {
                Style::default().fg(pal.text)
            };
            let mark = if *language == current { "● " } else { "○ " };
            let prefix = if selected { "▸ " } else { "  " };
            ListItem::new(Line::from(vec![
                Span::styled(prefix, Style::default().add_modifier(Modifier::BOLD)),
                Span::styled(mark, Style::default().fg(pal.accent)),
                Span::styled(
                    format!("{} ({})", language.native_name(), language.id()),
                    style,
                ),
            ]))
        })
        .collect();
    let border = if app.focus == PanelFocus::LanguagePicker {
        Style::default().fg(pal.accent)
    } else {
        Style::default().fg(pal.muted)
    };
    let list = List::new(items)
        .block(
            Block::default()
                .borders(Borders::ALL)
                .border_style(border)
                .title(format!(" {} ", lang.t(Msg::LanguagePickTitle))),
        )
        .highlight_style(Style::default());
    let mut state = ListState::default().with_selected(Some(app.language_picker_index));
    f.render_stateful_widget(list, area, &mut state);
}

/// Mağaza kategorileri panelini çizer.
fn draw_store_categories(f: &mut Frame, app: &App, area: Rect) {
    let pal = palette(app);
    let items: Vec<ListItem> = STORE_CATEGORIES
        .iter()
        .enumerate()
        .map(|(i, cat)| {
            let count = app.store.by_category(cat).len();
            let selected = i == app.store_category_index;
            let focused = selected && app.focus == PanelFocus::StoreCategory;
            let style = if focused {
                Style::default()
                    .fg(pal.accent_on)
                    .bg(pal.accent)
                    .add_modifier(Modifier::BOLD)
            } else if selected {
                Style::default().fg(pal.accent)
            } else if count == 0 {
                Style::default().fg(pal.muted)
            } else {
                Style::default().fg(pal.text)
            };
            let prefix = if selected { "▸ " } else { "  " };
            // Panelin iç genişliği (kenarlıklar düşülmüş) ve "▸ " öneki
            // hesaba katılır; kategori adı ile sayı birlikte sığmalıdır.
            let label = truncate(
                &format!("{} ({count})", app.ui_lang().store_category(cat)),
                area.width.saturating_sub(4) as usize,
            );
            ListItem::new(Line::from(vec![
                Span::styled(prefix, Style::default().add_modifier(Modifier::BOLD)),
                Span::styled(label, style),
            ]))
        })
        .collect();

    let border = if app.focus == PanelFocus::StoreCategory {
        Style::default().fg(pal.accent)
    } else {
        Style::default().fg(pal.muted)
    };
    let list = List::new(items)
        .block(
            Block::default()
                .borders(Borders::ALL)
                .border_style(border)
                .title(format!(" {} ", app.ui_lang().t(Msg::StoreCategories))),
        )
        .highlight_style(Style::default());
    let mut state = ListState::default().with_selected(Some(app.store_category_index));
    f.render_stateful_widget(list, area, &mut state);
}

/// Mağaza uygulama listesi panelini çizer.
fn draw_store_apps(f: &mut Frame, app: &App, area: Rect) {
    let pal = palette(app);
    let apps = app.filtered_store_apps();
    let inner_width = area.width.saturating_sub(2) as usize;
    let items: Vec<ListItem> = apps
        .iter()
        .enumerate()
        .map(|(i, entry)| {
            let selected = i == app.store_app_index;
            let focused = selected && app.focus == PanelFocus::StoreApp;
            let style = row_style(pal, selected, focused);
            let prefix = if selected { "▸ " } else { "  " };

            // Durum işareti: yeni sürüm / PM güncellemesi varsa ↑, kuruluysa ✓.
            let has_update = app.store_has_pending_update(&entry.id);
            let (marker, marker_style) = if has_update {
                ("↑ ", Style::default().fg(pal.warn))
            } else if app.store_status(&entry.id) == crate::detection::InstalledStatus::Installed {
                ("✓ ", Style::default().fg(pal.success))
            } else {
                ("· ", pal.dim())
            };

            // Ad tam yazılır; yer kalırsa kısa açıklama soluk renkte eklenir.
            let name_w = inner_width.saturating_sub(4);
            let name = truncate(&entry.name, name_w);
            let desc_w = name_w.saturating_sub(name.chars().count() + 2);
            let desc = if desc_w >= 8 && !entry.description.trim().is_empty() {
                format!("  {}", truncate(entry.description.trim(), desc_w))
            } else {
                String::new()
            };
            let desc_style = if focused { style } else { pal.dim() };
            // Seçimde marker da aynı dolguya otursun.
            let mark_style = if focused { style } else { marker_style };
            let prefix_style = if focused {
                style
            } else {
                Style::default().add_modifier(Modifier::BOLD).fg(pal.accent)
            };
            ListItem::new(Line::from(vec![
                Span::styled(prefix, prefix_style),
                Span::styled(marker, mark_style),
                Span::styled(name, style.add_modifier(Modifier::BOLD)),
                Span::styled(desc, desc_style),
            ]))
        })
        .collect();

    let title = if !app.search_query.is_empty() {
        format!(
            " 🔍 '{}' ({}) ",
            truncate(&app.search_query, 20),
            apps.len()
        )
    } else {
        format!(
            " {} ({}) ",
            truncate(
                app.ui_lang().store_category(app.selected_store_category()),
                20
            ),
            apps.len()
        )
    };

    let border = pal.border_style(app.focus == PanelFocus::StoreApp);
    let list = List::new(items).block(
        Block::default()
            .borders(Borders::ALL)
            .border_style(border)
            .title(title),
    );
    let mut state = ListState::default();
    if !apps.is_empty() {
        state.select(Some(app.store_app_index.min(apps.len() - 1)));
    }
    f.render_stateful_widget(list, area, &mut state);
}

/// Bir araç satırındaki sabit sütun sayısı
/// (vurgu işareti 2 + favori 1 + boşluk 1 + durum 1 + boşluk 1).
/// Testlerin toplamı yeniden hesaplarken kullandığı doğrulama değeridir.
pub const TOOL_ROW_FIXED_WIDTH: usize = 6;

/// Liste satırında ada ayrılan genişlik (açıklama liste satırında yok;
/// detay paneli taşır). `inner` kenarlıklar hariç sütun sayısıdır.
pub fn tool_row_name_width(inner: usize, max_width: usize) -> usize {
    if inner < TOOL_ROW_FIXED_WIDTH {
        return 0;
    }
    let free = inner - TOOL_ROW_FIXED_WIDTH;
    free.min(max_width)
}

/// Geriye dönük test uyumu: açıklama sütunu her zaman 0 (liste satırında yok).
pub fn tool_row_widths(inner: usize, max_width: usize) -> (usize, usize) {
    (tool_row_name_width(inner, max_width), 0)
}

fn draw_tools(f: &mut Frame, app: &App, area: Rect) {
    let pal = palette(app);
    let tools = app.filtered_tools();
    // Kenarlıklar (2 sütun) satır içeriğine dahil değildir.
    let inner_width = area.width.saturating_sub(2) as usize;
    // highlight_symbol ("▸ ") 2 sütun kaplar; ada kalan yer.
    let name_width = tool_row_name_width(
        inner_width,
        inner_width.saturating_sub(TOOL_ROW_FIXED_WIDTH),
    );
    let hits = tool_list_hits(app);

    let items: Vec<ListItem> = hits
        .iter()
        .map(|hit| {
            let ToolListHit::Tool(idx) = *hit;
            let entry = tools[idx];
            let fav = if entry.favorite { "★" } else { "☆" };
            let name = truncate(&entry.name, name_width.max(1));
            let st = match entry.status {
                InstalledStatus::Installed => pal.success,
                InstalledStatus::Missing => pal.error,
                InstalledStatus::Unknown => pal.warn,
            };
            ListItem::new(Line::from(vec![
                Span::styled(fav, Style::default().fg(pal.warn)),
                Span::raw(" "),
                Span::styled(entry.status.symbol(), Style::default().fg(st)),
                Span::raw(" "),
                Span::styled(
                    name,
                    Style::default().fg(pal.accent).add_modifier(Modifier::BOLD),
                ),
            ]))
        })
        .collect();

    let mut state = ListState::default();
    if let Some(sel) = tool_list_selected_visual(app) {
        state.select(Some(sel));
    }

    let lang = app.ui_lang();
    let category_label = app
        .selected_category()
        .map(|c| lang.catalog_category(c))
        .unwrap_or("");
    let title = if !app.search_query.is_empty() {
        format!(
            " 🔍 '{}' ({}) ",
            truncate(&app.search_query, 20),
            tools.len()
        )
    } else if app.favorite_only {
        format!(" ★ {} ({}) ", lang.t(Msg::Favorites), tools.len())
    } else {
        format!(
            " {} ({}) ",
            truncate(category_label, area.width.saturating_sub(26) as usize),
            tools.len()
        )
    };

    let border = pal.border_style(app.focus == PanelFocus::Tool);

    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(border)
        .title(truncate(&title, area.width.saturating_sub(2) as usize));

    if tools.is_empty() {
        let empty = if app.favorite_only {
            lang.t(Msg::EmptyToolsFavorites)
        } else if !app.search_query.is_empty() {
            lang.t(Msg::EmptyToolsSearch)
        } else {
            lang.t(Msg::EmptyToolsCategory)
        };
        let para = Paragraph::new(Line::from(Span::styled(empty, pal.dim())))
            .wrap(Wrap { trim: true })
            .block(block);
        f.render_widget(para, area);
        return;
    }

    let list = List::new(items)
        .block(block)
        .highlight_style(pal.selection())
        .highlight_symbol("▸ ");
    f.render_stateful_widget(list, area, &mut state);
}

/// Mağaza sağ detay paneli (geniş dört sütun düzeni).
fn draw_store_detail_panel(f: &mut Frame, app: &App, area: Rect) {
    let lang = app.ui_lang();
    let pal = palette(app);
    let focused = app.focus == PanelFocus::StoreDetail;
    let border = pal.border_style(focused);
    let lines = store_detail_lines(app, area);
    let detail = Paragraph::new(lines).wrap(Wrap { trim: true }).block(
        Block::default()
            .borders(Borders::ALL)
            .border_style(border)
            .title(format!(" {} ", lang.t(Msg::StoreDetail))),
    );
    f.render_widget(detail, area);
}

fn draw_commands_detail_panel(f: &mut Frame, app: &App, area: Rect) {
    let pal = palette(app);
    let focused = app.focus == PanelFocus::CommandsDetail;
    let border = pal.border_style(focused);
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(border)
        .title(guide_detail::detail_panel_title(app));
    render_commands_detail(f, app, area, block);
}

/// Konu Rehberi iki sütuna bölünür mü? (iç genişlik eşiği)
pub const TOPIC_TWO_COLUMN_MIN_WIDTH: u16 = 120;

/// Seçili Konu Rehberi konusu (konu listesi görünürken).
fn selected_topic_concept(app: &App) -> Option<&crate::commands::ConceptEntry> {
    if app.commands_mode == CommandsBrowseMode::ServerSecurity
        || !app.commands_list_shows_concepts()
    {
        return None;
    }
    let concepts = app.filtered_concepts();
    concepts
        .get(
            app.commands_entry_index
                .min(concepts.len().saturating_sub(1)),
        )
        .copied()
}

/// Komut / konu detayını çizer; kaydırmayı içerik sonunda durdurur.
///
/// Geniş alanda Konu Rehberi iki sütundur: solda anlatım + komut tablosu,
/// sağda örnekler + ipuçları. İki sütun aynı ofsetle kayar.
fn render_commands_detail(f: &mut Frame, app: &App, area: Rect, block: Block<'_>) {
    let inner = block.inner(area);
    f.render_widget(block, area);
    if inner.width == 0 || inner.height == 0 {
        app.commands_detail_scroll_max.set(0);
        return;
    }
    let two_col = inner.width >= TOPIC_TWO_COLUMN_MIN_WIDTH;
    if let (true, Some(concept)) = (two_col, selected_topic_concept(app)) {
        let cols = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([
                Constraint::Percentage(52),
                Constraint::Length(3),
                Constraint::Min(10),
            ])
            .split(inner);
        let (main, side) = guide_detail::topic_guide_columns(
            app,
            concept,
            cols[0].width.saturating_sub(1).max(12) as usize,
            cols[2].width.saturating_sub(1).max(12) as usize,
        );
        let left = Paragraph::new(main).wrap(Wrap { trim: false });
        let right = Paragraph::new(side).wrap(Wrap { trim: false });
        let total = left
            .line_count(cols[0].width)
            .max(right.line_count(cols[2].width));
        let max = total
            .saturating_sub(inner.height as usize)
            .min(u16::MAX as usize) as u16;
        app.commands_detail_scroll_max.set(max);
        let scroll = app.commands_detail_scroll.min(max);
        f.render_widget(left.scroll((scroll, 0)), cols[0]);
        f.render_widget(right.scroll((scroll, 0)), cols[2]);
        let pal = palette(app);
        let divider = Block::default()
            .borders(Borders::LEFT)
            .border_style(Style::default().fg(pal.muted));
        let mut div_area = cols[1];
        div_area.x = div_area.x.saturating_add(1);
        div_area.width = 1;
        f.render_widget(divider, div_area);
        return;
    }
    let wrap_w = inner.width.saturating_sub(2).max(12) as usize;
    let lines = commands_detail_lines(app, wrap_w);
    let para = Paragraph::new(lines).wrap(Wrap { trim: false });
    let total = para.line_count(inner.width);
    let max = total
        .saturating_sub(inner.height as usize)
        .min(u16::MAX as usize) as u16;
    app.commands_detail_scroll_max.set(max);
    let scroll = app.commands_detail_scroll.min(max);
    f.render_widget(para.scroll((scroll, 0)), inner);
}

fn draw_detail(f: &mut Frame, app: &App, area: Rect) {
    // Geniş mağaza / Komut Rehberi sağ-detayında alt şerit boş bırakılır.
    if area.height == 0 {
        return;
    }
    let lang = app.ui_lang();
    if app.tab == Tab::Commands {
        let block = Block::default()
            .borders(Borders::TOP)
            .title(guide_detail::detail_panel_title(app));
        render_commands_detail(f, app, area, block);
        return;
    }
    if app.tab == Tab::Store {
        let lines = store_detail_lines(app, area);
        let detail = Paragraph::new(lines).wrap(Wrap { trim: true }).block(
            Block::default()
                .borders(Borders::TOP)
                .title(format!(" {} ", lang.t(Msg::StoreDetail))),
        );
        f.render_widget(detail, area);
        return;
    }

    // AI aksiyonları modal popup'ta; burası yalnızca Detay.
    draw_tool_detail_info(f, app, area, false);
}

fn commands_detail_lines(app: &App, wrap_w: usize) -> Vec<Line<'static>> {
    let card_strip = app.tab == Tab::Commands
        && app.commands_mode.is_quick_reference()
        && app.commands_quick_card;
    use crate::commands::{CommandsBrowseMode, CommandsSource, RiskLevel, VerificationStatus};
    let lang = app.ui_lang();
    let lang_id = lang.id();
    let pal = palette(app);
    let mut lines = Vec::new();
    let wrap_w = wrap_w.max(12);

    if app.commands_mode == CommandsBrowseMode::ServerSecurity {
        return checklist_detail_lines(app);
    }

    if app.commands_list_shows_concepts() {
        let concepts = app.filtered_concepts();
        let Some(concept) = concepts
            .get(
                app.commands_entry_index
                    .min(concepts.len().saturating_sub(1)),
            )
            .copied()
        else {
            lines.push(Line::from(lang.t(Msg::CommandsNoTopicSelected).to_string()));
            return lines;
        };
        return guide_detail::topic_guide_lines(app, concept, wrap_w);
    }

    if app.commands_list_shows_tasks() {
        let tasks = app.filtered_tasks();
        let Some(task) = tasks
            .get(app.commands_entry_index.min(tasks.len().saturating_sub(1)))
            .copied()
        else {
            lines.push(Line::from(lang.t(Msg::CommandsNoTaskSelected).to_string()));
            return lines;
        };
        lines.push(Line::from(Span::styled(
            task.name.pick(lang_id).to_string(),
            Style::default().add_modifier(Modifier::BOLD).fg(pal.accent),
        )));
        lines.push(Line::from(format!(
            "{} · {}",
            lang.bank_category(&task.category),
            task.verification.status.as_str()
        )));
        if task.verification.status == VerificationStatus::Draft {
            lines.push(Line::from(Span::styled(
                lang.t(Msg::CommandsDraftGuideWarn).to_string(),
                Style::default().fg(pal.warn),
            )));
        }
        lines.push(Line::from(Span::styled(
            format!("{}:", lang.t(Msg::CommandsPurpose)),
            Style::default().add_modifier(Modifier::BOLD),
        )));
        let summary = task.summary.pick(lang_id);
        if !summary.is_empty() {
            lines.push(Line::from(summary.to_string()));
        }
        let mut best: Option<(&str, RiskLevel, &str, bool)> = None;
        for impl_ in &task.implementations {
            for ex in &impl_.examples {
                let better = match best {
                    None => true,
                    Some((_, r, _, _)) => (ex.risk as u8) < (r as u8),
                };
                if better {
                    let expl = ex.explanation.pick(lang_id);
                    best = Some((
                        ex.command.as_str(),
                        ex.risk,
                        expl,
                        ex.requires_elevated || ex.privilege.as_deref() == Some("elevated"),
                    ));
                }
            }
        }
        if let Some((cmd, risk, expl, elev)) = best {
            lines.push(Line::from(Span::styled(
                format!("{}:", lang.t(Msg::CommandsSafeExample)),
                Style::default().add_modifier(Modifier::BOLD),
            )));
            lines.push(Line::from(highlight_shell_prefixed("  ", cmd, pal)));
            lines.push(Line::from(vec![
                Span::raw("  "),
                Span::styled(
                    risk.label(lang_id).to_string(),
                    Style::default().fg(risk_color(pal, risk)),
                ),
            ]));
            if elev {
                lines.push(Line::from(Span::styled(
                    lang.t(Msg::CommandsElevated).to_string(),
                    Style::default().fg(pal.warn),
                )));
            }
            if !expl.is_empty() {
                lines.push(Line::from(Span::styled(
                    format!("{}:", lang.t(Msg::CommandsExpectedEffect)),
                    Style::default().add_modifier(Modifier::BOLD),
                )));
                lines.push(Line::from(format!("  {expl}")));
            }
        }
        if !task.related_commands.is_empty() {
            lines.push(Line::from(format!(
                "{}: {}",
                lang.t(Msg::CommandsRelated),
                task.related_commands.join(", ")
            )));
        }
        lines.push(Line::from(Span::styled(
            lang.t(Msg::CommandsTaskEnterHint).to_string(),
            Style::default().fg(pal.muted),
        )));
        return lines;
    }

    match app.commands_source() {
        CommandsSource::Bank => {
            let cmds = app.filtered_bank_commands();
            let Some(cmd) = cmds
                .get(app.commands_entry_index.min(cmds.len().saturating_sub(1)))
                .copied()
            else {
                lines.push(Line::from(lang.t(Msg::NoCommandSelected).to_string()));
                return lines;
            };
            let fav = if app.is_command_favorite(&cmd.id) {
                "★ "
            } else {
                ""
            };
            return guide_detail::command_detail_lines(app, cmd, wrap_w, fav, card_strip);
        }
        CommandsSource::Local => {
            let ents = app.filtered_local_commands();
            let Some(ent) = ents
                .get(app.commands_entry_index.min(ents.len().saturating_sub(1)))
                .copied()
            else {
                lines.push(Line::from(lang.t(Msg::EmptyLocalCommands).to_string()));
                return lines;
            };
            lines.push(Line::from(Span::styled(
                ent.name.clone(),
                Style::default()
                    .add_modifier(Modifier::BOLD | Modifier::UNDERLINED)
                    .fg(pal.accent),
            )));
            lines.push(Line::from(ent.path.clone()));
            lines.push(Line::from(Span::styled(
                format!("{}:", lang.t(Msg::CommandsPurpose)),
                Style::default().add_modifier(Modifier::BOLD),
            )));
            lines.push(Line::from(lang.t(Msg::CommandsLocalPurpose).to_string()));
            lines.push(Line::from(format!(
                "source={} · kind={}",
                ent.source.as_str(),
                crate::commands::LOCAL_KIND
            )));
            match &ent.bank_id {
                Some(id) => {
                    let match_label = ent.bank_match.as_deref().unwrap_or("match");
                    lines.push(Line::from(
                        lang.t(Msg::CommandsLocalBankMatch)
                            .replace("{id}", id)
                            .replace("{match}", match_label),
                    ));
                    lines.push(Line::from(Span::styled(
                        lang.t(Msg::CommandsLocalNoVerify).to_string(),
                        Style::default().fg(pal.warn),
                    )));
                }
                None => {
                    lines.push(Line::from(lang.t(Msg::CommandsLocalNoCatalog).to_string()));
                    lines.push(Line::from(lang.t(Msg::CommandsLocalNoBank).to_string()));
                }
            }
            lines.push(Line::from(Span::styled(
                lang.t(Msg::CommandsPathPresenceNote).to_string(),
                Style::default().fg(pal.warn),
            )));
            lines.push(Line::from(Span::styled(
                lang.t(Msg::CommandsPathNeCatalog).to_string(),
                Style::default().fg(pal.muted),
            )));
            lines.push(Line::from(Span::styled(
                lang.t(Msg::CommandsLocalFooter).to_string(),
                Style::default().fg(pal.muted),
            )));
        }
    }
    lines
}

fn checklist_detail_lines(app: &App) -> Vec<Line<'static>> {
    let lang = app.ui_lang();
    let lang_id = lang.id();
    let pal = palette(app);
    let mut lines = Vec::new();
    let steps = app.filtered_checklist_steps();
    let Some(step) = steps
        .get(app.commands_entry_index.min(steps.len().saturating_sub(1)))
        .cloned()
    else {
        lines.push(Line::from(lang.t(Msg::EmptyCommandsCategory).to_string()));
        return lines;
    };
    let st = app.checklist_step_state(&step);
    lines.push(Line::from(Span::styled(
        step.title.pick(lang_id).to_string(),
        Style::default()
            .add_modifier(Modifier::BOLD | Modifier::UNDERLINED)
            .fg(pal.accent),
    )));
    lines.push(Line::from(vec![
        Span::raw(format!("{} ", st.marker())),
        Span::styled(
            st.label(lang_id).to_string(),
            Style::default().fg(pal.search),
        ),
        Span::raw(" · "),
        Span::styled(
            step.risk.label(lang_id).to_string(),
            Style::default()
                .fg(risk_color(pal, step.risk))
                .add_modifier(Modifier::BOLD),
        ),
    ]));
    lines.push(Line::from(Span::styled(
        format!(
            "{}: {}",
            lang.t(Msg::CommandsChecklistTargetActive),
            app.checklist_target_display_name()
        ),
        Style::default().fg(pal.muted),
    )));
    lines.push(Line::from(Span::styled(
        lang.t(Msg::CommandsChecklistNeverScan).to_string(),
        Style::default().fg(pal.warn),
    )));

    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(
        format!("{}:", lang.t(Msg::CommandsPurpose)),
        Style::default().add_modifier(Modifier::BOLD),
    )));
    let summary = step.summary.pick(lang_id);
    if !summary.is_empty() {
        lines.push(Line::from(summary.to_string()));
    }

    let diag = step.diagnosis.pick(lang_id);
    if !diag.is_empty() {
        lines.push(Line::from(""));
        lines.push(Line::from(Span::styled(
            format!("{}:", lang.t(Msg::CommandsDiagnosis)),
            Style::default().add_modifier(Modifier::BOLD),
        )));
        lines.push(Line::from(format!("  {diag}")));
    }

    let matched = crate::commands::select_checklist_examples(&step.examples, &app.commands_filters);
    lines.push(Line::from(""));
    if matched.is_empty() {
        lines.push(Line::from(Span::styled(
            format!("{}:", lang.t(Msg::CommandsSafeExample)),
            Style::default().add_modifier(Modifier::BOLD),
        )));
        let filter_hint = app.commands_filters.summary_chips().join(" ");
        let msg = if filter_hint.is_empty() {
            lang.t(Msg::CommandsChecklistNoExample).to_string()
        } else {
            format!(
                "{} ({filter_hint})",
                lang.t(Msg::CommandsChecklistNoExample)
            )
        };
        lines.push(Line::from(Span::styled(
            format!("  {msg}"),
            Style::default().fg(pal.warn),
        )));
    } else {
        lines.push(Line::from(Span::styled(
            format!("{}:", lang.t(Msg::CommandsSafeExample)),
            Style::default().add_modifier(Modifier::BOLD),
        )));
        for (idx, view) in matched.iter().enumerate() {
            let ex = &view.example;
            if idx > 0 {
                lines.push(Line::from(""));
            }
            let mut meta: Vec<String> = Vec::new();
            if !view.platforms.is_empty() {
                meta.push(view.platforms.join("/"));
            }
            if let Some(ref sh) = ex.shell {
                if !sh.is_empty() {
                    meta.push(sh.clone());
                }
            }
            if !view.distributions.is_empty() {
                meta.push(view.distributions.join("/"));
            }
            if !meta.is_empty() {
                lines.push(Line::from(Span::styled(
                    format!("  [{}]", meta.join(" · ")),
                    Style::default().fg(pal.muted),
                )));
            }
            let title = ex.title.pick(lang_id);
            if !title.is_empty() {
                lines.push(Line::from(format!("  · {title}")));
            }
            lines.push(Line::from(highlight_shell_prefixed("  ", &ex.command, pal)));
            if !ex.warnings.is_empty() {
                for w in &ex.warnings {
                    let text = w.pick(lang_id);
                    if !text.is_empty() {
                        lines.push(Line::from(Span::styled(
                            format!("  ! {text}"),
                            Style::default().fg(pal.warn),
                        )));
                    }
                }
            }
            let expl = ex.explanation.pick(lang_id);
            if !expl.is_empty() {
                lines.push(Line::from(Span::styled(
                    format!("{}:", lang.t(Msg::CommandsExpectedEffect)),
                    Style::default().add_modifier(Modifier::BOLD),
                )));
                lines.push(Line::from(format!("  {expl}")));
            }
        }
    }

    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(
        format!("{}:", lang.t(Msg::CommandsSideEffects)),
        Style::default().add_modifier(Modifier::BOLD),
    )));
    if step.requires_elevated {
        lines.push(Line::from(Span::styled(
            format!("  sudo: {}", lang.t(Msg::CommandsElevated)),
            Style::default().fg(pal.warn),
        )));
    } else {
        lines.push(Line::from(format!(
            "  {}",
            lang.t(Msg::CommandsSudoNotNeeded)
        )));
    }

    let rb = step.rollback.pick(lang_id);
    if !rb.is_empty() {
        lines.push(Line::from(Span::styled(
            format!("{}:", lang.t(Msg::CommandsRollback)),
            Style::default().add_modifier(Modifier::BOLD),
        )));
        lines.push(Line::from(format!("  {rb}")));
    }

    if !step.related_commands.is_empty() {
        lines.push(Line::from(format!(
            "{}: {}",
            lang.t(Msg::CommandsRelated),
            step.related_commands.join(", ")
        )));
    }
    if !step.operating_systems.is_empty() || !step.platforms.is_empty() {
        let os = if step.operating_systems.is_empty() {
            step.platforms.join("/")
        } else {
            step.operating_systems.join("/")
        };
        lines.push(Line::from(format!(
            "{}: {os}",
            lang.t(Msg::CommandsPlatforms)
        )));
    }

    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(
        lang.t(Msg::CommandsChecklistHint).to_string(),
        Style::default().fg(pal.muted),
    )));
    lines.push(Line::from(Span::styled(
        lang.t(Msg::CommandsNeverAutorun).to_string(),
        Style::default().fg(pal.muted),
    )));
    lines
}

fn draw_tool_detail_info(f: &mut Frame, app: &App, area: Rect, side_panel: bool) {
    let lang = app.ui_lang();
    let pal = palette(app);
    let focused = app.focus == PanelFocus::ToolDetail;
    let border = if focused {
        Style::default().fg(Color::Cyan)
    } else {
        Style::default().fg(pal.muted)
    };
    let lines = tool_detail_info_lines(app, area);
    let block = if side_panel {
        Block::default()
            .borders(Borders::ALL)
            .border_style(border)
            .title(format!(" {} ", lang.t(Msg::ToolDetail)))
    } else {
        Block::default()
            .borders(Borders::TOP)
            .border_style(border)
            .title(format!(" {} ", lang.t(Msg::ToolDetail)))
    };
    let detail = Paragraph::new(lines).wrap(Wrap { trim: true }).block(block);
    f.render_widget(detail, area);
}

fn tool_detail_info_lines<'a>(app: &'a App, area: Rect) -> Vec<Line<'a>> {
    let Some(entry) = app.selected_tool() else {
        return vec![Line::from(Span::styled(
            app.ui_lang().t(Msg::NoToolSelected),
            Style::default().fg(Color::DarkGray),
        ))];
    };
    let mut lines: Vec<Line> = Vec::new();
    let inner_w = area.width.saturating_sub(4) as usize;
    let link_focus = app.focus == crate::app::PanelFocus::ToolDetail;
    let links = tool_detail_links(app);
    let update_offer = app.selected_tool_update_offer();

    // Mağaza detayıyla aynı metin: eşleşen store kaydının açıklaması (id / ikili).
    let store_match = crate::store::sync::find_store_for_catalog_tool(
        app.store.entries(),
        &entry.id,
        &entry.executable,
        &entry.args,
    );
    let description =
        crate::store::sync::detail_description_for_tool(&entry.description, store_match);

    // 1) Ad / kategori / açıklama
    lines.push(Line::from(Span::styled(
        entry.name.clone(),
        Style::default().add_modifier(Modifier::BOLD),
    )));
    let lang = app.ui_lang();
    lines.push(Line::from(vec![
        Span::styled(
            format!("{}: ", lang.t(Msg::CategoryLabel)),
            Style::default().fg(Color::DarkGray),
        ),
        Span::styled(
            lang.catalog_category(&entry.category).to_string(),
            Style::default().fg(Color::Cyan),
        ),
    ]));

    let desc = description.trim();
    if desc.is_empty() {
        lines.push(Line::from(Span::styled(
            "Bu uygulama için katalog açıklaması yok.",
            Style::default().fg(Color::DarkGray),
        )));
    } else {
        for part in wrap_text(desc, inner_w) {
            lines.push(Line::from(Span::styled(
                part,
                Style::default().fg(Color::Gray),
            )));
        }
    }

    // 2) Durum / yol (+ komut)
    let status_line = match &entry.resolved_path {
        Some(path) => format!("{} Kurulu — {}", entry.status.symbol(), path.display()),
        None => format!(
            "{} {} — program: {}",
            entry.status.symbol(),
            entry.status.label(),
            entry.executable
        ),
    };
    lines.push(Line::from(Span::styled(
        truncate(&status_line, inner_w.max(1)),
        Style::default().fg(status_color(entry.status)),
    )));

    let cmd = if entry.args.is_empty() {
        entry.executable.clone()
    } else {
        format!("{} {}", entry.executable, entry.args.join(" "))
    };
    lines.push(Line::from(vec![
        Span::styled(
            format!("{} ", lang.t(Msg::LabelCommand)),
            Style::default().fg(Color::DarkGray),
        ),
        Span::styled(
            truncate(&cmd, inner_w.saturating_sub(7).max(1)),
            Style::default().fg(Color::White),
        ),
    ]));

    // 2b) Komut Rehberi'nde kartı varsa: K ile o karta geçilir.
    if let Some(cmd) = app.bank_command_for_tool(entry) {
        let head = format!("{}: ", lang.t(Msg::ToolCommandCard));
        let hint = format!(" · {}", lang.t(Msg::ToolCommandCardHint));
        lines.push(Line::from(vec![
            Span::styled(head, Style::default().fg(Color::DarkGray)),
            Span::styled(
                cmd.name.clone(),
                Style::default()
                    .fg(Color::Magenta)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(hint, Style::default().fg(Color::DarkGray)),
        ]));
    }

    // 3) Bağlantılar (özel alan veya güvenilir Mağaza; uydurma yok)
    if !links.is_empty() {
        lines.push(Line::from(""));
        for (i, link) in links.iter().enumerate() {
            let selected = link_focus && app.tool_detail_focus_is_link(i);
            let style = if selected {
                Style::default()
                    .fg(Color::Black)
                    .bg(Color::Cyan)
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::default()
                    .fg(Color::Blue)
                    .add_modifier(Modifier::UNDERLINED)
            };
            let mark = if selected { "▸ " } else { "  " };
            lines.push(Line::from(vec![
                Span::styled(mark, Style::default().add_modifier(Modifier::BOLD)),
                Span::styled(
                    format!("{}: ", link.label),
                    Style::default().fg(Color::DarkGray),
                ),
                Span::styled(
                    truncate(
                        &link.url,
                        inner_w.saturating_sub(link.label.len() + 4).max(1),
                    ),
                    style,
                ),
            ]));
        }
        lines.push(Line::from(Span::styled(
            lang.t(Msg::LinkOpenHint),
            Style::default().fg(Color::DarkGray),
        )));
    }

    // 3b) GitHub yıldız — yalnızca doğrulanmış release.repo / repository_url / repo_url
    if let Some(repo) =
        crate::store::stars::verified_repo_for_tool(entry.repo_url.as_deref(), store_match)
    {
        let line = crate::store::stars::stars_display_line(&app.github_stars_cache, &repo.key());
        lines.push(Line::from(Span::styled(
            truncate(&line, inner_w.max(1)),
            Style::default().fg(Color::Yellow),
        )));
    }

    // 4) Kaynak / sürüm (Mağaza eşleşmesi varsa; yoksa katalog notu)
    if let Some(store) = store_match {
        lines.push(Line::from(vec![
            Span::styled(
                format!("{} ", lang.t(Msg::LabelInstall)),
                Style::default().fg(Color::DarkGray),
            ),
            Span::styled(
                truncate(
                    store.install_method.label(),
                    inner_w.saturating_sub(10).max(1),
                ),
                Style::default().fg(Color::Yellow),
            ),
        ]));
        lines.push(Line::from(vec![
            Span::styled(
                format!("{} ", lang.t(Msg::LabelVersion)),
                Style::default().fg(Color::DarkGray),
            ),
            Span::styled(
                store.version.as_deref().unwrap_or(lang.t(Msg::Unspecified)),
                Style::default().fg(Color::White),
            ),
        ]));
        if links.is_empty() {
            let source = store.source.trim();
            if !source.is_empty() {
                lines.push(Line::from(vec![
                    Span::styled(
                        format!("{} ", lang.t(Msg::LabelSource)),
                        Style::default().fg(Color::DarkGray),
                    ),
                    Span::styled(
                        truncate(source, inner_w.saturating_sub(10).max(1)),
                        Style::default().fg(Color::White),
                    ),
                ]));
            }
        }
    }

    if let Some(notes) = store_match
        .and_then(|e| e.install_notes.as_deref())
        .map(str::trim)
        .filter(|n| !n.is_empty())
    {
        lines.push(Line::from(""));
        lines.push(Line::from(Span::styled(
            lang.t(Msg::LabelNotes),
            Style::default()
                .fg(Color::DarkGray)
                .add_modifier(Modifier::BOLD),
        )));
        for part in wrap_text(notes, inner_w) {
            lines.push(Line::from(Span::styled(
                part,
                Style::default().fg(Color::Yellow),
            )));
        }
    }

    // 5) Örnekler
    let examples = enriched_tool_examples(entry);
    if !examples.is_empty() {
        lines.push(Line::from(""));
        lines.push(Line::from(Span::styled(
            lang.t(Msg::LabelUsageExamples),
            Style::default()
                .fg(Color::DarkGray)
                .add_modifier(Modifier::BOLD),
        )));
        for (i, example) in examples.iter().enumerate() {
            let bullet = if i % 2 == 0 { "▸ " } else { "• " };
            for (li, part) in wrap_text(example, inner_w.saturating_sub(2).max(1))
                .into_iter()
                .enumerate()
            {
                let prefix = if li == 0 { bullet } else { "  " };
                lines.push(Line::from(vec![
                    Span::styled(prefix, Style::default().fg(Color::DarkGray)),
                    Span::styled(part, Style::default().fg(Color::White)),
                ]));
            }
        }
    }

    if let Some(info) = &entry.setup_info {
        lines.push(Line::from(""));
        for part in wrap_text(info, inner_w) {
            lines.push(Line::from(Span::styled(
                part,
                Style::default().fg(Color::Yellow),
            )));
        }
    }

    // 6) Güncelle — yalnızca güvenilir kurulum kaynağı / yöntemi biliniyorsa
    if let Some(offer) = update_offer.as_ref() {
        lines.push(Line::from(""));
        let selected = link_focus && app.tool_detail_focus_is_update();
        let style = if selected {
            Style::default()
                .fg(Color::Black)
                .bg(Color::Yellow)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default()
                .fg(Color::Yellow)
                .add_modifier(Modifier::BOLD)
        };
        let mark = if selected { "▸ " } else { "  " };
        let label = format!(
            "Güncelle — {}",
            truncate(&offer.full_command(), inner_w.saturating_sub(14).max(1))
        );
        lines.push(Line::from(vec![
            Span::styled(mark, Style::default().add_modifier(Modifier::BOLD)),
            Span::styled(label, style),
        ]));
        lines.push(Line::from(Span::styled(
            "Enter: onay modalı (tam komut). Sürüm probe otomatik çalışmaz.",
            Style::default().fg(Color::DarkGray),
        )));
    }

    lines
}

/// Katalog örneklerini zenginleştirir; seyrek listeleri çeşitlendirir.
fn enriched_tool_examples(entry: &crate::catalog::CatalogEntry) -> Vec<String> {
    let mut out: Vec<String> = entry
        .examples
        .iter()
        .map(|e| e.trim().to_string())
        .filter(|e| !e.is_empty())
        .collect();
    // Tek satırlık "yalnızca binary adı" örneklerini çeşitlendir.
    if out.len() <= 1 {
        let exe = entry.executable.as_str();
        let only_exe = out.len() == 1 && out[0] == exe;
        if out.is_empty() || only_exe {
            out.clear();
            out.extend(default_usage_examples(exe, &entry.category, &entry.name));
        }
    }
    // Çok kısa listelere yardım / tipik bayrak ekle (yinelenmesin).
    if out.len() < 3 {
        let help = format!("{exe} --help", exe = entry.executable);
        if !out
            .iter()
            .any(|e| e.contains("--help") || e.contains("help"))
        {
            out.push(format!("{help}   ← seçenekleri listeler"));
        }
    }
    out
}

/// Kurulu araç detayında boşluğu dolduran Türkçe kullanım satırları.
fn default_usage_examples(exe: &str, category: &str, name: &str) -> Vec<String> {
    let mut rows = vec![
        format!("{exe}   ← {name} arayüzünü açar"),
        format!("{exe} --help   ← yardım ve bayraklar"),
    ];
    let cat = category.to_lowercase();
    if cat.contains("ai") || cat.contains("kodlama") {
        rows.push(format!("{exe}   ← proje dizininde etkileşimli oturum"));
        rows.push("İpucu: Enter ile aksiyon modalından Devam et / Yardım seçilebilir.".into());
    } else if cat.contains("git") {
        rows.push(format!("{exe}   ← depo kökünde durum / commit TUI"));
        rows.push(format!("cd proje && {exe}   ← belirli depoda aç"));
    } else if cat.contains("dosya") || cat.contains("arama") {
        rows.push(format!("{exe} .   ← geçerli dizinde gez"));
        rows.push(format!("{exe} ~/Belgeler   ← klasör yolunu vererek aç"));
    } else if cat.contains("sistem") || cat.contains("kaynak") {
        rows.push(format!("{exe}   ← canlı kaynak grafikleri"));
        rows.push("İpucu: çıkmak için çoğu izleyicide q tuşu kullanılır.".into());
    } else if cat.contains("ağ") || cat.contains("network") {
        rows.push(format!("{exe}   ← canlı ağ görünümü"));
        rows.push(format!(
            "{exe} örnek.com   ← hedef vererek çalıştır (destekliyorsa)"
        ));
    } else if cat.contains("docker") || cat.contains("konteyner") {
        rows.push(format!("{exe}   ← konteyner / servis panosu"));
    } else {
        rows.push(format!(
            "Terminalde `{exe}` yazarak veya Nova’da Enter ile başlatın."
        ));
    }
    rows
}

/// Mağazada olmayan bir aracı önermek için kısa yol.
pub const STORE_SUBMIT_HINT: &str =
    "Aradığın araç yok mu? Öner: github.com/Teknoloji-Filozoflari/Nova-Store/issues/new/choose";

/// Detay panelindeki popülerlik satırı; bilgi yoksa `None`.
pub fn store_popularity_line(stars: Option<u64>, installs: Option<u64>) -> Option<String> {
    let mut parts = Vec::new();
    if let Some(n) = stars.filter(|n| *n > 0) {
        parts.push(format!("★ {} yıldız", crate::store::compact_count(n)));
    }
    if let Some(n) = installs.filter(|n| *n > 0) {
        parts.push(format!(
            "yılda {} kurulum (Homebrew)",
            crate::store::compact_count(n)
        ));
    }
    (!parts.is_empty()).then(|| parts.join(" · "))
}

/// Mağaza uygulamasının detay satırlarını üretir.
///
/// Kullanıcı §4 sırası (Kurulu ile hizalı): ad/kategori/açıklama → durum →
/// bağlantılar → yıldız → kaynak/sürüm/kurulum → notlar → güncelleme ipucu.
/// Yıldız yalnızca `release.repo` / `repository_url` doğrulandığında.
fn store_detail_lines<'a>(app: &'a App, area: Rect) -> Vec<Line<'a>> {
    let Some(entry) = app.selected_store_app() else {
        return vec![
            Line::from(Span::styled(
                app.ui_lang().t(Msg::NoStoreApp),
                Style::default().fg(Color::DarkGray),
            )),
            Line::from(""),
            Line::from(Span::styled(
                STORE_SUBMIT_HINT,
                Style::default().fg(Color::DarkGray),
            )),
        ];
    };

    let pal = palette(app);
    let inner_w = area.width.saturating_sub(4) as usize;
    let status = app.store_status(&entry.id);
    let installed = status == crate::detection::InstalledStatus::Installed;
    let has_update = app.store_has_pending_update(&entry.id);
    let pm_update = app.store_pm_update_for(&entry.id);
    let resolved_plan = if entry.install_method.is_package_manager() {
        crate::store::install::resolve_entry_install_plan(entry)
    } else {
        None
    };
    // Arch’ta yalnızca AUR’da olan paket: “pacman · A distro resmi” gösterme.
    let aur_only = if entry.install_method.is_package_manager() {
        crate::store::install::entry_aur_only(entry)
    } else {
        None
    };
    let links = store_detail_links(app);
    let link_focus = app.focus == crate::app::PanelFocus::StoreDetail;
    let lang = app.ui_lang();
    let section = |title: &'static str| {
        Line::from(Span::styled(
            title,
            Style::default().fg(pal.muted).add_modifier(Modifier::BOLD),
        ))
    };

    let mut lines: Vec<Line> = Vec::new();

    // 1) Başlık: ad + kategori, altında tek paragraf açıklama.
    lines.push(Line::from(vec![
        Span::styled(
            entry.name.clone(),
            Style::default().fg(pal.accent).add_modifier(Modifier::BOLD),
        ),
        Span::styled(
            format!("  · {}", lang.store_category(&entry.category)),
            Style::default().fg(pal.muted),
        ),
    ]));
    let desc = entry.description.trim();
    if desc.is_empty() {
        lines.push(Line::from(Span::styled(
            "Bu uygulama için katalog açıklaması yok.",
            Style::default().fg(pal.muted),
        )));
    } else {
        for part in wrap_text(desc, inner_w) {
            lines.push(Line::from(Span::styled(
                part,
                Style::default().fg(pal.text),
            )));
        }
    }
    lines.push(Line::from(""));

    // 2) Rozetler: durum · kurulum yolu · güven · lisans.
    let display_method = resolved_plan
        .as_ref()
        .map(|p| p.method)
        .unwrap_or(entry.install_method);
    let trust_class = entry.trust_class();
    let trust_color = match trust_class {
        crate::store::trust::TrustClass::A => pal.success,
        crate::store::trust::TrustClass::B => pal.accent,
        crate::store::trust::TrustClass::C => pal.warn,
        crate::store::trust::TrustClass::D => pal.muted,
    };
    let chip = |text: String, color: Color, strong: bool| {
        let mut style = Style::default().fg(color);
        if strong {
            style = Style::default()
                .fg(pal.accent_on)
                .bg(color)
                .add_modifier(Modifier::BOLD);
        }
        Span::styled(format!(" {text} "), style)
    };
    let (status_text, status_col) = if has_update {
        ("↑ Güncelleme var".to_string(), pal.warn)
    } else if installed {
        ("✓ Kurulu".to_string(), pal.success)
    } else {
        (format!("{} {}", status.symbol(), status.label()), pal.muted)
    };
    let chips = vec![
        chip(status_text, status_col, installed || has_update),
        Span::raw(" "),
        chip(
            if aur_only.is_some() {
                "AUR".to_string()
            } else {
                display_method.short_label().to_string()
            },
            pal.text,
            false,
        ),
        Span::raw(" "),
        if aur_only.is_some() {
            chip(
                "Güven: AUR · topluluk, Nova kurmaz".to_string(),
                pal.warn,
                false,
            )
        } else {
            chip(
                format!("Güven: {}", entry.trust_display().replace(" — ", " · ")),
                trust_color,
                false,
            )
        },
    ];
    lines.push(Line::from(chips));
    lines.push(Line::from(""));

    // 3) Eylemler: tuş kapakları (alt çubukla aynı tuşlar).
    let key = |k: &'static str, label: &'static str, color: Color| {
        vec![
            Span::styled(
                format!(" {k} "),
                Style::default()
                    .fg(pal.accent_on)
                    .bg(color)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(format!(" {label}   "), Style::default().fg(pal.text)),
        ]
    };
    let mut actions: Vec<Span> = Vec::new();
    if has_update {
        actions.extend(key("Enter", "Güncelle", pal.accent));
    } else if installed {
        actions.extend(key("Enter", "Seçenekler", pal.accent));
    } else if entry.install_method.is_installable() {
        actions.extend(key("Enter", "Kur", pal.accent));
    } else {
        actions.extend(key("Enter", "Kurulum yönergesi", pal.accent));
    }
    if !installed && app.store_try_argv().is_some() {
        actions.extend(key("d", "Dene", pal.success));
    }
    if !links.is_empty() {
        actions.extend(key("w", "Kaynak ↗", pal.text));
    }
    if installed {
        actions.extend(key("x", "Sil", pal.error));
    }
    actions.extend(key("u", "Denetle", pal.muted));
    lines.push(Line::from(actions));

    // 4) Ekstra komutlar (katalogdaki eylemler: devam et, yardım…).
    if let Some((_, extra)) = app.store_extra_actions() {
        lines.push(Line::from(""));
        lines.push(section("EKSTRA KOMUTLAR"));
        for (i, action) in extra.iter().take(9).enumerate() {
            let cmd = if action.args.is_empty() {
                entry.executable.clone()
            } else {
                format!("{} {}", entry.executable, action.args.join(" "))
            };
            let label_w = 24usize;
            lines.push(Line::from(vec![
                Span::styled(
                    format!(" {} ", i + 1),
                    Style::default()
                        .fg(pal.accent_on)
                        .bg(pal.accent)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::styled(
                    format!(" {:<label_w$}", truncate(&action.label, label_w)),
                    Style::default().fg(pal.text),
                ),
                Span::styled(
                    truncate(&cmd, inner_w.saturating_sub(label_w + 5).max(1)),
                    Style::default().fg(pal.path),
                ),
            ]));
        }
        if !installed {
            lines.push(Line::from(Span::styled(
                "   Kurulunca kullanılabilir.",
                Style::default().fg(pal.muted),
            )));
        }
    }

    // 5) Kaynak bağlantıları
    lines.push(Line::from(""));
    lines.push(section("KAYNAK"));
    // 3) Proje bağlantıları
    if links.is_empty() {
        lines.push(Line::from(vec![
            Span::styled(
                format!("{} ", lang.t(Msg::LabelSource)),
                Style::default().fg(Color::DarkGray),
            ),
            Span::styled(
                truncate(&entry.source, inner_w.saturating_sub(10).max(1)),
                Style::default().fg(Color::White),
            ),
        ]));
    } else {
        for (i, link) in links.iter().enumerate() {
            let selected = link_focus && i == app.store_detail_link_index;
            let style = if selected {
                Style::default()
                    .fg(Color::Black)
                    .bg(Color::Cyan)
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::default()
                    .fg(Color::Blue)
                    .add_modifier(Modifier::UNDERLINED)
            };
            let mark = if selected { "▸ " } else { "  " };
            lines.push(Line::from(vec![
                Span::styled(mark, Style::default().add_modifier(Modifier::BOLD)),
                Span::styled(
                    format!("{}: ", link.label),
                    Style::default().fg(Color::DarkGray),
                ),
                Span::styled(
                    truncate(
                        &link.url,
                        inner_w.saturating_sub(link.label.len() + 4).max(1),
                    ),
                    style,
                ),
            ]));
        }
    }

    // Lisans kaynakla birlikte her zaman görünür (Ayrıntılar'a gizlenmez).
    if !entry.license.trim().is_empty() {
        lines.push(Line::from(vec![
            Span::styled(
                format!("  {} ", lang.t(Msg::LabelLicense)),
                Style::default().fg(Color::DarkGray),
            ),
            Span::styled(
                truncate(&entry.license, inner_w.saturating_sub(12).max(1)),
                Style::default().fg(Color::White),
            ),
        ]));
    }

    // 3b) Popülerlik: GitHub yıldızı (önbellekten; yoksa katalogdaki haftalık sayı)
    // ve Homebrew'un herkese açık yıllık kurulum sayısı.
    let verified_repo = crate::store::stars::verified_repo_for_store_entry(entry);
    let live_stars = verified_repo
        .as_ref()
        .and_then(|repo| app.github_stars_cache.stars(&repo.key()));
    if let Some(line) = store_popularity_line(live_stars.or(entry.stars), entry.installs) {
        // Kırpılmaz: dar panelde ikinci satıra sarar.
        lines.push(Line::from(vec![Span::styled(
            line,
            Style::default().fg(Color::Yellow),
        )]));
    } else if let Some(repo) = verified_repo {
        let line = crate::store::stars::stars_display_line(&app.github_stars_cache, &repo.key());
        lines.push(Line::from(vec![Span::styled(
            truncate(&line, inner_w.max(1)),
            Style::default().fg(Color::Yellow),
        )]));
    }

    // 3c) Benzer araçlar: aynı kategoride en popüler üç araç.
    let similar = app.store.similar_to(&entry.id, 3);
    if !similar.is_empty() {
        let names: Vec<&str> = similar.iter().map(|e| e.name.as_str()).collect();
        lines.push(Line::from(vec![
            Span::styled("Benzer: ", Style::default().fg(pal.muted)),
            Span::styled(
                truncate(&names.join(" · "), inner_w.saturating_sub(8).max(1)),
                Style::default().fg(Color::White),
            ),
        ]));
    }

    // 6) Ayrıntılar: teknik satırlar `i` ile açılır.
    lines.push(Line::from(""));
    if !app.store_details_expanded {
        lines.push(Line::from(vec![
            Span::styled(
                " i ",
                Style::default()
                    .fg(pal.accent_on)
                    .bg(pal.muted)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                " Ayrıntılar: sürüm, kurulum komutu, platform, risk notu",
                Style::default().fg(pal.muted),
            ),
        ]));
        return lines;
    }
    lines.push(section("AYRINTILAR  (i ile kapat)"));
    let mut tech: Vec<Line> = Vec::new();
    let follow = if let Some(pm) = pm_update {
        format!(
            "PM güncelleme ({}) → {}",
            pm.method.short_label(),
            pm.rendered()
        )
    } else {
        match app.store_update_for(&entry.id) {
            Some(release) => {
                let current = entry.version.clone().unwrap_or_default();
                if crate::store::manifest::is_newer(&release.version, &current) {
                    format!("yeni sürüm {} → {}", current, release.version)
                } else {
                    format!("güncel ({})", release.version)
                }
            }
            None => match app.store_check_errors.get(&entry.id) {
                Some(_) => "denetlenemedi".to_string(),
                None => match entry.release {
                    Some(_) => "denetlenmedi (U)".to_string(),
                    None if entry.install_method.is_package_manager() => {
                        "PM: denetlenmedi (U)".to_string()
                    }
                    None => "takip edilmiyor".to_string(),
                },
            },
        }
    };
    tech.push(Line::from(vec![
        Span::styled("Sürüm takibi: ", Style::default().fg(Color::DarkGray)),
        Span::styled(follow, Style::default().fg(Color::Cyan)),
    ]));

    // 4) Kaynak / sürüm / kurulum (güven + komut)
    tech.push(Line::from(vec![
        Span::styled(
            format!("{} ", lang.t(Msg::LabelVersion)),
            Style::default().fg(Color::DarkGray),
        ),
        Span::styled(
            entry.version.as_deref().unwrap_or(lang.t(Msg::Unspecified)),
            Style::default().fg(Color::White),
        ),
    ]));

    let display_method = resolved_plan
        .as_ref()
        .map(|p| p.method)
        .unwrap_or(entry.install_method);
    let method_line = if entry.install_method.is_installable() {
        let state = if status == crate::detection::InstalledStatus::Installed {
            lang.t(Msg::StatusInstalled)
        } else {
            lang.t(Msg::StatusInstallable)
        };
        let mut label = format!("{state} · {}", display_method.label());
        if display_method != entry.install_method {
            label.push_str(&format!(
                " ({} {})",
                lang.t(Msg::CatalogMethodPrefix),
                entry.install_method.short_label()
            ));
        }
        label
    } else {
        entry.install_method.label().to_string()
    };
    for part in wrap_text(
        &format!("{} {method_line}", lang.t(Msg::LabelInstall)),
        inner_w,
    ) {
        tech.push(Line::from(Span::styled(
            part,
            Style::default().fg(Color::Yellow),
        )));
    }

    let trust_class = entry.trust_class();
    let trust_color = match trust_class {
        crate::store::trust::TrustClass::A => Color::Green,
        crate::store::trust::TrustClass::B => Color::Cyan,
        crate::store::trust::TrustClass::C => Color::Yellow,
        crate::store::trust::TrustClass::D => Color::DarkGray,
    };
    tech.push(Line::from(vec![
        Span::styled(
            format!("{} ", lang.t(Msg::LabelTrust)),
            Style::default().fg(Color::DarkGray),
        ),
        if aur_only.is_some() {
            Span::styled(
                "AUR — topluluk paketi (Arch resmi deposunda yok)",
                Style::default().fg(Color::Yellow),
            )
        } else {
            Span::styled(entry.trust_display(), Style::default().fg(trust_color))
        },
    ]));
    if let Some(aur) = aur_only.as_deref() {
        for part in wrap_text(
            &crate::store::host::aur_only_message(&entry.name, aur),
            inner_w,
        ) {
            tech.push(Line::from(Span::styled(
                part,
                Style::default().fg(Color::Yellow),
            )));
        }
    }
    if let Some(note) = trust_class.risk_note() {
        for part in wrap_text(&format!("Risk: {note}"), inner_w) {
            tech.push(Line::from(Span::styled(
                part,
                Style::default().fg(Color::Yellow),
            )));
        }
    }

    if entry.install_method.is_package_manager() {
        let cmd = resolved_plan
            .as_ref()
            .map(|p| p.rendered())
            .or_else(|| {
                entry
                    .install_command
                    .as_ref()
                    .map(|a| crate::store::format_install_command(a))
            })
            .unwrap_or_default();
        if !cmd.is_empty() {
            tech.push(Line::from(vec![
                Span::styled(
                    format!("{} ", lang.t(Msg::LabelCommand)),
                    Style::default().fg(Color::DarkGray),
                ),
                Span::styled(
                    truncate(&cmd, inner_w.saturating_sub(8)),
                    Style::default().fg(Color::White),
                ),
            ]));
        }
    }

    tech.push(Line::from(vec![
        Span::styled("Program: ", Style::default().fg(Color::DarkGray)),
        Span::styled(
            truncate(&entry.executable, inner_w.saturating_sub(12)),
            Style::default().fg(Color::White),
        ),
    ]));

    if let Some(arch) = crate::store::CpuArch::host() {
        let ok = entry.supports_arch(arch);
        tech.push(Line::from(vec![
            Span::styled(
                format!("{} ", lang.t(Msg::LabelArchitecture)),
                Style::default().fg(Color::DarkGray),
            ),
            Span::styled(
                format!(
                    "{} {}",
                    arch.as_str(),
                    if ok {
                        "✓"
                    } else {
                        lang.t(Msg::ArchUnsupported)
                    }
                ),
                Style::default().fg(if ok { Color::Green } else { Color::Red }),
            ),
        ]));
    }
    if !entry.supported_platforms.is_empty() {
        let plats = entry.supported_platforms.join(", ");
        tech.push(Line::from(vec![
            Span::styled(
                format!("{} ", lang.t(Msg::LabelPlatform)),
                Style::default().fg(Color::DarkGray),
            ),
            Span::styled(
                truncate(&plats, inner_w.saturating_sub(10)),
                Style::default().fg(Color::White),
            ),
        ]));
    }

    if let Some(sig) = &entry.signature {
        tech.push(Line::from(vec![
            Span::styled(
                format!("{} ", lang.t(Msg::LabelSignature)),
                Style::default().fg(Color::DarkGray),
            ),
            Span::styled(
                truncate(sig.kind.label(), inner_w.saturating_sub(6)),
                Style::default().fg(Color::Green),
            ),
        ]));
    }
    if let Some(sum) = entry.checksum.as_deref().filter(|s| !s.is_empty()) {
        let kind = entry.checksum_type.as_deref().unwrap_or("SHA-256");
        tech.push(Line::from(vec![
            Span::styled(format!("{kind}: "), Style::default().fg(Color::DarkGray)),
            Span::styled(
                truncate(sum, inner_w.saturating_sub(kind.chars().count() + 2)),
                Style::default().fg(Color::DarkGray),
            ),
        ]));
    }

    // 5) Notlar (örnekler yerine kurulum notları)
    if let Some(notes) = entry.install_notes.as_deref().filter(|n| !n.is_empty()) {
        tech.push(Line::from(Span::styled(
            lang.t(Msg::LabelNotes),
            Style::default()
                .fg(Color::DarkGray)
                .add_modifier(Modifier::BOLD),
        )));
        for part in wrap_text(notes, inner_w) {
            tech.push(Line::from(Span::styled(
                part,
                Style::default().fg(Color::Yellow),
            )));
        }
    }

    lines.extend(tech);
    lines
}

fn draw_status(f: &mut Frame, app: &App, area: Rect) {
    let tight = area.width < TIGHT_HINT_WIDTH;
    let pal = palette(app);
    let lang = app.ui_lang();

    // Anlık geri bildirim (favori eklendi, Enter sonucu, reddedilen başlatma)
    // her zaman önceliklidir; aksi hâlde kullanıcı eyleminin sonucunu göremez.
    // Mesaj yokken odaklı panel adı + −/+ boyut kısayolu gösterilir.
    // Mock: sarı durum satırı.
    let line = if !app.status_message.is_empty() {
        let color = match message_color(&app.status_message) {
            Color::Green => pal.success,
            Color::Red => pal.error,
            Color::Yellow => pal.status,
            other => other,
        };
        let mut spans = Vec::new();
        // Başarı ve hata yalnızca renkle değil simgeyle de ayrılır: renk
        // körlüğü olan kullanıcı da sonucu ayırt edebilmelidir.
        if let Some(symbol) = message_symbol(&app.status_message) {
            spans.push(Span::styled(
                format!("{symbol} "),
                Style::default().fg(color).add_modifier(Modifier::BOLD),
            ));
        }
        spans.push(Span::styled(
            truncate(&app.status_message, area.width as usize),
            Style::default().fg(color),
        ));
        Line::from(spans)
    } else if app.tab == Tab::Commands && app.commands_mode == CommandsBrowseMode::QuickReference {
        // Hızlı referans: bağlam cümlesi (tasarım-2).
        Line::from(Span::styled(
            truncate(
                &format!(
                    "{} · {}",
                    crate::commands::COMMANDS_TAB_LABEL,
                    quick_reference::quick_reference_status(app)
                ),
                area.width as usize,
            ),
            Style::default().fg(pal.status),
        ))
    } else if tight {
        Line::from(Span::styled(
            truncate(
                &format!("▸ {}  −/+", app.focus_panel_name()),
                area.width as usize,
            ),
            Style::default().fg(pal.status),
        ))
    } else {
        let focus_hint = lang
            .t(Msg::FooterFocusWide)
            .replace("{panel}", app.focus_panel_name());
        Line::from(Span::styled(
            truncate(&focus_hint, area.width as usize),
            Style::default().fg(pal.status),
        ))
    };
    f.render_widget(Paragraph::new(line), area);
}

fn draw_help(f: &mut Frame, app: &App, area: Rect, tall: bool) {
    let pal = palette(app);
    let tight = area.width < TIGHT_HINT_WIDTH;
    // Kısa yardım satırı: dar terminalde tek satır, gezinme sırasında ipucu.
    // Çok dar terminallerde yalnızca en gerekli tuşlar söylenir; uzun metni
    // tek satıra sıkıştırmak okunaksız olur.
    let lang = app.ui_lang();
    let short = if app.search_active {
        if tight {
            lang.t(Msg::HintFooterSearchTight)
        } else {
            lang.t(Msg::HintFooterSearch)
        }
    } else if app.tab == Tab::Commands {
        if app.commands_mode == CommandsBrowseMode::QuickReference {
            if tight {
                "↑↓ · b · y · r · ?"
            } else {
                lang.t(Msg::CommandsQuickHint)
            }
        } else if tight {
            "↑↓ · Tab · −/+ · ?"
        } else {
            lang.t(Msg::HintFooterCommands)
        }
    } else if app.tab == Tab::Store {
        match app.focus {
            PanelFocus::Category => {
                if tight {
                    "↑↓ · Tab · ?"
                } else {
                    lang.t(Msg::HintFooterStoreTab)
                }
            }
            PanelFocus::StoreCategory => {
                if tight {
                    "↑↓ · Tab · ?"
                } else {
                    lang.t(Msg::HintFooterStoreCat)
                }
            }
            _ => {
                if tight {
                    "↑↓ · Enter · ?"
                } else {
                    lang.t(Msg::HintFooterStoreApp)
                }
            }
        }
    } else if app.tab == Tab::Settings {
        if tight {
            "↑↓ · −/+ · ?"
        } else {
            lang.t(Msg::HintFooterSettings)
        }
    } else if app.narrow_mode && tight {
        "↑↓ · / · ?"
    } else if app.narrow_mode {
        lang.t(Msg::HintFooterToolsNarrow)
    } else if app.focus == PanelFocus::Category {
        lang.t(Msg::HintFooterCategory)
    } else if app.selected_tool_has_actions() {
        lang.t(Msg::HintFooterToolsAi)
    } else {
        lang.t(Msg::HintFooterTools)
    };

    let narrow = area.width < WIDE_MIN_WIDTH;
    if !tall && !app.show_help {
        f.render_widget(
            Paragraph::new(Line::from(Span::styled(short, pal.dim()))),
            area,
        );
        return;
    }

    // Yardım paneli terminal yüksekliğine göre kısalır; satırlar alana sığmazsa
    // taşmak yerine kırpılır. Mock: cyan tuş + muted etiket.
    let enter_desc = help_enter_label(app);
    let full = help_full_lines(app, pal);
    let compact = vec![help_line_themed(
        &[
            ("↑↓", lang.t(Msg::HelpNavigate)),
            ("←→", lang.t(Msg::HelpPanel)),
            ("/", lang.t(Msg::HelpSearch)),
            ("Enter", enter_desc),
            ("F", lang.t(Msg::HelpFavorite)),
            ("N", lang.t(Msg::HelpNewTool)),
            ("R", lang.t(Msg::HelpRecents)),
            ("V", lang.t(Msg::HelpUpdates)),
            ("P", lang.t(Msg::HelpProject)),
            ("M", lang.t(Msg::Store)),
            ("?", lang.t(Msg::HelpHelp)),
        ],
        Some(pal),
    )];

    let compact = if app.tab == Tab::Store {
        vec![help_line_themed(
            &[
                ("↑↓", "seç"),
                ("←→", "panel"),
                ("Enter", "kur / seçenekler"),
                ("Esc", "geri · Araçlarım"),
                ("1-9", "ekstra komut"),
                ("d", "dene"),
                ("w", "kaynak"),
                ("x", "sil"),
                ("u", "denetle"),
                ("t", "hazır takımlar"),
                ("y", "popülere göre sırala"),
                ("i", "ayrıntılar"),
                ("?", "yardım"),
            ],
            Some(pal),
        )]
    } else if app.tab == Tab::Commands {
        vec![help_line_themed(
            &[
                ("↑↓", "seç"),
                ("←→", "panel"),
                ("Enter", enter_desc),
                ("Esc", "geri · Araçlarım"),
                ("1-7", "rota"),
                ("/", "ara"),
                ("d", "pratik"),
                ("Space/w", "kopya kâğıdı"),
                (
                    "e",
                    if app.commands_card_expanded {
                        "kısa kart"
                    } else {
                        "tüm ayrıntı"
                    },
                ),
                ("?", "yardım"),
            ],
            Some(pal),
        )]
    } else {
        compact
    };

    let mut lines = if app.show_help && narrow {
        // Dar terminalde yardım açıkken tam tablo sığmaz ve yükseklik de
        // arttıkça ilk satırlarda kalır; en sık kullanılan tuşlar öne alınır
        // ki kırpma anlamlı bir şeyi kessin.
        help_full_lines_narrow(app, pal)
    } else if app.show_help {
        full
    } else {
        compact
    };

    // Satır sarması yerine sığdığı kadarını göster: ayrılmış yükseklik sabit.
    // Açık yardım ekranı tek satıra indirilmez; kullanıcı tam tabloyu istedi.
    if tight && !app.show_help {
        lines = vec![short_line_themed(short, pal)];
    }
    let capacity = area.height.saturating_sub(1) as usize;
    lines.truncate(capacity.max(1));

    let block = Block::default()
        .borders(Borders::TOP)
        .border_style(Style::default().fg(pal.border))
        .title(Span::styled(
            format!(" {} ", lang.t(Msg::Keyboard)),
            pal.dim(),
        ));
    let para = Paragraph::new(lines)
        .block(block)
        .wrap(Wrap { trim: true })
        .alignment(Alignment::Left);
    f.render_widget(para, area);
}

/// Enter satır etiketi — Hızlı referansta kart, diğer Komut Rehberi’nde bilgi.
fn help_enter_label(app: &App) -> &'static str {
    let lang = app.ui_lang();
    if app.tab == Tab::Commands && app.commands_mode.is_quick_reference() {
        lang.t(Msg::CommandsHelpEnterCard)
    } else if app.tab == Tab::Commands {
        lang.t(Msg::CommandsHelpEnterInfo)
    } else {
        lang.t(Msg::HelpLaunch)
    }
}

/// Yardım ekranının tam tuş tablosu.
///
/// Tablo, `App::handle_key`'deki gerçek davranışı yansıtır: burada listelenen
/// her tuş uygulamada çalışır, uygulamadaki her ana ekran tuşu burada
/// listelenir. Dosya yolları da burada gösterilir; kullanıcı yapılandırmayı
/// aramadan bulabilir.
fn help_full_lines(app: &App, pal: ThemePalette) -> Vec<Line<'static>> {
    let lang = app.ui_lang();
    let hl = |items: &[(&'static str, &'static str)]| help_line_themed(items, Some(pal));
    let mut lines = vec![
        hl(&[
            ("↑↓/jk", lang.t(Msg::HelpNavigate)),
            ("←→/hl", lang.t(Msg::HelpPanel)),
            ("Tab/S-Tab", lang.t(Msg::HelpSwitchPanel)),
            ("/", lang.t(Msg::HelpSearch)),
        ]),
        hl(&[
            ("Enter", lang.t(Msg::HelpLaunchInfo)),
            ("Esc", lang.t(Msg::HelpCloseSearch)),
            ("?", lang.t(Msg::HelpHelp)),
            (":/Ctrl+P", lang.t(Msg::PaletteTitle)),
        ]),
        hl(&[
            ("F", lang.t(Msg::HelpFavorite)),
            ("C", lang.t(Msg::HelpFavOnly)),
        ]),
        hl(&[
            ("N", lang.t(Msg::HelpNewTool)),
            ("D", lang.t(Msg::HelpDeleteTool)),
            ("R", lang.t(Msg::HelpRecents)),
            ("V", lang.t(Msg::HelpUpdates)),
            ("P", lang.t(Msg::HelpProjects)),
            ("S", lang.t(Msg::HelpSettings)),
        ]),
        hl(&[
            ("G", lang.t(Msg::HelpCommandsTab)),
            ("M", lang.t(Msg::HelpStoreTab)),
            ("U", lang.t(Msg::HelpUpdateCheck)),
            ("O", lang.t(Msg::HelpFilePicker)),
            ("A", lang.t(Msg::HelpDefaultAi)),
            ("−/+", "odaklı panel boyutu"),
        ]),
        hl(&[
            ("Q", lang.t(Msg::HelpQuit)),
            ("Ctrl+C", lang.t(Msg::HelpQuit)),
        ]),
    ];
    if app.tab == Tab::Commands {
        lines.push(hl(&[(
            lang.t(Msg::CommandsGuide),
            lang.t(Msg::CommandsHelpIa),
        )]));
        lines.push(hl(&[
            ("F", lang.t(Msg::HelpCommandFavorite)),
            ("C", lang.t(Msg::HelpCommandFavOnly)),
            ("Space", lang.t(Msg::CommandsHelpSpaceProfile)),
            ("/", lang.t(Msg::HelpSearch)),
        ]));
        lines.push(hl(&[
            ("Enter", help_enter_label(app)),
            ("Esc", lang.t(Msg::CommandsHelpEscBack)),
        ]));
        let en = lang.id().to_ascii_lowercase().starts_with("en");
        lines.push(hl(&[
            (
                "D",
                if en {
                    "practice in a throwaway folder"
                } else {
                    "geçici klasörde pratik"
                },
            ),
            (
                "Space",
                if en {
                    "add to cheat sheet"
                } else {
                    "kopya kâğıdına ekle"
                },
            ),
            (
                "W",
                if en {
                    "export cheat sheet (MD/PDF)"
                } else {
                    "kopya kâğıdı (MD/PDF)"
                },
            ),
        ]));
        // Hızlı referans kendi süzgeç tuşlarını ayrı satırda anlatır.
        if app.commands_mode.is_quick_reference() {
            lines.push(hl(&[
                ("B", lang.t(Msg::CommandsQuickFilterSection)),
                ("Y", lang.t(Msg::CommandsQuickFilterLevel)),
                ("R", lang.t(Msg::CommandsQuickFilterRisk)),
                ("/", lang.t(Msg::HelpSearch)),
            ]));
        }
    }
    // Mağaza sekmesinin kendi tuşları ayrı satırda anlatılır; sekme
    // görünümü farklı bir gezinme düzeni sunduğu için tek satırlık tablo
    // yetersiz kalır.
    if app.tab == Tab::Store {
        lines.push(hl(&[(lang.t(Msg::Store), lang.t(Msg::HelpStoreNav))]));
        lines.push(hl(&[("U", lang.t(Msg::HelpStoreUpdate))]));
        lines.push(hl(&[
            ("T", "hazır araç takımları (Web, DevOps…)"),
            ("Y", "en popüler üstte"),
        ]));
        lines.push(hl(&[("Katkı", STORE_SUBMIT_HINT)]));
    }
    let (config_line, state_line, workdir_line) = help_info_lines(app, pal);
    lines.push(config_line);
    lines.push(state_line);
    lines.push(workdir_line);
    lines
}

/// Dar terminalde yardım: tuşlar tek sütun, önce en sık kullanılanlar.
///
/// Yükseklik sınırlı olduğu için kırpma kaçınılmaz; bu sıralama kırpılan
/// kısmın en az kritik tuşlar olmasını sağlar.
fn help_full_lines_narrow(app: &App, pal: ThemePalette) -> Vec<Line<'static>> {
    let lang = app.ui_lang();
    let entries: [(&'static str, &'static str); 19] = [
        ("↑↓", lang.t(Msg::HelpNavigate)),
        ("←→", lang.t(Msg::HelpPanel)),
        ("/", lang.t(Msg::HelpSearch)),
        (":", lang.t(Msg::PaletteTitle)),
        ("Enter", help_enter_label(app)),
        ("?", lang.t(Msg::HelpHelp)),
        ("F", lang.t(Msg::HelpFavorite)),
        ("P", lang.t(Msg::HelpProject)),
        ("S", lang.t(Msg::HelpSettings)),
        ("R", lang.t(Msg::HelpRecents)),
        ("V", lang.t(Msg::HelpUpdates)),
        ("N", lang.t(Msg::HelpNewTool)),
        ("D", lang.t(Msg::HelpDeleteTool)),
        ("M", lang.t(Msg::Store)),
        ("U", lang.t(Msg::HelpUpdateCheck)),
        ("O", lang.t(Msg::HelpFilePicker)),
        ("A", lang.t(Msg::HelpDefaultAi)),
        ("C", lang.t(Msg::HelpFavOnly)),
        ("Q", lang.t(Msg::HelpQuit)),
    ];
    let mut lines: Vec<Line<'static>> = entries
        .iter()
        .map(|(key, desc)| help_line_themed(&[(*key, *desc)], Some(pal)))
        .collect();
    let (config_line, state_line, workdir_line) = help_info_lines(app, pal);
    lines.push(config_line);
    lines.push(state_line);
    lines.push(workdir_line);
    lines
}

/// Yardım ekranının bilgi satırları: dosya yolları ve etkin çalışma dizini.
///
/// Uzun yollar karakter sayılarak yalnızca görsel sığdırma için kesilir; bilgi
/// kaybı yalnızca ekrandadır, uygulama tam yolu kullanmaya devam eder.
fn help_info_lines(app: &App, pal: ThemePalette) -> (Line<'static>, Line<'static>, Line<'static>) {
    // Dinamik satırlar: yollar ve etkin yol. Uzun yollar karakter sayılarak
    // yalnızca görsel sığdırma için kesilir; bilgi kaybı yalnızca ekrandadır.
    let lang = app.ui_lang();
    let mut info = Vec::new();
    for (key, value) in [
        ("config", &app.config_path_display),
        ("state", &app.state_path_display),
    ] {
        info.push(Line::from(vec![
            Span::styled(format!("{key}: "), pal.dim()),
            Span::styled(value.clone(), pal.body()),
        ]));
    }
    let workdir = match (
        &app.state.active_project,
        &app.state.prefs().default_working_dir,
    ) {
        (Some(p), _) => format!("{} ({})", p.display(), lang.t(Msg::ActiveProject)),
        (None, Some(d)) => format!("{d} ({})", lang.t(Msg::DefaultLabel)),
        (None, None) => app.home_dir.display().to_string(),
    };
    info.push(Line::from(vec![
        Span::styled(format!("{}: ", lang.t(Msg::WorkingDir)), pal.dim()),
        Span::styled(workdir, pal.body()),
    ]));
    let mut it = info.into_iter();
    (
        it.next().expect("config satırı"),
        it.next().expect("state satırı"),
        it.next().expect("çalışma dizini satırı"),
    )
}

fn short_line_themed(text: &str, pal: ThemePalette) -> Line<'static> {
    Line::from(Span::styled(text.to_string(), pal.dim()))
}

/// `(tuş, açıklama)` çiftlerinden tek bir yardım satırı üretir.
fn help_line_themed(
    items: &[(&'static str, &'static str)],
    pal: Option<ThemePalette>,
) -> Line<'static> {
    let key_style = pal.map(|p| p.key()).unwrap_or_else(|| {
        Style::default()
            .fg(Color::Cyan)
            .add_modifier(Modifier::BOLD)
    });
    let label_style = pal
        .map(|p| p.key_label())
        .unwrap_or_else(|| Style::default().fg(Color::DarkGray));
    let mut spans = Vec::new();
    for (i, (key, desc)) in items.iter().enumerate() {
        if i > 0 {
            // Üç boşluk: mock dili (cyan tuş + muted etiket) korunur; ` · `
            // ayırıcı satırı uzatıp yardım panelinde çalışma dizini satırını
            // kırpıyordu (tui_experience_test).
            spans.push(Span::styled("   ".to_string(), label_style));
        }
        spans.push(Span::styled((*key).to_string(), key_style));
        spans.push(Span::styled(format!(" {desc}"), label_style));
    }
    Line::from(spans)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn truncate_keeps_short_text() {
        assert_eq!(truncate("htop", 10), "htop");
    }

    #[test]
    fn wrap_text_breaks_on_words() {
        let lines = wrap_text("kısa bir açıklama metni burada", 12);
        assert!(lines.len() >= 2, "{lines:?}");
        assert!(lines.iter().all(|l| l.chars().count() <= 12), "{lines:?}");
    }

    #[test]
    fn installed_detail_uses_side_panel_like_store_when_wide() {
        // Geniş Kurulu: yan detay; AI aksiyonları modal (alt panel yok).
        let secondary = SECONDARY_PANEL_WIDTH_DEFAULT;
        assert!(tool_detail_side_layout(true, 200, secondary));
        assert!(tool_detail_side_layout(
            true,
            TOOL_DETAIL_SIDE_MIN_WIDTH,
            secondary
        ));
        assert!(!tool_detail_side_layout(
            true,
            TOOL_DETAIL_SIDE_MIN_WIDTH.saturating_sub(1),
            secondary
        ));
        // Canlı secondary eşiği: daraltılmış sol sütun daha erken yan-detay açar.
        let min_side = SECONDARY_PANEL_WIDTH_MIN + LIST_PANEL_MIN_WIDTH + TOOL_DETAIL_PANEL_WIDTH;
        assert!(tool_detail_side_layout(
            true,
            min_side,
            SECONDARY_PANEL_WIDTH_MIN
        ));
        assert!(!tool_detail_side_layout(
            true,
            min_side.saturating_sub(1),
            SECONDARY_PANEL_WIDTH_MIN
        ));
        assert!(min_side < TOOL_DETAIL_SIDE_MIN_WIDTH);
        let plain = click_areas_ex(ClickAreasInput {
            size: (120, 30),
            show_help: false,
            store_tab: false,
            commands_tab: false,
            tool_detail_side: true,
            actions_count: 0,
            panes: PaneWidths::default(),
            secondary_cols: 1,
            commands_quick: false,
            commands_quick_card: false,
            commands_grouped: false,
        });
        let with_actions = click_areas_ex(ClickAreasInput {
            size: (120, 30),
            show_help: false,
            store_tab: false,
            commands_tab: false,
            tool_detail_side: true,
            actions_count: 4,
            panes: PaneWidths::default(),
            secondary_cols: 1,
            commands_quick: false,
            commands_quick_card: false,
            commands_grouped: false,
        });
        assert!(plain.tool_detail_side);
        assert!(with_actions.tool_detail_side);
        // AI aksiyonları modal; alt panel yüksekliği her zaman 0.
        assert_eq!(plain.actions_height, 0);
        assert_eq!(with_actions.actions_height, 0);
        assert_eq!(with_actions.content_height, plain.content_height);
        let panes = PaneWidths::default();
        assert!(plain.tools_end_x < 120);
        assert_eq!(
            plain.tools_end_x,
            panes.tabs + fit_list_width(120 - panes.tabs, panes.list)
        );
        // Kurulu sol sütun `tabs` (varsayılan ikincil genişlik).
        assert_eq!(plain.category_end_x, panes.tabs);
        assert_eq!(STORE_DETAIL_PANEL_WIDTH, TOOL_DETAIL_PANEL_WIDTH);
        assert_eq!(
            TOOL_DETAIL_SIDE_MIN_WIDTH,
            SECONDARY_PANEL_WIDTH_DEFAULT + LIST_PANEL_MIN_WIDTH + TOOL_DETAIL_PANEL_WIDTH
        );
        // Orta genişlikte (yan detay yok) liste pref Length ile uygulanır.
        let mid = click_areas_ex(ClickAreasInput {
            size: (100, 30),
            show_help: false,
            store_tab: false,
            commands_tab: false,
            tool_detail_side: false,
            actions_count: 0,
            panes: PaneWidths::default(),
            secondary_cols: 1,
            commands_quick: false,
            commands_quick_card: false,
            commands_grouped: false,
        });
        assert_eq!(
            mid.tools_end_x,
            panes.tabs + fit_list_width_alone(100 - panes.tabs, panes.list)
        );
        let store_panes = PaneWidths::for_screen(
            crate::config::state::UiScreen::Store,
            &crate::config::state::Prefs::default(),
        );
        let store = click_areas_ex(ClickAreasInput {
            size: (120, 30),
            show_help: false,
            store_tab: true,
            commands_tab: false,
            tool_detail_side: false,
            actions_count: 0,
            panes: store_panes,
            secondary_cols: 1,
            commands_quick: false,
            commands_quick_card: false,
            commands_grouped: false,
        });
        assert_eq!(store.category_end_x, CATEGORY_PANEL_WIDTH);
    }

    #[test]
    fn store_list_takes_spare_width_until_user_resizes() {
        let mut panes = PaneWidths::default();
        // 160 sütun: 26 + 30 sabit → 104 liste + detay.
        let w = store_list_width(104, &panes);
        assert_eq!(w, 104 - STORE_DETAIL_COMPACT_WIDTH);
        // Çok geniş: liste üst sınırda durur, kalan detaya gider.
        assert_eq!(store_list_width(300, &panes), LIST_PANEL_WIDTH_MAX);
        // Dar: tercih genişliği (detay en az yumuşak alt sınırda).
        assert_eq!(store_list_width(80, &panes), fit_list_width(80, panes.list));
        // Kullanıcı `-`/`=` ile ayarladıysa tercih aynen korunur.
        panes.list_auto = false;
        assert_eq!(
            store_list_width(104, &panes),
            fit_list_width(104, panes.list)
        );
    }

    #[test]
    fn pane_widths_defaults_widen_secondary_and_cap_list() {
        let p = PaneWidths::default();
        assert_eq!(p.tabs, 28);
        assert_eq!(p.secondary, 28);
        assert_eq!(p.list, 32);
        assert!(p.secondary > 22, "eski 22'den daha geniş kategori");
        // Yan detayda fazla alan detaya: list Length, detail Min.
        let store = PaneWidths::for_screen(
            crate::config::state::UiScreen::Store,
            &crate::config::state::Prefs::default(),
        );
        let avail = 200u16 - store.tabs - store.secondary;
        let list_w = fit_list_width(avail, store.list);
        assert_eq!(list_w, 32);
        assert!(avail - list_w >= STORE_DETAIL_PANEL_WIDTH);
        assert_eq!(clamp_secondary_width(3), SECONDARY_PANEL_WIDTH_MIN);
        assert_eq!(clamp_list_width(200), LIST_PANEL_WIDTH_MAX);
        assert_eq!(
            detail_side_min_width(store.tabs, store.secondary, 1),
            STORE_DETAIL_SIDE_MIN_WIDTH
        );
        assert!(
            detail_side_min_width(store.tabs, store.secondary, 2) > STORE_DETAIL_SIDE_MIN_WIDTH
        );
    }

    #[test]
    fn list_scroll_offset_keeps_selection_visible() {
        assert_eq!(list_scroll_offset(0, 5, 20), 0);
        assert_eq!(list_scroll_offset(4, 5, 20), 0);
        assert_eq!(list_scroll_offset(5, 5, 20), 1);
        assert_eq!(list_scroll_offset(19, 5, 20), 15);
        assert_eq!(list_scroll_offset(0, 5, 3), 0);
        assert_eq!(list_scroll_offset(2, 5, 3), 0);
    }

    #[test]
    fn list_index_at_y_skips_border_and_uses_scroll() {
        // panel_top=2, height=10 → inner 3..=10 (8 satır)
        assert_eq!(list_index_at_y(2, 2, 10, 0, 20), None); // üst kenarlık
        assert_eq!(list_index_at_y(3, 2, 10, 0, 20), Some(0));
        assert_eq!(list_index_at_y(4, 2, 10, 0, 20), Some(1));
        assert_eq!(list_index_at_y(11, 2, 10, 0, 20), None); // alt kenarlık
                                                             // Seçili 10 → offset 3; görünür ilk satır index 3
        assert_eq!(list_index_at_y(3, 2, 10, 10, 20), Some(3));
        assert_eq!(list_index_at_y(10, 2, 10, 10, 20), Some(10));
    }

    #[test]
    fn truncate_is_utf8_safe() {
        // Eskiden `&text[..35]` bayt indeksiyle kesildiği için panik oluşuyordu.
        let text = "Geliştirici araçları için çok uzun bir açıklama metni";
        let cut = truncate(text, 10);
        assert_eq!(cut.chars().count(), 10);
        assert!(cut.ends_with('…'));
    }

    #[test]
    fn truncate_does_not_panic_on_turkish_chars() {
        let text = "İşlem görüntüleyici ş ç ğ ü ö İ";
        let _ = truncate(text, 1);
        let _ = truncate(text, 0);
    }

    #[test]
    fn status_colors_differ_and_cover_all_states() {
        assert_eq!(
            status_color(InstalledStatus::Installed),
            Color::Green,
            "kurulu yeşil olmalı"
        );
        assert_ne!(
            status_color(InstalledStatus::Missing),
            status_color(InstalledStatus::Unknown),
            "kurulu değil ile kontrol edilemedi ayırt edilmeli"
        );
    }

    #[test]
    fn truncate_respects_budget_for_every_width() {
        // 1..=60 sütun için üretilen başlık hiçbir zaman alanı aşmamalı.
        let sample = "Günlük Terminal Yardımcıları ◆ ★ ✓ çok uzun bir başlık";
        for width in 1..=60u16 {
            let budget = width.saturating_sub(2) as usize;
            assert!(
                truncate(sample, budget).chars().count() <= budget.max(1),
                "genişlik {width} için metin alanı aşıyor"
            );
        }
    }
}
