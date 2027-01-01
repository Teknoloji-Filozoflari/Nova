//! Sayfa görünümünün çizimi.
//!
//! Ekran düz yazıdır: istem satırı, tek ince çizgi, başlık, seçilebilen
//! satırlar, seçili satırın açıklaması ve tuş satırı. Kutu, sekme ve düğme
//! yoktur. Çizim ile fare aynı yerleşimi kullanır ([`Screen`]); tıklanan satır
//! her zaman görünen satırdır.

use super::theme::PageColors;
use crate::app::pages::{Action, Block, Item, Mark, Page, PageId, Parts, Row, SideList, Tone};
use crate::app::App;
use crate::i18n::Msg;
use crate::machine::System;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::Frame;

/// Bu genişliğin altında satırlarda yalnızca ad görünür; not altta okunur.
pub const NARROW_BELOW: u16 = 64;
/// Bu genişlikten itibaren açıklama satırların yanında durur.
pub const WIDE_FROM: u16 = 104;
/// Geniş pencerede satırların en az ve en çok eni.
const WIDE_LIST: std::ops::RangeInclusive<u16> = 66..=76;
/// Bu genişlikten itibaren sayfalar üç sütunda yan yana durur.
pub const COLUMNS_FROM: u16 = 170;
/// Üç sütunlu düzende listelerin en az ve en çok eni; en uzun satırları
/// sığacak kadar geniş olurlar.
const COLUMN_LIST: std::ops::RangeInclusive<u16> = 50..=76;
/// Sağdaki açıklamaya en az bu kadar yer kalır.
const COLUMN_TEXT: u16 = 40;
/// Okunan metnin en geniş hâli; daha uzun satır gözü yorar.
const TEXT_MAX: usize = 92;
/// Ad sütununun en geniş hâli.
const NAME_MAX: usize = 44;
/// Arama sonuçlarında ad sütunu dar kalır, not öne çıkar.
const NAME_MAX_RESULTS: usize = 30;
/// Sütunlar arasındaki boşluk.
const COLUMN_GAP: u16 = 3;
/// Bilgi satırlarında ("şimdi", "nereden") etiketin en az eni.
const LABEL_MIN: usize = 10;
/// Tablo sütunu bundan dar olmaz; sığmayan tablo liste olarak yazılır.
const CELL_MIN: usize = 4;
/// Bölünen komut çıktısının devamı bu kadar içeriden başlar.
const FOLD_INDENT: usize = 4;
/// Durum iletisinin en çok kapladığı satır.
const MESSAGE_ROWS: usize = 3;

/// Tıklanan yer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hit {
    /// Sayfanın bu sıradaki satırı.
    Row(usize),
    /// Soldaki, gelinen listenin satırı.
    Parent(usize),
    /// Sağdaki, daha açılmamış listenin satırı.
    Next(usize),
    /// İstem satırındaki `nova@sistem`.
    System,
}

/// Listenin ekrandaki bir satırı.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Entry {
    Blank,
    /// `Page::items` içindeki sırası.
    Heading(usize),
    Row {
        item: usize,
        /// Seçilebilen satırlar içindeki sırası.
        row: usize,
    },
}

/// Bir listenin ekrandaki yeri.
struct List {
    page: Page,
    entries: Vec<Entry>,
    left: u16,
    right: u16,
    top: u16,
    rows: u16,
    /// İlk görünen satır.
    offset: usize,
    /// Seçili satır; önizlenen listede yoktur.
    selected: Option<usize>,
    /// Ok tuşları bu listede mi gezer?
    active: bool,
}

/// Bulunulan listenin yanında duran liste ve başlığı.
struct Beside {
    title: Option<u16>,
    subtitle: Vec<Line<'static>>,
    list: List,
    rows: std::ops::Range<u16>,
}

/// Bir karenin yerleşimi. Çizim de fare de bunu kullanır.
struct Screen {
    colors: PageColors,
    /// Bakılan sistemde komutun önünde duran istem işareti.
    shell: &'static str,
    narrow: bool,
    /// Sayfalar üç sütunda yan yana mı?
    columns: bool,
    /// Pencerenin kenar boşluğundan sonraki ilk ve son sütunu.
    edge: (u16, u16),
    /// Bulunulan sayfanın sütunları.
    left: u16,
    right: u16,
    prompt: Option<u16>,
    rule: Option<u16>,
    title: Option<u16>,
    subtitle: Vec<Line<'static>>,
    text: Vec<Line<'static>>,
    text_top: u16,
    text_rows: u16,
    /// Metnin görünmeyen satırı var mı?
    text_more: bool,
    scroll: usize,
    list: List,
    parent: Option<Beside>,
    next: Option<Beside>,
    /// Seçili satırın açıklaması: ilk satır ve satır sayısı.
    detail: Option<(u16, u16)>,
    /// Geniş pencerede yandaki açıklama ve yeri.
    side: Option<(Rect, Vec<Block>)>,
    message: u16,
    keys: Option<u16>,
}

impl Screen {
    fn new(app: &App, area: Rect) -> Self {
        let page = app.page();
        let colors = app.ui_theme().page_colors();
        let shell = match app.system() {
            System::Windows => "> ",
            _ => "$ ",
        };
        let height = area.height;
        let narrow = area.width < NARROW_BELOW;
        let wide = area.width >= WIDE_FROM && page.text.is_empty() && page.has_previews();
        let margin = match area.width {
            0..8 => 0,
            _ if narrow => 1,
            _ => 2,
        };
        let edge_left = area.x + margin;
        let edge = (
            edge_left,
            area.right().saturating_sub(margin).max(edge_left),
        );
        let columns = (area.width >= COLUMNS_FROM).then(|| app.columns(&page));
        // Sağa geçilince sütunlar yerinde kalır: en, sütunun yerine ve kendi
        // satırlarına bağlıdır.
        let third = (edge.1 - edge.0) * 32 / 100;
        let first = |page: &Page| {
            let others = COLUMN_LIST.start() + COLUMN_TEXT + 2 * COLUMN_GAP;
            column_width(page, third, (edge.1 - edge.0).saturating_sub(others))
        };
        let second = |page: &Page, left: u16| {
            let room = edge.1.saturating_sub(left + COLUMN_TEXT + COLUMN_GAP);
            column_width(page, third, room)
        };
        let parent = columns.as_ref().and_then(|c| c.parent.as_ref());
        let parent = parent.map(|parent| first(&parent.page));
        let (mut left, mut right) = edge;
        left += parent.map_or(0, |width| width + COLUMN_GAP);
        if columns.is_some() && wide {
            right = left
                + match parent {
                    Some(_) => second(&page, left),
                    None => first(&page),
                };
        }
        let width = usize::from(right - left);

        // Pencere kısaldıkça önce boşluklar, sonra başlık, çizgi ve istem
        // satırı gider; seçili satır her boyda kalır.
        let mut y = area.y + u16::from(height > 26);
        let mut take = |wanted: bool, rows: u16| {
            let at = y;
            if wanted {
                y += rows;
            }
            wanted.then_some(at)
        };
        let prompt = take(height >= 2, 1);
        let rule = take(height >= 7, 1);
        take(height >= 14, 1);
        let head = take(true, 0).unwrap_or_default();
        let title = take(height >= 6 && !page.title.is_empty(), 1);
        // Çok dar pencerede listeye yer bırakmayacak kadar uzuyorsa yazılmaz.
        let subtitle = Some(wrap(&page.subtitle, width))
            .filter(|lines| height >= 14 && lines.len() + 11 <= usize::from(height))
            .filter(|_| !page.subtitle.is_empty())
            .unwrap_or_default();
        let subtitle: Vec<Line> = subtitle
            .into_iter()
            .map(|line| Line::styled(line, colors.of(Tone::Dim)))
            .collect();
        take(!subtitle.is_empty(), rows_of(subtitle.len()));
        take(title.is_some() && height >= 10, 1);
        let keys = (height >= 3).then(|| area.bottom() - 1);
        let message = area.bottom().saturating_sub(1 + u16::from(height >= 9));
        let bottom = match (keys, height >= 9) {
            (Some(_), true) => message,
            (Some(keys), false) => keys,
            (None, _) => area.bottom(),
        };
        let room = bottom.saturating_sub(y);

        let entries = entries_of(&page);
        let rows = page.rows().len();

        // Açıklama, listeye dört satır kalıyorsa görünür.
        let wanted = match (page.reading, narrow) {
            (true, true) => 2,
            (true, false) => 0,
            (false, true) => 6,
            (false, false) => 3,
        };
        let wanted = match page.detail_rows {
            _ if rows == 0 || wide => 0,
            None => wanted,
            // En uzun açıklama kadar yer yeter; seçim değişince liste oynamaz.
            Some(most) => {
                let height = |row: &&Row| {
                    let blocks = explanation(row, narrow);
                    lines(&blocks, width.saturating_sub(2), &colors, shell).len()
                };
                let needed = page.rows().iter().map(height).max().unwrap_or(0);
                rows_of(most.min(needed.max(1)))
            }
        };
        let kept = rows_of(entries.len()).min(4);
        let detail_rows = wanted.min(room.saturating_sub(kept + 1));
        let content = room - if detail_rows > 0 { detail_rows + 1 } else { 0 };

        let text = lines(&page.text, width.min(TEXT_MAX), &colors, shell);
        let text_top = y;
        let (text_rows, gap) = if text.is_empty() {
            (0, 0)
        } else if entries.is_empty() {
            (content.min(rows_of(text.len())), 0)
        } else {
            let gap = u16::from(content >= 6);
            let all = rows_of(text.len());
            let list = rows_of(entries.len()).min(content.saturating_sub(all + gap).max(3));
            let least = content.saturating_sub(gap + 1).min(4);
            let shown = content.saturating_sub(list + gap).max(least).min(all);
            (shown, gap)
        };
        let hidden = text.len() - usize::from(text_rows);
        app.nav.scroll_max.set(hidden);
        let scroll = app.nav.scroll.min(hidden);

        let list_top = text_top + text_rows + gap;
        let list_rows = content.saturating_sub(text_rows + gap);
        let list_right = if columns.is_some() {
            right
        } else if wide {
            // Artan yer önce satırların, sonra yanındaki açıklamanındır.
            left + (WIDE_LIST.start() + (area.width - WIDE_FROM) / 2).min(*WIDE_LIST.end())
        } else {
            right
        };
        let selected = app.nav.cursor(&page.rows());
        let offset = first_shown(&entries, selected, list_rows);
        let detail = (detail_rows > 0).then(|| {
            let used = list_rows.min(rows_of(entries.len()));
            (list_top + used + 1, detail_rows)
        });
        let beside = |side: SideList, left: u16, width: u16, active: Option<usize>| {
            let top = head;
            let high = bottom.saturating_sub(top);
            Beside::new(
                side.page,
                active,
                Rect::new(left, top, width, high),
                &colors,
            )
        };
        let mut side_left = list_right + COLUMN_GAP;
        let (mut parent, mut next, mut told) = (None, None, None);
        if let Some(columns) = columns {
            parent = columns.parent.map(|side| {
                let (width, selected) = (first(&side.page), side.selected);
                beside(side, edge.0, width, Some(selected))
            });
            next = columns.next.map(|side| {
                let (at, width) = (side_left, second(&side.page, side_left));
                side_left += width + COLUMN_GAP;
                beside(side, at, width, None)
            });
            told = Some(columns.detail);
        }
        let side = wide.then(|| {
            // Sütunlar başlıklarıyla aynı satırdan başlar.
            let top = if told.is_some() { head } else { list_top };
            let blocks = told.unwrap_or_else(|| {
                let row = page.rows().get(selected).copied();
                row.map(|row| app.preview(row)).unwrap_or_default()
            });
            let width = edge.1.saturating_sub(side_left);
            let at = Rect::new(side_left, top, width, bottom.saturating_sub(top));
            (at, blocks)
        });
        let list = List {
            page,
            entries,
            left,
            right: list_right,
            top: list_top,
            rows: list_rows,
            offset,
            selected: Some(selected),
            active: true,
        };

        Self {
            colors,
            shell,
            narrow,
            columns: area.width >= COLUMNS_FROM,
            edge,
            left,
            right,
            prompt,
            rule,
            title,
            subtitle,
            text,
            text_top,
            text_rows,
            text_more: hidden > scroll,
            scroll,
            list,
            parent,
            next,
            detail,
            side,
            message,
            keys,
        }
    }

    fn selected_row(&self) -> Option<&Row> {
        self.list.page.rows().get(self.list.selected?).copied()
    }
}

/// Sayfanın satırları, ara başlıkları ve aralarındaki boşluklar.
fn entries_of(page: &Page) -> Vec<Entry> {
    let mut entries = Vec::new();
    let mut rows = 0;
    for (item, content) in page.items.iter().enumerate() {
        match content {
            Item::Heading(_) => {
                if item > 0 {
                    entries.push(Entry::Blank);
                }
                entries.push(Entry::Heading(item));
            }
            Item::Row(_) => {
                entries.push(Entry::Row { item, row: rows });
                rows += 1;
            }
        }
    }
    entries
}

/// Seçili satırı ortalayan ilk satır.
fn first_shown(entries: &[Entry], selected: usize, rows: u16) -> usize {
    let at = entries
        .iter()
        .position(|entry| matches!(entry, Entry::Row { row, .. } if *row == selected))
        .unwrap_or(0);
    at.saturating_sub(usize::from(rows) / 2)
        .min(entries.len().saturating_sub(usize::from(rows)))
}

impl List {
    /// Görünen satırlar ve ekrandaki yerleri.
    fn visible(&self) -> impl Iterator<Item = (u16, Entry)> + '_ {
        self.entries
            .iter()
            .skip(self.offset)
            .take(usize::from(self.rows))
            .enumerate()
            .map(|(i, entry)| (self.top + rows_of(i), *entry))
    }

    fn row(&self, item: usize) -> Option<&Row> {
        match self.page.items.get(item) {
            Some(Item::Row(row)) => Some(row),
            _ => None,
        }
    }

    /// Bu noktadaki satır.
    fn row_at(&self, x: u16, y: u16) -> Option<usize> {
        if !(self.left..self.right).contains(&x) {
            return None;
        }
        let hit = self.visible().find_map(|(at, entry)| match entry {
            Entry::Row { row, .. } if at == y => Some(row),
            _ => None,
        });
        hit
    }
}

impl Beside {
    fn new(page: Page, selected: Option<usize>, area: Rect, colors: &PageColors) -> Self {
        let tall = area.height >= 10;
        let title = (area.height >= 5 && !page.title.is_empty()).then_some(area.y);
        let subtitle: Vec<Line> = wrap(&page.subtitle, usize::from(area.width))
            .into_iter()
            .filter(|line| tall && !line.is_empty())
            .map(|line| Line::styled(line, colors.of(Tone::Dim)))
            .collect();
        let above = rows_of(subtitle.len()) + u16::from(title.is_some()) * (1 + u16::from(tall));
        let rows = area.height.saturating_sub(above);
        let entries = entries_of(&page);
        let offset = first_shown(&entries, selected.unwrap_or(0), rows);
        let list = List {
            page,
            entries,
            left: area.x,
            right: area.right(),
            top: area.y + above,
            rows,
            offset,
            selected,
            active: false,
        };
        Self {
            title,
            subtitle,
            list,
            rows: area.top()..area.bottom(),
        }
    }
}

/// Sayfayı çizer.
pub fn draw(f: &mut Frame, app: &App) {
    let area = f.area();
    if area.width == 0 || area.height == 0 {
        return;
    }
    let screen = Screen::new(app, area);
    let mut pen = Pen {
        buf: f.buffer_mut(),
        colors: screen.colors,
    };
    pen.clear(area);
    let cursor = draw_prompt(&mut pen, app, &screen);
    draw_rule(&mut pen, &screen);
    draw_text(&mut pen, app, &screen);
    for beside in [&screen.parent, &screen.next].into_iter().flatten() {
        draw_beside(&mut pen, &screen, beside);
    }
    draw_list(&mut pen, &screen, &screen.list);
    draw_detail(&mut pen, &screen);
    draw_message(&mut pen, app, &screen);
    draw_keys(&mut pen, app, &screen);
    if app.modal.is_open() {
        super::modal::draw(f, app);
    } else if let Some(at) = cursor {
        f.set_cursor_position(at);
    }
}

/// Ekranın bu noktasında ne var?
pub fn hit(app: &App, area: Rect, x: u16, y: u16) -> Option<Hit> {
    if area.width == 0 || area.height == 0 {
        return None;
    }
    let screen = Screen::new(app, area);
    if screen.prompt == Some(y) {
        let end = screen.edge.0 + rows_of(cells(&host(app)));
        return (screen.edge.0..end).contains(&x).then_some(Hit::System);
    }
    let beside = |side: &Option<Beside>| side.as_ref()?.list.row_at(x, y);
    let here = screen.list.row_at(x, y).map(Hit::Row);
    here.or_else(|| beside(&screen.parent).map(Hit::Parent))
        .or_else(|| beside(&screen.next).map(Hit::Next))
}

/// Kabuktaki gibi: root ile çalışılıyorsa istem de onu söyler.
fn host(app: &App) -> String {
    let who = if app.install_host.root {
        "root"
    } else {
        "nova"
    };
    format!("{who}@{}", app.system().id())
}

/// `nova@debian:mağaza/sistem ❯ aranan` ve sağda ölçümler. Yazı yazılıyorsa
/// imlecin yerini döner.
fn draw_prompt(pen: &mut Pen, app: &App, screen: &Screen) -> Option<(u16, u16)> {
    let y = screen.prompt?;
    let foreign = app.is_foreign();
    let host_tone = if foreign { Tone::Warn } else { Tone::Accent };
    let mut x = pen.bold(screen.edge.0, y, &host(app), screen.edge.1, host_tone);
    let path = &screen.list.page.path;
    if !path.is_empty() {
        let (path, room) = if screen.narrow {
            (path.rsplit('/').next().unwrap_or(path), 12)
        } else {
            (path.as_str(), 26)
        };
        let text = format!(":{}", cut(path, room));
        x = pen.put(x, y, &text, screen.edge.1, Tone::Dim);
    }
    let query = &app.nav.query;
    let typing = !query.is_empty() || app.nav.current().asks();
    if typing {
        x = pen.bold(x + 1, y, "❯", screen.edge.1, Tone::Accent) + 1;
    }

    let (sides, tone) = if let Some(count) = screen.list.page.results {
        let count = count.to_string();
        (
            vec![app.say_with(Msg::PageResults, &[("n", &count)])],
            Tone::Dim,
        )
    } else if foreign {
        let name = app.system_label(app.system());
        (
            vec![app.say_with(Msg::PageViewing, &[("system", &name)])],
            Tone::Warn,
        )
    } else {
        (readings(app), Tone::Dim)
    };
    let least = if typing { 12 } else { 1 };
    let room = usize::from(screen.edge.1.saturating_sub(x));
    let side = sides.iter().find(|side| cells(side) + least <= room);
    let mut end = screen.edge.1;
    if let Some(side) = side {
        end = screen.edge.1 - rows_of(cells(side));
        pen.put(end, y, side, screen.edge.1, tone);
        end -= 1;
    }
    if !typing {
        return None;
    }
    // Uzun yazının sonu görünür; imleç hep yerindedir.
    let shown = tail(query, usize::from(end.saturating_sub(x + 1)));
    let at = pen.bold(x, y, &shown, end, Tone::Bright);
    Some((at.min(screen.edge.1.saturating_sub(1)), y))
}

/// Ölçümler, uzundan kısaya. Ölçülemeyen değer yazılmaz.
fn readings(app: &App) -> Vec<String> {
    let read = app.meter.readings();
    let comma = app.ui_lang().id() != "en";
    let pair = |key: Msg, value: Option<(u64, u64)>| {
        let (used, total) = amounts(value?, comma);
        Some(app.say_with(key, &[("used", &used), ("total", &total)]))
    };
    let cpu = read
        .cpu
        .map(|n| app.say_with(Msg::PageReadingCpu, &[("n", &n.to_string())]));
    let memory = pair(Msg::PageReadingMemory, read.memory);
    let disk = pair(Msg::PageReadingDisk, read.disk);
    let join = |parts: &[&Option<String>]| {
        parts
            .iter()
            .filter_map(|part| part.as_deref())
            .collect::<Vec<_>>()
            .join("   ")
    };
    vec![
        join(&[&cpu, &memory, &disk]),
        join(&[&memory, &disk]),
        join(&[&memory]),
    ]
}

/// "1,2" ve "3,8 GB": ikisi de toplamın biriminde.
fn amounts((used, total): (u64, u64), comma: bool) -> (String, String) {
    const STEP: f64 = 1024.0;
    let (mut unit, mut size) = ("MB", STEP * STEP);
    for next in ["GB", "TB"] {
        if total as f64 >= size * STEP {
            size *= STEP;
            unit = next;
        }
    }
    let number = |bytes: u64| {
        let value = bytes as f64 / size;
        let text = if value < 9.95 && unit != "MB" {
            format!("{value:.1}")
        } else {
            format!("{value:.0}")
        };
        let text = text.strip_suffix(".0").map(str::to_string).unwrap_or(text);
        if comma {
            text.replace('.', ",")
        } else {
            text
        }
    };
    (number(used), format!("{} {unit}", number(total)))
}

/// Tek ince çizgi. Adım listelerinde ilerlemeyi de gösterir.
fn draw_rule(pen: &mut Pen, screen: &Screen) {
    let Some(y) = screen.rule else {
        return;
    };
    let width = usize::from(screen.edge.1 - screen.edge.0);
    let (label, filled) = match screen.list.page.progress {
        Some((done, all)) if all > 0 => {
            let label = format!(" {done}/{all}");
            let line = width.saturating_sub(cells(&label));
            (label, (line * done.min(all) + all / 2) / all)
        }
        _ => (String::new(), 0),
    };
    let line = width.saturating_sub(cells(&label));
    let x = pen.put(
        screen.edge.0,
        y,
        &"━".repeat(filled),
        screen.edge.1,
        Tone::Good,
    );
    let style = Style::new().fg(pen.colors.line);
    let x = pen.styled(x, y, &"─".repeat(line - filled), screen.edge.1, style);
    pen.put(x, y, &label, screen.edge.1, Tone::Text);
}

/// Başlık, altındaki cümle ve sayfa metni.
fn draw_text(pen: &mut Pen, app: &App, screen: &Screen) {
    if let Some(y) = screen.title {
        let width = usize::from(screen.right - screen.left);
        let title = cut(&screen.list.page.title, width);
        pen.bold(screen.left, y, &title, screen.right, Tone::Bright);
        for (i, line) in screen.subtitle.iter().enumerate() {
            pen.line(screen.left, y + 1 + rows_of(i), line, screen.right);
        }
    }
    let shown = screen
        .text
        .iter()
        .skip(screen.scroll)
        .take(usize::from(screen.text_rows));
    for (i, line) in shown.enumerate() {
        let y = screen.text_top + rows_of(i);
        pen.line(screen.left, y, line, screen.right);
    }
    if screen.text_more && screen.text_rows > 0 {
        let hint = format!(" {}", app.say(Msg::PageMoreText));
        let x = screen
            .right
            .saturating_sub(rows_of(cells(&hint)))
            .max(screen.left);
        // Liste varsa aradaki boş satıra, yoksa son satırın sonuna yazılır.
        let end = screen.text_top + screen.text_rows;
        let y = if screen.list.top > end { end } else { end - 1 };
        pen.put(x, y, &hint, screen.right, Tone::Dim);
    }
}

/// Yandaki liste ve başlığı.
fn draw_beside(pen: &mut Pen, screen: &Screen, beside: &Beside) {
    let list = &beside.list;
    if let Some(y) = beside.title {
        let title = cut(&list.page.title, usize::from(list.right - list.left));
        // Gelinen liste geride durur, açılacak olan durmaz.
        let tone = match list.selected {
            Some(_) => Tone::Dim,
            None => Tone::Bright,
        };
        pen.bold(list.left, y, &title, list.right, tone);
        for (i, line) in beside.subtitle.iter().enumerate() {
            pen.line(list.left, y + 1 + rows_of(i), line, list.right);
        }
    }
    draw_list(pen, screen, list);
    // Gelinen listenin sağında, açılacak olanın solunda çizgi durur.
    let x = match list.selected {
        Some(_) => list.right + COLUMN_GAP,
        None => list.left,
    };
    draw_divider(pen, x, beside.rows.clone());
}

/// Sütunun solundaki ince çizgi.
fn draw_divider(pen: &mut Pen, left: u16, rows: std::ops::Range<u16>) {
    let style = Style::new().fg(pen.colors.line);
    for y in rows {
        pen.styled(left - 2, y, "│", left, style);
    }
}

/// Satırlar ve ara başlıklar.
fn draw_list(pen: &mut Pen, screen: &Screen, list: &List) {
    let columns = Columns::of(&list.page);
    for (y, entry) in list.visible() {
        match entry {
            Entry::Blank => {}
            Entry::Heading(item) => {
                // Altında satırı görünmeyen başlık yazılmaz.
                let last = y + 1 == list.top + list.rows;
                if let (false, Some(Item::Heading(text))) = (last, list.page.items.get(item)) {
                    let x = list.left + 2;
                    let room = usize::from(list.right.saturating_sub(x));
                    pen.put(x, y, &cut(text, room), list.right, Tone::Dim);
                }
            }
            Entry::Row { item, row } => {
                if let Some(content) = list.row(item) {
                    let on = list.selected == Some(row);
                    draw_row(pen, screen.narrow, list, &columns, y, content, on);
                }
            }
        }
    }
    let below = list
        .entries
        .iter()
        .skip(list.offset + usize::from(list.rows))
        .filter(|entry| matches!(entry, Entry::Row { .. }))
        .count();
    if below > 0 && list.rows > 0 {
        let text = format!(" ↓ {below}");
        let x = list.right.saturating_sub(rows_of(cells(&text)) + 1);
        let y = list.top + list.rows;
        // Yalnızca listenin altındaki boş satıra.
        if screen.detail.is_some() || y == screen.message {
            pen.put(x.max(list.left), y, &text, list.right, Tone::Dim);
        }
    }
}

/// Listenin sütunları.
struct Columns {
    marks: u16,
    names: u16,
    counts: u16,
}

impl Columns {
    fn of(page: &Page) -> Self {
        let rows = page.rows();
        let marks = if page.numbered {
            3
        } else if rows.iter().any(|row| row.mark.is_some()) {
            2
        } else {
            0
        };
        let widest = rows.iter().map(|row| cells(&row.title)).max().unwrap_or(0);
        let limit = if page.results.is_some() {
            NAME_MAX_RESULTS
        } else {
            NAME_MAX
        };
        let counts = rows.iter().filter_map(|row| amount_of(row));
        Self {
            marks,
            names: rows_of(widest.min(limit)),
            counts: counts
                .map(|(text, _)| rows_of(cells(&text)))
                .max()
                .unwrap_or(0),
        }
    }

    /// Sütunlardan sonra notun başladığı yer.
    fn before_note(&self) -> u16 {
        let counts = match self.counts {
            0 => 0,
            counts => counts + COLUMN_GAP,
        };
        2 + self.marks + self.names + COLUMN_GAP + counts
    }
}

/// Listenin eni: en uzun satırı sığar, ama `room` aşılmaz.
fn column_width(page: &Page, least: u16, room: u16) -> u16 {
    let notes = page.rows().into_iter().map(|row| cells(&row.note)).max();
    // Seçili satırın ucunda bir hücre boş kalır.
    let whole = Columns::of(page).before_note() + rows_of(notes.unwrap_or(0)) + 1;
    let (min, max) = (*COLUMN_LIST.start(), *COLUMN_LIST.end());
    whole.max(least).clamp(min, max).min(room.max(min))
}

/// Adın sağındaki sayı ya da boyut.
fn amount_of(row: &Row) -> Option<(String, Tone)> {
    let count = row.count.map(|count| (count.to_string(), Tone::Text));
    count.or_else(|| row.amount.clone())
}

fn draw_row(
    pen: &mut Pen,
    narrow: bool,
    list: &List,
    columns: &Columns,
    y: u16,
    row: &Row,
    on: bool,
) {
    let (left, end) = (list.left, list.right);
    // Gelinen listede yalnızca gelinen satır belirgindir.
    let behind = !list.active && list.selected.is_some();
    if on {
        let bar = Rect::new(left, y, end - left, 1);
        if behind {
            pen.buf.set_style(bar, Style::new().bg(pen.colors.behind()));
            let style = Style::new().fg(pen.colors.line);
            pen.styled(left, y, "▌", end, style);
        } else {
            pen.buf
                .set_style(bar, Style::new().bg(pen.colors.selection));
            pen.put(left, y, "▌", end, Tone::Accent);
        }
    }
    let mut x = left + 2;
    if columns.marks > 0 {
        if let Some(mark) = row.mark {
            let (text, tone) = mark_text(mark);
            let at = x + (columns.marks - 1).saturating_sub(rows_of(cells(&text)));
            pen.bold(at, y, &text, end, tone);
        }
        x += columns.marks;
    }
    // Sağda bir hücre boş kalır; yazı seçili satırın ucuna yapışmaz.
    let edge = end.saturating_sub(1);
    let amount = amount_of(row).map(|(text, tone)| match (on, tone) {
        (true, Tone::Text) => (text, Tone::Bright),
        _ => (text, tone),
    });
    let name_tone = match (on, behind) {
        (true, _) => Tone::Bright,
        (false, true) => Tone::Dim,
        (false, false) => row.title_tone,
    };
    let name = |pen: &mut Pen, room: u16| {
        let text = cut(&row.title, usize::from(room));
        let style = pen.colors.of(name_tone);
        let style = if on {
            style.add_modifier(Modifier::BOLD)
        } else {
            style
        };
        pen.styled(x, y, &text, edge, style);
    };
    if narrow {
        let taken = amount
            .as_ref()
            .map_or(0, |(text, _)| rows_of(cells(text)) + 1);
        name(pen, edge.saturating_sub(x + taken));
        if let Some((text, tone)) = amount {
            let at = edge.saturating_sub(rows_of(cells(&text)));
            pen.put(at.max(x), y, &text, edge, tone);
        }
        return;
    }
    name(pen, columns.names);
    let mut x = x + columns.names + COLUMN_GAP;
    if columns.counts > 0 {
        if let Some((text, tone)) = amount {
            let at = x + columns.counts - rows_of(cells(&text));
            pen.put(at, y, &text, edge, tone);
        }
        x += columns.counts + COLUMN_GAP;
    }
    let room = usize::from(edge.saturating_sub(x));
    if !row.names.is_empty() {
        pen.put(x, y, &whole_names(&row.names, room), edge, Tone::Code);
    } else if room > 6 {
        pen.put(x, y, &cut(&row.note, room), edge, row.note_tone);
    }
}

fn mark_text(mark: Mark) -> (String, Tone) {
    match mark {
        Mark::Done => ("✓".into(), Tone::Good),
        Mark::Warn => ("!".into(), Tone::Warn),
        Mark::Number(n) => (n.to_string(), Tone::Dim),
        Mark::Urgent(n) => (n.to_string(), Tone::Warn),
    }
}

/// Seçili satırın açıklaması: altta ya da geniş pencerede yanda.
fn draw_detail(pen: &mut Pen, screen: &Screen) {
    let Some(row) = screen.selected_row() else {
        return;
    };
    if let Some((top, rows)) = screen.detail {
        let x = screen.left + 2;
        let width = usize::from(screen.right.saturating_sub(x));
        let mut blocks = explanation(row, screen.narrow);
        if screen.list.page.reading {
            blocks.truncate(blocks.len() - row.detail.len());
        }
        let shown = lines(&blocks, width, &screen.colors, screen.shell);
        for (i, line) in shown.iter().take(usize::from(rows)).enumerate() {
            pen.line(x, top + rows_of(i), line, screen.right);
        }
    }
    if let Some((side, blocks)) = &screen.side {
        draw_divider(pen, side.x, side.top()..side.bottom());
        // Görünmeyecek satırlar sütunların enini belirlemesin.
        let seen = &blocks[..blocks.len().min(usize::from(side.height))];
        let width = usize::from(side.width).min(TEXT_MAX);
        for (y, line) in
            (side.top()..side.bottom()).zip(&lines(seen, width, &screen.colors, screen.shell))
        {
            pen.line(side.x, y, line, side.right());
        }
    }
}

/// Seçili satırın altında yazanlar.
fn explanation(row: &Row, narrow: bool) -> Vec<Block> {
    let mut blocks = Vec::new();
    // Dar pencerede satırda görünmeyen not önce gelir.
    let said = matches!(row.detail.first(), Some(Block::Command(line)) if *line == row.note);
    if narrow && !row.note.is_empty() && !said {
        blocks.push(Block::Para(row.note.clone(), row.note_tone));
    }
    blocks.extend(row.detail.iter().cloned());
    blocks
}

/// Durum iletisi; yoksa sayfanın soluk notu.
fn draw_message(pen: &mut Pen, app: &App, screen: &Screen) {
    let width = usize::from(screen.edge.1 - screen.edge.0);
    let own_row = screen.keys != Some(screen.message);
    let message = &app.status_message;
    if !message.is_empty() {
        if screen.keys.is_some() {
            let tone = if message.starts_with('✓') {
                Tone::Good
            } else if crate::i18n::Language::is_error_message(message) {
                Tone::Warn
            } else {
                Tone::Bright
            };
            // Uzun ileti yukarı doğru büyür, altındaki satırları geçici örter;
            // seçili satırı örtmez.
            let selected = screen.list.visible().find_map(|(y, entry)| match entry {
                Entry::Row { row, .. } if Some(row) == screen.list.selected => Some(y),
                _ => None,
            });
            let free = selected.map_or(MESSAGE_ROWS, |y| {
                usize::from(screen.message.saturating_sub(y)).max(1)
            });
            let rows = if own_row { MESSAGE_ROWS.min(free) } else { 1 };
            let mut shown = wrap(message, width);
            if shown.len() > rows {
                let rest = shown.split_off(rows - 1).join(" ");
                shown.push(cut(&rest, width));
            }
            let top = screen.message.saturating_sub(rows_of(shown.len()) - 1);
            let blank = " ".repeat(width);
            for (y, line) in (top..).zip(&shown) {
                pen.put(screen.edge.0, y, &blank, screen.edge.1, tone);
                pen.put(screen.edge.0, y, line, screen.edge.1, tone);
            }
        }
    } else if own_row && screen.keys.is_some() {
        if let Some(foot) = screen
            .list
            .page
            .foot
            .iter()
            .find(|foot| cells(foot) <= width)
        {
            pen.put(
                screen.edge.0,
                screen.message,
                foot,
                screen.edge.1,
                Tone::Dim,
            );
        }
    }
}

/// `↑↓ seç   enter aç   esc geri` ve sağda arama ipucu.
fn draw_keys(pen: &mut Pen, app: &App, screen: &Screen) {
    let Some(y) = screen.keys else {
        return;
    };
    // Kısa pencerede ileti bu satırı kullanır.
    if y == screen.message && !app.status_message.is_empty() {
        return;
    }
    let row = screen.selected_row();
    let asks = app.nav.current().asks();
    let searching = !app.nav.query.is_empty() && !asks;
    let back = app.say(if searching {
        Msg::PageKeyClear
    } else if app.picked.is_some() && app.nav.current() == &PageId::Commands {
        Msg::PageKeyQuit
    } else if app.nav.previous().is_some() || app.is_foreign() {
        Msg::PageKeyBack
    } else {
        Msg::PageKeyQuit
    });
    // Sol ok yazıyı silmez, ana ekrandan da çıkmaz.
    let left = screen.columns && !searching && app.nav.previous().is_some();
    let back = (if left { "← esc" } else { "esc" }, back);
    let mut keys = Vec::new();
    if let Some(row) = row {
        let onward = row.onward().map(|action| match (&row.info, action) {
            (Some(_), Action::Type(_)) => Msg::PageKeyInto,
            (Some(_), _) => Msg::PageKeyInfo,
            (None, _) => Msg::PageKeyOnward,
        });
        let enter = ("enter", app.verb_of(row));
        keys.push(("↑↓", app.say(Msg::PageKeySelect)));
        if screen.columns {
            keys.extend(onward.map(|what| ("→", app.say(what))));
            keys.extend([back, enter]);
        } else {
            keys.push(enter);
            let own = onward.filter(|_| row.info.is_some());
            keys.extend(own.map(|what| ("→", app.say(what))));
            keys.push(back);
        }
    } else {
        keys.push(back);
    }
    let mut x = screen.edge.0;
    for (key, what) in keys {
        let end = x + rows_of(cells(key) + 1 + cells(what));
        if end > screen.edge.1 {
            break;
        }
        x = pen.bold(x, y, key, screen.edge.1, Tone::Accent) + 1;
        x = pen.put(x, y, what, screen.edge.1, Tone::Dim) + COLUMN_GAP;
    }
    if searching || asks {
        return;
    }
    let room = usize::from(screen.edge.1.saturating_sub(x));
    let hint = [Msg::PageTypeHint, Msg::PageTypeHintShort]
        .map(|key| app.say(key))
        .into_iter()
        .find(|hint| cells(hint) <= room);
    if let Some(hint) = hint {
        let at = screen.edge.1 - rows_of(cells(hint));
        pen.put(at, y, hint, screen.edge.1, Tone::Dim);
    }
}

/// Ekrana yazar; hiçbir yazı verilen sınırı ve ekranı aşmaz.
struct Pen<'a> {
    buf: &'a mut Buffer,
    colors: PageColors,
}

impl Pen<'_> {
    fn clear(&mut self, area: Rect) {
        for position in area.positions() {
            let cell = &mut self.buf[position];
            cell.reset();
            cell.set_fg(self.colors.text);
            cell.set_bg(self.colors.background);
        }
    }

    /// Yazının bittiği sütunu döner.
    fn styled(&mut self, x: u16, y: u16, text: &str, end: u16, style: Style) -> u16 {
        let area = self.buf.area;
        let end = end.min(area.right());
        if x >= end || y < area.top() || y >= area.bottom() {
            return x;
        }
        let room = usize::from(end - x);
        self.buf.set_stringn(x, y, text, room, style).0
    }

    fn put(&mut self, x: u16, y: u16, text: &str, end: u16, tone: Tone) -> u16 {
        self.styled(x, y, text, end, self.colors.of(tone))
    }

    fn bold(&mut self, x: u16, y: u16, text: &str, end: u16, tone: Tone) -> u16 {
        let style = self.colors.of(tone).add_modifier(Modifier::BOLD);
        self.styled(x, y, text, end, style)
    }

    fn line(&mut self, mut x: u16, y: u16, line: &Line, end: u16) {
        for span in &line.spans {
            x = self.styled(x, y, &span.content, end, line.style.patch(span.style));
        }
    }
}

impl PageColors {
    /// Geride kalan listede gelinen satırın zemini: seçili satırınkinin soluğu.
    fn behind(&self) -> Color {
        let half = |a: u8, b: u8| a / 2 + b / 2;
        match (self.background, self.selection) {
            (Color::Rgb(r, g, b), Color::Rgb(x, y, z)) => {
                Color::Rgb(half(r, x), half(g, y), half(b, z))
            }
            (background, _) => background,
        }
    }

    fn color(&self, tone: Tone) -> Color {
        match tone {
            Tone::Text => self.text,
            Tone::Dim => self.dim,
            Tone::Bright => self.bright,
            Tone::Accent => self.accent,
            Tone::Good => self.good,
            Tone::Warn => self.warn,
            Tone::Code => self.code,
        }
    }

    fn of(&self, tone: Tone) -> Style {
        Style::new().fg(self.color(tone))
    }
}

/// Metni verilen genişlikte satırlara böler.
/// `shell` komutun önündeki istem işaretidir.
fn lines(
    blocks: &[Block],
    width: usize,
    colors: &PageColors,
    shell: &'static str,
) -> Vec<Line<'static>> {
    let bold = |tone: Tone| colors.of(tone).add_modifier(Modifier::BOLD);
    let label_width = blocks
        .iter()
        .filter_map(|block| match block {
            Block::Fact { label, .. } | Block::Colored { label, .. } => Some(cells(label) + 2),
            _ => None,
        })
        .max()
        .unwrap_or(0)
        .max(LABEL_MIN);
    let marked = blocks
        .iter()
        .any(|block| matches!(block, Block::Pair { mark: Some(_), .. }));
    let names = blocks.iter().filter_map(|block| match block {
        Block::Pair { name, .. } => Some(cells(name)),
        _ => None,
    });
    let name_width = names.max().unwrap_or(0);
    let mut out = Vec::new();
    for block in blocks {
        match block {
            Block::Gap => out.push(Line::default()),
            Block::Title(text) => out.extend(
                wrap(text, width)
                    .into_iter()
                    .map(|line| Line::styled(line, bold(Tone::Bright))),
            ),
            Block::Para(text, tone) => out.extend(
                wrap(text, width)
                    .into_iter()
                    .map(|line| Line::styled(line, colors.of(*tone))),
            ),
            Block::Raw(text, tone) => out.extend(
                text.lines()
                    .map(|line| Line::styled(cut(line, width), colors.of(*tone))),
            ),
            Block::Rich { lead, parts } => {
                let indent = cells(lead);
                for (i, line) in wrap_parts(parts, width.saturating_sub(indent))
                    .into_iter()
                    .enumerate()
                {
                    let lead = match i {
                        0 => lead.clone(),
                        _ => " ".repeat(indent),
                    };
                    let lead = Span::styled(lead, colors.of(Tone::Dim));
                    out.push(Line::from_iter(
                        [lead].into_iter().chain(spans(line, colors)),
                    ));
                }
            }
            Block::Table { head, rows } => out.extend(table_lines(head, rows, width, colors)),
            Block::Command(text)
            | Block::File(text)
            | Block::Sweep(text)
            | Block::Done(text)
            | Block::Failed(text)
            | Block::Outcome(text, _) => {
                let code = colors.of(Tone::Code);
                let (sign, tone, style) = match block {
                    Block::Done(_) => ("✓ ", Tone::Good, code),
                    Block::Failed(_) => ("! ", Tone::Warn, code),
                    Block::Outcome(_, true) => ("✓ ", Tone::Good, bold(Tone::Good)),
                    Block::Outcome(_, false) => ("! ", Tone::Warn, bold(Tone::Warn)),
                    Block::File(_) => ("+ ", Tone::Accent, code),
                    Block::Sweep(_) => ("- ", Tone::Accent, code),
                    _ => (shell, Tone::Accent, code),
                };
                for (i, line) in wrap(text, width.saturating_sub(2)).into_iter().enumerate() {
                    let sign = if i == 0 { sign } else { "  " };
                    out.push(Line::from(vec![
                        Span::styled(sign, bold(tone)),
                        Span::styled(line, style),
                    ]));
                }
            }
            Block::Output(text) => out.extend(
                fold(text, width.saturating_sub(2))
                    .into_iter()
                    .map(|line| Line::styled(format!("  {line}"), colors.of(Tone::Text))),
            ),
            Block::Fact {
                label,
                mark,
                value,
                tone,
            } => {
                let mark = mark.map(mark_text);
                let indent = mark.as_ref().map_or(0, |(text, _)| cells(text) + 1);
                let room = width.saturating_sub(label_width + indent);
                for (i, line) in wrap(value, room).into_iter().enumerate() {
                    let mut spans = Vec::new();
                    if i == 0 {
                        spans.push(Span::styled(pad(label, label_width), colors.of(Tone::Dim)));
                        if let Some((text, tone)) = &mark {
                            spans.push(Span::styled(format!("{text} "), bold(*tone)));
                        }
                    } else {
                        spans.push(Span::raw(" ".repeat(label_width + indent)));
                    }
                    spans.push(Span::styled(line, colors.of(*tone)));
                    out.push(Line::from(spans));
                }
            }
            Block::Colored { label, parts } => {
                let room = width.saturating_sub(label_width);
                for (i, line) in wrap_parts(parts, room).into_iter().enumerate() {
                    let label = if i == 0 { label.as_str() } else { "" };
                    let label = Span::styled(pad(label, label_width), colors.of(Tone::Dim));
                    out.push(Line::from_iter(
                        [label].into_iter().chain(spans(line, colors)),
                    ));
                }
            }
            Block::Pair {
                mark,
                name,
                note,
                tone,
            } => {
                let mut spans = Vec::new();
                if marked {
                    let (text, tone) = mark.map_or((" ".into(), Tone::Dim), mark_text);
                    spans.push(Span::styled(format!("{text} "), bold(tone)));
                }
                let used = if marked { 2 } else { 0 };
                // Ad, not da sığsın diye alanın beşte üçünü geçmez.
                let column = name_width.min(width.saturating_sub(used) * 3 / 5).max(1);
                let room = width.saturating_sub(used + column + 2);
                spans.push(Span::styled(
                    pad(&cut(name, column), column + 2),
                    colors.of(*tone),
                ));
                spans.push(Span::styled(cut(note, room), colors.of(Tone::Dim)));
                out.push(Line::from(spans));
            }
        }
    }
    out
}

fn spans(parts: Parts, colors: &PageColors) -> impl Iterator<Item = Span<'static>> + '_ {
    let styled = |(text, tone)| Span::styled(text, colors.of(tone));
    parts.into_iter().map(styled)
}

/// Sütunları hizalı tablo. En geniş sütun kendi içinde bölünerek daralır;
/// yine de sığmazsa her satır alt alta yazılır.
fn table_lines(
    head: &[String],
    rows: &[Vec<Parts>],
    width: usize,
    colors: &PageColors,
) -> Vec<Line<'static>> {
    let gap = usize::from(COLUMN_GAP);
    let mut widths: Vec<usize> = head.iter().map(|name| cells(name)).collect();
    widths.resize(
        rows.iter()
            .map(Vec::len)
            .max()
            .unwrap_or(0)
            .max(widths.len()),
        0,
    );
    for row in rows {
        for (column, cell) in widths.iter_mut().zip(row) {
            *column = (*column).max(part_cells(cell));
        }
    }
    let gaps = gap * widths.len().saturating_sub(1);
    while widths.iter().sum::<usize>() + gaps > width {
        match widths.iter_mut().max() {
            Some(widest) if *widest > CELL_MIN => *widest -= 1,
            _ => return table_list(head, rows, width, colors),
        }
    }
    // Sözcükleri ortasından bölen sütun okunmaz.
    let whole = |cell: &Parts, column: usize| {
        let words = cell.iter().flat_map(|(text, _)| text.split_whitespace());
        words.map(cells).max().unwrap_or(0) <= column
    };
    let fits = |row: &Vec<Parts>| row.iter().zip(&widths).all(|(cell, w)| whole(cell, *w));
    if !rows.iter().all(fits) || !head.iter().zip(&widths).all(|(name, w)| cells(name) <= *w) {
        return table_list(head, rows, width, colors);
    }

    let mut out = Vec::new();
    if !head.is_empty() {
        let names = head.iter().zip(&widths);
        let names = names
            .map(|(name, column)| pad(name, column + gap))
            .collect();
        out.push(Line::styled::<String, Style>(names, colors.of(Tone::Dim)));
    }
    for row in rows {
        let columns: Vec<Vec<Parts>> = row
            .iter()
            .zip(&widths)
            .map(|(cell, column)| wrap_parts(cell, *column))
            .collect();
        let height = columns.iter().map(Vec::len).max().unwrap_or(0);
        for i in 0..height {
            let mut line = Vec::new();
            for (column, width) in columns.iter().zip(&widths) {
                let parts = column.get(i).cloned().unwrap_or_default();
                let rest = (width + gap).saturating_sub(part_cells(&parts));
                line.extend(spans(parts, colors));
                line.push(Span::raw(" ".repeat(rest)));
            }
            out.push(Line::from(line));
        }
    }
    out
}

/// Dar pencerede tablo: her satırın ilk hücresi başlıktır.
fn table_list(
    head: &[String],
    rows: &[Vec<Parts>],
    width: usize,
    colors: &PageColors,
) -> Vec<Line<'static>> {
    let room = width.saturating_sub(2);
    let mut out = Vec::new();
    for row in rows {
        for (i, cell) in row.iter().enumerate() {
            let name = head.get(i).map_or("", String::as_str);
            if i == 0 {
                let lines = wrap_parts(cell, width).into_iter();
                out.extend(lines.map(|line| Line::from_iter(spans(line, colors))));
                continue;
            }
            let label = if name.is_empty() {
                String::new()
            } else {
                format!("{name}: ")
            };
            let beside = cells(&label) + part_cells(cell) <= room;
            let mut lines: Vec<Vec<Span>> = wrap_parts(cell, room)
                .into_iter()
                .map(|line| spans(line, colors).collect())
                .collect();
            let label = Span::styled(label, colors.of(Tone::Dim));
            match lines.first_mut() {
                Some(first) if beside || name.is_empty() => first.insert(0, label),
                _ => lines.insert(0, vec![label]),
            }
            for mut line in lines {
                line.insert(0, Span::raw("  "));
                out.push(Line::from(line));
            }
        }
    }
    out
}

fn part_cells(parts: &Parts) -> usize {
    parts.iter().map(|(text, _)| cells(text)).sum()
}

/// Renkli parçaları kelime sınırlarından böler. Sığan kod parçası bölünmez.
fn wrap_parts(parts: &Parts, width: usize) -> Vec<Parts> {
    if width == 0 {
        return Vec::new();
    }
    let mut out = vec![Parts::new()];
    let mut used = 0;
    for word in words_of(parts, width) {
        let size = part_cells(&word);
        if used > 0 && used + 1 + size > width {
            out.push(Parts::new());
            used = 0;
        }
        if used > 0 {
            join(&mut out, " ", Tone::Text);
            used += 1;
        }
        for (text, tone) in &word {
            if size <= width {
                join(&mut out, text, *tone);
                used += cells(text);
                continue;
            }
            for c in text.chars() {
                let size = char_cells(c);
                if used > 0 && used + size > width {
                    out.push(Parts::new());
                    used = 0;
                }
                join(&mut out, c.encode_utf8(&mut [0; 4]), *tone);
                used += size;
            }
        }
    }
    out
}

/// Son satırın sonuna yazar; aynı renkteki yazılar tek parça kalır.
fn join(lines: &mut [Parts], text: &str, tone: Tone) {
    let Some(line) = lines.last_mut() else {
        return;
    };
    match line.last_mut() {
        Some((last, same)) if *same == tone => last.push_str(text),
        _ => line.push((text.into(), tone)),
    }
}

/// Boşlukla ayrılan sözcükler; bir sözcük birkaç renkten oluşabilir ("ls,").
fn words_of(parts: &Parts, width: usize) -> Vec<Parts> {
    let mut words = vec![Parts::new()];
    for (text, tone) in parts {
        if *tone == Tone::Code && cells(text) <= width {
            join(&mut words, text, *tone);
            continue;
        }
        for (i, piece) in text.split(char::is_whitespace).enumerate() {
            if i > 0 {
                words.push(Parts::new());
            }
            if !piece.is_empty() {
                join(&mut words, piece, *tone);
            }
        }
    }
    words.retain(|word| !word.is_empty());
    words
}

/// Yazının ekranda kapladığı hücre.
fn cells(text: &str) -> usize {
    Span::raw(text).width()
}

/// Satır ve sütun sayıları ekrandan büyük olmaz; taşarsa en büyüğünde kalır.
fn rows_of(count: usize) -> u16 {
    u16::try_from(count).unwrap_or(u16::MAX)
}

fn char_cells(c: char) -> usize {
    cells(c.encode_utf8(&mut [0; 4]))
}

/// Sığmayan yazıyı "…" ile keser.
fn cut(text: &str, width: usize) -> String {
    if cells(text) <= width {
        return text.to_string();
    }
    let Some(room) = width.checked_sub(1) else {
        return String::new();
    };
    let mut kept = String::new();
    let mut used = 0;
    for c in text.chars() {
        used += char_cells(c);
        if used > room {
            break;
        }
        kept.push(c);
    }
    format!("{}…", kept.trim_end())
}

/// Yazının sığan son kısmı.
fn tail(text: &str, width: usize) -> String {
    let mut used = 0;
    let mut start = text.len();
    for (at, c) in text.char_indices().rev() {
        used += char_cells(c);
        if used > width {
            break;
        }
        start = at;
    }
    text[start..].to_string()
}

fn pad(text: &str, width: usize) -> String {
    format!("{text}{}", " ".repeat(width.saturating_sub(cells(text))))
}

/// Yarım ad göstermez: sığan bütün adlar.
fn whole_names(names: &[String], width: usize) -> String {
    let mut line = String::new();
    for name in names {
        let gap = usize::from(!line.is_empty());
        if cells(&line) + gap + cells(name) > width {
            break;
        }
        line.push_str(&" ".repeat(gap));
        line.push_str(name);
    }
    line
}

/// Komut çıktısını boşluklarını koruyarak böler; devamı içeriden başlar.
fn fold(text: &str, width: usize) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = text;
    loop {
        let indent = match out.is_empty() {
            true => 0,
            false => FOLD_INDENT.min(width / 4),
        };
        let room = width - indent;
        let mut used = 0;
        let end = rest.char_indices().find(|(_, c)| {
            used += char_cells(*c);
            used > room
        });
        // Sığan bir şey yoksa bölmek de sonuç vermez.
        let end = match end {
            Some((0, _)) => return out,
            Some((end, _)) => end,
            None => rest.len(),
        };
        // Bölünen yer sözcük ortasıysa sözcüğün başına dönülür.
        let split = match rest[end..].starts_with(' ') || end == rest.len() {
            true => end,
            false => match rest[..end].trim_start().rfind(' ') {
                Some(_) => rest[..end].rfind(' ').unwrap_or(end),
                None => end,
            },
        };
        let (line, after) = rest.split_at(split);
        out.push(format!("{}{}", " ".repeat(indent), line.trim_end()));
        rest = after.trim_start();
        if rest.is_empty() {
            return out;
        }
    }
}

/// Kelime sınırlarından böler; sığmayan tek kelimeyi ortasından böler.
pub fn wrap(text: &str, width: usize) -> Vec<String> {
    if width == 0 {
        return Vec::new();
    }
    let mut out = Vec::new();
    for paragraph in text.lines() {
        let mut line = String::new();
        let mut used = 0;
        for word in paragraph.split_whitespace() {
            let size = cells(word);
            if used > 0 && used + 1 + size > width {
                out.push(std::mem::take(&mut line));
                used = 0;
            }
            if used > 0 {
                line.push(' ');
                used += 1;
            }
            if size <= width {
                line.push_str(word);
                used += size;
                continue;
            }
            for c in word.chars() {
                let size = char_cells(c);
                if used + size > width && used > 0 {
                    out.push(std::mem::take(&mut line));
                    used = 0;
                }
                line.push(c);
                used += size;
            }
        }
        out.push(line);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const GIB: u64 = 1024 * 1024 * 1024;

    #[test]
    fn amounts_share_the_unit_of_the_total() {
        let tr = |used, total| {
            let (used, total) = amounts((used, total), true);
            format!("{used}/{total}")
        };
        assert_eq!(tr(GIB * 12 / 10, GIB * 38 / 10), "1,2/3,8 GB");
        assert_eq!(tr(GIB * 9, GIB * 40), "9/40 GB");
        assert_eq!(tr(800 * 1024 * 1024, 16 * GIB), "0,8/16 GB");
        assert_eq!(tr(210 * 1024 * 1024, 481 * 1024 * 1024), "210/481 MB");
        assert_eq!(tr(GIB * 512, GIB * 2048), "0,5/2 TB");
        let (used, total) = amounts((GIB * 12 / 10, 4 * GIB), false);
        assert_eq!((used.as_str(), total.as_str()), ("1.2", "4 GB"));
    }

    #[test]
    fn cutting_counts_cells_and_drops_the_loose_space() {
        assert_eq!(cut("mağaza", 6), "mağaza");
        assert_eq!(cut("mağazadan kur", 7), "mağaza…");
        assert_eq!(cut("disk doldu", 6), "disk…");
        assert_eq!(cut("日本語", 5), "日本…");
        assert_eq!(cut("日本語", 4), "日…");
        assert_eq!(cut("abc", 0), "");
    }

    #[test]
    fn the_end_of_a_long_query_stays_visible() {
        assert_eq!(tail("güvenlik duvarı", 6), "duvarı");
        assert_eq!(tail("ağ", 6), "ağ");
        assert_eq!(tail("日本語", 5), "本語");
        assert_eq!(tail("abc", 0), "");
    }

    #[test]
    fn wrapping_keeps_words_whole_when_they_fit() {
        assert_eq!(
            wrap("Önce anlatır, sonra yapar.", 14),
            ["Önce anlatır,", "sonra yapar."]
        );
        assert_eq!(wrap("a\n\nb", 9), ["a", "", "b"]);
        assert_eq!(
            wrap("/etc/apt/apt.conf.d yolu", 8),
            ["/etc/apt", "/apt.con", "f.d yolu"]
        );
        assert_eq!(wrap("日本語", 4), ["日本", "語"]);
        assert!(wrap("yazı", 0).is_empty());
    }

    #[test]
    fn only_whole_names_are_listed() {
        let names = ["ls", "cd", "pwd"].map(String::from);
        assert_eq!(whole_names(&names, 9), "ls cd pwd");
        assert_eq!(whole_names(&names, 8), "ls cd");
        assert_eq!(whole_names(&names, 1), "");
    }

    fn parts(text: &str) -> Vec<(String, Tone)> {
        // "`kod`" yazımı yalnızca sınavda kolaylık.
        let tone = |i: usize| if i % 2 == 1 { Tone::Code } else { Tone::Text };
        let pieces = text.split('`').enumerate();
        pieces.map(|(i, piece)| (piece.into(), tone(i))).collect()
    }

    fn shown(blocks: &[Block], width: usize) -> Vec<String> {
        let colors = crate::ui::theme::UiTheme::Default.page_colors();
        let lines = lines(blocks, width, &colors, "$ ");
        lines
            .iter()
            .map(|line| line.to_string().trim_end().to_string())
            .collect()
    }

    fn rich(lead: &str, text: &str) -> Block {
        Block::Rich {
            lead: lead.into(),
            parts: parts(text),
        }
    }

    #[test]
    fn styled_text_wraps_at_words_and_keeps_short_code_whole() {
        assert_eq!(
            shown(&[rich("", "Önce `ls -l` yaz, sonra bak.")], 14),
            ["Önce ls -l", "yaz, sonra", "bak."]
        );
        // Kodun bittiği yere yapışık nokta kopmaz.
        assert_eq!(shown(&[rich("", "sonu `-l`.")], 6), ["sonu", "-l."]);
        // Sığmayan kod boşluğundan bölünür.
        assert_eq!(
            shown(&[rich("", "`find ~ -name x`")], 8),
            ["find ~", "-name x"]
        );
        assert_eq!(shown(&[rich("", "`abcdef`")], 4), ["abcd", "ef"]);
    }

    #[test]
    fn a_list_item_hangs_under_its_own_text() {
        assert_eq!(
            shown(
                &[rich("• ", "klasörü listeler"), rich("10. ", "iki satır")],
                11
            ),
            ["• klasörü", "  listeler", "10. iki", "    satır"]
        );
    }

    #[test]
    fn styled_text_keeps_its_colors() {
        let colors = crate::ui::theme::UiTheme::Default.page_colors();
        let lines = lines(&[rich("", "yaz `ls` ve bak")], 40, &colors, "$ ");
        let code: String = lines[0]
            .spans
            .iter()
            .filter(|span| span.style.fg == Some(colors.code))
            .map(|span| span.content.as_ref())
            .collect();
        assert_eq!(code, "ls");
    }

    /// Program adı satırın sonundadır; kesilseydi görünmezdi.
    #[test]
    fn output_is_folded_and_keeps_its_columns() {
        let lines = ["tcp   LISTEN 0   0.0.0.0:22   sshd", "lo        127.0.0.1"];
        let blocks = lines.map(|line| Block::Output(line.into()));
        assert_eq!(
            shown(&blocks, 60),
            [
                "  tcp   LISTEN 0   0.0.0.0:22   sshd",
                "  lo        127.0.0.1"
            ]
        );
        assert_eq!(
            shown(&blocks, 32),
            [
                "  tcp   LISTEN 0   0.0.0.0:22",
                "      sshd",
                "  lo        127.0.0.1"
            ]
        );
        // Boşluğu olmayan uzun yazı da kaybolmaz.
        let long = Block::Output("a".repeat(30));
        let all: String = shown(&[long], 20).concat();
        assert_eq!(all.matches('a').count(), 30);
        for width in 0..12 {
            shown(&blocks, width);
        }
    }

    #[test]
    fn results_and_files_have_their_own_signs() {
        let blocks = [
            Block::File("/etc/hosts".into()),
            Block::Sweep(r"C:\Temp\*".into()),
            Block::Outcome("Açık.".into(), true),
            Block::Outcome("Hâlâ kapalı.".into(), false),
        ];
        assert_eq!(
            shown(&blocks, 40),
            ["+ /etc/hosts", r"- C:\Temp\*", "✓ Açık.", "! Hâlâ kapalı."]
        );
    }

    fn table() -> Block {
        let row = |cells: &[&str]| cells.iter().map(|cell| parts(cell)).collect();
        Block::Table {
            head: vec!["Hak".into(), "Dosyada".into(), "Sayı".into()],
            rows: vec![
                row(&["`r`", "içindekini okur", "4"]),
                row(&["`w`", "değiştirir", "2"]),
            ],
        }
    }

    #[test]
    fn a_table_keeps_its_columns() {
        assert_eq!(
            shown(&[table()], 40),
            [
                "Hak   Dosyada           Sayı",
                "r     içindekini okur   4",
                "w     değiştirir        2",
            ]
        );
        // Dar pencerede en geniş sütun kendi içinde bölünür.
        assert_eq!(
            shown(&[table()], 23),
            [
                "Hak   Dosyada      Sayı",
                "r     içindekini   4",
                "      okur",
                "w     değiştirir   2",
            ]
        );
    }

    #[test]
    fn a_table_that_does_not_fit_becomes_a_list() {
        assert_eq!(
            shown(&[table()], 18),
            [
                "r",
                "  Dosyada:",
                "  içindekini okur",
                "  Sayı: 4",
                "w",
                "  Dosyada:",
                "  değiştirir",
                "  Sayı: 2",
            ]
        );
    }
}
