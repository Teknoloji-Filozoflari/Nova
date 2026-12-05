//! Kopya kâğıdı — seçilen banka komutlarını Markdown ya da PDF olarak dışa aktarır.
//!
//! PDF için ek bağımlılık yoktur: küçük bir PDF yazıcısı standart
//! Helvetica / Courier yazı tiplerini kullanır. Türkçe harfler (ğ, ı, İ, ş…)
//! WinAnsi kodlamasına ISO-8859-9 düzeninde `Differences` ile eklenir;
//! PDF görüntüleyiciler bu glifleri kendi yazı tipleriyle çizer.

use super::bank::{sort_examples_by_difficulty, CommandEntry, CommandExample};

/// Kart başına en fazla örnek / seçenek.
const MAX_EXAMPLES: usize = 3;
const MAX_FLAGS: usize = 6;

/// Bir komutun kopya kâğıdına girecek örnekleri: Windows'a özel olanlar
/// sona, kolaydan zora, en fazla [`MAX_EXAMPLES`].
fn sheet_examples(cmd: &CommandEntry) -> Vec<CommandExample> {
    let windows_cmd = !cmd.platforms.is_empty()
        && cmd
            .platforms
            .iter()
            .all(|p| p.eq_ignore_ascii_case("windows"));
    let mut ex: Vec<CommandExample> = cmd
        .examples
        .iter()
        .filter(|e| {
            windows_cmd
                || e.platforms.is_empty()
                || !e
                    .platforms
                    .iter()
                    .all(|p| p.eq_ignore_ascii_case("windows"))
        })
        .cloned()
        .collect();
    sort_examples_by_difficulty(&mut ex);
    ex.truncate(MAX_EXAMPLES);
    ex
}

fn english(lang: &str) -> bool {
    lang.to_ascii_lowercase().starts_with("en")
}

/// Markdown kopya kâğıdı.
pub fn render_markdown(cmds: &[&CommandEntry], lang: &str, date: &str) -> String {
    let en = english(lang);
    let mut out = String::new();
    out.push_str(if en {
        "# Nova cheat sheet\n\n"
    } else {
        "# Nova kopya kâğıdı\n\n"
    });
    out.push_str(&format!(
        "_{} · {} {}_\n\n",
        date,
        cmds.len(),
        if en { "commands" } else { "komut" }
    ));
    for cmd in cmds {
        out.push_str(&format!("## `{}`", cmd.name));
        let summary = cmd.summary.pick(lang);
        if !summary.is_empty() {
            out.push_str(&format!(" — {summary}"));
        }
        out.push_str("\n\n");
        for ex in sheet_examples(cmd) {
            let title = ex.title.pick(lang);
            if !title.is_empty() {
                out.push_str(&format!("**{title}**\n\n"));
            }
            let fence = if ex.shell.as_deref() == Some("powershell") {
                "powershell"
            } else {
                "sh"
            };
            out.push_str(&format!("```{fence}\n{}\n```\n\n", ex.command.trim()));
            let expl = ex.explanation.pick(lang);
            if !expl.is_empty() {
                out.push_str(&format!("{expl}\n\n"));
            }
        }
        if !cmd.flags.is_empty() {
            out.push_str(if en {
                "| Option | Meaning |\n|---|---|\n"
            } else {
                "| Seçenek | Anlamı |\n|---|---|\n"
            });
            for f in cmd.flags.iter().take(MAX_FLAGS) {
                let mut key = f.flag.clone();
                if let Some(long) = f.long.as_deref().filter(|s| !s.is_empty()) {
                    key.push_str(", ");
                    key.push_str(long);
                }
                out.push_str(&format!(
                    "| `{}` | {} |\n",
                    key.replace('|', "\\|"),
                    f.meaning.pick(lang).replace('|', "\\|")
                ));
            }
            out.push('\n');
        }
    }
    out
}

// ---------------------------------------------------------------- PDF

const PAGE_W: f32 = 595.0;
const PAGE_H: f32 = 842.0;
const MARGIN: f32 = 50.0;

/// Unicode → PDF bayt (WinAnsi + ISO-8859-9 Türkçe harfleri).
fn pdf_byte(c: char) -> Vec<u8> {
    let b = match c {
        'Ğ' => 0xD0,
        'İ' => 0xDD,
        'Ş' => 0xDE,
        'ğ' => 0xF0,
        'ı' => 0xFD,
        'ş' => 0xFE,
        '€' => 0x80,
        '…' => 0x85,
        '‘' => 0x91,
        '’' => 0x92,
        '“' => 0x93,
        '”' => 0x94,
        '•' => 0x95,
        '–' => 0x96,
        '—' => 0x97,
        '→' => return b"->".to_vec(),
        '←' => return b"<-".to_vec(),
        '✓' => return b"v".to_vec(),
        '\t' => return b"    ".to_vec(),
        // Bu kodlar Türkçe harflere ayrıldı (Ð Ý Þ ð ý þ).
        'Ð' | 'Ý' | 'Þ' | 'ð' | 'ý' | 'þ' => b'?',
        c if (c as u32) >= 0x20 && (c as u32) < 0x7F => c as u8,
        c if (c as u32) >= 0xA0 && (c as u32) <= 0xFF => c as u32 as u8,
        _ => b'?',
    };
    vec![b]
}

fn pdf_string(text: &str) -> Vec<u8> {
    let mut out = vec![b'('];
    for c in text.chars() {
        for b in pdf_byte(c) {
            if matches!(b, b'(' | b')' | b'\\') {
                out.push(b'\\');
            }
            out.push(b);
        }
    }
    out.push(b')');
    out
}

#[derive(Clone, Copy)]
enum Font {
    Regular,
    Bold,
    Mono,
}

impl Font {
    fn name(self) -> &'static str {
        match self {
            Font::Regular => "F1",
            Font::Bold => "F2",
            Font::Mono => "F3",
        }
    }
    /// Satır kaydırma için yaklaşık karakter genişliği (em).
    fn char_em(self) -> f32 {
        match self {
            Font::Regular => 0.52,
            Font::Bold => 0.56,
            Font::Mono => 0.6,
        }
    }
}

struct PdfWriter {
    pages: Vec<Vec<u8>>,
    current: Vec<u8>,
    y: f32,
}

impl PdfWriter {
    fn new() -> Self {
        Self {
            pages: Vec::new(),
            current: Vec::new(),
            y: PAGE_H - MARGIN,
        }
    }

    fn new_page(&mut self) {
        let done = std::mem::take(&mut self.current);
        self.pages.push(done);
        self.y = PAGE_H - MARGIN;
    }

    fn ensure(&mut self, h: f32) {
        if self.y - h < MARGIN {
            self.new_page();
        }
    }

    fn wrap(text: &str, font: Font, size: f32, width: f32) -> Vec<String> {
        let max = ((width / (size * font.char_em())) as usize).max(8);
        let mut lines = Vec::new();
        for para in text.split('\n') {
            let mut line = String::new();
            for word in para.split(' ') {
                let need =
                    line.chars().count() + word.chars().count() + usize::from(!line.is_empty());
                if need > max && !line.is_empty() {
                    lines.push(std::mem::take(&mut line));
                }
                if word.chars().count() > max {
                    // Çok uzun tek kelime (yol, URL): sert böl.
                    let chars: Vec<char> = word.chars().collect();
                    for chunk in chars.chunks(max) {
                        if !line.is_empty() {
                            lines.push(std::mem::take(&mut line));
                        }
                        line = chunk.iter().collect();
                    }
                    continue;
                }
                if !line.is_empty() {
                    line.push(' ');
                }
                line.push_str(word);
            }
            lines.push(line);
        }
        lines
    }

    /// Sarılmış metin; `gray` 0 = siyah.
    fn text(&mut self, text: &str, font: Font, size: f32, x: f32, gray: f32) {
        let lead = size * 1.35;
        for line in Self::wrap(text, font, size, PAGE_W - MARGIN - x) {
            self.ensure(lead);
            self.y -= lead;
            self.current.extend_from_slice(
                format!(
                    "BT {gray:.2} g /{} {size} Tf {x:.1} {:.1} Td ",
                    font.name(),
                    self.y
                )
                .as_bytes(),
            );
            self.current.extend_from_slice(&pdf_string(&line));
            self.current.extend_from_slice(b" Tj ET\n");
        }
    }

    /// İki sütun: solda mono anahtar, sağda açıklama (tek satır, gerekirse sarılır).
    fn row(&mut self, key: &str, value: &str, size: f32) {
        let x_key = MARGIN + 8.0;
        let x_val = MARGIN + 150.0;
        let lead = size * 1.35;
        let val_lines = Self::wrap(value, Font::Regular, size, PAGE_W - MARGIN - x_val);
        let key_line = Self::wrap(key, Font::Mono, size, x_val - x_key - 6.0)
            .into_iter()
            .next()
            .unwrap_or_default();
        self.ensure(lead * val_lines.len().max(1) as f32);
        for (i, v) in val_lines.iter().enumerate() {
            self.y -= lead;
            if i == 0 {
                self.current.extend_from_slice(
                    format!("BT 0.15 g /F3 {size} Tf {x_key:.1} {:.1} Td ", self.y).as_bytes(),
                );
                self.current.extend_from_slice(&pdf_string(&key_line));
                self.current.extend_from_slice(b" Tj ET\n");
            }
            self.current.extend_from_slice(
                format!("BT 0.25 g /F1 {size} Tf {x_val:.1} {:.1} Td ", self.y).as_bytes(),
            );
            self.current.extend_from_slice(&pdf_string(v));
            self.current.extend_from_slice(b" Tj ET\n");
        }
    }

    fn gap(&mut self, h: f32) {
        self.y -= h;
    }

    fn rule(&mut self) {
        self.ensure(10.0);
        self.y -= 6.0;
        self.current.extend_from_slice(
            format!(
                "0.8 G 0.5 w {MARGIN:.1} {y:.1} m {:.1} {y:.1} l S\n",
                PAGE_W - MARGIN,
                y = self.y
            )
            .as_bytes(),
        );
        self.y -= 4.0;
    }

    fn finish(mut self) -> Vec<u8> {
        if !self.current.is_empty() || self.pages.is_empty() {
            self.new_page();
        }
        let n = self.pages.len();
        // Nesneler: 1 Catalog, 2 Pages, 3 Encoding, 4-6 fontlar, sonra (sayfa, içerik) çiftleri.
        let mut objs: Vec<Vec<u8>> = Vec::new();
        objs.push(b"<< /Type /Catalog /Pages 2 0 R >>".to_vec());
        let kids: Vec<String> = (0..n).map(|i| format!("{} 0 R", 7 + i * 2)).collect();
        objs.push(format!("<< /Type /Pages /Kids [{}] /Count {n} >>", kids.join(" ")).into_bytes());
        objs.push(
            b"<< /Type /Encoding /BaseEncoding /WinAnsiEncoding /Differences \
              [208 /Gbreve 221 /Idotaccent 222 /Scedilla 240 /gbreve 253 /dotlessi 254 /scedilla] >>"
                .to_vec(),
        );
        for base in ["Helvetica", "Helvetica-Bold", "Courier"] {
            objs.push(
                format!("<< /Type /Font /Subtype /Type1 /BaseFont /{base} /Encoding 3 0 R >>")
                    .into_bytes(),
            );
        }
        for (i, content) in self.pages.iter().enumerate() {
            let content_id = 8 + i * 2;
            objs.push(
                format!(
                    "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {PAGE_W} {PAGE_H}] \
                     /Resources << /Font << /F1 4 0 R /F2 5 0 R /F3 6 0 R >> >> \
                     /Contents {content_id} 0 R >>"
                )
                .into_bytes(),
            );
            let mut stream = format!("<< /Length {} >>\nstream\n", content.len()).into_bytes();
            stream.extend_from_slice(content);
            stream.extend_from_slice(b"\nendstream");
            objs.push(stream);
        }
        let mut out: Vec<u8> = b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n".to_vec();
        let mut offsets = Vec::with_capacity(objs.len());
        for (i, body) in objs.iter().enumerate() {
            offsets.push(out.len());
            out.extend_from_slice(format!("{} 0 obj\n", i + 1).as_bytes());
            out.extend_from_slice(body);
            out.extend_from_slice(b"\nendobj\n");
        }
        let xref = out.len();
        out.extend_from_slice(
            format!("xref\n0 {}\n0000000000 65535 f \n", objs.len() + 1).as_bytes(),
        );
        for off in offsets {
            out.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
        }
        out.extend_from_slice(
            format!(
                "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
                objs.len() + 1
            )
            .as_bytes(),
        );
        out
    }
}

/// PDF kopya kâğıdı (A4).
pub fn render_pdf(cmds: &[&CommandEntry], lang: &str, date: &str) -> Vec<u8> {
    let en = english(lang);
    let mut w = PdfWriter::new();
    w.text(
        if en {
            "Nova cheat sheet"
        } else {
            "Nova kopya kâğıdı"
        },
        Font::Bold,
        20.0,
        MARGIN,
        0.0,
    );
    w.text(
        &format!(
            "{date} · {} {}",
            cmds.len(),
            if en { "commands" } else { "komut" }
        ),
        Font::Regular,
        9.0,
        MARGIN,
        0.45,
    );
    w.rule();
    for cmd in cmds {
        w.gap(4.0);
        w.text(&cmd.name, Font::Bold, 14.0, MARGIN, 0.0);
        let summary = cmd.summary.pick(lang);
        if !summary.is_empty() {
            w.text(summary, Font::Regular, 10.0, MARGIN, 0.2);
        }
        for ex in sheet_examples(cmd) {
            w.gap(3.0);
            let title = ex.title.pick(lang);
            if !title.is_empty() {
                w.text(title, Font::Bold, 9.0, MARGIN + 8.0, 0.35);
            }
            let prompt = if ex.shell.as_deref() == Some("powershell") {
                "PS> "
            } else {
                "$ "
            };
            w.text(
                &format!("{prompt}{}", ex.command.trim()),
                Font::Mono,
                9.5,
                MARGIN + 8.0,
                0.0,
            );
            let expl = ex.explanation.pick(lang);
            if !expl.is_empty() {
                w.text(expl, Font::Regular, 9.0, MARGIN + 8.0, 0.35);
            }
        }
        if !cmd.flags.is_empty() {
            w.gap(4.0);
            for f in cmd.flags.iter().take(MAX_FLAGS) {
                let mut key = f.flag.clone();
                if let Some(long) = f.long.as_deref().filter(|s| !s.is_empty()) {
                    key.push_str(", ");
                    key.push_str(long);
                }
                w.row(&key, f.meaning.pick(lang), 9.0);
            }
        }
        w.rule();
    }
    w.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cmd() -> CommandEntry {
        serde_json::from_value(serde_json::json!({
            "id": "grep", "name": "grep", "category": "text",
            "summary": {"tr": "Metin içinde arar (ş, ğ, ı, İ).", "en": "Searches text."},
            "flags": [{"flag": "-i", "meaning": {"tr": "Büyük/küçük harf ayırma.", "en": "Ignore case."}}],
            "examples": [
                {"title": {"tr": "Hata ara", "en": "Find errors"}, "command": "grep ERROR app.log",
                 "explanation": {"tr": "ERROR satırları.", "en": "ERROR lines."}, "risk": "safe",
                 "difficulty": "beginner"},
                {"title": {"tr": "Windows'ta", "en": "On Windows"}, "command": "Select-String ERROR app.log",
                 "explanation": {"tr": "x", "en": "x"}, "risk": "safe", "shell": "powershell",
                 "platforms": ["windows"]}
            ]
        }))
        .unwrap()
    }

    #[test]
    fn markdown_has_examples_and_flags_without_windows_lines() {
        let c = cmd();
        let md = render_markdown(&[&c], "tr", "2026-12-05");
        assert!(md.starts_with("# Nova kopya kâğıdı"));
        assert!(md.contains("```sh\ngrep ERROR app.log\n```"));
        assert!(md.contains("| `-i` | Büyük/küçük harf ayırma. |"));
        assert!(!md.contains("Select-String"));
    }

    #[test]
    fn pdf_is_well_formed_and_encodes_turkish() {
        let c = cmd();
        let pdf = render_pdf(&[&c], "tr", "2026-12-05");
        assert!(pdf.starts_with(b"%PDF-1.4"));
        assert!(pdf.ends_with(b"%%EOF\n"));
        let text = String::from_utf8_lossy(&pdf);
        assert!(text.contains("/Differences"));
        // "ş" → 0xFE, "ğ" → 0xF0
        assert!(pdf.windows(1).any(|w| w[0] == 0xFE));
        assert!(pdf.windows(1).any(|w| w[0] == 0xF0));
        // xref başlangıcı doğru konumu göstermeli.
        let sx = text.rfind("startxref\n").unwrap();
        let off: usize = text[sx + 10..]
            .lines()
            .next()
            .unwrap()
            .trim()
            .parse()
            .unwrap();
        assert_eq!(&pdf[off..off + 4], b"xref");
    }

    #[test]
    fn long_sheet_spans_pages() {
        let c = cmd();
        let many: Vec<&CommandEntry> = std::iter::repeat_n(&c, 40).collect();
        let pdf = render_pdf(&many, "en", "2026-12-05");
        let text = String::from_utf8_lossy(&pdf);
        assert!(
            !text.contains("/Count 1 "),
            "40 komut tek sayfaya sığmamalı"
        );
    }
}
