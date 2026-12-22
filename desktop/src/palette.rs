//! Pencerenin ve terminalin renkleri.
//!
//! Tema Nova'dan gelir: Nova yazı, zemin ve vurgu (imleç) rengini standart
//! OSC 10/11/12 dizileriyle bildirir. Kalan her şey bu üçünden türetilir; Nova
//! tema eklediğinde burada bir şey değişmez.

use alacritty_terminal::term::color::Colors;
use alacritty_terminal::vte::ansi::{Color, NamedColor, Rgb};
use eframe::egui::{self, Color32, Visuals};

/// Koyu zemin için 16 temel renk.
const DARK: [u32; 16] = [
    0x2a2e3f, 0xf06c7e, 0x9ad072, 0xe3b364, 0x7aa2f7, 0xbf95f9, 0x6dcbe8, 0xb4bad0, //
    0x5b6382, 0xff8696, 0xb3e58c, 0xf7cb7f, 0x99baff, 0xd2b1ff, 0x8fe0f7, 0xf2f4fb,
];

/// Açık zemin için 16 temel renk. "Beyaz" da koyudur: programlar onu düz yazı
/// rengi olarak kullanır, açık zeminde gerçek beyaz okunmazdı.
const LIGHT: [u32; 16] = [
    0x0f141a, 0xc0212c, 0x116329, 0x7d4e00, 0x0860c4, 0x7a45d6, 0x14676e, 0x59616b, //
    0x68707a, 0xa40e26, 0x1a7030, 0x8a5a00, 0x0a50a8, 0x9333b0, 0x1c6b80, 0x434b55,
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Theme {
    pub background: Color32,
    pub foreground: Color32,
    pub accent: Color32,
}

impl Default for Theme {
    /// Nova'nın varsayılan teması; Nova kendi temasını bildirene kadar.
    fn default() -> Self {
        Self {
            background: Color32::from_rgb(13, 17, 23),
            foreground: Color32::from_rgb(165, 179, 207),
            accent: Color32::from_rgb(0, 229, 255),
        }
    }
}

impl Theme {
    /// Programın OSC ile bildirdiği tema; üç renk de verilmediyse `None`.
    pub fn announced(colors: &Colors) -> Option<Self> {
        let get = |name: NamedColor| colors[name].map(from_rgb);
        Some(Self {
            background: get(NamedColor::Background)?,
            foreground: get(NamedColor::Foreground)?,
            accent: get(NamedColor::Cursor)?,
        })
    }

    /// Bir sekmenin geçerli teması. Program kendi zeminini seçtiyse açık/koyu
    /// renk tablosu ve seçim rengi de o zemine göre belirlenir.
    pub fn in_tab(&self, colors: &Colors) -> Self {
        let get = |name: NamedColor, default| colors[name].map_or(default, from_rgb);
        Self {
            background: get(NamedColor::Background, self.background),
            foreground: get(NamedColor::Foreground, self.foreground),
            accent: get(NamedColor::Cursor, self.accent),
        }
    }

    pub fn is_light(&self) -> bool {
        luminance(self.background) > luminance(self.foreground)
    }

    /// Sekme çubuğu ve pencere kutularının zemini.
    pub fn header(&self) -> Color32 {
        mix(self.background, self.foreground, 0.08)
    }

    pub fn button(&self) -> Color32 {
        mix(self.background, self.foreground, 0.2)
    }

    pub fn muted(&self) -> Color32 {
        mix(self.background, self.foreground, 0.68)
    }

    pub fn selection(&self) -> Color32 {
        mix(self.background, self.accent, 0.3)
    }

    /// Soluk (SGR 2) yazı: açık temada da zemine yaklaşır.
    pub fn dim(&self, c: Color32) -> Color32 {
        mix(c, self.background, 0.35)
    }

    /// 256 renk paletinin ve adlandırılmış renklerin varsayılan değeri.
    pub fn default_color(&self, index: usize) -> Color32 {
        let cube = |v: usize| if v == 0 { 0 } else { (55 + 40 * v) as u8 };
        match index {
            0..=15 => {
                let table = if self.is_light() { LIGHT } else { DARK };
                let [_, r, g, b] = table[index].to_be_bytes();
                Color32::from_rgb(r, g, b)
            }
            16..=231 => {
                let i = index - 16;
                Color32::from_rgb(cube(i / 36), cube(i / 6 % 6), cube(i % 6))
            }
            232..=255 => Color32::from_gray((8 + 10 * (index - 232)) as u8),
            i if i == NamedColor::Background as usize => self.background,
            i if i == NamedColor::Cursor as usize => self.accent,
            i if (NamedColor::DimBlack as usize..=NamedColor::DimWhite as usize).contains(&i) => {
                self.dim(self.default_color(i - NamedColor::DimBlack as usize))
            }
            i if i == NamedColor::DimForeground as usize => self.dim(self.foreground),
            _ => self.foreground,
        }
    }

    /// Hücre rengi; uygulamanın OSC ile değiştirdiği renkler önceliklidir.
    pub fn resolve(&self, color: Color, colors: &Colors) -> Color32 {
        match color {
            Color::Spec(rgb) => from_rgb(rgb),
            Color::Indexed(i) => self.indexed(i as usize, colors),
            Color::Named(name) => self.indexed(name as usize, colors),
        }
    }

    pub fn indexed(&self, index: usize, colors: &Colors) -> Color32 {
        colors[index].map_or_else(|| self.default_color(index), from_rgb)
    }

    /// Onay penceresi, düğmeler ve ipuçları için egui görünümü.
    pub fn apply(&self, ctx: &egui::Context) {
        let (theme, mut visuals) = if self.is_light() {
            (egui::Theme::Light, Visuals::light())
        } else {
            (egui::Theme::Dark, Visuals::dark())
        };
        visuals.override_text_color = Some(self.foreground);
        visuals.window_fill = self.header();
        visuals.panel_fill = self.background;
        visuals.widgets.inactive.weak_bg_fill = self.button();
        visuals.widgets.hovered.weak_bg_fill = mix(self.background, self.accent, 0.35);
        visuals.widgets.active.weak_bg_fill = mix(self.background, self.accent, 0.5);
        // Sistem teması değil Nova'nınki geçerlidir.
        ctx.set_theme(theme);
        ctx.set_visuals_of(theme, visuals);
    }
}

fn mix(from: Color32, to: Color32, amount: f32) -> Color32 {
    let f = |a: u8, b: u8| (f32::from(a) + (f32::from(b) - f32::from(a)) * amount).round() as u8;
    Color32::from_rgb(
        f(from.r(), to.r()),
        f(from.g(), to.g()),
        f(from.b(), to.b()),
    )
}

/// WCAG bağıl parlaklığı (0–1).
fn luminance(c: Color32) -> f32 {
    let f = |v: u8| {
        let v = f32::from(v) / 255.0;
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * f(c.r()) + 0.7152 * f(c.g()) + 0.0722 * f(c.b())
}

fn from_rgb(c: Rgb) -> Color32 {
    Color32::from_rgb(c.r, c.g, c.b)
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
    use crate::session::Size;
    use alacritty_terminal::event::VoidListener;
    use alacritty_terminal::term::Config;
    use alacritty_terminal::vte::ansi::Processor;
    use alacritty_terminal::Term;

    /// Nova'nın açık teması; dizi `src/ui/theme.rs` testindekiyle aynıdır.
    const NOVA_LIGHT: &str = "\x1b]10;#141c28\x1b\\\x1b]11;#ecf0f5\x1b\\\x1b]12;#0078c8\x1b\\";

    fn announced(output: &str) -> Option<Theme> {
        let size = Size {
            cols: 10,
            rows: 2,
            cell: (8, 16),
        };
        let mut term = Term::new(Config::default(), &size, VoidListener);
        let mut parser: Processor = Processor::new();
        parser.advance(&mut term, output.as_bytes());
        Theme::announced(term.colors())
    }

    fn light() -> Theme {
        announced(NOVA_LIGHT).unwrap()
    }

    fn contrast(a: Color32, b: Color32) -> f32 {
        let (a, b) = (luminance(a) + 0.05, luminance(b) + 0.05);
        a.max(b) / a.min(b)
    }

    #[test]
    fn the_theme_nova_announces_is_understood() {
        assert_eq!(
            announced(NOVA_LIGHT),
            Some(Theme {
                background: Color32::from_rgb(236, 240, 245),
                foreground: Color32::from_rgb(20, 28, 40),
                accent: Color32::from_rgb(0, 120, 200),
            })
        );
        assert_eq!(announced("nova"), None);
        assert_eq!(announced("\x1b]11;#ffffff\x1b\\"), None, "eksik tema");
        let reset = format!("{NOVA_LIGHT}\x1b]110\x1b\\\x1b]111\x1b\\\x1b]112\x1b\\");
        assert_eq!(announced(&reset), None, "Nova çıkarken geri alır");
    }

    #[test]
    fn text_is_readable_in_dark_and_light_themes() {
        assert!(light().is_light());
        assert!(!Theme::default().is_light());
        for theme in [Theme::default(), light()] {
            let bg = theme.background;
            for i in (1..=7).chain(9..=15) {
                let c = contrast(theme.default_color(i), bg);
                assert!(c >= 4.5, "{i}. renk okunmuyor ({c:.1}): {theme:?}");
            }
            for (text, on) in [
                (theme.foreground, bg),
                (theme.foreground, theme.header()),
                (theme.foreground, theme.button()),
                (theme.foreground, theme.selection()),
                (theme.muted(), theme.header()),
            ] {
                let c = contrast(text, on);
                assert!(c >= 4.0, "{text:?}, {on:?} üzerinde okunmuyor ({c:.1})");
            }
        }
    }

    #[test]
    fn a_tab_with_its_own_background_gets_matching_colors() {
        let mut colors = Colors::default();
        assert_eq!(light().in_tab(&colors), light());
        let dark = Theme::default();
        colors[NamedColor::Background] = Some(to_rgb(dark.background));
        colors[NamedColor::Foreground] = Some(to_rgb(dark.foreground));
        let tab = light().in_tab(&colors);
        assert_eq!(tab.default_color(2), dark.default_color(2));
        assert_eq!(tab.accent, light().accent);
    }

    #[test]
    fn dim_text_fades_toward_the_background() {
        for theme in [Theme::default(), light()] {
            let dim = contrast(theme.dim(theme.foreground), theme.background);
            assert!(dim < contrast(theme.foreground, theme.background));
        }
    }

    #[test]
    fn the_256_color_cube_and_grays_match_xterm() {
        let theme = Theme::default();
        assert_eq!(theme.default_color(16), Color32::from_rgb(0, 0, 0));
        assert_eq!(theme.default_color(208), Color32::from_rgb(255, 135, 0));
        assert_eq!(theme.default_color(231), Color32::from_rgb(255, 255, 255));
        assert_eq!(theme.default_color(232), Color32::from_gray(8));
        assert_eq!(theme.default_color(255), Color32::from_gray(238));
    }

    #[test]
    fn colors_set_by_the_application_win() {
        let theme = Theme::default();
        let mut colors = Colors::default();
        assert_eq!(
            theme.resolve(Color::Indexed(1), &colors),
            theme.default_color(1)
        );
        colors[1] = Some(Rgb { r: 1, g: 2, b: 3 });
        assert_eq!(
            theme.resolve(Color::Named(NamedColor::Red), &colors),
            Color32::from_rgb(1, 2, 3)
        );
    }
}
