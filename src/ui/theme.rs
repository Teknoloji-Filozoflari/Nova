//! Arayüz temaları.
//!
//! Tema adı `state.toml` `prefs.theme` alanında saklanır. Bilinmeyen adlar
//! varsayılana düşer. Varsayılan palet mockup diline hizalıdır (`#0d1117`
//! zemin, `#00e5ff` cyan vurgu); diğer temalar aynı token yapısını korur.

use ratatui::style::{Color, Modifier, Style};
use ratatui::text::Span;

/// Desteklenen arayüz temaları.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum UiTheme {
    /// Cyan vurgulu koyu (varsayılan — mockup dili).
    #[default]
    Default,
    /// Açık/yüksek kontrast.
    Light,
    /// Yeşil vurgu.
    Forest,
    /// Amber/turuncu vurgu.
    Amber,
    /// Okyanus mavisi vurgu.
    Ocean,
    /// Gece / derin mavi.
    Midnight,
    /// Gül / magenta vurgu.
    Rose,
    /// Arduvaz / soğuk gri.
    Slate,
    /// Kızıl vurgu.
    Crimson,
}

impl UiTheme {
    /// Kalıcı ad (state.toml).
    pub fn id(self) -> &'static str {
        match self {
            Self::Default => "varsayilan",
            Self::Light => "acik",
            Self::Forest => "orman",
            Self::Amber => "amber",
            Self::Ocean => "okyanus",
            Self::Midnight => "gece",
            Self::Rose => "gul",
            Self::Slate => "arduvaz",
            Self::Crimson => "kizil",
        }
    }

    /// Türkçe etiket (geriye dönük).
    pub fn label(self) -> &'static str {
        self.label_for(crate::i18n::Language::TR)
    }

    /// Dile göre tema etiketi.
    pub fn label_for(self, lang: crate::i18n::Language) -> &'static str {
        use crate::i18n::Msg;
        match self {
            Self::Default => lang.t(Msg::ThemeDefault),
            Self::Light => lang.t(Msg::ThemeLight),
            Self::Forest => lang.t(Msg::ThemeForest),
            Self::Amber => lang.t(Msg::ThemeAmber),
            Self::Ocean => lang.t(Msg::ThemeOcean),
            Self::Midnight => lang.t(Msg::ThemeMidnight),
            Self::Rose => lang.t(Msg::ThemeRose),
            Self::Slate => lang.t(Msg::ThemeSlate),
            Self::Crimson => lang.t(Msg::ThemeCrimson),
        }
    }

    /// Kayıtlı addan tema; bilinmeyen → varsayılan.
    pub fn parse(name: &str) -> Self {
        match name.trim().to_lowercase().as_str() {
            "" | "varsayilan" | "varsayılan" | "default" | "dark" | "karanlik" | "karanlık" => {
                Self::Default
            }
            "acik" | "açık" | "light" => Self::Light,
            "orman" | "forest" | "yesil" | "yeşil" => Self::Forest,
            "amber" | "turuncu" => Self::Amber,
            "okyanus" | "ocean" | "deniz" => Self::Ocean,
            "gece" | "midnight" | "night" => Self::Midnight,
            "gul" | "gül" | "rose" | "magenta" => Self::Rose,
            "arduvaz" | "slate" | "gri" => Self::Slate,
            "kizil" | "kızıl" | "crimson" | "red" => Self::Crimson,
            _ => Self::Default,
        }
    }

    /// Sonraki tema (döngüsel; geriye dönük / test).
    pub fn next(self) -> Self {
        let all = Self::all();
        let i = self.index();
        all[(i + 1) % all.len()]
    }

    /// Listede seçim için sıra numarası.
    pub fn index(self) -> usize {
        Self::all().iter().position(|t| *t == self).unwrap_or(0)
    }

    /// Tüm temalar (seçici panel / test).
    pub fn all() -> &'static [Self] {
        &[
            Self::Default,
            Self::Light,
            Self::Forest,
            Self::Amber,
            Self::Ocean,
            Self::Midnight,
            Self::Rose,
            Self::Slate,
            Self::Crimson,
        ]
    }
}

/// Temanın renk paleti — mockup token merkezi.
#[derive(Debug, Clone, Copy)]
pub struct ThemePalette {
    /// Ana zemin (`#0d1117` varsayılan).
    pub bg: Color,
    /// Pane / kart içi zemin.
    pub bg_panel: Color,
    /// İnce pane/kutu kenarı.
    pub border: Color,
    /// Vurgu (seçim dolgusu, başlık, komut adı, kısayol tuşu).
    pub accent: Color,
    /// Vurgu üzerindeki metin (seçili satır).
    pub accent_on: Color,
    /// Birincil metin.
    pub text: Color,
    /// İkincil / soluk metin.
    pub muted: Color,
    /// Güvenli / başarı (yeşil).
    pub success: Color,
    /// Dikkat / orta / durum sarısı.
    pub warn: Color,
    /// Yıkıcı / hata.
    pub error: Color,
    /// İpucu amber (İPUCU callout).
    pub tip: Color,
    /// Bayrak / alt-komut rengi (sarı-altın; sözdizimi).
    pub flag: Color,
    /// Yol / değer / tırnaklı argüman (yeşil; sözdizimi).
    pub path: Color,
    /// Geriye dönük: bayrak rengi (`flag` ile aynı).
    pub arg: Color,
    /// Durum satırı (sarı bağlam).
    pub status: Color,
    /// Arama vurgusu.
    pub search: Color,
    /// Kod bloğu sol şerit (genelde accent).
    pub code_border: Color,
    /// Panel/arka plan boyası. `None` = terminal varsayılanı.
    /// Açık temada ve mockup varsayılanında boyanır.
    pub surface: Option<Color>,
}

impl ThemePalette {
    /// Dolu cyan seçim çubuğu (koyu metin).
    pub fn selection(self) -> Style {
        Style::default()
            .fg(self.accent_on)
            .bg(self.accent)
            .add_modifier(Modifier::BOLD)
    }

    /// Seçili ama odaksız satır.
    pub fn selected(self) -> Style {
        Style::default().fg(self.accent)
    }

    /// Normal gövde.
    pub fn body(self) -> Style {
        Style::default().fg(self.text)
    }

    /// Soluk etiket.
    pub fn dim(self) -> Style {
        Style::default().fg(self.muted)
    }

    /// Cyan vurgu metni.
    pub fn accent_fg(self) -> Style {
        Style::default().fg(self.accent)
    }

    /// Odaklı / odaksız kenarlık.
    pub fn border_style(self, focused: bool) -> Style {
        if focused {
            Style::default().fg(self.accent)
        } else {
            Style::default().fg(self.border)
        }
    }

    /// Bölüm başlığı (SÖZDİZİMİ / SEÇENEKLER) — cyan bold.
    pub fn heading(self) -> Style {
        Style::default()
            .fg(self.accent)
            .add_modifier(Modifier::BOLD)
    }

    /// Outlined pill rozeti: `[etiket]` — kenarlık rengi = metin rengi.
    pub fn pill(self, label: &str, color: Color) -> Span<'static> {
        Span::styled(
            format!("[{label}]"),
            Style::default().fg(color).add_modifier(Modifier::BOLD),
        )
    }

    /// Öğrenme seviyesi pill rengi.
    pub fn level_color(self, level: crate::commands::LearningLevel) -> Color {
        use crate::commands::LearningLevel;
        match level {
            LearningLevel::Beginner => self.accent,
            LearningLevel::Intermediate => self.warn,
            LearningLevel::Advanced => self.error,
            LearningLevel::Unspecified => self.muted,
        }
    }

    /// Risk pill rengi.
    pub fn risk_color(self, risk: crate::commands::RiskLevel) -> Color {
        use crate::commands::RiskLevel;
        match risk {
            RiskLevel::Safe => self.success,
            RiskLevel::Caution => self.warn,
            RiskLevel::Dangerous | RiskLevel::Destructive => self.error,
        }
    }

    /// Footer kısayol tuşu.
    pub fn key(self) -> Style {
        Style::default()
            .fg(self.accent)
            .add_modifier(Modifier::BOLD)
    }

    /// Footer kısayol etiketi.
    pub fn key_label(self) -> Style {
        Style::default().fg(self.muted)
    }
}

impl UiTheme {
    /// Bu temanın paleti.
    pub fn palette(self) -> ThemePalette {
        match self {
            // Mockup: bg #0d1117 · accent #00e5ff · text #a5b3cf · muted #6272a4
            Self::Default => ThemePalette {
                bg: Color::Rgb(13, 17, 23),
                bg_panel: Color::Rgb(11, 14, 20),
                border: Color::Rgb(30, 38, 51),
                accent: Color::Rgb(0, 229, 255),
                accent_on: Color::Rgb(13, 17, 23),
                text: Color::Rgb(165, 179, 207),
                muted: Color::Rgb(98, 114, 164),
                success: Color::Rgb(61, 214, 140),
                warn: Color::Rgb(240, 180, 41),
                error: Color::Rgb(255, 107, 129),
                tip: Color::Rgb(240, 180, 41),
                flag: Color::Rgb(230, 190, 70),
                path: Color::Rgb(80, 200, 120),
                arg: Color::Rgb(230, 190, 70),
                status: Color::Rgb(230, 190, 70),
                search: Color::Rgb(240, 180, 41),
                code_border: Color::Rgb(0, 229, 255),
                surface: Some(Color::Rgb(13, 17, 23)),
            },
            Self::Light => ThemePalette {
                bg: Color::Rgb(236, 240, 245),
                bg_panel: Color::Rgb(248, 250, 252),
                border: Color::Rgb(180, 190, 205),
                accent: Color::Rgb(0, 120, 200),
                // Adlandırılmış beyaz, açık renkli terminal paletlerinde koyudur.
                accent_on: Color::Rgb(255, 255, 255),
                text: Color::Rgb(20, 28, 40),
                muted: Color::Rgb(90, 100, 120),
                success: Color::Green,
                warn: Color::Rgb(180, 100, 20),
                error: Color::Red,
                tip: Color::Rgb(180, 100, 20),
                flag: Color::Rgb(160, 90, 20),
                path: Color::Rgb(30, 140, 70),
                arg: Color::Rgb(160, 90, 20),
                status: Color::Rgb(160, 90, 20),
                search: Color::Rgb(0, 120, 200),
                code_border: Color::Rgb(0, 120, 200),
                surface: Some(Color::Rgb(236, 240, 245)),
            },
            Self::Forest => ThemePalette {
                bg: Color::Rgb(12, 18, 14),
                bg_panel: Color::Rgb(10, 16, 12),
                border: Color::Rgb(36, 52, 40),
                accent: Color::Rgb(80, 200, 120),
                accent_on: Color::Rgb(8, 14, 10),
                text: Color::Rgb(210, 230, 215),
                muted: Color::Rgb(110, 140, 120),
                success: Color::LightGreen,
                warn: Color::Yellow,
                error: Color::Red,
                tip: Color::Yellow,
                flag: Color::LightYellow,
                path: Color::LightGreen,
                arg: Color::LightYellow,
                status: Color::Yellow,
                search: Color::LightGreen,
                code_border: Color::Rgb(80, 200, 120),
                surface: Some(Color::Rgb(12, 18, 14)),
            },
            Self::Amber => ThemePalette {
                bg: Color::Rgb(16, 14, 10),
                bg_panel: Color::Rgb(14, 12, 8),
                border: Color::Rgb(48, 40, 28),
                accent: Color::Rgb(255, 180, 40),
                accent_on: Color::Rgb(16, 14, 10),
                text: Color::Rgb(230, 220, 200),
                muted: Color::Rgb(140, 120, 90),
                success: Color::Green,
                warn: Color::LightYellow,
                error: Color::Red,
                tip: Color::LightYellow,
                flag: Color::Yellow,
                path: Color::Green,
                arg: Color::Yellow,
                status: Color::Yellow,
                search: Color::Yellow,
                code_border: Color::Rgb(255, 180, 40),
                surface: Some(Color::Rgb(16, 14, 10)),
            },
            Self::Ocean => ThemePalette {
                bg: Color::Rgb(10, 16, 24),
                bg_panel: Color::Rgb(8, 14, 22),
                border: Color::Rgb(28, 44, 64),
                accent: Color::Rgb(100, 220, 240),
                accent_on: Color::Rgb(8, 14, 22),
                text: Color::Rgb(200, 220, 235),
                muted: Color::Rgb(100, 130, 160),
                success: Color::LightGreen,
                warn: Color::Yellow,
                error: Color::LightRed,
                tip: Color::Yellow,
                flag: Color::LightYellow,
                path: Color::LightGreen,
                arg: Color::LightYellow,
                status: Color::Yellow,
                search: Color::LightBlue,
                code_border: Color::Rgb(100, 220, 240),
                surface: Some(Color::Rgb(10, 16, 24)),
            },
            Self::Midnight => ThemePalette {
                bg: Color::Rgb(12, 18, 32),
                bg_panel: Color::Rgb(10, 14, 28),
                border: Color::Rgb(32, 42, 64),
                accent: Color::Rgb(120, 170, 255),
                accent_on: Color::Rgb(8, 12, 24),
                text: Color::Rgb(210, 220, 240),
                muted: Color::Rgb(90, 105, 140),
                success: Color::Green,
                warn: Color::Yellow,
                error: Color::Red,
                tip: Color::Yellow,
                flag: Color::LightYellow,
                path: Color::LightGreen,
                arg: Color::LightYellow,
                status: Color::Yellow,
                search: Color::LightBlue,
                code_border: Color::Rgb(120, 170, 255),
                surface: Some(Color::Rgb(12, 18, 32)),
            },
            Self::Rose => ThemePalette {
                bg: Color::Rgb(18, 12, 18),
                bg_panel: Color::Rgb(16, 10, 16),
                border: Color::Rgb(52, 36, 52),
                accent: Color::Rgb(240, 100, 180),
                accent_on: Color::Rgb(14, 8, 14),
                text: Color::Rgb(235, 210, 225),
                muted: Color::Rgb(140, 110, 130),
                success: Color::Green,
                warn: Color::Yellow,
                error: Color::LightRed,
                tip: Color::Yellow,
                flag: Color::LightYellow,
                path: Color::LightGreen,
                arg: Color::LightYellow,
                status: Color::Yellow,
                search: Color::LightMagenta,
                code_border: Color::Rgb(240, 100, 180),
                surface: Some(Color::Rgb(18, 12, 18)),
            },
            Self::Slate => ThemePalette {
                bg: Color::Rgb(28, 32, 38),
                bg_panel: Color::Rgb(24, 28, 34),
                border: Color::Rgb(55, 62, 72),
                accent: Color::Rgb(180, 190, 200),
                accent_on: Color::Rgb(20, 24, 28),
                text: Color::Rgb(230, 235, 240),
                muted: Color::Rgb(120, 128, 140),
                success: Color::LightGreen,
                warn: Color::Yellow,
                error: Color::Red,
                tip: Color::Yellow,
                flag: Color::LightYellow,
                path: Color::LightGreen,
                arg: Color::LightYellow,
                status: Color::Yellow,
                search: Color::White,
                code_border: Color::Rgb(180, 190, 200),
                surface: Some(Color::Rgb(28, 32, 38)),
            },
            Self::Crimson => ThemePalette {
                bg: Color::Rgb(18, 10, 12),
                bg_panel: Color::Rgb(16, 8, 10),
                border: Color::Rgb(52, 28, 32),
                accent: Color::Rgb(255, 100, 110),
                accent_on: Color::Rgb(14, 6, 8),
                text: Color::Rgb(235, 215, 215),
                muted: Color::Rgb(140, 110, 115),
                success: Color::Green,
                warn: Color::Yellow,
                error: Color::Red,
                tip: Color::Yellow,
                flag: Color::LightYellow,
                path: Color::LightGreen,
                arg: Color::LightYellow,
                status: Color::Yellow,
                search: Color::LightRed,
                code_border: Color::Rgb(255, 100, 110),
                surface: Some(Color::Rgb(18, 10, 12)),
            },
        }
    }
}

/// [`UiTheme::window_colors`] renklerini geri alan dizi.
pub const RESET_WINDOW_COLORS: &str = "\x1b]110\x1b\\\x1b]111\x1b\\\x1b]112\x1b\\";

impl UiTheme {
    /// Temanın yazı, zemin ve vurgu (imleç) rengini terminale bildiren
    /// OSC 10/11/12 dizileri.
    ///
    /// Yalnızca Nova Desktop'ta kullanılır: pencere sekme çubuğunu ve öteki
    /// sekmeleri bu renklere uydurur. Kullanıcının kendi terminalinin
    /// renklerine dokunulmaz.
    pub fn window_colors(self) -> String {
        let pal = self.palette();
        [(10, pal.text), (11, pal.bg), (12, pal.accent)]
            .into_iter()
            .filter_map(|(code, color)| match color {
                Color::Rgb(r, g, b) => Some(format!("\x1b]{code};#{r:02x}{g:02x}{b:02x}\x1b\\")),
                _ => None,
            })
            .collect()
    }
}

/// Türkçe duyarklı başlık büyük harfi (mockup: SÖZDİZİMİ).
pub fn heading_caps(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            'i' => 'İ',
            'ı' => 'I',
            'ğ' => 'Ğ',
            'ü' => 'Ü',
            'ş' => 'Ş',
            'ö' => 'Ö',
            'ç' => 'Ç',
            other => other.to_uppercase().next().unwrap_or(other),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn theme_round_trips_and_cycles() {
        for theme in UiTheme::all() {
            assert_eq!(UiTheme::parse(theme.id()), *theme);
            assert!(!theme.label().is_empty());
        }
        let mut theme = UiTheme::Default;
        for _ in 0..UiTheme::all().len() {
            theme = theme.next();
        }
        assert_eq!(theme, UiTheme::Default);
        assert_eq!(UiTheme::parse("bilinmeyen"), UiTheme::Default);
        assert_eq!(UiTheme::parse("okyanus"), UiTheme::Ocean);
        assert_eq!(UiTheme::parse("gece"), UiTheme::Midnight);
    }

    #[test]
    fn every_theme_announces_its_three_colors_to_the_window() {
        // Aynı dizi `desktop/src/palette.rs` testinde okunur.
        assert_eq!(
            UiTheme::Light.window_colors(),
            "\x1b]10;#141c28\x1b\\\x1b]11;#ecf0f5\x1b\\\x1b]12;#0078c8\x1b\\"
        );
        for theme in UiTheme::all() {
            let colors = theme.window_colors();
            assert_eq!(colors.matches(";#").count(), 3, "{theme:?}: {colors:?}");
        }
    }

    #[test]
    fn default_palette_matches_mock_tokens() {
        let pal = UiTheme::Default.palette();
        assert_eq!(pal.accent, Color::Rgb(0, 229, 255));
        assert_eq!(pal.bg, Color::Rgb(13, 17, 23));
        assert_eq!(pal.text, Color::Rgb(165, 179, 207));
        assert_eq!(pal.muted, Color::Rgb(98, 114, 164));
        assert_eq!(pal.flag, Color::Rgb(230, 190, 70));
        assert_eq!(pal.path, Color::Rgb(80, 200, 120));
        assert!(pal.surface.is_some());
        assert_eq!(heading_caps("sözdizimi"), "SÖZDİZİMİ");
    }
}

/// Sayfa görünümünün renkleri.
///
/// Klasik ekranın paletinden ayrıdır: satırlar kutusuz durduğu için soluk
/// yazı da zeminde rahat okunmalı, seçili satırın zemini gözü almamalıdır.
/// Her yazı rengi hem zeminde hem seçili satırda en az 4,5:1 karşıtlık verir
/// (testle sınanır).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PageColors {
    pub background: Color,
    /// Seçili satırın zemini.
    pub selection: Color,
    /// İnce çizgi.
    pub line: Color,
    pub text: Color,
    /// İkincil yazı: ara başlık, not, tuş açıklaması.
    pub dim: Color,
    /// Başlık ve seçili satırın adı.
    pub bright: Color,
    pub accent: Color,
    pub good: Color,
    pub warn: Color,
    pub code: Color,
}

impl UiTheme {
    /// Sayfa görünümünün renkleri.
    pub fn page_colors(self) -> PageColors {
        match self {
            Self::Default => PageColors {
                background: Color::Rgb(12, 16, 22),
                selection: Color::Rgb(23, 33, 48),
                line: Color::Rgb(42, 54, 75),
                text: Color::Rgb(197, 207, 227),
                dim: Color::Rgb(132, 145, 179),
                bright: Color::Rgb(245, 248, 255),
                accent: Color::Rgb(53, 216, 240),
                good: Color::Rgb(75, 216, 150),
                warn: Color::Rgb(242, 188, 78),
                code: Color::Rgb(171, 230, 200),
            },
            Self::Light => PageColors {
                background: Color::Rgb(243, 245, 249),
                selection: Color::Rgb(222, 229, 240),
                line: Color::Rgb(196, 204, 217),
                text: Color::Rgb(32, 40, 54),
                dim: Color::Rgb(84, 94, 114),
                bright: Color::Rgb(8, 14, 26),
                accent: Color::Rgb(0, 92, 163),
                good: Color::Rgb(14, 108, 58),
                warn: Color::Rgb(140, 74, 4),
                code: Color::Rgb(24, 92, 84),
            },
            Self::Forest => PageColors {
                background: Color::Rgb(12, 18, 14),
                selection: Color::Rgb(25, 39, 30),
                line: Color::Rgb(44, 64, 50),
                text: Color::Rgb(208, 226, 212),
                dim: Color::Rgb(134, 163, 144),
                bright: Color::Rgb(244, 252, 246),
                accent: Color::Rgb(98, 214, 138),
                good: Color::Rgb(140, 226, 120),
                warn: Color::Rgb(238, 196, 92),
                code: Color::Rgb(184, 226, 170),
            },
            Self::Amber => PageColors {
                background: Color::Rgb(16, 14, 10),
                selection: Color::Rgb(40, 33, 20),
                line: Color::Rgb(66, 56, 38),
                text: Color::Rgb(230, 220, 200),
                dim: Color::Rgb(166, 146, 112),
                bright: Color::Rgb(255, 250, 238),
                accent: Color::Rgb(255, 186, 64),
                good: Color::Rgb(150, 208, 120),
                warn: Color::Rgb(255, 146, 92),
                code: Color::Rgb(228, 206, 140),
            },
            Self::Ocean => PageColors {
                background: Color::Rgb(10, 16, 24),
                selection: Color::Rgb(20, 35, 52),
                line: Color::Rgb(36, 56, 80),
                text: Color::Rgb(200, 220, 235),
                dim: Color::Rgb(126, 154, 182),
                bright: Color::Rgb(242, 250, 255),
                accent: Color::Rgb(100, 220, 240),
                good: Color::Rgb(104, 216, 160),
                warn: Color::Rgb(240, 192, 92),
                code: Color::Rgb(160, 220, 232),
            },
            Self::Midnight => PageColors {
                background: Color::Rgb(12, 18, 32),
                selection: Color::Rgb(28, 39, 66),
                line: Color::Rgb(44, 58, 90),
                text: Color::Rgb(210, 220, 240),
                dim: Color::Rgb(138, 154, 192),
                bright: Color::Rgb(246, 249, 255),
                accent: Color::Rgb(134, 180, 255),
                good: Color::Rgb(110, 214, 152),
                warn: Color::Rgb(242, 194, 96),
                code: Color::Rgb(176, 204, 255),
            },
            Self::Rose => PageColors {
                background: Color::Rgb(18, 12, 18),
                selection: Color::Rgb(44, 28, 42),
                line: Color::Rgb(72, 50, 70),
                text: Color::Rgb(235, 210, 225),
                dim: Color::Rgb(176, 142, 164),
                bright: Color::Rgb(255, 245, 251),
                accent: Color::Rgb(246, 122, 190),
                good: Color::Rgb(124, 212, 150),
                warn: Color::Rgb(242, 192, 98),
                code: Color::Rgb(232, 186, 220),
            },
            Self::Slate => PageColors {
                background: Color::Rgb(28, 32, 38),
                selection: Color::Rgb(46, 53, 63),
                line: Color::Rgb(70, 79, 92),
                text: Color::Rgb(226, 231, 237),
                dim: Color::Rgb(160, 169, 183),
                bright: Color::Rgb(255, 255, 255),
                accent: Color::Rgb(186, 204, 224),
                good: Color::Rgb(132, 214, 158),
                warn: Color::Rgb(240, 196, 108),
                code: Color::Rgb(190, 214, 206),
            },
            Self::Crimson => PageColors {
                background: Color::Rgb(18, 10, 12),
                selection: Color::Rgb(46, 25, 29),
                line: Color::Rgb(76, 46, 51),
                text: Color::Rgb(235, 215, 215),
                dim: Color::Rgb(178, 144, 149),
                bright: Color::Rgb(255, 246, 246),
                accent: Color::Rgb(255, 122, 130),
                good: Color::Rgb(132, 212, 146),
                warn: Color::Rgb(242, 190, 96),
                code: Color::Rgb(236, 192, 180),
            },
        }
    }
}

#[cfg(test)]
mod page_color_tests {
    use super::*;

    fn luminance(color: Color) -> f64 {
        let Color::Rgb(r, g, b) = color else {
            panic!("sayfa renkleri RGB olmalı: {color:?}");
        };
        let channel = |v: u8| {
            let v = f64::from(v) / 255.0;
            if v <= 0.040_45 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * channel(r) + 0.7152 * channel(g) + 0.0722 * channel(b)
    }

    fn contrast(a: Color, b: Color) -> f64 {
        let (a, b) = (luminance(a), luminance(b));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    #[test]
    fn every_text_colour_is_readable_in_every_theme() {
        for theme in UiTheme::all() {
            let c = theme.page_colors();
            for (what, color) in [
                ("yazı", c.text),
                ("soluk", c.dim),
                ("parlak", c.bright),
                ("vurgu", c.accent),
                ("iyi", c.good),
                ("uyarı", c.warn),
                ("kod", c.code),
            ] {
                for (on, ground) in [("zemin", c.background), ("seçim", c.selection)] {
                    let ratio = contrast(color, ground);
                    assert!(ratio >= 4.5, "{theme:?} {what}/{on}: {ratio:.2}");
                }
            }
            assert!(contrast(c.text, c.background) >= 7.0, "{theme:?} yazı");
        }
    }

    #[test]
    fn the_selection_is_visible_but_soft() {
        for theme in UiTheme::all() {
            let c = theme.page_colors();
            let ratio = contrast(c.selection, c.background);
            assert!((1.08..=1.6).contains(&ratio), "{theme:?}: {ratio:.2}");
        }
    }
}
