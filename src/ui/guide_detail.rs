//! Komut Rehberi: **konu rehberi** ve **komut detay** görünümleri.
//!
//! Tek duvar metin değil — terminale özgü krom:
//! - kenarlıklı kod blokları
//! - ipucu / risk callout’ları
//! - dar genişlikte tablo → kart
//! - sarma + kaydırma (çağıran Panel scroll’u)
//!
//! Boş bölüm uydurulmaz. Panel yan/alt yalnızca genişliğe göre (`commands_detail_side`).

use crate::app::App;
use crate::commands::{
    command_os_fit, package_lines_for_filter, select_command_examples, sort_examples_by_difficulty,
    CommandEntry, CommandExample, CommandsFilters, ConceptEntry, LearningLevel, OsFit, RiskLevel,
    TopicLearningStep, VerificationStatus,
};
use crate::i18n::Msg;
use crate::ui::syntax::{
    highlight_output_line, highlight_prompt_line, highlight_shell, highlight_shell_styled,
    highlight_tip_text,
};
use crate::ui::theme::{heading_caps, ThemePalette};
use crate::ui::{truncate, wrap_text};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};

/// Kod kartı türü — `$` yalnızca [`CodeBlockKind::Prompt`] girdilerinde.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CodeBlockKind {
    /// SÖZDİZİMİ — çıplak şablon, `$` yok.
    Syntax,
    /// Örnek girdi — muted `$` + renkli tokenlar.
    Prompt,
    /// Örnek çıktı — muted, `$` yok.
    Output,
}

/// Kart düzenine düşülecek iç genişlik eşiği (tablo sütunları sığmaz).
pub const NARROW_TABLE_WIDTH: usize = 48;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CalloutKind {
    Tip,
    Risk,
    Warn,
    Draft,
}

/// Detay paneli başlığı — konu vs komut ayrımı.
pub fn detail_panel_title(app: &App) -> String {
    let lang = app.ui_lang();
    if app.commands_list_shows_concepts() {
        format!(" {} ", lang.t(Msg::CommandsTopicGuide))
    } else {
        format!(" {} ", lang.t(Msg::CommandsDetail))
    }
}

fn push_wrapped(lines: &mut Vec<Line<'static>>, text: &str, width: usize, style: Style) {
    for part in wrap_text(text, width) {
        lines.push(Line::from(Span::styled(part, style)));
    }
}

fn push_heading(lines: &mut Vec<Line<'static>>, title: &str, pal: ThemePalette) {
    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(
        format!("{}:", heading_caps(title)),
        pal.heading(),
    )));
    // Kısa nefes — başlık ile içerik arası sıkışmasın.
    lines.push(Line::from(""));
}

/// Paragraf boşluklarını koruyarak sar; `**…**` yut; `` `snippet` `` sözdizimi boya.
fn push_learning_paragraphs(
    lines: &mut Vec<Line<'static>>,
    body: &str,
    wrap_w: usize,
    text: Style,
    accent: Style,
    pal: Option<ThemePalette>,
) {
    let trimmed = body.trim();
    if trimmed.is_empty() {
        return;
    }
    let mut first = true;
    for raw in trimmed.split("\n\n") {
        let raw_lines: Vec<&str> = raw
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .collect();
        if raw_lines.is_empty() {
            continue;
        }
        if !first {
            lines.push(Line::from(""));
        }
        first = false;
        // Markdown tablosu: satır satır tut (`` `op` `` boyansın).
        let looks_like_table = raw_lines.iter().filter(|l| l.starts_with('|')).count() >= 2;
        if looks_like_table {
            for row in raw_lines {
                if row.chars().all(|c| matches!(c, '|' | '-' | ':' | ' ')) {
                    continue; // hizalama satırı
                }
                let cleaned = row
                    .trim_matches('|')
                    .split('|')
                    .map(str::trim)
                    .filter(|c| !c.is_empty())
                    .collect::<Vec<_>>()
                    .join("  ·  ");
                push_learning_body(lines, &strip_md_bold(&cleaned), wrap_w, text, pal);
            }
            continue;
        }
        let para = raw_lines.join(" ");
        // `**Başlık:** kalan…` → başlık satırı + gövde
        if let Some((label, rest)) = split_leading_md_bold_label(&para) {
            lines.push(Line::from(Span::styled(
                label,
                accent.add_modifier(Modifier::BOLD),
            )));
            if !rest.is_empty() {
                push_learning_body(lines, &strip_md_bold(rest), wrap_w, text, pal);
            }
        } else if let Some(heading) = strip_md_heading(&para) {
            lines.push(Line::from(Span::styled(
                heading,
                accent.add_modifier(Modifier::BOLD),
            )));
        } else {
            push_learning_body(lines, &strip_md_bold(&para), wrap_w, text, pal);
        }
    }
}

fn strip_md_bold(s: &str) -> String {
    s.replace("**", "")
}

/// `## Başlık` → düz başlık metni (satır-içi `` ` `` temizlenir).
fn strip_md_heading(para: &str) -> Option<String> {
    let t = para.trim();
    if !t.starts_with('#') {
        return None;
    }
    let rest = t.trim_start_matches('#').trim();
    if rest.is_empty() {
        return None;
    }
    // Tek satırlık başlık (uzun paragraf değil)
    if rest.chars().count() > 60 {
        return None;
    }
    Some(rest.replace('`', ""))
}

/// Öğrenme gövdesi: `` `…` `` içini highlighter ile boya (`$` ekleme).
fn push_learning_body(
    lines: &mut Vec<Line<'static>>,
    body: &str,
    wrap_w: usize,
    text: Style,
    pal: Option<ThemePalette>,
) {
    let Some(pal) = pal else {
        push_wrapped(lines, body, wrap_w, text);
        return;
    };
    let segments = split_backtick_segments(body);
    if segments.iter().all(|(code, _)| !code) {
        push_wrapped(lines, body, wrap_w, text);
        return;
    }
    push_wrapped_segments(lines, &segments, wrap_w, text, pal);
}

fn split_backtick_segments(s: &str) -> Vec<(bool, String)> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut in_code = false;
    for c in s.chars() {
        if c == '`' {
            out.push((in_code, std::mem::take(&mut cur)));
            in_code = !in_code;
            continue;
        }
        cur.push(c);
    }
    out.push((in_code, cur));
    out.retain(|(_, t)| !t.is_empty());
    out
}

fn push_wrapped_segments(
    lines: &mut Vec<Line<'static>>,
    segments: &[(bool, String)],
    wrap_w: usize,
    text: Style,
    pal: ThemePalette,
) {
    let width = wrap_w.max(8);
    let mut line_spans: Vec<Span<'static>> = Vec::new();
    let mut line_len = 0usize;

    let flush = |spans: &mut Vec<Span<'static>>, lines: &mut Vec<Line<'static>>| {
        if !spans.is_empty() {
            lines.push(Line::from(std::mem::take(spans)));
        }
    };

    for (is_code, part) in segments {
        if part.is_empty() {
            continue;
        }
        if *is_code {
            // Kod snippet’ini mümkünse tek parça tut; sığmazsa kendi içinde sar.
            let code_spans = highlight_shell(part, pal);
            let code_len = part.chars().count();
            if line_len > 0 && line_len + code_len > width {
                flush(&mut line_spans, lines);
                line_len = 0;
            }
            if code_len <= width {
                line_spans.extend(code_spans);
                line_len += code_len;
                continue;
            }
            for piece in wrap_text(part, width) {
                if line_len > 0 {
                    flush(&mut line_spans, lines);
                }
                line_spans.extend(highlight_shell(&piece, pal));
                flush(&mut line_spans, lines);
                line_len = 0;
            }
            continue;
        }
        for word in part.split_inclusive(char::is_whitespace) {
            let wlen = word.chars().count();
            if wlen == 0 {
                continue;
            }
            if line_len > 0 && line_len + wlen > width {
                flush(&mut line_spans, lines);
                line_len = 0;
            }
            if wlen > width {
                if line_len > 0 {
                    flush(&mut line_spans, lines);
                    line_len = 0;
                }
                for piece in wrap_text(word, width) {
                    lines.push(Line::from(Span::styled(piece, text)));
                }
                continue;
            }
            line_spans.push(Span::styled(word.to_string(), text));
            line_len += wlen;
        }
    }
    flush(&mut line_spans, lines);
}

/// `**Etiket:**` veya `**Etiket**` ile başlayan paragrafı ayır.
fn split_leading_md_bold_label(para: &str) -> Option<(String, &str)> {
    let rest = para.strip_prefix("**")?;
    let end = rest.find("**")?;
    let label = rest[..end].trim();
    if label.is_empty() {
        return None;
    }
    let after = rest[end + 2..].trim_start();
    Some((label.to_string(), after))
}

/// Sol cyan şeritli kod satırı — varsayılan: örnek **girdi** (`$` eklenir).
pub fn push_code_block(
    lines: &mut Vec<Line<'static>>,
    code: &str,
    wrap_w: usize,
    accent: Style,
    muted: Style,
) {
    push_code_block_themed(
        lines,
        code,
        wrap_w,
        accent,
        muted,
        None,
        CodeBlockKind::Prompt,
    );
}

/// Paletli kod kartı — `kind` `$` kuralını belirler.
pub fn push_code_block_themed(
    lines: &mut Vec<Line<'static>>,
    code: &str,
    wrap_w: usize,
    accent: Style,
    muted: Style,
    pal: Option<ThemePalette>,
    kind: CodeBlockKind,
) {
    let border = pal
        .map(|p| Style::default().fg(p.code_border))
        .unwrap_or(accent);
    let panel = pal
        .map(|p| Style::default().bg(p.bg_panel))
        .unwrap_or_default();
    let inner = wrap_w.saturating_sub(4).max(8);
    let raw = code.trim();
    let display = match kind {
        CodeBlockKind::Prompt => {
            if raw.starts_with("$ ") || raw == "$" {
                raw.to_string()
            } else if let Some(rest) = raw.strip_prefix('$') {
                format!("$ {}", rest.trim_start())
            } else {
                format!("$ {raw}")
            }
        }
        // Sözdizimi / çıktı: `$` ekleme; yanlışlıkla gelmiş istemi çıkar.
        CodeBlockKind::Syntax | CodeBlockKind::Output => raw
            .strip_prefix("$ ")
            .or_else(|| raw.strip_prefix('$').map(str::trim_start))
            .unwrap_or(raw)
            .to_string(),
    };
    let top = format!("┌{}", "─".repeat(inner.saturating_sub(1).min(48)));
    lines.push(Line::from(Span::styled(top, muted.patch(panel))));
    for part in wrap_text(&display, inner) {
        let mut spans = vec![Span::styled("│ ".to_string(), border.patch(panel))];
        if let Some(p) = pal {
            match kind {
                CodeBlockKind::Prompt => {
                    // Sarılmış devam satırlarında ikinci `$` ekleme.
                    if part.trim_start().starts_with('$') {
                        spans.extend(highlight_shell_styled(&part, p, panel));
                    } else if display.trim_start().starts_with('$')
                        && !part.trim_start().starts_with('$')
                    {
                        // İlk satır `$ …` idi; devam satırı yalnızca token boyaması.
                        spans.extend(highlight_shell_styled(&part, p, panel));
                    } else {
                        spans.extend(
                            highlight_prompt_line(&part, p)
                                .into_iter()
                                .map(|s| Span::styled(s.content, s.style.patch(panel))),
                        );
                    }
                }
                CodeBlockKind::Syntax => {
                    spans.extend(highlight_shell_styled(&part, p, panel));
                }
                CodeBlockKind::Output => {
                    spans.extend(
                        highlight_output_line(&part, p)
                            .into_iter()
                            .map(|s| Span::styled(s.content, s.style.patch(panel))),
                    );
                }
            }
        } else {
            spans.push(Span::styled(
                part,
                match kind {
                    CodeBlockKind::Output => muted.patch(panel),
                    _ => accent.add_modifier(Modifier::BOLD).patch(panel),
                },
            ));
        }
        lines.push(Line::from(spans));
    }
    let bot = format!("└{}", "─".repeat(inner.saturating_sub(1).min(48)));
    lines.push(Line::from(Span::styled(bot, muted.patch(panel))));
}

/// Örnek komut **girdi** satırı — muted `$` + renkli tokenlar.
pub fn push_example_code(
    lines: &mut Vec<Line<'static>>,
    code: &str,
    wrap_w: usize,
    pal: ThemePalette,
) {
    let muted = Style::default().fg(pal.muted);
    let accent = Style::default().fg(pal.accent);
    push_code_block_themed(
        lines,
        code,
        wrap_w,
        accent,
        muted,
        Some(pal),
        CodeBlockKind::Prompt,
    );
}

/// Örnek **çıktı** satırları — `$` yok, muted.
pub fn push_example_output(
    lines: &mut Vec<Line<'static>>,
    output: &str,
    wrap_w: usize,
    pal: ThemePalette,
) {
    let muted = Style::default().fg(pal.muted);
    let accent = Style::default().fg(pal.accent);
    for line in output.lines() {
        if line.trim().is_empty() {
            continue;
        }
        push_code_block_themed(
            lines,
            line,
            wrap_w,
            accent,
            muted,
            Some(pal),
            CodeBlockKind::Output,
        );
    }
}

/// İpucu / risk / uyarı / draft callout — tip için sol amber şerit (mock İPUCU).
///
/// `pal` verilirse ipucu gövdesinde satır-içi cmd/flag/path boyanır (`$` eklenmez).
pub fn push_callout(
    lines: &mut Vec<Line<'static>>,
    kind: CalloutKind,
    label: &str,
    body: &str,
    wrap_w: usize,
    style: Style,
    muted: Style,
) {
    push_callout_themed(lines, kind, label, body, wrap_w, style, muted, None);
}

/// [`push_callout`] + isteğe bağlı palet (İPUCU satır-içi sözdizimi).
#[allow(clippy::too_many_arguments)]
pub fn push_callout_themed(
    lines: &mut Vec<Line<'static>>,
    kind: CalloutKind,
    label: &str,
    body: &str,
    wrap_w: usize,
    style: Style,
    muted: Style,
    pal: Option<ThemePalette>,
) {
    if body.trim().is_empty() {
        return;
    }
    // Tip: sol amber şerit + etiket (mock callout); gövdede `$` yok.
    if matches!(kind, CalloutKind::Tip) {
        let tag = if label.is_empty() {
            "İPUCU".to_string()
        } else {
            heading_caps(label)
        };
        let head = format!("▍ {tag} ");
        let budget = wrap_w.saturating_sub(head.chars().count()).max(8);
        let mut parts = wrap_text(body, budget).into_iter();
        if let Some(first) = parts.next() {
            let mut spans = vec![Span::styled(head, style.add_modifier(Modifier::BOLD))];
            if let Some(p) = pal {
                spans.extend(highlight_tip_text(&first, p, style));
            } else {
                spans.push(Span::styled(first, style));
            }
            lines.push(Line::from(spans));
        }
        for part in parts {
            let mut spans = vec![Span::styled("│ ".to_string(), style)];
            if let Some(p) = pal {
                spans.extend(highlight_tip_text(&part, p, style));
            } else {
                spans.push(Span::styled(part, style));
            }
            lines.push(Line::from(spans));
        }
        return;
    }
    let marker = "!";
    let head = format!("╭ {marker} {label}");
    lines.push(Line::from(Span::styled(
        head,
        style.add_modifier(Modifier::BOLD),
    )));
    let inner = wrap_w.saturating_sub(2).max(8);
    for part in wrap_text(body, inner) {
        lines.push(Line::from(vec![
            Span::styled("│ ".to_string(), muted),
            Span::styled(part, style),
        ]));
    }
    lines.push(Line::from(Span::styled("╰".to_string(), muted)));
}

/// Okunur yığın: başlık + satır-içi rozet + saran açıklama.
/// Dar (< [`NARROW_TABLE_WIDTH`]): kenarlıklı kart.
/// Geniş: esnek yığın — sabit dar id/risk sütunu yok, ellipsis yok (yer yettiğince).
/// `headers` geriye dönük API için tutulur; geniş düzende kullanılmaz.
pub fn push_table_or_cards(
    lines: &mut Vec<Line<'static>>,
    _headers: &[&str],
    rows: &[(String, String, String)],
    wrap_w: usize,
    text: Style,
    muted: Style,
    accent: Style,
) {
    let colored: Vec<(String, String, String, Option<ratatui::style::Color>)> = rows
        .iter()
        .map(|(t, d, b)| {
            let color = accent.fg.filter(|_| !b.is_empty());
            (t.clone(), d.clone(), b.clone(), color)
        })
        .collect();
    push_table_or_cards_colored(lines, &colored, wrap_w, text, muted, accent, None);
}

/// Konu rehberi komut tablosu: cyan ad · renkli risk pill · muted amaç · ince ayırıcı.
pub fn push_topic_command_table(
    lines: &mut Vec<Line<'static>>,
    rows: &[(String, String, RiskLevel)],
    wrap_w: usize,
    pal: ThemePalette,
    lang_id: &str,
) {
    let colored: Vec<(String, String, String, Option<ratatui::style::Color>)> = rows
        .iter()
        .map(|(name, purpose, risk)| {
            (
                name.clone(),
                purpose.clone(),
                risk.label(lang_id).to_string(),
                Some(pal.risk_color(*risk)),
            )
        })
        .collect();
    let muted = Style::default().fg(pal.muted);
    let accent = Style::default().fg(pal.accent);
    push_table_or_cards_colored(lines, &colored, wrap_w, muted, muted, accent, Some(pal));
}

fn push_table_or_cards_colored(
    lines: &mut Vec<Line<'static>>,
    rows: &[(String, String, String, Option<ratatui::style::Color>)],
    wrap_w: usize,
    text: Style,
    muted: Style,
    accent: Style,
    pal: Option<ThemePalette>,
) {
    if rows.is_empty() {
        return;
    }
    let narrow = wrap_w < NARROW_TABLE_WIDTH;
    let rule_w = wrap_w.clamp(8, 48);
    for (i, (title, detail, badge, badge_color)) in rows.iter().enumerate() {
        if i > 0 {
            if let Some(p) = pal {
                // İnce yatay ayırıcı (ağır kart yok).
                lines.push(Line::from(Span::styled(
                    "─".repeat(rule_w),
                    Style::default().fg(p.border),
                )));
            } else {
                lines.push(Line::from(""));
            }
        }
        if narrow {
            let mut head = vec![Span::styled(
                format!("┌ {title}"),
                accent.add_modifier(Modifier::BOLD),
            )];
            if !badge.is_empty() {
                let c =
                    badge_color.unwrap_or_else(|| accent.fg.unwrap_or(ratatui::style::Color::Cyan));
                head.push(Span::raw(" "));
                head.push(Span::styled(
                    format!("[{badge}]"),
                    Style::default().fg(c).add_modifier(Modifier::BOLD),
                ));
            }
            lines.push(Line::from(head));
            if !detail.is_empty() {
                let inner = wrap_w.saturating_sub(2).max(8);
                for part in wrap_text(detail, inner) {
                    lines.push(Line::from(vec![
                        Span::styled("│ ".to_string(), muted),
                        Span::styled(part, text),
                    ]));
                }
            }
            lines.push(Line::from(Span::styled("└".to_string(), muted)));
            continue;
        }
        push_title_with_badge_color(lines, title, badge, wrap_w, accent, muted, *badge_color);
        if !detail.is_empty() {
            let inner = wrap_w.saturating_sub(2).max(8);
            for part in wrap_text(detail, inner) {
                lines.push(Line::from(Span::styled(format!("  {part}"), text)));
            }
        }
    }
}

fn push_title_with_badge_color(
    lines: &mut Vec<Line<'static>>,
    title: &str,
    badge: &str,
    wrap_w: usize,
    accent: Style,
    muted: Style,
    badge_color: Option<ratatui::style::Color>,
) {
    let title = title.trim();
    let badge = badge.trim();
    if badge.is_empty() {
        push_wrapped(lines, title, wrap_w, accent.add_modifier(Modifier::BOLD));
        return;
    }
    let pill = if badge_color.is_some() {
        format!("  [{badge}]")
    } else {
        format!("  · {badge}")
    };
    let pill_style = if let Some(c) = badge_color {
        Style::default().fg(c).add_modifier(Modifier::BOLD)
    } else {
        muted
    };
    let budget = wrap_w.saturating_sub(pill.chars().count()).max(8);
    let mut title_parts = wrap_text(title, budget).into_iter();
    if let Some(first) = title_parts.next() {
        lines.push(Line::from(vec![
            Span::styled(first, accent.add_modifier(Modifier::BOLD)),
            Span::styled(pill, pill_style),
        ]));
    } else {
        lines.push(Line::from(Span::styled(
            if badge_color.is_some() {
                format!("[{badge}]")
            } else {
                format!("· {badge}")
            },
            pill_style,
        )));
    }
    for part in title_parts {
        lines.push(Line::from(Span::styled(
            part,
            accent.add_modifier(Modifier::BOLD),
        )));
    }
}

fn risk_color(pal: ThemePalette, risk: RiskLevel) -> ratatui::style::Color {
    pal.risk_color(risk)
}

/// İki sütunlu hizalı tablo — **SEÇENEKLER** (bayrak + açıklama).
///
/// Geniş: sol sütun sabit, açıklama sütuna hizalı sarar (tasarım-1).
/// Dar (< [`NARROW_TABLE_WIDTH`]): kart düzenine düşer.
pub fn push_two_column_table(
    lines: &mut Vec<Line<'static>>,
    rows: &[(String, String)],
    wrap_w: usize,
    text: Style,
    muted: Style,
    accent: Style,
) {
    if rows.is_empty() {
        return;
    }
    if wrap_w < NARROW_TABLE_WIDTH {
        for (i, (key, detail)) in rows.iter().enumerate() {
            if i > 0 {
                lines.push(Line::from(""));
            }
            lines.push(Line::from(Span::styled(
                format!("┌ {key}"),
                accent.add_modifier(Modifier::BOLD),
            )));
            let inner = wrap_w.saturating_sub(2).max(8);
            for part in wrap_text(detail, inner) {
                lines.push(Line::from(vec![
                    Span::styled("│ ".to_string(), muted),
                    Span::styled(part, text),
                ]));
            }
            lines.push(Line::from(Span::styled("└".to_string(), muted)));
        }
        return;
    }
    // Sol sütun: en uzun anahtar (genişlik sınırı: panelin üçte biri).
    let key_w = rows
        .iter()
        .map(|(k, _)| k.chars().count())
        .max()
        .unwrap_or(0)
        .min((wrap_w / 3).max(6));
    let desc_w = wrap_w.saturating_sub(key_w + 2).max(12);
    for (key, detail) in rows {
        let key_text = truncate(key, key_w);
        let pad = key_w.saturating_sub(key_text.chars().count());
        let mut spans = vec![
            Span::styled(key_text.to_string(), accent.add_modifier(Modifier::BOLD)),
            Span::styled(" ".repeat(pad + 2), muted),
        ];
        let parts = wrap_text(detail, desc_w);
        if let Some(first) = parts.first() {
            spans.push(Span::styled(first.clone(), text));
        }
        lines.push(Line::from(spans));
        for part in parts.iter().skip(1) {
            lines.push(Line::from(vec![
                Span::styled(" ".repeat(key_w + 2), muted),
                Span::styled(part.clone(), text),
            ]));
        }
    }
}

/// Örnek kartındaki çıktı bilgisi (katalogdan; yoksa boş).
#[derive(Debug, Clone, Copy, Default)]
pub struct ExampleOutput<'a> {
    /// Tipik çıktı metni.
    pub text: Option<&'a str>,
    /// Çıktı notu (ör. “başarılıysa sessiz kalır”).
    pub note: &'a str,
    /// “ÖRNEK ÇIKTI” etiketi (dile göre).
    pub label: &'a str,
}

/// Örnek kartında en fazla bu kadar çıktı satırı gösterilir.
pub const EXAMPLE_OUTPUT_MAX_LINES: usize = 8;

/// Kart içinde `ÖRNEK ÇIKTI` etiketi + sol şeritli çıktı satırları.
///
/// Satırlar sarılmaz (terminal çıktısı gibi) — genişliğe göre `…` ile kırpılır.
fn push_example_output_box(
    lines: &mut Vec<Line<'static>>,
    output: ExampleOutput<'_>,
    body_w: usize,
    pal: ThemePalette,
) {
    let text = output
        .text
        .map(str::trim_end)
        .filter(|t| !t.trim().is_empty());
    let note = output.note.trim();
    if text.is_none() && note.is_empty() {
        return;
    }
    let border = Style::default().fg(pal.code_border);
    let panel = Style::default().bg(pal.bg_panel);
    let muted = Style::default().fg(pal.muted);
    let out_style = Style::default().fg(pal.text).bg(pal.bg);
    let bar = Style::default().fg(pal.muted).bg(pal.bg);
    lines.push(Line::from(vec![
        Span::styled("│ ", border.patch(panel)),
        Span::styled(
            output.label.to_string(),
            muted.add_modifier(Modifier::DIM).patch(panel),
        ),
    ]));
    let inner = body_w.saturating_sub(2).max(4);
    if let Some(text) = text {
        let all: Vec<&str> = text.lines().collect();
        for raw in all.iter().take(EXAMPLE_OUTPUT_MAX_LINES) {
            let shown = truncate(&raw.replace('\t', "    "), inner);
            let pad = inner.saturating_sub(shown.chars().count());
            lines.push(Line::from(vec![
                Span::styled("│ ", border.patch(panel)),
                Span::styled("▎", bar),
                Span::styled(format!("{shown}{}", " ".repeat(pad)), out_style),
            ]));
        }
        if all.len() > EXAMPLE_OUTPUT_MAX_LINES {
            lines.push(Line::from(vec![
                Span::styled("│ ", border.patch(panel)),
                Span::styled("▎", bar),
                Span::styled(
                    format!("… +{}", all.len() - EXAMPLE_OUTPUT_MAX_LINES),
                    muted.bg(pal.bg),
                ),
            ]));
        }
    }
    if !note.is_empty() {
        for part in wrap_text(note, inner) {
            lines.push(Line::from(vec![
                Span::styled("│ ", border.patch(panel)),
                Span::styled("▎", bar),
                Span::styled(part, muted.add_modifier(Modifier::ITALIC).bg(pal.bg)),
            ]));
        }
    }
}

/// Örnek kartı — başlık + satır-içi rozet + komut satırı (tasarım-1).
///
/// Yuvarlak çerçeve; komut satırı `$` istemiyle renklendirilir.
/// Çıktı kutusu yalnız katalog `output` / `output_note` verdiğinde çizilir;
/// çıktı uydurulmaz.
#[allow(clippy::too_many_arguments)]
pub fn push_example_card(
    lines: &mut Vec<Line<'static>>,
    title: &str,
    badges: &[Span<'static>],
    command: &str,
    explanation: &str,
    output: ExampleOutput<'_>,
    wrap_w: usize,
    pal: ThemePalette,
) {
    // Kart **dikdörtgendir**: üst kenar, gövde ve alt kenar aynı genişlikte.
    let card_w = wrap_w.max(16);
    let muted = Style::default().fg(pal.muted);
    let border = Style::default().fg(pal.code_border);
    let panel = Style::default().bg(pal.bg_panel);

    // `╭─ ` + ` ` + ` ─╮` — başlık ve rozetlerin dışında kalan sabit kısım.
    const CHROME: usize = 7;

    // Rozetler sığmayan kadarı atlanır (rozet = kısa etiket).
    let badge_room = card_w.saturating_sub(CHROME + 2);
    let mut badge_texts: Vec<(String, Style)> = Vec::new();
    let mut badge_w = 0usize;
    for b in badges {
        let text = b.content.to_string();
        let len = text.chars().count();
        if badge_w + len > badge_room {
            break;
        }
        badge_w += len;
        badge_texts.push((text, b.style));
    }

    // Başlık kırpılır; dolgu (─) en az 1 karakter bırakılır.
    let title_max = card_w
        .saturating_sub(CHROME + badge_w)
        .saturating_sub(1)
        .max(1);
    let title_text = truncate(title.trim(), title_max);
    let fill = card_w.saturating_sub(CHROME + badge_w + title_text.chars().count());

    // Başlık çubuğu: `╭─ Başlık ───────── [rozet] ─╮`
    let mut head: Vec<Span<'static>> = vec![Span::styled("╭─ ", border.patch(panel))];
    if !title_text.is_empty() {
        head.push(Span::styled(
            title_text,
            Style::default().fg(pal.text).patch(panel),
        ));
    }
    head.push(Span::styled(" ".to_string(), muted.patch(panel)));
    head.push(Span::styled("─".repeat(fill), border.patch(panel)));
    for (text, style) in badge_texts {
        head.push(Span::styled(text, style.patch(panel)));
    }
    head.push(Span::styled(" ─╮", border.patch(panel)));
    lines.push(Line::from(head));

    // Komut satırı — `$` istemi + renkli tokenlar.
    let body_w = card_w.saturating_sub(2);
    let display = if command.trim_start().starts_with('$') {
        command.trim().to_string()
    } else {
        format!("$ {}", command.trim())
    };
    for (i, part) in wrap_text(&display, body_w).into_iter().enumerate() {
        let mut spans = vec![Span::styled("│ ", border.patch(panel))];
        if i == 0 {
            spans.extend(
                highlight_prompt_line(&part, pal)
                    .into_iter()
                    .map(|s| Span::styled(s.content, s.style.patch(panel))),
            );
        } else {
            // Sarılmış devam satırı: ikinci `$` yok, istem genişliği kadar girinti.
            spans.push(Span::styled("  ", panel));
            spans.extend(highlight_shell_styled(&part, pal, panel));
        }
        lines.push(Line::from(spans));
    }
    push_example_output_box(lines, output, body_w, pal);
    if !explanation.trim().is_empty() {
        for part in wrap_text(explanation.trim(), body_w) {
            lines.push(Line::from(vec![
                Span::styled("│ ", border.patch(panel)),
                Span::styled(part, muted.patch(panel)),
            ]));
        }
    }
    lines.push(Line::from(Span::styled(
        format!("╰{}╯", "─".repeat(card_w.saturating_sub(2))),
        border.patch(panel),
    )));
}

fn bank_cmd<'a>(app: &'a App, id: &str) -> Option<&'a CommandEntry> {
    app.commands_bank.commands.iter().find(|c| c.id == id)
}

fn bank_concept<'a>(app: &'a App, id: &str) -> Option<&'a ConceptEntry> {
    app.commands_bank.concepts.iter().find(|c| c.id == id)
}

/// `learning_path` ref → komut adı veya konu başlığı (id ham gösterilmez).
fn resolve_learning_ref(app: &App, step: &TopicLearningStep, lang_id: &str) -> String {
    let kind = step.kind.as_deref().unwrap_or("").to_ascii_lowercase();
    if kind == "concept" || kind == "topic" {
        if let Some(c) = bank_concept(app, &step.r#ref) {
            let t = c.title.pick(lang_id);
            if !t.is_empty() {
                return t.to_string();
            }
        }
    }
    if let Some(cmd) = bank_cmd(app, &step.r#ref) {
        return cmd.name.clone();
    }
    if let Some(c) = bank_concept(app, &step.r#ref) {
        let t = c.title.pick(lang_id);
        if !t.is_empty() {
            return t.to_string();
        }
    }
    step.r#ref.clone()
}

fn beginner_example<'a>(
    examples: &'a [CommandExample],
    filters: &CommandsFilters,
) -> Option<&'a CommandExample> {
    let filtered = select_command_examples(examples, filters);
    if filtered.is_empty() {
        return None;
    }
    let mut owned: Vec<&CommandExample> = filtered;
    owned.sort_by_key(|ex| {
        ex.difficulty
            .unwrap_or(LearningLevel::Unspecified)
            .sort_key()
            .min(ex.risk as u8)
    });
    owned.into_iter().next()
}

/// Konu rehberi görünümü (Başlangıç kavramları).
pub fn topic_guide_lines(app: &App, concept: &ConceptEntry, wrap_w: usize) -> Vec<Line<'static>> {
    let (mut main, side) = topic_guide_sections(app, concept, wrap_w, wrap_w, false);
    main.extend(side);
    main
}

/// Geniş ekran için iki sütun: (anlatım + komut tablosu, örnekler + ipuçları…).
pub fn topic_guide_columns(
    app: &App,
    concept: &ConceptEntry,
    main_w: usize,
    side_w: usize,
) -> (Vec<Line<'static>>, Vec<Line<'static>>) {
    let (main, mut side) = topic_guide_sections(app, concept, main_w, side_w, true);
    // Sağ sütun başlığı üst satırla hizalansın: baştaki boş satırları at.
    while side
        .first()
        .is_some_and(|l| l.spans.iter().all(|s| s.content.trim().is_empty()))
    {
        side.remove(0);
    }
    (main, side)
}

fn topic_guide_sections(
    app: &App,
    concept: &ConceptEntry,
    wrap_w: usize,
    side_w: usize,
    reorder_for_columns: bool,
) -> (Vec<Line<'static>>, Vec<Line<'static>>) {
    let lang = app.ui_lang();
    let lang_id = lang.id();
    let pal = app.ui_theme().palette();
    let wrap_w = wrap_w.max(12);
    let mut lines = Vec::new();
    let text = Style::default().fg(pal.text);
    let muted = Style::default().fg(pal.muted);
    let accent = Style::default().fg(pal.accent);
    let warn = Style::default().fg(pal.warn);

    // Başlık
    lines.push(Line::from(Span::styled(
        concept.title.pick(lang_id).to_string(),
        Style::default().add_modifier(Modifier::BOLD).fg(pal.accent),
    )));
    let mut badge_row = Vec::new();
    if let Some(ref diff) = concept.difficulty {
        let english = lang_id.to_ascii_lowercase().starts_with("en");
        let (label, color) = match diff.as_str() {
            "beginner" => (if english { "beginner" } else { "Başlangıç" }, pal.success),
            "intermediate" => (if english { "intermediate" } else { "Orta" }, pal.warn),
            "advanced" => (if english { "advanced" } else { "İleri" }, pal.error),
            other => (other, pal.accent),
        };
        badge_row.push(pal.pill(label, color));
    }
    if !badge_row.is_empty() {
        lines.push(Line::from(badge_row));
    }

    // Intro — additive intro yoksa summary (kısa); body ayrı öğrenme bölümü
    let intro = concept.intro.pick(lang_id);
    let summary = concept.summary.pick(lang_id);
    let intro_body = if !intro.is_empty() { intro } else { summary };
    if !intro_body.is_empty() {
        push_heading(&mut lines, lang.t(Msg::CommandsTopicIntro), pal);
        push_learning_paragraphs(&mut lines, intro_body, wrap_w, text, accent, Some(pal));
    }

    let head_end = lines.len();
    // Order — `learning_path` (ref → komut/konu başlığı)
    if !concept.learning_path.is_empty() {
        push_heading(&mut lines, lang.t(Msg::CommandsTopicOrder), pal);
        for (i, step) in concept.learning_path.iter().enumerate() {
            let label = resolve_learning_ref(app, step, lang_id);
            let note = step.note.pick(lang_id);
            if note.is_empty() {
                push_wrapped(&mut lines, &format!("{}. {label}", i + 1), wrap_w, text);
            } else {
                lines.push(Line::from(Span::styled(
                    format!("{}. {label}", i + 1),
                    accent.add_modifier(Modifier::BOLD),
                )));
                push_wrapped(&mut lines, &format!("   {note}"), wrap_w, text);
            }
        }
    }

    // Subtopics — tam başlık + açıklama; id sütunu yok (ellipsis tuzağı)
    if !concept.subtopics.is_empty() {
        push_heading(&mut lines, lang.t(Msg::CommandsTopicSubtopics), pal);
        let rows: Vec<(String, String, String)> = concept
            .subtopics
            .iter()
            .map(|s| {
                (
                    s.title.pick(lang_id).to_string(),
                    s.summary.pick(lang_id).to_string(),
                    String::new(),
                )
            })
            .collect();
        push_table_or_cards(
            &mut lines,
            &[
                lang.t(Msg::CommandsTopicSubtopics),
                lang.t(Msg::CommandsTopicIntro),
                "",
            ],
            &rows,
            wrap_w,
            text,
            muted,
            accent,
        );
    } else if !concept.related_concepts.is_empty() {
        push_heading(&mut lines, lang.t(Msg::CommandsTopicSubtopics), pal);
        let rows: Vec<(String, String, String)> = concept
            .related_concepts
            .iter()
            .map(|id| {
                let title = app
                    .commands_bank
                    .concepts
                    .iter()
                    .find(|c| c.id == *id)
                    .map(|c| c.title.pick(lang_id).to_string())
                    .unwrap_or_else(|| id.clone());
                let summ = app
                    .commands_bank
                    .concepts
                    .iter()
                    .find(|c| c.id == *id)
                    .map(|c| c.summary.pick(lang_id).to_string())
                    .unwrap_or_default();
                (title, summ, String::new())
            })
            .collect();
        push_table_or_cards(
            &mut lines,
            &[
                lang.t(Msg::CommandsTopicSubtopics),
                lang.t(Msg::CommandsTopicIntro),
                "",
            ],
            &rows,
            wrap_w,
            text,
            muted,
            accent,
        );
    }

    let table_start = lines.len();
    // Command table — cyan ad · renkli risk pill · muted amaç · ince ayırıcı
    if !concept.command_table.is_empty() {
        push_heading(&mut lines, lang.t(Msg::CommandsTopicCmdTable), pal);
        let rows: Vec<(String, String, RiskLevel)> = concept
            .command_table
            .iter()
            .map(|row| {
                let cmd = bank_cmd(app, &row.id);
                let name = cmd
                    .map(|c| c.name.clone())
                    .unwrap_or_else(|| row.id.clone());
                let purpose = {
                    let p = row.purpose.pick(lang_id);
                    if !p.is_empty() {
                        p.to_string()
                    } else {
                        cmd.map(|c| c.summary.pick(lang_id).to_string())
                            .unwrap_or_default()
                    }
                };
                let risk = cmd.map(|c| c.risk).unwrap_or(RiskLevel::Safe);
                (name, purpose, risk)
            })
            .collect();
        push_topic_command_table(&mut lines, &rows, wrap_w, pal, lang_id);
    } else if !concept.related_commands.is_empty() {
        push_heading(&mut lines, lang.t(Msg::CommandsTopicCmdTable), pal);
        let rows: Vec<(String, String, RiskLevel)> = concept
            .related_commands
            .iter()
            .filter_map(|id| {
                let cmd = bank_cmd(app, id)?;
                Some((
                    cmd.name.clone(),
                    cmd.summary.pick(lang_id).to_string(),
                    cmd.risk,
                ))
            })
            .collect();
        if rows.is_empty() {
            let fallback: Vec<(String, String, String)> = concept
                .related_commands
                .iter()
                .map(|id| (id.clone(), String::new(), String::new()))
                .collect();
            push_table_or_cards(
                &mut lines,
                &["id", "", ""],
                &fallback,
                wrap_w,
                text,
                muted,
                accent,
            );
        } else {
            push_topic_command_table(&mut lines, &rows, wrap_w, pal, lang_id);
        }
    }

    let table_end = lines.len();
    // Learning body — paragraflı; `` `snippet` `` sözdizimi renkli
    let body = concept.body.pick(lang_id);
    if !body.is_empty() {
        push_heading(&mut lines, lang.t(Msg::CommandsTopicLearning), pal);
        push_learning_paragraphs(&mut lines, body, wrap_w, text, accent, Some(pal));
    }

    // Buradan sonrası (örnekler, ipuçları, alıştırmalar…) yan sütundur.
    let main_len = lines.len();
    let wrap_w = side_w.max(12);
    // Examples — graded_examples, else related beginner
    let mut shown_examples = 0usize;
    if !concept.graded_examples.is_empty() {
        let filtered = select_command_examples(&concept.graded_examples, &app.commands_filters);
        if filtered.is_empty() {
            push_heading(&mut lines, lang.t(Msg::CommandsExamples), pal);
            lines.push(Line::from(Span::styled(
                format!("  {}", lang.t(Msg::CommandsFilterNoMatch)),
                warn,
            )));
            shown_examples = 1; // section shown; skip fallback
        } else {
            push_heading(&mut lines, lang.t(Msg::CommandsExamples), pal);
            let mut exs: Vec<_> = filtered.into_iter().cloned().collect();
            sort_examples_by_difficulty(&mut exs);
            for (i, ex) in exs.iter().take(6).enumerate() {
                if i > 0 {
                    lines.push(Line::from(""));
                }
                let title = ex.title.pick(lang_id);
                if !title.is_empty() {
                    lines.push(Line::from(format!(
                        "· {title}  · {}",
                        ex.risk.label(lang_id)
                    )));
                }
                push_example_code(&mut lines, &ex.command, wrap_w, pal);
                let expl = ex.explanation.pick(lang_id);
                if !expl.is_empty() {
                    push_wrapped(&mut lines, expl, wrap_w, muted);
                }
                shown_examples += 1;
            }
        }
    }
    if shown_examples == 0 {
        let mut collected: Vec<(&str, &CommandExample)> = Vec::new();
        for id in &concept.related_commands {
            if let Some(cmd) = bank_cmd(app, id) {
                if let Some(ex) = beginner_example(&cmd.examples, &app.commands_filters) {
                    collected.push((cmd.name.as_str(), ex));
                }
            }
            if collected.len() >= 4 {
                break;
            }
        }
        if !collected.is_empty() {
            push_heading(&mut lines, lang.t(Msg::CommandsExamples), pal);
            for (i, (name, ex)) in collected.into_iter().enumerate() {
                if i > 0 {
                    lines.push(Line::from(""));
                }
                lines.push(Line::from(Span::styled(format!("· {name}"), muted)));
                push_example_code(&mut lines, &ex.command, wrap_w, pal);
                let expl = ex.explanation.pick(lang_id);
                if !expl.is_empty() {
                    push_wrapped(&mut lines, expl, wrap_w, muted);
                }
            }
        }
    }

    // Callouts → tip / warning / risk
    let tips: Vec<_> = concept
        .callouts
        .iter()
        .filter(|c| c.kind.eq_ignore_ascii_case("tip"))
        .collect();
    let warns: Vec<_> = concept
        .callouts
        .iter()
        .filter(|c| {
            let k = c.kind.to_ascii_lowercase();
            k == "warning" || k == "warn" || k == "risk"
        })
        .collect();
    if !tips.is_empty() {
        push_heading(&mut lines, lang.t(Msg::CommandsTopicTips), pal);
        for (i, tip) in tips.into_iter().enumerate() {
            let t = tip.text.pick(lang_id);
            if t.is_empty() {
                continue;
            }
            if i > 0 {
                lines.push(Line::from(""));
            }
            // Bölüm başlığı zaten var — tekrar "İpuçları:" etiketi yok.
            push_callout_themed(
                &mut lines,
                CalloutKind::Tip,
                "",
                t,
                wrap_w,
                Style::default().fg(pal.tip),
                muted,
                Some(pal),
            );
        }
    }
    if !warns.is_empty() {
        push_heading(&mut lines, lang.t(Msg::CommandsTopicWarnings), pal);
        for (i, w) in warns.into_iter().enumerate() {
            let wt = w.text.pick(lang_id);
            if wt.is_empty() {
                continue;
            }
            if i > 0 {
                lines.push(Line::from(""));
            }
            let kind = if w.kind.eq_ignore_ascii_case("risk") {
                CalloutKind::Risk
            } else {
                CalloutKind::Warn
            };
            push_callout(
                &mut lines,
                kind,
                lang.t(Msg::CommandsTopicWarnings),
                wt,
                wrap_w,
                warn,
                muted,
            );
        }
    }

    // Exercises
    if !concept.safe_exercises.is_empty() {
        push_heading(&mut lines, lang.t(Msg::CommandsTopicExercises), pal);
        for (i, ex) in concept.safe_exercises.iter().enumerate() {
            let title = ex.title.pick(lang_id);
            let prompt = ex.prompt.pick(lang_id);
            let hint = ex.hint.pick(lang_id);
            if title.is_empty() && prompt.is_empty() {
                continue;
            }
            let head = if title.is_empty() {
                format!("  {}. {prompt}", i + 1)
            } else {
                format!("  {}. {title}", i + 1)
            };
            push_wrapped(&mut lines, &head, wrap_w, text);
            if !title.is_empty() && !prompt.is_empty() {
                push_wrapped(&mut lines, &format!("     {prompt}"), wrap_w, muted);
            }
            if !hint.is_empty() {
                push_callout_themed(
                    &mut lines,
                    CalloutKind::Tip,
                    "hint",
                    hint,
                    wrap_w,
                    muted,
                    muted,
                    Some(pal),
                );
            }
        }
    }

    // Related tasks
    let related_tasks = app.commands_bank.related_tasks_for_concept(concept);
    if !related_tasks.is_empty() {
        push_heading(&mut lines, lang.t(Msg::CommandsTopicRelatedTasks), pal);
        let names: Vec<String> = related_tasks
            .iter()
            .take(8)
            .map(|t| t.name.pick(lang_id).to_string())
            .collect();
        push_wrapped(&mut lines, &format!("  {}", names.join(", ")), wrap_w, text);
    }

    // Next steps — başlık + not; id sütunu yok
    if !concept.next_steps.is_empty() {
        push_heading(&mut lines, lang.t(Msg::CommandsTopicNext), pal);
        let rows: Vec<(String, String, String)> = concept
            .next_steps
            .iter()
            .map(|n| {
                let title = bank_concept(app, &n.id)
                    .map(|c| c.title.pick(lang_id).to_string())
                    .unwrap_or_else(|| n.id.clone());
                (title, n.note.pick(lang_id).to_string(), String::new())
            })
            .collect();
        push_table_or_cards(
            &mut lines,
            &[
                lang.t(Msg::CommandsTopicNext),
                lang.t(Msg::CommandsTopicIntro),
                "",
            ],
            &rows,
            wrap_w,
            text,
            muted,
            accent,
        );
    }

    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(
        lang.t(Msg::CommandsNeverAutorun).to_string(),
        muted,
    )));
    let side = lines.split_off(main_len);
    let main = if reorder_for_columns {
        // İki sütunda komut tablosu en üste (girişin altına) çıkar: sağdaki
        // örneklerle yan yana okunur. Öğrenme sırası / alt konular aşağı iner.
        let mut out = Vec::with_capacity(lines.len());
        out.extend_from_slice(&lines[..head_end]);
        out.extend_from_slice(&lines[table_start..table_end]);
        out.extend_from_slice(&lines[table_end..]);
        out.extend_from_slice(&lines[head_end..table_start]);
        out
    } else {
        lines
    };
    (main, side)
}

/// `e  açıklama` biçiminde tuş ipucu satırı.
fn key_hint_line(key: &str, text: &str, pal: ThemePalette) -> Line<'static> {
    Line::from(vec![
        Span::raw("  "),
        Span::styled(
            format!(" {key} "),
            Style::default()
                .fg(pal.text)
                .bg(pal.bg_panel)
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled(format!(" {text}"), Style::default().fg(pal.muted)),
    ])
}

/// Kartın üstünde: bu bilgisayarda kurulu mu, değilse dağıtıma uygun kurulum komutu.
///
/// Kabuk yerleşikleri (`cd`, `export`…) ve başka platformun komutları için
/// satır çizilmez — PATH araması orada yanıltıcıdır.
fn push_install_status(
    lines: &mut Vec<Line<'static>>,
    app: &App,
    cmd: &CommandEntry,
    wrap_w: usize,
    pal: ThemePalette,
) {
    use crate::commands::OsFit;
    let lang = app.ui_lang();
    if cmd
        .kind
        .as_deref()
        .is_some_and(|k| k != "executable" && k != "package_manager")
    {
        return;
    }
    if !matches!(
        crate::commands::command_os_fit(cmd),
        OsFit::Native | OsFit::General
    ) {
        return;
    }
    let muted = Style::default().fg(pal.muted);
    let installed = app.command_on_path(&cmd.name);
    let install = app.command_install_line(cmd);
    let mut spans: Vec<Span<'static>> = vec![Span::raw("  ")];
    if installed {
        spans.push(Span::styled(
            lang.t(Msg::CommandsInstalledHere).to_string(),
            Style::default().fg(pal.success),
        ));
    } else {
        spans.push(Span::styled(
            lang.t(Msg::CommandsNotInstalledHere).to_string(),
            Style::default().fg(pal.warn),
        ));
        if let Some(line) = install {
            spans.push(Span::styled(
                format!(" · {} ", lang.t(Msg::CommandsInstallWith)),
                muted,
            ));
            spans.push(Span::styled(line, Style::default().fg(pal.accent)));
        }
    }
    let width: usize = spans.iter().map(|s| s.content.chars().count()).sum();
    if width <= wrap_w {
        lines.push(Line::from(spans));
    } else {
        let flat: String = spans.iter().map(|s| s.content.as_ref()).collect();
        push_wrapped(lines, flat.trim(), wrap_w, muted);
    }
}

/// Örnek yalnızca Windows için mi (`platforms: [windows]`)?
pub fn is_windows_only_example(ex: &CommandExample) -> bool {
    !ex.platforms.is_empty()
        && ex
            .platforms
            .iter()
            .all(|p| p.eq_ignore_ascii_case("windows"))
}

/// Windows örnekleri ayrı bölümde mi gösterilsin?
fn separate_windows_examples(app: &App, cmd: &CommandEntry) -> bool {
    let cmd_is_windows = !cmd.platforms.is_empty()
        && cmd
            .platforms
            .iter()
            .all(|p| p.eq_ignore_ascii_case("windows"));
    let windows_filter = app
        .commands_filters
        .os
        .as_deref()
        .is_some_and(|o| o.eq_ignore_ascii_case("windows"));
    !cmd_is_windows && !windows_filter
}

/// "Windows'ta (PowerShell)" — Linux komutunun Windows karşılığı, kutusuz ve kısa.
fn push_windows_section(
    lines: &mut Vec<Line<'static>>,
    app: &App,
    examples: &[CommandExample],
    wrap_w: usize,
    pal: ThemePalette,
) {
    if examples.is_empty() {
        return;
    }
    let lang_id = app.ui_lang().id();
    let english = lang_id.to_ascii_lowercase().starts_with("en");
    // Başlık büyük harfe çevrilmez: Türkçe kural "WİNDOWS" üretirdi.
    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(
        if english {
            "On Windows (PowerShell):"
        } else {
            "Windows'ta (PowerShell):"
        },
        pal.heading(),
    )));
    lines.push(Line::from(""));
    let muted = Style::default().fg(pal.muted);
    for ex in examples {
        let prompt = Span::styled("  PS> ", muted.add_modifier(Modifier::BOLD));
        let mut first = true;
        for part in wrap_text(ex.command.trim(), wrap_w.saturating_sub(6).max(8)) {
            let mut spans = vec![if first {
                prompt.clone()
            } else {
                Span::raw("      ")
            }];
            first = false;
            spans.push(Span::styled(
                part,
                Style::default().fg(pal.accent).add_modifier(Modifier::BOLD),
            ));
            lines.push(Line::from(spans));
        }
        let expl = ex.explanation.pick(lang_id);
        if !expl.trim().is_empty() {
            for part in wrap_text(expl.trim(), wrap_w.saturating_sub(6).max(8)) {
                lines.push(Line::from(vec![
                    Span::raw("      "),
                    Span::styled(part, muted),
                ]));
            }
        }
    }
}

/// Kısa kartın sonu: en çok kullanılan seçenekler, ipucu ve `e` ipucu.
fn push_short_card_tail(
    lines: &mut Vec<Line<'static>>,
    app: &App,
    cmd: &CommandEntry,
    wrap_w: usize,
    pal: ThemePalette,
) {
    const TOP_FLAGS: usize = 6;
    let lang = app.ui_lang();
    let lang_id = lang.id();
    let text = Style::default().fg(pal.text);
    let muted = Style::default().fg(pal.muted);
    let accent = Style::default().fg(pal.accent);
    if !cmd.flags.is_empty() {
        push_heading(lines, lang.t(Msg::CommandsTopOptions), pal);
        let rows: Vec<(String, String)> = cmd
            .flags
            .iter()
            .take(TOP_FLAGS)
            .map(|f| {
                let mut key = f.flag.clone();
                if let Some(long) = f.long.as_deref().filter(|s| !s.is_empty()) {
                    key.push(' ');
                    key.push_str(long);
                }
                (key, f.meaning.pick(lang_id).to_string())
            })
            .collect();
        push_two_column_table(lines, &rows, wrap_w, text, muted, accent);
    }
    let tip_body = {
        let w = cmd.when_to_use.pick(lang_id);
        if w.is_empty() {
            cmd.expected_effect.pick(lang_id).to_string()
        } else {
            w.to_string()
        }
    };
    if !tip_body.trim().is_empty() {
        push_callout_themed(
            lines,
            CalloutKind::Tip,
            lang.t(Msg::CommandsTip),
            &tip_body,
            wrap_w,
            Style::default().fg(pal.tip),
            muted,
            Some(pal),
        );
    }
    lines.push(Line::from(""));
    push_learn_hints(lines, app, cmd, pal);
    lines.push(key_hint_line("e", lang.t(Msg::CommandsCardMoreHint), pal));
}

/// Kart altı: pratik (`d`) ve kopya kâğıdı (`+`) ipuçları.
fn push_learn_hints(
    lines: &mut Vec<Line<'static>>,
    app: &App,
    cmd: &CommandEntry,
    pal: ThemePalette,
) {
    let en = app.ui_lang().id().to_ascii_lowercase().starts_with("en");
    if !cmd.practice.is_empty() {
        let n = cmd.practice.len();
        let text = if en {
            format!(
                "practice it in a throwaway folder ({n} exercise{})",
                if n > 1 { "s" } else { "" }
            )
        } else {
            format!("geçici bir klasörde dene ({n} alıştırma)")
        };
        lines.push(key_hint_line("d", &text, pal));
    }
    let in_sheet = app.in_cheat_sheet(&cmd.id);
    let text = match (in_sheet, en) {
        (false, false) => "kopya kâğıdına ekle (w: Markdown / PDF)",
        (true, false) => "kopya kâğıdından çıkar (w: Markdown / PDF)",
        (false, true) => "add to cheat sheet (w: Markdown / PDF)",
        (true, true) => "remove from cheat sheet (w: Markdown / PDF)",
    };
    lines.push(key_hint_line("Space", text, pal));
}

/// Komut detay görünümü (banka kaydı).
/// `card_strip`: Hızlı referans alt kartı — daha az bayrak, en az bir örnek erken.
pub fn command_detail_lines(
    app: &App,
    cmd: &CommandEntry,
    wrap_w: usize,
    fav_prefix: &str,
    card_strip: bool,
) -> Vec<Line<'static>> {
    let lang = app.ui_lang();
    let lang_id = lang.id();
    let pal = app.ui_theme().palette();
    let wrap_w = wrap_w.max(12);
    let mut lines = Vec::new();
    let text = Style::default().fg(pal.text);
    let muted = Style::default().fg(pal.muted);
    let accent = Style::default().fg(pal.accent);
    let warn = Style::default().fg(pal.warn);

    // Name + outlined seviye/risk/doğrulama pill'leri (mock detay başlığı).
    let mut title_spans = vec![Span::styled(
        format!("{fav_prefix}{}", cmd.name),
        Style::default().add_modifier(Modifier::BOLD).fg(pal.accent),
    )];
    if cmd.learning_level.is_specified() {
        title_spans.push(Span::raw("  "));
        title_spans.push(pal.pill(
            cmd.learning_level.label(lang_id),
            pal.level_color(cmd.learning_level),
        ));
    }
    title_spans.push(Span::raw(" "));
    title_spans.push(pal.pill(cmd.risk.label(lang_id), pal.risk_color(cmd.risk)));
    // Doğrulama durumu yalnızca doğrulanmış komutlarda rozet olur; taslak
    // bilgisi kartın sonunda tek soluk satırdır (yeni başlayanı korkutmaz).
    let english = lang_id.to_ascii_lowercase().starts_with("en");
    if cmd.verification.status == VerificationStatus::Verified {
        title_spans.push(Span::raw(" "));
        title_spans.push(pal.pill(
            if english {
                "✓ verified"
            } else {
                "✓ doğrulandı"
            },
            pal.success,
        ));
    }
    lines.push(Line::from(title_spans));
    let summary = cmd.summary.pick(lang_id);
    if !summary.is_empty() {
        push_wrapped(&mut lines, summary, wrap_w, text);
    }
    if !card_strip {
        push_install_status(&mut lines, app, cmd, wrap_w, pal);
        if let Some(tool) = app.launcher_tool_for_command(cmd) {
            lines.push(Line::from(vec![
                Span::styled(
                    format!("  {}: ", lang.t(Msg::CommandsInMyTools)),
                    Style::default().fg(pal.muted),
                ),
                Span::styled(
                    tool.name.clone(),
                    Style::default().fg(pal.accent).add_modifier(Modifier::BOLD),
                ),
                Span::styled(
                    format!(" · {}", lang.t(Msg::CommandsInMyToolsHint)),
                    Style::default().fg(pal.muted),
                ),
            ]));
        }
    }
    // Kısa kart (varsayılan): örnekler + en çok kullanılan seçenekler + ipucu.
    let short_card = !card_strip && !app.commands_card_expanded;
    // ÖRNEKLER önce: yeni başlayan komutun ne yaptığını örnekten görür.
    let mut ex_lines: Vec<Line<'static>> = Vec::new();
    // ÖRNEKLER — kartlar (kolay → ileri); tasarım-1 kart düzeni.
    let mut filtered_examples = select_command_examples(&cmd.examples, &app.commands_filters);
    // Windows/PowerShell karşılıkları Linux örneklerine karışmaz: ayrı, kısa
    // bir "Windows'ta" bölümünde gösterilir (Windows süzgeci seçiliyse ya da
    // komut zaten bir Windows komutuysa normal örnektir).
    let windows_examples: Vec<CommandExample> = if separate_windows_examples(app, cmd) {
        // Ana süzgeç (ör. host = linux) Windows örneklerini zaten eler; bu
        // bölüm onları ham listeden alır.
        filtered_examples.retain(|ex| !is_windows_only_example(ex));
        cmd.examples
            .iter()
            .filter(|ex| is_windows_only_example(ex))
            .cloned()
            .collect()
    } else {
        Vec::new()
    };
    if !filtered_examples.is_empty() {
        push_heading(&mut ex_lines, lang.t(Msg::CommandsExamples), pal);
        let mut examples: Vec<CommandExample> = filtered_examples.into_iter().cloned().collect();
        sort_examples_by_difficulty(&mut examples);
        let example_cap = if card_strip { 2 } else { 6 };
        for (i, ex) in examples.iter().take(example_cap).enumerate() {
            if i > 0 {
                ex_lines.push(Line::from(""));
            }
            let title = ex.title.pick(lang_id).to_string();
            let mut badges: Vec<Span<'static>> = Vec::new();
            let diff = ex.difficulty.unwrap_or(LearningLevel::Unspecified);
            if diff.is_specified() {
                badges.push(pal.pill(diff.label(lang_id), pal.level_color(diff)));
            }
            let elev = if ex.requires_elevated || ex.privilege.as_deref() == Some("elevated") {
                "sudo"
            } else {
                ex.risk.label(lang_id)
            };
            badges.push(pal.pill(elev, pal.risk_color(ex.risk)));
            push_example_card(
                &mut ex_lines,
                &title,
                &badges,
                &ex.command,
                ex.explanation.pick(lang_id),
                ExampleOutput {
                    text: ex.output.as_deref(),
                    note: ex
                        .output_note
                        .as_ref()
                        .map(|n| n.pick(lang_id))
                        .unwrap_or(""),
                    label: lang.t(Msg::CommandsExampleOutput),
                },
                wrap_w,
                pal,
            );
            for w in &ex.warnings {
                let wt = w.pick(lang_id);
                if !wt.is_empty() {
                    push_callout(
                        &mut ex_lines,
                        CalloutKind::Warn,
                        "!",
                        wt,
                        wrap_w,
                        warn,
                        muted,
                    );
                }
            }
        }
    }

    if !card_strip {
        push_windows_section(&mut ex_lines, app, &windows_examples, wrap_w, pal);
    }

    // Hızlı referans şeridi kısa: orada sözdizimi önde kalır.
    if !card_strip {
        lines.append(&mut ex_lines);
    }

    if short_card {
        push_short_card_tail(&mut lines, app, cmd, wrap_w, pal);
        return lines;
    }

    // SÖZDİZİMİ — kartın ikinci bloğu (tasarım-1).
    push_heading(&mut lines, lang.t(Msg::CommandsSyntax), pal);
    let syntax_src = if !cmd.syntax.trim().is_empty() {
        cmd.syntax.trim()
    } else {
        cmd.name.as_str()
    };
    push_code_block_themed(
        &mut lines,
        syntax_src,
        wrap_w,
        accent,
        muted,
        Some(pal),
        CodeBlockKind::Syntax,
    );
    if !cmd.aliases.is_empty() {
        lines.push(Line::from(format!(
            "  {}: {}",
            lang.t(Msg::CommandsAliases),
            cmd.aliases.join(", ")
        )));
    }

    // SEÇENEKLER — hizalı iki sütun (tasarım-1).
    if !cmd.flags.is_empty() {
        push_heading(&mut lines, lang.t(Msg::CommandsOptions), pal);
        let flag_cap = if card_strip { 4 } else { 12 };
        let rows: Vec<(String, String)> = cmd
            .flags
            .iter()
            .take(flag_cap)
            .map(|f| {
                let mut key = f.flag.clone();
                if let Some(long) = f.long.as_deref().filter(|s| !s.is_empty()) {
                    key.push(' ');
                    key.push_str(long);
                }
                if f.verified {
                    key.push_str(" ✓");
                }
                (key, f.meaning.pick(lang_id).to_string())
            })
            .collect();
        push_two_column_table(&mut lines, &rows, wrap_w, text, muted, accent);
        if cmd.flags.len() > flag_cap {
            lines.push(Line::from(Span::styled(
                format!("  … +{}", cmd.flags.len() - flag_cap),
                muted,
            )));
        }
    }

    lines.append(&mut ex_lines);

    // İPUCU — gerçek veri (`when_to_use`); yoksa beklenen etik.
    let tip_body = {
        let w = cmd.when_to_use.pick(lang_id);
        if w.is_empty() {
            cmd.expected_effect.pick(lang_id).to_string()
        } else {
            w.to_string()
        }
    };
    if !tip_body.trim().is_empty() {
        push_callout_themed(
            &mut lines,
            CalloutKind::Tip,
            lang.t(Msg::CommandsTip),
            &tip_body,
            wrap_w,
            Style::default().fg(pal.tip),
            muted,
            Some(pal),
        );
    }

    // NE ZAMAN İŞE YARAR — ipucundan sonra, bağlam ayrıntısı.
    let purpose = cmd.purpose.pick(lang_id);
    let mut when_bits: Vec<String> = cmd.tags.clone();
    when_bits.extend(cmd.intent.all_for_lang(lang_id).iter().cloned());
    when_bits.sort();
    when_bits.dedup();
    let desc = cmd.description.pick(lang_id);
    if !purpose.is_empty() || !when_bits.is_empty() || (!desc.is_empty() && desc != summary) {
        push_heading(&mut lines, lang.t(Msg::CommandsWhenUseful), pal);
        if !purpose.is_empty() {
            push_wrapped(&mut lines, purpose, wrap_w, text);
        }
        if !when_bits.is_empty() {
            push_wrapped(
                &mut lines,
                &format!("  {}", when_bits.join(", ")),
                wrap_w,
                muted,
            );
        }
        if !desc.is_empty() && desc != summary && desc != purpose {
            push_wrapped(&mut lines, desc, wrap_w, text);
        }
    }

    // OS / shell
    push_heading(&mut lines, lang.t(Msg::CommandsPlatforms), pal);
    let os_label = if !cmd.operating_systems.is_empty() {
        cmd.operating_systems.join("/")
    } else if !cmd.platforms.is_empty() {
        cmd.platforms.join("/")
    } else {
        "general".into()
    };
    lines.push(Line::from(format!(
        "  OS: {os_label} · {} · {}",
        cmd.learning_level.label(lang_id),
        lang.bank_category(&cmd.category)
    )));
    if !cmd.shells.is_empty() {
        lines.push(Line::from(format!(
            "  {}: {}",
            lang.t(Msg::CommandsShells),
            cmd.shells.join(", ")
        )));
    }
    let distro_bits: Vec<String> = cmd
        .package_refs
        .iter()
        .flat_map(|r| r.distributions.iter().cloned())
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .collect();
    if !distro_bits.is_empty() {
        lines.push(Line::from(format!("  distro: {}", distro_bits.join(", "))));
    }
    let fit = command_os_fit(cmd);
    let fit_msg = match fit {
        OsFit::Native => lang.t(Msg::CommandsOsFitNative),
        OsFit::General => lang.t(Msg::CommandsOsFitGeneral),
        OsFit::OtherPlatform => lang.t(Msg::CommandsOsFitOther),
        OsFit::NoEquivalent => lang.t(Msg::CommandsOsFitNone),
    };
    lines.push(Line::from(Span::styled(
        fit_msg.to_string(),
        Style::default().fg(match fit {
            OsFit::Native => pal.success,
            OsFit::General => pal.muted,
            OsFit::OtherPlatform | OsFit::NoEquivalent => pal.warn,
        }),
    )));

    // Risk callout
    push_heading(&mut lines, lang.t(Msg::CommandsSideEffects), pal);
    let risk_why = match cmd.risk {
        RiskLevel::Safe => lang.t(Msg::CommandsRiskWhySafe),
        RiskLevel::Caution => lang.t(Msg::CommandsRiskWhyCaution),
        RiskLevel::Dangerous => lang.t(Msg::CommandsRiskWhyDangerous),
        RiskLevel::Destructive => lang.t(Msg::CommandsRiskWhyDestructive),
    };
    push_callout(
        &mut lines,
        CalloutKind::Risk,
        cmd.risk.label(lang_id),
        risk_why,
        wrap_w,
        Style::default().fg(risk_color(pal, cmd.risk)),
        muted,
    );
    if cmd.requires_elevated {
        lines.push(Line::from(Span::styled(
            format!("  sudo: {}", lang.t(Msg::CommandsElevated)),
            warn,
        )));
    } else {
        lines.push(Line::from(format!(
            "  {}",
            lang.t(Msg::CommandsSudoNotNeeded)
        )));
    }
    let sec = cmd.security.notes.pick(lang_id);
    if !sec.is_empty() {
        push_callout(
            &mut lines,
            CalloutKind::Warn,
            "security",
            sec,
            wrap_w,
            warn,
            muted,
        );
    }
    if cmd.security.requires_admin || cmd.security.uac_prompt {
        lines.push(Line::from(Span::styled("  admin/UAC", warn)));
    }

    // Mistakes
    let mut mistakes: Vec<String> = cmd
        .common_mistakes
        .iter()
        .map(|m| m.pick(lang_id).to_string())
        .filter(|s| !s.is_empty())
        .collect();
    mistakes.extend(cmd.examples.iter().flat_map(|ex| {
        ex.warnings
            .iter()
            .map(|w| w.pick(lang_id).to_string())
            .filter(|s| !s.is_empty())
    }));
    mistakes.sort();
    mistakes.dedup();
    if !mistakes.is_empty() {
        push_heading(&mut lines, lang.t(Msg::CommandsMistakes), pal);
        for m in mistakes.iter().take(6) {
            push_callout(&mut lines, CalloutKind::Warn, "!", m, wrap_w, warn, muted);
        }
    }

    // Packages — honest distro
    let is_arch = crate::commands::host_is_arch();
    if cmd.has_package_hints() {
        push_heading(&mut lines, lang.t(Msg::CommandsPackages), pal);
        let pkgs = package_lines_for_filter(cmd, &app.commands_filters, is_arch);
        if pkgs.is_empty() {
            lines.push(Line::from(Span::styled(
                format!("  {}", lang.t(Msg::CommandsNoPackageForDistro)),
                warn,
            )));
        } else {
            let rows: Vec<(String, String, String)> = pkgs
                .into_iter()
                .map(|(label, pkg)| (label, pkg, String::new()))
                .collect();
            push_table_or_cards(
                &mut lines,
                &["pm", "pkg", ""],
                &rows,
                wrap_w,
                text,
                muted,
                accent,
            );
        }
    }
    let notes = cmd.install_notes.pick(lang_id);
    if !notes.is_empty() {
        lines.push(Line::from(format!(
            "{}: {notes}",
            lang.t(Msg::CommandsInstallNotes)
        )));
    }

    // Related topic / cmds
    let mut related = cmd.related.clone();
    related.extend(cmd.see_also.iter().cloned());
    related.sort();
    related.dedup();
    if !related.is_empty() || !cmd.nova.concepts.is_empty() {
        push_heading(&mut lines, lang.t(Msg::CommandsRelated), pal);
        if !related.is_empty() {
            push_wrapped(
                &mut lines,
                &format!(
                    "  {}: {}",
                    lang.t(Msg::CommandsTopicRelatedCmds),
                    related.join(", ")
                ),
                wrap_w,
                accent,
            );
        }
        if !cmd.nova.concepts.is_empty() {
            push_wrapped(
                &mut lines,
                &format!(
                    "  {}: {}",
                    lang.t(Msg::CommandsConcepts),
                    cmd.nova.concepts.join(", ")
                ),
                wrap_w,
                muted,
            );
        }
    }

    // Sources
    push_heading(&mut lines, lang.t(Msg::CommandsSources), pal);
    if cmd.verification.sources.is_empty() {
        lines.push(Line::from(Span::styled("  —", muted)));
    } else {
        for src in cmd.verification.sources.iter().take(4) {
            lines.push(Line::from(Span::styled(
                format!("  {src}"),
                Style::default().fg(pal.search),
            )));
        }
    }
    lines.push(Line::from(format!(
        "  {}: {}",
        lang.t(Msg::CommandsVerification),
        cmd.verification.status.as_str()
    )));
    if let Some(ref reviewed) = cmd.verification.last_reviewed {
        lines.push(Line::from(format!(
            "  {}: {reviewed}",
            lang.t(Msg::CommandsReviewDate)
        )));
    }
    if let Some(ref note) = cmd.verification.notes {
        if !note.is_empty() {
            push_wrapped(&mut lines, &format!("  {note}"), wrap_w, muted);
        }
    }

    lines.push(Line::from(""));
    if !card_strip {
        lines.push(key_hint_line("e", lang.t(Msg::CommandsCardLessHint), pal));
    }
    lines.push(Line::from(Span::styled(
        lang.t(Msg::CommandsNeverAutorun).to_string(),
        muted,
    )));
    lines.push(Line::from(Span::styled(
        lang.t(Msg::CommandsBankFooter).to_string(),
        muted,
    )));
    lines.push(Line::from(Span::styled(
        lang.t(Msg::CommandsPathPresenceNote).to_string(),
        muted,
    )));
    lines
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::style::Style;

    #[test]
    fn code_block_has_borders() {
        let mut lines = Vec::new();
        push_code_block(&mut lines, "ls -la", 40, Style::default(), Style::default());
        let text: String = lines
            .iter()
            .map(|l| {
                l.spans
                    .iter()
                    .map(|s| s.content.as_ref())
                    .collect::<String>()
            })
            .collect::<Vec<_>>()
            .join("\n");
        assert!(text.contains('┌'), "{text}");
        assert!(text.contains('│'), "{text}");
        assert!(text.contains('└'), "{text}");
        assert!(text.contains("$ ls -la"), "{text}");
    }

    fn lines_text(lines: &[Line<'static>]) -> String {
        lines
            .iter()
            .map(|l| {
                l.spans
                    .iter()
                    .map(|s| s.content.as_ref())
                    .collect::<String>()
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    #[test]
    fn table_stacks_when_wide_and_cards_when_narrow() {
        let rows = vec![
            (
                "PATH ve konum".into(),
                "Ortam değişkeni ve arama yolu.".into(),
                String::new(),
            ),
            (
                "shell-builtin".into(),
                "Kabuk yerleşikleri.".into(),
                "güvenli".into(),
            ),
        ];
        let mut wide = Vec::new();
        push_table_or_cards(
            &mut wide,
            &["cmd", "sum", "risk"],
            &rows,
            80,
            Style::default(),
            Style::default(),
            Style::default(),
        );
        let wide_t = lines_text(&wide);
        assert!(wide_t.contains("PATH ve konum"), "{wide_t}");
        assert!(
            wide_t.contains("Ortam değişkeni ve arama yolu."),
            "{wide_t}"
        );
        assert!(wide_t.contains("güvenli"), "rozet kırpılmamalı: {wide_t}");
        assert!(
            !wide_t.contains('…') && !wide_t.contains("güven..") && !wide_t.contains("shell.."),
            "geniş panelde ellipsis olmamalı: {wide_t}"
        );
        assert!(!wide_t.contains('┌'), "wide should not card: {wide_t}");

        let mut narrow = Vec::new();
        push_table_or_cards(
            &mut narrow,
            &["cmd", "sum", "risk"],
            &rows,
            30,
            Style::default(),
            Style::default(),
            Style::default(),
        );
        let narrow_t = lines_text(&narrow);
        assert!(narrow_t.contains('┌'), "{narrow_t}");
        assert!(narrow_t.contains("PATH ve konum"), "{narrow_t}");
        assert!(narrow_t.contains("güvenli"), "{narrow_t}");
    }

    #[test]
    fn wide_table_does_not_pad_tiny_id_risk_columns() {
        let rows = vec![(
            "pwd".into(),
            "Çalışma dizinini yazdırır.".into(),
            "güvenli".into(),
        )];
        let mut lines = Vec::new();
        push_table_or_cards(
            &mut lines,
            &["Bank Komutları", "Giriş", "risk"],
            &rows,
            100,
            Style::default(),
            Style::default(),
            Style::default(),
        );
        let text = lines_text(&lines);
        // Eski hata: sağda `güven…` + ortada boşluk dolgusu.
        assert!(text.contains("güvenli"), "{text}");
        assert!(
            !text.contains("güven…") && !text.contains("güven.."),
            "{text}"
        );
        let longest = text.lines().map(|l| l.chars().count()).max().unwrap_or(0);
        assert!(
            longest < 60,
            "sabit sütun dolgusu olmamalı (satır {longest}): {text}"
        );
    }

    #[test]
    fn empty_rows_push_nothing() {
        let mut lines = Vec::new();
        push_table_or_cards(
            &mut lines,
            &["a", "b", "c"],
            &[],
            80,
            Style::default(),
            Style::default(),
            Style::default(),
        );
        assert!(lines.is_empty());
    }

    #[test]
    fn learning_paragraphs_keep_gaps_and_strip_md() {
        let mut lines = Vec::new();
        push_learning_paragraphs(
            &mut lines,
            "**İstem (prompt):** Kabuk hazır.\n\n**Çıkış kodu:** 0 başarı.",
            40,
            Style::default(),
            Style::default(),
            None,
        );
        let text = lines_text(&lines);
        assert!(text.contains("İstem (prompt)"), "{text}");
        assert!(text.contains("Çıkış kodu"), "{text}");
        assert!(!text.contains("**"), "md işaretleri yutulmalı: {text}");
        assert!(
            text.contains("\n\n"),
            "paragraflar arası boşluk beklenir: {text:?}"
        );
    }

    #[test]
    fn learning_backticks_are_syntax_colored_without_dollar() {
        use crate::ui::UiTheme;
        let pal = UiTheme::Default.palette();
        let mut lines = Vec::new();
        push_learning_paragraphs(
            &mut lines,
            "Örnek: `ps aux | grep ssh | head` ve `komut > dosya`.",
            60,
            Style::default().fg(pal.text),
            Style::default().fg(pal.accent),
            Some(pal),
        );
        let text = lines_text(&lines);
        assert!(text.contains("ps aux"), "{text}");
        assert!(!text.contains('`'), "{text}");
        assert!(
            !text.contains("$ ps"),
            "öğrenme snippet’ine $ eklenmemeli: {text}"
        );
        let ps = lines
            .iter()
            .flat_map(|l| l.spans.iter())
            .find(|s| s.content == "ps")
            .expect("ps span");
        assert_eq!(ps.style.fg, Some(pal.accent));
    }

    #[test]
    fn topic_command_table_uses_risk_colors_and_rules() {
        use crate::ui::UiTheme;
        let pal = UiTheme::Default.palette();
        let rows = vec![
            ("cat".into(), "birleştir".into(), RiskLevel::Safe),
            ("tee".into(), "kopyala".into(), RiskLevel::Caution),
        ];
        let mut lines = Vec::new();
        push_topic_command_table(&mut lines, &rows, 60, pal, "tr");
        let text = lines_text(&lines);
        assert!(text.contains("cat"), "{text}");
        assert!(text.contains("güvenli"), "{text}");
        assert!(text.contains("dikkat"), "{text}");
        assert!(
            text.chars().filter(|&c| c == '─').count() >= 8,
            "satır ayırıcı beklenir: {text}"
        );
        let cat = lines
            .iter()
            .flat_map(|l| l.spans.iter())
            .find(|s| s.content.starts_with("cat") || s.content == "cat")
            .expect("cat");
        assert_eq!(cat.style.fg, Some(pal.accent));
        let safe = lines
            .iter()
            .flat_map(|l| l.spans.iter())
            .find(|s| s.content.contains("güvenli"))
            .expect("pill");
        assert_eq!(safe.style.fg, Some(pal.success));
    }
}
