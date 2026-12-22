//! Terminal ızgarasının çizimi.

use crate::glyphs;
use crate::palette;
use crate::session::{Session, Size};
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::index::{Column, Line, Point, Side};
use alacritty_terminal::term::cell::Flags;
use alacritty_terminal::term::TermMode;
use alacritty_terminal::vte::ansi::CursorShape;
use eframe::egui::text::{LayoutJob, TextFormat};
use eframe::egui::{
    pos2, vec2, Color32, Context, FontFamily, FontId, Painter, Pos2, Rect, Stroke, StrokeKind, Vec2,
};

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

pub fn paint(painter: &Painter, area: Rect, metrics: Metrics, session: &Session, focused: bool) {
    let term = session.term.lock();
    let content = term.renderable_content();
    let background = palette::resolve(
        alacritty_terminal::vte::ansi::Color::Named(
            alacritty_terminal::vte::ansi::NamedColor::Background,
        ),
        content.colors,
    );
    painter.rect_filled(painter.clip_rect(), 0.0, background);

    let cell = metrics.cell;
    let offset = content.display_offset as i32;
    let cursor = content.cursor;
    let show_cursor = cursor.shape != CursorShape::Hidden
        && content.mode.contains(TermMode::SHOW_CURSOR)
        && offset == 0;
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

        let mut fg = palette::resolve(item.cell.fg, content.colors);
        let mut bg = palette::resolve(item.cell.bg, content.colors);
        if flags.contains(Flags::DIM) {
            fg = palette::dim(fg);
        }
        if flags.contains(Flags::INVERSE) {
            std::mem::swap(&mut fg, &mut bg);
        }
        if content.selection.is_some_and(|s| s.contains(item.point)) {
            bg = palette::SELECTION;
        }
        let block_cursor = show_cursor
            && focused
            && cursor.shape == CursorShape::Block
            && cursor.point == item.point;
        if block_cursor {
            (fg, bg) = (bg, palette::FOREGROUND);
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

    if show_cursor {
        let at = area.min
            + vec2(
                cursor.point.column.0 as f32 * cell.x,
                cursor.point.line.0 as f32 * cell.y,
            );
        let rect = Rect::from_min_size(at, cell);
        let color = palette::FOREGROUND;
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
