//! Çerçeve, blok ve Braille karakterleri yazı tipi yerine şekil olarak çizilir:
//! yazı tipinin satır yüksekliği hücreye uymayınca çizgiler kopuk görünür.

use eframe::egui::{pos2, Color32, Painter, Pos2, Rect, Shape, Stroke};

/// Hücre merkezinden (yukarı, sağ, aşağı, sol) kollar: 0 yok, 1 ince, 2 kalın, 3 çift.
fn arms(c: char) -> Option<[u8; 4]> {
    Some(match c {
        '─' | '╌' | '┄' | '┈' => [0, 1, 0, 1],
        '━' | '╍' | '┅' | '┉' => [0, 2, 0, 2],
        '│' | '╎' | '┆' | '┊' => [1, 0, 1, 0],
        '┃' | '╏' | '┇' | '┋' => [2, 0, 2, 0],
        '┌' => [0, 1, 1, 0],
        '┐' => [0, 0, 1, 1],
        '└' => [1, 1, 0, 0],
        '┘' => [1, 0, 0, 1],
        '├' => [1, 1, 1, 0],
        '┤' => [1, 0, 1, 1],
        '┬' => [0, 1, 1, 1],
        '┴' => [1, 1, 0, 1],
        '┼' => [1, 1, 1, 1],
        '┏' => [0, 2, 2, 0],
        '┓' => [0, 0, 2, 2],
        '┗' => [2, 2, 0, 0],
        '┛' => [2, 0, 0, 2],
        '┣' => [2, 2, 2, 0],
        '┫' => [2, 0, 2, 2],
        '┳' => [0, 2, 2, 2],
        '┻' => [2, 2, 0, 2],
        '╋' => [2, 2, 2, 2],
        '═' => [0, 3, 0, 3],
        '║' => [3, 0, 3, 0],
        '╔' => [0, 3, 3, 0],
        '╗' => [0, 0, 3, 3],
        '╚' => [3, 3, 0, 0],
        '╝' => [3, 0, 0, 3],
        '╠' => [3, 3, 3, 0],
        '╣' => [3, 0, 3, 3],
        '╦' => [0, 3, 3, 3],
        '╩' => [3, 3, 0, 3],
        '╬' => [3, 3, 3, 3],
        '╴' => [0, 0, 0, 1],
        '╵' => [1, 0, 0, 0],
        '╶' => [0, 1, 0, 0],
        '╷' => [0, 0, 1, 0],
        _ => return None,
    })
}

/// Hücrenin doldurulan bölümleri (0..1) ve opaklık.
fn blocks(c: char) -> Option<(Vec<[f32; 4]>, f32)> {
    let quads = |bits: u8| {
        [
            (1, [0.0, 0.0, 0.5, 0.5]),
            (2, [0.5, 0.0, 1.0, 0.5]),
            (4, [0.0, 0.5, 0.5, 1.0]),
            (8, [0.5, 0.5, 1.0, 1.0]),
        ]
        .into_iter()
        .filter(|(bit, _)| bits & bit != 0)
        .map(|(_, r)| r)
        .collect::<Vec<_>>()
    };
    let eighths = |from: char| (c as u32 - from as u32 + 1) as f32 / 8.0;
    let full = [0.0, 0.0, 1.0, 1.0];
    Some(match c {
        '▀' => (vec![[0.0, 0.0, 1.0, 0.5]], 1.0),
        '▁'..='█' => (vec![[0.0, 1.0 - eighths('▁'), 1.0, 1.0]], 1.0),
        '▉'..='▏' => (vec![[0.0, 0.0, 1.0 - eighths('▉'), 1.0]], 1.0),
        '▐' => (vec![[0.5, 0.0, 1.0, 1.0]], 1.0),
        '░' => (vec![full], 0.25),
        '▒' => (vec![full], 0.5),
        '▓' => (vec![full], 0.75),
        '▔' => (vec![[0.0, 0.0, 1.0, 0.125]], 1.0),
        '▕' => (vec![[0.875, 0.0, 1.0, 1.0]], 1.0),
        '▖' => (quads(4), 1.0),
        '▗' => (quads(8), 1.0),
        '▘' => (quads(1), 1.0),
        '▙' => (quads(1 | 4 | 8), 1.0),
        '▚' => (quads(1 | 8), 1.0),
        '▛' => (quads(1 | 2 | 4), 1.0),
        '▜' => (quads(1 | 2 | 8), 1.0),
        '▝' => (quads(2), 1.0),
        '▞' => (quads(2 | 4), 1.0),
        '▟' => (quads(2 | 4 | 8), 1.0),
        _ => return None,
    })
}

/// Karakteri şekil olarak çizer; `false` dönerse yazı tipi kullanılmalıdır.
pub fn draw(painter: &Painter, cell: Rect, c: char, color: Color32) -> bool {
    if !('\u{2500}'..='\u{259f}').contains(&c) && !('\u{2800}'..='\u{28ff}').contains(&c) {
        return false;
    }
    let px = 1.0 / painter.ctx().pixels_per_point();
    let snap = |v: f32| (v / px).round() * px;
    let fill = |r: Rect| {
        let r = Rect::from_min_max(
            pos2(snap(r.min.x), snap(r.min.y)),
            pos2(snap(r.max.x), snap(r.max.y)),
        );
        painter.rect_filled(r, 0.0, color);
    };
    let thin = (cell.width() / 9.0).max(px);
    let mid = cell.center();

    if let Some([up, right, down, left]) = arms(c) {
        // Çift çizgi iki paralel ince koldur; kollar köşede birbirine ulaşır.
        let bars = |weight: u8| match weight {
            0 => vec![],
            3 => vec![(-1.5 * thin, thin), (1.5 * thin, thin)],
            2 => vec![(0.0, 2.0 * thin)],
            _ => vec![(0.0, thin)],
        };
        let reach = |a: u8, b: u8| bars(a.max(b)).last().map_or(0.0, |(o, w)| o + w / 2.0);
        let (rx, ry) = (reach(up, down), reach(left, right));
        for (weight, y0, y1) in [
            (up, cell.top(), mid.y + ry),
            (down, mid.y - ry, cell.bottom()),
        ] {
            for (o, w) in bars(weight) {
                let x = mid.x + o - w / 2.0;
                fill(Rect::from_min_max(pos2(x, y0), pos2(x + w, y1)));
            }
        }
        for (weight, x0, x1) in [
            (left, cell.left(), mid.x + rx),
            (right, mid.x - rx, cell.right()),
        ] {
            for (o, w) in bars(weight) {
                let y = mid.y + o - w / 2.0;
                fill(Rect::from_min_max(pos2(x0, y), pos2(x1, y + w)));
            }
        }
        return true;
    }

    // Yuvarlak köşe: iki kenar ortasını çeyrek yayla birleştir.
    if let Some((x, y)) = match c {
        '╭' => Some((cell.right(), cell.bottom())),
        '╮' => Some((cell.left(), cell.bottom())),
        '╰' => Some((cell.right(), cell.top())),
        '╯' => Some((cell.left(), cell.top())),
        _ => None,
    } {
        let r = cell.width() / 2.0;
        let (sx, sy) = ((x - mid.x).signum(), (y - mid.y).signum());
        let mut points: Vec<Pos2> = vec![pos2(mid.x, y)];
        points.extend((0..=6).map(|i| {
            let a = std::f32::consts::FRAC_PI_2 * i as f32 / 6.0;
            pos2(
                mid.x + sx * r * (1.0 - a.cos()),
                mid.y + sy * r * (1.0 - a.sin()),
            )
        }));
        points.push(pos2(x, mid.y));
        painter.add(Shape::line(points, Stroke::new(thin.max(1.2 * px), color)));
        return true;
    }

    if let Some((rects, alpha)) = blocks(c) {
        let color = color.gamma_multiply(alpha);
        for [x0, y0, x1, y1] in rects {
            let at = |x: f32, y: f32| {
                pos2(
                    snap(cell.left() + x * cell.width()),
                    snap(cell.top() + y * cell.height()),
                )
            };
            painter.rect_filled(Rect::from_min_max(at(x0, y0), at(x1, y1)), 0.0, color);
        }
        return true;
    }

    if ('\u{2800}'..='\u{28ff}').contains(&c) {
        for (x, y) in braille_dots(c) {
            let at = pos2(
                cell.left() + cell.width() * (0.25 + 0.5 * x as f32),
                cell.top() + cell.height() * (0.125 + 0.25 * y as f32),
            );
            painter.circle_filled(at, (cell.width() * 0.13).max(px), color);
        }
        return true;
    }
    false
}

/// Braille karakterinin dolu noktaları: (sütun 0..2, satır 0..4).
fn braille_dots(c: char) -> Vec<(u8, u8)> {
    const DOTS: [(u8, u8); 8] = [
        (0, 0),
        (0, 1),
        (0, 2),
        (1, 0),
        (1, 1),
        (1, 2),
        (0, 3),
        (1, 3),
    ];
    let bits = c as u32 - 0x2800;
    (0..8)
        .filter(|i| bits & (1 << i) != 0)
        .map(|i| DOTS[i])
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn neighbouring_box_characters_meet() {
        // Sağa giden her kolun yanındaki karakterde sola giden aynı kol olmalı.
        for (a, b) in [('┌', '─'), ('─', '┐'), ('╔', '═'), ('┣', '━'), ('├', '┤')]
        {
            assert_eq!(arms(a).unwrap()[1], arms(b).unwrap()[3], "{a}{b}");
        }
        for (a, b) in [('┌', '│'), ('│', '└'), ('║', '╝'), ('┃', '┻')] {
            assert_eq!(arms(a).unwrap()[2], arms(b).unwrap()[0], "{a}/{b}");
        }
    }

    #[test]
    fn block_elements_fill_the_right_fraction() {
        let area = |c| {
            let (rects, _) = blocks(c).unwrap();
            let sum: f32 = rects.iter().map(|r| (r[2] - r[0]) * (r[3] - r[1])).sum();
            (sum * 8.0).round() as u32
        };
        assert_eq!(area('▁'), 1);
        assert_eq!(area('▄'), 4);
        assert_eq!(area('█'), 8);
        assert_eq!(area('▉'), 7);
        assert_eq!(area('▌'), 4);
        assert_eq!(area('▏'), 1);
        assert_eq!(area('▙'), 6);
    }

    #[test]
    fn braille_bits_map_to_dots() {
        assert_eq!(braille_dots('⠀'), vec![]);
        assert_eq!(braille_dots('⠁'), vec![(0, 0)]);
        assert_eq!(braille_dots('⢀'), vec![(1, 3)]);
        assert_eq!(braille_dots('⣿').len(), 8);
    }
}
