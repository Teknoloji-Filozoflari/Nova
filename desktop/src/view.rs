//! Terminal ızgarasının çizimi.

use crate::glyphs;
use crate::palette::Theme;
use crate::session::{Session, Size};
use alacritty_terminal::event::EventListener;
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::index::{Column, Line, Point, Side};
use alacritty_terminal::term::cell::Flags;
use alacritty_terminal::term::color::COUNT as COLOR_COUNT;
use alacritty_terminal::term::{RenderableContent, RenderableCursor, Term, TermMode};
use alacritty_terminal::vte::ansi::{Color, CursorShape};
use eframe::egui::text::{LayoutJob, TextFormat};
use eframe::egui::{
    pos2, vec2, Color32, Context, FontFamily, FontId, Painter, Pos2, Rect, Stroke, StrokeKind, Vec2,
};
use std::hash::{DefaultHasher, Hash, Hasher};

pub const BOLD: &str = "bold";
const FONT_SIZE: f32 = 14.0;

#[derive(Debug, Clone, Copy)]
pub struct Metrics {
    pub cell: Vec2,
    /// Yazı tipinin doğal genişliği ile piksele yuvarlanmış hücre arasındaki fark.
    spacing: f32,
    px: f32,
}

impl Metrics {
    pub fn new(ctx: &Context) -> Self {
        let font = FontId::new(FONT_SIZE, FontFamily::Monospace);
        let (w, h) = ctx.fonts_mut(|f| (f.glyph_width(&font, 'M'), f.row_height(&font)));
        let px = ctx.pixels_per_point();
        let cell = vec2(
            (w * px).round().max(1.0) / px,
            (h * px).ceil().max(1.0) / px,
        );
        Self {
            cell,
            spacing: cell.x - w,
            px,
        }
    }

    pub fn size(&self, area: Rect) -> Size {
        let fit = |total: f32, one: f32| ((total / one + 0.01) as usize).clamp(2, 1000);
        Size {
            cols: fit(area.width(), self.cell.x),
            rows: fit(area.height(), self.cell.y),
            cell: (
                (self.cell.x * self.px) as u16,
                (self.cell.y * self.px) as u16,
            ),
        }
    }

    /// Ekrandaki konumun hücresi ve hücrenin hangi yarısı olduğu.
    pub fn cell_at(&self, area: Rect, pos: Pos2, size: Size) -> (usize, usize, Side) {
        let p = (pos - area.min) / self.cell;
        let side = if p.x.fract() > 0.5 {
            Side::Right
        } else {
            Side::Left
        };
        let clamp = |v: f32, n: usize| (v.max(0.0) as usize).min(n - 1);
        (clamp(p.x, size.cols), clamp(p.y, size.rows), side)
    }
}

pub fn grid_point(col: usize, row: usize, display_offset: usize) -> Point {
    Point::new(Line(row as i32 - display_offset as i32), Column(col))
}

/// Ekranda görünen imleç; gizliyse ya da geçmişe kaydırılmışsa `None`.
fn visible_cursor(content: &RenderableContent) -> Option<RenderableCursor> {
    (content.cursor.shape != CursorShape::Hidden
        && content.mode.contains(TermMode::SHOW_CURSOR)
        && content.display_offset == 0)
        .then_some(content.cursor)
}

/// [`paint`]'in terminalden okuduğu her şeyin özeti. Aynı özet aynı görüntü
/// demektir: imleci yeniden gizlemek gibi etkisiz yazımlar özeti değiştirmez.
pub fn signature<T: EventListener>(term: &Term<T>) -> u64 {
    let content = term.renderable_content();
    let at = |p: Point| (p.line.0, p.column.0);
    let mut hash = DefaultHasher::new();
    visible_cursor(&content)
        .map(|c| (at(c.point), c.shape as u8))
        .hash(&mut hash);
    content.display_offset.hash(&mut hash);
    content
        .selection
        .map(|s| (at(s.start), at(s.end), s.is_block))
        .hash(&mut hash);
    for i in 0..COLOR_COUNT {
        content.colors[i].map(|c| (c.r, c.g, c.b)).hash(&mut hash);
    }
    for item in content.display_iter {
        item.cell.c.hash(&mut hash);
        hash_color(item.cell.fg, &mut hash);
        hash_color(item.cell.bg, &mut hash);
        item.cell.flags.bits().hash(&mut hash);
        item.cell.zerowidth().hash(&mut hash);
    }
    hash.finish()
}

fn hash_color(color: Color, hash: &mut impl Hasher) {
    match color {
        Color::Named(name) => (0u8, name as u32).hash(hash),
        Color::Indexed(i) => (0u8, u32::from(i)).hash(hash),
        Color::Spec(c) => (1u8, u32::from_be_bytes([0, c.r, c.g, c.b])).hash(hash),
    }
}

#[derive(Clone, PartialEq)]
struct Style {
    color: Color32,
    bold: bool,
    italic: bool,
}

/// Aynı biçimli, yan yana karakterler tek seferde yazılır.
struct Run {
    at: Pos2,
    text: String,
    style: Style,
}

impl Run {
    fn paint(self, painter: &Painter, spacing: f32) {
        let family = if self.style.bold {
            FontFamily::Name(BOLD.into())
        } else {
            FontFamily::Monospace
        };
        let format = TextFormat {
            font_id: FontId::new(FONT_SIZE, family),
            color: self.style.color,
            italics: self.style.italic,
            extra_letter_spacing: spacing,
            ..Default::default()
        };
        let galley = painter.layout_job(LayoutJob::single_section(self.text, format));
        painter.galley(self.at, galley, self.style.color);
    }
}

pub fn paint(
    painter: &Painter,
    area: Rect,
    metrics: Metrics,
    theme: &Theme,
    session: &Session,
    focused: bool,
) {
    let term = session.lock_for_paint();
    let content = term.renderable_content();
    let theme = theme.in_tab(content.colors);
    let background = theme.background;
    painter.rect_filled(painter.clip_rect(), 0.0, background);

    let cell = metrics.cell;
    let offset = content.display_offset as i32;
    let cursor = visible_cursor(&content);
    let last_line = term.screen_lines() as i32;
    let mut runs: Vec<Run> = Vec::new();
    let mut open: Option<(Run, Point)> = None;

    for item in content.display_iter {
        let row = item.point.line.0 + offset;
        let flags = item.cell.flags;
        if row >= last_line || flags.intersects(Flags::WIDE_CHAR_SPACER) {
            continue;
        }
        let width = if flags.contains(Flags::WIDE_CHAR) {
            2.0
        } else {
            1.0
        };
        let at = area.min + vec2(item.point.column.0 as f32 * cell.x, row as f32 * cell.y);
        let rect = Rect::from_min_size(at, vec2(cell.x * width, cell.y));

        let mut fg = theme.resolve(item.cell.fg, content.colors);
        let mut bg = theme.resolve(item.cell.bg, content.colors);
        if flags.contains(Flags::DIM) {
            fg = theme.dim(fg);
        }
        if flags.contains(Flags::INVERSE) {
            std::mem::swap(&mut fg, &mut bg);
        }
        if content.selection.is_some_and(|s| s.contains(item.point)) {
            bg = theme.selection();
        }
        let block_cursor = focused
            && cursor.is_some_and(|c| c.shape == CursorShape::Block && c.point == item.point);
        if block_cursor {
            (fg, bg) = (bg, theme.accent);
        }
        if bg != background {
            painter.rect_filled(rect, 0.0, bg);
        }
        if flags.intersects(Flags::ALL_UNDERLINES) {
            let y = rect.bottom() - 1.5 / metrics.px;
            painter.hline(rect.x_range(), y, Stroke::new(1.0, fg));
        }
        if flags.contains(Flags::STRIKEOUT) {
            painter.hline(rect.x_range(), rect.center().y, Stroke::new(1.0, fg));
        }

        let c = item.cell.c;
        if flags.contains(Flags::HIDDEN) || c == ' ' || c == '\t' {
            continue;
        }
        if glyphs::draw(painter, rect, c, fg) {
            continue;
        }
        let style = Style {
            color: fg,
            bold: flags.contains(Flags::BOLD),
            italic: flags.contains(Flags::ITALIC),
        };
        // Yalnızca ASCII'nin genişliği yazı tipinde kesin aynıdır; kalanlar
        // hücresine tek tek yerleşir ki satır kaymasın.
        let next = Point::new(item.point.line, item.point.column + 1);
        if c.is_ascii() {
            match &mut open {
                Some((run, expected)) if *expected == item.point && run.style == style => {
                    run.text.push(c);
                    *expected = next;
                }
                _ => {
                    let text = c.to_string();
                    runs.extend(
                        open.replace((Run { at, text, style }, next))
                            .map(|(r, _)| r),
                    );
                }
            }
        } else {
            let mut text = c.to_string();
            text.extend(item.cell.zerowidth().into_iter().flatten());
            runs.push(Run { at, text, style });
        }
    }
    runs.extend(open.map(|(run, _)| run));
    drop(term);
    for run in runs {
        run.paint(painter, metrics.spacing);
    }

    if let Some(cursor) = cursor {
        let at = area.min
            + vec2(
                cursor.point.column.0 as f32 * cell.x,
                cursor.point.line.0 as f32 * cell.y,
            );
        let rect = Rect::from_min_size(at, cell);
        let color = theme.accent;
        match cursor.shape {
            CursorShape::Beam if focused => {
                painter.rect_filled(Rect::from_min_size(at, vec2(2.0, cell.y)), 0.0, color);
            }
            CursorShape::Underline if focused => {
                let top = pos2(rect.left(), rect.bottom() - 2.0);
                painter.rect_filled(Rect::from_min_max(top, rect.max), 0.0, color);
            }
            CursorShape::Block if focused => {}
            _ => {
                painter.rect_stroke(rect, 0.0, Stroke::new(1.0, color), StrokeKind::Inside);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alacritty_terminal::event::VoidListener;
    use alacritty_terminal::term::Config;
    use alacritty_terminal::vte::ansi::Processor;

    const SIZE: Size = Size {
        cols: 20,
        rows: 5,
        cell: (8, 16),
    };

    /// `before` yazılmış ekrana `then` yazmak görüntüyü değiştirir mi?
    fn changes(before: &str, then: &str) -> bool {
        let mut term = Term::new(Config::default(), &SIZE, VoidListener);
        let mut parser: Processor = Processor::new();
        parser.advance(&mut term, before.as_bytes());
        let first = signature(&term);
        parser.advance(&mut term, then.as_bytes());
        signature(&term) != first
    }

    #[test]
    fn writes_without_a_visible_effect_keep_the_signature() {
        // Nova'nın boştayken her karede yazdığı dizi.
        let idle = "\x1b[39m\x1b[49m\x1b[59m\x1b[0m\x1b[?25l";
        assert!(!changes("\x1b[?25lnova", idle));
        assert!(!changes("nova", "\rnova"), "aynı metin yeniden yazıldı");
        assert!(!changes("\x1b[?25lnova", "\x1b[2;2H"), "gizli imleç oynadı");
    }

    #[test]
    fn everything_that_is_drawn_changes_the_signature() {
        assert!(changes("nova", "!"));
        assert!(changes("nova", "\x1b[1;1H"), "imleç oynadı");
        assert!(changes("nova", "\x1b[?25l"), "imleç gizlendi");
        assert!(changes("nova", "\x1b[4 q"), "imleç biçimi");
        assert!(changes("\x1b[?25lnova", "\r\x1b[31mnova"), "yazı rengi");
        assert!(changes("\x1b[?25lnova", "\r\x1b[38;2;1;2;3mnova"));
        assert!(changes("\x1b[?25lnova", "\r\x1b[44mnova"), "zemin");
        assert!(changes("\x1b[?25lnova", "\r\x1b[1mnova"), "kalın");
        assert!(changes("\x1b[?25le", "\u{301}"), "birleşen im");
        assert!(changes("nova", "\x1b]4;1;#010203\x07"), "palet");
    }
}
