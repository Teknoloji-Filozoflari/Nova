//! Terminal renkleri.

use alacritty_terminal::term::color::Colors;
use alacritty_terminal::vte::ansi::{Color, NamedColor, Rgb};
use eframe::egui::Color32;

pub const BACKGROUND: Color32 = Color32::from_rgb(0x0d, 0x11, 0x17);
pub const FOREGROUND: Color32 = Color32::from_rgb(0xd5, 0xd9, 0xe8);
pub const SELECTION: Color32 = Color32::from_rgb(0x3a, 0x44, 0x66);
pub const ACCENT: Color32 = Color32::from_rgb(0x7a, 0xa2, 0xf7);

const ANSI: [(u8, u8, u8); 16] = [
    (0x2a, 0x2e, 0x3f),
    (0xf0, 0x6c, 0x7e),
    (0x9a, 0xd0, 0x72),
    (0xe3, 0xb3, 0x64),
    (0x7a, 0xa2, 0xf7),
    (0xbf, 0x95, 0xf9),
    (0x6d, 0xcb, 0xe8),
    (0xb4, 0xba, 0xd0),
    (0x5b, 0x63, 0x82),
    (0xff, 0x86, 0x96),
    (0xb3, 0xe5, 0x8c),
    (0xf7, 0xcb, 0x7f),
    (0x99, 0xba, 0xff),
    (0xd2, 0xb1, 0xff),
    (0x8f, 0xe0, 0xf7),
    (0xf2, 0xf4, 0xfb),
];

/// 256 renk paletinin ve adlandırılmış renklerin varsayılan değeri.
pub fn default_color(index: usize) -> Color32 {
    let cube = |v: usize| if v == 0 { 0 } else { (55 + 40 * v) as u8 };
    match index {
        0..=15 => {
            let (r, g, b) = ANSI[index];
            Color32::from_rgb(r, g, b)
        }
        16..=231 => {
            let i = index - 16;
            Color32::from_rgb(cube(i / 36), cube(i / 6 % 6), cube(i % 6))
        }
        232..=255 => Color32::from_gray((8 + 10 * (index - 232)) as u8),
        i if i == NamedColor::Background as usize => BACKGROUND,
        i if (NamedColor::DimBlack as usize..=NamedColor::DimWhite as usize).contains(&i) => {
            dim(default_color(i - NamedColor::DimBlack as usize))
        }
        i if i == NamedColor::DimForeground as usize => dim(FOREGROUND),
        _ => FOREGROUND,
    }
}

/// Hücre rengi; uygulamanın OSC ile değiştirdiği renkler önceliklidir.
pub fn resolve(color: Color, colors: &Colors) -> Color32 {
    let index = match color {
        Color::Spec(rgb) => return Color32::from_rgb(rgb.r, rgb.g, rgb.b),
        Color::Indexed(i) => i as usize,
        Color::Named(name) => name as usize,
    };
    colors[index].map_or_else(
        || default_color(index),
        |c| Color32::from_rgb(c.r, c.g, c.b),
    )
}

pub fn dim(c: Color32) -> Color32 {
    let f = |v: u8| (u16::from(v) * 2 / 3) as u8;
    Color32::from_rgb(f(c.r()), f(c.g()), f(c.b()))
}

pub fn to_rgb(c: Color32) -> Rgb {
    Rgb {
        r: c.r(),
        g: c.g(),
        b: c.b(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_256_color_cube_and_grays_match_xterm() {
        assert_eq!(default_color(16), Color32::from_rgb(0, 0, 0));
        assert_eq!(default_color(208), Color32::from_rgb(255, 135, 0));
        assert_eq!(default_color(231), Color32::from_rgb(255, 255, 255));
        assert_eq!(default_color(232), Color32::from_gray(8));
        assert_eq!(default_color(255), Color32::from_gray(238));
    }

    #[test]
    fn colors_set_by_the_application_win() {
        let mut colors = Colors::default();
        assert_eq!(resolve(Color::Indexed(1), &colors), default_color(1));
        colors[1] = Some(Rgb { r: 1, g: 2, b: 3 });
        assert_eq!(
            resolve(Color::Named(NamedColor::Red), &colors),
            Color32::from_rgb(1, 2, 3)
        );
    }
}
